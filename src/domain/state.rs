//! Runtime entity state, dynamic lighting sources, and reactive environment features for SPLITS.

use crate::domain::config::{class_spec, ARENA_HEIGHT, ARENA_WIDTH, BASE_PLAYER_LIGHT_RADIUS};
use crate::domain::profile::{DropLedger, RunSummary};
use crate::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, PowerupKind, RainbowColor, Rng, Vec2,
    WeaponId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvFeatureKind {
    Brazier,
    MossPillar,
    GraveRune,
    WaterPool,
    TarPit,
    PrismObelisk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvFeatureState {
    Dormant,
    Ignited,
    Electrified,
    Frozen,
    Bloomed,
    VoidRift,
    Refracting(RainbowColor),
}

/// Interactive arena feature that transforms when struck by colored ammo or touched by rainbow pickups.
#[derive(Debug, Clone)]
pub struct EnvFeature {
    pub kind: EnvFeatureKind,
    pub pos: Vec2,
    pub radius: f32,
    pub state: EnvFeatureState,
    pub state_timer: f32,
    pub action_cooldown: f32,
    pub color: [u8; 3],
    pub light_radius: f32,
}

/// A 2D dynamic light emitter consumed by both the GPU lightmap and TUI visibility shading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightSource {
    pub pos: Vec2,
    pub radius: f32,
    pub intensity: f32,
    pub rgb: [u8; 3],
}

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
    /// Discrete stack count (0..=5) per powerup kind.
    pub powerups: [u8; PowerupKind::COUNT],
    /// Cumulative scarcity-weighted strength per powerup kind (affected by Master Drop Sheet).
    pub power_weights: [f32; PowerupKind::COUNT],
    /// Player light ring radius in world units (starts small in darkness).
    pub light_radius: f32,
    /// Player lantern intensity multiplier (`~0.85` at start).
    pub light_intensity: f32,
    /// Night-sight minimum shadow lift from Indigo powerups (`0.0..=0.35`).
    pub night_sight: f32,
    /// Temporary light surge from Violet kills/grazes or Prismatic Medkit.
    pub light_surge_timer: f32,
    /// Active tint of the player's lantern (warm amber at start, shifts with rainbow pickups).
    pub lantern_rgb: [u8; 3],
    /// Round-robin cursor cycling through collected rainbow colors when firing ammo.
    pub ammo_color_cursor: usize,
}

impl Player {
    #[must_use]
    pub fn from_loadout(loadout: &Loadout) -> Self {
        let spec = class_spec(loadout.class);
        let mut player = Self {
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
            powerups: [0u8; PowerupKind::COUNT],
            power_weights: [0.0; PowerupKind::COUNT],
            light_radius: BASE_PLAYER_LIGHT_RADIUS,
            light_intensity: 0.85,
            night_sight: 0.0,
            light_surge_timer: 0.0,
            lantern_rgb: [255, 224, 178],
            ammo_color_cursor: 0,
        };
        for &kind in &loadout.starter_powerups {
            if kind != PowerupKind::PrismMedkit {
                player.add_powerup_stack(kind, 1.0);
            }
        }
        player
    }

    pub fn add_powerup_stack(&mut self, kind: PowerupKind, scarcity_mult: f32) {
        let idx = kind.index();
        if self.powerups[idx] < PowerupKind::MAX_STACK {
            self.powerups[idx] = self.powerups[idx].saturating_add(1);
            self.power_weights[idx] += scarcity_mult.clamp(0.55, 2.0);
        }
        if let Some(rc) = kind.rainbow_color() {
            // Blend lantern tint toward the newly collected rainbow hue.
            let target = rc.rgb();
            for c in 0..3 {
                let blended = (f32::from(self.lantern_rgb[c]) * 0.55 + f32::from(target[c]) * 0.45)
                    .clamp(0.0, 255.0) as u8;
                self.lantern_rgb[c] = blended;
            }
        }
        // Apply light-axis upgrades scaled by the drop's Master Sheet scarcity multiplier!
        match kind {
            PowerupKind::CrimsonPower => {
                self.light_radius = (self.light_radius + 0.55 * scarcity_mult).min(14.5);
            }
            PowerupKind::SolarSplit => {
                self.light_radius = (self.light_radius + 1.55 * scarcity_mult).min(14.5);
            }
            PowerupKind::ArcHaste => {
                self.light_intensity = (self.light_intensity + 0.22 * scarcity_mult).min(1.85);
                self.light_radius = (self.light_radius + 0.45 * scarcity_mult).min(14.5);
            }
            PowerupKind::VenomPierce => {
                self.light_radius = (self.light_radius + 0.50 * scarcity_mult).min(14.5);
            }
            PowerupKind::GlacialBounce => {
                self.light_radius = (self.light_radius + 1.15 * scarcity_mult).min(14.5);
            }
            PowerupKind::AstralOrbit => {
                self.night_sight = (self.night_sight + 0.065 * scarcity_mult).min(0.32);
                self.light_radius = (self.light_radius + 0.45 * scarcity_mult).min(14.5);
            }
            PowerupKind::VoidSiphon => {
                self.light_surge_timer = self.light_surge_timer.max(3.5 * scarcity_mult);
                self.light_radius = (self.light_radius + 0.55 * scarcity_mult).min(14.5);
            }
            PowerupKind::PrismMedkit => {
                self.light_surge_timer = self.light_surge_timer.max(3.8);
            }
        }
    }

