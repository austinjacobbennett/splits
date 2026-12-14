//! Native 2D 8-bit pixel-art Game window with real-time 2D darkness lightmap,
//! zombie torches, rainbow spectrum ammo/drops, reactive biomes, and Master Drop Sheet.

use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::*;

use crate::domain::config::{
    biome_spec, challenge_spec, class_spec, enemy_spec, powerup_spec, weapon_spec, ARENA_HEIGHT,
    ARENA_WIDTH, FIXED_DT,
};
use crate::domain::engine::{self, collect_light_sources};
use crate::domain::profile::Profile;
use crate::domain::settings::GameSettings;
use crate::domain::state::{
    EnemyBulletStyle, EnvFeatureKind, EnvFeatureState, GameState, LightSource,
};
use crate::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, MoveInput, PowerupKind, RainbowColor,
    WeaponId,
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

/// Resolution of the real-time 2D darkness + colored lighting texture over the arena.
const LIGHTMAP_W: usize = 102;
const LIGHTMAP_H: usize = 66;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuiScreen {
    Title,
    Loadout,
    Challenges,
    DropSheet,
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

struct LightmapBuffer {
    image: Image,
    texture: Texture2D,
}

impl LightmapBuffer {
    fn new() -> Self {
        let image = Image::gen_image_color(LIGHTMAP_W as u16, LIGHTMAP_H as u16, BLACK);
        let texture = Texture2D::from_image(&image);
        // Smooth linear filtering gives a genuinely soft lantern ring falloff!
        texture.set_filter(FilterMode::Linear);
        Self { image, texture }
    }

    fn update(&mut self, state: &GameState, lights: &[LightSource]) {
        let ambient_dark = biome_spec(state.biome).ambient_darkness;
        let base_vis = ((1.0 - ambient_dark) + state.player.night_sight).clamp(0.02, 0.45);
        let bytes = &mut self.image.bytes;

        for ly in 0..LIGHTMAP_H {
            let wy = ((ly as f32) + 0.5) / (LIGHTMAP_H as f32) * ARENA_HEIGHT;
            for lx in 0..LIGHTMAP_W {
                let wx = ((lx as f32) + 0.5) / (LIGHTMAP_W as f32) * ARENA_WIDTH;
                let mut vis = base_vis;
                let mut tr = 0.0_f32;
                let mut tg = 0.0_f32;
                let mut tb = 0.0_f32;

                for light in lights {
                    let dx = wx - light.pos.x;
                    let dy = wy - light.pos.y;
                    let d_sq = dx * dx + dy * dy;
                    let r_sq = light.radius * light.radius;
                    if d_sq < r_sq && r_sq > 1e-4 {
                        let norm = (d_sq / r_sq).sqrt();
                        let falloff = (1.0 - norm) * (1.0 - norm) * light.intensity;
                        vis += falloff;
                        tr += (f32::from(light.rgb[0]) / 255.0) * falloff;
                        tg += (f32::from(light.rgb[1]) / 255.0) * falloff;
                        tb += (f32::from(light.rgb[2]) / 255.0) * falloff;
                    }
                }

                let clamped_vis = vis.clamp(0.0, 1.0);
                // Darkness alpha: pitch black (~248) in shadow, transparent (0) in bright light!
                let dark_alpha = ((1.0 - clamped_vis) * 250.0).clamp(0.0, 250.0) as u8;

                // Subtle colored light rim where darkness meets rainbow light!
                let tint_strength = ((clamped_vis - base_vis).clamp(0.0, 0.45) * 0.65).min(0.32);
                let idx = (ly * LIGHTMAP_W + lx) * 4;
                if idx + 4 <= bytes.len() {
                    bytes[idx] = (tr * tint_strength * 255.0).clamp(0.0, 255.0) as u8;
                    bytes[idx + 1] = (tg * tint_strength * 255.0).clamp(0.0, 255.0) as u8;
                    bytes[idx + 2] = (tb * tint_strength * 255.0).clamp(0.0, 255.0) as u8;
                    bytes[idx + 3] = dark_alpha;
                }
            }
        }
        self.texture.update(&self.image);
    }
}

struct GuiApp {
    cfg: LauncherConfig,
    settings: GameSettings,
    profile: Profile,
    screen: GuiScreen,
    return_screen: GuiScreen,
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
            return_screen: GuiScreen::Title,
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
        self.game = Some(GameState::with_ledger(
            self.loadout.clone(),
            seed,
            self.profile.completed_mask,
            self.profile.drop_ledger,
        ));
        self.accumulator = 0.0;
        self.focus_toggled = false;
        self.screen = GuiScreen::Playing;
    }

    fn finalize_run(&mut self) {
        if let Some(ref mut game) = self.game {
            self.profile.drop_ledger = game.drop_ledger;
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
    let mut lightmap = LightmapBuffer::new();
    let mut app = GuiApp::new(cfg, settings);
    sounds.sync_music(&app.settings);

    loop {
        let dt = get_frame_time().min(0.1);
        app.anim_time += dt;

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

        clear_background(Color::from_rgba(6, 7, 12, 255));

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
            GuiScreen::DropSheet => {
                update_and_draw_drop_sheet(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::Playing => {
                step_gameplay(&mut app, &sounds, dt);
                draw_gameplay_scene(&app, &sprites, &mut lightmap, false);
            }
            GuiScreen::Paused => {
                draw_gameplay_scene(&app, &sprites, &mut lightmap, true);
                update_pause_overlay(&mut app, &sounds);
            }
            GuiScreen::GameOver => {
                update_and_draw_game_over(&mut app, &sounds, vm, clicked);
            }
        }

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

fn rgb_to_mq(rgb: [u8; 3], a: u8) -> Color {
    Color::from_rgba(rgb[0], rgb[1], rgb[2], a)
}

fn update_and_draw_title(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    // Rainbow fireflies drifting in pitch-black darkness.
    for i in 0..35 {
        let sx = ((i as f32 * 97.0 + app.anim_time * 26.0) % (VIRTUAL_W - 40.0)) + 20.0;
        let sy = ((i as f32 * 53.0) % (VIRTUAL_H - 40.0)) + 20.0;
        let rc = RainbowColor::ALL[i % RainbowColor::ALL.len()].rgb();
        draw_circle(sx, sy, 8.0, rgb_to_mq(rc, 28));
        draw_rectangle(sx - 2.0, sy - 2.0, 4.0, 4.0, rgb_to_mq(rc, 200));
    }

    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    draw_texture_ex(
        &sprites.icon,
        VIRTUAL_W * 0.5 - 245.0,
        54.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(92.0, 92.0)),
            ..Default::default()
        },
    );
    draw_text(
        "SPLITS",
        VIRTUAL_W * 0.5 - 122.0,
        126.0,
        92.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "8-BIT DARKNESS BULLET-HELL  •  RAINBOW SPECTRUM & SCARCITY DROPS",
        VIRTUAL_W * 0.5 - 322.0,
        170.0,
        20.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    let items = [
        (
            "PLAY / LOADOUT",
            "Pick class, biome, mix unlocked weapons & launch",
        ),
        (
            "MASTER DROP SHEET",
            "Running drop counts & live inverse scarcity multipliers",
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
        let rect = Rect::new(230.0, 206.0 + (idx as f32) * 64.0, 820.0, 52.0);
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
                Color::from_rgba(16, 19, 30, 255)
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
            rect.y + 34.0,
            23.0,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                WHITE
            },
        );
        draw_text(
            desc,
            rect.x + 332.0,
            rect.y + 33.0,
            17.0,
            Color::from_rgba(154, 166, 198, 255),
        );
    }

    draw_rectangle(
        140.0,
        558.0,
        1000.0,
        96.0,
        Color::from_rgba(16, 18, 28, 255),
    );
    draw_rectangle_lines(
        140.0,
        558.0,
        1000.0,
        96.0,
        2.0,
        Color::from_rgba(64, 78, 118, 255),
    );
    draw_text(
        format!(
            "BEST SCORE: {}  •  WAVE: {}  •  KILLS: {}  •  DROPS LOGGED: {}  •  CHALLENGES: {}/{}",
            app.profile.best_score,
            app.profile.best_wave,
            app.profile.total_kills,
            app.profile.drop_ledger.total_drops(),
            app.profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        166.0,
        594.0,
        20.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "You begin in near-total darkness — only your soft lantern ring and zombie torches light the night.",
        166.0,
        628.0,
        17.0,
        Color::from_rgba(154, 166, 198, 255),
    );

    if let Some(choice) = activate {
        sounds.play_ui_blip(&app.settings);
        match choice {
            0 => {
                app.sanitize_loadout();
                app.loadout_error = None;
                app.screen = GuiScreen::Loadout;
            }
            1 => {
                app.return_screen = GuiScreen::Title;
                app.screen = GuiScreen::DropSheet;
            }
            2 => app.screen = GuiScreen::Challenges,
            3 => app.reopen_launcher = true,
            _ => app.should_quit = true,
        }
    }
}

fn update_and_draw_drop_sheet(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    let ledger = app
        .game
        .as_ref()
        .map_or(app.profile.drop_ledger, |g| g.drop_ledger);

    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(214, 86, 255, 255),
    );
    draw_text(
        format!(
            "MASTER DROP SHEET  —  RUNNING TOTAL: {} DROPS",
            ledger.total_drops()
        ),
        42.0,
        64.0,
        32.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "More frequent drops become weaker (down to 0.55x)  •  Rarer drops grow stronger (up to 2.00x)",
        42.0,
        92.0,
        18.0,
        Color::from_rgba(164, 178, 212, 255),
    );

    for (idx, kind) in PowerupKind::ALL.iter().enumerate() {
        let spec = powerup_spec(*kind);
        let count = ledger.count(*kind);
        let mult = ledger.multiplier_for(*kind);
        let y = 112.0 + (idx as f32) * 63.0;
        let rgb = kind.rgb();

        draw_rectangle(42.0, y, 1196.0, 56.0, Color::from_rgba(16, 19, 30, 255));
        draw_rectangle_lines(42.0, y, 1196.0, 56.0, 1.5, rgb_to_mq(rgb, 180));

        // Rainbow sprite + color swatch
        draw_rectangle(46.0, y + 4.0, 8.0, 48.0, rgb_to_mq(rgb, 255));
        draw_texture_ex(
            sprites.powerup_sprite(*kind),
            64.0,
            y + 12.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(32.0, 32.0)),
                ..Default::default()
            },
        );

        draw_text(
            format!("[{}] {}", spec.color_label, spec.name),
            108.0,
            y + 26.0,
            21.0,
            rgb_to_mq(rgb, 255),
        );
        draw_text(
            format!("{}  |  {}", spec.power_summary, spec.light_summary),
            108.0,
            y + 47.0,
            14.0,
            Color::from_rgba(182, 194, 224, 255),
        );

        draw_text(
            format!("Zombies: {}", spec.zombie_summary),
            620.0,
            y + 24.0,
            14.0,
            Color::from_rgba(220, 226, 245, 255),
        );
        draw_text(
            format!("Env: {}", spec.env_summary),
            620.0,
            y + 45.0,
            14.0,
            Color::from_rgba(148, 212, 196, 255),
        );

        // Running count & live scarcity multiplier badge!
        let mult_col = if mult >= 1.25 {
            Color::from_rgba(255, 212, 59, 255)
        } else if mult <= 0.80 {
            Color::from_rgba(255, 110, 120, 255)
        } else {
            Color::from_rgba(72, 232, 142, 255)
        };
        draw_text(format!("COUNT: {count}"), 1068.0, y + 24.0, 17.0, WHITE);
        draw_text(
            format!("MULT: {mult:.2}x"),
            1068.0,
            y + 46.0,
            20.0,
            mult_col,
        );
    }

    let back_rect = Rect::new(42.0, 636.0, 220.0, 44.0);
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
        back_rect.y + 29.0,
        21.0,
        WHITE,
    );

    if is_key_pressed(KeyCode::Escape)
        || is_key_pressed(KeyCode::Enter)
        || is_key_pressed(KeyCode::M)
        || (clicked && hover)
    {
        sounds.play_ui_blip(&app.settings);
        app.screen = app.return_screen;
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
        62.0,
        36.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "Click or use Arrow Keys  •  [M] Master Drop Sheet  •  Esc Back",
        380.0,
        58.0,
        18.0,
        Color::from_rgba(150, 162, 196, 255),
    );

    if is_key_pressed(KeyCode::Escape) {
        app.screen = GuiScreen::Title;
        sounds.play_ui_blip(&app.settings);
        return;
    }
    if is_key_pressed(KeyCode::M) {
        app.return_screen = GuiScreen::Loadout;
        app.screen = GuiScreen::DropSheet;
        sounds.play_ui_blip(&app.settings);
        return;
    }
    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.loadout_row = (app.loadout_row + 6) % 7;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
        app.loadout_row = (app.loadout_row + 1) % 7;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }

    let left = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
    let right = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
    let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    let b_spec = biome_spec(app.loadout.starting_biome);
    let allowed_weapons = app.profile.allowed_weapons_for_class(app.loadout.class);
    let slots = app.profile.starter_powerup_slots();

    let rows: [(&str, String, String, Color); 7] = [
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
                "Class-locked — clear First Blood / Bullet Dancer to mix".to_string()
            },
            if allowed_weapons.len() > 1 {
                Color::from_rgba(255, 224, 78, 255)
            } else {
                Color::from_rgba(148, 156, 184, 255)
            },
        ),
        (
            "BIOME",
            format!("<  {}  >", b_spec.name),
            b_spec.env_tip.to_string(),
            Color::from_rgba(132, 238, 178, 255),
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
                "Starter rainbow powerup before Wave 1 (Hoarder)".to_string()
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
                "2nd starter rainbow powerup (Untouchable)".to_string()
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
                "Faster waves, +50% drops, 2x score".to_string()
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
            "▶  ENTER THE DARKNESS  ◀".to_string(),
            "Press Enter or Click to start Wave 1".to_string(),
            Color::from_rgba(72, 232, 142, 255),
        ),
    ];

    for (idx, (label, val, sub, col)) in rows.iter().enumerate() {
        let rect = Rect::new(42.0, 90.0 + (idx as f32) * 76.0, 680.0, 66.0);
        let hovered = rect.contains(vm);
        if hovered {
            app.loadout_row = idx;
        }
        let sel = app.loadout_row == idx;

        let bg = if idx == 6 && sel {
            Color::from_rgba(52, 198, 118, 255)
        } else if sel {
            Color::from_rgba(36, 46, 82, 255)
        } else {
            Color::from_rgba(16, 19, 30, 255)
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

        if idx == 6 {
            let fg = if sel {
                Color::from_rgba(12, 14, 22, 255)
            } else {
                *col
            };
            draw_text(val, rect.x + 178.0, rect.y + 32.0, 26.0, fg);
            draw_text(sub, rect.x + 195.0, rect.y + 54.0, 15.0, fg);
        } else {
            draw_text(label, rect.x + 16.0, rect.y + 30.0, 20.0, WHITE);
            draw_text(val, rect.x + 168.0, rect.y + 30.0, 22.0, *col);
            draw_text(
                sub,
                rect.x + 16.0,
                rect.y + 54.0,
                14.5,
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

    // Right inspector card with class portrait, weapon, and current biome notes.
    draw_rectangle(748.0, 90.0, 488.0, 522.0, Color::from_rgba(16, 19, 30, 255));
    draw_rectangle_lines(
        748.0,
        90.0,
        488.0,
        522.0,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    let b_spec = biome_spec(app.loadout.starting_biome);
    draw_texture_ex(
        sprites.class_sprite(app.loadout.class),
        776.0,
        112.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(92.0, 92.0)),
            ..Default::default()
        },
    );
    draw_text(
        format!("{} [{}]", c_spec.name.to_uppercase(), c_spec.tag),
        888.0,
        140.0,
        28.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        format!("HP: {}   SPEED: {:.1}", c_spec.max_hp, c_spec.move_speed),
        888.0,
        172.0,
        19.0,
        Color::from_rgba(255, 76, 102, 255),
    );
    draw_text(
        format!(
            "MAGNET: {:.1}m   FOCUS: {:.0}%",
            c_spec.magnet_radius,
            c_spec.focus_speed_mult * 100.0
        ),
        888.0,
        200.0,
        18.0,
        Color::from_rgba(124, 224, 255, 255),
    );

    draw_text(
        format!("PASSIVE: {}", c_spec.passive_name),
        776.0,
        244.0,
        20.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text_wrapped(
        c_spec.passive_desc,
        776.0,
        270.0,
        430.0,
        17.0,
        Color::from_rgba(182, 194, 224, 255),
    );

    draw_line(
        772.0,
        326.0,
        1212.0,
        326.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("WEAPON: {}", w_spec.name),
        776.0,
        358.0,
        22.0,
        Color::from_rgba(255, 224, 78, 255),
    );
    draw_text_wrapped(
        w_spec.description,
        776.0,
        384.0,
        430.0,
        17.0,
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
        444.0,
        18.0,
        WHITE,
    );

    draw_line(
        772.0,
        466.0,
        1212.0,
        466.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("ENVIRONMENT: {}", b_spec.name),
        776.0,
        496.0,
        20.0,
        Color::from_rgba(132, 238, 178, 255),
    );
    draw_text_wrapped(
        b_spec.env_tip,
        776.0,
        522.0,
        430.0,
        16.0,
        Color::from_rgba(166, 186, 214, 255),
    );
    draw_text(
        format!(
            "MASTER SHEET: {} DROPS   •   CHALLENGES: {}/{}",
            app.profile.drop_ledger.total_drops(),
            app.profile.completed_count(),
            ChallengeId::ALL.len()
        ),
        776.0,
        590.0,
        18.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    if let Some(ref err) = app.loadout_error {
        draw_rectangle(
            42.0,
            632.0,
            1194.0,
            44.0,
            Color::from_rgba(104, 24, 38, 255),
        );
        draw_text(err, 60.0, 660.0, 19.0, WHITE);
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
        2 => {
            let cur = BiomeKind::ALL
                .iter()
                .position(|&b| b == app.loadout.starting_biome)
                .unwrap_or(0);
            let next = ((cur as isize + delta).rem_euclid(BiomeKind::ALL.len() as isize)) as usize;
            app.loadout.starting_biome = BiomeKind::ALL[next];
        }
        3 | 4 => {
            let slot_idx = row - 3;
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
        5 => {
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
                Color::from_rgba(16, 19, 30, 255)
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
    if is_key_pressed(KeyCode::M) {
        app.return_screen = GuiScreen::Playing;
        app.screen = GuiScreen::DropSheet;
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

            if game.ledger_dirty {
                game.ledger_dirty = false;
                app.profile.drop_ledger = game.drop_ledger;
                let _ = app.profile.save(&app.cfg.save_path);
            }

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

fn draw_gameplay_scene(
    app: &GuiApp,
    sprites: &SpriteAtlas,
    lightmap: &mut LightmapBuffer,
    paused: bool,
) {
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

    let b_spec = biome_spec(state.biome);

    // Top bar: Biome + Wave or Boss HP.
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
                "WAVE {}  •  {}  •  REMAINING: {}{mode}",
                state.wave,
                b_spec.name.to_uppercase(),
                state.enemies.len() + state.wave_spawns_remaining as usize
            ),
            ARENA_X,
            34.0,
            22.0,
            Color::from_rgba(48, 238, 255, 255),
        );
    }

    // 0. Biome floor tiles (hidden under pitch-black darkness except where illuminated!).
    let ax = ARENA_X + shake_x;
    let ay = ARENA_Y + shake_y;
    let tile_w = ARENA_PX_W / 17.0;
    let tile_h = ARENA_PX_H / 11.0;
    let floor_a = rgb_to_mq(b_spec.floor_a, 255);
    let floor_b = rgb_to_mq(b_spec.floor_b, 255);
    for r in 0..11 {
        for c in 0..17 {
            let col = if app.settings.hit_flash && state.damage_flash_timer > 0.14 {
                Color::from_rgba(84, 18, 28, 255)
            } else if (r + c) % 2 == 0 {
                floor_a
            } else {
                floor_b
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
    let px_per_unit = ARENA_PX_W / ARENA_WIDTH;

    // 1. Reactive Biome Environment Features (Braziers, Water Pools, Tar Pits, Moss, Prisms, Runes).
    for feat in &state.env_features {
        let sp = world_to_px(feat.pos);
        let r_px = feat.radius * px_per_unit;
        let active = feat.state != EnvFeatureState::Dormant;
        let fill = if active {
            rgb_to_mq(feat.color, 130)
        } else {
            match feat.kind {
                EnvFeatureKind::WaterPool => Color::from_rgba(24, 46, 78, 175),
                EnvFeatureKind::TarPit => Color::from_rgba(32, 22, 26, 210),
                EnvFeatureKind::MossPillar => Color::from_rgba(26, 56, 36, 190),
                EnvFeatureKind::Brazier => Color::from_rgba(62, 54, 48, 200),
                EnvFeatureKind::GraveRune => Color::from_rgba(52, 42, 74, 180),
                EnvFeatureKind::PrismObelisk => Color::from_rgba(74, 86, 118, 190),
            }
        };
        let rim = if active {
            rgb_to_mq(feat.color, 255)
        } else {
            Color::from_rgba(76, 88, 114, 180)
        };
        match feat.kind {
            EnvFeatureKind::WaterPool | EnvFeatureKind::TarPit => {
                draw_circle(sp.x, sp.y, r_px, fill);
                draw_circle_lines(sp.x, sp.y, r_px, 2.0, rim);
            }
            EnvFeatureKind::PrismObelisk => {
                draw_poly(sp.x, sp.y, 4, r_px * 0.78, 45.0, fill);
                draw_poly_lines(sp.x, sp.y, 4, r_px * 0.78, 45.0, 2.5, rim);
            }
            _ => {
                draw_rectangle(
                    sp.x - r_px * 0.6,
                    sp.y - r_px * 0.6,
                    r_px * 1.2,
                    r_px * 1.2,
                    fill,
                );
                draw_rectangle_lines(
                    sp.x - r_px * 0.6,
                    sp.y - r_px * 0.6,
                    r_px * 1.2,
                    r_px * 1.2,
                    2.0,
                    rim,
                );
            }
        }
    }

    // 2. Particles (respecting ParticleDensity).
    let step = app.settings.particle_density.draw_step();
    for (idx, p) in state.particles.iter().enumerate() {
        if !idx.is_multiple_of(step) {
            continue;
        }
        let sp = world_to_px(p.pos);
        let alpha = ((p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0) * 255.0) as u8;
        draw_rectangle(sp.x - 3.0, sp.y - 3.0, 6.0, 6.0, rgb_to_mq(p.rgb, alpha));
    }

    // 3. Rainbow Powerup Pickups.
    for pickup in &state.pickups {
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        let sp = world_to_px(pickup.pos);
        let bob = (pickup.age * 6.0).sin() * 3.0;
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
    }

    // 4. Zombies & Boss (obscured by darkness when unlit, illuminated by their torches & your light!).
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

    // 5. Player sprite.
    let pp = world_to_px(state.player.pos);
    let blink_skip =
        state.player.invuln_timer > 0.0 && ((state.elapsed * 18.0) as u32).is_multiple_of(2);
    if !blink_skip {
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
    }

    // 6. DYNAMIC 2D DARKNESS + COLORED LIGHTMAP OVERLAY!
    // Keeps almost the entire arena pitch black except your soft lantern ring,
    // flickering zombie torches, rainbow drops/ammo, and lit environment features!
    let lights = collect_light_sources(state);
    lightmap.update(state, &lights);
    draw_texture_ex(
        &lightmap.texture,
        ax,
        ay,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(ARENA_PX_W, ARENA_PX_H)),
            ..Default::default()
        },
    );

    // 7. Self-luminous emitters drawn ABOVE darkness so torches, rainbow ammo, pickups & bullets glow!
    // 7a. Flickering zombie torch flames!
    for e in &state.enemies {
        if !e.carries_torch {
            continue;
        }
        let tp = world_to_px(e.pos + crate::domain::types::Vec2::new(0.45, -0.25));
        let spec = enemy_spec(e.kind);
        let flick = (state.elapsed * 14.0 + e.torch_phase).sin() * 1.6;
        let t_rgb = if e.chill_timer > 0.0 {
            RainbowColor::Blue.rgb()
        } else {
            spec.torch_rgb
        };
        draw_rectangle(
            tp.x - 1.5,
            tp.y + 2.0,
            3.0,
            8.0,
            Color::from_rgba(128, 86, 48, 220),
        );
        if app.settings.bullet_glow {
            draw_circle(tp.x, tp.y - 1.0, 11.0 + flick, rgb_to_mq(t_rgb, 65));
        }
        draw_circle(tp.x, tp.y - 1.0, 4.2 + flick * 0.4, rgb_to_mq(t_rgb, 240));
        draw_circle(tp.x, tp.y - 2.0, 2.0, WHITE);
    }

    // 7b. Glowing pickup beacons + scarcity multiplier tag!
    for pickup in &state.pickups {
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        let sp = world_to_px(pickup.pos);
        let bob = (pickup.age * 6.0).sin() * 3.0;
        let rgb = pickup.kind.rgb();
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y + bob, 14.0, rgb_to_mq(rgb, 55));
        }
        draw_text(
            format!(
                "{} {:.1}x",
                powerup_spec(pickup.kind).badge,
                pickup.scarcity_mult
            ),
            sp.x - 24.0,
            sp.y + 24.0 + bob,
            13.0,
            rgb_to_mq(rgb, 240),
        );
    }

    // 7c. Glowing rainbow player ammo!
    for b in &state.player_bullets {
        let sp = world_to_px(b.pos);
        let col = b
            .color
            .map_or_else(|| weapon_color(b.weapon), |c| rgb_to_mq(c.rgb(), 255));
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 10.0, Color::new(col.r, col.g, col.b, 0.28));
        }
        if b.weapon == WeaponId::Sawblade {
            draw_circle(sp.x, sp.y, 7.0, col);
            draw_circle(sp.x, sp.y, 3.0, WHITE);
        } else {
            draw_rectangle(sp.x - 4.0, sp.y - 4.0, 8.0, 8.0, col);
            draw_rectangle(sp.x - 1.5, sp.y - 1.5, 3.0, 3.0, WHITE);
        }
    }

    // 7d. Glowing Indigo Orbital Guard shields!
    for orb in state.player.orbit_positions() {
        let sp = world_to_px(orb);
        let rgb = RainbowColor::Indigo.rgb();
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 13.0, rgb_to_mq(rgb, 80));
        }
        draw_circle(sp.x, sp.y, 7.0, rgb_to_mq(rgb, 255));
        draw_circle(sp.x, sp.y, 3.0, WHITE);
    }

    // 7e. Player Focus-Slow visible hitbox core & subtle lantern ring guide.
    if !blink_skip && state.player.focus_active {
        draw_circle_lines(pp.x, pp.y, 34.0, 1.5, Color::from_rgba(48, 238, 255, 130));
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

    // 7f. Enemy bullet-hell projectiles ALWAYS shine brightly over darkness for fair dodging!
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
            draw_circle(sp.x, sp.y, 11.0, Color::new(col.r, col.g, col.b, 0.30));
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

    // Wave + Biome banner.
    if state.wave_banner_timer > 0.0 {
        let text = if state.wave.is_multiple_of(3) {
            format!(
                "WAVE {} : BOSS — {}",
                state.wave,
                b_spec.name.to_uppercase()
            )
        } else {
            format!("WAVE {} — {}", state.wave, b_spec.name.to_uppercase())
        };
        draw_rectangle(
            ax + 180.0,
            ay + 58.0,
            558.0,
            54.0,
            Color::from_rgba(16, 20, 38, 230),
        );
        draw_rectangle_lines(
            ax + 180.0,
            ay + 58.0,
            558.0,
            54.0,
            2.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text(
            text,
            ax + 216.0,
            ay + 92.0,
            24.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    }

    draw_hud_panel(state);

    // Bottom toast / controls bar.
    if let Some(latest) = state.toasts.last() {
        let col = if latest.is_challenge {
            Color::from_rgba(255, 212, 59, 255)
        } else {
            Color::from_rgba(72, 232, 142, 255)
        };
        draw_text(&latest.text, ARENA_X, 686.0, 21.0, col);
    } else {
        draw_text(
            format!(
                "{}   •   [M] Master Drop Sheet   •   [P/Esc] Pause",
                b_spec.env_tip
            ),
            ARENA_X,
            686.0,
            16.5,
            Color::from_rgba(148, 162, 196, 255),
        );
    }

    if paused {
        draw_rectangle(
            0.0,
            0.0,
            VIRTUAL_W,
            VIRTUAL_H,
            Color::from_rgba(6, 8, 14, 185),
        );
        draw_rectangle(
            410.0,
            200.0,
            460.0,
            280.0,
            Color::from_rgba(16, 19, 30, 255),
        );
        draw_rectangle_lines(
            410.0,
            200.0,
            460.0,
            280.0,
            3.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text(
            "PAUSED",
            572.0,
            256.0,
            40.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text("[P / Esc]  Resume Run", 488.0, 322.0, 23.0, WHITE);
        draw_text(
            "[M]        Master Drop Sheet",
            488.0,
            366.0,
            23.0,
            Color::from_rgba(214, 86, 255, 255),
        );
        draw_text(
            "[Q]        Abandon to Title",
            488.0,
            410.0,
            23.0,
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
        Color::from_rgba(16, 19, 30, 255),
    );
    draw_rectangle_lines(
        HUD_X,
        ARENA_Y,
        HUD_W,
        ARENA_PX_H,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    let x = HUD_X + 16.0;
    draw_text(
        format!("SCORE  {}", state.summary.score),
        x,
        ARENA_Y + 32.0,
        24.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!("COMBO x{}  •  GRAZE {}", state.combo, state.summary.grazes),
        x,
        ARENA_Y + 60.0,
        17.0,
        Color::from_rgba(48, 238, 255, 255),
    );

    draw_text(
        "HP",
        x,
        ARENA_Y + 98.0,
        17.0,
        Color::from_rgba(154, 166, 198, 255),
    );
    for i in 0..state.player.max_hp {
        let col = if i < state.player.hp {
            Color::from_rgba(255, 68, 96, 255)
        } else {
            Color::from_rgba(52, 26, 36, 255)
        };
        draw_rectangle(
            x + 34.0 + (i as f32) * 24.0,
            ARENA_Y + 83.0,
            18.0,
            16.0,
            col,
        );
    }
    if state.player.shield > 0 {
        draw_text(
            "SHD",
            x,
            ARENA_Y + 124.0,
            15.0,
            Color::from_rgba(88, 224, 255, 255),
        );
        for i in 0..state.player.shield {
            draw_rectangle(
                x + 40.0 + (i as f32) * 22.0,
                ARENA_Y + 111.0,
                16.0,
                13.0,
                Color::from_rgba(88, 224, 255, 255),
            );
        }
    }

    // Lantern readout!
    draw_text(
        format!(
            "LANTERN: {:.1}m  ({:.0}%)",
            state.player.effective_light_radius(),
            state.player.light_intensity * 100.0
        ),
        x,
        ARENA_Y + 154.0,
        17.0,
        rgb_to_mq(state.player.lantern_rgb, 255),
    );

    draw_line(
        x,
        ARENA_Y + 168.0,
        HUD_X + HUD_W - 16.0,
        ARENA_Y + 168.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!(
            "{}  •  {}",
            class_spec(state.player.class).name,
            weapon_spec(state.player.weapon).short_name
        ),
        x,
        ARENA_Y + 194.0,
        19.0,
        WHITE,
    );

    draw_text(
        "RAINBOW SPECTRUM & LIVE MULT",
        x,
        ARENA_Y + 230.0,
        15.0,
        Color::from_rgba(164, 178, 212, 255),
    );

    for (idx, kind) in PowerupKind::STACKABLE.iter().enumerate() {
        let stacks = state.player.stack(*kind);
        let live_mult = state.drop_ledger.multiplier_for(*kind);
        let y = ARENA_Y + 258.0 + (idx as f32) * 34.0;
        let spec = powerup_spec(*kind);
        let rgb = kind.rgb();
        let active_col = if stacks > 0 {
            rgb_to_mq(rgb, 255)
        } else {
            rgb_to_mq(rgb, 125)
        };
        draw_text(spec.badge, x, y, 17.0, active_col);
        for pip in 0..PowerupKind::MAX_STACK {
            let pc = if pip < stacks {
                rgb_to_mq(rgb, 255)
            } else {
                Color::from_rgba(36, 42, 62, 255)
            };
            draw_rectangle(x + 48.0 + f32::from(pip) * 22.0, y - 12.0, 17.0, 13.0, pc);
        }
        let mult_col = if live_mult >= 1.25 {
            Color::from_rgba(255, 212, 59, 255)
        } else if live_mult <= 0.80 {
            Color::from_rgba(255, 110, 120, 255)
        } else {
            Color::from_rgba(148, 162, 196, 255)
        };
        draw_text(format!("{live_mult:.2}x"), x + 166.0, y, 16.0, mult_col);
        draw_text(
            format!("#{}", state.drop_ledger.count(*kind)),
            x + 224.0,
            y,
            15.0,
            Color::from_rgba(130, 142, 174, 255),
        );
    }

    draw_text(
        format!(
            "KILLS: {}  •  LEDGER: {}",
            state.summary.kills,
            state.drop_ledger.total_drops()
        ),
        x,
        ARENA_Y + ARENA_PX_H - 42.0,
        17.0,
        Color::from_rgba(176, 188, 220, 255),
    );
    draw_text(
        "Press [M] for Master Drop Sheet",
        x,
        ARENA_Y + ARENA_PX_H - 16.0,
        15.0,
        Color::from_rgba(214, 86, 255, 255),
    );
}

fn update_pause_overlay(app: &mut GuiApp, sounds: &SoundBank) {
    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
        sounds.play_ui_blip(&app.settings);
        app.screen = GuiScreen::Playing;
    } else if is_key_pressed(KeyCode::M) {
        sounds.play_ui_blip(&app.settings);
        app.return_screen = GuiScreen::Paused;
        app.screen = GuiScreen::DropSheet;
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
        "CONSUMED BY THE DARK",
        VIRTUAL_W * 0.5 - 270.0,
        104.0,
        50.0,
        Color::from_rgba(255, 64, 96, 255),
    );

    draw_rectangle(
        200.0,
        142.0,
        880.0,
        380.0,
        Color::from_rgba(16, 19, 30, 255),
    );
    draw_rectangle_lines(
        200.0,
        142.0,
        880.0,
        380.0,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    draw_text(
        format!(
            "LOADOUT: {}  +  {}  •  BIOME: {}",
            class_spec(state.player.class).name,
            weapon_spec(state.player.weapon).name,
            biome_spec(state.biome).name
        ),
        236.0,
        192.0,
        23.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        format!(
            "FINAL SCORE: {}      BEST SCORE: {}",
            state.summary.score, app.profile.best_score
        ),
        236.0,
        238.0,
        27.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "WAVE REACHED: {}   •   KILLS: {}   •   GRAZES: {}",
            state.summary.wave_reached, state.summary.kills, state.summary.grazes
        ),
        236.0,
        284.0,
        21.0,
        WHITE,
    );
    draw_text(
        format!(
            "POWERUPS COLLECTED: {}   •   LIFETIME DROPS LOGGED: {}",
            state.summary.powerups_collected,
            app.profile.drop_ledger.total_drops()
        ),
        236.0,
        322.0,
        21.0,
        Color::from_rgba(214, 86, 255, 255),
    );

    if state.unlocked_this_run.is_empty() {
        draw_text(
            "Check Master Drop Sheet [M] to inspect updated scarcity multipliers!",
            236.0,
            386.0,
            19.0,
            Color::from_rgba(148, 160, 192, 255),
        );
    } else {
        draw_text(
            "NEWLY UNLOCKED CHALLENGES (SAVED):",
            236.0,
            378.0,
            21.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        for (i, ch) in state.unlocked_this_run.iter().take(4).enumerate() {
            let spec = challenge_spec(*ch);
            draw_text(
                format!("★ {} — {}", spec.name, spec.reward),
                236.0,
                412.0 + (i as f32) * 26.0,
                19.0,
                Color::from_rgba(72, 232, 142, 255),
            );
        }
    }

    let btns = [
        (
            Rect::new(150.0, 558.0, 220.0, 54.0),
            "RUN AGAIN [R]",
            Color::from_rgba(72, 232, 142, 255),
        ),
        (
            Rect::new(386.0, 558.0, 180.0, 54.0),
            "LOADOUT [L]",
            Color::from_rgba(48, 238, 255, 255),
        ),
        (
            Rect::new(582.0, 558.0, 220.0, 54.0),
            "DROP SHEET [M]",
            Color::from_rgba(214, 86, 255, 255),
        ),
        (
            Rect::new(818.0, 558.0, 190.0, 54.0),
            "CHALLENGES [C]",
            Color::from_rgba(255, 212, 59, 255),
        ),
        (
            Rect::new(1024.0, 558.0, 120.0, 54.0),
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
        draw_text(label, r.x + 16.0, r.y + 34.0, 19.0, *col);
        if clicked && hover {
            action = Some(idx);
        }
    }

    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::R) {
        action = Some(0);
    } else if is_key_pressed(KeyCode::L) {
        action = Some(1);
    } else if is_key_pressed(KeyCode::M) {
        action = Some(2);
    } else if is_key_pressed(KeyCode::C) {
        action = Some(3);
    } else if is_key_pressed(KeyCode::Q) || is_key_pressed(KeyCode::Escape) {
        action = Some(4);
    }

    if let Some(choice) = action {
        sounds.play_ui_blip(&app.settings);
        match choice {
            0 => app.start_run(),
            1 => {
                app.sanitize_loadout();
                app.screen = GuiScreen::Loadout;
            }
            2 => {
                app.return_screen = GuiScreen::GameOver;
                app.screen = GuiScreen::DropSheet;
            }
            3 => app.screen = GuiScreen::Challenges,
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
        WeaponId::Carbine => Color::from_rgba(220, 232, 248, 255),
        WeaponId::Scattergun => Color::from_rgba(255, 196, 120, 255),
        WeaponId::CinderLance => Color::from_rgba(255, 112, 72, 255),
        WeaponId::VoltCoil => Color::from_rgba(120, 224, 255, 255),
        WeaponId::Sawblade => Color::from_rgba(208, 255, 148, 255),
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
