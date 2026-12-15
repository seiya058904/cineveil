//! Win32 windowing, DWM composition, keep-awake, and child/owned HWND helpers.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_HWNDPARENT,
    GetClientRect, GetWindowRect, HWND_BOTTOM, HWND_TOP, MSG, PBT_APMSUSPEND, PW_RENDERFULLCONTENT,
    RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_APPCOMMAND, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_RBUTTONUP, WNDCLASSW,
    WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY, WS_VISIBLE,
};

// Standard WinUser.h `WM_APPCOMMAND` command IDs (`GET_APPCOMMAND_LPARAM`).
const APPCOMMAND_VOLUME_MUTE: u32 = 8;
const APPCOMMAND_VOLUME_DOWN: u32 = 9;
const APPCOMMAND_VOLUME_UP: u32 = 10;
const APPCOMMAND_MEDIA_NEXTTRACK: u32 = 11;
const APPCOMMAND_MEDIA_PREVIOUSTRACK: u32 = 12;
const APPCOMMAND_MEDIA_STOP: u32 = 13;
const APPCOMMAND_MEDIA_PLAY_PAUSE: u32 = 14;
const APPCOMMAND_MEDIA_PLAY: u32 = 46;
const APPCOMMAND_MEDIA_PAUSE: u32 = 47;

/// System-level Windows event parsed from `tao::platform::windows::EventLoopBuilderExtWindows::with_msg_hook`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSystemEvent {
    WakeOverlay(i16, i16),
    VideoClick,
    VideoDoubleClick,
    VideoRightClick(i16, i16),
    WheelVolume(i32),
    MediaPlayPause,
    MediaPlay,
    MediaPause,
    MediaStop,
    MediaNext,
    MediaPrevious,
    VolumeMute,
    VolumeUp,
    VolumeDown,
    SystemSuspending,
    DisplayChanged,
}

