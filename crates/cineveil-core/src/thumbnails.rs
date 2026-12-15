//! Bounded on-disk thumbnail cache (`Stage 4`).
//!
//! Uses deterministic FNV-1a 64-bit keys derived from normalized media locations,
//! strict hex key validation (preventing path traversal when served over custom
//! protocols), atomic commit via temporary staging files, and LRU eviction capped
//! by both file count and total byte budget.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::media::normalize_location;

/// Default maximum disk budget for cached video thumbnails (64 MiB).
pub const DEFAULT_MAX_THUMB_BYTES: u64 = 64 * 1024 * 1024;
/// Default maximum number of cached thumbnail files.
pub const DEFAULT_MAX_THUMB_FILES: usize = 256;

/// Compute a deterministic 16-char lowercase hex key from a normalized media location.
#[must_use]
pub fn cache_key_for_location(location: &str) -> String {
    let norm = normalize_location(location);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in norm.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Strictly validate a thumbnail cache key (16 lowercase ASCII hex characters).
#[must_use]
pub fn is_valid_cache_key(key: &str) -> bool {
    key.len() == 16
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Bounded on-disk LRU cache storing JPEG video thumbnails.
#[derive(Debug, Clone)]
pub struct ThumbnailCache {
    dir: PathBuf,
    max_bytes: u64,
    max_files: usize,
}

impl ThumbnailCache {
    /// Create a thumbnail cache backed by `<data_dir>/thumbs` with default caps.
    #[must_use]
    pub fn default_in(data_dir: &Path) -> Self {
        Self::new(
            data_dir.join("thumbs"),
            DEFAULT_MAX_THUMB_BYTES,
            DEFAULT_MAX_THUMB_FILES,
        )
    }

    /// Create a thumbnail cache with explicit directory and LRU caps.
    #[must_use]
    pub fn new(dir: PathBuf, max_bytes: u64, max_files: usize) -> Self {
        Self {
            dir,
            max_bytes,
            max_files: max_files.max(1),
        }
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Target cache path for a media location (`<dir>/<key>.jpg`).
    #[must_use]
    pub fn path_for_location(&self, location: &str) -> PathBuf {
        self.dir
            .join(format!("{}.jpg", cache_key_for_location(location)))
    }

    /// Temporary staging path inside the cache directory for atomic writes.
    #[must_use]
    pub fn stage_temp_path(&self, location: &str) -> PathBuf {
        self.dir
            .join(format!("{}.tmp.jpg", cache_key_for_location(location)))
    }

    /// Return the cache key if a non-empty cached thumbnail already exists for `location`.
    #[must_use]
    pub fn existing_key(&self, location: &str) -> Option<String> {
        let key = cache_key_for_location(location);
        let path = self.dir.join(format!("{key}.jpg"));
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() > 0).then_some(key)
    }

    /// Snapshot all valid cached thumbnail keys via a single `read_dir` scan (`O(cached_files)`
    /// bounded at <=256 instead of `O(library_size)` per-file `stat()` calls).
    #[must_use]
    pub fn existing_keys_set(&self) -> HashSet<String> {
        let mut keys = HashSet::new();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return keys;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let Some(stem) = name_str.strip_suffix(".jpg") else {
                continue;
            };
            if is_valid_cache_key(stem)
                && entry.file_type().is_ok_and(|ft| ft.is_file())
                && entry.metadata().is_ok_and(|m| m.len() > 0)
            {
                keys.insert(stem.to_owned());
            }
        }
        keys
    }

    /// Safely resolve a requested key (e.g. from `cineveil://localhost/thumb/<key>.jpg`)
    /// to an on-disk path strictly inside the cache directory.
    #[must_use]
    pub fn resolve_key_path(&self, key: &str) -> Option<PathBuf> {
        let trimmed = key.strip_suffix(".jpg").unwrap_or(key);
        if !is_valid_cache_key(trimmed) {
            return None;
        }
        let path = self.dir.join(format!("{trimmed}.jpg"));
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() > 0).then_some(path)
    }

    /// Ensure cache directory exists before writing a staged thumbnail.
    pub fn ensure_dir(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)
    }

    /// Atomically commit a staged thumbnail (`<key>.tmp.jpg` -> `<key>.jpg`) and enforce LRU caps.
    pub fn commit_staged(&self, location: &str) -> std::io::Result<PathBuf> {
        let tmp = self.stage_temp_path(location);
        let dst = self.path_for_location(location);
        if std::fs::rename(&tmp, &dst).is_err() {
            if dst.exists() {
                let _ = std::fs::remove_file(&dst);
            }
            std::fs::rename(&tmp, &dst)?;
        }
        let _ = self.prune();
        Ok(dst)
    }

    /// Write raw thumbnail bytes atomically and enforce LRU caps.
    pub fn put_bytes(&self, location: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        self.ensure_dir()?;
        let tmp = self.stage_temp_path(location);
        std::fs::write(&tmp, bytes)?;
        self.commit_staged(location)
    }

    /// Enforce `max_files` and `max_bytes` caps by evicting the oldest `.jpg` files first.
    /// Returns the number of evicted files.
    pub fn prune(&self) -> std::io::Result<usize> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Ok(0);
        };

        let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes: u64 = 0;

        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".jpg") || name.ends_with(".tmp.jpg") {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let len = meta.len();
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                total_bytes = total_bytes.saturating_add(len);
                files.push((path, len, mtime));
            }
        }

        if files.len() <= self.max_files && total_bytes <= self.max_bytes {
            return Ok(0);
        }

        // Oldest modified first; deterministic tie-break on path name.
        files.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));

        let mut remaining_files = files.len();
        let mut evicted = 0usize;
        for (path, len, _) in files {
            if remaining_files <= self.max_files && total_bytes <= self.max_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                remaining_files -= 1;
                total_bytes = total_bytes.saturating_sub(len);
                evicted += 1;
            }
        }

        Ok(evicted)
    }

    /// Return current `(file_count, total_bytes)` stored in the cache.
    #[must_use]
    pub fn stats(&self) -> (usize, u64) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return (0, 0);
        };
        let mut count = 0usize;
        let mut bytes = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.ends_with(".jpg")
                && !name.ends_with(".tmp.jpg")
                && let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                count += 1;
                bytes = bytes.saturating_add(meta.len());
            }
        }
        (count, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_is_deterministic_and_case_folded_for_local_paths() {
        let a = cache_key_for_location(r"C:\Videos\Movie.MKV");
        let b = cache_key_for_location(r"c:\videos\movie.mkv");
        assert_eq!(a, b);
        assert!(is_valid_cache_key(&a));

        let url1 = cache_key_for_location("https://example.com/VideoA.mp4");
        let url2 = cache_key_for_location("https://example.com/videoa.mp4");
        assert_ne!(url1, url2);
    }

    #[test]
    fn key_validator_blocks_path_traversal_and_malformed_input() {
        assert!(!is_valid_cache_key(""));
        assert!(!is_valid_cache_key("../secret"));
        assert!(!is_valid_cache_key("0123456789abcdef/.."));
        assert!(!is_valid_cache_key("0123456789ABCDEF")); // uppercase rejected
        assert!(!is_valid_cache_key("0123456789abcde")); // too short
        assert!(is_valid_cache_key("0123456789abcdef"));
    }

    #[test]
    fn put_and_prune_enforces_file_and_byte_caps() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ThumbnailCache::new(dir.path().to_path_buf(), 1024, 3);

        for i in 0..5 {
            let loc = format!(r"C:\Movies\clip_{i}.mkv");
            cache.put_bytes(&loc, &[0xAB; 300]).expect("put thumb");
            // Ensure distinct mtime ordering on coarse filesystem clocks.
            std::thread::sleep(std::time::Duration::from_millis(15));
        }

        let (count, bytes) = cache.stats();
        assert!(count <= 3, "count={count} must respect max_files=3");
        assert!(bytes <= 1024, "bytes={bytes} must respect max_bytes=1024");

        // Most recent entries survive, oldest evicted.
        assert!(cache.existing_key(r"C:\Movies\clip_4.mkv").is_some());
        assert!(cache.existing_key(r"C:\Movies\clip_0.mkv").is_none());

        let key4 = cache.existing_key(r"C:\Movies\clip_4.mkv").unwrap();
        assert!(cache.resolve_key_path(&key4).is_some());
        assert!(cache.resolve_key_path(&format!("{key4}.jpg")).is_some());
        assert!(cache.resolve_key_path("../clip_4.jpg").is_none());
    }
}
