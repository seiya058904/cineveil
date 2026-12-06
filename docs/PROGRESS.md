# Cineveil Development Progress

> Maintained continuously per `TASK.md` Section 09. Updated immediately after every verifiable unit of work.

## Overall Stage Status

| Stage | Name | Status | Gate Commit | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 0** | Source Archaeology & Behavioral Contracts | **Completed** | `4beb233` | Pinned Screenbox `872c85e1`, audited `rust-anything v5.1.1` & `fast-anything v1.6.0`, wrote 5 upstream docs + 11 contracts |
| **Stage 1** | Technical Feasibility & Rendering Prototype | **Completed** | `387d6f3` | Proven `libmpv-2.dll` (`vo=gpu-next` + `d3d11va`) on H.264/HEVC 4K/AV1/HDR10/Unicode/corrupt + DirectComposition owned overlay @ 175% DPI, 0 dropped frames |
| **Stage 2** | Typed Rust Core & Persistence Rebuild | **Completed** | `2813a55` | All 11 contracts implemented in `cineveil-core` + `PlaybackBackend` for `MpvEngine`; 41/41 tests passing (oracle, `proptest`, SQLite page-corruption salvage, live `libmpv` integration) |
| **Stage 3** | Independent Cinematic UI & Interaction | **Completed** | `a794085` | Zero-dependency embedded HTML/CSS/JS cinema HUD (`cineveil://`), original Cineveil SVG identity, live 4K 175% DPI visual verification across 8 states (0 dropped frames); caught & fixed telemetry modal IPC recursion and 6 visual polish defects |
| **Stage 4** | Windows-First Daily Playback Workflows | **Completed** | `cc7fc1c` | Bounded on-disk LRU `ThumbnailCache` (`64 MiB` / `256` files) with lazy `libmpv` JPEG capture & `/thumb/<key>.jpg` protocol, single-file neighbor auto-enqueue, original 48×48 Cineveil window icon, incremental library pagination, recent duration badges, Win32/desktop/thumbnail unit tests (47/47 passing), `docs/FEATURE_MATRIX.md` |
| **Stage 5** | Performance Optimization & Adversarial Audit | **Completed** | `cb49493` | Reproducible `scripts/bench_cineveil.ps1` & `stage5_stress`; fixed `ControlFlow` timer starvation, event-driven `ControlFlow::Wait` + zero-IPC hidden HUD + lean WebView2 (`wv_cpu_delta` `46.8ms -> 0.0ms`, WS `-24.6 to -51.5 MB`, 4K first frame `487.8ms` median); passed 50x seek storm, 20x codec/corrupt cycle, 474-char `\\?\` long path, corrupt subs, XSS/offline static guards (49/49 tests); `docs/PERFORMANCE_REPORT.md` |
| **Stage 6** | Verified Windows x64 Portable Release | **Completed** | `248fcf7` | Release GUI binary (`windows_subsystem = "windows"`, `5.16 MiB`), `scripts/package_portable.ps1` -> `Cineveil-0.1.0-windows-x64-portable.zip` (`47.96 MiB`) + `SHA256SUMS.txt`, verified clean-env isolated launch (`exit=0`, `vo=gpu-next`, `d3d11va`, `dropped=0`, `overlay_hidden=true`, isolated `data/{cineveil.db,settings.json,webview2,thumbs}`), English `README.md`, `THIRD_PARTY_NOTICES.md`, `docs/{USER_GUIDE,BUILD_AND_REPRODUCE}.md`, 3 real synthetic-media screenshots in `docs/screenshots/`, `.github/workflows/ci.yml` |
| **Stage 7** | Baseline Re-Verification & Product Audit | **Completed** | `82ef77f` | Fresh re-verification of `248fcf7` (`fmt`/`clippy`/49 tests PASS, 4K first-frame median `493.53 ms`, hidden-HUD WS `526.23 MB`, `wv_cpu=0.0 ms`); preserved `v0.1.0` portable binary for Stage 11 A/B; captured 14 live `PrintWindow` audit views covering Home, Library, Playlists, Settings, all 5 popovers, mini bar, PiP `500×290`, and corrupt error card; published `docs/refinement/UI_INVENTORY.md` & `docs/refinement/DEFECTS_AND_ACCEPTANCE.md` (9 P0, 6 P1, 4 P2) |
| **Stage 8** | Unified Visual System & Component Refinement | **Completed** | `d17c125`, `b1348c2`, `839cc27` | Compared 3 rendered material studies (`Obsidian Cinema Glass` selected -> `Full` / `Reduced` / `Solid` + high contrast); fixed `ClearQueue`, Recent duration/resume join, live `hwdec`, reversible HKCU associations, `reveal_in_explorer`; built zero-dep accessible `components.js` (`CvSelect`, `CvSegmented`, `CvSwitch`, `CvSlider`, `PopoverManager`, `ContextMenu`, `TooltipManager`, `FocusTrap`), 5-tab Settings, Shortcuts modal, floating Mini-Player dock, dynamic above-scrubber popovers, Queue HUD reflow; verified pixel-by-pixel across 33 live screenshots + static zero-generic-control guard (51/51 tests) |
| **Stage 9** | iOS-Inspired Motion & Playback Feel | **Completed** | `94a7e7d` | Smooth delayed `SW_HIDE` (`230ms` / `0ms` reduced motion, immediately cancelled on wake, `overlay_hidden=true`, `dropped=0`), 210ms debounced hidden-overlay click vs double-click + hidden wheel volume & right-click wake, end-to-end generation-fenced `SeekCompleted` sync (preventing scrubber snap-back), cumulative seek OSD from `ControlsState`, asymmetrical iOS HUD reveal (`150ms` in / `220ms` out), throttled pointer IPC, `blur`-safe Space-hold 2× restore, compact `420×260` OSD fix caught & verified live (53/53 tests) |
| **Stage 10** | Second-Pass Screenbox Parity Audit | **Completed** | `8d5d0ff` | Deep line-by-line audit of frozen `Screenbox@872c85e1` ViewModels/Services/Tests/ADRs -> `docs/refinement/UPSTREAM_PARITY.md` (18 areas with explicit dispositions); closed high-value daily gaps (`Alt+1..4`/`Ctrl+±` aspect-preserving window presets + `proptest`, `C`/`Shift+C` subtitle & `A` audio cycling, `[`/`]` prev/next chapter, `Shift+N/P` track nav, `"Fill"` zoom-to-fill aspect + OSD, `Escape` immediate HUD hide, serene Audio-Only studio backdrop, `"Show in folder"` screenshot toast, `Ctrl+V` path/URL paste, `show_remaining_time` persistence, Screenbox relevance-ranked search); full `cargo metadata` GPL-3.0 audit (306 crates 100% compatible -> `docs/upstream/LICENSE_PROVENANCE.md`); 57/57 tests passing |
| **Stage 11** | Full Visual Review, A/B Perf & Hardening | **Completed** | `fad48da`, `fa41092` | 2 full live visual QA rounds (20 screenshots across dark cinema, bright 4K SMPTE, `Full`/`Reduced`/`Solid` glass, Audio-Only FLAC, `500×290` PiP, Home/Recent/Mini-Player/Search, Settings, Shortcuts, More->Window size); caught & fixed 6 real visual/data defects (Home/modal toast clearance, Shortcuts zero-scroll fit, stale Home Recent duration sync on `SetViewMode`, inset Mini-Player progress hairline, Audio-Only duplicate pill/centering, restrained active bar chips); hardened CWD-safe `libmpv-2.dll` discovery + reversible HKCU roundtrip test (59/59 tests); real 4K `SeekCompleted` latency (`214.63 ms` median / `306.79 ms` p95); interleaved `v0.1.0` vs `v0.2.0` A/B benchmark (`first_frame` `488.79 ms` vs `493.36 ms`, playing 4K hidden-HUD WS `519.11 MB` vs `523.78 MB`, `wv_cpu=0.0 ms`, `dropped=0`) |
| **Stage 12** | Release Candidate & Repo Productization | **Completed** | `12ca6c7` | Bumped workspace to `0.2.0`, added `CHANGELOG.md` & `docs/refinement/RELEASE_NOTES_v0.2.0.md`, productized English `README.md` + updated `USER_GUIDE.md`/`BUILD_AND_REPRODUCE.md`/`FEATURE_MATRIX.md`/`THIRD_PARTY_NOTICES.md`, captured & verified 4 fresh synthetic-media `v0.2.0` screenshots in `docs/screenshots/`, hardened `.github/workflows/ci.yml` (`permissions: contents: read`) and `scripts/package_portable.ps1` (8-file allowlist & zero runtime data leak guard), packaged `Cineveil-0.2.0-windows-x64-portable.zip` (`48.03 MiB`, SHA-256 `d5e768b7...`) + `SHA256SUMS.txt`, verified clean isolated temp launch (`exit=0`, `vo=gpu-next`, `d3d11va`, `dropped=0`, `overlay_hidden=true`), verified git history clean (max blob `283 KiB`, 0 secrets) |
| **Stage 13** | GitHub Publish, CI & Official v0.2.0 Release | **Completed** | `12ca6c7` (`v0.2.0`) | Verified `gh` user `seiya058904`, created public repo `https://github.com/seiya058904/cineveil` with curated topics, pushed full `main` history, remote Windows CI green on first run (`#47637526598`, 5m33s), created immutable annotated tag `v0.2.0` -> `12ca6c7a594685219f5c939ce44f9c648db605e8`, published official GitHub Release `v0.2.0` (`isDraft=false`, `isPrerelease=false`) with portable ZIP + `SHA256SUMS.txt` + GPL-3.0 corresponding source links, re-downloaded & verified all 3 SHA-256 hashes + ZIP extraction + `releases/latest` HTTP 200 |

