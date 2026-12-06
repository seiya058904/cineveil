# Cineveil User Guide

## 1. Getting Started

### Portable Mode vs Standard Mode
- **Portable Mode (Default in Portable ZIP)**: When a file named `portable.flag` sits next to `cineveil.exe` (or when launched with `--portable`), Cineveil stores **all** application data in `./data/` beside `cineveil.exe`:
  - `data/cineveil.db` — Recent media, resume positions, durable playlists, and library index cache (SQLite WAL).
  - `data/settings.json` — Preferences (atomic save with automatic corrupt-file quarantine).
  - `data/thumbs/` — Bounded on-disk LRU cache of video thumbnails (`64 MiB` / `256` files max).
  - `data/webview2/` — Isolated WebView2 UI cache.
- **Standard Mode**: Delete `portable.flag` to store data in `%LOCALAPPDATA%\Cineveil`.

### Opening Media
- Click **Open file** (`Ctrl+O`) or **Open stream URL** (`Ctrl+U`).
- **Drag and drop** any video, audio file, M3U/M3U8 playlist, or entire folder directly onto the Cineveil window.
- **Hot-drop subtitles**: Drag an `.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, or `.sup` file onto an active video to load it immediately.
- **Command line / Explorer Open With**:
  ```powershell
  cineveil.exe "D:\Movies\Film.mkv"
  cineveil.exe "episode1.mkv" "episode2.mkv"
  ```
- **Windows File Associations**: Open **Settings → Windows integration → Register**, which registers Cineveil in Windows Explorer's **Open with** menu strictly under your user account (`HKCU\Software\Classes`, no administrator privileges required).

---

## 2. Cinema Player Controls

- **Auto-Hiding HUD**: During video playback, the center glass orbs, top pills, floating scrubber, and bottom bar automatically fade away after your configured delay (default `3s`) so the video renders unobstructed with zero UI overhead. Move the mouse, press any key, or pause playback to wake controls.
- **Time Display Toggle**: Click the right timestamp (`-09:59`) on the scrubber to switch between **remaining time** and **total duration**.
- **Chapter Markers & Preview**: Files with embedded chapters show subtle tick marks along the scrubber track. Hover over the scrubber to preview the exact timestamp and chapter title.
- **Warm-Amber Indicators**: Active subtitles, non-1× playback speed, Picture-in-Picture, and active queue shuffle highlight in Cineveil's restrained warm amber (`#f3c43c`).
- **Audio & Subtitle Sync**: Open the **Subtitles** or **Audio** popovers to switch tracks, load an external subtitle file, or nudge synchronization delay (`±100ms` subtitles / `±50ms` audio).
- **Play Queue & Durable Playlists**: Click the Queue icon to inspect, jump, reorder/remove, shuffle, cycle repeat (`Off` / `All` / `One`), or **Save** the active queue as a durable playlist.

---

## 3. Keyboard & Mouse Shortcuts

| Input | Action |
| :--- | :--- |
| `Space` (tap) / `K` / Click video | Play / Pause |
| `Space` (hold `≥500ms`) | Boost speed to `2×` (or `4×` if already `≥2×`); restores on release |
| `Left` / `Right` or `J` / `L` | Seek `-10s` / `+10s` |
| `Ctrl+Left` / `Ctrl+Right` | Seek `-20s` / `+20s` (`2×` step) |
| `Shift+Left` / `Shift+Right` | Fine seek `-2s` / `+2s` (`0.2×` step) |
| `Up` / `Down` or Mouse Wheel | Adjust volume `±5%` |
| `M` | Toggle Mute |
| `Shift+<` / `Shift+>` | Step playback speed down / up |
| `,` / `.` *(while paused)* | Step backward / forward 1 video frame |
| `0`–`9` | Jump to `0%`–`90%` of media duration |
| `Home` / `End` | Jump to beginning / end |
| `F` / `F11` / Double-click video | Toggle Borderless Fullscreen |
| `Esc` | Close active modal/popover/queue, or exit Fullscreen |
| `P` | Toggle Always-on-Top Picture-in-Picture mini window |
| `S` | Capture frame screenshot to `%USERPROFILE%\Pictures\Cineveil` |
| `Ctrl+O` | Open media file(s) |
| `Ctrl+U` | Open network stream URL |
| Hardware Media Keys | Play/Pause, Stop, Next, Previous, Volume Up/Down/Mute |

---

## 4. Settings & Accessibility

- **Glass Effect**: Choose **Full cinema glass**, **Reduced translucency**, or **Solid dark slate** (zero transparency overhead on low-power GPUs or high-contrast setups).
- **Reduce Motion**: Honors Windows `prefers-reduced-motion` automatically and can also be toggled manually.
- **Resume Playback**: Automatically remembers resume positions for media longer than `1 minute` (once watched past `30s` and before the final `10s`). Choose between a non-intrusive resume toast or automatic instant resume.
- **Enqueue Neighboring Files**: When enabled, opening a single local video automatically queues sibling videos in the same folder so Next/Previous work immediately.

---

## 5. Troubleshooting

- **`libmpv-2.dll` not found**: Keep `libmpv-2.dll` in the same folder as `cineveil.exe` (or set `CINEVEIL_LIBMPV_PATH`).
- **Legacy GPU driver compatibility**: Cineveil starts with `vo=gpu-next` (`d3d11`) and automatically falls back to `vo=gpu` if `gpu-next` initialization fails. You can also switch Hardware Decode to **Software** in Settings.
- **Corrupt database or settings file**: If power loss corrupts `cineveil.db`, Cineveil backs up the damaged file (`.corrupt`), salvages durable user playlists row by row, and recreates a fresh healthy database automatically. Corrupt `settings.json` is quarantined to `settings.json.corrupt` and reset to safe defaults.
- **WebView2 Runtime**: Windows 11 includes WebView2 out of the box. On older Windows 10 installations without it, install the official Microsoft Edge WebView2 Evergreen Runtime.
