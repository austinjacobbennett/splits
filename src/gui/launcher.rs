//! Separate pre-launch Settings Launcher window (Resolution, Volume, Graphics) shown before the game loads.

#[cfg(not(target_arch = "wasm32"))]
use std::env;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::process::Command;

use macroquad::prelude::*;

use crate::domain::settings::{GameSettings, ParticleDensity, Resolution};
use crate::gui::audio::SoundBank;
use crate::gui::sprites::{build_icon_texture, build_window_icon};

pub struct LauncherConfig {
    pub save_path: PathBuf,
    pub settings_path: PathBuf,
    pub seed_override: Option<u64>,
}

/// Launches the compact, dedicated Pre-Launch Settings window.
pub fn run_launcher_window(cfg: LauncherConfig) {
    let conf = Conf {
        window_title: "SPLITS — Pre-Launch Settings".to_string(),
        window_width: 580,
        window_height: 700,
        window_resizable: false,
        fullscreen: false,
        icon: Some(build_window_icon()),
        ..Default::default()
    };

    macroquad::Window::from_config(conf, launcher_loop(cfg));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LauncherRow {
    Resolution,
    DisplayMode,
    Vsync,
    MasterVolume,
    SfxVolume,
    MusicVolume,
    Mute,
    CrtScanlines,
    BulletGlow,
    ScreenShake,
    HitFlash,
    ParticleDensity,
    Launch,
}

impl LauncherRow {
    const ALL: [Self; 13] = [
        Self::Resolution,
        Self::DisplayMode,
        Self::Vsync,
        Self::MasterVolume,
        Self::SfxVolume,
        Self::MusicVolume,
        Self::Mute,
        Self::CrtScanlines,
        Self::BulletGlow,
        Self::ScreenShake,
        Self::HitFlash,
        Self::ParticleDensity,
        Self::Launch,
    ];
}

async fn launcher_loop(cfg: LauncherConfig) {
    let icon_tex = build_icon_texture();
    let sound_bank = SoundBank::load().await;
    let mut settings = GameSettings::load_or_default(&cfg.settings_path).unwrap_or_default();
    let mut selected: usize = LauncherRow::ALL.len() - 1; // Default focus on LAUNCH GAME
    let mut status_msg: Option<String> = None;

    loop {
        clear_background(Color::from_rgba(14, 15, 24, 255));

        let sw = screen_width();
        let sh = screen_height();

        // Outer neon pixel border.
        draw_rectangle_lines(
            8.0,
            8.0,
            sw - 16.0,
            sh - 16.0,
            2.0,
            Color::from_rgba(56, 72, 118, 255),
        );

        // Header with 8-bit Split-Skull icon emblem.
        draw_texture_ex(
            &icon_tex,
            28.0,
            24.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(56.0, 56.0)),
                ..Default::default()
            },
        );
        draw_text(
            "SPLITS",
            98.0,
            52.0,
            38.0,
            Color::from_rgba(48, 238, 255, 255),
        );
        draw_text(
            "PRE-LAUNCH DISPLAY, AUDIO & GRAPHICS SETTINGS",
            98.0,
            74.0,
            15.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_line(
            24.0,
            92.0,
            sw - 24.0,
            92.0,
            1.0,
            Color::from_rgba(54, 66, 102, 255),
        );

        // Keyboard navigation.
        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            selected = (selected + LauncherRow::ALL.len() - 1) % LauncherRow::ALL.len();
            sound_bank.play_ui_blip(&settings);
        }
        if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            selected = (selected + 1) % LauncherRow::ALL.len();
            sound_bank.play_ui_blip(&settings);
        }

        let left_hit = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
        let right_hit = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
        let enter_hit = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);
        if is_key_pressed(KeyCode::Escape) {
            break;
        }

        let (mx, my) = mouse_position();
        let mouse_clicked = is_mouse_button_pressed(MouseButton::Left);
        let mouse_down = is_mouse_button_down(MouseButton::Left);

        // Section headers & rows.
        draw_section_header("DISPLAY", 26.0, 114.0);
        draw_section_header("AUDIO VOLUME", 26.0, 248.0);
        draw_section_header("GRAPHICS", 26.0, 412.0);

        let row_ys: [f32; 13] = [
            124.0, 158.0, 192.0, // Display
            258.0, 292.0, 326.0, 360.0, // Audio
            422.0, 456.0, 490.0, 524.0, 558.0, // Graphics
            612.0, // Launch button
        ];

        let mut should_launch = false;

        for (idx, row) in LauncherRow::ALL.iter().enumerate() {
            let y = row_ys[idx];
            if *row == LauncherRow::Launch {
                // Bottom action row: LAUNCH GAME + RESET + QUIT
                let launch_rect = Rect::new(26.0, y, 310.0, 46.0);
                let reset_rect = Rect::new(348.0, y, 114.0, 46.0);
                let quit_rect = Rect::new(474.0, y, 80.0, 46.0);

                let hover_launch = launch_rect.contains(vec2(mx, my));
                let is_sel = selected == idx || hover_launch;
                draw_rectangle(
                    launch_rect.x,
                    launch_rect.y,
                    launch_rect.w,
                    launch_rect.h,
                    if is_sel {
                        Color::from_rgba(72, 232, 142, 255)
                    } else {
                        Color::from_rgba(38, 152, 96, 255)
                    },
                );
                draw_text(
                    "▶  LAUNCH GAME",
                    launch_rect.x + 68.0,
                    launch_rect.y + 30.0,
                    24.0,
                    Color::from_rgba(12, 15, 22, 255),
                );

                let hover_reset = reset_rect.contains(vec2(mx, my));
                draw_rectangle(
                    reset_rect.x,
                    reset_rect.y,
                    reset_rect.w,
                    reset_rect.h,
                    if hover_reset {
                        Color::from_rgba(64, 78, 118, 255)
                    } else {
                        Color::from_rgba(36, 44, 72, 255)
                    },
                );
                draw_text(
                    "DEFAULTS",
                    reset_rect.x + 17.0,
                    reset_rect.y + 29.0,
                    18.0,
                    WHITE,
                );

                let hover_quit = quit_rect.contains(vec2(mx, my));
                draw_rectangle(
                    quit_rect.x,
                    quit_rect.y,
                    quit_rect.w,
                    quit_rect.h,
                    if hover_quit {
                        Color::from_rgba(178, 44, 68, 255)
                    } else {
                        Color::from_rgba(92, 32, 46, 255)
                    },
                );
                draw_text("QUIT", quit_rect.x + 20.0, quit_rect.y + 29.0, 18.0, WHITE);

                if (mouse_clicked && hover_launch) || (selected == idx && enter_hit) {
                    should_launch = true;
                }
                if mouse_clicked && hover_reset {
                    settings = GameSettings::default();
                    status_msg = Some("Settings reset to defaults.".to_string());
                    sound_bank.play_ui_blip(&settings);
                }
                if mouse_clicked && hover_quit {
                    return;
                }
                continue;
            }

            let row_rect = Rect::new(26.0, y, sw - 52.0, 30.0);
            let hovered = row_rect.contains(vec2(mx, my));
            if hovered && mouse_clicked {
                selected = idx;
            }
            let active = selected == idx;
            let bg = if active {
                Color::from_rgba(34, 42, 72, 255)
            } else if hovered {
                Color::from_rgba(24, 30, 50, 255)
            } else {
                Color::from_rgba(18, 21, 34, 255)
            };
            draw_rectangle(row_rect.x, row_rect.y, row_rect.w, row_rect.h, bg);
            if active {
                draw_rectangle_lines(
                    row_rect.x,
                    row_rect.y,
                    row_rect.w,
                    row_rect.h,
                    1.5,
                    Color::from_rgba(48, 238, 255, 255),
                );
            }

            let label_x = row_rect.x + 12.0;
            let val_x = row_rect.x + 260.0;
            let text_y = row_rect.y + 21.0;

            match row {
                LauncherRow::MasterVolume | LauncherRow::SfxVolume | LauncherRow::MusicVolume => {
                    let (label, vol_ref) = match row {
                        LauncherRow::MasterVolume => ("Master Volume", &mut settings.master_volume),
                        LauncherRow::SfxVolume => ("SFX Volume", &mut settings.sfx_volume),
                        _ => ("Music Volume", &mut settings.music_volume),
                    };
                    draw_text(label, label_x, text_y, 19.0, WHITE);

                    let track = Rect::new(val_x, row_rect.y + 8.0, 190.0, 14.0);
                    draw_rectangle(
                        track.x,
                        track.y,
                        track.w,
                        track.h,
                        Color::from_rgba(40, 48, 76, 255),
                    );
                    let frac = f32::from(*vol_ref) / 100.0;
                    draw_rectangle(
                        track.x,
                        track.y,
                        track.w * frac,
                        track.h,
                        Color::from_rgba(48, 238, 255, 255),
                    );
                    draw_text(
                        format!("{:>3}%", *vol_ref),
                        track.x + track.w + 12.0,
                        text_y,
                        18.0,
                        Color::from_rgba(255, 212, 59, 255),
                    );

                    let mut changed = false;
                    if mouse_down
                        && Rect::new(track.x - 6.0, row_rect.y, track.w + 12.0, row_rect.h)
                            .contains(vec2(mx, my))
                    {
                        selected = idx;
                        let new_v =
                            (((mx - track.x) / track.w).clamp(0.0, 1.0) * 100.0).round() as u8;
                        if new_v != *vol_ref {
                            *vol_ref = new_v;
                            changed = true;
                        }
                    } else if active && left_hit {
                        *vol_ref = vol_ref.saturating_sub(5);
                        changed = true;
                    } else if active && right_hit {
                        *vol_ref = (*vol_ref).saturating_add(5).min(100);
                        changed = true;
                    }
                    if changed && mouse_clicked || (changed && (left_hit || right_hit)) {
                        sound_bank.play_ui_blip(&settings);
                    }
                }
                _ => {
                    let delta = if (active && right_hit)
                        || (hovered && mouse_clicked)
                        || (active && enter_hit)
                    {
                        1_isize
                    } else if active && left_hit {
                        -1_isize
                    } else {
                        0_isize
                    };

                    if delta != 0 {
                        apply_launcher_delta(&mut settings, *row, delta);
                        sound_bank.play_ui_blip(&settings);
                    }

                    let (label, value, val_col) = launcher_row_display(&settings, *row);
                    draw_text(label, label_x, text_y, 19.0, WHITE);
                    draw_text(format!("<  {value}  >"), val_x, text_y, 19.0, val_col);
                }
            }
        }

        if let Some(ref msg) = status_msg {
            draw_text(
                msg,
                28.0,
                sh - 18.0,
                15.0,
                Color::from_rgba(255, 212, 59, 255),
            );
        } else {
            draw_text(
                "Click or use Arrow Keys to configure  •  Settings save automatically on launch",
                28.0,
                sh - 18.0,
                14.0,
                Color::from_rgba(130, 142, 174, 255),
            );
        }

        if should_launch {
            if let Err(err) = settings.save(&cfg.settings_path) {
                status_msg = Some(format!("Failed to save settings: {err}"));
            } else {
                match spawn_game_process(&cfg) {
                    Ok(()) => return,
                    Err(err) => status_msg = Some(format!("Failed to launch game window: {err}")),
                }
            }
        }

        next_frame().await;
    }
}

