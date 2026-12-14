//! Mid-run Save & Resume slot persistence (3 player-accessible save slots with full deterministic state).

use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::config::{enemy_spec, ARENA_HEIGHT, ARENA_WIDTH};
use crate::domain::profile::{DropLedger, RunSummary};
use crate::domain::state::{Enemy, GameState, Pickup, Player};
use crate::domain::types::{
    BiomeKind, ClassId, EnemyKind, Loadout, PowerupKind, Rng, Vec2, WeaponId,
};

const RUN_SAVE_VERSION: u32 = 1;
pub const SAVE_SLOT_COUNT: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct SaveSlotMeta {
    pub slot: usize,
    pub class: ClassId,
    pub weapon: WeaponId,
    pub biome: BiomeKind,
    pub seed: u64,
    pub wave: u32,
    pub elapsed: f32,
    pub score: u64,
    pub hp: i32,
    pub max_hp: i32,
}

#[derive(Debug)]
pub enum RunSaveError {
    InvalidSlot(usize),
    Io(io::Error),
    Malformed(String),
}

impl fmt::Display for RunSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSlot(slot) => write!(
                f,
                "invalid save slot {slot} (expected 1..={SAVE_SLOT_COUNT})"
            ),
            Self::Io(err) => write!(f, "run save I/O error: {err}"),
            Self::Malformed(msg) => write!(f, "malformed run save: {msg}"),
        }
    }
}

impl std::error::Error for RunSaveError {}

impl From<io::Error> for RunSaveError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// Resolves the path of save slot `1..=3` adjacent to `profile_save_path`.
pub fn slot_path(profile_save_path: &Path, slot: usize) -> Result<PathBuf, RunSaveError> {
    if !(1..=SAVE_SLOT_COUNT).contains(&slot) {
        return Err(RunSaveError::InvalidSlot(slot));
    }
    let dir = profile_save_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(dir.join(format!("run_slot_{slot}.sav")))
}

/// Serializes an active `GameState` into a deterministic human-readable snapshot.
#[must_use]
pub fn serialize_run(state: &GameState) -> String {
    let mut out = String::new();
    let starters = state
        .loadout
        .starter_powerups
        .iter()
        .map(|k| k.key())
        .collect::<Vec<_>>()
        .join(",");
    let powerups = state
        .player
        .powerups
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let weights = state
        .player
        .power_weights
        .iter()
        .map(|w| format!("{w:.4}"))
        .collect::<Vec<_>>()
        .join(",");
    let lantern = format!(
        "{},{},{}",
        state.player.lantern_rgb[0], state.player.lantern_rgb[1], state.player.lantern_rgb[2]
    );
    let claimed_colors = state
        .claimed_color_powerups
        .iter()
        .map(|opt| opt.map_or_else(|| "-".to_string(), |id| id.to_string()))
        .collect::<Vec<_>>()
        .join(",");
    let player_bonuses = format!(
        "{:.4},{:.4},{:.4},{:.4},{:.4}",
        state.player.bonus_dmg_pct,
        state.player.bonus_rof_pct,
        state.player.bonus_speed_pct,
        state.player.bonus_homing,
        state.player.bonus_mult_gain_pct
    );
    let player_defense = format!(
        "{},{:.4},{:.4},{:.4}",
        state.player.max_shield,
        state.player.shield_regen_rate,
        state.player.hp_regen_rate,
        state.player.bonus_invuln_secs
    );

    out.push_str(&format!(
        "version={RUN_SAVE_VERSION}\n\
         seed={}\n\
         rng_state={}\n\
         elapsed={:.4}\n\
         wave={}\n\
         biome={}\n\
         starting_biome={}\n\
         class={}\n\
         weapon={}\n\
         overdrive={}\n\
         starters={starters}\n\
         wave_spawns_remaining={}\n\
         wave_boss_pending={}\n\
         took_damage_this_wave={}\n\
         combo={}\n\
         combo_timer={:.4}\n\
         score_mult={:.4}\n\
         mult_timer={:.4}\n\
         next_enemy_id={}\n\
         known_completed_mask={}\n\
         claimed_colors={claimed_colors}\n\
         player_x={:.4}\n\
         player_y={:.4}\n\
         player_hp={}\n\
         player_max_hp={}\n\
         player_shield={}\n\
         player_defense={player_defense}\n\
         player_light_radius={:.4}\n\
         player_light_intensity={:.4}\n\
         player_night_sight={:.4}\n\
         player_light_surge={:.4}\n\
         player_lantern={lantern}\n\
         player_vamp_counter={}\n\
         player_ammo_cursor={}\n\
         player_fire_cooldown={:.4}\n\
         player_orbit_angle={:.4}\n\
         player_powerups={powerups}\n\
         player_weights={weights}\n\
         player_bonuses={player_bonuses}\n\
         sum_wave={}\n\
         sum_kills={}\n\
         sum_grazes={}\n\
         sum_powerups={}\n\
         sum_bosses={}\n\
         sum_flawless={}\n\
         sum_score={}\n\
         drop_counts={}\n",
        state.seed,
        state.rng.raw_state(),
        state.elapsed,
        state.wave,
        state.biome.key(),
        state.loadout.starting_biome.key(),
        state.loadout.class.key(),
        state.loadout.weapon.key(),
        state.loadout.overdrive,
        state.wave_spawns_remaining,
        state.wave_boss_pending,
        state.took_damage_this_wave,
        state.combo,
        state.combo_timer,
        state.score_mult,
        state.mult_timer,
        state.next_enemy_id,
        state.known_completed_mask,
        state.player.pos.x,
        state.player.pos.y,
        state.player.hp,
        state.player.max_hp,
        state.player.shield,
        state.player.light_radius,
        state.player.light_intensity,
        state.player.night_sight,
        state.player.light_surge_timer,
        state.player.vamp_kill_counter,
        state.player.ammo_color_cursor,
        state.player.fire_cooldown,
        state.player.orbit_angle,
        state.summary.wave_reached,
        state.summary.kills,
        state.summary.grazes,
        state.summary.powerups_collected,
        state.summary.bosses_defeated,
        state.summary.flawless_waves,
        state.summary.score,
        state.drop_ledger.serialize(),
    ));

    for pickup in &state.pickups {
        out.push_str(&format!(
            "pickup={},{:.3},{:.3},{:.4},{:.3}\n",
            pickup.kind.key(),
            pickup.pos.x,
            pickup.pos.y,
            pickup.scarcity_mult,
            pickup.lifetime
        ));
    }

    for e in &state.enemies {
        out.push_str(&format!(
            "enemy={},{},{:.3},{:.3},{:.3},{:.3},{},{:.3},{:.2}\n",
            e.id,
            enemy_kind_key(e.kind),
            e.pos.x,
            e.pos.y,
            e.hp,
            e.max_hp,
            e.carries_torch,
            e.fire_timer,
            e.strafe_dir
        ));
    }

    out
}