/// Inspect a raw Win32 `MSG*` pointer from `tao`'s message hook for media keys,
/// power suspension, display changes, and hidden-overlay pointer wake events on `main_hwnd`.
///
/// # Safety
/// `msg_ptr` must be a valid pointer to a Win32 `MSG` struct provided by `tao`'s `with_msg_hook`.
pub unsafe fn classify_win32_msg(
    msg_ptr: *const std::ffi::c_void,
    main_hwnd: isize,
) -> Option<NativeSystemEvent> {
    if msg_ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `msg_ptr` points to a valid Win32 `MSG` struct.
    let msg = unsafe { &*msg_ptr.cast::<MSG>() };
    let target_is_main = msg.hwnd as isize == main_hwnd;

    match msg.message {
        WM_POWERBROADCAST if msg.wParam == PBT_APMSUSPEND as usize => {
            Some(NativeSystemEvent::SystemSuspending)
        }
        WM_DISPLAYCHANGE => Some(NativeSystemEvent::DisplayChanged),
        WM_APPCOMMAND => {
            let cmd = ((msg.lParam >> 16) & 0x0FFF) as u32;
            match cmd {
                APPCOMMAND_MEDIA_PLAY_PAUSE => Some(NativeSystemEvent::MediaPlayPause),
                APPCOMMAND_MEDIA_PLAY => Some(NativeSystemEvent::MediaPlay),
                APPCOMMAND_MEDIA_PAUSE => Some(NativeSystemEvent::MediaPause),
                APPCOMMAND_MEDIA_STOP => Some(NativeSystemEvent::MediaStop),
                APPCOMMAND_MEDIA_NEXTTRACK => Some(NativeSystemEvent::MediaNext),
                APPCOMMAND_MEDIA_PREVIOUSTRACK => Some(NativeSystemEvent::MediaPrevious),
                APPCOMMAND_VOLUME_MUTE => Some(NativeSystemEvent::VolumeMute),
                APPCOMMAND_VOLUME_UP => Some(NativeSystemEvent::VolumeUp),
                APPCOMMAND_VOLUME_DOWN => Some(NativeSystemEvent::VolumeDown),
                _ => None,
            }
        }
        WM_MOUSEMOVE if target_is_main => {
            let x = (msg.lParam & 0xFFFF) as u16 as i16;
            let y = ((msg.lParam >> 16) & 0xFFFF) as u16 as i16;
            Some(NativeSystemEvent::WakeOverlay(x, y))
        }
        WM_LBUTTONDOWN if target_is_main => Some(NativeSystemEvent::VideoClick),
        WM_LBUTTONDBLCLK if target_is_main => Some(NativeSystemEvent::VideoDoubleClick),
        WM_RBUTTONUP if target_is_main => {
            let x = (msg.lParam & 0xFFFF) as u16 as i16;
            let y = ((msg.lParam >> 16) & 0xFFFF) as u16 as i16;
            Some(NativeSystemEvent::VideoRightClick(x, y))
        }
        WM_MOUSEWHEEL if target_is_main => {
            let wheel_delta = ((msg.wParam >> 16) & 0xFFFF) as u16 as i16;
            if wheel_delta > 0 {
                Some(NativeSystemEvent::WheelVolume(5))
            } else if wheel_delta < 0 {
                Some(NativeSystemEvent::WheelVolume(-5))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Apply Windows 11 dark immersive chrome, rounded corners, and Cineveil's subtle dark border.
pub fn style_cinema_window(hwnd: isize) {
    let hwnd = hwnd as HWND;
    let dark_mode: i32 = 1;
    let corner_pref: i32 = DWMWCP_ROUND;
    // Cool dark charcoal border (#26313a -> BGR 0x003a3126) & caption (#171e24 -> BGR 0x00241e17)
    let border_color: COLORREF = 0x003a_3126;
    let caption_color: COLORREF = 0x0024_1e17;

    // SAFETY: Standard DWM window attribute queries on a valid top-level Win32 HWND.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_mode as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner_pref as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border_color as *const COLORREF).cast(),
            std::mem::size_of::<COLORREF>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&caption_color as *const COLORREF).cast(),
            std::mem::size_of::<COLORREF>() as u32,
        );
    }
}

unsafe extern "system" fn video_host_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Standard Win32 default window procedure forwarding.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Owned native Win32 child HWND dedicated to hosting `libmpv`'s D3D11 DXGI swapchain (`wid`).
pub struct VideoChildHost {
    hwnd: HWND,
}

impl VideoChildHost {
    pub fn create(parent_hwnd: isize, width: i32, height: i32) -> Result<Self, String> {
        let class_name = wide_null("CineveilVideoHostClass");
        // SAFETY: Registering an idempotent Win32 window class and creating a child HWND
        // under a valid parent window on the UI thread.
        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let bg_brush = CreateSolidBrush(0x0013_0f0b); // #0b0f13 BGR
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(video_host_wndproc),
                hInstance: hinstance,
                hbrBackground: bg_brush,
                lpszClassName: class_name.as_ptr(),
                ..std::mem::zeroed()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                0,
                0,
                width.max(1),
                height.max(1),
                parent_hwnd as HWND,
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed for VideoChildHost".to_owned());
            }
            // Place at bottom of parent Z-order so overlay children/surfaces stack above it.
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                width.max(1),
                height.max(1),
                SWP_NOACTIVATE,
            );
            Ok(Self { hwnd })
        }
    }

    #[must_use]
    pub fn hwnd(&self) -> isize {
        self.hwnd as isize
    }

    pub fn set_bounds(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: `self.hwnd` is alive for the lifetime of `VideoChildHost`.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_BOTTOM,
                x,
                y,
                width.max(1),
                height.max(1),
                SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for VideoChildHost {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            // SAFETY: Destroys uniquely owned child HWND once.
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = std::ptr::null_mut();
        }
    }
}

/// Bind `overlay_hwnd` as a Windows owned window of `owner_hwnd` so it always stays
/// directly above `owner_hwnd` without becoming topmost over other applications.
pub fn attach_owned_overlay(owner_hwnd: isize, overlay_hwnd: isize) {
    // SAFETY: Both HWNDs are valid top-level windows belonging to the current UI thread.
    unsafe {
        SetWindowLongPtrW(overlay_hwnd as HWND, GWLP_HWNDPARENT, owner_hwnd);
    }
}