fn draw_section_header(title: &str, x: f32, y: f32) {
    draw_text(title, x, y, 16.0, Color::from_rgba(148, 172, 232, 255));
}

fn apply_launcher_delta(settings: &mut GameSettings, row: LauncherRow, delta: isize) {
    match row {
        LauncherRow::Resolution => {
            let cur = Resolution::ALL
                .iter()
                .position(|&r| r == settings.resolution)
                .unwrap_or(1);
            let next = ((cur as isize + delta).rem_euclid(Resolution::ALL.len() as isize)) as usize;
            settings.resolution = Resolution::ALL[next];
        }
        LauncherRow::DisplayMode => settings.fullscreen = !settings.fullscreen,
        LauncherRow::Vsync => settings.vsync = !settings.vsync,
        LauncherRow::Mute => settings.muted = !settings.muted,
        LauncherRow::CrtScanlines => settings.crt_scanlines = !settings.crt_scanlines,
        LauncherRow::BulletGlow => settings.bullet_glow = !settings.bullet_glow,
        LauncherRow::ScreenShake => settings.screen_shake = !settings.screen_shake,
        LauncherRow::HitFlash => settings.hit_flash = !settings.hit_flash,
        LauncherRow::ParticleDensity => {
            let cur = ParticleDensity::ALL
                .iter()
                .position(|&p| p == settings.particle_density)
                .unwrap_or(2);
            let next =
                ((cur as isize + delta).rem_euclid(ParticleDensity::ALL.len() as isize)) as usize;
            settings.particle_density = ParticleDensity::ALL[next];
        }
        LauncherRow::MasterVolume
        | LauncherRow::SfxVolume
        | LauncherRow::MusicVolume
        | LauncherRow::Launch => {}
    }
}

