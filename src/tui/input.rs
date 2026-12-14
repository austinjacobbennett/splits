//! Cross-platform keyboard event types, raw byte decoder, and directional input latch.

use crate::domain::types::MoveInput;

/// Decoded keyboard events independent of platform backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Backspace,
    Tab,
    CtrlC,
}

/// Press or hardware Release action (Windows emits native Release; Unix terminals use decay latch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press { key: KeyEvent, shift: bool },
    Release { key: KeyEvent },
}

/// Parses a chunk of raw ANSI bytes into `KeyEvent`s (useful for testing & raw byte streams).
#[must_use]
pub fn parse_raw_bytes(bytes: &[u8]) -> Vec<KeyEvent> {
    let mut events = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            0x03 => {
                events.push(KeyEvent::CtrlC);
                i += 1;
            }
            b'\r' | b'\n' => {
                events.push(KeyEvent::Enter);
                i += 1;
            }
            b'\t' => {
                events.push(KeyEvent::Tab);
                i += 1;
            }
            0x7f | 0x08 => {
                events.push(KeyEvent::Backspace);
                i += 1;
            }
            0x1b => {
                if i + 2 < bytes.len() && (bytes[i + 1] == b'[' || bytes[i + 1] == b'O') {
                    match bytes[i + 2] {
                        b'A' => {
                            events.push(KeyEvent::Up);
                            i += 3;
                        }
                        b'B' => {
                            events.push(KeyEvent::Down);
                            i += 3;
                        }
                        b'C' => {
                            events.push(KeyEvent::Right);
                            i += 3;
                        }
                        b'D' => {
                            events.push(KeyEvent::Left);
                            i += 3;
                        }
                        _ => {
                            events.push(KeyEvent::Esc);
                            i += 3;
                        }
                    }
                } else {
                    events.push(KeyEvent::Esc);
                    i += 1;
                }
            }
            0x20..=0x7e => {
                events.push(KeyEvent::Char(b as char));
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    events
}

/// Smooths terminal key-repeat gaps into fluid 8-way bullet-hell movement on Unix while also
/// honoring instant hardware `Release` events on Windows Console.
#[derive(Debug, Clone, Default)]
pub struct InputLatch {
    up_timer: f32,
    down_timer: f32,
    left_timer: f32,
    right_timer: f32,
    shift_focus_timer: f32,
    pub focus_toggled: bool,
}

const KEY_HOLD_WINDOW: f32 = 0.28;
const SHIFT_FOCUS_WINDOW: f32 = 0.30;

impl InputLatch {
    pub fn reset(&mut self) {
        self.up_timer = 0.0;
        self.down_timer = 0.0;
        self.left_timer = 0.0;
        self.right_timer = 0.0;
        self.shift_focus_timer = 0.0;
        self.focus_toggled = false;
    }

    pub fn on_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Press { key, shift } => {
                if shift {
                    self.shift_focus_timer = SHIFT_FOCUS_WINDOW;
                }
                self.on_key(key);
            }
            KeyAction::Release { key } => self.on_key_release(key),
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Up | KeyEvent::Char('w' | 'k') => {
                self.up_timer = KEY_HOLD_WINDOW;
                self.down_timer = 0.0;
            }
            KeyEvent::Down | KeyEvent::Char('s' | 'j') => {
                self.down_timer = KEY_HOLD_WINDOW;
                self.up_timer = 0.0;
            }
            KeyEvent::Left | KeyEvent::Char('a' | 'h') => {
                self.left_timer = KEY_HOLD_WINDOW;
                self.right_timer = 0.0;
            }
            KeyEvent::Right | KeyEvent::Char('d' | 'l') => {
                self.right_timer = KEY_HOLD_WINDOW;
                self.left_timer = 0.0;
            }
            // Shift + WASD sends uppercase letters on all platforms.
            KeyEvent::Char('W' | 'K') => {
                self.up_timer = KEY_HOLD_WINDOW;
                self.down_timer = 0.0;
                self.shift_focus_timer = SHIFT_FOCUS_WINDOW;
            }
            KeyEvent::Char('S' | 'J') => {
                self.down_timer = KEY_HOLD_WINDOW;
                self.up_timer = 0.0;
                self.shift_focus_timer = SHIFT_FOCUS_WINDOW;
            }
            KeyEvent::Char('A' | 'H') => {
                self.left_timer = KEY_HOLD_WINDOW;
                self.right_timer = 0.0;
                self.shift_focus_timer = SHIFT_FOCUS_WINDOW;
            }
            KeyEvent::Char('D' | 'L') => {
                self.right_timer = KEY_HOLD_WINDOW;
                self.left_timer = 0.0;
                self.shift_focus_timer = SHIFT_FOCUS_WINDOW;
            }
            KeyEvent::Char(' ' | 'f' | 'F') => {
                self.focus_toggled = !self.focus_toggled;
            }
            KeyEvent::Char('x' | 'X') => {
                self.up_timer = 0.0;
                self.down_timer = 0.0;
                self.left_timer = 0.0;
                self.right_timer = 0.0;
            }
            _ => {}
        }
    }

    /// Immediately clears movement axis when the OS reports a native key-up event (Windows).
    pub fn on_key_release(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Up | KeyEvent::Char('w' | 'W' | 'k' | 'K') => {
                self.up_timer = 0.0;
            }
            KeyEvent::Down | KeyEvent::Char('s' | 'S' | 'j' | 'J') => {
                self.down_timer = 0.0;
            }
            KeyEvent::Left | KeyEvent::Char('a' | 'A' | 'h' | 'H') => {
                self.left_timer = 0.0;
            }
            KeyEvent::Right | KeyEvent::Char('d' | 'D' | 'l' | 'L') => {
                self.right_timer = 0.0;
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.up_timer = (self.up_timer - dt).max(0.0);
        self.down_timer = (self.down_timer - dt).max(0.0);
        self.left_timer = (self.left_timer - dt).max(0.0);
        self.right_timer = (self.right_timer - dt).max(0.0);
        self.shift_focus_timer = (self.shift_focus_timer - dt).max(0.0);
    }

    #[must_use]
    pub fn sample(&self) -> MoveInput {
        let mut mx = 0.0_f32;
        let mut my = 0.0_f32;
        if self.left_timer > 0.0 {
            mx -= 1.0;
        }
        if self.right_timer > 0.0 {
            mx += 1.0;
        }
        if self.up_timer > 0.0 {
            my -= 1.0;
        }
        if self.down_timer > 0.0 {
            my += 1.0;
        }
        MoveInput {
            move_x: mx,
            move_y: my,
            focus: self.focus_toggled || self.shift_focus_timer > 0.0,
        }
    }
}
