//! Static balance tables for classes, weapons, rainbow powerups, zombie affinities, biomes, and challenges.

use crate::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, PowerupKind, PowerupRarity, RainbowColor, WeaponId,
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
/// Expanded cap so Very Rare Solar Crown relics can dramatically enlarge the player's light circle.
pub const MAX_PLAYER_LIGHT_RADIUS: f32 = 22.0;

/// Player & environment outgoing damage multiplier that scales steadily at first,
/// then accelerates rapidly past 3:00.
#[must_use]
pub fn time_damage_multiplier(elapsed_secs: f32) -> f32 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1.0;
    }
    if elapsed_secs <= 180.0 {
        1.0 + (elapsed_secs / 60.0) * 0.40
    } else {
        let extra_mins = (elapsed_secs - 180.0) / 60.0;
        (2.20 * 1.50_f32.powf(extra_mins)).min(100.0)
    }
}

/// Incoming zombie damage per hit:
/// - `0:00–2:00`: forgiving `1 HP` (very easy start)
/// - `2:00–4:00`: steady ramp (`2 HP` at 2:00, `3 HP` at 3:00)
/// - `4:00+`: rapid exponential escalation (`4 HP` -> `6` -> `9` -> `14+ HP`)
#[must_use]
pub fn enemy_damage_for_time(elapsed_secs: f32) -> i32 {
    if !elapsed_secs.is_finite() || elapsed_secs < 120.0 {
        return 1;
    }
    if elapsed_secs < 180.0 {
        return 2;
    }
    if elapsed_secs < 240.0 {
        return 3;
    }
    let extra_mins = (elapsed_secs - 240.0) / 60.0;
    ((4.0 * 1.52_f32.powf(extra_mins)).round() as i32).clamp(4, 99)
}

/// Zombie HP time-scaling multiplier: gentle (+25%/min) for 3 minutes, then rapid exponential growth.
#[must_use]
pub fn enemy_hp_time_multiplier(elapsed_secs: f32) -> f32 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
        return 1.0;
    }
    if elapsed_secs <= 180.0 {
        1.0 + (elapsed_secs / 60.0) * 0.25
    } else {
        let extra_mins = (elapsed_secs - 180.0) / 60.0;
        (1.75 * 1.40_f32.powf(extra_mins)).min(120.0)
    }
}

/// Exponential horde spawn count per wave: lots of weak zombies early (`22` on Wave 1),
/// then exponentially denser hordes (`1.32x` per wave, capped cleanly for smooth frame times).
#[must_use]
pub fn wave_spawn_count(wave: u32, overdrive: bool) -> u32 {
    let w = wave.max(1);
    let base = match w {
        1 => 22,
        2 => 30,
        _ => ((18.0 * 1.32_f32.powi((w - 1).min(12) as i32)).round() as u32).min(260),
    };
    if overdrive {
        ((base as f32) * 1.25).round() as u32
    } else {
        base
    }
}

/// Wave HP multiplier: tougher early zombies on Wave 1 (`1.05x`) & Wave 2 (`1.30x`),
/// then exponential (`1.24x`/wave) so early undead take sustained fire instead of popping instantly.
#[must_use]
pub fn wave_hp_multiplier(wave: u32) -> f32 {
    match wave {
        0 | 1 => 1.05,
        2 => 1.30,
        w => 1.30 * 1.24_f32.powi((w - 2).min(14) as i32),
    }
}

/// Progressive boss introduction with fewer bosses in early rounds:
/// - Waves 1–3: pure escalating zombie waves (no bosses shooting back early!)
/// - Wave 4: Marrow King (first early boss, reduced early gunfire)
/// - Wave 7: Cinder Butcher
/// - Wave 10: Crimson Archon
/// - Wave 12+: cycling bosses every 2 waves (12, 14, 16, ...)
#[must_use]
pub const fn boss_for_wave(wave: u32) -> Option<EnemyKind> {
    match wave {
        0..=3 | 5 | 6 | 8 | 9 | 11 => None,
        4 => Some(EnemyKind::BossMarrowKing),
        7 => Some(EnemyKind::BossPyreJuggernaut),
        10 => Some(EnemyKind::BossPlagueArchon),
        w if !w.is_multiple_of(2) => None,
        w => match ((w - 12) / 2) % 3 {
            0 => Some(EnemyKind::BossMarrowKing),
            1 => Some(EnemyKind::BossPyreJuggernaut),
            _ => Some(EnemyKind::BossPlagueArchon),
        },
    }
}

