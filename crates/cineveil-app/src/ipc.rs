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
    SetPointerOverControls {
        over: bool,
    },
    PointerMoved,
    UserActivity,
    PickFiles,
    PickOpenFolder,
    PickEnqueueFiles,
    PickSubtitleFile,
    PickLibraryFolder,
    RemoveLibraryFolder {
        path: String,
    },
    RescanLibrary,
    CancelLibraryScan,
    OpenLocations {
        locations: Vec<String>,
        #[serde(default)]
        start_index: usize,
    },
    EnqueueLocations {
        locations: Vec<String>,
    },
    RetryCurrent,
    TogglePlayPause,
    SeekAbsoluteMs {
        generation: cineveil_core::SessionGeneration,
        resume_seek_seq: Option<u64>,
        position_ms: i64,
    },
    SeekRelativeMs {
        delta_ms: i64,
    },
    JumpToChapter {
        index: usize,
    },
    NextChapter,
    PreviousChapter,
    FrameStep {
        forward: bool,
    },
    NextTrack,
    PreviousTrack,
    PlayQueueIndex {
        index: usize,
    },
    MoveQueueItem {
        from: usize,
        to: usize,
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
    CycleSubtitleTrack {
        forward: bool,
    },
    CycleAudioTrack {
        forward: bool,
    },
    AdjustSubtitleDelay {
        delta_ms: i64,
    },
    ResetSubtitleDelay,
    AdjustAudioDelay {
        delta_ms: i64,
    },
    ResetAudioDelay,
    SetAspectRatio {
        aspect: String,
    },
    ResizeWindowPreset {
        preset: String,
    },
    HideControls,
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
    ResetSettings,
    ClearRecent,
    RemoveRecentEntry {
        id: String,
    },
    SaveQueueAsPlaylist {
        name: String,
    },
    RenamePlaylist {
        id: String,
        name: String,
    },
    PlaySavedPlaylist {
        id: String,
    },
    DeletePlaylist {
        id: String,
    },
    RegisterFileAssociations,
    UnregisterFileAssociations,
    RevealInExplorer {
        path: String,
    },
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
        associations_registered: bool,
        home_loaded: bool,
    },
    SettingsSynced {
        settings: Box<AppSettings>,
        associations_registered: bool,
    },
    LibraryScanState {
        scanning: bool,
    },
    State {
        snapshot: Box<PlayerSnapshot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        queue: Option<Vec<QueueItem>>,
        switch_to_player: bool,
    },
    /// Lightweight playback position/buffering tick (~8 Hz while HUD is visible).
    Tick {
        position_ms: i64,
        duration_ms: i64,
        seeking: bool,
        buffering: bool,
        buffering_percent: i64,
        current_chapter_index: Option<usize>,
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
        #[serde(skip_serializing_if = "Option::is_none")]
        persistent: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        boost: Option<bool>,
    },
    HideOsd,
    OpenVideoContextMenu {
        x: f64,
        y: f64,
    },
    Notification {
        notification: AppNotification,
    },
    OpenModal {
        modal: String,
    },
}
