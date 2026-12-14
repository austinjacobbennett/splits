//! Double-buffered 8-bit ANSI TrueColor terminal canvas and screen renderers.

use std::fmt::Write as _;

use crate::domain::config::{challenge_spec, class_spec, enemy_spec, powerup_spec, weapon_spec};
use crate::domain::profile::Profile;
use crate::domain::state::{EnemyBulletStyle, GameState, ParticleKind};
use crate::domain::types::{ChallengeId, ClassId, EnemyKind, Loadout, PowerupKind, Vec2, WeaponId};
use crate::tui::palette::{self, Color};

pub const FRAME_WIDTH: usize = 98;
pub const FRAME_HEIGHT: usize = 27;

const ARENA_ORIGIN_X: usize = 1;
const ARENA_ORIGIN_Y: usize = 2;
const ARENA_COLS: usize = 68;
const ARENA_ROWS: usize = 22;
const HUD_X: usize = 71;
const HUD_W: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: palette::TEXT_PRIMARY,
            bg: palette::BG_VOID,
            bold: false,
        }
    }
}

/// Off-screen character grid that serializes to a single flicker-free ANSI frame string.
#[derive(Debug, Clone)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    cells: Vec<Cell>,
}

impl Canvas {
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![Cell::default(); width * height],
        }
    }

    pub fn clear(&mut self, bg: Color) {
        self.cells.fill(Cell {
            ch: ' ',
            fg: palette::TEXT_PRIMARY,
            bg,
            bold: false,
        });
    }

    pub fn set(&mut self, x: usize, y: usize, ch: char, fg: Color, bg: Color, bold: bool) {
        if x < self.width && y < self.height {
            self.cells[y * self.width + x] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn set_fg(&mut self, x: usize, y: usize, ch: char, fg: Color, bold: bool) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            let bg = self.cells[idx].bg;
            self.cells[idx] = Cell { ch, fg, bg, bold };
        }
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str, fg: Color, bg: Color, bold: bool) {
        for (i, ch) in text.chars().enumerate() {
            if x + i >= self.width {
                break;
            }
            self.set(x + i, y, ch, fg, bg, bold);
        }
    }

    pub fn draw_text_transparent(&mut self, x: usize, y: usize, text: &str, fg: Color, bold: bool) {
        for (i, ch) in text.chars().enumerate() {
            if x + i >= self.width {
                break;
            }
            self.set_fg(x + i, y, ch, fg, bold);
        }
    }

    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, bg: Color) {
        for row in y..(y + h).min(self.height) {
            for col in x..(x + w).min(self.width) {
                self.set(col, row, ' ', palette::TEXT_PRIMARY, bg, false);
            }
        }
    }

    pub fn draw_box(&mut self, x: usize, y: usize, w: usize, h: usize, fg: Color, bg: Color) {
        if w < 2 || h < 2 {
            return;
        }
        let x2 = x + w - 1;
        let y2 = y + h - 1;
        self.set(x, y, '╔', fg, bg, false);
        self.set(x2, y, '╗', fg, bg, false);
        self.set(x, y2, '╚', fg, bg, false);
        self.set(x2, y2, '╝', fg, bg, false);
        for col in (x + 1)..x2 {
            self.set(col, y, '═', fg, bg, false);
            self.set(col, y2, '═', fg, bg, false);
        }
        for row in (y + 1)..y2 {
            self.set(x, row, '║', fg, bg, false);
            self.set(x2, row, '║', fg, bg, false);
        }
    }

    /// Serializes the canvas into a single ANSI TrueColor string with color run-length deduplication.
    #[must_use]
    pub fn render_ansi(&self) -> String {
        let mut out = String::with_capacity(self.width * self.height * 12);
        out.push_str("\x1b[H");
        let mut cur_fg: Option<Color> = None;
        let mut cur_bg: Option<Color> = None;
        let mut cur_bold = false;

        for y in 0..self.height {
            for x in 0..self.width {
                let cell = self.cells[y * self.width + x];
                if cell.bold != cur_bold {
                    if cell.bold {
                        out.push_str("\x1b[1m");
                    } else {
                        out.push_str("\x1b[22m");
                    }
                    cur_bold = cell.bold;
                }
                if cur_fg != Some(cell.fg) {
                    let _ = write!(out, "\x1b[38;2;{};{};{}m", cell.fg.r, cell.fg.g, cell.fg.b);
                    cur_fg = Some(cell.fg);
                }
                if cur_bg != Some(cell.bg) {
                    let _ = write!(out, "\x1b[48;2;{};{};{}m", cell.bg.r, cell.bg.g, cell.bg.b);
                    cur_bg = Some(cell.bg);
                }
                out.push(cell.ch);
            }
            if y + 1 < self.height {
                out.push_str("\x1b[0m\r\n");
                cur_fg = None;
                cur_bg = None;
                cur_bold = false;
            }
        }
        out.push_str("\x1b[0m");
        out
    }
}

/// 8-bit pixel-art logo for SPLITS.
const LOGO_LINES: [&str; 5] = [
    "███████╗██████╗ ██╗     ██╗████████╗███████╗",
    "██╔════╝██╔══██╗██║     ██║╚══██╔══╝██╔════╝",
    "███████╗██████╔╝██║     ██║   ██║   ███████╗",
    "╚════██║██╔═══╝ ██║     ██║   ██║   ╚════██║",
    "███████║██║     ███████╗██║   ██║   ███████║",
];

