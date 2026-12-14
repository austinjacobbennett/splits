//! Meta-progression profile, Master Drop Sheet (scarcity ledger), challenge evaluation, and persistence.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::config::class_spec;
use crate::domain::types::{ChallengeId, ClassId, Loadout, LoadoutError, PowerupKind, WeaponId};

const SAVE_VERSION: u32 = 1;

/// Minimum and maximum scarcity multipliers on the Master Drop Sheet.
pub const DROP_MULT_MIN: f32 = 0.55;
pub const DROP_MULT_MAX: f32 = 2.00;
const DROP_SMOOTHING_PRIOR: f32 = 4.0;

/// Persistent Master Drop Sheet tracking how often every item has dropped across runs.
///
/// The more often an item has dropped relative to the average, the weaker its multiplier
/// (`>= 0.55x`); rarer items grow stronger (`<= 2.00x`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DropLedger {
    pub counts: [u64; PowerupKind::COUNT],
}

impl DropLedger {
    #[must_use]
    pub fn count(&self, kind: PowerupKind) -> u64 {
        self.counts[kind.index()]
    }

    #[must_use]
    pub fn total_drops(&self) -> u64 {
        self.counts.iter().copied().sum()
    }

    /// Computes the live scarcity multiplier for `kind` from current running counts.
    ///
    /// Strictly monotonic: if `count(a) > count(b)` then `multiplier_for(a) <= multiplier_for(b)`.
    #[must_use]
    pub fn multiplier_for(&self, kind: PowerupKind) -> f32 {
        let total = self.total_drops();
        if total == 0 {
            return 1.0;
        }
        let expected = (total as f32) / (PowerupKind::COUNT as f32);
        let item_count = self.count(kind) as f32;
        let ratio = (expected + DROP_SMOOTHING_PRIOR) / (item_count + DROP_SMOOTHING_PRIOR);
        ratio.powf(0.75).clamp(DROP_MULT_MIN, DROP_MULT_MAX)
    }

    /// Records a newly spawned drop on the Master Sheet and returns the multiplier it rolled with.
    pub fn record_drop(&mut self, kind: PowerupKind) -> f32 {
        let mult = self.multiplier_for(kind);
        let slot = &mut self.counts[kind.index()];
        *slot = slot.saturating_add(1);
        mult
    }

    #[must_use]
    pub fn serialize(&self) -> String {
        PowerupKind::ALL
            .iter()
            .map(|&k| format!("{}:{}", k.key(), self.count(k)))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn parse_into(&mut self, raw: &str) -> Result<(), ProfileError> {
        if raw.trim().is_empty() {
            return Ok(());
        }
        for pair in raw.split(',') {
            let pair = pair.trim();
            if pair.is_empty() {
                continue;
            }
            let Some((k, v)) = pair.split_once(':') else {
                return Err(ProfileError::Malformed(format!(
                    "invalid drop_counts entry '{pair}'"
                )));
            };
            let parsed: u64 = v.trim().parse().map_err(|_| {
                ProfileError::Malformed(format!("invalid drop count '{v}' for '{k}'"))
            })?;
            if let Some(kind) = PowerupKind::from_key(k.trim()) {
                self.counts[kind.index()] = parsed;
            }
        }
        Ok(())
    }
}

/// Summary of a single run's achievements used to evaluate challenges.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunSummary {
    pub wave_reached: u32,
    pub kills: u32,
    pub grazes: u32,
    pub powerups_collected: u32,
    pub bosses_defeated: u32,
    pub flawless_waves: u32,
    pub score: u64,
}

/// Persistent player profile tracking completed challenges, lifetime records, and Master Drop Sheet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    pub completed_mask: u32,
    pub best_score: u64,
    pub best_wave: u32,
    pub total_runs: u32,
    pub total_kills: u64,
    pub drop_ledger: DropLedger,
}

