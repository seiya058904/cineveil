# Cineveil v0.2.0 Baseline, Defect Register & Acceptance Matrix

> Established in **Stage 7** from fresh local re-verification of `main@248fcf7` (`v0.1.0`). No prior stage report numbers were copied blindly; every measurement below was re-executed in this session on the preserved `v0.1.0` portable binary.

---

## 1. Verified v0.1.0 Baseline (Re-Measured in Stage 7)

### Repository & Build State
- **Git HEAD**: `248fcf7` (`release: prepare verified Windows portable distribution`) on branch `main`, clean working tree, no remote configured.
- **Version**: `0.1.0` (`Cargo.toml` workspace version); target release for this refinement cycle: **`v0.2.0`**.
- **Pinned Upstream Reference**: `huynhsontung/Screenbox@872c85e14556ba7b1cd354996e93438186253c4f` (GPL-3.0).
- **Toolchain & Host**: `rustc 1.100.0` (`stable-x86_64-pc-windows-msvc`), Windows 11 x64, `3840×2160 @ 175% DPI`, AMD Ryzen 7 9700X + Radeon RX 7900 XT, `libmpv-2.dll` (`20261204-git-97f1d50712`, API 2.7), `gh 2.95.0`.
- **Workspace Verification (Fresh Run)**:
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
  - `cargo test --workspace`: **PASS (49/49)** (`cineveil-app`: 2, `cineveil-core`: 43, `cineveil-engine` live `libmpv`: 1, `cineveil-platform`: 3)

### Preserved v0.1.0 Binary & Artifact Baseline (A/B Reference)
- `cineveil.exe`: **`5,412,352` bytes (`5.16 MiB`)**, SHA-256 `a2307d597473e0226d1eedc9af6f829d034e21e3b113d191d00eb92f007c5f7b`
- `Cineveil-0.1.0-windows-x64-portable.zip`: **`50,293,117` bytes (`47.96 MiB`)**, SHA-256 `8b450c8bfb4ad1a5b7278f76591fdcb18424dc4ddf71c253b200e445be6113a1`
- `libmpv-2.dll`: **`123,031,552` bytes (`117.33 MiB`)**, SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`
- Preserved untouched in scratch A/B baseline directory for Stage 11 interleaved A/B benchmarking.

### Fresh Stage 7 Measured Performance (`scripts/bench_cineveil.ps1` on v0.1.0 Portable Binary, 4K HEVC 10-bit)

| Metric | Fresh Stage 7 Measured Value | Notes |
| :--- | ---: | :--- |
| 4K Startup — Window + Engine Init (5 rounds) | **278.82 ms** median (`p95 402.50 ms`) | Round 1 cold `402.50 ms`, warm rounds `271–279 ms` |
| 4K Startup — UI Ready (5 rounds) | **527.01 ms** median (`p95 744.24 ms`) | Warm rounds `506–527 ms` |
| 4K Startup — First GPU Video Frame (5 rounds) | **493.53 ms** median (`p95 636.42 ms`) | Warm rounds `490–494 ms` |
| Idle Home (4.5s window) | `app_cpu=0.0 ms`, `wv_cpu=31.3 ms` *(first init)*, **378.28 MB** total WS (`39.57` app + `338.71` wv2, 6 procs) | `ui_ipc_pushes=1` |
| Paused 4K HEVC (4.0s window) | `app_cpu=0.0 ms`, `wv_cpu=15.6 ms`, **526.60 MB** total WS (`191.12` app + `335.48` wv2), `dropped=0` | `vo=gpu-next`, `hwdec=d3d11va` |
| Playing 4K HEVC (HUD hidden, 4.2s window) | `app_cpu=0.0 ms`, **`wv_cpu=0.0 ms`**, **526.23 MB** total WS (`192.91` app + `333.32` wv2), `dropped=0` | `overlay_hidden=true` |

---

## 2. Visual & Interaction Reference Synthesis

1. **Primary Visual Anchor (`cinematic-reference.png` from Dev Kit, strictly outside repo)**:
   - Cool teal-charcoal near-black palette (`#0c1216` void, `#162027` shell, `#1b262e` elevated), video filling >82% of viewport.
   - Center 3-orb transport cluster: large smoked-glass circular play orb + two satellite `-10`/`+10` orbs with **distinct top-left specular rim highlight**, translucent smoky depth, ambient drop shadow, and crisp centered solid-white play glyph.
   - Floating scrubber directly above the bottom bar with tabular left/right timestamps, bright crisp played bar, subtle thumb, and protective bottom vignette scrim.
   - Low-density bottom bar with **recessed dark-circular icon chips**, centered title, and singular warm projection-lamp amber (`#f3c43c`) active subtitle highlight.
   - Standard Windows 11 native caption/Snap/accessibility preserved (zero macOS traffic lights).
