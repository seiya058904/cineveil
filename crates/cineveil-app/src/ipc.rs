//! Typed JSON IPC contract between the embedded Cineveil frontend and the Rust core.

use std::collections::HashMap;

use cineveil_core::controller::{AppNotification, PlayerSnapshot};
use cineveil_core::persistence::{MediaRecord, PlaylistRecord, RecentEntry};
use cineveil_core::queue::QueueItem;
use cineveil_core::settings::AppSettings;
use cineveil_engine::VideoTelemetry;
use serde::{Deserialize, Serialize};

/// Commands sent from the WebView2 UI to Rust via `window.ipc.postMessage`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    Ready,
    SetViewMode {
        mode: String,
    },
    SetHudBlocked {
        blocked: bool,
    },
    PointerMoved,
    UserActivity,
    PickFiles,
    PickEnqueueFiles,
    PickSubtitleFile,
    PickLibraryFolder,
    RescanLibrary,
    OpenLocations {
        locations: Vec<String>,
        #[serde(default)]
        start_index: usize,
    },
    TogglePlayPause,
    SeekAbsoluteMs {
        position_ms: i64,
    },
    SeekRelativeMs {
        delta_ms: i64,
    },
    FrameStep {
        forward: bool,
    },
    NextTrack,
    PreviousTrack,
    PlayQueueIndex {
        index: usize,
    },
    RemoveQueueSlot {
        slot_id: u64,
    },
    ClearQueue,
    ToggleShuffle,
    CycleRepeat,
    SetVolume {
        volume: i32,
    },
    AdjustVolume {
        delta: i32,
    },
    ToggleMute,
    SetSpeed {
        speed: f64,
    },
    StepSpeed {
        delta: f64,
    },
    SetAudioTrack {
        track_id: Option<i64>,
    },
    SetSubtitleTrack {
        track_id: Option<i64>,
    },
    AdjustSubtitleDelay {
        delta_ms: i64,
    },
    AdjustAudioDelay {
        delta_ms: i64,
    },
    SetAspectRatio {
        aspect: String,
    },
    ToggleFullscreen,
    SetFullscreen {
        fullscreen: bool,
    },
    TogglePip,
    TakeScreenshot,
    RequestTelemetry,
    UpdateSettings {
        settings: AppSettings,
    },
    ClearRecent,
    SaveQueueAsPlaylist {
        name: String,
    },
    PlaySavedPlaylist {
        id: String,
    },
    DeletePlaylist {
        id: String,
    },
    RegisterFileAssociations,
}

/// Typed messages pushed from Rust to `window.__cineveilReceive(msg)`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RustToUi {
    Bootstrap {
        settings: Box<AppSettings>,
        snapshot: Box<PlayerSnapshot>,
        queue: Vec<QueueItem>,
        recent: Vec<RecentEntry>,
        library: Vec<MediaRecord>,
        playlists: Vec<PlaylistRecord>,
        thumbs: HashMap<String, String>,
        initial_mode: String,
    },
    State {
        snapshot: Box<PlayerSnapshot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        queue: Option<Vec<QueueItem>>,
        switch_to_player: bool,
    },
    Telemetry {
        telemetry: Box<VideoTelemetry>,
    },
    HomeData {
        #[serde(skip_serializing_if = "Option::is_none")]
        recent: Option<Vec<RecentEntry>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        library: Option<Vec<MediaRecord>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        playlists: Option<Vec<PlaylistRecord>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        thumbs: Option<HashMap<String, String>>,
    },
    WindowState {
        fullscreen: bool,
        pip: bool,
    },
    Osd {
        text: String,
    },
    Notification {
        notification: AppNotification,
    },
    OpenModal {
        modal: String,
    },
}