## Stage 13 Final Release Ledger

- **GitHub Repository**: <https://github.com/seiya058904/cineveil> (`PUBLIC`, default branch `main`, topics: `desktop`, `gplv3`, `media-player`, `mpv`, `portable`, `rust`, `video-player`, `windows`)
- **Official Release (`Latest`)**: <https://github.com/seiya058904/cineveil/releases/tag/v0.2.0> (published `2026-12-06T10:22:54Z`, `isDraft=false`, `isPrerelease=false`)
- **Immutable Release Tag**: `v0.2.0` -> `12ca6c7a594685219f5c939ce44f9c648db605e8` *(post-tag docs closeout commit on `main` does not move `v0.2.0`)*
- **Remote GitHub Actions CI (`v0.2.0` commit `12ca6c7`)**: [Run `#47637526598`](https://github.com/seiya058904/cineveil/actions/runs/47637526598) — **PASS** (`5m33s`, `fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo build --release --bin cineveil-app`)
- **Post-Release Remote Download & SHA-256 Verification**:
  - `Cineveil-0.2.0-windows-x64-portable.zip` (`50,363,718` bytes / `48.03 MiB`): `d5e768b75d0a5086db14310f990a1e2decbdff0a0ec0a6b0ad45fcfa7ad5b141` (**EXACT MATCH**)
  - Extracted `cineveil.exe` (`5,710,848` bytes / `5.45 MiB`): `fe0c39a8f614a95359ebf1b4ee858723614fede3d9a11b1ce2449b71eee6ac41` (**EXACT MATCH**)
  - Extracted `libmpv-2.dll` (`123,031,552` bytes / `117.33 MiB`): `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea` (**EXACT MATCH**)
  - Extracted archive entries (exact 8 clean files): `CHANGELOG.md`, `cineveil.exe`, `libmpv-2.dll`, `LICENSE`, `portable.flag`, `README.md`, `THIRD_PARTY_NOTICES.md`, `USER_GUIDE.md`
  - `https://github.com/seiya058904/cineveil/releases/latest` -> HTTP 200 -> `/releases/tag/v0.2.0`

## Stage 12 Verification Ledger

- **Release Candidate & Documentation**:
  - Workspace version bumped to **`0.2.0`** (`Cargo.toml` + `Cargo.lock`).
  - Authored [CHANGELOG.md](../CHANGELOG.md), productized English [README.md](../README.md), [docs/refinement/RELEASE_NOTES_v0.2.0.md](refinement/RELEASE_NOTES_v0.2.0.md), and refreshed [docs/USER_GUIDE.md](USER_GUIDE.md), [docs/BUILD_AND_REPRODUCE.md](BUILD_AND_REPRODUCE.md), [docs/FEATURE_MATRIX.md](FEATURE_MATRIX.md), and [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).
  - Captured and visually inspected 4 clean 100% synthetic-media `v0.2.0` gallery screenshots in `docs/screenshots/` (`cineveil-player-hud.png`, `cineveil-home-recent.png`, `cineveil-settings.png`, `cineveil-audio-stage.png`); zero copyrighted or reference imagery present.
- **Portable Release Artifact & Isolated Verification (`release-out/`, gitignored)**:
  - `Cineveil-0.2.0-windows-x64-portable.zip`: **`50,363,718` bytes (`48.03 MiB`)**, SHA-256 `d5e768b75d0a5086db14310f990a1e2decbdff0a0ec0a6b0ad45fcfa7ad5b141` (verified exact 8-file allowlist, zero runtime `data/` or log leaks).
  - `cineveil.exe` (`0.2.0` stripped Thin LTO): **`5,710,848` bytes (`5.45 MiB`)**, SHA-256 `fe0c39a8f614a95359ebf1b4ee858723614fede3d9a11b1ce2449b71eee6ac41`.
  - `libmpv-2.dll` (`20261204-git-97f1d50712`): **`123,031,552` bytes (`117.33 MiB`)**, SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`.
  - Clean isolated temp extraction (`%TEMP%\cineveil-clean-verify-89698e8a`, `CINEVEIL_LIBMPV_PATH` unset, no `vendor/`): `exit=0`, `vo=gpu-next`, `hwdec=d3d11va`, `3840x2160`, `dropped=0`, `overlay_hidden=true`, `db=True`, `settings=True`, `webview2_isolated=True`, `thumbs=1`, `stray_wv2_next_to_exe=False`.
- **CI & Repository Hygiene**:
  - `.github/workflows/ci.yml`: minimal `permissions: contents: read`, lean fmt/clippy/test/release-build workflow.
  - Full git history audit: largest blob `283 KiB` (screenshot PNG), **0** secrets/tokens, **0** DLLs/ZIPs/binaries/test-media tracked.

## Stage 11 Verification Ledger

- **2-Round User-Perspective Visual QA (20 Live Screenshots)**:
  - **Round 1** (`scratch/stage11-r1/`, 10 views) caught 6 genuine issues: (1) screenshot toast overlapping Home Search/`Open file`/`Clear history` and modal top-right `×`; (2) Shortcuts modal showing scrollbar at `1280×720`; (3) Audio-Only card repeating `FLAC` in subtitle and not re-centering when HUD hides; (4) Mini-Player `1%` progress sliver clipping into rounded corner radius; (5) returning from Player to Home (`SetViewMode`) not flushing/pushing freshly discovered `duration_ms` to Recent cards; (6) heavy solid-gold active toggle chips crowding `500×290` PiP.
  - **Round 2** (`scratch/stage11-r2/`, 10 composited views over real dark cinema & neon 4K SMPTE frames) verified all 6 fixes pixel-by-pixel across `Full`/`Reduced`/`Solid` glass, Audio-Only `.flac`, `500×290` PiP, expanded `More -> Window size`, zero-scroll Shortcuts modal, Settings modal, and Home Recent (`01:30` badge + inset progress + unobstructed header/toast). Zero remaining visual defects.
- **Adversarial Hardening & Security Audit**:
  - `stage5_stress` (4K HEVC 10-bit): 50× seek storm dispatch `0.002 ms` median (`p95 0.032 ms`), **20× real end-to-end 4K `SeekCompleted` latency** `214.63 ms` median (`min 51.52 ms`, `p95 306.79 ms`, `max 307.36 ms`), corrupt `.srt`/`.ass` PASS, 474-char `\\?\` long path PASS, 20× multi-codec/HDR10/AV1/CJK+Emoji/corrupt cycle (`71.6 ms` median open, `3/3` corrupt recovered), clean teardown `91.83 ms`.
  - Security fix (`crates/cineveil-engine/src/ffi.rs`): Removed untrusted `current_dir()` and bare `"libmpv-2.dll"` fallback lookups to block Windows CWD DLL search-order hijacking, guarded mechanically by `dll_discovery_never_emits_bare_relative_name`.
  - Reversibility test (`crates/cineveil-platform/src/desktop.rs`): `hkcu_file_associations_roundtrip_cleanly_without_leftovers` proves 18/18 extensions register, probe true, unregister cleanly with 0 leftovers, and remain idempotent.
  - Confirmed **0** `Command::new`, **0** `innerHTML`/`eval`, **0** `unsafe` in `cineveil-core`.
- **Interleaved Multi-Round A/B Benchmark (`v0.1.0` preserved binary vs `v0.2.0` RC, `docs/PERFORMANCE_REPORT.md`)**:
  - `N=5` interleaved 4K startup pairs: `init` `275.75 ms` vs `278.51 ms` (`-2.76 ms`), `ui_ready` `527.97 ms` vs `528.22 ms`, `first_frame` `488.79 ms` vs `493.36 ms` (`-4.57 ms`).
  - `N=3` interleaved steady-state pairs: Playing 4K hidden-HUD total WS `519.11 MB` vs `523.78 MB` (`-4.67 MB`), `wv_cpu_delta=0.0 ms`, `dropped=0`, `overlay_hidden=true` (`3/3`); Paused 4K WS `514.18 MB` vs `523.57 MB` (`-9.39 MB`), `wv_cpu_delta=0.0 ms`; Idle Home WS `364.82 MB` vs `377.16 MB` (`-12.34 MB`), `wv_cpu_delta=0.0 ms`.
  - Binary size: `5.45 MiB` (`5,710,848 B`, `+291.5 KiB` vs `v0.1.0`).
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (59/59)

## Stage 10 Verification Ledger

- **Deep Source Audit (`Screenbox@872c85e1`)**:
  - Inspected `PlayerPageViewModel.cs`, `PlayerControlsViewModel.cs`, `PlayerPage.xaml.cs`, `PlayerElementViewModel.cs`, `SeekBarViewModel.cs`, `PlaybackControlService.cs`, `WindowService.cs`, `SubtitleService.cs`, `SearchService.cs`, `DatabaseService.cs`, `SystemMediaTransportControlsService.cs`, and ADRs `0001..0005`.
  - Authored [docs/refinement/UPSTREAM_PARITY.md](refinement/UPSTREAM_PARITY.md) documenting 18 behavior domains with upstream paths/symbols, diffs, user value, test evidence, and explicit dispositions (`Preserve`, `Close Gap`, `Improve`, `Defer`, `Drop`).
- **High-Value Parity Gaps Closed (`cineveil-core`, `cineveil-engine`, `cineveil-app`)**:
  - Aspect-preserving work-area-clamped window size presets (`compute_resized_window_logical` + unit test + `proptest` bounds proof) bound to `Alt+1..4`, `Ctrl+=/−`, and `More -> Window size`.
  - Subtitle & Audio track quick-cycling (`C` / `Shift+C`, `A`) with OSD confirmation (`cycle_subtitle_track_id` / `cycle_audio_track_id` unit-tested).
  - Previous/Next chapter stepping (`[` / `]`, `Ctrl+PageUp/PageDown`, restarting current chapter when `>3s` in) and Previous/Next queue track hotkeys (`Shift+P` / `Shift+N`).
  - `"Fill"` zoom-to-fill aspect mode (`panscan=1.0`, reset to `0.0` on other modes) with OSD confirmation.
  - Serene Audio-Only studio backdrop (`PlayerSnapshot.is_audio_only` + `#audioStageBackdrop`, hidden automatically in PiP/compact heights so center orbs never crowd).
  - `Escape` immediate HUD hide in windowed playback (`ControlsState::force_hide`), `Ctrl+V` validated clipboard path/URL open, persistent `show_remaining_time` toggle, Screenbox relevance-ranked Home search, and `"Show in folder"` Explorer action on saved frame screenshots (`AppNotification::ScreenshotSaved`).
- **GPL-3.0 & Dependency Provenance Audit**:
  - Audited all 306 resolved packages via `cargo metadata --format-version 1`: 4 Cineveil crates (`GPL-3.0-or-later`) + 302 third-party crates (100% permissive/GPL-3.0-compatible); updated [docs/upstream/LICENSE_PROVENANCE.md](upstream/LICENSE_PROVENANCE.md).
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (57/57 incl. new unit & `proptest` invariants)

## Stage 9 Verification Ledger

- **Native Shell & Motion Continuity (`main.rs`, `win32.rs`, `tokens.css`, `styles.css`, `app.js`)**:
  - Replaced synchronous `SW_HIDE` with monotonic event-loop delayed hide (`230 ms` for 220 ms CSS fade-out, `0 ms` when `reduced_motion` enabled), immediately cancelled on any pointer/key/pause/blocker/drop event while preserving `overlay_hidden=true` and `0.0 ms` WebView2 CPU during unobstructed playback.
  - Added 210 ms debounced `VideoClick` vs `VideoDoubleClick` on hidden-HUD `MainHWND`, plus `WM_MOUSEWHEEL` volume adjustment and `WM_RBUTTONUP` overlay wake (`win32.rs` unit-tested).
  - Wired `EngineEvent::SeekCompleted` -> `BackendEvent::SeekCompleted` -> `PlayerController` with generation fencing and pre-seek stale-position suppression (`seek_completed_fences_stale_positions_and_generations` unit test), plus non-throttled UI push on `SeekCompleted` and amber settling thumb indicator.
  - Connected authoritative cumulative seek delta from `ControlsState::compute_relative_seek` to OSD (`format_seek_osd` unit-tested), added asymmetrical iOS HUD reveal/hide timing (`150 ms` reveal / `220 ms` hide), throttled `pointer_moved` IPC (`180 ms` when HUD visible, `0 ms` when hidden), `window.blur` safeguard for hold-Space `2×` boost, smooth toast exit transition, and stopped spinner animations when hidden/reduced-motion.
- **Live Verification on Host (`3840×2160 @ 175% DPI`, RX 7900 XT; other DPI tiers 100%/125%/150%/200% not independently switched on single display)**:
  - 4K HEVC delayed `SW_HIDE` run: `vo=gpu-next`, `hwdec=d3d11va`, `3840×2160`, `dropped=0`, `ui_ipc_pushes=27`, `overlay_hidden=true`, exit `0`.
  - 4K HEVC live transitions (`1280×740` resize -> borderless fullscreen -> restored): `dropped=0`, `first_frame_ms=477.26`, `ui_ipc_pushes=26`, `overlay_hidden=true`, exit `0`.
  - DPI-aware live captures (`s9_01_full_cumulative_osd.png`, `s9_02_full_narrow_420x260.png`, `s9_03_full_solid_reduced_motion.png`): caught & fixed compact-height (`420×260` / PiP) `.osd-pill` colliding with center play orb; verified clean top-center pill alignment after fix.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (53/53)

## Stage 8 Verification Ledger

- **Material Study**: Rendered 3 material proposals (`A: Obsidian Cinema Glass`, `B: Floating Mist Capsule`, `C: Velvet Matte Slate`) over dark and bright SMPTE backgrounds; selected **Obsidian Cinema Glass** for `Full` glass and mapped Direction C to `Solid` fallback (`DEC-0005`).
- **Core & Platform Fixes (`d17c125` + Stage 8C)**:
  - Fixed `PlayerController::clear_queue`, wired `move_queue_item`, `retry_current`, `reset_subtitle_delay`, `reset_audio_delay`, `jump_to_chapter`, live `MpvEngine::set_hwdec`, `is_pointer_over_controls` HUD blocker, `rename_playlist`, `playback_progress` join + dedicated `recent_entries.duration_ms` (keeping `Library` count cleanly at `0` without library folders), reversible HKCU `unregister_user_file_associations`, native Win32 `reveal_in_explorer` (`SHOpenFolderAndSelectItems`, zero `Command::new`), and fixed `open_user_locations` auto-enqueue `origin = None`.
- **Visual System & Accessible Component Library (`b1348c2` + Stage 8C)**:
  - Unified `tokens.css` & `styles.css` with specular rims, protective bottom scrim + timestamp shadows, recessed dark-glass toolbar chips, filled amber active chips, responsive narrow/PiP (`420×260`–`4K`), and Queue drawer HUD reflow.
  - Added `crates/cineveil-app/ui/components.js` (`CvSelect`, `CvSegmented`, `CvSwitch`, `CvSlider`, `PopoverManager`, `ContextMenu`, `TooltipManager`, `FocusTrap`) with zero HTML-string injection; replaced every native `<select>`, `<input type="range">`, `<input type="search">`, and OS `title` tooltip across the app, enforced mechanically by `frontend_contains_zero_generic_html_form_controls`.
  - Refactored `app.js` with dirty-checked rendering (`renderPlaybackTick` vs structural signatures fixing `DEF-P0-04`), 5-tab Settings modal (`Immediate`/`Live / Next file`/`Restart required` badges + `Restore defaults` + reversible associations), categorized Media Info modal + Copy button, Keyboard Shortcuts modal (`?`/`F1`), Open URL validation, custom cinema right-click menus, floating Home Mini-Player dock, Library folder chips/filter/sort, and Playlists rename/confirm-delete.
- **Live Verification (33 Screenshots across 2 Rounds)**:
  - Inspected every page, all 5 Settings tabs + open `CvSelect` dark listbox, all 5 Popovers cleanly anchored above scrubber (including Aspect Ratio grid), right-click context menu, Queue drawer reflow, Open URL / Shortcuts / Media Info modals, floating Mini-Player dock, bright SMPTE 4K composited HUD, `500×290` PiP toolbar, and corrupt-file Error card (zero orb bleed).
  - Caught & fixed 2 real issues between Round 1 and Round 2: `.chip.active-amber:hover` specificity darkening and `upsert_recent_entry` inflating `Library` count via `media_records`.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (51/51)
  - `cargo build --release --bin cineveil-app`: PASS

## Stage 7 Verification Ledger

- **Fresh Baseline (`main@248fcf7`, preserved untouched for Stage 11 A/B)**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (49/49)
  - `cineveil.exe`: `5,412,352` bytes (`5.16 MiB`); `Cineveil-0.1.0-windows-x64-portable.zip`: `50,293,117` bytes (`47.96 MiB`).
  - Fresh 5-round 4K HEVC 10-bit benchmark: init median `278.82 ms` (`p95 402.50 ms`), first frame median `493.53 ms` (`p95 636.42 ms`), playing hidden-HUD total WS `526.23 MB` (`wv_cpu=0.0 ms`, `dropped=0`).
- **Live Audit Evidence & Deliverables**:
  - 14 live `PrintWindow` + `libmpv` composited screenshots inspected in scratch (`stage7-v010-audit/`), alongside `cinematic-reference.png`, Screenbox `872c85e1` screenshots/code, Apple HIG, and IINA patterns.
  - Full control-by-control inventory: [docs/refinement/UI_INVENTORY.md](refinement/UI_INVENTORY.md).
  - Prioritized defect register (9 P0, 6 P1, 4 P2) & Stage 8–13 acceptance gates: [docs/refinement/DEFECTS_AND_ACCEPTANCE.md](refinement/DEFECTS_AND_ACCEPTANCE.md).

## Stage 6 Verification Ledger

- **Portable Distribution (`release-out/`, gitignored)**:
  - Archive: `Cineveil-0.1.0-windows-x64-portable.zip` (**47.96 MiB**), SHA-256: `8b450c8bfb4ad1a5b7278f76591fdcb18424dc4ddf71c253b200e445be6113a1`
  - `cineveil.exe` (stripped Thin LTO, `windows_subsystem = "windows"`): SHA-256 `a2307d597473e0226d1eedc9af6f829d034e21e3b113d191d00eb92f007c5f7b`
  - `libmpv-2.dll` (`20261204-git-97f1d50712`): SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`
- **Clean-Environment Isolated Launch Test**:
  - Extracted ZIP to fresh `%TEMP%\cineveil-clean-verify-*` outside repo with `CINEVEIL_LIBMPV_PATH` unset and no `vendor/`.
  - Played 4K HEVC 10-bit clip: `exit=0`, `vo=gpu-next`, `hwdec=d3d11va`, `3840x2160`, `dropped=0`, `overlay_hidden=true`.
  - Verified isolated portable data hygiene: `data/cineveil.db=True`, `data/settings.json=True`, `data/webview2=True`, `data/thumbs=1`, `stray_wv2_next_to_exe=False`.
- **Documentation, Licensing & CI**:
  - English [README.md](../README.md), [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md), [docs/USER_GUIDE.md](USER_GUIDE.md), [docs/BUILD_AND_REPRODUCE.md](BUILD_AND_REPRODUCE.md), [docs/FEATURE_MATRIX.md](FEATURE_MATRIX.md), [docs/PERFORMANCE_REPORT.md](PERFORMANCE_REPORT.md), `.github/workflows/ci.yml`.
  - Real Cineveil synthetic-media screenshots verified in `docs/screenshots/` (`cineveil-player-hud.png`, `cineveil-home-recent.png`, `cineveil-settings.png`); zero reference or copyrighted imagery shipped.
- **Final Workspace Checks**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (49/49)
  - Clean `git status`: zero binaries, DLLs, ZIPs, logs, or test media tracked.

## Stage 5 Verification Ledger

- **Performance Benchmarks & Optimizations (`docs/PERFORMANCE_REPORT.md`)**:
  - Release binary (`--release`, Thin LTO, stripped): **5.16 MiB** (`5,412,352` bytes).
  - 5-round 4K HEVC 10-bit startup (`scripts/bench_cineveil.ps1`): init **271.41 ms** median (`p95 277.70 ms`), 4K first GPU frame **487.81 ms** median (`p95 491.53 ms`), Idle Home UI ready **308.96 ms**.
  - Before/After measured improvements:
    - 4K HEVC 10-bit playback (HUD hidden, 4.2s): `msedgewebview2.exe` CPU delta **`46.8 ms -> 0.0 ms`** (`-100%`), total process-tree Working Set **`549.83 MB -> 525.23 MB`** (`-24.60 MB`), `0` dropped frames.
    - Paused 4K HEVC: total Working Set **`574.39 MB -> 522.86 MB`** (`-51.53 MB`).
    - Idle Home: `msedgewebview2.exe` CPU delta **`15.6 ms -> 0.0 ms`**, `cineveil-app.exe` Working Set **`43.44 MB -> 39.61 MB`**.
  - Caught & resolved real event-loop timer starvation bug during benchmarking by computing fixed absolute monotonic deadlines (`ControlsState::next_auto_hide_deadline_ms`) in `Event::MainEventsCleared`.
- **Adversarial Stress & Security Audit (`stage5_stress` + `cargo test --workspace`)**:
  - 50× rapid seek storm (4K HEVC): median **0.002 ms**, p95 **0.024 ms** async dispatch, stayed `Playing`.
  - 20× multi-codec + HDR10 + AV1 + CJK/Emoji + corrupt cycle: median open **69.8 ms** (p95 **122.9 ms**), 3/3 corrupt files cleanly recovered, teardown **94.39 ms**.
  - Corrupt `.srt`/`.ass` injection: PASS; Windows **474-char** `\\?\` extended long path playback: PASS.
  - Static security guards (`cargo test` enforces zero `innerHTML`/`eval`/`fetch`/remote asset URLs), **0** `Command::new` calls, **0** `unsafe` in `cineveil-core`.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (49/49)

## Stage 4 Verification Ledger

- **Delivered Daily Workflows**:
  - Bounded on-disk LRU thumbnail cache (`crates/cineveil-core/src/thumbnails.rs`: 64 MiB / 256 files, atomic staging commit, strict 16-char lowercase hex key validator blocking path traversal) + lazy GPU frame snapshot via `libmpv` (zero external FFmpeg runtime dependency) + `/thumb/<key>.jpg` same-origin protocol serving real video posters onto Home Recent/Library cards.
  - Caught & fixed live WebView2 custom-scheme bug during visual verification: absolute `cineveil://localhost/thumb/...` failed to load on Windows WebView2; switching to same-origin `/thumb/{key}.jpg` + `onerror` graceful fallback rendered crisp live JPEG posters immediately (verified visually on `home_thumbs_v2_view.png`).
  - Single-file neighboring folder auto-enqueue (`open_user_locations` -> `discover_neighboring_media` + Settings toggle), original programmatic 48×48 RGBA Cineveil titlebar/taskbar icon, incremental library pagination (`120` items/page), Recent duration persistence (`controller.rs`), per-user `HKCU` file associations, native Win32 dialogs (`GetOpenFileNameW`, `SHBrowseForFolderW` with `CoTaskMemFree`), `WM_APPCOMMAND` hardware media keys, `WM_POWERBROADCAST` suspend pause/flush, `WM_DISPLAYCHANGE` resync, Always-on-Top PiP, and explicit parity/deferred scope matrix (`docs/FEATURE_MATRIX.md`).
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (47/47: `cineveil-core` 43, `cineveil-platform` 3, `cineveil-engine` live `libmpv` 1)
  - Standalone crate check `cargo test -p cineveil-platform`: PASS (caught & added explicit `Win32_Security` feature in `Cargo.toml`)

## Stage 3 Verification Ledger

- **Visual Design & Identity**:
  - Original Cineveil brand mark ([assets/cineveil-icon.svg](../assets/cineveil-icon.svg)) and cool slate-teal near-black palette (`#0d1216` / `#1a2228` / `#13191e`) with singular warm amber (`#f3c43c`) active accent; zero macOS chrome, zero SaaS clutter, zero third-party network assets.
  - Low-cost glass fallbacks (`full` / `reduced` / `solid`) + OS & app `reduced-motion` support + `color-scheme: dark` custom scrollbars & cinema pill toggle switches.
  - Complete views implemented and wired over typed JSON IPC (`crates/cineveil-app/src/ipc.rs`): Home (Recent / Library / Playlists / Search / Empty state), Immersive Player HUD (3 center glass orbs, floating scrubber with chapter ticks & hover tooltip, low-density bottom toolbar, volume/speed/subtitles+delay/audio+delay/more popovers, OSD & resume/error toasts), slide-over Queue drawer, Media Info modal, Settings modal, Open URL modal, Save Playlist modal.
- **Live Real-App Verification on Host (Windows 11, 3840×2160 @ 175% DPI, RX 7900 XT)**:
  - Captured and visually inspected real `cineveil-app.exe` renders across all 8 states:
    1. `home_empty` — clean empty screening-room stage, zero clipping.
    2. `player_cinema` (`cineveil_ambient_cinema_1080p.mp4`) — `vo=gpu-next hwdec=d3d11va 1920x1080 dropped=0`, >82% uncluttered video canvas, crisp 3-orb cluster & floating scrubber.
    3. `player_4k_subs` (`sample_multitrack_4k_hevc.mkv`) — `vo=gpu-next hwdec=d3d11va 3840x2160 dropped=0`, live Chinese ASS subtitle rendering, warm-amber active CC chip, visible chapter tick marks at 33% & 66%.
    4. `queue_drawer` — single-row action tools (`Shuffle | Repeat Off | Add | Save | Clear`), active item highlight, top bar cleanly fades out with zero overlap.
    5. `media_info` — real `libmpv` telemetry (`gpu-next`, `d3d11va`, HEVC 3840×2160, 0 dropped frames). **Real bug caught & fixed during live capture**: `case "telemetry"` called `openMediaInfoModal()`, re-emitting `request_telemetry` in an infinite IPC loop; split into pure `renderMediaInfoModal()`.
    6. `settings` — custom dark scrollbar + warm-amber pill toggle switches verified after removing inline JS checkbox sizing override.
    7. `home_recent` — clean `parent · EXT` metadata subtitle + tooltip + duration badge + resume progress bar.
    8. `transitions` — live resize (`1280×740`) -> borderless fullscreen -> restored on 4K HEVC 10-bit with `dropped=0`, exit code 0.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (41/41)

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
