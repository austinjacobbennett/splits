//! Runtime entity state, dynamic lighting sources, and reactive environment features for SPLITS.

use crate::domain::boss_gen::ProceduralBossProfile;
use crate::domain::catalog::PowerMod;
use crate::domain::config::{
    boss_for_wave, class_spec, powerup_spec, wave_spawn_count, ARENA_HEIGHT, ARENA_WIDTH,
    BASE_PLAYER_LIGHT_RADIUS, MAX_PLAYER_LIGHT_RADIUS,
};
use crate::domain::profile::{DropLedger, RunSummary};
use crate::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, PowerupKind, PowerupRarity, RainbowColor,
    Rng, Vec2, WeaponId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObstacleKind {
    StonePillar,
    MossyWall,
    TorchColumn,
    Sarcophagus,
}

/// Solid stone dungeon room obstacle that players and zombies walk around and that blocks bullets.
#[derive(Debug, Clone, Copy)]
pub struct DungeonObstacle {
    pub kind: ObstacleKind,
    pub pos: Vec2,
    pub half_w: f32,
    pub half_h: f32,
    pub has_torch: bool,
    pub vine_variant: u8,
}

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

/// Persistent world-space crimson blood splatter decal left by blade slices & zombie kills.
#[derive(Debug, Clone, Copy)]
pub struct BloodDecal {
    pub pos: Vec2,
    pub radius: f32,
    /// Visual shade variant (`0..=2`) for organic arterial splatters.
    pub shade: u8,
}

/// Blazing ground fire pool ignited by Hellfire Napalm, Inferno Nova, Pyro kills, or Cinder Butcher.
#[derive(Debug, Clone, Copy)]
pub struct FirePatch {
    pub pos: Vec2,
    pub radius: f32,
    pub lifetime: f32,
    pub max_lifetime: f32,
    pub tick_timer: f32,
    pub hurts_player: bool,
}

/// Autonomous hunter-seeker drone spawned by the `EchoDrones` tracking powerup.
#[derive(Debug, Clone, Copy)]
pub struct Drone {
    pub pos: Vec2,
    pub vel: Vec2,
    pub fire_timer: f32,
    pub orbit_phase: f32,
}

/// Randomly generated illustrated Powerup Card presented on pickup or in drafts.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerupCard {
    pub kind: PowerupKind,
    pub rarity: PowerupRarity,
    pub title: String,
    pub power_line: String,
    pub light_line: String,
    pub bonus_tag: String,
    pub scarcity_mult: f32,
}

