# Cineveil v0.2.0 — Flagship Cinema Refinement Release

**Cineveil** is a lightweight, 100% offline Windows desktop media player written in Rust, pairing native GPU playback (`libmpv` `vo=gpu-next` + `d3d11va`) with a restrained **Obsidian Cinema Glass** DirectComposition HUD.

---

## Highlights in `v0.2.0`

- **Obsidian Cinema Glass Material System**: Unified dark screening-room tokens with specular rim highlights, protective graduated bottom scrim, and three live-switchable material modes (**Full**, **Reduced**, **Solid**) plus `prefers-contrast: more` and **Reduce Motion** support.
- **Zero Generic Browser Controls**: Brand-new zero-dependency accessible component library (`CvSelect`, `CvSegmented`, `CvSwitch`, `CvSlider`, custom dark context menus, dynamic above-scrubber popovers, focus-trapped modals) — mechanically guarded by workspace unit tests.
- **Interruptible Motion & Zero-Overhead Hidden HUD**: Smooth 230 ms delayed `SW_HIDE` synchronized to CSS fade-out (cancelled instantaneously on any input, `0 ms` in Reduce Motion), hidden-HUD mouse click/double-click/wheel/right-click support, and **`0.0 ms` WebView2 CPU delta** during active 4K playback.
- **Responsive Playback & Upstream Parity Ergonomics**:
  - Generation-fenced `SeekCompleted` synchronization eliminating scrubber snap-back, plus cumulative seek OSD deltas and `window.blur`-safe Space-hold `2×`/`4×` boost.
  - Aspect-preserving, monitor-clamped **Window Size Presets** (`Alt+1–4` for `50%`/`100%`/`150%`/`Fit`, `Ctrl+−/=` for `±10%`), `"Fill"` zoom-to-fill aspect mode, quick subtitle (`C`/`Shift+C`) & audio (`A`) cycling, chapter stepping (`[`/`]`), and `Shift+P`/`Shift+N` queue track stepping.
  - Serene **Audio-Only Studio Stage** (`.flac`, `.mp3`, `.wav`, `.opus`, `.m4a`), `"Show in folder"` native Explorer reveal on frame screenshots (`S`), `Ctrl+V` clipboard path/URL paste, 5-tab categorized Settings with live `hwdec` & `Restore defaults`, zero-scroll Keyboard Shortcuts modal (`?`), and reversible per-user `HKCU` Windows Explorer **Open with** registration.
- **Security & Robustness Hardening**: CWD-safe `libmpv-2.dll` resolution (blocking Windows DLL search-order hijacking), live HKCU registration/unregistration roundtrip verification (18 extensions, zero leftovers), zero `Command::new`, zero `innerHTML`/`eval`/`fetch`, and zero `unsafe` in `cineveil-core`.

---

## Measured Interleaved A/B Performance (`v0.1.0` -> `v0.2.0`)

Measured on Windows 11 x64 (`3840×2160 @ 175% DPI`, AMD Ryzen 7 9700X, Radeon RX 7900 XT) on 4K HEVC 10-bit media (see [`docs/PERFORMANCE_REPORT.md`](https://github.com/seiya058904/cineveil/blob/v0.2.0/docs/PERFORMANCE_REPORT.md)):

| Metric | `v0.1.0` Median | `v0.2.0` Median | Delta |
| :--- | ---: | ---: | ---: |
| Native Window + Engine Init (`N=5`) | `278.51 ms` | **`275.75 ms`** | **`-2.76 ms`** |
| **4K HEVC 10-bit First Video Frame (`N=5`)** | `493.36 ms` | **`488.79 ms`** | **`-4.57 ms`** |
| Playing 4K (HUD hidden, `N=3`) — Total Process-Tree WS | `523.78 MB` | **`519.11 MB`** | **`-4.67 MB`** |
| Playing 4K (HUD hidden, `N=3`) — Dropped / WV2 CPU | `0` / `0.0 ms` | **`0`** / **`0.0 ms`** | Preserved |
| Paused 4K (`N=3`) — Total WS / WV2 CPU | `523.57 MB` / `15.6 ms` | **`514.18 MB`** / **`0.0 ms`** | **`-9.39 MB`** |
| Idle Home (`N=3`) — Total WS / WV2 CPU | `377.16 MB` / `15.6 ms` | **`364.82 MB`** / **`0.0 ms`** | **`-12.34 MB`** |
| End-to-End 4K `SeekCompleted` (`N=20` seeks) | — | **`214.63 ms`** | p95 `306.79 ms` |
| Stripped Release Binary (`cineveil.exe`) | `5.16 MiB` | **`5.45 MiB`** | `+291.5 KiB` |

---

## Downloads & Integrity Verification

### System Requirements
- **Windows 11 x64** (ready out of the box) or **Windows 10 x64** with Microsoft Edge WebView2 Evergreen Runtime installed.
- Extract `Cineveil-0.2.0-windows-x64-portable.zip` to any folder and run `cineveil.exe`. All data remains isolated inside `./data/` while `portable.flag` is present (delete `portable.flag` to use `%LOCALAPPDATA%\Cineveil`).

### Verified SHA-256 Checksums (`SHA256SUMS.txt`)
```text
d5e768b75d0a5086db14310f990a1e2decbdff0a0ec0a6b0ad45fcfa7ad5b141  Cineveil-0.2.0-windows-x64-portable.zip
fe0c39a8f614a95359ebf1b4ee858723614fede3d9a11b1ce2449b71eee6ac41  Cineveil-0.2.0-windows-x64-portable/cineveil.exe
c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea  Cineveil-0.2.0-windows-x64-portable/libmpv-2.dll
```

Verify on Windows PowerShell:
```powershell
Get-FileHash .\Cineveil-0.2.0-windows-x64-portable.zip -Algorithm SHA256
```

---

## Honest Known Limitations
- **HDR Display Pass-Through**: 4K 10-bit PQ BT.2020 HDR10 decoding and `libplacebo` BT.2390 tone-mapping (`target-colorspace-hint=yes`) are verified with `0` dropped frames; physical HDR monitor pass-through mode was not tested on the release host.
- **DPI Verification**: Verified live at native `175%` DPI (`3840×2160`) and responsive window sizes `420×260`–`4K`; independent OS DPI switches (`100%/125%/150%/200%`) were not separately exercised.
- **Deferred Scope**: Xbox/gamepad UI, Chromecast/DLNA casting, visualizers, auto-updaters, and full WinRT SMTC metadata publishing are intentionally out of scope for `v0.2.0`.

---

## License & GPL-3.0 Corresponding Source

Cineveil is licensed under **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`).
- **Cineveil `v0.2.0` Corresponding Source**: <https://github.com/seiya058904/cineveil/tree/v0.2.0> (and GitHub auto-generated `Source code (zip)` / `Source code (tar.gz)` archives attached below).
- **Bundled `libmpv-2.dll` Corresponding Source** (`shinchiro/mpv-winbuild-cmake` `20261204-git-97f1d50712`, GPL-3.0-or-later): <https://github.com/shinchiro/mpv-winbuild-cmake> and <https://github.com/mpv-player/mpv> (full 306-package license ledger in [`THIRD_PARTY_NOTICES.md`](https://github.com/seiya058904/cineveil/blob/v0.2.0/THIRD_PARTY_NOTICES.md)).
- **Independent Project Notice**: Architecturally inspired by the open-source [Screenbox](https://github.com/huynhsontung/Screenbox) player; independent Rust codebase and visual identity, not affiliated with or endorsed by Screenbox.