/// Maximum entity caps to guarantee bounded memory and deterministic frame times.
pub const MAX_PLAYER_BULLETS: usize = 260;
pub const MAX_ENEMY_BULLETS: usize = 420;
pub const MAX_PARTICLES: usize = 320;
pub const MAX_PICKUPS: usize = 64;
pub const MAX_BLOOD_DECALS: usize = 260;
pub const MAX_FIRE_PATCHES: usize = 48;
pub const MAX_ACTIVE_ENEMIES: usize = 95;
pub const MAX_DRONES: usize = 6;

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
    pub rarity: PowerupRarity,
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
            rarity: PowerupRarity::Common,
            badge: "RED",
            color_label: "RED",
            name: "Crimson Fury",
            power_summary: "+28% bullet damage, arterial blood spray & burn",
            light_summary: "Warm crimson flare on hits (+0.6m light)",
            zombie_summary: "+45% vs Bloaters (halves death ring), 0.85x vs Turrets",
            env_summary: "Ignites Tar Pits & Braziers into blazing light pools",
            drop_weight: 16,
        },
        PowerupKind::SolarSplit => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "ORG",
            color_label: "ORANGE",
            name: "Solar Split",
            power_summary: "+1 Split Shot projectile fan & wide spread",
            light_summary: "Wider Light: +1.6m player lantern circle",
            zombie_summary: "+35% vs Shamblers + knockback",
            env_summary: "Lights Ancient Braziers & warms Flooded mist",
            drop_weight: 16,
        },
        PowerupKind::ArcHaste => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "YLW",
            color_label: "YELLOW",
            name: "Arc Overdrive",
            power_summary: "+22% fire rate + crackling chain lightning arcs",
            light_summary: "More Light: +22% lantern glow & beam",
            zombie_summary: "+40% vs Necro-Turrets & stuns turret volley",
            env_summary: "Electrifies Water Pools into shockwave flashes",
            drop_weight: 16,
        },
        PowerupKind::VenomPierce => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "GRN",
            color_label: "GREEN",
            name: "Venom Pierce",
            power_summary: "Shots pierce +1 zombie through thick swarms",
            light_summary: "Luminous Spore trails light up corridors",
            zombie_summary: "+40% vs Screamers; 0.80x vs Acid Spitters",
            env_summary: "Blooms Moss Pillars & Spores into glowing slow-zones",
            drop_weight: 14,
        },
        PowerupKind::GlacialBounce => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "BLU",
            color_label: "BLUE",
            name: "Glacial Wave",
            power_summary: "+1 Ricochet bounce + Cryo Chill slows hordes",
            light_summary: "Wider Cool Light: +1.2m sapphire lantern",
            zombie_summary: "+35% vs Acid Spitters & Cinder Butcher",
            env_summary: "Freezes Water & cools Tar into reflective glowing ice",
            drop_weight: 14,
        },
        PowerupKind::AstralOrbit => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "IND",
            color_label: "INDIGO",
            name: "Astral Orbit",
            power_summary: "Glowing Orbital Guards block bullets & cleave",
            light_summary: "Night-Sight Halo reveals dim outer shadows",
            zombie_summary: "+45% vs Bosses & Screamers",
            env_summary: "Supercharges Prism Obelisks to refract wide beams",
            drop_weight: 13,
        },
        PowerupKind::VoidSiphon => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "VLT",
            color_label: "VIOLET",
            name: "Void Siphon",
            power_summary: "Vampiric Nova heals + clears bullets + homing",
            light_summary: "Kills & grazes surge lantern light brightly",
            zombie_summary: "+35% vs Shamblers & Bloaters (2x vamp charge)",
            env_summary: "Awakens Grave Runes into glowing UV loot magnets",
            drop_weight: 12,
        },
        PowerupKind::PrismMedkit => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "WHT",
            color_label: "PRISM",
            name: "Prismatic Medkit",
            power_summary: "Restores +1 HP (or +1 Shield if full)",
            light_summary: "Full-spectrum flash illuminates entire arena briefly",
            zombie_summary: "Briefly staggers nearby zombies",
            env_summary: "Pulses all nearby Crystal Prisms & Braziers",
            drop_weight: 9,
        },
        PowerupKind::BloodScythe => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "BLD",
            color_label: "BLOOD",
            name: "Blood Scythes",
            power_summary: "Spinning crimson scythes cleave swarms & inflict Bleed",
            light_summary: "Glowing scarlet blade arcs carve through the dark",
            zombie_summary: "Massive gore spray & arterial bleed vs all zombies",
            env_summary: "Blood-slicks ground and ignites Crimson Runes",
            drop_weight: 10,
        },
        PowerupKind::SawVolley => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "SAW",
            color_label: "BLADE",
            name: "Razor Saw Volley",
            power_summary: "Launches spinning ricocheting sawblade bursts every 2.2s",
            light_summary: "Hot orange sparks & gleaming blade trails (+0.7m light)",
            zombie_summary: "Slices lines of zombies in fountains of blood",
            env_summary: "Shreds Braziers & Prisms to scatter sparks",
            drop_weight: 10,
        },
        PowerupKind::HellfireNapalm => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "FIR",
            color_label: "FIRE",
            name: "Hellfire Napalm",
            power_summary: "Ignites roaring fire pools on ground that melt hordes",
            light_summary: "Blazing fire patches cast bright flickering light pools",
            zombie_summary: "Severe burn DoT; melts Shamblers & Bloaters rapidly",
            env_summary: "Turns Tar Pits & Braziers into massive infernos",
            drop_weight: 10,
        },
        PowerupKind::EmberNova => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "NVA",
            color_label: "INFERNO",
            name: "Inferno Nova",
            power_summary: "Periodic fiery shockwaves blast blazing embers 360 deg",
            light_summary: "Radiant firebursts (+1.0m lantern & bright fire glow)",
            zombie_summary: "Torches surrounding packs & leaves burning trails",
            env_summary: "Ignites every Brazier & Tar Pit inside the nova",
            drop_weight: 10,
        },
        PowerupKind::SolarCrown => PowerupSpec {
            kind,
            rarity: PowerupRarity::VeryRare,
            badge: "SUN",
            color_label: "SOLAR",
            name: "Solar Crown",
            power_summary: "+15% all damage + blazing golden aura around player",
            light_summary: "VERY RARE: Massively expands light circle (+3.2m & +30% glow!)",
            zombie_summary: "Scorches nearby darkness & reveals distant stalkers",
            env_summary: "Supercharges all nearby landmarks with solar radiance",
            drop_weight: 3,
        },
        PowerupKind::Dawnbreaker => PowerupSpec {
            kind,
            rarity: PowerupRarity::MythicLight,
            badge: "DWN",
            color_label: "DAWN",
            name: "Dawnbreaker",
            power_summary: "+1 Shield & +20% all damage with radiant dawn pulse",
            light_summary: "MYTHIC RARE: Permanently brightens ENTIRE map & +2.0m light!",
            zombie_summary: "Banishes shadows across the entire 240x160 world",
            env_summary: "Awakens all landmarks in view with dazzling white-gold light",
            drop_weight: 2,
        },
        PowerupKind::SeekerSwarm => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "MIS",
            color_label: "TRACK",
            name: "Seeker Micro-Missiles",
            power_summary: "Auto-launches twisting homing micro-missiles every 2.0s",
            light_summary: "Streaking cyan missile plumes light up distant corridors",
            zombie_summary: "Hunts fleeing Screamers & distant Turrets relentlessly",
            env_summary: "Chills Water & charges Crystal Prisms along flight path",
            drop_weight: 10,
        },
        PowerupKind::TargetLock => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "LCK",
            color_label: "OPTIC",
            name: "Smart-Lock Optics",
            power_summary: "+22% crit damage & strong auto-homing on ALL shots",
            light_summary: "Projects glowing emerald laser sight onto nearest threat",
            zombie_summary: "Locks onto weakpoints for lethal crits on Bosses & elites",
            env_summary: "Blooms Moss & illuminates targets across the dark",
            drop_weight: 10,
        },
        PowerupKind::EchoDrones => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "DRN",
            color_label: "DRONE",
            name: "Hunter-Seeker Drones",
            power_summary: "Deploys autonomous combat drones that chase & zap zombies",
            light_summary: "Each drone carries its own scouting spotlight (+2.8m)",
            zombie_summary: "Flanks packs & harries bosses independently",
            env_summary: "Drone bolts electrify Water & supercharge Prisms",
            drop_weight: 10,
        },
        PowerupKind::PhantomStride => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "SPD",
            color_label: "MOVE",
            name: "Phantom Stride",
            power_summary: "+14% movement speed & agile bullet-hell weaving",
            light_summary: "Leaves glowing cyan speed afterimages (+0.6m light)",
            zombie_summary: "Outpaces lunging Shamblers & charging Pyre bosses",
            env_summary: "Skates rapidly between distant illuminated landmarks",
            drop_weight: 12,
        },
        PowerupKind::BlinkDash => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "DSH",
            color_label: "BLINK",
            name: "Phase Blink Dash",
            power_summary: "Press [E] or Right-Click to phase-blink with i-frames!",
            light_summary: "Arrival shockwave clears bullets & flashes violet light",
            zombie_summary: "Blinks cleanly through dense boss bullet curtains",
            env_summary: "Awakens Grave Runes & Prisms at destination",
            drop_weight: 10,
        },
        PowerupKind::SlipstreamWake => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "WAK",
            color_label: "TURBO",
            name: "Slipstream Afterburner",
            power_summary: "+12% kinetic speed & leaves blazing fire wake as you run",
            light_summary: "Ignites a trail of glowing firelight behind your footsteps",
            zombie_summary: "Roasts pursuing zombie trains trying to corner you",
            env_summary: "Ignites Tar Pits & Braziers as you sprint past",
            drop_weight: 10,
        },
        PowerupKind::HollowPoint => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "HPT",
            color_label: "AMMO",
            name: "Hollow-Point Rounds",
            power_summary: "+32% firearm damage, +15% velocity & heavy gore impact",
            light_summary: "Hot brass tracer streaks flare on impact (+0.5m light)",
            zombie_summary: "Shreds armored Bosses & sprays fountains of blood",
            env_summary: "Ignites Braziers & Tar with incendiary brass sparks",
            drop_weight: 12,
        },
        PowerupKind::GatlingBarrel => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "GAT",
            color_label: "GUN",
            name: "Rotary Gatling Barrel",
            power_summary: "+28% fire rate & twin parallel bullet streams at Lv.2+",
            light_summary: "Rapid golden muzzle flashes strobe the darkness brightly",
            zombie_summary: "Mows down massive wave swarms in seconds",
            env_summary: "Triggers Water shockwaves & rapid Prism refraction",
            drop_weight: 10,
        },
        PowerupKind::BuckshotChoke => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "SHG",
            color_label: "BLAST",
            name: "Trench Buckshot Choke",
            power_summary: "Every 3rd volley erupts a heavy wide shotgun spread!",
            light_summary: "Blinding fiery muzzle cone illuminates corridors (+0.8m)",
            zombie_summary: "Blasts back swarming Shamblers & shreds close elites",
            env_summary: "Ignites Braziers & Tar across a wide blast arc",
            drop_weight: 10,
        },
        PowerupKind::RailSlug => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "RAL",
            color_label: "RAIL",
            name: "Hyper-Velocity Rail Slug",
            power_summary: "Fires hypersonic 6-pierce railgun slugs every 2.6s",
            light_summary: "Blinding sapphire rail beam lights an entire corridor!",
            zombie_summary: "Skewers whole zombie columns & chunks Boss HP",
            env_summary: "Freezes Water & overcharges Prisms along the beam",
            drop_weight: 9,
        },
        PowerupKind::VitalityHeart => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "VIT",
            color_label: "HEALTH",
            name: "Vitality Heart",
            power_summary: "+2 Max HP, instant +2 heal & steady passive HP regen!",
            light_summary: "Warm emerald life-glow widens your lantern (+0.7m)",
            zombie_summary: "Outlasts relentless early zombie swarms & toxic bile",
            env_summary: "Blooms nearby Moss Groves into healing spore light",
            drop_weight: 16,
        },
        PowerupKind::AegisBastion => PowerupSpec {
            kind,
            rarity: PowerupRarity::Common,
            badge: "AEG",
            color_label: "SHIELD",
            name: "Aegis Bastion",
            power_summary: "+2 Max Shield Cap, +2 Shields & auto-recharging barrier!",
            light_summary: "Radiant cyan shield halo outlines your survivor (+0.8m)",
            zombie_summary: "Absorbs bullet hits & regenerates a fresh shield every 12s",
            env_summary: "Freezes Water pools into glowing ice mirrors",
            drop_weight: 16,
        },
        PowerupKind::IronCarapace => PowerupSpec {
            kind,
            rarity: PowerupRarity::Uncommon,
            badge: "ARM",
            color_label: "ARMOR",
            name: "Iron Carapace",
            power_summary: "+1 Max HP, +1 Shield, +0.45s i-frames & shield-break blast!",
            light_summary: "Gilded amber ward pulse flashes brightly on impact (+0.6m)",
            zombie_summary: "Knocks away bullets whenever your armor or shield takes a hit",
            env_summary: "Ignites nearby Braziers & Tar with kinetic sparks",
            drop_weight: 13,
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
        (RainbowColor::Red, EnemyKind::BossPyreJuggernaut) => 0.85,
        (RainbowColor::Orange, EnemyKind::Shambler) => 1.35,
        (RainbowColor::Orange, EnemyKind::BossMarrowKing) => 0.90,
        (RainbowColor::Yellow, EnemyKind::NecroTurret) => 1.40,
        (RainbowColor::Yellow, EnemyKind::Bloater) => 0.90,
        (RainbowColor::Yellow, EnemyKind::BossPlagueArchon) => 1.30,
        (RainbowColor::Green, EnemyKind::Screamer) => 1.40,
        (RainbowColor::Green, EnemyKind::Spitter) => 0.80,
        (RainbowColor::Blue, EnemyKind::Spitter) => 1.35,
        (RainbowColor::Blue, EnemyKind::BossPyreJuggernaut) => 1.45,
        (RainbowColor::Blue, EnemyKind::Shambler) => 0.92,
        (RainbowColor::Indigo, EnemyKind::BossMarrowKing) => 1.45,
        (RainbowColor::Indigo, EnemyKind::BossPlagueArchon) => 1.40,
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
            base_hp: 44.0,
            speed: 4.1,
            radius: 0.68,
            score: 25,
            drop_chance: 0.24,
            fire_cooldown: 999.0,
            torch_radius: 3.1,
            torch_rgb: [255, 148, 52],
        },
        EnemyKind::Spitter => EnemySpec {
            kind,
            name: "Acid Spitter",
            base_hp: 58.0,
            speed: 3.4,
            radius: 0.68,
            score: 45,
            drop_chance: 0.32,
            fire_cooldown: 2.5,
            torch_radius: 3.3,
            torch_rgb: [192, 245, 76],
        },
        EnemyKind::Bloater => EnemySpec {
            kind,
            name: "Bloater",
            base_hp: 92.0,
            speed: 2.6,
            radius: 0.85,
            score: 65,
            drop_chance: 0.42,
            fire_cooldown: 999.0,
            torch_radius: 3.7,
            torch_rgb: [224, 118, 255],
        },
        EnemyKind::Screamer => EnemySpec {
            kind,
            name: "Screamer",
            base_hp: 68.0,
            speed: 4.2,
            radius: 0.68,
            score: 75,
            drop_chance: 0.38,
            fire_cooldown: 1.25,
            torch_radius: 3.4,
            torch_rgb: [255, 92, 186],
        },
        EnemyKind::NecroTurret => EnemySpec {
            kind,
            name: "Necro-Turret",
            base_hp: 165.0,
            speed: 1.6,
            radius: 0.95,
            score: 180,
            drop_chance: 0.90,
            fire_cooldown: 1.40,
            torch_radius: 4.4,
            torch_rgb: [255, 118, 64],
        },
        EnemyKind::BossMarrowKing => EnemySpec {
            kind,
            name: "The Marrow King",
            base_hp: 580.0,
            speed: 2.5,
            radius: 1.45,
            score: 1200,
            drop_chance: 1.0,
            fire_cooldown: 0.92,
            torch_radius: 6.4,
            torch_rgb: [255, 58, 92],
        },
        EnemyKind::BossPyreJuggernaut => EnemySpec {
            kind,
            name: "The Cinder Butcher",
            base_hp: 980.0,
            speed: 3.6,
            radius: 1.65,
            score: 2200,
            drop_chance: 1.0,
            fire_cooldown: 0.82,
            torch_radius: 8.5,
            torch_rgb: [255, 124, 34],
        },
        EnemyKind::BossPlagueArchon => EnemySpec {
            kind,
            name: "The Crimson Archon",
            base_hp: 1450.0,
            speed: 3.1,
            radius: 1.55,
            score: 3600,
            drop_chance: 1.0,
            fire_cooldown: 0.68,
            torch_radius: 8.0,
            torch_rgb: [228, 72, 255],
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
