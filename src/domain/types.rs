//! Core value types, rainbow spectrum, biomes, identifiers, math primitives, and deterministic RNG.

use std::fmt;

/// 2D floating-point vector in logical arena coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    #[must_use]
    pub fn len_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[must_use]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }

    #[must_use]
    pub fn dist_sq(self, other: Self) -> f32 {
        (self - other).len_sq()
    }

    #[must_use]
    pub fn normalized(self) -> Self {
        let length = self.len();
        if length <= 1e-6 {
            Self::ZERO
        } else {
            Self::new(self.x / length, self.y / length)
        }
    }

    #[must_use]
    pub fn from_angle(radians: f32) -> Self {
        Self::new(radians.cos(), radians.sin())
    }

    #[must_use]
    pub fn angle(self) -> f32 {
        self.y.atan2(self.x)
    }
}

impl std::ops::Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl std::ops::Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// Deterministic `xorshift64*` PRNG so every simulation run and test is 100% reproducible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng {
    state: u64,
}

impl Rng {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        let non_zero = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state: non_zero }
    }

    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns a float uniformly distributed in `[0.0, 1.0)`.
    #[must_use]
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) / ((1u32 << 24) as f32)
    }

    /// Returns a float uniformly distributed in `[min, max)`. If `min >= max`, returns `min`.
    #[must_use]
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        if min >= max {
            return min;
        }
        min + self.next_f32() * (max - min)
    }

    /// Returns a `usize` in `0..upper`. Returns `0` if `upper == 0`.
    #[must_use]
    pub fn gen_index(&mut self, upper: usize) -> usize {
        if upper == 0 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    /// Returns `true` with probability `chance` clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn chance(&mut self, chance: f32) -> bool {
        if chance <= 0.0 {
            return false;
        }
        if chance >= 1.0 {
            return true;
        }
        self.next_f32() < chance
    }

    /// Raw internal PRNG state for lossless mid-run save serialization.
    #[must_use]
    pub const fn raw_state(&self) -> u64 {
        self.state
    }

    /// Restores PRNG from a saved internal state (non-zero guarded).
    #[must_use]
    pub const fn from_raw_state(raw: u64) -> Self {
        Self::new(raw)
    }
}

/// Converts a user-entered seed string (numeric or text phrase) into a deterministic `u64` seed.
#[must_use]
pub fn parse_or_hash_seed(input: &str) -> u64 {
    let trimmed = input.trim();
    if let Ok(num) = trimmed.parse::<u64>() {
        return num;
    }
    // 64-bit FNV-1a deterministic hash for word/phrase seeds.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in trimmed.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// All 7 colors of the rainbow (ROYGBIV), governing ammo effects, light color, zombie affinities,
/// and environment reactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RainbowColor {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Indigo,
    Violet,
}

impl RainbowColor {
    pub const ALL: [Self; 7] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Indigo,
        Self::Violet,
    ];

    #[must_use]
    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Red => [255, 56, 76],
            Self::Orange => [255, 146, 38],
            Self::Yellow => [255, 230, 56],
            Self::Green => [68, 232, 112],
            Self::Blue => [56, 178, 255],
            Self::Indigo => [118, 96, 255],
            Self::Violet => [214, 86, 255],
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Red => 0,
            Self::Orange => 1,
            Self::Yellow => 2,
            Self::Green => 3,
            Self::Blue => 4,
            Self::Indigo => 5,
            Self::Violet => 6,
        }
    }

    #[must_use]
    pub const fn short_tag(self) -> &'static str {
        match self {
            Self::Red => "RED",
            Self::Orange => "ORG",
            Self::Yellow => "YEL",
            Self::Green => "GRN",
            Self::Blue => "BLU",
            Self::Indigo => "IND",
            Self::Violet => "VIO",
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Indigo => "Indigo",
            Self::Violet => "Violet",
        }
    }
}

/// Playable environments that react dynamically to rainbow pickups and colored ammo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiomeKind {
    OvergrownGraveyard,
    FloodedCatacombs,
    AshenBog,
    CrystalOssuary,
}

impl BiomeKind {
    pub const ALL: [Self; 4] = [
        Self::OvergrownGraveyard,
        Self::FloodedCatacombs,
        Self::AshenBog,
        Self::CrystalOssuary,
    ];

