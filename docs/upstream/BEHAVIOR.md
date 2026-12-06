# Upstream Behavioral Specification & Cineveil Refinements

> Every behavior below is tagged with its provenance status:
> - **[Verified]**: Directly verified from Screenbox commit `872c85e14556ba7b1cd354996e93438186253c4f` source and/or `Screenbox.Core.Tests`.
> - **[Inferred]**: Reasoned from upstream architecture where runtime execution was not observed directly.
> - **[Cineveil Design]**: Intentional improvement or Windows desktop-native adaptation documented clearly against upstream behavior.

---

## 1. Playback State Machine & Native Threading

- **[Verified]** Core playback states (`VlcMediaPlayer.cs`): `None` (stopped/idle), `Opening`, `Buffering`, `Playing`, `Paused`, plus error (`EncounteredError` -> `MediaFailed` + `None`) and `EndReached` -> `MediaEnded` + `None`.
- **[Verified]** Duration fluctuation tolerance (`VlcMediaPlayer.cs:55`): `NaturalDuration` ignores jitter `<= 50ms` to avoid UI thrashing.
- **[Verified]** Seeking semantics (`VlcMediaPlayer.cs:62-91`, `SeekBarViewModel.cs:232-348`):
  - Clamp target position to `[0, NaturalDuration]`.
  - If seeking while paused, immediately emit `PositionChanged` so UI updates even when engine does not emit periodic ticks.
  - Interactive scrubbing debounces engine seek calls (`50ms`), while explicit chapter/resume/jump commands seek immediately without debounce.
  - If player is at `Ended` and user seeks to `< NaturalDuration`, replay/reopen cleanly before applying seek.
  - Continuous relative seek gestures track an `_originalPosition` anchor (reset after `1s` idle or direction reversal) to display cumulative OSD delta (`+00:30`).
- **[Verified]** Threading invariant (`ADR-0003`, `VlcMediaPlayer.cs:411-420`): Never invoke re-entrant engine control methods (`stop`, `play`, `loadfile`) synchronously inside native engine callbacks; dispatch onto an async actor/command queue.
- **[Cineveil Design]** Add monotonic **`SessionGeneration` (`u64`)** tagging on every open/load command and engine event so stale async events from a previously closing media item can **never** pollute a newly opened playback session.

---

## 2. Playback Progress Persistence & Resume Rules

- **[Verified]** Bounded progress store (`PlaybackProgressTracker.cs:16-92`):
  - In-memory LRU-like list capped at **64 entries** (`Capacity = 64`), flushed atomically to SQLite `playback_progress(location, position_ticks)` in a single transaction on suspension/exit and periodic saves.
  - Upstream quirk observed (`PlaybackProgressTracker.cs:62-75`): updating an existing non-cached entry modifies its position in place without promoting it to index 0 until the second consecutive update. **[Cineveil Design]**: Always promote updated entries to most-recently-used (index 0) on every update so eviction is strictly deterministic LRU.
- **[Verified]** Recording threshold rules (`SeekBarViewModel.cs:468-483`):
  1. Skip if `PersistPlaybackPosition == false`, no active item, or `NaturalDuration <= 60s` (`TimeSpan.FromMinutes(1)`).
  2. Throttle updates to at least `> 3s` since `LastUpdated` (still flush on pause/close/switch in Cineveil so abrupt close never loses progress!).
  3. If `position > 30s` **and** `position + 10s < NaturalDuration`: **upsert** `(location, position)`.
  4. Else if `position > 5s` (i.e., `5s < position <= 30s` OR within the last `10s` of playback): **remove** saved progress so completed or restarted items do not falsely resume.
  5. Else (`position <= 5s`): **leave saved progress untouched** so opening a media file before resume kicks in never erases its saved bookmark.
- **[Verified]** Restore rules (`SeekBarViewModel.cs:267-298, 358-368`):
  - On media open, if `PersistPlaybackPosition == true` and saved `lastPosition > 0`:
    - If `RestorePlaybackPosition == true` (auto-resume): apply seek immediately if playing/seekable, else store `_pendingResumePosition` and apply once state transitions out of `None`/`Opening` and `CanSeek` is true.
    - Else (prompt mode): emit a non-intrusive toast notification showing the formatted timestamp and a one-click "Resume" action.

---

## 3. Play Queue, Shuffle, Repeat, Navigation & Per-Item Origins

- **[Verified]** Slot identity vs canonical media (`ADR-0004`, `QueueSession.cs`): Each queue slot has its own slot identity and optional `QueueOrigin`, allowing duplicate media items in the same queue or playlist without identity collision.
- **[Verified]** Repeat modes (`PlaybackControlService.cs`): `None`, `Track`, `List`.
  - `CanPrevious`: `true` whenever `items.len() > 0 && current_index >= 0`.
  - `Previous` behavior (`PlayQueueCoordinator.cs:373-395`): If `Playing` and `position > 5s`, restart current item (`position = 0`); else navigate to `current_index - 1` (or wrap to `items.len() - 1` if `RepeatMode::List`; if at index `0` with no repeat, restart current item).
  - `CanNext`: `false` if empty or `current_index < 0`; `true` if `RepeatMode::List`, or single-item queue with neighboring files available, or `current_index + 1 < items.len()`.
  - `HandleMediaEnded`: `RepeatMode::Track` replays current track; `RepeatMode::List` wraps last item to index `0`; `RepeatMode::None` advances to `current_index + 1` if available, else stops.
