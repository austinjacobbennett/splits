//! 8-bit NES/PICO-8 inspired TrueColor RGB palette for the terminal renderer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

pub const BG_VOID: Color = Color::rgb(12, 13, 20);
pub const BG_ARENA_A: Color = Color::rgb(16, 18, 28);
pub const BG_ARENA_B: Color = Color::rgb(20, 22, 34);
pub const BG_HUD: Color = Color::rgb(18, 20, 31);
pub const BG_FLASH_DAMAGE: Color = Color::rgb(82, 18, 28);
pub const BG_SELECT: Color = Color::rgb(36, 44, 72);

pub const BORDER: Color = Color::rgb(78, 92, 136);
pub const BORDER_ACCENT: Color = Color::rgb(0, 224, 255);
pub const BORDER_GOLD: Color = Color::rgb(255, 212, 59);

pub const TEXT_PRIMARY: Color = Color::rgb(235, 240, 255);
pub const TEXT_MUTED: Color = Color::rgb(130, 142, 174);
pub const TEXT_DIM: Color = Color::rgb(74, 82, 108);

pub const PLAYER_MAIN: Color = Color::rgb(64, 240, 255);
pub const PLAYER_FOCUS_CORE: Color = Color::rgb(255, 255, 255);
pub const PLAYER_INVULN: Color = Color::rgb(175, 245, 255);
pub const ORBIT_GUARD: Color = Color::rgb(180, 136, 255);

pub const BULLET_CARBINE: Color = Color::rgb(255, 232, 92);
pub const BULLET_SCATTER: Color = Color::rgb(255, 168, 64);
pub const BULLET_LANCE: Color = Color::rgb(255, 92, 51);
pub const BULLET_VOLT: Color = Color::rgb(82, 216, 255);
pub const BULLET_SAWBLADE: Color = Color::rgb(196, 255, 112);

pub const ENEMY_SHAMBLER: Color = Color::rgb(102, 214, 96);
pub const ENEMY_SPITTER: Color = Color::rgb(190, 242, 68);
pub const ENEMY_BLOATER: Color = Color::rgb(194, 108, 255);
pub const ENEMY_SCREAMER: Color = Color::rgb(255, 102, 196);
pub const ENEMY_TURRET: Color = Color::rgb(255, 118, 84);
pub const ENEMY_BOSS: Color = Color::rgb(255, 64, 96);
pub const ENEMY_CHILLED: Color = Color::rgb(122, 222, 255);
pub const ENEMY_BURNING: Color = Color::rgb(255, 140, 48);
pub const ENEMY_FLASH: Color = Color::rgb(255, 255, 255);

pub const EBULLET_ACID: Color = Color::rgb(184, 255, 64);
pub const EBULLET_BLOAT: Color = Color::rgb(218, 112, 255);
pub const EBULLET_SPIRAL: Color = Color::rgb(255, 68, 170);
pub const EBULLET_TURRET: Color = Color::rgb(255, 146, 56);
pub const EBULLET_BOSS: Color = Color::rgb(255, 42, 86);

pub const HP_RED: Color = Color::rgb(255, 72, 96);
pub const SHIELD_CYAN: Color = Color::rgb(88, 224, 255);
pub const GOLD: Color = Color::rgb(255, 212, 59);
pub const EMERALD: Color = Color::rgb(72, 232, 142);
pub const LOCKED_GRAY: Color = Color::rgb(112, 118, 142);
