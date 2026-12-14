//! Persistent display, audio volume, and graphics settings configured in the pre-launch window.

use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    R960x540,
    R1280x720,
    R1600x900,
    R1920x1080,
}

impl Resolution {
    pub const ALL: [Self; 4] = [
        Self::R960x540,
        Self::R1280x720,
        Self::R1600x900,
        Self::R1920x1080,
    ];

    #[must_use]
    pub const fn dimensions(self) -> (i32, i32) {
        match self {
            Self::R960x540 => (960, 540),
            Self::R1280x720 => (1280, 720),
            Self::R1600x900 => (1600, 900),
            Self::R1920x1080 => (1920, 1080),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::R960x540 => "960 x 540",
            Self::R1280x720 => "1280 x 720 (HD)",
            Self::R1600x900 => "1600 x 900",
            Self::R1920x1080 => "1920 x 1080 (FHD)",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::R960x540 => "960x540",
            Self::R1280x720 => "1280x720",
            Self::R1600x900 => "1600x900",
            Self::R1920x1080 => "1920x1080",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "960x540" => Some(Self::R960x540),
            "1280x720" => Some(Self::R1280x720),
            "1600x900" => Some(Self::R1600x900),
            "1920x1080" => Some(Self::R1920x1080),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleDensity {
    Low,
    Medium,
    High,
}

impl ParticleDensity {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// Fraction of simulation particles drawn by the graphics renderer.
    #[must_use]
    pub const fn draw_step(self) -> usize {
        match self {
            Self::Low => 3,
            Self::Medium => 2,
            Self::High => 1,
        }
    }
}

/// Complete user-configurable launcher settings for display, audio, and graphics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSettings {
    pub resolution: Resolution,
    pub fullscreen: bool,
    pub vsync: bool,
    /// Master volume in `0..=100`.
    pub master_volume: u8,
    /// Sound effects volume in `0..=100`.
    pub sfx_volume: u8,
    /// Chiptune music volume in `0..=100`.
    pub music_volume: u8,
    pub muted: bool,
    pub crt_scanlines: bool,
    pub bullet_glow: bool,
    pub screen_shake: bool,
    pub hit_flash: bool,
    pub particle_density: ParticleDensity,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            resolution: Resolution::R1280x720,
            fullscreen: false,
            vsync: true,
            master_volume: 80,
            sfx_volume: 85,
            music_volume: 55,
            muted: false,
            crt_scanlines: true,
            bullet_glow: true,
            screen_shake: true,
            hit_flash: true,
            particle_density: ParticleDensity::High,
        }
    }
}

#[derive(Debug)]
pub enum SettingsError {
    Io(io::Error),
    Malformed(String),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "settings I/O error: {err}"),
            Self::Malformed(msg) => write!(f, "malformed settings file: {msg}"),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<io::Error> for SettingsError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl GameSettings {
    /// Effective SFX gain in `0.0..=1.0`.
    #[must_use]
    pub fn effective_sfx_gain(&self) -> f32 {
        if self.muted {
            return 0.0;
        }
        (f32::from(self.master_volume.min(100)) / 100.0)
            * (f32::from(self.sfx_volume.min(100)) / 100.0)
    }

    /// Effective Music gain in `0.0..=1.0`.
    #[must_use]
    pub fn effective_music_gain(&self) -> f32 {
        if self.muted {
            return 0.0;
        }
        (f32::from(self.master_volume.min(100)) / 100.0)
            * (f32::from(self.music_volume.min(100)) / 100.0)
    }

    #[must_use]
    pub fn serialize(&self) -> String {
        format!(
            "version={SETTINGS_VERSION}\n\
             resolution={}\n\
             fullscreen={}\n\
             vsync={}\n\
             master_volume={}\n\
             sfx_volume={}\n\
             music_volume={}\n\
             muted={}\n\
             crt_scanlines={}\n\
             bullet_glow={}\n\
             screen_shake={}\n\
             hit_flash={}\n\
             particle_density={}\n",
            self.resolution.key(),
            self.fullscreen,
            self.vsync,
            self.master_volume.min(100),
            self.sfx_volume.min(100),
            self.music_volume.min(100),
            self.muted,
            self.crt_scanlines,
            self.bullet_glow,
            self.screen_shake,
            self.hit_flash,
            self.particle_density.key(),
        )
    }

    pub fn parse(input: &str) -> Result<Self, SettingsError> {
        let mut settings = Self::default();
        let mut saw_version = false;

        for (line_idx, raw) in input.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(SettingsError::Malformed(format!(
                    "line {} missing '='",
                    line_idx + 1
                )));
            };
            let key = key.trim();
            let value = value.trim();

            match key {
                "version" => {
                    let v: u32 = value.parse().map_err(|_| {
                        SettingsError::Malformed(format!("invalid version '{value}'"))
                    })?;
                    if v != SETTINGS_VERSION {
                        return Err(SettingsError::Malformed(format!(
                            "unsupported settings version {v}"
                        )));
                    }
                    saw_version = true;
                }
                "resolution" => {
                    settings.resolution = Resolution::from_key(value).ok_or_else(|| {
                        SettingsError::Malformed(format!("invalid resolution '{value}'"))
                    })?;
                }
                "fullscreen" => settings.fullscreen = parse_bool(key, value)?,
                "vsync" => settings.vsync = parse_bool(key, value)?,
                "master_volume" => settings.master_volume = parse_volume(key, value)?,
                "sfx_volume" => settings.sfx_volume = parse_volume(key, value)?,
                "music_volume" => settings.music_volume = parse_volume(key, value)?,
                "muted" => settings.muted = parse_bool(key, value)?,
                "crt_scanlines" => settings.crt_scanlines = parse_bool(key, value)?,
                "bullet_glow" => settings.bullet_glow = parse_bool(key, value)?,
                "screen_shake" => settings.screen_shake = parse_bool(key, value)?,
                "hit_flash" => settings.hit_flash = parse_bool(key, value)?,
                "particle_density" => {
                    settings.particle_density =
                        ParticleDensity::from_key(value).ok_or_else(|| {
                            SettingsError::Malformed(format!("invalid particle_density '{value}'"))
                        })?;
                }
                _ => {}
            }
        }

        if !saw_version {
            return Err(SettingsError::Malformed(
                "missing required 'version' field".to_string(),
            ));
        }

        Ok(settings)
    }

    #[must_use]
    pub fn default_settings_path() -> PathBuf {
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("splits").join("settings.cfg");
            }
        }
        if let Ok(xdg) = env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("splits").join("settings.cfg");
            }
        }
        if let Ok(home) = env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("splits")
                    .join("settings.cfg");
            }
        }
        PathBuf::from("splits_settings.cfg")
    }

    pub fn load_or_default(path: &Path) -> Result<Self, SettingsError> {
        match fs::read_to_string(path) {
            Ok(content) => Self::parse(&content),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(SettingsError::Io(err)),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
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

fn parse_bool(key: &str, value: &str) -> Result<bool, SettingsError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(SettingsError::Malformed(format!(
            "invalid boolean for {key}: '{value}'"
        ))),
    }
}

fn parse_volume(key: &str, value: &str) -> Result<u8, SettingsError> {
    let parsed: u8 = value
        .parse()
        .map_err(|_| SettingsError::Malformed(format!("invalid volume for {key}: '{value}'")))?;
    Ok(parsed.min(100))
}
