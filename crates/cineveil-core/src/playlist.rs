//! M3U / M3U8 playlist parser with HLS adaptive stream manifest pass-through
//! (`M3U-EXPAND-001`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::media::is_non_file_uri;

/// Single media entry expanded from a static `.m3u` / `.m3u8` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedPlaylistEntry {
    pub location: String,
    pub title: Option<String>,
    pub duration_ms: Option<i64>,
}

/// Parse M3U/M3U8 playlist text against an optional `base_dir` for resolving relative paths.
///
/// **HLS Guard**: If `content` contains `#EXT-X-TARGETDURATION` or `#EXT-X-STREAM-INF`
/// (case-insensitive), returns an empty `Vec` so the caller plays the `.m3u8` directly
/// as an adaptive HLS stream instead of expanding individual segments.
#[must_use]
pub fn parse_m3u_content(content: &str, base_dir: Option<&Path>) -> Vec<ExpandedPlaylistEntry> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let upper = content.to_ascii_uppercase();
    if upper.contains("#EXT-X-TARGETDURATION") || upper.contains("#EXT-X-STREAM-INF") {
        return Vec::new();
    }

    let mut entries = Vec::new();
    let mut pending_title: Option<String> = None;
    let mut pending_duration_ms: Option<i64> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.len() >= 8 && line[..8].eq_ignore_ascii_case("#EXTINF:") {
            let (title, duration_ms) = parse_extinf(line);
            pending_title = title;
            pending_duration_ms = duration_ms;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let title = pending_title.take();
        let duration_ms = pending_duration_ms.take();

        if let Some(resolved) = resolve_entry_location(line, base_dir) {
            entries.push(ExpandedPlaylistEntry {
                location: resolved,
                title,
                duration_ms,
            });
        }
    }

    entries
}

fn resolve_entry_location(line: &str, base_dir: Option<&Path>) -> Option<String> {
    if is_non_file_uri(line) {
        return Some(line.to_owned());
    }
    if let Some(rest) = line
        .strip_prefix("file:///")
        .or_else(|| line.strip_prefix("FILE:///"))
    {
        // Basic percent-decoding for `%20` spaces in local file URIs.
        let decoded = percent_decode_simple(rest).replace('/', "\\");
        return Some(decoded);
    }
    let candidate = Path::new(line);
    if candidate.is_absolute() {
        return Some(line.to_owned());
    }
    let base = base_dir?;
    let joined: PathBuf = base.join(candidate);
    Some(
        normalize_dot_segments(&joined)
            .to_string_lossy()
            .into_owned(),
    )
}

fn normalize_dot_segments(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_extinf(line: &str) -> (Option<String>, Option<i64>) {
    let body = &line[8..];
    let Some(comma_idx) = body.find(',') else {
        return (None, None);
    };
    let title = body[comma_idx + 1..].trim();
    let duration_part = body[..comma_idx].trim();
    let duration_str = duration_part
        .split_whitespace()
        .next()
        .unwrap_or(duration_part);

    let duration_ms = duration_str
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| (s * 1000.0).round() as i64);

    let title = if title.is_empty() {
        None
    } else {
        Some(title.to_owned())
    };
    (title, duration_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hls_manifest_is_not_expanded() {
        let hls = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:6\nseg0.ts\nseg1.ts\n";
        assert!(parse_m3u_content(hls, Some(Path::new(r"C:\Streams"))).is_empty());

        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8000000\n4k.m3u8\n";
        assert!(parse_m3u_content(master, None).is_empty());
    }

    #[test]
    fn parses_extinf_relative_paths_urls_and_bom() {
        let m3u = "\u{feff}#EXTM3U\r\n#EXTINF:183.5 tvg-id=\"1\",Opening Track\r\n../Movies/clip.mkv\r\n#EXTINF:-1,Live Stream\r\nhttps://example.com/live/stream.m3u8\r\n# comment\r\nstandalone.mp4\r\n";
        let base = Path::new(r"C:\Media\Playlists");
        let items = parse_m3u_content(m3u, Some(base));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].title.as_deref(), Some("Opening Track"));
        assert_eq!(items[0].duration_ms, Some(183_500));
        assert!(items[0].location.ends_with(r"Movies\clip.mkv"));
        assert_eq!(items[1].location, "https://example.com/live/stream.m3u8");
        assert_eq!(items[1].duration_ms, None);
        assert_eq!(items[2].title, None);
        assert!(items[2].location.ends_with(r"Playlists\standalone.mp4"));
    }
}
