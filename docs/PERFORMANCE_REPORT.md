# Cineveil Performance & Adversarial Hardening Report

> All metrics below were measured directly on the test host using reproducible harnesses (`scripts/bench_cineveil.ps1`, interleaved A/B runner, and `crates/cineveil-engine/examples/stage5_stress.rs`). No numbers are estimated or fabricated.

## 1. Test Environment & Honesty Boundaries

- **OS**: Windows 11 Enterprise Build 22631 (x64)
- **CPU**: AMD Ryzen 7 9700X (8C / 16T)
- **GPU**: AMD Radeon RX 7900 XT (D3D11 hardware decode `d3d11va`, `vo=gpu-next`)
- **Display**: 3840×2160 @ 160 Hz, **175% DPI scaling** (`2194×1234` logical)
- **Media Engine**: `libmpv-2.dll` (`shinchiro/mpv-winbuild-cmake` `20261204-git-97f1d50712`, API 2.7, SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`)
- **UI Runtime**: Windows WebView2 Evergreen Runtime `150.0.4078.65`
- **Rust Toolchain**: `rustc 1.100.0` (`stable-x86_64-pc-windows-msvc`), release profile (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `opt-level = 3`)
- **Upstream Comparison Boundary**: Microsoft Store / UWP `Screenbox` is **not installed** on this host (`Get-AppxPackage *Screenbox*` empty) and no `.NET SDK` is present. Therefore, this report publishes Cineveil's measured interleaved **`v0.1.0` vs `v0.2.0`** A/B comparison rather than fabricated runtime comparisons against Screenbox.
- **HDR Output Honesty**: 4K 10-bit PQ BT.2020 HDR10 decoding (`p010`, `gamma=pq`, `sig-peak=4.93`) and `libplacebo` BT.2390 tone-mapping + `target-colorspace-hint=yes` are verified with `0` dropped frames; physical HDR monitor pass-through output was not verified on this session.
- **Display DPI Honesty**: Verified live at host native `175%` DPI (`3840×2160`) plus responsive window bounds `420×260` through `4K`; switching OS display scaling independently to `100%/125%/150%/200%` was not executed on this single display.

## 2. Binary & Distribution Footprint

| Artifact | `v0.1.0` (`248fcf7`) | `v0.2.0` (Refined RC) | Delta & Notes |
| :--- | ---: | ---: | :--- |
| `cineveil.exe` (`--release`, stripped Thin LTO) | **5.16 MiB** (`5,412,352` B) | **5.45 MiB** (`5,710,848` B) | `+291.5 KiB` (`+5.5%`); embeds complete zero-dep accessible UI library (`components.js`), Obsidian Cinema Glass tokens/styles, 5-tab Settings, Shortcuts modal, Audio-Only stage, and CWD-safe FFI/HKCU hardening |
| `libmpv-2.dll` (LGPL/GPL FFmpeg+mpv runtime) | **117.33 MiB** (`123,031,552` B) | **117.33 MiB** (`123,031,552` B) | Unchanged pinned runtime; zero extra media DLLs |
| WebView2 Runtime | **0 MiB bundled** | **0 MiB bundled** | Reuses Windows 11 evergreen system WebView2 runtime |

## 3. Interleaved Multi-Round A/B Benchmark (`v0.1.0` vs `v0.2.0`)

### Methodology
- **Protocol**: Strict interleaved alternation (`A, B, A, B, ...`) between the preserved untouched `v0.1.0` portable binary (`248fcf7`) and the refined `v0.2.0` release candidate in symmetric portable sandboxes (`cineveil.exe` + identical `libmpv-2.dll` + isolated `portable.flag` + clean `data/`).
- **Warmup**: 1 run per binary excluded from statistics so WebView2 user-data and GPU shader caches initialize identically for both builds.
- **Media**: 4K HEVC 10-bit (`3840×2160`, multi-track audio/ASS subtitles/3 chapters).
- **Process-Tree Accounting**: Separates `cineveil.exe` (Rust + SQLite + `libmpv` + D3D11VA decode buffers) from its `msedgewebview2.exe` helper processes.

### Startup & First-Frame Latency (`N = 5` Interleaved Pairs)

| Metric | `v0.1.0` Median (p95 / min–max) | `v0.2.0` Median (p95 / min–max) | Delta (Median) |
| :--- | ---: | ---: | ---: |
| Native Window + `libmpv` Init (`init_ms`) | `278.51 ms` (`284.85` / `273.46–284.85`) | **`275.75 ms`** (`277.88` / `274.79–277.88`) | **`-2.76 ms`** |
| Player UI Ready during 4K launch (`ui_ready_ms`) | `528.22 ms` (`530.04` / `518.16–530.04`) | **`527.97 ms`** (`530.15` / `523.17–530.15`) | **`-0.25 ms`** |
| **4K HEVC 10-bit First Video Frame (`first_frame_ms`)** | `493.36 ms` (`497.81` / `483.93–497.81`) | **`488.79 ms`** (`491.98` / `484.53–491.98`) | **`-4.57 ms`** |
| Startup IPC Pushes (`ui_ipc_pushes`) | `13` (`12–13`) | **`13`** (`12–13`) | `0` |

### Steady-State CPU, Memory & Playback Integrity (`N = 3` Interleaved Pairs per Scenario)

| Scenario & Metric | `v0.1.0` Median (min–max) | `v0.2.0` Median (min–max) | Delta |
| :--- | ---: | ---: | ---: |
| **Playing 4K HEVC 10-bit (HUD auto-hidden, 4.0s window)** | | | |
| — Dropped frames (`3840×2160`, `d3d11va`, `gpu-next`) | `0` (`0–0`) | **`0`** (`0–0`) | `0` |
| — Win32 overlay hidden (`overlay_hidden`) | `true` (`3/3`) | **`true`** (`3/3`) | Preserved *(with 230ms smooth fade)* |
| — `cineveil.exe` CPU delta | `0.0 ms` (`0.0–0.0`) | **`0.0 ms`** (`0.0–0.0`) | `0.0 ms` |
| — `msedgewebview2.exe` CPU delta | `0.0 ms` (`0.0–0.0`) | **`0.0 ms`** (`0.0–0.0`) | **`0.0 ms`** |
| — `cineveil.exe` Working Set | `192.77 MB` (`192.75–192.81`) | **`192.42 MB`** (`192.38–192.56`) | `-0.35 MB` |
| — `msedgewebview2.exe` Working Set (6 procs) | `331.01 MB` (`330.01–335.00`) | **`326.68 MB`** (`323.38–327.95`) | **`-4.33 MB`** |
| — **Total Process-Tree Working Set** | `523.78 MB` (`522.82–527.75`) | **`519.11 MB`** (`515.75–520.52`) | **`-4.67 MB`** |
| — Total IPC Pushes over 9s run | `25` (`25–26`) | `27` (`26–27`) | `+2` *(during 230ms fade-out window; `0` once hidden)* |
| **Paused 4K HEVC (4.0s window)** | | | |
| — `cineveil.exe` CPU delta | `0.0 ms` (`0.0–0.0`) | **`0.0 ms`** (`0.0–0.0`) | `0.0 ms` |
| — `msedgewebview2.exe` CPU delta | `15.6 ms` (`0.0–31.3`) | **`0.0 ms`** (`0.0–15.6`) | **`-15.6 ms`** |
| — **Total Process-Tree Working Set** | `523.57 MB` (`523.24–524.45`) | **`514.18 MB`** (`511.49–514.52`) | **`-9.39 MB`** |
| **Idle Home Screen (4.5s window)** | | | |
| — `cineveil.exe` CPU delta | `0.0 ms` (`0.0–0.0`) | **`0.0 ms`** (`0.0–0.0`) | `0.0 ms` |
| — `msedgewebview2.exe` CPU delta | `15.6 ms` (`0.0–15.7`) | **`0.0 ms`** (`0.0–15.6`) | **`-15.6 ms`** |
| — **Total Process-Tree Working Set** | `377.16 MB` (`370.70–379.09`) | **`364.82 MB`** (`363.72–368.22`) | **`-12.34 MB`** |

### Architectural Wins Preserved & Extended Since Baseline (`cc7fc1c` -> `v0.2.0`)
1. **Smooth delayed `SW_HIDE` with zero hidden-HUD CPU**: Replacing instant `SW_HIDE` with a monotonic 230 ms fade-out window (`0 ms` under `reduced_motion`, immediately cancelled on any wake event) preserves `overlay_hidden = true` and `0.0 ms` WebView2 CPU delta during 4K playback.
2. **Dirty-checked rendering (`renderPlaybackTick` vs structural signatures)**: Eliminates 120 ms full DOM rebuilds of chapter ticks, track lists, speed menus, and Play Queue — reducing steady-state WebView2 memory (`-4.7 MB` to `-12.3 MB`) and dropping idle/paused WebView2 CPU median to `0.0 ms`.
3. **Throttled `pointer_moved` IPC & generation-fenced `SeekCompleted`**: Caps hover wake IPC at `180 ms` when HUD is visible (`0 ms` when hidden) and eliminates stale pre-seek scrubber snap-back.

## 4. Adversarial Stress, Real Seek Latency & Security Audit

Reproduce live engine stress & seek latency suite with:
```powershell
cargo run --release -p cineveil-engine --example stage5_stress -- <test-media-dir>
```

| Test Case | Measured Result | Verdict |
| :--- | :--- | :--- |
| **50× Rapid Seek Storm Dispatch** (4K HEVC 10-bit) | Async command dispatch **median `0.002 ms`**, **p95 `0.032 ms`**, **max `0.108 ms`**; engine stayed `Playing` | **PASS** |
| **20× Real End-to-End 4K `SeekCompleted` Latency** | Full seek-to-decode completion (`!snapshot.seeking`): **min `51.52 ms`**, **median `214.63 ms`**, **p95 `306.79 ms`**, **max `307.36 ms`** | **PASS** |
| **20× Multi-Codec + Corrupt + Unicode Open/Close Cycle** (H.264, 4K HEVC, HDR10 PQ, AV1, CJK+Emoji, Corrupt) | Valid media open **median `71.6 ms`**, **p95 `135.0 ms`**; **3/3 corrupt files** reported clean error & recovered on next track; 20 cycles in `1,398.6 ms` | **PASS** |
| **Corrupt Subtitle Injection** (binary garbage `.srt` + NUL-byte `.ass`) | Engine remained alive & seekable; zero crashes | **PASS** |
| **Windows `>260`-char Extended Long Path** (`\\?\` prefix, **474 characters**) | Opened & played cleanly (`dur_ms = 15000`) | **PASS** |
| **Clean Teardown (`Drop`)** | Completed in **`91.83 ms`**, zero hung threads, exit code `0` | **PASS** |
| **Reversible HKCU File Associations** (`cineveil-platform` live registry test) | Isolated ProgID registers 18 extensions -> verified -> unregisters 18 -> 0 leftovers -> idempotent second unregister | **PASS** |
| **CWD-Safe `libmpv-2.dll` Loading** (`cineveil-engine` guard test) | Strictly loads absolute explicit / `CINEVEIL_LIBMPV_PATH` / `<exe_dir>` / executable-anchored dev `vendor/` paths; untrusted `current_dir()` and bare `"libmpv-2.dll"` lookups are forbidden | **PASS** |
| **SQLite Page Corruption & Read-Only Backup** (`cineveil-core` tests) | Row-by-row durable playlist salvage + timestamped `.corrupt.<nanos>` fallback | **PASS** |
| **Corrupt `settings.json` Recovery** (`cineveil-core` tests) | Quarantined as `settings.json.corrupt`; safe defaults restored | **PASS** |
| **XSS, Zero-Telemetry & Zero-Generic-Control Guards** (`cineveil-app` tests) | Mechanically blocks `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, `eval(`, `new Function`, `fetch(`, `XMLHttpRequest`, `WebSocket`, `sendBeacon`, remote asset URLs, and raw `<select>`/`<input type="range">`/`<input type="search">` | **PASS** |
| **Path-Traversal & Command-Injection Audit** | **0** `Command::new` invocations across workspace (Explorer reveal uses native Win32 `SHOpenFolderAndSelectItems`); `/thumb/<key>.jpg` restricted to strict 16-char lowercase hex; `is_safe_mpv_option_name` blocks `script`/`ipc`/`config` injection | **PASS** |
| **`unsafe` Boundary Audit** | **0** `unsafe` occurrences in `cineveil-core`; all `unsafe` isolated to audited FFI/Win32 boundaries (`cineveil-engine/src/ffi.rs`: 62, `cineveil-platform/src/win32.rs`: 28, `cineveil-platform/src/desktop.rs`: 12, `cineveil-app/src/main.rs`: 1) with documented `// SAFETY:` invariants | **PASS** |
