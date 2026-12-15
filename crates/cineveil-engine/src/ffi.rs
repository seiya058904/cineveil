//! Narrow, audited dynamic FFI boundary for `libmpv-2.dll`.
//!
//! All `unsafe` interactions with `libmpv` live strictly inside this module.
//! Every pointer dereference and FFI call documents its safety preconditions.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use libloading::Library;

/// Opaque libmpv client context handle (`struct mpv_handle`).
#[repr(C)]
pub struct MpvHandle {
    _private: [u8; 0],
}

/// Matches `enum mpv_format` in `mpv/client.h` (API v2.7).
pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;

/// Matches `enum mpv_event_id` in `mpv/client.h` (API v2.7).
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub const MPV_EVENT_AUDIO_RECONFIG: c_int = 18;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_EVENT_QUEUE_OVERFLOW: c_int = 24;

/// Matches `enum mpv_end_file_reason` in `mpv/client.h`.
pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub const MPV_END_FILE_REASON_REDIRECT: c_int = 5;

/// Matches `struct mpv_event` in `mpv/client.h`.
#[repr(C)]
pub struct MpvEventRaw {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

/// Matches `struct mpv_event_property` in `mpv/client.h`.
#[repr(C)]
pub struct MpvEventPropertyRaw {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

/// Matches `struct mpv_event_end_file` in `mpv/client.h`.
#[repr(C)]
pub struct MpvEventEndFileRaw {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

/// Matches `struct mpv_event_start_file` in `mpv/client.h`.
#[repr(C)]
pub struct MpvEventStartFileRaw {
    pub playlist_entry_id: i64,
}

/// Matches `struct mpv_event_log_message` in `mpv/client.h`.
#[repr(C)]
pub struct MpvEventLogMessageRaw {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

type FnClientApiVersion = unsafe extern "C" fn() -> c_ulong;
type FnErrorString = unsafe extern "C" fn(error: c_int) -> *const c_char;
type FnFree = unsafe extern "C" fn(data: *mut c_void);
type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnInitialize = unsafe extern "C" fn(ctx: *mut MpvHandle) -> c_int;
type FnTerminateDestroy = unsafe extern "C" fn(ctx: *mut MpvHandle);
type FnSetOption = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int;
type FnSetOptionString =
    unsafe extern "C" fn(ctx: *mut MpvHandle, name: *const c_char, data: *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(ctx: *mut MpvHandle, args: *const *const c_char) -> c_int;
type FnCommandAsync = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    reply_userdata: u64,
    args: *const *const c_char,
) -> c_int;
type FnSetProperty = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int;
type FnSetPropertyString =
    unsafe extern "C" fn(ctx: *mut MpvHandle, name: *const c_char, data: *const c_char) -> c_int;
type FnGetProperty = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
) -> c_int;
type FnGetPropertyString =
    unsafe extern "C" fn(ctx: *mut MpvHandle, name: *const c_char) -> *mut c_char;
type FnObserveProperty = unsafe extern "C" fn(
    ctx: *mut MpvHandle,
    reply_userdata: u64,
    name: *const c_char,
    format: c_int,
) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(ctx: *mut MpvHandle, timeout: c_double) -> *mut MpvEventRaw;
type FnWakeup = unsafe extern "C" fn(ctx: *mut MpvHandle);
type FnRequestLogMessages =
    unsafe extern "C" fn(ctx: *mut MpvHandle, min_level: *const c_char) -> c_int;

/// Dynamically loaded function table for `libmpv-2.dll`.
///
/// The underlying `Library` is kept alive inside an `Arc` so function pointers
/// remain valid for the entire lifetime of any `MpvContext` referencing them.
pub struct LibMpvApi {
    _lib: Library,
    loaded_path: PathBuf,
    client_api_version: FnClientApiVersion,
    error_string: FnErrorString,
    free: FnFree,
    create: FnCreate,
    initialize: FnInitialize,
    terminate_destroy: FnTerminateDestroy,
    set_option: FnSetOption,
    set_option_string: FnSetOptionString,
    command: FnCommand,
    command_async: FnCommandAsync,
    set_property: FnSetProperty,
    set_property_string: FnSetPropertyString,
    get_property: FnGetProperty,
    get_property_string: FnGetPropertyString,
    observe_property: FnObserveProperty,
    wait_event: FnWaitEvent,
    wakeup: FnWakeup,
    request_log_messages: FnRequestLogMessages,
}

// SAFETY: libmpv exports thread-safe C function pointers backed by a process-loaded DLL
// held alive by `Library`. Handle-specific threading rules are enforced by `MpvContext`.
unsafe impl Send for LibMpvApi {}
unsafe impl Sync for LibMpvApi {}

#[derive(Debug, thiserror::Error)]
pub enum FfiError {
    #[error("failed to locate or load libmpv-2.dll (searched: {searched}): {reason}")]
    LibraryLoad { searched: String, reason: String },
    #[error("required symbol `{symbol}` missing in libmpv: {reason}")]
    MissingSymbol {
        symbol: &'static str,
        reason: String,
    },
    #[error("string contains interior NUL byte")]
    InteriorNul,
    #[error("mpv_create returned null")]
    CreateFailed,
    #[error("libmpv error ({code}): {message}")]
    Mpv { code: i32, message: String },
}

impl LibMpvApi {
    /// Build the ordered, CWD-safe discovery list for `libmpv-2.dll`:
    /// 1. Explicit path argument (if provided)
    /// 2. `CINEVEIL_LIBMPV_PATH` environment variable
    /// 3. Executable directory (`<exe_dir>/libmpv-2.dll`, `<exe_dir>/runtime/libmpv-2.dll`)
    /// 4. Development workspace vendor folder anchored strictly to `<exe_dir>` ancestors
    ///    containing `Cargo.toml` (`<workspace>/vendor/libmpv/libmpv-2.dll`)
    ///
    /// Untrusted `current_dir()` and bare `"libmpv-2.dll"` lookups are intentionally excluded
    /// to prevent Windows DLL search-order hijacking when opening media from Downloads/temp dirs.
    pub(crate) fn discover_candidates(explicit_path: Option<&Path>) -> Vec<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(path) = explicit_path {
            candidates.push(path.to_path_buf());
            return candidates;
        }
        if let Ok(env_path) = std::env::var("CINEVEIL_LIBMPV_PATH")
            && !env_path.trim().is_empty()
        {
            candidates.push(PathBuf::from(env_path));
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            candidates.push(exe_dir.join("libmpv-2.dll"));
            candidates.push(exe_dir.join("runtime").join("libmpv-2.dll"));
            for ancestor in exe_dir.ancestors().take(6) {
                if ancestor.join("Cargo.toml").is_file() {
                    candidates.push(ancestor.join("vendor").join("libmpv").join("libmpv-2.dll"));
                }
            }
        }
        candidates
    }

