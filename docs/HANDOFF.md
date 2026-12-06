# Cineveil Session Handoff

## Current Snapshot

- **Branch**: `main`
- **Last Verified Commit**: `2813a55` (Stage 2) -> Stage 3 gate commit immediately next
- **Current Stage**: Stage 3 complete & visually verified on real 4K 175% DPI desktop -> entering **Stage 4 (Windows-First Daily Playback Workflows)**
- **Checks Verified**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS
  - `cargo test --workspace`: 41/41 PASS
  - Live `cineveil-app.exe` visual verification across 8 states + resize/fullscreen/restore: PASS (`vo=gpu-next`, `hwdec=d3d11va`, `dropped=0`)

## Next Exact Actions (Stage 4 -> Stage 5 -> Stage 6)

1. **Stage 4 — Complete Windows-First Daily Playback Workflows**:
   - Add bounded on-disk thumbnail cache (`crates/cineveil-core/src/thumbnails.rs`: LRU cap 64 MB / 256 files, atomic writes, served via `cineveil://localhost/thumb/<key>` with safe path validation, extracted on background worker when FFmpeg or cached poster available).
   - Add single-file neighbor folder discovery (`discover_neighboring_media`) so opening one video allows Prev/Next navigation across sibling videos cleanly (respecting `QueueOrigin::SingleFileWithNeighbors`).
   - Embed original Cineveil Windows window/taskbar icon (RGBA generated from Cineveil geometry / `.ico` + `tao::window::Icon` on `main_window`).
   - Add chunked/windowed virtualized list rendering in `app.js` for large libraries (>100 items) with smooth load-more / window slicing.
   - Add unit tests in `cineveil-platform` (`classify_win32_msg`, `resolve_data_dir`, `DisplayKeepAwake` idempotency) and `cineveil-core` (`thumbnails` LRU pruning + key sanitization).
   - Run end-to-end daily workflow checks (resume across restart, playlist save/load/delete, folder scan, screenshot capture, PiP toggle, portable mode) and write `docs/FEATURE_MATRIX.md`.
2. **Stage 5 — Performance Optimization & Adversarial Audit**:
   - Run multi-round reproducible Windows benchmark & stress harness (`scripts/bench_cineveil.ps1`) measuring startup, first-frame, rapid seek latency, process-tree memory (`cineveil.exe` vs WebView2), CPU, dropped frames, and idle consumption.
   - Adversarial stress tests: 50× rapid seek, 20× open/close cycle, fullscreen toggle storm, corrupt `.srt`/`.ass`, `>260`-char long paths (`\\?\`), Unicode CJK+Emoji paths, corrupt `settings.json`/`cineveil.db`, command/XSS injection audit.
   - Write `docs/PERFORMANCE_REPORT.md` with honest methodology & before/after diffs.
3. **Stage 6 — Verified Windows x64 Portable Release**:
   - Build `--release`, package portable ZIP + `SHA256SUMS.txt` via `scripts/package_portable.ps1`, run clean-environment launch test from isolated extracted folder.
   - Finalize `README.md`, `docs/USER_GUIDE.md`, `THIRD_PARTY_NOTICES.md`, `docs/BUILD_AND_REPRODUCE.md`, `docs/screenshots/` (real Cineveil synthetic-media captures only), and `.github/workflows/ci.yml`.
