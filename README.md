# SPLITS

An **8-bit roguelike bullet-hell zombie shooter** built in Rust (`std`-only deterministic simulation + native `macroquad` 2D pixel graphics & procedural 8-bit chiptune audio, plus optional `--tui` terminal mode).

## Play on Windows

1. Download **`splits.exe`** from [**Releases**](https://github.com/austinjacobbennett/splits/releases).
2. Double-click **`splits.exe`** (featuring the embedded 8-bit split-skull icon):
   - Opens the **SPLITS Pre-Launch Settings** window first so you can configure **Resolution**, **Windowed / Fullscreen**, **VSync**, **Master / SFX / Music Volume**, and **Graphics Settings** (`CRT Scanlines`, `Bullet Glow`, `Screen Shake`, `Hit Flash`, `Particle Density`) before the game loads.
   - Click **LAUNCH GAME** to save settings and open the dedicated 8-bit graphical game window with chiptune audio.
   - Challenge unlocks persist to `%APPDATA%\splits\profile.sav`, launcher settings to `%APPDATA%\splits\settings.cfg`, and mid-run saves to `%APPDATA%\splits\run_slot_1.sav`..`run_slot_3.sav`.

> **SmartScreen / Signing:** See [`docs/windows-signing.md`](docs/windows-signing.md) for enabling **Azure Trusted Signing** in GitHub Actions so Windows trusts `splits.exe` with zero SmartScreen prompts (or unblocking / compiling locally).

## Build & Run from Source

Requires stable Rust (`https://rustup.rs`). On Linux, install `libxi-dev libgl1-mesa-dev libasound2-dev`.

```bash
cargo run --release            # Opens the separate Pre-Launch Settings Launcher
cargo run --release -- --game  # Launches directly into the 8-bit Game window
cargo run --release -- --tui   # Launches the terminal ANSI 8-bit TUI mode
```

## Core Loop

- **Massive 240×160 Scrolling Worlds & Seeds:** Explore a huge 48×-larger scrolling map with 45 seed-deterministic landmarks and an 8-bit Radar Mini-Map. Type any numeric or word **World Seed** in Loadout to share or replay exact layouts.
- **Mid-Run Save Slots (`[F5]` Quick-Save):** Save and resume up to **3 full mid-run slots** via `[F5]`, the Pause menu (`Save Slot 1/2/3`), or the Title screen's **CONTINUE / SAVES** browser.
- **Near-Pitch-Black Dynamic Lighting & Rainbow Drops:** Start with only a soft lantern ring while torch-bearing zombies flicker in the dark. Collect **7-color ROYGBIV Rainbow Powerups** that expand light, weapon power, speed, and spread—tracked in a persistent **Master Drop Sheet (`[M]`)** where rarer drops grow stronger (`up to 2.00x`) and frequent drops weaken (`down to 0.55x`).
- **Time-Scaled Damage & Reactive Biomes:** Player weapon/burn/orbital/hazard damage (`+40%/min`), zombie HP (`+25%/min`), and incoming zombie hit damage (`1 -> 4 HP`) all escalate over elapsed time across 4 reactive biomes (**Overgrown Graveyard**, **Flooded Catacombs**, **Ashen Bog**, and **Crystal Ossuary**).
- **Classes & Challenge Unlocks:** **Ranger**, **Breacher**, **Pyro**, and **Arcanist** each bring a signature starting weapon and passive; completing challenges unlocks **Loadout Mixing**, the **Sawblade Launcher**, **Starter Powerup Slots #1 & #2**, and **Overdrive Mode**.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo check --all-targets --all-features
cargo test --all-targets
```
