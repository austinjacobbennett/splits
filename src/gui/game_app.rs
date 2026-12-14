//! Native 2D 8-bit pixel-art Game window backed by the deterministic `src/domain/` simulation.

use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::*;

use crate::domain::config::{
    challenge_spec, class_spec, powerup_spec, weapon_spec, ARENA_HEIGHT, ARENA_WIDTH, FIXED_DT,
};
use crate::domain::engine;
use crate::domain::profile::Profile;
use crate::domain::settings::GameSettings;
use crate::domain::state::{EnemyBulletStyle, GameState, ParticleKind};
use crate::domain::types::{
    ChallengeId, ClassId, EnemyKind, Loadout, MoveInput, PowerupKind, WeaponId,
};
use crate::gui::audio::SoundBank;
use crate::gui::launcher::{spawn_launcher_process, LauncherConfig};
use crate::gui::sprites::{build_window_icon, SpriteAtlas};

const VIRTUAL_W: f32 = 1280.0;
const VIRTUAL_H: f32 = 720.0;

const ARENA_X: f32 = 24.0;
const ARENA_Y: f32 = 54.0;
const ARENA_PX_W: f32 = 918.0;
const ARENA_PX_H: f32 = 594.0;
const HUD_X: f32 = 958.0;
const HUD_W: f32 = 298.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuiScreen {
    Title,
    Loadout,
    Challenges,
    Playing,
    Paused,
    GameOver,
}

/// Opens the native 8-bit Game Window configured by `settings.cfg`.
pub fn run_game_window(cfg: LauncherConfig) {
    let settings = GameSettings::load_or_default(&cfg.settings_path).unwrap_or_default();
    let (w, h) = settings.resolution.dimensions();

    let conf = Conf {
        window_title: "SPLITS — 8-Bit Roguelike Bullet-Hell Zombie Shooter".to_string(),
        window_width: w,
        window_height: h,
        fullscreen: settings.fullscreen,
        window_resizable: true,
        icon: Some(build_window_icon()),
        platform: miniquad::conf::Platform {
            swap_interval: Some(if settings.vsync { 1 } else { 0 }),
            ..Default::default()
        },
        ..Default::default()
    };

    macroquad::Window::from_config(conf, game_loop(cfg, settings));
}

struct GuiApp {
    cfg: LauncherConfig,
    settings: GameSettings,
    profile: Profile,
    screen: GuiScreen,
    title_index: usize,
    loadout_row: usize,
    loadout: Loadout,
    starter_slots: [Option<PowerupKind>; 2],
    loadout_error: Option<String>,
    game: Option<GameState>,
    accumulator: f32,
    focus_toggled: bool,
    anim_time: f32,
    should_quit: bool,
    reopen_launcher: bool,
}

impl GuiApp {
    fn new(cfg: LauncherConfig, settings: GameSettings) -> Self {
        let profile = Profile::load_or_default(&cfg.save_path).unwrap_or_default();
        Self {
            cfg,
            settings,
            profile,
            screen: GuiScreen::Title,
            title_index: 0,
            loadout_row: 0,
            loadout: Loadout::default_for_class(ClassId::Ranger),
            starter_slots: [None, None],
            loadout_error: None,
            game: None,
            accumulator: 0.0,
            focus_toggled: false,
            anim_time: 0.0,
            should_quit: false,
            reopen_launcher: false,
        }
    }

    fn sync_starter_powerups(&mut self) {
        let max_slots = self.profile.starter_powerup_slots();
        self.loadout.starter_powerups = self
            .starter_slots
            .iter()
            .take(max_slots)
            .flatten()
            .copied()
            .collect();
    }

    fn sanitize_loadout(&mut self) {
        if !self
            .profile
            .is_weapon_allowed_for_class(self.loadout.class, self.loadout.weapon)
        {
            self.loadout.weapon = class_spec(self.loadout.class).starting_weapon;
        }
        let max_slots = self.profile.starter_powerup_slots();
        for slot in self.starter_slots.iter_mut().skip(max_slots) {
            *slot = None;
        }
        self.sync_starter_powerups();
        if !self.profile.overdrive_unlocked() {
            self.loadout.overdrive = false;
        }
    }

    fn start_run(&mut self) {
        if let Err(err) = self.profile.validate_loadout(&self.loadout) {
            self.loadout_error = Some(err.to_string());
            return;
        }
        let seed = self.cfg.seed_override.unwrap_or_else(generate_seed);
        self.game = Some(GameState::new(
            self.loadout.clone(),
            seed,
            self.profile.completed_mask,
        ));
        self.accumulator = 0.0;
        self.focus_toggled = false;
        self.screen = GuiScreen::Playing;
    }

    fn finalize_run(&mut self) {
        if let Some(ref mut game) = self.game {
            let newly = self.profile.record_finished_run(&game.summary);
            for ch in newly {
                if !game.unlocked_this_run.contains(&ch) {
                    game.unlocked_this_run.push(ch);
                }
            }
            let _ = self.profile.save(&self.cfg.save_path);
        }
        self.screen = GuiScreen::GameOver;
    }
}