2. **Screenbox (`872c85e1`, studied in source & docs screenshots)**:
   - Uncluttered Home sidebar (moving Open actions to header split-button), elevated floating mini-player dock when returning to Home, scannable overflow menus with leading icons + right-aligned keyboard shortcuts + submenus, window size hotkeys, chapter/queue ergonomics.
3. **Apple HIG Principles (Materials, Motion, Menus, Pop-up Buttons, Video Playback)**:
   - Functional material hierarchy (controls float distinctly over content without fake cross-HWND blur claims); mutually exclusive options use styled pop-up/segmented selectors showing current value; action lists use pull-down/menus anchored cleanly to trigger; purposeful, brief, interruptible motion (`80–150 ms` micro feedback, `150–250 ms` menus/panels, `200–350 ms` major transitions) honoring Reduce Motion.
4. **IINA UX Inspiration (libmpv desktop ergonomics)**:
   - Responsive hover/drag scrubber feedback, uncluttered quick controls, clean categorized settings with clear immediate vs restart hints, keyboard-first media inspection & subtitle/audio sync controls with one-click reset.

---

## 3. Prioritized Defect Register (v0.1.0 Audit)

### P0 — Release Blockers (Broken Behavior, Severe Visual Clash, or Misleading UX)

| ID | Category | Defect Description & Evidence | Root Cause | Target Fix |
| :--- | :--- | :--- | :--- | :--- |
| `DEF-P0-01` | Controls / Settings | Settings uses raw HTML `<select>` controls (`Glass effect`, `Hide controls delay`, `Maximum volume`), opening bright generic OS popups in WebView2 (`05_modal_settings_bottom.png`). Directly flagged by user. | `openSettingsModal()` creates raw `<select>` elements; no custom accessible dropdown or segmented component. | Replace all `<select>`, `<input type="range">`, and `<input type="search">` with custom keyboard-accessible Cineveil components (`CvSelect`, `CvSegmented`, `CvSlider`, `CvSwitch`, `CvSearchBox`). |
| `DEF-P0-02` | Layout / Popovers | All 5 player popovers (`Volume`, `Speed`, `Subtitles`, `Audio`, `More`) sit directly on top of the scrubber bar and hide timestamps (`06`–`10`). | Hardcoded `.popover { bottom: 70px }` ignores scrubber height (`~96px`) and button anchor coordinates. | Dynamic `PopoverManager` anchored to trigger button above scrubber dock (`>=104px` clearance) with viewport edge clamping and outside-click dismissal everywhere. |
| `DEF-P0-03` | Player Error UI | On corrupt/unplayable media, the center 3-orb play buttons bleed visibly behind the error card (`14_player_error_corrupt.png`). | `.center-cluster` is never hidden when `hasError === true`. | Hide `#centerCluster` when error card or idle state is active; refine error card copy + add `Retry` action. |
| `DEF-P0-04` | Performance / Focus | Every 120ms during playback (and every `pointermove` while scrubbing), `renderPlayer()` calls `textContent = ""` and rebuilds `#chapterTicks`, `#subtitleList`, `#audioList`, `#speedList`, and `#queueList` from scratch — breaking focus, hover, and queue scroll! | Monolithic `renderPlayer()` lacks dirty checks between fast position ticks and slow track/chapter/queue structural state. | Split `renderPlaybackTick()` (scrubber + timestamps only, zero allocations) from structural renders guarded by state keys. |
| `DEF-P0-05` | Queue Functionality | Clicking **Clear** in Queue drawer stops playback but **leaves all items in the queue** (`main.rs:1117`). | `UiCommand::ClearQueue` calls `controller.stop(now)` without calling `controller.clear_queue(now)`. | Implement `PlayerController::clear_queue(now)` that flushes progress, stops backend, and clears `PlayQueue`. |
| `DEF-P0-06` | Settings Honesty / Parity | `FEATURE_MATRIX.md` & `USER_GUIDE.md` claim Hardware Decode (`hwdec`) is user-selectable in Settings, yet `openSettingsModal()` never renders `hwdec_mode` (nor `hdr_passthrough_hint`, `preferred_subtitle_languages`, `rewind/forward_step_secs`, `show_recent`, `Restore defaults`, `Unregister associations`). | Settings modal omitted half of `AppSettings` fields and silently ignored `save_atomic` IO errors. | Expose all real `AppSettings` controls in categorized Settings modal with `Immediate` / `Restart required` indicators, live `hwdec` application, `Restore defaults`, `Register`/`Unregister` HKCU associations, and error reporting. |
| `DEF-P0-07` | Recent / Resume Bug | Home Recent cards never show duration badges or amber resume progress bars (`01_home_recent.png`), and auto-enqueued neighbor playback records a folder path as `RecentEntry.source_id` (`main.rs:246`), breaking click-to-play from Recent. | `MediaRecord` lacks `resume_position_ms`, `upsert_recent_entry` doesn't upsert `media_records`, and `open_user_locations` attaches a folder `QueueOrigin` to auto-enqueued single files (violating `BEHAVIOR.md` Section 3). | Join `playback_progress` + persist duration metadata into `recent_entries`/`media_records`; keep `origin = None` for auto-enqueued neighboring files (`TrackItemsIndividually`) and handle folder `source_id` safely if opened from Recent. |
| `DEF-P0-08` | Contrast / Bright Video | Right timestamp (`-00:10`) and chapter ticks become nearly invisible over bright video frames (`player_4k_subs_v2_view.png`), and Queue drawer covers right side of scrubber (`queue_drawer_v2_view.png`). | Weak scrubber gradient scrim, no timestamp text shadow, full-width scrubber beneath slide-over drawer. | Strengthen graduated protective bottom scrim + subtle text shadow; reflow/inset player HUD cleanly when Queue drawer opens. |
| `DEF-P0-09` | Responsive / PiP Layout | In `500×290` PiP window, hiding `.media-title` collapses the 3-column grid so all 9 chips bunch left and overflow `<430px` (`12_player_pip_narrow.png`). | `.bottom-toolbar` uses `grid-template-columns: 1fr auto 1fr` with unadapted 9 chips at narrow widths. | Responsive toolbar flex/grid adaptation + compact PiP mode that keeps essential controls balanced and accessible down to `420×260`. |