    #[must_use]
    pub const fn for_wave(wave: u32, start_index: usize) -> Self {
        let idx = (start_index + (wave.saturating_sub(1) as usize)) % Self::ALL.len();
        Self::ALL[idx]
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OvergrownGraveyard => "Overgrown Graveyard",
            Self::FloodedCatacombs => "Flooded Catacombs",
            Self::AshenBog => "Ashen Bog",
            Self::CrystalOssuary => "Crystal Ossuary",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::OvergrownGraveyard => "graveyard",
            Self::FloodedCatacombs => "catacombs",
            Self::AshenBog => "ashen_bog",
            Self::CrystalOssuary => "ossuary",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "graveyard" => Some(Self::OvergrownGraveyard),
            "catacombs" => Some(Self::FloodedCatacombs),
            "ashen_bog" => Some(Self::AshenBog),
            "ossuary" => Some(Self::CrystalOssuary),
            _ => None,
        }
    }
}

/// Playable survivor classes. Each class determines a default starting weapon and passive trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClassId {
    Ranger,
    Breacher,
    Pyro,
    Arcanist,
}

impl ClassId {
    pub const ALL: [Self; 4] = [Self::Ranger, Self::Breacher, Self::Pyro, Self::Arcanist];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Ranger => "ranger",
            Self::Breacher => "breacher",
            Self::Pyro => "pyro",
            Self::Arcanist => "arcanist",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "ranger" => Some(Self::Ranger),
            "breacher" => Some(Self::Breacher),
            "pyro" => Some(Self::Pyro),
            "arcanist" => Some(Self::Arcanist),
            _ => None,
        }
    }
}

/// Starting weapons. Locked to their matching class until Loadout Mixing challenges are cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponId {
    Carbine,
    Scattergun,
    CinderLance,
    VoltCoil,
    Sawblade,
}

impl WeaponId {
    pub const ALL: [Self; 5] = [
        Self::Carbine,
        Self::Scattergun,
        Self::CinderLance,
        Self::VoltCoil,
        Self::Sawblade,
    ];

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Carbine => "carbine",
            Self::Scattergun => "scattergun",
            Self::CinderLance => "cinder_lance",
            Self::VoltCoil => "volt_coil",
            Self::Sawblade => "sawblade",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "carbine" => Some(Self::Carbine),
            "scattergun" => Some(Self::Scattergun),
            "cinder_lance" => Some(Self::CinderLance),
            "volt_coil" => Some(Self::VoltCoil),
            "sawblade" => Some(Self::Sawblade),
            _ => None,
        }
    }
}

/// Powerup rarity tier controlling drop frequency and card frame presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerupRarity {
    Common,
    Uncommon,
    VeryRare,
    MythicLight,
}

impl PowerupRarity {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Common => "COMMON",
            Self::Uncommon => "UNCOMMON",
            Self::VeryRare => "VERY RARE",
            Self::MythicLight => "MYTHIC LIGHT",
        }
    }

    #[must_use]
    pub const fn frame_rgb(self) -> [u8; 3] {
        match self {
            Self::Common => [118, 168, 224],
            Self::Uncommon => [255, 118, 72],
            Self::VeryRare => [255, 212, 59],
            Self::MythicLight => [255, 248, 190],
        }
    }
}

