# Cineveil Session Handoff

## Current Snapshot

- **Branch**: `main`
- **Last Verified Commit**: `387d6f3` (Stage 1) -> Stage 2 gate commit immediately next
- **Current Stage**: Stage 2 complete -> entering **Stage 3 (Independent Cinematic UI & Interaction System)**
- **Checks Verified**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS
  - `cargo test --workspace`: 41/41 PASS (`cineveil-core`: 40, `cineveil-engine` live `libmpv`: 1)

## Next Exact Actions (Stage 3 & Stage 4)

1. Commit Stage 2 (`feat: implement typed Rust playback and persistence core`).
2. **Stage 3 — Independent Flagship Cinematic UI (`crates/cineveil-app/ui/` embedded into binary, zero external network dependencies)**:
   - Anchor strictly to `cinematic-reference.png` (without copying macOS traffic lights or movie artwork):
     - Deep cool slate-teal near-black shell (`#141b20` canvas, `#192127` / `rgba(24, 32, 38, 0.90)` chrome, `1px solid rgba(255,255,255,0.07)` hairline borders).
     - Video occupies >82% of the window; centered translucent 3-button glass transport cluster (`-10s`, `Play/Pause`, `+10s`) auto-hiding cleanly on active playback (`ControlsState`), waking smoothly on pause or pointer/keyboard activity.
     - Slim floating scrubber right above bottom bar with tabular timestamps (`02:15` / `-09:59`, clickable to toggle remaining vs total), chapter tick markers & hover time/chapter tooltip, smooth draggable thumb with immediate preview feedback.
     - Low-density bottom toolbar: left circular chips (Volume + interactive popover slider, Playback Speed popover `0.25x–4x`, Aspect Ratio / Fullscreen), centered clean media title, right circular chips (Subtitles with warm amber `#f5c842` active highlight + track/external/delay popover, Audio track & delay popover, Queue drawer toggle, Mini-player / Always-on-top PiP toggle, More `...` menu for Media Info, Screenshot, Library/Home, Settings).
     - Complete views: Home / Library (Recent cards, Saved Playlists, Quick Open File / Open URL / Scan Folder, Search, Empty & Error states), Immersive Player view, Slide-over Queue panel (reorder, shuffle, repeat, remove, clear, save as playlist), Media Info modal (real codec/resolution/FPS/hwdec/HDR telemetry), Settings modal (Glass mode `Full / Reduced / Solid`, Reduced Motion, Resume policy, Subtitle language preference, Max volume, Seek steps, Keep awake, Library folders).
     - Full keyboard & focus ergonomics: `Space` (tap play/pause, hold >=500ms 2x/4x speed!), `K`, `Left`/`Right`/`J`/`L` (`Ctrl` 2x, `Shift` 0.2x), `Up`/`Down`/`+`/`-` volume, `M` mute, `0-9`/`Home`/`End` jump, `Shift+</>` speed, `,`/`.` paused frame step, `F`/`F11` fullscreen, `Esc` exit/close, `Ctrl+O` open file, `Ctrl+U` open URL, `S` screenshot, `P` PiP/always-on-top, full ARIA labels & keyboard focus rings, interruptible smooth animations respecting `prefers-reduced-motion` and app setting.
   - Visually inspect real rendered screenshots of Home, Player (paused with HUD + live 4K video), Player (active HUD hidden), Queue panel, Media Info, and Settings at 175% DPI!
3. **Stage 4 — Windows-First Productization**:
   - Native Windows file/folder open dialogs (`IFileOpenDialog` / `GetOpenFileNameW` via `cineveil-platform`), drag-and-drop (`WM_DROPFILES` / `tao` `DroppedFile` — supporting dropping video/folder AND hot-dropping `.srt`/`.ass`/`.vtt` subtitles onto active playback!), Windows SMTC hardware media keys, Always-on-Top PiP mini-window, Screenshot to Pictures/Cineveil with toast notification, single-click user-scope Windows file association helper (`.mkv`, `.mp4`, `.webm`, `.mov`, `.avi`, `.flac`, `.mp3`), Win32 `WM_POWERBROADCAST` sleep/resume pause & `WM_DISPLAYCHANGE` overlay resync, CLI file opening (`cineveil.exe <file>`), and bounded on-disk thumbnail cache.
