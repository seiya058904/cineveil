# Changelog

All notable changes to **Cineveil** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Cineveil adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [0.3.0] — 2026-12-15

Deep performance, reliability, and screening-room polish release advancing from `v0.2.0`.

### Performance & Resource Efficiency
- **41% Faster 4K First Video Frame (`511.60 ms` -> `302.23 ms` warm median; `593.59 ms` -> `329.11 ms` cold)**:
  - Overlapped `MpvEngine::start` and initial media open ahead of `WebViewBuilder::build` (native `libmpv` `VideoReconfig` callback now arrives at **`158.42 ms`** median), and enabled persistent on-disk `gpu-shader-cache-dir` under `./data/shader-cache`.
  - Deferred Home data hydration when launching straight into playback, cutting warm `ui_ready_ms` by **23.2%** (`416.06 ms` -> **`319.52 ms`**).
- **17.2% Smaller Stripped Binary (`5.45 MiB` -> `4.51 MiB`)**:
  - Removed `regex` from release dependencies, replacing external subtitle matching with a zero-dependency Unicode case-folded ordered-token matcher in `cineveil-core`.
- **98.7% Smaller Video Poster Cache (`677 KB` -> `9 KB` on 4K)**:
  - Replaced blocking full-resolution synchronous thumbnail capture on startup with deferred `screenshot_to_file_async` + an off-thread System32 `gdiplus.dll` (`LOAD_LIBRARY_SEARCH_SYSTEM32`) 480px bicubic JPEG downscaler, shrinking 4K thumbnails ~75× on disk and ~64× in decoded WebView2 RGBA memory.
- **Event-Driven Engine Loop & 3.5× Faster Real 4K Seek Completion (`214.63 ms` -> `61.23 ms` median)**:
  - Switched `libmpv` event pumping to infinite-wait `wait_event(-1.0)` with zero-allocation `*_cstr` property queries and non-blocking `command_async("quit")` + `wakeup()` shutdown.
  - Added compact `RustToUi::Tick` payloads, single-buffer JS IPC formatting, and `renderTickOnly()` fast path with cached scrubber/slider geometry and memoized volume SVG updates.
- **Pooled SQLite WAL & Zero-Syscall Library Scanning**:
  - Replaced per-operation SQLite opens with a persistent `Arc<Mutex<Connection>>` WAL connection, `prepare_cached`, 3 targeted indexes, a single-JOIN `list_playlists` query, `DirEntry::file_type()` scanning, and set-backed thumbnail pruning.
- **Steady-State Memory & 20.25-Minute Soak Verified**:
  - Reduced 4K playing hidden-HUD total process-tree Working Set by **`-30.55 MB`** (`556.47` -> `525.92 MB`) and Private Bytes by **`-54.90 MB`** (`829.24` -> `774.34 MB`), with `0` dropped frames.
  - Passed a **20m 15.5s (`1,215.51 s`)** continuous 4K HEVC 10-bit dual-file soak test with 10 periodic seek/pause/volume/fullscreen interaction cycles: **`0` dropped frames**, **zero handle leak** (`6,144` -> `6,197`), bounded memory (`wv_priv` `-18.5 MB` net), `0.038%` avg hidden-HUD WebView2 CPU across `900 s` of quiet windows, and clean `0 B` WAL exit.

