# ADR 0002: Cross-Platform `crossterm` Terminal Backend for Native Windows `.exe`

- **Status:** Accepted (supersedes the POSIX `stty`-only terminal decision in [ADR 0001](0001-pure-std-rust-tui-architecture.md))
- **Date:** 2026-12-14

## Context

[ADR 0001](0001-pure-std-rust-tui-architecture.md) kept `Cargo.toml` at zero dependencies by invoking POSIX `stty` for raw keyboard input. That works cleanly on Linux, macOS, and WSL, but prevents compiling a standalone double-clickable Windows `splits.exe` without writing `unsafe` Win32 Console FFI (`GetStdHandle`/`SetConsoleMode`/`ReadConsoleInputW`), which would violate `#![forbid(unsafe_code)]`.

## Decision

1. **Add `crossterm` (`0.28`) as the sole Cargo dependency** to handle cross-platform raw mode, alternate screen, Windows Virtual Terminal TrueColor processing, console window sizing, and keyboard events across Windows Console/Windows Terminal, macOS, and Linux while keeping `#![forbid(unsafe_code)]` in our crate.
2. **Distinguish `KeyAction::Press` vs `KeyAction::Release`:** Menus react only to `Press` (preventing Windows double-firing on key-up), while gameplay movement consumes native `Release` events for instant stopping on Windows and keeps the key-decay latch for Unix terminals that only emit `Press`/`Repeat`.
3. **Keep `src/domain/` 100% `std`-only and deterministic:** No `crossterm` types leak into `src/domain/`.
4. **Windows save path:** `Profile::default_save_path()` checks `%APPDATA%\splits\profile.sav` first so double-clicking `splits.exe` from any folder persists unlocks reliably.

## Consequences

- **Positive:** Produces a standalone double-clickable `splits.exe` via GitHub Actions (`windows-latest`), keeps `#![forbid(unsafe_code)]`, unlocks native hardware key-up & `Shift` modifier detection on Windows, and works identically on Linux/macOS.
- **Trade-offs:** Adds one well-maintained terminal crate (`crossterm`) to `Cargo.toml`.
