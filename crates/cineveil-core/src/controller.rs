//! Engine-agnostic playback coordinator (`PLAYBACK-STATE-001`, `PLAYBACK-RESUME-001`,
//! `QUEUE-NAV-001`, `SUBTITLE-MATCH-001`, `CHAPTER-SANITIZE-001`).
//!
//! Unifies `PlayQueue`, `ProgressTracker`, `ControlsState`, `AppSettings`, and `CineveilDb`
//! behind a narrow `PlaybackBackend` trait so the entire application core can be verified
//! deterministically with `MockBackend` AND driven live by `cineveil-engine::MpvEngine`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::chapters::{Chapter, chapter_index_at, sanitize_chapters};
use crate::controls::{ControlsState, HoldKeyOutcome};
use crate::library::discover_sibling_subtitles;
use crate::media::{
    MediaKind, cycle_audio_track_id, cycle_subtitle_track_id, is_non_file_uri,
    is_supported_playlist, media_kind_for_path,
};
use crate::persistence::{CineveilDb, MAX_RECENT_ENTRIES, MediaRecord, RecentEntry, now_unix_ms};
use crate::playlist::parse_m3u_content;
use crate::progress::{ProgressPolicy, ProgressTracker};
use crate::queue::{
    MediaItem, NavigationAction, PlayQueue, QueueOrigin, QueueSlotId, RecentKind, RepeatMode,
};
use crate::settings::AppSettings;
use crate::subtitles::find_preferred_subtitle_index;
use crate::{MediaTrack, PlaybackState, RawChapter, SessionGeneration, TrackKind};

/// Narrow trait implemented by `cineveil-engine::MpvEngine` and `MockBackend`.
pub trait PlaybackBackend {
    fn open(&mut self, location: &str, start_paused: bool) -> Result<SessionGeneration, String>;
    fn play(&mut self) -> Result<(), String>;
    fn pause(&mut self) -> Result<(), String>;
    fn stop(&mut self) -> Result<(), String>;
    fn seek_absolute_ms(&mut self, position_ms: i64) -> Result<(), String>;
    fn frame_step_forward(&mut self) -> Result<(), String>;
    fn frame_step_backward(&mut self) -> Result<(), String>;
    fn set_volume(&mut self, volume: f64) -> Result<(), String>;
    fn set_muted(&mut self, muted: bool) -> Result<(), String>;
    fn set_speed(&mut self, speed: f64) -> Result<(), String>;
    fn set_audio_track(&mut self, track_id: Option<i64>) -> Result<(), String>;
    fn set_subtitle_track(&mut self, track_id: Option<i64>) -> Result<(), String>;
    fn set_subtitle_delay_secs(&mut self, delay_secs: f64) -> Result<(), String>;
    fn set_audio_delay_secs(&mut self, delay_secs: f64) -> Result<(), String>;
    fn add_external_subtitle(&mut self, path: &Path, select: bool) -> Result<(), String>;
    fn set_aspect_override(&mut self, aspect: &str) -> Result<(), String>;
    fn set_hwdec(&mut self, _hwdec: &str) -> Result<(), String> {
        Ok(())
    }
    fn screenshot_to_file(
        &mut self,
        output_path: &Path,
        include_subtitles: bool,
    ) -> Result<(), String>;
}

/// Engine-neutral event fed into `PlayerController::on_backend_event`.
#[derive(Debug, Clone)]
pub enum BackendEvent {
    StateChanged {
        generation: SessionGeneration,
        state: PlaybackState,
    },
    PositionChanged {
        generation: SessionGeneration,
        position_ms: i64,
    },
    DurationChanged {
        generation: SessionGeneration,
        duration_ms: i64,
    },
    SeekableChanged {
        generation: SessionGeneration,
        seekable: bool,
    },
    BufferingChanged {
        generation: SessionGeneration,
        buffering: bool,
        percent: i64,
    },
    VolumeChanged {
        volume: f64,
        muted: bool,
    },
    SpeedChanged {
        speed: f64,
    },
    TracksChanged {
        generation: SessionGeneration,
        tracks: Vec<MediaTrack>,
    },
    ChaptersChanged {
        generation: SessionGeneration,
        chapters: Vec<RawChapter>,
    },
    MediaLoaded {
        generation: SessionGeneration,
    },
    SeekCompleted {
        generation: SessionGeneration,
        position_ms: i64,
    },
    MediaEnded {
        generation: SessionGeneration,
    },
    MediaFailed {
        generation: SessionGeneration,
        message: String,
    },
}

/// Non-intrusive notification emitted to the UI (resume prompt, subtitle loaded, errors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppNotification {
    ResumeAvailable { location: String, position_ms: i64 },
    ScreenshotSaved { path: String },
    Info { message: String },
    Error { message: String },
}

/// Serializable state snapshot pushed to the frontend UI over IPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub generation: SessionGeneration,
    pub state: PlaybackState,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub seekable: bool,
    pub buffering: bool,
    pub buffering_percent: i64,
    pub volume: i32,
    pub max_volume: i32,
    pub muted: bool,
    pub speed: f64,
    pub subtitle_delay_ms: i64,
    pub audio_delay_ms: i64,
    pub aspect_ratio: String,
    pub current_title: String,
    pub current_location: String,
    pub current_index: Option<usize>,
    pub queue_len: usize,
    pub can_next: bool,
    pub can_previous: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub tracks: Vec<MediaTrack>,
    pub chapters: Vec<Chapter>,
    pub current_chapter_index: Option<usize>,
    pub controls_hidden: bool,
    pub is_audio_only: bool,
    pub seeking: bool,
    pub seek_seq: u64,
    pub last_error: Option<String>,
}

/// Core application playback coordinator with strict `SessionGeneration` fencing.
pub struct PlayerController<B: PlaybackBackend> {
    backend: B,
    db: Option<CineveilDb>,
    settings: AppSettings,
    queue: PlayQueue,
    progress: ProgressTracker,
    controls: ControlsState,

    active_generation: SessionGeneration,
    state: PlaybackState,
    position_ms: i64,
    duration_ms: i64,
    seekable: bool,
    buffering: bool,
    buffering_percent: i64,
    speed: f64,
    subtitle_delay_ms: i64,
    audio_delay_ms: i64,
    aspect_ratio: String,
    tracks: Vec<MediaTrack>,
    raw_chapters: Vec<RawChapter>,
    chapters: Vec<Chapter>,
    pending_resume_ms: Option<i64>,
    preferred_sub_applied: bool,
    seek_in_flight: bool,
    seek_target_ms: Option<i64>,
    seek_dispatched_at_ms: u64,
    seek_seq: u64,
    last_error: Option<String>,
    pending_notifications: Vec<AppNotification>,
}

