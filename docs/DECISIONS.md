# Cineveil Architecture Decision Log

## DEC-0001: Project Identity, License & Offline-First Policy
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Name the product **Cineveil**, license under **GPL-3.0-or-later**, ship as an offline-first Windows x64 portable desktop application with zero accounts, zero telemetry (dropping Screenbox's Sentry integration), and zero background services.
- **Rationale**: Ensures full legal compatibility with Screenbox (GPL-3.0) behavioral derivations and GPL/LGPL native media engines (`libmpv`/FFmpeg/`LibVLC`), while satisfying TASK.md's independent identity and privacy requirements.

## DEC-0002: Migration Verification Strategy (Rust Anything + Differential Oracle Harness)
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Use `rust-anything v5.1.1` (built in an isolated scratch directory, never installed globally or shipped) for static C# archaeology (`analyze --lang csharp`), and verify behavioral equivalence for pure-logic modules using frozen upstream oracle test vectors (sourced directly from Screenbox `872c85e1` + `Screenbox.Core.Tests`) combined with Rust differential tests and `proptest` property suites.
- **Rationale**: Empirically verified via `rust-anything doctor` and `src/harness_csharp.rs` that dynamic C# `record`/`diff` cannot execute on Screenbox because (1) `.NET SDK` is not installed, (2) Screenbox targets UWP `net11.0-windows10.0.26100.0` with WinRT/LibVLCSharp.UWP, and (3) `rust-anything` C# bridging only supports `public static` methods.

## DEC-0003: Separate Cineveil SQLite Database (`cineveil.db`) with Cache/Durable Boundary
- **Date**: 2026-12-06
- **Stage**: Stage 0
- **Status**: Accepted
- **Decision**: Inherit Screenbox ADR-0001's separation of rebuildable caches (`library_folders`, `media_records`, `playback_progress`, `recent_entries`) from durable user data (`playlists`, `playlist_items`) in a fresh `cineveil.db` (WAL mode, `foreign_keys=ON`, `PRAGMA user_version` migrations, strict `SQLITE_CORRUPT`/`SQLITE_NOTADB` quarantine + row-by-row salvage). Omit Screenbox's legacy `.bin`/UWP JSON migration code.
- **Rationale**: Protects user playlists from schema drift and transient locks while keeping persistence clean for a brand-new desktop product.