- **[Verified]** Shuffle & exact backup restore (`QueueService.cs:353-508`):
  - Enabling shuffle snapshots `ShuffleBackup { original_items, removals: [] }` and runs Fisher-Yates shuffle.
  - When `preserve_index` is valid, removes the active slot before shuffling the rest and inserts it at index `0` (`current_index = 0`).
  - While shuffled, live queue mutations update `ShuffleBackup`: removals append to `removals`; replacements swap matching slots in `original_items`; adding a brand-new item invalidates `ShuffleBackup` (`None`); clearing/resetting clears `ShuffleBackup`.
  - Disabling shuffle restores `original_items` filtered by `removals`, re-locating `current_item` by slot identity.
  - **[Cineveil Design]**: Accept an explicit injectable RNG / fixed seed (`shuffle_with_seed`) for deterministic differential & property testing while using OS randomness in production.
- **[Verified]** Buffer prefetch window (`QueueService.cs:440-468`): Computes a 5-slot sliding window `[current-2 .. current+2]` clamped to bounds, adding wrap-around boundary index (`len-1` or `0`) when `RepeatMode::List`.
- **[Verified]** Queue origins & recent deduplication (`QueueOrigin.cs`, `RECENT_MEDIA_TRACKING.md`):
  - `NormalizeLocation`: if valid absolute non-`file:` URI, preserve exact ordinal case; otherwise lowercase invariant (`to_lowercase()` for local file paths).
  - `EntryId`: `"{kind_int}|{normalize_location(source_or_title)}"`.
  - Loose multi-file drops and auto-enqueued neighboring files leave container origin unset (`TrackItemsIndividually == true`); explicit folders, `.m3u/.m3u8` playlists, saved playlists, albums, and artists carry container origins.

---

## 4. Chapters, Subtitles, M3U Playlists & Metadata Helpers

- **[Verified]** Chapter sanitization (`ChapterHelper.cs`):
  - Drop entries with `start_ms < 0` or (`natural_duration_ms > 0 && start_ms >= natural_duration_ms`).
  - Sort stably by `start_ms` ascending.
  - For each chapter `i`, compute `max_allowed`: `chapters[i+1].start_ms - start_ms`, or `natural_duration_ms - start_ms` for the last chapter when `natural_duration_ms > 0` (else `None`).
  - If `duration <= 0`, fill with `max_allowed.unwrap_or(0)`; else clamp `duration = min(duration, max_allowed)`.
  - Guarantees non-negative, non-overlapping, chronologically sorted chapters (also fixes identical-start duplicates by assigning duration `0` to the first).
- **[Verified]** External subtitle discovery (`SubtitleService.cs:138-190`):
  - Tokenize video filename stem on `[' ', '.', '_', '-', '[', ']', '(', ')', '{', '}', ',', ';', '"', '\'']`, skipping empty tokens.
  - Filter candidates to supported subtitle extensions (`.srt`, `.vtt`, `.ass`, `.idx`, `.sub`; **[Cineveil Design]**: also allow `.ssa`, `.sup`).
  - **Strategy A (Strict Skeleton)**: case-insensitive ordered subsequence match `^t1.*t2.*...$`.
  - **Strategy B (Partial Fallback)**: if Strategy A yields 0 matches and `tokens.len() > 1`, retry with the first `min(tokens.len() - 1, 3)` tokens.
- **[Verified]** Preferred subtitle selection (`SubtitleService.cs:100-129`):
  - Return `None` (`-1`) if tracks empty or preference string empty.
  - If exactly 1 track and preference string non-empty, return `Some(0)`.
  - Split preferences by `,` (omitting empty); return first track whose `language_tag` matches exactly or `language` matches case-insensitively.
- **[Verified]** M3U/M3U8 expansion (`M3uPlaylistMediaSource.cs`):
  - **HLS guard**: If file contains `#EXT-X-TARGETDURATION` or `#EXT-X-STREAM-INF` (case-insensitive), return empty list so the stream plays directly as an adaptive HLS manifest instead of expanding segments!
  - Parse `#EXTINF:<seconds>[ attrs],<title>` metadata; resolve relative paths against playlist directory; skip `#` comments and blank lines; reset `#EXTINF` state after each entry even on error.
- **[Verified]** Selective metadata merge (`MediaInfoExtensions.cs`): Populate only empty/zero/default fields in `target` from `source`, preserving already-populated fields in `target`.
- **[Verified]** Genre parsing (`GenreHelpers.cs`): Split on `,` and `;`, trim whitespace, drop empty items; case-insensitive matching.
- **[Verified]** Engine argument sanitization (`VlcArgumentHelper.cs`): Quote-aware tokenizer; keep tokens starting with `-` excluding bare `--`; round-trip formatting quotes arguments containing whitespace. **[Cineveil Design]**: Apply strict allowlist/option safety validation for any user-supplied engine options to prevent command/path injection.