    /// Locate and load `libmpv-2.dll` using CWD-safe path discovery.
    pub fn load(explicit_path: Option<&Path>) -> Result<Arc<Self>, FfiError> {
        let candidates = Self::discover_candidates(explicit_path);
        let mut last_err = String::from("no candidate found");
        let mut searched_list = Vec::with_capacity(candidates.len());

        for candidate in candidates {
            searched_list.push(candidate.display().to_string());
            if !candidate.is_absolute() || !candidate.is_file() {
                continue;
            }
            // SAFETY: Loading an audited shared library from an absolute, executable-anchored
            // or explicitly configured path; every symbol is individually validated below
            // against `mpv/client.h` v2.7 ABI.
            match unsafe { Library::new(&candidate) } {
                Ok(lib) => return Self::bind_symbols(lib, candidate),
                Err(err) => {
                    last_err = err.to_string();
                }
            }
        }

        Err(FfiError::LibraryLoad {
            searched: searched_list.join("; "),
            reason: last_err,
        })
    }

    fn bind_symbols(lib: Library, loaded_path: PathBuf) -> Result<Arc<Self>, FfiError> {
        macro_rules! load_sym {
            ($name:literal, $ty:ty) => {{
                // SAFETY: The symbol name and C ABI signature match `mpv/client.h` v2.7.
                // The resulting raw function pointer is only called while `_lib` remains alive
                // inside the same `Arc<LibMpvApi>`.
                let sym =
                    unsafe { lib.get::<$ty>($name) }.map_err(|e| FfiError::MissingSymbol {
                        symbol: std::str::from_utf8($name).unwrap_or("<symbol>"),
                        reason: e.to_string(),
                    })?;
                *sym
            }};
        }

        let api = Self {
            client_api_version: load_sym!(b"mpv_client_api_version\0", FnClientApiVersion),
            error_string: load_sym!(b"mpv_error_string\0", FnErrorString),
            free: load_sym!(b"mpv_free\0", FnFree),
            create: load_sym!(b"mpv_create\0", FnCreate),
            initialize: load_sym!(b"mpv_initialize\0", FnInitialize),
            terminate_destroy: load_sym!(b"mpv_terminate_destroy\0", FnTerminateDestroy),
            set_option: load_sym!(b"mpv_set_option\0", FnSetOption),
            set_option_string: load_sym!(b"mpv_set_option_string\0", FnSetOptionString),
            command: load_sym!(b"mpv_command\0", FnCommand),
            command_async: load_sym!(b"mpv_command_async\0", FnCommandAsync),
            set_property: load_sym!(b"mpv_set_property\0", FnSetProperty),
            set_property_string: load_sym!(b"mpv_set_property_string\0", FnSetPropertyString),
            get_property: load_sym!(b"mpv_get_property\0", FnGetProperty),
            get_property_string: load_sym!(b"mpv_get_property_string\0", FnGetPropertyString),
            observe_property: load_sym!(b"mpv_observe_property\0", FnObserveProperty),
            wait_event: load_sym!(b"mpv_wait_event\0", FnWaitEvent),
            wakeup: load_sym!(b"mpv_wakeup\0", FnWakeup),
            request_log_messages: load_sym!(b"mpv_request_log_messages\0", FnRequestLogMessages),
            _lib: lib,
            loaded_path,
        };

        Ok(Arc::new(api))
    }

