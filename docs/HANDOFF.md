# Cineveil Session Handoff (v0.2.0 Released & Closed Out)

## Status: Stages 0–13 Complete — Official `v0.2.0` Published on GitHub

- **GitHub Repository**: <https://github.com/seiya058904/cineveil> (`PUBLIC`, `main`)
- **Official Release**: <https://github.com/seiya058904/cineveil/releases/tag/v0.2.0> (`Latest`, non-draft, non-prerelease)
- **Immutable Release Tag**: `v0.2.0` -> `12ca6c7a594685219f5c939ce44f9c648db605e8`
- **Green Windows CI (`v0.2.0`)**: [Run `#47637526598`](https://github.com/seiya058904/cineveil/actions/runs/47637526598) (`5m33s`, `fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo build --release --bin cineveil-app`)

## Complete Stage 7–13 Commit Ledger
- `82ef77f` — Stage 7: `docs: audit product quality and establish refinement baseline`
- `d17c125` — Stage 8: `fix(core,platform): resolve P0 queue, recent, hwdec, and desktop gaps`
- `b1348c2` — Stage 8: `feat(ui): implement Obsidian Cinema Glass system and custom controls`
- `839cc27` — Stage 8: `fix(ui,core): refine amber chip hover and keep library count clean`
- `94a7e7d` — Stage 9: `feat(ui): polish interruptible motion and playback interactions`
- `8d5d0ff` — Stage 10: `fix: close high-value upstream behavior gaps`
- `fad48da` — Stage 11: `perf: validate refined player and eliminate regressions`
- `fa41092` — Stage 11: `test: harden release candidate`
- `12ca6c7` — Stage 12 (`v0.2.0` tag): `chore: prepare Cineveil v0.2.0 release candidate`
- Post-tag closeout commit on `main`: `docs: record v0.2.0 release ledger` (does not alter `v0.2.0` tag or binaries)

## Verified Remote Release Artifacts (Re-Downloaded & SHA-256 Confirmed)
- `Cineveil-0.2.0-windows-x64-portable.zip`: `50,363,718` bytes (`48.03 MiB`), SHA-256 `d5e768b75d0a5086db14310f990a1e2decbdff0a0ec0a6b0ad45fcfa7ad5b141`
- `cineveil.exe`: `5,710,848` bytes (`5.45 MiB`), SHA-256 `fe0c39a8f614a95359ebf1b4ee858723614fede3d9a11b1ce2449b71eee6ac41`
- `libmpv-2.dll`: `123,031,552` bytes (`117.33 MiB`), SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`

## Honest Unverified Boundaries
- Physical HDR monitor pass-through output was not tested on this session (4K 10-bit PQ HDR10 decode + `libplacebo` BT.2390 tone-mapping verified with `0` dropped frames).
- Live Screenbox UWP runtime comparison was not executed (Screenbox UWP is not installed and `.NET SDK` is absent on host).
- Display DPI was verified live at host native `175%` (`3840×2160`) and responsive window sizes `420×260`–`4K`; independent OS DPI switching (`100%/125%/150%/200%`) was not separately exercised on this single display.
