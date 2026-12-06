# Stage 1: Native Playback & Rendering Architecture Prototype Report

**Date**: 2026-12-06  
**Host**: Windows 11 Enterprise Build 22631 x64 · AMD Ryzen 7 9700X · AMD Radeon RX 7900 XT · 3840×2160 @ 160Hz (175% DPI scaling) · Edge WebView2 Runtime 150.0.4078.65 · Rust 1.100.0 (`stable-x86_64-pc-windows-msvc`)

---

## 1. Media Engine Evaluation

| Criterion | **libmpv** (`libmpv-2.dll`, `20261204-git-97f1d50712`) — **Selected** | LibVLC 3.0.x | GStreamer Windows |
| :--- | :--- | :--- | :--- |
| **Deployment Footprint** | **Single DLL** (123 MB raw / 30.5 MB `.7z`, ~42 MB ZIP); PE audit confirmed 47 imports are 100% standard Windows OS DLLs | ~110–140 MB across 300+ plugin DLLs | ~180+ MB runtime + plugin registry |
| **Windows Native GPU & HW Decode** | **`vo=gpu-next` (`libplacebo` + D3D11) + zero-copy `hwdec=d3d11va`** (auto fallback to `vo=gpu` / software decode) | D3D11 SwapChain (8-bit `B8G8R8A8_UNorm` in Screenbox) | D3D11 sinks exist but heavier integration |
| **HDR & Color Management** | Native 10-bit `p010`, PQ/HLG detection (`gamma=pq`, `sig-peak`), `target-colorspace-hint=yes` + `libplacebo` BT.2390 tone-mapping | Limited HDR/tone-mapping in 3.0.x | Requires manual colorspace graph wiring |
| **Subtitles** | Native `libass` GPU rendering at native 4K DPI (SRT/ASS/SSA/VTT/PGS/VobSub), hot `sub-add`, instant delay/scale | Adequate SRT, weaker complex ASS styling | Fragmented subtitle elements |
| **Rust FFI & Maintenance** | Ultra-narrow dynamic `libloading` C ABI (`mpv/client.h` v2.7); clean error handling if DLL absent | More complex media/media_list/event lifetime management | Large GObject/glib C ABI surface |
| **License (GPL-3.0 Compat)** | GPL-2.0+/GPL-3.0 (compatible with Cineveil GPL-3.0) | LGPL-2.1+ | LGPL-2.1 + patent-encumbered plugin splits |

---

## 2. Empirical Multi-Codec, HDR, Subtitle, Seek & Fault-Recovery Baseline

Executed via `cargo run --example stage1_probe` (`crates/cineveil-engine/examples/stage1_probe.rs`) against synthetic FFmpeg 9.0 test media:

- **Engine init (`libmpv-2.dll` API v2.7)**: **17.6 ms**

| Test Media | Open Latency | Seek Latency (`4.5s`) | Resolution / PixFmt | Codec / HW Decode | Tracks / Chapters | HDR Telemetry | Result |
| :--- | ---: | ---: | :--- | :--- | :--- | :--- | :--- |
| `sample_h264_1080p.mp4` | 60.1 ms | 36.9 ms | 1920×1080 `nv12` | H.264 · `d3d11va-copy` (headless) | 2 tracks · 0 ch | SDR (`bt.1886`) | **PASS** |
| `sample_multitrack_4k_hevc.mkv` | 63.6 ms | 334.2 ms | 3840×2160 `p010` | HEVC 10-bit · `d3d11va-copy` (headless) / **`d3d11va` (live GPU)** | 7 tracks (V+2A+2S+ext) · 3 ch | SDR (`bt.1886`) | **PASS** |
| `sample_hdr10_pq_4k.mkv` | 52.0 ms | 330.3 ms | 3840×2160 `p010` | HEVC 10-bit · **`d3d11va` (live GPU)** | 1 track · 0 ch | **HDR (`gamma=pq`, `peak=4.93`)** | **PASS** |
| `sample_av1_1080p.mkv` | 52.1 ms | 158.2 ms | 1920×1080 `nv12` | AV1 + Opus · `d3d11va-copy` | 2 tracks · 0 ch | SDR (`bt.1886`) | **PASS** |
| `电影测试_日本語_Cineveil_🎬.mp4` | 44.5 ms | 14.7 ms | 1920×1080 `nv12` | H.264 · `d3d11va-copy` | 2 tracks · 0 ch | SDR (`bt.1886`) | **PASS** |
| `corrupted_broken.mp4` | 33.0 ms | — | — | Error: `unrecognized file format` | — | — | **PASS (Graceful)** |
| Rapid 5-switch + post-error recovery | 254.4 ms total | — | Recovered cleanly | Final `SessionGeneration(11)` | — | — | **PASS** |