    #[must_use]
    pub fn loaded_path(&self) -> &Path {
        &self.loaded_path
    }

    #[must_use]
    pub fn client_api_version(&self) -> (u16, u16) {
        // SAFETY: `mpv_client_api_version` is stateless and thread-safe.
        let v = unsafe { (self.client_api_version)() };
        let major = ((v >> 16) & 0xFFFF) as u16;
        let minor = (v & 0xFFFF) as u16;
        (major, minor)
    }

    #[must_use]
    pub fn error_string(&self, code: c_int) -> String {
        // SAFETY: `mpv_error_string` returns a static NUL-terminated UTF-8 string.
        let ptr = unsafe { (self.error_string)(code) };
        if ptr.is_null() {
            return format!("unknown error {code}");
        }
        // SAFETY: Non-null static C string from libmpv.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn check(&self, code: c_int) -> Result<(), FfiError> {
        if code >= 0 {
            Ok(())
        } else {
            Err(FfiError::Mpv {
                code,
                message: self.error_string(code),
            })
        }
    }
}

/// Safe owned handle wrapping a single `mpv_handle*` and its loaded `LibMpvApi`.
///
/// Destroyed cleanly via `mpv_terminate_destroy` on `Drop`.
pub struct MpvContext {
    api: Arc<LibMpvApi>,
    handle: *mut MpvHandle,
}

// SAFETY: `mpv_handle` supports concurrent command/property/wakeup calls across threads
// as long as `mpv_wait_event` is called by at most one thread at a time (enforced by caller).
unsafe impl Send for MpvContext {}
unsafe impl Sync for MpvContext {}

impl MpvContext {
    pub fn create(api: Arc<LibMpvApi>) -> Result<Self, FfiError> {
        // SAFETY: `mpv_create` takes no arguments and returns a new owned handle or NULL.
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err(FfiError::CreateFailed);
        }
        Ok(Self { api, handle })
    }

    #[must_use]
    pub fn api(&self) -> &LibMpvApi {
        &self.api
    }

    pub fn initialize(&self) -> Result<(), FfiError> {
        // SAFETY: `self.handle` is valid and non-null.
        let rc = unsafe { (self.api.initialize)(self.handle) };
        self.api.check(rc)
    }

    pub fn set_option_string(&self, name: &str, value: &str) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        let c_val = CString::new(value).map_err(|_| FfiError::InteriorNul)?;
        self.set_option_cstr(&c_name, &c_val)
    }

    pub fn set_option_cstr(&self, name: &CStr, value: &CStr) -> Result<(), FfiError> {
        // SAFETY: Both C strings are valid NUL-terminated pointers for the duration of the call.
        let rc =
            unsafe { (self.api.set_option_string)(self.handle, name.as_ptr(), value.as_ptr()) };
        self.api.check(rc)
    }

