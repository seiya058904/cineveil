<a id="top"></a>

<p align="center">
  <a href="https://github.com/seiya058904/cineveil/releases/latest">
    <img src="assets/brand/cineveil-hero-banner.webp" width="100%" alt="Cineveil — A cinema screen that fades out of the way. Native Windows Rust media player with libmpv GPU playback and Obsidian Cinema Glass HUD." />
  </a>
</p>

<div align="center">

<h1>Cineveil</h1>

<p>
  <strong>A quiet cinema player for Windows.</strong><br />
  Native <code>libmpv</code> GPU playback paired with translucent Obsidian Glass controls<br />
  that vanish while you watch — 100% offline.
</p>

<p>
  <a href="https://github.com/seiya058904/cineveil/releases/latest"><img src="https://img.shields.io/github/v/release/seiya058904/cineveil?style=flat-square&amp;label=release&amp;color=D4A11E&amp;labelColor=11181F" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2C4355?style=flat-square&amp;labelColor=11181F" alt="Windows 10 and 11 x64" />
  <img src="https://img.shields.io/badge/Rust-libmpv%20gpu--next-375266?style=flat-square&amp;labelColor=11181F" alt="Rust and libmpv gpu-next" />
  <img src="https://img.shields.io/badge/hidden%20HUD-0.0%20ms%20CPU-2E6D5B?style=flat-square&amp;labelColor=11181F" alt="0.0 ms hidden HUD CPU overhead" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-4B5E6D?style=flat-square&amp;labelColor=11181F" alt="GPL-3.0-or-later license" /></a>
</p>

<p>
  <a href="https://github.com/seiya058904/cineveil/releases/latest"><strong>↓ Download for Windows</strong></a>
  &nbsp;·&nbsp;
  <a href="#tour">Tour</a>
  &nbsp;·&nbsp;
  <a href="#highlights">Highlights</a>
  &nbsp;·&nbsp;
  <a href="#materials">Obsidian Glass</a>
  &nbsp;·&nbsp;
  <a href="#performance">Performance</a>
  &nbsp;·&nbsp;
  <a href="#shortcuts">Shortcuts</a>
  &nbsp;·&nbsp;
  <a href="#build">Build</a>
</p>

<p><sub>5.45 MiB RUST BINARY &nbsp;·&nbsp; PORTABLE ZIP &nbsp;·&nbsp; NO TELEMETRY &nbsp;·&nbsp; NO ACCOUNTS &nbsp;·&nbsp; NO BACKGROUND SERVICES</sub></p>

</div>

---

> **Unzip and press play.**
>
> Cineveil renders video directly through native `libmpv` (`vo=gpu-next` + `d3d11va`) on a Win32 surface, while its Obsidian Cinema Glass HUD lives on a separate DirectComposition overlay. Once playback starts and your pointer settles, the overlay fades away and hides completely—leaving unobstructed video with **`0.0 ms` WebView2 CPU overhead** and **`0` dropped frames** on 4K 10-bit HEVC.

