//! Runtime entity state for an active run of SPLITS.

use crate::domain::config::{class_spec, ARENA_HEIGHT, ARENA_WIDTH};
use crate::domain::profile::RunSummary;
use crate::domain::types::{
    ChallengeId, ClassId, EnemyKind, Loadout, PowerupKind, Rng, Vec2, WeaponId,
};

#[derive(Debug, Clone)]
pub struct Player {
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: Vec2,
    pub class: ClassId,
    pub weapon: WeaponId,
    pub hp: i32,
    pub max_hp: i32,
    pub shield: i32,
    pub invuln_timer: f32,
    pub fire_cooldown: f32,
    pub focus_active: bool,
    pub orbit_angle: f32,
    pub vamp_kill_counter: u32,
    pub powerups: [u8; 9],
}

impl Player {
    #[must_use]
    pub fn from_loadout(loadout: &Loadout) -> Self {
        let spec = class_spec(loadout.class);
        let mut powerups = [0u8; 9];
        for &kind in &loadout.starter_powerups {
            let idx = kind.index();
            if idx < powerups.len() && kind != PowerupKind::Medkit {
                powerups[idx] = powerups[idx].saturating_add(1).min(PowerupKind::MAX_STACK);
            }
        }
        Self {
            pos: Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5),
            vel: Vec2::ZERO,
            facing: Vec2::new(1.0, 0.0),
            class: loadout.class,
            weapon: loadout.weapon,
            hp: spec.max_hp,
            max_hp: spec.max_hp,
            shield: 0,
            invuln_timer: 0.0,
            fire_cooldown: 0.15,
            focus_active: false,
            orbit_angle: 0.0,
            vamp_kill_counter: 0,
            powerups,
        }
    }

    #[must_use]
    pub fn stack(&self, kind: PowerupKind) -> u8 {
        self.powerups[kind.index()]
    }

    #[must_use]
    pub fn hitbox_radius(&self) -> f32 {
        let spec = class_spec(self.class);
        if self.focus_active {
            spec.focus_hitbox_radius
        } else {
            spec.hitbox_radius
        }
    }

    #[must_use]
    pub fn orbit_count(&self) -> usize {
        let stacks = self.stack(PowerupKind::OrbitalGuard);
        if stacks == 0 {
            0
        } else {
            usize::from(stacks) + 1
        }
    }

    #[must_use]
    pub fn orbit_positions(&self) -> Vec<Vec2> {
        let count = self.orbit_count();
        if count == 0 {
            return Vec::new();
        }
        let radius = 2.25;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let angle = self.orbit_angle + (i as f32) * (std::f32::consts::TAU / (count as f32));
            out.push(self.pos + Vec2::from_angle(angle).scale(radius));
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct Enemy {
    pub id: u32,
    pub kind: EnemyKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub radius: f32,
    pub fire_timer: f32,
    pub pattern_phase: u32,
    pub pattern_angle: f32,
    pub hit_flash: f32,
    pub burn_timer: f32,
    pub chill_timer: f32,
    pub strafe_dir: f32,
    pub orbit_hit_cooldown: f32,
}

#[derive(Debug, Clone)]
pub struct PlayerBullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub damage: f32,
    pub weapon: WeaponId,
    pub pierce_left: u8,
    pub bounces_left: u8,
    pub homing: f32,
    pub applies_burn: bool,
    pub applies_chill: bool,
    pub chain_level: u8,
    pub lifetime: f32,
    pub is_spark: bool,
    pub last_hit_enemy: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyBulletStyle {
    Acid,
    Bloat,
    Spiral,
    Turret,
    Boss,
}

#[derive(Debug, Clone)]
pub struct EnemyBullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub radius: f32,
    pub lifetime: f32,
    pub style: EnemyBulletStyle,
    pub grazed: bool,
}

#[derive(Debug, Clone)]
pub struct Pickup {
    pub pos: Vec2,
    pub kind: PowerupKind,
    pub lifetime: f32,
    pub age: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleKind {
    HitSpark,
    ZombieBurst,
    GrazeSpark,
    LightningArc,
    FlameEmber,
    HealNova,
    Shockwave,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub kind: ParticleKind,
    pub lifetime: f32,
    pub max_lifetime: f32,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub is_challenge: bool,
    pub timer: f32,
}

/// Complete mutable simulation state for an active run.
#[derive(Debug, Clone)]
pub struct GameState {
    pub rng: Rng,
    pub loadout: Loadout,
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub player_bullets: Vec<PlayerBullet>,
    pub enemy_bullets: Vec<EnemyBullet>,
    pub pickups: Vec<Pickup>,
    pub particles: Vec<Particle>,
    pub toasts: Vec<Toast>,
    pub summary: RunSummary,
    pub elapsed: f32,
    pub wave: u32,
    pub wave_spawns_remaining: u32,
    pub wave_boss_pending: bool,
    pub spawn_timer: f32,
    pub wave_banner_timer: f32,
    pub took_damage_this_wave: bool,
    pub combo: u32,
    pub combo_timer: f32,
    pub shake_timer: f32,
    pub damage_flash_timer: f32,
    pub next_enemy_id: u32,
    pub game_over: bool,
    pub unlocked_this_run: Vec<ChallengeId>,
    pub known_completed_mask: u32,
}

impl GameState {
    #[must_use]
    pub fn new(loadout: Loadout, seed: u64, already_completed_mask: u32) -> Self {
        let player = Player::from_loadout(&loadout);
        let mut state = Self {
            rng: Rng::new(seed),
            loadout,
            player,
            enemies: Vec::new(),
            player_bullets: Vec::new(),
            enemy_bullets: Vec::new(),
            pickups: Vec::new(),
            particles: Vec::new(),
            toasts: Vec::new(),
            summary: RunSummary {
                wave_reached: 1,
                ..RunSummary::default()
            },
            elapsed: 0.0,
            wave: 1,
            wave_spawns_remaining: 0,
            wave_boss_pending: false,
            spawn_timer: 0.35,
            wave_banner_timer: 1.5,
            took_damage_this_wave: false,
            combo: 1,
            combo_timer: 0.0,
            shake_timer: 0.0,
            damage_flash_timer: 0.0,
            next_enemy_id: 1,
            game_over: false,
            unlocked_this_run: Vec::new(),
            known_completed_mask: already_completed_mask,
        };
        state.configure_wave(1);
        state
    }

    pub fn configure_wave(&mut self, wave: u32) {
        self.wave = wave;
        if wave > self.summary.wave_reached {
            self.summary.wave_reached = wave;
        }
        self.took_damage_this_wave = false;
        self.wave_banner_timer = 1.6;
        let overdrive_bonus = if self.loadout.overdrive { 3 } else { 0 };
        self.wave_spawns_remaining = 8 + wave * 4 + overdrive_bonus;
        self.wave_boss_pending = wave.is_multiple_of(3);
        self.spawn_timer = 0.45;
    }

    pub fn push_toast(&mut self, text: impl Into<String>, is_challenge: bool) {
        self.toasts.push(Toast {
            text: text.into(),
            is_challenge,
            timer: if is_challenge { 4.2 } else { 2.4 },
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    #[must_use]
    pub fn active_boss(&self) -> Option<&Enemy> {
        self.enemies
            .iter()
            .find(|e| e.kind == EnemyKind::BossMarrowKing)
    }
}
