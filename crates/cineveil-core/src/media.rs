//! Pure media format classification, location normalization, metadata merging,
//! genre parsing, option sanitization, and touchpad gesture detection.
//!
//! Covers contracts `MEDIA-HELPERS-001` and `QUEUE-ORIGIN-001`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{MediaTrack, TrackKind};

/// Supported audio file extensions (lowercase with leading dot).
pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &[
    ".mp3", ".wav", ".wma", ".aac", ".mid", ".midi", ".mpa", ".ogg", ".oga", ".opus", ".weba",
    ".flac", ".m4a", ".m4b", ".wv", ".wvc", ".aiff", ".aif", ".aifc", ".ac3", ".ape", ".dts",
    ".nist", ".ra", ".spx",
];

/// Supported video file extensions (lowercase with leading dot).
pub const SUPPORTED_VIDEO_EXTENSIONS: &[&str] = &[
    ".avi", ".mp4", ".wmv", ".mov", ".mkv", ".flv", ".3gp", ".3g2", ".m4v", ".mpg", ".mpeg",
    ".webm", ".rm", ".rmvb", ".asf", ".wm", ".wtv", ".f4v", ".swf", ".vob", ".mxf", ".ogv", ".ogm",
    ".ts", ".mts", ".m2ts", ".m2t",
];

/// Supported playlist file extensions.
pub const SUPPORTED_PLAYLIST_EXTENSIONS: &[&str] = &[".m3u8", ".m3u"];

/// Supported subtitle file extensions (Screenbox core set + `.ssa` / `.sup` for libmpv/libass).
pub const SUPPORTED_SUBTITLE_EXTENSIONS: &[&str] =
    &[".srt", ".vtt", ".ass", ".ssa", ".idx", ".sub", ".sup"];

/// High-level media category matching Screenbox `MediaPlaybackType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(i32)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    #[default]
    Unknown = 0,
    Music = 1,
    Video = 2,
    Image = 3,
    Playlist = 4,
}

impl MediaKind {
    #[must_use]
    pub const fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Music,
            2 => Self::Video,
            3 => Self::Image,
            4 => Self::Playlist,
            _ => Self::Unknown,
        }
    }
}

/// Normalize an extension to lowercase with a single leading `.`.
#[must_use]
pub fn normalize_extension(ext: &str) -> String {
    let trimmed = ext.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with('.') {
        lower
    } else {
        format!(".{lower}")
    }
}

#[must_use]
pub fn is_supported_audio(ext: &str) -> bool {
    let norm = normalize_extension(ext);
    SUPPORTED_AUDIO_EXTENSIONS.contains(&norm.as_str())
}

#[must_use]
pub fn is_supported_video(ext: &str) -> bool {
    let norm = normalize_extension(ext);
    SUPPORTED_VIDEO_EXTENSIONS.contains(&norm.as_str())
}

#[must_use]
pub fn is_supported_playlist(ext: &str) -> bool {
    let norm = normalize_extension(ext);
    SUPPORTED_PLAYLIST_EXTENSIONS.contains(&norm.as_str())
}

#[must_use]
pub fn is_supported_subtitle(ext: &str) -> bool {
    let norm = normalize_extension(ext);
    SUPPORTED_SUBTITLE_EXTENSIONS.contains(&norm.as_str())
}

#[must_use]
pub fn is_supported_media(ext: &str) -> bool {
    is_supported_video(ext) || is_supported_audio(ext) || is_supported_playlist(ext)
}

#[must_use]
pub fn media_kind_for_extension(ext: &str) -> MediaKind {
    if is_supported_video(ext) {
        MediaKind::Video
    } else if is_supported_audio(ext) {
        MediaKind::Music
    } else if is_supported_playlist(ext) {
        MediaKind::Playlist
    } else {
        MediaKind::Unknown
    }
}

#[must_use]
pub fn media_kind_for_path(path: &Path) -> MediaKind {
    path.extension()
        .and_then(|e| e.to_str())
        .map(media_kind_for_extension)
        .unwrap_or(MediaKind::Unknown)
}