### P1 — High-Impact Polish, Motion & Accessibility

| ID | Category | Defect Description | Target Fix |
| :--- | :--- | :--- | :--- |
| `DEF-P1-01` | Visual Craft | Center orbs, bottom chips, Home cards, and modals look flat/generic vs `cinematic-reference.png` (weak optical depth, harsh white Home CTA button, ASCII `×` icons). | Unified multi-layer cinema token system, specular orb highlights, recessed dark-glass toolbar chips, cohesive Home layout, crisp SVG icons everywhere. |
| `DEF-P1-02` | Motion Continuity | `main.rs` invokes `SW_HIDE` synchronously with `.controls-hidden`, cutting off the 210ms HUD fade-out transition instantaneously; HUD auto-hides even when pointer rests on bottom toolbar or center orbs. | Track `pointer_over_chrome` blocker in `ControlsState`; schedule smooth delayed `SW_HIDE` (`220ms`, `0ms` in reduced motion) cancelled immediately on wake. |
| `DEF-P1-03` | Scrubber Ergonomics | Scrubbing only sends seek on `pointerup`, has no cancel (`Escape`/`pointercancel`), no non-seekable live-stream state, and no keyboard slider stepping. | Add throttled live seek preview (`~60ms`), drag cancel reverting to pre-drag time, non-seekable live badge, full `aria-valuetext` + keyboard control. |
| `DEF-P1-04` | Mini-Player & Fullscreen State | `#btnMiniToggle` permanently shows Play icon even while playing (`11_home_mini_return_bar.png`); `#btnFullscreenTop` stays `"Fullscreen"` when already fullscreen. | Sync icons/labels accurately; redesign Home mini-player into an elevated floating glass dock with live progress bar and playback controls. |
| `DEF-P1-05` | Search & Empty States | Zero search matches display first-run empty state; Library empty state lacks `"Add folder"` button; no way to remove library folders or filter/sort library. | Dedicated search-no-results state with Clear button; tab-specific empty states; Library folder chips with removal, media type filter, sort, and cancelable scan indicator. |
| `DEF-P1-06` | Accessibility | Modals/popovers lack focus trapping, arrow-key menu navigation, focus restoration to trigger, and `prefers-contrast: more` high-contrast support. | Complete focus trap, roving tabindex/arrow navigation in menus/selects, trigger focus restoration, high-contrast CSS tokens. |

