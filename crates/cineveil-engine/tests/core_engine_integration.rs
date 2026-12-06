//! Real integration test combining `PlayerController`, SQLite `CineveilDb`, and `MpvEngine`.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use cineveil_core::PlaybackState;
use cineveil_core::controller::PlayerController;
use cineveil_core::persistence::CineveilDb;
use cineveil_core::settings::AppSettings;
use cineveil_engine::{EngineConfig, EngineEvent, MpvEngine};

#[test]
fn controller_with_real_mpv_handles_error_recovery_and_shutdown_cleanly() {
    let (tx, rx) = mpsc::channel::<EngineEvent>();
    let cfg = EngineConfig {
        window_handle: None,
        mute_audio_device: true,
        ..EngineConfig::default()
    };

    let Ok(engine) = MpvEngine::start(cfg, move |ev| {
        let _ = tx.send(ev);
    }) else {
        // Allows CI runners without libmpv-2.dll to pass cleanly while local Windows runs full test.
        eprintln!("skipping live libmpv integration test: libmpv-2.dll not available");
        return;
    };

    let tmp_dir = std::env::temp_dir().join(format!("cineveil_int_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // Write a corrupt dummy file to verify structured failure & recovery
    let bad_file = tmp_dir.join("broken.mp4");
    std::fs::write(&bad_file, b"not-a-video").unwrap();

    let db = CineveilDb::open_in_folder(&tmp_dir).unwrap();
    let mut ctrl = PlayerController::new(engine, Some(db), AppSettings::default());

    ctrl.open_locations(
        vec![bad_file.to_string_lossy().into_owned()],
        0,
        None,
        1_000,
    )
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(ev) = rx.recv_timeout(Duration::from_millis(50))
            && let Some(be) = ev.into_backend_event()
        {
            ctrl.on_backend_event(be, 1_500);
            if ctrl.snapshot().state == PlaybackState::Error {
                break;
            }
        }
    }

    assert_eq!(ctrl.snapshot().state, PlaybackState::Error);
    assert!(ctrl.snapshot().last_error.is_some());

    // Stop & flush cleans up cleanly without panic
    ctrl.stop(2_000).unwrap();
    assert_eq!(ctrl.snapshot().state, PlaybackState::Idle);
    drop(ctrl);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
