# Upstream Source Archaeology Index

## Pinned Upstream Revisions

| Repository | Pinned Commit SHA | Commit Date | Role in Cineveil |
| :--- | :--- | :--- | :--- |
| [huynhsontung/Screenbox](https://github.com/huynhsontung/Screenbox) | `872c85e14556ba7b1cd354996e93438186253c4f` | 2026-12-03 | Primary architectural & behavioral reference |
| [erkamyaman/rust-anything](https://github.com/erkamyaman/rust-anything) | `cd835764c9c8959eeb98b708ad5c398a57b69317` (v5.1.1) | 2026-12-06 | Static C# migration analysis & verification methodology (isolated scratch build only; **not** a runtime dependency) |
| [EL4CTEO/fast-anything](https://github.com/EL4CTEO/fast-anything) | `029942b822119bdbcb8a7762c59d257aec026a51` (v1.6.0) | 2026-12-04 | Hotspot profiling & differential benchmark methodology reference (**not** a runtime dependency) |

> Upstream reference repositories are inspected in an isolated scratch workspace outside the Cineveil repository so no upstream source files or reference screenshots are ever bundled into Cineveil's git tree.

---

## Screenbox Solution Topology (Verified)

Measured via `rust-anything v5.1.1 analyze --lang csharp` against commit `872c85e14556ba7b1cd354996e93438186253c4f`:
**6 projects, 382 C# source files (29,927 LOC), 45 test files, 51 analyzed units.**
Target framework in `Directory.Build.props`: `net11.0-windows10.0.26100.0` (UWP + CsWinRT + LibVLC.UWP + Microsoft.UI.Xaml 2.8.7).

| Project | Key Paths | LOC (C#) | Responsibility | Archaeology Coverage |
| :--- | :--- | ---: | :--- | :--- |
| `Screenbox.Core` | `Playback/`, `Coordinators/`, `Services/`, `Contexts/`, `Models/`, `MediaSources/`, `Helpers/`, `ViewModels/` | ~16,400 | Engine-agnostic contracts, LibVLC adapter, queue/recent/library coordinators, SQLite persistence, settings, pure helpers, MVVM ViewModels | **Deeply verified** (all 5 ADRs, playback, queue, resume, SQLite schema/salvage, subtitles, chapters, M3U, helpers, player shortcuts) |
| `Screenbox` | `Pages/`, `Controls/`, `Dialogs/`, `Behaviors/`, `Flyouts/`, `App.xaml.cs` | ~7,600 | UWP XAML shell, navigation frame, player page chrome, localization (ReswPlus), Sentry bootstrap | **Architectural survey** (via `PROJECT_STRUCTURE.md`, `rust-anything analyze`, and ViewModel contracts) |
| `Screenbox.UI` | `Controls/TitleBar/`, `NavigationViewEx/`, `SplitButtonEx/`, `ContentUnavailableView/` | ~1,728 | Reusable WinUI/UWP templated controls and accessibility peers | **Surveyed** (UWP XAML-specific; replaced by Cineveil's independent UI) |
| `Screenbox.VideoView` | `VideoView.cs`, `SwapChainPanelExtensions.cs` | 258 | D3D11 + DXGI `FlipSequential` `B8G8R8A8_UNorm` SwapChainPanel + WARP fallback feeding `--winrt-d3dcontext`/`--winrt-swapchain` to LibVLC | **Fully verified** (direct file read) |
| `Screenbox.Lively` | `Services/`, `ViewModels/`, `Helpers/` | ~723 | Lively Wallpaper WebView2 audio visualizer integration | **Surveyed** (deferred/dropped for v1) |
| `Screenbox.Core.Tests` | `Database/`, `Services/`, `Helpers/`, `Coordinators/`, `Models/`, `Playback/`, `ViewModels/` | 45 files | TUnit unpackaged unit & integration tests (incl. SQLite page-level corruption salvage tests) | **Deeply verified** (Chapters, Subtitles, PlaybackControl, QueueService, DatabaseService, VlcArgumentHelper, GenreHelpers) |

---

## Screenbox ADRs Reviewed (All 5 Verified)

1. **`docs/adr/0001-sqlite-persistence-and-cache-boundaries.md`**: Strict split between rebuildable cache tables (`library_folders`, `media_records`, `playback_progress`, `recent_entries`, disk thumbnails) and durable user data (`playlists`, `playlist_items`). Non-destructive `PRAGMA user_version` migrations; quarantine + best-effort salvage only on `SQLITE_CORRUPT` (11) / `SQLITE_NOTADB` (26).
2. **`docs/adr/0002-engine-agnostic-media-source-and-playback-boundary.md`**: Zero media-engine types in core domain models/coordinators; isolated engine adapter; centralized native handle disposal.
3. **`docs/adr/0003-ui-dispatcher-and-libvlc-threading-boundary.md`**: Escape native engine callbacks off internal engine threads before calling re-entrant control APIs (`Stop`/`Play`); reserve UI thread marshalling strictly for short synchronous updates.
4. **`docs/adr/0004-canonical-media-viewmodel-and-container-wrappers.md`**: Canonical media identity without cloning; thin per-context slot/card wrappers (`QueueItem`, `PlaylistItem`, `RecentItem`) so duplicate entries work cleanly and playing badges never collide across surfaces.
5. **`docs/adr/0005-viewmodel-purity-injectable-io-and-split-metadata-services.md`**: Pure logic separated from injectable I/O; split fast file/source metadata probing from live playback metadata probing.

---

## Migration Tool Audit (`rust-anything` & `fast-anything`)

### Audit Summary
- **`rust-anything` (`cd835764c9c8959eeb98b708ad5c398a57b69317`, v5.1.1)**
  - **License**: MIT (`LICENSE-MIT`).
  - **Safety**: Pure Rust crate, no root `build.rs`, `[lints.rust] unsafe_code = "forbid"`.
  - **Isolation**: Compiled into scratch target directory outside the repo (`cargo build --release --target-dir <scratch>`). **No global install, no `rust-anything setup`, no MCP/agent config mutation.**
  - **Actual C# / Windows / UWP Support (Verified via `src/lang/csharp.rs`, `src/harness_csharp.rs`, `skills/rust-anything/languages/csharp.md`, and `rust-anything doctor`)**:
    - `analyze --lang csharp`: **Works statically** via `tree-sitter-c-sharp` without `dotnet`. Successfully scanned all 382 C# files and produced risk/wave/dependency tables.
    - `record` / `diff` / `bench`: **Blocked for Screenbox** for three independent verified reasons:
      1. Local machine does not have `.NET SDK` (`dotnet`) installed (`rust-anything doctor` -> `missing dotnet`).
      2. Even with `.NET SDK`, `harness_csharp.rs` generates a plain `net<major>.0` console driver; Screenbox targets `net11.0-windows10.0.26100.0` (UWP + CsWinRT + `LibVLCSharp.UWP` + `Microsoft.UI.Xaml`).
      3. `rust-anything`'s C# bridge only supports `public static` methods on public classes (explicitly excludes instance methods, `Task`, generics, `ref`/`out`, delegates, WinRT types, and has no `shadow` or `--batch` mode).
  - **Decision**: Use `rust-anything analyze` output as static archaeology & risk inventory, and construct **frozen upstream-derived behavioral oracle fixtures + Rust differential & property-based (`proptest`) test suites** in Cineveil's workspace (per TASK.md fallback protocol).
- **`fast-anything` (`029942b822119bdbcb8a7762c59d257aec026a51`, v1.6.0)**
  - **License**: Dual MIT / Apache-2.0.
  - **Support**: Requires `dotnet run -c Release` for C# profiling/recording; used strictly as methodology reference for Stage 5 hotspot measurement and A/B benchmark discipline.

### Unverified / Out-of-Scope Areas (Explicitly Marked)
- Live execution of `Screenbox` UWP binary (not installed on this Windows host; `Get-AppxPackage *Screenbox*` returned empty — if Screenbox is unavailable for Stage 5 A/B comparison, we will explicitly report that or evaluate official portable/reference measurement options without faking numbers).
- XAML visual animations inside `Screenbox/Assets/Animations/` and Xbox gamepad navigation code paths (intentionally not ported).
- LibVLC Chromecast renderer discovery (`CastService.cs`, `RendererWatcher.cs`) and `Screenbox.Lively` WebView2 visualizers (deferred beyond v1).