#[derive(Debug)]
pub enum ProfileError {
    Io(io::Error),
    Malformed(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "profile I/O error: {err}"),
            Self::Malformed(msg) => write!(f, "malformed profile save: {msg}"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl From<io::Error> for ProfileError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl Profile {
    #[must_use]
    pub fn is_completed(&self, challenge: ChallengeId) -> bool {
        (self.completed_mask & challenge.bit()) != 0
    }

    pub fn complete(&mut self, challenge: ChallengeId) -> bool {
        if self.is_completed(challenge) {
            false
        } else {
            self.completed_mask |= challenge.bit();
            true
        }
    }

    #[must_use]
    pub fn completed_count(&self) -> usize {
        ChallengeId::ALL
            .iter()
            .filter(|&&c| self.is_completed(c))
            .count()
    }

    pub fn evaluate_run(&mut self, summary: &RunSummary) -> Vec<ChallengeId> {
        let mut unlocked = Vec::new();
        let checks = [
            (ChallengeId::FirstBlood, summary.wave_reached >= 3),
            (ChallengeId::BulletDancer, summary.grazes >= 25),
            (ChallengeId::Hoarder, summary.powerups_collected >= 12),
            (ChallengeId::Kingslayer, summary.bosses_defeated >= 1),
            (ChallengeId::Untouchable, summary.flawless_waves >= 1),
            (ChallengeId::GrimReaper, summary.kills >= 50),
        ];

        for (challenge, met) in checks {
            if met && self.complete(challenge) {
                unlocked.push(challenge);
            }
        }
        unlocked
    }

    pub fn record_finished_run(&mut self, summary: &RunSummary) -> Vec<ChallengeId> {
        self.total_runs = self.total_runs.saturating_add(1);
        self.total_kills = self.total_kills.saturating_add(u64::from(summary.kills));
        if summary.score > self.best_score {
            self.best_score = summary.score;
        }
        if summary.wave_reached > self.best_wave {
            self.best_wave = summary.wave_reached;
        }
        self.evaluate_run(summary)
    }

    #[must_use]
    pub fn is_weapon_allowed_for_class(&self, class: ClassId, weapon: WeaponId) -> bool {
        let default_weapon = class_spec(class).starting_weapon;
        if weapon == default_weapon {
            return true;
        }

        match weapon {
            WeaponId::Sawblade => self.is_completed(ChallengeId::Kingslayer),
            WeaponId::Carbine | WeaponId::Scattergun => {
                self.is_completed(ChallengeId::FirstBlood)
                    || self.is_completed(ChallengeId::BulletDancer)
            }
            WeaponId::CinderLance | WeaponId::VoltCoil => {
                self.is_completed(ChallengeId::BulletDancer)
            }
        }
    }

    #[must_use]
    pub fn allowed_weapons_for_class(&self, class: ClassId) -> Vec<WeaponId> {
        WeaponId::ALL
            .iter()
            .copied()
            .filter(|&w| self.is_weapon_allowed_for_class(class, w))
            .collect()
    }

    #[must_use]
    pub fn starter_powerup_slots(&self) -> usize {
        usize::from(self.is_completed(ChallengeId::Hoarder))
            + usize::from(self.is_completed(ChallengeId::Untouchable))
    }

    #[must_use]
    pub fn overdrive_unlocked(&self) -> bool {
        self.is_completed(ChallengeId::GrimReaper)
    }

    pub fn validate_loadout(&self, loadout: &Loadout) -> Result<(), LoadoutError> {
        if !self.is_weapon_allowed_for_class(loadout.class, loadout.weapon) {
            return Err(LoadoutError::WeaponLocked {
                class: loadout.class,
                weapon: loadout.weapon,
            });
        }

        let max_slots = self.starter_powerup_slots();
        if loadout.starter_powerups.len() > max_slots {
            return Err(LoadoutError::TooManyStarterPowerups {
                requested: loadout.starter_powerups.len(),
                max_slots,
            });
        }

        for &kind in &loadout.starter_powerups {
            if kind == PowerupKind::PrismMedkit {
                return Err(LoadoutError::InvalidStarterPowerup(kind));
            }
        }

        if loadout.overdrive && !self.overdrive_unlocked() {
            return Err(LoadoutError::OverdriveLocked);
        }

        Ok(())
    }

    #[must_use]
    pub fn serialize(&self) -> String {
        let mut completed_keys = Vec::new();
        for challenge in ChallengeId::ALL {
            if self.is_completed(challenge) {
                completed_keys.push(challenge.key());
            }
        }
        format!(
            "version={SAVE_VERSION}\nbest_score={}\nbest_wave={}\ntotal_runs={}\ntotal_kills={}\nchallenges={}\ndrop_counts={}\n",
            self.best_score,
            self.best_wave,
            self.total_runs,
            self.total_kills,
            completed_keys.join(","),
            self.drop_ledger.serialize()
        )
    }

    pub fn parse(input: &str) -> Result<Self, ProfileError> {
        let mut profile = Self::default();
        let mut saw_version = false;

        for (line_idx, raw_line) in input.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(ProfileError::Malformed(format!(
                    "line {} missing '='",
                    line_idx + 1
                )));
            };
            let key = key.trim();
            let value = value.trim();

            match key {
                "version" => {
                    let v: u32 = value.parse().map_err(|_| {
                        ProfileError::Malformed(format!("invalid version '{value}'"))
                    })?;
                    if v != SAVE_VERSION {
                        return Err(ProfileError::Malformed(format!(
                            "unsupported save version {v} (expected {SAVE_VERSION})"
                        )));
                    }
                    saw_version = true;
                }
                "best_score" => {
                    profile.best_score = value.parse().map_err(|_| {
                        ProfileError::Malformed(format!("invalid best_score '{value}'"))
                    })?;
                }
                "best_wave" => {
                    profile.best_wave = value.parse().map_err(|_| {
                        ProfileError::Malformed(format!("invalid best_wave '{value}'"))
                    })?;
                }
                "total_runs" => {
                    profile.total_runs = value.parse().map_err(|_| {
                        ProfileError::Malformed(format!("invalid total_runs '{value}'"))
                    })?;
                }
                "total_kills" => {
                    profile.total_kills = value.parse().map_err(|_| {
                        ProfileError::Malformed(format!("invalid total_kills '{value}'"))
                    })?;
                }
                "challenges" if !value.is_empty() => {
                    for token in value.split(',') {
                        let token = token.trim();
                        if token.is_empty() {
                            continue;
                        }
                        if let Some(challenge) = ChallengeId::from_key(token) {
                            profile.complete(challenge);
                        }
                    }
                }
                "drop_counts" => {
                    profile.drop_ledger.parse_into(value)?;
                }
                _ => {}
            }
        }

        if !saw_version {
            return Err(ProfileError::Malformed(
                "missing required 'version' field".to_string(),
            ));
        }

        Ok(profile)
    }

    #[must_use]
    pub fn default_save_path() -> PathBuf {
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("splits").join("profile.sav");
            }
        }
        if let Ok(xdg) = env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("splits").join("profile.sav");
            }
        }
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("splits")
                    .join("profile.sav");
            }
        }
        PathBuf::from("splits_profile.sav")
    }

    pub fn load_or_default(path: &Path) -> Result<Self, ProfileError> {
        match fs::read_to_string(path) {
            Ok(content) => Self::parse(&content),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(ProfileError::Io(err)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), ProfileError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);
        fs::write(&tmp_path, self.serialize())?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}