/// Parses a saved `GameState` snapshot strictly without panicking on malformed data.
pub fn parse_run(input: &str) -> Result<GameState, RunSaveError> {
    let mut saw_version = false;
    let mut seed: u64 = 1;
    let mut rng_state: u64 = 1;
    let mut elapsed: f32 = 0.0;
    let mut wave: u32 = 1;
    let mut biome = BiomeKind::OvergrownGraveyard;
    let mut starting_biome = BiomeKind::OvergrownGraveyard;
    let mut class = ClassId::Ranger;
    let mut weapon = WeaponId::Carbine;
    let mut overdrive = false;
    let mut starters: Vec<PowerupKind> = Vec::new();
    let mut wave_spawns_remaining: u32 = 10;
    let mut wave_boss_pending = false;
    let mut took_damage_this_wave = false;
    let mut combo: u32 = 1;
    let mut combo_timer: f32 = 0.0;
    let mut score_mult: f32 = 1.0;
    let mut mult_timer: f32 = 0.0;
    let mut next_enemy_id: u32 = 1;
    let mut known_completed_mask: u32 = 0;

    let mut player_x = ARENA_WIDTH * 0.5;
    let mut player_y = ARENA_HEIGHT * 0.5;
    let mut player_hp: i32 = 5;
    let mut player_max_hp: i32 = 5;
    let mut player_shield: i32 = 0;
    let mut player_max_shield: i32 = 3;
    let mut player_shield_regen: f32 = 0.0;
    let mut player_hp_regen: f32 = 0.0;
    let mut player_bonus_invuln: f32 = 0.0;
    let mut player_light_radius: f32 = 4.3;
    let mut player_light_intensity: f32 = 0.85;
    let mut player_night_sight: f32 = 0.0;
    let mut player_light_surge: f32 = 0.0;
    let mut player_lantern = [255u8, 224, 178];
    let mut player_vamp_counter: u32 = 0;
    let mut player_ammo_cursor: usize = 0;
    let mut player_fire_cooldown: f32 = 0.2;
    let mut player_orbit_angle: f32 = 0.0;
    let mut player_powerups = [0u8; PowerupKind::COUNT];
    let mut player_weights = [0.0f32; PowerupKind::COUNT];
    let mut player_bonuses = [0.0f32; 5];
    let mut claimed_colors: [Option<u16>; 7] = [None; 7];

    let mut summary = RunSummary::default();
    let mut drop_ledger = DropLedger::default();
    let mut pickups: Vec<Pickup> = Vec::new();
    let mut enemies: Vec<Enemy> = Vec::new();

    for (idx, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            return Err(RunSaveError::Malformed(format!(
                "line {} missing '='",
                idx + 1
            )));
        };
        let key = key.trim();
        let val = val.trim();

        match key {
            "version" => {
                let v = parse_num::<u32>(key, val)?;
                if v != RUN_SAVE_VERSION {
                    return Err(RunSaveError::Malformed(format!(
                        "unsupported run save version {v}"
                    )));
                }
                saw_version = true;
            }
            "seed" => seed = parse_num(key, val)?,
            "rng_state" => rng_state = parse_num(key, val)?,
            "elapsed" => {
                let parsed = parse_finite(key, val)?;
                if parsed < 0.0 {
                    return Err(RunSaveError::Malformed(format!(
                        "negative elapsed time {parsed}"
                    )));
                }
                elapsed = parsed;
            }
            "wave" => wave = parse_num::<u32>(key, val)?.max(1),
            "biome" => {
                biome = BiomeKind::from_key(val)
                    .ok_or_else(|| RunSaveError::Malformed(format!("invalid biome '{val}'")))?;
            }
            "starting_biome" => {
                starting_biome = BiomeKind::from_key(val).ok_or_else(|| {
                    RunSaveError::Malformed(format!("invalid starting_biome '{val}'"))
                })?;
            }
            "class" => {
                class = ClassId::from_key(val)
                    .ok_or_else(|| RunSaveError::Malformed(format!("invalid class '{val}'")))?;
            }
            "weapon" => {
                weapon = WeaponId::from_key(val)
                    .ok_or_else(|| RunSaveError::Malformed(format!("invalid weapon '{val}'")))?;
            }
            "overdrive" => overdrive = parse_bool(key, val)?,
            "starters" if !val.is_empty() => {
                starters.clear();
                for tok in val.split(',') {
                    if let Some(p) = PowerupKind::from_key(tok.trim()) {
                        starters.push(p);
                    }
                }
            }
            "wave_spawns_remaining" => wave_spawns_remaining = parse_num(key, val)?,
            "wave_boss_pending" => wave_boss_pending = parse_bool(key, val)?,
            "took_damage_this_wave" => took_damage_this_wave = parse_bool(key, val)?,
            "combo" => combo = parse_num::<u32>(key, val)?.clamp(1, 25),
            "combo_timer" => combo_timer = parse_finite(key, val)?.max(0.0),
            "score_mult" => score_mult = parse_finite(key, val)?.clamp(1.0, 25.0),
            "mult_timer" => mult_timer = parse_finite(key, val)?.clamp(0.0, 10.0),
            "next_enemy_id" => next_enemy_id = parse_num::<u32>(key, val)?.max(1),
            "known_completed_mask" => known_completed_mask = parse_num(key, val)?,
            "claimed_colors" => {
                for (i, tok) in val.split(',').enumerate().take(7) {
                    let t = tok.trim();
                    if t == "-" || t.is_empty() {
                        claimed_colors[i] = None;
                    } else if let Ok(id) = t.parse::<u16>() {
                        if usize::from(id) < crate::domain::catalog::CATALOG_COUNT {
                            claimed_colors[i] = Some(id);
                        }
                    }
                }
            }
            "player_x" => player_x = parse_finite(key, val)?.clamp(0.6, ARENA_WIDTH - 0.6),
            "player_y" => player_y = parse_finite(key, val)?.clamp(0.6, ARENA_HEIGHT - 0.6),
            "player_hp" => player_hp = parse_num::<i32>(key, val)?.max(1),
            "player_max_hp" => player_max_hp = parse_num::<i32>(key, val)?.clamp(1, 14),
            "player_shield" => player_shield = parse_num::<i32>(key, val)?.clamp(0, 6),
            "player_defense" => {
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() == 4 {
                    player_max_shield = parse_num::<i32>(key, parts[0].trim())?.clamp(3, 6);
                    player_shield_regen = parse_finite(key, parts[1].trim())?.clamp(0.0, 0.35);
                    player_hp_regen = parse_finite(key, parts[2].trim())?.clamp(0.0, 0.25);
                    player_bonus_invuln = parse_finite(key, parts[3].trim())?.clamp(0.0, 1.5);
                }
            }
            "player_light_radius" => player_light_radius = parse_finite(key, val)?.clamp(2.0, 24.5),
            "player_light_intensity" => {
                player_light_intensity = parse_finite(key, val)?.clamp(0.4, 2.5);
            }
            "player_night_sight" => player_night_sight = parse_finite(key, val)?.clamp(0.0, 0.65),
            "player_light_surge" => player_light_surge = parse_finite(key, val)?.max(0.0),
            "player_lantern" => {
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() == 3 {
                    player_lantern[0] = parse_num(key, parts[0].trim())?;
                    player_lantern[1] = parse_num(key, parts[1].trim())?;
                    player_lantern[2] = parse_num(key, parts[2].trim())?;
                }
            }
            "player_vamp_counter" => player_vamp_counter = parse_num(key, val)?,
            "player_ammo_cursor" => player_ammo_cursor = parse_num(key, val)?,
            "player_fire_cooldown" => {
                player_fire_cooldown = parse_finite(key, val)?.clamp(0.0, 10.0);
            }
            "player_orbit_angle" => player_orbit_angle = parse_finite(key, val)?,
            "player_powerups" => {
                for (i, tok) in val.split(',').enumerate().take(PowerupKind::COUNT) {
                    player_powerups[i] =
                        parse_num::<u8>(key, tok.trim())?.min(PowerupKind::MAX_STACK);
                }
            }
            "player_weights" => {
                for (i, tok) in val.split(',').enumerate().take(PowerupKind::COUNT) {
                    player_weights[i] = parse_finite(key, tok.trim())?.clamp(0.0, 20.0);
                }
            }
            "player_bonuses" => {
                for (i, tok) in val.split(',').enumerate().take(5) {
                    player_bonuses[i] = parse_finite(key, tok.trim())?.clamp(0.0, 15.0);
                }
            }
            "sum_wave" => summary.wave_reached = parse_num(key, val)?,
            "sum_kills" => summary.kills = parse_num(key, val)?,
            "sum_grazes" => summary.grazes = parse_num(key, val)?,
            "sum_powerups" => summary.powerups_collected = parse_num(key, val)?,
            "sum_bosses" => summary.bosses_defeated = parse_num(key, val)?,
            "sum_flawless" => summary.flawless_waves = parse_num(key, val)?,
            "sum_score" => summary.score = parse_num(key, val)?,
            "drop_counts" => {
                drop_ledger
                    .parse_into(val)
                    .map_err(|e| RunSaveError::Malformed(e.to_string()))?;
            }
            "pickup" => {
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() == 5 {
                    if let Some(kind) = PowerupKind::from_key(parts[0].trim()) {
                        pickups.push(Pickup {
                            kind,
                            pos: Vec2::new(
                                parse_finite("pickup.x", parts[1].trim())?
                                    .clamp(1.0, ARENA_WIDTH - 1.0),
                                parse_finite("pickup.y", parts[2].trim())?
                                    .clamp(1.0, ARENA_HEIGHT - 1.0),
                            ),
                            scarcity_mult: parse_finite("pickup.mult", parts[3].trim())?
                                .clamp(0.55, 2.0),
                            lifetime: parse_finite("pickup.life", parts[4].trim())?.max(0.5),
                            age: 0.0,
                        });
                    }
                }
            }
            "enemy" => {
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() == 7 || parts.len() == 9 {
                    if let Some(kind) = enemy_kind_from_key(parts[1].trim()) {
                        let spec = enemy_spec(kind);
                        let hp = parse_finite("enemy.hp", parts[4].trim())?.max(1.0);
                        let max_hp = parse_finite("enemy.max_hp", parts[5].trim())?.max(hp);
                        let fire_timer = if parts.len() == 9 {
                            parse_finite("enemy.fire_timer", parts[7].trim())?.max(0.0)
                        } else {
                            spec.fire_cooldown * 0.6
                        };
                        let strafe_dir = if parts.len() == 9 {
                            if parse_finite("enemy.strafe_dir", parts[8].trim())? < 0.0 {
                                -1.0
                            } else {
                                1.0
                            }
                        } else {
                            1.0
                        };
                        enemies.push(Enemy {
                            id: parse_num("enemy.id", parts[0].trim())?,
                            kind,
                            pos: Vec2::new(
                                parse_finite("enemy.x", parts[2].trim())?
                                    .clamp(0.6, ARENA_WIDTH - 0.6),
                                parse_finite("enemy.y", parts[3].trim())?
                                    .clamp(0.6, ARENA_HEIGHT - 0.6),
                            ),
                            vel: Vec2::ZERO,
                            hp,
                            max_hp,
                            radius: spec.radius,
                            fire_timer,
                            pattern_phase: 0,
                            pattern_angle: 0.0,
                            hit_flash: 0.0,
                            burn_timer: 0.0,
                            bleed_timer: 0.0,
                            chill_timer: 0.0,
                            strafe_dir,
                            orbit_hit_cooldown: 0.0,
                            carries_torch: parse_bool("enemy.torch", parts[6].trim())?,
                            torch_phase: 0.0,
                            cauterized: false,
                            last_hit_color: None,
                            boss_profile: None,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    if !saw_version {
        return Err(RunSaveError::Malformed(
            "missing required 'version' field".to_string(),
        ));
    }

    let loadout = Loadout {
        class,
        weapon,
        starter_powerups: starters,
        overdrive,
        starting_biome,
    };

    let mut state =
        GameState::with_ledger(loadout.clone(), seed, known_completed_mask, drop_ledger);
    state.rng = Rng::from_raw_state(rng_state);
    state.elapsed = elapsed;
    state.wave = wave;
    state.biome = biome;
    state.claimed_color_powerups = claimed_colors;
    state.player = Player {
        pos: Vec2::new(player_x, player_y),
        vel: Vec2::ZERO,
        facing: Vec2::new(1.0, 0.0),
        class,
        weapon,
        hp: player_hp.min(player_max_hp),
        max_hp: player_max_hp,
        shield: player_shield.min(player_max_shield),
        max_shield: player_max_shield,
        shield_regen_rate: player_shield_regen,
        shield_regen_progress: 0.0,
        hp_regen_rate: player_hp_regen,
        hp_regen_progress: 0.0,
        bonus_invuln_secs: player_bonus_invuln,
        invuln_timer: 1.0, // Brief grace period on load!
        fire_cooldown: player_fire_cooldown,
        focus_active: false,
        orbit_angle: player_orbit_angle,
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
        vamp_kill_counter: player_vamp_counter,
        powerups: player_powerups,
        power_weights: player_weights,
        bonus_dmg_pct: player_bonuses[0],
        bonus_rof_pct: player_bonuses[1],
        bonus_speed_pct: player_bonuses[2],
        bonus_homing: player_bonuses[3],
        bonus_mult_gain_pct: player_bonuses[4],
        light_radius: player_light_radius,
        light_intensity: player_light_intensity,
        night_sight: player_night_sight,
        light_surge_timer: player_light_surge,
        lantern_rgb: player_lantern,
        ammo_color_cursor: player_ammo_cursor,
    };
    state.populate_biome_features();
    state.wave_spawns_remaining = wave_spawns_remaining;
    state.wave_boss_pending = wave_boss_pending;
    state.took_damage_this_wave = took_damage_this_wave;
    state.combo = combo;
    state.combo_timer = combo_timer;
    state.score_mult = score_mult;
    state.peak_score_mult = score_mult;
    state.mult_timer = mult_timer;
    state.next_enemy_id = next_enemy_id;
    state.summary = summary;
    state.pickups = pickups;
    state.enemies = enemies;
    state.wave_banner_timer = 1.2;
    state.push_toast(format!("RESUMED RUN (WAVE {wave} • SEED {seed})"), false);
    Ok(state)
}

#[cfg(target_arch = "wasm32")]
fn wasm_slot_store() -> &'static std::sync::Mutex<[Option<String>; SAVE_SLOT_COUNT]> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<[Option<String>; SAVE_SLOT_COUNT]>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new([None, None, None]))
}

/// Atomically writes `state` to slot `1..=3`.
pub fn save_run_slot(
    profile_save_path: &Path,
    slot: usize,
    state: &GameState,
) -> Result<(), RunSaveError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = profile_save_path;
        if !(1..=SAVE_SLOT_COUNT).contains(&slot) {
            return Err(RunSaveError::InvalidSlot(slot));
        }
        let mut guard = wasm_slot_store()
            .lock()
            .map_err(|_| RunSaveError::Malformed("web save lock poisoned".to_string()))?;
        guard[slot - 1] = Some(serialize_run(state));
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = slot_path(profile_save_path, slot)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);
        fs::write(&tmp_path, serialize_run(state))?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

/// Loads a saved `GameState` from slot `1..=3`.
pub fn load_run_slot(profile_save_path: &Path, slot: usize) -> Result<GameState, RunSaveError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = profile_save_path;
        if !(1..=SAVE_SLOT_COUNT).contains(&slot) {
            return Err(RunSaveError::InvalidSlot(slot));
        }
        let guard = wasm_slot_store()
            .lock()
            .map_err(|_| RunSaveError::Malformed("web save lock poisoned".to_string()))?;
        let Some(ref content) = guard[slot - 1] else {
            return Err(RunSaveError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "empty web save slot",
            )));
        };
        parse_run(content)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = slot_path(profile_save_path, slot)?;
        let content = fs::read_to_string(path)?;
        parse_run(&content)
    }
}