/// Live non-blocking illustrated Powerup Card popup displayed immediately upon collecting a drop.
#[derive(Debug, Clone, PartialEq)]
pub struct CardShowcase {
    pub card: PowerupCard,
    pub color: Option<RainbowColor>,
    pub timer: f32,
    pub max_timer: f32,
    pub is_mult_boost: bool,
    pub mult_delta: f32,
    pub new_mult: f32,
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
    /// Dynamic shield cap (starts at 3, grows up to 6 with Aegis/Carapace upgrades!).
    pub max_shield: i32,
    /// Passive shield recharge rate in shields/sec (e.g. `0.083` = 1 shield every 12s).
    pub shield_regen_rate: f32,
    pub shield_regen_progress: f32,
    /// Passive HP regeneration rate in HP/sec (e.g. `0.055` = 1 HP every ~18s).
    pub hp_regen_rate: f32,
    pub hp_regen_progress: f32,
    /// Extra post-hit invulnerability duration from Iron Carapace armor upgrades.
    pub bonus_invuln_secs: f32,
    pub invuln_timer: f32,
    pub fire_cooldown: f32,
    pub focus_active: bool,
    pub orbit_angle: f32,
    pub blade_angle: f32,
    pub saw_volley_timer: f32,
    pub ember_nova_timer: f32,
    pub dash_cooldown: f32,
    pub dash_flash_timer: f32,
    pub seeker_timer: f32,
    pub rail_timer: f32,
    pub wake_timer: f32,
    pub shot_counter: u32,
    /// World position of the nearest zombie locked by `TargetLock` optics (for laser sight rendering).
    pub locked_target_pos: Option<Vec2>,
    pub vamp_kill_counter: u32,
    /// Discrete stack count (0..=5) per powerup kind.
    pub powerups: [u8; PowerupKind::COUNT],
    /// Cumulative scarcity-weighted strength per powerup kind (affected by Master Drop Sheet).
    pub power_weights: [f32; PowerupKind::COUNT],
    /// Cumulative stat perks from the 252-powerup rainbow catalog.
    pub bonus_dmg_pct: f32,
    pub bonus_rof_pct: f32,
    pub bonus_speed_pct: f32,
    pub bonus_homing: f32,
    pub bonus_mult_gain_pct: f32,
    /// Player light ring radius in world units (starts small in darkness).
    pub light_radius: f32,
    /// Player lantern intensity multiplier (`~0.85` at start).
    pub light_intensity: f32,
    /// Global shadow lift / night-sight from Indigo & Dawnbreaker relics (`0.0..=0.62`).
    pub night_sight: f32,
    /// Temporary light surge from Violet kills/grazes, Prismatic Medkit, Blink Dash, or Dawnbreaker.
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
            max_shield: 3,
            shield_regen_rate: 0.0,
            shield_regen_progress: 0.0,
            hp_regen_rate: 0.0,
            hp_regen_progress: 0.0,
            bonus_invuln_secs: 0.0,
            invuln_timer: 0.0,
            fire_cooldown: 0.15,
            focus_active: false,
            orbit_angle: 0.0,
            blade_angle: 0.0,
            saw_volley_timer: 1.5,
            ember_nova_timer: 2.2,
            dash_cooldown: 0.0,
            dash_flash_timer: 0.0,
            seeker_timer: 1.4,
            rail_timer: 2.4,
            wake_timer: 0.25,
            shot_counter: 0,
            locked_target_pos: None,
            vamp_kill_counter: 0,
            powerups: [0u8; PowerupKind::COUNT],
            power_weights: [0.0; PowerupKind::COUNT],
            bonus_dmg_pct: 0.0,
            bonus_rof_pct: 0.0,
            bonus_speed_pct: 0.0,
            bonus_homing: 0.0,
            bonus_mult_gain_pct: 0.0,
            light_radius: BASE_PLAYER_LIGHT_RADIUS,
            light_intensity: 0.85,
            night_sight: 0.0,
            light_surge_timer: 0.0,
            lantern_rgb: [255, 224, 178],
            ammo_color_cursor: 0,
        };
        for &kind in &loadout.starter_powerups {
            if kind.is_starter_eligible() {
                player.add_powerup_stack(kind, 1.0);
            }
        }
        player
    }

    /// Applies unique catalog stat modifiers scaled by the drop's scarcity multiplier.
    pub fn apply_catalog_mods(&mut self, mods: PowerMod, scarcity_mult: f32) {
        let s = scarcity_mult.clamp(0.55, 2.2);
        self.bonus_dmg_pct = (self.bonus_dmg_pct + mods.damage_pct * s).min(4.0);
        self.bonus_rof_pct = (self.bonus_rof_pct + mods.fire_rate_pct * s).min(2.5);
        self.bonus_speed_pct = (self.bonus_speed_pct + mods.move_speed_pct * s).min(1.25);
        self.bonus_homing = (self.bonus_homing + mods.homing_bonus * s).min(12.0);
        self.bonus_mult_gain_pct = (self.bonus_mult_gain_pct + mods.mult_gain_pct * s).min(3.0);
        self.light_radius =
            (self.light_radius + mods.light_radius_bonus * s).min(MAX_PLAYER_LIGHT_RADIUS);
        self.night_sight = (self.night_sight + mods.night_sight_bonus * s).min(0.65);
        if mods.bonus_max_hp > 0 {
            self.max_hp = (self.max_hp + mods.bonus_max_hp).min(14);
        }
        if mods.bonus_heal > 0 {
            self.hp = (self.hp + mods.bonus_heal).min(self.max_hp);
        }
        if mods.bonus_max_shield > 0 {
            self.max_shield = (self.max_shield + mods.bonus_max_shield).min(6);
        }
        if mods.bonus_shield > 0 {
            self.shield = (self.shield + mods.bonus_shield).min(self.max_shield);
        }
        if mods.shield_regen_rate > 0.0 {
            self.shield_regen_rate =
                (self.shield_regen_rate + mods.shield_regen_rate * s).min(0.35);
        }
        if mods.hp_regen_rate > 0.0 {
            self.hp_regen_rate = (self.hp_regen_rate + mods.hp_regen_rate * s).min(0.25);
        }
    }

    pub fn add_powerup_stack(&mut self, kind: PowerupKind, scarcity_mult: f32) {
        let idx = kind.index();
        if self.powerups[idx] < PowerupKind::MAX_STACK {
            self.powerups[idx] = self.powerups[idx].saturating_add(1);
            self.power_weights[idx] += scarcity_mult.clamp(0.55, 2.2);
        }
        if let Some(rc) = kind.rainbow_color() {
            // Blend lantern tint toward the newly collected rainbow hue.
            let target = rc.rgb();
            for c in 0..3 {
                let blended = (f32::from(self.lantern_rgb[c]) * 0.55 + f32::from(target[c]) * 0.45)
                    .clamp(0.0, 255.0) as u8;
                self.lantern_rgb[c] = blended;
            }
        } else if kind == PowerupKind::Dawnbreaker {
            // Warm golden-white dawn tint.
            self.lantern_rgb = [255, 246, 210];
        }
        // Apply light-axis & survivability upgrades scaled by Master Sheet scarcity multiplier!
        match kind {
            PowerupKind::CrimsonPower => {
                self.light_radius = (self.light_radius + 0.55 * scarcity_mult).min(15.5);
            }
            PowerupKind::SolarSplit => {
                self.light_radius = (self.light_radius + 1.55 * scarcity_mult).min(16.5);
            }
            PowerupKind::ArcHaste => {
                self.light_intensity = (self.light_intensity + 0.22 * scarcity_mult).min(2.10);
                self.light_radius = (self.light_radius + 0.45 * scarcity_mult).min(15.5);
            }
            PowerupKind::VenomPierce => {
                self.light_radius = (self.light_radius + 0.50 * scarcity_mult).min(15.5);
            }
            PowerupKind::GlacialBounce => {
                self.light_radius = (self.light_radius + 1.15 * scarcity_mult).min(16.5);
            }
            PowerupKind::AstralOrbit => {
                self.night_sight = (self.night_sight + 0.065 * scarcity_mult).min(0.32);
                self.light_radius = (self.light_radius + 0.45 * scarcity_mult).min(15.5);
            }
            PowerupKind::VoidSiphon => {
                self.light_surge_timer = self.light_surge_timer.max(3.5 * scarcity_mult);
                self.light_radius = (self.light_radius + 0.55 * scarcity_mult).min(15.5);
            }
            PowerupKind::PrismMedkit => {
                self.light_surge_timer = self.light_surge_timer.max(3.8);
            }
            PowerupKind::BloodScythe => {
                self.light_radius = (self.light_radius + 0.55 * scarcity_mult).min(16.0);
            }
            PowerupKind::SawVolley => {
                self.light_radius = (self.light_radius + 0.70 * scarcity_mult).min(16.0);
            }
            PowerupKind::HellfireNapalm => {
                self.light_radius = (self.light_radius + 0.90 * scarcity_mult).min(16.5);
                self.light_intensity = (self.light_intensity + 0.10 * scarcity_mult).min(2.10);
            }
            PowerupKind::EmberNova => {
                self.light_radius = (self.light_radius + 1.05 * scarcity_mult).min(17.0);
                self.light_intensity = (self.light_intensity + 0.14 * scarcity_mult).min(2.10);
            }
            PowerupKind::SolarCrown => {
                // VERY RARE LIGHT RELIC: Massively expands the player's light circle!
                self.light_radius =
                    (self.light_radius + 3.2 * scarcity_mult).min(MAX_PLAYER_LIGHT_RADIUS);
                self.light_intensity = (self.light_intensity + 0.30 * scarcity_mult).min(2.35);
                self.light_surge_timer = self.light_surge_timer.max(5.0);
                self.lantern_rgb = [255, 232, 118];
            }
            PowerupKind::Dawnbreaker => {
                // MYTHIC RARE LIGHT RELIC: Permanently brightens the entire 240x160 map!
                self.night_sight = (self.night_sight + 0.14 * scarcity_mult).min(0.62);
                self.light_radius =
                    (self.light_radius + 2.0 * scarcity_mult).min(MAX_PLAYER_LIGHT_RADIUS);
                self.light_intensity = (self.light_intensity + 0.25 * scarcity_mult).min(2.35);
                self.light_surge_timer = self.light_surge_timer.max(6.0);
                if self.shield < self.max_shield {
                    self.shield += 1;
                }
            }
            PowerupKind::SeekerSwarm => {
                self.light_radius = (self.light_radius + 0.65 * scarcity_mult).min(16.0);
            }
            PowerupKind::TargetLock => {
                self.night_sight = (self.night_sight + 0.045 * scarcity_mult).min(0.36);
                self.light_radius = (self.light_radius + 0.70 * scarcity_mult).min(16.0);
            }
            PowerupKind::EchoDrones => {
                self.light_radius = (self.light_radius + 0.60 * scarcity_mult).min(16.0);
            }
            PowerupKind::PhantomStride => {
                self.light_radius = (self.light_radius + 0.60 * scarcity_mult).min(16.0);
            }
            PowerupKind::BlinkDash => {
                self.light_surge_timer = self.light_surge_timer.max(2.6 * scarcity_mult);
                self.light_radius = (self.light_radius + 0.65 * scarcity_mult).min(16.5);
                self.dash_cooldown = 0.0;
            }
            PowerupKind::SlipstreamWake => {
                self.light_radius = (self.light_radius + 0.80 * scarcity_mult).min(16.5);
                self.light_intensity = (self.light_intensity + 0.08 * scarcity_mult).min(2.10);
            }
            PowerupKind::HollowPoint => {
                self.light_radius = (self.light_radius + 0.50 * scarcity_mult).min(15.5);
            }
            PowerupKind::GatlingBarrel => {
                self.light_intensity = (self.light_intensity + 0.14 * scarcity_mult).min(2.15);
                self.light_radius = (self.light_radius + 0.50 * scarcity_mult).min(16.0);
            }
            PowerupKind::BuckshotChoke => {
                self.light_radius = (self.light_radius + 0.85 * scarcity_mult).min(16.5);
            }
            PowerupKind::RailSlug => {
                self.light_intensity = (self.light_intensity + 0.18 * scarcity_mult).min(2.20);
                self.light_radius = (self.light_radius + 0.90 * scarcity_mult).min(17.0);
            }
            PowerupKind::VitalityHeart => {
                self.max_hp = (self.max_hp + 2).min(14);
                self.hp = (self.hp + 2).min(self.max_hp);
                self.hp_regen_rate = (self.hp_regen_rate + 0.055 * scarcity_mult).min(0.25);
                self.light_radius = (self.light_radius + 0.70 * scarcity_mult).min(16.5);
            }
            PowerupKind::AegisBastion => {
                self.max_shield = (self.max_shield + 2).min(6);
                self.shield = (self.shield + 2).min(self.max_shield);
                self.shield_regen_rate = (self.shield_regen_rate + 0.085 * scarcity_mult).min(0.35);
                self.light_radius = (self.light_radius + 0.80 * scarcity_mult).min(16.5);
            }
            PowerupKind::IronCarapace => {
                self.max_hp = (self.max_hp + 1).min(14);
                self.hp = (self.hp + 1).min(self.max_hp);
                self.max_shield = (self.max_shield + 1).min(6);
                self.shield = (self.shield + 1).min(self.max_shield);
                self.bonus_invuln_secs = (self.bonus_invuln_secs + 0.45 * scarcity_mult).min(1.5);
                self.light_radius = (self.light_radius + 0.60 * scarcity_mult).min(16.5);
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
            3.0 * (self.light_surge_timer / 4.0).clamp(0.25, 1.0)
        } else {
            0.0
        };
        (self.light_radius + surge).min(MAX_PLAYER_LIGHT_RADIUS + 2.5)
    }

    #[must_use]
    pub fn collected_colors(&self) -> Vec<RainbowColor> {
        let mut out = Vec::new();
        for &k in &PowerupKind::ALL {
            if self.stack(k) > 0 {
                if let Some(rc) = k.rainbow_color() {
                    if !out.contains(&rc) {
                        out.push(rc);
                    }
                }
            }
        }
        out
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

    /// Number of whirling Blood Scythes orbiting the player (`0` until `BloodScythe` is picked).
    #[must_use]
    pub fn blade_count(&self) -> usize {
        let stacks = self.stack(PowerupKind::BloodScythe);
        if stacks == 0 {
            0
        } else {
            usize::from(stacks) + 1
        }
    }

    /// World positions of whirling crimson scythe blades sweeping wider than orbital shields.
    #[must_use]
    pub fn blade_positions(&self) -> Vec<Vec2> {
        let count = self.blade_count();
        if count == 0 {
            return Vec::new();
        }
        let radius = 3.25 + 0.18 * self.power_weight(PowerupKind::BloodScythe).min(4.0);
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let angle = self.blade_angle + (i as f32) * (std::f32::consts::TAU / (count as f32));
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
    pub bleed_timer: f32,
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
    /// Procedural boss identity & mixed template profile (populated for all wave bosses).
    pub boss_profile: Option<ProceduralBossProfile>,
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
    pub is_blade: bool,
    pub is_rail: bool,
    pub is_missile: bool,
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
    BloodDrop,
    BladeSlash,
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
    pub seed: u64,
    pub rng: Rng,
    pub loadout: Loadout,
    pub player: Player,
    pub biome: BiomeKind,
    pub env_features: Vec<EnvFeature>,
    /// Solid 32-bit dungeon room obstacles (stone pillars, mossy walls, torch columns, sarcophagi).
    pub obstacles: Vec<DungeonObstacle>,
    pub blood_decals: Vec<BloodDecal>,
    pub fire_patches: Vec<FirePatch>,
    pub drones: Vec<Drone>,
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
    pub wave_boss_kind: Option<EnemyKind>,
    pub spawn_timer: f32,
    pub wave_banner_timer: f32,
    pub took_damage_this_wave: bool,
    pub combo: u32,
    pub combo_timer: f32,
    /// Continuous score multiplier (`1.0..=25.0`): hitting early while timer is high escalates it faster,
    /// and taking ANY hit resets it immediately to `1.0`.
    pub score_mult: f32,
    pub peak_score_mult: f32,
    /// Remaining seconds before the active multiplier expires back to `1.0x`.
    pub mult_timer: f32,
    pub mult_timer_max: f32,
    /// All-time high score benchmark seeded from `Profile.best_score` for live HUD comparison.
    pub high_score_floor: u64,
    pub shake_timer: f32,
    pub damage_flash_timer: f32,
    pub next_enemy_id: u32,
    pub game_over: bool,
    pub unlocked_this_run: Vec<ChallengeId>,
    pub known_completed_mask: u32,
    pub ledger_dirty: bool,
    /// When `true`, picking up a powerup claims at most ONE catalog powerup per rainbow color
    /// per round, auto-displays its illustrated Powerup Card on-screen without freezing combat,
    /// and turns any repeat color pickup into a live Score Multiplier boost!
    pub one_per_color_mode: bool,
    /// Catalog powerup ID (`0..252`) claimed for each of the 7 rainbow colors (`Red..Violet`) this round.
    pub claimed_color_powerups: [Option<u16>; 7],
    /// Non-blocking illustrated Powerup Card currently displayed on screen after a pickup.
    pub active_card_popup: Option<CardShowcase>,
    /// Legacy optional 3-Card Draft overlay flag (disabled when `one_per_color_mode` is active).
    pub card_draft_enabled: bool,
    /// Active 3 randomly generated powerup cards waiting for player selection (legacy draft mode).
    pub pending_cards: Option<[PowerupCard; 3]>,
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
            seed,
            rng: Rng::new(seed),
            loadout,
            player,
            biome: starting_biome,
            env_features: Vec::new(),
            obstacles: Vec::new(),
            blood_decals: Vec::new(),
            fire_patches: Vec::new(),
            drones: Vec::new(),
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
            wave_boss_kind: None,
            spawn_timer: 0.35,
            wave_banner_timer: 1.8,
            took_damage_this_wave: false,
            combo: 1,
            combo_timer: 0.0,
            score_mult: 1.0,
            peak_score_mult: 1.0,
            mult_timer: 0.0,
            mult_timer_max: 4.2,
            high_score_floor: 0,
            shake_timer: 0.0,
            damage_flash_timer: 0.0,
            next_enemy_id: 1,
            game_over: false,
            unlocked_this_run: Vec::new(),
            known_completed_mask: already_completed_mask,
            ledger_dirty: false,
            one_per_color_mode: false,
            claimed_color_powerups: [None; 7],
            active_card_popup: None,
            card_draft_enabled: false,
            pending_cards: None,
        };
        state.configure_wave(1);
        state
    }

    /// Live High Score displayed on the HUD (updates immediately when current run surpasses prior record).
    #[must_use]
    pub fn displayed_high_score(&self) -> u64 {
        self.high_score_floor.max(self.summary.score)
    }

    /// Top-left world coordinate of the scrolling camera centered on the player.
    #[must_use]
    pub fn camera_origin(&self) -> Vec2 {
        use crate::domain::config::{VIEWPORT_HEIGHT, VIEWPORT_WIDTH};
        let max_x = (ARENA_WIDTH - VIEWPORT_WIDTH).max(0.0);
        let max_y = (ARENA_HEIGHT - VIEWPORT_HEIGHT).max(0.0);
        Vec2::new(
            (self.player.pos.x - VIEWPORT_WIDTH * 0.5).clamp(0.0, max_x),
            (self.player.pos.y - VIEWPORT_HEIGHT * 0.5).clamp(0.0, max_y),
        )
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
        self.wave_banner_timer = 2.0;
        self.wave_spawns_remaining = wave_spawn_count(wave, self.loadout.overdrive);
        self.wave_boss_kind = boss_for_wave(wave);
        self.wave_boss_pending = self.wave_boss_kind.is_some();
        self.spawn_timer = 0.35;
    }

    /// Procedurally populates the expansive `240x160` dungeon with 45 seed-driven landmarks
    /// and ~60 solid stone/moss/vine room obstacles (pillars, mossy walls, torch columns, sarcophagi).
    pub fn populate_biome_features(&mut self) {
        self.env_features.clear();
        self.obstacles.clear();
        let make = |kind: EnvFeatureKind, x: f32, y: f32, radius: f32| EnvFeature {
            kind,
            pos: Vec2::new(
                x.clamp(4.0, ARENA_WIDTH - 4.0),
                y.clamp(4.0, ARENA_HEIGHT - 4.0),
            ),
            radius,
            state: EnvFeatureState::Dormant,
            state_timer: 0.0,
            action_cooldown: 0.0,
            color: [90, 100, 120],
            light_radius: 0.0,
        };

        let mut map_rng = Rng::new(
            self.seed
                .wrapping_add(u64::from(self.wave).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        );

        let palette: &[(EnvFeatureKind, f32)] = match self.biome {
            BiomeKind::OvergrownGraveyard => &[
                (EnvFeatureKind::Brazier, 1.6),
                (EnvFeatureKind::MossPillar, 2.0),
                (EnvFeatureKind::GraveRune, 1.8),
            ],
            BiomeKind::FloodedCatacombs => &[
                (EnvFeatureKind::WaterPool, 2.8),
                (EnvFeatureKind::WaterPool, 2.6),
                (EnvFeatureKind::Brazier, 1.6),
            ],
            BiomeKind::AshenBog => &[
                (EnvFeatureKind::TarPit, 2.7),
                (EnvFeatureKind::MossPillar, 2.1),
                (EnvFeatureKind::Brazier, 1.6),
            ],
            BiomeKind::CrystalOssuary => &[
                (EnvFeatureKind::PrismObelisk, 1.8),
                (EnvFeatureKind::PrismObelisk, 1.8),
                (EnvFeatureKind::GraveRune, 1.9),
            ],
        };

        // 3 guaranteed nearby landmarks around the world's starting sector (invariant across save/load).
        let center = Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5);
        let starter_offsets = [
            Vec2::new(-7.5, -4.5),
            Vec2::new(7.5, 4.5),
            Vec2::new(7.5, -5.0),
        ];
        for (idx, off) in starter_offsets.iter().enumerate() {
            let (kind, radius) = palette[idx % palette.len()];
            self.env_features
                .push(make(kind, center.x + off.x, center.y + off.y, radius));
        }

        // 42 additional landmarks stratified across the huge 240x160 world!
        let cols = 7usize;
        let rows = 6usize;
        let cell_w = (ARENA_WIDTH - 12.0) / (cols as f32);
        let cell_h = (ARENA_HEIGHT - 12.0) / (rows as f32);
        for r in 0..rows {
            for c in 0..cols {
                let x = 6.0 + (c as f32) * cell_w + map_rng.range_f32(2.0, cell_w - 2.0);
                let y = 6.0 + (r as f32) * cell_h + map_rng.range_f32(2.0, cell_h - 2.0);
                let (kind, radius) = palette[map_rng.gen_index(palette.len())];
                self.env_features.push(make(kind, x, y, radius));
            }
        }

        // --- Solid 32-bit Dungeon Room Obstacles ---
        // 4 atmospheric moss-and-vine Torch Columns framing the starting chamber,
        // keeping a clean 12-unit open sanctuary around world center (120, 80).
        let chamber_pillars = [
            (center.x - 13.0, center.y - 9.0, 0u8),
            (center.x + 13.0, center.y - 9.0, 1u8),
            (center.x - 13.0, center.y + 9.0, 2u8),
            (center.x + 13.0, center.y + 9.0, 3u8),
        ];
        for (px, py, variant) in chamber_pillars {
            let pos = Vec2::new(px, py);
            if self.player.pos.dist_sq(pos) < 2.6 * 2.6 {
                continue;
            }
            self.obstacles.push(DungeonObstacle {
                kind: ObstacleKind::TorchColumn,
                pos,
                half_w: 1.35,
                half_h: 1.35,
                has_torch: true,
                vine_variant: variant,
            });
        }

        // 2 flanking mossy stone walls outside the starter chamber for immediate tactical cover.
        for (wx, wy, variant) in [
            (center.x - 17.5, center.y + 0.5, 1u8),
            (center.x + 17.5, center.y - 0.5, 2u8),
        ] {
            let pos = Vec2::new(wx, wy);
            if self.player.pos.dist_sq(pos) < 3.4 * 3.4 {
                continue;
            }
            self.obstacles.push(DungeonObstacle {
                kind: ObstacleKind::MossyWall,
                pos,
                half_w: 2.35,
                half_h: 1.25,
                has_torch: false,
                vine_variant: variant,
            });
        }

        // Stratified dungeon pillars, mossy walls, torch columns, and stone sarcophagi across the map.
        let mut obs_rng = Rng::new(
            self.seed
                .wrapping_add(u64::from(self.wave).wrapping_mul(0xD1B5_4A32_D192_ED03))
                .wrapping_add(0x517C_C1B7_2722_0A95),
        );
        let o_cols = 8usize;
        let o_rows = 7usize;
        let o_w = (ARENA_WIDTH - 16.0) / (o_cols as f32);
        let o_h = (ARENA_HEIGHT - 16.0) / (o_rows as f32);
        for r in 0..o_rows {
            for c in 0..o_cols {
                let x = 8.0 + (c as f32) * o_w + obs_rng.range_f32(3.0, o_w - 3.0);
                let y = 8.0 + (r as f32) * o_h + obs_rng.range_f32(3.0, o_h - 3.0);
                let pos = Vec2::new(x, y);
                // Keep the starting sanctuary and immediate player spawn completely unobstructed.
                if pos.dist_sq(center) < 12.5 * 12.5 {
                    continue;
                }
                if self.player.pos.dist_sq(pos) < 5.0 * 5.0 {
                    continue;
                }
                // Keep clean spacing from interactive biome features and other obstacles.
                if self
                    .env_features
                    .iter()
                    .any(|f| f.pos.dist_sq(pos) < (f.radius + 3.2) * (f.radius + 3.2))
                {
                    continue;
                }
                if self
                    .obstacles
                    .iter()
                    .any(|o| o.pos.dist_sq(pos) < 7.0 * 7.0)
                {
                    continue;
                }
                let roll = obs_rng.gen_index(10);
                let (kind, half_w, half_h, has_torch) = match roll {
                    0..=2 => (ObstacleKind::StonePillar, 1.35, 1.35, false),
                    3..=5 => (ObstacleKind::MossyWall, 2.35, 1.25, obs_rng.chance(0.35)),
                    6..=7 => (ObstacleKind::TorchColumn, 1.35, 1.35, true),
                    _ => (ObstacleKind::Sarcophagus, 2.1, 1.25, obs_rng.chance(0.25)),
                };
                self.obstacles.push(DungeonObstacle {
                    kind,
                    pos,
                    half_w,
                    half_h,
                    has_torch,
                    vine_variant: obs_rng.gen_index(4) as u8,
                });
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

    /// Returns the currently active boss (any of the 3 progressive boss archetypes).
    #[must_use]
    pub fn active_boss(&self) -> Option<&Enemy> {
        self.enemies.iter().find(|e| e.kind.is_boss())
    }

    /// Generates a randomly flavored illustrated `PowerupCard` for `kind` using the live Drop Ledger.
    #[must_use]
    pub fn build_powerup_card(&mut self, kind: PowerupKind, base_mult: f32) -> PowerupCard {
        let spec = powerup_spec(kind);
        let prefixes: &[&str] = match spec.rarity {
            PowerupRarity::MythicLight => &["MYTHIC", "CELESTIAL", "ETERNAL", "PRIMORDIAL"],
            PowerupRarity::VeryRare => &["RADIANT", "BLINDING", "SOVEREIGN", "GOLDEN"],
            _ if kind.is_blade() => &["SERRATED", "BLOODIED", "RAZOR", "WICKED", "CRIMSON"],
            _ if kind.is_fire() => &["BLAZING", "SCORCHING", "VOLCANIC", "PYRE", "SEARING"],
            _ if kind.is_tracking() => &["LOCK-ON", "HOMING", "SMART", "PREDATOR", "TARGETING"],
            _ if kind.is_movement() => &["PHANTOM", "KINETIC", "HYPER", "PHASE", "SLIPSTREAM"],
            _ if kind.is_firearm() => &["TACTICAL", "BALLISTIC", "HEAVY", "MAGNUM", "OVERBORE"],
            _ if kind.is_defense() => &["BASTION", "AEGIS", "TITAN", "VITAL", "IRONCLAD"],
            PowerupRarity::Uncommon => &["SUPERCHARGED", "VOLATILE", "RADIANT", "ARCANE"],
            PowerupRarity::Common => &["PRISMATIC", "VIVID", "CHARGED", "LUMINOUS", "ARCANE"],
        };
        let prefix = prefixes[self.rng.gen_index(prefixes.len())];
        let roll_variance = self.rng.range_f32(0.95, 1.18);
        let mult = (base_mult * roll_variance).clamp(0.55, 2.20);
        let next_lvl = (self.player.stack(kind) + 1).min(PowerupKind::MAX_STACK);
        let bonus_tag = match kind {
            PowerupKind::SolarCrown => format!("+3.2m LIGHT CIRCLE  |  {mult:.2}x"),
            PowerupKind::Dawnbreaker => format!("BRIGHTENS ENTIRE MAP  |  {mult:.2}x"),
            PowerupKind::BloodScythe => format!("LV.{next_lvl} BLADES + BLEED  |  {mult:.2}x"),
            PowerupKind::SawVolley => format!("LV.{next_lvl} SAW BURST  |  {mult:.2}x"),
            PowerupKind::HellfireNapalm => format!("LV.{next_lvl} FIRE POOLS  |  {mult:.2}x"),
            PowerupKind::EmberNova => format!("LV.{next_lvl} FLAME NOVA  |  {mult:.2}x"),
            PowerupKind::SeekerSwarm => format!("LV.{next_lvl} HOMING MISSILES  |  {mult:.2}x"),
            PowerupKind::TargetLock => format!("LV.{next_lvl} LASER + CRITS  |  {mult:.2}x"),
            PowerupKind::EchoDrones => format!("LV.{next_lvl} AUTONOMOUS DRONE  |  {mult:.2}x"),
            PowerupKind::PhantomStride => format!("LV.{next_lvl} +14% SPEED  |  {mult:.2}x"),
            PowerupKind::BlinkDash => format!("LV.{next_lvl} [E/RMB] BLINK  |  {mult:.2}x"),
            PowerupKind::SlipstreamWake => format!("LV.{next_lvl} FIRE WAKE + SPD  |  {mult:.2}x"),
            PowerupKind::HollowPoint => format!("LV.{next_lvl} +32% BALLISTICS  |  {mult:.2}x"),
            PowerupKind::GatlingBarrel => format!("LV.{next_lvl} +28% ROTARY ROF  |  {mult:.2}x"),
            PowerupKind::BuckshotChoke => format!("LV.{next_lvl} SHOTGUN BLAST  |  {mult:.2}x"),
            PowerupKind::RailSlug => format!("LV.{next_lvl} HYPERSONIC RAIL  |  {mult:.2}x"),
            PowerupKind::VitalityHeart => format!("LV.{next_lvl} +2 MAX HP + REGEN  |  {mult:.2}x"),
            PowerupKind::AegisBastion => {
                format!("LV.{next_lvl} +2 SHIELD + RECHARGE  |  {mult:.2}x")
            }
            PowerupKind::IronCarapace => format!("LV.{next_lvl} +1 HP/SHD + ARMOR  |  {mult:.2}x"),
            PowerupKind::PrismMedkit => format!("INSTANT HEAL + FLASH  |  {mult:.2}x"),
            _ => format!("LV.{next_lvl}  |  SCARCITY {mult:.2}x"),
        };
        PowerupCard {
            kind,
            rarity: spec.rarity,
            title: format!("{prefix} {}", spec.name.to_uppercase()),
            power_line: spec.power_summary.to_string(),
            light_line: spec.light_summary.to_string(),
            bonus_tag,
            scarcity_mult: mult,
        }
    }

    /// Builds a 3-card random draft anchored on the collected drop `trigger_kind`,
    /// guaranteeing 3 distinct power types with rich variety (Blades, Fire, Rainbow, Rare Light).
    pub fn generate_card_draft(
        &mut self,
        trigger_kind: PowerupKind,
        trigger_mult: f32,
    ) -> [PowerupCard; 3] {
        let mut chosen = vec![trigger_kind];
        let mut pool: Vec<PowerupKind> = PowerupKind::ALL
            .iter()
            .copied()
            .filter(|&k| k != trigger_kind && k != PowerupKind::PrismMedkit)
            .collect();

        while chosen.len() < 3 && !pool.is_empty() {
            let total_w: u32 = pool.iter().map(|&k| powerup_spec(k).drop_weight).sum();
            let mut roll = self.rng.gen_index(total_w.max(1) as usize) as u32;
            let mut pick_idx = 0usize;
            for (idx, &k) in pool.iter().enumerate() {
                let w = powerup_spec(k).drop_weight;
                if roll < w {
                    pick_idx = idx;
                    break;
                }
                roll -= w;
            }
            let picked = pool.swap_remove(pick_idx);
            chosen.push(picked);
        }

        let c0 = self.build_powerup_card(chosen[0], trigger_mult);
        let m1 = self.drop_ledger.multiplier_for(chosen[1]);
        let c1 = self.build_powerup_card(chosen[1], m1);
        let m2 = self.drop_ledger.multiplier_for(chosen[2]);
        let c2 = self.build_powerup_card(chosen[2], m2);
        [c0, c1, c2]
    }
}