/// Normalize a media location or source key for deduplication (`QUEUE-ORIGIN-001`):
/// - Non-`file:` absolute URIs (`http://`, `https://`, `rtsp://`, etc.) preserve exact ordinal case.
/// - Local file paths (Windows/POSIX) and `file://` URIs are folded to lowercase.
#[must_use]
pub fn normalize_location(location: &str) -> String {
    if location.is_empty() {
        return String::new();
    }
    if is_non_file_uri(location) {
        location.to_owned()
    } else {
        location.to_lowercase()
    }
}

/// Detect whether `s` is an absolute URI whose scheme is not `file` (and not a Windows drive letter like `C:\`).
#[must_use]
pub fn is_non_file_uri(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    // Single-letter scheme like `C:\...` or `D:/...` is a Windows drive path, not a URI.
    if colon <= 1 {
        return false;
    }
    let scheme = &s[..colon];
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    if scheme.eq_ignore_ascii_case("file") {
        return false;
    }
    // Standard hierarchical or opaque URI (`scheme://...` or `scheme:...` with non-backslash after `:`).
    let rest = &s[colon + 1..];
    rest.starts_with("//") || (!rest.is_empty() && !rest.starts_with('\\'))
}

/// Derive a user-friendly display title from a file path or URI.
#[must_use]
pub fn display_title_from_location(location: &str) -> String {
    if is_non_file_uri(location) {
        let without_query = location.split(['?', '#']).next().unwrap_or(location);
        if let Some(seg) = without_query.rsplit('/').find(|s| !s.is_empty()) {
            return seg.to_owned();
        }
        return location.to_owned();
    }
    let path = Path::new(location);
    path.file_stem()
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| location.to_owned())
}

/// Music-specific metadata fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub composers: String,
    pub genre: String,
    pub track_number: u32,
    pub year: u32,
    pub duration_ms: i64,
    pub bitrate: u32,
}

/// Video-specific metadata fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoMetadata {
    pub title: String,
    pub subtitle: String,
    pub producers: String,
    pub writers: String,
    pub duration_ms: i64,
    pub year: u32,
    pub width: u32,
    pub height: u32,
    pub bitrate: u32,
    pub show_name: String,
    pub season: String,
    pub episode: String,
}

/// Combined media metadata record supporting selective merge (`MediaInfoExtensions.MergeSelective`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub media_kind: MediaKind,
    pub size_bytes: u64,
    pub date_modified_unix_ms: i64,
    pub artwork_uri: Option<String>,
    pub music: MusicMetadata,
    pub video: VideoMetadata,
}

impl MediaMetadata {
    /// Merge fields from `fallback` strictly where `self` has empty/zero/default values.
    #[must_use]
    pub fn merge_selective(&self, fallback: &Self) -> Self {
        fn pick_str(primary: &str, fb: &str) -> String {
            if !primary.is_empty() {
                primary.to_owned()
            } else {
                fb.to_owned()
            }
        }
        fn pick_u32(primary: u32, fb: u32) -> u32 {
            if primary > 0 { primary } else { fb }
        }
        fn pick_i64_pos(primary: i64, fb: i64) -> i64 {
            if primary > 0 { primary } else { fb }
        }

        Self {
            media_kind: if self.media_kind != MediaKind::Unknown {
                self.media_kind
            } else {
                fallback.media_kind
            },
            size_bytes: if self.size_bytes > 0 {
                self.size_bytes
            } else {
                fallback.size_bytes
            },
            date_modified_unix_ms: if self.date_modified_unix_ms != 0 {
                self.date_modified_unix_ms
            } else {
                fallback.date_modified_unix_ms
            },
            artwork_uri: self
                .artwork_uri
                .clone()
                .or_else(|| fallback.artwork_uri.clone()),
            music: MusicMetadata {
                title: pick_str(&self.music.title, &fallback.music.title),
                artist: pick_str(&self.music.artist, &fallback.music.artist),
                album: pick_str(&self.music.album, &fallback.music.album),
                album_artist: pick_str(&self.music.album_artist, &fallback.music.album_artist),
                composers: pick_str(&self.music.composers, &fallback.music.composers),
                genre: pick_str(&self.music.genre, &fallback.music.genre),
                track_number: pick_u32(self.music.track_number, fallback.music.track_number),
                year: pick_u32(self.music.year, fallback.music.year),
                duration_ms: pick_i64_pos(self.music.duration_ms, fallback.music.duration_ms),
                bitrate: pick_u32(self.music.bitrate, fallback.music.bitrate),
            },
            video: VideoMetadata {
                title: pick_str(&self.video.title, &fallback.video.title),
                subtitle: pick_str(&self.video.subtitle, &fallback.video.subtitle),
                producers: pick_str(&self.video.producers, &fallback.video.producers),
                writers: pick_str(&self.video.writers, &fallback.video.writers),
                duration_ms: pick_i64_pos(self.video.duration_ms, fallback.video.duration_ms),
                year: pick_u32(self.video.year, fallback.video.year),
                width: pick_u32(self.video.width, fallback.video.width),
                height: pick_u32(self.video.height, fallback.video.height),
                bitrate: pick_u32(self.video.bitrate, fallback.video.bitrate),
                show_name: pick_str(&self.video.show_name, &fallback.video.show_name),
                season: pick_str(&self.video.season, &fallback.video.season),
                episode: pick_str(&self.video.episode, &fallback.video.episode),
            },
        }
    }
}

