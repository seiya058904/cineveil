# Cineveil Performance & Adversarial Hardening Report

> All metrics below were measured directly on the test host using reproducible harnesses (`scripts/bench_cineveil.ps1`, interleaved ABBA runners, 20.25-minute live soak harness, and `crates/cineveil-engine/examples/stage5_stress.rs`). No numbers are estimated or fabricated.

## 1. Test Environment, Measurement Definitions & Honesty Boundaries

- **OS**: Windows 11 Enterprise Build 22631 (x64)
- **CPU**: AMD Ryzen 7 9700X (8C / 16T)
- **GPU**: AMD Radeon RX 7900 XT (D3D11 hardware decode `d3d11va`, `vo=gpu-next`)
- **Display**: 3840×2160 @ 160 Hz, **175% DPI scaling** (`2194×1234` logical)
- **Media Engine**: `libmpv-2.dll` (`shinchiro/mpv-winbuild-cmake` `20261204-git-97f1d50712`, API 2.7, SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`)
- **UI Runtime**: Windows WebView2 Evergreen Runtime `150.0.4078.65`
- **Rust Toolchain**: `rustc 1.100.0` (`stable-x86_64-pc-windows-msvc`), release profile (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `opt-level = 3`)

### Explicit Measurement Definitions
- **`first_frame_ms` vs `engine_reconfig_ms`**:
  - `first_frame_ms` is recorded on the main `tao` event loop when `EngineEvent::VideoReconfig` with `width > 0` arrives (matches `v0.2.0` definition for fair A/B).
  - `engine_reconfig_ms` (added in `v0.3.0` diagnostics) is recorded directly inside the `libmpv` event callback thread before `WebViewBuilder::build` completes, isolating true native video readiness from UI bootstrap.
- **Working Set (WS) vs Private Bytes**:
  - `Working Set` includes OS-resident shared and private pages (subject to OS paging/trim).
  - `Private Bytes` (`PrivatePageCount`) reflects process-committed private memory including D3D11/DXGI driver allocations; both are reported separately across `cineveil.exe` and its `CreationDate`-verified `msedgewebview2.exe` child tree.
- **Sampled CPU Windows vs Sustained Cumulative CPU**:
  - Short steady-state windows (`4–9 s`) frequently sample `0.0 ms` under Windows 15.6 ms kernel timer quantization; this does not imply absolute zero CPU over arbitrary intervals. The 20.25-minute soak test therefore reports cumulative hidden-HUD WebView2 CPU across `30 × 30 s` (`900 s`) quiet windows (`343.7 ms` total ≈ `0.038%` avg CPU).

### Honest Unverified Boundaries
- **Physical HDR Display Pass-Through**: 4K 10-bit PQ BT.2020 HDR10 decoding (`p010`, `gamma=pq`, `sig-peak=4.93`) and `libplacebo` BT.2390 tone-mapping + `target-colorspace-hint=yes` are verified with `0` dropped frames; physical HDR monitor pass-through output was not tested on this display.
- **Independent OS DPI Switching**: Verified live at native `175%` DPI (`3840×2160`) plus responsive window bounds `420×260` through `4K`; independently switching OS display scaling to `100%/125%/150%/200%` was not separately exercised on this single display.
- **Upstream Runtime Comparison**: Microsoft Store / UWP `Screenbox` is not installed on this host (`Get-AppxPackage *Screenbox*` empty). Cineveil publishes direct interleaved A/B comparisons between its own frozen releases (`v0.2.0` at `005fb6d` vs `v0.3.0`).

---

## 2. Binary, Thumbnail & Distribution Footprint (`v0.2.0` -> `v0.3.0`)

| Artifact | `v0.2.0` (`005fb6d`) | `v0.3.0` | Delta & Notes |
| :--- | ---: | ---: | :--- |
| `cineveil.exe` (`--release`, stripped Thin LTO) | `5.45 MiB` (`5,710,848` B) | **`4.51 MiB`** (`4,730,880` B) | **`-979.97 KiB` (`-17.2%`)**; removed `regex` from release binary via zero-dep Unicode ordered-token subtitle matcher |
| `libmpv-2.dll` (pinned GPL FFmpeg+mpv runtime) | `117.33 MiB` (`123,031,552` B) | **`117.33 MiB`** (`123,031,552` B) | Unchanged pinned runtime; zero extra media DLLs |
| Cached 4K Video Poster Thumbnail (`.jpg`) | `677,852 B` (`3840×2160`) | **`9,056 B`** (`480×270`) | **`-98.7%`** (~75× smaller on disk, ~64× less decoded RGBA in WebView2 via System32 GDI+ bicubic downscaler) |
| WebView2 Runtime | `0 MiB bundled` | **`0 MiB bundled`** | Reuses Windows 11 evergreen system WebView2 runtime |

---

## 3. Interleaved ABBA Benchmark (`v0.2.0` vs `v0.3.0`)

### Methodology
- **Protocol**: Strict interleaved `A, B, B, A` alternation between frozen `v0.2.0` (`005fb6d`) and optimized `v0.3.0` binaries in symmetric isolated portable sandboxes (`cineveil.exe` + identical `libmpv-2.dll` + `portable.flag` + clean `data/`).
- **Warmup**: Warm runs exclude initial cold cache creation; cold launch (`N = 1+1`) is measured separately on fresh empty `data/` directories.
- **Media**: 4K HEVC 10-bit (`3840×2160`, multi-track audio, ASS subtitles, 3 chapters).
- **Process-Tree Accounting**: `scripts/bench_cineveil.ps1` enforces `child.CreationDate >= parent.CreationDate` to prevent Windows PID-reuse contamination and clamps CPU deltas against transient child exits.

### Warm Startup & First-Frame Latency (`N = 16 + 16` Interleaved Pairs, `0` Failures)

| Metric | `v0.2.0` Median (p95 / IQR) | `v0.3.0` Median (p95 / IQR) | Delta (Median) |
| :--- | ---: | ---: | ---: |
| **4K HEVC 10-bit First Video Frame (`first_frame_ms`)** | `511.60 ms` (`522.35` / `9.73`) | **`302.23 ms`** (`320.75` / `3.59`) | **`-209.37 ms` (`-40.9%`)** |
| Native `libmpv` Callback Ready (`engine_reconfig_ms`) | *(uninstrumented)* | **`158.42 ms`** (`161.84` / `2.48`) | Overlapped with WebView2 init |
| **Player UI Ready (`ui_ready_ms`)** | `416.06 ms` (`433.58` / `15.53`) | **`319.52 ms`** (`344.14` / `19.20`) | **`-96.54 ms` (`-23.2%`)** |
| Window + Engine Init (`init_ms`) | `291.38 ms` (`296.17` / `1.95`) | `296.31 ms` (`316.91` / `2.05`) | `+4.93 ms` *(mpv + media open now start before WebView2 build)* |
| Startup IPC Pushes (`ui_ipc_pushes`) | `17` (`20` / `1`) | **`15`** (`15` / `0`) | **`-2`** |

### Cold Startup (`N = 1 + 1`, Fresh Empty Portable `data/`)

| Metric | `v0.2.0` | `v0.3.0` | Delta |
| :--- | ---: | ---: | ---: |
| **Cold 4K First Video Frame (`first_frame_ms`)** | `593.59 ms` | **`329.11 ms`** *(engine callback `307.65 ms`)* | **`-264.48 ms` (`-44.6%`)** |
| **Cold Player UI Ready (`ui_ready_ms`)** | `494.84 ms` | **`418.17 ms`** | **`-76.67 ms` (`-15.5%`)** |
| Cold Window + Engine Init (`init_ms`) | `348.66 ms` | **`322.58 ms`** | **`-26.08 ms` (`-7.5%`)** |

### Steady-State CPU, Memory & Playback Integrity (`N = 3 + 3` Interleaved Pairs, `CreationDate`-Safe)

| Scenario & Metric | `v0.2.0` Median | `v0.3.0` Median | Delta |
| :--- | ---: | ---: | ---: |
| **Playing 4K HEVC 10-bit (HUD hidden, 9s run)** | | | |
| — Dropped frames (`3840×2160`, `d3d11va`, `gpu-next`) | `0` | **`0`** | `0` |
| — Win32 overlay hidden (`overlay_hidden`) | `true` (`3/3`) | **`true`** (`3/3`) | Preserved *(230 ms fade-out)* |
| — Total Process-Tree Working Set | `556.47 MB` | **`525.92 MB`** | **`-30.55 MB`** |
| — Total Process-Tree Private Bytes | `829.24 MB` | **`774.34 MB`** | **`-54.90 MB`** |
| — Sampled CPU delta (`app` / `webview2`) | `15.6 ms` / `15.6 ms` | **`0.0 ms`** / **`0.0 ms`** | Below 15.6 ms tick floor |
| **Paused 4K HEVC (6s run)** | | | |
| — Total Process-Tree Working Set | `549.26 MB` | **`520.14 MB`** | **`-29.12 MB`** |
| — Total Process-Tree Private Bytes | `841.21 MB` | **`810.47 MB`** | **`-30.74 MB`** |
| — Sampled CPU delta (`app` / `webview2`) | `0.0 ms` / `0.0 ms` | **`0.0 ms`** / **`0.0 ms`** | `0.0 ms` |
| **Idle Home Screen (4s run)** | | | |
| — Total Process-Tree Working Set | `369.45 MB` | **`363.84 MB`** | **`-5.61 MB`** |
| — Total Process-Tree Private Bytes | `297.21 MB` | `298.24 MB` | `+1.03 MB` *(within driver noise)* |
| — Startup IPC pushes (`ui_ipc_pushes`) | `2` | **`1`** | **`-1`** |

> **Rejected Experiment Transparency**: Passing speculative Chromium feature-disable flags (`--disable-webgl`, `--disable-accelerated-video-decode`, `--disable-extensions`, etc.) via `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` showed no statistically meaningful memory reduction beyond ±20–40 MB AMD D3D11 `gpu-process` variance and was intentionally reverted before release.

---

## 4. 20.25-Minute Real Sustained 4K Playback & Periodic Interaction Soak (`v0.3.0`)

Executed in a fresh isolated portable sandbox looping a 2-file 4K HEVC 10-bit queue (`sample_long_4k_hevc.mkv` 75s + `sample_multitrack_4k_hevc.mkv` 18s, `repeat_mode = "list"`, ~13 EOF track switches) for **`1,215.51 s` (20m 15.5s)** with **10 periodic Win32 interaction cycles** every 2 minutes (HUD wake, seek `+10s`/`-10s`, pause/resume, volume `±5%`, and 3 fullscreen enter/exit roundtrips), sampled every `30 s` (`51` total samples):

| Metric | Initial (`t = 5.6 s`) | Midpoint (`t = 635.3 s`) | Final (`t = 1,205.3 s`) | Verdict |
| :--- | ---: | ---: | ---: | :--- |
| `cineveil.exe` Working Set / Private | `242.14` / `590.67 MB` | `250.51` / `625.82 MB` | `272.45` / `643.84 MB` | **Bounded** |
| `msedgewebview2.exe` (6 procs) WS / Private | `342.65` / `292.84 MB` | `345.62` / `269.23 MB` | `350.29` / `274.31 MB` | **Zero leak (`-18.5 MB` Private)** |
| Total Process-Tree WS / Private | `584.79` / `883.51 MB` | `596.13` / `895.05 MB` | `622.74` / `918.15 MB` | **Bounded** *(max WS `685.36 MB`)* |
| Process-Tree Handles (`app` / `wv` / `total`) | `1,923` / `4,221` / `6,144` | `1,956` / `4,243` / `6,199` | `1,964` / `4,233` / `6,197` | **Zero handle leak (`-2` over final 10m)** |
| Quiet Hidden-HUD WebView2 CPU | — | — | **`343.7 ms` over `900 s`** (`30` windows) | **`0.038%` avg CPU** *(final window `0.0 ms`)* |
| Playback Integrity (`3840×2160`, `d3d11va`, `gpu-next`) | — | — | **`dropped = 0`**, `state = Playing`, `overlay_hidden = true` | **PASS** |
| Exit & Persistence Integrity | — | — | `exit_code = 0`, `0` zombie procs, `PRAGMA integrity_check = ok`, `WAL = 0 B`, `thumbs = 2` (`0` `.tmp`) | **PASS** |

> **Real Defect Caught & Fixed by Soak Testing**: The initial soak run exposed a subtle `libmpv` `keep-open=yes` race where seeking past EOF (or auto-advancing across tracks) caused `mpv`'s default `keep-open-pause=yes` to flip the global `pause` property to `yes`, opening the incoming queue track stuck in `Paused` at `00:00`. Setting `keep-open-pause=no` (plus `pause=false` guard on `!start_paused` opens and `Ended` seek-back state sync) eliminated the defect completely and was verified across all 10 soak cycles and dedicated EOF regression cases.

---

## 5. Adversarial Stress, Seek Latency & Security Audit (`v0.3.0`)

Reproduce live engine stress & seek latency suite with:
```powershell
cargo run --release -p cineveil-engine --example stage5_stress -- <test-media-dir>
cargo run --release -p cineveil-engine --example stage1_probe -- <test-media-dir>
```

| Test Case | Measured Result (`v0.3.0`) | Verdict |
| :--- | :--- | :--- |
| **50× Rapid Seek Storm Dispatch** (4K HEVC 10-bit) | Async command dispatch **median `0.002 ms`**, **p95 `0.016 ms`**, **max `0.025 ms`**; engine stayed `Playing` | **PASS** |
| **20× Real End-to-End 4K `SeekCompleted` Latency** | Full seek-to-decode completion (`!snapshot.seeking`): **min `20.62 ms`**, **median `61.23 ms`**, **p95 `92.52 ms`**, **max `102.23 ms`** *(down from `214.63 ms` / p95 `306.79 ms` in `v0.2.0` after removing `wait_event` polling latency)* | **PASS** |
| **20× Multi-Codec + Corrupt + Unicode Open/Close Cycle** (H.264, 4K HEVC, HDR10 PQ, AV1, CJK+Emoji, Corrupt) | Valid media open **median `84.3 ms`**, **p95 `120.2 ms`**; **3/3 corrupt files** reported clean error & recovered on next track; 20 cycles in `1,454.8 ms` | **PASS** |
| **Multi-Codec Hardware Decode Probe (`stage1_probe`)** | 7/7 pass: H.264 1080p60 (`nv12`), 4K HEVC 10-bit (`p010`, 5 tracks, 3 chapters), HDR10 PQ 4K (`p010`, `gamma=pq`, `peak=4.93`), AV1 1080p (`nv12`), CJK+Emoji, Corrupt recovery, Rapid 5-switch (`268.9 ms`) | **PASS** |
| **Corrupt Subtitle Injection** (binary garbage `.srt` + NUL-byte `.ass`) | Engine remained alive & seekable; zero crashes | **PASS** |
| **Windows `>260`-char Extended Long Path** (`\\?\` prefix, **474 characters**) | Opened & played cleanly (`dur_ms = 15000`) | **PASS** |
| **Clean Non-Blocking Teardown (`Drop`)** | `command_async("quit")` + `wakeup()` joined cleanly in **`97.15 ms`**, exit code `0` | **PASS** |
| **SQLite Durability, WAL Truncation & Corruption Salvage** (`cineveil-core` tests) | Durable playlist writes (`save`/`rename`/`delete`) run under `PRAGMA synchronous=FULL` (restoring `NORMAL` for rebuildable caches); exit/suspend runs `PRAGMA wal_checkpoint(TRUNCATE)`; non-indexed corruption probe + row-by-row playlist salvage verified | **PASS** |
| **Generation & Thumbnail Session Fencing** (`cineveil-engine` + `cineveil-app`) | `EntryGenTracker` unit-tested across 4 extreme open/fail/StartFile/EndFile races; async thumbnail capture fenced by `SessionGeneration` + active location with automatic `.tmp.jpg` cleanup | **PASS** |
| **Reversible HKCU File Associations** (`cineveil-platform` live registry test) | Isolated ProgID registers 18 extensions -> verified -> unregisters 18 -> 0 leftovers -> idempotent second unregister | **PASS** |
| **CWD-Safe `libmpv-2.dll` & System32 `gdiplus.dll` Loading** | Strictly loads absolute/exe-anchored paths for `libmpv-2.dll` and `LOAD_LIBRARY_SEARCH_SYSTEM32` for `gdiplus.dll`; untrusted CWD lookups forbidden | **PASS** |
| **XSS, Zero-Telemetry & Zero-Generic-Control Guards** (`cineveil-app` tests) | Mechanically blocks `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function`, `fetch(`, `XMLHttpRequest`, `WebSocket`, `sendBeacon`, remote asset URLs, and raw `<select>`/`<input type="range">`/`<input type="search">` | **PASS** |
| **Workspace Test Suite & `unsafe` Boundary Audit** | **`70/70` passing** (`55` core, `5` engine unit, `1` live `libmpv` integration, `5` platform, `4` app); **0** `unsafe` in `cineveil-core`; all `unsafe` isolated to audited FFI/Win32 boundaries (`ffi.rs`: 61, `win32.rs`: 54, `desktop.rs`: 12, `main.rs`: 1) | **PASS** |

---

## 6. Historical Reference (`v0.1.0` -> `v0.2.0`)

For historical continuity, the prior `v0.2.0` refinement release (`005fb6d`, `N = 5` pairs) recorded: `init_ms = 275.75 ms`, `ui_ready_ms = 527.97 ms`, `first_frame_ms = 488.79 ms`, playing 4K hidden-HUD WS `519.11 MB` (`0` dropped), paused 4K WS `514.18 MB`, idle Home WS `364.82 MB`, end-to-end 4K seek `214.63 ms` (p95 `306.79 ms`), and stripped `cineveil.exe` `5.45 MiB`.
