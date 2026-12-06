# Cineveil User Guide

## 1. Getting Started

### Portable Mode vs Standard Mode
- **Portable Mode (Default in Portable ZIP)**: When `portable.flag` sits beside `cineveil.exe` (or when launched with `--portable`), Cineveil keeps **all** state strictly inside `./data/`:
  - `data/cineveil.db` — Recent media, resume positions, durable playlists, and library cache (SQLite WAL).
  - `data/settings.json` — Preferences (atomic save with automatic corrupt-file quarantine).
  - `data/thumbs/` — Bounded on-disk LRU video poster cache (`64 MiB` / `256` files max).
  - `data/webview2/` — Isolated WebView2 UI cache.
- **Standard Mode**: Delete `portable.flag` to store data in `%LOCALAPPDATA%\Cineveil`.

### Opening Media
- Click **Open file** (`Ctrl+O`), use the split button dropdown for **Open stream URL** (`Ctrl+U`), or press **`Ctrl+V`** anywhere to open a file path or stream URL from your clipboard.
- **Drag and drop** any video, audio file, M3U/M3U8 playlist, or folder directly onto Cineveil.
- **Hot-drop subtitles**: Drag `.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, or `.sup` files onto an active video to load immediately.
- **Command line**:
  ```powershell
  cineveil.exe "D:\Movies\Film.mkv"
  cineveil.exe "episode1.mkv" "episode2.mkv"
  ```
- **Windows File Associations (Reversible, No Admin Required)**: Open **Settings → System → File associations** to click **Register** (adds Cineveil to Explorer's **Open with** menu under `HKCU\Software\Classes`) or **Unregister** at any time to remove all registry entries cleanly.

---

## 2. Cinema Player Controls & HUD

- **Smooth Auto-Hiding HUD**: During video playback, controls fade away gracefully after your configured delay (default `3s`) and hide the overlay window completely (`0.0 ms` UI CPU overhead). Move the pointer, scroll the wheel, click, right-click, or press any key to wake immediately; press **`Esc`** in windowed mode to hide the HUD on demand.
- **Audio-Only Studio Stage**: Playing `.flac`, `.mp3`, `.wav`, `.opus`, or `.m4a` files presents a calm Obsidian studio backdrop with format badge and duration, smoothly centering when transport controls fade away.
- **Time Display Toggle**: Click the right timestamp (`-09:59`) to toggle between **remaining time** and **total duration** (persisted automatically; also configurable in **Settings → Appearance**).
- **Chapter Markers & Preview**: Embedded chapters render subtle markers along the scrubber track with hover time + chapter title preview. Step chapters with **`[`** / **`]`** (or `Ctrl+PageUp/PageDown`), or jump via **`More → Chapters`**.
- **Audio & Subtitle Sync**: Switch tracks or nudge synchronization (`±100 ms` subtitles / `±50 ms` audio) with one-click **Reset (0 ms)** in the **Subtitles** and **Audio** popovers, or quick-cycle with **`C`** / **`Shift+C`** and **`A`**.
- **Aspect Ratio & Window Size Presets**: Open **`More`** to switch aspect ratios (`Auto`, `Fill`, `16:9`, `16:10`, `4:3`, `2.35:1`, `2.39:1`, `1:1`) or resize the window cleanly to **`50%` / `100%` / `150%` / `Fit` / `±10%`** (bounded to your monitor's work area).
- **Screenshots**: Press **`S`** (or **`More → Save frame screenshot`**) to save a PNG frame to `%USERPROFILE%\Pictures\Cineveil` and click **Show in folder** on the confirmation toast to reveal it directly in Windows Explorer.
- **Play Queue & Durable Playlists**: Click the Queue icon (`Q`) to reorder items, jump, remove, clear, toggle Shuffle / Repeat (`Off` / `All` / `One`), or **Save** the queue as a durable playlist.

---

## 3. Keyboard & Mouse Shortcuts

Press **`?`** or **`F1`** inside Cineveil at any time to view the in-app shortcuts reference.

| Input | Action |
| :--- | :--- |
| `Space` (tap) / `K` / Click video | Play / Pause |
| `Space` (hold `≥500 ms`) | Boost speed to `2×` (`4×` if already `≥2×`); restores on release or window blur |
| `Left` / `Right` or `J` / `L` | Seek backward / forward (default `10s`, customizable in Settings) |
| `Shift+Left` / `Shift+Right` | Fine seek (`0.2×` step) |
| `Ctrl+Left` / `Ctrl+Right` | Large seek (`2×` step) |
| `Up` / `Down` or Mouse Wheel | Adjust volume `±5%` (works even while HUD is hidden) |
| `M` | Toggle Mute |
| `Shift+<` / `Shift+>` | Step playback speed `±0.25×` |
| `,` / `.` *(while paused)* | Step backward / forward 1 video frame |
| `C` / `Shift+C` | Cycle subtitle track forward / backward |
| `A` | Cycle audio track |
| `[` / `]` or `Ctrl+PgUp/PgDn` | Previous / Next chapter (restarts current chapter if `>3s` in) |
| `Shift+P` / `Shift+N` | Previous / Next item in Play Queue |
| `0`–`9` / `Home` / `End` | Jump to `0%`–`90%` / start / end |
| `Alt+1` / `Alt+2` / `Alt+3` / `Alt+4` | Resize window to `50%` / `100%` / `150%` / `Fit` |
| `Ctrl+−` / `Ctrl+=` | Resize window `−10%` / `+10%` |
| `F` / `F11` / Double-click video | Toggle Borderless Fullscreen |
| `P` | Toggle Always-on-Top Picture-in-Picture mini window |
| `S` | Save frame screenshot to `Pictures\Cineveil` |
| `Esc` | Close modal/popover/queue, exit Fullscreen, or hide HUD immediately |
| `B` | Return to Home Screening Room (with floating Mini-Player dock) |
| `Ctrl+O` / `Ctrl+U` / `Ctrl+V` | Open file(s) / Open stream URL / Paste path or URL from clipboard |
| `Q` / `I` / `Ctrl+,` / `?` (`F1`) | Play Queue / Media Information / Settings / Keyboard Shortcuts |
| Right-click video / media card | Context menu (or wake HUD if hidden) |
| Hardware Media Keys | Play/Pause, Stop, Next, Previous, Volume Up/Down/Mute |

---

## 4. Settings, Materials & Accessibility

Settings (`Ctrl+,`) are grouped into five tabs with explicit scope badges (**Immediate**, **Live / Next file**, or **Restart required**) and a one-click **Restore defaults** button:
- **Appearance**: Choose **Glass effect** (**Full**, **Reduced**, or **Solid** zero-alpha slate), toggle **Reduce motion** (honors Windows system setting automatically), set **Hide controls delay**, and pick default remaining vs total time display.
- **Playback**: Configure resume behavior (prompt toast vs auto-resume for media `>60s`), neighboring folder auto-enqueue, rewind/forward step seconds, maximum volume cap (`100%`–`200%`), and Recent history visibility.
- **Subtitles & Audio**: Set preferred subtitle languages (e.g., `zh,en`) and external subtitle auto-discovery.
- **Video Engine**: Switch hardware decoding (`Auto-Safe`, `D3D11VA`, `Software`) live without restarting, and toggle HDR colorspace pass-through hint.
- **System**: Register or unregister per-user Windows `HKCU` file associations.

---

## 5. Troubleshooting

- **`libmpv-2.dll` not found**: Keep `libmpv-2.dll` beside `cineveil.exe` (or configure `CINEVEIL_LIBMPV_PATH`). For security against Windows DLL hijacking, Cineveil intentionally does not load `libmpv-2.dll` from the current working directory.
- **Legacy GPU compatibility**: Cineveil uses `vo=gpu-next` (`d3d11`) with automatic `vo=gpu` fallback. You can also switch Hardware Decode to **Software** live in **Settings → Video Engine**.
- **Corrupt database or settings**: If power loss damages `cineveil.db`, Cineveil backs it up (`.corrupt`), salvages durable playlists row by row, and recreates a healthy database automatically. Corrupt `settings.json` is quarantined to `settings.json.corrupt` and reset to safe defaults.
- **WebView2 Runtime**: Pre-installed on Windows 11. On Windows 10 systems without it, install the official Microsoft Edge WebView2 Evergreen Runtime.
