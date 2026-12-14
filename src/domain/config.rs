//! Static balance tables and specifications for classes, weapons, powerups, enemies, and challenges.

use crate::domain::types::{ChallengeId, ClassId, EnemyKind, PowerupKind, WeaponId};

/// Logical arena dimensions in world units (1 unit = 1 row x 2 cols on terminal).
pub const ARENA_WIDTH: f32 = 34.0;
pub const ARENA_HEIGHT: f32 = 22.0;

/// Fixed simulation step (30 Hz).
pub const FIXED_DT: f32 = 1.0 / 30.0;

/// Maximum entity caps to guarantee bounded memory and deterministic frame times.
pub const MAX_PLAYER_BULLETS: usize = 240;
pub const MAX_ENEMY_BULLETS: usize = 360;
pub const MAX_PARTICLES: usize = 160;
pub const MAX_PICKUPS: usize = 48;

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
    pub name: &'static str,
    pub description: &'static str,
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
            passive_desc: "Burning zombies burst into 4 ember sparks on death.",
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
            passive_desc: "Wide powerup magnet; grazing bullets adds double score & focus.",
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
            description: "5-pellet buckshot blast that shreds dense packs.",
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
            description: "Piercing molten bolts that ignite zombies over time.",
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
            description: "Homing arc pulses that seek nearby zombies.",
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
            description: "Heavy ricocheting blades that slice through lines.",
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
        PowerupKind::SplitShot => PowerupSpec {
            kind,
            badge: "SPLT",
            name: "Split Shot",
            description: "+1 extra projectile per volley in a fan spread.",
            drop_weight: 20,
        },
        PowerupKind::Pierce => PowerupSpec {
            kind,
            badge: "PRCE",
            name: "Piercing Rounds",
            description: "Bullets pass through +1 extra zombie per stack.",
            drop_weight: 16,
        },
        PowerupKind::ChainLightning => PowerupSpec {
            kind,
            badge: "VOLT",
            name: "Chain Lightning",
            description: "Hits arc electricity to nearby zombies.",
            drop_weight: 15,
        },
        PowerupKind::Ricochet => PowerupSpec {
            kind,
            badge: "BNCE",
            name: "Ricochet",
            description: "Player bullets bounce off arena walls (+1 bounce).",
            drop_weight: 15,
        },
        PowerupKind::CryoRounds => PowerupSpec {
            kind,
            badge: "FRST",
            name: "Cryo Rounds",
            description: "Chills zombies, slowing movement & bullet rate.",
            drop_weight: 14,
        },
        PowerupKind::Overclock => PowerupSpec {
            kind,
            badge: "HSTE",
            name: "Overclock",
            description: "+20% fire rate & faster bullets per stack.",
            drop_weight: 18,
        },
        PowerupKind::OrbitalGuard => PowerupSpec {
            kind,
            badge: "ORBT",
            name: "Orbital Guard",
            description: "Orbiting shields damage zombies & erase enemy bullets.",
            drop_weight: 13,
        },
        PowerupKind::VampiricPulse => PowerupSpec {
            kind,
            badge: "VAMP",
            name: "Vampiric Pulse",
            description: "Every 12 kills heals +1 HP & clears nearby bullets.",
            drop_weight: 10,
        },
        PowerupKind::Medkit => PowerupSpec {
            kind,
            badge: "HEAL",
            name: "Field Medkit",
            description: "Restores +1 HP (or +1 Shield if already full).",
            drop_weight: 11,
        },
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
            drop_chance: 0.22,
            fire_cooldown: 999.0,
        },
        EnemyKind::Spitter => EnemySpec {
            kind,
            name: "Acid Spitter",
            base_hp: 34.0,
            speed: 3.4,
            radius: 0.68,
            score: 45,
            drop_chance: 0.30,
            fire_cooldown: 2.3,
        },
        EnemyKind::Bloater => EnemySpec {
            kind,
            name: "Bloater",
            base_hp: 62.0,
            speed: 2.5,
            radius: 0.85,
            score: 65,
            drop_chance: 0.42,
            fire_cooldown: 999.0,
        },
        EnemyKind::Screamer => EnemySpec {
            kind,
            name: "Screamer",
            base_hp: 46.0,
            speed: 4.0,
            radius: 0.68,
            score: 75,
            drop_chance: 0.40,
            fire_cooldown: 1.15,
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
