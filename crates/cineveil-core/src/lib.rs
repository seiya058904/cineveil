//! Cineveil engine-agnostic core: domain models, playback state machine, queue,
//! resume tracker, chapters, subtitles, M3U playlists, SQLite persistence, library
//! scanning, settings, and interaction state machine.

pub mod chapters;
pub mod controller;
pub mod controls;
pub mod library;
pub mod media;
pub mod persistence;
pub mod playlist;
pub mod progress;
pub mod queue;
pub mod settings;
pub mod subtitles;
pub mod thumbnails;

use serde::{Deserialize, Serialize};

/// Monotonic playback session generation used to fence stale asynchronous
/// engine events from contaminating a newly opened media item (`PLAYBACK-STATE-001`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct SessionGeneration(pub u64);

impl SessionGeneration {
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Engine-neutral playback lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    #[default]
    Idle,
    Opening,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

/// Engine-neutral track kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

/// Engine-neutral track descriptor exposed to UI and core selection rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaTrack {
    pub id: i64,
    pub kind: TrackKind,
    pub title: String,
    pub language: String,
    pub codec: String,
    pub selected: bool,
    pub external: bool,
    pub default_track: bool,
}

/// Raw unsanitized chapter reported by a media engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawChapter {
    pub start_ms: i64,
    pub duration_ms: i64,
    pub title: String,
}