async fn game_loop(cfg: LauncherConfig, settings: GameSettings) {
    let sprites = SpriteAtlas::load();
    let mut sounds = SoundBank::load().await;
    let mut app = GuiApp::new(cfg, settings);
    sounds.sync_music(&app.settings);

    loop {
        let dt = get_frame_time().min(0.1);
        app.anim_time += dt;

        // Letterboxed 1280x720 virtual camera so every resolution scales cleanly without stretching.
        let (scale, off_x, off_y) = compute_viewport();
        let (raw_mx, raw_my) = mouse_position();
        let vm = vec2((raw_mx - off_x) / scale, (raw_my - off_y) / scale);
        let clicked = is_mouse_button_pressed(MouseButton::Left);

        set_camera(&Camera2D {
            zoom: vec2(
                2.0 / VIRTUAL_W * (scale * VIRTUAL_W / screen_width()),
                -2.0 / VIRTUAL_H * (scale * VIRTUAL_H / screen_height()),
            ),
            target: vec2(VIRTUAL_W * 0.5, VIRTUAL_H * 0.5),
            ..Default::default()
        });

        clear_background(Color::from_rgba(10, 11, 18, 255));

        match app.screen {
            GuiScreen::Title => {
                update_and_draw_title(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::Loadout => {
                update_and_draw_loadout(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::Challenges => {
                update_and_draw_challenges(&mut app, &sounds, vm, clicked);
            }
            GuiScreen::Playing => {
                step_gameplay(&mut app, &sounds, dt);
                draw_gameplay_scene(&app, &sprites, false);
            }
            GuiScreen::Paused => {
                draw_gameplay_scene(&app, &sprites, true);
                update_pause_overlay(&mut app, &sounds, vm, clicked);
            }
            GuiScreen::GameOver => {
                update_and_draw_game_over(&mut app, &sounds, vm, clicked);
            }
        }

        // Optional CRT Scanlines across the entire virtual display!
        if app.settings.crt_scanlines {
            draw_crt_scanlines();
        }

        if app.reopen_launcher {
            let _ = spawn_launcher_process(&app.cfg);
            break;
        }
        if app.should_quit {
            break;
        }

        next_frame().await;
    }
}

fn compute_viewport() -> (f32, f32, f32) {
    let sw = screen_width().max(1.0);
    let sh = screen_height().max(1.0);
    let scale = (sw / VIRTUAL_W).min(sh / VIRTUAL_H);
    let off_x = (sw - VIRTUAL_W * scale) * 0.5;
    let off_y = (sh - VIRTUAL_H * scale) * 0.5;
    (scale, off_x, off_y)
}

fn update_and_draw_title(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    // Animated dark 8-bit starfield + bullet sparks.
    for i in 0..36 {
        let sx = ((i as f32 * 97.0 + app.anim_time * 32.0) % (VIRTUAL_W - 40.0)) + 20.0;
        let sy = ((i as f32 * 53.0) % (VIRTUAL_H - 40.0)) + 20.0;
        let col = if i % 4 == 0 {
            Color::from_rgba(255, 62, 168, 170)
        } else {
            Color::from_rgba(68, 82, 126, 150)
        };
        draw_rectangle(sx, sy, 4.0, 4.0, col);
    }

    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    // Centered pixel-art emblem + big retro title.
    draw_texture_ex(
        &sprites.icon,
        VIRTUAL_W * 0.5 - 245.0,
        74.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(96.0, 96.0)),
            ..Default::default()
        },
    );
    draw_text(
        "SPLITS",
        VIRTUAL_W * 0.5 - 122.0,
        148.0,
        96.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "8-BIT ROGUELIKE BULLET-HELL ZOMBIE SHOOTER",
        VIRTUAL_W * 0.5 - 238.0,
        196.0,
        22.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    let items = [
        (
            "PLAY / LOADOUT",
            "Pick class, mix unlocked starting weapons & launch",
        ),
        (
            "CHALLENGES & UNLOCKS",
            "Track goals that unlock starting flexibility",
        ),
        (
            "SETTINGS (LAUNCHER)",
            "Re-open Resolution, Volume & Graphics window",
        ),
        ("QUIT", "Exit SPLITS"),
    ];

    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.title_index = (app.title_index + items.len() - 1) % items.len();
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
        app.title_index = (app.title_index + 1) % items.len();
        sounds.play_ui_blip(&app.settings);
    }

    let mut activate: Option<usize> = None;
    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
        activate = Some(app.title_index);
    }
    if is_key_pressed(KeyCode::Q) {
        app.should_quit = true;
    }

    for (idx, (label, desc)) in items.iter().enumerate() {
        let rect = Rect::new(260.0, 252.0 + (idx as f32) * 70.0, 760.0, 56.0);
        let hovered = rect.contains(vm);
        if hovered {
            app.title_index = idx;
            if clicked {
                activate = Some(idx);
            }
        }
        let sel = app.title_index == idx;
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if sel {
                Color::from_rgba(36, 46, 82, 255)
            } else {
                Color::from_rgba(18, 21, 34, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                Color::from_rgba(48, 58, 92, 255)
            },
        );
        let prefix = if sel { "▶ " } else { "  " };
        draw_text(
            format!("{prefix}{label}"),
            rect.x + 18.0,
            rect.y + 36.0,
            24.0,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                WHITE
            },
        );
        draw_text(
            desc,
            rect.x + 330.0,
            rect.y + 34.0,
            17.0,
            Color::from_rgba(154, 166, 198, 255),
        );
    }

    // Lifetime records strip.
    draw_rectangle(
        140.0,
        568.0,
        1000.0,
        88.0,
        Color::from_rgba(18, 20, 32, 255),
    );
    draw_rectangle_lines(
        140.0,
        568.0,
        1000.0,
        88.0,
        2.0,
        Color::from_rgba(64, 78, 118, 255),
    );
    draw_text(
        format!(
            "BEST SCORE: {}    •    BEST WAVE: {}    •    LIFETIME KILLS: {}    •    CHALLENGES: {}/{}",
            app.profile.best_score,
            app.profile.best_wave,
            app.profile.total_kills,
            app.profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        170.0,
        604.0,
        22.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "WASD / Arrows: Move (Auto-Aim)  •  Hold Shift or Space: Focus-Slow (Tight Hitbox)  •  P / Esc: Pause",
        170.0,
        636.0,
        17.0,
        Color::from_rgba(148, 160, 192, 255),
    );

    if let Some(choice) = activate {
        sounds.play_ui_blip(&app.settings);
        match choice {
            0 => {
                app.sanitize_loadout();
                app.loadout_error = None;
                app.screen = GuiScreen::Loadout;
            }
            1 => app.screen = GuiScreen::Challenges,
            2 => app.reopen_launcher = true,
            _ => app.should_quit = true,
        }
    }
}

fn update_and_draw_loadout(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "PRE-RUN LOADOUT",
        42.0,
        66.0,
        38.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "Click or use Arrow Keys to customize  •  Esc to return",
        380.0,
        62.0,
        19.0,
        Color::from_rgba(150, 162, 196, 255),
    );

    if is_key_pressed(KeyCode::Escape) {
        app.screen = GuiScreen::Title;
        sounds.play_ui_blip(&app.settings);
        return;
    }
    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.loadout_row = (app.loadout_row + 5) % 6;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
        app.loadout_row = (app.loadout_row + 1) % 6;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }

    let left = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
    let right = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
    let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    let allowed_weapons = app.profile.allowed_weapons_for_class(app.loadout.class);
    let slots = app.profile.starter_powerup_slots();

    let rows: [(&str, String, String, Color); 6] = [
        (
            "CLASS",
            format!("<  {}  >", c_spec.name),
            format!(
                "Default Weapon: {}",
                weapon_spec(c_spec.starting_weapon).name
            ),
            Color::from_rgba(48, 238, 255, 255),
        ),
        (
            "WEAPON",
            format!("<  {}  >", w_spec.name),
            if allowed_weapons.len() > 1 {
                format!(
                    "LOADOUT MIXING UNLOCKED ({}/{})",
                    allowed_weapons.len(),
                    WeaponId::ALL.len()
                )
            } else {
                "Class-locked — complete First Blood / Bullet Dancer to mix".to_string()
            },
            if allowed_weapons.len() > 1 {
                Color::from_rgba(255, 224, 78, 255)
            } else {
                Color::from_rgba(148, 156, 184, 255)
            },
        ),
        (
            "POWER #1",
            if slots >= 1 {
                format!(
                    "<  {}  >",
                    app.starter_slots[0].map_or("None", |k| powerup_spec(k).name)
                )
            } else {
                "[LOCKED]".to_string()
            },
            if slots >= 1 {
                "Equipped before Wave 1 (Hoarder unlocked)".to_string()
            } else {
                "Unlock: Collect 12 powerups in 1 run (Hoarder)".to_string()
            },
            if slots >= 1 {
                Color::from_rgba(72, 232, 142, 255)
            } else {
                Color::from_rgba(122, 128, 152, 255)
            },
        ),
        (
            "POWER #2",
            if slots >= 2 {
                format!(
                    "<  {}  >",
                    app.starter_slots[1].map_or("None", |k| powerup_spec(k).name)
                )
            } else {
                "[LOCKED]".to_string()
            },
            if slots >= 2 {
                "2nd starter powerup (Untouchable unlocked)".to_string()
            } else {
                "Unlock: Clear any wave without damage (Untouchable)".to_string()
            },
            if slots >= 2 {
                Color::from_rgba(72, 232, 142, 255)
            } else {
                Color::from_rgba(122, 128, 152, 255)
            },
        ),
        (
            "OVERDRIVE",
            if app.profile.overdrive_unlocked() {
                if app.loadout.overdrive {
                    "<  ON (2x SCORE)  >".to_string()
                } else {
                    "<  OFF  >".to_string()
                }
            } else {
                "[LOCKED]".to_string()
            },
            if app.profile.overdrive_unlocked() {
                "Faster waves, +50% powerup drops, 2x score".to_string()
            } else {
                "Unlock: Slay 50 zombies in 1 run (Grim Reaper)".to_string()
            },
            if app.profile.overdrive_unlocked() {
                Color::from_rgba(255, 212, 59, 255)
            } else {
                Color::from_rgba(122, 128, 152, 255)
            },
        ),
        (
            "START",
            "▶  ENTER THE GRAVEYARD  ◀".to_string(),
            "Press Enter or Click to start Wave 1".to_string(),
            Color::from_rgba(72, 232, 142, 255),
        ),
    ];

    for (idx, (label, val, sub, col)) in rows.iter().enumerate() {
        let rect = Rect::new(42.0, 102.0 + (idx as f32) * 86.0, 680.0, 74.0);
        let hovered = rect.contains(vm);
        if hovered {
            app.loadout_row = idx;
        }
        let sel = app.loadout_row == idx;

        let bg = if idx == 5 && sel {
            Color::from_rgba(52, 198, 118, 255)
        } else if sel {
            Color::from_rgba(36, 46, 82, 255)
        } else {
            Color::from_rgba(18, 21, 34, 255)
        };
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, bg);
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                Color::from_rgba(48, 58, 92, 255)
            },
        );

        if idx == 5 {
            let fg = if sel {
                Color::from_rgba(12, 14, 22, 255)
            } else {
                *col
            };
            draw_text(val, rect.x + 170.0, rect.y + 36.0, 28.0, fg);
            draw_text(sub, rect.x + 190.0, rect.y + 60.0, 16.0, fg);
        } else {
            draw_text(label, rect.x + 18.0, rect.y + 34.0, 22.0, WHITE);
            draw_text(val, rect.x + 175.0, rect.y + 34.0, 24.0, *col);
            draw_text(
                sub,
                rect.x + 18.0,
                rect.y + 60.0,
                16.0,
                Color::from_rgba(148, 160, 192, 255),
            );
        }

        let delta = if (sel && right) || (hovered && clicked) || (sel && enter) {
            1_isize
        } else if sel && left {
            -1_isize
        } else {
            0_isize
        };
        if delta != 0 {
            adjust_gui_loadout(app, idx, delta);
            sounds.play_ui_blip(&app.settings);
        }
    }

    // Right inspector card with 8-bit pixel portrait.
    draw_rectangle(
        748.0,
        102.0,
        488.0,
        504.0,
        Color::from_rgba(18, 21, 34, 255),
    );
    draw_rectangle_lines(
        748.0,
        102.0,
        488.0,
        504.0,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    draw_texture_ex(
        sprites.class_sprite(app.loadout.class),
        776.0,
        128.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(96.0, 96.0)),
            ..Default::default()
        },
    );
    draw_text(
        format!("{} [{}]", c_spec.name.to_uppercase(), c_spec.tag),
        894.0,
        158.0,
        30.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        format!("HP: {}   SPEED: {:.1}", c_spec.max_hp, c_spec.move_speed),
        894.0,
        190.0,
        20.0,
        Color::from_rgba(255, 76, 102, 255),
    );
    draw_text(
        format!(
            "MAGNET: {:.1}m   FOCUS: {:.0}%",
            c_spec.magnet_radius,
            c_spec.focus_speed_mult * 100.0
        ),
        894.0,
        218.0,
        19.0,
        Color::from_rgba(124, 224, 255, 255),
    );

    draw_text(
        format!("PASSIVE: {}", c_spec.passive_name),
        776.0,
        268.0,
        22.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text_wrapped(
        c_spec.passive_desc,
        776.0,
        296.0,
        430.0,
        18.0,
        Color::from_rgba(182, 194, 224, 255),
    );

    draw_line(
        772.0,
        356.0,
        1212.0,
        356.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("WEAPON: {}", w_spec.name),
        776.0,
        392.0,
        24.0,
        Color::from_rgba(255, 224, 78, 255),
    );
    draw_text_wrapped(
        w_spec.description,
        776.0,
        420.0,
        430.0,
        18.0,
        Color::from_rgba(182, 194, 224, 255),
    );
    draw_text(
        format!(
            "DMG: {:.0}   •   PELLETS: {}   •   RATE: {:.1}/s",
            w_spec.damage,
            w_spec.pellets,
            1.0 / w_spec.fire_interval
        ),
        776.0,
        494.0,
        20.0,
        WHITE,
    );
    draw_text(
        format!(
            "CHALLENGES COMPLETED: {}/{}",
            app.profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        776.0,
        558.0,
        22.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    if let Some(ref err) = app.loadout_error {
        draw_rectangle(
            42.0,
            628.0,
            1194.0,
            44.0,
            Color::from_rgba(104, 24, 38, 255),
        );
        draw_text(err, 60.0, 656.0, 20.0, WHITE);
    }
}

fn adjust_gui_loadout(app: &mut GuiApp, row: usize, delta: isize) {
    app.loadout_error = None;
    match row {
        0 => {
            let cur = ClassId::ALL
                .iter()
                .position(|&c| c == app.loadout.class)
                .unwrap_or(0);
            let next = ((cur as isize + delta).rem_euclid(ClassId::ALL.len() as isize)) as usize;
            app.loadout.class = ClassId::ALL[next];
            if !app
                .profile
                .is_weapon_allowed_for_class(app.loadout.class, app.loadout.weapon)
            {
                app.loadout.weapon = class_spec(app.loadout.class).starting_weapon;
            }
        }
        1 => {
            let allowed = app.profile.allowed_weapons_for_class(app.loadout.class);
            if allowed.len() <= 1 {
                app.loadout_error = Some(
                    "Weapon locked to class! Complete First Blood or Bullet Dancer to mix weapons."
                        .to_string(),
                );
                return;
            }
            let cur = allowed
                .iter()
                .position(|&w| w == app.loadout.weapon)
                .unwrap_or(0);
            let next = ((cur as isize + delta).rem_euclid(allowed.len() as isize)) as usize;
            app.loadout.weapon = allowed[next];
        }
        2 | 3 => {
            let slot_idx = row - 2;
            if slot_idx >= app.profile.starter_powerup_slots() {
                app.loadout_error = Some(
                    "Starter powerup slot locked! Complete Hoarder / Untouchable challenges."
                        .to_string(),
                );
                return;
            }
            let mut opts: Vec<Option<PowerupKind>> =
                Vec::with_capacity(PowerupKind::STACKABLE.len() + 1);
            opts.push(None);
            for &p in &PowerupKind::STACKABLE {
                opts.push(Some(p));
            }
            let cur = opts
                .iter()
                .position(|&o| o == app.starter_slots[slot_idx])
                .unwrap_or(0);
            let next = ((cur as isize + delta).rem_euclid(opts.len() as isize)) as usize;
            app.starter_slots[slot_idx] = opts[next];
            app.sync_starter_powerups();
        }
        4 => {
            if app.profile.overdrive_unlocked() {
                app.loadout.overdrive = !app.loadout.overdrive;
            } else {
                app.loadout_error = Some(
                    "Overdrive locked! Slay 50 zombies in one run (Grim Reaper) to unlock."
                        .to_string(),
                );
            }
        }
        _ => app.start_run(),
    }
}

fn update_and_draw_challenges(app: &mut GuiApp, sounds: &SoundBank, vm: Vec2, clicked: bool) {
    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "CHALLENGES & STARTING FLEXIBILITY ({}/{})",
            app.profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        46.0,
        68.0,
        36.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    for (idx, ch) in ChallengeId::ALL.iter().enumerate() {
        let spec = challenge_spec(*ch);
        let done = app.profile.is_completed(*ch);
        let y = 104.0 + (idx as f32) * 86.0;
        draw_rectangle(
            46.0,
            y,
            VIRTUAL_W - 92.0,
            74.0,
            if done {
                Color::from_rgba(24, 44, 32, 255)
            } else {
                Color::from_rgba(18, 21, 34, 255)
            },
        );
        draw_rectangle_lines(
            46.0,
            y,
            VIRTUAL_W - 92.0,
            74.0,
            2.0,
            if done {
                Color::from_rgba(255, 212, 59, 255)
            } else {
                Color::from_rgba(54, 66, 102, 255)
            },
        );
        let tag = if done { "[DONE]" } else { "[TODO]" };
        draw_text(
            tag,
            64.0,
            y + 36.0,
            24.0,
            if done {
                Color::from_rgba(255, 212, 59, 255)
            } else {
                Color::from_rgba(122, 128, 152, 255)
            },
        );
        draw_text(
            format!("{}  —  {}", spec.name, spec.requirement),
            184.0,
            y + 34.0,
            24.0,
            WHITE,
        );
        draw_text(
            format!("Unlock: {}", spec.reward),
            184.0,
            y + 60.0,
            18.0,
            if done {
                Color::from_rgba(72, 232, 142, 255)
            } else {
                Color::from_rgba(154, 166, 198, 255)
            },
        );
    }

    let back_rect = Rect::new(46.0, 634.0, 220.0, 46.0);
    let hover = back_rect.contains(vm);
    draw_rectangle(
        back_rect.x,
        back_rect.y,
        back_rect.w,
        back_rect.h,
        if hover {
            Color::from_rgba(64, 78, 118, 255)
        } else {
            Color::from_rgba(36, 44, 72, 255)
        },
    );
    draw_text(
        "← BACK [Esc]",
        back_rect.x + 36.0,
        back_rect.y + 30.0,
        22.0,
        WHITE,
    );

    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) || (clicked && hover) {
        sounds.play_ui_blip(&app.settings);
        app.screen = GuiScreen::Title;
    }
}

fn step_gameplay(app: &mut GuiApp, sounds: &SoundBank, dt: f32) {
    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
        app.screen = GuiScreen::Paused;
        sounds.play_ui_blip(&app.settings);
        return;
    }
    if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::F) {
        app.focus_toggled = !app.focus_toggled;
    }

    let mut mx = 0.0_f32;
    let mut my = 0.0_f32;
    if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
        mx -= 1.0;
    }
    if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
        mx += 1.0;
    }
    if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
        my -= 1.0;
    }
    if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
        my += 1.0;
    }
    let focus =
        app.focus_toggled || is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);

    let input = MoveInput {
        move_x: mx,
        move_y: my,
        focus,
    };

    app.accumulator = (app.accumulator + dt).min(0.15);
    let mut finished = false;

    while app.accumulator >= FIXED_DT {
        app.accumulator -= FIXED_DT;
        if let Some(ref mut game) = app.game {
            let prev_bullets = game.player_bullets.len();
            let prev_kills = game.summary.kills;
            let prev_grazes = game.summary.grazes;
            let prev_pickups = game.summary.powerups_collected;
            let prev_hp = game.player.hp + game.player.shield;
            let prev_unlocked = game.unlocked_this_run.len();
            let had_boss = game.active_boss().is_some();

            engine::step(game, FIXED_DT, input);

            if game.player_bullets.len() > prev_bullets {
                sounds.play_weapon(game.player.weapon, &app.settings);
            }
            if game.summary.kills > prev_kills {
                sounds.play_sfx(sounds.zombie_kill.as_ref(), &app.settings, 0.75);
            }
            if game.summary.grazes > prev_grazes {
                sounds.play_sfx(sounds.graze.as_ref(), &app.settings, 0.70);
            }
            if game.summary.powerups_collected > prev_pickups {
                sounds.play_sfx(sounds.powerup.as_ref(), &app.settings, 0.90);
            }
            if (game.player.hp + game.player.shield) < prev_hp {
                sounds.play_sfx(sounds.player_hurt.as_ref(), &app.settings, 1.0);
            }
            if !had_boss && game.active_boss().is_some() {
                sounds.play_sfx(sounds.boss_roar.as_ref(), &app.settings, 1.0);
            }
            if game.unlocked_this_run.len() > prev_unlocked {
                sounds.play_sfx(sounds.challenge.as_ref(), &app.settings, 1.0);
                app.profile.completed_mask |= game.known_completed_mask;
                let _ = app.profile.save(&app.cfg.save_path);
            }
            if game.game_over {
                finished = true;
                break;
            }
        }
    }

    if finished {
        app.finalize_run();
    }
}

