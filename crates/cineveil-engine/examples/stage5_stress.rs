//! Stage 5 live adversarial stress & seek-latency benchmark harness.
//!
//! Exercises live `libmpv-2.dll` (`vo=null` headless decode + real codecs) under:
//! 1. 50x rapid seek storm (measuring median & p95 seek command latency + recovery)
//! 2. 20x repeated open/close cycle across H.264, 4K HEVC 10-bit, AV1, HDR10 PQ,
//!    CJK+Emoji Unicode path, Windows >260-char `\\?\` extended long path, and
//!    corrupt media + corrupt `.srt`/`.ass` subtitle injection.
//! 3. Clean teardown without hangs or crashes.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cineveil_core::PlaybackState;
use cineveil_core::controller::PlayerController;
use cineveil_core::settings::AppSettings;
use cineveil_engine::{EngineConfig, EngineEvent, MpvEngine};

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let clamped = idx.saturating_sub(1).min(sorted.len() - 1);
    sorted[clamped]
}

fn wait_until<F>(
    events: &Arc<Mutex<Vec<EngineEvent>>>,
    ctrl: &mut PlayerController<MpvEngine>,
    timeout: Duration,
    mut pred: F,
) -> bool
where
    F: FnMut(&PlayerController<MpvEngine>) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        let batch: Vec<EngineEvent> = {
            let mut guard = events.lock().expect("lock");
            std::mem::take(&mut *guard)
        };
        for ev in batch {
            if let Some(be) = ev.into_backend_event() {
                ctrl.on_backend_event(be, start.elapsed().as_millis() as u64);
            }
        }
        if pred(ctrl) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn main() {
    let media_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .expect("usage: stage5_stress <test-media-dir>");

    let events: Arc<Mutex<Vec<EngineEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let ev_sink = Arc::clone(&events);

    let engine = MpvEngine::start(
        EngineConfig {
            window_handle: None,
            mute_audio_device: true,
            ..EngineConfig::default()
        },
        move |ev| {
            if let Ok(mut g) = ev_sink.lock() {
                g.push(ev);
            }
        },
    )
    .expect("MpvEngine::start");

    let mut ctrl = PlayerController::new(engine, None, AppSettings::default());

    let h264 = media_dir.join("sample_h264_1080p.mp4");
    let hevc4k = media_dir.join("sample_multitrack_4k_hevc.mkv");
    let hdr10 = media_dir.join("sample_hdr10_pq_4k.mkv");
    let av1 = media_dir.join("sample_av1_1080p.mkv");
    let unicode = media_dir.join("电影测试_日本語_Cineveil_🎬.mp4");
    let corrupt = media_dir.join("corrupted_broken.mp4");

    // Prepare a real Windows >260-char extended path test copy & corrupt subtitle files inside temp dir.
    let tmp_root = std::env::temp_dir().join(format!("cineveil-s5-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_root).expect("create temp root");
    let mut deep = tmp_root.clone();
    for i in 0..8 {
        deep.push(format!(
            "cineveil_long_path_segment_{i:02}_0123456789abcdef"
        ));
    }
    let long_dir_str = format!(r"\\?\{}", deep.display());
    std::fs::create_dir_all(&long_dir_str).expect("create >260-char nested directory");
    let long_video =
        PathBuf::from(&long_dir_str).join("long_path_verified_media_clip_cineveil.mp4");
    assert!(
        long_video.to_string_lossy().len() > 265,
        "expected >260 char path, got {}",
        long_video.to_string_lossy().len()
    );
    std::fs::copy(&h264, &long_video).expect("copy into >260-char path");

    let corrupt_srt = tmp_root.join("garbage_corrupt.srt");
    std::fs::write(
        &corrupt_srt,
        [0xFF, 0xFE, 0x00, 0x80, 0xC3, 0x28, b'X', b'\n'],
    )
    .expect("write corrupt srt");
    let corrupt_ass = tmp_root.join("garbage_corrupt.ass");
    std::fs::write(&corrupt_ass, "[Script Info]\nDialogue: broken\0\0\0\x7f")
        .expect("write corrupt ass");

    // 1. 50x rapid seek storm on 4K HEVC 10-bit
    println!("=== 1. 50x Rapid Seek Storm (4K HEVC 10-bit) ===");
    ctrl.open_locations(vec![hevc4k.to_string_lossy().into_owned()], 0, None, 0)
        .expect("open 4K HEVC");
    assert!(
        wait_until(&events, &mut ctrl, Duration::from_secs(5), |c| {
            c.snapshot().duration_ms > 0 && c.snapshot().state == PlaybackState::Playing
        }),
        "4K HEVC failed to reach Playing"
    );

    let mut seek_latencies_ms = Vec::with_capacity(50);
    for i in 0..50u64 {
        let target_ms = ((i * 237) % 11_000) as i64;
        let t0 = Instant::now();
        ctrl.seek_absolute_ms(target_ms).expect("seek command");
        seek_latencies_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        if i % 10 == 9 {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    assert!(
        wait_until(&events, &mut ctrl, Duration::from_secs(3), |c| {
            matches!(
                c.snapshot().state,
                PlaybackState::Playing | PlaybackState::Paused
            )
        }),
        "engine wedged after 50x rapid seek storm"
    );
    seek_latencies_ms.sort_by(|a, b| a.total_cmp(b));
    println!(
        "SEEK_STORM_DISPATCH count=50 median_ms={:.3} p95_ms={:.3} max_ms={:.3} state={:?}",
        percentile(&seek_latencies_ms, 50.0),
        percentile(&seek_latencies_ms, 95.0),
        seek_latencies_ms.last().copied().unwrap_or(0.0),
        ctrl.snapshot().state
    );

    // 1b. Honest end-to-end SeekCompleted latency (waiting for actual libmpv SeekCompleted!)
    println!("=== 1b. Real End-to-End 4K SeekCompleted Latency (20 seeks) ===");
    let mut seek_done_ms = Vec::with_capacity(20);
    for i in 0..20u64 {
        let target_ms = (((i + 1) * 530) % 10_500) as i64;
        let t0 = Instant::now();
        ctrl.seek_absolute_ms_at(target_ms, 10_000 + i * 200)
            .expect("seek_absolute_ms_at");
        let completed = wait_until(&events, &mut ctrl, Duration::from_secs(3), |c| {
            !c.snapshot().seeking
        });
        assert!(
            completed,
            "SeekCompleted timed out on seek #{i} -> {target_ms}ms"
        );
        seek_done_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    seek_done_ms.sort_by(|a, b| a.total_cmp(b));
    println!(
        "SEEK_COMPLETED_4K count=20 min_ms={:.2} median_ms={:.2} p95_ms={:.2} max_ms={:.2}",
        seek_done_ms.first().copied().unwrap_or(0.0),
        percentile(&seek_done_ms, 50.0),
        percentile(&seek_done_ms, 95.0),
        seek_done_ms.last().copied().unwrap_or(0.0),
    );

    // 2. Corrupt subtitle injection resilience
    println!("=== 2. Corrupt Subtitle Injection Resilience ===");
    let _ = ctrl.add_external_subtitle(&corrupt_srt);
    let _ = ctrl.add_external_subtitle(&corrupt_ass);
    std::thread::sleep(Duration::from_millis(120));
    assert!(
        ctrl.seek_absolute_ms(2000).is_ok(),
        "engine became unresponsive after corrupt subtitle injection"
    );
    println!("CORRUPT_SUBS status=PASS engine_alive=true");

    // 3. Windows >260-char Extended Path Playback Verification
    println!("=== 3. Windows >260-char Extended Long Path ===");
    ctrl.open_locations(
        vec![long_video.to_string_lossy().into_owned()],
        0,
        None,
        100,
    )
    .expect("open long path");
    let long_ok = wait_until(&events, &mut ctrl, Duration::from_secs(5), |c| {
        c.snapshot().duration_ms > 0 && c.snapshot().state == PlaybackState::Playing
    });
    assert!(long_ok, "failed to play Windows >260-char extended path");
    println!(
        "LONG_PATH len={} dur_ms={} status=PASS",
        long_video.to_string_lossy().len(),
        ctrl.snapshot().duration_ms
    );

    // 4. 20x Repeated Open/Close Stress Cycle across all codecs, Unicode, HDR10, and Corrupt files
    println!("=== 4. 20x Multi-Codec + Corrupt + Unicode Open/Close Cycle ===");
    let playlist: [&Path; 6] = [&h264, &hevc4k, &hdr10, &av1, &unicode, &corrupt];
    let mut open_latencies_ms = Vec::new();
    let mut corrupt_errors_seen = 0usize;
    let cycle_start = Instant::now();

    for round in 0..20usize {
        let target = playlist[round % playlist.len()];
        let is_corrupt = target == corrupt.as_path();
        let t0 = Instant::now();
        ctrl.open_locations(
            vec![target.to_string_lossy().into_owned()],
            0,
            None,
            (round as u64) * 500,
        )
        .expect("open_locations");
        let reached = wait_until(&events, &mut ctrl, Duration::from_secs(5), |c| {
            let s = c.snapshot();
            if is_corrupt {
                s.state == PlaybackState::Error && s.last_error.is_some()
            } else {
                s.state == PlaybackState::Playing && s.duration_ms > 0
            }
        });
        assert!(reached, "cycle {round} failed on {}", target.display());
        if is_corrupt {
            corrupt_errors_seen += 1;
        } else {
            open_latencies_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
    open_latencies_ms.sort_by(|a, b| a.total_cmp(b));
    let total_cycle_ms = cycle_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "CYCLE_STRESS rounds=20 valid_median_open_ms={:.1} valid_p95_open_ms={:.1} corrupt_recovered={} total_wall_ms={:.1}",
        percentile(&open_latencies_ms, 50.0),
        percentile(&open_latencies_ms, 95.0),
        corrupt_errors_seen,
        total_cycle_ms
    );

    // 5. Clean shutdown & teardown verification
    let t_stop = Instant::now();
    drop(ctrl);
    println!(
        "SHUTDOWN_CLEAN elapsed_ms={:.2}",
        t_stop.elapsed().as_secs_f64() * 1000.0
    );

    // Clean up our individually created temporary test artifacts.
    let _ = std::fs::remove_file(&long_video);
    let _ = std::fs::remove_file(&corrupt_srt);
    let _ = std::fs::remove_file(&corrupt_ass);
    let mut cur = PathBuf::from(&long_dir_str);
    for _ in 0..=8 {
        let _ = std::fs::remove_dir(&cur);
        if !cur.pop() {
            break;
        }
    }
    let _ = std::fs::remove_dir(&tmp_root);
}