### Reliability & Hardening
- **Fixed EOF Auto-Advance Paused Race**: Set `keep-open-pause=no` (preserving last-frame hold on EOF without mutating global `pause=yes`), guarded `!start_paused` opens, and synchronized `PlaybackState::Ended` backward-seek / track-repeat transitions so seeking past EOF or advancing queues never opens the next item stuck paused at `00:00`.
- **SQLite Power-Loss Durability & Clean WAL Truncation**: Wrapped durable user playlist mutations (`save_playlist`, `delete_playlist`, `rename_playlist`) in `PRAGMA synchronous=FULL` (restoring `NORMAL` for rebuildable caches), added `PRAGMA wal_checkpoint(TRUNCATE)` on graceful exit and system suspend, hardened startup corruption detection with a non-indexed probe, and fixed shared Video/Music library folder `UNIQUE(path, media_type)` schema upgrades.
- **Strict Generation & Async Thumbnail Fencing**: Introduced `EntryGenTracker` in `cineveil-engine` to fence fast-failing unrecorded entries, speculative `StartFile` races, and orphan `EndFile` events; fenced `VideoReconfig` and async thumbnail `CommandReply` commits by `SessionGeneration` + active location with guaranteed `.tmp.jpg` cleanup on mismatch, error, or exit.
- **Hidden-HUD Native Input Parity & Safety**: Added full native `main_hwnd` keyboard shortcut handling (including Space press-and-hold `2×`/`4×` boost) when the WebView2 HUD is hidden, guarded `Win` key OS Snap shortcuts (`mods.super_key()`), prevented stray unmatched `Space` key-up toggles, reset modifier/key state on `Focused(false)`, batched multi-file drag-and-drop into one queue, and eliminated hidden-HUD double-click HUD flash.

### Visual & Interaction Polish
- **Fixed Stationary-Cursor Auto-Hide**: Enforced a `>= 2 px` pointer delta threshold on native `WM_MOUSEMOVE` so synthetic Win32 mouse-move messages after `SW_HIDE` or window sync never prematurely wake the HUD.
- **Screening-Room Visual Refinements**: Extended the Audio-Only Studio Stage backdrop seamlessly edge-to-edge (eliminating top/bottom black seams), eliminated scrolling/clipping in **Settings → Appearance**, aligned chapter ticks flush to the scrubber track and right-side timestamps optically, cleared toasts when the Queue drawer is open, made Media Info values selectable, preserved `FocusTrap` return targets, fixed library search relevance ordering, and removed expensive per-tile `backdrop-filter` layers.

---

## [0.2.0] — 2026-12-06

Flagship visual, motion, ergonomics, and security refinement release advancing from the verified `v0.1.0` baseline.

### Added
- **Obsidian Cinema Glass Design System (`tokens.css`, `styles.css`, `components.js`)**:
  - Unified dark screening-room tokens with specular rim highlights, protective graduated bottom scrim, and three user-selectable material modes (`Full` cinema glass, `Reduced` translucency, `Solid` zero-alpha slate) plus `prefers-contrast: more` support.
  - Zero-dependency accessible custom UI component library (`CvSelect`, `CvSegmented`, `CvSwitch`, `CvSlider`, `PopoverManager`, `ContextMenu`, `TooltipManager`, `FocusTrap`) — completely eliminating raw OS `<select>`, `<input type="range">`, `<input type="search">`, and generic `title` tooltips, enforced mechanically by unit tests.
- **5-Tab Settings, Shortcuts & Cinema Menus**:
  - Categorized **Settings** (`Appearance`, `Playback`, `Subtitles & Audio`, `Video Engine`, `System`) exposing every `AppSettings` control with `Immediate` / `Live` / `Restart required` badges, live `hwdec` switching, `Restore defaults`, and reversible per-user `HKCU` file associations (`Register` / `Unregister`).
  - Zero-scroll **Keyboard Shortcuts** cheat-sheet modal (`?` / `F1`), categorized **Media Information** modal (`I`) with one-click copy, custom dark right-click **Context Menus**, and an elevated floating **Home Mini-Player Dock** with inset progress hairline.
- **High-Value Playback Ergonomics (Audited against Screenbox `872c85e1`)**:
  - Aspect-preserving, monitor work-area-clamped **Window Size Presets** (`Alt+1` 50%, `Alt+2` 100%, `Alt+3` 150%, `Alt+4` Fit, `Ctrl+−` / `Ctrl+=` ±10%, plus `More → Window size`).
  - Quick track & chapter navigation: `C` / `Shift+C` subtitle cycling, `A` audio cycling, `[` / `]` and `Ctrl+PageUp/PageDown` chapter stepping (restarting current chapter if `>3s` in), `Shift+P` / `Shift+N` queue track stepping, and `"Fill"` zoom-to-fill aspect mode (`panscan=1.0`).
  - Serene **Audio-Only Studio Stage** for `.flac` / `.mp3` / `.wav` / `.opus` / `.m4a` playback that smoothly centers when the HUD hides.
  - `"Show in folder"` native Explorer reveal button (`SHOpenFolderAndSelectItems`) on saved frame screenshots (`S`), `Ctrl+V` validated clipboard path/stream URL open, `Escape` immediate HUD hide in windowed playback, persistent remaining/total time readout preference, and relevance-ranked Home search.