---

## 5. SQLite Persistence, Cache Separation & Corruption Salvage

- **[Verified]** (`ADR-0001`, `DatabaseService.Schema.cs`, `DatabaseServiceTests.cs`):
  - Single SQLite database in WAL mode (`PRAGMA journal_mode=WAL;`), `PRAGMA foreign_keys=ON;` on every connection, busy timeout (`5000ms`).
  - **Rebuildable cache tables** (`library_folders`, `media_records`, `playback_progress`, `recent_entries`): on schema column drift (`PRAGMA table_info`), drop and recreate that cache table cleanly without touching durable tables.
  - **Durable user tables** (`playlists`, `playlist_items` with `ON DELETE CASCADE`): versioned via `PRAGMA user_version`; **never** dropped on schema mismatch; forward migrations run sequentially (`ALTER TABLE` / temp-table copy-rename); newer schema versions left untouched with a warning.
  - **Corruption recovery**: triggered **strictly** on `SQLITE_CORRUPT` (11) or `SQLITE_NOTADB` (26) — NEVER on transient `SQLITE_BUSY` / lock / I/O errors!
    1. Attempt read-only best-effort row-by-row salvage of `playlists` and `playlist_items` (tolerant of corrupt leaf pages, invalid timestamps, or damaged individual rows; preserve playlist order and duplicate paths via `(sort_order, rowid)`).
    2. Quarantine corrupt DB to `<db>.corrupt` (if read-only/conflict, fall back to `<db>.corrupt.<utc_timestamp>` without overwriting the read-only backup); delete stale `-wal`/`-shm` sidecars.
    3. Recreate fresh DB and restore salvaged playlists in a single transaction.
  - **Recent pruning**: `UpsertRecentEntry` atomically deletes optional `replace_entry_id`, upserts row, and prunes to `max_entries = 100` by `last_played DESC`.

---

## 6. Controls, Auto-Hide, OSD, Keyboard Shortcuts & Windows Integration

- **[Verified]** Controls auto-hide (`PlayerPageViewModel.cs:354-369, 710-862`):
  - Default hide delay: **3 seconds** (`ControlsHideDelay = 3`).
  - Never auto-hide while paused (when `ShowControls == true`), while seeking/dragging scrubber, when audio-only, when a popup/menu/panel is open, or while a slider has keyboard focus.
  - Hiding controls also hides mouse cursor over the video surface; pointer movement wakes controls + cursor and restarts the hide timer.
  - Brief `400ms` override guard prevents synthetic pointer-move events triggered by cursor show/hide from immediately re-opening controls.
- **[Verified]** Keyboard & pointer interactions (`PlayerPageViewModel.cs:381-691`, `TouchpadHelper.cs`):
  - `Space` / `K`: Toggle play/pause; **Press-and-hold Space (`>= 500ms`) while playing**: temporarily boosts speed to `2.0x` (or `4.0x` if already `>= 2.0x`), restoring prior speed on key-up!
  - `Left`/`Right` or `J`/`L`: Seek `-step`/`+step` (default `5s` or `10s`; `Ctrl` = `2x`, `Shift` = `0.2x`).
  - `Up`/`Down` or `+`/`-`: Volume `±5%` (clamped `[0, max_volume]`, default max `100%`, optional boost up to `200%`).
  - `M`: Mute toggle.
  - `Home`/`End` and `0`–`9`: Jump to start, end, or `0%`–`90%` of duration.
  - `Shift+.` (`>`) / `Shift+,` (`<`): Playback speed `±0.25x` clamped `[0.25x, 4.0x]`.
  - `.` / `,` while paused: Frame step forward / backward.
  - `F` / `F11` / Double-click video: Toggle fullscreen; `Esc`: Exit fullscreen / PiP / close panel.
  - Precision touchpad detection (`TouchpadHelper.cs`): Distinguishes granular touchpad wheel deltas (`|delta| < 120 || delta % 120 != 0`, with `300ms` gesture window) from notched mouse wheels (`±120`).
- **[Verified]** Display sleep prevention (`DisplayRequestTracker.cs`): Reference-counted keep-awake active only during active video playback, released on pause/stop/exit. (On Win32 desktop Rust: `SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)`.)
- **[Verified]** Drag-and-drop (`PlayerPageViewModel.cs:315-352`): Dropping a single subtitle file while media is playing loads & selects it immediately without interrupting playback; dropping media files/folders starts or enqueues playback.
- **[Cineveil Design]** Independent visual language anchored to the user's cinematic reference (`cinematic-reference.png`): cool slate-teal near-black shell, video filling >80% of the frame, centered translucent 3-button glass transport cluster (`-10s`, `Play/Pause`, `+10s`) auto-hiding cleanly on playback, slim floating scrubber with click-to-toggle remaining/total time, low-density bottom bar with centered title and warm amber active subtitle indicator, standard Windows caption/Snap/accessibility ergonomics (no macOS traffic lights), and low-cost glass fallback + HDR-safe overlay policy.