> [!NOTE]
> Cineveil is an independent open-source media player licensed under **GPL-3.0-or-later**. Its playback ergonomics and behavioral contracts are inspired by [Screenbox](https://github.com/huynhsontung/Screenbox), rebuilt from scratch in Rust with an independent visual identity and codebase. Cineveil is not affiliated with or endorsed by the Screenbox project.

---

<a id="tour"></a>

## A Screening Room Built Around the Frame

Every control stays quiet until you reach for it—centered smoked-glass transport orbs, a floating timeline with chapter ticks, subtle warm-amber active cues, and full-bleed framing.

<p align="center">
  <a href="docs/screenshots/cineveil-player-hud.webp">
    <img src="docs/screenshots/cineveil-player-hud.webp" width="100%" alt="Cineveil v0.2.0 Cinema Player HUD playing Nordic Dusk Study with embedded chapters, subtitle rendering, translucent glass orbs, and warm-amber active subtitle indicator" />
  </a>
</p>
<p align="center"><sub><strong>Immersive Cinema HUD</strong> · Chapter markers, active subtitle cue, floating scrubber, and protective bottom scrim</sub></p>

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-home-recent.webp">
        <img src="docs/screenshots/cineveil-home-recent.webp" width="100%" alt="Cineveil Screening Room Home showing Recent history cards with cached video posters, duration badges, amber resume progress, and floating mini-player dock" />
      </a>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-settings.webp">
        <img src="docs/screenshots/cineveil-settings.webp" width="100%" alt="Cineveil 5-tab Settings modal showcasing Obsidian Cinema Glass segmented selectors, switches, and custom dark dropdowns" />
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><strong>Screening Room Home</strong><br /><sub>Cached posters, resume progress &amp; floating mini-player</sub></td>
    <td align="center"><strong>Five-Tab Settings</strong><br /><sub>Custom Obsidian controls with clear Immediate / Restart badges</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-audio-stage.webp">
        <img src="docs/screenshots/cineveil-audio-stage.webp" width="100%" alt="Cineveil Audio-Only Studio Stage playing a lossless FLAC track over a serene warm-amber obsidian backdrop" />
      </a>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-more-menu.webp">
        <img src="docs/screenshots/cineveil-more-menu.webp" width="100%" alt="Cineveil Screening Options popover showing aspect ratio, chapters, and aspect-preserving window size presets anchored cleanly above the scrubber" />
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><strong>Audio-Only Studio Stage</strong><br /><sub>Serene backdrop for FLAC, MP3, WAV, Opus &amp; M4A playback</sub></td>
    <td align="center"><strong>Window Presets &amp; Quick Controls</strong><br /><sub>Dynamic popovers anchored above the scrubber with zero overlap</sub></td>
  </tr>
</table>

<details>
<summary><strong>More views — Play Queue drawer &amp; Keyboard Shortcuts</strong></summary>

<br />

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-queue-drawer.webp">
        <img src="docs/screenshots/cineveil-queue-drawer.webp" width="100%" alt="Cineveil Play Queue slide-over drawer showing active track highlighting and clean player HUD reflow" />
      </a>
    </td>
    <td width="50%" align="center" valign="top">
      <a href="docs/screenshots/cineveil-shortcuts.webp">
        <img src="docs/screenshots/cineveil-shortcuts.webp" width="100%" alt="Cineveil zero-scroll Keyboard Shortcuts modal grouped into Playback, Seeking, Audio and Window, and Files" />
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><strong>Play Queue Drawer</strong><br /><sub>Clean HUD reflow, reorder, Fisher-Yates shuffle &amp; durable save</sub></td>
    <td align="center"><strong>Keyboard Shortcuts (<kbd>?</kbd>)</strong><br /><sub>Zero-scroll reference built right into the player</sub></td>
  </tr>
</table>

</details>

<p align="center"><sub>Captured directly from Cineveil <code>v0.2.0</code> on Windows 11 using original procedural synthetic media · Click any image to inspect full resolution.</sub></p>

---

<a id="highlights"></a>

## Designed for Watching, Not Tweaking

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Native GPU Video Pipeline</h3>
      <p><sub>LIBMPV GPU-NEXT · D3D11VA · LIBPLACEBO BT.2390</sub></p>
      <p>Zero-copy hardware decoding for H.264, 4K 10-bit HEVC, AV1, and HDR10 PQ content, with automatic <code>vo=gpu</code> fallback and live software/hardware switching in Settings.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Interruptible Disappearing HUD</h3>
      <p><sub>230 MS FADE-OUT · 0.0 MS HIDDEN CPU · INSTANT WAKE</sub></p>
      <p>Smooth delayed <code>SW_HIDE</code> removes the UI window during playback while keeping click-to-pause, double-click fullscreen, mouse-wheel volume, and right-click wake responsive directly on the video surface.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Tactile Seeking &amp; Speed</h3>
      <p><sub>GENERATION-FENCED SEEK · HOLD SPACE 2×/4× · FRAME STEP</sub></p>
      <p>End-to-end <code>SeekCompleted</code> fencing prevents scrubber snap-back. Hold <kbd>Space</kbd> for temporary <code>2×</code> / <code>4×</code> speed, step single frames with <kbd>,</kbd> / <kbd>.</kbd>, and jump chapters with <kbd>[</kbd> / <kbd>]</kbd>.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Complete Daily Media Workflows</h3>
      <p><sub>SUBTITLES · QUEUE · DURABLE SQLITE · BOUNDED THUMBS</sub></p>
      <p>Auto-discovered and hot-dropped subtitles with sync offset &amp; reset, neighboring-folder auto-enqueue, resume playback, row-by-row SQLite corruption salvage, and a <code>64 MiB</code> LRU poster cache.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Windows 11 Ergonomics</h3>
      <p><sub>DWM DARK CHROME · SNAP · PIP · MEDIA KEYS</sub></p>
      <p>Aspect-preserving window presets (<kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>4</kbd>), Always-on-Top PiP down to <code>420×260</code>, hardware media keys, sleep auto-pause &amp; flush, frame screenshots with native Explorer reveal, and reversible <code>HKCU</code> Open With.</p>
    </td>
    <td width="50%" valign="top">
      <h3>100% Offline &amp; Security Hardened</h3>
      <p><sub>ZERO TELEMETRY · CWD-SAFE FFI · 0 UNSAFE IN CORE</sub></p>
      <p>No network requests from the UI, zero <code>Command::new</code> invocations, CWD-safe <code>libmpv-2.dll</code> resolution, strict 16-hex thumbnail routes, and static tests blocking <code>innerHTML</code>/<code>eval</code>/<code>fetch</code>.</p>
    </td>
  </tr>
</table>

---

<a id="materials"></a>

## Obsidian Cinema Glass

Cineveil ships **zero generic browser form controls**—every dropdown, segmented selector, slider, switch, tooltip, and context menu is built in its own accessible Obsidian component system. Switch between three live material tiers anytime in **Settings → Appearance**, alongside automatic Windows **Reduce Motion** and **`prefers-contrast: more`** support.

<p align="center">
  <img src="assets/brand/cineveil-materials-strip.webp" width="100%" alt="Comparison of Cineveil's three live material modes using production CSS tokens: Full Glass, Reduced Translucency, and Solid Zero-Alpha Slate" />
</p>

---

<a id="performance"></a>

## Native Architecture & Measured Performance

Separating GPU video presentation (`MainHWND`) from the owned WebView2 overlay means playback smoothness never depends on UI layout or JavaScript timers.

<p align="center">
  <img src="assets/brand/cineveil-architecture.svg" width="100%" alt="Cineveil Dual-Surface Native Architecture diagram showing cineveil-core (0 unsafe), native libmpv MainHWND GPU surface, separable DirectComposition HUD (0.0 ms CPU hidden), and cineveil-platform Win32 shell" />
</p>

### Interleaved A/B Benchmark (`v0.2.0` vs `v0.1.0`)

Measured on Windows 11 x64 (`3840×2160 @ 175% DPI`, AMD Ryzen 7 9700X, Radeon RX 7900 XT) in symmetric portable sandboxes over identical **4K HEVC 10-bit** footage. Full methodology and adversarial stress results are published in [docs/PERFORMANCE_REPORT.md](docs/PERFORMANCE_REPORT.md).

| Metric | `v0.1.0` Median | `v0.2.0` Median | Delta |
| :--- | ---: | ---: | ---: |
| Native Window + Engine Init (`N=5` pairs) | `278.51 ms` | **`275.75 ms`** *(p95 `277.88`)* | **`-2.76 ms`** |
| **4K HEVC 10-bit First Video Frame** (`N=5` pairs) | `493.36 ms` | **`488.79 ms`** *(p95 `491.98`)* | **`-4.57 ms`** |
| Playing 4K (HUD hidden, `N=3`) — Dropped / WebView2 CPU | `0` / `0.0 ms` | **`0`** / **`0.0 ms`** | Zero overhead |
| Playing 4K (HUD hidden, `N=3`) — Total Process-Tree WS | `523.78 MB` | **`519.11 MB`** | **`-4.67 MB`** |
| Paused 4K (`N=3`) — Total WS / WebView2 CPU | `523.57 MB` / `15.6 ms` | **`514.18 MB`** / **`0.0 ms`** | **`-9.39 MB`** |
| Idle Home (`N=3`) — Total WS / WebView2 CPU | `377.16 MB` / `15.6 ms` | **`364.82 MB`** / **`0.0 ms`** | **`-12.34 MB`** |
| End-to-End 4K `SeekCompleted` (`N=20` seeks) | — | **`214.63 ms`** *(p95 `306.79`)* | `0.002 ms` dispatch |
| Stripped Release Executable (`cineveil.exe`) | `5.16 MiB` | **`5.45 MiB`** | Thin LTO + SQLite |

<details>
<summary><strong>Verification boundaries &amp; adversarial test summary</strong></summary>

- **Adversarial & Regression Suite (`59/59` passing + `stage5_stress`)**: Passed 50× rapid seek storm, 20× multi-codec/HDR10/AV1/CJK+Emoji/corrupt open-close recovery, corrupt `.srt`/`.ass` injection, **474-char `\\?\` Windows extended long path**, SQLite page-corruption playlist salvage, CWD-safe DLL guard, and live reversible 18-extension `HKCU` registration roundtrip.
- **HDR Display Pass-Through**: 4K 10-bit PQ BT.2020 HDR10 decoding and `libplacebo` BT.2390 tone-mapping (`target-colorspace-hint=yes`) are verified with `0` dropped frames; physical HDR monitor pass-through mode was not tested on this display.
- **Display Scaling**: Verified live at native `175%` DPI (`3840×2160`) and responsive window sizes `420×260` through `4K`; independent OS DPI switching (`100%/125%/150%/200%`) was not individually exercised on this single monitor.

</details>

---

<a id="download"></a>

## Download & Quick Start

**[Get Cineveil v0.2.0 on GitHub Releases →](https://github.com/seiya058904/cineveil/releases/latest)**

| Current release · `v0.2.0` | Download | Size |
| :--- | :--- | ---: |
| **Windows x64 Portable Archive** | [Cineveil-0.2.0-windows-x64-portable.zip](https://github.com/seiya058904/cineveil/releases/download/v0.2.0/Cineveil-0.2.0-windows-x64-portable.zip) | `48.03 MiB` |
| **SHA-256 Checksums** | [SHA256SUMS.txt](https://github.com/seiya058904/cineveil/releases/download/v0.2.0/SHA256SUMS.txt) | `339 B` |

1. **Extract** `Cineveil-0.2.0-windows-x64-portable.zip` to any writable folder.
2. **Launch `cineveil.exe`**, drop any media/subtitle/folder onto the window, or press <kbd>Ctrl</kbd>+<kbd>V</kbd> to open a path or stream URL from your clipboard.
3. **Portable by default**: Because `portable.flag` sits beside `cineveil.exe`, all settings, SQLite history/playlists, thumbnails, and WebView2 state stay strictly inside `./data/`. Delete `portable.flag` to use `%LOCALAPPDATA%\Cineveil`.

**Requirements:** Windows 11 x64 (ready out of the box) or Windows 10 x64 with [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/), plus any Direct3D 11 GPU (automatic `vo=gpu` and software decode fallbacks included).

<details>
<summary><strong>SHA-256 integrity verification &amp; unsigned binary note</strong></summary>

Cineveil's community release binary is not commercially code-signed, so Windows SmartScreen may prompt on first run. Verify the archive hash against `SHA256SUMS.txt` before extracting:

```powershell
Get-FileHash .\Cineveil-0.2.0-windows-x64-portable.zip -Algorithm SHA256
# Expected: d5e768b75d0a5086db14310f990a1e2decbdff0a0ec0a6b0ad45fcfa7ad5b141
```

</details>

---

<a id="shortcuts"></a>

## Keyboard & Mouse

| Input | Action |
| :--- | :--- |
| <kbd>Space</kbd> (tap) / <kbd>K</kbd> / Click video | Play / Pause |
| <kbd>Space</kbd> (hold `≥500 ms`) | Boost to `2×` speed (`4×` if already `≥2×`), restores on release |
| <kbd>←</kbd> / <kbd>→</kbd> or <kbd>J</kbd> / <kbd>L</kbd> | Seek `-10s` / `+10s` (<kbd>Shift</kbd> = fine, <kbd>Ctrl</kbd> = large) |
| <kbd>↑</kbd> / <kbd>↓</kbd> / Mouse Wheel | Volume `±5%` (<kbd>M</kbd> to mute; works while HUD is hidden) |
| <kbd>C</kbd> (<kbd>Shift</kbd>+<kbd>C</kbd>) / <kbd>A</kbd> | Cycle subtitles (reverse) / Cycle audio track |
| <kbd>[</kbd> / <kbd>]</kbd> | Previous / Next chapter |
| <kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>4</kbd> / <kbd>Ctrl</kbd>+<kbd>−</kbd><kbd>=</kbd> | Resize window (`50%` / `100%` / `150%` / `Fit` / `±10%`) |
| <kbd>F</kbd> / Double-click / <kbd>P</kbd> | Borderless Fullscreen / Always-on-Top Mini-Window (PiP) |
| <kbd>S</kbd> / <kbd>Esc</kbd> / <kbd>?</kbd> | Save screenshot / Hide HUD or exit Fullscreen / All shortcuts |

<details>
<summary><strong>Complete shortcut reference</strong></summary>

| Input | Action |
| :--- | :--- |
| <kbd>Shift</kbd>+<kbd>&lt;</kbd> / <kbd>Shift</kbd>+<kbd>&gt;</kbd> | Step playback speed `±0.25×` |
| <kbd>,</kbd> / <kbd>.</kbd> *(paused)* | Step backward / forward 1 video frame |
| <kbd>0</kbd>–<kbd>9</kbd> / <kbd>Home</kbd> / <kbd>End</kbd> | Jump to `0%`–`90%` / start / end |
| <kbd>Shift</kbd>+<kbd>P</kbd> / <kbd>Shift</kbd>+<kbd>N</kbd> | Previous / Next item in Play Queue |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> / <kbd>Ctrl</kbd>+<kbd>U</kbd> / <kbd>Ctrl</kbd>+<kbd>V</kbd> | Open file(s) / Open stream URL / Paste path or URL |
| <kbd>Q</kbd> / <kbd>I</kbd> / <kbd>Ctrl</kbd>+<kbd>,</kbd> / <kbd>B</kbd> | Play Queue / Media Info / Settings / Return Home |

Full reference & workflows in [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

</details>

---

<a id="build"></a>

## Build from Source

Requires the Windows MSVC Rust toolchain (`rustfmt`, `clippy`) and pinned `libmpv-2.dll` for local playback or packaging. Complete reproducible steps and SHA-256 verification live in [docs/BUILD_AND_REPRODUCE.md](docs/BUILD_AND_REPRODUCE.md).

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --bin cineveil-app
.\scripts\package_portable.ps1 -Version 0.2.0
```

<details>
<summary><strong>Workspace layout</strong></summary>

```text
crates/
├── cineveil-core/      # Pure Rust core (0 unsafe): controller, PlayQueue, chapters,
│                       # subtitles, M3U/M3U8, SQLite WAL + salvage, LRU thumbnail cache
├── cineveil-engine/    # CWD-safe dynamic libmpv-2.dll FFI wrapper & PlaybackBackend
├── cineveil-platform/  # Win32 DWM chrome, DirectComposition overlay sync, keep-awake,
│                       # media keys, native dialogs, Explorer reveal, reversible HKCU Open With
└── cineveil-app/       # Desktop shell & embedded zero-dependency offline UI (cineveil://)
```

</details>

---

## Inspiration, Scope & License

- **Upstream Inspiration**: Cineveil's playback contracts (chapter sanitization, resume thresholds, subtitle matching, SQLite salvage, queue ergonomics) were informed by studying [Screenbox](https://github.com/huynhsontung/Screenbox) (`872c85e1`, GPL-3.0-or-later). No C#, XAML, icons, or visual assets were copied. See [docs/refinement/UPSTREAM_PARITY.md](docs/refinement/UPSTREAM_PARITY.md) and [docs/FEATURE_MATRIX.md](docs/FEATURE_MATRIX.md) for delivered capabilities and intentionally out-of-scope items (Xbox UI, Chromecast/DLNA, visualizers, auto-updaters).
- **License**: **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).
- **Third-Party & `libmpv` Provenance**: Portable releases bundle `libmpv-2.dll` (`shinchiro/mpv-winbuild-cmake` `20261204-git-97f1d50712`, GPL-3.0-or-later). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [docs/upstream/LICENSE_PROVENANCE.md](docs/upstream/LICENSE_PROVENANCE.md), and [CHANGELOG.md](CHANGELOG.md).
