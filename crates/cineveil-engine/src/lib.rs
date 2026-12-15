//! Safe, typed playback engine adapter over `libmpv-2.dll`.

pub mod ffi;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use cineveil_core::controller::{BackendEvent, PlaybackBackend};
use cineveil_core::{MediaTrack, PlaybackState, RawChapter, SessionGeneration, TrackKind};
use ffi::{
    FfiError, LibMpvApi, MPV_END_FILE_REASON_EOF, MPV_END_FILE_REASON_ERROR, MPV_FORMAT_DOUBLE,
    MPV_FORMAT_FLAG, MPV_FORMAT_STRING, MpvContext, PropertyValue, RawEvent,
};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

const PROP_TIME_POS: u64 = 1;
const PROP_DURATION: u64 = 2;
const PROP_PAUSE: u64 = 3;
const PROP_PAUSED_FOR_CACHE: u64 = 4;
const PROP_SEEKABLE: u64 = 6;
const PROP_VOLUME: u64 = 7;
const PROP_MUTE: u64 = 8;
const PROP_SPEED: u64 = 9;
const PROP_EOF_REACHED: u64 = 10;
const PROP_TRACK_LIST: u64 = 11;
const PROP_CHAPTER_LIST: u64 = 12;

/// Configuration for creating a `libmpv` engine instance.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Optional explicit path to `libmpv-2.dll`.
    pub libmpv_path: Option<PathBuf>,
    /// Native Win32 HWND (`isize`) for direct GPU presentation (`wid`).
    /// When `None`, runs with `vo=null` (headless test/probe mode).
    pub window_handle: Option<isize>,
    /// Preferred video output backend (`gpu-next` preferred on Windows 11 D3D11).
    pub video_output: String,
    /// Preferred GPU API (`d3d11` on Windows).
    pub gpu_api: String,
    /// Hardware decode policy (`auto-safe` -> D3D11VA/DXVA2 with safe SW fallback).
    pub hwdec: String,
    /// Enable HDR colorspace hint passthrough when supported by display & VO.
    pub target_colorspace_hint: bool,
    /// Disable audio output (useful for automated headless tests).
    pub mute_audio_device: bool,
    /// Optional directory for persistent `libmpv` GPU shader cache (keeps portable installs self-contained).
    pub shader_cache_dir: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            libmpv_path: None,
            window_handle: None,
            video_output: "gpu-next".to_owned(),
            gpu_api: "d3d11".to_owned(),
            hwdec: "auto-safe".to_owned(),
            target_colorspace_hint: true,
            mute_audio_device: false,
            shader_cache_dir: None,
        }
    }
}

/// Snapshot of runtime video/color/decoder telemetry from the active stream.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoTelemetry {
    pub mpv_version: String,
    pub ffmpeg_version: String,
    pub current_vo: String,
    pub hwdec_current: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub pixel_format: String,
    pub primaries: String,
    pub gamma: String,
    pub sig_peak: f64,
    pub colormatrix: String,
    pub is_hdr: bool,
    pub dropped_frames: i64,
}

/// Structured engine event emitted asynchronously from the single libmpv event thread.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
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
    VideoReconfig {
        generation: SessionGeneration,
        telemetry: Box<VideoTelemetry>,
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
        code: i32,
        message: String,
    },
    EngineLog {
        prefix: String,
        level: String,
        text: String,
    },
    CommandReply {
        request_id: u64,
        ok: bool,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Ffi(#[from] FfiError),
    #[error(
        "engine initialization failed with primary VO `{primary}` ({primary_err}) and fallback `{fallback}` ({fallback_err})"
    )]
    InitFallbackFailed {
        primary: String,
        primary_err: String,
        fallback: String,
        fallback_err: String,
    },
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// Bounded mapping from libmpv `playlist_entry_id` to `SessionGeneration` so draining events
/// from a superseded or fast-failing file are never mis-tagged with a newly opened session.
#[derive(Default)]
struct EntryGenTracker {
    entries: VecDeque<(i64, SessionGeneration)>,
    max_known_entry_id: i64,
}

impl EntryGenTracker {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(32),
            max_known_entry_id: 0,
        }
    }

    fn record(&mut self, entry_id: i64, gen_id: SessionGeneration) {
        if entry_id <= 0 {
            return;
        }
        if entry_id > self.max_known_entry_id {
            self.max_known_entry_id = entry_id;
        }
        // Any earlier entry_id speculatively associated with `gen_id` (e.g. a delayed
        // StartFile from a fast-failing superseded item arriving after `generation` bumped)
        // cannot belong to `gen_id` once the real `entry_id` is recorded — fence it as stale.
        for (eid, g) in &mut self.entries {
            if *eid < entry_id && *g == gen_id {
                *g = SessionGeneration(0);
            }
        }
        if let Some(slot) = self
            .entries
            .iter_mut()
            .rev()
            .find(|(eid, _)| *eid == entry_id)
        {
            slot.1 = gen_id;
            return;
        }
        if self.entries.len() >= 32 {
            self.entries.pop_front();
        }
        self.entries.push_back((entry_id, gen_id));
    }

    fn lookup(&self, entry_id: i64) -> Option<SessionGeneration> {
        if entry_id <= 0 {
            return None;
        }
        self.entries
            .iter()
            .rev()
            .find_map(|&(eid, g)| (eid == entry_id).then_some(g))
    }

    fn resolve_start(
        &mut self,
        entry_id: i64,
        current_gen: SessionGeneration,
    ) -> SessionGeneration {
        if let Some(g) = self.lookup(entry_id) {
            return g;
        }
        if entry_id > 0 && entry_id < self.max_known_entry_id {
            return SessionGeneration(0);
        }
        if entry_id > 0 {
            self.record(entry_id, current_gen);
        }
        current_gen
    }

    fn resolve_end(
        &self,
        entry_id: i64,
        active_entry_id: i64,
        active_gen: SessionGeneration,
    ) -> SessionGeneration {
        if let Some(g) = self.lookup(entry_id) {
            return g;
        }
        if entry_id > 0 && entry_id == active_entry_id {
            return active_gen;
        }
        SessionGeneration(0)
    }
}

