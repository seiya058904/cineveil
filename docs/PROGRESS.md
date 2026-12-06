# Cineveil Development Progress

> Maintained continuously per `TASK.md` Section 09. Updated immediately after every verifiable unit of work.

## Overall Stage Status

| Stage | Name | Status | Gate Commit | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 0** | Source Archaeology & Behavioral Contracts | **Completed** | `4beb233` | Pinned Screenbox `872c85e1`, audited `rust-anything v5.1.1` & `fast-anything v1.6.0`, wrote 5 upstream docs + 11 contracts |
| **Stage 1** | Technical Feasibility & Rendering Prototype | **Completed** | `387d6f3` | Proven `libmpv-2.dll` (`vo=gpu-next` + `d3d11va`) on H.264/HEVC 4K/AV1/HDR10/Unicode/corrupt + DirectComposition owned overlay @ 175% DPI, 0 dropped frames |
| **Stage 2** | Typed Rust Core & Persistence Rebuild | **Completed** (pending commit) | *(next)* | All 11 contracts implemented in `cineveil-core` + `PlaybackBackend` for `MpvEngine`; 41/41 tests passing (oracle, `proptest`, SQLite page-corruption salvage, live `libmpv` integration) |
| **Stage 3** | Independent Cinematic UI & Interaction | Pending | — | Cineveil visual identity anchored to `cinematic-reference.png`, controls auto-hide, scrubber preview, panels, DPI/4K/reduced-motion |
| **Stage 4** | Windows-First Daily Playback Workflows | Pending | — | Drag-drop, file associations, SMTC media keys, PiP/always-on-top, screenshots, playlists, on-demand library scan & bounded thumbnail cache |
| **Stage 5** | Performance Optimization & Adversarial Audit | Pending | — | Multi-round reproducible benchmarks, memory/frame-time/seek latency, fault injection, Unicode/long paths, security audit |
| **Stage 6** | Verified Windows x64 Portable Release | Pending | — | Self-contained portable ZIP + DLLs, SHA-256, clean-env launch check, third-party notices, CI workflow, user guide & real screenshots |

## Stage 2 Verification Ledger

- **Upstream Reference**: `huynhsontung/Screenbox@872c85e14556ba7b1cd354996e93438186253c4f`
- **Migration Analysis Tool**: `rust-anything v5.1.1` (`cd835764c9c8959eeb98b708ad5c398a57b69317`, static `analyze`) + frozen C# oracle vectors & `proptest` suites (not a runtime dependency).
- **Contracts Verified**:
  - `MEDIA-HELPERS-001` & `QUEUE-ORIGIN-001` (`media.rs`): 6 tests (location normalization, genre split/match, arg tokenize/sanitize/roundtrip, mpv injection allowlist, selective metadata merge, touchpad detector).
  - `CHAPTER-SANITIZE-001` (`chapters.rs`): 7 oracle tests (incl. Screenbox #992) + `proptest` non-overlap/bounds invariant.
  - `SUBTITLE-MATCH-001` (`subtitles.rs`): 4 tests (strict skeleton, 3-token fallback, regex-metachar/Unicode safety, preferred language selection).
  - `M3U-EXPAND-001` (`playlist.rs`): 2 tests (HLS pass-through guard + BOM/CRLF/EXTINF/relative resolution).
  - `QUEUE-NAV-001` & `QUEUE-SHUFFLE-001` (`queue.rs`): 4 oracle tests + `proptest` seeded Fisher-Yates bijection & restore.
  - `PLAYBACK-RESUME-001` (`progress.rs`): 2 oracle tests (exact `>60s` / `>30s` / `<dur-10s` / `>5s` thresholds + strict LRU 64) + `proptest` capacity invariant.
  - `CONTROLS-INTERACTION-001` (`controls.rs`): 3 tests (auto-hide blockers + 400ms synthetic pointer guard, press-and-hold 2x/4x speed, cumulative relative seek anchor).
  - `PERSIST-SQLITE-001` (`persistence.rs`): 4 tests (WAL/FK CRUD + 100-entry recent prune, cache drift without playlist loss, readonly `.corrupt` timestamped fallback, real page-level `0xFF` corruption playlist salvage).
  - `PLAYBACK-STATE-001` (`controller.rs`, `cineveil-engine`): 3 mock-backend controller tests (generation fencing, SQLite auto-resume, preferred subtitle + list repeat) + 1 live `libmpv-2.dll` integration test (caught & fixed non-atomic `StateChanged(Error)` before `MediaFailed`).
  - `settings.rs` & `library.rs`: atomic save + corrupt settings quarantine + cancellable folder scan & companion subtitle discovery.
- **Intentional Differences vs Upstream**:
  1. `ProgressTracker::update` always promotes updated entries to MRU front immediately (fixing Screenbox's 2-update quirk).
  2. `PlaybackBackend` enforces monotonic `SessionGeneration` fencing on all async events.
  3. `is_safe_mpv_option_name` blocks dangerous script/IPC/config injection options.
  4. Subtitle extension matcher adds `.ssa` and `.sup` alongside `.srt/.vtt/.ass/.idx/.sub`.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (41 passed, 0 failed)
  - FFI/`unsafe` audit: all `unsafe` blocks remain strictly isolated in `cineveil-engine/src/ffi.rs` and `cineveil-platform/src/win32.rs` with documented `// SAFETY:` comments; **zero `unsafe`** in `cineveil-core`.