/// Split a genre metadata string by `,` and `;`, trimming whitespace and omitting empty entries.
#[must_use]
pub fn split_genres(genre: Option<&str>) -> Vec<String> {
    let Some(raw) = genre else {
        return Vec::new();
    };
    if raw.trim().is_empty() {
        return Vec::new();
    }
    raw.split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Check if a genre string contains `target_genre` (case-insensitive after delimiter splitting).
#[must_use]
pub fn matches_genre(genre_property: Option<&str>, target_genre: &str) -> bool {
    let Some(raw) = genre_property else {
        return false;
    };
    if raw.trim().is_empty() {
        return false;
    }
    let target_lower = target_genre.trim().to_lowercase();
    if !raw.contains(',') && !raw.contains(';') {
        return raw.trim().to_lowercase() == target_lower;
    }
    raw.split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .any(|p| p.to_lowercase() == target_lower)
}

/// Quote-aware argument tokenizer matching Screenbox `VlcArgumentHelper`.
#[must_use]
pub fn parse_engine_args(raw: &str) -> Vec<String> {
    tokenize_args(raw, false)
}

/// Sanitize raw CLI-style option string: trim whitespace, keep only `-*` tokens excluding bare `--`.
#[must_use]
pub fn sanitize_engine_args(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    let filtered: Vec<String> = tokenize_args(raw, true)
        .into_iter()
        .filter(|tok| tok.starts_with('-') && tok != "--")
        .collect();
    filtered.join(" ")
}

/// Format parsed arguments so `parse_engine_args` round-trips them cleanly.
#[must_use]
pub fn format_engine_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.chars().any(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Security-hardened filter for user-supplied libmpv options: rejects script loading,
/// IPC socket creation, config loading, shell/subprocess execution, or file dumps.
#[must_use]
pub fn is_safe_mpv_option_name(name: &str) -> bool {
    let trimmed = name.trim().trim_start_matches('-').to_ascii_lowercase();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return false;
    }
    const DENIED_PREFIXES: &[&str] = &[
        "script",
        "load-scripts",
        "input-ipc",
        "log-file",
        "dump-stats",
        "include",
        "config",
        "ytdl",
        "stream-dump",
        "stream-record",
        "o",
        "of",
    ];
    !DENIED_PREFIXES
        .iter()
        .any(|p| trimmed == *p || trimmed.starts_with(&format!("{p}-")))
}

fn tokenize_args(raw: &str, keep_quotes: bool) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;

    for ch in raw.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            has_token = true;
            if keep_quotes {
                current.push(ch);
            }
        } else if ch.is_whitespace() && !in_quotes {
            if has_token {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
        } else {
            current.push(ch);
            has_token = true;
        }
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

/// Stateful precision touchpad scroll detector matching Screenbox `TouchpadHelper`
/// without global `ThreadStatic` state.
#[derive(Debug, Clone, Default)]
pub struct TouchpadDetector {
    last_touchpad_ms: Option<u64>,
}

impl TouchpadDetector {
    pub const WHEEL_DELTA: i32 = 120;
    pub const GESTURE_TIMEOUT_MS: u64 = 300;

    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_touchpad_ms: None,
        }
    }

    pub fn is_touchpad_delta(&mut self, delta: i32, now_ms: u64) -> bool {
        if delta == 0 {
            return false;
        }
        let is_granular = delta.abs() < Self::WHEEL_DELTA || delta % Self::WHEEL_DELTA != 0;
        if is_granular {
            self.last_touchpad_ms = Some(now_ms);
            return true;
        }
        if let Some(last) = self.last_touchpad_ms
            && now_ms.saturating_sub(last) < Self::GESTURE_TIMEOUT_MS
        {
            self.last_touchpad_ms = Some(now_ms);
            return true;
        }
        false
    }

    pub fn reset(&mut self) {
        self.last_touchpad_ms = None;
    }
}