/// Deletes save slot `1..=3` if present.
pub fn delete_run_slot(profile_save_path: &Path, slot: usize) -> Result<(), RunSaveError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = profile_save_path;
        if !(1..=SAVE_SLOT_COUNT).contains(&slot) {
            return Err(RunSaveError::InvalidSlot(slot));
        }
        let mut guard = wasm_slot_store()
            .lock()
            .map_err(|_| RunSaveError::Malformed("web save lock poisoned".to_string()))?;
        guard[slot - 1] = None;
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = slot_path(profile_save_path, slot)?;
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(RunSaveError::Io(err)),
        }
    }
}

/// Reads metadata summaries for all 3 save slots (corrupt or missing slots appear as `None`).
#[must_use]
pub fn list_save_slots(profile_save_path: &Path) -> [Option<SaveSlotMeta>; SAVE_SLOT_COUNT] {
    let mut slots: [Option<SaveSlotMeta>; SAVE_SLOT_COUNT] = [None, None, None];
    for (idx, slot_out) in slots.iter_mut().enumerate() {
        let slot_num = idx + 1;
        if let Ok(state) = load_run_slot(profile_save_path, slot_num) {
            *slot_out = Some(SaveSlotMeta {
                slot: slot_num,
                class: state.player.class,
                weapon: state.player.weapon,
                biome: state.biome,
                seed: state.seed,
                wave: state.wave,
                elapsed: state.elapsed,
                score: state.summary.score,
                hp: state.player.hp,
                max_hp: state.player.max_hp,
            });
        }
    }
    slots
}

