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

## Candidate Media Engine & Runtime Licenses (Evaluated in Stage 1)

| Component | License | Compatibility with GPL-3.0 | Distribution Obligations |
| :--- | :--- | :--- | :--- |
| **libmpv (`mpv` + FFmpeg + libass + libplacebo)** | GPL-2.0-or-later (or LGPL-2.1-or-later depending on build flags; standard Windows `libmpv-2.dll` GPLv3/GPLv2+ builds) | **Compatible** (GPLv2+ / LGPLv2.1+ / GPLv3 all combine cleanly under GPL-3.0) | Bundle exact DLL version notice, license text, and upstream source link/corresponding source info for the exact prebuilt `libmpv-2.dll` release tag. |
| **LibVLC** (`libvlc.dll`, `libvlccore.dll`, plugins) | LGPL-2.1-or-later (some optional plugins GPL-2+) | **Compatible** | Bundle LGPL-2.1 text, copyright notice, and upstream source link; large plugin directory (~90-130 MB). |
| **GStreamer** | LGPL-2.1 (gst-plugins-ugly/libav GPL/patent considerations) | **Compatible with caveats** | Very heavy Windows runtime packaging (~150+ MB) and complex plugin registry. |
| **SQLite (`rusqlite` bundled)** | Public Domain (SQLite) + MIT (`rusqlite`) | **Compatible** | Include `rusqlite` MIT copyright notice in `THIRD_PARTY_NOTICES.md`. |
| **Microsoft Edge WebView2** (if Tauri 2 selected) | OS-provided system component (Windows 11 Evergreen Runtime) | **Compatible** (System Library exception under GPL-3.0 §1) | Do not redistribute WebView2 runtime binaries unless using official Evergreen bootstrapper; rely on Windows 11 built-in WebView2 Runtime. |
| **Windows Rust bindings (`windows` / `windows-sys`)** | MIT / Apache-2.0 | **Compatible** | Include MIT/Apache notices in `THIRD_PARTY_NOTICES.md`. |

> **Audit Rule**: Every crate, npm package (if any), and native DLL added in Stages 1–6 must be appended to this ledger and verified for GPL-3.0 compatibility before Stage 6 release packaging.
