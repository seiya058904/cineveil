# Cineveil Development Progress

> Maintained continuously per `TASK.md` Section 09. Updated immediately after every verifiable unit of work.

## Overall Stage Status

| Stage | Name | Status | Gate Commit | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 0** | Source Archaeology & Behavioral Contracts | **Completed** | `4beb233` | Pinned Screenbox `872c85e1`, audited `rust-anything v5.1.1` & `fast-anything v1.6.0`, wrote 5 upstream docs + 11 contracts |
| **Stage 1** | Technical Feasibility & Rendering Prototype | **Completed** | `387d6f3` | Proven `libmpv-2.dll` (`vo=gpu-next` + `d3d11va`) on H.264/HEVC 4K/AV1/HDR10/Unicode/corrupt + DirectComposition owned overlay @ 175% DPI, 0 dropped frames |
| **Stage 2** | Typed Rust Core & Persistence Rebuild | **Completed** | `2813a55` | All 11 contracts implemented in `cineveil-core` + `PlaybackBackend` for `MpvEngine`; 41/41 tests passing (oracle, `proptest`, SQLite page-corruption salvage, live `libmpv` integration) |
| **Stage 3** | Independent Cinematic UI & Interaction | **Completed** | `a794085` | Zero-dependency embedded HTML/CSS/JS cinema HUD (`cineveil://`), original Cineveil SVG identity, live 4K 175% DPI visual verification across 8 states (0 dropped frames); caught & fixed telemetry modal IPC recursion and 6 visual polish defects |
| **Stage 4** | Windows-First Daily Playback Workflows | **Completed** (pending commit) | *(next)* | Bounded on-disk LRU `ThumbnailCache` (`64 MiB` / `256` files) with lazy `libmpv` JPEG capture & `/thumb/<key>.jpg` protocol, single-file neighbor auto-enqueue, original 48×48 Cineveil window icon, incremental library pagination, recent duration badges, Win32/desktop/thumbnail unit tests (47/47 passing), `docs/FEATURE_MATRIX.md` |
| **Stage 5** | Performance Optimization & Adversarial Audit | Pending | — | Multi-round reproducible benchmarks, memory/frame-time/seek latency, fault injection, Unicode/long paths, security audit |
| **Stage 6** | Verified Windows x64 Portable Release | Pending | — | Self-contained portable ZIP + DLLs, SHA-256, clean-env launch check, third-party notices, CI workflow, user guide & real screenshots |

## Stage 4 Verification Ledger

- **Delivered Daily Workflows**:
  - Bounded on-disk LRU thumbnail cache (`crates/cineveil-core/src/thumbnails.rs`: 64 MiB / 256 files, atomic staging commit, strict 16-char lowercase hex key validator blocking path traversal) + lazy GPU frame snapshot via `libmpv` (zero external FFmpeg runtime dependency) + `/thumb/<key>.jpg` same-origin protocol serving real video posters onto Home Recent/Library cards.
  - Caught & fixed live WebView2 custom-scheme bug during visual verification: absolute `cineveil://localhost/thumb/...` failed to load on Windows WebView2; switching to same-origin `/thumb/{key}.jpg` + `onerror` graceful fallback rendered crisp live JPEG posters immediately (verified visually on `home_thumbs_v2_view.png`).
  - Single-file neighboring folder auto-enqueue (`open_user_locations` -> `discover_neighboring_media` + Settings toggle), original programmatic 48×48 RGBA Cineveil titlebar/taskbar icon, incremental library pagination (`120` items/page), Recent duration persistence (`controller.rs`), per-user `HKCU` file associations, native Win32 dialogs (`GetOpenFileNameW`, `SHBrowseForFolderW` with `CoTaskMemFree`), `WM_APPCOMMAND` hardware media keys, `WM_POWERBROADCAST` suspend pause/flush, `WM_DISPLAYCHANGE` resync, Always-on-Top PiP, and explicit parity/deferred scope matrix (`docs/FEATURE_MATRIX.md`).
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (47/47: `cineveil-core` 43, `cineveil-platform` 3, `cineveil-engine` live `libmpv` 1)
  - Standalone crate check `cargo test -p cineveil-platform`: PASS (caught & added explicit `Win32_Security` feature in `Cargo.toml`)

## Stage 3 Verification Ledger

- **Visual Design & Identity**:
  - Original Cineveil brand mark ([assets/cineveil-icon.svg](../assets/cineveil-icon.svg)) and cool slate-teal near-black palette (`#0d1216` / `#1a2228` / `#13191e`) with singular warm amber (`#f3c43c`) active accent; zero macOS chrome, zero SaaS clutter, zero third-party network assets.
  - Low-cost glass fallbacks (`full` / `reduced` / `solid`) + OS & app `reduced-motion` support + `color-scheme: dark` custom scrollbars & cinema pill toggle switches.
  - Complete views implemented and wired over typed JSON IPC (`crates/cineveil-app/src/ipc.rs`): Home (Recent / Library / Playlists / Search / Empty state), Immersive Player HUD (3 center glass orbs, floating scrubber with chapter ticks & hover tooltip, low-density bottom toolbar, volume/speed/subtitles+delay/audio+delay/more popovers, OSD & resume/error toasts), slide-over Queue drawer, Media Info modal, Settings modal, Open URL modal, Save Playlist modal.