    pub fn set_option_i64(&self, name: &str, value: i64) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.set_option_i64_cstr(&c_name, value)
    }

    pub fn set_option_i64_cstr(&self, name: &CStr, mut value: i64) -> Result<(), FfiError> {
        // SAFETY: `&mut value` points to valid `i64` matching `MPV_FORMAT_INT64`.
        let rc = unsafe {
            (self.api.set_option)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut value as *mut i64).cast::<c_void>(),
            )
        };
        self.api.check(rc)
    }

    pub fn request_log_messages(&self, min_level: &str) -> Result<(), FfiError> {
        let c_level = CString::new(min_level).map_err(|_| FfiError::InteriorNul)?;
        // SAFETY: Valid NUL-terminated string pointer and handle.
        let rc = unsafe { (self.api.request_log_messages)(self.handle, c_level.as_ptr()) };
        self.api.check(rc)
    }

    pub fn command(&self, args: &[&str]) -> Result<(), FfiError> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|_| FfiError::InteriorNul))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: `ptrs` is a NULL-terminated array of valid C strings kept alive by `c_args`.
        let rc = unsafe { (self.api.command)(self.handle, ptrs.as_ptr()) };
        self.api.check(rc)
    }

    pub fn command_async(&self, reply_userdata: u64, args: &[&str]) -> Result<(), FfiError> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|_| FfiError::InteriorNul))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        // SAFETY: `ptrs` is copied synchronously by `mpv_command_async` before return.
        let rc = unsafe { (self.api.command_async)(self.handle, reply_userdata, ptrs.as_ptr()) };
        self.api.check(rc)
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        let c_val = CString::new(value).map_err(|_| FfiError::InteriorNul)?;
        self.set_property_cstr(&c_name, &c_val)
    }

    pub fn set_property_cstr(&self, name: &CStr, value: &CStr) -> Result<(), FfiError> {
        // SAFETY: Valid NUL-terminated pointers for the duration of the call.
        let rc =
            unsafe { (self.api.set_property_string)(self.handle, name.as_ptr(), value.as_ptr()) };
        self.api.check(rc)
    }

    pub fn set_property_bool(&self, name: &str, value: bool) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.set_property_bool_cstr(&c_name, value)
    }

    pub fn set_property_bool_cstr(&self, name: &CStr, value: bool) -> Result<(), FfiError> {
        let mut flag: c_int = i32::from(value);
        // SAFETY: `&mut flag` matches `MPV_FORMAT_FLAG` (`c_int`).
        let rc = unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut flag as *mut c_int).cast::<c_void>(),
            )
        };
        self.api.check(rc)
    }

    pub fn set_property_f64(&self, name: &str, value: f64) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.set_property_f64_cstr(&c_name, value)
    }

    pub fn set_property_f64_cstr(&self, name: &CStr, mut value: f64) -> Result<(), FfiError> {
        // SAFETY: `&mut value` matches `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut value as *mut f64).cast::<c_void>(),
            )
        };
        self.api.check(rc)
    }

    pub fn set_property_i64(&self, name: &str, value: i64) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.set_property_i64_cstr(&c_name, value)
    }

    pub fn set_property_i64_cstr(&self, name: &CStr, mut value: i64) -> Result<(), FfiError> {
        // SAFETY: `&mut value` matches `MPV_FORMAT_INT64`.
        let rc = unsafe {
            (self.api.set_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut value as *mut i64).cast::<c_void>(),
            )
        };
        self.api.check(rc)
    }

    pub fn get_property_string(&self, name: &str) -> Result<String, FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.get_property_string_cstr(&c_name)
    }

    pub fn get_property_string_cstr(&self, name: &CStr) -> Result<String, FfiError> {
        // SAFETY: Returns newly allocated mpv string or NULL; freed unconditionally via `mpv_free`.
        let ptr = unsafe { (self.api.get_property_string)(self.handle, name.as_ptr()) };
        if ptr.is_null() {
            return Err(FfiError::Mpv {
                code: -10,
                message: format!("property `{}` unavailable", name.to_string_lossy()),
            });
        }
        // SAFETY: Non-null NUL-terminated UTF-8 pointer owned until `mpv_free`.
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: `ptr` was allocated by `mpv_get_property_string`.
        unsafe { (self.api.free)(ptr.cast::<c_void>()) };
        Ok(s)
    }

    pub fn get_property_f64(&self, name: &str) -> Result<f64, FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.get_property_f64_cstr(&c_name)
    }

    pub fn get_property_f64_cstr(&self, name: &CStr) -> Result<f64, FfiError> {
        let mut out: c_double = 0.0;
        // SAFETY: `&mut out` matches `MPV_FORMAT_DOUBLE`.
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut out as *mut c_double).cast::<c_void>(),
            )
        };
        self.api.check(rc)?;
        Ok(out)
    }

    pub fn get_property_i64(&self, name: &str) -> Result<i64, FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.get_property_i64_cstr(&c_name)
    }

    pub fn get_property_i64_cstr(&self, name: &CStr) -> Result<i64, FfiError> {
        let mut out: i64 = 0;
        // SAFETY: `&mut out` matches `MPV_FORMAT_INT64`.
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut out as *mut i64).cast::<c_void>(),
            )
        };
        self.api.check(rc)?;
        Ok(out)
    }

    pub fn get_property_bool(&self, name: &str) -> Result<bool, FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.get_property_bool_cstr(&c_name)
    }

    pub fn get_property_bool_cstr(&self, name: &CStr) -> Result<bool, FfiError> {
        let mut out: c_int = 0;
        // SAFETY: `&mut out` matches `MPV_FORMAT_FLAG`.
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut out as *mut c_int).cast::<c_void>(),
            )
        };
        self.api.check(rc)?;
        Ok(out != 0)
    }

    pub fn observe_property(
        &self,
        userdata: u64,
        name: &str,
        format: c_int,
    ) -> Result<(), FfiError> {
        let c_name = CString::new(name).map_err(|_| FfiError::InteriorNul)?;
        self.observe_property_cstr(userdata, &c_name, format)
    }

    pub fn observe_property_cstr(
        &self,
        userdata: u64,
        name: &CStr,
        format: c_int,
    ) -> Result<(), FfiError> {
        // SAFETY: Valid handle and NUL-terminated property name.
        let rc =
            unsafe { (self.api.observe_property)(self.handle, userdata, name.as_ptr(), format) };
        self.api.check(rc)
    }

    pub fn wakeup(&self) {
        // SAFETY: `mpv_wakeup` is explicitly thread-safe per `mpv/client.h`.
        unsafe { (self.api.wakeup)(self.handle) };
    }

    /// Wait for the next libmpv event and materialize it into a safe owned Rust enum
    /// before the next `wait_event` call invalidates libmpv's internal buffer.
    ///
    /// **Threading precondition**: Must be called by only one event-loop thread at a time.
    pub fn wait_event(&self, timeout_secs: f64) -> RawEvent {
        // SAFETY: Single-consumer event pump invariant upheld by `MpvEngine`.
        // Returned pointer is never NULL per `mpv/client.h` and remains valid until next call.
        let ev = unsafe { &*(self.api.wait_event)(self.handle, timeout_secs) };
        match ev.event_id {
            MPV_EVENT_NONE => RawEvent::None,
            MPV_EVENT_SHUTDOWN => RawEvent::Shutdown,
            MPV_EVENT_COMMAND_REPLY => RawEvent::CommandReply {
                userdata: ev.reply_userdata,
                error: ev.error,
            },
            MPV_EVENT_START_FILE => {
                let entry_id = if ev.data.is_null() {
                    0
                } else {
                    // SAFETY: `MPV_EVENT_START_FILE` data is `mpv_event_start_file*`.
                    unsafe { (*ev.data.cast::<MpvEventStartFileRaw>()).playlist_entry_id }
                };
                RawEvent::StartFile { entry_id }
            }
            MPV_EVENT_FILE_LOADED => RawEvent::FileLoaded,
            MPV_EVENT_END_FILE => {
                if ev.data.is_null() {
                    RawEvent::EndFile {
                        entry_id: 0,
                        reason: MPV_END_FILE_REASON_STOP,
                        error_code: 0,
                        error_message: String::new(),
                    }
                } else {
                    // SAFETY: `MPV_EVENT_END_FILE` data is `mpv_event_end_file*`.
                    let ef = unsafe { &*ev.data.cast::<MpvEventEndFileRaw>() };
                    let error_message = if ef.error < 0 {
                        self.api.error_string(ef.error)
                    } else {
                        String::new()
                    };
                    RawEvent::EndFile {
                        entry_id: ef.playlist_entry_id,
                        reason: ef.reason,
                        error_code: ef.error,
                        error_message,
                    }
                }
            }
            MPV_EVENT_VIDEO_RECONFIG => RawEvent::VideoReconfig,
            MPV_EVENT_AUDIO_RECONFIG => RawEvent::AudioReconfig,
            MPV_EVENT_SEEK => RawEvent::Seek,
            MPV_EVENT_PLAYBACK_RESTART => RawEvent::PlaybackRestart,
            MPV_EVENT_QUEUE_OVERFLOW => RawEvent::QueueOverflow,
            MPV_EVENT_LOG_MESSAGE => {
                if ev.data.is_null() {
                    RawEvent::None
                } else {
                    // SAFETY: `MPV_EVENT_LOG_MESSAGE` data is `mpv_event_log_message*`.
                    let lm = unsafe { &*ev.data.cast::<MpvEventLogMessageRaw>() };
                    let prefix = if lm.prefix.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(lm.prefix) }
                            .to_string_lossy()
                            .into_owned()
                    };
                    let level = if lm.level.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(lm.level) }
                            .to_string_lossy()
                            .into_owned()
                    };
                    let text = if lm.text.is_null() {
                        String::new()
                    } else {
                        unsafe { CStr::from_ptr(lm.text) }
                            .to_string_lossy()
                            .trim_end()
                            .to_owned()
                    };
                    RawEvent::LogMessage {
                        prefix,
                        level,
                        text,
                    }
                }
            }
            MPV_EVENT_PROPERTY_CHANGE => {
                if ev.data.is_null() {
                    RawEvent::None
                } else {
                    // SAFETY: `MPV_EVENT_PROPERTY_CHANGE` data is `mpv_event_property*`.
                    let prop = unsafe { &*ev.data.cast::<MpvEventPropertyRaw>() };
                    let value = if prop.data.is_null() {
                        PropertyValue::None
                    } else {
                        match prop.format {
                            // SAFETY: Each branch matches the `mpv_format` ABI contract.
                            MPV_FORMAT_FLAG => {
                                PropertyValue::Bool(unsafe { *prop.data.cast::<c_int>() != 0 })
                            }
                            MPV_FORMAT_INT64 => {
                                PropertyValue::Int(unsafe { *prop.data.cast::<i64>() })
                            }
                            MPV_FORMAT_DOUBLE => {
                                PropertyValue::Float(unsafe { *prop.data.cast::<c_double>() })
                            }
                            MPV_FORMAT_STRING => {
                                let str_ptr = unsafe { *prop.data.cast::<*const c_char>() };
                                if str_ptr.is_null() {
                                    PropertyValue::None
                                } else {
                                    PropertyValue::String(
                                        unsafe { CStr::from_ptr(str_ptr) }
                                            .to_string_lossy()
                                            .into_owned(),
                                    )
                                }
                            }
                            _ => PropertyValue::None,
                        }
                    };
                    RawEvent::PropertyChange {
                        userdata: ev.reply_userdata,
                        value,
                    }
                }
            }
            other => RawEvent::Other(other),
        }
    }
}

