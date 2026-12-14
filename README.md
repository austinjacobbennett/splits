# SPLITS

An **8-bit roguelike bullet-hell zombie shooter** built in Rust (`std`-only deterministic simulation + `crossterm` native terminal frontend), playable as a standalone **Windows `.exe`** or from the terminal on Windows, macOS, and Linux.

## Play on Windows (No Rust Required)

1. Go to the [**Releases**](https://github.com/austinjacobbennett/splits/releases) page and download **`splits.exe`**.
2. Double-click **`splits.exe`** to launch directly in Windows Terminal / Windows Console!
   *(Progress and challenge unlocks are saved automatically to `%APPDATA%\splits\profile.sav`.)*

## Build & Run from Source (Windows / macOS / Linux)

Requires a stable Rust toolchain (`https://rustup.rs`):

```bash
cargo run --release
```

### CLI Options

```text
splits [--save-path <PATH>] [--seed <U64>] [--help]
```

- `--save-path <PATH>`: Override where persistent challenge/unlock progress is stored.
- `--seed <U64>`: Start runs with a deterministic RNG seed.

## Core Loop

- **Auto-Fire Bullet Heaven:** Move with `WASD` (or Arrow keys) while your weapon automatically targets the closest zombie. Hold `Shift + WASD` or toggle `Space` / `F` to engage **Focus-Slow**—shrinking your visible hitbox core to weave cleanly through dense zombie bullet curtains and rack up **Graze** combos.
- **Zombie-Dropped Powerups Determine Your Powers:** Slain zombies drop glowing powerups (`SPLIT`, `PIERCE`, `CHAIN`, `BOUNCE`, `FROST`, `HASTE`, `ORBIT`, `VAMP`, `HEAL`) that stack up to Level 5 and combine into bullet-hell synergies.
- **Classes Determine Starting Weapons:** Choose from 4 survivor classes (**Ranger**, **Breacher**, **Pyro**, **Arcanist**), each with a signature starting weapon, stat profile, and passive ability.
- **Challenges Unlock Starting Flexibility:** Completing persistent run challenges unlocks **Loadout Mixing** (equipping any unlocked starting weapon onto any class), the **Sawblade Launcher** bonus weapon, **Starter Powerup Slots**, and **Overdrive Mode**.

## Controls

| Action | Keys |
| :--- | :--- |
| Move | `W` `A` `S` `D` or Arrow keys |
| Focus-Slow (tight hitbox) | Hold `Shift + WASD` or toggle with `Space` / `F` |
| Brake / Instant Stop | `X` |
| Pause / Resume | `P` or `Esc` |
| Menu Navigation | `W`/`S` or `↑`/`↓`, `A`/`D` or `←`/`→`, `Enter` |
| Quit | `Q` (on menus/pause) or `Ctrl+C` |

## Development & Verification

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo check --all-targets --all-features
cargo test --all-targets
```

See [`AGENTS.md`](AGENTS.md) and [`docs/architecture.md`](docs/architecture.md) for architecture details and design decisions.
