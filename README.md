<p align="center">
  <img src="assets/cineveil-icon.svg" alt="Cineveil" width="76" height="76" />
</p>

<h1 align="center">Cineveil</h1>

<p align="center">
  <strong>A lightweight, cinematic, 100% offline Windows media player written in Rust.</strong>
</p>

<p align="center">
  Windows 10 / 11 x64 &nbsp;·&nbsp; Native <code>libmpv</code> (<code>gpu-next</code> + <code>d3d11va</code>) &nbsp;·&nbsp; Obsidian Cinema Glass HUD &nbsp;·&nbsp; Portable ZIP &nbsp;·&nbsp; GPL-3.0-or-later
</p>

<p align="center">
  <a href="https://github.com/seiya058904/cineveil/releases/latest"><strong>Download Windows x64 Portable (v0.2.0)</strong></a>
  &nbsp;·&nbsp;
  <a href="docs/USER_GUIDE.md">User Guide</a>
  &nbsp;·&nbsp;
  <a href="docs/PERFORMANCE_REPORT.md">Benchmarks</a>
  &nbsp;·&nbsp;
  <a href="docs/BUILD_AND_REPRODUCE.md">Build from Source</a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

---

**Cineveil** pairs native hardware-accelerated GPU playback (`libmpv` `vo=gpu-next` + `d3d11va`) with a restrained **Obsidian Cinema Glass** DirectComposition HUD that fades away smoothly during playback—leaving unobstructed video with **`0.0 ms` WebView2 CPU overhead** and **`0` dropped frames** on 4K 10-bit HEVC.

