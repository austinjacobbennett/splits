# ADR 0001: Pure `std` Rust Architecture with ANSI 8-Bit TUI

- **Status:** Accepted
- **Date:** 2026-12-14

## Context

SPLITS is a native Rust desktop roguelike bullet-hell zombie shooter with auto-fire aiming, focus-slow dodging, zombie-dropped powerups, class-determined starting weapons, and challenge-unlocked starting loadout mixing. We wanted fast offline builds, zero external crate supply-chain footprint, deterministic headless testing, and an authentic 8-bit aesthetic directly in the terminal.

## Decision

1. **Zero external Cargo dependencies (`std` only):** Both the game simulation (`src/domain/`) and the terminal frontend (`src/tui/`) use only the Rust standard library.
2. **Strict domain / TUI separation:** `src/domain/` has zero terminal or wall-clock dependencies, using an explicit fixed-timestep `dt` and deterministic `xorshift64*` RNG so every mechanic (bullet patterns, graze detection, drops, boss phases, challenge unlocks, save parsing) can be verified deterministically via `cargo test`.
3. **Zero `unsafe` terminal control:** Raw terminal mode and terminal size queries use POSIX `stty` wrapped in a RAII `TerminalGuard` (`Drop` restores original `stty -g` state, shows cursor, and exits the alternate screen).
4. **Terminal-friendly bullet-hell controls:** Because standard terminals do not emit key-up events, movement uses a tuned directional key-decay latch with instant opposite-axis reversal, and **Focus-Slow** works naturally via either `Shift + WASD` (uppercase bytes) or `Space` / `F` toggle.
5. **Human-readable zero-dependency save format:** Persistent challenge progress is stored in a versioned `key=value` file with strict parsing and atomic temp-file replacement.

## Consequences

- **Positive:** Compiles cleanly in ~1 second anywhere `rustc` is installed; zero `unsafe` code; 100% deterministic simulation tests; runs over SSH and on Linux/macOS terminals without GPU/SDL dependencies.
- **Trade-offs:** `stty` raw mode targets POSIX terminals (Linux/macOS); Windows terminals without POSIX `stty` are not supported natively without a future platform backend. Terminal key-repeat behavior requires the key-decay latch rather than hardware key-up events.
