//! 252-Powerup Rainbow Catalog (36 distinct named powerups per each of the 7 rainbow colors).
//!
//! In a run, each of the 7 rainbow colors (`Red`, `Orange`, `Yellow`, `Green`, `Blue`, `Indigo`,
//! `Violet`) can unlock **at most ONE powerup per round**; picking up another drop of a color you
//! already claimed instead boosts your live Score Multiplier and pulses your lantern!

use crate::domain::types::{PowerupKind, PowerupRarity, RainbowColor, Rng};

/// Total distinct powerups in the catalog (`36` per rainbow color × `7` colors = `252`).
pub const CATALOG_COUNT: usize = 252;
pub const POWERUPS_PER_COLOR: usize = 36;

/// Additional stat modifiers applied uniquely by each catalog powerup on top of its core archetype.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PowerMod {
    pub damage_pct: f32,
    pub fire_rate_pct: f32,
    pub move_speed_pct: f32,
    pub homing_bonus: f32,
    pub light_radius_bonus: f32,
    pub night_sight_bonus: f32,
    pub mult_gain_pct: f32,
    pub bonus_shield: i32,
    pub bonus_max_shield: i32,
    pub bonus_max_hp: i32,
    pub bonus_heal: i32,
    pub shield_regen_rate: f32,
    pub hp_regen_rate: f32,
}

/// One of the 252 distinct collectible dungeon powerups.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogPowerup {
    pub id: u16,
    pub color: RainbowColor,
    pub archetype: PowerupKind,
    pub rarity: PowerupRarity,
    pub name: String,
    pub power_line: String,
    pub light_line: String,
    pub mods: PowerMod,
}

struct TemplateDef {
    archetype: PowerupKind,
    rarity: PowerupRarity,
    base_name: &'static str,
    power_hint: &'static str,
    light_hint: &'static str,
    mods: PowerMod,
}

macro_rules! pmod {
    ($dmg:expr, $rof:expr, $spd:expr, $hom:expr, $lr:expr, $ns:expr, $mg:expr, $sh:expr) => {
        PowerMod {
            damage_pct: $dmg,
            fire_rate_pct: $rof,
            move_speed_pct: $spd,
            homing_bonus: $hom,
            light_radius_bonus: $lr,
            night_sight_bonus: $ns,
            mult_gain_pct: $mg,
            bonus_shield: $sh,
            bonus_max_shield: 0,
            bonus_max_hp: 0,
            bonus_heal: 0,
            shield_regen_rate: 0.0,
            hp_regen_rate: 0.0,
        }
    };
}

macro_rules! dmod {
    ($mhp:expr, $heal:expr, $sh:expr, $msh:expr, $sreg:expr, $hreg:expr, $lr:expr, $mg:expr) => {
        PowerMod {
            damage_pct: 0.04,
            fire_rate_pct: 0.0,
            move_speed_pct: 0.03,
            homing_bonus: 0.0,
            light_radius_bonus: $lr,
            night_sight_bonus: 0.0,
            mult_gain_pct: $mg,
            bonus_shield: $sh,
            bonus_max_shield: $msh,
            bonus_max_hp: $mhp,
            bonus_heal: $heal,
            shield_regen_rate: $sreg,
            hp_regen_rate: $hreg,
        }
    };
}