### P2 — Ergonomics & Upstream Parity Candidates (Deeply Audited in Stage 10)

| ID | Category | Description | Target Stage |
| :--- | :--- | :--- | :--- |
| `DEF-P2-01` | Menus & Sync | Add Sync `Reset` (`0 ms`) buttons for audio/subtitle delay, leading icons + checkmarks in all menus, inline Aspect Ratio picker, and Chapters jump list. | Stage 8 & 10 |
| `DEF-P2-02` | Queue Reordering | Support Move Up / Move Down & drag-and-drop item reordering in Play Queue (`PlayQueue::move_item`) + item count badge. | Stage 9 & 10 |
| `DEF-P2-03` | Context Menus & Shortcuts | Custom dark cinema right-click context menus + Keyboard Shortcuts cheat-sheet modal (`?` / `F1`) + `Ctrl+V` clipboard URL/path paste. | Stage 8 & 10 |
| `DEF-P2-04` | Upstream Parity Audit | Deep second-pass Screenbox `872c85e1` source audit (`docs/refinement/UPSTREAM_PARITY.md`) covering window size hotkeys, chapter prev/next, recent single-item delete, playlist rename, audio-only stage, etc. | Stage 10 |

---

## 4. Stage 8–13 Acceptance Gate Matrix

| Gate | Stage | Measurable Exit Criteria | Verification Method |
| :--- | :--- | :--- | :--- |
| **G8** | Stage 8 | Zero native `<select>`, `<input type="range">`, `<input type="search">`; every control in `UI_INVENTORY.md` implemented with all states & keyboard/ARIA support; 2–3 rendered visual material options compared; live screenshots of every page, modal, popover, select, error, and narrow state verified. | Live `PrintWindow` + `libmpv` composited screenshots + static UI guard tests + `fmt`/`clippy`/`test`. |
| **G9** | Stage 9 | Smooth interruptible/reversible transitions (80–350ms calibrated); zero DOM thrashing during playback/scrub; smooth delayed `SW_HIDE` + hover-over-chrome guard; responsive scrubber with cancel & live seek; verified at 175% DPI + narrow/PiP + reduced motion + high contrast; `0.0ms` hidden-HUD WebView2 CPU preserved. | Live interaction tests, frame-time / IPC-count measurement, stress rapid clicking/seeking. |
| **G10** | Stage 10 | Full `docs/refinement/UPSTREAM_PARITY.md` against Screenbox `872c85e1` source & tests; high-value gaps closed with unit/oracle/proptest coverage; GPL-3.0 & third-party license audit complete. | `cargo test --workspace`, new parity tests, license audit ledger. |
| **G11** | Stage 11 | >=2 rounds of user-perspective visual review + fix + re-verify; adversarial matrix (corrupt/long-path/CJK/Emoji/DB-corrupt/rapid-switch/DPI/PiP/associations reversibility); interleaved v0.1.0 vs v0.2.0 A/B benchmark with median/p95/variance & zero unexplained regression. | `stage5_stress`, interleaved `bench_cineveil.ps1`, full security/FFI review, `fmt`/`clippy`/`test`. |
| **G12** | Stage 12 | `v0.2.0` version bump, `CHANGELOG.md`, productized English `README.md` with fresh original-media screenshots, `USER_GUIDE.md`, `BUILD_AND_REPRODUCE.md`, `THIRD_PARTY_NOTICES.md`, verified portable ZIP + `SHA256SUMS.txt` tested in isolated temp dir, lean CI (`<=5m`), clean history/secret scan. | `package_portable.ps1 -Version 0.2.0 -VerifyCleanMedia`, fresh ZIP inspect, `git status`. |
| **G13** | Stage 13 | Verified `gh` identity (`seiya058904`), public `cineveil` repo created safely (no overwrites), full history pushed, remote CI green, `v0.2.0` tag & Release published with portable ZIP + `SHA256SUMS.txt` + source provenance, remote assets re-downloaded and SHA-256 verified, `ahead/behind 0/0`, clean final handoff. | `gh` CLI checks, remote asset download + SHA-256 compare, `git status` & `git rev-list`. |
