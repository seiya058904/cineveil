# Cineveil Session Handoff

## Current Snapshot

- **Branch**: `main`
- **Last Verified Commit**: `4beb233` (Stage 0) -> Stage 1 gate commit immediately next
- **Current Stage**: Stage 1 complete -> entering **Stage 2 (Typed Rust Core & Persistence Rebuild)**
- **Checks Verified**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `stage1_probe` (7 real synthetic media tests + rapid 5-switch): ALL PASS
  - `cineveil-app --mode owned --test-transitions` (live 4K HEVC `vo=gpu-next` + `hwdec=d3d11va` + 175% DPI + resize + borderless fullscreen + IPC click): PASS (`dropped=0`)

## Key Architectural Decisions (Locked)

1. **Workspace Layout**: `crates/cineveil-core` (engine-agnostic pure domain & SQLite persistence), `crates/cineveil-engine` (isolated dynamic `libmpv-2.dll` FFI + mockable playback trait), `crates/cineveil-platform` (Win32 DWM, owned overlay sync, keep-awake, SMTC, dialogs), `crates/cineveil-app` (desktop binary + embedded lightweight frontend UI).
2. **Rendering Architecture (`DEC-0004`)**: Native Win32 `MainHWND` running `libmpv` `vo=gpu-next` (`gpu-api=d3d11`, `hwdec=auto-safe`, `vo=gpu` fallback) + owned transparent DirectComposition `wry` WebView2 overlay (`WS_EX_NOREDIRECTIONBITMAP`, zero GDI redirection, hidden cleanly during immersive playback for unobstructed DXGI Direct Flip & HDR safety).

## Next Exact Actions (Stage 2)

1. Commit Stage 1 (`feat: validate native playback and rendering architecture`).
2. Rebuild all verified Stage 0 behavioral contracts in `cineveil-core` with clean typed modules:
   - `media`: media extensions (`FilesHelpers`), location normalization (`QueueOrigin::normalize_location`), selective metadata merge (`MergeSelective`), genre split/match, engine option sanitizer, touchpad delta detector (`TouchpadHelper`).
   - `chapters`: chapter sanitizer (`CHAPTER-SANITIZE-001`) matching all 12 upstream Screenbox test vectors + `proptest` invariants.
   - `subtitles`: external subtitle skeleton + 3-token fallback matcher & preferred language selector (`SUBTITLE-MATCH-001`).
   - `playlist`: M3U/M3U8 expander with HLS manifest pass-through guard (`M3U-EXPAND-001`).
   - `queue`: slot-identity `PlayQueue` (`QueueSlotId`, `QueueOrigin`, duplicate items), `RepeatMode` (`None|Track|List`), `CanNext`/`CanPrevious`/5s-previous-restart/`HandleMediaEnded`, seeded Fisher-Yates shuffle + live-edit `ShuffleBackup` (`Remove`/`Replace`/`Add`/`Reset`) + restore + wrap-around prefetch indices (`QUEUE-NAV-001`, `QUEUE-SHUFFLE-001`, `QUEUE-ORIGIN-001`).
   - `progress`: strict LRU (`capacity=64`) playback progress tracker + exact `>60s` / `>30s` / `<duration-10s` / `>5s` save/clear/preserve policy (`PLAYBACK-RESUME-001`).
   - `playback`: typed `PlaybackEngine` trait + `PlaybackController` actor/state machine with `SessionGeneration` fencing, 50ms duration debounce, clamped seek, paused seek notification, controls auto-hide state machine, and deterministic mock engine (`PLAYBACK-STATE-001`, `CONTROLS-INTERACTION-001`).
   - `persistence`: SQLite `Database` (`rusqlite` bundled, WAL, `foreign_keys=ON`, `busy_timeout=5000ms`), rebuildable cache drift recovery, non-destructive `PRAGMA user_version` durable migrations, atomic recent upsert + 100-entry prune, and **strict `SQLITE_CORRUPT`/`SQLITE_NOTADB` quarantine + row-by-row playlist salvage** (`PERSIST-SQLITE-001`) with real page-corruption tests mirroring Screenbox `DatabaseServiceTests`!
   - `settings`: typed persistent settings store (JSON/SQLite backed, resilient to corrupt settings files with backup & defaults).
3. Verify with frozen upstream oracle fixtures + `proptest` property tests + real `libmpv` integration tests + `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test --workspace`.
4. Commit Stage 2 (`feat: implement typed Rust playback and persistence core`, split cleanly if helpful).
