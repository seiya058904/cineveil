//! Cineveil — Lightweight, cinematic Windows-first Rust media player.
//!
//! Architecture (`DEC-0004`):
//! - Native Win32 `MainHWND` (`tao` + DWM dark chrome + native Windows 11 Snap/resize)
//!   hosting `libmpv` (`vo=gpu-next`, `gpu-api=d3d11`, zero-copy `hwdec=auto-safe`).
//! - Synchronized owned transparent DirectComposition `wry` WebView2 overlay
//!   (`WS_EX_NOREDIRECTIONBITMAP`, zero GDI redirection, custom `cineveil://` embedded assets).
//! - During active playback when controls auto-hide, the overlay hides cleanly so `libmpv`
//!   presents unobstructed (zero overlay GPU cost, zero HDR color interference).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cineveil_core::controller::{AppNotification, BackendEvent, PlayerController};
use cineveil_core::controls::HoldKeyOutcome;
use cineveil_core::library::{discover_neighboring_media, scan_folders};
use cineveil_core::media::{
    MediaKind, WindowResizePreset, compute_resized_window_logical, is_supported_subtitle,
    media_kind_for_path,
};
use cineveil_core::persistence::{
    CineveilDb, MAX_RECENT_ENTRIES, MediaRecord, PlaylistRecord, RecentEntry, now_unix_ms,
};
use cineveil_core::queue::QueueOrigin;
use cineveil_core::settings::AppSettings;
use cineveil_core::thumbnails::{ThumbnailCache, cache_key_for_location};
use cineveil_core::{PlaybackState, SessionGeneration};
use cineveil_engine::{EngineConfig, EngineEvent, MpvEngine, VideoTelemetry};
use cineveil_platform::{
    DisplayKeepAwake, NativeSystemEvent, are_user_file_associations_registered,
    attach_owned_overlay, capture_hwnd_bmp, classify_win32_msg, downscale_image_to_jpeg,
    pick_folder, pick_media_files, pick_subtitle_file, register_user_file_associations,
    resolve_data_dir, resolve_screenshots_dir, reveal_in_explorer, set_window_visible_no_activate,
    style_cinema_window, sync_overlay_to_client, sync_overlay_to_client_with_visibility,
    unregister_user_file_associations,
};
use ipc::{RustToUi, UiCommand};
use std::sync::atomic::AtomicU64;
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::keyboard::{Key, KeyCode, ModifiersState};
use tao::platform::windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows};
use tao::window::{Fullscreen, Icon, Window, WindowBuilder};
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;
use wry::http::Response;
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use wry::{Theme, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const TOKENS_CSS: &str = include_str!("../ui/tokens.css");
const STYLES_CSS: &str = include_str!("../ui/styles.css");
const COMPONENTS_JS: &str = include_str!("../ui/components.js");
const APP_JS: &str = include_str!("../ui/app.js");

#[derive(Debug)]
enum AppEvent {
    Engine(EngineEvent),
    Ui(UiCommand),
    System(NativeSystemEvent),
    LibraryScanned(Vec<MediaRecord>),
    ThumbnailReady,
}

#[derive(Debug, Default)]
struct CliOptions {
    initial_files: Vec<String>,
    portable: bool,
    mute_audio: bool,
    auto_exit_secs: Option<u64>,
    capture_dir: Option<PathBuf>,
    capture_tag: String,
    open_modal: Option<String>,
    start_paused_after_ms: Option<u64>,
    test_transitions: bool,
}

impl CliOptions {
    fn parse() -> Self {
        let mut opts = Self {
            capture_tag: "cineveil".to_owned(),
            ..Self::default()
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--portable" => opts.portable = true,
                "--mute-audio" => opts.mute_audio = true,
                "--test-transitions" => opts.test_transitions = true,
                "--file" => {
                    if let Some(f) = args.next() {
                        opts.initial_files.push(f);
                    }
                }
                "--auto-exit" => {
                    opts.auto_exit_secs = args.next().and_then(|s| s.parse().ok());
                }
                "--capture-dir" => {
                    opts.capture_dir = args.next().map(PathBuf::from);
                }
                "--capture-tag" => {
                    if let Some(t) = args.next() {
                        opts.capture_tag = t;
                    }
                }
                "--open-modal" => {
                    opts.open_modal = args.next();
                }
                "--pause-at-ms" => {
                    opts.start_paused_after_ms = args.next().and_then(|s| s.parse().ok());
                }
                other if !other.starts_with("--") => {
                    opts.initial_files.push(other.to_owned());
                }
                _ => {}
            }
        }
        opts
    }
}

fn raw_hwnd(window: &Window) -> isize {
    match window.window_handle().expect("window handle").as_raw() {
        RawWindowHandle::Win32(h) => h.hwnd.get(),
        _ => panic!("expected Win32 HWND"),
    }
}

static UI_IPC_PUSH_COUNT: AtomicU64 = AtomicU64::new(0);

fn send_to_ui(webview: &WebView, msg: &RustToUi) {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"window.__cineveilReceive&&window.__cineveilReceive(");
    if serde_json::to_writer(&mut buf, msg).is_ok() {
        buf.extend_from_slice(b");");
        if let Ok(script) = std::str::from_utf8(&buf) {
            UI_IPC_PUSH_COUNT.fetch_add(1, Ordering::Relaxed);
            let _ = webview.evaluate_script(script);
        }
    }
}

fn send_osd(webview: &WebView, text: impl Into<String>) {
    send_to_ui(
        webview,
        &RustToUi::Osd {
            text: text.into(),
            persistent: None,
            boost: None,
        },
    );
}

fn send_boost_osd(webview: &WebView, text: impl Into<String>) {
    send_to_ui(
        webview,
        &RustToUi::Osd {
            text: text.into(),
            persistent: Some(true),
            boost: Some(true),
        },
    );
}

fn app_now_ms(boot: Instant) -> u64 {
    boot.elapsed().as_millis() as u64
}

fn format_seek_osd(delta_ms: i64) -> String {
    let sign = if delta_ms >= 0 { "+" } else { "-" };
    let total_secs = delta_ms.unsigned_abs() / 1000;
    if total_secs >= 60 {
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        if secs == 0 {
            format!("{sign}{mins}m")
        } else {
            format!("{sign}{mins}m {secs:02}s")
        }
    } else {
        format!("{sign}{total_secs}s")
    }
}

/// Rasterize Cineveil's original dark-slate + warm-amber play prism icon (48x48 RGBA)
/// for Windows titlebar and taskbar identity with zero extra image crate dependencies.
fn create_cineveil_window_icon() -> Option<Icon> {
    const SIZE: usize = 48;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let center = (SIZE as f32 - 1.0) * 0.5;
    let half = 21.0_f32;
    let radius = 9.0_f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32;
            let fy = y as f32;
            let dx = (fx - center).abs() - (half - radius);
            let dy = (fy - center).abs() - (half - radius);
            let out_d =
                (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius;

            let idx = (y * SIZE + x) * 4;
            if out_d > 0.75 {
                continue;
            }

            let alpha_cov = (0.75 - out_d).clamp(0.0, 1.0);
            let mut r = 20.0_f32 + (1.0 - (fy / SIZE as f32)) * 10.0;
            let mut g = 28.0_f32 + (1.0 - (fy / SIZE as f32)) * 12.0;
            let mut b = 35.0_f32 + (1.0 - (fy / SIZE as f32)) * 14.0;
            if out_d > -1.4 {
                r += 24.0;
                g += 30.0;
                b += 35.0;
            }

            let (ax, ay) = (19.0_f32, 14.5_f32);
            let (bx, by) = (19.0_f32, 33.5_f32);
            let (cx, cy) = (34.5_f32, 24.0_f32);
            let e1 = (bx - ax) * (fy - ay) - (by - ay) * (fx - ax);
            let e2 = (cx - bx) * (fy - by) - (cy - by) * (fx - bx);
            let e3 = (ax - cx) * (fy - cy) - (ay - cy) * (fx - cx);
            if e1 <= 0.0 && e2 <= 0.0 && e3 <= 0.0 {
                r = 243.0;
                g = 196.0;
                b = 60.0;
            }

            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha_cov * 255.0) as u8;
        }
    }
    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).ok()
}

fn collect_thumb_urls(
    cache: &ThumbnailCache,
    recent: &[RecentEntry],
    library: &[MediaRecord],
) -> HashMap<String, String> {
    let present = cache.existing_keys_set();
    if present.is_empty() {
        return HashMap::new();
    }
    let mut map = HashMap::with_capacity(present.len().min(recent.len() + library.len()));
    for r in recent {
        let key = cache_key_for_location(&r.source_id);
        if present.contains(&key) {
            map.insert(r.source_id.clone(), format!("/thumb/{key}.jpg"));
        }
    }
    for m in library {
        if !map.contains_key(&m.path) {
            let key = cache_key_for_location(&m.path);
            if present.contains(&key) {
                map.insert(m.path.clone(), format!("/thumb/{key}.jpg"));
            }
        }
    }
    map
}