impl Drop for MpvContext {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is uniquely owned by `MpvContext` and destroyed once.
            unsafe { (self.api.terminate_destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

#[derive(Debug, Clone)]
pub enum PropertyValue {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
}

#[derive(Debug, Clone)]
pub enum RawEvent {
    None,
    Shutdown,
    CommandReply {
        userdata: u64,
        error: i32,
    },
    StartFile {
        entry_id: i64,
    },
    FileLoaded,
    EndFile {
        entry_id: i64,
        reason: i32,
        error_code: i32,
        error_message: String,
    },
    VideoReconfig,
    AudioReconfig,
    Seek,
    PlaybackRestart,
    QueueOverflow,
    LogMessage {
        prefix: String,
        level: String,
        text: String,
    },
    PropertyChange {
        userdata: u64,
        value: PropertyValue,
    },
    Other(i32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dll_discovery_never_emits_bare_relative_name() {
        let candidates = LibMpvApi::discover_candidates(None);
        assert!(
            !candidates.is_empty(),
            "expected at least executable-anchored libmpv candidates"
        );
        for candidate in &candidates {
            assert!(
                candidate.is_absolute(),
                "security guard: libmpv candidate must be absolute (got {})",
                candidate.display()
            );
            assert!(
                candidate.components().count() > 1,
                "security guard: bare DLL filename lookup is forbidden"
            );
        }
    }
}
