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
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_HWNDPARENT,
    GetClientRect, GetWindowRect, HWND_BOTTOM, HWND_TOP, MSG, PBT_APMSUSPEND, PW_RENDERFULLCONTENT,
    RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WM_APPCOMMAND, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_RBUTTONUP, WNDCLASSW, WS_CHILD,
    WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY, WS_VISIBLE,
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
    WakeOverlay,
    VideoClick,
    VideoDoubleClick,
    VideoRightClick,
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
        WM_MOUSEMOVE if target_is_main => Some(NativeSystemEvent::WakeOverlay),
        WM_LBUTTONDOWN if target_is_main => Some(NativeSystemEvent::VideoClick),
        WM_LBUTTONDBLCLK if target_is_main => Some(NativeSystemEvent::VideoDoubleClick),
        WM_RBUTTONUP if target_is_main => Some(NativeSystemEvent::VideoRightClick),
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
        SetWindowPos(
            overlay_hwnd as HWND,
            HWND_TOP,
            tl.x,
            tl.y,
            w,
            h,
            SWP_NOACTIVATE,
        );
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

        let wake_main = make_msg(main_hwnd, WM_MOUSEMOVE, 0, 0);
        let wake_other = make_msg(other_hwnd, WM_MOUSEMOVE, 0, 0);
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wake_main).cast(), main_hwnd) },
            Some(NativeSystemEvent::WakeOverlay)
        );
        assert_eq!(
            unsafe { classify_win32_msg((&raw const wake_other).cast(), main_hwnd) },
            None
        );

        let click = make_msg(main_hwnd, WM_LBUTTONDOWN, 0, 0);
        let dbl = make_msg(main_hwnd, WM_LBUTTONDBLCLK, 0, 0);
        let rclick = make_msg(main_hwnd, WM_RBUTTONUP, 0, 0);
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
            Some(NativeSystemEvent::VideoRightClick)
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
