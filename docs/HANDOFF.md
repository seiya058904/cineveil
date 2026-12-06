# Cineveil Session Handoff

## Current Execution Status: Stage 7 Complete -> Starting Stage 8 (v0.2.0 Flagship Refinement)

- **Branch**: `main` (local commits only; GitHub publish deferred strictly until Stage 13 after all local gates pass)
- **Last Verified Baseline Commit**: `248fcf7` (`v0.1.0`, preserved untouched in scratch for Stage 11 A/B comparison)
- **Current Stage Commit**: Stage 7 (`docs: audit product quality and establish refinement baseline` — pending commit)
- **Stage History**:
  - Stages 0–6 (`4beb233` .. `248fcf7`): Upstream contracts, native `libmpv` + DirectComposition overlay, typed Rust core + SQLite salvage, v0.1.0 cinema UI, Windows workflows, performance optimizations, portable v0.1.0 ZIP (`47.96 MiB`).
  - **Stage 7 (Complete)**: Re-verified fresh `v0.1.0` baseline (49/49 tests, `fmt`/`clippy` clean, 4K first-frame median `493.53 ms`, hidden-HUD WS `526.23 MB`, `wv_cpu=0.0 ms`), captured 14 live `PrintWindow` UI audit views, established `docs/refinement/UI_INVENTORY.md` and `docs/refinement/DEFECTS_AND_ACCEPTANCE.md` (9 P0, 6 P1, 4 P2 defects), and recorded `DEC-0005`.

## Key P0 Defects Found in Stage 7 Audit (To Resolve in Stages 8–10)
1. Raw native `<select>`, `<input type="range">`, `<input type="search">` controls in Settings, Volume popover, and Search (`DEF-P0-01`).
2. All 5 player popovers hardcoded at `bottom: 70px`, colliding directly over the scrubber bar & timestamps (`DEF-P0-02`).
3. Center 3-orb transport cluster bleeds behind `#playerErrorCard` on corrupt/unplayable files (`DEF-P0-03`).
4. Monolithic `renderPlayer()` rebuilds track menus, chapter ticks, and queue DOM every 120ms & every scrub `pointermove`, destroying hover/focus/scroll (`DEF-P0-04`).
5. `UiCommand::ClearQueue` calls `controller.stop(now)` without emptying `PlayQueue` (`DEF-P0-05`).
6. Settings UI omits `hwdec_mode` (despite docs claiming it), `hdr_passthrough_hint`, `preferred_subtitle_languages`, seek steps, `show_recent`, `Restore defaults`, and `Unregister` file associations (`DEF-P0-06`).
7. Home Recent cards never display duration badges or amber resume progress bars (`resume_position_ms` absent from `MediaRecord`, `upsert_recent_entry` skips duration upsert), and neighbor auto-enqueue attaches folder `QueueOrigin` breaking Recent click-to-play (`DEF-P0-07`).
8. Bright video frames wash out `-00:10` timestamp & chapter ticks; Queue drawer overlaps right side of scrubber (`DEF-P0-08`).
9. `500×290` PiP window breaks `.bottom-toolbar` 3-column grid and overflows `<430px` (`DEF-P0-09`).

## Next Concrete Action
- Execute **Stage 8**: Render and compare 2–3 visual material/chrome proposals against `cinematic-reference.png` in live WebView2, select the strongest consistent Cineveil aesthetic, refactor `tokens.css` / `styles.css` / `index.html` / `app.js` (and supporting Rust IPC/settings commands) with custom accessible components (`CvSelect`, `CvSegmented`, `CvSlider`, `CvSwitch`, `PopoverManager`, custom tooltips & context menus), and verify every page/control via live `PrintWindow` screenshots.

## Verification Commands
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`

## Honest Unverified Boundaries
- Physical HDR monitor pass-through output remains unverified on current session (HDR10 PQ decode + `libplacebo` BT.2390 tone-mapping verified).
- Live Screenbox UWP side-by-side runtime comparison remains unavailable (Screenbox UWP not installed and `.NET SDK` absent on host).
