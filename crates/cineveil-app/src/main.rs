//! Stage 1 live Windows 11 rendering & overlay composition prototype.
//!
//! Compares native `libmpv` (`vo=gpu-next`, `gpu-api=d3d11`) embedded in:
//!   - `--mode child`: single-HWND child stacking (`VideoChildHost` at HWND_BOTTOM + transparent WebView2 child)
//!   - `--mode owned`: synchronized owned overlay (`MainHWND` hosts `libmpv` DXGI swapchain + borderless transparent WebView2 owned window)

use std::path::PathBuf;
use std::time::{Duration, Instant};

use cineveil_engine::{EngineConfig, EngineEvent, MpvEngine};
use cineveil_platform::{
    DisplayKeepAwake, VideoChildHost, attach_owned_overlay, capture_hwnd_bmp,
    set_window_visible_no_activate, style_cinema_window, sync_overlay_to_client,
    window_screen_rect,
};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::{Fullscreen, WindowBuilder};
use tracing_subscriber::EnvFilter;
use wry::WebViewBuilder;
use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompositionMode {
    Child,
    Owned,
}

#[derive(Debug)]
enum UserEvent {
    Engine(EngineEvent),
    Ipc(String),
}

fn raw_hwnd(window: &tao::window::Window) -> isize {
    match window.window_handle().expect("window handle").as_raw() {
        RawWindowHandle::Win32(h) => h.hwnd.get(),
        _ => panic!("expected Win32 HWND"),
    }
}