pub fn draw_title_screen(canvas: &mut Canvas, profile: &Profile, selected: usize, tick: u64) {
    canvas.clear(palette::BG_VOID);
    canvas.draw_box(
        0,
        0,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        palette::BORDER,
        palette::BG_VOID,
    );

    // Subtle animated 8-bit starfield / bullet sparks in background.
    for i in 0..24 {
        let sx = ((i * 19 + (tick as usize) / 2) % (FRAME_WIDTH - 4)) + 2;
        let sy = ((i * 7 + 3) % (FRAME_HEIGHT - 4)) + 2;
        let glyph = if i % 3 == 0 { '·' } else { '•' };
        let col = if i % 4 == 0 {
            palette::EBULLET_SPIRAL
        } else {
            palette::TEXT_DIM
        };
        canvas.set(sx, sy, glyph, col, palette::BG_VOID, false);
    }

    let logo_colors = [
        palette::PLAYER_MAIN,
        Color::rgb(96, 224, 255),
        Color::rgb(168, 178, 255),
        palette::EBULLET_SPIRAL,
        palette::HP_RED,
    ];
    for (idx, line) in LOGO_LINES.iter().enumerate() {
        let len = line.chars().count();
        let x = (FRAME_WIDTH.saturating_sub(len)) / 2;
        canvas.draw_text(x, 3 + idx, line, logo_colors[idx], palette::BG_VOID, true);
    }

    let subtitle = "8-BIT ROGUELIKE BULLET-HELL ZOMBIE SHOOTER  •  NATIVE RUST";
    canvas.draw_text(
        FRAME_WIDTH.saturating_sub(subtitle.chars().count()) / 2,
        9,
        subtitle,
        palette::GOLD,
        palette::BG_VOID,
        true,
    );

    let items = [
        (
            "PLAY / LOADOUT",
            "Choose class, mix unlocked weapons & start run",
        ),
        ("CHALLENGES", "View unlockable starting flexibility rewards"),
        ("QUIT", "Exit to terminal"),
    ];

    for (idx, (label, desc)) in items.iter().enumerate() {
        let y = 13 + idx * 2;
        let is_sel = idx == selected;
        let bg = if is_sel {
            palette::BG_SELECT
        } else {
            palette::BG_VOID
        };
        let fg = if is_sel {
            palette::PLAYER_MAIN
        } else {
            palette::TEXT_PRIMARY
        };
        canvas.fill_rect(20, y, 58, 1, bg);
        let prefix = if is_sel { "▶ " } else { "  " };
        canvas.draw_text(22, y, &format!("{prefix}{label:<16}"), fg, bg, is_sel);
        canvas.draw_text(41, y, desc, palette::TEXT_MUTED, bg, false);
    }

    // Lifetime records bar.
    canvas.draw_box(12, 20, 74, 4, palette::BORDER, palette::BG_HUD);
    canvas.fill_rect(13, 21, 72, 2, palette::BG_HUD);
    let stats_line = format!(
        "BEST SCORE: {:<8}  BEST WAVE: {:<3}  KILLS: {:<6}  CHALLENGES: {}/{}",
        profile.best_score,
        profile.best_wave,
        profile.total_kills,
        profile.completed_count(),
        ChallengeId::ALL.len()
    );
    canvas.draw_text(
        15,
        21,
        &stats_line,
        palette::TEXT_PRIMARY,
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        15,
        22,
        "Controls: WASD/Arrows Move  •  Shift+WASD or Space Focus-Slow  •  Enter Select",
        palette::TEXT_MUTED,
        palette::BG_HUD,
        false,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadoutRow {
    Class,
    Weapon,
    Starter1,
    Starter2,
    Overdrive,
    StartRun,
}

impl LoadoutRow {
    pub const ALL: [Self; 6] = [
        Self::Class,
        Self::Weapon,
        Self::Starter1,
        Self::Starter2,
        Self::Overdrive,
        Self::StartRun,
    ];
}

pub fn draw_loadout_screen(
    canvas: &mut Canvas,
    profile: &Profile,
    loadout: &Loadout,
    starter_slots: [Option<PowerupKind>; 2],
    selected_row: usize,
    error_banner: Option<&str>,
) {
    canvas.clear(palette::BG_VOID);
    canvas.draw_box(
        0,
        0,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        palette::BORDER_ACCENT,
        palette::BG_VOID,
    );

    canvas.draw_text(
        3,
        1,
        "PRE-RUN LOADOUT  [←/→ Change  •  ↑/↓ Row  •  Enter Launch  •  Esc Back]",
        palette::PLAYER_MAIN,
        palette::BG_VOID,
        true,
    );

    let c_spec = class_spec(loadout.class);
    let w_spec = weapon_spec(loadout.weapon);
    let allowed_weapons = profile.allowed_weapons_for_class(loadout.class);
    let slots = profile.starter_powerup_slots();

    // Left column: selectable loadout controls.
    let rows_y = [4, 7, 10, 13, 16, 20];
    for (idx, row) in LoadoutRow::ALL.iter().enumerate() {
        let y = rows_y[idx];
        let is_sel = idx == selected_row;
        let bg = if is_sel {
            palette::BG_SELECT
        } else {
            palette::BG_HUD
        };
        canvas.fill_rect(3, y, 52, 2, bg);
        let arrow = if is_sel { "▶" } else { " " };

        match row {
            LoadoutRow::Class => {
                canvas.draw_text(
                    4,
                    y,
                    &format!("{arrow} CLASS:   < {:<12} >", c_spec.name),
                    palette::PLAYER_MAIN,
                    bg,
                    true,
                );
                canvas.draw_text(
                    6,
                    y + 1,
                    &format!(
                        "Default Weapon: {}",
                        weapon_spec(c_spec.starting_weapon).name
                    ),
                    palette::TEXT_MUTED,
                    bg,
                    false,
                );
            }
            LoadoutRow::Weapon => {
                let mix_tag = if allowed_weapons.len() > 1 {
                    format!("MIXED ({}/{})", allowed_weapons.len(), WeaponId::ALL.len())
                } else {
                    "CLASS-LOCKED".to_string()
                };
                canvas.draw_text(
                    4,
                    y,
                    &format!("{arrow} WEAPON:  < {:<18} >", w_spec.name),
                    palette::BULLET_CARBINE,
                    bg,
                    true,
                );
                canvas.draw_text(
                    6,
                    y + 1,
                    &format!("{mix_tag}  (Clear First Blood / Bullet Dancer / Kingslayer)"),
                    if allowed_weapons.len() > 1 {
                        palette::EMERALD
                    } else {
                        palette::LOCKED_GRAY
                    },
                    bg,
                    false,
                );
            }
            LoadoutRow::Starter1 => {
                if slots >= 1 {
                    let label = starter_slots[0].map_or("None", |k| powerup_spec(k).name);
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} POWER #1:< {:<18} >", label),
                        palette::EMERALD,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "Starts equipped at Wave 1 (Unlocked via Hoarder)",
                        palette::TEXT_MUTED,
                        bg,
                        false,
                    );
                } else {
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} POWER #1: [LOCKED]"),
                        palette::LOCKED_GRAY,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "Unlock: Complete 'Hoarder' (12 powerups in 1 run)",
                        palette::LOCKED_GRAY,
                        bg,
                        false,
                    );
                }
            }
            LoadoutRow::Starter2 => {
                if slots >= 2 {
                    let label = starter_slots[1].map_or("None", |k| powerup_spec(k).name);
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} POWER #2:< {:<18} >", label),
                        palette::EMERALD,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "2nd starter powerup (Unlocked via Untouchable)",
                        palette::TEXT_MUTED,
                        bg,
                        false,
                    );
                } else {
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} POWER #2: [LOCKED]"),
                        palette::LOCKED_GRAY,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "Unlock: Complete 'Untouchable' (flawless wave)",
                        palette::LOCKED_GRAY,
                        bg,
                        false,
                    );
                }
            }
            LoadoutRow::Overdrive => {
                if profile.overdrive_unlocked() {
                    let val = if loadout.overdrive {
                        "ON  (2x SCORE)"
                    } else {
                        "OFF"
                    };
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} OVERDRIVE:< {:<16} >", val),
                        palette::GOLD,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "Faster waves, +50% powerup drops, 2x score",
                        palette::TEXT_MUTED,
                        bg,
                        false,
                    );
                } else {
                    canvas.draw_text(
                        4,
                        y,
                        &format!("{arrow} OVERDRIVE: [LOCKED]"),
                        palette::LOCKED_GRAY,
                        bg,
                        true,
                    );
                    canvas.draw_text(
                        6,
                        y + 1,
                        "Unlock: Complete 'Grim Reaper' (50 kills in 1 run)",
                        palette::LOCKED_GRAY,
                        bg,
                        false,
                    );
                }
            }
            LoadoutRow::StartRun => {
                let start_bg = if is_sel {
                    palette::EMERALD
                } else {
                    palette::BG_SELECT
                };
                let start_fg = if is_sel {
                    palette::BG_VOID
                } else {
                    palette::EMERALD
                };
                canvas.fill_rect(3, y, 52, 2, start_bg);
                canvas.draw_text(16, y, "▶  ENTER THE GRAVEYARD  ◀", start_fg, start_bg, true);
                canvas.draw_text(
                    18,
                    y + 1,
                    "[Press ENTER to start]",
                    start_fg,
                    start_bg,
                    false,
                );
            }
        }
    }

    // Right column: Class & Weapon Inspector card.
    canvas.draw_box(57, 4, 38, 18, palette::BORDER, palette::BG_HUD);
    canvas.fill_rect(58, 5, 36, 16, palette::BG_HUD);

    canvas.draw_text(
        59,
        5,
        &format!("CLASS: {} [{}]", c_spec.name.to_uppercase(), c_spec.tag),
        palette::PLAYER_MAIN,
        palette::BG_HUD,
        true,
    );
    // 8-bit class portrait icon
    let portrait = class_portrait(loadout.class);
    for (i, line) in portrait.iter().enumerate() {
        canvas.draw_text(
            60,
            6 + i,
            line,
            class_color(loadout.class),
            palette::BG_HUD,
            true,
        );
    }
    canvas.draw_text(
        70,
        6,
        &format!("HP:     {}", "♥".repeat(c_spec.max_hp as usize)),
        palette::HP_RED,
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        70,
        7,
        &format!("SPEED:  {:.1}", c_spec.move_speed),
        palette::TEXT_PRIMARY,
        palette::BG_HUD,
        false,
    );
    canvas.draw_text(
        70,
        8,
        &format!("MAGNET: {:.1}m", c_spec.magnet_radius),
        palette::SHIELD_CYAN,
        palette::BG_HUD,
        false,
    );

    canvas.draw_text(
        59,
        10,
        &format!("PASSIVE: {}", c_spec.passive_name),
        palette::GOLD,
        palette::BG_HUD,
        true,
    );
    draw_wrapped(
        canvas,
        59,
        11,
        34,
        c_spec.passive_desc,
        palette::TEXT_MUTED,
        palette::BG_HUD,
    );

    canvas.draw_text(
        59,
        14,
        &format!("WEAPON: {}", w_spec.name),
        palette::BULLET_CARBINE,
        palette::BG_HUD,
        true,
    );
    draw_wrapped(
        canvas,
        59,
        15,
        34,
        w_spec.description,
        palette::TEXT_MUTED,
        palette::BG_HUD,
    );
    canvas.draw_text(
        59,
        18,
        &format!(
            "DMG:{:.0}  PELLETS:{}  RATE:{:.1}/s",
            w_spec.damage,
            w_spec.pellets,
            1.0 / w_spec.fire_interval
        ),
        palette::TEXT_PRIMARY,
        palette::BG_HUD,
        false,
    );
    canvas.draw_text(
        59,
        20,
        &format!(
            "UNLOCKED CHALLENGES: {}/{}",
            profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        palette::GOLD,
        palette::BG_HUD,
        true,
    );

    if let Some(err) = error_banner {
        canvas.fill_rect(3, 24, 92, 1, palette::BG_FLASH_DAMAGE);
        canvas.draw_text(
            5,
            24,
            err,
            palette::TEXT_PRIMARY,
            palette::BG_FLASH_DAMAGE,
            true,
        );
    } else {
        canvas.draw_text(
            3,
            24,
            "Tip: Complete Challenges to mix any weapon onto any class and unlock starter powerups!",
            palette::TEXT_MUTED,
            palette::BG_VOID,
            false,
        );
    }
}

