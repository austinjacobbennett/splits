//! Cross-platform native terminal raw-mode guard and event polling (Windows, macOS, Linux).

use std::io::{self, Write};
use std::time::Duration;

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::style::ResetColor;
use crossterm::terminal::{
    self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, SetSize, SetTitle,
};
use crossterm::tty::IsTty;

use crate::tui::input::{KeyAction, KeyEvent};

/// RAII guard that enters raw mode + alternate screen (with Windows VT support)
/// and always restores the terminal on drop.
pub struct TerminalGuard;

impl TerminalGuard {
    pub fn enter() -> io::Result<Self> {
        if !io::stdout().is_tty() {
            return Err(io::Error::other(
                "interactive terminal (TTY) required — run SPLITS directly in a terminal or double-click splits.exe",
            ));
        }

        terminal::enable_raw_mode()?;

        let mut stdout = io::stdout();
        // Best-effort expand small default Windows conhost windows (e.g. 80x25) to fit 98x27.
        if let Ok((cols, rows)) = terminal::size() {
            if cols < 100 || rows < 29 {
                let _ = execute!(stdout, SetSize(cols.max(100), rows.max(29)));
            }
        }

        execute!(
            stdout,
            EnterAlternateScreen,
            SetTitle("SPLITS — 8-Bit Bullet-Hell Zombie Shooter"),
            Hide,
            Clear(ClearType::All),
            MoveTo(0, 0)
        )?;
        stdout.flush()?;

        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(stdout, ResetColor, Show, LeaveAlternateScreen);
        let _ = stdout.flush();
        let _ = terminal::disable_raw_mode();
    }
}

/// Queries `(cols, rows)` of the attached terminal/console window.
#[must_use]
pub fn terminal_size() -> (usize, usize) {
    terminal::size()
        .map(|(c, r)| (usize::from(c), usize::from(r)))
        .unwrap_or((100, 30))
}

/// Drains all currently queued terminal key events without blocking.
pub fn poll_key_actions() -> io::Result<Vec<KeyAction>> {
    let mut actions = Vec::new();
    while event::poll(Duration::ZERO)? {
        if let Event::Key(key_ev) = event::read()? {
            if let Some(action) = translate_crossterm_key(key_ev) {
                actions.push(action);
            }
        }
    }
    Ok(actions)
}

/// Pure translation from a `crossterm` key event to our internal `KeyAction`.
#[must_use]
pub fn translate_crossterm_key(ev: crossterm::event::KeyEvent) -> Option<KeyAction> {
    let shift = ev.modifiers.contains(KeyModifiers::SHIFT);
    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);

    let mapped = match ev.code {
        KeyCode::Char('c' | 'C') if ctrl => KeyEvent::CtrlC,
        KeyCode::Char(c) => {
            if shift && c.is_ascii_lowercase() {
                KeyEvent::Char(c.to_ascii_uppercase())
            } else {
                KeyEvent::Char(c)
            }
        }
        KeyCode::Up => KeyEvent::Up,
        KeyCode::Down => KeyEvent::Down,
        KeyCode::Left => KeyEvent::Left,
        KeyCode::Right => KeyEvent::Right,
        KeyCode::Enter => KeyEvent::Enter,
        KeyCode::Esc => KeyEvent::Esc,
        KeyCode::Backspace => KeyEvent::Backspace,
        KeyCode::Tab => KeyEvent::Tab,
        _ => return None,
    };

    match ev.kind {
        KeyEventKind::Press | KeyEventKind::Repeat => Some(KeyAction::Press { key: mapped, shift }),
        KeyEventKind::Release => Some(KeyAction::Release { key: mapped }),
    }
}
