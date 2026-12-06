# Cineveil Session Handoff

## Current Snapshot

- **Branch**: `main`
- **Last Verified Commit**: `a794085` (Stage 3) -> Stage 4 gate commit immediately next
- **Current Stage**: Stage 4 complete & verified -> entering **Stage 5 (Performance Optimization & Adversarial Audit)**
- **Checks Verified**:
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS
  - `cargo test --workspace`: 47/47 PASS (`cineveil-core`: 43, `cineveil-platform`: 3, `cineveil-engine` live `libmpv`: 1)
  - Live `cineveil-app.exe` thumbnail capture + Home poster visual verification: PASS

## Next Exact Actions (Stage 5 -> Stage 6)

1. **Stage 5 — Performance Optimization & Adversarial Audit**:
   - Build reproducible Windows benchmark & stress harness (`scripts/bench_cineveil.ps1` + Rust `stage5_stress` binary/example) measuring multi-round median & p95:
     - Cold & warm startup latency (release build)
     - Media-open / first-frame latency across H.264 1080p60, HEVC 4K 10-bit, AV1 1080p, HDR10 4K
     - Rapid 50-seek burst latency & recovery
     - Process-tree memory (Working Set & Private Bytes separated by `cineveil.exe` core/libmpv vs WebView2 child processes), CPU %, dropped frames during sustained 4K playback, idle overhead when paused & when overlay hidden
     - Release binary & portable bundle footprint
   - Adversarial audit & hardening:
     - 50× rapid seek storm, 20× open/close leak check, fullscreen toggle storm
     - Corrupted `.srt`/`.ass` subtitle files, corrupted `settings.json` & `cineveil.db`
     - Unicode CJK+Emoji paths & Windows `>260`-char long paths (`\\?\` prefix test!)
     - Static security audit (zero shell interpolation, zero `innerHTML`, strict `is_safe_mpv_option_name`, strict `/thumb/` hex key validation)
   - Profile & apply concrete measured optimization(s) with before/after numbers documented honestly in `docs/PERFORMANCE_REPORT.md` (explicitly noting Screenbox UWP is not installed on this host, zero fabricated baselines).
2. **Stage 6 — Verified Windows x64 Portable Release**:
   - Build `--release`, package self-contained portable ZIP + `SHA256SUMS.txt` via `scripts/package_portable.ps1`, run clean-environment launch test from isolated extracted temp folder.
   - Finalize English `README.md`, `docs/USER_GUIDE.md`, `THIRD_PARTY_NOTICES.md`, `docs/BUILD_AND_REPRODUCE.md`, `docs/screenshots/` (real Cineveil synthetic-media captures only), and `.github/workflows/ci.yml`.