pub fn draw_challenges_screen(canvas: &mut Canvas, profile: &Profile) {
    canvas.clear(palette::BG_VOID);
    canvas.draw_box(
        0,
        0,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        palette::BORDER_GOLD,
        palette::BG_VOID,
    );
    canvas.draw_text(
        3,
        1,
        &format!(
            "CHALLENGES & STARTING FLEXIBILITY UNLOCKS  ({}/{})   [Esc/Enter Back]",
            profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        palette::GOLD,
        palette::BG_VOID,
        true,
    );

    for (idx, challenge) in ChallengeId::ALL.iter().enumerate() {
        let spec = challenge_spec(*challenge);
        let done = profile.is_completed(*challenge);
        let y = 4 + idx * 3;
        let bg = if done {
            Color::rgb(26, 36, 28)
        } else {
            palette::BG_HUD
        };
        canvas.fill_rect(3, y, 92, 2, bg);
        let status = if done { "[★ DONE]" } else { "[  TODO]" };
        let status_fg = if done {
            palette::GOLD
        } else {
            palette::LOCKED_GRAY
        };
        canvas.draw_text(4, y, status, status_fg, bg, true);
        canvas.draw_text(
            14,
            y,
            &format!("{:<16} — {}", spec.name, spec.requirement),
            palette::TEXT_PRIMARY,
            bg,
            true,
        );
        canvas.draw_text(
            14,
            y + 1,
            &format!("Unlock: {}", spec.reward),
            if done {
                palette::EMERALD
            } else {
                palette::TEXT_MUTED
            },
            bg,
            false,
        );
    }

    canvas.draw_text(
        3,
        24,
        "Challenges are evaluated automatically mid-run and saved to your profile!",
        palette::TEXT_MUTED,
        palette::BG_VOID,
        false,
    );
}

pub fn draw_gameplay(canvas: &mut Canvas, state: &GameState, paused: bool) {
    canvas.clear(palette::BG_VOID);

    // Subtle 1-cell shake offset on heavy impacts.
    let shake_x: isize =
        if state.shake_timer > 0.0 && ((state.elapsed * 45.0) as u32).is_multiple_of(2) {
            1
        } else {
            0
        };

    // Top bar: Title / Wave / Boss HP bar.
    if let Some(boss) = state.active_boss() {
        let ratio = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
        let bar_w = 42usize;
        let filled = ((bar_w as f32) * ratio).round() as usize;
        canvas.draw_text(
            2,
            0,
            "☠ THE MARROW KING:",
            palette::ENEMY_BOSS,
            palette::BG_VOID,
            true,
        );
        let bar = format!(
            "[{}{}] {:>3.0}%",
            "█".repeat(filled),
            "░".repeat(bar_w.saturating_sub(filled)),
            ratio * 100.0
        );
        canvas.draw_text(22, 0, &bar, palette::HP_RED, palette::BG_VOID, true);
    } else {
        let mode = if state.loadout.overdrive {
            "  ★ OVERDRIVE ★"
        } else {
            ""
        };
        canvas.draw_text(
            2,
            0,
            &format!(
                "SPLITS  •  WAVE {}  •  REMAINING: {}{mode}",
                state.wave,
                state.enemies.len() + state.wave_spawns_remaining as usize
            ),
            palette::PLAYER_MAIN,
            palette::BG_VOID,
            true,
        );
    }

    // Arena frame & checkerboard 8-bit graveyard floor.
    let border_col = if state.damage_flash_timer > 0.0 {
        palette::HP_RED
    } else if state.player.focus_active {
        palette::PLAYER_MAIN
    } else {
        palette::BORDER
    };
    canvas.draw_box(
        0,
        1,
        ARENA_COLS + 2,
        ARENA_ROWS + 2,
        border_col,
        palette::BG_VOID,
    );

    for row in 0..ARENA_ROWS {
        for col in 0..ARENA_COLS {
            let bg = if state.damage_flash_timer > 0.14 {
                palette::BG_FLASH_DAMAGE
            } else if ((row + col / 2) % 2) == 0 {
                palette::BG_ARENA_A
            } else {
                palette::BG_ARENA_B
            };
            let deco = if (row * 17 + col * 31) % 97 == 0 {
                '·'
            } else {
                ' '
            };
            canvas.set(
                ARENA_ORIGIN_X + col,
                ARENA_ORIGIN_Y + row,
                deco,
                palette::TEXT_DIM,
                bg,
                false,
            );
        }
    }

    let cam = state.camera_origin();

    // 1. Particles (behind entities).
    for p in &state.particles {
        if let Some((sx, sy)) = world_to_screen(p.pos, cam, shake_x) {
            let (ch, col) = match p.kind {
                ParticleKind::HitSpark => ('*', palette::BULLET_CARBINE),
                ParticleKind::ZombieBurst => ('%', palette::ENEMY_SHAMBLER),
                ParticleKind::BloodDrop => ('.', palette::HP_RED),
                ParticleKind::BladeSlash => ('/', palette::HP_RED),
                ParticleKind::GrazeSpark => ('✦', palette::PLAYER_MAIN),
                ParticleKind::LightningArc => ('⚡', palette::BULLET_VOLT),
                ParticleKind::FlameEmber => ('^', palette::ENEMY_BURNING),
                ParticleKind::HealNova => ('+', palette::EMERALD),
                ParticleKind::Shockwave => ('◎', palette::GOLD),
                ParticleKind::SporeGlow => ('·', Color::rgb(p.rgb[0], p.rgb[1], p.rgb[2])),
            };
            canvas.set_fg(sx, sy, ch, col, true);
        }
    }

    // 2. Powerup pickups dropped by zombies.
    for pickup in &state.pickups {
        // Blink during the last 3.5 seconds before expiring.
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        if let Some((sx, sy)) = world_to_screen(pickup.pos, cam, shake_x) {
            let (glyph, col) = powerup_visual(pickup.kind);
            canvas.set_fg(sx, sy, glyph, col, true);
            if sx + 1 < ARENA_ORIGIN_X + ARENA_COLS {
                let badge_char = powerup_spec(pickup.kind)
                    .badge
                    .chars()
                    .next()
                    .unwrap_or('+');
                canvas.set_fg(sx + 1, sy, badge_char, col, false);
            }
        }
    }

    // 3. Player bullets.
    for b in &state.player_bullets {
        if let Some((sx, sy)) = world_to_screen(b.pos, cam, shake_x) {
            let col = if b.is_spark {
                palette::ENEMY_BURNING
            } else {
                weapon_color(b.weapon)
            };
            let ch = if b.is_blade || b.weapon == WeaponId::Sawblade {
                if ((state.elapsed * 20.0) as u32).is_multiple_of(2) {
                    '✹'
                } else {
                    '✳'
                }
            } else if b.weapon == WeaponId::VoltCoil {
                '◆'
            } else {
                direction_glyph(b.vel)
            };
            canvas.set_fg(sx, sy, ch, col, true);
        }
    }

    // 4. Zombies & Bosses.
    for e in &state.enemies {
        if let Some((sx, sy)) = world_to_screen(e.pos, cam, shake_x) {
            let col = if e.hit_flash > 0.0 {
                palette::ENEMY_FLASH
            } else if e.burn_timer > 0.0 && ((state.elapsed * 12.0) as u32).is_multiple_of(2) {
                palette::ENEMY_BURNING
            } else if e.chill_timer > 0.0 {
                palette::ENEMY_CHILLED
            } else {
                enemy_color(e.kind)
            };

            if e.kind.is_boss() {
                // Multi-cell 8-bit boss sprite!
                let lx = sx.saturating_sub(2).max(ARENA_ORIGIN_X);
                if sy > ARENA_ORIGIN_Y {
                    canvas.draw_text_transparent(lx, sy - 1, "╔☠═☠╗", col, true);
                }
                canvas.draw_text_transparent(lx, sy, "║M●K║", col, true);
                if sy + 1 < ARENA_ORIGIN_Y + ARENA_ROWS {
                    canvas.draw_text_transparent(lx, sy + 1, "╚╩═╩╝", col, true);
                }
            } else {
                let (c1, c2) = enemy_glyphs(e.kind);
                canvas.set_fg(sx, sy, c1, col, true);
                if sx + 1 < ARENA_ORIGIN_X + ARENA_COLS {
                    canvas.set_fg(sx + 1, sy, c2, col, true);
                }
            }
        }
    }

    // 5. Orbital Guard shields.
    for orb in state.player.orbit_positions() {
        if let Some((sx, sy)) = world_to_screen(orb, cam, shake_x) {
            canvas.set_fg(sx, sy, '◉', palette::ORBIT_GUARD, true);
        }
    }

    // 6. Player survivor & Focus hitbox core.
    if let Some((px, py)) = world_to_screen(state.player.pos, cam, shake_x) {
        let blink_skip =
            state.player.invuln_timer > 0.0 && ((state.elapsed * 18.0) as u32).is_multiple_of(2);
        if !blink_skip {
            let p_col = if state.player.invuln_timer > 0.0 {
                palette::PLAYER_INVULN
            } else {
                palette::PLAYER_MAIN
            };
            if state.player.focus_active {
                // Classic bullet-hell visible core!
                if px > ARENA_ORIGIN_X {
                    canvas.set_fg(px - 1, py, '‹', p_col, false);
                }
                canvas.set_fg(px, py, '◆', palette::PLAYER_FOCUS_CORE, true);
                if px + 1 < ARENA_ORIGIN_X + ARENA_COLS {
                    canvas.set_fg(px + 1, py, '›', p_col, false);
                }
            } else {
                canvas.set_fg(px, py, '@', p_col, true);
            }
        }
    }

    // 7. Enemy bullets rendered ON TOP so lethal hazards are never occluded!
    for eb in &state.enemy_bullets {
        if let Some((sx, sy)) = world_to_screen(eb.pos, cam, shake_x) {
            let (ch, col) = match eb.style {
                EnemyBulletStyle::Acid => ('●', palette::EBULLET_ACID),
                EnemyBulletStyle::Bloat => ('◈', palette::EBULLET_BLOAT),
                EnemyBulletStyle::Spiral => ('•', palette::EBULLET_SPIRAL),
                EnemyBulletStyle::Turret => ('✦', palette::EBULLET_TURRET),
                EnemyBulletStyle::Boss => ('●', palette::EBULLET_BOSS),
            };
            canvas.set_fg(sx, sy, ch, col, true);
        }
    }

    // Wave transition banner inside arena.
    if state.wave_banner_timer > 0.0 {
        let text = if state.wave.is_multiple_of(3) {
            format!("══ WAVE {} : BOSS WAVE ══", state.wave)
        } else {
            format!("══ WAVE {} INCOMING ══", state.wave)
        };
        let bx = ARENA_ORIGIN_X + (ARENA_COLS.saturating_sub(text.chars().count())) / 2;
        let by = ARENA_ORIGIN_Y + 3;
        canvas.draw_text(bx, by, &text, palette::GOLD, palette::BG_SELECT, true);
    }

    // Right-side Retro HUD panel.
    draw_hud(canvas, state);

    // Bottom Toast / Event bar.
    canvas.fill_rect(0, 25, FRAME_WIDTH, 2, palette::BG_VOID);
    if let Some(latest) = state.toasts.last() {
        let fg = if latest.is_challenge {
            palette::GOLD
        } else {
            palette::EMERALD
        };
        let prefix = if latest.is_challenge { "★ " } else { "▸ " };
        canvas.draw_text(
            2,
            25,
            &format!("{prefix}{}", latest.text),
            fg,
            palette::BG_VOID,
            true,
        );
    } else {
        canvas.draw_text(
            2,
            25,
            "WASD/Arrows: Move  •  Shift+WASD or Space: Focus-Slow  •  X: Brake  •  P/Esc: Pause",
            palette::TEXT_MUTED,
            palette::BG_VOID,
            false,
        );
    }
    canvas.draw_text(
        2,
        26,
        &format!(
            "KILLS: {:<4}  GRAZES: {:<4}  POWERUPS: {:<3}  BOSSES: {}",
            state.summary.kills,
            state.summary.grazes,
            state.summary.powerups_collected,
            state.summary.bosses_defeated
        ),
        palette::TEXT_DIM,
        palette::BG_VOID,
        false,
    );

    if paused {
        let bx = 18;
        let by = 9;
        canvas.draw_box(bx, by, 34, 7, palette::BORDER_GOLD, palette::BG_HUD);
        canvas.fill_rect(bx + 1, by + 1, 32, 5, palette::BG_HUD);
        canvas.draw_text(
            bx + 11,
            by + 1,
            "PAUSED",
            palette::GOLD,
            palette::BG_HUD,
            true,
        );
        canvas.draw_text(
            bx + 4,
            by + 3,
            "[P / Esc]  Resume Run",
            palette::TEXT_PRIMARY,
            palette::BG_HUD,
            false,
        );
        canvas.draw_text(
            bx + 4,
            by + 4,
            "[Q]        Abandon to Menu",
            palette::HP_RED,
            palette::BG_HUD,
            false,
        );
    }
}

fn draw_hud(canvas: &mut Canvas, state: &GameState) {
    canvas.draw_box(
        HUD_X,
        1,
        HUD_W,
        ARENA_ROWS + 2,
        palette::BORDER,
        palette::BG_HUD,
    );
    canvas.fill_rect(HUD_X + 1, 2, HUD_W - 2, ARENA_ROWS, palette::BG_HUD);

    let x = HUD_X + 2;
    canvas.draw_text(
        x,
        2,
        &format!("SCORE {:>16}", state.summary.score),
        palette::GOLD,
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        x,
        3,
        &format!(
            "COMBO x{:<2}  GRAZE {:>5}",
            state.combo, state.summary.grazes
        ),
        palette::PLAYER_MAIN,
        palette::BG_HUD,
        false,
    );

    // HP hearts + shield pips.
    let hp_full = state.player.hp.max(0) as usize;
    let hp_empty = (state.player.max_hp - state.player.hp).max(0) as usize;
    let hearts = format!("{}{}", "♥".repeat(hp_full), "♡".repeat(hp_empty));
    canvas.draw_text(x, 5, "HP ", palette::TEXT_MUTED, palette::BG_HUD, false);
    canvas.draw_text(x + 3, 5, &hearts, palette::HP_RED, palette::BG_HUD, true);

    if state.player.shield > 0 {
        let shields = "◆".repeat(state.player.shield as usize);
        canvas.draw_text(
            x + 12,
            5,
            &format!("SHD {shields}"),
            palette::SHIELD_CYAN,
            palette::BG_HUD,
            true,
        );
    }

    // Focus status pill.
    let (focus_txt, focus_fg) = if state.player.focus_active {
        ("FOCUS: SLOW [TIGHT]", palette::PLAYER_MAIN)
    } else {
        ("FOCUS: NORMAL", palette::TEXT_DIM)
    };
    canvas.draw_text(
        x,
        6,
        focus_txt,
        focus_fg,
        palette::BG_HUD,
        state.player.focus_active,
    );

    // Class & Weapon.
    let c_spec = class_spec(state.player.class);
    let w_spec = weapon_spec(state.player.weapon);
    canvas.draw_text(
        x,
        8,
        &format!("CLASS:  {}", c_spec.name),
        class_color(state.player.class),
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        x,
        9,
        &format!("WEAPON: {}", w_spec.short_name),
        weapon_color(state.player.weapon),
        palette::BG_HUD,
        true,
    );

    // Active Zombie-Dropped Powerups!
    canvas.draw_text(
        x,
        11,
        "── POWERS (DROPS) ──",
        palette::TEXT_MUTED,
        palette::BG_HUD,
        true,
    );

    for (idx, kind) in PowerupKind::STACKABLE.iter().enumerate() {
        let stacks = state.player.stack(*kind) as usize;
        let spec = powerup_spec(*kind);
        let (_, col) = powerup_visual(*kind);
        let pips = format!(
            "{}{}",
            "■".repeat(stacks),
            "□".repeat(usize::from(PowerupKind::MAX_STACK).saturating_sub(stacks))
        );
        let row_y = 12 + idx;
        let label_fg = if stacks > 0 { col } else { palette::TEXT_DIM };
        canvas.draw_text(
            x,
            row_y,
            &format!("{} {} LV.{}", spec.badge, pips, stacks),
            label_fg,
            palette::BG_HUD,
            stacks > 0,
        );
    }

    // Legend for enemy bullets & drops.
    canvas.draw_text(
        x,
        21,
        "zZ/sP/@@/wW/╬╬ Zombies",
        palette::ENEMY_SHAMBLER,
        palette::BG_HUD,
        false,
    );
    canvas.draw_text(
        x,
        22,
        "● ◈ ✦ Dodge / Graze!",
        palette::EBULLET_BOSS,
        palette::BG_HUD,
        false,
    );
}

pub fn draw_game_over(canvas: &mut Canvas, state: &GameState, profile: &Profile) {
    canvas.clear(palette::BG_VOID);
    canvas.draw_box(
        0,
        0,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        palette::HP_RED,
        palette::BG_VOID,
    );

    let title = "☠  OVERRUN BY THE HORDE  ☠";
    canvas.draw_text(
        (FRAME_WIDTH - title.chars().count()) / 2,
        3,
        title,
        palette::HP_RED,
        palette::BG_VOID,
        true,
    );

    canvas.draw_box(16, 6, 66, 9, palette::BORDER, palette::BG_HUD);
    canvas.fill_rect(17, 7, 64, 7, palette::BG_HUD);

    let c_spec = class_spec(state.player.class);
    let w_spec = weapon_spec(state.player.weapon);
    canvas.draw_text(
        19,
        7,
        &format!("LOADOUT: {} + {}", c_spec.name, w_spec.name),
        palette::PLAYER_MAIN,
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        19,
        9,
        &format!(
            "FINAL SCORE: {:<10}   BEST SCORE: {}",
            state.summary.score, profile.best_score
        ),
        palette::GOLD,
        palette::BG_HUD,
        true,
    );
    canvas.draw_text(
        19,
        10,
        &format!(
            "WAVE REACHED: {:<4}  KILLS: {:<5}  GRAZES: {:<5}",
            state.summary.wave_reached, state.summary.kills, state.summary.grazes
        ),
        palette::TEXT_PRIMARY,
        palette::BG_HUD,
        false,
    );
    canvas.draw_text(
        19,
        11,
        &format!(
            "POWERUPS COLLECTED: {:<4}  BOSSES: {:<3}  FLAWLESS WAVES: {}",
            state.summary.powerups_collected,
            state.summary.bosses_defeated,
            state.summary.flawless_waves
        ),
        palette::TEXT_PRIMARY,
        palette::BG_HUD,
        false,
    );

    if state.unlocked_this_run.is_empty() {
        canvas.draw_text(
            19,
            13,
            "No new challenges unlocked this run — check Challenges for goals!",
            palette::TEXT_MUTED,
            palette::BG_HUD,
            false,
        );
    } else {
        canvas.draw_text(
            19,
            13,
            "★ NEWLY UNLOCKED CHALLENGES (SAVED TO PROFILE):",
            palette::GOLD,
            palette::BG_HUD,
            true,
        );
        for (i, ch) in state.unlocked_this_run.iter().take(4).enumerate() {
            let spec = challenge_spec(*ch);
            canvas.draw_text(
                18,
                16 + i,
                &format!("★ {} — {}", spec.name, spec.reward),
                palette::EMERALD,
                palette::BG_VOID,
                true,
            );
        }
    }

    canvas.draw_text(
        20,
        22,
        "[R / Enter] Run Again   •   [L] Loadout   •   [C] Challenges   •   [Q] Quit",
        palette::PLAYER_MAIN,
        palette::BG_VOID,
        true,
    );
}

fn world_to_screen(pos: Vec2, cam: Vec2, shake_x: isize) -> Option<(usize, usize)> {
    use crate::domain::config::{VIEWPORT_HEIGHT, VIEWPORT_WIDTH};
    let sx = ((pos.x - cam.x) / VIEWPORT_WIDTH * (ARENA_COLS as f32)).floor() as isize + shake_x;
    let sy = ((pos.y - cam.y) / VIEWPORT_HEIGHT * (ARENA_ROWS as f32)).floor() as isize;
    if sx < 0 || sy < 0 || sx >= ARENA_COLS as isize || sy >= ARENA_ROWS as isize {
        return None;
    }
    Some((ARENA_ORIGIN_X + sx as usize, ARENA_ORIGIN_Y + sy as usize))
}

fn direction_glyph(vel: Vec2) -> char {
    let ax = vel.x.abs();
    let ay = vel.y.abs();
    if ax > ay * 2.0 {
        '─'
    } else if ay > ax * 2.0 {
        '│'
    } else if vel.x * vel.y > 0.0 {
        '╲'
    } else {
        '╱'
    }
}

fn weapon_color(weapon: WeaponId) -> Color {
    match weapon {
        WeaponId::Carbine => palette::BULLET_CARBINE,
        WeaponId::Scattergun => palette::BULLET_SCATTER,
        WeaponId::CinderLance => palette::BULLET_LANCE,
        WeaponId::VoltCoil => palette::BULLET_VOLT,
        WeaponId::Sawblade => palette::BULLET_SAWBLADE,
    }
}

fn class_color(class: ClassId) -> Color {
    match class {
        ClassId::Ranger => palette::PLAYER_MAIN,
        ClassId::Breacher => palette::BULLET_SCATTER,
        ClassId::Pyro => palette::BULLET_LANCE,
        ClassId::Arcanist => palette::ORBIT_GUARD,
    }
}

fn class_portrait(class: ClassId) -> [&'static str; 3] {
    match class {
        ClassId::Ranger => [" ▄██▄ ", " ▀▒▒▀ ", " ▄██▄ "],
        ClassId::Breacher => [" ████ ", " █▓▓█ ", " ▀██▀ "],
        ClassId::Pyro => [" ▄▲▲▄ ", " ▀██▀ ", " ▄▀▀▄ "],
        ClassId::Arcanist => [" ▄✦✦▄ ", " ▐██▌ ", " ▀▄▄▀ "],
    }
}

fn enemy_color(kind: EnemyKind) -> Color {
    match kind {
        EnemyKind::Shambler => palette::ENEMY_SHAMBLER,
        EnemyKind::Spitter => palette::ENEMY_SPITTER,
        EnemyKind::Bloater => palette::ENEMY_BLOATER,
        EnemyKind::Screamer => palette::ENEMY_SCREAMER,
        EnemyKind::NecroTurret => palette::ENEMY_TURRET,
        EnemyKind::BossMarrowKing => palette::ENEMY_BOSS,
        EnemyKind::BossPyreJuggernaut => palette::ENEMY_BURNING,
        EnemyKind::BossPlagueArchon => palette::ENEMY_BLOATER,
    }
}

fn enemy_glyphs(kind: EnemyKind) -> (char, char) {
    match kind {
        EnemyKind::Shambler => ('z', 'Z'),
        EnemyKind::Spitter => ('s', 'P'),
        EnemyKind::Bloater => ('@', '@'),
        EnemyKind::Screamer => ('w', 'W'),
        EnemyKind::NecroTurret => ('╬', '╬'),
        EnemyKind::BossMarrowKing => ('☠', '☠'),
        EnemyKind::BossPyreJuggernaut => ('♨', '♨'),
        EnemyKind::BossPlagueArchon => ('♛', '♛'),
    }
}

fn powerup_visual(kind: PowerupKind) -> (char, Color) {
    let rgb = kind.rgb();
    let col = Color::rgb(rgb[0], rgb[1], rgb[2]);
    let ch = match kind {
        PowerupKind::CrimsonPower => '♦',
        PowerupKind::SolarSplit => '⑂',
        PowerupKind::ArcHaste => '⚡',
        PowerupKind::VenomPierce => '»',
        PowerupKind::GlacialBounce => '❄',
        PowerupKind::AstralOrbit => '◉',
        PowerupKind::VoidSiphon => '♥',
        PowerupKind::PrismMedkit => '+',
        PowerupKind::BloodScythe => '⚔',
        PowerupKind::SawVolley => '⚙',
        PowerupKind::HellfireNapalm => '▲',
        PowerupKind::EmberNova => '✸',
        PowerupKind::SolarCrown => '☀',
        PowerupKind::Dawnbreaker => '★',
        PowerupKind::SeekerSwarm => '➤',
        PowerupKind::TargetLock => '⌖',
        PowerupKind::EchoDrones => '◈',
        PowerupKind::PhantomStride => '»',
        PowerupKind::BlinkDash => '↯',
        PowerupKind::SlipstreamWake => '≈',
        PowerupKind::HollowPoint => '●',
        PowerupKind::GatlingBarrel => '≡',
        PowerupKind::BuckshotChoke => '❖',
        PowerupKind::RailSlug => '━',
        PowerupKind::VitalityHeart => '♥',
        PowerupKind::AegisBastion => '⛨',
        PowerupKind::IronCarapace => '⛉',
    };
    (ch, col)
}

fn draw_wrapped(
    canvas: &mut Canvas,
    x: usize,
    y: usize,
    max_width: usize,
    text: &str,
    fg: Color,
    bg: Color,
) {
    let mut row = y;
    let mut line = String::new();
    for word in text.split_whitespace() {
        let line_cols = line.chars().count();
        let word_cols = word.chars().count();
        if !line.is_empty() && line_cols + 1 + word_cols > max_width {
            canvas.draw_text(x, row, &line, fg, bg, false);
            row += 1;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        canvas.draw_text(x, row, &line, fg, bg, false);
    }
}

/// Ensures `enemy_spec` stays linked and renders a concise debug label if needed.
#[must_use]
pub fn enemy_display_name(kind: EnemyKind) -> &'static str {
    enemy_spec(kind).name
}