fn open_user_locations(
    controller: &mut PlayerController<MpvEngine>,
    locations: Vec<String>,
    start_index: usize,
    origin: Option<QueueOrigin>,
    now_ms: u64,
) -> Result<(), String> {
    if locations.len() == 1 {
        let single_path = Path::new(&locations[0]);
        if single_path.is_dir() {
            let cancel = AtomicBool::new(false);
            let found = scan_folders(&[single_path.to_path_buf()], None, 4, &cancel);
            if found.is_empty() {
                return Err("No playable media found in folder".to_owned());
            }
            let locs: Vec<String> = found.into_iter().map(|r| r.path).collect();
            let title = single_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Folder".to_owned());
            let dir_origin =
                origin.or_else(|| Some(QueueOrigin::media_collection(&title, Some(&locations[0]))));
            return controller.open_locations(locs, 0, dir_origin, now_ms);
        }
        if origin.is_none()
            && controller.settings().enqueue_neighboring_files
            && single_path.is_file()
        {
            let neighbors = discover_neighboring_media(single_path);
            if neighbors.len() > 1 {
                let target_norm = cineveil_core::media::normalize_location(&locations[0]);
                let locs: Vec<String> = neighbors
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                let idx = locs
                    .iter()
                    .position(|l| cineveil_core::media::normalize_location(l) == target_norm)
                    .unwrap_or(0);
                // Keep container origin unset (`TrackItemsIndividually = true` per BEHAVIOR.md §3)
                // so individual played files record cleanly in Recent with duration & resume bars.
                return controller.open_locations(locs, idx, None, now_ms);
            }
        }
    }
    controller.open_locations(locations, start_index, origin, now_ms)
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = CliOptions::parse();
    let boot = Instant::now();

    // Resolve durable data directory & load settings + SQLite database + bounded thumbnail cache.
    let data_dir = resolve_data_dir(cli.portable);
    let thumb_cache = Arc::new(ThumbnailCache::default_in(&data_dir));
    let settings_path = data_dir.join("settings.json");
    let settings = AppSettings::load_or_default(&settings_path);
    let db = match CineveilDb::open_in_folder(&data_dir) {
        Ok(db) => Some(db),
        Err(err) => {
            error!(error = %err, "failed to open cineveil.db; running in ephemeral mode");
            None
        }
    };

    let main_hwnd_atomic = Arc::new(AtomicIsize::new(0));
    let mut el_builder = EventLoopBuilder::<AppEvent>::with_user_event();

    let hook_hwnd = Arc::clone(&main_hwnd_atomic);
    let mut hook_proxy_cell: Option<tao::event_loop::EventLoopProxy<AppEvent>> = None;
    let proxy_slot = Arc::new(std::sync::Mutex::new(
        None::<tao::event_loop::EventLoopProxy<AppEvent>>,
    ));
    let hook_slot = Arc::clone(&proxy_slot);

    el_builder.with_msg_hook(move |msg_ptr| {
        let mh = hook_hwnd.load(Ordering::Acquire);
        if mh != 0 {
            // SAFETY: `msg_ptr` is a valid Win32 `MSG*` supplied by `tao`.
            if let Some(sys_ev) = unsafe { classify_win32_msg(msg_ptr, mh) } {
                if hook_proxy_cell.is_none()
                    && let Ok(guard) = hook_slot.lock()
                {
                    hook_proxy_cell = guard.clone();
                }
                if let Some(ref p) = hook_proxy_cell {
                    let _ = p.send_event(AppEvent::System(sys_ev));
                }
            }
        }
        false
    });

    let event_loop = el_builder.build();
    let proxy = event_loop.create_proxy();
    if let Ok(mut guard) = proxy_slot.lock() {
        *guard = Some(proxy.clone());
    }

    let main_window = WindowBuilder::new()
        .with_title("Cineveil")
        .with_window_icon(create_cineveil_window_icon())
        .with_inner_size(LogicalSize::new(1180.0, 680.0))
        .with_min_inner_size(LogicalSize::new(420.0, 260.0))
        .with_decorations(true)
        .with_transparent(false)
        .build(&event_loop)
        .expect("failed to create Cineveil main window");

    let main_hwnd = raw_hwnd(&main_window);
    main_hwnd_atomic.store(main_hwnd, Ordering::Release);
    style_cinema_window(main_hwnd);

    // Start native libmpv GPU engine immediately on MainHWND BEFORE WebView2 construction
    // so libmpv D3D11/DXGI initialization and initial 4K decode overlap with WebView2 startup.
    let first_engine_reconfig_us = Arc::new(AtomicU64::new(0));
    let reconfig_us_cb = Arc::clone(&first_engine_reconfig_us);
    let eng_proxy = proxy.clone();
    let engine = MpvEngine::start(
        EngineConfig {
            window_handle: Some(main_hwnd),
            hwdec: settings.hwdec_mode.as_mpv_value().to_owned(),
            target_colorspace_hint: settings.hdr_passthrough_hint,
            mute_audio_device: cli.mute_audio || cli.auto_exit_secs.is_some(),
            shader_cache_dir: Some(data_dir.join("shader-cache")),
            ..EngineConfig::default()
        },
        move |ev| {
            if let EngineEvent::VideoReconfig { ref telemetry, .. } = ev
                && telemetry.width > 0
            {
                let _ = reconfig_us_cb.compare_exchange(
                    0,
                    boot.elapsed().as_micros() as u64,
                    Ordering::Release,
                    Ordering::Relaxed,
                );
            }
            let _ = eng_proxy.send_event(AppEvent::Engine(ev));
        },
    )
    .expect("failed to initialize libmpv engine (ensure libmpv-2.dll is present)");

    let mut controller = PlayerController::new(engine, db, settings);
    if !cli.initial_files.is_empty() {
        let now = app_now_ms(boot);
        if let Err(err) =
            open_user_locations(&mut controller, cli.initial_files.clone(), 0, None, now)
        {
            warn!(error = %err, "failed to open CLI media");
        }
    }

    let overlay_window = WindowBuilder::new()
        .with_title("Cineveil HUD")
        .with_decorations(false)
        .with_undecorated_shadow(false)
        .with_transparent(true)
        .with_no_redirection_bitmap(true)
        .with_skip_taskbar(true)
        .with_owner_window(main_hwnd)
        .with_inner_size(LogicalSize::new(1180.0, 680.0))
        .build(&event_loop)
        .expect("failed to create Cineveil overlay window");

    let overlay_hwnd = raw_hwnd(&overlay_window);
    attach_owned_overlay(main_hwnd, overlay_hwnd);
    sync_overlay_to_client(main_hwnd, overlay_hwnd);

    let ipc_proxy = proxy.clone();
    let proto_thumbs = Arc::clone(&thumb_cache);
    let wv_data_dir = data_dir.join("webview2");
    let _ = std::fs::create_dir_all(&wv_data_dir);
    let mut web_context = WebContext::new(Some(wv_data_dir));
    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_transparent(true)
        .with_theme(Theme::Dark)
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter \
             --disable-background-networking --disable-component-update --disable-domain-reliability \
             --disable-sync --no-default-browser-check --renderer-process-limit=1",
        )
        .with_custom_protocol("cineveil".to_owned(), move |_id, req| {
            let path = req.uri().path();
            if let Some(key) = path.strip_prefix("/thumb/") {
                if let Some(file_path) = proto_thumbs.resolve_key_path(key)
                    && let Ok(bytes) = std::fs::read(&file_path)
                {
                    return Response::builder()
                        .status(200)
                        .header("Content-Type", "image/jpeg")
                        .header("Cache-Control", "public, max-age=86400")
                        .body(std::borrow::Cow::Owned(bytes))
                        .expect("thumb response");
                }
                return Response::builder()
                    .status(404)
                    .header("Content-Type", "text/plain")
                    .body(std::borrow::Cow::Borrowed(&b"not found"[..]))
                    .expect("404 response");
            }
            let (body, mime): (&[u8], &str) = match path {
                "/tokens.css" => (TOKENS_CSS.as_bytes(), "text/css; charset=utf-8"),
                "/styles.css" => (STYLES_CSS.as_bytes(), "text/css; charset=utf-8"),
                "/components.js" => (
                    COMPONENTS_JS.as_bytes(),
                    "application/javascript; charset=utf-8",
                ),
                "/app.js" => (APP_JS.as_bytes(), "application/javascript; charset=utf-8"),
                _ => (INDEX_HTML.as_bytes(), "text/html; charset=utf-8"),
            };
            Response::builder()
                .status(200)
                .header("Content-Type", mime)
                .body(std::borrow::Cow::Borrowed(body))
                .expect("static response")
        })
        .with_url("cineveil://localhost/index.html")
        .with_ipc_handler(
            move |req| match serde_json::from_str::<UiCommand>(req.body()) {
                Ok(cmd) => {
                    let _ = ipc_proxy.send_event(AppEvent::Ui(cmd));
                }
                Err(err) => {
                    warn!(error = %err, body = req.body(), "ignored malformed UI IPC command");
                }
            },
        )
        .build(&overlay_window)
        .expect("failed to create Cineveil WebView2");

    let init_ms = boot.elapsed().as_secs_f64() * 1000.0;
    info!(
        vo = controller.backend().active_vo_config(),
        dpi = main_window.scale_factor(),
        init_ms = format_args!("{init_ms:.1}"),
        data_dir = %data_dir.display(),
        "Cineveil initialized"
    );

    let keep_awake = DisplayKeepAwake::new();
    let scan_cancel = Arc::new(AtomicBool::new(false));

    let mut ui_ready = false;
    let mut ui_ready_ms: Option<f64> = None;
    let mut first_frame_ms: Option<f64> = None;
    let mut last_pos_ui_push_ms: u64 = 0;
    let mut view_mode_player = !cli.initial_files.is_empty();
    let mut home_data_dirty = view_mode_player;
    let mut associations_registered = are_user_file_associations_registered();
    let mut is_pip = false;
    let mut pre_pip_size: Option<LogicalSize<f64>> = None;
    let mut overlay_hidden_for_playback = false;
    let mut pending_overlay_hide_at_ms: Option<u64> = None;
    let mut pending_video_click_at_ms: Option<u64> = None;
    let mut pending_thumb_capture: Option<(SessionGeneration, String, u64)> = None;
    let mut next_async_cmd_id: u64 = 1;
    let mut inflight_thumb_cmd: Option<(u64, SessionGeneration, String, PathBuf)> = None;
    let mut last_main_mouse_pos: Option<(i16, i16)> = None;
    let mut pending_dropped_paths: Vec<PathBuf> = Vec::new();
    let mut modifiers = ModifiersState::empty();
    let mut native_space_down = false;
    let mut last_telemetry = VideoTelemetry::default();
    let mut did_pause_at = false;
    let mut did_open_modal = false;
    let mut did_capture = false;
    let mut did_resize = false;
    let mut did_fs = false;
    let mut did_restore = false;
    let has_cli_timers = cli.auto_exit_secs.is_some()
        || cli.capture_dir.is_some()
        || cli.start_paused_after_ms.is_some()
        || cli.open_modal.is_some()
        || cli.test_transitions;

    let push_thumbs = Arc::clone(&thumb_cache);
    let push_home_data = move |wv: &WebView, ctrl: &PlayerController<MpvEngine>| {
        if let Some(db) = ctrl.db() {
            let recent = db
                .load_recent_entries(MAX_RECENT_ENTRIES)
                .unwrap_or_default();
            let mut library = db
                .load_library_cache(MediaKind::Video)
                .map(|c| c.records)
                .unwrap_or_default();
            if let Ok(music) = db.load_library_cache(MediaKind::Music) {
                library.extend(music.records);
            }
            let playlists = db.list_playlists().unwrap_or_default();
            let thumbs = collect_thumb_urls(&push_thumbs, &recent, &library);
            send_to_ui(
                wv,
                &RustToUi::HomeData {
                    recent: Some(recent),
                    library: Some(library),
                    playlists: Some(playlists),
                    thumbs: Some(thumbs),
                },
            );
        }
    };

    let push_state = |wv: &WebView,
                      ctrl: &mut PlayerController<MpvEngine>,
                      include_queue: bool,
                      switch_to_player: bool| {
        let snapshot = ctrl.snapshot();
        let queue = include_queue.then(|| ctrl.queue().items().to_vec());
        send_to_ui(
            wv,
            &RustToUi::State {
                snapshot: Box::new(snapshot),
                queue,
                switch_to_player,
            },
        );
        for notif in ctrl.drain_notifications() {
            send_to_ui(
                wv,
                &RustToUi::Notification {
                    notification: notif,
                },
            );
        }
    };

    let push_tick = |wv: &WebView, ctrl: &PlayerController<MpvEngine>| {
        send_to_ui(
            wv,
            &RustToUi::Tick {
                position_ms: ctrl.position_ms(),
                duration_ms: ctrl.duration_ms(),
                seeking: ctrl.is_seeking(),
                buffering: ctrl.is_buffering(),
                buffering_percent: ctrl.buffering_percent(),
                current_chapter_index: ctrl.current_chapter_index(),
            },
        );
    };

    let spawn_library_scan =
        |folders: Vec<PathBuf>,
         cancel_flag: Arc<AtomicBool>,
         tx: tao::event_loop::EventLoopProxy<AppEvent>| {
            cancel_flag.store(false, Ordering::Release);
            std::thread::Builder::new()
                .name("cineveil-library-scan".to_owned())
                .spawn(move || {
                    let records = scan_folders(&folders, None, 6, &cancel_flag);
                    let _ = tx.send_event(AppEvent::LibraryScanned(records));
                })
                .ok();
        };

    event_loop.run(move |event, _, control_flow| {
        let _keep_web_context_alive = &web_context;

        match event {
            Event::MainEventsCleared => {
                let now = app_now_ms(boot);

                // Flush batched multi-file drag-and-drop as a single queue.
                if !pending_dropped_paths.is_empty() {
                    let dropped = std::mem::take(&mut pending_dropped_paths);
                    pending_overlay_hide_at_ms = None;
                    handle_dropped_paths(
                        &dropped,
                        &mut controller,
                        &webview,
                        &mut view_mode_player,
                        &mut home_data_dirty,
                        &mut overlay_hidden_for_playback,
                        main_hwnd,
                        overlay_hwnd,
                        now,
                        &push_state,
                    );
                }

                // Poll native Space press-and-hold 2x/4x speed boost on main_hwnd.
                if view_mode_player {
                    let cur_speed = controller.speed();
                    let hold_out = controller.controls_mut().poll_hold_boost(now, cur_speed);
                    if let HoldKeyOutcome::ApplyTemporarySpeed(boost) = hold_out
                        && controller.apply_hold_outcome(hold_out, now).is_ok()
                    {
                        pending_overlay_hide_at_ms = None;
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        send_boost_osd(&webview, format!("{boost}× Fast forward"));
                        push_state(&webview, &mut controller, false, false);
                    }
                }

                // Deferred asynchronous thumbnail capture (~900ms past VideoReconfig, off startup path).
                if let Some((_, _, trigger_at)) = pending_thumb_capture
                    && now >= trigger_at
                {
                    let (thumb_gen, loc, _) = pending_thumb_capture.take().unwrap();
                    if thumb_gen == controller.backend().current_generation()
                        && controller.current_location() == loc
                        && matches!(
                            controller.state(),
                            PlaybackState::Playing | PlaybackState::Paused
                        )
                        && inflight_thumb_cmd.is_none()
                        && thumb_cache.existing_key(&loc).is_none()
                        && thumb_cache.ensure_dir().is_ok()
                    {
                        let stage = thumb_cache.stage_temp_path(&loc);
                        let req_id = next_async_cmd_id;
                        next_async_cmd_id = next_async_cmd_id.wrapping_add(1).max(1);
                        if controller
                            .backend()
                            .screenshot_to_file_async(req_id, &stage, false)
                            .is_ok()
                        {
                            inflight_thumb_cmd = Some((req_id, thumb_gen, loc, stage));
                        }
                    }
                }

                // Auto-hide controls smoothly: start CSS 220ms fade-out first, then SW_HIDE
                // the WebView2 overlay after the transition completes (0ms in reduced motion)
                // so fade-out stays visually fluid while hidden playback preserves 0.0ms WebView2 CPU.
                if view_mode_player && controller.controls_mut().tick(now) {
                    push_state(&webview, &mut controller, false, false);
                    if !overlay_hidden_for_playback && controller.state() == PlaybackState::Playing
                    {
                        if controller.settings().reduced_motion {
                            pending_overlay_hide_at_ms = None;
                            overlay_hidden_for_playback = true;
                            last_main_mouse_pos = None;
                            set_window_visible_no_activate(overlay_hwnd, false);
                        } else {
                            pending_overlay_hide_at_ms = Some(now.saturating_add(230));
                        }
                    }
                }

                if let Some(hide_at) = pending_overlay_hide_at_ms
                    && now >= hide_at
                {
                    pending_overlay_hide_at_ms = None;
                    if view_mode_player
                        && !overlay_hidden_for_playback
                        && controller.controls().controls_hidden
                        && controller.state() == PlaybackState::Playing
                    {
                        overlay_hidden_for_playback = true;
                        last_main_mouse_pos = None;
                        set_window_visible_no_activate(overlay_hwnd, false);
                    }
                }

                // Debounced single-click on hidden-HUD video canvas (cancelled cleanly by double-click).
                if let Some(click_at) = pending_video_click_at_ms
                    && now >= click_at
                {
                    pending_video_click_at_ms = None;
                    let _ = controller.toggle_play_pause(now);
                    controller.controls_mut().on_user_interaction(now);
                    if overlay_hidden_for_playback {
                        overlay_hidden_for_playback = false;
                        sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                    }
                    push_state(&webview, &mut controller, false, false);
                }

                // Keep display awake strictly during active video playback.
                let want_awake = controller.settings().keep_display_awake
                    && controller.state() == PlaybackState::Playing
                    && !controller.controls().is_audio_only;
                if want_awake && !keep_awake.is_active() {
                    keep_awake.acquire();
                } else if !want_awake && keep_awake.is_active() {
                    keep_awake.release();
                }

                // Verification automation hooks (only active when CLI verification flags passed).
                if let Some(pause_ms) = cli.start_paused_after_ms
                    && !did_pause_at
                    && now >= pause_ms
                {
                    did_pause_at = true;
                    pending_overlay_hide_at_ms = None;
                    let _ = controller.pause(now);
                    if overlay_hidden_for_playback {
                        overlay_hidden_for_playback = false;
                        sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                    }
                    push_state(&webview, &mut controller, true, false);
                }

                if let Some(ref modal_name) = cli.open_modal
                    && ui_ready
                    && !did_open_modal
                    && now >= 1400
                {
                    did_open_modal = true;
                    send_to_ui(
                        &webview,
                        &RustToUi::OpenModal {
                            modal: modal_name.clone(),
                        },
                    );
                }

                if cli.test_transitions {
                    if !did_resize && now >= 1200 {
                        did_resize = true;
                        main_window.set_inner_size(LogicalSize::new(1280.0, 740.0));
                        println!("TRANSITION resize -> 1280x740 logical");
                    }
                    if !did_fs && now >= 2200 {
                        did_fs = true;
                        main_window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                        println!("TRANSITION fullscreen -> borderless");
                    }
                    if !did_restore && now >= 3200 {
                        did_restore = true;
                        main_window.set_fullscreen(None);
                        println!("TRANSITION fullscreen -> restored");
                    }
                }

                if let Some(ref cap_dir) = cli.capture_dir
                    && ui_ready
                    && !did_capture
                    && now >= 2200
                {
                    did_capture = true;
                    let _ = std::fs::create_dir_all(cap_dir);
                    let tag = &cli.capture_tag;
                    let main_bmp = cap_dir.join(format!("{tag}_main.bmp"));
                    let ov_bmp = cap_dir.join(format!("{tag}_overlay.bmp"));
                    let mpv_png = cap_dir.join(format!("{tag}_frame.png"));
                    if let Ok((w, h, nb)) = capture_hwnd_bmp(main_hwnd, &main_bmp) {
                        println!("CAPTURE {tag}_main: {w}x{h} non_black={nb}");
                    }
                    if let Ok((w, h, nb)) = capture_hwnd_bmp(overlay_hwnd, &ov_bmp) {
                        println!("CAPTURE {tag}_overlay: {w}x{h} non_black={nb}");
                    }
                    if view_mode_player {
                        let _ = controller.backend().screenshot_to_file(&mpv_png, true);
                    }
                }

                if let Some(secs) = cli.auto_exit_secs
                    && boot.elapsed() >= Duration::from_secs(secs)
                {
                    let tel = controller.backend().collect_telemetry();
                    let snap = controller.snapshot();
                    let eng_reconfig_us = first_engine_reconfig_us.load(Ordering::Acquire);
                    let eng_reconfig_ms = if eng_reconfig_us > 0 {
                        eng_reconfig_us as f64 / 1000.0
                    } else {
                        -1.0
                    };
                    println!(
                        "CINEVEIL_SUMMARY vo={} hwdec={} {}x{} fps={:.1} dropped={} state={:?} pos_ms={} dur_ms={}",
                        tel.current_vo,
                        tel.hwdec_current,
                        tel.width,
                        tel.height,
                        tel.fps,
                        tel.dropped_frames,
                        snap.state,
                        snap.position_ms,
                        snap.duration_ms
                    );
                    println!(
                        "CINEVEIL_TIMING init_ms={:.2} ui_ready_ms={:.2} first_frame_ms={:.2} ui_ipc_pushes={} overlay_hidden={}",
                        init_ms,
                        ui_ready_ms.unwrap_or(-1.0),
                        first_frame_ms.unwrap_or(-1.0),
                        UI_IPC_PUSH_COUNT.load(Ordering::Relaxed),
                        overlay_hidden_for_playback
                    );
                    println!("CINEVEIL_DIAG engine_reconfig_ms={eng_reconfig_ms:.2}");
                    if let Some((_, _, _, stage)) = inflight_thumb_cmd.take() {
                        let _ = std::fs::remove_file(&stage);
                    }
                    controller.flush_current_progress(now);
                    if let Some(db) = controller.db() {
                        let _ = db.checkpoint();
                    }
                    let _ = controller.settings().save_atomic(&settings_path);
                    *control_flow = ControlFlow::Exit;
                }

                // Compute exact next absolute deadline (never pushed back by incoming Engine events!).
                if *control_flow != ControlFlow::Exit {
                    let mut next_deadline: Option<Instant> = None;
                    let mut consider = |target_ms: u64| {
                        let inst = boot + Duration::from_millis(target_ms);
                        next_deadline = Some(match next_deadline {
                            Some(cur) if cur <= inst => cur,
                            _ => inst,
                        });
                    };

                    if view_mode_player
                        && !overlay_hidden_for_playback
                        && controller.state() == PlaybackState::Playing
                        && let Some(hide_at) = controller.controls().next_auto_hide_deadline_ms()
                    {
                        consider(hide_at);
                    }
                    if let Some(hide_at) = pending_overlay_hide_at_ms {
                        consider(hide_at);
                    }
                    if let Some(click_at) = pending_video_click_at_ms {
                        consider(click_at);
                    }
                    if let Some(boost_at) = controller.controls().hold_boost_deadline_ms() {
                        consider(boost_at);
                    }
                    if let Some((_, _, thumb_at)) = pending_thumb_capture {
                        consider(thumb_at);
                    }

                    if has_cli_timers {
                        if let Some(p) = cli.start_paused_after_ms
                            && !did_pause_at
                        {
                            consider(p);
                        }
                        if cli.open_modal.is_some() && !did_open_modal {
                            consider(1400);
                        }
                        if cli.capture_dir.is_some() && !did_capture {
                            consider(2200);
                        }
                        if cli.test_transitions {
                            if !did_resize {
                                consider(1200);
                            }
                            if !did_fs {
                                consider(2200);
                            }
                            if !did_restore {
                                consider(3200);
                            }
                        }
                        if let Some(secs) = cli.auto_exit_secs {
                            consider(secs.saturating_mul(1000));
                        }
                    }

                    *control_flow = match next_deadline {
                        Some(deadline) => ControlFlow::WaitUntil(deadline),
                        None => ControlFlow::Wait,
                    };
                }
            }

            Event::WindowEvent {
                window_id,
                event,
                ..
            } => match event {
                WindowEvent::CloseRequested => {
                    info!(
                        is_main = (window_id == main_window.id()),
                        "Window close requested"
                    );
                    scan_cancel.store(true, Ordering::Release);
                    if let Some((_, _, _, stage)) = inflight_thumb_cmd.take() {
                        let _ = std::fs::remove_file(&stage);
                    }
                    controller.flush_current_progress(app_now_ms(boot));
                    if let Some(db) = controller.db() {
                        let _ = db.checkpoint();
                    }
                    let _ = controller.settings().save_atomic(&settings_path);
                    *control_flow = ControlFlow::Exit;
                }
                WindowEvent::Resized(_)
                | WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                    if window_id == main_window.id() =>
                {
                    if !overlay_hidden_for_playback {
                        sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                    }
                }
                WindowEvent::Focused(true) if window_id == main_window.id() => {
                    if !overlay_hidden_for_playback {
                        sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                    }
                }
                WindowEvent::Focused(false) if window_id == main_window.id() => {
                    modifiers = ModifiersState::empty();
                    native_space_down = false;
                    let now = app_now_ms(boot);
                    let cancel_out = controller.controls_mut().cancel_hold_space();
                    if matches!(cancel_out, HoldKeyOutcome::RestoreSpeed(_))
                        && controller.apply_hold_outcome(cancel_out, now).is_ok()
                    {
                        send_to_ui(&webview, &RustToUi::HideOsd);
                        push_state(&webview, &mut controller, false, false);
                    }
                }
                WindowEvent::ModifiersChanged(next_mods) => {
                    modifiers = next_mods;
                }
                WindowEvent::KeyboardInput {
                    event: key_ev,
                    is_synthetic: false,
                    ..
                } if window_id == main_window.id() => {
                    let now = app_now_ms(boot);
                    handle_main_window_key(
                        &key_ev,
                        modifiers,
                        &mut native_space_down,
                        now,
                        &main_window,
                        main_hwnd,
                        overlay_hwnd,
                        &webview,
                        &data_dir,
                        &last_telemetry,
                        &mut controller,
                        &mut view_mode_player,
                        &mut home_data_dirty,
                        &mut is_pip,
                        &mut pre_pip_size,
                        &mut overlay_hidden_for_playback,
                        &mut pending_overlay_hide_at_ms,
                        &mut last_main_mouse_pos,
                        &push_state,
                    );
                }
                WindowEvent::DroppedFile(path) => {
                    pending_dropped_paths.push(path);
                }
                _ => {}
            },

            Event::UserEvent(AppEvent::System(sys_ev)) => {
                let now = app_now_ms(boot);
                match sys_ev {
                    NativeSystemEvent::WakeOverlay(mx, my) => {
                        let moved_enough = match last_main_mouse_pos {
                            Some((lx, ly)) => {
                                (i32::from(mx) - i32::from(lx)).abs() >= 2
                                    || (i32::from(my) - i32::from(ly)).abs() >= 2
                            }
                            None => {
                                // First WM_MOUSEMOVE after SW_HIDE can be synthetic; record baseline
                                // and require genuine physical movement if hidden.
                                last_main_mouse_pos = Some((mx, my));
                                !overlay_hidden_for_playback
                            }
                        };
                        if moved_enough {
                            last_main_mouse_pos = Some((mx, my));
                            pending_overlay_hide_at_ms = None;
                            let woke_controls = controller.controls_mut().on_pointer_moved(now);
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                                push_state(&webview, &mut controller, false, false);
                            } else if woke_controls {
                                push_state(&webview, &mut controller, false, false);
                            }
                        }
                    }
                    NativeSystemEvent::VideoClick => {
                        pending_overlay_hide_at_ms = None;
                        if overlay_hidden_for_playback {
                            // Keep overlay hidden during the 210ms double-click window so a rapid
                            // 2nd click natively triggers WM_LBUTTONDBLCLK (Fullscreen) without
                            // flashing the HUD or spuriously pausing playback.
                            pending_video_click_at_ms = Some(now.saturating_add(210));
                        } else {
                            let woke = controller.controls_mut().on_user_interaction(now);
                            if woke {
                                push_state(&webview, &mut controller, false, false);
                            }
                            pending_video_click_at_ms = Some(now.saturating_add(210));
                        }
                    }
                    NativeSystemEvent::VideoDoubleClick => {
                        pending_video_click_at_ms = None;
                        pending_overlay_hide_at_ms = None;
                        let fs = main_window.fullscreen().is_none();
                        if fs && is_pip {
                            is_pip = false;
                            main_window.set_always_on_top(false);
                        }
                        main_window.set_fullscreen(fs.then_some(Fullscreen::Borderless(None)));
                        if !overlay_hidden_for_playback {
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::WindowState {
                                fullscreen: fs,
                                pip: is_pip,
                            },
                        );
                    }
                    NativeSystemEvent::VideoRightClick(rx, ry) => {
                        pending_overlay_hide_at_ms = None;
                        controller.controls_mut().on_user_interaction(now);
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        push_state(&webview, &mut controller, false, false);
                        let sf = main_window.scale_factor().max(0.5);
                        send_to_ui(
                            &webview,
                            &RustToUi::OpenVideoContextMenu {
                                x: f64::from(rx) / sf,
                                y: f64::from(ry) / sf,
                            },
                        );
                    }
                    NativeSystemEvent::WheelVolume(delta) => {
                        pending_overlay_hide_at_ms = None;
                        if let Ok(v) = controller.adjust_volume(delta) {
                            controller.controls_mut().on_user_interaction(now);
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                            send_osd(&webview, format!("Volume {v}%"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    NativeSystemEvent::MediaPlayPause => {
                        let _ = controller.toggle_play_pause(now);
                        if controller.state() != PlaybackState::Playing {
                            pending_overlay_hide_at_ms = None;
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                        }
                        push_state(&webview, &mut controller, false, false);
                    }
                    NativeSystemEvent::MediaPlay => {
                        let _ = controller.play(now);
                        push_state(&webview, &mut controller, false, false);
                    }
                    NativeSystemEvent::MediaPause => {
                        pending_overlay_hide_at_ms = None;
                        let _ = controller.pause(now);
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        push_state(&webview, &mut controller, false, false);
                    }
                    NativeSystemEvent::MediaStop => {
                        pending_overlay_hide_at_ms = None;
                        let _ = controller.stop(now);
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        push_state(&webview, &mut controller, false, false);
                    }
                    NativeSystemEvent::MediaNext => {
                        pending_overlay_hide_at_ms = None;
                        let _ = controller.next_track(now);
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        push_state(&webview, &mut controller, true, false);
                    }
                    NativeSystemEvent::MediaPrevious => {
                        pending_overlay_hide_at_ms = None;
                        let _ = controller.previous_track(now);
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        push_state(&webview, &mut controller, true, false);
                    }
                    NativeSystemEvent::VolumeMute => {
                        if let Ok(muted) = controller.toggle_mute() {
                            pending_overlay_hide_at_ms = None;
                            controller.controls_mut().on_user_interaction(now);
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                            send_osd(&webview, if muted { "Muted" } else { "Unmuted" });
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    NativeSystemEvent::VolumeUp => {
                        if let Ok(v) = controller.adjust_volume(5) {
                            pending_overlay_hide_at_ms = None;
                            controller.controls_mut().on_user_interaction(now);
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                            send_osd(&webview, format!("Volume {v}%"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    NativeSystemEvent::VolumeDown => {
                        if let Ok(v) = controller.adjust_volume(-5) {
                            pending_overlay_hide_at_ms = None;
                            controller.controls_mut().on_user_interaction(now);
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                            send_osd(&webview, format!("Volume {v}%"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    NativeSystemEvent::SystemSuspending => {
                        info!("Windows sleep/suspend detected; pausing playback and flushing progress");
                        let _ = controller.pause(now);
                        controller.flush_progress_to_disk();
                        if let Some(db) = controller.db() {
                            let _ = db.checkpoint();
                        }
                        let _ = controller.settings().save_atomic(&settings_path);
                    }
                    NativeSystemEvent::DisplayChanged => {
                        info!("Display topology changed; resynchronizing overlay bounds");
                        if !overlay_hidden_for_playback {
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                    }
                }
            }

            Event::UserEvent(AppEvent::ThumbnailReady) => {
                home_data_dirty = true;
                if ui_ready && !view_mode_player {
                    push_home_data(&webview, &controller);
                    home_data_dirty = false;
                }
            }

            Event::UserEvent(AppEvent::Engine(ev)) => {
                let now = app_now_ms(boot);
                if let EngineEvent::CommandReply { request_id, ok } = ev {
                    if inflight_thumb_cmd
                        .as_ref()
                        .is_some_and(|(id, _, _, _)| *id == request_id)
                        && let Some((_, thumb_gen, loc, stage)) = inflight_thumb_cmd.take()
                    {
                        let still_same_session = ok
                            && thumb_gen == controller.backend().current_generation()
                            && controller.current_location() == loc;
                        if still_same_session {
                            let cache = Arc::clone(&thumb_cache);
                            let tx = proxy.clone();
                            let spawn_stage = stage.clone();
                            if std::thread::Builder::new()
                                .name("cineveil-thumb-scale".to_owned())
                                .spawn(move || {
                                    // Downscale to max 480px width (quality 82) off the UI thread
                                    // so 4K thumbnails take ~15-25 KB on disk and ~0.5 MB RGBA in WebView2.
                                    let _ = downscale_image_to_jpeg(
                                        &spawn_stage,
                                        &spawn_stage,
                                        480,
                                        82,
                                    );
                                    if cache.commit_staged(&loc).is_ok() {
                                        let _ = tx.send_event(AppEvent::ThumbnailReady);
                                    } else {
                                        let _ = std::fs::remove_file(&spawn_stage);
                                    }
                                })
                                .is_err()
                            {
                                let _ = std::fs::remove_file(&stage);
                            }
                        } else {
                            let _ = std::fs::remove_file(&stage);
                        }
                    }
                    return;
                }
                if let EngineEvent::VideoReconfig {
                    generation,
                    ref telemetry,
                } = ev
                    && generation == controller.backend().current_generation()
                {
                    last_telemetry = (**telemetry).clone();
                    if last_telemetry.width > 0 {
                        if first_frame_ms.is_none() {
                            first_frame_ms = Some(boot.elapsed().as_secs_f64() * 1000.0);
                        }
                        let loc = controller.current_location();
                        if !loc.is_empty()
                            && thumb_cache.existing_key(loc).is_none()
                            && pending_thumb_capture
                                .as_ref()
                                .is_none_or(|(g, p, _)| *g != generation || p != loc)
                            && inflight_thumb_cmd
                                .as_ref()
                                .is_none_or(|(_, g, p, _)| *g != generation || p != loc)
                        {
                            pending_thumb_capture =
                                Some((generation, loc.to_owned(), now.saturating_add(900)));
                        }
                    }
                    if ui_ready && !overlay_hidden_for_playback {
                        send_to_ui(
                            &webview,
                            &RustToUi::Telemetry {
                                telemetry: Box::new(last_telemetry.clone()),
                            },
                        );
                    }
                }
                if let Some(be) = ev.into_backend_event() {
                    let is_position_only = matches!(be, BackendEvent::PositionChanged { .. });
                    let is_seek_completed = matches!(be, BackendEvent::SeekCompleted { .. });
                    let prev_state = controller.state();
                    let prev_chapter_idx = controller.current_chapter_index();
                    controller.on_backend_event(be, now);
                    let cur_state = controller.state();
                    let state_changed = prev_state != cur_state;
                    if state_changed {
                        home_data_dirty = true;
                    }

                    // Update keep-awake immediately on playback state transitions.
                    let want_awake = controller.settings().keep_display_awake
                        && cur_state == PlaybackState::Playing
                        && !controller.controls().is_audio_only;
                    if want_awake && !keep_awake.is_active() {
                        keep_awake.acquire();
                    } else if !want_awake && keep_awake.is_active() {
                        keep_awake.release();
                    }

                    // Ensure overlay reappears cleanly whenever playback pauses, ends, or errors.
                    if cur_state != PlaybackState::Playing {
                        pending_overlay_hide_at_ms = None;
                        if overlay_hidden_for_playback {
                            overlay_hidden_for_playback = false;
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                    }
                    if ui_ready {
                        // Zero-IPC optimization: skip continuous UI state pushes while the
                        // overlay is hidden during unobstructed video playback, and emit compact
                        // `Tick` updates (~8 Hz) for visible continuous position ticks.
                        let skip_hidden = overlay_hidden_for_playback
                            && cur_state == PlaybackState::Playing
                            && !state_changed
                            && !is_seek_completed;
                        let skip_throttled = is_position_only
                            && !state_changed
                            && !is_seek_completed
                            && prev_chapter_idx == controller.current_chapter_index()
                            && !controller.has_pending_notifications()
                            && now.saturating_sub(last_pos_ui_push_ms) < 120;
                        if !skip_hidden && !skip_throttled {
                            last_pos_ui_push_ms = now;
                            if is_position_only
                                && !state_changed
                                && !controller.has_pending_notifications()
                            {
                                push_tick(&webview, &controller);
                            } else {
                                push_state(&webview, &mut controller, state_changed, false);
                            }
                        }
                    }
                }
            }

            Event::UserEvent(AppEvent::LibraryScanned(records)) => {
                send_to_ui(&webview, &RustToUi::LibraryScanState { scanning: false });
                if !scan_cancel.load(Ordering::Acquire) {
                    if let Some(db) = controller.db() {
                        let folders: Vec<String> = controller
                            .settings()
                            .library_folders
                            .iter()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                        let videos: Vec<MediaRecord> = records
                            .iter()
                            .filter(|r| r.media_kind == MediaKind::Video)
                            .cloned()
                            .collect();
                        let music: Vec<MediaRecord> = records
                            .iter()
                            .filter(|r| r.media_kind == MediaKind::Music)
                            .cloned()
                            .collect();
                        let _ = db.save_library_cache(MediaKind::Video, &folders, &videos);
                        let _ = db.save_library_cache(MediaKind::Music, &folders, &music);
                    }
                    push_home_data(&webview, &controller);
                    send_to_ui(
                        &webview,
                        &RustToUi::Notification {
                            notification: AppNotification::Info {
                                message: format!("Library indexed ({} items)", records.len()),
                            },
                        },
                    );
                }
            }

            Event::UserEvent(AppEvent::Ui(cmd)) => {
                let now = app_now_ms(boot);
                match cmd {
                    UiCommand::Ready => {
                        ui_ready = true;
                        if ui_ready_ms.is_none() {
                            ui_ready_ms = Some(boot.elapsed().as_secs_f64() * 1000.0);
                        }
                        // Skip Home SQLite queries & thumbnail scans when launching directly into
                        // video playback; HomeData loads lazily on the first switch to Home.
                        let home_loaded = !view_mode_player;
                        let (recent, library, playlists, thumbs) = if home_loaded {
                            home_data_dirty = false;
                            if let Some(db) = controller.db() {
                                let recent = db
                                    .load_recent_entries(MAX_RECENT_ENTRIES)
                                    .unwrap_or_default();
                                let mut lib = db
                                    .load_library_cache(MediaKind::Video)
                                    .map(|c| c.records)
                                    .unwrap_or_default();
                                if let Ok(m) = db.load_library_cache(MediaKind::Music) {
                                    lib.extend(m.records);
                                }
                                let pls = db.list_playlists().unwrap_or_default();
                                let thumbs = collect_thumb_urls(&thumb_cache, &recent, &lib);
                                (recent, lib, pls, thumbs)
                            } else {
                                (Vec::new(), Vec::new(), Vec::new(), HashMap::new())
                            }
                        } else {
                            home_data_dirty = true;
                            (Vec::new(), Vec::new(), Vec::new(), HashMap::new())
                        };
                        send_to_ui(
                            &webview,
                            &RustToUi::Bootstrap {
                                settings: Box::new(controller.settings().clone()),
                                snapshot: Box::new(controller.snapshot()),
                                queue: controller.queue().items().to_vec(),
                                recent,
                                library,
                                playlists,
                                thumbs,
                                initial_mode: if view_mode_player {
                                    "player".to_owned()
                                } else {
                                    "home".to_owned()
                                },
                                associations_registered,
                                home_loaded,
                            },
                        );
                        if last_telemetry.width > 0 {
                            send_to_ui(
                                &webview,
                                &RustToUi::Telemetry {
                                    telemetry: Box::new(last_telemetry.clone()),
                                },
                            );
                        }
                    }
                    UiCommand::SetViewMode { mode } => {
                        let prev_player = view_mode_player;
                        view_mode_player = mode == "player";
                        if view_mode_player {
                            controller.controls_mut().on_user_interaction(now);
                        } else {
                            pending_overlay_hide_at_ms = None;
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                            if prev_player {
                                controller.flush_current_progress(now);
                                home_data_dirty = true;
                            }
                            if home_data_dirty {
                                push_home_data(&webview, &controller);
                                home_data_dirty = false;
                            }
                        }
                    }
                    UiCommand::SetHudBlocked { blocked } => {
                        controller.controls_mut().is_panel_or_popup_open = blocked;
                        if blocked {
                            pending_overlay_hide_at_ms = None;
                            if overlay_hidden_for_playback {
                                overlay_hidden_for_playback = false;
                                sync_overlay_to_client_with_visibility(
                                    main_hwnd,
                                    overlay_hwnd,
                                    true,
                                );
                            }
                        }
                    }
                    UiCommand::SetPointerOverControls { over } => {
                        controller.controls_mut().is_pointer_over_controls = over;
                        if over {
                            pending_overlay_hide_at_ms = None;
                            if controller.controls_mut().on_user_interaction(now) {
                                push_state(&webview, &mut controller, false, false);
                            }
                        } else {
                            controller.controls_mut().on_user_interaction(now);
                        }
                    }
                    UiCommand::PointerMoved => {
                        pending_overlay_hide_at_ms = None;
                        if controller.controls_mut().on_pointer_moved(now) {
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::UserActivity => {
                        pending_overlay_hide_at_ms = None;
                        if controller.controls_mut().on_user_interaction(now) {
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::PickFiles => {
                        let picked = pick_media_files(main_hwnd);
                        if !picked.is_empty() {
                            let locs: Vec<String> = picked
                                .into_iter()
                                .map(|p| p.to_string_lossy().into_owned())
                                .collect();
                            if open_user_locations(&mut controller, locs, 0, None, now).is_ok() {
                                view_mode_player = true;
                                home_data_dirty = true;
                                push_state(&webview, &mut controller, true, true);
                            }
                        }
                    }
                    UiCommand::PickOpenFolder => {
                        if let Some(folder) = pick_folder(main_hwnd, "Open Media Folder — Cineveil") {
                            let loc = folder.to_string_lossy().into_owned();
                            match open_user_locations(&mut controller, vec![loc], 0, None, now) {
                                Ok(()) => {
                                    view_mode_player = true;
                                    home_data_dirty = true;
                                    push_state(&webview, &mut controller, true, true);
                                }
                                Err(err) => {
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::Notification {
                                            notification: AppNotification::Error { message: err },
                                        },
                                    );
                                }
                            }
                        }
                    }
                    UiCommand::PickEnqueueFiles => {
                        let picked = pick_media_files(main_hwnd);
                        if !picked.is_empty() {
                            let locs: Vec<String> = picked
                                .into_iter()
                                .map(|p| p.to_string_lossy().into_owned())
                                .collect();
                            controller.enqueue_locations(locs, None);
                            push_state(&webview, &mut controller, true, false);
                        }
                    }
                    UiCommand::PickSubtitleFile => {
                        if let Some(sub) = pick_subtitle_file(main_hwnd) {
                            let _ = controller.add_external_subtitle(&sub);
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::PickLibraryFolder => {
                        if let Some(folder) = pick_folder(main_hwnd, "Select media folder — Cineveil") {
                            let mut next = controller.settings().clone();
                            if !next.library_folders.contains(&folder) {
                                next.library_folders.push(folder);
                                if let Err(err) = next.save_atomic(&settings_path) {
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::Notification {
                                            notification: AppNotification::Error {
                                                message: format!("Failed to save library folders: {err}"),
                                            },
                                        },
                                    );
                                }
                                controller.update_settings(next.clone());
                                send_to_ui(
                                    &webview,
                                    &RustToUi::SettingsSynced {
                                        settings: Box::new(controller.settings().clone()),
                                        associations_registered,
                                    },
                                );
                            }
                            send_to_ui(&webview, &RustToUi::LibraryScanState { scanning: true });
                            spawn_library_scan(
                                next.library_folders,
                                Arc::clone(&scan_cancel),
                                proxy.clone(),
                            );
                        }
                    }
                    UiCommand::RemoveLibraryFolder { path } => {
                        let target = PathBuf::from(&path);
                        let mut next = controller.settings().clone();
                        let before = next.library_folders.len();
                        next.library_folders.retain(|p| p != &target);
                        if next.library_folders.len() != before {
                            let _ = next.save_atomic(&settings_path);
                            controller.update_settings(next.clone());
                            send_to_ui(
                                &webview,
                                &RustToUi::SettingsSynced {
                                    settings: Box::new(controller.settings().clone()),
                                    associations_registered,
                                },
                            );
                            if next.library_folders.is_empty() {
                                if let Some(db) = controller.db() {
                                    let _ = db.save_library_cache(MediaKind::Video, &[], &[]);
                                    let _ = db.save_library_cache(MediaKind::Music, &[], &[]);
                                }
                                push_home_data(&webview, &controller);
                            } else {
                                send_to_ui(&webview, &RustToUi::LibraryScanState { scanning: true });
                                spawn_library_scan(
                                    next.library_folders,
                                    Arc::clone(&scan_cancel),
                                    proxy.clone(),
                                );
                            }
                        }
                    }
                    UiCommand::RescanLibrary => {
                        let folders = controller.settings().library_folders.clone();
                        if !folders.is_empty() {
                            send_to_ui(&webview, &RustToUi::LibraryScanState { scanning: true });
                            spawn_library_scan(folders, Arc::clone(&scan_cancel), proxy.clone());
                        }
                    }
                    UiCommand::CancelLibraryScan => {
                        scan_cancel.store(true, Ordering::Release);
                        send_to_ui(&webview, &RustToUi::LibraryScanState { scanning: false });
                        send_to_ui(
                            &webview,
                            &RustToUi::Notification {
                                notification: AppNotification::Info {
                                    message: "Library scan cancelled".to_owned(),
                                },
                            },
                        );
                    }
                    UiCommand::OpenLocations {
                        locations,
                        start_index,
                    } => {
                        match open_user_locations(&mut controller, locations, start_index, None, now) {
                            Ok(()) => {
                                view_mode_player = true;
                                home_data_dirty = true;
                                push_state(&webview, &mut controller, true, true);
                            }
                            Err(err) => {
                                send_to_ui(
                                    &webview,
                                    &RustToUi::Notification {
                                        notification: AppNotification::Error { message: err },
                                    },
                                );
                            }
                        }
                    }
                    UiCommand::EnqueueLocations { locations } => {
                        let count = locations.len();
                        controller.enqueue_locations(locations, None);
                        push_state(&webview, &mut controller, true, false);
                        if count > 0 {
                            send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Info {
                                        message: format!(
                                            "Added {count} {} to play queue",
                                            if count == 1 { "item" } else { "items" }
                                        ),
                                    },
                                },
                            );
                        }
                    }
                    UiCommand::RetryCurrent => {
                        let _ = controller.retry_current(now);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::TogglePlayPause => {
                        let _ = controller.toggle_play_pause(now);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::SeekAbsoluteMs { generation, resume_seek_seq, position_ms } => {
                        let _ = controller.seek_from_snapshot(generation, resume_seek_seq, position_ms, now);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::SeekRelativeMs { delta_ms } => {
                        if let Ok((_, cumulative)) = controller.seek_relative_ms(delta_ms, now) {
                            send_osd(&webview, format_seek_osd(cumulative));
                        }
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::JumpToChapter { index } => {
                        if let Ok(Some(_)) = controller.jump_to_chapter_at(index, now) {
                            let title = controller
                                .chapters()
                                .get(index)
                                .map(|c| c.title.clone())
                                .filter(|t| !t.is_empty())
                                .unwrap_or_else(|| format!("Chapter {}", index + 1));
                            send_osd(&webview, title);
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::NextChapter => {
                        if let Ok(Some((_, title))) = controller.next_chapter(now) {
                            send_osd(&webview, title);
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::PreviousChapter => {
                        if let Ok(Some((_, title))) = controller.previous_chapter(now) {
                            send_osd(&webview, title);
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::FrameStep { forward } => {
                        let _ = controller.frame_step(forward, now);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::NextTrack => {
                        let _ = controller.next_track(now);
                        push_state(&webview, &mut controller, true, false);
                    }
                    UiCommand::PreviousTrack => {
                        let _ = controller.previous_track(now);
                        push_state(&webview, &mut controller, true, false);
                    }
                    UiCommand::PlayQueueIndex { index } => {
                        let _ = controller.play_queue_index(index, now);
                        push_state(&webview, &mut controller, true, true);
                    }
                    UiCommand::MoveQueueItem { from, to } => {
                        if controller.move_queue_item(from, to) {
                            push_state(&webview, &mut controller, true, false);
                        }
                    }
                    UiCommand::RemoveQueueSlot { slot_id } => {
                        controller.remove_queue_slot(cineveil_core::queue::QueueSlotId(slot_id), now);
                        push_state(&webview, &mut controller, true, false);
                    }
                    UiCommand::ClearQueue => {
                        let _ = controller.clear_queue(now);
                        push_state(&webview, &mut controller, true, false);
                    }
                    UiCommand::ToggleShuffle => {
                        let on = controller.toggle_shuffle();
                        send_osd(&webview, if on { "Shuffle on" } else { "Shuffle off" });
                        push_state(&webview, &mut controller, true, false);
                    }
                    UiCommand::CycleRepeat => {
                        let mode = controller.cycle_repeat_mode();
                        let _ = controller.settings().save_atomic(&settings_path);
                        send_osd(&webview, format!("Repeat: {mode:?}"));
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::SetVolume { volume } => {
                        if let Ok(v) = controller.set_volume(volume) {
                            send_osd(&webview, format!("Volume {v}%"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::AdjustVolume { delta } => {
                        if let Ok(v) = controller.adjust_volume(delta) {
                            send_osd(&webview, format!("Volume {v}%"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::ToggleMute => {
                        if let Ok(muted) = controller.toggle_mute() {
                            send_osd(&webview, if muted { "Muted" } else { "Unmuted" });
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::SetSpeed { speed } => {
                        let _ = controller.set_speed(speed);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::StepSpeed { delta } => {
                        if let Ok(rate) = controller.step_speed(delta) {
                            send_osd(&webview, format!("Speed {rate}×"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::SetAudioTrack { track_id } => {
                        let _ = controller.select_audio_track(track_id);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::SetSubtitleTrack { track_id } => {
                        let _ = controller.select_subtitle_track(track_id);
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::CycleSubtitleTrack { forward } => {
                        match controller.cycle_subtitle_track(forward) {
                            Ok(Some(Some(label))) => {
                                send_osd(&webview, format!("Subtitles: {label}"));
                                push_state(&webview, &mut controller, false, false);
                            }
                            Ok(Some(None)) => {
                                send_osd(&webview, "Subtitles off");
                                push_state(&webview, &mut controller, false, false);
                            }
                            Ok(None) => {
                                send_osd(&webview, "No subtitle tracks");
                            }
                            Err(_) => {}
                        }
                    }
                    UiCommand::CycleAudioTrack { forward } => {
                        if let Ok(Some(label)) = controller.cycle_audio_track(forward) {
                            send_osd(&webview, format!("Audio: {label}"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::AdjustSubtitleDelay { delta_ms } => {
                        if let Ok(ms) = controller.adjust_subtitle_delay_ms(delta_ms) {
                            send_osd(&webview, format!("Subtitle sync {ms:+} ms"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::ResetSubtitleDelay => {
                        if controller.reset_subtitle_delay().is_ok() {
                            send_osd(&webview, "Subtitle sync reset (0 ms)");
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::AdjustAudioDelay { delta_ms } => {
                        if let Ok(ms) = controller.adjust_audio_delay_ms(delta_ms) {
                            send_osd(&webview, format!("Audio sync {ms:+} ms"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::ResetAudioDelay => {
                        if controller.reset_audio_delay().is_ok() {
                            send_osd(&webview, "Audio sync reset (0 ms)");
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::SetAspectRatio { aspect } => {
                        if controller.set_aspect_ratio(&aspect).is_ok() {
                            let label = match aspect.as_str() {
                                "auto" => "Auto",
                                "fill" => "Fill",
                                other => other,
                            };
                            send_osd(&webview, format!("Aspect ratio: {label}"));
                            push_state(&webview, &mut controller, false, false);
                        }
                    }
                    UiCommand::ResizeWindowPreset { preset } => {
                        apply_window_resize_preset(
                            &preset,
                            &main_window,
                            main_hwnd,
                            overlay_hwnd,
                            overlay_hidden_for_playback,
                            is_pip,
                            &last_telemetry,
                            &webview,
                        );
                    }
                    UiCommand::HideControls => {
                        if view_mode_player && controller.hide_controls_now(now) {
                            push_state(&webview, &mut controller, false, false);
                            if !overlay_hidden_for_playback
                                && controller.state() == PlaybackState::Playing
                            {
                                if controller.settings().reduced_motion {
                                    pending_overlay_hide_at_ms = None;
                                    overlay_hidden_for_playback = true;
                                    last_main_mouse_pos = None;
                                    set_window_visible_no_activate(overlay_hwnd, false);
                                } else {
                                    pending_overlay_hide_at_ms = Some(now.saturating_add(230));
                                }
                            }
                        }
                    }
                    UiCommand::ToggleFullscreen => {
                        let fs = main_window.fullscreen().is_none();
                        if fs && is_pip {
                            is_pip = false;
                            main_window.set_always_on_top(false);
                        }
                        main_window.set_fullscreen(fs.then_some(Fullscreen::Borderless(None)));
                        if !overlay_hidden_for_playback {
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::WindowState {
                                fullscreen: fs,
                                pip: is_pip,
                            },
                        );
                    }
                    UiCommand::SetFullscreen { fullscreen } => {
                        main_window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
                        if !overlay_hidden_for_playback {
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::WindowState {
                                fullscreen,
                                pip: is_pip,
                            },
                        );
                    }
                    UiCommand::TogglePip => {
                        if main_window.fullscreen().is_some() {
                            main_window.set_fullscreen(None);
                        }
                        is_pip = !is_pip;
                        main_window.set_always_on_top(is_pip);
                        if is_pip {
                            let sf = main_window.scale_factor();
                            let cur = main_window.inner_size().to_logical::<f64>(sf);
                            pre_pip_size = Some(cur);
                            main_window.set_inner_size(LogicalSize::new(500.0, 290.0));
                        } else if let Some(prev) = pre_pip_size.take() {
                            main_window.set_inner_size(prev);
                        }
                        if !overlay_hidden_for_playback {
                            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::WindowState {
                                fullscreen: false,
                                pip: is_pip,
                            },
                        );
                    }
                    UiCommand::TakeScreenshot => {
                        take_screenshot_and_notify(&controller, &data_dir, &webview);
                    }
                    UiCommand::RequestTelemetry => {
                        last_telemetry = controller.backend().collect_telemetry();
                        send_to_ui(
                            &webview,
                            &RustToUi::Telemetry {
                                telemetry: Box::new(last_telemetry.clone()),
                            },
                        );
                    }
                    UiCommand::UpdateSettings { settings: next } => {
                        controller.update_settings(next);
                        if let Err(err) = controller.settings().save_atomic(&settings_path) {
                            send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Error {
                                        message: format!("Could not save settings: {err}"),
                                    },
                                },
                            );
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::SettingsSynced {
                                settings: Box::new(controller.settings().clone()),
                                associations_registered,
                            },
                        );
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::ResetSettings => {
                        let folders = controller.settings().library_folders.clone();
                        let defaults = AppSettings {
                            library_folders: folders,
                            ..AppSettings::default()
                        };
                        controller.update_settings(defaults);
                        match controller.settings().save_atomic(&settings_path) {
                            Ok(()) => send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Info {
                                        message: "Settings restored to defaults".to_owned(),
                                    },
                                },
                            ),
                            Err(err) => send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Error {
                                        message: format!("Failed to save default settings: {err}"),
                                    },
                                },
                            ),
                        }
                        send_to_ui(
                            &webview,
                            &RustToUi::SettingsSynced {
                                settings: Box::new(controller.settings().clone()),
                                associations_registered,
                            },
                        );
                        push_state(&webview, &mut controller, false, false);
                    }
                    UiCommand::ClearRecent => {
                        if let Some(db) = controller.db() {
                            let _ = db.clear_recent_entries();
                        }
                        push_home_data(&webview, &controller);
                    }
                    UiCommand::RemoveRecentEntry { id } => {
                        if let Some(db) = controller.db() {
                            let _ = db.delete_recent_entry(&id);
                        }
                        push_home_data(&webview, &controller);
                    }
                    UiCommand::SaveQueueAsPlaylist { name } => {
                        if let Some(db) = controller.db() {
                            let items: Vec<MediaRecord> = controller
                                .queue()
                                .items()
                                .iter()
                                .map(|q| MediaRecord::minimal(&q.media.location, q.media.media_kind))
                                .collect();
                            let id = format!("pl_{}", now_unix_ms());
                            let pl = PlaylistRecord {
                                id,
                                display_name: name.clone(),
                                last_updated_unix_ms: now_unix_ms(),
                                items,
                            };
                            match db.save_playlist(&pl) {
                                Ok(()) => {
                                    home_data_dirty = true;
                                    if !view_mode_player {
                                        push_home_data(&webview, &controller);
                                        home_data_dirty = false;
                                    }
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::Notification {
                                            notification: AppNotification::Info {
                                                message: format!("Saved playlist \"{name}\""),
                                            },
                                        },
                                    );
                                }
                                Err(err) => {
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::Notification {
                                            notification: AppNotification::Error {
                                                message: format!("Failed to save playlist: {err}"),
                                            },
                                        },
                                    );
                                }
                            }
                        }
                    }
                    UiCommand::RenamePlaylist { id, name } => {
                        if let Some(db) = controller.db()
                            && db.rename_playlist(&id, &name).unwrap_or(false)
                        {
                            push_home_data(&webview, &controller);
                            send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Info {
                                        message: format!("Renamed playlist to \"{}\"", name.trim()),
                                    },
                                },
                            );
                        }
                    }
                    UiCommand::PlaySavedPlaylist { id } => {
                        if let Some(db) = controller.db()
                            && let Ok(Some(pl)) = db.load_playlist(&id)
                            && !pl.items.is_empty()
                        {
                            let locs: Vec<String> = pl.items.into_iter().map(|i| i.path).collect();
                            let origin = QueueOrigin::playlist(&pl.id, &pl.display_name);
                            if controller.open_locations(locs, 0, Some(origin), now).is_ok() {
                                view_mode_player = true;
                                home_data_dirty = true;
                                push_state(&webview, &mut controller, true, true);
                            }
                        }
                    }
                    UiCommand::DeletePlaylist { id } => {
                        if let Some(db) = controller.db() {
                            let _ = db.delete_playlist(&id);
                        }
                        push_home_data(&webview, &controller);
                    }
                    UiCommand::RegisterFileAssociations => {
                        if let Ok(exe) = std::env::current_exe() {
                            match register_user_file_associations(&exe) {
                                Ok(count) => {
                                    associations_registered =
                                        are_user_file_associations_registered();
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::SettingsSynced {
                                            settings: Box::new(controller.settings().clone()),
                                            associations_registered,
                                        },
                                    );
                                    send_to_ui(
                                        &webview,
                                        &RustToUi::Notification {
                                            notification: AppNotification::Info {
                                                message: format!(
                                                    "Registered Cineveil for {count} media formats in Windows Open With"
                                                ),
                                            },
                                        },
                                    );
                                }
                                Err(err) => send_to_ui(
                                    &webview,
                                    &RustToUi::Notification {
                                        notification: AppNotification::Error { message: err },
                                    },
                                ),
                            }
                        }
                    }
                    UiCommand::UnregisterFileAssociations => {
                        match unregister_user_file_associations() {
                            Ok(count) => {
                                associations_registered = are_user_file_associations_registered();
                                send_to_ui(
                                    &webview,
                                    &RustToUi::SettingsSynced {
                                        settings: Box::new(controller.settings().clone()),
                                        associations_registered,
                                    },
                                );
                                send_to_ui(
                                    &webview,
                                    &RustToUi::Notification {
                                        notification: AppNotification::Info {
                                            message: format!(
                                                "Removed Cineveil Open With associations ({count} formats cleaned)"
                                            ),
                                        },
                                    },
                                );
                            }
                            Err(err) => send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Error { message: err },
                                },
                            ),
                        }
                    }
                    UiCommand::RevealInExplorer { path } => {
                        if let Err(err) = reveal_in_explorer(Path::new(&path)) {
                            send_to_ui(
                                &webview,
                                &RustToUi::Notification {
                                    notification: AppNotification::Error { message: err },
                                },
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    });
}

fn take_screenshot_and_notify(
    controller: &PlayerController<MpvEngine>,
    data_dir: &Path,
    webview: &WebView,
) {
    let shot_dir = controller
        .settings()
        .screenshot_dir
        .clone()
        .unwrap_or_else(|| resolve_screenshots_dir(data_dir));
    let _ = std::fs::create_dir_all(&shot_dir);
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let mut out = shot_dir.join(format!("cineveil_{ts_ms}.png"));
    if out.exists() {
        for n in 1u32..1000 {
            let candidate = shot_dir.join(format!("cineveil_{ts_ms}_{n}.png"));
            if !candidate.exists() {
                out = candidate;
                break;
            }
        }
    }
    match controller.backend().screenshot_to_file(&out, true) {
        Ok(()) => {
            send_to_ui(
                webview,
                &RustToUi::Notification {
                    notification: AppNotification::ScreenshotSaved {
                        path: out.to_string_lossy().into_owned(),
                    },
                },
            );
        }
        Err(err) => {
            send_to_ui(
                webview,
                &RustToUi::Notification {
                    notification: AppNotification::Error {
                        message: format!("Screenshot failed: {err}"),
                    },
                },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_window_resize_preset(
    preset: &str,
    main_window: &Window,
    main_hwnd: isize,
    overlay_hwnd: isize,
    overlay_hidden: bool,
    is_pip: bool,
    last_telemetry: &VideoTelemetry,
    webview: &WebView,
) {
    if main_window.fullscreen().is_some() || is_pip {
        return;
    }
    let sf = main_window.scale_factor();
    let cur = main_window.inner_size().to_logical::<f64>(sf);
    let (work_w, work_h) = main_window
        .current_monitor()
        .map(|m| {
            let sz = m.size().to_logical::<f64>(sf);
            (sz.width, (sz.height - 48.0).max(400.0))
        })
        .unwrap_or((1920.0, 1032.0));
    let (vw, vh) = (
        last_telemetry.width.max(0) as u32,
        last_telemetry.height.max(0) as u32,
    );
    let (parsed, label) = match preset {
        "50%" => (Some(WindowResizePreset::VideoScale(0.5)), "Window 50%"),
        "100%" => (Some(WindowResizePreset::VideoScale(1.0)), "Window 100%"),
        "150%" => (Some(WindowResizePreset::VideoScale(1.5)), "Window 150%"),
        "fit" => (Some(WindowResizePreset::FitWorkArea), "Window Fit"),
        "step_up" => (Some(WindowResizePreset::StepCurrent(0.1)), "Window +10%"),
        "step_down" => (Some(WindowResizePreset::StepCurrent(-0.1)), "Window -10%"),
        _ => (None, ""),
    };
    if let Some(p) = parsed
        && let Some((tw, th)) =
            compute_resized_window_logical(vw, vh, cur.width, cur.height, work_w, work_h, p)
    {
        main_window.set_inner_size(LogicalSize::new(tw, th));
        if !overlay_hidden {
            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
        }
        send_osd(webview, format!("{label} ({}×{})", tw as i32, th as i32));
    }
}

/// Native keyboard handler for `main_hwnd` — ensures 100% shortcut parity when the WebView2 HUD
/// is hidden (`SW_HIDE`) during playback or immediately after launch before clicking the overlay.
#[allow(clippy::too_many_arguments)]
fn handle_main_window_key<F1>(
    key_ev: &tao::event::KeyEvent,
    mods: ModifiersState,
    native_space_down: &mut bool,
    now: u64,
    main_window: &Window,
    main_hwnd: isize,
    overlay_hwnd: isize,
    webview: &WebView,
    data_dir: &Path,
    last_telemetry: &VideoTelemetry,
    controller: &mut PlayerController<MpvEngine>,
    view_mode_player: &mut bool,
    home_data_dirty: &mut bool,
    is_pip: &mut bool,
    pre_pip_size: &mut Option<LogicalSize<f64>>,
    overlay_hidden: &mut bool,
    pending_overlay_hide_at_ms: &mut Option<u64>,
    last_main_mouse_pos: &mut Option<(i16, i16)>,
    push_state: &F1,
) where
    F1: Fn(&WebView, &mut PlayerController<MpvEngine>, bool, bool),
{
    let ctrl = mods.control_key();
    let shift = mods.shift_key();
    let alt = mods.alt_key();

    let wake_overlay = |overlay_hidden: &mut bool,
                        pending_hide: &mut Option<u64>,
                        ctrl_ref: &mut PlayerController<MpvEngine>| {
        *pending_hide = None;
        ctrl_ref.controls_mut().on_user_interaction(now);
        if *overlay_hidden {
            *overlay_hidden = false;
            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
        }
    };

    if key_ev.state == ElementState::Released {
        if key_ev.physical_key == KeyCode::Space && *native_space_down {
            *native_space_down = false;
            if *view_mode_player {
                let outcome = controller.controls_mut().on_play_pause_key_up();
                match outcome {
                    HoldKeyOutcome::RestoreSpeed(_) => {
                        if controller.apply_hold_outcome(outcome, now).is_ok() {
                            send_to_ui(webview, &RustToUi::HideOsd);
                            push_state(webview, controller, false, false);
                        }
                    }
                    HoldKeyOutcome::TogglePlayPause => {
                        let _ = controller.toggle_play_pause(now);
                        if controller.state() != PlaybackState::Playing {
                            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                        }
                        push_state(webview, controller, false, false);
                    }
                    _ => {}
                }
            }
        }
        return;
    }

    // Never hijack OS shortcuts such as Windows 11 Snap (Win+Left/Right/Up/Down).
    if mods.super_key() {
        return;
    }

    // Global shortcuts (work in both Home and Player modes)
    if ctrl && !alt {
        match key_ev.physical_key {
            KeyCode::KeyO => {
                let picked = pick_media_files(main_hwnd);
                if !picked.is_empty() {
                    let locs: Vec<String> = picked
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    if open_user_locations(controller, locs, 0, None, now).is_ok() {
                        *view_mode_player = true;
                        *home_data_dirty = true;
                        wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                        push_state(webview, controller, true, true);
                    }
                }
                return;
            }
            KeyCode::KeyU => {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_to_ui(
                    webview,
                    &RustToUi::OpenModal {
                        modal: "url".to_owned(),
                    },
                );
                return;
            }
            KeyCode::Comma => {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_to_ui(
                    webview,
                    &RustToUi::OpenModal {
                        modal: "settings".to_owned(),
                    },
                );
                return;
            }
            _ => {}
        }
    }

    if matches!(key_ev.logical_key, Key::Character("?")) || key_ev.physical_key == KeyCode::F1 {
        wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
        send_to_ui(
            webview,
            &RustToUi::OpenModal {
                modal: "shortcuts_toggle".to_owned(),
            },
        );
        return;
    }

    if key_ev.physical_key == KeyCode::Escape {
        if main_window.fullscreen().is_some() {
            main_window.set_fullscreen(None);
            if !*overlay_hidden {
                sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
            }
            send_to_ui(
                webview,
                &RustToUi::WindowState {
                    fullscreen: false,
                    pip: *is_pip,
                },
            );
        } else if *is_pip {
            *is_pip = false;
            main_window.set_always_on_top(false);
            if let Some(prev) = pre_pip_size.take() {
                main_window.set_inner_size(prev);
            }
            if !*overlay_hidden {
                sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
            }
            send_to_ui(
                webview,
                &RustToUi::WindowState {
                    fullscreen: false,
                    pip: false,
                },
            );
        } else if *view_mode_player
            && controller.state() == PlaybackState::Playing
            && !*overlay_hidden
            && controller.hide_controls_now(now)
        {
            push_state(webview, controller, false, false);
            if controller.settings().reduced_motion {
                *pending_overlay_hide_at_ms = None;
                *overlay_hidden = true;
                *last_main_mouse_pos = None;
                set_window_visible_no_activate(overlay_hwnd, false);
            } else {
                *pending_overlay_hide_at_ms = Some(now.saturating_add(230));
            }
        }
        return;
    }

    if !*view_mode_player {
        return;
    }

    // Window size presets (Alt+1..4, Ctrl+=/−)
    if alt && !ctrl && !shift {
        let preset = match key_ev.physical_key {
            KeyCode::Digit1 => Some("50%"),
            KeyCode::Digit2 => Some("100%"),
            KeyCode::Digit3 => Some("150%"),
            KeyCode::Digit4 => Some("fit"),
            _ => None,
        };
        if let Some(p) = preset {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            apply_window_resize_preset(
                p,
                main_window,
                main_hwnd,
                overlay_hwnd,
                *overlay_hidden,
                *is_pip,
                last_telemetry,
                webview,
            );
            return;
        }
    }
    if ctrl && !alt {
        if key_ev.physical_key == KeyCode::Equal || key_ev.physical_key == KeyCode::NumpadAdd {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            apply_window_resize_preset(
                "step_up",
                main_window,
                main_hwnd,
                overlay_hwnd,
                *overlay_hidden,
                *is_pip,
                last_telemetry,
                webview,
            );
            return;
        }
        if key_ev.physical_key == KeyCode::Minus || key_ev.physical_key == KeyCode::NumpadSubtract {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            apply_window_resize_preset(
                "step_down",
                main_window,
                main_hwnd,
                overlay_hwnd,
                *overlay_hidden,
                *is_pip,
                last_telemetry,
                webview,
            );
            return;
        }
    }

    // Space press-and-hold (2x/4x speed boost on >=500ms hold; short tap toggles play/pause on release)
    if key_ev.physical_key == KeyCode::Space && !ctrl && !alt && !shift {
        if !key_ev.repeat {
            *native_space_down = true;
            let cur_speed = controller.speed();
            controller
                .controls_mut()
                .on_play_pause_key_down(now, cur_speed);
        }
        return;
    }

    match key_ev.physical_key {
        KeyCode::KeyK if !ctrl && !alt => {
            let _ = controller.toggle_play_pause(now);
            if controller.state() != PlaybackState::Playing {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            }
            push_state(webview, controller, false, false);
        }
        KeyCode::ArrowLeft | KeyCode::KeyJ if !alt => {
            let step = controller.settings().rewind_step_secs as f64;
            let factor = if ctrl {
                2.0
            } else if shift {
                0.2
            } else {
                1.0
            };
            let delta_ms = -(step * factor * 1000.0).round() as i64;
            if let Ok((_, cumulative)) = controller.seek_relative_ms(delta_ms, now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format_seek_osd(cumulative));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::ArrowRight | KeyCode::KeyL if !alt => {
            let step = controller.settings().forward_step_secs as f64;
            let factor = if ctrl {
                2.0
            } else if shift {
                0.2
            } else {
                1.0
            };
            let delta_ms = (step * factor * 1000.0).round() as i64;
            if let Ok((_, cumulative)) = controller.seek_relative_ms(delta_ms, now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format_seek_osd(cumulative));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::BracketRight if !ctrl && !alt => {
            if let Ok(Some((_, title))) = controller.next_chapter(now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, title);
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::PageDown if ctrl && !alt => {
            if let Ok(Some((_, title))) = controller.next_chapter(now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, title);
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::BracketLeft if !ctrl && !alt => {
            if let Ok(Some((_, title))) = controller.previous_chapter(now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, title);
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::PageUp if ctrl && !alt => {
            if let Ok(Some((_, title))) = controller.previous_chapter(now) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, title);
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::KeyN if shift && !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            let _ = controller.next_track(now);
            push_state(webview, controller, true, false);
        }
        KeyCode::KeyP if shift && !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            let _ = controller.previous_track(now);
            push_state(webview, controller, true, false);
        }
        KeyCode::KeyC if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            match controller.cycle_subtitle_track(!shift) {
                Ok(Some(Some(label))) => {
                    send_osd(webview, format!("Subtitles: {label}"));
                    push_state(webview, controller, false, false);
                }
                Ok(Some(None)) => {
                    send_osd(webview, "Subtitles off");
                    push_state(webview, controller, false, false);
                }
                Ok(None) => send_osd(webview, "No subtitle tracks"),
                Err(_) => {}
            }
        }
        KeyCode::KeyA if !ctrl && !alt => {
            if let Ok(Some(label)) = controller.cycle_audio_track(!shift) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format!("Audio: {label}"));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::ArrowUp | KeyCode::Equal | KeyCode::NumpadAdd if !ctrl && !alt => {
            if let Ok(v) = controller.adjust_volume(5) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format!("Volume {v}%"));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::ArrowDown | KeyCode::Minus | KeyCode::NumpadSubtract if !ctrl && !alt => {
            if let Ok(v) = controller.adjust_volume(-5) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format!("Volume {v}%"));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::KeyM if !ctrl && !alt => {
            if let Ok(muted) = controller.toggle_mute() {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, if muted { "Muted" } else { "Unmuted" });
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::KeyF | KeyCode::F11 if !ctrl && !alt => {
            let fs = main_window.fullscreen().is_none();
            if fs && *is_pip {
                *is_pip = false;
                main_window.set_always_on_top(false);
            }
            main_window.set_fullscreen(fs.then_some(Fullscreen::Borderless(None)));
            if !*overlay_hidden {
                sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
            }
            send_to_ui(
                webview,
                &RustToUi::WindowState {
                    fullscreen: fs,
                    pip: *is_pip,
                },
            );
        }
        KeyCode::KeyP if !ctrl && !alt && !shift => {
            if main_window.fullscreen().is_some() {
                main_window.set_fullscreen(None);
            }
            *is_pip = !*is_pip;
            main_window.set_always_on_top(*is_pip);
            if *is_pip {
                let sf = main_window.scale_factor();
                let cur = main_window.inner_size().to_logical::<f64>(sf);
                *pre_pip_size = Some(cur);
                main_window.set_inner_size(LogicalSize::new(500.0, 290.0));
            } else if let Some(prev) = pre_pip_size.take() {
                main_window.set_inner_size(prev);
            }
            if !*overlay_hidden {
                sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
            }
            send_to_ui(
                webview,
                &RustToUi::WindowState {
                    fullscreen: false,
                    pip: *is_pip,
                },
            );
        }
        KeyCode::KeyQ if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            send_to_ui(
                webview,
                &RustToUi::OpenModal {
                    modal: "queue_toggle".to_owned(),
                },
            );
        }
        KeyCode::KeyI if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            send_to_ui(
                webview,
                &RustToUi::OpenModal {
                    modal: "info".to_owned(),
                },
            );
        }
        KeyCode::KeyS if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            take_screenshot_and_notify(controller, data_dir, webview);
        }
        KeyCode::KeyB if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            send_to_ui(
                webview,
                &RustToUi::OpenModal {
                    modal: "home".to_owned(),
                },
            );
        }
        KeyCode::Period if shift && !ctrl && !alt => {
            if let Ok(rate) = controller.step_speed(0.25) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format!("Speed {rate}×"));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::Comma if shift && !ctrl && !alt => {
            if let Ok(rate) = controller.step_speed(-0.25) {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, format!("Speed {rate}×"));
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::Period
            if !shift && !ctrl && !alt && controller.state() == PlaybackState::Paused =>
        {
            if controller.frame_step(true, now).is_ok() {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, "Frame +1");
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::Comma
            if !shift && !ctrl && !alt && controller.state() == PlaybackState::Paused =>
        {
            if controller.frame_step(false, now).is_ok() {
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                send_osd(webview, "Frame -1");
                push_state(webview, controller, false, false);
            }
        }
        KeyCode::Home if !ctrl && !alt => {
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            let _ = controller.seek_absolute_ms_at(0, now);
            push_state(webview, controller, false, false);
        }
        KeyCode::End if !ctrl && !alt => {
            let dur = controller.duration_ms();
            wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
            let _ = controller.seek_absolute_ms_at(dur, now);
            push_state(webview, controller, false, false);
        }
        code if !ctrl && !alt && !shift => {
            let digit = match code {
                KeyCode::Digit0 => Some(0u64),
                KeyCode::Digit1 => Some(1),
                KeyCode::Digit2 => Some(2),
                KeyCode::Digit3 => Some(3),
                KeyCode::Digit4 => Some(4),
                KeyCode::Digit5 => Some(5),
                KeyCode::Digit6 => Some(6),
                KeyCode::Digit7 => Some(7),
                KeyCode::Digit8 => Some(8),
                KeyCode::Digit9 => Some(9),
                _ => None,
            };
            let dur = controller.duration_ms();
            if let Some(d) = digit
                && dur > 0
            {
                let pct = d * 10;
                let target = ((dur as i128 * pct as i128) / 100) as i64;
                wake_overlay(overlay_hidden, pending_overlay_hide_at_ms, controller);
                let _ = controller.seek_absolute_ms_at(target, now);
                send_osd(webview, format!("{pct}%"));
                push_state(webview, controller, false, false);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_dropped_paths<F1>(
    paths: &[PathBuf],
    controller: &mut PlayerController<MpvEngine>,
    webview: &WebView,
    view_mode_player: &mut bool,
    home_data_dirty: &mut bool,
    overlay_hidden: &mut bool,
    main_hwnd: isize,
    overlay_hwnd: isize,
    now_ms: u64,
    push_state: &F1,
) where
    F1: Fn(&WebView, &mut PlayerController<MpvEngine>, bool, bool),
{
    let mut subtitle_paths = Vec::new();
    let mut media_locations = Vec::new();
    let mut folder_origin: Option<QueueOrigin> = None;
    let mut single_file_path: Option<&Path> = None;

    for path in paths {
        if path.is_file() {
            let is_sub = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_supported_subtitle);
            if is_sub {
                subtitle_paths.push(path.as_path());
            } else if media_kind_for_path(path) != MediaKind::Unknown {
                if media_locations.is_empty() && paths.len() == 1 {
                    single_file_path = Some(path.as_path());
                }
                media_locations.push(path.to_string_lossy().into_owned());
            }
        } else if path.is_dir() {
            let cancel = AtomicBool::new(false);
            let found = scan_folders(std::slice::from_ref(path), None, 3, &cancel);
            if !found.is_empty() {
                if folder_origin.is_none() && paths.len() == 1 {
                    let title = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "Folder".to_owned());
                    folder_origin = Some(QueueOrigin::media_collection(
                        &title,
                        Some(&path.to_string_lossy()),
                    ));
                }
                media_locations.extend(found.into_iter().map(|r| r.path));
            }
        }
    }

    if media_locations.is_empty() {
        if !subtitle_paths.is_empty() && controller.state() != PlaybackState::Idle {
            for sub in subtitle_paths {
                let _ = controller.add_external_subtitle(sub);
            }
            push_state(webview, controller, false, false);
        }
        return;
    }

    let opened = if single_file_path.is_some() && media_locations.len() == 1 {
        open_user_locations(controller, media_locations, 0, None, now_ms).is_ok()
    } else {
        controller
            .open_locations(media_locations, 0, folder_origin, now_ms)
            .is_ok()
    };

    if opened {
        for sub in subtitle_paths {
            let _ = controller.add_external_subtitle(sub);
        }
        *view_mode_player = true;
        *home_data_dirty = true;
        if *overlay_hidden {
            *overlay_hidden = false;
            sync_overlay_to_client_with_visibility(main_hwnd, overlay_hwnd, true);
        }
        push_state(webview, controller, true, true);
    }
}

#[cfg(test)]
mod security_and_ui_guards {
    use super::*;

    #[test]
    fn frontend_assets_contain_zero_xss_sinks_or_network_telemetry_calls() {
        for script in [COMPONENTS_JS, APP_JS] {
            for forbidden in [
                "innerHTML",
                "outerHTML",
                "insertAdjacentHTML",
                "document.write",
                "eval(",
                "new Function",
                "fetch(",
                "XMLHttpRequest",
                "WebSocket",
                "navigator.sendBeacon",
            ] {
                assert!(
                    !script.contains(forbidden),
                    "forbidden sink or network call `{forbidden}` found in embedded JS"
                );
            }
        }
        for asset in [INDEX_HTML, TOKENS_CSS, STYLES_CSS] {
            for forbidden in [
                "src=\"http",
                "href=\"http",
                "url(http",
                "url(\"http",
                "url('http",
            ] {
                assert!(
                    !asset.contains(forbidden),
                    "external network asset `{forbidden}` forbidden in offline UI"
                );
            }
        }
    }

    #[test]
    fn frontend_contains_zero_generic_html_form_controls() {
        for forbidden in ["<select", "type=\"range\"", "type=\"search\""] {
            assert!(
                !INDEX_HTML.contains(forbidden),
                "generic browser form control `{forbidden}` forbidden in index.html"
            );
        }
        for script in [COMPONENTS_JS, APP_JS] {
            for forbidden in [
                "createElement(\"select\")",
                "createElement('select')",
                "type = \"range\"",
                "type = \"search\"",
            ] {
                assert!(
                    !script.contains(forbidden),
                    "generic browser form control `{forbidden}` forbidden in embedded JS"
                );
            }
        }
    }

    #[test]
    fn programmatic_cineveil_window_icon_builds_cleanly() {
        assert!(create_cineveil_window_icon().is_some());
    }

    #[test]
    fn seek_osd_formatter_formats_seconds_and_minutes() {
        assert_eq!(format_seek_osd(10_000), "+10s");
        assert_eq!(format_seek_osd(-20_000), "-20s");
        assert_eq!(format_seek_osd(60_000), "+1m");
        assert_eq!(format_seek_osd(-95_000), "-1m 35s");
    }
}
