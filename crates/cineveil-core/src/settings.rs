//! Typed persistent application settings with atomic save and corrupt-file resilience.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::queue::RepeatMode;

/// Visual glass/translucency tier (`TASK.md`: low-cost fallback required).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassMode {
    #[default]
    Full,
    Reduced,
    Solid,
}

/// Hardware video decode policy exposed in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HwdecMode {
    #[default]
    AutoSafe,
    D3d11va,
    Software,
}

impl HwdecMode {
    #[must_use]
    pub const fn as_mpv_value(self) -> &'static str {
        match self {
            Self::AutoSafe => "auto-safe",
            Self::D3d11va => "d3d11va",
            Self::Software => "no",
        }
    }
}

/// Durable user preferences stored in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub volume: i32,
    pub max_volume: i32,
    pub muted: bool,
    pub repeat_mode: RepeatMode,
    pub preferred_subtitle_languages: String,
    pub persist_playback_position: bool,
    pub auto_resume_playback: bool,
    pub show_remaining_time: bool,
    pub controls_hide_delay_secs: u64,
    pub rewind_step_secs: i32,
    pub forward_step_secs: i32,
    pub show_recent: bool,
    pub enqueue_neighboring_files: bool,
    pub glass_mode: GlassMode,
    pub reduced_motion: bool,
    pub hwdec_mode: HwdecMode,
    pub hdr_passthrough_hint: bool,
    pub keep_display_awake: bool,
    pub library_folders: Vec<PathBuf>,
    pub screenshot_dir: Option<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            volume: 100,
            max_volume: 150,
            muted: false,
            repeat_mode: RepeatMode::None,
            preferred_subtitle_languages: "zh,zho,chi,en,eng,English".to_owned(),
            persist_playback_position: true,
            auto_resume_playback: false,
            show_remaining_time: true,
            controls_hide_delay_secs: 3,
            rewind_step_secs: 10,
            forward_step_secs: 10,
            show_recent: true,
            enqueue_neighboring_files: false,
            glass_mode: GlassMode::Full,
            reduced_motion: false,
            hwdec_mode: HwdecMode::AutoSafe,
            hdr_passthrough_hint: true,
            keep_display_awake: true,
            library_folders: Vec::new(),
            screenshot_dir: None,
        }
    }
}

impl AppSettings {
    /// Clamp numeric settings into safe bounds after loading user-edited JSON.
    pub fn sanitize(&mut self) {
        self.max_volume = self.max_volume.clamp(100, 200);
        self.volume = self.volume.clamp(0, self.max_volume);
        self.controls_hide_delay_secs = self.controls_hide_delay_secs.clamp(1, 30);
        self.rewind_step_secs = self.rewind_step_secs.clamp(1, 120);
        self.forward_step_secs = self.forward_step_secs.clamp(1, 120);
    }

    /// Load settings from `path`. If missing, returns defaults.
    /// If JSON is corrupt, quarantines it as `settings.json.corrupt` and returns defaults.
    #[must_use]
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(mut settings) => {
                settings.sanitize();
                settings
            }
            Err(err) => {
                warn!(path = %path.display(), error = %err, "corrupt settings.json; quarantining and restoring defaults");
                let backup = path.with_extension("json.corrupt");
                let _ = std::fs::rename(path, backup);
                Self::default()
            }
        }
    }

    /// Atomically persist settings via temp file + rename to prevent partial writes.
    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut copy = self.clone();
        copy.sanitize();
        let json = serde_json::to_string_pretty(&copy)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        // Rust's `std::fs::rename` uses atomic replace-if-exists on Windows; fall back only on error.
        if std::fs::rename(&tmp, path).is_err() {
            if path.exists() {
                let _ = std::fs::remove_file(path);
            }
            std::fs::rename(&tmp, path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn settings_roundtrip_and_corrupt_quarantine() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("settings.json");

        let mut s = AppSettings {
            volume: 135,
            max_volume: 150,
            glass_mode: GlassMode::Reduced,
            reduced_motion: true,
            ..AppSettings::default()
        };
        s.save_atomic(&path).unwrap();

        let loaded = AppSettings::load_or_default(&path);
        assert_eq!(loaded, s);

        // Corrupt JSON triggers quarantine and clean defaults
        std::fs::write(&path, "{ invalid json !!!").unwrap();
        let recovered = AppSettings::load_or_default(&path);
        assert_eq!(recovered, AppSettings::default());
        assert!(path.with_extension("json.corrupt").exists());

        // Out-of-range values sanitized
        s.volume = 999;
        s.max_volume = 500;
        s.controls_hide_delay_secs = 0;
        s.sanitize();
        assert_eq!(s.max_volume, 200);
        assert_eq!(s.volume, 200);
        assert_eq!(s.controls_hide_delay_secs, 1);
    }
}