/// Aspect-preserving window resize preset inherited from Screenbox
/// (`PlayerPageViewModel.HandleResizeKey` & `WindowService.ResizeWindow`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowResizePreset {
    /// Scale natural video dimensions (`0.5` = 50%, `1.0` = 100%, `1.5` = 150%).
    VideoScale(f64),
    /// Maximize inside monitor work area while preserving video aspect ratio.
    FitWorkArea,
    /// Grow or shrink current logical window size by a signed fraction (e.g., `+0.10`, `-0.10`).
    StepCurrent(f64),
}

/// Compute aspect-preserving logical window dimensions `(width, height)` clamped to monitor
/// work-area bounds and Cineveil's minimum usable window size (`420×260`).
#[must_use]
pub fn compute_resized_window_logical(
    video_w: u32,
    video_h: u32,
    current_w: f64,
    current_h: f64,
    work_area_w: f64,
    work_area_h: f64,
    preset: WindowResizePreset,
) -> Option<(f64, f64)> {
    const MIN_W: f64 = 420.0;
    const MIN_H: f64 = 260.0;
    const PADDING: f64 = 16.0;

    let max_w = (work_area_w - PADDING).max(MIN_W);
    let max_h = (work_area_h - PADDING).max(MIN_H);

    let (base_w, base_h, scalar) = match preset {
        WindowResizePreset::VideoScale(s) => {
            if video_w == 0 || video_h == 0 || !s.is_finite() || s <= 0.0 {
                return None;
            }
            (f64::from(video_w), f64::from(video_h), s)
        }
        WindowResizePreset::FitWorkArea => {
            let (bw, bh) = if video_w > 0 && video_h > 0 {
                (f64::from(video_w), f64::from(video_h))
            } else if current_w > 0.0 && current_h > 0.0 {
                (current_w, current_h)
            } else {
                return None;
            };
            let fit = (max_w / bw).min(max_h / bh);
            (bw, bh, fit)
        }
        WindowResizePreset::StepCurrent(step) => {
            if !current_w.is_finite()
                || !current_h.is_finite()
                || current_w <= 0.0
                || current_h <= 0.0
                || !step.is_finite()
            {
                return None;
            }
            // Match Screenbox's rounded 10% aspect-preserving step calculation.
            let step_w = (current_w * step.abs()).round();
            let step_h = (current_h * step.abs()).round();
            let frac = (step_w / current_w).min(step_h / current_h).max(0.02);
            let s = if step >= 0.0 {
                1.0 + frac
            } else {
                (1.0 - frac).max(0.2)
            };
            (current_w, current_h, s)
        }
    };

    let aspect = base_w / base_h;
    if !aspect.is_finite() || aspect <= 0.0 {
        return None;
    }

    let mut target_w = base_w * scalar;
    let mut target_h = target_w / aspect;

    // Clamp to work area while preserving aspect ratio.
    if target_w > max_w {
        target_w = max_w;
        target_h = target_w / aspect;
    }
    if target_h > max_h {
        target_h = max_h;
        target_w = target_h * aspect;
    }

    // Respect minimum playable window floor.
    if target_w < MIN_W {
        target_w = MIN_W;
        target_h = (target_w / aspect).clamp(MIN_H, max_h);
    }
    if target_h < MIN_H {
        target_h = MIN_H;
        target_w = (target_h * aspect).clamp(MIN_W, max_w);
    }

    Some((target_w.round(), target_h.round()))
}