impl<B: PlaybackBackend> PlayerController<B> {
    pub fn new(mut backend: B, db: Option<CineveilDb>, mut settings: AppSettings) -> Self {
        settings.sanitize();
        let mut progress = ProgressTracker::default();
        if let Some(ref db_ref) = db
            && let Ok(loaded) = db_ref.load_playback_progress()
        {
            progress.load_snapshot(loaded);
        }

        let _ = backend.set_volume(f64::from(settings.volume));
        let _ = backend.set_muted(settings.muted);

        let mut queue = PlayQueue::new();
        queue.set_repeat_mode(settings.repeat_mode);

        let controls = ControlsState::with_hide_delay_ms(settings.controls_hide_delay_secs * 1000);

        Self {
            backend,
            db,
            settings,
            queue,
            progress,
            controls,
            active_generation: SessionGeneration(0),
            state: PlaybackState::Idle,
            position_ms: 0,
            duration_ms: 0,
            seekable: false,
            buffering: false,
            buffering_percent: 0,
            speed: 1.0,
            subtitle_delay_ms: 0,
            audio_delay_ms: 0,
            aspect_ratio: "auto".to_owned(),
            tracks: Vec::new(),
            raw_chapters: Vec::new(),
            chapters: Vec::new(),
            pending_resume_ms: None,
            preferred_sub_applied: false,
            seek_in_flight: false,
            seek_target_ms: None,
            seek_dispatched_at_ms: 0,
            seek_seq: 0,
            last_error: None,
            pending_notifications: Vec::new(),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn db(&self) -> Option<&CineveilDb> {
        self.db.as_ref()
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    pub fn update_settings(&mut self, mut next: AppSettings) {
        next.sanitize();
        let hwdec_changed = next.hwdec_mode != self.settings.hwdec_mode;
        let vol_changed = next.volume != self.settings.volume;
        let mute_changed = next.muted != self.settings.muted;
        self.queue.set_repeat_mode(next.repeat_mode);
        self.controls.hide_delay_ms = next.controls_hide_delay_secs * 1000;
        if vol_changed {
            let _ = self.backend.set_volume(f64::from(next.volume));
        }
        if mute_changed {
            let _ = self.backend.set_muted(next.muted);
        }
        if hwdec_changed {
            let _ = self.backend.set_hwdec(next.hwdec_mode.as_mpv_value());
        }
        self.settings = next;
    }

    pub fn queue(&self) -> &PlayQueue {
        &self.queue
    }

    pub fn controls(&self) -> &ControlsState {
        &self.controls
    }

    pub fn controls_mut(&mut self) -> &mut ControlsState {
        &mut self.controls
    }

    #[must_use]
    pub fn state(&self) -> PlaybackState {
        self.state
    }

    #[must_use]
    pub fn current_location(&self) -> &str {
        self.queue
            .current_item()
            .map_or("", |c| c.media.location.as_str())
    }

    #[must_use]
    pub fn position_ms(&self) -> i64 {
        self.position_ms
    }

    #[must_use]
    pub fn duration_ms(&self) -> i64 {
        self.duration_ms
    }

    #[must_use]
    pub fn is_seeking(&self) -> bool {
        self.seek_in_flight
    }

    #[must_use]
    pub fn is_buffering(&self) -> bool {
        self.buffering
    }

    #[must_use]
    pub fn buffering_percent(&self) -> i64 {
        self.buffering_percent
    }

    #[must_use]
    pub fn speed(&self) -> f64 {
        self.speed
    }

    #[must_use]
    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    #[must_use]
    pub fn tracks(&self) -> &[MediaTrack] {
        &self.tracks
    }

    #[must_use]
    pub fn current_chapter_index(&self) -> Option<usize> {
        chapter_index_at(&self.chapters, self.position_ms)
    }

    #[must_use]
    pub fn has_pending_notifications(&self) -> bool {
        !self.pending_notifications.is_empty()
    }

    pub fn drain_notifications(&mut self) -> Vec<AppNotification> {
        std::mem::take(&mut self.pending_notifications)
    }

    #[must_use]
    pub fn snapshot(&self) -> PlayerSnapshot {
        let current = self.queue.current_item();
        PlayerSnapshot {
            generation: self.active_generation,
            state: self.state,
            position_ms: self.position_ms,
            duration_ms: self.duration_ms,
            seekable: self.seekable,
            buffering: self.buffering,
            buffering_percent: self.buffering_percent,
            volume: self.settings.volume,
            max_volume: self.settings.max_volume,
            muted: self.settings.muted,
            speed: self.speed,
            subtitle_delay_ms: self.subtitle_delay_ms,
            audio_delay_ms: self.audio_delay_ms,
            aspect_ratio: self.aspect_ratio.clone(),
            current_title: current.map(|c| c.media.title.clone()).unwrap_or_default(),
            current_location: current
                .map(|c| c.media.location.clone())
                .unwrap_or_default(),
            current_index: self.queue.current_index(),
            queue_len: self.queue.len(),
            can_next: self.queue.can_next(),
            can_previous: self.queue.can_previous(),
            shuffle: self.queue.shuffle_mode(),
            repeat_mode: self.queue.repeat_mode(),
            tracks: self.tracks.clone(),
            chapters: self.chapters.clone(),
            current_chapter_index: chapter_index_at(&self.chapters, self.position_ms),
            controls_hidden: self.controls.controls_hidden,
            is_audio_only: self.controls.is_audio_only,
            seeking: self.seek_in_flight,
            seek_seq: self.seek_seq,
            last_error: self.last_error.clone(),
        }
    }

    /// Open one or more local paths or URLs, expanding static `.m3u`/`.m3u8` playlists
    /// while preserving HLS manifests untouched.
    pub fn open_locations(
        &mut self,
        locations: Vec<String>,
        start_index: usize,
        origin: Option<QueueOrigin>,
        now_ms: u64,
    ) -> Result<(), String> {
        if locations.is_empty() {
            return Err("no media locations provided".to_owned());
        }
        self.flush_current_progress(now_ms);

        // Single `.m3u`/`.m3u8` local file expansion with HLS guard
        if locations.len() == 1 && !is_non_file_uri(&locations[0]) {
            let p = Path::new(&locations[0]);
            if p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_supported_playlist)
                && let Ok(content) = std::fs::read_to_string(p)
            {
                let expanded = parse_m3u_content(&content, p.parent());
                if !expanded.is_empty() {
                    let stem = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Playlist".to_owned());
                    let items: Vec<MediaItem> = expanded
                        .into_iter()
                        .map(|e| {
                            let kind = if is_non_file_uri(&e.location) {
                                MediaKind::Video
                            } else {
                                media_kind_for_path(Path::new(&e.location))
                            };
                            let mut item = MediaItem::from_location(e.location, kind);
                            if let Some(t) = e.title {
                                item.title = t;
                            }
                            item.duration_ms = e.duration_ms;
                            item
                        })
                        .collect();
                    let pl_origin = origin.or_else(|| {
                        Some(QueueOrigin::media_collection(&stem, Some(&locations[0])))
                    });
                    self.queue.replace_all(items, Some(0), pl_origin);
                    return self.open_current_queue_item(now_ms);
                }
            }
        }

        let items: Vec<MediaItem> = locations
            .into_iter()
            .map(|loc| {
                let kind = if is_non_file_uri(&loc) {
                    MediaKind::Video
                } else {
                    media_kind_for_path(Path::new(&loc))
                };
                MediaItem::from_location(loc, kind)
            })
            .collect();

        let clamped_start = start_index.min(items.len() - 1);
        self.queue.replace_all(items, Some(clamped_start), origin);
        self.open_current_queue_item(now_ms)
    }

    pub fn play_queue_index(&mut self, index: usize, now_ms: u64) -> Result<(), String> {
        self.flush_current_progress(now_ms);
        if self.queue.select_index(index).is_none() {
            return Err(format!("queue index {index} out of bounds"));
        }
        self.open_current_queue_item(now_ms)
    }

    pub fn remove_queue_slot(&mut self, slot_id: QueueSlotId, now_ms: u64) {
        let was_current = self
            .queue
            .current_item()
            .is_some_and(|c| c.slot_id == slot_id);
        if was_current {
            self.flush_current_progress(now_ms);
        }
        self.queue.remove_slot(slot_id);
        if was_current {
            if self.queue.current_item().is_some() {
                let _ = self.open_current_queue_item(now_ms);
            } else {
                let _ = self.stop(now_ms);
            }
        }
    }

    pub fn move_queue_item(&mut self, from_index: usize, to_index: usize) -> bool {
        self.queue.move_item(from_index, to_index)
    }

    /// Flush progress, stop active playback, and empty the entire play queue (`DEF-P0-05`).
    pub fn clear_queue(&mut self, now_ms: u64) -> Result<(), String> {
        let res = self.stop(now_ms);
        self.queue.clear();
        res
    }

    /// Retry opening the currently selected queue item (e.g., from error card).
    pub fn retry_current(&mut self, now_ms: u64) -> Result<(), String> {
        self.open_current_queue_item(now_ms)
    }

    pub fn enqueue_locations(&mut self, locations: Vec<String>, origin: Option<QueueOrigin>) {
        let items: Vec<MediaItem> = locations
            .into_iter()
            .map(|loc| {
                let kind = if is_non_file_uri(&loc) {
                    MediaKind::Video
                } else {
                    media_kind_for_path(Path::new(&loc))
                };
                MediaItem::from_location(loc, kind)
            })
            .collect();
        self.queue.enqueue(items, origin);
    }

    pub fn toggle_play_pause(&mut self, now_ms: u64) -> Result<(), String> {
        match self.state {
            PlaybackState::Playing => {
                self.flush_current_progress(now_ms);
                self.backend.pause()?;
                self.state = PlaybackState::Paused;
                self.controls.set_playing(false, now_ms);
            }
            PlaybackState::Paused | PlaybackState::Ended => {
                if self.state == PlaybackState::Ended {
                    let _ = self.backend.seek_absolute_ms(0);
                    self.position_ms = 0;
                }
                self.backend.play()?;
                self.state = PlaybackState::Playing;
                self.controls.set_playing(true, now_ms);
            }
            PlaybackState::Idle if self.queue.current_item().is_some() => {
                self.open_current_queue_item(now_ms)?;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn pause(&mut self, now_ms: u64) -> Result<(), String> {
        self.flush_current_progress(now_ms);
        self.backend.pause()?;
        self.state = PlaybackState::Paused;
        self.controls.set_playing(false, now_ms);
        Ok(())
    }

    pub fn play(&mut self, now_ms: u64) -> Result<(), String> {
        self.backend.play()?;
        self.state = PlaybackState::Playing;
        self.controls.set_playing(true, now_ms);
        Ok(())
    }

    pub fn frame_step(&mut self, forward: bool, now_ms: u64) -> Result<(), String> {
        if forward {
            self.backend.frame_step_forward()?;
        } else {
            self.backend.frame_step_backward()?;
        }
        if matches!(self.state, PlaybackState::Playing | PlaybackState::Ended) {
            self.state = PlaybackState::Paused;
            self.controls.set_playing(false, now_ms);
        }
        Ok(())
    }

    pub fn stop(&mut self, now_ms: u64) -> Result<(), String> {
        self.flush_current_progress(now_ms);
        self.active_generation = self.active_generation.next();
        self.backend.stop()?;
        self.state = PlaybackState::Idle;
        self.position_ms = 0;
        self.duration_ms = 0;
        self.seekable = false;
        self.tracks.clear();
        self.raw_chapters.clear();
        self.chapters.clear();
        self.cancel_pending_resume();
        self.seek_in_flight = false;
        self.seek_target_ms = None;
        self.controls.set_playing(false, now_ms);
        Ok(())
    }

    pub fn seek_absolute_ms(&mut self, target_ms: i64) -> Result<i64, String> {
        self.seek_absolute_ms_at(target_ms, 0)
    }

    /// A scrub belongs to one open file. A resume offer also expires on the next seek.
    pub fn seek_from_snapshot(
        &mut self,
        generation: SessionGeneration,
        resume_seek_seq: Option<u64>,
        target_ms: i64,
        now_ms: u64,
    ) -> Result<(), String> {
        if generation == self.active_generation
            && resume_seek_seq.is_none_or(|seq| seq == self.seek_seq)
        {
            self.seek_absolute_ms_at(target_ms, now_ms)?;
        }
        Ok(())
    }

    pub fn seek_absolute_ms_at(&mut self, target_ms: i64, now_ms: u64) -> Result<i64, String> {
        let clamped = if self.duration_ms > 0 {
            target_ms.clamp(0, self.duration_ms)
        } else {
            target_ms.max(0)
        };
        if self.state == PlaybackState::Ended && clamped < self.duration_ms {
            let _ = self.backend.play();
            self.state = PlaybackState::Playing;
            self.controls.set_playing(true, now_ms);
        }
        self.backend.seek_absolute_ms(clamped)?;
        self.cancel_pending_resume();
        self.position_ms = clamped;
        self.seek_in_flight = true;
        self.seek_target_ms = Some(clamped);
        self.seek_dispatched_at_ms = now_ms;
        self.seek_seq = self.seek_seq.wrapping_add(1);
        Ok(clamped)
    }

    pub fn seek_relative_ms(&mut self, delta_ms: i64, now_ms: u64) -> Result<(i64, i64), String> {
        let (target, cumulative) = self.controls.compute_relative_seek(
            self.position_ms,
            self.duration_ms,
            delta_ms,
            now_ms,
        );
        self.seek_absolute_ms_at(target, now_ms)?;
        Ok((target, cumulative))
    }

    pub fn next_track(&mut self, now_ms: u64) -> Result<NavigationAction, String> {
        self.flush_current_progress(now_ms);
        let action = self.queue.step_next();
        if let NavigationAction::SelectIndex(_) = action {
            self.open_current_queue_item(now_ms)?;
        }
        Ok(action)
    }

    pub fn previous_track(&mut self, now_ms: u64) -> Result<NavigationAction, String> {
        // previous() changes the selection in place without reordering the queue.
        let outgoing = self.queue.current_index();
        let is_playing = self.state == PlaybackState::Playing;
        let action = self.queue.previous(is_playing, self.position_ms);
        match action {
            NavigationAction::RestartCurrent => {
                self.seek_absolute_ms_at(0, now_ms)?;
            }
            NavigationAction::SelectIndex(_) => {
                self.flush_progress_for_index(outgoing, now_ms);
                self.open_current_queue_item(now_ms)?;
            }
            _ => {}
        }
        Ok(action)
    }

    pub fn set_volume(&mut self, volume: i32) -> Result<i32, String> {
        let clamped = volume.clamp(0, self.settings.max_volume.clamp(100, 200));
        let unchanged = clamped == self.settings.volume;
        self.settings.volume = clamped;
        if clamped > 0 && self.settings.muted {
            self.settings.muted = false;
            self.backend.set_muted(false)?;
        }
        if !unchanged {
            self.backend.set_volume(f64::from(clamped))?;
        }
        Ok(clamped)
    }

    pub fn adjust_volume(&mut self, delta: i32) -> Result<i32, String> {
        let next =
            ControlsState::step_volume(self.settings.volume, delta, self.settings.max_volume);
        self.set_volume(next)
    }

    pub fn toggle_mute(&mut self) -> Result<bool, String> {
        let next = !self.settings.muted;
        self.settings.muted = next;
        self.backend.set_muted(next)?;
        Ok(next)
    }

    pub fn set_speed(&mut self, speed: f64) -> Result<f64, String> {
        let clamped = ((speed * 100.0).round() / 100.0).clamp(0.25, 4.0);
        if (clamped - self.speed).abs() < 1e-6 {
            return Ok(self.speed);
        }
        self.speed = clamped;
        self.backend.set_speed(clamped)?;
        Ok(clamped)
    }

    pub fn step_speed(&mut self, delta: f64) -> Result<f64, String> {
        let next = ControlsState::step_playback_rate(self.speed, delta);
        self.set_speed(next)
    }

    pub fn apply_hold_outcome(
        &mut self,
        outcome: HoldKeyOutcome,
        now_ms: u64,
    ) -> Result<(), String> {
        match outcome {
            HoldKeyOutcome::None => Ok(()),
            HoldKeyOutcome::TogglePlayPause => self.toggle_play_pause(now_ms),
            HoldKeyOutcome::ApplyTemporarySpeed(rate) | HoldKeyOutcome::RestoreSpeed(rate) => {
                self.set_speed(rate)?;
                Ok(())
            }
        }
    }

    pub fn cycle_repeat_mode(&mut self) -> RepeatMode {
        let next = self.queue.repeat_mode().cycle();
        self.queue.set_repeat_mode(next);
        self.settings.repeat_mode = next;
        next
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        if self.queue.shuffle_mode() {
            self.queue.disable_shuffle();
        } else {
            self.queue.enable_shuffle(true);
        }
        self.queue.shuffle_mode()
    }

    pub fn select_audio_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        self.backend.set_audio_track(track_id)
    }

    pub fn select_subtitle_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        self.backend.set_subtitle_track(track_id)
    }

    pub fn adjust_subtitle_delay_ms(&mut self, delta_ms: i64) -> Result<i64, String> {
        self.subtitle_delay_ms = (self.subtitle_delay_ms + delta_ms).clamp(-60_000, 60_000);
        self.backend
            .set_subtitle_delay_secs(self.subtitle_delay_ms as f64 / 1000.0)?;
        Ok(self.subtitle_delay_ms)
    }

    pub fn reset_subtitle_delay(&mut self) -> Result<(), String> {
        self.subtitle_delay_ms = 0;
        self.backend.set_subtitle_delay_secs(0.0)
    }

    pub fn adjust_audio_delay_ms(&mut self, delta_ms: i64) -> Result<i64, String> {
        self.audio_delay_ms = (self.audio_delay_ms + delta_ms).clamp(-60_000, 60_000);
        self.backend
            .set_audio_delay_secs(self.audio_delay_ms as f64 / 1000.0)?;
        Ok(self.audio_delay_ms)
    }

    pub fn reset_audio_delay(&mut self) -> Result<(), String> {
        self.audio_delay_ms = 0;
        self.backend.set_audio_delay_secs(0.0)
    }

    pub fn jump_to_chapter(&mut self, chapter_index: usize) -> Result<Option<i64>, String> {
        self.jump_to_chapter_at(chapter_index, 0)
    }

    pub fn jump_to_chapter_at(
        &mut self,
        chapter_index: usize,
        now_ms: u64,
    ) -> Result<Option<i64>, String> {
        let Some(start_ms) = self.chapters.get(chapter_index).map(|c| c.start_ms) else {
            return Ok(None);
        };
        let pos = self.seek_absolute_ms_at(start_ms, now_ms)?;
        Ok(Some(pos))
    }

    /// Jump to the next chapter if available, returning `(chapter_index, display_title)`.
    pub fn next_chapter(&mut self, now_ms: u64) -> Result<Option<(usize, String)>, String> {
        if self.chapters.is_empty() {
            return Ok(None);
        }
        let next_idx = match chapter_index_at(&self.chapters, self.position_ms) {
            Some(cur) if cur + 1 < self.chapters.len() => cur + 1,
            None => 0,
            _ => return Ok(None),
        };
        let ch = self.chapters[next_idx].clone();
        self.seek_absolute_ms_at(ch.start_ms, now_ms)?;
        let label = if ch.title.trim().is_empty() {
            format!("Chapter {}", next_idx + 1)
        } else {
            ch.title
        };
        Ok(Some((next_idx, label)))
    }

    /// Jump to the previous chapter (or restart current chapter when >3s past its start).
    pub fn previous_chapter(&mut self, now_ms: u64) -> Result<Option<(usize, String)>, String> {
        if self.chapters.is_empty() {
            return Ok(None);
        }
        let cur = chapter_index_at(&self.chapters, self.position_ms).unwrap_or(0);
        let cur_start = self.chapters[cur].start_ms;
        let target_idx = if self.position_ms.saturating_sub(cur_start) > 3_000 || cur == 0 {
            cur
        } else {
            cur - 1
        };
        let ch = self.chapters[target_idx].clone();
        self.seek_absolute_ms_at(ch.start_ms, now_ms)?;
        let label = if ch.title.trim().is_empty() {
            format!("Chapter {}", target_idx + 1)
        } else {
            ch.title
        };
        Ok(Some((target_idx, label)))
    }

    /// Cycle subtitle tracks (`Off -> Track 1 -> ... -> Off`), returning `Some(label)` or `None` for Off.
    pub fn cycle_subtitle_track(
        &mut self,
        forward: bool,
    ) -> Result<Option<Option<String>>, String> {
        let Some((next_id, label)) = cycle_subtitle_track_id(&self.tracks, forward) else {
            return Ok(None);
        };
        self.select_subtitle_track(next_id)?;
        for track in &mut self.tracks {
            if track.kind == TrackKind::Subtitle {
                track.selected = Some(track.id) == next_id;
            }
        }
        Ok(Some(label))
    }

    /// Cycle audio tracks across available audio streams, returning the newly selected label.
    pub fn cycle_audio_track(&mut self, forward: bool) -> Result<Option<String>, String> {
        let Some((next_id, label)) = cycle_audio_track_id(&self.tracks, forward) else {
            return Ok(None);
        };
        self.select_audio_track(Some(next_id))?;
        for track in &mut self.tracks {
            if track.kind == TrackKind::Audio {
                track.selected = track.id == next_id;
            }
        }
        Ok(Some(label))
    }

    /// Immediately hide controls in windowed playback when no blockers are active.
    pub fn hide_controls_now(&mut self, now_ms: u64) -> bool {
        self.controls.force_hide(now_ms)
    }

    pub fn add_external_subtitle(&mut self, path: &Path) -> Result<(), String> {
        self.backend.add_external_subtitle(path, true)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        self.pending_notifications.push(AppNotification::Info {
            message: format!("Subtitle loaded: {name}"),
        });
        Ok(())
    }

    pub fn set_aspect_ratio(&mut self, aspect: &str) -> Result<(), String> {
        self.aspect_ratio = aspect.to_owned();
        let mpv_val = if aspect == "auto" { "-1" } else { aspect };
        self.backend.set_aspect_override(mpv_val)
    }

    /// Process an asynchronous backend event.
    ///
    /// **Generation fence (`PLAYBACK-STATE-001`)**: any event tagged with a generation
    /// different from `self.active_generation` is dropped cleanly without mutating state.
    pub fn on_backend_event(&mut self, event: BackendEvent, now_ms: u64) {
        match event {
            BackendEvent::StateChanged { generation, state } => {
                if generation != self.active_generation {
                    return;
                }
                self.state = state;
                self.controls
                    .set_playing(state == PlaybackState::Playing, now_ms);
                self.try_apply_pending_resume(now_ms);
            }
            BackendEvent::PositionChanged {
                generation,
                position_ms,
            } => {
                if generation != self.active_generation {
                    return;
                }
                let clamped = if self.duration_ms > 0 {
                    position_ms.clamp(0, self.duration_ms)
                } else {
                    position_ms.max(0)
                };
                if self.seek_in_flight {
                    let near_target = self
                        .seek_target_ms
                        .is_some_and(|t| (clamped - t).abs() <= 750);
                    let timed_out = self.seek_dispatched_at_ms > 0
                        && now_ms.saturating_sub(self.seek_dispatched_at_ms) >= 1_500;
                    if near_target || timed_out {
                        self.seek_in_flight = false;
                        self.seek_target_ms = None;
                        self.position_ms = clamped;
                    } else {
                        // Drop stale pre-seek decoder timestamp so scrubber thumb never snaps backward.
                        return;
                    }
                } else {
                    self.position_ms = clamped;
                }
                if let Some(current) = self.queue.current_item() {
                    let policy = self.progress_policy();
                    self.progress.record_sample(
                        &policy,
                        &current.media.location,
                        self.position_ms,
                        self.duration_ms,
                        now_ms,
                        false,
                    );
                }
            }
            BackendEvent::SeekCompleted {
                generation,
                position_ms,
            } => {
                if generation != self.active_generation {
                    return;
                }
                self.seek_in_flight = false;
                self.seek_target_ms = None;
                self.position_ms = if self.duration_ms > 0 {
                    position_ms.clamp(0, self.duration_ms)
                } else {
                    position_ms.max(0)
                };
                if let Some(current) = self.queue.current_item() {
                    let policy = self.progress_policy();
                    self.progress.record_sample(
                        &policy,
                        &current.media.location,
                        self.position_ms,
                        self.duration_ms,
                        now_ms,
                        false,
                    );
                }
            }
            BackendEvent::DurationChanged {
                generation,
                duration_ms,
            } => {
                if generation != self.active_generation {
                    return;
                }
                if (self.duration_ms - duration_ms).abs() > 50 || self.duration_ms == 0 {
                    let prev_dur = self.duration_ms;
                    self.duration_ms = duration_ms.max(0);
                    if !self.raw_chapters.is_empty() {
                        self.chapters = sanitize_chapters(&self.raw_chapters, self.duration_ms);
                    }
                    if prev_dur == 0
                        && self.duration_ms > 0
                        && self.settings.show_recent
                        && let Some(ref db) = self.db
                        && let Some(current) = self.queue.current_item()
                        && current.origin.is_none()
                    {
                        let mut rec = MediaRecord::minimal(
                            current.media.location.clone(),
                            current.media.media_kind,
                        );
                        rec.title = current.media.title.clone();
                        rec.duration_ms = self.duration_ms;
                        let entry = RecentEntry {
                            id: QueueOrigin::entry_id_for(
                                RecentKind::SingleMedia,
                                &current.media.location,
                            ),
                            kind: RecentKind::SingleMedia,
                            source_id: current.media.location.clone(),
                            title: current.media.title.clone(),
                            subtitle: current.media.subtitle_caption.clone(),
                            last_played_unix_ms: now_unix_ms(),
                            media_record: Some(rec),
                            duration_ms: self.duration_ms,
                            resume_position_ms: self
                                .progress
                                .get_position_ms(&current.media.location),
                        };
                        let _ = db.upsert_recent_entry(&entry, None, MAX_RECENT_ENTRIES);
                    }
                }
            }
            BackendEvent::SeekableChanged {
                generation,
                seekable,
            } => {
                if generation != self.active_generation {
                    return;
                }
                self.seekable = seekable;
                self.try_apply_pending_resume(now_ms);
            }
            BackendEvent::BufferingChanged {
                generation,
                buffering,
                percent,
            } => {
                if generation != self.active_generation {
                    return;
                }
                self.buffering = buffering;
                self.buffering_percent = percent;
            }
            BackendEvent::VolumeChanged { volume, muted } => {
                self.settings.volume = volume.round().clamp(0.0, 200.0) as i32;
                self.settings.muted = muted;
            }
            BackendEvent::SpeedChanged { speed } => {
                self.speed = speed;
            }
            BackendEvent::TracksChanged { generation, tracks } => {
                if generation != self.active_generation {
                    return;
                }
                self.tracks = tracks;
                self.apply_preferred_subtitle_once();
            }
            BackendEvent::ChaptersChanged {
                generation,
                chapters,
            } => {
                if generation != self.active_generation {
                    return;
                }
                self.raw_chapters = chapters;
                self.chapters = sanitize_chapters(&self.raw_chapters, self.duration_ms);
            }
            BackendEvent::MediaLoaded { generation } => {
                if generation != self.active_generation {
                    return;
                }
                self.last_error = None;
                self.attach_discovered_subtitles();
                self.try_apply_pending_resume(now_ms);
            }
            BackendEvent::MediaEnded { generation } => {
                if generation != self.active_generation {
                    return;
                }
                self.flush_current_progress(now_ms);
                match self.queue.handle_media_ended() {
                    NavigationAction::RestartCurrent => {
                        let _ = self.seek_absolute_ms_at(0, now_ms);
                        let _ = self.backend.play();
                        self.state = PlaybackState::Playing;
                        self.controls.set_playing(true, now_ms);
                    }
                    NavigationAction::SelectIndex(_) => {
                        let _ = self.open_current_queue_item(now_ms);
                    }
                    _ => {
                        self.state = PlaybackState::Ended;
                        self.controls.set_playing(false, now_ms);
                    }
                }
            }
            BackendEvent::MediaFailed {
                generation,
                message,
            } => {
                if generation != self.active_generation {
                    return;
                }
                self.state = PlaybackState::Error;
                self.controls.set_playing(false, now_ms);
                self.last_error = Some(message.clone());
                self.pending_notifications
                    .push(AppNotification::Error { message });
            }
        }
    }

    /// Flush dirty progress snapshot to SQLite (call on pause, switch, and app exit).
    pub fn flush_progress_to_disk(&mut self) {
        if !self.progress.is_dirty() {
            return;
        }
        if let Some(ref db) = self.db {
            if let Err(err) = db.replace_playback_progress(&self.progress.snapshot()) {
                warn!(error = %err, "failed to flush playback progress to SQLite");
            } else {
                self.progress.mark_clean();
            }
        }
    }

    pub fn flush_current_progress(&mut self, now_ms: u64) {
        self.flush_progress_for_index(self.queue.current_index(), now_ms);
    }

    fn flush_progress_for_index(&mut self, index: Option<usize>, now_ms: u64) {
        if let Some(current) = index.and_then(|i| self.queue.items().get(i)) {
            let policy = self.progress_policy();
            self.progress.record_sample(
                &policy,
                &current.media.location,
                self.position_ms,
                self.duration_ms,
                now_ms,
                true,
            );
        }
        self.flush_progress_to_disk();
    }

    fn progress_policy(&self) -> ProgressPolicy {
        ProgressPolicy {
            persist_enabled: self.settings.persist_playback_position,
            ..ProgressPolicy::default()
        }
    }

    fn open_current_queue_item(&mut self, now_ms: u64) -> Result<(), String> {
        let Some(current) = self.queue.current_item().cloned() else {
            return Err("no active queue item".to_owned());
        };
        self.position_ms = 0;
        self.duration_ms = current.media.duration_ms.unwrap_or(0);
        self.seekable = false;
        self.tracks.clear();
        self.raw_chapters.clear();
        self.chapters.clear();
        self.last_error = None;
        self.preferred_sub_applied = false;
        self.cancel_pending_resume();
        self.seek_in_flight = false;
        self.seek_target_ms = None;
        if self.subtitle_delay_ms != 0 {
            self.subtitle_delay_ms = 0;
            let _ = self.backend.set_subtitle_delay_secs(0.0);
        }
        if self.audio_delay_ms != 0 {
            self.audio_delay_ms = 0;
            let _ = self.backend.set_audio_delay_secs(0.0);
        }
        self.controls.is_audio_only = current.media.media_kind == MediaKind::Music;

        let gen_id = self.backend.open(&current.media.location, false)?;
        self.active_generation = gen_id;
        self.state = PlaybackState::Opening;
        self.controls.on_user_interaction(now_ms);

        // Resume rule (`PLAYBACK-RESUME-001`)
        if self.settings.persist_playback_position {
            let saved_ms = self.progress.get_position_ms(&current.media.location);
            if saved_ms > 0 {
                if self.settings.auto_resume_playback {
                    self.pending_resume_ms = Some(saved_ms);
                } else {
                    self.pending_notifications
                        .push(AppNotification::ResumeAvailable {
                            location: current.media.location.clone(),
                            position_ms: saved_ms,
                        });
                }
            }
        }

        // Record recent entry if enabled (`QUEUE-ORIGIN-001`)
        if self.settings.show_recent
            && let Some(ref db) = self.db
        {
            let entry = if let Some(origin) = &current.origin {
                RecentEntry {
                    id: origin.entry_id(),
                    kind: origin.kind,
                    source_id: origin.source_id.clone(),
                    title: origin.title.clone(),
                    subtitle: origin.subtitle.clone(),
                    last_played_unix_ms: now_unix_ms(),
                    media_record: None,
                    duration_ms: 0,
                    resume_position_ms: 0,
                }
            } else {
                RecentEntry {
                    id: QueueOrigin::entry_id_for(RecentKind::SingleMedia, &current.media.location),
                    kind: RecentKind::SingleMedia,
                    source_id: current.media.location.clone(),
                    title: current.media.title.clone(),
                    subtitle: current.media.subtitle_caption.clone(),
                    last_played_unix_ms: now_unix_ms(),
                    media_record: None,
                    duration_ms: self.duration_ms,
                    resume_position_ms: self.progress.get_position_ms(&current.media.location),
                }
            };
            if let Err(err) = db.upsert_recent_entry(&entry, None, MAX_RECENT_ENTRIES) {
                warn!(error = %err, "failed to record recent entry");
            }
        }

        Ok(())
    }

    fn cancel_pending_resume(&mut self) {
        self.pending_resume_ms = None;
        self.pending_notifications
            .retain(|n| !matches!(n, AppNotification::ResumeAvailable { .. }));
    }

    fn try_apply_pending_resume(&mut self, now_ms: u64) {
        let Some(pos) = self.pending_resume_ms else {
            return;
        };
        if self.seekable && !matches!(self.state, PlaybackState::Idle | PlaybackState::Opening) {
            self.pending_resume_ms = None;
            let _ = self.seek_absolute_ms_at(pos, now_ms);
        }
    }

    fn attach_discovered_subtitles(&mut self) {
        let Some(current) = self.queue.current_item() else {
            return;
        };
        if is_non_file_uri(&current.media.location) {
            return;
        }
        let subs: Vec<PathBuf> = discover_sibling_subtitles(Path::new(&current.media.location));
        for sub in subs {
            let _ = self.backend.add_external_subtitle(&sub, false);
        }
    }

    fn apply_preferred_subtitle_once(&mut self) {
        if self.preferred_sub_applied
            || self.settings.preferred_subtitle_languages.trim().is_empty()
        {
            return;
        }
        let subs: Vec<MediaTrack> = self
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Subtitle)
            .cloned()
            .collect();
        if subs.is_empty() {
            return;
        }
        self.preferred_sub_applied = true;
        if let Some(idx) =
            find_preferred_subtitle_index(&subs, &self.settings.preferred_subtitle_languages)
        {
            let _ = self.backend.set_subtitle_track(Some(subs[idx].id));
        }
    }
}

/// Deterministic mock backend for testing state transitions, generation fencing,
/// resume rules, and error recovery without requiring a media DLL.
#[derive(Debug, Default)]
pub struct MockBackend {
    pub generation: u64,
    pub opened: Vec<String>,
    pub seeks: Vec<i64>,
    pub selected_sub: Option<i64>,
    pub selected_audio: Option<i64>,
    pub external_subs: Vec<PathBuf>,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub paused: bool,
    pub stopped_count: usize,
    pub frame_step_forward_count: usize,
    pub frame_step_backward_count: usize,
    pub set_volume_calls: usize,
    pub set_muted_calls: usize,
    pub set_sub_delay_calls: usize,
    pub set_audio_delay_calls: usize,
}

impl PlaybackBackend for MockBackend {
    fn open(&mut self, location: &str, start_paused: bool) -> Result<SessionGeneration, String> {
        self.generation += 1;
        self.opened.push(location.to_owned());
        self.paused = start_paused;
        Ok(SessionGeneration(self.generation))
    }
    fn play(&mut self) -> Result<(), String> {
        self.paused = false;
        Ok(())
    }
    fn pause(&mut self) -> Result<(), String> {
        self.paused = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<(), String> {
        self.stopped_count += 1;
        Ok(())
    }
    fn seek_absolute_ms(&mut self, position_ms: i64) -> Result<(), String> {
        self.seeks.push(position_ms);
        Ok(())
    }
    fn frame_step_forward(&mut self) -> Result<(), String> {
        self.frame_step_forward_count += 1;
        Ok(())
    }
    fn frame_step_backward(&mut self) -> Result<(), String> {
        self.frame_step_backward_count += 1;
        Ok(())
    }
    fn set_volume(&mut self, volume: f64) -> Result<(), String> {
        self.volume = volume;
        self.set_volume_calls += 1;
        Ok(())
    }
    fn set_muted(&mut self, muted: bool) -> Result<(), String> {
        self.muted = muted;
        self.set_muted_calls += 1;
        Ok(())
    }
    fn set_speed(&mut self, speed: f64) -> Result<(), String> {
        self.speed = speed;
        Ok(())
    }
    fn set_audio_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        self.selected_audio = track_id;
        Ok(())
    }
    fn set_subtitle_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        self.selected_sub = track_id;
        Ok(())
    }
    fn set_subtitle_delay_secs(&mut self, _delay_secs: f64) -> Result<(), String> {
        self.set_sub_delay_calls += 1;
        Ok(())
    }
    fn set_audio_delay_secs(&mut self, _delay_secs: f64) -> Result<(), String> {
        self.set_audio_delay_calls += 1;
        Ok(())
    }
    fn add_external_subtitle(&mut self, path: &Path, _select: bool) -> Result<(), String> {
        self.external_subs.push(path.to_path_buf());
        Ok(())
    }
    fn set_aspect_override(&mut self, _aspect: &str) -> Result<(), String> {
        Ok(())
    }
    fn screenshot_to_file(
        &mut self,
        _output_path: &Path,
        _include_subtitles: bool,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn stale_generation_events_cannot_contaminate_new_session() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec!["first.mkv".to_owned()], 0, None, 1_000)
            .unwrap();
        let gen1 = SessionGeneration(1);

        ctrl.open_locations(vec!["second.mkv".to_owned()], 0, None, 2_000)
            .unwrap();
        let gen2 = SessionGeneration(2);

        // Stale error & position from gen1 must be completely ignored
        ctrl.on_backend_event(
            BackendEvent::MediaFailed {
                generation: gen1,
                message: "stale failure".to_owned(),
            },
            2_100,
        );
        ctrl.on_backend_event(
            BackendEvent::PositionChanged {
                generation: gen1,
                position_ms: 99_000,
            },
            2_100,
        );
        assert_eq!(ctrl.snapshot().state, PlaybackState::Opening);
        assert_eq!(ctrl.snapshot().position_ms, 0);
        assert!(ctrl.drain_notifications().is_empty());

        // Active gen2 events apply normally
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: gen2,
                duration_ms: 180_000,
            },
            2_200,
        );
        ctrl.on_backend_event(
            BackendEvent::StateChanged {
                generation: gen2,
                state: PlaybackState::Playing,
            },
            2_200,
        );
        assert_eq!(ctrl.snapshot().state, PlaybackState::Playing);
        assert_eq!(ctrl.snapshot().duration_ms, 180_000);
    }

    #[test]
    fn stale_scrub_and_resume_cannot_override_newer_input_or_reopened_file() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec!["a.mp4".into()], 0, None, 0)
            .unwrap();
        let first = ctrl.snapshot();
        ctrl.seek_from_snapshot(first.generation, None, 45_000, 10)
            .unwrap();
        ctrl.seek_from_snapshot(first.generation, Some(first.seek_seq), 80_000, 20)
            .unwrap();
        ctrl.retry_current(30).unwrap();
        ctrl.seek_from_snapshot(first.generation, None, 65_000, 40)
            .unwrap();
        assert_eq!(ctrl.backend().seeks, [45_000]);
        let current = ctrl.snapshot();
        ctrl.seek_from_snapshot(current.generation, Some(current.seek_seq), 80_000, 50)
            .unwrap();
        assert_eq!(ctrl.backend().seeks, [45_000, 80_000]);
    }

    #[test]
    fn previous_saves_the_outgoing_item_before_switching() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        let mut ctrl = PlayerController::new(
            MockBackend::default(),
            Some(db.clone()),
            AppSettings::default(),
        );
        ctrl.open_locations(vec!["a.mp4".into(), "b.mp4".into()], 0, None, 0)
            .unwrap();
        ctrl.duration_ms = 100_000;
        ctrl.seek_absolute_ms_at(40_000, 100).unwrap();
        ctrl.next_track(200).unwrap();
        ctrl.duration_ms = 100_000;
        ctrl.pause(300).unwrap();
        ctrl.seek_absolute_ms_at(70_000, 400).unwrap();
        assert_eq!(
            ctrl.previous_track(500).unwrap(),
            NavigationAction::SelectIndex(0)
        );
        let saved = db.load_playback_progress().unwrap();
        assert_eq!(
            saved
                .iter()
                .map(|p| (p.location.as_str(), p.position_ms))
                .collect::<Vec<_>>(),
            [("b.mp4", 70_000), ("a.mp4", 40_000)]
        );
        assert!(matches!(
            ctrl.drain_notifications().as_slice(),
            [AppNotification::ResumeAvailable {
                position_ms: 40_000,
                ..
            }]
        ));
    }

    #[test]
    fn new_selection_and_manual_seek_supersede_undelivered_resume() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.progress.update("a.mp4", 40_000, 0);
        ctrl.progress.update("b.mp4", 70_000, 0);
        ctrl.open_locations(vec!["a.mp4".into(), "b.mp4".into()], 0, None, 10)
            .unwrap();
        ctrl.next_track(20).unwrap();
        assert!(matches!(
            ctrl.drain_notifications().as_slice(),
            [AppNotification::ResumeAvailable {
                position_ms: 70_000,
                ..
            }]
        ));
        ctrl.retry_current(30).unwrap();
        ctrl.seek_absolute_ms_at(20_000, 40).unwrap();
        assert!(!ctrl.has_pending_notifications());

        ctrl.settings.auto_resume_playback = true;
        ctrl.retry_current(50).unwrap();
        ctrl.seek_absolute_ms_at(30_000, 60).unwrap();
        let generation = ctrl.active_generation;
        ctrl.on_backend_event(
            BackendEvent::SeekableChanged {
                generation,
                seekable: true,
            },
            70,
        );
        ctrl.on_backend_event(
            BackendEvent::StateChanged {
                generation,
                state: PlaybackState::Playing,
            },
            80,
        );
        assert_eq!(ctrl.backend().seeks, [20_000, 30_000]);
    }

    #[test]
    fn resume_persists_to_sqlite_and_auto_resumes_on_reopen() {
        let dir = tempdir().unwrap();
        let db = CineveilDb::open_in_folder(dir.path()).unwrap();
        let settings = AppSettings {
            auto_resume_playback: true,
            ..AppSettings::default()
        };

        {
            let mut ctrl =
                PlayerController::new(MockBackend::default(), Some(db.clone()), settings.clone());
            ctrl.open_locations(vec![r"C:\Films\Dune.mkv".to_owned()], 0, None, 1_000)
                .unwrap();
            let g = SessionGeneration(1);
            ctrl.on_backend_event(
                BackendEvent::DurationChanged {
                    generation: g,
                    duration_ms: 600_000,
                },
                1_100,
            );
            ctrl.on_backend_event(
                BackendEvent::StateChanged {
                    generation: g,
                    state: PlaybackState::Playing,
                },
                1_100,
            );
            ctrl.on_backend_event(
                BackendEvent::PositionChanged {
                    generation: g,
                    position_ms: 125_000,
                },
                5_000,
            );
            ctrl.pause(5_500).unwrap(); // flushes to SQLite!
        }

        // Reopen in brand new controller -> auto-resumes once seekable & playing!
        let mut ctrl2 = PlayerController::new(MockBackend::default(), Some(db), settings);
        ctrl2
            .open_locations(vec![r"C:\Films\Dune.mkv".to_owned()], 0, None, 10_000)
            .unwrap();
        let g = SessionGeneration(1);
        ctrl2.on_backend_event(
            BackendEvent::SeekableChanged {
                generation: g,
                seekable: true,
            },
            10_100,
        );
        ctrl2.on_backend_event(
            BackendEvent::StateChanged {
                generation: g,
                state: PlaybackState::Playing,
            },
            10_200,
        );
        assert_eq!(ctrl2.backend().seeks, vec![125_000]);
    }

    #[test]
    fn preferred_subtitle_and_eof_list_repeat_work_end_to_end() {
        let settings = AppSettings {
            preferred_subtitle_languages: "zh,en".to_owned(),
            repeat_mode: RepeatMode::List,
            ..AppSettings::default()
        };

        let mut ctrl = PlayerController::new(MockBackend::default(), None, settings);
        ctrl.open_locations(vec!["a.mkv".to_owned(), "b.mkv".to_owned()], 0, None, 1_000)
            .unwrap();
        let g1 = SessionGeneration(1);

        ctrl.on_backend_event(
            BackendEvent::TracksChanged {
                generation: g1,
                tracks: vec![
                    MediaTrack {
                        id: 1,
                        kind: TrackKind::Subtitle,
                        title: "English".to_owned(),
                        language: "en".to_owned(),
                        codec: "srt".to_owned(),
                        selected: false,
                        external: false,
                        default_track: false,
                    },
                    MediaTrack {
                        id: 2,
                        kind: TrackKind::Subtitle,
                        title: "Chinese".to_owned(),
                        language: "zh".to_owned(),
                        codec: "ass".to_owned(),
                        selected: false,
                        external: false,
                        default_track: false,
                    },
                ],
            },
            1_100,
        );
        assert_eq!(ctrl.backend().selected_sub, Some(2));

        // EOF on track 0 advances to track 1; EOF on track 1 wraps to track 0
        ctrl.on_backend_event(BackendEvent::MediaEnded { generation: g1 }, 2_000);
        assert_eq!(ctrl.snapshot().current_index, Some(1));
        ctrl.on_backend_event(
            BackendEvent::MediaEnded {
                generation: SessionGeneration(2),
            },
            3_000,
        );
        assert_eq!(ctrl.snapshot().current_index, Some(0));
    }

    #[test]
    fn clear_queue_move_item_delay_reset_and_chapter_jump_work() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(
            vec!["a.mkv".to_owned(), "b.mkv".to_owned(), "c.mkv".to_owned()],
            0,
            None,
            1_000,
        )
        .unwrap();
        assert_eq!(ctrl.queue().len(), 3);
        assert!(ctrl.move_queue_item(2, 0));
        assert_eq!(ctrl.queue().items()[0].media.location, "c.mkv");
        assert_eq!(ctrl.snapshot().current_index, Some(1));

        let g = SessionGeneration(1);
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: g,
                duration_ms: 120_000,
            },
            1_050,
        );
        ctrl.on_backend_event(
            BackendEvent::ChaptersChanged {
                generation: g,
                chapters: vec![
                    RawChapter {
                        start_ms: 0,
                        duration_ms: 0,
                        title: "Intro".to_owned(),
                    },
                    RawChapter {
                        start_ms: 45_000,
                        duration_ms: 0,
                        title: "Act II".to_owned(),
                    },
                ],
            },
            1_100,
        );
        assert_eq!(ctrl.jump_to_chapter(1).unwrap(), Some(45_000));
        assert_eq!(ctrl.snapshot().position_ms, 45_000);

        ctrl.adjust_subtitle_delay_ms(300).unwrap();
        ctrl.adjust_audio_delay_ms(-150).unwrap();
        assert_eq!(ctrl.snapshot().subtitle_delay_ms, 300);
        assert_eq!(ctrl.snapshot().audio_delay_ms, -150);
        ctrl.reset_subtitle_delay().unwrap();
        ctrl.reset_audio_delay().unwrap();
        assert_eq!(ctrl.snapshot().subtitle_delay_ms, 0);
        assert_eq!(ctrl.snapshot().audio_delay_ms, 0);

        ctrl.clear_queue(2_000).unwrap();
        assert!(ctrl.queue().is_empty());
        assert_eq!(ctrl.snapshot().state, PlaybackState::Idle);
    }

    #[test]
    fn seek_completed_fences_stale_positions_and_generations() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec!["C:\\Media\\film.mkv".to_owned()], 0, None, 100)
            .unwrap();
        let gen1 = ctrl.active_generation;
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: gen1,
                duration_ms: 600_000,
            },
            110,
        );
        ctrl.on_backend_event(
            BackendEvent::PositionChanged {
                generation: gen1,
                position_ms: 10_000,
            },
            120,
        );

        // User seeks to 240s; an in-flight pre-seek timestamp at 10.5s must not snap thumb back.
        ctrl.seek_absolute_ms_at(240_000, 200).unwrap();
        assert!(ctrl.snapshot().seeking);
        assert_eq!(ctrl.snapshot().position_ms, 240_000);

        ctrl.on_backend_event(
            BackendEvent::PositionChanged {
                generation: gen1,
                position_ms: 10_500,
            },
            220,
        );
        assert!(ctrl.snapshot().seeking);
        assert_eq!(ctrl.snapshot().position_ms, 240_000);

        // Stale-generation SeekCompleted is ignored.
        ctrl.on_backend_event(
            BackendEvent::SeekCompleted {
                generation: SessionGeneration(gen1.0 + 99),
                position_ms: 500_000,
            },
            230,
        );
        assert!(ctrl.snapshot().seeking);
        assert_eq!(ctrl.snapshot().position_ms, 240_000);

        // Matching SeekCompleted settles decoder-confirmed keyframe position.
        ctrl.on_backend_event(
            BackendEvent::SeekCompleted {
                generation: gen1,
                position_ms: 239_840,
            },
            260,
        );
        assert!(!ctrl.snapshot().seeking);
        assert_eq!(ctrl.snapshot().position_ms, 239_840);
    }

    #[test]
    fn chapter_stepping_track_cycling_and_audio_only_snapshot_work() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec!["C:\\Music\\track.flac".to_owned()], 0, None, 100)
            .unwrap();
        assert!(ctrl.snapshot().is_audio_only);
        // Audio-only controls never auto-hide even if force_hide is requested
        assert!(!ctrl.hide_controls_now(200));

        ctrl.open_locations(vec!["C:\\Video\\movie.mkv".to_owned()], 0, None, 300)
            .unwrap();
        assert!(!ctrl.snapshot().is_audio_only);
        let gen2 = ctrl.active_generation;
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: gen2,
                duration_ms: 300_000,
            },
            310,
        );
        ctrl.on_backend_event(
            BackendEvent::ChaptersChanged {
                generation: gen2,
                chapters: vec![
                    RawChapter {
                        start_ms: 0,
                        duration_ms: 100_000,
                        title: "Intro".to_owned(),
                    },
                    RawChapter {
                        start_ms: 100_000,
                        duration_ms: 100_000,
                        title: "Act II".to_owned(),
                    },
                    RawChapter {
                        start_ms: 200_000,
                        duration_ms: 100_000,
                        title: "Finale".to_owned(),
                    },
                ],
            },
            320,
        );
        let (idx, title) = ctrl.next_chapter(330).unwrap().unwrap();
        assert_eq!((idx, title.as_str()), (1, "Act II"));
        assert_eq!(ctrl.snapshot().position_ms, 100_000);

        // Moving 5s into Act II -> previous_chapter restarts Act II; at start -> steps back to Intro
        ctrl.seek_absolute_ms_at(105_000, 340).unwrap();
        let (idx, _) = ctrl.previous_chapter(350).unwrap().unwrap();
        assert_eq!(idx, 1);
        assert_eq!(ctrl.snapshot().position_ms, 100_000);
        let (idx, title) = ctrl.previous_chapter(360).unwrap().unwrap();
        assert_eq!((idx, title.as_str()), (0, "Intro"));

        // Subtitle & Audio cycling updates tracks state cleanly
        ctrl.on_backend_event(
            BackendEvent::TracksChanged {
                generation: gen2,
                tracks: vec![
                    MediaTrack {
                        id: 1,
                        kind: TrackKind::Audio,
                        title: "Original".to_owned(),
                        language: "jpn".to_owned(),
                        codec: "flac".to_owned(),
                        selected: true,
                        external: false,
                        default_track: true,
                    },
                    MediaTrack {
                        id: 2,
                        kind: TrackKind::Audio,
                        title: "Commentary".to_owned(),
                        language: "eng".to_owned(),
                        codec: "aac".to_owned(),
                        selected: false,
                        external: false,
                        default_track: false,
                    },
                    MediaTrack {
                        id: 5,
                        kind: TrackKind::Subtitle,
                        title: "English".to_owned(),
                        language: "eng".to_owned(),
                        codec: "ass".to_owned(),
                        selected: false,
                        external: false,
                        default_track: false,
                    },
                ],
            },
            370,
        );
        assert!(ctrl.cycle_subtitle_track(true).unwrap().unwrap().is_some());
        assert!(ctrl.cycle_subtitle_track(true).unwrap().unwrap().is_none());
        let aud = ctrl.cycle_audio_track(true).unwrap().unwrap();
        assert!(aud.contains("Commentary"));
    }

    #[test]
    fn chapters_before_duration_resanitize_and_frame_step_pauses_cleanly() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec![r"C:\Media\chapters.mkv".to_owned()], 0, None, 100)
            .unwrap();
        let session = ctrl.active_generation;
        ctrl.on_backend_event(
            BackendEvent::MediaLoaded {
                generation: session,
            },
            110,
        );
        ctrl.on_backend_event(
            BackendEvent::StateChanged {
                generation: session,
                state: PlaybackState::Playing,
            },
            115,
        );
        assert_eq!(ctrl.state(), PlaybackState::Playing);
        // Zero-delay reset skipped on first open when already 0.0
        assert_eq!(ctrl.backend().set_sub_delay_calls, 0);
        assert_eq!(ctrl.backend().set_audio_delay_calls, 0);

        // Chapters arrive BEFORE DurationChanged (common in libmpv startup)
        ctrl.on_backend_event(
            BackendEvent::ChaptersChanged {
                generation: session,
                chapters: vec![
                    RawChapter {
                        start_ms: 0,
                        duration_ms: 0,
                        title: "Opening".to_owned(),
                    },
                    RawChapter {
                        start_ms: 50_000,
                        duration_ms: 0,
                        title: "Main".to_owned(),
                    },
                ],
            },
            120,
        );
        // Duration arrives later -> chapters re-sanitized to exact full range
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: session,
                duration_ms: 120_000,
            },
            130,
        );
        assert_eq!(ctrl.chapters().len(), 2);
        assert_eq!(ctrl.chapters()[0].duration_ms, 50_000);
        assert_eq!(ctrl.chapters()[1].duration_ms, 70_000);

        // Frame step transitions Playing -> Paused and calls backend
        ctrl.frame_step(true, 140).unwrap();
        assert_eq!(ctrl.state(), PlaybackState::Paused);
        assert_eq!(ctrl.backend().frame_step_forward_count, 1);
        ctrl.frame_step(false, 150).unwrap();
        assert_eq!(ctrl.backend().frame_step_backward_count, 1);

        // Unchanged volume/settings updates do not emit redundant FFI traffic
        let vol_calls_before = ctrl.backend().set_volume_calls;
        let current_vol = ctrl.settings().volume;
        ctrl.set_volume(current_vol).unwrap();
        assert_eq!(ctrl.backend().set_volume_calls, vol_calls_before);
        let mute_calls_before = ctrl.backend().set_muted_calls;
        let unchanged_settings = ctrl.settings().clone();
        ctrl.update_settings(unchanged_settings);
        assert_eq!(ctrl.backend().set_volume_calls, vol_calls_before);
        assert_eq!(ctrl.backend().set_muted_calls, mute_calls_before);
    }

    #[test]
    fn seeking_back_from_ended_and_track_repeat_restore_playing_state() {
        let mut ctrl = PlayerController::new(MockBackend::default(), None, AppSettings::default());
        ctrl.open_locations(vec![r"C:\Movies\clip.mkv".to_owned()], 0, None, 100)
            .unwrap();
        let g1 = ctrl.active_generation;
        ctrl.on_backend_event(
            BackendEvent::DurationChanged {
                generation: g1,
                duration_ms: 20_000,
            },
            110,
        );
        ctrl.on_backend_event(
            BackendEvent::StateChanged {
                generation: g1,
                state: PlaybackState::Ended,
            },
            20_000,
        );
        ctrl.on_backend_event(BackendEvent::MediaEnded { generation: g1 }, 20_000);
        assert_eq!(ctrl.state(), PlaybackState::Ended);
        assert!(!ctrl.controls().is_playing);

        // Seeking backward from Ended must immediately restore Playing + controls auto-hide eligibility.
        ctrl.seek_absolute_ms_at(5_000, 20_500).unwrap();
        assert_eq!(ctrl.state(), PlaybackState::Playing);
        assert!(ctrl.controls().is_playing);

        // RepeatMode::Track MediaEnded must also keep controls.is_playing == true.
        ctrl.queue.set_repeat_mode(RepeatMode::Track);
        ctrl.on_backend_event(
            BackendEvent::StateChanged {
                generation: g1,
                state: PlaybackState::Ended,
            },
            40_000,
        );
        ctrl.on_backend_event(BackendEvent::MediaEnded { generation: g1 }, 40_000);
        assert_eq!(ctrl.state(), PlaybackState::Playing);
        assert!(ctrl.controls().is_playing);
    }
}
