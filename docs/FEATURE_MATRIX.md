# Cineveil Feature Parity & Scope Matrix (`v0.3.0`)

This document provides an honest, verified account of Cineveil `v0.3.0`'s delivered Windows-first capabilities relative to the upstream architectural inspiration (`Screenbox@872c85e1`), explicitly separating delivered behavior from intentionally deferred or out-of-scope items. See [docs/refinement/UPSTREAM_PARITY.md](refinement/UPSTREAM_PARITY.md) for the full 18-area source-level audit.

## Core Playback & Rendering

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Native GPU video rendering (`vo=gpu-next`, `d3d11`) | **Delivered** | `cineveil-engine` + CWD-safe `libmpv-2.dll` (`gpu-next` with automatic `gpu` fallback); verified 4K HEVC `0` dropped frames |
| Hardware video decoding (`auto-safe` / `d3d11va` / software) | **Delivered** | Live-switchable in **Settings → Video Engine**; verified `d3d11va` on H.264 1080p, HEVC 4K 10-bit, AV1 1080p, HDR10 PQ 4K |
| HDR10 metadata detection & tone mapping | **Delivered (display output unverified)** | `libplacebo` BT.2390 tone-mapping + `target-colorspace-hint=yes` + HUD `HDR` badge; physical HDR monitor pass-through mode not verified on test host |
| Variable speed (`0.25×`–`4×`) + Press-and-hold `Space` (`2×`/`4×`) | **Delivered** | `ControlsState` (`CONTROLS-INTERACTION-001`) with `window.blur` safeguard |
| Generation-fenced seeking & cumulative seek OSD | **Delivered** | End-to-end `SeekCompleted` + `EntryGenTracker` fencing preventing scrubber snap-back and EOF races; real 4K `SeekCompleted` median `61.23 ms` |
| Frame-by-frame stepping (`.` / `,` when paused) | **Delivered** | `mpv` `frame-step` / `frame-back-step` |
| Aspect ratio switching (`Auto`, `Fill`, `16:9`, `16:10`, `4:3`, `2.35:1`, `2.39:1`, `1:1`) | **Delivered** | `video-aspect-override` + `panscan=1.0` (`Fill`) via `More` popover with OSD confirmation |
| Window size presets (`50%`, `100%`, `150%`, `Fit`, `±10%`) | **Delivered** | `Alt+1–4`, `Ctrl+−/=`, `More → Window size`; aspect-preserving & monitor work-area-clamped (`proptest` verified) |
| Audio tracks, quick cycle (`A`), volume (`0–200%`), mute, delay (`±50 ms` + Reset) | **Delivered** | Audio popover + hidden-HUD mouse wheel + keyboard (`↑`/`↓`/`M`/`A`) |
| Embedded & external subtitles (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, `.sup`) | **Delivered** | Auto-discovery (`SUBTITLE-MATCH-001`), preferred languages, quick cycle (`C`/`Shift+C`), hot drag-drop, delay (`±100 ms` + Reset) |
| Chapter markers, hover preview & prev/next stepping (`[`/`]`) | **Delivered** | Sanitized chapters (`CHAPTER-SANITIZE-001`, Screenbox #992 guard), scrubber ticks, `More → Chapters` list, `[` / `]` stepping |
| Serene Audio-Only studio backdrop | **Delivered** | Automatic studio card for `.flac`/`.mp3`/`.wav`/`.opus`/`.m4a` with smooth centering on HUD fade |
| Network streams (HTTP/HTTPS/RTSP/HLS) & M3U/M3U8 playlists | **Delivered** | `Ctrl+U`, `Ctrl+V` clipboard paste, HLS `.m3u8` pass-through guard (`M3U-EXPAND-001`) |

## Library, Queue & Persistence

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Play Queue (reorder/jump/remove/clear, Shuffle bijection, Repeat `Off`/`All`/`One`) | **Delivered** | `PlayQueue` (`QUEUE-NAV-001`, `QUEUE-SHUFFLE-001`), slide-over Queue drawer with HUD reflow, `Shift+P`/`Shift+N` nav |
| Single-file neighboring folder auto-enqueue | **Delivered** | Optional Settings toggle (`enqueue_neighboring_files`), preserving per-item Recent origins |
| Resume playback across restarts (`>60s` media, `>30s` watched, `<dur-10s`) | **Delivered** | `ProgressTracker` (`PLAYBACK-RESUME-001`) + SQLite WAL + prompt toast or auto-resume setting |
| Durable user playlists (save, rename, play, confirm-delete) | **Delivered** | SQLite `playlists`/`playlist_items` with `PRAGMA synchronous=FULL` durable writes, exit WAL truncation, cache rebuild isolation, and row-by-row corruption salvage (`PERSIST-SQLITE-001`) |
| Recent Media history (100-entry pruned, individual remove, clear) | **Delivered** | SQLite `recent_entries` joined with `playback_progress`, live `duration_ms` sync, cached video posters |
| On-demand local folder library scan & relevance-ranked search | **Delivered** | Cancellable background scan, folder chips, media filter/sort, windowed pagination, Screenbox relevance scoring |
| Bounded on-disk thumbnail cache | **Delivered** | `ThumbnailCache` (`64 MiB` / `256` files LRU cap), session-fenced async `libmpv` capture, off-thread System32 GDI+ 480px JPEG downscale, atomic commit, strict 16-hex key guard |

## Visual System & Windows 11 Desktop Integration

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Obsidian Cinema Glass UI & zero generic HTML form controls | **Delivered** | `Full`/`Reduced`/`Solid` glass, `prefers-contrast: more`, `Reduce Motion`, custom accessible `components.js` + static guard |
| Smooth delayed `SW_HIDE` & hidden-HUD native interaction | **Delivered** | 230 ms fade-out (`0 ms` reduced motion), stationary-cursor `>= 2 px` guard, hidden-HUD native keyboard parity + debounced click/dblclick + wheel + right-click wake |
| Native Windows 11 chrome, Snap, high-DPI, borderless fullscreen | **Delivered** | `tao` + DWM dark chrome + DirectComposition owned overlay (`DEC-0004`); verified @ 4K 175% DPI (`420×260`–`4K`) |
| Drag-and-drop files/folders/subtitles, clipboard paste (`Ctrl+V`), native Win32 dialogs | **Delivered** | `WindowEvent::DroppedFile`, `GetOpenFileNameW`, `SHBrowseForFolderW` |
| Hardware media keys, sleep/suspend safety & display keep-awake | **Delivered** | `WM_APPCOMMAND`, `WM_POWERBROADCAST` pause/flush, `WM_DISPLAYCHANGE` resync, ref-counted `SetThreadExecutionState` |
| Always-on-top Picture-in-Picture mini window (`P`) | **Delivered** | Compact responsive toolbar down to `420×260` with remembered size restore |
| Frame screenshot capture (`S`) with native Explorer reveal | **Delivered** | Saves PNG to `%USERPROFILE%\Pictures\Cineveil`, toast **Show in folder** via native `SHOpenFolderAndSelectItems` |
| Reversible per-user Windows file associations (`HKCU`, no admin) | **Delivered** | Register / Unregister in **Settings → System**, verified via live isolated registry roundtrip test (18 extensions, 0 leftovers) |
| Portable mode (`portable.flag` / `--portable`) & CLI launch | **Delivered** | Self-contained `./data/` alongside standard `%LOCALAPPDATA%\Cineveil` |

## Explicitly Deferred / Out of Scope (`v0.3.0`)

| Feature | Disposition & Rationale |
| :--- | :--- |
| **Xbox / Gamepad console UI** | Out of scope for Windows desktop (`TASK.md` Section 01) |
| **Chromecast / DLNA network casting** | Deferred post-`v0.3.0` to keep binary lean and zero-daemon |
| **Lively Wallpaper / audio visualizer plugins** | Explicitly excluded to preserve low idle GPU/RAM footprint |
| **Microsoft Store / MSIX / auto-updater** | Offline-only portable ZIP distribution is the `v0.3.0` target; no background update services |
| **Full WinRT SMTC metadata thumbnail publishing** | Native hardware media keys (`WM_APPCOMMAND`) are delivered; WinRT SMTC shell metadata is deferred post-`v0.3.0` |
| **Video rotation (`90°`) & audio equalizer** | Deferred post-`v0.3.0` (`UPSTREAM_PARITY.md` #15) |