/// Format a human-readable track caption (`"Title (LANG)"` or `"Track N"`).
#[must_use]
pub fn format_track_label(track: &MediaTrack, fallback_index: usize) -> String {
    let base = if !track.title.trim().is_empty() {
        track.title.trim().to_owned()
    } else if !track.language.trim().is_empty() {
        track.language.trim().to_uppercase()
    } else {
        format!("Track {}", fallback_index + 1)
    };
    if !track.language.trim().is_empty()
        && !base
            .to_ascii_lowercase()
            .contains(&track.language.trim().to_ascii_lowercase())
    {
        format!("{base} ({})", track.language.trim().to_uppercase())
    } else {
        base
    }
}

/// Cycle subtitle track selection (`Off -> Track 0 -> ... -> Track N-1 -> Off`),
/// inheriting `PlayerControlsViewModel.HandleSubtitleToggleKey` ergonomics.
/// Returns `None` if the active media has no subtitle tracks.
#[must_use]
pub fn cycle_subtitle_track_id(
    tracks: &[MediaTrack],
    forward: bool,
) -> Option<(Option<i64>, Option<String>)> {
    let subs: Vec<&MediaTrack> = tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Subtitle)
        .collect();
    if subs.is_empty() {
        return None;
    }
    let current_pos = subs.iter().position(|t| t.selected);
    let next_pos: Option<usize> = if forward {
        match current_pos {
            None => Some(0),
            Some(i) if i + 1 < subs.len() => Some(i + 1),
            Some(_) => None,
        }
    } else {
        match current_pos {
            None => Some(subs.len() - 1),
            Some(0) => None,
            Some(i) => Some(i - 1),
        }
    };
    match next_pos {
        None => Some((None, None)),
        Some(idx) => Some((Some(subs[idx].id), Some(format_track_label(subs[idx], idx)))),
    }
}