fn draw_gameplay_scene(app: &GuiApp, sprites: &SpriteAtlas, paused: bool) {
    let Some(ref state) = app.game else {
        return;
    };

    let (shake_x, shake_y) = if app.settings.screen_shake && state.shake_timer > 0.0 {
        let mag = (state.shake_timer * 18.0).min(8.0);
        (
            (app.anim_time * 55.0).sin() * mag,
            (app.anim_time * 47.0).cos() * mag,
        )
    } else {
        (0.0, 0.0)
    };

    // Top bar: Wave info or Boss HP bar.
    if let Some(boss) = state.active_boss() {
        let ratio = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
        draw_text(
            "THE MARROW KING",
            ARENA_X,
            34.0,
            26.0,
            Color::from_rgba(255, 64, 96, 255),
        );
        draw_rectangle(
            ARENA_X + 240.0,
            14.0,
            620.0,
            24.0,
            Color::from_rgba(38, 18, 28, 255),
        );
        draw_rectangle(
            ARENA_X + 240.0,
            14.0,
            620.0 * ratio,
            24.0,
            Color::from_rgba(255, 56, 86, 255),
        );
        draw_rectangle_lines(ARENA_X + 240.0, 14.0, 620.0, 24.0, 2.0, WHITE);
    } else {
        let mode = if state.loadout.overdrive {
            "  ★ OVERDRIVE ★"
        } else {
            ""
        };
        draw_text(
            format!(
                "SPLITS   •   WAVE {}   •   ZOMBIES REMAINING: {}{mode}",
                state.wave,
                state.enemies.len() + state.wave_spawns_remaining as usize
            ),
            ARENA_X,
            34.0,
            24.0,
            Color::from_rgba(48, 238, 255, 255),
        );
    }

    // Arena background checkerboard (8-bit tiled graveyard floor).
    let ax = ARENA_X + shake_x;
    let ay = ARENA_Y + shake_y;
    let tile_w = ARENA_PX_W / 17.0;
    let tile_h = ARENA_PX_H / 11.0;
    for r in 0..11 {
        for c in 0..17 {
            let col = if app.settings.hit_flash && state.damage_flash_timer > 0.14 {
                Color::from_rgba(84, 18, 28, 255)
            } else if (r + c) % 2 == 0 {
                Color::from_rgba(16, 18, 28, 255)
            } else {
                Color::from_rgba(20, 23, 36, 255)
            };
            draw_rectangle(
                ax + (c as f32) * tile_w,
                ay + (r as f32) * tile_h,
                tile_w + 0.5,
                tile_h + 0.5,
                col,
            );
        }
    }

    let world_to_px = |p: crate::domain::types::Vec2| -> Vec2 {
        vec2(
            ax + (p.x / ARENA_WIDTH) * ARENA_PX_W,
            ay + (p.y / ARENA_HEIGHT) * ARENA_PX_H,
        )
    };

    // 1. Particles (respecting ParticleDensity setting).
    let step = app.settings.particle_density.draw_step();
    for (idx, p) in state.particles.iter().enumerate() {
        if !idx.is_multiple_of(step) {
            continue;
        }
        let sp = world_to_px(p.pos);
        let alpha = (p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0);
        let col = match p.kind {
            ParticleKind::HitSpark => Color::new(1.0, 0.9, 0.35, alpha),
            ParticleKind::ZombieBurst => Color::new(0.4, 0.88, 0.4, alpha),
            ParticleKind::GrazeSpark => Color::new(0.2, 0.95, 1.0, alpha),
            ParticleKind::LightningArc => Color::new(0.4, 0.85, 1.0, alpha),
            ParticleKind::FlameEmber => Color::new(1.0, 0.52, 0.18, alpha),
            ParticleKind::HealNova => Color::new(0.28, 0.92, 0.55, alpha),
            ParticleKind::Shockwave => Color::new(1.0, 0.84, 0.25, alpha),
        };
        draw_rectangle(sp.x - 3.0, sp.y - 3.0, 6.0, 6.0, col);
    }

    // 2. Zombie-dropped powerup pickups.
    for pickup in &state.pickups {
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        let sp = world_to_px(pickup.pos);
        let bob = (pickup.age * 6.0).sin() * 3.0;
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y + bob, 16.0, Color::from_rgba(72, 232, 142, 48));
        }
        draw_texture_ex(
            sprites.powerup_sprite(pickup.kind),
            sp.x - 12.0,
            sp.y - 12.0 + bob,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(24.0, 24.0)),
                ..Default::default()
            },
        );
        draw_text(
            powerup_spec(pickup.kind).badge,
            sp.x - 16.0,
            sp.y + 24.0 + bob,
            13.0,
            Color::from_rgba(235, 245, 255, 220),
        );
    }

    // 3. Player bullets.
    for b in &state.player_bullets {
        let sp = world_to_px(b.pos);
        let col = if b.is_spark {
            Color::from_rgba(255, 134, 48, 255)
        } else {
            weapon_color(b.weapon)
        };
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 9.0, Color::new(col.r, col.g, col.b, 0.22));
        }
        if b.weapon == WeaponId::Sawblade {
            draw_circle(sp.x, sp.y, 7.0, col);
            draw_circle(sp.x, sp.y, 3.0, WHITE);
        } else {
            draw_rectangle(sp.x - 4.0, sp.y - 4.0, 8.0, 8.0, col);
        }
    }

    // 4. Zombies & Boss.
    for e in &state.enemies {
        let sp = world_to_px(e.pos);
        let size = if e.kind == EnemyKind::BossMarrowKing {
            68.0
        } else if e.kind == EnemyKind::NecroTurret || e.kind == EnemyKind::Bloater {
            42.0
        } else {
            34.0
        };
        let tint = if app.settings.hit_flash && e.hit_flash > 0.0 {
            Color::new(2.0, 2.0, 2.0, 1.0)
        } else if e.chill_timer > 0.0 {
            Color::from_rgba(140, 226, 255, 255)
        } else if e.burn_timer > 0.0 && ((state.elapsed * 12.0) as u32).is_multiple_of(2) {
            Color::from_rgba(255, 160, 84, 255)
        } else {
            WHITE
        };
        draw_texture_ex(
            sprites.enemy_sprite(e.kind),
            sp.x - size * 0.5,
            sp.y - size * 0.5,
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                ..Default::default()
            },
        );
        // Compact HP bar above damaged elites.
        if e.hp < e.max_hp && e.kind != EnemyKind::BossMarrowKing {
            let ratio = (e.hp / e.max_hp).clamp(0.0, 1.0);
            draw_rectangle(
                sp.x - 14.0,
                sp.y - size * 0.5 - 6.0,
                28.0,
                4.0,
                Color::from_rgba(40, 16, 24, 220),
            );
            draw_rectangle(
                sp.x - 14.0,
                sp.y - size * 0.5 - 6.0,
                28.0 * ratio,
                4.0,
                Color::from_rgba(255, 68, 92, 255),
            );
        }
    }

    // 5. Orbital Guard shields.
    for orb in state.player.orbit_positions() {
        let sp = world_to_px(orb);
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 13.0, Color::from_rgba(180, 136, 255, 70));
        }
        draw_circle(sp.x, sp.y, 7.0, Color::from_rgba(196, 150, 255, 255));
        draw_circle(sp.x, sp.y, 3.0, WHITE);
    }

    // 6. Player survivor + visible Focus-Slow hitbox core!
    let pp = world_to_px(state.player.pos);
    let blink_skip =
        state.player.invuln_timer > 0.0 && ((state.elapsed * 18.0) as u32).is_multiple_of(2);
    if !blink_skip {
        if state.player.focus_active {
            // Visible graze ring + crisp bullet-hell core!
            draw_circle_lines(pp.x, pp.y, 34.0, 1.5, Color::from_rgba(48, 238, 255, 110));
        }
        draw_texture_ex(
            sprites.class_sprite(state.player.class),
            pp.x - 18.0,
            pp.y - 18.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(36.0, 36.0)),
                ..Default::default()
            },
        );
        if state.player.focus_active {
            let core_px = (state.player.hitbox_radius() / ARENA_WIDTH) * ARENA_PX_W;
            draw_circle(pp.x, pp.y, core_px.max(5.0), WHITE);
            draw_circle_lines(
                pp.x,
                pp.y,
                core_px.max(5.0) + 2.0,
                2.0,
                Color::from_rgba(48, 238, 255, 255),
            );
        }
    }

    // 7. Enemy bullets rendered ON TOP so hazards stay 100% readable!
    for eb in &state.enemy_bullets {
        let sp = world_to_px(eb.pos);
        let col = match eb.style {
            EnemyBulletStyle::Acid => Color::from_rgba(184, 255, 64, 255),
            EnemyBulletStyle::Bloat => Color::from_rgba(218, 112, 255, 255),
            EnemyBulletStyle::Spiral => Color::from_rgba(255, 68, 170, 255),
            EnemyBulletStyle::Turret => Color::from_rgba(255, 146, 56, 255),
            EnemyBulletStyle::Boss => Color::from_rgba(255, 42, 86, 255),
        };
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 11.0, Color::new(col.r, col.g, col.b, 0.28));
        }
        draw_circle(sp.x, sp.y, 6.0, col);
        draw_circle(sp.x, sp.y, 2.5, WHITE);
    }

    // Arena border.
    let border_col = if app.settings.hit_flash && state.damage_flash_timer > 0.0 {
        Color::from_rgba(255, 64, 92, 255)
    } else if state.player.focus_active {
        Color::from_rgba(48, 238, 255, 255)
    } else {
        Color::from_rgba(78, 92, 136, 255)
    };
    draw_rectangle_lines(ax, ay, ARENA_PX_W, ARENA_PX_H, 3.0, border_col);

    // Wave banner.
    if state.wave_banner_timer > 0.0 {
        let text = if state.wave.is_multiple_of(3) {
            format!("WAVE {} : BOSS WAVE", state.wave)
        } else {
            format!("WAVE {} INCOMING", state.wave)
        };
        draw_rectangle(
            ax + 260.0,
            ay + 64.0,
            398.0,
            48.0,
            Color::from_rgba(24, 30, 56, 225),
        );
        draw_rectangle_lines(
            ax + 260.0,
            ay + 64.0,
            398.0,
            48.0,
            2.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text(
            &text,
            ax + 318.0,
            ay + 97.0,
            28.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    }

    // Right-side Retro HUD.
    draw_hud_panel(state);

    // Bottom live toast bar.
    if let Some(latest) = state.toasts.last() {
        let col = if latest.is_challenge {
            Color::from_rgba(255, 212, 59, 255)
        } else {
            Color::from_rgba(72, 232, 142, 255)
        };
        draw_text(&latest.text, ARENA_X, 686.0, 22.0, col);
    } else {
        draw_text(
            "WASD / Arrows: Move (Auto-Aim)  •  Shift / Space: Focus-Slow  •  P / Esc: Pause",
            ARENA_X,
            686.0,
            18.0,
            Color::from_rgba(130, 142, 174, 255),
        );
    }

    if paused {
        draw_rectangle(
            0.0,
            0.0,
            VIRTUAL_W,
            VIRTUAL_H,
            Color::from_rgba(8, 10, 18, 175),
        );
        draw_rectangle(
            420.0,
            220.0,
            440.0,
            240.0,
            Color::from_rgba(18, 21, 34, 255),
        );
        draw_rectangle_lines(
            420.0,
            220.0,
            440.0,
            240.0,
            3.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text(
            "PAUSED",
            572.0,
            274.0,
            40.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text("[P / Esc]  Resume Run", 510.0, 344.0, 24.0, WHITE);
        draw_text(
            "[Q]        Abandon to Title",
            510.0,
            392.0,
            24.0,
            Color::from_rgba(255, 76, 102, 255),
        );
    }
}

fn draw_hud_panel(state: &GameState) {
    draw_rectangle(
        HUD_X,
        ARENA_Y,
        HUD_W,
        ARENA_PX_H,
        Color::from_rgba(18, 21, 34, 255),
    );
    draw_rectangle_lines(
        HUD_X,
        ARENA_Y,
        HUD_W,
        ARENA_PX_H,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    let x = HUD_X + 18.0;
    draw_text(
        format!("SCORE  {}", state.summary.score),
        x,
        ARENA_Y + 34.0,
        26.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "COMBO x{}   •   GRAZE {}",
            state.combo, state.summary.grazes
        ),
        x,
        ARENA_Y + 64.0,
        18.0,
        Color::from_rgba(48, 238, 255, 255),
    );

    // HP bar pips + Shield pips.
    draw_text(
        "HP",
        x,
        ARENA_Y + 106.0,
        18.0,
        Color::from_rgba(154, 166, 198, 255),
    );
    for i in 0..state.player.max_hp {
        let col = if i < state.player.hp {
            Color::from_rgba(255, 68, 96, 255)
        } else {
            Color::from_rgba(52, 26, 36, 255)
        };
        draw_rectangle(
            x + 36.0 + (i as f32) * 26.0,
            ARENA_Y + 90.0,
            20.0,
            18.0,
            col,
        );
    }
    if state.player.shield > 0 {
        draw_text(
            "SHD",
            x,
            ARENA_Y + 134.0,
            16.0,
            Color::from_rgba(88, 224, 255, 255),
        );
        for i in 0..state.player.shield {
            draw_rectangle(
                x + 42.0 + (i as f32) * 24.0,
                ARENA_Y + 120.0,
                18.0,
                14.0,
                Color::from_rgba(88, 224, 255, 255),
            );
        }
    }

    let (focus_txt, focus_col) = if state.player.focus_active {
        (
            "FOCUS: SLOW [TIGHT CORE]",
            Color::from_rgba(48, 238, 255, 255),
        )
    } else {
        ("FOCUS: NORMAL", Color::from_rgba(110, 122, 152, 255))
    };
    draw_text(focus_txt, x, ARENA_Y + 166.0, 18.0, focus_col);

    draw_line(
        x,
        ARENA_Y + 182.0,
        HUD_X + HUD_W - 18.0,
        ARENA_Y + 182.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("CLASS:  {}", class_spec(state.player.class).name),
        x,
        ARENA_Y + 210.0,
        20.0,
        WHITE,
    );
    draw_text(
        format!("WEAPON: {}", weapon_spec(state.player.weapon).short_name),
        x,
        ARENA_Y + 238.0,
        20.0,
        weapon_color(state.player.weapon),
    );

    draw_text(
        "ZOMBIE POWERUPS",
        x,
        ARENA_Y + 280.0,
        17.0,
        Color::from_rgba(154, 166, 198, 255),
    );

    for (idx, kind) in PowerupKind::STACKABLE.iter().enumerate() {
        let stacks = state.player.stack(*kind);
        let y = ARENA_Y + 308.0 + (idx as f32) * 30.0;
        let spec = powerup_spec(*kind);
        let active_col = if stacks > 0 {
            Color::from_rgba(72, 232, 142, 255)
        } else {
            Color::from_rgba(88, 98, 126, 255)
        };
        draw_text(spec.badge, x, y, 18.0, active_col);
        for pip in 0..PowerupKind::MAX_STACK {
            let pc = if pip < stacks {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                Color::from_rgba(38, 44, 66, 255)
            };
            draw_rectangle(x + 68.0 + f32::from(pip) * 26.0, y - 13.0, 20.0, 14.0, pc);
        }
        draw_text(format!("Lv.{stacks}"), x + 206.0, y, 16.0, active_col);
    }

    draw_text(
        format!(
            "KILLS: {}   DROPS: {}",
            state.summary.kills, state.summary.powerups_collected
        ),
        x,
        ARENA_Y + ARENA_PX_H - 18.0,
        18.0,
        Color::from_rgba(154, 166, 198, 255),
    );
}

fn update_pause_overlay(app: &mut GuiApp, sounds: &SoundBank, _vm: Vec2, _clicked: bool) {
    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
        sounds.play_ui_blip(&app.settings);
        app.screen = GuiScreen::Playing;
    } else if is_key_pressed(KeyCode::Q) {
        sounds.play_ui_blip(&app.settings);
        app.finalize_run();
        app.screen = GuiScreen::Title;
    }
}

fn update_and_draw_game_over(app: &mut GuiApp, sounds: &SoundBank, vm: Vec2, clicked: bool) {
    let Some(ref state) = app.game else {
        return;
    };

    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(255, 64, 96, 255),
    );
    draw_text(
        "OVERRUN BY THE HORDE",
        VIRTUAL_W * 0.5 - 270.0,
        106.0,
        52.0,
        Color::from_rgba(255, 64, 96, 255),
    );

    draw_rectangle(
        210.0,
        148.0,
        860.0,
        370.0,
        Color::from_rgba(18, 21, 34, 255),
    );
    draw_rectangle_lines(
        210.0,
        148.0,
        860.0,
        370.0,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    draw_text(
        format!(
            "LOADOUT: {}  +  {}",
            class_spec(state.player.class).name,
            weapon_spec(state.player.weapon).name
        ),
        246.0,
        198.0,
        26.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        format!(
            "FINAL SCORE: {}      BEST SCORE: {}",
            state.summary.score, app.profile.best_score
        ),
        246.0,
        246.0,
        28.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "WAVE REACHED: {}   •   KILLS: {}   •   GRAZES: {}",
            state.summary.wave_reached, state.summary.kills, state.summary.grazes
        ),
        246.0,
        292.0,
        22.0,
        WHITE,
    );
    draw_text(
        format!(
            "POWERUPS COLLECTED: {}   •   BOSSES: {}   •   FLAWLESS WAVES: {}",
            state.summary.powerups_collected,
            state.summary.bosses_defeated,
            state.summary.flawless_waves
        ),
        246.0,
        330.0,
        22.0,
        WHITE,
    );

    if state.unlocked_this_run.is_empty() {
        draw_text(
            "No new challenges unlocked this run — check Challenges for unlock goals!",
            246.0,
            396.0,
            20.0,
            Color::from_rgba(148, 160, 192, 255),
        );
    } else {
        draw_text(
            "NEWLY UNLOCKED CHALLENGES (SAVED):",
            246.0,
            386.0,
            22.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        for (i, ch) in state.unlocked_this_run.iter().take(4).enumerate() {
            let spec = challenge_spec(*ch);
            draw_text(
                format!("★ {} — {}", spec.name, spec.reward),
                246.0,
                420.0 + (i as f32) * 26.0,
                19.0,
                Color::from_rgba(72, 232, 142, 255),
            );
        }
    }

    let btns = [
        (
            Rect::new(210.0, 558.0, 260.0, 54.0),
            "RUN AGAIN [R]",
            Color::from_rgba(72, 232, 142, 255),
        ),
        (
            Rect::new(492.0, 558.0, 200.0, 54.0),
            "LOADOUT [L]",
            Color::from_rgba(48, 238, 255, 255),
        ),
        (
            Rect::new(714.0, 558.0, 200.0, 54.0),
            "CHALLENGES [C]",
            Color::from_rgba(255, 212, 59, 255),
        ),
        (
            Rect::new(936.0, 558.0, 134.0, 54.0),
            "TITLE [Q]",
            Color::from_rgba(148, 156, 184, 255),
        ),
    ];

    let mut action: Option<usize> = None;
    for (idx, (r, label, col)) in btns.iter().enumerate() {
        let hover = r.contains(vm);
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if hover {
                Color::from_rgba(48, 60, 96, 255)
            } else {
                Color::from_rgba(24, 30, 52, 255)
            },
        );
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, *col);
        draw_text(label, r.x + 22.0, r.y + 34.0, 20.0, *col);
        if clicked && hover {
            action = Some(idx);
        }
    }

    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::R) {
        action = Some(0);
    } else if is_key_pressed(KeyCode::L) {
        action = Some(1);
    } else if is_key_pressed(KeyCode::C) {
        action = Some(2);
    } else if is_key_pressed(KeyCode::Q) || is_key_pressed(KeyCode::Escape) {
        action = Some(3);
    }

    if let Some(choice) = action {
        sounds.play_ui_blip(&app.settings);
        match choice {
            0 => app.start_run(),
            1 => {
                app.sanitize_loadout();
                app.screen = GuiScreen::Loadout;
            }
            2 => app.screen = GuiScreen::Challenges,
            _ => app.screen = GuiScreen::Title,
        }
    }
}

fn draw_crt_scanlines() {
    let mut y = 0.0_f32;
    while y < VIRTUAL_H {
        draw_rectangle(0.0, y, VIRTUAL_W, 1.5, Color::from_rgba(0, 0, 0, 42));
        y += 4.0;
    }
}

fn weapon_color(weapon: WeaponId) -> Color {
    match weapon {
        WeaponId::Carbine => Color::from_rgba(255, 232, 92, 255),
        WeaponId::Scattergun => Color::from_rgba(255, 168, 64, 255),
        WeaponId::CinderLance => Color::from_rgba(255, 92, 51, 255),
        WeaponId::VoltCoil => Color::from_rgba(82, 216, 255, 255),
        WeaponId::Sawblade => Color::from_rgba(196, 255, 112, 255),
    }
}

fn draw_text_wrapped(text: &str, x: f32, mut y: f32, max_w: f32, font_size: f32, col: Color) {
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if measure_text(&candidate, None, font_size as u16, 1.0).width > max_w && !line.is_empty() {
            draw_text(&line, x, y, font_size, col);
            y += font_size + 6.0;
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        draw_text(&line, x, y, font_size, col);
    }
}

fn generate_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x517C_C1B7_2722_0A95, |d| d.as_nanos() as u64)
}