const PROTO_OVERLAY_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<style>
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: transparent !important;
    font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    color: #e6edf3;
    user-select: none;
  }
  .shell {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    pointer-events: none;
  }
  .topbar {
    height: 36px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: rgba(24, 32, 38, 0.88);
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    pointer-events: auto;
  }
  .brand {
    font-size: 12px;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: rgba(230, 237, 243, 0.78);
    font-weight: 600;
  }
  .badge {
    font-size: 11px;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(245, 200, 66, 0.16);
    color: #f5c842;
    border: 1px solid rgba(245, 200, 66, 0.28);
  }
  .center-stage {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 22px;
    background: transparent;
  }
  .orb {
    pointer-events: auto;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.22);
    background: rgba(18, 25, 31, 0.56);
    color: #ffffff;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.42);
    transition: transform 140ms ease, background 140ms ease;
  }
  .orb:hover {
    background: rgba(26, 36, 44, 0.72);
    transform: scale(1.05);
  }
  .orb-sm { width: 52px; height: 52px; font-size: 13px; font-weight: 600; }
  .orb-lg { width: 76px; height: 76px; font-size: 26px; }
  .bottom-wrap {
    pointer-events: auto;
    background: linear-gradient(180deg, rgba(16, 22, 27, 0) 0%, rgba(16, 22, 27, 0.78) 38%, rgba(24, 32, 38, 0.94) 38%);
    padding: 12px 18px 14px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }
  .scrubber {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 12px;
  }
  .time {
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: rgba(230, 237, 243, 0.85);
    min-width: 48px;
  }
  .track {
    flex: 1;
    height: 4px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.22);
    position: relative;
  }
  .fill {
    width: 34%;
    height: 100%;
    border-radius: 999px;
    background: #ffffff;
    position: relative;
  }
  .fill::after {
    content: "";
    position: absolute;
    right: -6px;
    top: -4px;
    width: 12px;
    height: 12px;
    border-radius: 999px;
    background: #ffffff;
    box-shadow: 0 0 8px rgba(0, 0, 0, 0.45);
  }
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .cluster {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .chip {
    width: 34px;
    height: 34px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: rgba(14, 19, 24, 0.72);
    color: #d6e0e8;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    cursor: pointer;
  }
  .chip.active {
    background: rgba(245, 200, 66, 0.16);
    color: #f5c842;
    border-color: rgba(245, 200, 66, 0.35);
  }
  .title {
    font-size: 14px;
    font-weight: 500;
    color: #e9eff4;
    letter-spacing: 0.01em;
  }
</style>
</head>
<body>
  <div class="shell">
    <div class="topbar">
      <span class="brand">CINEVEIL · STAGE 1 PROTOTYPE</span>
      <span class="badge" id="status">INITIALIZING</span>
    </div>
    <div class="center-stage">
      <button class="orb orb-sm" onclick="window.ipc.postMessage('seek:-10')">-10</button>
      <button class="orb orb-lg" id="playBtn" onclick="window.ipc.postMessage('toggle_pause')">&#9654;</button>
      <button class="orb orb-sm" onclick="window.ipc.postMessage('seek:+10')">+10</button>
    </div>
    <div class="bottom-wrap">
      <div class="scrubber">
        <span class="time" id="pos">00:00</span>
        <div class="track"><div class="fill" id="fill"></div></div>
        <span class="time" id="dur" style="text-align:right">-00:00</span>
      </div>
      <div class="toolbar">
        <div class="cluster">
          <button class="chip" onclick="window.ipc.postMessage('mute')" title="Mute">&#128266;</button>
          <button class="chip" onclick="window.ipc.postMessage('fullscreen')" title="Fullscreen">&#x26F6;</button>
        </div>
        <div class="title" id="title">Cineveil Prototype</div>
        <div class="cluster">
          <button class="chip active" title="Subtitles">CC</button>
          <button class="chip" onclick="window.ipc.postMessage('close')" title="Close">&#10005;</button>
        </div>
      </div>
    </div>
  </div>
  <script>
    window.__cineveilUpdate = function(posMs, durMs, vo, hwdec, title) {
      const fmt = (ms) => {
        const s = Math.max(0, Math.floor(ms / 1000));
        const m = Math.floor(s / 60);
        const r = s % 60;
        return String(m).padStart(2, '0') + ':' + String(r).padStart(2, '0');
      };
      document.getElementById('pos').textContent = fmt(posMs);
      document.getElementById('dur').textContent = '-' + fmt(Math.max(0, durMs - posMs));
      const pct = durMs > 0 ? Math.min(100, Math.max(0, (posMs / durMs) * 100)) : 0;
      document.getElementById('fill').style.width = pct.toFixed(2) + '%';
      if (vo) document.getElementById('status').textContent = vo + ' · ' + hwdec;
      if (title) document.getElementById('title').textContent = title;
    };
  </script>
</body>
</html>
"#;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .init();

    let mut args = std::env::args().skip(1);
    let mut mode = CompositionMode::Owned;
    let mut media_path: Option<PathBuf> = None;
    let mut capture_dir: Option<PathBuf> = None;
    let mut auto_exit_secs: Option<u64> = None;
    let mut test_transitions = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                if let Some(m) = args.next() {
                    mode = match m.as_str() {
                        "child" => CompositionMode::Child,
                        "owned" => CompositionMode::Owned,
                        other => panic!("unknown --mode {other}"),
                    };
                }
            }
            "--file" => {
                media_path = args.next().map(PathBuf::from);
            }
            "--capture-dir" => {
                capture_dir = args.next().map(PathBuf::from);
            }
            "--auto-exit" => {
                auto_exit_secs = args.next().and_then(|s| s.parse().ok());
            }
            "--test-transitions" => {
                test_transitions = true;
            }
            _ => {}
        }
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let main_window = WindowBuilder::new()
        .with_title("Cineveil — Stage 1 Prototype")
        .with_inner_size(LogicalSize::new(1120.0, 650.0))
        .with_decorations(true)
        .with_transparent(false)
        .build(&event_loop)
        .expect("failed to create main window");

    let main_hwnd = raw_hwnd(&main_window);
    style_cinema_window(main_hwnd);
    let init_size = main_window.inner_size();

    let mut video_child: Option<VideoChildHost> = None;
    let mut overlay_window: Option<tao::window::Window> = None;

    let (mpv_wid, webview) = match mode {
        CompositionMode::Child => {
            let child =
                VideoChildHost::create(main_hwnd, init_size.width as i32, init_size.height as i32)
                    .expect("create VideoChildHost");
            let wid = child.hwnd();
            let ipc_proxy = proxy.clone();
            let wv = WebViewBuilder::new()
                .with_transparent(true)
                .with_html(PROTO_OVERLAY_HTML)
                .with_ipc_handler(move |req| {
                    let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().to_owned()));
                })
                .build_as_child(&main_window)
                .expect("build child webview");
            video_child = Some(child);
            (wid, wv)
        }
        CompositionMode::Owned => {
            let ov = WindowBuilder::new()
                .with_title("Cineveil Overlay")
                .with_decorations(false)
                .with_undecorated_shadow(false)
                .with_transparent(true)
                .with_no_redirection_bitmap(true)
                .with_skip_taskbar(true)
                .with_owner_window(main_hwnd)
                .with_inner_size(LogicalSize::new(1120.0, 650.0))
                .build(&event_loop)
                .expect("failed to create owned overlay window");
            let ov_hwnd = raw_hwnd(&ov);
            attach_owned_overlay(main_hwnd, ov_hwnd);
            sync_overlay_to_client(main_hwnd, ov_hwnd);

            let ipc_proxy = proxy.clone();
            let wv = WebViewBuilder::new()
                .with_transparent(true)
                .with_html(PROTO_OVERLAY_HTML)
                .with_ipc_handler(move |req| {
                    let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().to_owned()));
                })
                .build(&ov)
                .expect("build owned webview");
            overlay_window = Some(ov);
            (main_hwnd, wv)
        }
    };

    let eng_proxy = proxy.clone();
    let engine = MpvEngine::start(
        EngineConfig {
            window_handle: Some(mpv_wid),
            mute_audio_device: auto_exit_secs.is_some(),
            ..EngineConfig::default()
        },
        move |ev| {
            let _ = eng_proxy.send_event(UserEvent::Engine(ev));
        },
    )
    .expect("start MpvEngine");

    let keep_awake = DisplayKeepAwake::new();
    keep_awake.acquire();

    let title_str = media_path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Cineveil Prototype".to_owned());

    if let Some(ref file) = media_path {
        engine
            .open(&file.to_string_lossy(), false)
            .expect("open media");
    }

    if let Some((x, y, w, h)) = window_screen_rect(main_hwnd) {
        println!("WINDOW_RECT {x} {y} {w} {h}");
    }
    println!(
        "PROTO_READY mode={:?} vo={} dpi_scale={:.2}",
        mode,
        engine.active_vo_config(),
        main_window.scale_factor()
    );

    let start_time = Instant::now();
    let mut dur_ms: i64 = 0;
    let mut pos_ms: i64 = 0;
    let mut vo_label = engine.active_vo_config().to_owned();
    let mut hwdec_label = String::from("auto-safe");
    let mut did_resize = false;
    let mut did_fullscreen = false;
    let mut did_restore = false;
    let mut did_capture = false;
    let mut did_ipc_click = false;
    let mode_tag = match mode {
        CompositionMode::Child => "child",
        CompositionMode::Owned => "owned",
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50));

        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let elapsed = start_time.elapsed();
                if !did_capture && elapsed >= Duration::from_millis(1900) {
                    did_capture = true;
                    if let Some(ref dir) = capture_dir {
                        let _ = std::fs::create_dir_all(dir);
                        let main_bmp = dir.join(format!("main_{mode_tag}.bmp"));
                        match capture_hwnd_bmp(main_hwnd, &main_bmp) {
                            Ok((w, h, nb)) => println!("CAPTURE main_{mode_tag}: {w}x{h} non_black={nb}"),
                            Err(e) => println!("CAPTURE_ERR main_{mode_tag}: {e}"),
                        }
                        if let Some(ref ov) = overlay_window {
                            let ov_bmp = dir.join(format!("overlay_{mode_tag}.bmp"));
                            match capture_hwnd_bmp(raw_hwnd(ov), &ov_bmp) {
                                Ok((w, h, nb)) => println!("CAPTURE overlay_{mode_tag}: {w}x{h} non_black={nb}"),
                                Err(e) => println!("CAPTURE_ERR overlay_{mode_tag}: {e}"),
                            }
                        }
                        let mpv_png = dir.join(format!("mpv_frame_{mode_tag}.png"));
                        match engine.screenshot_to_file(&mpv_png, true) {
                            Ok(()) => println!("CAPTURE mpv_frame_{mode_tag}: ok"),
                            Err(e) => println!("CAPTURE_ERR mpv_frame_{mode_tag}: {e}"),
                        }
                    }
                }
                if !did_ipc_click && elapsed >= Duration::from_millis(2400) {
                    did_ipc_click = true;
                    let _ = webview.evaluate_script("document.getElementById('playBtn')?.click();");
                }
                if test_transitions {
                    if !did_resize && elapsed >= Duration::from_millis(1200) {
                        did_resize = true;
                        main_window.set_inner_size(LogicalSize::new(1280.0, 740.0));
                        println!("TRANSITION resize -> 1280x740 logical");
                    }
                    if !did_fullscreen && elapsed >= Duration::from_millis(2200) {
                        did_fullscreen = true;
                        main_window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                        println!("TRANSITION fullscreen -> borderless");
                    }
                    if !did_restore && elapsed >= Duration::from_millis(3200) {
                        did_restore = true;
                        main_window.set_fullscreen(None);
                        println!("TRANSITION fullscreen -> restored");
                    }
                }
                if let Some(ref ov) = overlay_window {
                    sync_overlay_to_client(main_hwnd, raw_hwnd(ov));
                }
                if let Some(secs) = auto_exit_secs
                    && elapsed >= Duration::from_secs(secs)
                {
                    let tel = engine.collect_telemetry();
                    println!(
                        "PROTO_SUMMARY vo={} hwdec={} {}x{} fps={:.1} dropped={} pos_ms={} dur_ms={}",
                        tel.current_vo,
                        tel.hwdec_current,
                        tel.width,
                        tel.height,
                        tel.fps,
                        tel.dropped_frames,
                        pos_ms,
                        dur_ms
                    );
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent { window_id, event, .. } if window_id == main_window.id() => match event {
                WindowEvent::CloseRequested => *control_flow = ControlFlow::Exit,
                WindowEvent::Resized(new_size) => {
                    if let Some(ref vc) = video_child {
                        vc.set_bounds(0, 0, new_size.width as i32, new_size.height as i32);
                    }
                    if let Some(ref ov) = overlay_window {
                        sync_overlay_to_client(main_hwnd, raw_hwnd(ov));
                    }
                }
                WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if let Some(ref ov) = overlay_window {
                        sync_overlay_to_client(main_hwnd, raw_hwnd(ov));
                    }
                }
                WindowEvent::Focused(focused) => {
                    if let Some(ref ov) = overlay_window
                        && focused
                    {
                        sync_overlay_to_client(main_hwnd, raw_hwnd(ov));
                        set_window_visible_no_activate(raw_hwnd(ov), true);
                    }
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Engine(ev)) => match ev {
                EngineEvent::PositionChanged { position_ms, .. } => {
                    pos_ms = position_ms;
                    let js = format!(
                        "window.__cineveilUpdate({pos_ms}, {dur_ms}, {:?}, {:?}, {:?});",
                        vo_label, hwdec_label, title_str
                    );
                    let _ = webview.evaluate_script(&js);
                }
                EngineEvent::DurationChanged { duration_ms, .. } => {
                    dur_ms = duration_ms;
                }
                EngineEvent::VideoReconfig { telemetry, .. } => {
                    vo_label = telemetry.current_vo;
                    hwdec_label = telemetry.hwdec_current;
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                println!("IPC_RECEIVED {msg}");
                match msg.as_str() {
                    "toggle_pause" => {
                        let _ = engine.toggle_pause();
                    }
                    "seek:-10" => {
                        let _ = engine.seek_relative_secs(-10.0);
                    }
                    "seek:+10" => {
                        let _ = engine.seek_relative_secs(10.0);
                    }
                    "fullscreen" => {
                        let is_fs = main_window.fullscreen().is_some();
                        main_window.set_fullscreen(if is_fs { None } else { Some(Fullscreen::Borderless(None)) });
                    }
                    "close" => *control_flow = ControlFlow::Exit,
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
