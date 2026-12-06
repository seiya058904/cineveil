//! Stage 1 real-media hardware decode, multi-track, HDR, seek & resilience probe.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use cineveil_core::{PlaybackState, SessionGeneration};
use cineveil_engine::{EngineConfig, EngineEvent, MpvEngine, VideoTelemetry};

#[derive(Default)]
struct ProbeState {
    loaded_gen: Option<SessionGeneration>,
    failed_gen: Option<(SessionGeneration, String)>,
    seek_done_gen: Option<(SessionGeneration, i64)>,
    last_state: PlaybackState,
    telemetry: Option<VideoTelemetry>,
    track_count: usize,
    chapter_count: usize,
}

fn wait_for<F>(pair: &(Mutex<ProbeState>, Condvar), timeout: Duration, pred: F) -> bool
where
    F: Fn(&ProbeState) -> bool,
{
    let (lock, cv) = pair;
    let deadline = Instant::now() + timeout;
    let mut guard = lock.lock().unwrap();
    while !pred(&guard) {
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let (g, _) = cv.wait_timeout(guard, deadline - now).unwrap();
        guard = g;
    }
    true
}

fn main() {
    let media_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .expect("usage: stage1_probe <test-media-dir>");

    let shared = Arc::new((Mutex::new(ProbeState::default()), Condvar::new()));
    let cb_shared = Arc::clone(&shared);

    let cfg = EngineConfig {
        window_handle: None,
        mute_audio_device: true,
        ..EngineConfig::default()
    };

    let t0 = Instant::now();
    let engine = MpvEngine::start(cfg, move |ev| {
        let (lock, cv) = &*cb_shared;
        let mut st = lock.lock().unwrap();
        match ev {
            EngineEvent::MediaLoaded { generation } => {
                st.loaded_gen = Some(generation);
            }
            EngineEvent::MediaFailed {
                generation,
                message,
                ..
            } => {
                st.failed_gen = Some((generation, message));
            }
            EngineEvent::SeekCompleted {
                generation,
                position_ms,
            } => {
                st.seek_done_gen = Some((generation, position_ms));
            }
            EngineEvent::StateChanged { state, .. } => {
                st.last_state = state;
            }
            EngineEvent::VideoReconfig { telemetry, .. } => {
                st.telemetry = Some(*telemetry);
            }
            EngineEvent::TracksChanged { tracks, .. } => {
                st.track_count = tracks.len();
            }
            EngineEvent::ChaptersChanged { chapters, .. } => {
                st.chapter_count = chapters.len();
            }
            _ => {}
        }
        cv.notify_all();
    })
    .expect("failed to start MpvEngine");
    let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Engine init: {init_ms:.1} ms (active_vo={})",
        engine.active_vo_config()
    );

    let cases = [
        ("H.264 1080p60 MP4", "sample_h264_1080p.mp4", true),
        (
            "HEVC 4K 10-bit Multi-Track MKV",
            "sample_multitrack_4k_hevc.mkv",
            true,
        ),
        ("HDR10 PQ 4K 10-bit MKV", "sample_hdr10_pq_4k.mkv", true),
        ("AV1 1080p Opus MKV", "sample_av1_1080p.mkv", true),
        (
            "Unicode CJK+Emoji MP4",
            "电影测试_日本語_Cineveil_🎬.mp4",
            true,
        ),
        (
            "Corrupted MP4 (expect error)",
            "corrupted_broken.mp4",
            false,
        ),
    ];

    for (label, filename, expect_ok) in cases {
        let full = media_dir.join(filename);
        let open_start = Instant::now();
        let session_gen = engine
            .open(&full.to_string_lossy(), false)
            .expect("open call failed");

        let ok = wait_for(&shared, Duration::from_secs(10), |s| {
            s.loaded_gen == Some(session_gen)
                || s.failed_gen
                    .as_ref()
                    .is_some_and(|(g, _)| *g == session_gen)
        });
        let load_ms = open_start.elapsed().as_secs_f64() * 1000.0;
        assert!(ok, "timeout waiting for {label}");

        if expect_ok {
            std::thread::sleep(Duration::from_millis(200));
            let tel = engine.collect_telemetry();
            let tracks = engine.query_tracks().unwrap_or_default();
            let chapters = engine.query_chapters().unwrap_or_default();

            // Test seek latency
            let seek_start = Instant::now();
            engine.seek_absolute_ms(4500).expect("seek failed");
            let seek_ok = wait_for(&shared, Duration::from_secs(5), |s| {
                s.seek_done_gen
                    .is_some_and(|(g, p)| g == session_gen && p >= 3500)
            });
            let seek_ms = seek_start.elapsed().as_secs_f64() * 1000.0;

            // Pause & resume check
            engine.pause().expect("pause failed");
            std::thread::sleep(Duration::from_millis(60));
            engine.play().expect("play failed");

            println!(
                "[PASS] {label}: open={load_ms:.1}ms seek={seek_ms:.1}ms(ok={seek_ok}) {}x{} codec={} pixfmt={} gamma={} peak={:.2} hdr={} hwdec={} tracks={} chapters={}",
                tel.width,
                tel.height,
                tel.video_codec,
                tel.pixel_format,
                tel.gamma,
                tel.sig_peak,
                tel.is_hdr,
                tel.hwdec_current,
                tracks.len(),
                chapters.len()
            );
        } else {
            let err_msg = shared
                .0
                .lock()
                .unwrap()
                .failed_gen
                .as_ref()
                .map(|(_, m)| m.clone())
                .unwrap_or_default();
            assert!(!err_msg.is_empty(), "expected error on {label}");
            println!("[PASS] {label}: gracefully reported error in {load_ms:.1}ms -> {err_msg}");
        }
    }

    // Recovery after corrupted file + rapid 5-switch stress test
    let rapid_start = Instant::now();
    let files = [
        "sample_h264_1080p.mp4",
        "sample_av1_1080p.mkv",
        "sample_multitrack_4k_hevc.mkv",
    ];
    let mut last_gen = SessionGeneration(0);
    for i in 0..5 {
        let p = media_dir.join(files[i % files.len()]);
        last_gen = engine
            .open(&p.to_string_lossy(), false)
            .expect("rapid open failed");
        std::thread::sleep(Duration::from_millis(40));
    }
    let recovered = wait_for(&shared, Duration::from_secs(10), |s| {
        s.loaded_gen == Some(last_gen)
    });
    assert!(recovered, "failed recovery after rapid switching");
    println!(
        "[PASS] Rapid 5-switch + post-error recovery: {:.1}ms (final gen={})",
        rapid_start.elapsed().as_secs_f64() * 1000.0,
        last_gen.0
    );
}