/// Powerups dropped by killed zombies: 7 ROYGBIV Rainbow powers, Prismatic Medkit,
/// Blades & Blood, Fire & Inferno, Tracking & Drones, Movement & Dash, Firearms & Ballistics,
/// and Very Rare Light Relics (`24` distinct types).
/// Every drop is tracked on the Master Drop Sheet with inverse-frequency scarcity scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerupKind {
    /// RED: More Power (heavy damage + burn; cauterizes Bloaters; ignites Tar/Braziers).
    CrimsonPower,
    /// ORANGE: Wider Power (Split Shot fan) + Wider Light ring; ignites Braziers.
    SolarSplit,
    /// YELLOW: Faster Power (Overclock fire rate + chain arcs) + Brighter Light; electrifies Water.
    ArcHaste,
    /// GREEN: Piercing Power + Luminous Spore trails; blooms Moss slow-lanterns.
    VenomPierce,
    /// BLUE: Ricochet + Cryo Chill + Cool Wide Light; freezes Water into radiant ice.
    GlacialBounce,
    /// INDIGO: Orbital Guard + Night-Sight outer vision; supercharges Crystal Prisms.
    AstralOrbit,
    /// VIOLET: Vampiric Pulse + Homing + Graze/Kill Light Surge; awakens Void Runes.
    VoidSiphon,
    /// PRISMATIC WHITE: Instant +1 HP (or Shield) + Full-Spectrum Light Flash.
    PrismMedkit,
    /// BLADE/BLOOD: Whirling Blood Scythes orbit at wide reach, cleaving hordes & causing heavy bleed.
    BloodScythe,
    /// BLADE/BLOOD: Razor Saw Volley fires spinning ricocheting sawblades that spray fountains of blood.
    SawVolley,
    /// FIRE: Hellfire Napalm leaves blazing ground fire pools that roast zombies & light the dark.
    HellfireNapalm,
    /// FIRE: Inferno Nova erupts periodic flaming rings of embers & firebolts illuminating the screen.
    EmberNova,
    /// VERY RARE LIGHT RELIC: Solar Crown permanently expands the player's light circle dramatically.
    SolarCrown,
    /// MYTHIC RARE LIGHT RELIC: Dawnbreaker permanently brightens the entire map's ambient darkness.
    Dawnbreaker,
    /// TRACKING: Seeker Micro-Missiles launch twisting heat-seeking salvos with cyan light trails.
    SeekerSwarm,
    /// TRACKING: Smart-Lock Optics boost homing, weakpoint crit damage & project a glowing laser sight.
    TargetLock,
    /// TRACKING: Hunter-Seeker Drones autonomously chase distant zombies & zap them with light.
    EchoDrones,
    /// MOVEMENT: Phantom Stride boosts run speed & leaves luminous speed afterimages.
    PhantomStride,
    /// MOVEMENT: Phase Blink unlocks/upgrades `[E]` / Right-Click dash with i-frames & light shockwave.
    BlinkDash,
    /// MOVEMENT: Slipstream Afterburner charges kinetic speed & leaves blazing fiery wake behind you.
    SlipstreamWake,
    /// FIREARM: Hollow-Point Rounds boost ballistic impact damage, muzzle velocity & bloody kills.
    HollowPoint,
    /// FIREARM: Rotary Gatling Barrel boosts fire rate & sprays twin high-cadence tracer streams.
    GatlingBarrel,
    /// FIREARM: Trench Buckshot adds periodic wide shotgun blasts with blinding muzzle flash.
    BuckshotChoke,
    /// FIREARM: Hyper-Velocity Rail Slug fires piercing hypersonic rail bolts lighting up the dark.
    RailSlug,
    /// HEALTH: Vitality Heart grants +2 Max HP, instant heal, and steady passive HP regeneration.
    VitalityHeart,
    /// SHIELD: Aegis Bastion raises max shield cap (+2), grants +2 shields, and auto-recharges shield!
    AegisBastion,
    /// ARMOR: Iron Carapace grants +1 Max HP, +1 Shield, longer i-frames & shield-break blast!
    IronCarapace,
}

impl PowerupKind {
    pub const COUNT: usize = 27;

    /// The 7 core rainbow spectrum powerups (ROYGBIV).
    pub const STACKABLE: [Self; 7] = [
        Self::CrimsonPower,
        Self::SolarSplit,
        Self::ArcHaste,
        Self::VenomPierce,
        Self::GlacialBounce,
        Self::AstralOrbit,
        Self::VoidSiphon,
    ];

    /// All powerups eligible for starter loadout slots (excludes medkit & very rare light relics).
    pub const STARTER_ELIGIBLE: [Self; 24] = [
        Self::CrimsonPower,
        Self::SolarSplit,
        Self::ArcHaste,
        Self::VenomPierce,
        Self::GlacialBounce,
        Self::AstralOrbit,
        Self::VoidSiphon,
        Self::BloodScythe,
        Self::SawVolley,
        Self::HellfireNapalm,
        Self::EmberNova,
        Self::SeekerSwarm,
        Self::TargetLock,
        Self::EchoDrones,
        Self::PhantomStride,
        Self::BlinkDash,
        Self::SlipstreamWake,
        Self::HollowPoint,
        Self::GatlingBarrel,
        Self::BuckshotChoke,
        Self::RailSlug,
        Self::VitalityHeart,
        Self::AegisBastion,
        Self::IronCarapace,
    ];