### Changed
- **Interruptible iOS-Calibrated Motion & Hidden-HUD Responsiveness**:
  - Replaced abrupt synchronous `SW_HIDE` with a monotonic 230 ms delayed hide synchronized to the 220 ms CSS fade-out (`0 ms` in `Reduce Motion`) and cancelled immediately on any wake input, while preserving `overlay_hidden = true` and `0.0 ms` WebView2 CPU overhead during playback.
  - Added 210 ms debounced single-click play/pause vs double-click fullscreen, mouse-wheel volume, and right-click wake directly on the hidden-HUD video surface.
  - Wired generation-fenced `EngineEvent::SeekCompleted` end-to-end to eliminate pre-seek scrubber snap-back, connected authoritative cumulative seek OSD deltas, and split fast 120 ms playback ticks from dirty-checked structural DOM updates.
- **Visual & Responsive Polish**:
  - Dynamically anchored all player popovers above the scrubber with viewport edge clamping; cleanly reflowed player HUD when the Queue drawer opens; restrained active toolbar chips to luminous warm-amber glass; optimized compact `420×260` & `500×290` PiP layouts; and ensured toasts automatically clear the Home header, Mini-Player dock, and open modals.
- **Measured Performance Improvements (`v0.1.0` -> `v0.2.0` Interleaved A/B on 4K HEVC 10-bit)**:
  - 4K first GPU frame median **`488.79 ms`** (`-4.57 ms` vs `v0.1.0`); playing 4K hidden-HUD total process-tree Working Set **`519.11 MB`** (`-4.67 MB`); paused 4K Working Set **`514.18 MB`** (`-9.39 MB`); idle Home Working Set **`364.82 MB`** (`-12.34 MB`), all with **`0` dropped frames** and **`0.0 ms`** WebView2 CPU delta.

### Fixed
- Fixed `Clear` in Play Queue leaving items queued instead of clearing `PlayQueue`.
- Fixed Recent cards missing `duration_ms` / resume bars when returning from Player to Home (`SetViewMode` now flushes progress and refreshes Home collections) and fixed auto-enqueued neighboring single files recording folder origins into Recent history.
- Fixed center play orbs bleeding behind the corrupt-media error card, Space-hold `2×` boost sticking on `window.blur`, and `Library` item count inflating from Recent-only playback.
- Fixed Windows CWD DLL search-order hijacking risk by removing untrusted `current_dir()` and bare `"libmpv-2.dll"` fallbacks in `cineveil-engine` (mechanically guarded by unit test).

---

## [0.1.0] — 2026-12-06

Initial verified Windows x64 portable release.

### Added
- Native Win32 (`tao`) + `libmpv` (`vo=gpu-next`, `d3d11va`) video playback with DirectComposition owned WebView2 HUD (`cineveil://`).
- Engine-agnostic zero-`unsafe` `cineveil-core` implementing playback state, Play Queue (seeded Fisher-Yates shuffle, Repeat `Off`/`List`/`One`), chapter sanitization, subtitle auto-discovery, M3U/M3U8 expansion, LRU resume tracking, SQLite WAL persistence with row-by-row corruption salvage, and bounded on-disk LRU thumbnail cache (`64 MiB` / `256` files).
- Self-contained Windows x64 Portable Mode (`portable.flag`), hardware media keys (`WM_APPCOMMAND`), sleep/suspend auto-pause & flush, display keep-awake, drag-and-drop media/subtitles, and reproducible build/benchmark/packaging scripts.
