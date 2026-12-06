# Cineveil

**Cineveil** is a lightweight, cinematic, Windows-first desktop media player written in Rust.

Designed around an uncluttered screening-room aesthetic, Cineveil pairs native hardware-accelerated GPU playback (`libmpv` `vo=gpu-next` + `d3d11va`) with a restrained, translucent DirectComposition HUD that disappears completely during playback—leaving unobstructed video with zero UI compositing overhead.

> **100% Offline & Private** — Zero telemetry, zero accounts, zero auto-updaters, zero background services.
>
> **Independent Project** — Cineveil is an independent open-source media player licensed under **GPL-3.0-or-later**. It is architecturally inspired by the open-source [Screenbox](https://github.com/huynhsontung/Screenbox) player, with its own independent Rust codebase, brand identity, and visual design, and is not affiliated with or endorsed by the Screenbox project.

---

## Visual Overview

### Immersive Cinema Player HUD
![Cineveil Player HUD](docs/screenshots/cineveil-player-hud.png)

### Home & Cached Video Posters
![Cineveil Home Recent](docs/screenshots/cineveil-home-recent.png)

### Restrained Settings & Accessibility Controls
![Cineveil Settings](docs/screenshots/cineveil-settings.png)

---

## Key Features

- **Native GPU Playback (`libmpv` `vo=gpu-next` + `d3d11va`)**: Smooth hardware-accelerated decoding for H.264, 4K HEVC 10-bit, AV1, and HDR10 PQ content with automatic `vo=gpu` fallback and `libplacebo` BT.2390 tone-mapping.
- **Unobstructed Cinema HUD**: Centered translucent glass transport orbs (`-10s`, `Play/Pause`, `+10s`), floating timeline scrubber with chapter markers and hover preview tooltips, warm-amber active subtitle/speed accents, and automatic overlay hide (`SW_HIDE`) so zero UI IPC or GPU compositing runs while watching.
- **Complete Daily Workflows**:
  - Multi-track audio & subtitle switching, audio/subtitle delay adjustments, hot drag-and-drop external subtitles (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, `.sup`), and sibling subtitle auto-discovery.
  - Play Queue drawer with deterministic Fisher-Yates shuffle/restore, Repeat (`Off` / `List` / `One`), optional neighboring folder auto-enqueue, and durable saved playlists.
  - Resume playback across restarts (`>60s` media), Recent history with bounded on-disk LRU video thumbnails (`64 MiB` / `256` files, zero FFmpeg runtime needed), and on-demand cancellable folder library scanning.
- **Windows 11 Desktop Ergonomics**: Native DWM dark chrome, Windows Snap, crisp high-DPI scaling (verified at 4K 175% DPI), native file/folder dialogs, drag-and-drop, hardware media keys (`WM_APPCOMMAND`), sleep/suspend auto-pause & flush (`WM_POWERBROADCAST`), display keep-awake during active video playback, Always-on-Top Picture-in-Picture mini window, frame screenshots, per-user `HKCU` file associations (no admin required), and self-contained Portable Mode.
- **Accessibility & Low-Cost Fallbacks**: Full keyboard navigation, ARIA labels, `Full` / `Reduced` / `Solid` glass modes, and `prefers-reduced-motion` support.

---

## Measured Performance (Windows 11 x64, 4K 175% DPI)

Measured on AMD Ryzen 7 9700X + Radeon RX 7900 XT using [scripts/bench_cineveil.ps1](scripts/bench_cineveil.ps1) and `stage5_stress` (full methodology in [docs/PERFORMANCE_REPORT.md](docs/PERFORMANCE_REPORT.md)):

| Metric | Measured Result |
| :--- | :--- |
| Stripped Release Executable (`cineveil.exe`) | **5.16 MiB** (`5,412,352` bytes) |
| Native Window + Engine Init (5-round median) | **271.41 ms** (p95 `277.70 ms`) |
| 4K HEVC 10-bit First Video Frame (5-round median) | **487.81 ms** (p95 `491.53 ms`) |
| 4K HEVC 10-bit Playback (HUD hidden) | **0 dropped frames**, **0.0 ms** WebView2 CPU delta |
| 50× Rapid Seek Storm (4K HEVC 10-bit) | **0.002 ms** median dispatch (p95 `0.024 ms`) |
| Windows `>260`-char Extended Path (`\\?\`, 474 chars) | **PASS** |
| SQLite Corruption Recovery | Row-by-row durable playlist salvage + `.corrupt` backup |

---

## Architecture

```text
crates/
├── cineveil-core/      # Engine-agnostic pure Rust core (zero unsafe):
│                       # playback controller, queue, resume tracker, chapters,
│                       # subtitles, M3U, SQLite WAL persistence, LRU thumbnail cache
├── cineveil-engine/    # Dynamic libmpv-2.dll FFI wrapper + PlaybackBackend impl
├── cineveil-platform/  # Win32 DWM chrome, DirectComposition overlay sync,
│                       # keep-awake, media keys, native file/folder dialogs, HKCU Open With
└── cineveil-app/       # Desktop shell + embedded zero-dependency offline UI (cineveil://)
```

See [docs/FEATURE_MATRIX.md](docs/FEATURE_MATRIX.md) for full capability parity & explicitly deferred items, and [docs/DECISIONS.md](docs/DECISIONS.md) for key engineering decisions.

---

## Quick Start

### Portable Release (Windows 10 / 11 x64)
1. Extract `Cineveil-0.1.0-windows-x64-portable.zip` to any folder.
2. Run `cineveil.exe` (or drop any video/audio/folder onto the window, or run `cineveil.exe "path\to\movie.mkv"`).
3. Because `portable.flag` is present, all settings, SQLite history/playlists, thumbnails, and WebView2 state stay strictly inside `./data/`. Delete `portable.flag` to store data in `%LOCALAPPDATA%\Cineveil`.

### Build From Source
See [docs/BUILD_AND_REPRODUCE.md](docs/BUILD_AND_REPRODUCE.md) for full instructions, including pinned `libmpv-2.dll` acquisition and SHA-256 verification.

```powershell
cargo test --workspace
cargo build --release --bin cineveil-app
.\scripts\package_portable.ps1
```

---

## Essential Keyboard Shortcuts

| Keys | Action |
| :--- | :--- |
| `Space` (tap) / `K` | Play / Pause |
| `Space` (hold `≥500ms`) | Temporary `2×` speed (or `4×` if already `≥2×`), restores on release |
| `Left` / `Right` (`J` / `L`) | Seek `-10s` / `+10s` (`Ctrl` = `2×`, `Shift` = `0.2×`) |
| `Up` / `Down` / Mouse Wheel | Volume `±5%` (`M` to mute) |
| `Shift+<` / `Shift+>` | Decrease / Increase playback speed |
| `,` / `.` (while paused) | Frame step backward / forward |
| `0`–`9` / `Home` / `End` | Jump to `0%`–`90%` / start / end |
| `F` / `F11` / Double-click | Toggle Borderless Fullscreen (`Esc` exits) |
| `P` | Toggle Always-on-Top Picture-in-Picture |
| `S` | Save frame screenshot to `Pictures\Cineveil` |
| `Ctrl+O` / `Ctrl+U` | Open local media file(s) / Open network stream URL |

Full reference in [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

---

## License & Notices

Cineveil is licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).
See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party Rust crate licenses and `libmpv-2.dll` provenance/compliance details.
