# Architecture Overview

> Keep this document high-level and current (1–2 pages max).
> Record *why* specific trade-offs were chosen in [`docs/adr/`](adr/README.md).

## 1. System Purpose

**SPLITS** is a native 8-bit roguelike bullet-hell zombie shooter built in Rust for Windows (`.exe`), macOS, and Linux terminals. It pairs a `std`-only deterministic fixed-timestep auto-fire bullet-heaven simulation with a flicker-free ANSI TrueColor terminal UI powered by `crossterm` and human-readable local meta-progression persistence.

## 2. High-Level Diagram

```mermaid
flowchart LR
    Input["crossterm Event Polling (Press/Release)"] --> App["TUI App State Machine"]
    App --> Engine["Domain Simulation Engine (fixed-dt, std-only)"]
    Engine --> Profile["Meta-Progression & Challenge Store"]
    Engine --> Renderer["Double-Buffered ANSI 8-Bit Renderer"]
    Renderer --> Terminal["Windows Console / POSIX Terminal"]
```

## 3. Components & Boundaries

| Component | Location | Responsibility | Must NOT Depend On |
| :--- | :--- | :--- | :--- |
| Entrypoint & CLI | `src/main.rs` | CLI flags (`--save-path`, `--seed`, `--help`), wiring terminal loop | Direct game math or collision logic |
| Core Domain | `src/domain/` | Deterministic simulation, classes, weapons, powerups, bullet-hell AI, challenges, save parser | `crossterm`, terminal IO, ANSI escapes, wall-clock time |
| Terminal UI | `src/tui/` | RAII `crossterm` raw-mode guard, Press/Release input latch, 8-bit TrueColor ANSI renderer, screens | Direct mutation of domain invariants outside engine API |

## 4. Key Data Flows

1. **Game Tick Loop:** `crossterm poll -> KeyAction -> InputLatch -> Engine::step(dt, input) -> GameState -> Canvas::render_ansi() -> single stdout flush`
2. **Progression & Loadout Flow:** `Run stats -> Challenge evaluation -> Profile unlock bitflags -> Atomic save file write -> Loadout screen validates class + weapon + starter powerup rules`

## 5. System Invariants & Failure Modes

- **Invariant:** All simulation randomness flows through an explicit deterministic `Rng` (`xorshift64*`) inside `GameState`; zero wall-clock or OS entropy inside `src/domain/`.
- **Invariant:** Loadout mixing rules are strictly enforced by `Profile::validate_loadout` — locked weapons or starter powerups cannot be equipped even via tampered input.
- **Invariant:** `unsafe_code = "forbid"` crate-wide; `unwrap_used` and `expect_used` are denied by Clippy.
- **Failure Mode:** If the save file is missing, empty, or corrupted, `Profile::load_or_default` returns a clean default profile or contextual error without panicking.
- **Failure Mode:** `TerminalGuard` implements `Drop` so raw terminal mode, cursor visibility, and alternate screen are always restored on normal exit or panic.
