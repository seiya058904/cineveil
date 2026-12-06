# Cineveil Architecture Decision Log

## DEC-0001: Project Identity, License & Offline-First Policy
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Name the product **Cineveil**, license under **GPL-3.0-or-later**, ship as an offline-first Windows x64 portable desktop application with zero accounts, zero telemetry (dropping Screenbox's Sentry integration), and zero background services.
- **Rationale**: Ensures full legal compatibility with Screenbox (GPL-3.0) behavioral derivations and GPL/LGPL native media engines (`libmpv`/FFmpeg/`LibVLC`), while satisfying TASK.md's independent identity and privacy requirements.

## DEC-0002: Migration Verification Strategy (Rust Anything + Differential Oracle Harness)
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Use `rust-anything v5.1.1` (built in an isolated scratch directory, never installed globally or shipped) for static C# archaeology (`analyze --lang csharp`), and verify behavioral equivalence for pure-logic modules using frozen upstream oracle test vectors (sourced directly from Screenbox `872c85e1` + `Screenbox.Core.Tests`) combined with Rust differential tests and `proptest` property suites.
- **Rationale**: Empirically verified via `rust-anything doctor` and `src/harness_csharp.rs` that dynamic C# `record`/`diff` cannot execute on Screenbox because (1) `.NET SDK` is not installed, (2) Screenbox targets UWP `net11.0-windows10.0.26100.0` with WinRT/LibVLCSharp.UWP, and (3) `rust-anything` C# bridging only supports `public static` methods.

## DEC-0003: Separate Cineveil SQLite Database (`cineveil.db`) with Cache/Durable Boundary
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Inherit Screenbox ADR-0001's separation of rebuildable caches (`library_folders`, `media_records`, `playback_progress`, `recent_entries`) from durable user data (`playlists`, `playlist_items`) in a fresh `cineveil.db` (WAL mode, `foreign_keys=ON`, `PRAGMA user_version` migrations, strict `SQLITE_CORRUPT`/`SQLITE_NOTADB` quarantine + row-by-row salvage). Omit Screenbox's legacy `.bin`/UWP JSON migration code.
- **Rationale**: Protects user playlists from schema drift and transient locks while keeping persistence clean for a brand-new desktop product.

## DEC-0004: Native Playback & DirectComposition Owned Overlay Architecture
- **Date**: 2026-12-06
- **Stage**: Stage 1
- **Status**: Accepted (Empirically Verified — see `docs/STAGE1_PROTOTYPE_REPORT.md`)
- **Decision**:
  1. **Media Engine**: Use dynamically loaded **`libmpv-2.dll`** (`vo=gpu-next`, `gpu-api=d3d11`, `hwdec=auto-safe`, automatic fallback to `vo=gpu`) via a narrow `unsafe`-isolated `cineveil-engine::ffi` boundary with monotonic `SessionGeneration` fencing. Zero video frames ever cross IPC/JSON/Base64.
  2. **Windowing & Overlay Composition**: Use a native Win32 **`MainHWND`** (`tao` + `windows-sys` DWM dark chrome + rounded corners + native Windows 11 Snap/resize) hosting `libmpv`'s DXGI Flip-Model swapchain directly, paired with a synchronized **owned transparent DirectComposition `wry` WebView2 overlay** (`with_owner_window`, `with_transparent(true)`, `with_no_redirection_bitmap(true)`, `with_undecorated_shadow(false)`, `with_skip_taskbar(true)`).
  3. **Immersive Playback & HDR Safety**: When controls auto-hide during playback, hide the overlay window so `libmpv`'s DXGI swapchain presents unobstructed with zero overlay GPU cost and zero HDR color conversion interference.
- **Rejected Alternatives**:
  - Single-HWND `WS_CHILD` WebView2 over `VideoChildHost`: empirically failed due to Win32 child-HWND airspace opaque white backdrop clipping.
  - `mpv_render_context` OpenGL FBO + native GL UI: loses `vo=gpu-next`/`libplacebo` D3D11 HDR swapchain and degrades Windows AMD/Intel OpenGL efficiency.
  - Full Tauri 2 macro/bundler wrapper: restricts low-level Win32 owned-overlay synchronization while using the exact same `tao` + `wry` crates underneath.

## DEC-0005: v0.2.0 Flagship Refinement Architecture & Material Honesty
- **Date**: 2026-12-06
- **Stage**: Stage 7
- **Status**: Accepted
- **Decision**:
  1. Target **`v0.2.0`** as the flagship refinement release (advancing from verified local baseline `v0.1.0` at `248fcf7`).
  2. Preserve the proven Rust core + `libmpv` (`vo=gpu-next`/`d3d11va`) + owned transparent DirectComposition WebView2 architecture (`DEC-0004`). Because the owned WebView2 overlay cannot natively sample cross-HWND DXGI swapchain video pixels for live `backdrop-filter` refraction without prohibitive GPU-to-CPU frame readback, Cineveil will **never** read back video frames or fake real-time refraction; instead, Stage 8 uses principled multi-layer smoked-slate translucent materials, top-edge specular rim highlights, protective luminance scrims, ambient depth shadows, and `Full` / `Reduced` / `Solid` + `prefers-contrast: more` tiers.
  3. Replace **all** generic browser form controls (`<select>`, `<input type="range">`, `<input type="search">`) with custom zero-dependency accessible Cineveil components (`CvSelect`, `CvSegmented`, `CvSlider`, `CvSwitch`, `CvSearchBox`, `PopoverManager`, custom dark context menus & tooltips) while keeping native Windows file/folder dialogs (`GetOpenFileNameW`, `SHBrowseForFolderW`) and native Win32 caption/Snap chrome untouched.
- **Rationale**: Eliminates the exact visual roughness identified in `v0.1.0` user feedback while maintaining zero external JS frameworks, `0.0ms` hidden-HUD WebView2 CPU overhead, and full keyboard/ARIA accessibility.

