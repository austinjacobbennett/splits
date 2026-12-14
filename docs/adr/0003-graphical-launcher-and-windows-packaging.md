# ADR 0003: Native 2D Graphical Frontend, Separate Pre-Launch Settings Window, and Windows PE Packaging

- **Status:** Accepted
- **Date:** 2026-12-14

## Context

Users requested a standalone Windows `splits.exe` with a custom 8-bit pixel-art `.exe` icon and a separate pre-launch window to configure Resolution, Volume, and Graphics settings before the game loads. The console TUI (`crossterm`) has no pixel resolution, audio volume, or graphical effects.

## Decision

1. **Keep `src/domain/` 100% `std`-only and deterministic** and add a new [`GameSettings`](../../src/domain/settings.rs) domain model persisted atomically to `%APPDATA%\splits\settings.cfg` (or `$XDG_DATA_HOME/splits/settings.cfg`).
2. **Add `macroquad` (`0.4`, `audio` feature)** for native 2D nearest-neighbor 8-bit pixel rendering and in-memory procedural 8-bit chiptune WAV audio—keeping zero external runtime asset files so `splits.exe` remains a single standalone executable.
3. **Separate Pre-Launch Settings Window via clean single-binary re-exec:** Double-clicking `splits.exe` opens a compact `580×700` **SPLITS — Pre-Launch Settings** window; clicking **Launch Game** saves `settings.cfg`, spawns `splits.exe --game` at the chosen resolution/fullscreen/VSync/volume/graphics settings, and closes the launcher cleanly. `--tui` preserves the terminal mode.
4. **Windows `.exe` Icon, PE Metadata, and Signing Hook:** `build.rs` uses `winresource` (Windows-only build-dependency) to embed the multi-resolution 8-bit pixel-art icon (`assets/splits.ico`), PE version strings, and an `asInvoker` UAC manifest, while `macroquad::miniquad::conf::Icon` sets the exact same icon on window titlebars/taskbar. `.github/workflows/release.yml` includes an optional Azure Trusted Signing step (see [`docs/windows-signing.md`](../windows-signing.md)).

## Consequences

- **Positive:** Single-file Windows `.exe` with zero flashing console (`windows_subsystem = "windows"`), real resolution/audio/graphics settings in a separate pre-launch window, authentic 8-bit pixel sprites & chiptune SFX/music, and `#![forbid(unsafe_code)]` preserved crate-wide.
- **Trade-offs:** Linux builds require `libxi-dev`, `libgl1-mesa-dev`, and `libasound2-dev` headers; eliminating Windows SmartScreen/Smart App Control warnings for third-party downloads still requires configuring a trusted Authenticode certificate (e.g., Azure Trusted Signing secrets).
