//! Static balance tables for classes, weapons, rainbow powerups, zombie affinities, biomes, and challenges.

use crate::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, PowerupKind, RainbowColor, WeaponId,
};

/// Expansive scrolling world dimensions in world units (~48x larger than a single screen).
pub const ARENA_WIDTH: f32 = 240.0;
pub const ARENA_HEIGHT: f32 = 160.0;

/// Visible camera viewport dimensions in world units.
pub const VIEWPORT_WIDTH: f32 = 34.0;
pub const VIEWPORT_HEIGHT: f32 = 22.0;

/// Fixed simulation step (30 Hz).
pub const FIXED_DT: f32 = 1.0 / 30.0;

/// Starting player light ring radius (small, softly lit circle in near-pitch darkness).
pub const BASE_PLAYER_LIGHT_RADIUS: f32 = 4.3;
pub const MAX_PLAYER_LIGHT_RADIUS: f32 = 14.5;

/// Player & environment outgoing damage multiplier that scales smoothly with elapsed run time.
///
/// Starts at `1.00x` at `t = 0s` and increases by `+0.40x` every 60 seconds survived.
#[must_use]
pub fn time_damage_multiplier(elapsed_secs: f32) -> f32 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1.0;
    }
    1.0 + (elapsed_secs / 60.0) * 0.40
}

/// Incoming zombie damage per hit that escalates over run time (1 -> 2 at 2:30 -> 3 at 5:00 -> 4 at 7:30+).
#[must_use]
pub fn enemy_damage_for_time(elapsed_secs: f32) -> i32 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1;
    }
    1 + ((elapsed_secs / 150.0).floor() as i32).min(3)
}

/// Zombie HP time-scaling multiplier (+25% per minute elapsed) to match escalating player power.
#[must_use]
pub fn enemy_hp_time_multiplier(elapsed_secs: f32) -> f32 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1.0;
    }
    1.0 + (elapsed_secs / 60.0) * 0.25
}

