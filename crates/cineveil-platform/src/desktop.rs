//! Windows native file/folder dialogs, per-user file associations, and portable path discovery.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, ILCreateFromPathW, ILFree,
    SHBrowseForFolderW, SHGetPathFromIDListW, SHOpenFolderAndSelectItems,
};

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Resolve Cineveil's data directory:
/// - If `portable` is true or `portable.flag` exists alongside `cineveil.exe`, uses `<exe_dir>/data`.
/// - Otherwise uses `%LOCALAPPDATA%\Cineveil`.
#[must_use]
pub fn resolve_data_dir(portable: bool) -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
        && (portable || exe_dir.join("portable.flag").is_file())
    {
        return exe_dir.join("data");
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("Cineveil");
    }
    std::env::temp_dir().join("Cineveil")
}

/// Resolve default screenshot directory (`%USERPROFILE%\Pictures\Cineveil` or `<data_dir>/screenshots`).
#[must_use]
pub fn resolve_screenshots_dir(data_dir: &Path) -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.trim().is_empty()
    {
        return PathBuf::from(profile).join("Pictures").join("Cineveil");
    }
    data_dir.join("screenshots")
}

/// Open native Windows multi-file picker for video/audio/playlist files.
pub fn pick_media_files(owner_hwnd: isize) -> Vec<PathBuf> {
    let filter = "Media Files\0*.mp4;*.mkv;*.webm;*.mov;*.avi;*.m4v;*.wmv;*.ts;*.m2ts;*.flv;*.mp3;*.flac;*.wav;*.m4a;*.opus;*.ogg;*.m3u;*.m3u8\0All Files\0*.*\0\0";
    open_file_dialog(owner_hwnd, "Open Media — Cineveil", filter, true)
}

/// Open native Windows single-file picker for external subtitle files.
pub fn pick_subtitle_file(owner_hwnd: isize) -> Option<PathBuf> {
    let filter = "Subtitle Files\0*.srt;*.ass;*.ssa;*.vtt;*.sub;*.idx;*.sup\0All Files\0*.*\0\0";
    open_file_dialog(owner_hwnd, "Load Subtitle — Cineveil", filter, false)
        .into_iter()
        .next()
}

fn open_file_dialog(
    owner_hwnd: isize,
    title: &str,
    filter_with_nuls: &str,
    multi_select: bool,
) -> Vec<PathBuf> {
    let title_w = wide_null(title);
    let filter_w: Vec<u16> = OsStr::new(filter_with_nuls).encode_wide().collect();
    let mut file_buf = vec![0u16; 32_768];

    let mut flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
    if multi_select {
        flags |= OFN_ALLOWMULTISELECT;
    }

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner_hwnd as HWND;
    ofn.lpstrFilter = filter_w.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = flags;

    // SAFETY: `ofn` fields point to valid stack/heap UTF-16 buffers for the modal call duration.
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Vec::new();
    }

    // Parse double-NUL terminated list (single path OR `dir\0file1\0file2\0\0`).
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0usize;
    for (idx, &ch) in file_buf.iter().enumerate() {
        if ch == 0 {
            if idx == start {
                break;
            }
            parts.push(String::from_utf16_lossy(&file_buf[start..idx]));
            start = idx + 1;
        }
    }

    match parts.as_slice() {
        [] => Vec::new(),
        [single] => vec![PathBuf::from(single)],
        [dir, rest @ ..] => {
            let base = PathBuf::from(dir);
            rest.iter().map(|name| base.join(name)).collect()
        }
    }
}

/// Open native Windows folder picker (`SHBrowseForFolderW`).
pub fn pick_folder(owner_hwnd: isize, title: &str) -> Option<PathBuf> {
    let title_w = wide_null(title);
    let mut display_buf = vec![0u16; 260];
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.hwndOwner = owner_hwnd as HWND;
    bi.pszDisplayName = display_buf.as_mut_ptr();
    bi.lpszTitle = title_w.as_ptr();
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;

    // SAFETY: Standard Shell folder browser with valid buffers; returned PIDL is read immediately.
    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = vec![0u16; 4096];
        let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
        CoTaskMemFree(pidl.cast());
        if ok == 0 {
            return None;
        }
        let len = path_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(path_buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])))
    }
}

const PROG_ID: &str = "Cineveil.MediaFile";

const ASSOCIATED_EXTENSIONS: &[&str] = &[
    ".mp4", ".mkv", ".webm", ".mov", ".avi", ".m4v", ".wmv", ".ts", ".m2ts", ".flv", ".mp3",
    ".flac", ".wav", ".m4a", ".opus", ".ogg", ".m3u8", ".m3u",
];

/// Register per-user Windows file associations (`HKCU\Software\Classes`) so Cineveil appears
/// in Windows Explorer's "Open with" menu without requiring administrator privileges.
pub fn register_user_file_associations(exe_path: &Path) -> Result<usize, String> {
    register_user_file_associations_with_prog_id(exe_path, PROG_ID)
}

/// Check whether Cineveil's per-user `HKCU` ProgID is currently registered.
#[must_use]
pub fn are_user_file_associations_registered() -> bool {
    are_user_file_associations_registered_for_prog_id(PROG_ID)
}

/// Reversibly remove Cineveil's per-user `HKCU` file associations (`OpenWithProgids` & ProgID).
pub fn unregister_user_file_associations() -> Result<usize, String> {
    unregister_user_file_associations_with_prog_id(PROG_ID)
}