    #[must_use]
    pub fn stack(&self, kind: PowerupKind) -> u8 {
        self.powerups[kind.index()]
    }

    /// Scarcity-weighted power level for `kind` (accounts for Master Drop Sheet multipliers).
    #[must_use]
    pub fn power_weight(&self, kind: PowerupKind) -> f32 {
        self.power_weights[kind.index()]
    }

    #[must_use]
    pub fn effective_light_radius(&self) -> f32 {
        let surge = if self.light_surge_timer > 0.0 {
            2.6 * (self.light_surge_timer / 3.5).clamp(0.25, 1.0)
        } else {
            0.0
        };
        (self.light_radius + surge).min(16.5)
    }

    #[must_use]
    pub fn collected_colors(&self) -> Vec<RainbowColor> {
        PowerupKind::STACKABLE
            .iter()
            .filter(|&&k| self.stack(k) > 0)
            .filter_map(|&k| k.rainbow_color())
            .collect()
    }

    #[must_use]
    pub fn next_ammo_color(&mut self) -> Option<RainbowColor> {
        let colors = self.collected_colors();
        if colors.is_empty() {
            return None;
        }
        let chosen = colors[self.ammo_color_cursor % colors.len()];
        self.ammo_color_cursor = self.ammo_color_cursor.wrapping_add(1);
        Some(chosen)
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
        let stacks = self.stack(PowerupKind::AstralOrbit);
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
    /// Zombies hold flickering torches that pierce the darkness!
    pub carries_torch: bool,
    pub torch_phase: f32,
    /// Cauterized by Red ammo: Bloaters release half as many death bullets.
    pub cauterized: bool,
    /// Last rainbow color that damaged this zombie (for death synergies).
    pub last_hit_color: Option<RainbowColor>,
}

#[derive(Debug, Clone)]
pub struct PlayerBullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub damage: f32,
    pub weapon: WeaponId,
    pub color: Option<RainbowColor>,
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
    /// Scarcity multiplier stamped from the Master Drop Sheet when this item dropped!
    pub scarcity_mult: f32,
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
    SporeGlow,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub kind: ParticleKind,
    pub rgb: [u8; 3],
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
    pub biome: BiomeKind,
    pub env_features: Vec<EnvFeature>,
    pub enemies: Vec<Enemy>,
    pub player_bullets: Vec<PlayerBullet>,
    pub enemy_bullets: Vec<EnemyBullet>,
    pub pickups: Vec<Pickup>,
    pub particles: Vec<Particle>,
    pub toasts: Vec<Toast>,
    pub summary: RunSummary,
    /// Live Master Drop Sheet synced back to Profile on drop & run finish.
    pub drop_ledger: DropLedger,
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
    pub ledger_dirty: bool,
}

impl GameState {
    #[must_use]
    pub fn new(loadout: Loadout, seed: u64, already_completed_mask: u32) -> Self {
        Self::with_ledger(loadout, seed, already_completed_mask, DropLedger::default())
    }

    #[must_use]
    pub fn with_ledger(
        loadout: Loadout,
        seed: u64,
        already_completed_mask: u32,
        drop_ledger: DropLedger,
    ) -> Self {
        let player = Player::from_loadout(&loadout);
        let starting_biome = loadout.starting_biome;
        let mut state = Self {
            rng: Rng::new(seed),
            loadout,
            player,
            biome: starting_biome,
            env_features: Vec::new(),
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
            drop_ledger,
            elapsed: 0.0,
            wave: 1,
            wave_spawns_remaining: 0,
            wave_boss_pending: false,
            spawn_timer: 0.35,
            wave_banner_timer: 1.8,
            took_damage_this_wave: false,
            combo: 1,
            combo_timer: 0.0,
            shake_timer: 0.0,
            damage_flash_timer: 0.0,
            next_enemy_id: 1,
            game_over: false,
            unlocked_this_run: Vec::new(),
            known_completed_mask: already_completed_mask,
            ledger_dirty: false,
        };
        state.configure_wave(1);
        state
    }