    pub const ALL: [Self; 27] = [
        Self::CrimsonPower,
        Self::SolarSplit,
        Self::ArcHaste,
        Self::VenomPierce,
        Self::GlacialBounce,
        Self::AstralOrbit,
        Self::VoidSiphon,
        Self::PrismMedkit,
        Self::BloodScythe,
        Self::SawVolley,
        Self::HellfireNapalm,
        Self::EmberNova,
        Self::SolarCrown,
        Self::Dawnbreaker,
        Self::SeekerSwarm,
        Self::TargetLock,
        Self::EchoDrones,
        Self::PhantomStride,
        Self::BlinkDash,
        Self::SlipstreamWake,
        Self::HollowPoint,
        Self::GatlingBarrel,
        Self::BuckshotChoke,
        Self::RailSlug,
        Self::VitalityHeart,
        Self::AegisBastion,
        Self::IronCarapace,
    ];

    pub const MAX_STACK: u8 = 5;

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::CrimsonPower => 0,
            Self::SolarSplit => 1,
            Self::ArcHaste => 2,
            Self::VenomPierce => 3,
            Self::GlacialBounce => 4,
            Self::AstralOrbit => 5,
            Self::VoidSiphon => 6,
            Self::PrismMedkit => 7,
            Self::BloodScythe => 8,
            Self::SawVolley => 9,
            Self::HellfireNapalm => 10,
            Self::EmberNova => 11,
            Self::SolarCrown => 12,
            Self::Dawnbreaker => 13,
            Self::SeekerSwarm => 14,
            Self::TargetLock => 15,
            Self::EchoDrones => 16,
            Self::PhantomStride => 17,
            Self::BlinkDash => 18,
            Self::SlipstreamWake => 19,
            Self::HollowPoint => 20,
            Self::GatlingBarrel => 21,
            Self::BuckshotChoke => 22,
            Self::RailSlug => 23,
            Self::VitalityHeart => 24,
            Self::AegisBastion => 25,
            Self::IronCarapace => 26,
        }
    }

    #[must_use]
    pub const fn is_rare_light_relic(self) -> bool {
        matches!(self, Self::SolarCrown | Self::Dawnbreaker)
    }

    #[must_use]
    pub const fn is_blade(self) -> bool {
        matches!(self, Self::BloodScythe | Self::SawVolley)
    }

    #[must_use]
    pub const fn is_fire(self) -> bool {
        matches!(
            self,
            Self::HellfireNapalm | Self::EmberNova | Self::SlipstreamWake
        )
    }

    #[must_use]
    pub const fn is_tracking(self) -> bool {
        matches!(
            self,
            Self::SeekerSwarm | Self::TargetLock | Self::EchoDrones
        )
    }

    #[must_use]
    pub const fn is_movement(self) -> bool {
        matches!(
            self,
            Self::PhantomStride | Self::BlinkDash | Self::SlipstreamWake
        )
    }

    #[must_use]
    pub const fn is_firearm(self) -> bool {
        matches!(
            self,
            Self::HollowPoint | Self::GatlingBarrel | Self::BuckshotChoke | Self::RailSlug
        )
    }

    #[must_use]
    pub const fn is_defense(self) -> bool {
        matches!(
            self,
            Self::VitalityHeart | Self::AegisBastion | Self::IronCarapace
        )
    }

    #[must_use]
    pub const fn is_starter_eligible(self) -> bool {
        !matches!(
            self,
            Self::PrismMedkit | Self::SolarCrown | Self::Dawnbreaker
        )
    }

    #[must_use]
    pub const fn rainbow_color(self) -> Option<RainbowColor> {
        match self {
            Self::CrimsonPower | Self::BloodScythe | Self::HollowPoint => Some(RainbowColor::Red),
            Self::SolarSplit
            | Self::SawVolley
            | Self::HellfireNapalm
            | Self::SlipstreamWake
            | Self::BuckshotChoke
            | Self::IronCarapace => Some(RainbowColor::Orange),
            Self::ArcHaste | Self::EmberNova | Self::SolarCrown | Self::GatlingBarrel => {
                Some(RainbowColor::Yellow)
            }
            Self::VenomPierce | Self::TargetLock | Self::VitalityHeart => Some(RainbowColor::Green),
            Self::GlacialBounce
            | Self::SeekerSwarm
            | Self::EchoDrones
            | Self::PhantomStride
            | Self::RailSlug
            | Self::AegisBastion => Some(RainbowColor::Blue),
            Self::AstralOrbit => Some(RainbowColor::Indigo),
            Self::VoidSiphon | Self::BlinkDash => Some(RainbowColor::Violet),
            Self::PrismMedkit | Self::Dawnbreaker => None,
        }
    }

    #[must_use]
    pub const fn rgb(self) -> [u8; 3] {
        match self {
            Self::BloodScythe => [225, 28, 56],
            Self::SawVolley => [255, 118, 56],
            Self::HellfireNapalm => [255, 96, 28],
            Self::EmberNova => [255, 206, 48],
            Self::SolarCrown => [255, 234, 96],
            Self::Dawnbreaker => [255, 250, 214],
            Self::SeekerSwarm => [62, 232, 255],
            Self::TargetLock => [124, 255, 118],
            Self::EchoDrones => [86, 204, 255],
            Self::PhantomStride => [76, 248, 224],
            Self::BlinkDash => [186, 108, 255],
            Self::SlipstreamWake => [255, 168, 52],
            Self::HollowPoint => [255, 78, 78],
            Self::GatlingBarrel => [255, 218, 74],
            Self::BuckshotChoke => [255, 138, 62],
            Self::RailSlug => [156, 234, 255],
            Self::VitalityHeart => [76, 246, 134],
            Self::AegisBastion => [72, 212, 255],
            Self::IronCarapace => [255, 186, 72],
            _ => match self.rainbow_color() {
                Some(c) => c.rgb(),
                None => [245, 250, 255],
            },
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::CrimsonPower => "red",
            Self::SolarSplit => "orange",
            Self::ArcHaste => "yellow",
            Self::VenomPierce => "green",
            Self::GlacialBounce => "blue",
            Self::AstralOrbit => "indigo",
            Self::VoidSiphon => "violet",
            Self::PrismMedkit => "prism",
            Self::BloodScythe => "blood_scythe",
            Self::SawVolley => "saw_volley",
            Self::HellfireNapalm => "hellfire",
            Self::EmberNova => "ember_nova",
            Self::SolarCrown => "solar_crown",
            Self::Dawnbreaker => "dawnbreaker",
            Self::SeekerSwarm => "seeker_swarm",
            Self::TargetLock => "target_lock",
            Self::EchoDrones => "echo_drones",
            Self::PhantomStride => "phantom_stride",
            Self::BlinkDash => "blink_dash",
            Self::SlipstreamWake => "slipstream_wake",
            Self::HollowPoint => "hollow_point",
            Self::GatlingBarrel => "gatling_barrel",
            Self::BuckshotChoke => "buckshot_choke",
            Self::RailSlug => "rail_slug",
            Self::VitalityHeart => "vitality_heart",
            Self::AegisBastion => "aegis_bastion",
            Self::IronCarapace => "iron_carapace",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "red" | "crimson" => Some(Self::CrimsonPower),
            "orange" | "split" => Some(Self::SolarSplit),
            "yellow" | "haste" | "chain" => Some(Self::ArcHaste),
            "green" | "pierce" => Some(Self::VenomPierce),
            "blue" | "bounce" | "frost" => Some(Self::GlacialBounce),
            "indigo" | "orbit" => Some(Self::AstralOrbit),
            "violet" | "vamp" => Some(Self::VoidSiphon),
            "prism" | "heal" => Some(Self::PrismMedkit),
            "blood_scythe" => Some(Self::BloodScythe),
            "saw_volley" => Some(Self::SawVolley),
            "hellfire" => Some(Self::HellfireNapalm),
            "ember_nova" => Some(Self::EmberNova),
            "solar_crown" => Some(Self::SolarCrown),
            "dawnbreaker" => Some(Self::Dawnbreaker),
            "seeker_swarm" => Some(Self::SeekerSwarm),
            "target_lock" => Some(Self::TargetLock),
            "echo_drones" => Some(Self::EchoDrones),
            "phantom_stride" => Some(Self::PhantomStride),
            "blink_dash" => Some(Self::BlinkDash),
            "slipstream_wake" => Some(Self::SlipstreamWake),
            "hollow_point" => Some(Self::HollowPoint),
            "gatling_barrel" => Some(Self::GatlingBarrel),
            "buckshot_choke" => Some(Self::BuckshotChoke),
            "rail_slug" => Some(Self::RailSlug),
            "vitality_heart" => Some(Self::VitalityHeart),
            "aegis_bastion" => Some(Self::AegisBastion),
            "iron_carapace" => Some(Self::IronCarapace),
            _ => None,
        }
    }
}

