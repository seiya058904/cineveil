# License & Provenance Ledger

## Project License Policy

Cineveil is licensed under the **GNU General Public License v3.0 (GPL-3.0-or-later)** (`LICENSE` in repository root).

Per `TASK.md` Stage 0 licensing requirements:
- Cineveil deeply studies and inherits verified behavioral designs and select algorithmic semantics from **Screenbox** (licensed under **GPL-3.0**).
- We do **not** assume that re-implementing behavior in Rust removes copyleft obligations. Licensing Cineveil under **GPL-3.0** ensures complete legal compatibility with Screenbox (GPL-3.0), LGPL-2.1+/GPL-2+/GPL-3+ media engines (`libmpv` / FFmpeg / `LibVLC`), and permissive Rust/TypeScript crates (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, MPL-2.0).
- Every portable distribution will include `LICENSE`, `THIRD_PARTY_NOTICES.md`, copyright attributions, and instructions for obtaining complete corresponding source code (including media runtime sources where required by LGPL/GPL).

---

## Upstream & Reference Provenance

| Source / Asset | Version / Commit | License | Usage in Cineveil | Shipped in Product? | Compliance Obligations |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Screenbox** (`huynhsontung/Screenbox`) | `872c85e14556ba7b1cd354996e93438186253c4f` | GPL-3.0 | Behavioral specification, architecture & test oracle reference. Zero C#/XAML/brand assets copied verbatim. | No upstream binaries/assets; behavioral derivative portions covered by GPL-3.0 | Distribute Cineveil under GPL-3.0, preserve license notice, acknowledge Screenbox inspiration without implying affiliation or using Screenbox branding. |
| **Rust Anything** (`erkamyaman/rust-anything`) | `cd835764c9c8959eeb98b708ad5c398a57b69317` (v5.1.1) | MIT | Isolated local static analysis (`analyze`) during Stage 0 only. | **No** (dev-only tool in scratch dir) | None for runtime distribution; recorded in dev provenance. |
| **Fast Anything** (`EL4CTEO/fast-anything`) | `029942b822119bdbcb8a7762c59d257aec026a51` (v1.6.0) | MIT / Apache-2.0 | Performance benchmarking methodology reference only. | **No** (reference only) | None for runtime distribution. |
| **Visual Reference** (`cinematic-reference.png` from Dev Kit) | Kit archive | Design reference only (contains Tears of Steel film frame) | Internal visual composition & color/density reference only. | **NEVER** (kept strictly outside repository & builds) | Must never be committed to git or bundled into any artifact. |
| **Cineveil Brand & Icons** | Original | GPL-3.0 (original Cineveil assets) | Custom SVG icons, logo mark, CSS tokens, and UI layouts created specifically for Cineveil. | **Yes** | 100% original independent identity. |

---

## Stage 10 Full Dependency & Binary License Audit (`v0.2.0`)

Verified via `cargo metadata --format-version 1` against `Cargo.lock` (306 resolved packages):

| Component / Group | License(s) | Count / Pinned Provenance | GPL-3.0 Compatibility | Distribution Obligations |
| :--- | :--- | :--- | :--- | :--- |
| **Cineveil Workspace Crates** (`cineveil-core`, `cineveil-engine`, `cineveil-platform`, `cineveil-app`) | `GPL-3.0-or-later` | 4 crates (`v0.2.0`) | Native project license | Ship `LICENSE` (full GPL-3.0 text) + public Git repository source tag matching every Release. |
| **Resolved Rust Crate Graph** (`tao`, `wry`, `rusqlite`, `libloading`, `windows-sys`, `serde`, `tracing`, `proptest` dev-only, etc.) | Permissive (`MIT`, `Apache-2.0`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `CC0-1.0`, `Unlicense`, `MPL-2.0`, `LLVM-exception`, `LGPL-2.1-or-later`) | 302 third-party crates | **100% Compatible** (zero GPL-2.0-only, zero AGPL, zero proprietary crates) | Preserve attributions & notices in `THIRD_PARTY_NOTICES.md`. |
| **Bundled `libmpv-2.dll`** (`shinchiro/mpv-winbuild-cmake`, `mpv-dev-x86_64-v3`) | `GPL-3.0-or-later` (`mpv` + FFmpeg + `libplacebo` + `libass` + `dav1d`) | `20261204-git-97f1d50712` (API 2.7), `123,031,552` bytes, SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea` | **Compatible** | Bundle `LICENSE` + `THIRD_PARTY_NOTICES.md` documenting exact build version, SHA-256, and corresponding upstream source links (`mpv-player/mpv`, `shinchiro/mpv-winbuild-cmake`, `FFmpeg/FFmpeg`) in both portable ZIP and GitHub Release notes. |
| **Microsoft Edge WebView2 Runtime** | OS-provided System Library (Windows 11 Evergreen Runtime) | Loaded dynamically via `wry` (`webview2-com`) | **Compatible** (GPL-3.0 §1 System Library exception) | Not redistributed inside portable ZIP; explicitly listed as a real runtime prerequisite in `README.md` and `USER_GUIDE.md`. |
| **Fonts, Icons & Screenshots** | System Windows fonts (`Segoe UI Variable`, `Cascadia Mono`) + 100% original Cineveil SVG icons + synthetic FFmpeg-generated media screenshots | Original (`GPL-3.0-or-later`) | **Compatible** | Zero external font downloads, zero third-party icon packs, zero copyrighted movie frames or Dev Kit reference images (`cinematic-reference.png`) shipped in repo or releases. |

> **Audit Rule**: Every crate, native DLL, and visual asset shipped in `v0.2.0` has been verified for GPL-3.0 compatibility and clean corresponding-source availability.