fn register_user_file_associations_with_prog_id(
    exe_path: &Path,
    prog_id: &str,
) -> Result<usize, String> {
    let exe_str = exe_path.to_string_lossy();
    let command = format!("\"{exe_str}\" \"%1\"");

    set_hkcu_default_sz(
        &format!("Software\\Classes\\{prog_id}"),
        "Cineveil Media File",
    )?;
    set_hkcu_default_sz(
        &format!("Software\\Classes\\{prog_id}\\shell\\open\\command"),
        &command,
    )?;

    for ext in ASSOCIATED_EXTENSIONS {
        set_hkcu_named_sz(
            &format!("Software\\Classes\\{ext}\\OpenWithProgids"),
            prog_id,
            "",
        )?;
    }

    Ok(ASSOCIATED_EXTENSIONS.len())
}

fn are_user_file_associations_registered_for_prog_id(prog_id: &str) -> bool {
    let subkey_w = wide_null(&format!(
        "Software\\Classes\\{prog_id}\\shell\\open\\command"
    ));
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: Read-only probe of HKCU subkey existence.
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if rc == 0 {
        // SAFETY: Valid key handle opened above.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        true
    } else {
        false
    }
}

fn unregister_user_file_associations_with_prog_id(prog_id: &str) -> Result<usize, String> {
    let prog_subkey = wide_null(&format!("Software\\Classes\\{prog_id}"));
    // SAFETY: Removes strictly Cineveil's own ProgID subtree under HKCU\Software\Classes.
    let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, prog_subkey.as_ptr()) };
    if rc != 0 && rc != ERROR_FILE_NOT_FOUND {
        return Err(format!("RegDeleteTreeW({prog_id}) failed with code {rc}"));
    }

    let val_w = wide_null(prog_id);
    let mut cleaned = 0usize;
    for ext in ASSOCIATED_EXTENSIONS {
        let subkey = wide_null(&format!("Software\\Classes\\{ext}\\OpenWithProgids"));
        let mut hkey: HKEY = std::ptr::null_mut();
        // SAFETY: Opens HKCU OpenWithProgids to remove strictly this ProgID value.
        let open_rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_rc == 0 {
            // SAFETY: Valid key handle and NUL-terminated value name.
            let del_rc = unsafe { RegDeleteValueW(hkey, val_w.as_ptr()) };
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if del_rc == 0 {
                cleaned += 1;
            }
        }
    }
    Ok(cleaned)
}

/// Reveal and select a local file or folder in Windows Explorer using native Shell APIs (zero `Command::new`).
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("File no longer exists on disk".to_owned());
    }
    let path_w = wide_null(&path.to_string_lossy());
    // SAFETY: Creates PIDL from valid UTF-16 path, invokes Shell reveal, and frees PIDL immediately.
    unsafe {
        let pidl = ILCreateFromPathW(path_w.as_ptr());
        if pidl.is_null() {
            return Err("Unable to resolve Windows Shell path".to_owned());
        }
        let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
        ILFree(pidl.cast());
        if hr < 0 {
            return Err(format!(
                "Windows Explorer reveal failed (HRESULT 0x{hr:08X})"
            ));
        }
    }
    Ok(())
}

fn set_hkcu_default_sz(subkey: &str, value: &str) -> Result<(), String> {
    set_hkcu_named_sz(subkey, "", value)
}

fn set_hkcu_named_sz(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    let subkey_w = wide_null(subkey);
    let name_w = wide_null(name);
    let value_w = wide_null(value);
    let mut hkey: HKEY = std::ptr::null_mut();

    // SAFETY: Standard per-user `HKCU` registry key creation and UTF-16 string value write.
    unsafe {
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if rc != 0 {
            return Err(format!("RegCreateKeyExW({subkey}) failed with code {rc}"));
        }
        let name_ptr = if name.is_empty() {
            std::ptr::null()
        } else {
            name_w.as_ptr()
        };
        let byte_len = (value_w.len() * std::mem::size_of::<u16>()) as u32;
        let rc2 = RegSetValueExW(hkey, name_ptr, 0, REG_SZ, value_w.as_ptr().cast(), byte_len);
        let _ = RegCloseKey(hkey);
        if rc2 != 0 {
            return Err(format!("RegSetValueExW({subkey}) failed with code {rc2}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_data_dir_respects_portable_mode_and_screenshots_dir() {
        let portable_dir = resolve_data_dir(true);
        assert_eq!(
            portable_dir.file_name().and_then(|n| n.to_str()),
            Some("data")
        );

        let standard_dir = resolve_data_dir(false);
        assert!(
            standard_dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "Cineveil" || n == "data")
        );

        let shots = resolve_screenshots_dir(&portable_dir);
        assert!(
            shots
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "Cineveil" || n == "screenshots")
        );
    }

    #[test]
    fn hkcu_file_associations_roundtrip_cleanly_without_leftovers() {
        let test_prog_id = format!("Cineveil.TestAssoc.{}", std::process::id());
        assert!(!are_user_file_associations_registered_for_prog_id(
            &test_prog_id
        ));

        let fake_exe = Path::new(r"C:\Cineveil\cineveil.exe");
        let registered_count =
            register_user_file_associations_with_prog_id(fake_exe, &test_prog_id)
                .expect("HKCU test ProgID registration should succeed");
        assert_eq!(registered_count, ASSOCIATED_EXTENSIONS.len());
        assert!(are_user_file_associations_registered_for_prog_id(
            &test_prog_id
        ));

        let cleaned = unregister_user_file_associations_with_prog_id(&test_prog_id)
            .expect("HKCU test ProgID unregistration should succeed");
        assert_eq!(cleaned, ASSOCIATED_EXTENSIONS.len());
        assert!(!are_user_file_associations_registered_for_prog_id(
            &test_prog_id
        ));

        // Second unregister must be idempotent and leave zero keys.
        let cleaned_again = unregister_user_file_associations_with_prog_id(&test_prog_id)
            .expect("idempotent second unregister should succeed");
        assert_eq!(cleaned_again, 0);
    }
}
