//! SPLITS — an 8-bit roguelike bullet-hell zombie shooter in Rust.

#![forbid(unsafe_code)]

pub mod domain;
pub mod gui;
#[cfg(not(target_arch = "wasm32"))]
pub mod tui;