> **100% Offline & Private** — Zero telemetry, zero accounts, zero network requests from the UI, zero auto-updaters, zero background services.
>
> **Independent Open-Source Project** — Licensed under **GPL-3.0-or-later**. Cineveil is architecturally inspired by the open-source [Screenbox](https://github.com/huynhsontung/Screenbox) media player, with an independent Rust codebase, original brand mark, and cinema-first visual design. It is not affiliated with or endorsed by the Screenbox project.

---

## Visual Tour

### Immersive Cinema Player HUD
![Cineveil Player HUD](docs/screenshots/cineveil-player-hud.png)

### Screening Room Home & Floating Mini-Player Dock
![Cineveil Home Recent](docs/screenshots/cineveil-home-recent.png)

### Categorized Settings & Custom Accessible Controls
![Cineveil Settings](docs/screenshots/cineveil-settings.png)

### Serene Audio-Only Studio Stage
![Cineveil Audio Studio Stage](docs/screenshots/cineveil-audio-stage.png)

---

## Highlights

- **Native GPU Playback (`libmpv` `vo=gpu-next` + `d3d11va`)**: Smooth hardware-accelerated decoding for H.264, 4K HEVC 10-bit, AV1, and HDR10 PQ content with automatic `vo=gpu` fallback and `libplacebo` BT.2390 tone-mapping.
- **Obsidian Cinema Glass & Zero-Overhead Hidden HUD**:
  - Calibrated dark screening-room palette with specular rims, protective bottom scrim, and three instant material modes (**Full**, **Reduced**, **Solid**) plus Windows `prefers-contrast: more` and **Reduce Motion** support.
  - Zero generic browser form controls (`CvSelect`, `CvSegmented`, `CvSwitch`, `CvSlider`, custom dark context menus, dynamic above-scrubber popovers, focus-trapped modals).
  - Smooth 230 ms delayed `SW_HIDE` (immediately interruptible on any mouse move, wheel scroll, click, or keypress) removes the UI overlay completely during playback.
- **Responsive, Tactile Playback Ergonomics**:
  - Generation-fenced `SeekCompleted` synchronization prevents scrubber snap-back; cumulative seek OSD deltas (`+10s`, `+20s`, ...); press-and-hold `Space` for temporary `2×` / `4×` boost; single-frame stepping (`,` / `.`).
  - Aspect-preserving, monitor-clamped window size presets (`Alt+1–4`, `Ctrl+−/=`), `"Fill"` zoom-to-fill aspect mode, quick subtitle (`C`) & audio (`A`) cycling, chapter stepping (`[` / `]`), and `Ctrl+V` clipboard path/URL paste.
  - Serene Audio-Only studio backdrop for lossless/music files (`.flac`, `.mp3`, `.wav`, `.opus`, `.m4a`).
- **Complete Daily Workflows**:
  - Multi-track audio/subtitle switching, audio (`±50 ms`) & subtitle (`±100 ms`) sync with one-click reset, hot drag-and-drop external subtitles (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, `.sup`), and sibling auto-discovery.
  - Slide-over Play Queue with reordering, deterministic Fisher-Yates shuffle/restore, Repeat (`Off` / `All` / `One`), optional neighboring-file auto-enqueue, and durable SQLite playlists with row-by-row corruption salvage.
  - Bounded on-disk LRU thumbnail cache (`64 MiB` / `256` files, zero external FFmpeg binary required), frame screenshots (`S`) with one-click native **Show in folder**, and reversible per-user `HKCU` Windows Explorer **Open with** registration (no admin rights required).
- **Security & Privacy Hardened**:
  - Mechanically enforced zero `innerHTML`/`eval`/`fetch`/`WebSocket` in UI, zero `Command::new` shell invocations across the workspace, strict 16-hex thumbnail route validation, CWD-safe `libmpv-2.dll` path resolution, and zero `unsafe` in `cineveil-core`.

---

## Measured Performance (`v0.2.0` vs `v0.1.0` Interleaved A/B)

Measured on Windows 11 x64 (`3840×2160 @ 175% DPI`, AMD Ryzen 7 9700X, Radeon RX 7900 XT) via strict interleaved A/B pairs on identical 4K HEVC 10-bit media (full data & methodology in [docs/PERFORMANCE_REPORT.md](docs/PERFORMANCE_REPORT.md)):

| Metric | `v0.1.0` Median | `v0.2.0` Median | Notes |
| :--- | ---: | ---: | :--- |
| Native Window + Engine Init (`N=5`) | `278.51 ms` | **`275.75 ms`** | p95 `277.88 ms` (`-2.76 ms`) |
| **4K HEVC 10-bit First Frame (`N=5`)** | `493.36 ms` | **`488.79 ms`** | p95 `491.98 ms` (`-4.57 ms`) |
| Playing 4K (HUD hidden, `N=3`) — Dropped / WebView2 CPU | `0` / `0.0 ms` | **`0`** / **`0.0 ms`** | `overlay_hidden = true` (`3/3`) |
| Playing 4K (HUD hidden, `N=3`) — Total Process-Tree WS | `523.78 MB` | **`519.11 MB`** | **`-4.67 MB`** (`192.4 MB` app + `326.7 MB` WV2) |
| Paused 4K (`N=3`) — Total Process-Tree WS / WV2 CPU | `523.57 MB` / `15.6 ms` | **`514.18 MB`** / **`0.0 ms`** | **`-9.39 MB`** |
| Idle Home (`N=3`) — Total Process-Tree WS / WV2 CPU | `377.16 MB` / `15.6 ms` | **`364.82 MB`** / **`0.0 ms`** | **`-12.34 MB`** |
| End-to-End 4K `SeekCompleted` (`N=20` seeks) | — | **`214.63 ms`** | min `51.52 ms`, p95 `306.79 ms`; async dispatch `0.002 ms` |
| Stripped Release Binary (`cineveil.exe`) | `5.16 MiB` | **`5.45 MiB`** | Thin LTO, embeds full offline UI + SQLite |

### Honest Verification Boundaries
- **HDR Pass-Through**: 4K 10-bit PQ BT.2020 HDR10 decoding and `libplacebo` BT.2390 tone-mapping (`target-colorspace-hint=yes`) are verified with `0` dropped frames; physical HDR monitor pass-through output was not verified on the test host.
- **Display Scaling**: Verified live at native `175%` DPI (`3840×2160`) across responsive bounds `420×260`–`4K`; independent OS DPI switches (`100%/125%/150%/200%`) were not individually exercised on this single monitor.
- **Scope**: Xbox/gamepad UI, Chromecast/DLNA casting, wallpaper/audio visualizers, auto-updaters, and full WinRT SMTC metadata publishing are intentionally out of scope for `v0.2.0` (see [docs/FEATURE_MATRIX.md](docs/FEATURE_MATRIX.md) and [docs/refinement/UPSTREAM_PARITY.md](docs/refinement/UPSTREAM_PARITY.md)).

---

## Quick Start

### System Requirements
- **Windows 11 x64** (ready out of the box) or **Windows 10 x64** with [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) installed.
- Direct3D 11 compatible GPU (automatic `vo=gpu` and software decode fallbacks included).

### Portable Release
1. Download `Cineveil-0.2.0-windows-x64-portable.zip` (and `SHA256SUMS.txt`) from [**GitHub Releases**](https://github.com/seiya058904/cineveil/releases/latest).
2. Verify integrity if desired (`Get-FileHash Cineveil-0.2.0-windows-x64-portable.zip -Algorithm SHA256`) and extract to any folder.
3. Run `cineveil.exe` (or drag and drop files/folders onto the window, or pass paths via CLI).
4. Because `portable.flag` is included, all settings, SQLite history/playlists, thumbnails, and WebView2 cache stay strictly inside `./data/`. Delete `portable.flag` to use standard `%LOCALAPPDATA%\Cineveil` storage.

### Build From Source
Full reproducible steps—including pinned `libmpv-2.dll` acquisition and SHA-256 verification—are documented in [docs/BUILD_AND_REPRODUCE.md](docs/BUILD_AND_REPRODUCE.md).

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin cineveil-app
.\scripts\package_portable.ps1 -Version 0.2.0
```

---

## Keyboard & Mouse Shortcuts

| Input | Action |
| :--- | :--- |
| `Space` (tap) / `K` / Click video | Play / Pause |
| `Space` (hold `≥500 ms`) | Temporary `2×` speed (`4×` if already `≥2×`), restores on release |
| `←` / `→` (`J` / `L`) | Seek `-10s` / `+10s` (`Shift` = `0.2×` fine, `Ctrl` = `2×` large) |
| `↑` / `↓` / Mouse Wheel | Volume `±5%` (`M` to mute) |
| `Shift+<` / `Shift+>` | Step playback speed `±0.25×` |
| `,` / `.` *(while paused)* | Frame step backward / forward |
| `C` (`Shift+C`) / `A` | Cycle subtitle track (reverse) / Cycle audio track |
| `[` / `]` or `Ctrl+PgUp/PgDn` | Previous / Next chapter |
| `Shift+P` / `Shift+N` | Previous / Next item in Play Queue |
| `0`–`9` / `Home` / `End` | Jump to `0%`–`90%` / start / end |
| `Alt+1` / `2` / `3` / `4` | Resize window to `50%` / `100%` / `150%` / `Fit` (aspect-preserving) |
| `Ctrl+−` / `Ctrl+=` | Resize window `−10%` / `+10%` |
| `F` / `F11` / Double-click video | Toggle Borderless Fullscreen |
| `P` / `S` | Toggle Always-on-Top Mini-Window (PiP) / Save frame screenshot |
| `Esc` / `B` | Close overlay, exit Fullscreen, or hide HUD / Return to Home |
| `Ctrl+O` / `Ctrl+U` / `Ctrl+V` | Open file(s) / Open stream URL / Paste path or URL from clipboard |
| `Q` / `I` / `Ctrl+,` / `?` | Play Queue / Media Information / Settings / Keyboard Shortcuts |

Full reference in [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

---

## Architecture

```text
crates/
├── cineveil-core/      # Engine-agnostic pure Rust core (0 unsafe):
│                       # playback controller, PlayQueue, resume tracker, chapters,
│                       # subtitles, M3U/M3U8, SQLite WAL + salvage, LRU thumbnail cache
├── cineveil-engine/    # CWD-safe dynamic libmpv-2.dll FFI wrapper + PlaybackBackend
├── cineveil-platform/  # Win32 DWM chrome, DirectComposition overlay sync, keep-awake,
│                       # media keys, native file/folder dialogs, Explorer reveal, HKCU Open With
└── cineveil-app/       # Desktop shell + embedded zero-dependency offline UI (cineveil://)
```

See [docs/DECISIONS.md](docs/DECISIONS.md) for architecture records and [docs/refinement/UPSTREAM_PARITY.md](docs/refinement/UPSTREAM_PARITY.md) for the upstream parity ledger.

---

## License & Notices

Cineveil is licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).

See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [docs/upstream/LICENSE_PROVENANCE.md](docs/upstream/LICENSE_PROVENANCE.md) for the complete 306-package dependency audit and `libmpv-2.dll` (`mpv-winbuild-cmake` `git-97f1d50712`) GPL-3.0 corresponding source provenance.