/// Zombie archetypes with distinct movement, torchlight, color affinities, and bullet patterns.
/// Includes 3 progressive Boss chassis that host procedurally generated mixed templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    Shambler,
    Spitter,
    Bloater,
    Screamer,
    NecroTurret,
    /// Wave 3+ Boss chassis (also hosts procedural Marrow/Storm/Frost/Siege mixes).
    BossMarrowKing,
    /// Wave 5+ Boss chassis (also hosts procedural Pyre/Saw/Broodmother mixes).
    BossPyreJuggernaut,
    /// Wave 7+ Boss chassis (also hosts procedural Archon/Void/Eclipse mixes).
    BossPlagueArchon,
}

impl EnemyKind {
    #[must_use]
    pub const fn is_boss(self) -> bool {
        matches!(
            self,
            Self::BossMarrowKing | Self::BossPyreJuggernaut | Self::BossPlagueArchon
        )
    }
}

/// Persistent challenges whose completion unlocks more starting flexibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChallengeId {
    FirstBlood,
    BulletDancer,
    Hoarder,
    Kingslayer,
    Untouchable,
    GrimReaper,
}

impl ChallengeId {
    pub const ALL: [Self; 6] = [
        Self::FirstBlood,
        Self::BulletDancer,
        Self::Hoarder,
        Self::Kingslayer,
        Self::Untouchable,
        Self::GrimReaper,
    ];

