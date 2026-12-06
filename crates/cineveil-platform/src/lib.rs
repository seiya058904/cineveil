//! Windows desktop platform primitives: DWM styling, native video child HWND,
//! owned overlay synchronization, display keep-awake, and screen verification capture.

#[cfg(windows)]
pub mod win32;

#[cfg(windows)]
pub use win32::*;