fn enemy_kind_key(kind: EnemyKind) -> &'static str {
    match kind {
        EnemyKind::Shambler => "shambler",
        EnemyKind::Spitter => "spitter",
        EnemyKind::Bloater => "bloater",
        EnemyKind::Screamer => "screamer",
        EnemyKind::NecroTurret => "turret",
        EnemyKind::BossMarrowKing => "boss",
        EnemyKind::BossPyreJuggernaut => "boss_pyre",
        EnemyKind::BossPlagueArchon => "boss_archon",
    }
}

fn enemy_kind_from_key(key: &str) -> Option<EnemyKind> {
    match key {
        "shambler" => Some(EnemyKind::Shambler),
        "spitter" => Some(EnemyKind::Spitter),
        "bloater" => Some(EnemyKind::Bloater),
        "screamer" => Some(EnemyKind::Screamer),
        "turret" => Some(EnemyKind::NecroTurret),
        "boss" => Some(EnemyKind::BossMarrowKing),
        "boss_pyre" => Some(EnemyKind::BossPyreJuggernaut),
        "boss_archon" => Some(EnemyKind::BossPlagueArchon),
        _ => None,
    }
}

fn parse_num<T: std::str::FromStr>(key: &str, val: &str) -> Result<T, RunSaveError> {
    val.parse::<T>()
        .map_err(|_| RunSaveError::Malformed(format!("invalid number for {key}: '{val}'")))
}

fn parse_finite(key: &str, val: &str) -> Result<f32, RunSaveError> {
    let f = parse_num::<f32>(key, val)?;
    if !f.is_finite() {
        return Err(RunSaveError::Malformed(format!(
            "non-finite float for {key}: '{val}'"
        )));
    }
    Ok(f)
}

fn parse_bool(key: &str, val: &str) -> Result<bool, RunSaveError> {
    match val {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(RunSaveError::Malformed(format!(
            "invalid bool for {key}: '{val}'"
        ))),
    }
}