/// Cycle audio track selection across available audio tracks (`Track 0 -> ... -> Track N-1 -> Track 0`).
/// Returns `None` if fewer than 2 audio tracks exist.
#[must_use]
pub fn cycle_audio_track_id(tracks: &[MediaTrack], forward: bool) -> Option<(i64, String)> {
    let audio: Vec<&MediaTrack> = tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio)
        .collect();
    if audio.len() < 2 {
        return None;
    }
    let cur = audio.iter().position(|t| t.selected).unwrap_or(0);
    let next = if forward {
        (cur + 1) % audio.len()
    } else if cur == 0 {
        audio.len() - 1
    } else {
        cur - 1
    };
    Some((audio[next].id, format_track_label(audio[next], next)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_location_preserves_http_case_and_folds_paths() {
        assert_eq!(normalize_location(""), "");
        assert_eq!(
            normalize_location(r"C:\Videos\MyMovie.MKV"),
            r"c:\videos\mymovie.mkv"
        );
        assert_eq!(
            normalize_location("file:///C:/Videos/Movie.MP4"),
            "file:///c:/videos/movie.mp4"
        );
        assert_eq!(
            normalize_location("https://Example.com/Watch?v=AbCdEf"),
            "https://Example.com/Watch?v=AbCdEf"
        );
        assert_eq!(
            normalize_location("rtsp://CamHost:554/LiveStream/HD"),
            "rtsp://CamHost:554/LiveStream/HD"
        );
    }

    #[test]
    fn genre_helpers_match_screenbox_oracle() {
        assert!(split_genres(None).is_empty());
        assert!(split_genres(Some("")).is_empty());
        assert!(split_genres(Some("   ")).is_empty());
        assert_eq!(split_genres(Some("  Rock  ")), vec!["Rock"]);
        assert_eq!(
            split_genres(Some("Pop, Rock ; Alternative ; ; Ambient")),
            vec!["Pop", "Rock", "Alternative", "Ambient"]
        );

        assert!(matches_genre(Some("Rock"), "rock"));
        assert!(matches_genre(Some("ROCK"), "Rock"));
        assert!(!matches_genre(Some("Pop"), "Rock"));
        assert!(!matches_genre(None, "Rock"));
        assert!(matches_genre(Some("Rock, Pop"), "pop"));
        assert!(matches_genre(Some("Soundtrack; Classical"), "Classical"));
        assert!(!matches_genre(Some("Soundtrack; Classical"), "Jazz"));
    }

    #[test]
    fn engine_arg_helper_matches_screenbox_oracle() {
        assert_eq!(
            sanitize_engine_args("invalid -v --network-caching=1000 -- trailing"),
            "-v --network-caching=1000"
        );
        assert_eq!(sanitize_engine_args(""), "");
        assert_eq!(sanitize_engine_args("   "), "");
        assert_eq!(
            sanitize_engine_args("   --avcodec-hw=any     --fullscreen    "),
            "--avcodec-hw=any --fullscreen"
        );

        let raw = r#"--freetype-font="Arial Rounded MT Bold" --freetype-color=16753920"#;
        let sanitized = sanitize_engine_args(raw);
        assert_eq!(sanitized, raw);
        let parsed = parse_engine_args(&sanitized);
        assert_eq!(
            parsed,
            vec![
                "--freetype-font=Arial Rounded MT Bold",
                "--freetype-color=16753920"
            ]
        );
        assert_eq!(parse_engine_args(&format_engine_args(&parsed)), parsed);
    }

    #[test]
    fn safe_mpv_option_blocks_injection_vectors() {
        assert!(is_safe_mpv_option_name("tone-mapping"));
        assert!(is_safe_mpv_option_name("--deband"));
        assert!(!is_safe_mpv_option_name("script"));
        assert!(!is_safe_mpv_option_name("--script-opts"));
        assert!(!is_safe_mpv_option_name("input-ipc-server"));
        assert!(!is_safe_mpv_option_name("log-file"));
        assert!(!is_safe_mpv_option_name("include"));
        assert!(!is_safe_mpv_option_name("foo;bar"));
    }

    #[test]
    fn merge_selective_preserves_populated_target_fields() {
        let target = MediaMetadata {
            media_kind: MediaKind::Video,
            size_bytes: 1024,
            video: VideoMetadata {
                title: "Primary Title".to_owned(),
                width: 1920,
                ..Default::default()
            },
            ..Default::default()
        };
        let source = MediaMetadata {
            media_kind: MediaKind::Music,
            size_bytes: 9999,
            artwork_uri: Some("art://cover".to_owned()),
            video: VideoMetadata {
                title: "Fallback Title".to_owned(),
                width: 1280,
                height: 1080,
                duration_ms: 90_000,
                ..Default::default()
            },
            ..Default::default()
        };
        let merged = target.merge_selective(&source);
        assert_eq!(merged.media_kind, MediaKind::Video);
        assert_eq!(merged.size_bytes, 1024);
        assert_eq!(merged.artwork_uri.as_deref(), Some("art://cover"));
        assert_eq!(merged.video.title, "Primary Title");
        assert_eq!(merged.video.width, 1920);
        assert_eq!(merged.video.height, 1080);
        assert_eq!(merged.video.duration_ms, 90_000);
    }

    #[test]
    fn touchpad_detector_distinguishes_mouse_and_precision_touchpad() {
        let mut det = TouchpadDetector::new();
        assert!(!det.is_touchpad_delta(0, 100));
        assert!(!det.is_touchpad_delta(120, 100));
        assert!(!det.is_touchpad_delta(-240, 200));
        assert!(det.is_touchpad_delta(24, 500));
        // Multiple of 120 within 300ms of granular delta is still touchpad
        assert!(det.is_touchpad_delta(120, 700));
        // Past 300ms timeout returns to mouse wheel
        assert!(!det.is_touchpad_delta(120, 1100));
    }

    #[test]
    fn window_resize_presets_preserve_aspect_and_clamp_to_work_area() {
        // 1920x1080 on 2194x1234 logical work area (4K @ 175%)
        assert_eq!(
            compute_resized_window_logical(
                1920,
                1080,
                1280.0,
                720.0,
                2194.0,
                1190.0,
                WindowResizePreset::VideoScale(0.5)
            ),
            Some((960.0, 540.0))
        );
        assert_eq!(
            compute_resized_window_logical(
                1920,
                1080,
                1280.0,
                720.0,
                2194.0,
                1190.0,
                WindowResizePreset::VideoScale(1.0)
            ),
            Some((1920.0, 1080.0))
        );
        // 150% of 1080p exceeds 1190-16 height -> clamps height cleanly while keeping 16:9
        let (w, h) = compute_resized_window_logical(
            1920,
            1080,
            1280.0,
            720.0,
            2194.0,
            1190.0,
            WindowResizePreset::VideoScale(1.5),
        )
        .unwrap();
        assert!(w <= 2178.0 && h <= 1174.0);
        assert!(((w / h) - (16.0 / 9.0)).abs() < 0.02);

        // Fit work area on 4K stream
        let (fw, fh) = compute_resized_window_logical(
            3840,
            2160,
            1280.0,
            720.0,
            2194.0,
            1190.0,
            WindowResizePreset::FitWorkArea,
        )
        .unwrap();
        assert!(fw <= 2178.0 && fh <= 1174.0);
        assert!(fh >= 1170.0);

        // Step up +10% and down -10%
        let (up_w, up_h) = compute_resized_window_logical(
            1920,
            1080,
            1000.0,
            563.0,
            2194.0,
            1190.0,
            WindowResizePreset::StepCurrent(0.1),
        )
        .unwrap();
        assert!(up_w > 1080.0 && up_h > 610.0);
        let (dn_w, dn_h) = compute_resized_window_logical(
            1920,
            1080,
            430.0,
            270.0,
            2194.0,
            1190.0,
            WindowResizePreset::StepCurrent(-0.2),
        )
        .unwrap();
        assert!(dn_w >= 420.0 && dn_h >= 260.0);
    }

    #[test]
    fn subtitle_and_audio_track_cycling_matches_screenbox_contract() {
        let mut tracks = vec![
            MediaTrack {
                id: 1,
                kind: TrackKind::Audio,
                title: "English".to_owned(),
                language: "eng".to_owned(),
                codec: "aac".to_owned(),
                selected: true,
                external: false,
                default_track: true,
            },
            MediaTrack {
                id: 2,
                kind: TrackKind::Audio,
                title: "Japanese".to_owned(),
                language: "jpn".to_owned(),
                codec: "aac".to_owned(),
                selected: false,
                external: false,
                default_track: false,
            },
            MediaTrack {
                id: 10,
                kind: TrackKind::Subtitle,
                title: "English".to_owned(),
                language: "eng".to_owned(),
                codec: "subrip".to_owned(),
                selected: false,
                external: false,
                default_track: false,
            },
            MediaTrack {
                id: 11,
                kind: TrackKind::Subtitle,
                title: "Chinese".to_owned(),
                language: "zho".to_owned(),
                codec: "ass".to_owned(),
                selected: false,
                external: false,
                default_track: false,
            },
        ];

        // Forward: Off -> 10 -> 11 -> Off
        assert_eq!(cycle_subtitle_track_id(&tracks, true).unwrap().0, Some(10));
        tracks[2].selected = true;
        assert_eq!(cycle_subtitle_track_id(&tracks, true).unwrap().0, Some(11));
        tracks[2].selected = false;
        tracks[3].selected = true;
        assert_eq!(cycle_subtitle_track_id(&tracks, true).unwrap().0, None);

        // Backward from Off -> last track (11)
        tracks[3].selected = false;
        assert_eq!(cycle_subtitle_track_id(&tracks, false).unwrap().0, Some(11));

        // Audio cycling
        let (next_aud, label) = cycle_audio_track_id(&tracks, true).unwrap();
        assert_eq!(next_aud, 2);
        assert!(label.contains("Japanese"));
    }

    proptest::proptest! {
        #[test]
        fn window_resize_always_respects_bounds_and_min_floor(
            vw in 160u32..=7680u32,
            vh in 120u32..=4320u32,
            max_w in 640u32..=4096u32,
            max_h in 400u32..=2160u32,
            preset_kind in 0u8..=5u8,
        ) {
            let preset = match preset_kind {
                0 => WindowResizePreset::VideoScale(0.5),
                1 => WindowResizePreset::VideoScale(1.0),
                2 => WindowResizePreset::VideoScale(1.5),
                3 => WindowResizePreset::FitWorkArea,
                4 => WindowResizePreset::StepCurrent(0.1),
                _ => WindowResizePreset::StepCurrent(-0.1),
            };
            let (tw, th) = compute_resized_window_logical(
                vw,
                vh,
                1280.0,
                720.0,
                f64::from(max_w),
                f64::from(max_h),
                preset,
            )
            .expect("valid positive dimensions always compute");
            proptest::prop_assert!(tw.is_finite() && th.is_finite());
            proptest::prop_assert!(tw >= 420.0 && tw <= f64::from(max_w));
            proptest::prop_assert!(th >= 260.0 && th <= f64::from(max_h));
        }
    }
}
