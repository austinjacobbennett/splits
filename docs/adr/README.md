# Architecture Decision Records (ADRs)

ADRs capture **why** non-obvious technical choices were made. They are a primary tool for **Curiosity**: before changing an unusual pattern or workaround, check here to see what constraint led to it.

## When to Write an ADR

Write a short ADR when a decision:
- Introduces or replaces a core dependency, storage engine, or protocol.
- Establishes a cross-cutting convention or security/data invariant.
- Makes a non-obvious trade-off that future contributors (human or AI) might otherwise "refactor away."

## Naming & Lifecycle

1. Copy [`0000-template.md`](0000-template.md) to `NNNN-short-kebab-title.md` (e.g., `0001-use-integer-cents.md`).
2. Keep it under ~1 page.
3. Update the status (`Proposed` → `Accepted` → `Superseded by NNNN`). Never silently delete historical ADRs—supersede them so history stays intact.

## Index

| ADR | Title | Status | Date |
| :--- | :--- | :--- | :--- |
| [`0000`](0000-template.md) | ADR Template | Template | — |
| [`0001`](0001-pure-std-rust-tui-architecture.md) | Pure `std` Rust Architecture with ANSI 8-Bit TUI | Superseded by 0002 (TUI backend) | 2026-12-14 |
| [`0002`](0002-crossterm-native-windows-exe.md) | Cross-Platform `crossterm` Terminal Backend for Native Windows `.exe` | Accepted | 2026-12-14 |
| [`0003`](0003-graphical-launcher-and-windows-packaging.md) | Native 2D Graphical Frontend, Separate Pre-Launch Settings Window, and Windows PE Packaging | Accepted | 2026-12-14 |
