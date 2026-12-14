//! Procedural Boss Generator: 10 distinct boss templates mixed in 2-way or 3-way combinations,
//! driven deterministically by the Master Drop Ledger, current Biome terrain, wave, and seed.

use crate::domain::profile::DropLedger;
use crate::domain::types::{BiomeKind, EnemyKind, PowerupKind, Rng};

/// Ten distinct procedural boss templates that can be mixed in pairs (Waves 3–6)
/// or triples (Waves 7+) to create unique boss encounters every run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BossTemplate {
    /// Rotating bone-spiral bullet-hell curtains & shambler vanguard.
    MarrowSpiral,
    /// Relentless flame-cleaver charger leaving scorching fire pools.
    PyreButcher,
    /// Counter-rotating twin prismatic curtains + aimed sniper lances.
    ArchonCurtain,
    /// High-speed bloody saw-ring volleys & slicing spread arcs.
    SawReaper,
    /// Rapid cross-volley lightning bursts & erratic shock hops.
    StormConduit,
    /// Expanding hexagonal frost crystal barrages & chilling rings.
    FrostWarden,
    /// Spawns Bloaters/Screamers & floods corridors with acid waves.
    PlagueBroodmother,
    /// Phase-skips around the player unleashing violet sniper fans.
    VoidStalker,
    /// Armored colossus firing dense 18-bolt radial mortar novas.
    SiegeJuggernaut,
    /// Blinding golden solar rings & alternating tight flare spirals.
    SolarEclipse,
}

impl BossTemplate {
    pub const ALL: [Self; 10] = [
        Self::MarrowSpiral,
        Self::PyreButcher,
        Self::ArchonCurtain,
        Self::SawReaper,
        Self::StormConduit,
        Self::FrostWarden,
        Self::PlagueBroodmother,
        Self::VoidStalker,
        Self::SiegeJuggernaut,
        Self::SolarEclipse,
    ];

    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::MarrowSpiral => "MARROW",
            Self::PyreButcher => "PYRE",
            Self::ArchonCurtain => "ARCHON",
            Self::SawReaper => "SAW",
            Self::StormConduit => "STORM",
            Self::FrostWarden => "FROST",
            Self::PlagueBroodmother => "BROOD",
            Self::VoidStalker => "VOID",
            Self::SiegeJuggernaut => "SIEGE",
            Self::SolarEclipse => "SOLAR",
        }
    }

    #[must_use]
    pub const fn title_noun(self) -> &'static str {
        match self {
            Self::MarrowSpiral => "BONE-MONARCH",
            Self::PyreButcher => "PYRE-BUTCHER",
            Self::ArchonCurtain => "PRISM-ARCHON",
            Self::SawReaper => "SAW-REAPER",
            Self::StormConduit => "STORM-HERALD",
            Self::FrostWarden => "FROST-WARDEN",
            Self::PlagueBroodmother => "BROOD-TYRANT",
            Self::VoidStalker => "VOID-STALKER",
            Self::SiegeJuggernaut => "SIEGE-COLOSSUS",
            Self::SolarEclipse => "ECLIPSE-LORD",
        }
    }

    #[must_use]
    pub const fn aura_rgb(self) -> [u8; 3] {
        match self {
            Self::MarrowSpiral => [255, 62, 92],
            Self::PyreButcher => [255, 118, 32],
            Self::ArchonCurtain => [224, 72, 255],
            Self::SawReaper => [235, 34, 62],
            Self::StormConduit => [255, 232, 64],
            Self::FrostWarden => [78, 204, 255],
            Self::PlagueBroodmother => [124, 242, 82],
            Self::VoidStalker => [156, 86, 255],
            Self::SiegeJuggernaut => [255, 154, 68],
            Self::SolarEclipse => [255, 224, 108],
        }
    }

    #[must_use]
    pub const fn hp_mult(self) -> f32 {
        match self {
            Self::SiegeJuggernaut => 1.28,
            Self::PyreButcher | Self::FrostWarden => 1.12,
            Self::PlagueBroodmother => 1.08,
            Self::VoidStalker | Self::StormConduit => 0.94,
            _ => 1.0,
        }
    }

    #[must_use]
    pub const fn speed_mult(self) -> f32 {
        match self {
            Self::VoidStalker | Self::StormConduit => 1.25,
            Self::PyreButcher | Self::SawReaper => 1.15,
            Self::SiegeJuggernaut => 0.80,
            _ => 1.0,
        }
    }

    #[must_use]
    pub const fn chassis(self) -> EnemyKind {
        match self {
            Self::PyreButcher | Self::SawReaper | Self::SiegeJuggernaut => {
                EnemyKind::BossPyreJuggernaut
            }
            Self::ArchonCurtain | Self::VoidStalker | Self::SolarEclipse | Self::StormConduit => {
                EnemyKind::BossPlagueArchon
            }
            Self::MarrowSpiral | Self::FrostWarden | Self::PlagueBroodmother => {
                EnemyKind::BossMarrowKing
            }
        }
    }
}