/// Synchronize an owned overlay window to match the exact screen client area of `owner_hwnd`.
pub fn sync_overlay_to_client(owner_hwnd: isize, overlay_hwnd: isize) {
    sync_overlay_to_client_with_visibility(owner_hwnd, overlay_hwnd, false);
}

/// Synchronize an owned overlay window to `owner_hwnd`'s client rect and optionally ensure it is
/// visible (non-activating) when `owner_hwnd` is not minimized.
pub fn sync_overlay_to_client_with_visibility(
    owner_hwnd: isize,
    overlay_hwnd: isize,
    ensure_visible: bool,
) {
    // SAFETY: Queries client rect of valid `owner_hwnd` and positions `overlay_hwnd` over it.
    unsafe {
        if windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(owner_hwnd as HWND) != 0 {
            ShowWindow(overlay_hwnd as HWND, SW_HIDE);
            return;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(owner_hwnd as HWND, &mut rect) == 0 {
            return;
        }
        let mut tl = POINT {
            x: rect.left,
            y: rect.top,
        };
        let _ = ClientToScreen(owner_hwnd as HWND, &mut tl);
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        let flags = if ensure_visible {
            SWP_NOACTIVATE | SWP_SHOWWINDOW
        } else {
            SWP_NOACTIVATE
        };
        SetWindowPos(overlay_hwnd as HWND, HWND_TOP, tl.x, tl.y, w, h, flags);
    }
}

pub fn set_window_visible_no_activate(hwnd: isize, visible: bool) {
    // SAFETY: Standard Win32 visibility update on valid HWND.
    unsafe {
        ShowWindow(hwnd as HWND, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

pub fn bring_to_top_no_activate(hwnd: isize) {
    // SAFETY: Reorders sibling/owned Z-order without stealing focus.
    unsafe {
        SetWindowPos(
            hwnd as HWND,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Query screen-space bounding rectangle `(x, y, width, height)` of an HWND (physical pixels).
pub fn window_screen_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: Valid Win32 query on existing HWND.
    let ok = unsafe { GetWindowRect(hwnd as HWND, &mut rect) };
    if ok == 0 {
        None
    } else {
        Some((
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ))
    }
}

/// Capture an owned process window's rendered surface via `PrintWindow(..., PW_RENDERFULLCONTENT)`
/// and save as a 32-bit BGRA BMP image (zero external encoder dependencies).
pub fn capture_hwnd_bmp(
    hwnd: isize,
    out_path: &std::path::Path,
) -> Result<(u32, u32, usize), String> {
    let (_, _, w, h) = window_screen_rect(hwnd).ok_or_else(|| "GetWindowRect failed".to_owned())?;
    if w <= 0 || h <= 0 {
        return Err(format!("invalid window size {w}x{h}"));
    }
    let width = w as u32;
    let height = h as u32;
    let pixel_bytes_len = (width as usize) * (height as usize) * 4;
    let mut bgra = vec![0u8; pixel_bytes_len];

    // SAFETY: Standard Win32 GDI offscreen bitmap allocation and `PrintWindow` capture
    // strictly on our own process HWND, with deterministic cleanup on every exit path.
    unsafe {
        let hwnd = hwnd as HWND;
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err("GetDC failed".to_owned());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, bmp);

        let ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT);

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: pixel_bytes_len as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let scanlines = GetDIBits(
            mem_dc,
            bmp,
            0,
            height,
            bgra.as_mut_ptr().cast(),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if ok == 0 || scanlines == 0 {
            return Err(format!(
                "PrintWindow/GetDIBits failed (ok={ok}, scanlines={scanlines})"
            ));
        }
    }

    // Count non-black pixels for diagnostic verification.
    let non_black = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
        .count();

    // Write standard 54-byte BMP header + top-down 32-bit BGRA payload.
    let file_size = (54 + bgra.len()) as u32;
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&(-h).to_le_bytes()); // top-down
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(bgra.len() as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&bgra);

    std::fs::write(out_path, out).map_err(|e| e.to_string())?;
    Ok((width, height, non_black))
}

/// Reference-counted Windows display sleep prevention (replaces UWP `DisplayRequestTracker`).
#[derive(Default)]
pub struct DisplayKeepAwake {
    active_count: AtomicUsize,
}

impl DisplayKeepAwake {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active_count: AtomicUsize::new(0),
        }
    }

    pub fn acquire(&self) {
        let prev = self.active_count.fetch_add(1, Ordering::AcqRel);
        if prev == 0 {
            // SAFETY: Thread-safe Win32 execution state hint.
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
            }
        }
    }

    pub fn release(&self) {
        let mut current = self.active_count.load(Ordering::Acquire);
        while current > 0 {
            match self.active_count.compare_exchange_weak(
                current,
                current - 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    if current == 1 {
                        // SAFETY: Clears continuous display-required hint when last holder releases.
                        unsafe {
                            SetThreadExecutionState(ES_CONTINUOUS);
                        }
                    }
                    return;
                }
                Err(actual) => current = actual,
            }
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active_count.load(Ordering::Acquire) > 0
    }
}

impl Drop for DisplayKeepAwake {
    fn drop(&mut self) {
        if self.active_count.swap(0, Ordering::AcqRel) > 0 {
            // SAFETY: Ensure OS sleep prevention is never leaked on shutdown.
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }
}

// ---- Zero-dependency Windows GDI+ Thumbnail Downscaler -----------------------------------------

mod gdiplus_thumb {
    use super::*;
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::OnceLock;

    const PIXEL_FORMAT_24BPP_RGB: i32 = 0x0002_1808;
    const INTERPOLATION_HIGH_QUALITY_BICUBIC: i32 = 7;
    const PIXEL_OFFSET_HIGH_QUALITY: i32 = 2;
    const ENCODER_PARAM_VALUE_TYPE_LONG: u32 = 4;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // Standard Windows GDI+ built-in JPEG encoder CLSID `{557CF401-1A04-11D3-9A73-0000F81EF32E}`.
    const CLSID_JPEG_ENCODER: Guid = Guid {
        data1: 0x557C_F401,
        data2: 0x1A04,
        data3: 0x11D3,
        data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E],
    };

    // Standard GDI+ `EncoderQuality` GUID `{1D5BE4B5-FA4A-452D-9CDD-5DB35105E7EB}`.
    const GUID_ENCODER_QUALITY: Guid = Guid {
        data1: 0x1D5B_E4B5,
        data2: 0xFA4A,
        data3: 0x452D,
        data4: [0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB],
    };

    #[repr(C)]
    struct GdiplusStartupInput {
        gdiplus_version: u32,
        debug_event_callback: *const c_void,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[repr(C)]
    struct EncoderParameter {
        guid: Guid,
        number_of_values: u32,
        value_type: u32,
        value: *const c_void,
    }

    #[repr(C)]
    struct EncoderParameters {
        count: u32,
        parameter: [EncoderParameter; 1],
    }

    type FnStartup =
        unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32;
    type FnLoadImageFromFile = unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32;
    type FnGetImageDim = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type FnCreateBitmapFromScan0 =
        unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut *mut c_void) -> i32;
    type FnGetImageGraphicsContext =
        unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    type FnSetGraphicsMode = unsafe extern "system" fn(*mut c_void, i32) -> i32;
    type FnDrawImageRectI =
        unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32, i32, i32) -> i32;
    type FnSaveImageToFile = unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        *const Guid,
        *const EncoderParameters,
    ) -> i32;
    type FnDeleteObj = unsafe extern "system" fn(*mut c_void) -> i32;

    struct GdiplusApi {
        load_image: FnLoadImageFromFile,
        get_width: FnGetImageDim,
        get_height: FnGetImageDim,
        create_bitmap: FnCreateBitmapFromScan0,
        get_graphics: FnGetImageGraphicsContext,
        set_interp: FnSetGraphicsMode,
        set_pixel_offset: FnSetGraphicsMode,
        draw_image_rect: FnDrawImageRectI,
        save_image: FnSaveImageToFile,
        delete_graphics: FnDeleteObj,
        dispose_image: FnDeleteObj,
    }

    // SAFETY: Function pointers loaded from System32 `gdiplus.dll` remain valid for process lifetime
    // and GDI+ flat C API allows concurrent calls on distinct per-thread image/graphics handles.
    unsafe impl Send for GdiplusApi {}
    unsafe impl Sync for GdiplusApi {}

    static GDIPLUS: OnceLock<Result<GdiplusApi, String>> = OnceLock::new();

    unsafe fn resolve_sym<T: Copy>(
        module: windows_sys::Win32::Foundation::HMODULE,
        name: &[u8],
    ) -> Result<T, String> {
        // SAFETY: `module` is a valid loaded DLL handle and `name` is NUL-terminated ASCII.
        let proc = unsafe { GetProcAddress(module, name.as_ptr()) }
            .ok_or_else(|| format!("missing gdiplus symbol {}", String::from_utf8_lossy(name)))?;
        // SAFETY: Caller specifies the exact extern "system" signature matching GDI+ ABI.
        Ok(unsafe { std::mem::transmute_copy::<_, T>(&proc) })
    }

    fn api() -> Result<&'static GdiplusApi, String> {
        GDIPLUS
            .get_or_init(|| {
                let dll_name = wide_null("gdiplus.dll");
                // SAFETY: `LOAD_LIBRARY_SEARCH_SYSTEM32` restricts loading strictly to System32,
                // eliminating CWD DLL-hijacking. Kept loaded for process lifetime.
                let module = unsafe {
                    LoadLibraryExW(
                        dll_name.as_ptr(),
                        std::ptr::null_mut(),
                        LOAD_LIBRARY_SEARCH_SYSTEM32,
                    )
                };
                if module.is_null() {
                    return Err("LoadLibraryExW(gdiplus.dll) failed".to_owned());
                }
                // SAFETY: All symbols match documented `gdiplusflat.h` Win32 ABI.
                unsafe {
                    let startup: FnStartup = resolve_sym(module, b"GdiplusStartup\0")?;
                    let mut token: usize = 0;
                    let input = GdiplusStartupInput {
                        gdiplus_version: 1,
                        debug_event_callback: std::ptr::null(),
                        suppress_background_thread: 0,
                        suppress_external_codecs: 0,
                    };
                    let status = startup(&mut token, &input, std::ptr::null_mut());
                    if status != 0 {
                        return Err(format!("GdiplusStartup failed with status {status}"));
                    }
                    Ok(GdiplusApi {
                        load_image: resolve_sym(module, b"GdipLoadImageFromFile\0")?,
                        get_width: resolve_sym(module, b"GdipGetImageWidth\0")?,
                        get_height: resolve_sym(module, b"GdipGetImageHeight\0")?,
                        create_bitmap: resolve_sym(module, b"GdipCreateBitmapFromScan0\0")?,
                        get_graphics: resolve_sym(module, b"GdipGetImageGraphicsContext\0")?,
                        set_interp: resolve_sym(module, b"GdipSetInterpolationMode\0")?,
                        set_pixel_offset: resolve_sym(module, b"GdipSetPixelOffsetMode\0")?,
                        draw_image_rect: resolve_sym(module, b"GdipDrawImageRectI\0")?,
                        save_image: resolve_sym(module, b"GdipSaveImageToFile\0")?,
                        delete_graphics: resolve_sym(module, b"GdipDeleteGraphics\0")?,
                        dispose_image: resolve_sym(module, b"GdipDisposeImage\0")?,
                    })
                }
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    struct ImageGuard<'a> {
        api: &'a GdiplusApi,
        ptr: *mut c_void,
    }
    impl Drop for ImageGuard<'_> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` is a valid GDI+ image handle owned by this guard.
                unsafe {
                    let _ = (self.api.dispose_image)(self.ptr);
                }
            }
        }
    }

    struct GraphicsGuard<'a> {
        api: &'a GdiplusApi,
        ptr: *mut c_void,
    }
    impl Drop for GraphicsGuard<'_> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` is a valid GDI+ graphics handle owned by this guard.
                unsafe {
                    let _ = (self.api.delete_graphics)(self.ptr);
                }
            }
        }
    }

    /// Downscale an image file to at most `max_width` pixels (preserving aspect ratio) and save
    /// as a compact JPEG using System32 `gdiplus.dll`. Supports `src_path == dst_path` atomically.
    pub fn downscale_image_to_jpeg(
        src_path: &Path,
        dst_path: &Path,
        max_width: u32,
        quality: u32,
    ) -> Result<(u32, u32), String> {
        let api = api()?;
        let same_path = src_path == dst_path;
        let write_path = if same_path {
            let mut tmp = dst_path.as_os_str().to_os_string();
            tmp.push(".ds.jpg");
            std::path::PathBuf::from(tmp)
        } else {
            dst_path.to_path_buf()
        };

        let dims = {
            let src_w = wide_null(&src_path.to_string_lossy());
            let mut src_ptr: *mut c_void = std::ptr::null_mut();
            // SAFETY: Valid NUL-terminated UTF-16 path and output handle pointer.
            let st = unsafe { (api.load_image)(src_w.as_ptr(), &mut src_ptr) };
            if st != 0 || src_ptr.is_null() {
                return Err(format!("GdipLoadImageFromFile failed (status={st})"));
            }
            let src_guard = ImageGuard { api, ptr: src_ptr };

            let (mut orig_w, mut orig_h) = (0u32, 0u32);
            // SAFETY: `src_guard.ptr` is a valid GDI+ image.
            unsafe {
                let _ = (api.get_width)(src_guard.ptr, &mut orig_w);
                let _ = (api.get_height)(src_guard.ptr, &mut orig_h);
            }
            if orig_w == 0 || orig_h == 0 {
                return Err("source image has zero dimensions".to_owned());
            }
            if orig_w <= max_width && same_path {
                return Ok((orig_w, orig_h));
            }
            let target_w = orig_w.min(max_width).max(1);
            let target_h = ((u64::from(orig_h) * u64::from(target_w) + u64::from(orig_w) / 2)
                / u64::from(orig_w))
            .max(1) as u32;

            let mut dst_ptr: *mut c_void = std::ptr::null_mut();
            // SAFETY: Creates an owned 24bpp RGB offscreen bitmap with valid positive dimensions.
            let st = unsafe {
                (api.create_bitmap)(
                    target_w as i32,
                    target_h as i32,
                    0,
                    PIXEL_FORMAT_24BPP_RGB,
                    std::ptr::null_mut(),
                    &mut dst_ptr,
                )
            };
            if st != 0 || dst_ptr.is_null() {
                return Err(format!("GdipCreateBitmapFromScan0 failed (status={st})"));
            }
            let dst_guard = ImageGuard { api, ptr: dst_ptr };

            let mut gfx_ptr: *mut c_void = std::ptr::null_mut();
            // SAFETY: `dst_guard.ptr` is a valid GDI+ bitmap.
            let st = unsafe { (api.get_graphics)(dst_guard.ptr, &mut gfx_ptr) };
            if st != 0 || gfx_ptr.is_null() {
                return Err(format!("GdipGetImageGraphicsContext failed (status={st})"));
            }
            let gfx_guard = GraphicsGuard { api, ptr: gfx_ptr };

            // SAFETY: High-quality bicubic resample onto `dst_guard.ptr`.
            let st = unsafe {
                let _ = (api.set_interp)(gfx_guard.ptr, INTERPOLATION_HIGH_QUALITY_BICUBIC);
                let _ = (api.set_pixel_offset)(gfx_guard.ptr, PIXEL_OFFSET_HIGH_QUALITY);
                (api.draw_image_rect)(
                    gfx_guard.ptr,
                    src_guard.ptr,
                    0,
                    0,
                    target_w as i32,
                    target_h as i32,
                )
            };
            drop(gfx_guard);
            if st != 0 {
                return Err(format!("GdipDrawImageRectI failed (status={st})"));
            }

            let dst_w = wide_null(&write_path.to_string_lossy());
            let q = quality.clamp(1, 100);
            let params = EncoderParameters {
                count: 1,
                parameter: [EncoderParameter {
                    guid: GUID_ENCODER_QUALITY,
                    number_of_values: 1,
                    value_type: ENCODER_PARAM_VALUE_TYPE_LONG,
                    value: (&raw const q).cast::<c_void>(),
                }],
            };
            // SAFETY: Valid bitmap, UTF-16 destination path, JPEG encoder CLSID, and quality param.
            let st = unsafe {
                (api.save_image)(dst_guard.ptr, dst_w.as_ptr(), &CLSID_JPEG_ENCODER, &params)
            };
            if st != 0 {
                return Err(format!("GdipSaveImageToFile failed (status={st})"));
            }
            (target_w, target_h)
        };

        // Both GDI+ image handles are disposed above so Windows unlocks `src_path` cleanly.
        if same_path && std::fs::rename(&write_path, dst_path).is_err() {
            let _ = std::fs::remove_file(dst_path);
            std::fs::rename(&write_path, dst_path).map_err(|e| {
                let _ = std::fs::remove_file(&write_path);
                e.to_string()
            })?;
        }
        Ok(dims)
    }

    /// Query image dimensions via GDI+ (used by tests).
    #[cfg(test)]
    pub fn image_dimensions(path: &Path) -> Result<(u32, u32), String> {
        let api = api()?;
        let w = wide_null(&path.to_string_lossy());
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let st = unsafe { (api.load_image)(w.as_ptr(), &mut ptr) };
        if st != 0 || ptr.is_null() {
            return Err(format!("GdipLoadImageFromFile failed (status={st})"));
        }
        let guard = ImageGuard { api, ptr };
        let (mut iw, mut ih) = (0u32, 0u32);
        unsafe {
            let _ = (api.get_width)(guard.ptr, &mut iw);
            let _ = (api.get_height)(guard.ptr, &mut ih);
        }
        Ok((iw, ih))
    }
}