fn launcher_row_display(
    settings: &GameSettings,
    row: LauncherRow,
) -> (&'static str, String, Color) {
    let on_col = Color::from_rgba(72, 232, 142, 255);
    let off_col = Color::from_rgba(148, 156, 184, 255);
    let accent = Color::from_rgba(255, 212, 59, 255);

    match row {
        LauncherRow::Resolution => (
            "Resolution",
            settings.resolution.label().to_string(),
            accent,
        ),
        LauncherRow::DisplayMode => (
            "Window Mode",
            if settings.fullscreen {
                "Fullscreen".to_string()
            } else {
                "Windowed".to_string()
            },
            accent,
        ),
        LauncherRow::Vsync => (
            "VSync",
            if settings.vsync { "ON" } else { "OFF" }.to_string(),
            if settings.vsync { on_col } else { off_col },
        ),
        LauncherRow::Mute => (
            "Mute All Audio",
            if settings.muted { "MUTED" } else { "OFF" }.to_string(),
            if settings.muted {
                Color::from_rgba(255, 72, 96, 255)
            } else {
                on_col
            },
        ),
        LauncherRow::CrtScanlines => (
            "CRT Scanlines",
            if settings.crt_scanlines { "ON" } else { "OFF" }.to_string(),
            if settings.crt_scanlines {
                on_col
            } else {
                off_col
            },
        ),
        LauncherRow::BulletGlow => (
            "Bullet Glow Halos",
            if settings.bullet_glow { "ON" } else { "OFF" }.to_string(),
            if settings.bullet_glow {
                on_col
            } else {
                off_col
            },
        ),
        LauncherRow::ScreenShake => (
            "Screen Shake",
            if settings.screen_shake { "ON" } else { "OFF" }.to_string(),
            if settings.screen_shake {
                on_col
            } else {
                off_col
            },
        ),
        LauncherRow::HitFlash => (
            "Damage Hit Flash",
            if settings.hit_flash { "ON" } else { "OFF" }.to_string(),
            if settings.hit_flash { on_col } else { off_col },
        ),
        LauncherRow::ParticleDensity => (
            "Particle Density",
            settings.particle_density.label().to_string(),
            accent,
        ),
        LauncherRow::MasterVolume
        | LauncherRow::SfxVolume
        | LauncherRow::MusicVolume
        | LauncherRow::Launch => ("", String::new(), WHITE),
    }
}

/// Spawns the separate main Game window (`splits --game`) carrying forward CLI paths & seed.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_game_process(cfg: &LauncherConfig) -> std::io::Result<()> {
    let exe = env::current_exe()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--game")
        .arg("--save-path")
        .arg(&cfg.save_path)
        .arg("--settings-path")
        .arg(&cfg.settings_path);
    if let Some(seed) = cfg.seed_override {
        cmd.arg("--seed").arg(seed.to_string());
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn spawn_game_process(_cfg: &LauncherConfig) -> std::io::Result<()> {
    Ok(())
}

/// Spawns the separate Pre-Launch Settings window (`splits`) from inside the game.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_launcher_process(cfg: &LauncherConfig) -> std::io::Result<()> {
    let exe = env::current_exe()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--save-path")
        .arg(&cfg.save_path)
        .arg("--settings-path")
        .arg(&cfg.settings_path);
    if let Some(seed) = cfg.seed_override {
        cmd.arg("--seed").arg(seed.to_string());
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn spawn_launcher_process(_cfg: &LauncherConfig) -> std::io::Result<()> {
    Ok(())
}