- **Live Real-App Verification on Host (Windows 11, 3840×2160 @ 175% DPI, RX 7900 XT)**:
  - Captured and visually inspected real `cineveil-app.exe` renders across all 8 states:
    1. `home_empty` — clean empty screening-room stage, zero clipping.
    2. `player_cinema` (`cineveil_ambient_cinema_1080p.mp4`) — `vo=gpu-next hwdec=d3d11va 1920x1080 dropped=0`, >82% uncluttered video canvas, crisp 3-orb cluster & floating scrubber.
    3. `player_4k_subs` (`sample_multitrack_4k_hevc.mkv`) — `vo=gpu-next hwdec=d3d11va 3840x2160 dropped=0`, live Chinese ASS subtitle rendering, warm-amber active CC chip, visible chapter tick marks at 33% & 66%.
    4. `queue_drawer` — single-row action tools (`Shuffle | Repeat Off | Add | Save | Clear`), active item highlight, top bar cleanly fades out with zero overlap.
    5. `media_info` — real `libmpv` telemetry (`gpu-next`, `d3d11va`, HEVC 3840×2160, 0 dropped frames). **Real bug caught & fixed during live capture**: `case "telemetry"` called `openMediaInfoModal()`, re-emitting `request_telemetry` in an infinite IPC loop; split into pure `renderMediaInfoModal()`.
    6. `settings` — custom dark scrollbar + warm-amber pill toggle switches verified after removing inline JS checkbox sizing override.
    7. `home_recent` — clean `parent · EXT` metadata subtitle + tooltip + duration badge + resume progress bar.
    8. `transitions` — live resize (`1280×740`) -> borderless fullscreen -> restored on 4K HEVC 10-bit with `dropped=0`, exit code 0.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (41/41)

## Stage 2 Verification Ledger

- **Upstream Reference**: `huynhsontung/Screenbox@872c85e14556ba7b1cd354996e93438186253c4f`
- **Migration Analysis Tool**: `rust-anything v5.1.1` (`cd835764c9c8959eeb98b708ad5c398a57b69317`, static `analyze`) + frozen C# oracle vectors & `proptest` suites (not a runtime dependency).
- **Contracts Verified**:
  - `MEDIA-HELPERS-001` & `QUEUE-ORIGIN-001` (`media.rs`): 6 tests (location normalization, genre split/match, arg tokenize/sanitize/roundtrip, mpv injection allowlist, selective metadata merge, touchpad detector).
  - `CHAPTER-SANITIZE-001` (`chapters.rs`): 7 oracle tests (incl. Screenbox #992) + `proptest` non-overlap/bounds invariant.
  - `SUBTITLE-MATCH-001` (`subtitles.rs`): 4 tests (strict skeleton, 3-token fallback, regex-metachar/Unicode safety, preferred language selection).
  - `M3U-EXPAND-001` (`playlist.rs`): 2 tests (HLS pass-through guard + BOM/CRLF/EXTINF/relative resolution).
  - `QUEUE-NAV-001` & `QUEUE-SHUFFLE-001` (`queue.rs`): 4 oracle tests + `proptest` seeded Fisher-Yates bijection & restore.
  - `PLAYBACK-RESUME-001` (`progress.rs`): 2 oracle tests (exact `>60s` / `>30s` / `<dur-10s` / `>5s` thresholds + strict LRU 64) + `proptest` capacity invariant.
  - `CONTROLS-INTERACTION-001` (`controls.rs`): 3 tests (auto-hide blockers + 400ms synthetic pointer guard, press-and-hold 2x/4x speed, cumulative relative seek anchor).
  - `PERSIST-SQLITE-001` (`persistence.rs`): 4 tests (WAL/FK CRUD + 100-entry recent prune, cache drift without playlist loss, readonly `.corrupt` timestamped fallback, real page-level `0xFF` corruption playlist salvage).
  - `PLAYBACK-STATE-001` (`controller.rs`, `cineveil-engine`): 3 mock-backend controller tests (generation fencing, SQLite auto-resume, preferred subtitle + list repeat) + 1 live `libmpv-2.dll` integration test (caught & fixed non-atomic `StateChanged(Error)` before `MediaFailed`).
  - `settings.rs` & `library.rs`: atomic save + corrupt settings quarantine + cancellable folder scan & companion subtitle discovery.
- **Intentional Differences vs Upstream**:
  1. `ProgressTracker::update` always promotes updated entries to MRU front immediately (fixing Screenbox's 2-update quirk).
  2. `PlaybackBackend` enforces monotonic `SessionGeneration` fencing on all async events.
  3. `is_safe_mpv_option_name` blocks dangerous script/IPC/config injection options.
  4. Subtitle extension matcher adds `.ssa` and `.sup` alongside `.srt/.vtt/.ass/.idx/.sub`.
- **Checks Executed**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: PASS (41 passed, 0 failed)
  - FFI/`unsafe` audit: all `unsafe` blocks remain strictly isolated in `cineveil-engine/src/ffi.rs` and `cineveil-platform/src/win32.rs` with documented `// SAFETY:` comments; **zero `unsafe`** in `cineveil-core`.