pub use gdiplus_thumb::downscale_image_to_jpeg;

#[cfg(test)]
mod tests {
    use super::*;

    fn make_msg(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> MSG {
        MSG {
            hwnd: hwnd as HWND,
            message,
            wParam: wparam,
            lParam: lparam,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        }
    }

    #[test]
    fn classify_win32_msg_maps_media_keys_power_display_and_pointer_events() {
        let main_hwnd: isize = 0x1234;
        let other_hwnd: isize = 0x5678;

        assert_eq!(
            unsafe { classify_win32_msg(std::ptr::null(), main_hwnd) },
            None
        );

        let cases = [
            (
                APPCOMMAND_MEDIA_PLAY_PAUSE,
                NativeSystemEvent::MediaPlayPause,
            ),
            (APPCOMMAND_MEDIA_PLAY, NativeSystemEvent::MediaPlay),
            (APPCOMMAND_MEDIA_PAUSE, NativeSystemEvent::MediaPause),
            (APPCOMMAND_MEDIA_STOP, NativeSystemEvent::MediaStop),
            (APPCOMMAND_MEDIA_NEXTTRACK, NativeSystemEvent::MediaNext),
            (
                APPCOMMAND_MEDIA_PREVIOUSTRACK,
                NativeSystemEvent::MediaPrevious,
            ),
            (APPCOMMAND_VOLUME_MUTE, NativeSystemEvent::VolumeMute),
            (APPCOMMAND_VOLUME_UP, NativeSystemEvent::VolumeUp),
            (APPCOMMAND_VOLUME_DOWN, NativeSystemEvent::VolumeDown),
        ];
        for (cmd, expected) in cases {
            let m = make_msg(
                other_hwnd,
                WM_APPCOMMAND,
                0,
                ((cmd as isize) << 16) | 0x8000,
            );
            let ev = unsafe { classify_win32_msg((&raw const m).cast(), main_hwnd) };
            assert_eq!(ev, Some(expected));
        }

        let suspend = make_msg(main_hwnd, WM_POWERBROADCAST, PBT_APMSUSPEND as usize, 0);
        assert_eq!(
            unsafe { classify_win32_msg((&raw const suspend).cast(), main_hwnd) },
            Some(NativeSystemEvent::SystemSuspending)
        );
        let disp = make_msg(main_hwnd, WM_DISPLAYCHANGE, 32, 0);
        assert_eq!(
            unsafe { classify_win32_msg((&raw const disp).cast(), main_hwnd) },
            Some(NativeSystemEvent::DisplayChanged)
        );

        let wake_main = make_msg(main_hwnd, WM_MOUSEMOVE, 0, (420 << 16) | 640);
        let wake_other = make_msg(other_hwnd, WM_MOUSEMOVE, 0, 0);
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wake_main).cast(), main_hwnd) },
            Some(NativeSystemEvent::WakeOverlay(640, 420))
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wake_other).cast(), main_hwnd) },
            None
        );

        let click = make_msg(main_hwnd, WM_LBUTTONDOWN, 0, 0);
        let dbl = make_msg(main_hwnd, WM_LBUTTONDBLCLK, 0, 0);
        let rclick = make_msg(main_hwnd, WM_RBUTTONUP, 0, (180 << 16) | 320);
        let wheel_up = make_msg(main_hwnd, WM_MOUSEWHEEL, (120u16 as usize) << 16, 0);
        let wheel_down = make_msg(
            main_hwnd,
            WM_MOUSEWHEEL,
            ((-120i16) as u16 as usize) << 16,
            0,
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const click).cast(), main_hwnd) },
            Some(NativeSystemEvent::VideoClick)
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const dbl).cast(), main_hwnd) },
            Some(NativeSystemEvent::VideoDoubleClick)
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const rclick).cast(), main_hwnd) },
            Some(NativeSystemEvent::VideoRightClick(320, 180))
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wheel_up).cast(), main_hwnd) },
            Some(NativeSystemEvent::WheelVolume(5))
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wheel_down).cast(), main_hwnd) },
            Some(NativeSystemEvent::WheelVolume(-5))
        );
    }

    #[test]
    fn gdiplus_downscale_image_to_jpeg_resizes_1080p_to_480w_in_place() {
        let tmp =
            std::env::temp_dir().join(format!("cineveil_thumb_test_{}.bmp", std::process::id()));
        let out_jpg =
            std::env::temp_dir().join(format!("cineveil_thumb_test_{}.jpg", std::process::id()));
        let (w, h): (i32, i32) = (1920, 1080);
        let pixel_len = (w as usize) * (h as usize) * 4;
        let file_size = (54 + pixel_len) as u32;
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&w.to_le_bytes());
        bmp.extend_from_slice(&(-h).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(pixel_len as u32).to_le_bytes());
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.resize(file_size as usize, 0x48);
        std::fs::write(&tmp, &bmp).unwrap();

        let dims = downscale_image_to_jpeg(&tmp, &out_jpg, 480, 82).unwrap();
        assert_eq!(dims, (480, 270));
        let bytes = std::fs::read(&out_jpg).unwrap();
        assert!(bytes.len() > 100 && bytes.len() < 40_000);
        assert_eq!(&bytes[..2], &[0xFF, 0xD8]); // valid JPEG SOI marker
        assert_eq!(
            gdiplus_thumb::image_dimensions(&out_jpg).unwrap(),
            (480, 270)
        );

        // Verify in-place downscale also works cleanly (src == dst)
        let dims2 = downscale_image_to_jpeg(&out_jpg, &out_jpg, 320, 80).unwrap();
        assert_eq!(dims2, (320, 180));
        assert_eq!(
            gdiplus_thumb::image_dimensions(&out_jpg).unwrap(),
            (320, 180)
        );

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&out_jpg);
    }

    #[test]
    fn display_keep_awake_is_refcounted_and_safe_on_over_release() {
        let guard = DisplayKeepAwake::new();
        assert!(!guard.is_active());
        guard.release();
        assert!(!guard.is_active());

        guard.acquire();
        guard.acquire();
        assert!(guard.is_active());

        guard.release();
        assert!(guard.is_active());

        guard.release();
        assert!(!guard.is_active());
    }
}
