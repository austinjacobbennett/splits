# SPLITS

An **8-bit roguelike bullet-hell zombie shooter** built in Rust (`std`-only deterministic simulation + native `macroquad` 2D pixel graphics & procedural 8-bit chiptune audio, plus optional `--tui` terminal mode).

## Play on Windows

1. Download **`splits.exe`** from [**Releases**](https://github.com/austinjacobbennett/splits/releases).
2. Double-click **`splits.exe`** (featuring the embedded 8-bit split-skull icon):
   - Opens the **SPLITS Pre-Launch Settings** window first so you can configure **Resolution**, **Windowed / Fullscreen**, **VSync**, **Master / SFX / Music Volume**, and **Graphics Settings** (`CRT Scanlines`, `Bullet Glow`, `Screen Shake`, `Hit Flash`, `Particle Density`) before the game loads.
   - Click **LAUNCH GAME** to save settings and open the dedicated 8-bit graphical game window with chiptune audio.
   - Challenge unlocks persist to `%APPDATA%\splits\profile.sav` and launcher settings to `%APPDATA%\splits\settings.cfg`.

> **SmartScreen / Signing:** See [`docs/windows-signing.md`](docs/windows-signing.md) for enabling **Azure Trusted Signing** in GitHub Actions so Windows trusts `splits.exe` with zero SmartScreen prompts (or unblocking / compiling locally).

## Build & Run from Source

Requires stable Rust (`https://rustup.rs`). On Linux, install `libxi-dev libgl1-mesa-dev libasound2-dev`.

```bash
cargo run --release            # Opens the separate Pre-Launch Settings Launcher
cargo run --release -- --game  # Launches directly into the 8-bit Game window
cargo run --release -- --tui   # Launches the terminal ANSI 8-bit TUI mode
```

## Core Loop

- **Auto-Fire Bullet Heaven:** Move with `WASD` / Arrow keys while your weapon auto-targets the nearest zombie. Hold `Shift` or toggle `Space` / `F` for **Focus-Slow**—revealing your glowing hitbox core to weave through bullet curtains and score **Graze** combos.
- **Zombie-Dropped Powerups Determine Your Powers:** Slain zombies drop glowing powerups (`SPLIT`, `PIERCE`, `CHAIN`, `BOUNCE`, `FROST`, `HASTE`, `ORBIT`, `VAMP`, `HEAL`) that stack up to Lv.5 with bullet-hell synergies.
- **Classes Determine Starting Weapons:** **Ranger**, **Breacher**, **Pyro**, and **Arcanist** each bring a signature starting weapon, stat profile, and passive ability.
- **Challenges Unlock Starting Flexibility:** Completing challenges permanently unlocks **Loadout Mixing** (equip any unlocked weapon on any class), the **Sawblade Launcher**, **Starter Powerup Slots #1 & #2**, and **Overdrive Mode**.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo check --all-targets --all-features
cargo test --all-targets
```
