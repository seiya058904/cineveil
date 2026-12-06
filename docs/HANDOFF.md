# Cineveil Session Handoff

## Current Snapshot

- **Branch**: `main`
- **Last Verified Commit**: *(initial Stage 0 commit pending immediately)*
- **Current Stage**: Stage 0 complete -> entering **Stage 1 (Technical Feasibility & Native Playback/Rendering Prototype)**
- **Uncommitted Changes**: Stage 0 docs (`docs/upstream/*`, `docs/PROGRESS.md`, `docs/HANDOFF.md`, `docs/DECISIONS.md`, `LICENSE`, `.gitignore`).

## Key Verified Findings & Architectural Decisions

1. **Product Identity**: **Cineveil**, GPL-3.0-or-later, Windows 11 x64 desktop-first, offline-only, zero telemetry, zero background services.
2. **Visual Direction**: Anchored directly to `cinematic-reference.png` (kept strictly outside git/artifacts): teal-charcoal near-black shell (`#182026`–`#1f2830`), video occupying >80% of the window, centered 3-button circular frosted-glass transport controls (`-10s`, `Play/Pause`, `+10s`) auto-hiding cleanly during playback, slim floating timeline scrubber with tabular timestamps (`02:15` / `-09:59`), low-density bottom toolbar with centered title and restrained warm-amber active subtitle indicator, standard Windows caption/Snap/keyboard ergonomics (no macOS traffic lights), low-cost glass fallback, and HDR-safe overlay policy.
3. **Host Environment (Verified)**: Windows 11 Build 22631 x64, AMD Ryzen 7 9700X, AMD Radeon RX 7900 XT (4K 160Hz), Rust 1.100.0 MSVC, Node 24.15, FFmpeg 9.0, WebView2 150.0.4078.65, VS 2022 BuildTools. No `.NET SDK` installed.
4. **Rust Anything Audit (Verified)**: `rust-anything v5.1.1` built in isolated scratch dir. Static `analyze` succeeded on Screenbox (382 files / 29,927 LOC). Dynamic C# `record`/`diff` is blocked by missing `dotnet`, Screenbox's `net11.0-windows10.0.26100.0` UWP/WinRT target, and `public static`-only C# bridging. Fallback: frozen upstream test vectors + Rust differential & `proptest` suites for all pure-logic contracts.

## Next Exact Actions (Stage 1)

1. Commit Stage 0 deliverables (`docs: distill upstream architecture and behavioral contracts`).
2. Benchmark and prototype the hardest link first: **native video decoding & Windows GPU rendering + overlay integration**.
   - Evaluate `libmpv` (`libmpv-2.dll`, `vo=gpu-next`/`vo=gpu` + `gpu-api=d3d11` + `hwdec=d3d11va/auto-safe`) vs `LibVLC` vs `GStreamer` on Windows x64 (size, HDR/10-bit/SDR color accuracy, subtitle rendering, hardware decode, Rust FFI ergonomics, portable DLL packaging).
   - Prototype **native Win32 child HWND / DirectComposition video surface + transparent WebView2 (Tauri 2) OR native Rust UI overlay** and verify:
     - Zero frame copying over IPC/JSON/Base64 (pure GPU surface!)
     - Clean overlay z-order, hit-testing, resize without flicker, DPI scaling (100%–175%+), fullscreen transitions, and cursor auto-hide.
   - Generate real synthetic media test suite via local `ffmpeg 9.0` (H.264 1080p, HEVC 4K 10-bit, AV1 1080p/4K, HDR10 PQ 10-bit, multi-audio MKV, ASS + SRT subtitles, chapters) and verify real playback, seeking, pause/resume, rapid switching, and HDR/SDR behavior.
3. Record ADR-0001 (Media Engine & Rendering Architecture) in `docs/DECISIONS.md` and pass Stage 1 gate (`feat: validate native playback and rendering architecture`).

## Known Risks / Open Questions to Validate in Stage 1

- **WebView2 transparency + native child HWND vs libmpv embedded/background HWND z-order on Windows 11**: On Windows, a WebView2 controller sits in DirectComposition; placing a Win32 child HWND *behind* a transparent WebView2 requires careful HWND layering (e.g., parent window hosting libmpv child HWND at bottom + layered/DirectComposition transparent WebView2 overlay, OR Tauri 2 window with transparent WebView2 over sibling/child HWND, OR pure native Rust `wgpu`/`egui`/`iced`/`gpui`/DirectComposition shell). Stage 1 MUST empirically prototype and verify actual rendering, click-through/hit-test, resize smoothness, fullscreen, and HDR before committing to a UI stack!
- **Display HDR status**: Check whether the local RX 7900 XT display has Windows HDR enabled or SDR-only, and honestly report what HDR paths are verified vs tone-mapped to SDR.

## Acceptance Criteria for Stage 1 Gate

- Real H.264 / HEVC / AV1 (4K) + MKV/MP4 + subtitles play smoothly via native GPU rendering (zero IPC frame copies).
- Controls overlay renders crisply over live video with working hit-testing, window resize, DPI scaling, and fullscreen toggle.
- Failures & fallbacks documented; ADR recorded with measured baseline metrics.