/// 12 distinct core dungeon powerup templates per color (including 2 dedicated Health/Shield
/// templates per color; combined with 3 distinct tier-variants each = 36 per color × 7 = 252!).
fn color_templates(color: RainbowColor) -> [TemplateDef; 12] {
    match color {
        RainbowColor::Red => [
            TemplateDef {
                archetype: PowerupKind::CrimsonPower,
                rarity: PowerupRarity::Common,
                base_name: "Crimson Fang",
                power_hint: "Heavy arterial bullet damage & scorching burn",
                light_hint: "Deep crimson flare around impacts",
                mods: pmod!(0.18, 0.0, 0.0, 0.0, 0.4, 0.0, 0.08, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BloodScythe,
                rarity: PowerupRarity::Uncommon,
                base_name: "Executioner Scythe",
                power_hint: "Whirling crimson scythes cleave & inflict heavy bleed",
                light_hint: "Glowing blood-red crescent arcs",
                mods: pmod!(0.14, 0.0, 0.04, 0.0, 0.5, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HollowPoint,
                rarity: PowerupRarity::Common,
                base_name: "Hollow-Point Magnum",
                power_hint: "+32% ballistic gore impact & faster slugs",
                light_hint: "Hot brass tracer streaks in the dark",
                mods: pmod!(0.22, 0.05, 0.0, 0.0, 0.3, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SawVolley,
                rarity: PowerupRarity::Uncommon,
                base_name: "Butcher Rip-Saw",
                power_hint: "Ricocheting blood-stained circular saw bursts",
                light_hint: "Sparks light dungeon stone walls",
                mods: pmod!(0.16, 0.04, 0.0, 0.0, 0.5, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BuckshotChoke,
                rarity: PowerupRarity::Uncommon,
                base_name: "Crimson Trenchgun",
                power_hint: "Every 3rd volley blasts heavy red buckshot",
                light_hint: "Blinding ruby muzzle cone",
                mods: pmod!(0.18, 0.06, 0.0, 0.0, 0.6, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HellfireNapalm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Bloodfire Napalm",
                power_hint: "Ignites crimson fire pools beneath slain undead",
                light_hint: "Flickering blood-orange firelight pools",
                mods: pmod!(0.15, 0.0, 0.0, 0.0, 0.8, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::GatlingBarrel,
                rarity: PowerupRarity::Uncommon,
                base_name: "Redline Rotary",
                power_hint: "High-cadence rotary barrel + bloody tracers",
                light_hint: "Rapid ruby strobe muzzle flashes",
                mods: pmod!(0.10, 0.18, 0.0, 0.0, 0.4, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::RailSlug,
                rarity: PowerupRarity::VeryRare,
                base_name: "Carmine Rail-Spike",
                power_hint: "Hypersonic piercing crimson rail-lance",
                light_hint: "Blazing scarlet corridor beam",
                mods: pmod!(0.28, 0.0, 0.0, 0.0, 0.9, 0.0, 0.18, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BlinkDash,
                rarity: PowerupRarity::Uncommon,
                base_name: "Blood-Step Blink",
                power_hint: "[E/RMB] Crimson phase-dash with i-frames",
                light_hint: "Arrival flash clears bullets in ruby light",
                mods: pmod!(0.12, 0.0, 0.08, 0.0, 0.6, 0.0, 0.15, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SolarCrown,
                rarity: PowerupRarity::VeryRare,
                base_name: "Blood-Moon Crown",
                power_hint: "Massive carnage aura + huge lantern expansion",
                light_hint: "VERY RARE: Enlarges crimson light circle +3.5m",
                mods: pmod!(0.25, 0.08, 0.0, 0.0, 2.2, 0.04, 0.22, 1),
            },
            TemplateDef {
                archetype: PowerupKind::VitalityHeart,
                rarity: PowerupRarity::Common,
                base_name: "Blood-Vessel Heart",
                power_hint: "+2 Max HP, instant crimson heal & passive HP regen",
                light_hint: "Warm ruby heartbeat widens lantern light",
                mods: dmod!(2, 2, 0, 0, 0.0, 0.055, 0.7, 0.08),
            },
            TemplateDef {
                archetype: PowerupKind::IronCarapace,
                rarity: PowerupRarity::Common,
                base_name: "Crimson Bulwark",
                power_hint: "+1 Max HP, +2 Shields & defensive impact shockwave",
                light_hint: "Glowing scarlet ward ring around survivor",
                mods: dmod!(1, 1, 2, 1, 0.05, 0.0, 0.6, 0.10),
            },
        ],
        RainbowColor::Orange => [
            TemplateDef {
                archetype: PowerupKind::SolarSplit,
                rarity: PowerupRarity::Common,
                base_name: "Solar Splitter",
                power_hint: "+1 Wide split-shot fan & knockback",
                light_hint: "Wider warm amber lantern circle",
                mods: pmod!(0.10, 0.04, 0.0, 0.0, 1.1, 0.0, 0.08, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HellfireNapalm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Cinder Napalm Flask",
                power_hint: "Roaring ground fire pools roast dungeon hordes",
                light_hint: "Bright flickering bonfire pools",
                mods: pmod!(0.16, 0.0, 0.0, 0.0, 0.9, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EmberNova,
                rarity: PowerupRarity::Uncommon,
                base_name: "Pyre Ring Nova",
                power_hint: "360 deg flaming shockwave erupts every 3s",
                light_hint: "Radiant ember burst lights whole room",
                mods: pmod!(0.14, 0.0, 0.0, 0.0, 1.0, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SlipstreamWake,
                rarity: PowerupRarity::Uncommon,
                base_name: "Torch-Runner Boots",
                power_hint: "+14% speed & blazing fire wake behind steps",
                light_hint: "Trail of burning torchlight across stone",
                mods: pmod!(0.08, 0.0, 0.12, 0.0, 0.8, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BuckshotChoke,
                rarity: PowerupRarity::Uncommon,
                base_name: "Dragonbreath Choke",
                power_hint: "Incendiary shotgun spreads every 3rd volley",
                light_hint: "Wide roaring flame cone",
                mods: pmod!(0.18, 0.05, 0.0, 0.0, 0.7, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SawVolley,
                rarity: PowerupRarity::Uncommon,
                base_name: "Molten Buzzsaw",
                power_hint: "White-hot ricocheting fire sawblades",
                light_hint: "Gleaming orange spark trails",
                mods: pmod!(0.15, 0.0, 0.0, 0.0, 0.7, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Flare-Seeker Rockets",
                power_hint: "Twisting incendiary micro-missiles hunt packs",
                light_hint: "Amber flare plumes illuminate corners",
                mods: pmod!(0.12, 0.0, 0.0, 1.8, 0.8, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HollowPoint,
                rarity: PowerupRarity::Common,
                base_name: "Thermite Slugs",
                power_hint: "High-velocity burning hollow-point rounds",
                light_hint: "Warm molten hit flares",
                mods: pmod!(0.20, 0.0, 0.0, 0.0, 0.6, 0.0, 0.08, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Lantern Wisp Drone",
                power_hint: "Autonomous fiery drone scouts & scorches foes",
                light_hint: "Floating warm torchlight spotlight",
                mods: pmod!(0.10, 0.05, 0.0, 1.0, 1.0, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SolarCrown,
                rarity: PowerupRarity::VeryRare,
                base_name: "Hearth-King Halo",
                power_hint: "+20% damage + massive warm torch ring",
                light_hint: "VERY RARE: Expands lantern circle +3.6m!",
                mods: pmod!(0.20, 0.06, 0.04, 0.0, 2.5, 0.05, 0.20, 1),
            },
            TemplateDef {
                archetype: PowerupKind::IronCarapace,
                rarity: PowerupRarity::Common,
                base_name: "Forged Iron Carapace",
                power_hint: "+2 Max HP, +1 Shield & extended post-hit i-frames",
                light_hint: "Bright amber armor ward outlines player",
                mods: dmod!(2, 2, 1, 1, 0.04, 0.0, 0.7, 0.08),
            },
            TemplateDef {
                archetype: PowerupKind::AegisBastion,
                rarity: PowerupRarity::Common,
                base_name: "Hearth-Ward Aegis",
                power_hint: "+2 Max Shield Cap, +2 Shields & auto-recharging barrier",
                light_hint: "Warm orange-gold protective halo",
                mods: dmod!(0, 0, 2, 2, 0.085, 0.0, 0.8, 0.10),
            },
        ],
        RainbowColor::Yellow => [
            TemplateDef {
                archetype: PowerupKind::ArcHaste,
                rarity: PowerupRarity::Common,
                base_name: "Voltaic Overclock",
                power_hint: "+24% fire rate & crackling chain lightning",
                light_hint: "Brighter golden lantern intensity",
                mods: pmod!(0.06, 0.16, 0.0, 0.0, 0.5, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::GatlingBarrel,
                rarity: PowerupRarity::Uncommon,
                base_name: "Gilded Minigun",
                power_hint: "Blistering rotary fire rate & twin streams",
                light_hint: "Strobe gold muzzle flash lights corridor",
                mods: pmod!(0.08, 0.22, 0.0, 0.0, 0.6, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Tesla Scout Drone",
                power_hint: "Autonomous lightning drone zaps nearby zombies",
                light_hint: "Electric yellow spotlight roams dungeon",
                mods: pmod!(0.10, 0.10, 0.0, 1.2, 0.7, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EmberNova,
                rarity: PowerupRarity::Uncommon,
                base_name: "Sunflare Discharge",
                power_hint: "Periodic golden radial shockwave bursts",
                light_hint: "Dazzling gold flash pierces shadows",
                mods: pmod!(0.14, 0.08, 0.0, 0.0, 1.1, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::PhantomStride,
                rarity: PowerupRarity::Common,
                base_name: "Quicksilver Greaves",
                power_hint: "+16% dash-speed & crackling footstep sparks",
                light_hint: "Golden speed afterimages",
                mods: pmod!(0.0, 0.08, 0.15, 0.0, 0.5, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::RailSlug,
                rarity: PowerupRarity::VeryRare,
                base_name: "Thunderbolt Rail",
                power_hint: "Hypersonic piercing lightning rail-bolt",
                light_hint: "Blinding golden beam lights whole hall",
                mods: pmod!(0.24, 0.10, 0.0, 0.0, 0.9, 0.0, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::TargetLock,
                rarity: PowerupRarity::Uncommon,
                base_name: "Sun-Sight Telemetry",
                power_hint: "Smart homing crits + golden weakpoint lock",
                light_hint: "Luminous targeting beam",
                mods: pmod!(0.16, 0.08, 0.0, 2.2, 0.6, 0.04, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Hornet Arc-Missiles",
                power_hint: "Swarm of rapid homing electric darts",
                light_hint: "Streaking golden lightning trails",
                mods: pmod!(0.12, 0.08, 0.0, 2.0, 0.6, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SolarCrown,
                rarity: PowerupRarity::VeryRare,
                base_name: "Sovereign Sun-Crown",
                power_hint: "+18% all damage + blazing golden aura",
                light_hint: "VERY RARE: Massive +3.8m light circle!",
                mods: pmod!(0.18, 0.08, 0.04, 0.0, 2.8, 0.06, 0.22, 1),
            },
            TemplateDef {
                archetype: PowerupKind::Dawnbreaker,
                rarity: PowerupRarity::MythicLight,
                base_name: "Dawnbreaker Relic",
                power_hint: "+22% damage, +1 Shield & eternal dawn pulse",
                light_hint: "MYTHIC RARE: Permanently brightens ENTIRE map!",
                mods: pmod!(0.22, 0.10, 0.05, 0.0, 2.2, 0.16, 0.30, 1),
            },
            TemplateDef {
                archetype: PowerupKind::AegisBastion,
                rarity: PowerupRarity::Common,
                base_name: "Capacitor Barrier",
                power_hint: "+2 Max Shield Cap, +2 Shields & fast shield recharge",
                light_hint: "Crackling golden energy barrier ring",
                mods: dmod!(0, 0, 2, 2, 0.095, 0.0, 0.8, 0.10),
            },
            TemplateDef {
                archetype: PowerupKind::VitalityHeart,
                rarity: PowerupRarity::Common,
                base_name: "Sun-Blood Elixir",
                power_hint: "+2 Max HP, instant heal & bright golden life regen",
                light_hint: "Warm sunlit vitality glow",
                mods: dmod!(2, 2, 1, 0, 0.0, 0.06, 0.7, 0.08),
            },
        ],
        RainbowColor::Green => [
            TemplateDef {
                archetype: PowerupKind::VenomPierce,
                rarity: PowerupRarity::Common,
                base_name: "Blighted Piercer",
                power_hint: "Shots skewer multiple zombies in mossy halls",
                light_hint: "Bioluminescent emerald spore trails",
                mods: pmod!(0.12, 0.04, 0.0, 0.0, 0.5, 0.02, 0.08, 0),
            },
            TemplateDef {
                archetype: PowerupKind::TargetLock,
                rarity: PowerupRarity::Uncommon,
                base_name: "Emerald Smart-Optic",
                power_hint: "+24% weakpoint crit + emerald laser sight",
                light_hint: "Glowing green laser tracks nearest threat",
                mods: pmod!(0.18, 0.06, 0.0, 2.6, 0.6, 0.05, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Spore-Hound Missiles",
                power_hint: "Homing venom micro-missiles curve around walls",
                light_hint: "Glowing emerald mist wakes",
                mods: pmod!(0.14, 0.0, 0.0, 2.4, 0.5, 0.02, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::PhantomStride,
                rarity: PowerupRarity::Common,
                base_name: "Vine-Step Boots",
                power_hint: "+16% nimble weaving speed around dungeon pillars",
                light_hint: "Emerald firefly trail as you sprint",
                mods: pmod!(0.0, 0.04, 0.16, 0.0, 0.6, 0.02, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Moss-Wisp Sentinel",
                power_hint: "Autonomous forest-light drone hunts flanking foes",
                light_hint: "Soft emerald beacon illuminates stonework",
                mods: pmod!(0.10, 0.06, 0.0, 1.5, 0.7, 0.03, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BuckshotChoke,
                rarity: PowerupRarity::Uncommon,
                base_name: "Briar-Thorn Choke",
                power_hint: "Every 3rd shot blasts piercing briar buckshot",
                light_hint: "Spore-green muzzle flash",
                mods: pmod!(0.16, 0.06, 0.0, 0.0, 0.6, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BloodScythe,
                rarity: PowerupRarity::Uncommon,
                base_name: "Venom-Edge Sickles",
                power_hint: "Orbiting emerald blades slice & bleed packs",
                light_hint: "Glowing jade blade rings",
                mods: pmod!(0.14, 0.0, 0.05, 0.0, 0.6, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HollowPoint,
                rarity: PowerupRarity::Common,
                base_name: "Acid-Core Rounds",
                power_hint: "Corrosive high-velocity firearm slugs",
                light_hint: "Luminous green impact bursts",
                mods: pmod!(0.20, 0.04, 0.0, 0.0, 0.4, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SlipstreamWake,
                rarity: PowerupRarity::Uncommon,
                base_name: "Wildfire Vine-Trail",
                power_hint: "+12% sprint speed & burning spore wake",
                light_hint: "Glowing path illuminates pursuing packs",
                mods: pmod!(0.10, 0.0, 0.14, 0.0, 0.8, 0.02, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::Dawnbreaker,
                rarity: PowerupRarity::VeryRare,
                base_name: "Verdant Canopy Glow",
                power_hint: "+1 Shield & bioluminescent map illumination",
                light_hint: "VERY RARE: Lifts dungeon darkness map-wide!",
                mods: pmod!(0.16, 0.06, 0.08, 0.0, 1.8, 0.14, 0.22, 1),
            },
            TemplateDef {
                archetype: PowerupKind::VitalityHeart,
                rarity: PowerupRarity::Common,
                base_name: "Verdant Life-Heart",
                power_hint: "+3 Max HP, full vitality burst & fast HP regeneration",
                light_hint: "Luminous emerald life-glow widens circle",
                mods: dmod!(3, 3, 0, 0, 0.0, 0.075, 0.8, 0.08),
            },
            TemplateDef {
                archetype: PowerupKind::IronCarapace,
                rarity: PowerupRarity::Common,
                base_name: "Moss-Plate Shell",
                power_hint: "+1 Max HP, +2 Shields & thorn bullet-clearing pulse",
                light_hint: "Bioluminescent jade barrier ring",
                mods: dmod!(1, 1, 2, 1, 0.06, 0.0, 0.6, 0.10),
            },
        ],
        RainbowColor::Blue => [
            TemplateDef {
                archetype: PowerupKind::GlacialBounce,
                rarity: PowerupRarity::Common,
                base_name: "Cryo Ricochet",
                power_hint: "Shots bounce off stone walls & chill zombies",
                light_hint: "Wider cool sapphire lantern glow",
                mods: pmod!(0.10, 0.0, 0.0, 0.0, 0.9, 0.0, 0.08, 0),
            },
            TemplateDef {
                archetype: PowerupKind::RailSlug,
                rarity: PowerupRarity::Uncommon,
                base_name: "Glacier Rail-Cannon",
                power_hint: "Hypersonic 6-pierce cryo railgun bolt",
                light_hint: "Blinding ice-blue beam lights entire hall",
                mods: pmod!(0.24, 0.04, 0.0, 0.0, 0.9, 0.0, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Frostbite Seekers",
                power_hint: "Chilling homing micro-missiles lock onto elites",
                light_hint: "Streaking sapphire exhaust trails",
                mods: pmod!(0.14, 0.0, 0.0, 2.5, 0.7, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Aegis Frost-Drone",
                power_hint: "Autonomous cobalt drone flanks & slows hordes",
                light_hint: "Bright cyan scouting spotlight",
                mods: pmod!(0.10, 0.08, 0.0, 1.5, 0.8, 0.0, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::PhantomStride,
                rarity: PowerupRarity::Common,
                base_name: "Frost-Skate Stride",
                power_hint: "+16% glide speed & crystalline afterimages",
                light_hint: "Shimmering ice-blue speed trail",
                mods: pmod!(0.0, 0.05, 0.17, 0.0, 0.7, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::GatlingBarrel,
                rarity: PowerupRarity::Uncommon,
                base_name: "Cryo-Cooled Rotary",
                power_hint: "+30% liquid-cooled fire rate & twin streams",
                light_hint: "Cool blue high-cadence tracer flares",
                mods: pmod!(0.08, 0.22, 0.0, 0.0, 0.6, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SawVolley,
                rarity: PowerupRarity::Uncommon,
                base_name: "Rime-Tooth Sawblade",
                power_hint: "Ricocheting frost sawblades bank off pillars",
                light_hint: "Sapphire spark arcs in darkness",
                mods: pmod!(0.16, 0.0, 0.0, 0.0, 0.7, 0.0, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::TargetLock,
                rarity: PowerupRarity::Uncommon,
                base_name: "Cobalt Ballistics",
                power_hint: "Precision homing crits + chill lock-on",
                light_hint: "Crisp blue optics shimmer",
                mods: pmod!(0.18, 0.06, 0.0, 2.4, 0.7, 0.03, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BlinkDash,
                rarity: PowerupRarity::Uncommon,
                base_name: "Flash-Freeze Blink",
                power_hint: "[E/RMB] Instant phase-dash clearing bullets",
                light_hint: "Sapphire shockwave illuminates arrival",
                mods: pmod!(0.08, 0.0, 0.10, 0.0, 0.8, 0.0, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SolarCrown,
                rarity: PowerupRarity::VeryRare,
                base_name: "Sapphire Moon-Halo",
                power_hint: "+1 Shield & massive wide sapphire illumination",
                light_hint: "VERY RARE: Enlarges cool light ring +3.4m!",
                mods: pmod!(0.16, 0.06, 0.06, 0.0, 2.4, 0.06, 0.22, 1),
            },
            TemplateDef {
                archetype: PowerupKind::AegisBastion,
                rarity: PowerupRarity::Common,
                base_name: "Glacial Aegis Bastion",
                power_hint: "+2 Max Shield Cap, +3 Shields & rapid auto-recharge",
                light_hint: "Radiant cyan-blue shield shell glows clearly",
                mods: dmod!(0, 0, 3, 2, 0.10, 0.0, 0.9, 0.10),
            },
            TemplateDef {
                archetype: PowerupKind::IronCarapace,
                rarity: PowerupRarity::Common,
                base_name: "Frost-Plate Cuirass",
                power_hint: "+2 Max HP, +1 Shield & longer icy invulnerability",
                light_hint: "Crisp sapphire armor aura",
                mods: dmod!(2, 2, 1, 1, 0.04, 0.0, 0.7, 0.08),
            },
        ],
        RainbowColor::Indigo => [
            TemplateDef {
                archetype: PowerupKind::AstralOrbit,
                rarity: PowerupRarity::Common,
                base_name: "Astral Shield-Orbs",
                power_hint: "Orbiting indigo guards block enemy bullets",
                light_hint: "Night-sight halo reveals outer shadows",
                mods: pmod!(0.10, 0.0, 0.0, 0.0, 0.6, 0.06, 0.10, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Starlight Hunter-Drone",
                power_hint: "Autonomous astral drone sweeps distant rooms",
                light_hint: "Deep indigo scouting lantern",
                mods: pmod!(0.12, 0.08, 0.0, 1.8, 0.8, 0.05, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::RailSlug,
                rarity: PowerupRarity::Uncommon,
                base_name: "Star-Lance Railgun",
                power_hint: "Piercing astral rail-beam skewers boss & pack",
                light_hint: "Brilliant indigo lance splits the dark",
                mods: pmod!(0.24, 0.0, 0.0, 0.0, 0.9, 0.05, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::TargetLock,
                rarity: PowerupRarity::Uncommon,
                base_name: "Astral Clairvoyance",
                power_hint: "Homing crits + deep shadow vision",
                light_hint: "Illuminates hidden dungeon corners",
                mods: pmod!(0.18, 0.06, 0.0, 2.8, 0.7, 0.08, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Comet Seeker-Array",
                power_hint: "Homing star-missiles bank smoothly past stone",
                light_hint: "Indigo comet wakes glow vividly",
                mods: pmod!(0.14, 0.04, 0.0, 2.6, 0.7, 0.04, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::HollowPoint,
                rarity: PowerupRarity::Common,
                base_name: "Starforged Slugs",
                power_hint: "Heavy boss-slaying indigo magnum rounds",
                light_hint: "Luminous starlight impacts",
                mods: pmod!(0.22, 0.04, 0.0, 0.0, 0.5, 0.04, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::PhantomStride,
                rarity: PowerupRarity::Common,
                base_name: "Moonwalk Greaves",
                power_hint: "+15% speed & wide night-sight clarity",
                light_hint: "Astral shimmer trails",
                mods: pmod!(0.0, 0.05, 0.15, 0.0, 0.6, 0.06, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::GatlingBarrel,
                rarity: PowerupRarity::Uncommon,
                base_name: "Pulsar Rotary Barrel",
                power_hint: "Rapid astral streams mow down elite waves",
                light_hint: "Pulsing indigo lantern glow",
                mods: pmod!(0.10, 0.20, 0.0, 0.0, 0.6, 0.05, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SolarCrown,
                rarity: PowerupRarity::VeryRare,
                base_name: "Astral Eclipse Crown",
                power_hint: "+20% boss damage + vast indigo sight ring",
                light_hint: "VERY RARE: +3.4m circle & +10% night-sight!",
                mods: pmod!(0.20, 0.06, 0.04, 0.0, 2.4, 0.10, 0.24, 1),
            },
            TemplateDef {
                archetype: PowerupKind::Dawnbreaker,
                rarity: PowerupRarity::MythicLight,
                base_name: "Star-Dawn Lantern",
                power_hint: "+1 Shield & celestial map-wide vision",
                light_hint: "MYTHIC RARE: Permanently illuminates ENTIRE map!",
                mods: pmod!(0.20, 0.08, 0.06, 0.0, 2.0, 0.18, 0.28, 1),
            },
            TemplateDef {
                archetype: PowerupKind::AegisBastion,
                rarity: PowerupRarity::Common,
                base_name: "Astral Ward-Barrier",
                power_hint: "+2 Max Shield Cap, +2 Shields & recharging star-ward",
                light_hint: "Deep indigo barrier reveals nearby threats",
                mods: dmod!(0, 0, 2, 2, 0.09, 0.0, 0.8, 0.12),
            },
            TemplateDef {
                archetype: PowerupKind::VitalityHeart,
                rarity: PowerupRarity::Common,
                base_name: "Starlight Lifeblood",
                power_hint: "+2 Max HP, instant +2 heal & steady astral regen",
                light_hint: "Soft indigo vitality glow",
                mods: dmod!(2, 2, 0, 0, 0.0, 0.06, 0.7, 0.10),
            },
        ],
        RainbowColor::Violet => [
            TemplateDef {
                archetype: PowerupKind::VoidSiphon,
                rarity: PowerupRarity::Common,
                base_name: "Vampiric Void-Heart",
                power_hint: "Kills charge healing bullet-clearing Nova",
                light_hint: "Kills & grazes surge violet lantern light",
                mods: pmod!(0.10, 0.04, 0.0, 1.4, 0.6, 0.02, 0.12, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BlinkDash,
                rarity: PowerupRarity::Uncommon,
                base_name: "Phase-Shift Blink",
                power_hint: "[E/RMB] Teleport through bullet curtains + i-frames",
                light_hint: "Violent ultraviolet arrival burst",
                mods: pmod!(0.10, 0.0, 0.10, 0.0, 0.7, 0.03, 0.18, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BloodScythe,
                rarity: PowerupRarity::Uncommon,
                base_name: "Umbral Reap-Scythes",
                power_hint: "Wide violet-crimson scythes cleave & bleed",
                light_hint: "Luminous purple blade trails",
                mods: pmod!(0.16, 0.0, 0.05, 0.0, 0.6, 0.02, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SeekerSwarm,
                rarity: PowerupRarity::Uncommon,
                base_name: "Wraith-Bolt Swarm",
                power_hint: "Spectral homing missiles curve around pillars",
                light_hint: "Ultraviolet spirit plumes",
                mods: pmod!(0.14, 0.0, 0.0, 2.8, 0.6, 0.02, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::TargetLock,
                rarity: PowerupRarity::Uncommon,
                base_name: "Void-Eye Reticle",
                power_hint: "Homing weakpoint crits + multiplier surge",
                light_hint: "UV targeting beam pierces fog",
                mods: pmod!(0.18, 0.06, 0.0, 2.6, 0.6, 0.04, 0.18, 0),
            },
            TemplateDef {
                archetype: PowerupKind::PhantomStride,
                rarity: PowerupRarity::Common,
                base_name: "Wraith-Step Cloak",
                power_hint: "+16% spectral speed & ultraviolet afterimages",
                light_hint: "Glowing violet wake",
                mods: pmod!(0.04, 0.05, 0.16, 0.0, 0.6, 0.03, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::BuckshotChoke,
                rarity: PowerupRarity::Uncommon,
                base_name: "Rift-Blast Shotgun",
                power_hint: "Every 3rd volley blasts wide void buckshot",
                light_hint: "Ultraviolet muzzle flash",
                mods: pmod!(0.18, 0.06, 0.0, 0.8, 0.7, 0.0, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::EchoDrones,
                rarity: PowerupRarity::Uncommon,
                base_name: "Umbral Familiar Drone",
                power_hint: "Autonomous void drone stalks distant targets",
                light_hint: "Hovering violet orb light",
                mods: pmod!(0.12, 0.08, 0.0, 1.8, 0.8, 0.03, 0.14, 0),
            },
            TemplateDef {
                archetype: PowerupKind::SlipstreamWake,
                rarity: PowerupRarity::Uncommon,
                base_name: "Nether-Burner Wake",
                power_hint: "+14% speed & blazing violet-flame footprints",
                light_hint: "Lit fire trail torches pursuers",
                mods: pmod!(0.12, 0.0, 0.14, 0.0, 0.8, 0.02, 0.16, 0),
            },
            TemplateDef {
                archetype: PowerupKind::Dawnbreaker,
                rarity: PowerupRarity::MythicLight,
                base_name: "Amethyst Dawn-Prism",
                power_hint: "+1 Shield, +22% dmg & +30% multiplier scaling",
                light_hint: "MYTHIC RARE: Brightens the ENTIRE dungeon map!",
                mods: pmod!(0.22, 0.08, 0.06, 1.5, 2.2, 0.16, 0.30, 1),
            },
            TemplateDef {
                archetype: PowerupKind::AegisBastion,
                rarity: PowerupRarity::Common,
                base_name: "Soul-Barrier Mantle",
                power_hint: "+2 Max Shield Cap, +2 Shields & ultraviolet recharge",
                light_hint: "Luminous violet ward ring around player",
                mods: dmod!(0, 0, 2, 2, 0.09, 0.0, 0.8, 0.12),
            },
            TemplateDef {
                archetype: PowerupKind::VitalityHeart,
                rarity: PowerupRarity::Common,
                base_name: "Undying Heart-Relic",
                power_hint: "+2 Max HP, +2 heal, +1 Shield & passive regen",
                light_hint: "Pulsing amethyst heartlight",
                mods: dmod!(2, 2, 1, 1, 0.04, 0.06, 0.7, 0.10),
            },
        ],
    }
}

/// 3 distinct named dungeon-relic tiers per template (`3 × 10 = 30` unique powerups per color).
const TIER_PREFIXES: [(&str, f32, f32); 3] = [
    ("Crypt", 1.0, 0.0),
    ("Runed", 1.25, 0.06),
    ("Ancient", 1.55, 0.14),
];

/// Returns the deterministic `CatalogPowerup` for global catalog `id` (`0..252`).
#[must_use]
pub fn catalog_powerup(id: u16) -> CatalogPowerup {
    let idx = (usize::from(id)) % CATALOG_COUNT;
    let color_idx = idx / POWERUPS_PER_COLOR;
    let within = idx % POWERUPS_PER_COLOR;
    let tpl_idx = within / 3;
    let tier_idx = within % 3;

    let color = RainbowColor::ALL[color_idx];
    let templates = color_templates(color);
    let tpl = &templates[tpl_idx];
    let (tier_prefix, stat_scale, mult_bonus) = TIER_PREFIXES[tier_idx];

    let rarity = match (tpl.rarity, tier_idx) {
        (PowerupRarity::MythicLight, _) => PowerupRarity::MythicLight,
        (PowerupRarity::VeryRare, 2) => PowerupRarity::MythicLight,
        (PowerupRarity::VeryRare, _) => PowerupRarity::VeryRare,
        (PowerupRarity::Uncommon, 2) => PowerupRarity::VeryRare,
        (PowerupRarity::Common, 2) => PowerupRarity::Uncommon,
        (r, _) => r,
    };

    let tier_hp_bonus = if tpl.mods.bonus_max_hp > 0 && tier_idx == 2 {
        1
    } else {
        0
    };
    let tier_sh_bonus = if tpl.mods.bonus_max_shield > 0 && tier_idx == 2 {
        1
    } else {
        0
    };
    let mods = PowerMod {
        damage_pct: tpl.mods.damage_pct * stat_scale,
        fire_rate_pct: tpl.mods.fire_rate_pct * stat_scale,
        move_speed_pct: tpl.mods.move_speed_pct * stat_scale,
        homing_bonus: tpl.mods.homing_bonus * stat_scale,
        light_radius_bonus: tpl.mods.light_radius_bonus * stat_scale,
        night_sight_bonus: tpl.mods.night_sight_bonus * stat_scale,
        mult_gain_pct: tpl.mods.mult_gain_pct * stat_scale + mult_bonus,
        bonus_shield: tpl.mods.bonus_shield + tier_sh_bonus,
        bonus_max_shield: tpl.mods.bonus_max_shield + tier_sh_bonus,
        bonus_max_hp: tpl.mods.bonus_max_hp + tier_hp_bonus,
        bonus_heal: tpl.mods.bonus_heal + tier_hp_bonus,
        shield_regen_rate: tpl.mods.shield_regen_rate * stat_scale,
        hp_regen_rate: tpl.mods.hp_regen_rate * stat_scale,
    };

    let name = format!("{tier_prefix} {}", tpl.base_name);
    let mut perks = Vec::new();
    if mods.damage_pct > 0.01 {
        perks.push(format!("+{:.0}% DMG", mods.damage_pct * 100.0));
    }
    if mods.fire_rate_pct > 0.01 {
        perks.push(format!("+{:.0}% ROF", mods.fire_rate_pct * 100.0));
    }
    if mods.move_speed_pct > 0.01 {
        perks.push(format!("+{:.0}% SPD", mods.move_speed_pct * 100.0));
    }
    if mods.bonus_max_hp > 0 {
        perks.push(format!("+{} MAX HP", mods.bonus_max_hp));
    }
    if mods.bonus_shield > 0 {
        perks.push(format!("+{} SHIELD", mods.bonus_shield));
    }
    if mods.shield_regen_rate > 0.01 {
        perks.push("SHIELD REGEN".to_string());
    }
    if mods.hp_regen_rate > 0.01 {
        perks.push("HP REGEN".to_string());
    }
    if mods.mult_gain_pct > 0.01 {
        perks.push(format!("+{:.0}% MULT", mods.mult_gain_pct * 100.0));
    }
    let power_line = if perks.is_empty() {
        tpl.power_hint.to_string()
    } else {
        format!("{} ({})", tpl.power_hint, perks.join(" | "))
    };

    CatalogPowerup {
        id: idx as u16,
        color,
        archetype: tpl.archetype,
        rarity,
        name,
        power_line,
        light_line: tpl.light_hint.to_string(),
        mods,
    }
}

/// Rolls one of the 30 distinct powerups belonging to `color`, weighted so rarer relic tiers
/// feel special while keeping huge variety across runs.
#[must_use]
pub fn roll_catalog_powerup_for_color(rng: &mut Rng, color: RainbowColor) -> CatalogPowerup {
    let base_id = color.index() * POWERUPS_PER_COLOR;
    // Weight the 30 candidates by rarity (Common=14, Uncommon=9, VeryRare=4, MythicLight=2).
    let mut weights = [0u32; POWERUPS_PER_COLOR];
    let mut total = 0u32;
    for (offset, slot) in weights.iter_mut().enumerate() {
        let p = catalog_powerup((base_id + offset) as u16);
        let w = match p.rarity {
            PowerupRarity::Common => 14,
            PowerupRarity::Uncommon => 9,
            PowerupRarity::VeryRare => 4,
            PowerupRarity::MythicLight => 2,
        };
        *slot = w;
        total += w;
    }
    let mut pick = (rng.next_u64() as u32) % total.max(1);
    for (offset, &w) in weights.iter().enumerate() {
        if pick < w {
            return catalog_powerup((base_id + offset) as u16);
        }
        pick -= w;
    }
    catalog_powerup(base_id as u16)
}
