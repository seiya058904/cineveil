//! Safe, typed playback engine adapter over `libmpv-2.dll`.

pub mod ffi;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use cineveil_core::controller::{BackendEvent, PlaybackBackend};
use cineveil_core::{MediaTrack, PlaybackState, RawChapter, SessionGeneration, TrackKind};
use ffi::{
    FfiError, LibMpvApi, MPV_END_FILE_REASON_EOF, MPV_END_FILE_REASON_ERROR, MPV_FORMAT_DOUBLE,
    MPV_FORMAT_FLAG, MPV_FORMAT_INT64, MPV_FORMAT_STRING, MpvContext, PropertyValue, RawEvent,
};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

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

/// Thread-safe handle to a running `libmpv` instance with dedicated single-consumer event pump.
pub struct MpvEngine {
    ctx: Arc<MpvContext>,
    generation: Arc<AtomicU64>,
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

        // Observe core properties once initialized.
        let _ = ctx.observe_property(1, "time-pos", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property(2, "duration", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property(3, "pause", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property(4, "paused-for-cache", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property(5, "cache-buffering-state", MPV_FORMAT_INT64);
        let _ = ctx.observe_property(6, "seekable", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property(7, "volume", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property(8, "mute", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property(9, "speed", MPV_FORMAT_DOUBLE);
        let _ = ctx.observe_property(10, "eof-reached", MPV_FORMAT_FLAG);
        let _ = ctx.observe_property(11, "track-list", MPV_FORMAT_STRING);
        let _ = ctx.observe_property(12, "chapter-list", MPV_FORMAT_STRING);

        let generation = Arc::new(AtomicU64::new(0));
        let running = Arc::new(AtomicBool::new(true));

        let pump_ctx = Arc::clone(&ctx);
        let pump_gen = Arc::clone(&generation);
        let pump_running = Arc::clone(&running);

        let event_thread = thread::Builder::new()
            .name("cineveil-mpv-events".to_owned())
            .spawn(move || {
                Self::event_loop(pump_ctx, pump_gen, pump_running, on_event);
            })
            .expect("failed to spawn mpv event thread");

        Ok(Self {
            ctx,
            generation,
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
        ctx.set_option_string("osc", "no")?;
        ctx.set_option_string("osd-level", "0")?;
        ctx.set_option_string("input-default-bindings", "no")?;
        ctx.set_option_string("input-vo-keyboard", "no")?;
        ctx.set_option_string("input-cursor", "no")?;
        ctx.set_option_string("idle", "yes")?;
        ctx.set_option_string("keep-open", "yes")?;
        ctx.set_option_string("config", "no")?;
        ctx.set_option_string("load-scripts", "no")?;
        ctx.set_option_string("ytdl", "no")?;

        // Rendering & hardware decode
        ctx.set_option_string("vo", vo)?;
        if let Some(hwnd) = config.window_handle {
            ctx.set_option_i64("wid", hwnd as i64)?;
            ctx.set_option_string("gpu-api", &config.gpu_api)?;
            ctx.set_option_string("hwdec", &config.hwdec)?;
            // Background color matches Cineveil's deep neutral dark cinema canvas.
            let _ = ctx.set_option_string("background-color", "#0b0f13");
            if config.target_colorspace_hint {
                let _ = ctx.set_option_string("target-colorspace-hint", "yes");
            }
            let _ = ctx.set_option_string("tone-mapping", "bt.2390");
            let _ = ctx.set_option_string("sub-auto", "no"); // Cineveil owns subtitle discovery
            let _ = ctx.set_option_string("sub-font", "Segoe UI");
            let _ = ctx.set_option_string("sub-margin-y", "68");
        } else {
            // Headless probe mode: still decode frames so hwdec / codec / track / seek paths are exercised.
            let _ = ctx.set_option_string("hwdec", &config.hwdec);
        }

        if config.mute_audio_device {
            let _ = ctx.set_option_string("ao", "null");
        }

        let _ = ctx.request_log_messages("warn");
        ctx.initialize()?;
        Ok(ctx)
    }

    fn event_loop<F>(
        ctx: Arc<MpvContext>,
        generation: Arc<AtomicU64>,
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

        while running.load(Ordering::Acquire) {
            let ev = ctx.wait_event(0.25);
            let cur_gen = SessionGeneration(generation.load(Ordering::Acquire));

            match ev {
                RawEvent::None => {}
                RawEvent::Shutdown => break,
                RawEvent::StartFile { entry_id } => {
                    active_entry_id = entry_id;
                    last_duration_ms = -1;
                    last_pos_ms = -1;
                    on_event(EngineEvent::StateChanged {
                        generation: cur_gen,
                        state: PlaybackState::Opening,
                    });
                }
                RawEvent::FileLoaded => {
                    on_event(EngineEvent::MediaLoaded {
                        generation: cur_gen,
                    });
                    if let Ok(tracks) = Self::query_tracks_inner(&ctx) {
                        on_event(EngineEvent::TracksChanged {
                            generation: cur_gen,
                            tracks,
                        });
                    }
                    if let Ok(chapters) = Self::query_chapters_inner(&ctx) {
                        on_event(EngineEvent::ChaptersChanged {
                            generation: cur_gen,
                            chapters,
                        });
                    }
                    let paused = ctx.get_property_bool("pause").unwrap_or(false);
                    on_event(EngineEvent::StateChanged {
                        generation: cur_gen,
                        state: if paused {
                            PlaybackState::Paused
                        } else {
                            PlaybackState::Playing
                        },
                    });
                }
                RawEvent::VideoReconfig => {
                    let telemetry = Box::new(Self::collect_telemetry_inner(&ctx));
                    on_event(EngineEvent::VideoReconfig {
                        generation: cur_gen,
                        telemetry,
                    });
                }
                RawEvent::PlaybackRestart => {
                    let pos_ms = ctx
                        .get_property_f64("time-pos")
                        .map(|s| (s * 1000.0).round() as i64)
                        .unwrap_or(0)
                        .max(0);
                    on_event(EngineEvent::SeekCompleted {
                        generation: cur_gen,
                        position_ms: pos_ms,
                    });
                }
                RawEvent::EndFile {
                    reason,
                    error_code,
                    error_message,
                } => {
                    debug!(reason, error_code, %error_message, active_entry_id, "mpv end-file");
                    match reason {
                        MPV_END_FILE_REASON_EOF => {
                            on_event(EngineEvent::StateChanged {
                                generation: cur_gen,
                                state: PlaybackState::Ended,
                            });
                            on_event(EngineEvent::MediaEnded {
                                generation: cur_gen,
                            });
                        }
                        MPV_END_FILE_REASON_ERROR => {
                            on_event(EngineEvent::MediaFailed {
                                generation: cur_gen,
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
                RawEvent::PropertyChange { name, value, .. } => match (name.as_str(), value) {
                    ("time-pos", PropertyValue::Float(secs)) if secs.is_finite() => {
                        let ms = (secs * 1000.0).round() as i64;
                        if (ms - last_pos_ms).abs() >= 40 || ms == 0 {
                            last_pos_ms = ms;
                            on_event(EngineEvent::PositionChanged {
                                generation: cur_gen,
                                position_ms: ms.max(0),
                            });
                        }
                    }
                    ("duration", PropertyValue::Float(secs)) if secs.is_finite() => {
                        let ms = (secs * 1000.0).round().max(0.0) as i64;
                        // Screenbox contract PLAYBACK-STATE-001: ignore <=50ms duration jitter
                        if last_duration_ms < 0 || (ms - last_duration_ms).abs() > 50 {
                            last_duration_ms = ms;
                            on_event(EngineEvent::DurationChanged {
                                generation: cur_gen,
                                duration_ms: ms,
                            });
                        }
                    }
                    ("pause", PropertyValue::Bool(paused)) => {
                        let idle = ctx.get_property_bool("idle-active").unwrap_or(false);
                        if !idle {
                            on_event(EngineEvent::StateChanged {
                                generation: cur_gen,
                                state: if paused {
                                    PlaybackState::Paused
                                } else {
                                    PlaybackState::Playing
                                },
                            });
                        }
                    }
                    ("paused-for-cache", PropertyValue::Bool(buffering)) => {
                        let percent = ctx.get_property_i64("cache-buffering-state").unwrap_or(0);
                        on_event(EngineEvent::BufferingChanged {
                            generation: cur_gen,
                            buffering,
                            percent,
                        });
                    }
                    ("seekable", PropertyValue::Bool(seekable)) => {
                        on_event(EngineEvent::SeekableChanged {
                            generation: cur_gen,
                            seekable,
                        });
                    }
                    ("volume", PropertyValue::Float(vol)) => {
                        cached_volume = vol;
                        on_event(EngineEvent::VolumeChanged {
                            volume: cached_volume,
                            muted: cached_muted,
                        });
                    }
                    ("mute", PropertyValue::Bool(muted)) => {
                        cached_muted = muted;
                        on_event(EngineEvent::VolumeChanged {
                            volume: cached_volume,
                            muted: cached_muted,
                        });
                    }
                    ("speed", PropertyValue::Float(speed)) => {
                        on_event(EngineEvent::SpeedChanged { speed });
                    }
                    ("eof-reached", PropertyValue::Bool(true)) => {
                        // With `keep-open=yes`, libmpv sets eof-reached=yes instead of unloading!
                        on_event(EngineEvent::StateChanged {
                            generation: cur_gen,
                            state: PlaybackState::Ended,
                        });
                        on_event(EngineEvent::MediaEnded {
                            generation: cur_gen,
                        });
                    }
                    ("track-list", _) => {
                        if let Ok(tracks) = Self::query_tracks_inner(&ctx) {
                            on_event(EngineEvent::TracksChanged {
                                generation: cur_gen,
                                tracks,
                            });
                        }
                    }
                    ("chapter-list", _) => {
                        if let Ok(chapters) = Self::query_chapters_inner(&ctx) {
                            on_event(EngineEvent::ChaptersChanged {
                                generation: cur_gen,
                                chapters,
                            });
                        }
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
        self.ctx.set_property_bool("pause", start_paused)?;
        self.ctx.command(&["loadfile", location, "replace"])?;
        Ok(session_gen)
    }

    pub fn play(&self) -> Result<(), EngineError> {
        if self.ctx.get_property_bool("eof-reached").unwrap_or(false) {
            let _ = self.ctx.command(&["seek", "0", "absolute"]);
        }
        self.ctx.set_property_bool("pause", false)?;
        Ok(())
    }

    pub fn pause(&self) -> Result<(), EngineError> {
        self.ctx.set_property_bool("pause", true)?;
        Ok(())
    }

    pub fn toggle_pause(&self) -> Result<bool, EngineError> {
        let paused = self.ctx.get_property_bool("pause").unwrap_or(true);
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

    pub fn query_tracks(&self) -> Result<Vec<MediaTrack>, EngineError> {
        Self::query_tracks_inner(&self.ctx).map_err(EngineError::Ffi)
    }

    pub fn query_chapters(&self) -> Result<Vec<RawChapter>, EngineError> {
        Self::query_chapters_inner(&self.ctx).map_err(EngineError::Ffi)
    }

    pub fn collect_telemetry(&self) -> VideoTelemetry {
        Self::collect_telemetry_inner(&self.ctx)
    }

    pub fn position_ms(&self) -> i64 {
        self.ctx
            .get_property_f64("time-pos")
            .map(|s| (s * 1000.0).round() as i64)
            .unwrap_or(0)
            .max(0)
    }

    pub fn duration_ms(&self) -> i64 {
        self.ctx
            .get_property_f64("duration")
            .map(|s| (s * 1000.0).round() as i64)
            .unwrap_or(0)
            .max(0)
    }

    fn query_tracks_inner(ctx: &MpvContext) -> Result<Vec<MediaTrack>, FfiError> {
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

        let json = ctx.get_property_string("track-list")?;
        let parsed: Vec<MpvTrackRaw> = serde_json::from_str(&json).unwrap_or_default();
        let tracks = parsed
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
            .collect();
        Ok(tracks)
    }

    fn query_chapters_inner(ctx: &MpvContext) -> Result<Vec<RawChapter>, FfiError> {
        #[derive(Deserialize)]
        struct MpvChapterRaw {
            #[serde(default)]
            title: Option<String>,
            time: f64,
        }

        let json = ctx.get_property_string("chapter-list")?;
        let parsed: Vec<MpvChapterRaw> = serde_json::from_str(&json).unwrap_or_default();
        let chapters = parsed
            .into_iter()
            .map(|c| RawChapter {
                start_ms: (c.time * 1000.0).round() as i64,
                duration_ms: 0,
                title: c.title.unwrap_or_default(),
            })
            .collect();
        Ok(chapters)
    }

    fn collect_telemetry_inner(ctx: &MpvContext) -> VideoTelemetry {
        let primaries = ctx
            .get_property_string("video-params/primaries")
            .unwrap_or_default();
        let gamma = ctx
            .get_property_string("video-params/gamma")
            .unwrap_or_default();
        let sig_peak = ctx.get_property_f64("video-params/sig-peak").unwrap_or(1.0);
        let is_hdr = matches!(gamma.as_str(), "pq" | "hlg" | "v-log" | "s-log1" | "s-log2")
            || sig_peak > 1.5;

        VideoTelemetry {
            mpv_version: ctx.get_property_string("mpv-version").unwrap_or_default(),
            ffmpeg_version: ctx
                .get_property_string("ffmpeg-version")
                .unwrap_or_default(),
            current_vo: ctx.get_property_string("current-vo").unwrap_or_default(),
            hwdec_current: ctx
                .get_property_string("hwdec-current")
                .unwrap_or_else(|_| "none".to_owned()),
            video_codec: ctx.get_property_string("video-codec").unwrap_or_default(),
            audio_codec: ctx
                .get_property_string("audio-codec-name")
                .unwrap_or_default(),
            width: ctx.get_property_i64("video-params/w").unwrap_or(0),
            height: ctx.get_property_i64("video-params/h").unwrap_or(0),
            fps: ctx.get_property_f64("estimated-vf-fps").unwrap_or(0.0),
            pixel_format: ctx
                .get_property_string("video-params/pixelformat")
                .unwrap_or_default(),
            primaries,
            gamma,
            sig_peak,
            colormatrix: ctx
                .get_property_string("video-params/colormatrix")
                .unwrap_or_default(),
            is_hdr,
            dropped_frames: ctx.get_property_i64("frame-drop-count").unwrap_or(0),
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
            Self::VideoReconfig { .. } | Self::EngineLog { .. } => None,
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
        let _ = self.ctx.command(&["quit"]);
        self.ctx.wakeup();
        if let Some(handle) = self.event_thread.take() {
            let _ = handle.join();
        }
    }
}