/// Maximum entity caps to guarantee bounded memory and deterministic frame times.
pub const MAX_PLAYER_BULLETS: usize = 240;
pub const MAX_ENEMY_BULLETS: usize = 360;
pub const MAX_PARTICLES: usize = 160;
pub const MAX_PICKUPS: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct ClassSpec {
    pub id: ClassId,
    pub name: &'static str,
    pub tag: &'static str,
    pub starting_weapon: WeaponId,
    pub max_hp: i32,
    pub move_speed: f32,
    pub focus_speed_mult: f32,
    pub fire_rate_mult: f32,
    pub magnet_radius: f32,
    pub hitbox_radius: f32,
    pub focus_hitbox_radius: f32,
    pub passive_name: &'static str,
    pub passive_desc: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct WeaponSpec {
    pub id: WeaponId,
    pub name: &'static str,
    pub short_name: &'static str,
    pub description: &'static str,
    pub fire_interval: f32,
    pub damage: f32,
    pub bullet_speed: f32,
    pub pellets: u8,
    pub spread_rad: f32,
    pub base_pierce: u8,
    pub base_bounces: u8,
    pub homing_strength: f32,
    pub applies_burn: bool,
    pub bullet_lifetime: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PowerupSpec {
    pub kind: PowerupKind,
    pub badge: &'static str,
    pub color_label: &'static str,
    pub name: &'static str,
    pub power_summary: &'static str,
    pub light_summary: &'static str,
    pub zombie_summary: &'static str,
    pub env_summary: &'static str,
    pub drop_weight: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct EnemySpec {
    pub kind: EnemyKind,
    pub name: &'static str,
    pub base_hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub score: u32,
    pub drop_chance: f32,
    pub fire_cooldown: f32,
    pub torch_radius: f32,
    pub torch_rgb: [u8; 3],
}

#[derive(Debug, Clone, Copy)]
pub struct BiomeSpec {
    pub kind: BiomeKind,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub floor_a: [u8; 3],
    pub floor_b: [u8; 3],
    pub ambient_darkness: f32,
    pub env_tip: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ChallengeSpec {
    pub id: ChallengeId,
    pub name: &'static str,
    pub requirement: &'static str,
    pub reward: &'static str,
}

#[must_use]
pub const fn class_spec(id: ClassId) -> ClassSpec {
    match id {
        ClassId::Ranger => ClassSpec {
            id,
            name: "Ranger",
            tag: "RNG",
            starting_weapon: WeaponId::Carbine,
            max_hp: 5,
            move_speed: 13.5,
            focus_speed_mult: 0.48,
            fire_rate_mult: 1.0,
            magnet_radius: 5.5,
            hitbox_radius: 0.50,
            focus_hitbox_radius: 0.28,
            passive_name: "Deadeye Focus",
            passive_desc: "+20% fire rate and ultra-tight hitbox while in Focus mode.",
        },
        ClassId::Breacher => ClassSpec {
            id,
            name: "Breacher",
            tag: "BRC",
            starting_weapon: WeaponId::Scattergun,
            max_hp: 7,
            move_speed: 11.8,
            focus_speed_mult: 0.52,
            fire_rate_mult: 0.92,
            magnet_radius: 5.0,
            hitbox_radius: 0.55,
            focus_hitbox_radius: 0.34,
            passive_name: "Reactive Plate",
            passive_desc: "Taking damage blasts away nearby enemy bullets in a shockwave.",
        },
        ClassId::Pyro => ClassSpec {
            id,
            name: "Pyro",
            tag: "PYR",
            starting_weapon: WeaponId::CinderLance,
            max_hp: 4,
            move_speed: 14.0,
            focus_speed_mult: 0.48,
            fire_rate_mult: 1.05,
            magnet_radius: 6.0,
            hitbox_radius: 0.48,
            focus_hitbox_radius: 0.30,
            passive_name: "Wildfire",
            passive_desc: "Burning zombies burst into 4 lit ember sparks on death.",
        },
        ClassId::Arcanist => ClassSpec {
            id,
            name: "Arcanist",
            tag: "ARC",
            starting_weapon: WeaponId::VoltCoil,
            max_hp: 4,
            move_speed: 14.8,
            focus_speed_mult: 0.46,
            fire_rate_mult: 1.08,
            magnet_radius: 8.5,
            hitbox_radius: 0.46,
            focus_hitbox_radius: 0.28,
            passive_name: "Siphon Aura",
            passive_desc: "Wide pickup magnet; grazing bullets adds double score & light.",
        },
    }
}

#[must_use]
pub const fn weapon_spec(id: WeaponId) -> WeaponSpec {
    match id {
        WeaponId::Carbine => WeaponSpec {
            id,
            name: "Repeater Carbine",
            short_name: "CARBINE",
            description: "Rapid accurate auto-aim rounds with steady DPS.",
            fire_interval: 0.22,
            damage: 14.0,
            bullet_speed: 26.0,
            pellets: 1,
            spread_rad: 0.14,
            base_pierce: 0,
            base_bounces: 0,
            homing_strength: 0.0,
            applies_burn: false,
            bullet_lifetime: 1.6,
        },
        WeaponId::Scattergun => WeaponSpec {
            id,
            name: "Scattergun",
            short_name: "SCATTER",
            description: "5-pellet buckshot blast that shreds close packs.",
            fire_interval: 0.62,
            damage: 9.5,
            bullet_speed: 22.0,
            pellets: 5,
            spread_rad: 0.52,
            base_pierce: 0,
            base_bounces: 0,
            homing_strength: 0.0,
            applies_burn: false,
            bullet_lifetime: 0.85,
        },
        WeaponId::CinderLance => WeaponSpec {
            id,
            name: "Cinder Lance",
            short_name: "LANCE",
            description: "Piercing molten bolts that ignite zombies and light the dark.",
            fire_interval: 0.44,
            damage: 19.0,
            bullet_speed: 24.0,
            pellets: 1,
            spread_rad: 0.18,
            base_pierce: 1,
            base_bounces: 0,
            homing_strength: 0.0,
            applies_burn: true,
            bullet_lifetime: 1.7,
        },
        WeaponId::VoltCoil => WeaponSpec {
            id,
            name: "Volt Coil",
            short_name: "VOLT",
            description: "Homing arc pulses that seek zombies through darkness.",
            fire_interval: 0.34,
            damage: 13.5,
            bullet_speed: 19.5,
            pellets: 1,
            spread_rad: 0.22,
            base_pierce: 0,
            base_bounces: 0,
            homing_strength: 5.5,
            applies_burn: false,
            bullet_lifetime: 2.0,
        },
        WeaponId::Sawblade => WeaponSpec {
            id,
            name: "Sawblade Launcher",
            short_name: "SAWBLADE",
            description: "Heavy ricocheting blades that slice through zombie lines.",
            fire_interval: 0.50,
            damage: 21.0,
            bullet_speed: 20.0,
            pellets: 1,
            spread_rad: 0.26,
            base_pierce: 1,
            base_bounces: 2,
            homing_strength: 0.0,
            applies_burn: false,
            bullet_lifetime: 2.8,
        },
    }
}

#[must_use]
pub const fn powerup_spec(kind: PowerupKind) -> PowerupSpec {
    match kind {
        PowerupKind::CrimsonPower => PowerupSpec {
            kind,
            badge: "RED",
            color_label: "RED",
            name: "Crimson Fury",
            power_summary: "More Power: +28% bullet damage & burn",
            light_summary: "Warm crimson flare on hits (+0.6m light)",
            zombie_summary: "+45% vs Bloaters (halves death ring), 0.85x vs Turrets",
            env_summary: "Ignites Tar Pits & Braziers into blazing light pools",
            drop_weight: 16,
        },
        PowerupKind::SolarSplit => PowerupSpec {
            kind,
            badge: "ORG",
            color_label: "ORANGE",
            name: "Solar Split",
            power_summary: "Wider Power: +1 Split Shot projectile fan",
            light_summary: "Wider Light: +1.6m player lantern ring",
            zombie_summary: "+35% vs Shamblers + knockback",
            env_summary: "Lights Ancient Braziers & warms Flooded mist",
            drop_weight: 16,
        },
        PowerupKind::ArcHaste => PowerupSpec {
            kind,
            badge: "YLW",
            color_label: "YELLOW",
            name: "Arc Overdrive",
            power_summary: "Faster Power: +22% fire rate + chain arcs",
            light_summary: "More Light: +22% lantern brightness & beam",
            zombie_summary: "+40% vs Necro-Turrets & stuns turret volley",
            env_summary: "Electrifies Water Pools into shockwave flashes",
            drop_weight: 16,
        },
        PowerupKind::VenomPierce => PowerupSpec {
            kind,
            badge: "GRN",
            color_label: "GREEN",
            name: "Venom Pierce",
            power_summary: "Piercing Power: bullets pierce +1 zombie",
            light_summary: "Luminous Spore trails light up corridors",
            zombie_summary: "+40% vs Screamers; 0.80x vs Acid Spitters",
            env_summary: "Blooms Moss Pillars & Spores into glowing slow-zones",
            drop_weight: 15,
        },
        PowerupKind::GlacialBounce => PowerupSpec {
            kind,
            badge: "BLU",
            color_label: "BLUE",
            name: "Glacial Wave",
            power_summary: "Ricochet + Cryo Chill slows hordes",
            light_summary: "Wider Cool Light: +1.2m sapphire lantern",
            zombie_summary: "+35% vs Acid Spitters; chills death bullets",
            env_summary: "Freezes Water & cools Tar into reflective glowing ice",
            drop_weight: 15,
        },
        PowerupKind::AstralOrbit => PowerupSpec {
            kind,
            badge: "IND",
            color_label: "INDIGO",
            name: "Astral Orbit",
            power_summary: "Orbital Shields slice zombies & block bullets",
            light_summary: "Night-Sight Halo reveals dim outer shadows",
            zombie_summary: "+45% vs Boss Marrow King & Screamers",
            env_summary: "Supercharges Prism Obelisks to refract wide beams",
            drop_weight: 14,
        },
        PowerupKind::VoidSiphon => PowerupSpec {
            kind,
            badge: "VLT",
            color_label: "VIOLET",
            name: "Void Siphon",
            power_summary: "Vampiric Nova heals + clears bullets + homing",
            light_summary: "Kills & grazes surge lantern light brightly",
            zombie_summary: "+35% vs Shamblers & Bloaters (2x vamp charge)",
            env_summary: "Awakens Grave Runes into glowing UV loot magnets",
            drop_weight: 13,
        },
        PowerupKind::PrismMedkit => PowerupSpec {
            kind,
            badge: "WHT",
            color_label: "PRISM",
            name: "Prismatic Medkit",
            power_summary: "Restores +1 HP (or +1 Shield if full)",
            light_summary: "Full-spectrum flash illuminates entire arena briefly",
            zombie_summary: "Briefly staggers nearby zombies",
            env_summary: "Pulses all nearby Crystal Prisms & Braziers",
            drop_weight: 10,
        },
    }
}

/// Returns the damage multiplier when ammo of `color` hits `enemy`.
/// Each rainbow color interacts slightly differently with different zombie archetypes.
#[must_use]
pub const fn zombie_color_affinity(color: RainbowColor, enemy: EnemyKind) -> f32 {
    match (color, enemy) {
        (RainbowColor::Red, EnemyKind::Bloater) => 1.45,
        (RainbowColor::Red, EnemyKind::NecroTurret) => 0.85,
        (RainbowColor::Orange, EnemyKind::Shambler) => 1.35,
        (RainbowColor::Orange, EnemyKind::BossMarrowKing) => 0.90,
        (RainbowColor::Yellow, EnemyKind::NecroTurret) => 1.40,
        (RainbowColor::Yellow, EnemyKind::Bloater) => 0.90,
        (RainbowColor::Green, EnemyKind::Screamer) => 1.40,
        (RainbowColor::Green, EnemyKind::Spitter) => 0.80,
        (RainbowColor::Blue, EnemyKind::Spitter) => 1.35,
        (RainbowColor::Blue, EnemyKind::Shambler) => 0.92,
        (RainbowColor::Indigo, EnemyKind::BossMarrowKing) => 1.45,
        (RainbowColor::Indigo, EnemyKind::Screamer) => 1.25,
        (RainbowColor::Violet, EnemyKind::Shambler) => 1.35,
        (RainbowColor::Violet, EnemyKind::Bloater) => 1.30,
        _ => 1.0,
    }
}

#[must_use]
pub const fn enemy_spec(kind: EnemyKind) -> EnemySpec {
    match kind {
        EnemyKind::Shambler => EnemySpec {
            kind,
            name: "Shambler",
            base_hp: 26.0,
            speed: 4.3,
            radius: 0.68,
            score: 25,
            drop_chance: 0.26,
            fire_cooldown: 999.0,
            torch_radius: 3.1,
            torch_rgb: [255, 148, 52],
        },
        EnemyKind::Spitter => EnemySpec {
            kind,
            name: "Acid Spitter",
            base_hp: 34.0,
            speed: 3.4,
            radius: 0.68,
            score: 45,
            drop_chance: 0.34,
            fire_cooldown: 2.3,
            torch_radius: 3.3,
            torch_rgb: [192, 245, 76],
        },
        EnemyKind::Bloater => EnemySpec {
            kind,
            name: "Bloater",
            base_hp: 62.0,
            speed: 2.5,
            radius: 0.85,
            score: 65,
            drop_chance: 0.45,
            fire_cooldown: 999.0,
            torch_radius: 3.7,
            torch_rgb: [224, 118, 255],
        },
        EnemyKind::Screamer => EnemySpec {
            kind,
            name: "Screamer",
            base_hp: 46.0,
            speed: 4.0,
            radius: 0.68,
            score: 75,
            drop_chance: 0.44,
            fire_cooldown: 1.15,
            torch_radius: 3.4,
            torch_rgb: [255, 92, 186],
        },
        EnemyKind::NecroTurret => EnemySpec {
            kind,
            name: "Necro-Turret",
            base_hp: 135.0,
            speed: 1.5,
            radius: 0.95,
            score: 180,
            drop_chance: 1.0,
            fire_cooldown: 1.35,
            torch_radius: 4.4,
            torch_rgb: [255, 118, 64],
        },
        EnemyKind::BossMarrowKing => EnemySpec {
            kind,
            name: "The Marrow King",
            base_hp: 540.0,
            speed: 2.4,
            radius: 1.45,
            score: 1200,
            drop_chance: 1.0,
            fire_cooldown: 0.95,
            torch_radius: 6.2,
            torch_rgb: [255, 58, 92],
        },
    }
}

#[must_use]
pub const fn biome_spec(kind: BiomeKind) -> BiomeSpec {
    match kind {
        BiomeKind::OvergrownGraveyard => BiomeSpec {
            kind,
            name: "Overgrown Graveyard",
            subtitle: "Braziers, Moss Pillars & Grave Runes",
            floor_a: [16, 22, 20],
            floor_b: [20, 27, 24],
            ambient_darkness: 0.95,
            env_tip: "Orange/Red lights Braziers • Green blooms Moss • Violet wakes Runes",
        },
        BiomeKind::FloodedCatacombs => BiomeSpec {
            kind,
            name: "Flooded Catacombs",
            subtitle: "Water Pools & Crypt Braziers",
            floor_a: [14, 18, 28],
            floor_b: [18, 24, 36],
            ambient_darkness: 0.96,
            env_tip: "Yellow electrifies Water • Blue freezes glowing Ice • Orange lights Braziers",
        },
        BiomeKind::AshenBog => BiomeSpec {
            kind,
            name: "Ashen Bog",
            subtitle: "Tar Pits & Spore Mounds",
            floor_a: [24, 18, 20],
            floor_b: [30, 22, 24],
            ambient_darkness: 0.95,
            env_tip: "Red/Orange ignites Tar Pits • Green blooms Spores • Blue crystallizes Tar",
        },
        BiomeKind::CrystalOssuary => BiomeSpec {
            kind,
            name: "Crystal Ossuary",
            subtitle: "Prism Obelisks & Bone Altars",
            floor_a: [20, 16, 30],
            floor_b: [26, 20, 38],
            ambient_darkness: 0.97,
            env_tip: "Any Rainbow color charges Prisms to fire colored light beams & split shots!",
        },
    }
}

#[must_use]
pub const fn challenge_spec(id: ChallengeId) -> ChallengeSpec {
    match id {
        ChallengeId::FirstBlood => ChallengeSpec {
            id,
            name: "First Blood",
            requirement: "Reach Wave 3 in any run",
            reward: "Mix Carbine or Scattergun onto any class",
        },
        ChallengeId::BulletDancer => ChallengeSpec {
            id,
            name: "Bullet Dancer",
            requirement: "Graze 25 enemy bullets in a single run",
            reward: "Full Loadout Mixing: any class weapon on any class",
        },
        ChallengeId::Hoarder => ChallengeSpec {
            id,
            name: "Hoarder",
            requirement: "Collect 12 zombie powerups in a single run",
            reward: "Unlock Starter Powerup Slot #1 before Wave 1",
        },
        ChallengeId::Kingslayer => ChallengeSpec {
            id,
            name: "Kingslayer",
            requirement: "Defeat The Marrow King (Wave 3+ Boss)",
            reward: "Unlock the Sawblade Launcher for all classes",
        },
        ChallengeId::Untouchable => ChallengeSpec {
            id,
            name: "Untouchable",
            requirement: "Clear a full wave without taking damage",
            reward: "Unlock Starter Powerup Slot #2 before Wave 1",
        },
        ChallengeId::GrimReaper => ChallengeSpec {
            id,
            name: "Grim Reaper",
            requirement: "Slay 50 zombies in a single run",
            reward: "Unlock Overdrive Mode (2x score, +50% drops)",
        },
    }
}
