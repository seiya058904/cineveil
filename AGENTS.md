# Cineveil Agent Guide

Windows x64 offline-first portable media player (Rust 2024 workspace, GPL-3.0-or-later, zero accounts/telemetry).

## Invariants

- **Video & overlay (DEC-0004/0005)**: `MainHWND` hosts `libmpv`'s DXGI Flip-Model swapchain; UI runs in an owned transparent DirectComposition `wry` WebView2 overlay hidden during playback. Never use a single-HWND `WS_CHILD` WebView2 over video (Win32 airspace clipping), read back video frames over IPC/JSON/Base64, or fake cross-HWND `backdrop-filter` refraction.
- **Embedded UI**: `crates/cineveil-app/ui/*` is embedded via `include_str!` (`crates/cineveil-app/src/main.rs`) with no JS bundler—rebuild `cineveil-app` after UI edits. Keep UI offline-only with custom controls (enforced by `security_and_ui_guards`).
- **SQLite boundary (DEC-0003)**: `cineveil.db` separates rebuildable caches from durable `playlists`/`playlist_items`; preserve non-destructive `PRAGMA user_version` migrations and corrupt-DB quarantine/salvage.
- **FFI & DLL safety**: Keep `unsafe` `libmpv` FFI in `crates/cineveil-engine/src/ffi.rs` and `cineveil-core` engine-agnostic; never load `libmpv-2.dll` from `current_dir()` or a bare relative name.

## Verification & Packaging

- CI (`.github/workflows/ci.yml`): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build --release --bin cineveil-app`.
- `crates/cineveil-engine/tests/core_engine_integration.rs` silently skips without `vendor/libmpv/libmpv-2.dll` (gitignored) or `CINEVEIL_LIBMPV_PATH`.
- Portable ZIP: `.\scripts\package_portable.ps1 -Version <ver>` (`-VerifyCleanMedia <path>` for clean launch check); requires `libmpv-2.dll` and rejects dirty staging dirs or leaked runtime files.

## On-Demand Docs

- Decisions & rejected designs: `docs/DECISIONS.md`
- `libmpv-2.dll` pinning, `stage5_stress`, `scripts/bench_cineveil.ps1`: `docs/BUILD_AND_REPRODUCE.md`
- Upstream Screenbox parity (playback/queue/subtitles/chapters): `docs/upstream/contracts.yaml`, `docs/upstream/BEHAVIOR.md`