    #[must_use]
    pub const fn bit(self) -> u32 {
        match self {
            Self::FirstBlood => 1 << 0,
            Self::BulletDancer => 1 << 1,
            Self::Hoarder => 1 << 2,
            Self::Kingslayer => 1 << 3,
            Self::Untouchable => 1 << 4,
            Self::GrimReaper => 1 << 5,
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::FirstBlood => "first_blood",
            Self::BulletDancer => "bullet_dancer",
            Self::Hoarder => "hoarder",
            Self::Kingslayer => "kingslayer",
            Self::Untouchable => "untouchable",
            Self::GrimReaper => "grim_reaper",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "first_blood" => Some(Self::FirstBlood),
            "bullet_dancer" => Some(Self::BulletDancer),
            "hoarder" => Some(Self::Hoarder),
            "kingslayer" => Some(Self::Kingslayer),
            "untouchable" => Some(Self::Untouchable),
            "grim_reaper" => Some(Self::GrimReaper),
            _ => None,
        }
    }
}

/// Player's chosen run configuration before Wave 1 starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loadout {
    pub class: ClassId,
    pub weapon: WeaponId,
    pub starter_powerups: Vec<PowerupKind>,
    pub overdrive: bool,
    pub starting_biome: BiomeKind,
}

impl Loadout {
    #[must_use]
    pub fn default_for_class(class: ClassId) -> Self {
        Self {
            class,
            weapon: crate::domain::config::class_spec(class).starting_weapon,
            starter_powerups: Vec::new(),
            overdrive: false,
            starting_biome: BiomeKind::OvergrownGraveyard,
        }
    }
}

/// Real-time player movement and focus input for one simulation tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveInput {
    pub move_x: f32,
    pub move_y: f32,
    pub focus: bool,
}

impl Default for MoveInput {
    fn default() -> Self {
        Self {
            move_x: 0.0,
            move_y: 0.0,
            focus: false,
        }
    }
}

/// Domain-level error when validating a loadout against unlocked challenges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadoutError {
    WeaponLocked { class: ClassId, weapon: WeaponId },
    TooManyStarterPowerups { requested: usize, max_slots: usize },
    InvalidStarterPowerup(PowerupKind),
    OverdriveLocked,
}

impl fmt::Display for LoadoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WeaponLocked { class, weapon } => write!(
                f,
                "weapon '{}' is locked for class '{}' — complete challenges to unlock loadout mixing",
                weapon.key(),
                class.key()
            ),
            Self::TooManyStarterPowerups {
                requested,
                max_slots,
            } => write!(
                f,
                "requested {requested} starter powerups, but only {max_slots} slot(s) are unlocked"
            ),
            Self::InvalidStarterPowerup(kind) => write!(
                f,
                "powerup '{}' cannot be selected as a starter powerup",
                kind.key()
            ),
            Self::OverdriveLocked => {
                write!(
                    f,
                    "Overdrive mode is locked — complete the Grim Reaper challenge"
                )
            }
        }
    }
}

impl std::error::Error for LoadoutError {}
