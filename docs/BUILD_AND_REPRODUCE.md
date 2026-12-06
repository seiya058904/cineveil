# Building, Testing & Reproducing Cineveil

## 1. Prerequisites (Windows 10 / 11 x64)

- **Rust toolchain**: Stable MSVC toolchain (`rustup target add x86_64-pc-windows-msvc`), verified on `rustc 1.100.0`, with `rustfmt` and `clippy`.
- **Visual Studio Build Tools** (MSVC C++ linker & Windows SDK).
- **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11).
- **Native `libmpv-2.dll`** (for local runtime execution, live integration tests, and portable packaging):
  - Source: [`shinchiro/mpv-winbuild-cmake`](https://github.com/shinchiro/mpv-winbuild-cmake/releases)
  - Verified archive: `mpv-dev-x86_64-20261204-git-97f1d50712.7z`
  - Verified archive SHA-256: `eab23d8f7ccdc68e09c12372338a23fee8e279e6f74ddccc5b449cf2919ad201`
  - Extract `libmpv-2.dll` to `vendor/libmpv/libmpv-2.dll` (gitignored).

---

## 2. Build & Verification Commands

```powershell
# Format & strict lint check (zero warnings)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Run full workspace tests (49 tests: unit, oracle, proptest, SQLite corruption, security guards, live libmpv)
# Note: The live libmpv integration test skips cleanly if vendor/libmpv/libmpv-2.dll is absent (e.g., CI).
cargo test --workspace

# Build optimized stripped release executable (Thin LTO, ~5.16 MiB)
cargo build --release --bin cineveil-app
```

---

## 3. Reproducing Benchmarks & Stress Tests

```powershell
# Reproducible startup, first-frame, and process-tree CPU/memory benchmark:
.\scripts\bench_cineveil.ps1 -Media4kPath "path\to\4k_hevc.mkv" -StartupRounds 5

# Adversarial live stress suite (50x rapid seek storm, corrupt subtitles, >260-char \\?\ long path, 20x codec/corrupt cycle):
cargo run --release -p cineveil-engine --example stage5_stress -- "path\to\test-media-dir"
```

---

## 4. Packaging a Verified Portable Windows x64 ZIP

```powershell
# Builds release binary (unless -SkipBuild is passed), bundles libmpv-2.dll + portable.flag + notices,
# writes release-out/Cineveil-0.1.0-windows-x64-portable.zip and release-out/SHA256SUMS.txt:
.\scripts\package_portable.ps1
```

To verify the resulting ZIP in a clean isolated environment (with no access to `vendor/`):
```powershell
.\scripts\package_portable.ps1 -SkipBuild -VerifyCleanMedia "path\to\sample_4k.mkv"
```