/// Complete procedurally generated Boss identity and mixed behavior profile.
#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralBossProfile {
    pub name: String,
    pub subtitle: String,
    pub templates: Vec<BossTemplate>,
    pub chassis: EnemyKind,
    pub aura_rgb: [u8; 3],
    pub hp_mult: f32,
    pub speed_mult: f32,
    pub ledger_trait: String,
}

impl ProceduralBossProfile {
    /// Short bracketed mix label shown on the boss HP bar, e.g. `[PYRE + SAW + VOID]`.
    #[must_use]
    pub fn mix_badge(&self) -> String {
        let joined = self
            .templates
            .iter()
            .map(|t| t.tag())
            .collect::<Vec<_>>()
            .join(" + ");
        format!("[{joined}]")
    }
}

/// Generates a deterministic procedural boss driven by the **Master Drop Ledger**
/// and **current Biome terrain**, mixing 2 templates (Waves 3–6) or 3 templates (Waves 7+).
#[must_use]
pub fn generate_procedural_boss(
    rng: &mut Rng,
    biome: BiomeKind,
    ledger: &DropLedger,
    wave: u32,
) -> ProceduralBossProfile {
    // 1. Determine Master Drop Ledger affinity (most-dropped category shapes boss mutation!).
    let mut fire_drops = 0u64;
    let mut blade_drops = 0u64;
    let mut track_move_drops = 0u64;
    let mut gun_drops = 0u64;
    let mut frost_arc_drops = 0u64;
    let mut light_drops = 0u64;

    for kind in PowerupKind::ALL {
        let c = ledger.count(kind);
        if kind.is_fire() || kind == PowerupKind::CrimsonPower {
            fire_drops += c;
        }
        if kind.is_blade() {
            blade_drops += c;
        }
        if kind.is_tracking() || kind.is_movement() {
            track_move_drops += c;
        }
        if kind.is_firearm() || kind == PowerupKind::SolarSplit {
            gun_drops += c;
        }
        if matches!(kind, PowerupKind::GlacialBounce | PowerupKind::ArcHaste) {
            frost_arc_drops += c;
        }
        if kind.is_rare_light_relic() || kind == PowerupKind::AstralOrbit {
            light_drops += c;
        }
    }

    let buckets = [
        (
            fire_drops,
            "FLAME-TEMPERED",
            BossTemplate::PyreButcher,
            BossTemplate::FrostWarden,
        ),
        (
            blade_drops,
            "BLADE-SCARRED",
            BossTemplate::SawReaper,
            BossTemplate::SiegeJuggernaut,
        ),
        (
            track_move_drops,
            "PHASE-HUNTER",
            BossTemplate::VoidStalker,
            BossTemplate::StormConduit,
        ),
        (
            gun_drops,
            "IRONCLAD",
            BossTemplate::SiegeJuggernaut,
            BossTemplate::ArchonCurtain,
        ),
        (
            frost_arc_drops,
            "ARC-CHARGED",
            BossTemplate::StormConduit,
            BossTemplate::FrostWarden,
        ),
        (
            light_drops,
            "ECLIPSE-BORN",
            BossTemplate::SolarEclipse,
            BossTemplate::ArchonCurtain,
        ),
    ];

    let dominant = buckets
        .iter()
        .max_by_key(|(c, _, _, _)| *c)
        .copied()
        .unwrap_or(buckets[0]);
    let (dom_count, ledger_trait_raw, ledger_tpl_a, ledger_tpl_b) = dominant;
    let ledger_trait = if dom_count == 0 {
        "UNBOUND HORDE".to_string()
    } else {
        format!("LEDGER: {ledger_trait_raw}")
    };

    // 2. Terrain / Biome strongly biases the boss template weights!
    let biome_favorites: [BossTemplate; 3] = match biome {
        BiomeKind::OvergrownGraveyard => [
            BossTemplate::MarrowSpiral,
            BossTemplate::SawReaper,
            BossTemplate::PlagueBroodmother,
        ],
        BiomeKind::FloodedCatacombs => [
            BossTemplate::StormConduit,
            BossTemplate::FrostWarden,
            BossTemplate::ArchonCurtain,
        ],
        BiomeKind::AshenBog => [
            BossTemplate::PyreButcher,
            BossTemplate::PlagueBroodmother,
            BossTemplate::SiegeJuggernaut,
        ],
        BiomeKind::CrystalOssuary => [
            BossTemplate::ArchonCurtain,
            BossTemplate::SolarEclipse,
            BossTemplate::VoidStalker,
        ],
    };

    let mix_count = if wave >= 7 { 3 } else { 2 };
    let mut pool: Vec<(BossTemplate, u32)> = BossTemplate::ALL
        .iter()
        .copied()
        .map(|tpl| {
            let mut w = 8u32;
            if biome_favorites.contains(&tpl) {
                w += 18;
            }
            if dom_count > 0 && (tpl == ledger_tpl_a || tpl == ledger_tpl_b) {
                w += 16;
            }
            (tpl, w)
        })
        .collect();

    let mut templates = Vec::with_capacity(mix_count);
    while templates.len() < mix_count && !pool.is_empty() {
        let total: u32 = pool.iter().map(|(_, w)| *w).sum();
        let mut roll = rng.gen_index(total.max(1) as usize) as u32;
        let mut pick_idx = 0usize;
        for (idx, (_, w)) in pool.iter().enumerate() {
            if roll < *w {
                pick_idx = idx;
                break;
            }
            roll -= *w;
        }
        let (chosen, _) = pool.swap_remove(pick_idx);
        templates.push(chosen);
    }

    let primary = templates
        .first()
        .copied()
        .unwrap_or(BossTemplate::MarrowSpiral);
    let secondary = templates.get(1).copied().unwrap_or(primary);

    // 3. Combinatorial Procedural Name based on Terrain + Ledger + Mixed Templates!
    let biome_prefixes: &[&str] = match biome {
        BiomeKind::OvergrownGraveyard => {
            &["GRAVE-WROUGHT", "MOSS-CROWNED", "CRYPT-BORN", "BONE-GORGED"]
        }
        BiomeKind::FloodedCatacombs => &["DROWNED", "ABYSSAL", "TIDE-SWORN", "SUNK-VAULT"],
        BiomeKind::AshenBog => &["ASH-GORGED", "CINDER-SKINNED", "TAR-BORNE", "SCORCHED"],
        BiomeKind::CrystalOssuary => &["PRISM-CROWNED", "SHARD-FORGED", "ASTRAL", "GLASS-VEINED"],
    };
    let core_names: &[&str] = &[
        "MALAKOR", "VEXIS", "THAROK", "MORVATH", "KAZREL", "SYLVOR", "DRAVOS", "XERATH", "VORGRIM",
        "NYXARA", "OZRYN", "KALKOR",
    ];
    let biome_epithets: &[&str] = match biome {
        BiomeKind::OvergrownGraveyard => &["OF THE SUNKEN CRYPT", "OF THE BLACK BARROW"],
        BiomeKind::FloodedCatacombs => &["OF THE FLOODED VAULT", "OF THE DROWNED DEEP"],
        BiomeKind::AshenBog => &["OF THE CINDER FEN", "OF THE TAR CALDERA"],
        BiomeKind::CrystalOssuary => &["OF THE SHATTERED SPIRE", "OF THE PRISM OSSUARY"],
    };

    let prefix = biome_prefixes[rng.gen_index(biome_prefixes.len())];
    let core = core_names[rng.gen_index(core_names.len())];
    let epithet = biome_epithets[rng.gen_index(biome_epithets.len())];

    let name = format!("{prefix} {core}, {}", primary.title_noun());
    let subtitle = format!("{epithet} • {ledger_trait}");

    // Blend aura RGB & stats across the mixed templates!
    let mut r_acc = 0u32;
    let mut g_acc = 0u32;
    let mut b_acc = 0u32;
    let mut hp_mult = 1.0_f32;
    let mut speed_mult = 1.0_f32;
    for &t in &templates {
        let rgb = t.aura_rgb();
        r_acc += u32::from(rgb[0]);
        g_acc += u32::from(rgb[1]);
        b_acc += u32::from(rgb[2]);
        hp_mult *= t.hp_mult();
        speed_mult *= t.speed_mult();
    }
    let count = templates.len().max(1) as u32;
    let aura_rgb = [
        (r_acc / count) as u8,
        (g_acc / count) as u8,
        (b_acc / count) as u8,
    ];
    // Average the speed factor smoothly while allowing HP to scale with mixed complexity.
    let avg_speed = speed_mult.powf(1.0 / (count as f32));
    let _ = secondary;

    ProceduralBossProfile {
        name,
        subtitle,
        templates,
        chassis: primary.chassis(),
        aura_rgb,
        hp_mult: hp_mult.clamp(0.85, 1.55),
        speed_mult: avg_speed.clamp(0.75, 1.35),
        ledger_trait,
    }
}
