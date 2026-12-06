# Cineveil Development Progress

> Maintained continuously per `TASK.md` Section 09. Updated immediately after every verifiable unit of work.

## Overall Stage Status

| Stage | Name | Status | Gate Commit | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 0** | Source Archaeology & Behavioral Contracts | **Completed** | `4beb233` | Pinned Screenbox `872c85e1`, audited `rust-anything v5.1.1` & `fast-anything v1.6.0`, ran static `analyze`, wrote all 5 upstream docs + 11 contracts |
| **Stage 1** | Technical Feasibility & Rendering Prototype | **Completed** (pending commit) | *(next)* | Proven `libmpv-2.dll` (`vo=gpu-next` + `d3d11va`) on H.264/HEVC 4K 10-bit/AV1/HDR10/Unicode/corrupt + DirectComposition owned transparent WebView2 overlay @ 175% DPI, 0 dropped frames |
| **Stage 2** | Typed Rust Core & Persistence Rebuild | Pending | — | Full `cineveil-core` state machine, queue/shuffle/repeat, resume LRU, chapters, subtitles, M3U, SQLite WAL + corruption salvage, differential & `proptest` contract suite |
| **Stage 3** | Independent Cinematic UI & Interaction | Pending | — | Cineveil visual identity anchored to `cinematic-reference.png`, controls auto-hide, scrubber preview, panels, DPI/4K/reduced-motion |
| **Stage 4** | Windows-First Daily Playback Workflows | Pending | — | Drag-drop, file associations, SMTC media keys, PiP/always-on-top, screenshots, playlists, on-demand library scan & bounded thumbnail cache |
| **Stage 5** | Performance Optimization & Adversarial Audit | Pending | — | Multi-round reproducible benchmarks, memory/frame-time/seek latency, fault injection, Unicode/long paths, security audit |
| **Stage 6** | Verified Windows x64 Portable Release | Pending | — | Self-contained portable ZIP + DLLs, SHA-256, clean-env launch check, third-party notices, CI workflow, user guide & real screenshots |

## Detailed Log

- **2026-12-06 — Stage 0 (`4beb233`)**: Completed full Screenbox archaeology, `rust-anything v5.1.1` static analysis & audit, and distilled 11 behavioral contracts (`docs/upstream/*`).
- **2026-12-06 — Stage 1**:
  - Downloaded official `shinchiro/mpv-winbuild-cmake` `mpv-dev-x86_64-20261204-git-97f1d50712.7z` (`SHA256: eab23d8f7ccdc68e09c12372338a23fee8e279e6f74ddccc5b449cf2919ad201`) into gitignored `vendor/libmpv/`. Verified PE imports (47 Windows system DLLs only).
  - Built 4-crate Rust workspace (`cineveil-core`, `cineveil-engine`, `cineveil-platform`, `cineveil-app`) with zero warnings under `cargo clippy --workspace --all-targets -- -D warnings`.
  - Ran `stage1_probe` across H.264 1080p60, HEVC 4K 10-bit multi-track MKV (7 tracks, 3 chapters), HDR10 PQ 4K (`gamma=pq`, `peak=4.93`), AV1 1080p Opus, CJK+Emoji Unicode path, corrupted MP4 (33ms graceful error), and rapid 5-switch recovery (254ms).
  - Empirically tested `--mode child` vs `--mode owned` live on Windows 11 4K 160Hz @ 175% DPI with `PrintWindow` pixel-byte inspection. Rejected `child` mode (Win32 child airspace opaque white clipping) and validated `owned` DirectComposition mode (`with_no_redirection_bitmap(true)` + `with_undecorated_shadow(false)`) with exact 175% DPI sync (`2240×1295`), `vo=gpu-next` + zero-copy `hwdec=d3d11va`, 0 dropped frames through live resize + borderless fullscreen + restore, and verified DOM->Rust IPC click.
  - Recorded `DEC-0004` and `docs/STAGE1_PROTOTYPE_REPORT.md`.
