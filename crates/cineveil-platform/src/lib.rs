//! Windows desktop platform primitives: DWM styling, native video child HWND,
//! owned overlay synchronization, display keep-awake, native file/folder dialogs,
//! per-user file associations, and screen verification capture.

#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod win32;

#[cfg(windows)]
pub use desktop::*;
#[cfg(windows)]
pub use win32::*;
