# Cineveil Feature Parity & Scope Matrix

This document provides an honest, verified account of Cineveil's implemented Windows-first playback workflows relative to the upstream architectural inspiration (`Screenbox@872c85e1`), explicitly separating delivered capabilities from intentionally deferred or out-of-scope features.

## Core Playback & Rendering

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Native GPU video rendering (`vo=gpu-next`, `d3d11`) | **Delivered** | `cineveil-engine` + `libmpv-2.dll` (`gpu-next` with automatic `gpu` fallback); verified 4K60/4K30 0 dropped frames |
| Hardware video decoding (`d3d11va` / `auto-safe` / software) | **Delivered** | User-selectable in Settings; verified `d3d11va` on H.264 1080p, HEVC 4K 10-bit, AV1 1080p, HDR10 PQ 4K |
| HDR10 metadata detection & tone mapping | **Delivered (display output unverified)** | `libplacebo` BT.2390 tone-mapping + `target-colorspace-hint=yes` + HUD `HDR` badge; physical HDR monitor pass-through mode not verified on current host |
| Variable playback speed (`0.25×`–`4×`) + Press-and-hold `Space` (`2×`/`4×`) | **Delivered** | `ControlsState` (`CONTROLS-INTERACTION-001`) + keyboard & popover controls |
| Frame-by-frame stepping (`.` / `,` when paused) | **Delivered** | `mpv` `frame-step` / `frame-back-step` |
| Aspect ratio switching (`Auto`, `16:9`, `16:10`, `4:3`, `2.35:1`, `2.39:1`, `1:1`) | **Delivered** | `video-aspect-override` via More menu & OSD |
| Audio tracks, volume (`0–200%`), mute, audio delay (`±50ms`) | **Delivered** | Audio popover + mouse wheel + keyboard (`Up`/`Down`/`M`) |
| Embedded & external subtitles (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`, `.sup`) | **Delivered** | Auto-discovery (`SUBTITLE-MATCH-001`), preferred language selection, hot drag-drop onto active video, manual picker, subtitle delay (`±100ms`), warm-amber active HUD indicator |
| Chapter markers & scrubber preview tooltip | **Delivered** | Sanitized chapters (`CHAPTER-SANITIZE-001`, Screenbox #992 guard), scrubber tick marks, hover time + chapter title |
| Network stream playback (HTTP/HTTPS/RTSP/HLS) | **Delivered** | Open URL modal (`Ctrl+U`), HLS `.m3u8` pass-through guard (`M3U-EXPAND-001`) |
| M3U / M3U8 local playlist parsing | **Delivered** | `M3U-EXPAND-001` BOM/CRLF/EXTINF/relative path expansion |

## Library, Queue & Persistence

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Play Queue (reorder/jump/remove/clear, Shuffle bijection, Repeat None/List/One) | **Delivered** | `PlayQueue` (`QUEUE-NAV-001`, `QUEUE-SHUFFLE-001`), slide-over Queue drawer |
| Single-file neighboring folder auto-enqueue | **Delivered** | Optional Settings toggle (`enqueue_neighboring_files`), uses `discover_neighboring_media` |
| Resume playback across restarts (`>60s` media, `>30s` watched, `<dur-10s`) | **Delivered** | `ProgressTracker` (`PLAYBACK-RESUME-001`) + SQLite WAL + prompt toast or auto-resume setting |
| Durable user playlists (save from queue, play, delete) | **Delivered** | SQLite `playlists`/`playlist_items` protected against cache-schema rebuilds + row-by-row corruption salvage (`PERSIST-SQLITE-001`) |
| Recent Media history (100-entry pruned, clearable) | **Delivered** | SQLite `recent_entries` + duration badges + cached video posters |
| On-demand local folder library scan (cancellable, zero background service) | **Delivered** | Background thread scan with atomic cancel token; incremental windowed UI pagination (`120` per page) |
| Bounded on-disk thumbnail cache | **Delivered** | `ThumbnailCache` (`64 MiB` / `256` files LRU cap), atomic commit, strict 16-hex key validation, lazy GPU capture via `libmpv` (zero FFmpeg runtime dependency) |

## Windows 11 Desktop Integration

| Capability | Status | Implementation & Verification |
| :--- | :--- | :--- |
| Native Windows 11 chrome, Snap, DPI scaling (`100%`–`200%+`), borderless fullscreen | **Delivered** | `tao` + DWM dark chrome + DirectComposition owned overlay (`DEC-0004`); verified @ 4K 175% DPI |
| Drag-and-drop files, folders, and hot-dropped subtitles | **Delivered** | `WindowEvent::DroppedFile` |
| Native Win32 Open File / Subtitle / Folder dialogs | **Delivered** | `GetOpenFileNameW` & `SHBrowseForFolderW` (with proper `CoTaskMemFree`) |
| Hardware media keys (`Play/Pause`, `Next`, `Prev`, `Stop`, `Volume`) | **Delivered** | `WM_APPCOMMAND` native Win32 hook (`cineveil-platform`) |
| System sleep/suspend safety & display-change overlay resync | **Delivered** | `WM_POWERBROADCAST` (`PBT_APMSUSPEND`) pauses & flushes resume state; `WM_DISPLAYCHANGE` resyncs overlay |
| Display keep-awake during active video playback | **Delivered** | Ref-counted `SetThreadExecutionState` (`DisplayKeepAwake`), released on pause/idle/audio-only/drop |
| Always-on-top Picture-in-Picture mini window | **Delivered** | Compact floating window toggle (`P` or toolbar button) with remembered size restore |
| Frame screenshot capture to `%USERPROFILE%\Pictures\Cineveil` | **Delivered** | `S` key or More menu, toast feedback |
| Per-user Windows file associations (`HKCU`, no admin required) | **Delivered** | One-click registration in Settings (`HKCU\Software\Classes`) |
| Portable mode (`portable.flag` / `--portable`) & CLI file launch | **Delivered** | Self-contained `<exe_dir>/data` alongside standard `%LOCALAPPDATA%\Cineveil` |
| Accessibility, reduced motion, & low-cost glass fallbacks (`Full` / `Reduced` / `Solid`) | **Delivered** | Full ARIA labels, keyboard focus rings, zero-blur `Solid` fallback, `prefers-reduced-motion` |

## Explicitly Deferred / Out of Scope (v0.1)

| Feature | Reason |
| :--- | :--- |
| **Xbox / Gamepad console UI** | Out of scope for Windows desktop v0.1 (`TASK.md` Section 01) |
| **Chromecast / DLNA network casting** | Deferred post-v0.1 to keep core binary lean and zero-daemon |
| **Lively Wallpaper / audio visualizer plugins** | Explicitly excluded to preserve low idle GPU/RAM footprint |
| **Microsoft Store / MSIX / auto-updater** | Offline-only portable ZIP distribution is the v0.1 delivery target; no background update services |
| **Full WinRT SMTC metadata thumbnail publishing** | Hardware media keys (`WM_APPCOMMAND`) are implemented natively; full WinRT `SystemMediaTransportControls` session overlay metadata is deferred post-v0.1 |
