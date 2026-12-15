//! On-demand cancellable directory media scanning, neighboring file lookup,
//! and companion subtitle discovery.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

use crate::media::{
    MediaKind, display_title_from_location, is_supported_video, media_kind_for_path,
};
use crate::persistence::MediaRecord;
use crate::subtitles::match_subtitle_file_names;

/// Scan a list of root folders incrementally for supported media files,
/// honoring cancellation and enforcing a sane recursion depth limit (`max_depth`).
pub fn scan_folders(
    roots: &[PathBuf],
    target_kind: Option<MediaKind>,
    max_depth: usize,
    cancel: &AtomicBool,
) -> Vec<MediaRecord> {
    let mut records = Vec::new();
    let mut stack: VecDeque<(PathBuf, usize)> = VecDeque::new();
    for root in roots {
        if root.is_dir() {
            stack.push_back((root.clone(), 0));
        }
    }

    while let Some((dir, depth)) = stack.pop_front() {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            // Use `entry.file_type()` first (zero extra Win32 syscalls; populated by FindNextFileW)
            // so ignored non-media files avoid per-file `stat()` overhead.
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let (is_dir, is_file) = if ft.is_symlink() {
                match entry.metadata() {
                    Ok(m) => (m.is_dir(), m.is_file()),
                    Err(_) => continue,
                }
            } else {
                (ft.is_dir(), ft.is_file())
            };

            if is_dir {
                if depth < max_depth {
                    // Skip hidden/system folders like `.git` or `$RECYCLE.BIN`
                    let hidden = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with('.') || n.starts_with('$'));
                    if !hidden {
                        stack.push_back((path, depth + 1));
                    }
                }
                continue;
            }
            if !is_file {
                continue;
            }
            let kind = media_kind_for_path(&path);
            if matches!(kind, MediaKind::Unknown | MediaKind::Playlist) {
                continue;
            }
            if let Some(filter) = target_kind
                && kind != filter
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let date_added_unix_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            let path_str = path.to_string_lossy().into_owned();
            let title = display_title_from_location(&path_str);
            records.push(MediaRecord {
                path: path_str,
                title,
                media_kind: kind,
                date_added_unix_ms,
                duration_ms: 0,
                year: 0,
                artist: String::new(),
                album: String::new(),
                genre: String::new(),
                width: 0,
                height: 0,
                size_bytes: meta.len(),
            });
        }
    }

    records.sort_by_cached_key(|a| a.title.to_lowercase());
    records
}

/// Discover matching external subtitle files in the same directory as `media_path`
/// using Screenbox's verified strict-skeleton + partial-token fallback algorithm.
#[must_use]
pub fn discover_sibling_subtitles(media_path: &Path) -> Vec<PathBuf> {
    let Some(parent) = media_path.parent() else {
        return Vec::new();
    };
    let Some(source_name) = media_path.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };

    let candidates: Vec<String> = entries
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|ft| {
                ft.is_file() || (ft.is_symlink() && e.metadata().is_ok_and(|m| m.is_file()))
            })
        })
        .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
        .collect();

    let mut matched = match_subtitle_file_names(source_name, &candidates);
    matched.sort();
    matched.into_iter().map(|name| parent.join(name)).collect()
}

/// Discover sorted sibling media files in the same directory as `media_path`
/// (used for `EnqueueAllFilesInFolder` and single-file Next/Previous navigation).
#[must_use]
pub fn discover_neighboring_media(media_path: &Path) -> Vec<PathBuf> {
    let Some(parent) = media_path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let want_video = media_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(is_supported_video);

    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|ft| {
                ft.is_file() || (ft.is_symlink() && e.metadata().is_ok_and(|m| m.is_file()))
            })
        })
        .map(|e| e.path())
        .filter(|p| {
            let kind = media_kind_for_path(p);
            if want_video {
                kind == MediaKind::Video
            } else {
                matches!(kind, MediaKind::Video | MediaKind::Music)
            }
        })
        .collect();

    files.sort_by_cached_key(|p| {
        p.file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    files
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn scans_folders_discovers_subtitles_and_neighbors_and_honors_cancel() {
        let dir = tempdir().unwrap();
        let movie = dir.path().join("Iron.Man.2008.mkv");
        std::fs::write(&movie, b"video").unwrap();
        std::fs::write(dir.path().join("Iron.Man.2008.en.srt"), b"sub").unwrap();
        std::fs::write(dir.path().join("Iron.Man.2008.zh.ass"), b"sub").unwrap();
        std::fs::write(dir.path().join("Episode_02.mp4"), b"video2").unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"ignore").unwrap();

        let subs = discover_sibling_subtitles(&movie);
        assert_eq!(subs.len(), 2);

        let neighbors = discover_neighboring_media(&movie);
        assert_eq!(neighbors.len(), 2);

        let cancel = AtomicBool::new(false);
        let scanned = scan_folders(
            &[dir.path().to_path_buf()],
            Some(MediaKind::Video),
            4,
            &cancel,
        );
        assert_eq!(scanned.len(), 2);

        cancel.store(true, Ordering::Release);
        let cancelled = scan_folders(
            &[dir.path().to_path_buf()],
            Some(MediaKind::Video),
            4,
            &cancel,
        );
        assert!(cancelled.is_empty());
    }
}