type EntryGenMap = Arc<Mutex<EntryGenTracker>>;

#[derive(Clone)]
struct StaticEngineInfo {
    mpv_version: String,
    ffmpeg_version: String,
}

/// Thread-safe handle to a running `libmpv` instance with dedicated single-consumer event pump.
pub struct MpvEngine {
    ctx: Arc<MpvContext>,
    generation: Arc<AtomicU64>,
    entry_generations: EntryGenMap,
    static_info: Arc<StaticEngineInfo>,
    running: Arc<AtomicBool>,
    event_thread: Option<JoinHandle<()>>,
    active_vo_config: String,
}

impl MpvEngine {
    /// Start a new `libmpv` engine and spawn its dedicated event-pumping thread.
    ///
    /// If `vo=gpu-next` fails to initialize (e.g. legacy GPU driver), automatically
    /// falls back to `vo=gpu` and records the active VO.
    pub fn start<F>(config: EngineConfig, on_event: F) -> Result<Self, EngineError>
    where
        F: Fn(EngineEvent) + Send + 'static,
    {
        let api = LibMpvApi::load(config.libmpv_path.as_deref())?;
        let (major, minor) = api.client_api_version();
        info!(
            path = %api.loaded_path().display(),
            api_major = major,
            api_minor = minor,
            "loaded libmpv"
        );

        let primary_vo = if config.window_handle.is_some() {
            config.video_output.clone()
        } else {
            "null".to_owned()
        };

        let (ctx, active_vo_config) =
            match Self::init_context(Arc::clone(&api), &config, &primary_vo) {
                Ok(c) => (Arc::new(c), primary_vo),
                Err(primary_err) if primary_vo == "gpu-next" => {
                    warn!(error = %primary_err, "vo=gpu-next init failed; falling back to vo=gpu");
                    let fallback_vo = "gpu".to_owned();
                    match Self::init_context(api, &config, &fallback_vo) {
                        Ok(c) => (Arc::new(c), fallback_vo),
                        Err(fallback_err) => {
                            return Err(EngineError::InitFallbackFailed {
                                primary: primary_vo,
                                primary_err: primary_err.to_string(),
                                fallback: fallback_vo,
                                fallback_err: fallback_err.to_string(),
                            });
                        }
                    }
                }
                Err(err) => return Err(EngineError::Ffi(err)),
            };

        let static_info = Arc::new(StaticEngineInfo {
            mpv_version: ctx
                .get_property_string_cstr(c"mpv-version")
                .unwrap_or_default(),
            ffmpeg_version: ctx
                .get_property_string_cstr(c"ffmpeg-version")
                .unwrap_or_default(),
        });

        // Observe core properties once initialized using stable numeric userdata IDs
        // so the event loop dispatches without per-event property-name String allocations.
        let _ = ctx.observe_property_cstr(PROP_TIME_POS, c"time-pos", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property_cstr(PROP_DURATION, c"duration", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property_cstr(PROP_PAUSE, c"pause", MPV_FORMAT_FLAG);
        let _ =
            ctx.observe_property_cstr(PROP_PAUSED_FOR_CACHE, c"paused-for-cache", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property_cstr(PROP_SEEKABLE, c"seekable", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property_cstr(PROP_VOLUME, c"volume", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property_cstr(PROP_MUTE, c"mute", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property_cstr(PROP_SPEED, c"speed", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property_cstr(PROP_EOF_REACHED, c"eof-reached", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property_cstr(PROP_TRACK_LIST, c"track-list", MPV_FORMAT_STRING);
        let _ = ctx.observe_property_cstr(PROP_CHAPTER_LIST, c"chapter-list", MPV_FORMAT_STRING);

        let generation = Arc::new(AtomicU64::new(0));
        let entry_generations: EntryGenMap = Arc::new(Mutex::new(EntryGenTracker::new()));
        let running = Arc::new(AtomicBool::new(true));

        let pump_ctx = Arc::clone(&ctx);
        let pump_gen = Arc::clone(&generation);
        let pump_entries = Arc::clone(&entry_generations);
        let pump_static = Arc::clone(&static_info);
        let pump_running = Arc::clone(&running);

        let event_thread = thread::Builder::new()
            .name("cineveil-mpv-events".to_owned())
            .spawn(move || {
                Self::event_loop(
                    pump_ctx,
                    pump_gen,
                    pump_entries,
                    pump_static,
                    pump_running,
                    on_event,
                );
            })
            .expect("failed to spawn mpv event thread");

        Ok(Self {
            ctx,
            generation,
            entry_generations,
            static_info,
            running,
            event_thread: Some(event_thread),
            active_vo_config,
        })
    }

    fn init_context(
        api: Arc<LibMpvApi>,
        config: &EngineConfig,
        vo: &str,
    ) -> Result<MpvContext, FfiError> {
        let ctx = MpvContext::create(api)?;

        // Disable mpv's built-in OSD/OSC/input bindings so Cineveil owns UX completely.
        ctx.set_option_cstr(c"osc", c"no")?;
        ctx.set_option_cstr(c"osd-level", c"0")?;
        ctx.set_option_cstr(c"input-default-bindings", c"no")?;
        ctx.set_option_cstr(c"input-vo-keyboard", c"no")?;
        ctx.set_option_cstr(c"input-cursor", c"no")?;
        ctx.set_option_cstr(c"idle", c"yes")?;
        ctx.set_option_cstr(c"keep-open", c"yes")?;
        // Hold the final frame at EOF without mutating global `pause=yes`, preventing
        // EOF auto-advance (including seeking past EOF) from opening the next track paused.
        ctx.set_option_cstr(c"keep-open-pause", c"no")?;
        ctx.set_option_cstr(c"config", c"no")?;
        ctx.set_option_cstr(c"load-scripts", c"no")?;
        ctx.set_option_cstr(c"ytdl", c"no")?;

        // Rendering & hardware decode
        ctx.set_option_string("vo", vo)?;
        if let Some(hwnd) = config.window_handle {
            ctx.set_option_i64_cstr(c"wid", hwnd as i64)?;
            ctx.set_option_string("gpu-api", &config.gpu_api)?;
            ctx.set_option_string("hwdec", &config.hwdec)?;
            // Background color matches Cineveil's deep neutral dark cinema canvas.
            let _ = ctx.set_option_cstr(c"background-color", c"#0b0f13");
            if let Some(ref cache_dir) = config.shader_cache_dir
                && std::fs::create_dir_all(cache_dir).is_ok()
            {
                let _ = ctx.set_option_cstr(c"gpu-shader-cache", c"yes");
                let _ = ctx.set_option_string("gpu-shader-cache-dir", &cache_dir.to_string_lossy());
            }
            if config.target_colorspace_hint {
                let _ = ctx.set_option_cstr(c"target-colorspace-hint", c"yes");
            }
            let _ = ctx.set_option_cstr(c"tone-mapping", c"bt.2390");
            let _ = ctx.set_option_cstr(c"sub-auto", c"no"); // Cineveil owns subtitle discovery
            let _ = ctx.set_option_cstr(c"sub-font", c"Segoe UI");
            let _ = ctx.set_option_cstr(c"sub-margin-y", c"68");
        } else {
            // Headless probe mode: still decode frames so hwdec / codec / track / seek paths are exercised.
            let _ = ctx.set_option_string("hwdec", &config.hwdec);
        }

        if config.mute_audio_device {
            let _ = ctx.set_option_cstr(c"ao", c"null");
        }

        let _ = ctx.request_log_messages("warn");
        ctx.initialize()?;
        Ok(ctx)
    }

    fn event_loop<F>(
        ctx: Arc<MpvContext>,
        generation: Arc<AtomicU64>,
        entry_generations: EntryGenMap,
        static_info: Arc<StaticEngineInfo>,
        running: Arc<AtomicBool>,
        on_event: F,
    ) where
        F: Fn(EngineEvent),
    {
        let mut last_duration_ms: i64 = -1;
        let mut last_pos_ms: i64 = -1;
        let mut cached_volume = 100.0_f64;
        let mut cached_muted = false;
        let mut active_entry_id: i64 = -1;
        let mut active_gen = SessionGeneration(generation.load(Ordering::Acquire));
        let mut last_tracks_json = String::new();
        let mut last_chapters_json = String::new();

        while running.load(Ordering::Acquire) {
            // Infinite wait (-1.0) eliminates idle/paused polling wakeups completely;
            // `Drop` triggers immediate return via `ctx.command(["quit"])` + `ctx.wakeup()`.
            let ev = ctx.wait_event(-1.0);
            if !running.load(Ordering::Acquire) {
                break;
            }

            match ev {
                RawEvent::None => {}
                RawEvent::Shutdown => break,
                RawEvent::CommandReply { userdata, error } => {
                    if userdata != 0 {
                        on_event(EngineEvent::CommandReply {
                            request_id: userdata,
                            ok: error >= 0,
                        });
                    }
                }
                RawEvent::StartFile { entry_id } => {
                    active_entry_id = entry_id;
                    active_gen = {
                        let mut tracker = entry_generations
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        tracker.resolve_start(
                            entry_id,
                            SessionGeneration(generation.load(Ordering::Acquire)),
                        )
                    };
                    last_duration_ms = -1;
                    last_pos_ms = -1;
                    last_tracks_json.clear();
                    last_chapters_json.clear();
                    on_event(EngineEvent::StateChanged {
                        generation: active_gen,
                        state: PlaybackState::Opening,
                    });
                }
                RawEvent::FileLoaded => {
                    on_event(EngineEvent::MediaLoaded {
                        generation: active_gen,
                    });
                    if let Ok(json) = ctx.get_property_string_cstr(c"track-list")
                        && json != last_tracks_json
                    {
                        let tracks = Self::parse_tracks_json(&json);
                        last_tracks_json = json;
                        on_event(EngineEvent::TracksChanged {
                            generation: active_gen,
                            tracks,
                        });
                    }
                    if let Ok(json) = ctx.get_property_string_cstr(c"chapter-list")
                        && json != last_chapters_json
                    {
                        let chapters = Self::parse_chapters_json(&json);
                        last_chapters_json = json;
                        on_event(EngineEvent::ChaptersChanged {
                            generation: active_gen,
                            chapters,
                        });
                    }
                    let paused = ctx.get_property_bool_cstr(c"pause").unwrap_or(false);
                    on_event(EngineEvent::StateChanged {
                        generation: active_gen,
                        state: if paused {
                            PlaybackState::Paused
                        } else {
                            PlaybackState::Playing
                        },
                    });
                }
                RawEvent::VideoReconfig => {
                    let telemetry = Box::new(Self::collect_telemetry_inner(&ctx, &static_info));
                    on_event(EngineEvent::VideoReconfig {
                        generation: active_gen,
                        telemetry,
                    });
                }
                RawEvent::PlaybackRestart => {
                    let pos_ms = ctx
                        .get_property_f64_cstr(c"time-pos")
                        .map(|s| (s * 1000.0).round() as i64)
                        .unwrap_or(0)
                        .max(0);
                    on_event(EngineEvent::SeekCompleted {
                        generation: active_gen,
                        position_ms: pos_ms,
                    });
                }
                RawEvent::EndFile {
                    entry_id,
                    reason,
                    error_code,
                    error_message,
                } => {
                    let end_gen = {
                        let tracker = entry_generations
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        tracker.resolve_end(entry_id, active_entry_id, active_gen)
                    };
                    if entry_id == active_entry_id {
                        active_entry_id = -1;
                    }
                    debug!(
                        reason,
                        error_code,
                        %error_message,
                        entry_id,
                        active_entry_id,
                        "mpv end-file"
                    );
                    match reason {
                        MPV_END_FILE_REASON_EOF => {
                            on_event(EngineEvent::StateChanged {
                                generation: end_gen,
                                state: PlaybackState::Ended,
                            });
                            on_event(EngineEvent::MediaEnded {
                                generation: end_gen,
                            });
                        }
                        MPV_END_FILE_REASON_ERROR => {
                            on_event(EngineEvent::MediaFailed {
                                generation: end_gen,
                                code: error_code,
                                message: if error_message.is_empty() {
                                    "Playback failed".to_owned()
                                } else {
                                    error_message
                                },
                            });
                        }
                        _ => {}
                    }
                }
                RawEvent::PropertyChange { userdata, value } => match (userdata, value) {
                    (PROP_TIME_POS, PropertyValue::Float(secs)) if secs.is_finite() => {
                        let ms = (secs * 1000.0).round() as i64;
                        if (ms - last_pos_ms).abs() >= 40 || ms == 0 {
                            last_pos_ms = ms;
                            on_event(EngineEvent::PositionChanged {
                                generation: active_gen,
                                position_ms: ms.max(0),
                            });
                        }
                    }
                    (PROP_DURATION, PropertyValue::Float(secs)) if secs.is_finite() => {
                        let ms = (secs * 1000.0).round().max(0.0) as i64;
                        // Screenbox contract PLAYBACK-STATE-001: ignore <=50ms duration jitter
                        if last_duration_ms < 0 || (ms - last_duration_ms).abs() > 50 {
                            last_duration_ms = ms;
                            on_event(EngineEvent::DurationChanged {
                                generation: active_gen,
                                duration_ms: ms,
                            });
                        }
                    }
                    (PROP_PAUSE, PropertyValue::Bool(paused)) => {
                        let idle = ctx.get_property_bool_cstr(c"idle-active").unwrap_or(false);
                        if !idle {
                            on_event(EngineEvent::StateChanged {
                                generation: active_gen,
                                state: if paused {
                                    PlaybackState::Paused
                                } else {
                                    PlaybackState::Playing
                                },
                            });
                        }
                    }
                    (PROP_PAUSED_FOR_CACHE, PropertyValue::Bool(buffering)) => {
                        let percent = ctx
                            .get_property_i64_cstr(c"cache-buffering-state")
                            .unwrap_or(0);
                        on_event(EngineEvent::BufferingChanged {
                            generation: active_gen,
                            buffering,
                            percent,
                        });
                    }
                    (PROP_SEEKABLE, PropertyValue::Bool(seekable)) => {
                        on_event(EngineEvent::SeekableChanged {
                            generation: active_gen,
                            seekable,
                        });
                    }
                    (PROP_VOLUME, PropertyValue::Float(vol)) => {
                        cached_volume = vol;
                        on_event(EngineEvent::VolumeChanged {
                            volume: cached_volume,
                            muted: cached_muted,
                        });
                    }
                    (PROP_MUTE, PropertyValue::Bool(muted)) => {
                        cached_muted = muted;
                        on_event(EngineEvent::VolumeChanged {
                            volume: cached_volume,
                            muted: cached_muted,
                        });
                    }
                    (PROP_SPEED, PropertyValue::Float(speed)) => {
                        on_event(EngineEvent::SpeedChanged { speed });
                    }
                    (PROP_EOF_REACHED, PropertyValue::Bool(true)) => {
                        // With `keep-open=yes`, libmpv sets eof-reached=yes instead of unloading!
                        on_event(EngineEvent::StateChanged {
                            generation: active_gen,
                            state: PlaybackState::Ended,
                        });
                        on_event(EngineEvent::MediaEnded {
                            generation: active_gen,
                        });
                    }
                    (PROP_TRACK_LIST, PropertyValue::String(json)) if json != last_tracks_json => {
                        let tracks = Self::parse_tracks_json(&json);
                        last_tracks_json = json;
                        on_event(EngineEvent::TracksChanged {
                            generation: active_gen,
                            tracks,
                        });
                    }
                    (PROP_CHAPTER_LIST, PropertyValue::String(json))
                        if json != last_chapters_json =>
                    {
                        let chapters = Self::parse_chapters_json(&json);
                        last_chapters_json = json;
                        on_event(EngineEvent::ChaptersChanged {
                            generation: active_gen,
                            chapters,
                        });
                    }
                    _ => {}
                },
                RawEvent::LogMessage {
                    prefix,
                    level,
                    text,
                } => {
                    on_event(EngineEvent::EngineLog {
                        prefix,
                        level,
                        text,
                    });
                }
                RawEvent::QueueOverflow => {
                    warn!("libmpv event queue overflowed");
                }
                _ => {}
            }
        }
    }

    #[must_use]
    pub fn active_vo_config(&self) -> &str {
        &self.active_vo_config
    }

    #[must_use]
    pub fn current_generation(&self) -> SessionGeneration {
        SessionGeneration(self.generation.load(Ordering::Acquire))
    }

    /// Open a local file path or network URL, advancing the monotonic `SessionGeneration`.
    pub fn open(
        &self,
        location: &str,
        start_paused: bool,
    ) -> Result<SessionGeneration, EngineError> {
        if location.trim().is_empty() {
            return Err(EngineError::InvalidArgument(
                "empty media location".to_owned(),
            ));
        }
        let next = self
            .generation
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let session_gen = SessionGeneration(next);
        self.ctx.set_property_bool_cstr(c"pause", start_paused)?;
        self.ctx.command(&["loadfile", location, "replace"])?;
        if !start_paused {
            let _ = self.ctx.set_property_bool_cstr(c"pause", false);
        }
        if let Ok(entry_id) = self.ctx.get_property_i64_cstr(c"playlist/0/id") {
            let mut tracker = self
                .entry_generations
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            tracker.record(entry_id, session_gen);
        }
        Ok(session_gen)
    }

    pub fn play(&self) -> Result<(), EngineError> {
        if self
            .ctx
            .get_property_bool_cstr(c"eof-reached")
            .unwrap_or(false)
        {
            let _ = self.ctx.command(&["seek", "0", "absolute"]);
        }
        self.ctx.set_property_bool_cstr(c"pause", false)?;
        Ok(())
    }

    pub fn pause(&self) -> Result<(), EngineError> {
        self.ctx.set_property_bool_cstr(c"pause", true)?;
        Ok(())
    }

    pub fn toggle_pause(&self) -> Result<bool, EngineError> {
        let paused = self.ctx.get_property_bool_cstr(c"pause").unwrap_or(true);
        if paused {
            self.play()?;
            Ok(false)
        } else {
            self.pause()?;
            Ok(true)
        }
    }

    pub fn stop(&self) -> Result<(), EngineError> {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.ctx.command(&["stop"])?;
        Ok(())
    }

    /// Seek to an absolute timestamp in milliseconds.
    pub fn seek_absolute_ms(&self, position_ms: i64) -> Result<(), EngineError> {
        let clamped_secs = (position_ms.max(0) as f64) / 1000.0;
        let secs_str = format!("{clamped_secs:.3}");
        self.ctx
            .command_async(0, &["seek", &secs_str, "absolute", "exact"])?;
        Ok(())
    }

    /// Seek relative to current position in seconds.
    pub fn seek_relative_secs(&self, delta_secs: f64) -> Result<(), EngineError> {
        let secs_str = format!("{delta_secs:.3}");
        self.ctx
            .command_async(0, &["seek", &secs_str, "relative"])?;
        Ok(())
    }

    pub fn frame_step_forward(&self) -> Result<(), EngineError> {
        self.ctx.command(&["frame-step"])?;
        Ok(())
    }

    pub fn frame_step_backward(&self) -> Result<(), EngineError> {
        self.ctx.command(&["frame-back-step"])?;
        Ok(())
    }

    pub fn set_volume(&self, volume_percent: f64) -> Result<(), EngineError> {
        let clamped = volume_percent.clamp(0.0, 200.0);
        self.ctx.set_property_f64("volume", clamped)?;
        Ok(())
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), EngineError> {
        self.ctx.set_property_bool("mute", muted)?;
        Ok(())
    }

    pub fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
        let clamped = speed.clamp(0.25, 4.0);
        self.ctx.set_property_f64("speed", clamped)?;
        Ok(())
    }

    pub fn set_audio_track(&self, track_id: Option<i64>) -> Result<(), EngineError> {
        match track_id {
            Some(id) if id > 0 => self.ctx.set_property_i64("aid", id)?,
            _ => self.ctx.set_property_string("aid", "no")?,
        }
        Ok(())
    }

    pub fn set_subtitle_track(&self, track_id: Option<i64>) -> Result<(), EngineError> {
        match track_id {
            Some(id) if id > 0 => self.ctx.set_property_i64("sid", id)?,
            _ => self.ctx.set_property_string("sid", "no")?,
        }
        Ok(())
    }

    pub fn set_subtitle_delay_secs(&self, delay_secs: f64) -> Result<(), EngineError> {
        self.ctx.set_property_f64("sub-delay", delay_secs)?;
        Ok(())
    }

    pub fn set_audio_delay_secs(&self, delay_secs: f64) -> Result<(), EngineError> {
        self.ctx.set_property_f64("audio-delay", delay_secs)?;
        Ok(())
    }

    pub fn add_external_subtitle(&self, path: &Path, select: bool) -> Result<(), EngineError> {
        let path_str = path.to_string_lossy();
        let mode = if select { "select" } else { "auto" };
        self.ctx.command(&["sub-add", &path_str, mode])?;
        Ok(())
    }

    pub fn set_aspect_override(&self, aspect: &str) -> Result<(), EngineError> {
        if aspect == "fill" {
            self.ctx
                .set_property_string("video-aspect-override", "-1")?;
            self.ctx.set_property_f64("panscan", 1.0)?;
        } else {
            self.ctx.set_property_f64("panscan", 0.0)?;
            let val = if aspect == "auto" { "-1" } else { aspect };
            self.ctx.set_property_string("video-aspect-override", val)?;
        }
        Ok(())
    }

    pub fn set_hwdec(&self, hwdec: &str) -> Result<(), EngineError> {
        self.ctx.set_property_string("hwdec", hwdec)?;
        Ok(())
    }

    pub fn screenshot_to_file(
        &self,
        output_path: &Path,
        include_subtitles: bool,
    ) -> Result<(), EngineError> {
        let path_str = output_path.to_string_lossy();
        let flags = if include_subtitles {
            "subtitles"
        } else {
            "video"
        };
        self.ctx
            .command(&["screenshot-to-file", &path_str, flags])?;
        Ok(())
    }

    /// Fire-and-forget asynchronous screenshot (`MPV_EVENT_COMMAND_REPLY` arrives as
    /// `EngineEvent::CommandReply { request_id, ok }` when `request_id != 0`).
    pub fn screenshot_to_file_async(
        &self,
        request_id: u64,
        output_path: &Path,
        include_subtitles: bool,
    ) -> Result<(), EngineError> {
        let path_str = output_path.to_string_lossy();
        let flags = if include_subtitles {
            "subtitles"
        } else {
            "video"
        };
        self.ctx
            .command_async(request_id, &["screenshot-to-file", &path_str, flags])?;
        Ok(())
    }

    pub fn query_tracks(&self) -> Result<Vec<MediaTrack>, EngineError> {
        Self::query_tracks_inner(&self.ctx).map_err(EngineError::Ffi)
    }

    pub fn query_chapters(&self) -> Result<Vec<RawChapter>, EngineError> {
        Self::query_chapters_inner(&self.ctx).map_err(EngineError::Ffi)
    }

    pub fn collect_telemetry(&self) -> VideoTelemetry {
        Self::collect_telemetry_inner(&self.ctx, &self.static_info)
    }

    pub fn position_ms(&self) -> i64 {
        self.ctx
            .get_property_f64_cstr(c"time-pos")
            .map(|s| (s * 1000.0).round() as i64)
            .unwrap_or(0)
            .max(0)
    }

    pub fn duration_ms(&self) -> i64 {
        self.ctx
            .get_property_f64_cstr(c"duration")
            .map(|s| (s * 1000.0).round() as i64)
            .unwrap_or(0)
            .max(0)
    }

    fn query_tracks_inner(ctx: &MpvContext) -> Result<Vec<MediaTrack>, FfiError> {
        let json = ctx.get_property_string_cstr(c"track-list")?;
        Ok(Self::parse_tracks_json(&json))
    }

    fn parse_tracks_json(json: &str) -> Vec<MediaTrack> {
        #[derive(Deserialize)]
        struct MpvTrackRaw {
            id: i64,
            #[serde(rename = "type")]
            kind: String,
            #[serde(default)]
            title: Option<String>,
            #[serde(default)]
            lang: Option<String>,
            #[serde(default)]
            codec: Option<String>,
            #[serde(default)]
            selected: bool,
            #[serde(default)]
            external: bool,
            #[serde(default)]
            default: bool,
        }

        let parsed: Vec<MpvTrackRaw> = serde_json::from_str(json).unwrap_or_default();
        parsed
            .into_iter()
            .filter_map(|t| {
                let kind = match t.kind.as_str() {
                    "video" => TrackKind::Video,
                    "audio" => TrackKind::Audio,
                    "sub" => TrackKind::Subtitle,
                    _ => return None,
                };
                Some(MediaTrack {
                    id: t.id,
                    kind,
                    title: t.title.unwrap_or_default(),
                    language: t.lang.unwrap_or_default(),
                    codec: t.codec.unwrap_or_default(),
                    selected: t.selected,
                    external: t.external,
                    default_track: t.default,
                })
            })
            .collect()
    }

    fn query_chapters_inner(ctx: &MpvContext) -> Result<Vec<RawChapter>, FfiError> {
        let json = ctx.get_property_string_cstr(c"chapter-list")?;
        Ok(Self::parse_chapters_json(&json))
    }

    fn parse_chapters_json(json: &str) -> Vec<RawChapter> {
        #[derive(Deserialize)]
        struct MpvChapterRaw {
            #[serde(default)]
            title: Option<String>,
            time: f64,
        }

        let parsed: Vec<MpvChapterRaw> = serde_json::from_str(json).unwrap_or_default();
        parsed
            .into_iter()
            .map(|c| RawChapter {
                start_ms: (c.time * 1000.0).round() as i64,
                duration_ms: 0,
                title: c.title.unwrap_or_default(),
            })
            .collect()
    }

    fn collect_telemetry_inner(ctx: &MpvContext, static_info: &StaticEngineInfo) -> VideoTelemetry {
        let primaries = ctx
            .get_property_string_cstr(c"video-params/primaries")
            .unwrap_or_default();
        let gamma = ctx
            .get_property_string_cstr(c"video-params/gamma")
            .unwrap_or_default();
        let sig_peak = ctx
            .get_property_f64_cstr(c"video-params/sig-peak")
            .unwrap_or(1.0);
        let is_hdr = matches!(gamma.as_str(), "pq" | "hlg" | "v-log" | "s-log1" | "s-log2")
            || sig_peak > 1.5;

        let raw_pixfmt = ctx
            .get_property_string_cstr(c"video-params/pixelformat")
            .unwrap_or_default();
        let pixel_format = if matches!(raw_pixfmt.as_str(), "d3d11" | "dxva2_vld") {
            match ctx.get_property_string_cstr(c"video-params/hw-pixelformat") {
                Ok(hw) if !hw.is_empty() && hw != raw_pixfmt => format!("{hw} ({raw_pixfmt})"),
                _ => raw_pixfmt,
            }
        } else {
            raw_pixfmt
        };

        VideoTelemetry {
            mpv_version: static_info.mpv_version.clone(),
            ffmpeg_version: static_info.ffmpeg_version.clone(),
            current_vo: ctx
                .get_property_string_cstr(c"current-vo")
                .unwrap_or_default(),
            hwdec_current: ctx
                .get_property_string_cstr(c"hwdec-current")
                .unwrap_or_else(|_| "none".to_owned()),
            video_codec: ctx
                .get_property_string_cstr(c"video-codec")
                .unwrap_or_default(),
            audio_codec: ctx
                .get_property_string_cstr(c"audio-codec-name")
                .unwrap_or_default(),
            width: ctx.get_property_i64_cstr(c"video-params/w").unwrap_or(0),
            height: ctx.get_property_i64_cstr(c"video-params/h").unwrap_or(0),
            fps: ctx
                .get_property_f64_cstr(c"estimated-vf-fps")
                .unwrap_or(0.0),
            pixel_format,
            primaries,
            gamma,
            sig_peak,
            colormatrix: ctx
                .get_property_string_cstr(c"video-params/colormatrix")
                .unwrap_or_default(),
            is_hdr,
            dropped_frames: ctx.get_property_i64_cstr(c"frame-drop-count").unwrap_or(0),
        }
    }
}

impl EngineEvent {
    /// Convert a low-level engine event into an engine-neutral `cineveil_core::controller::BackendEvent`.
    #[must_use]
    pub fn into_backend_event(self) -> Option<BackendEvent> {
        match self {
            Self::StateChanged { generation, state } => {
                Some(BackendEvent::StateChanged { generation, state })
            }
            Self::PositionChanged {
                generation,
                position_ms,
            } => Some(BackendEvent::PositionChanged {
                generation,
                position_ms,
            }),
            Self::DurationChanged {
                generation,
                duration_ms,
            } => Some(BackendEvent::DurationChanged {
                generation,
                duration_ms,
            }),
            Self::SeekableChanged {
                generation,
                seekable,
            } => Some(BackendEvent::SeekableChanged {
                generation,
                seekable,
            }),
            Self::BufferingChanged {
                generation,
                buffering,
                percent,
            } => Some(BackendEvent::BufferingChanged {
                generation,
                buffering,
                percent,
            }),
            Self::VolumeChanged { volume, muted } => {
                Some(BackendEvent::VolumeChanged { volume, muted })
            }
            Self::SpeedChanged { speed } => Some(BackendEvent::SpeedChanged { speed }),
            Self::TracksChanged { generation, tracks } => {
                Some(BackendEvent::TracksChanged { generation, tracks })
            }
            Self::ChaptersChanged {
                generation,
                chapters,
            } => Some(BackendEvent::ChaptersChanged {
                generation,
                chapters,
            }),
            Self::MediaLoaded { generation } => Some(BackendEvent::MediaLoaded { generation }),
            Self::SeekCompleted {
                generation,
                position_ms,
            } => Some(BackendEvent::SeekCompleted {
                generation,
                position_ms,
            }),
            Self::MediaEnded { generation } => Some(BackendEvent::MediaEnded { generation }),
            Self::MediaFailed {
                generation,
                message,
                ..
            } => Some(BackendEvent::MediaFailed {
                generation,
                message,
            }),
            Self::VideoReconfig { .. } | Self::EngineLog { .. } | Self::CommandReply { .. } => None,
        }
    }
}

impl PlaybackBackend for MpvEngine {
    fn open(&mut self, location: &str, start_paused: bool) -> Result<SessionGeneration, String> {
        MpvEngine::open(self, location, start_paused).map_err(|e| e.to_string())
    }
    fn play(&mut self) -> Result<(), String> {
        MpvEngine::play(self).map_err(|e| e.to_string())
    }
    fn pause(&mut self) -> Result<(), String> {
        MpvEngine::pause(self).map_err(|e| e.to_string())
    }
    fn stop(&mut self) -> Result<(), String> {
        MpvEngine::stop(self).map_err(|e| e.to_string())
    }
    fn seek_absolute_ms(&mut self, position_ms: i64) -> Result<(), String> {
        MpvEngine::seek_absolute_ms(self, position_ms).map_err(|e| e.to_string())
    }
    fn frame_step_forward(&mut self) -> Result<(), String> {
        MpvEngine::frame_step_forward(self).map_err(|e| e.to_string())
    }
    fn frame_step_backward(&mut self) -> Result<(), String> {
        MpvEngine::frame_step_backward(self).map_err(|e| e.to_string())
    }
    fn set_volume(&mut self, volume: f64) -> Result<(), String> {
        MpvEngine::set_volume(self, volume).map_err(|e| e.to_string())
    }
    fn set_muted(&mut self, muted: bool) -> Result<(), String> {
        MpvEngine::set_muted(self, muted).map_err(|e| e.to_string())
    }
    fn set_speed(&mut self, speed: f64) -> Result<(), String> {
        MpvEngine::set_speed(self, speed).map_err(|e| e.to_string())
    }
    fn set_audio_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        MpvEngine::set_audio_track(self, track_id).map_err(|e| e.to_string())
    }
    fn set_subtitle_track(&mut self, track_id: Option<i64>) -> Result<(), String> {
        MpvEngine::set_subtitle_track(self, track_id).map_err(|e| e.to_string())
    }
    fn set_subtitle_delay_secs(&mut self, delay_secs: f64) -> Result<(), String> {
        MpvEngine::set_subtitle_delay_secs(self, delay_secs).map_err(|e| e.to_string())
    }
    fn set_audio_delay_secs(&mut self, delay_secs: f64) -> Result<(), String> {
        MpvEngine::set_audio_delay_secs(self, delay_secs).map_err(|e| e.to_string())
    }
    fn add_external_subtitle(&mut self, path: &Path, select: bool) -> Result<(), String> {
        MpvEngine::add_external_subtitle(self, path, select).map_err(|e| e.to_string())
    }
    fn set_aspect_override(&mut self, aspect: &str) -> Result<(), String> {
        MpvEngine::set_aspect_override(self, aspect).map_err(|e| e.to_string())
    }
    fn set_hwdec(&mut self, hwdec: &str) -> Result<(), String> {
        MpvEngine::set_hwdec(self, hwdec).map_err(|e| e.to_string())
    }
    fn screenshot_to_file(
        &mut self,
        output_path: &Path,
        include_subtitles: bool,
    ) -> Result<(), String> {
        MpvEngine::screenshot_to_file(self, output_path, include_subtitles)
            .map_err(|e| e.to_string())
    }
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        // Use non-blocking `command_async` so shutdown never stalls behind a slow demuxer
        // before waking the `wait_event(-1.0)` event thread.
        let _ = self.ctx.command_async(0, &["quit"]);
        self.ctx.wakeup();
        if let Some(handle) = self.event_thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EntryGenTracker, SessionGeneration};

    #[test]
    fn entry_gen_tracker_handles_normal_and_early_start_file() {
        let mut t = EntryGenTracker::new();
        // Normal: open() records entry 1 -> StartFile(1) -> EndFile(1)
        t.record(1, SessionGeneration(1));
        assert_eq!(
            t.resolve_start(1, SessionGeneration(1)),
            SessionGeneration(1)
        );
        assert_eq!(
            t.resolve_end(1, 1, SessionGeneration(1)),
            SessionGeneration(1)
        );

        // Early StartFile(2) arrives before open() calls record(2, gen=2)
        assert_eq!(
            t.resolve_start(2, SessionGeneration(2)),
            SessionGeneration(2)
        );
        t.record(2, SessionGeneration(2));
        assert_eq!(
            t.resolve_end(2, 2, SessionGeneration(2)),
            SessionGeneration(2)
        );
    }

    #[test]
    fn entry_gen_tracker_fences_fast_failing_unrecorded_superseded_entry() {
        let mut t = EntryGenTracker::new();
        // Entry 1 failed before `playlist/0/id` could be read; Entry 2 was recorded at gen 2.
        t.record(2, SessionGeneration(2));

        // Delayed StartFile(1) and EndFile(1) MUST resolve to stale SessionGeneration(0),
        // never poisoning active SessionGeneration(2).
        assert_eq!(
            t.resolve_start(1, SessionGeneration(2)),
            SessionGeneration(0)
        );
        assert_eq!(
            t.resolve_end(1, 2, SessionGeneration(2)),
            SessionGeneration(0)
        );
    }

    #[test]
    fn entry_gen_tracker_invalidates_speculative_start_file_when_newer_entry_recorded() {
        let mut t = EntryGenTracker::new();
        // Entry 1 missed record(); open(B) bumped generation to 2, and delayed StartFile(1)
        // raced ahead of record(2, gen=2), speculatively associating entry 1 with gen 2.
        assert_eq!(
            t.resolve_start(1, SessionGeneration(2)),
            SessionGeneration(2)
        );

        // open(B) now records entry 2 -> entry 1 must be fenced back to stale gen 0.
        t.record(2, SessionGeneration(2));
        assert_eq!(
            t.resolve_end(1, 1, SessionGeneration(2)),
            SessionGeneration(0)
        );
        assert_eq!(
            t.resolve_start(2, SessionGeneration(2)),
            SessionGeneration(2)
        );
    }

    #[test]
    fn entry_gen_tracker_fences_orphan_end_file_mismatch() {
        let t = EntryGenTracker::new();
        // Unrecorded entry 5 ending while active_entry_id is 6 -> must be fenced as stale.
        assert_eq!(
            t.resolve_end(5, 6, SessionGeneration(3)),
            SessionGeneration(0)
        );
    }
}
