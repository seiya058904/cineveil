# Third-Party Notices & License Provenance

Cineveil is licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)).

A complete automated audit of all **306** packages in `Cargo.lock` (`4` Cineveil crates + `302` third-party crates) is maintained in [docs/upstream/LICENSE_PROVENANCE.md](docs/upstream/LICENSE_PROVENANCE.md).

---

## 1. Bundled Native Media Engine (`libmpv-2.dll`)

Portable Windows x64 releases bundle a prebuilt `libmpv-2.dll` dynamic library loaded at runtime via `libloading` from CWD-safe absolute paths.

- **Project**: [mpv](https://mpv.io/) & [FFmpeg](https://ffmpeg.org/)
- **Distribution Source**: [`shinchiro/mpv-winbuild-cmake`](https://github.com/shinchiro/mpv-winbuild-cmake/releases)
- **Pinned Archive**: `mpv-dev-x86_64-20261204-git-97f1d50712.7z`
- **Archive SHA-256**: `eab23d8f7ccdc68e09c12372338a23fee8e279e6f74ddccc5b449cf2919ad201`
- **`libmpv-2.dll` SHA-256**: `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`
- **Effective License**: **GPL-3.0-or-later** (mpv + FFmpeg + libplacebo + libass + dav1d + dependency codecs; built with GPL components enabled).
- **GPL Compliance**: Cineveil itself is licensed under **GPL-3.0-or-later**. Corresponding source code for `mpv-winbuild-cmake` and its pinned upstream revisions (`git-97f1d50712`) is published at <https://github.com/shinchiro/mpv-winbuild-cmake> and <https://github.com/mpv-player/mpv>.

---

## 2. Direct Rust Workspace Dependencies

Generated directly from `cargo metadata` for Cineveil `v0.2.0` (all 302 transitive crates verified GPL-3.0-compatible: MIT, Apache-2.0, ISC, BSD, MPL-2.0, Zlib, Unicode-3.0, CC0-1.0):

| Crate | Version | License | Repository |
| :--- | :--- | :--- | :--- |
| `libloading` | `0.9.1` | ISC | https://github.com/nagisa/rust_libloading/ |
| `rand` | `0.10.4` | MIT OR Apache-2.0 | https://github.com/rust-random/rand |
| `regex` | `1.13.2` | MIT OR Apache-2.0 | https://github.com/rust-lang/regex |
| `rusqlite` *(bundles SQLite)* | `0.43.0` | MIT *(SQLite: Public Domain)* | https://github.com/rusqlite/rusqlite |
| `serde` | `1.0.229` | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `tao` | `0.38.0` | Apache-2.0 | https://github.com/tauri-apps/tao |
| `thiserror` | `2.0.21` | MIT OR Apache-2.0 | https://github.com/dtolnay/thiserror |
| `tracing` | `0.1.44` | MIT | https://github.com/tokio-rs/tracing |
| `tracing-subscriber` | `0.3.23` | MIT | https://github.com/tokio-rs/tracing |
| `windows-sys` | `0.61.2` | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| `wry` | `0.58.2` | Apache-2.0 OR MIT | https://github.com/tauri-apps/wry |

Development/testing-only crates (`proptest` `1.12.0`, `tempfile` `3.23.0`, MIT OR Apache-2.0) are not linked into release executables.

---

## 3. System Runtime Dependency (Not Bundled)

- **Microsoft Edge WebView2 Runtime**: Pre-installed on Windows 11 (and available as the Evergreen Runtime on Windows 10). Cineveil does not redistribute Chromium/WebView2 binaries.

---

## 4. Upstream Architectural Inspiration & Development Tooling

- **Screenbox** (<https://github.com/huynhsontung/Screenbox>, GPL-3.0-or-later, studied at commit `872c85e14556ba7b1cd354996e93438186253c4f`): Studied during architectural research to inform domain behavioral contracts (chapter sanitization, resume thresholds, SQLite corruption salvage, subtitle discovery, play queue semantics, relevance search, window size ergonomics). No C# code, XAML, logos, icons, or visual assets were copied into Cineveil. Cineveil is an independent project with no affiliation or endorsement.
- **rust-anything** (`v5.1.1`, MIT, commit `cd835764c9c8959eeb98b708ad5c398a57b69317`): Used offline during Stage 0 static codebase analysis only; **not** a runtime or build dependency of Cineveil.