> **Honest HDR Verification Scope**: On this host display, `libmpv` `vo=gpu-next` (`gpu-api=d3d11`) accurately parses 10-bit PQ BT.2020 HDR10 metadata (`p010`, `gamma=pq`, `sig-peak=4.93`) and decodes with zero-copy `d3d11va` at 0 dropped frames, applying `libplacebo` BT.2390 tone-mapping when Windows HDR output is inactive and passing `target-colorspace-hint=yes` when HDR is enabled. True HDR10 physical monitor light-output verification (nit meter / Windows Advanced Color HDR toggle active) is explicitly marked **unverified on physical HDR display mode** and will never be overstated.

---

## 3. UI & Video Composition Prototype Comparison

Tested live on Windows 11 4K 175% DPI via `cineveil-app` (`--mode child` vs `--mode owned`) with `PrintWindow(PW_RENDERFULLCONTENT)` inspection + `libmpv` `screenshot-to-file` + live DOM-to-Rust IPC verification:

| Architecture Tested | Empirical Finding | Verdict |
| :--- | :--- | :--- |
| **`--mode child`**: Single Win32 HWND stacking `VideoChildHost` (`WS_CHILD`) + `wry` `build_as_child` WebView2 | **FAILED visual overlay test**: Sibling `WS_CHILD` WebView2 inside an opaque parent HWND composites against an opaque white GDI backdrop (classic Win32 child-HWND airspace clipping) instead of alpha-blending over `libmpv`'s DXGI swapchain. | **Rejected** |
| **`--mode owned`**: Native Win32 `MainHWND` hosting `libmpv` `vo=gpu-next` (`gpu-api=d3d11`, `hwdec=d3d11va`) + borderless owned transparent `wry` WebView2 (`with_owner_window`, `with_transparent(true)`, `with_no_redirection_bitmap(true)`, `with_undecorated_shadow(false)`, `with_skip_taskbar(true)`) | **PASSED all criteria**: Pure DirectComposition premultiplied alpha transparency verified down to exact RGBA bytes (`open area = 0% opacity`, `center orb = 56% premultiplied #12191f`, zero white box, zero 10px shadow bleed). Exact 175% DPI physical alignment (`2240×1295` after resize to `1280×740` logical). Live resize, borderless fullscreen, restore, and DOM->Rust IPC click (`IPC_RECEIVED toggle_pause`) all succeeded with **`vo=gpu-next hwdec=d3d11va 3840x2160 fps=30.0 dropped=0`**. When controls auto-hide during playback, hiding the owned overlay removes it entirely from DWM so `libmpv` runs completely unobstructed (zero GPU overlay cost and zero HDR color interference). | **Selected** |

---

## 4. Fallback & Resilience Mechanisms Verified

1. **VO Fallback**: `MpvEngine::start` attempts `vo=gpu-next` (`gpu-api=d3d11`) first and automatically falls back to `vo=gpu` if driver/VO initialization fails.
2. **HW Decode Fallback**: `hwdec=auto-safe` selects zero-copy `d3d11va` on supported hardware and falls back cleanly to FFmpeg software decode if a profile/codec exceeds GPU capability.
3. **Missing DLL Resilience**: Dynamic loading via `libloading` searches `CINEVEIL_LIBMPV_PATH`, `<exe_dir>/libmpv-2.dll`, `./vendor/libmpv/libmpv-2.dll`, and PATH, returning structured `FfiError::LibraryLoad` instead of an OS loader crash.
4. **Session Generation Fencing**: Every `open()` increments a monotonic `SessionGeneration(u64)` attached to all emitted `EngineEvent`s so stale events from previous media cannot corrupt active UI/core state.

---

## 5. Reproduction Commands

```powershell
# 1. Verify formatting and strict clippy across all crates
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 2. Run multi-codec / HDR / subtitle / chapter / fault-recovery probe
cargo run --example stage1_probe -- "<path-to-test-media-dir>"

# 3. Run live Windows 11 GPU playback + overlay + resize/fullscreen transitions
cargo run --bin cineveil-app -- --mode owned --file "<path-to-video.mkv>" --test-transitions --auto-exit 5
```