    pub fn configure_wave(&mut self, wave: u32) {
        self.wave = wave;
        if wave > self.summary.wave_reached {
            self.summary.wave_reached = wave;
        }
        let start_idx = BiomeKind::ALL
            .iter()
            .position(|&b| b == self.loadout.starting_biome)
            .unwrap_or(0);
        self.biome = BiomeKind::for_wave(wave, start_idx);
        self.populate_biome_features();

        self.took_damage_this_wave = false;
        self.wave_banner_timer = 1.9;
        let overdrive_bonus = if self.loadout.overdrive { 3 } else { 0 };
        self.wave_spawns_remaining = 8 + wave * 4 + overdrive_bonus;
        self.wave_boss_pending = wave.is_multiple_of(3);
        self.spawn_timer = 0.45;
    }

    pub fn populate_biome_features(&mut self) {
        self.env_features.clear();
        let make = |kind: EnvFeatureKind, x: f32, y: f32, radius: f32| EnvFeature {
            kind,
            pos: Vec2::new(x, y),
            radius,
            state: EnvFeatureState::Dormant,
            state_timer: 0.0,
            action_cooldown: 0.0,
            color: [90, 100, 120],
            light_radius: 0.0,
        };

        match self.biome {
            BiomeKind::OvergrownGraveyard => {
                self.env_features
                    .push(make(EnvFeatureKind::Brazier, 9.5, 6.5, 1.5));
                self.env_features
                    .push(make(EnvFeatureKind::Brazier, 24.5, 15.5, 1.5));
                self.env_features
                    .push(make(EnvFeatureKind::MossPillar, 24.5, 6.5, 1.8));
                self.env_features
                    .push(make(EnvFeatureKind::MossPillar, 9.5, 15.5, 1.8));
                self.env_features
                    .push(make(EnvFeatureKind::GraveRune, 17.0, 11.0, 1.7));
            }
            BiomeKind::FloodedCatacombs => {
                self.env_features
                    .push(make(EnvFeatureKind::WaterPool, 10.0, 7.5, 2.6));
                self.env_features
                    .push(make(EnvFeatureKind::WaterPool, 24.0, 14.5, 2.6));
                self.env_features
                    .push(make(EnvFeatureKind::WaterPool, 17.0, 11.0, 2.5));
                self.env_features
                    .push(make(EnvFeatureKind::Brazier, 8.0, 15.5, 1.5));
                self.env_features
                    .push(make(EnvFeatureKind::Brazier, 26.0, 6.5, 1.5));
            }
            BiomeKind::AshenBog => {
                self.env_features
                    .push(make(EnvFeatureKind::TarPit, 10.5, 7.0, 2.5));
                self.env_features
                    .push(make(EnvFeatureKind::TarPit, 23.5, 15.0, 2.5));
                self.env_features
                    .push(make(EnvFeatureKind::MossPillar, 23.5, 7.0, 2.0));
                self.env_features
                    .push(make(EnvFeatureKind::MossPillar, 10.5, 15.0, 2.0));
                self.env_features
                    .push(make(EnvFeatureKind::Brazier, 17.0, 11.0, 1.6));
            }
            BiomeKind::CrystalOssuary => {
                self.env_features
                    .push(make(EnvFeatureKind::PrismObelisk, 10.0, 6.5, 1.7));
                self.env_features
                    .push(make(EnvFeatureKind::PrismObelisk, 24.0, 6.5, 1.7));
                self.env_features
                    .push(make(EnvFeatureKind::PrismObelisk, 10.0, 15.5, 1.7));
                self.env_features
                    .push(make(EnvFeatureKind::PrismObelisk, 24.0, 15.5, 1.7));
                self.env_features
                    .push(make(EnvFeatureKind::GraveRune, 17.0, 11.0, 1.8));
            }
        }
    }

    pub fn push_toast(&mut self, text: impl Into<String>, is_challenge: bool) {
        self.toasts.push(Toast {
            text: text.into(),
            is_challenge,
            timer: if is_challenge { 4.2 } else { 2.6 },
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
