//! Native 2D 8-bit pixel-art Game window with massive 240x160 scrolling world,
//! real-time 2D darkness lightmap, 8-bit radar mini-map, editable world seeds,
//! 3-slot mid-run Save/Resume, time-scaled damage, and Master Drop Sheet.

#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::*;

use crate::domain::catalog::catalog_powerup;
use crate::domain::config::{
    biome_spec, boss_for_wave, challenge_spec, class_spec, enemy_damage_for_time, enemy_spec,
    powerup_spec, time_damage_multiplier, weapon_spec, ARENA_HEIGHT, ARENA_WIDTH, FIXED_DT,
    VIEWPORT_HEIGHT, VIEWPORT_WIDTH,
};
use crate::domain::engine::{self, choose_powerup_card, collect_light_sources};
use crate::domain::profile::Profile;
use crate::domain::save_slot::{
    delete_run_slot, list_save_slots, load_run_slot, save_run_slot, SaveSlotMeta, SAVE_SLOT_COUNT,
};
use crate::domain::settings::{GameSettings, ParticleDensity};
use crate::domain::state::{
    CardShowcase, EnemyBulletStyle, EnvFeatureKind, EnvFeatureState, GameState, LightSource,
    ParticleKind,
};
use crate::domain::types::{
    parse_or_hash_seed, BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, MoveInput,
    PowerupKind, PowerupRarity, RainbowColor, WeaponId,
};
use crate::gui::audio::SoundBank;
#[cfg(not(target_arch = "wasm32"))]
use crate::gui::launcher::spawn_launcher_process;
use crate::gui::launcher::LauncherConfig;
use crate::gui::sprites::{build_window_icon, SpriteAtlas};

const VIRTUAL_W: f32 = 1280.0;
const VIRTUAL_H: f32 = 720.0;

const ARENA_X: f32 = 24.0;
const ARENA_Y: f32 = 54.0;
const ARENA_PX_W: f32 = 918.0;
const ARENA_PX_H: f32 = 594.0;
const HUD_X: f32 = 958.0;
const HUD_W: f32 = 298.0;

const LIGHTMAP_W: usize = 102;
const LIGHTMAP_H: usize = 66;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuiScreen {
    Title,
    Loadout,
    SaveSlots,
    Challenges,
    DropSheet,
    Playing,
    CardDraft,
    Paused,
    PauseSettings,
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
        texture.set_filter(FilterMode::Linear);
        Self { image, texture }
    }

    fn update(
        &mut self,
        state: &GameState,
        lights: &[LightSource],
        cam: crate::domain::types::Vec2,
    ) {
        let ambient_dark = biome_spec(state.biome).ambient_darkness;
        let base_vis = ((1.0 - ambient_dark) + state.player.night_sight).clamp(0.02, 0.72);
        let bytes = &mut self.image.bytes;

        // Cull lights outside the active camera viewport + radius for blazing-fast huge-map frames!
        let visible_lights: Vec<LightSource> = lights
            .iter()
            .copied()
            .filter(|l| {
                l.pos.x + l.radius >= cam.x
                    && l.pos.x - l.radius <= cam.x + VIEWPORT_WIDTH
                    && l.pos.y + l.radius >= cam.y
                    && l.pos.y - l.radius <= cam.y + VIEWPORT_HEIGHT
            })
            .collect();

        for ly in 0..LIGHTMAP_H {
            let wy = cam.y + ((ly as f32) + 0.5) / (LIGHTMAP_H as f32) * VIEWPORT_HEIGHT;
            for lx in 0..LIGHTMAP_W {
                let wx = cam.x + ((lx as f32) + 0.5) / (LIGHTMAP_W as f32) * VIEWPORT_WIDTH;
                let mut vis = base_vis;
                let mut tr = 0.0_f32;
                let mut tg = 0.0_f32;
                let mut tb = 0.0_f32;

                for light in &visible_lights {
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
                let dark_alpha = ((1.0 - clamped_vis) * 250.0).clamp(0.0, 250.0) as u8;
                let tint_strength = ((clamped_vis - base_vis).clamp(0.0, 0.58) * 0.82).min(0.46);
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
    seed_input: String,
    loadout_error: Option<String>,
    save_slots: [Option<SaveSlotMeta>; SAVE_SLOT_COUNT],
    save_slot_index: usize,
    pause_cursor: usize,
    settings_cursor: usize,
    pause_status: Option<String>,
    card_cursor: usize,
    card_lockout: f32,
    game: Option<GameState>,
    accumulator: f32,
    focus_toggled: bool,
    anim_time: f32,
    #[cfg(not(target_arch = "wasm32"))]
    should_quit: bool,
    #[cfg(not(target_arch = "wasm32"))]
    reopen_launcher: bool,
}

impl GuiApp {
    fn new(cfg: LauncherConfig, settings: GameSettings) -> Self {
        let profile = Profile::load_or_default(&cfg.save_path).unwrap_or_default();
        let save_slots = list_save_slots(&cfg.save_path);
        let initial_seed = cfg
            .seed_override
            .unwrap_or_else(|| generate_seed() % 1_000_000);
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
            seed_input: initial_seed.to_string(),
            loadout_error: None,
            save_slots,
            save_slot_index: 0,
            pause_cursor: 0,
            settings_cursor: 0,
            pause_status: None,
            card_cursor: 0,
            card_lockout: 0.0,
            game: None,
            accumulator: 0.0,
            focus_toggled: false,
            anim_time: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            should_quit: false,
            #[cfg(not(target_arch = "wasm32"))]
            reopen_launcher: false,
        }
    }

    fn refresh_save_slots(&mut self) {
        self.save_slots = list_save_slots(&self.cfg.save_path);
    }

    fn resolved_seed(&self) -> u64 {
        if self.seed_input.trim().is_empty() {
            generate_seed() % 1_000_000
        } else {
            parse_or_hash_seed(&self.seed_input)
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
        let seed = self.resolved_seed();
        let mut state = GameState::with_ledger(
            self.loadout.clone(),
            seed,
            self.profile.completed_mask,
            self.profile.drop_ledger,
        );
        state.one_per_color_mode = true;
        state.card_draft_enabled = false;
        state.high_score_floor = self.profile.best_score;
        self.game = Some(state);
        self.accumulator = 0.0;
        self.focus_toggled = false;
        self.pause_status = None;
        self.screen = GuiScreen::Playing;
    }

    fn save_current_run(&mut self, slot: usize) {
        if let Some(ref mut game) = self.game {
            self.profile.drop_ledger = game.drop_ledger;
            let _ = self.profile.save(&self.cfg.save_path);
            match save_run_slot(&self.cfg.save_path, slot, game) {
                Ok(()) => {
                    let msg = format!("SAVED RUN TO SLOT {slot} (SEED {})", game.seed);
                    game.push_toast(msg.clone(), false);
                    self.pause_status = Some(msg);
                    self.refresh_save_slots();
                }
                Err(err) => {
                    self.pause_status = Some(format!("Save failed: {err}"));
                }
            }
        }
    }

    fn load_saved_slot(&mut self, slot: usize) {
        match load_run_slot(&self.cfg.save_path, slot) {
            Ok(mut loaded) => {
                // Keep Master Drop Sheet in sync with latest profile counts.
                for kind in PowerupKind::ALL {
                    let p_count = self.profile.drop_ledger.count(kind);
                    let l_count = loaded.drop_ledger.count(kind);
                    loaded.drop_ledger.counts[kind.index()] = p_count.max(l_count);
                }
                loaded.one_per_color_mode = true;
                loaded.card_draft_enabled = false;
                loaded.high_score_floor = self.profile.best_score;
                self.seed_input = loaded.seed.to_string();
                self.loadout = loaded.loadout.clone();
                self.game = Some(loaded);
                self.accumulator = 0.0;
                self.focus_toggled = false;
                self.pause_status = None;
                self.screen = GuiScreen::Playing;
            }
            Err(err) => {
                self.loadout_error = Some(format!("Could not load Slot {slot}: {err}"));
            }
        }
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
        app.card_lockout = (app.card_lockout - dt).max(0.0);

        let (scale, off_x, off_y) = compute_viewport();
        let (raw_mx, raw_my) = mouse_position();
        let vm = vec2((raw_mx - off_x) / scale, (raw_my - off_y) / scale);
        let clicked = is_mouse_button_pressed(MouseButton::Left);

        let camera = build_virtual_camera(screen_width(), screen_height());
        set_camera(&camera);

        clear_background(Color::from_rgba(6, 7, 12, 255));

        match app.screen {
            GuiScreen::Title => {
                update_and_draw_title(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::Loadout => {
                update_and_draw_loadout(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::SaveSlots => {
                update_and_draw_save_slots(&mut app, &sounds, vm, clicked);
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
            GuiScreen::CardDraft => {
                draw_gameplay_scene(&app, &sprites, &mut lightmap, false);
                update_and_draw_card_draft(&mut app, &sprites, &sounds, vm, clicked);
            }
            GuiScreen::Paused => {
                draw_gameplay_scene(&app, &sprites, &mut lightmap, true);
                update_pause_overlay(&mut app, &sounds, vm, clicked);
            }
            GuiScreen::PauseSettings => {
                if app.game.is_some() {
                    draw_gameplay_scene(&app, &sprites, &mut lightmap, false);
                }
                update_and_draw_pause_settings(&mut app, &mut sounds, vm, clicked);
            }
            GuiScreen::GameOver => {
                update_and_draw_game_over(&mut app, &sounds, vm, clicked);
            }
        }

        if app.settings.crt_scanlines {
            draw_crt_scanlines();
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            if app.reopen_launcher {
                let _ = spawn_launcher_process(&app.cfg);
                break;
            }
            if app.should_quit {
                break;
            }
        }

        next_frame().await;
    }
}

/// Computes letterboxed `(scale, offset_x, offset_y)` for mapping `1280x720` virtual coordinates
/// into a physical window of `(screen_w, screen_h)`.
#[must_use]
pub fn compute_viewport_for(screen_w: f32, screen_h: f32) -> (f32, f32, f32) {
    let sw = screen_w.max(1.0);
    let sh = screen_h.max(1.0);
    let scale = (sw / VIRTUAL_W).min(sh / VIRTUAL_H);
    let off_x = (sw - VIRTUAL_W * scale) * 0.5;
    let off_y = (sh - VIRTUAL_H * scale) * 0.5;
    (scale, off_x, off_y)
}

/// Builds the letterboxed 2D virtual camera (`1280x720`, origin at top-left, +Y downward).
///
/// NOTE: `macroquad::camera::Camera2D::matrix()` already multiplies `zoom.y` by `-1.0` when
/// `render_target` is `None` (rendering to the window), so `zoom.y` MUST be positive here so
/// `y = 0` maps to NDC `+1.0` (top) and `y = VIRTUAL_H` maps to NDC `-1.0` (bottom).
#[must_use]
pub fn build_virtual_camera(screen_w: f32, screen_h: f32) -> Camera2D {
    let sw = screen_w.max(1.0);
    let sh = screen_h.max(1.0);
    let (scale, _, _) = compute_viewport_for(sw, sh);
    Camera2D {
        zoom: vec2(2.0 * scale / sw, 2.0 * scale / sh),
        target: vec2(VIRTUAL_W * 0.5, VIRTUAL_H * 0.5),
        ..Default::default()
    }
}

fn compute_viewport() -> (f32, f32, f32) {
    compute_viewport_for(screen_width(), screen_height())
}

fn rgb_to_mq(rgb: [u8; 3], a: u8) -> Color {
    Color::from_rgba(rgb[0], rgb[1], rgb[2], a)
}

fn format_mm_ss(secs: f32) -> String {
    let total = secs.max(0.0) as u32;
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// Sanitizes Unicode punctuation to crisp ASCII before calling Macroquad's built-in bitmap font,
/// preventing missing-glyph boxes (`[]`) across both WebAssembly and desktop builds.
fn draw_text(text: impl AsRef<str>, x: f32, y: f32, font_size: f32, color: Color) {
    let raw = text.as_ref();
    if raw.is_ascii() {
        macroquad::text::draw_text(raw, x, y, font_size, color);
        return;
    }
    let clean = raw
        .replace('•', "|")
        .replace(['—', '–'], "-")
        .replace('★', "*")
        .replace('▶', ">")
        .replace('◀', "<")
        .replace('←', "<-")
        .replace('→', "->");
    macroquad::text::draw_text(&clean, x, y, font_size, color);
}

fn update_and_draw_title(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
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
        42.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(84.0, 84.0)),
            ..Default::default()
        },
    );
    draw_text(
        "SPLITS",
        VIRTUAL_W * 0.5 - 126.0,
        108.0,
        86.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "32-BIT MOSSY DUNGEON  |  252 POWERUP CARDS (1/COLOR)  |  SEEDS & SAVES",
        VIRTUAL_W * 0.5 - 356.0,
        148.0,
        18.5,
        Color::from_rgba(255, 212, 59, 255),
    );

    let saved_count = app.save_slots.iter().filter(|s| s.is_some()).count();
    let saves_label = format!("CONTINUE / SAVES ({saved_count}/{SAVE_SLOT_COUNT})");
    let items: [(String, &str); 6] = [
        (
            "NEW RUN / LOADOUT".to_string(),
            "Pick class, biome, custom seed & mix unlocked weapons",
        ),
        (saves_label, "Resume or manage your 3 mid-run save slots"),
        (
            "MASTER DROP SHEET".to_string(),
            "Running drop counts & live inverse scarcity multipliers",
        ),
        (
            "CHALLENGES & UNLOCKS".to_string(),
            "Track goals that unlock starting flexibility",
        ),
        #[cfg(target_arch = "wasm32")]
        (
            "SETTINGS (AUDIO & GFX)".to_string(),
            "Adjust Volume, Glow, Scanlines & Particles live",
        ),
        #[cfg(not(target_arch = "wasm32"))]
        (
            "SETTINGS (LAUNCHER)".to_string(),
            "Re-open Resolution, Volume & Graphics window",
        ),
        #[cfg(target_arch = "wasm32")]
        (
            "TOGGLE FULLSCREEN".to_string(),
            "Expand SPLITS across your entire browser screen",
        ),
        #[cfg(not(target_arch = "wasm32"))]
        ("QUIT".to_string(), "Exit SPLITS"),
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
    #[cfg(not(target_arch = "wasm32"))]
    if is_key_pressed(KeyCode::Q) {
        app.should_quit = true;
    }

    for (idx, (label, desc)) in items.iter().enumerate() {
        let rect = Rect::new(220.0, 174.0 + (idx as f32) * 58.0, 840.0, 48.0);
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
            rect.x + 16.0,
            rect.y + 31.0,
            21.0,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                WHITE
            },
        );
        draw_text(
            desc,
            rect.x + 340.0,
            rect.y + 30.0,
            16.5,
            Color::from_rgba(154, 166, 198, 255),
        );
    }

    draw_rectangle(
        140.0,
        546.0,
        1000.0,
        114.0,
        Color::from_rgba(16, 18, 28, 255),
    );
    draw_rectangle_lines(
        140.0,
        546.0,
        1000.0,
        114.0,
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
        164.0,
        584.0,
        19.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "Explore a massive 240x160 world in near-total darkness  •  Press [F5] mid-run to Quick-Save Slot 1",
        164.0,
        616.0,
        16.5,
        Color::from_rgba(154, 166, 198, 255),
    );
    draw_text(
        "Damage scales continuously with time survived — stay sharp as late-run zombie hits escalate!",
        164.0,
        642.0,
        16.0,
        Color::from_rgba(132, 214, 188, 255),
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
                app.refresh_save_slots();
                app.loadout_error = None;
                app.screen = GuiScreen::SaveSlots;
            }
            2 => {
                app.return_screen = GuiScreen::Title;
                app.screen = GuiScreen::DropSheet;
            }
            3 => app.screen = GuiScreen::Challenges,
            4 => {
                #[cfg(target_arch = "wasm32")]
                {
                    app.return_screen = GuiScreen::Title;
                    app.settings_cursor = 0;
                    app.screen = GuiScreen::PauseSettings;
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    app.reopen_launcher = true;
                }
            }
            _ => {
                #[cfg(target_arch = "wasm32")]
                {
                    app.settings.fullscreen = !app.settings.fullscreen;
                    set_fullscreen(app.settings.fullscreen);
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    app.should_quit = true;
                }
            }
        }
    }
}

fn update_and_draw_save_slots(app: &mut GuiApp, sounds: &SoundBank, vm: Vec2, clicked: bool) {
    draw_rectangle_lines(
        18.0,
        18.0,
        VIRTUAL_W - 36.0,
        VIRTUAL_H - 36.0,
        3.0,
        Color::from_rgba(72, 232, 142, 255),
    );
    draw_text(
        "SAVED RUNS — RESUME OR MANAGE SLOTS",
        46.0,
        68.0,
        34.0,
        Color::from_rgba(72, 232, 142, 255),
    );
    draw_text(
        "Save mid-run anytime from Pause [P/Esc] or Quick-Save [F5]",
        46.0,
        98.0,
        18.0,
        Color::from_rgba(154, 166, 198, 255),
    );

    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.save_slot_index = (app.save_slot_index + SAVE_SLOT_COUNT - 1) % SAVE_SLOT_COUNT;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
        app.save_slot_index = (app.save_slot_index + 1) % SAVE_SLOT_COUNT;
        sounds.play_ui_blip(&app.settings);
    }

    let mut resume_slot: Option<usize> = None;
    let mut del_slot: Option<usize> = None;

    for idx in 0..SAVE_SLOT_COUNT {
        let slot_num = idx + 1;
        let y = 138.0 + (idx as f32) * 144.0;
        let card = Rect::new(46.0, y, 960.0, 122.0);
        let del_btn = Rect::new(1026.0, y + 34.0, 200.0, 54.0);
        let hovered = card.contains(vm);
        if hovered {
            app.save_slot_index = idx;
        }
        let sel = app.save_slot_index == idx;

        draw_rectangle(
            card.x,
            card.y,
            card.w,
            card.h,
            if sel {
                Color::from_rgba(32, 42, 74, 255)
            } else {
                Color::from_rgba(16, 19, 30, 255)
            },
        );
        draw_rectangle_lines(
            card.x,
            card.y,
            card.w,
            card.h,
            2.0,
            if sel {
                Color::from_rgba(72, 232, 142, 255)
            } else {
                Color::from_rgba(54, 66, 102, 255)
            },
        );

        if let Some(ref meta) = app.save_slots[idx] {
            draw_text(
                format!(
                    "SLOT {slot_num}  —  {} + {}   •   {}",
                    class_spec(meta.class).name,
                    weapon_spec(meta.weapon).name,
                    biome_spec(meta.biome).name
                ),
                card.x + 22.0,
                card.y + 38.0,
                25.0,
                Color::from_rgba(48, 238, 255, 255),
            );
            draw_text(
                format!(
                    "WAVE {}   •   TIME {} (DMG x{:.2})   •   SCORE {}   •   HP {}/{}",
                    meta.wave,
                    format_mm_ss(meta.elapsed),
                    time_damage_multiplier(meta.elapsed),
                    meta.score,
                    meta.hp,
                    meta.max_hp
                ),
                card.x + 22.0,
                card.y + 74.0,
                20.0,
                Color::from_rgba(255, 212, 59, 255),
            );
            draw_text(
                format!(
                    "WORLD SEED: {}   •   Click or press ENTER to Resume",
                    meta.seed
                ),
                card.x + 22.0,
                card.y + 104.0,
                17.0,
                Color::from_rgba(164, 178, 212, 255),
            );

            let del_hover = del_btn.contains(vm);
            draw_rectangle(
                del_btn.x,
                del_btn.y,
                del_btn.w,
                del_btn.h,
                if del_hover {
                    Color::from_rgba(178, 44, 68, 255)
                } else {
                    Color::from_rgba(88, 28, 42, 255)
                },
            );
            draw_text(
                "DELETE [X]",
                del_btn.x + 42.0,
                del_btn.y + 34.0,
                20.0,
                WHITE,
            );

            if (hovered && clicked)
                || (sel && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space)))
            {
                resume_slot = Some(slot_num);
            }
            if (del_hover && clicked) || (sel && is_key_pressed(KeyCode::X)) {
                del_slot = Some(slot_num);
            }
        } else {
            draw_text(
                format!("SLOT {slot_num}  —  [EMPTY SAVE SLOT]"),
                card.x + 22.0,
                card.y + 52.0,
                24.0,
                Color::from_rgba(116, 124, 152, 255),
            );
            draw_text(
                "Start a run and press [P] or [F5] to save your progress here.",
                card.x + 22.0,
                card.y + 88.0,
                17.0,
                Color::from_rgba(92, 100, 126, 255),
            );
        }
    }

    if let Some(slot) = resume_slot {
        sounds.play_ui_blip(&app.settings);
        app.load_saved_slot(slot);
        return;
    }
    if let Some(slot) = del_slot {
        sounds.play_ui_blip(&app.settings);
        let _ = delete_run_slot(&app.cfg.save_path, slot);
        app.refresh_save_slots();
    }

    if let Some(ref err) = app.loadout_error {
        draw_text(err, 46.0, 594.0, 19.0, Color::from_rgba(255, 76, 102, 255));
    }

    let back_rect = Rect::new(46.0, 632.0, 220.0, 46.0);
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

    if is_key_pressed(KeyCode::Escape) || (clicked && hover) {
        sounds.play_ui_blip(&app.settings);
        app.screen = GuiScreen::Title;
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
        let col_idx = idx / 9;
        let row_idx = idx % 9;
        let x = 34.0 + (col_idx as f32) * 408.0;
        let y = 104.0 + (row_idx as f32) * 58.0;
        let rgb = kind.rgb();
        let frame_rgb = spec.rarity.frame_rgb();

        draw_rectangle(x, y, 396.0, 52.0, Color::from_rgba(16, 19, 30, 255));
        draw_rectangle_lines(x, y, 396.0, 52.0, 1.5, rgb_to_mq(frame_rgb, 190));
        draw_rectangle(x + 3.0, y + 3.0, 5.0, 46.0, rgb_to_mq(rgb, 255));
        draw_texture_ex(
            sprites.powerup_sprite(*kind),
            x + 13.0,
            y + 10.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(30.0, 30.0)),
                ..Default::default()
            },
        );

        draw_text(
            format!("[{}] {}", spec.color_label, spec.name),
            x + 50.0,
            y + 19.0,
            14.5,
            rgb_to_mq(rgb, 255),
        );
        let short_power = if spec.power_summary.len() > 36 {
            format!("{}...", &spec.power_summary[..34])
        } else {
            spec.power_summary.to_string()
        };
        draw_text(
            &short_power,
            x + 50.0,
            y + 34.0,
            11.5,
            Color::from_rgba(196, 206, 234, 255),
        );
        draw_text(
            spec.rarity.label(),
            x + 50.0,
            y + 47.0,
            10.5,
            rgb_to_mq(frame_rgb, 225),
        );

        let mult_col = if mult >= 1.25 {
            Color::from_rgba(255, 212, 59, 255)
        } else if mult <= 0.80 {
            Color::from_rgba(255, 110, 120, 255)
        } else {
            Color::from_rgba(72, 232, 142, 255)
        };
        draw_text(format!("#{count}"), x + 332.0, y + 20.0, 14.0, WHITE);
        draw_text(format!("{mult:.2}x"), x + 328.0, y + 41.0, 16.0, mult_col);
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
        58.0,
        34.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "Arrow Keys / Click  •  Type Seed on SEED Row  •  Esc Back",
        380.0,
        55.0,
        17.5,
        Color::from_rgba(150, 162, 196, 255),
    );

    if is_key_pressed(KeyCode::Escape) {
        app.screen = GuiScreen::Title;
        sounds.play_ui_blip(&app.settings);
        return;
    }

    // Drain typed characters for the editable WORLD SEED row (row index 3).
    let editing_seed = app.loadout_row == 3;
    while let Some(ch) = get_char_pressed() {
        if editing_seed
            && (ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
            && app.seed_input.len() < 18
        {
            app.seed_input.push(ch);
        }
    }
    if editing_seed && is_key_pressed(KeyCode::Backspace) {
        app.seed_input.pop();
    }

    let row_count = 8usize;
    if is_key_pressed(KeyCode::Up) || (!editing_seed && is_key_pressed(KeyCode::W)) {
        app.loadout_row = (app.loadout_row + row_count - 1) % row_count;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || (!editing_seed && is_key_pressed(KeyCode::S)) {
        app.loadout_row = (app.loadout_row + 1) % row_count;
        app.loadout_error = None;
        sounds.play_ui_blip(&app.settings);
    }

    let left = is_key_pressed(KeyCode::Left) || (!editing_seed && is_key_pressed(KeyCode::A));
    let right = is_key_pressed(KeyCode::Right) || (!editing_seed && is_key_pressed(KeyCode::D));
    let enter = is_key_pressed(KeyCode::Enter) || (!editing_seed && is_key_pressed(KeyCode::Space));

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    let b_spec = biome_spec(app.loadout.starting_biome);
    let allowed_weapons = app.profile.allowed_weapons_for_class(app.loadout.class);
    let slots = app.profile.starter_powerup_slots();
    let seed_display = if app.seed_input.is_empty() {
        "< RANDOM >".to_string()
    } else {
        format!("[ {} ]", app.seed_input)
    };

    let rows: [(&str, String, String, Color); 8] = [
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
            "WORLD SEED",
            seed_display,
            format!(
                "Type numbers/words or ←/→ to roll random  (Hash: {})",
                app.resolved_seed()
            ),
            Color::from_rgba(255, 212, 59, 255),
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
            "▶  ENTER THE 240x160 DARKNESS  ◀".to_string(),
            "Press Enter or Click to start Wave 1".to_string(),
            Color::from_rgba(72, 232, 142, 255),
        ),
    ];

    for (idx, (label, val, sub, col)) in rows.iter().enumerate() {
        let rect = Rect::new(42.0, 82.0 + (idx as f32) * 68.0, 680.0, 60.0);
        let hovered = rect.contains(vm);
        if hovered {
            app.loadout_row = idx;
        }
        let sel = app.loadout_row == idx;

        let bg = if idx == 7 && sel {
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

        if idx == 7 {
            let fg = if sel {
                Color::from_rgba(12, 14, 22, 255)
            } else {
                *col
            };
            draw_text(val, rect.x + 122.0, rect.y + 30.0, 24.0, fg);
            draw_text(sub, rect.x + 195.0, rect.y + 50.0, 14.5, fg);
        } else {
            draw_text(label, rect.x + 14.0, rect.y + 28.0, 19.0, WHITE);
            draw_text(val, rect.x + 166.0, rect.y + 28.0, 21.0, *col);
            draw_text(
                sub,
                rect.x + 14.0,
                rect.y + 49.0,
                14.0,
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

    // Right inspector card.
    draw_rectangle(748.0, 82.0, 488.0, 536.0, Color::from_rgba(16, 19, 30, 255));
    draw_rectangle_lines(
        748.0,
        82.0,
        488.0,
        536.0,
        2.0,
        Color::from_rgba(74, 92, 146, 255),
    );

    let c_spec = class_spec(app.loadout.class);
    let w_spec = weapon_spec(app.loadout.weapon);
    let b_spec = biome_spec(app.loadout.starting_biome);
    draw_texture_ex(
        sprites.class_sprite(app.loadout.class),
        776.0,
        104.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(88.0, 88.0)),
            ..Default::default()
        },
    );
    draw_text(
        format!("{} [{}]", c_spec.name.to_uppercase(), c_spec.tag),
        884.0,
        132.0,
        27.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        format!("HP: {}   SPEED: {:.1}", c_spec.max_hp, c_spec.move_speed),
        884.0,
        162.0,
        19.0,
        Color::from_rgba(255, 76, 102, 255),
    );
    draw_text(
        format!(
            "MAGNET: {:.1}m   FOCUS: {:.0}%",
            c_spec.magnet_radius,
            c_spec.focus_speed_mult * 100.0
        ),
        884.0,
        190.0,
        17.5,
        Color::from_rgba(124, 224, 255, 255),
    );

    draw_text(
        format!("PASSIVE: {}", c_spec.passive_name),
        776.0,
        232.0,
        20.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text_wrapped(
        c_spec.passive_desc,
        776.0,
        258.0,
        430.0,
        16.5,
        Color::from_rgba(182, 194, 224, 255),
    );

    draw_line(
        772.0,
        312.0,
        1212.0,
        312.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("WEAPON: {}", w_spec.name),
        776.0,
        344.0,
        21.0,
        Color::from_rgba(255, 224, 78, 255),
    );
    draw_text_wrapped(
        w_spec.description,
        776.0,
        370.0,
        430.0,
        16.5,
        Color::from_rgba(182, 194, 224, 255),
    );
    draw_text(
        format!(
            "BASE DMG: {:.0} (+40%/min)  •  PELLETS: {}  •  RATE: {:.1}/s",
            w_spec.damage,
            w_spec.pellets,
            1.0 / w_spec.fire_interval
        ),
        776.0,
        426.0,
        16.5,
        WHITE,
    );

    draw_line(
        772.0,
        448.0,
        1212.0,
        448.0,
        1.0,
        Color::from_rgba(54, 66, 102, 255),
    );
    draw_text(
        format!("WORLD: {} (240x160)", b_spec.name),
        776.0,
        478.0,
        19.0,
        Color::from_rgba(132, 238, 178, 255),
    );
    draw_text_wrapped(
        b_spec.env_tip,
        776.0,
        504.0,
        430.0,
        15.5,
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
        594.0,
        17.5,
        Color::from_rgba(255, 212, 59, 255),
    );

    if let Some(ref err) = app.loadout_error {
        draw_rectangle(
            42.0,
            636.0,
            1194.0,
            42.0,
            Color::from_rgba(104, 24, 38, 255),
        );
        draw_text(err, 60.0, 663.0, 19.0, WHITE);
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
        3 => {
            // Roll a fresh deterministic-friendly 6-digit seed!
            let rolled =
                (generate_seed().wrapping_add((delta as u64).wrapping_mul(7919))) % 1_000_000;
            app.seed_input = rolled.to_string();
        }
        4 | 5 => {
            let slot_idx = row - 4;
            if slot_idx >= app.profile.starter_powerup_slots() {
                app.loadout_error = Some(
                    "Starter powerup slot locked! Complete Hoarder / Untouchable challenges."
                        .to_string(),
                );
                return;
            }
            let mut opts: Vec<Option<PowerupKind>> =
                Vec::with_capacity(PowerupKind::STARTER_ELIGIBLE.len() + 1);
            opts.push(None);
            for &p in &PowerupKind::STARTER_ELIGIBLE {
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
        6 => {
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
        app.pause_status = None;
        app.pause_cursor = 0;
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
    if is_key_pressed(KeyCode::F5) {
        app.save_current_run(1);
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::F) {
        app.focus_toggled = !app.focus_toggled;
    }
    if is_key_pressed(KeyCode::E) || is_mouse_button_pressed(MouseButton::Right) {
        if let Some(ref mut game) = app.game {
            if engine::trigger_blink_dash(game) {
                sounds.play_sfx(sounds.graze.as_ref(), &app.settings, 0.95);
            }
        }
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
    let mut opened_card_draft = false;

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
            if game.pending_cards.is_some() {
                sounds.play_sfx(sounds.powerup.as_ref(), &app.settings, 0.95);
                opened_card_draft = true;
                break;
            }
            if game.game_over {
                finished = true;
                break;
            }
        }
    }

    if opened_card_draft {
        app.card_cursor = 0;
        app.card_lockout = 0.24;
        app.screen = GuiScreen::CardDraft;
        return;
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

    let cam = state.camera_origin();
    let b_spec = biome_spec(state.biome);
    let dmg_mult = time_damage_multiplier(state.elapsed);
    let incoming_hit = enemy_damage_for_time(state.elapsed);

    let ax = ARENA_X + shake_x;
    let ay = ARENA_Y + shake_y;
    let px_per_x = ARENA_PX_W / VIEWPORT_WIDTH;
    let px_per_y = ARENA_PX_H / VIEWPORT_HEIGHT;

    let world_to_px = |p: crate::domain::types::Vec2| -> Vec2 {
        vec2(ax + (p.x - cam.x) * px_per_x, ay + (p.y - cam.y) * px_per_y)
    };
    let in_view = |p: crate::domain::types::Vec2, margin: f32| -> bool {
        p.x >= cam.x - margin
            && p.x <= cam.x + VIEWPORT_WIDTH + margin
            && p.y >= cam.y - margin
            && p.y <= cam.y + VIEWPORT_HEIGHT + margin
    };

    // 0. 32-bit World-locked Dungeon Flagstone / Moss / Vine Floor (scrolls smoothly across 240x160!).
    let tile_units = 2.5_f32;
    let first_tx = (cam.x / tile_units).floor() as i32;
    let last_tx = ((cam.x + VIEWPORT_WIDTH) / tile_units).ceil() as i32;
    let first_ty = (cam.y / tile_units).floor() as i32;
    let last_ty = ((cam.y + VIEWPORT_HEIGHT) / tile_units).ceil() as i32;
    let tile_tint = if app.settings.hit_flash && state.damage_flash_timer > 0.14 {
        Color::from_rgba(255, 118, 128, 255)
    } else {
        WHITE
    };
    let tile_px_w = tile_units * px_per_x + 0.6;
    let tile_px_h = tile_units * px_per_y + 0.6;

    for ty in first_ty..=last_ty {
        for tx in first_tx..=last_tx {
            let wx = (tx as f32) * tile_units;
            let wy = (ty as f32) * tile_units;
            let sx = ax + (wx - cam.x) * px_per_x;
            let sy = ay + (wy - cam.y) * px_per_y;
            draw_texture_ex(
                sprites.floor_tile(state.biome, tx, ty),
                sx,
                sy,
                tile_tint,
                DrawTextureParams {
                    dest_size: Some(vec2(tile_px_w, tile_px_h)),
                    ..Default::default()
                },
            );
        }
    }

    // 0b. Persistent crimson blood splatters & arterial pools on the ground!
    for decal in &state.blood_decals {
        if !in_view(decal.pos, decal.radius + 0.5) {
            continue;
        }
        let sp = world_to_px(decal.pos);
        let r_px = decal.radius * px_per_x * 0.62;
        let (outer, inner) = match decal.shade {
            0 => (
                Color::from_rgba(128, 12, 24, 215),
                Color::from_rgba(182, 20, 38, 225),
            ),
            1 => (
                Color::from_rgba(98, 8, 18, 220),
                Color::from_rgba(154, 16, 32, 230),
            ),
            _ => (
                Color::from_rgba(148, 18, 32, 210),
                Color::from_rgba(208, 28, 48, 220),
            ),
        };
        draw_circle(sp.x, sp.y, r_px, outer);
        draw_circle(sp.x + r_px * 0.25, sp.y - r_px * 0.18, r_px * 0.52, inner);
        draw_rectangle(
            sp.x - r_px * 0.9,
            sp.y + r_px * 0.3,
            r_px * 0.4,
            r_px * 0.35,
            outer,
        );
    }

    // 1. Reactive Biome Environment Features inside camera view.
    for feat in &state.env_features {
        if !in_view(feat.pos, feat.radius + 1.0) {
            continue;
        }
        let sp = world_to_px(feat.pos);
        let r_px = feat.radius * px_per_x;
        let active = feat.state != EnvFeatureState::Dormant;
        let fill = if active {
            rgb_to_mq(feat.color, 145)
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

    // 1b. Ground Fire Patches (base scorch under darkness).
    for fire in &state.fire_patches {
        if !in_view(fire.pos, fire.radius + 1.0) {
            continue;
        }
        let sp = world_to_px(fire.pos);
        let fade = (fire.lifetime / fire.max_lifetime.max(0.1)).clamp(0.2, 1.0);
        let r_px = fire.radius * px_per_x * (0.85 + 0.15 * fade);
        let col = if fire.hurts_player {
            Color::from_rgba(186, 36, 22, (165.0 * fade) as u8)
        } else {
            Color::from_rgba(220, 88, 24, (175.0 * fade) as u8)
        };
        draw_circle(sp.x, sp.y, r_px, col);
    }

    // 1c. Solid 32-Bit Dungeon Room Obstacles (stone pillars, mossy walls, torch columns, sarcophagi).
    for obs in &state.obstacles {
        if !in_view(obs.pos, obs.half_w.max(obs.half_h) + 2.0) {
            continue;
        }
        let sp = world_to_px(obs.pos);
        let w_px = obs.half_w * 2.0 * px_per_x + 12.0;
        let h_px = obs.half_h * 2.0 * px_per_y + 16.0;
        draw_texture_ex(
            sprites.obstacle_sprite(obs.kind, obs.vine_variant),
            sp.x - w_px * 0.5,
            sp.y - h_px * 0.54,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(w_px, h_px)),
                ..Default::default()
            },
        );
    }

    // 2. Non-luminous Particles (blood drops & zombie bursts) under darkness.
    let step = app.settings.particle_density.draw_step();
    for (idx, p) in state.particles.iter().enumerate() {
        if !idx.is_multiple_of(step) || !in_view(p.pos, 0.5) {
            continue;
        }
        if matches!(
            p.kind,
            ParticleKind::FlameEmber
                | ParticleKind::LightningArc
                | ParticleKind::HealNova
                | ParticleKind::BladeSlash
                | ParticleKind::SporeGlow
        ) {
            continue;
        }
        let sp = world_to_px(p.pos);
        let alpha = ((p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0) * 255.0) as u8;
        let sz = if p.kind == ParticleKind::BloodDrop {
            5.5
        } else {
            6.0
        };
        draw_rectangle(
            sp.x - sz * 0.5,
            sp.y - sz * 0.5,
            sz,
            sz,
            rgb_to_mq(p.rgb, alpha),
        );
    }

    // 3. Powerup Pickups in view.
    for pickup in &state.pickups {
        if !in_view(pickup.pos, 1.0) {
            continue;
        }
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        let sp = world_to_px(pickup.pos);
        let bob = (pickup.age * 6.0).sin() * 3.0;
        let sz = if pickup.kind.is_rare_light_relic() {
            32.0
        } else {
            24.0
        };
        draw_texture_ex(
            sprites.powerup_sprite(pickup.kind),
            sp.x - sz * 0.5,
            sp.y - sz * 0.5 + bob,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(sz, sz)),
                ..Default::default()
            },
        );
    }

    // 4. Zombies & Bosses in view.
    for e in &state.enemies {
        if !in_view(e.pos, 2.2) {
            continue;
        }
        let sp = world_to_px(e.pos);
        let size = if e.kind.is_boss() {
            92.0
        } else if e.kind == EnemyKind::NecroTurret || e.kind == EnemyKind::Bloater {
            50.0
        } else {
            42.0
        };
        let tint = if app.settings.hit_flash && e.hit_flash > 0.0 {
            Color::new(2.0, 2.0, 2.0, 1.0)
        } else if e.chill_timer > 0.0 {
            Color::from_rgba(140, 226, 255, 255)
        } else if e.burn_timer > 0.0 && ((state.elapsed * 12.0) as u32).is_multiple_of(2) {
            Color::from_rgba(255, 160, 84, 255)
        } else if e.bleed_timer > 0.0 && ((state.elapsed * 10.0) as u32).is_multiple_of(2) {
            Color::from_rgba(255, 96, 112, 255)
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
        if e.hp < e.max_hp && !e.kind.is_boss() {
            let ratio = (e.hp / e.max_hp).clamp(0.0, 1.0);
            draw_rectangle(
                sp.x - 16.0,
                sp.y - size * 0.5 - 6.0,
                32.0,
                4.0,
                Color::from_rgba(40, 16, 24, 220),
            );
            draw_rectangle(
                sp.x - 16.0,
                sp.y - size * 0.5 - 6.0,
                32.0 * ratio,
                4.0,
                Color::from_rgba(255, 68, 92, 255),
            );
        }
    }

    // 5. High-detail 32-bit Player sprite.
    let pp = world_to_px(state.player.pos);
    let blink_skip =
        state.player.invuln_timer > 0.0 && ((state.elapsed * 18.0) as u32).is_multiple_of(2);
    if !blink_skip {
        draw_texture_ex(
            sprites.class_sprite(state.player.class),
            pp.x - 23.0,
            pp.y - 23.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(46.0, 46.0)),
                ..Default::default()
            },
        );
    }

    // 6. DYNAMIC 2D DARKNESS + COLORED LIGHTMAP IN CAMERA SPACE!
    let lights = collect_light_sources(state);
    lightmap.update(state, &lights, cam);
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

    // 7. HIGHLIGHTED POST-DARKNESS GLOW & BLOOM PASS (collecting light sources is the star!).
    let glow_on = app.settings.bullet_glow;

    // 7a. Player collected-light glowing halo ring + UNMISTAKABLE PLAYER HIGHLIGHT BEACON!
    if glow_on {
        let light_r_px = state.player.effective_light_radius() * px_per_x;
        let pulse = 1.0 + 0.03 * (state.elapsed * 4.5).sin();
        let lrgb = state.player.lantern_rgb;
        draw_circle(
            pp.x,
            pp.y,
            (light_r_px * 0.34 * pulse).min(96.0),
            rgb_to_mq(lrgb, 26),
        );
        draw_circle(
            pp.x,
            pp.y,
            (light_r_px * 0.16 * pulse).min(48.0),
            rgb_to_mq(lrgb, 36),
        );
        draw_circle_lines(
            pp.x,
            pp.y,
            (light_r_px * 0.92).min(ARENA_PX_W * 0.55),
            1.4,
            rgb_to_mq(lrgb, 44),
        );
    }

    // 7a1. High-visibility Player Ground Beacon, Shield Barrier Ring & Cyan-White Silhouette Outline!
    {
        let p_pulse = 1.0 + 0.06 * (state.elapsed * 6.0).sin();
        // Soft bright spotlight disc right under the player so you NEVER lose track of yourself.
        draw_circle(
            pp.x,
            pp.y + 4.0,
            24.0 * p_pulse,
            Color::from_rgba(72, 246, 255, 44),
        );
        draw_circle_lines(
            pp.x,
            pp.y + 4.0,
            24.0 * p_pulse,
            2.2,
            Color::from_rgba(128, 252, 255, 215),
        );
        // Four crisp corner locator ticks around player feet
        let tick_r = 28.0 * p_pulse;
        for (dx, dy) in [(-1.0_f32, 0.0_f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            draw_line(
                pp.x + dx * (tick_r - 5.0),
                pp.y + 4.0 + dy * (tick_r - 5.0),
                pp.x + dx * (tick_r + 2.0),
                pp.y + 4.0 + dy * (tick_r + 2.0),
                2.2,
                WHITE,
            );
        }
        // Directional facing/movement chevron
        let fdir = state.player.facing.normalized();
        if fdir.len_sq() > 1e-4 {
            let tip = vec2(pp.x + fdir.x * 32.0, pp.y + fdir.y * 32.0);
            let perp = vec2(-fdir.y, fdir.x);
            let b1 = vec2(
                pp.x + fdir.x * 24.0 + perp.x * 5.0,
                pp.y + fdir.y * 24.0 + perp.y * 5.0,
            );
            let b2 = vec2(
                pp.x + fdir.x * 24.0 - perp.x * 5.0,
                pp.y + fdir.y * 24.0 - perp.y * 5.0,
            );
            draw_triangle(tip, b1, b2, Color::from_rgba(168, 255, 255, 230));
        }

        // Shimmering Energy Shield aura ring when player has active shields!
        if state.player.shield > 0 {
            let sh_r = 29.0 + 1.5 * (state.elapsed * 8.0).sin();
            draw_circle(pp.x, pp.y, sh_r, Color::from_rgba(68, 206, 255, 32));
            draw_circle_lines(pp.x, pp.y, sh_r, 2.5, Color::from_rgba(92, 232, 255, 235));
        }

        // Re-draw crisp 32-bit Player sprite ABOVE darkness with a bright cyan-white silhouette outline!
        if !blink_skip {
            draw_outlined_sprite(
                sprites.class_sprite(state.player.class),
                sprites.class_mask(state.player.class),
                pp,
                46.0,
                2.2,
                WHITE,
                Color::from_rgba(124, 252, 255, 255),
            );
        }
    }

    // 7a2. Dungeon Wall & Pillar Torches blazing with warm medieval amber firelight above darkness!
    for obs in &state.obstacles {
        if !obs.has_torch || !in_view(obs.pos, 3.0) {
            continue;
        }
        let tp = world_to_px(obs.pos + crate::domain::types::Vec2::new(0.0, -obs.half_h * 0.45));
        let flick = (state.elapsed * 12.5 + obs.pos.x * 1.3 + obs.pos.y * 0.9).sin() * 2.4;
        if glow_on {
            draw_circle(
                tp.x,
                tp.y - 2.0,
                34.0 + flick * 1.6,
                Color::from_rgba(255, 134, 38, 34),
            );
            draw_circle(
                tp.x,
                tp.y - 2.0,
                19.0 + flick,
                Color::from_rgba(255, 178, 52, 72),
            );
        }
        draw_circle(
            tp.x,
            tp.y - 1.0,
            6.5 + flick * 0.35,
            Color::from_rgba(255, 132, 32, 235),
        );
        draw_circle(
            tp.x,
            tp.y - 4.0 - flick * 0.25,
            4.2,
            Color::from_rgba(255, 226, 86, 245),
        );
        draw_circle(tp.x, tp.y - 5.0 - flick * 0.2, 2.0, WHITE);
    }

    // 7b. Active lit biome features glow vividly out of the dark!
    if glow_on {
        for feat in &state.env_features {
            if feat.state == EnvFeatureState::Dormant || !in_view(feat.pos, feat.radius + 1.5) {
                continue;
            }
            let sp = world_to_px(feat.pos);
            let pulse = 1.0 + 0.12 * (state.elapsed * 7.0 + feat.pos.x).sin();
            let r = feat.radius * px_per_x * pulse;
            draw_circle(sp.x, sp.y, r * 1.15, rgb_to_mq(feat.color, 34));
            draw_circle(sp.x, sp.y, r * 0.62, rgb_to_mq(feat.color, 58));
            draw_circle(sp.x, sp.y, r * 0.22, Color::from_rgba(255, 250, 224, 150));
        }
    }

    // 7c. Roaring Ground Fire Patches (Hostile enemy fire gets a crisp crimson danger outline!).
    for fire in &state.fire_patches {
        if !in_view(fire.pos, fire.radius + 1.5) {
            continue;
        }
        let sp = world_to_px(fire.pos);
        let fade = (fire.lifetime / fire.max_lifetime.max(0.1)).clamp(0.2, 1.0);
        let flick = (state.elapsed * 16.0 + fire.pos.x * 3.0).sin() * 3.5;
        let r_px = fire.radius * px_per_x * (0.85 + 0.15 * fade);
        if glow_on {
            draw_circle(
                sp.x,
                sp.y,
                r_px * 1.45 + flick,
                Color::from_rgba(255, 118, 28, (54.0 * fade) as u8),
            );
            draw_circle(
                sp.x,
                sp.y,
                r_px * 0.95 + flick * 0.6,
                Color::from_rgba(255, 176, 44, (86.0 * fade) as u8),
            );
        }
        // Clear friend-vs-foe outline on fire pools!
        if fire.hurts_player {
            draw_circle_lines(
                sp.x,
                sp.y,
                r_px + 2.0,
                3.5,
                Color::from_rgba(12, 4, 8, (220.0 * fade) as u8),
            );
            draw_circle_lines(
                sp.x,
                sp.y,
                r_px,
                2.4,
                Color::from_rgba(255, 42, 72, (245.0 * fade) as u8),
            );
        } else {
            draw_circle_lines(
                sp.x,
                sp.y,
                r_px,
                1.5,
                Color::from_rgba(124, 244, 255, (140.0 * fade) as u8),
            );
        }
        // Dancing pixel flame tongues!
        for k in 0..3 {
            let ang = (k as f32) * 2.1 + state.elapsed * 4.0 + fire.pos.y;
            let ox = ang.cos() * r_px * 0.36;
            let oy = ang.sin() * r_px * 0.26 - 4.0;
            let h = 8.0 + ((state.elapsed * 18.0 + k as f32).sin().abs() * 7.0);
            draw_circle(
                sp.x + ox,
                sp.y + oy,
                6.5 * fade,
                Color::from_rgba(255, 128, 32, (215.0 * fade) as u8),
            );
            draw_circle(
                sp.x + ox,
                sp.y + oy - h * 0.28,
                3.8 * fade,
                Color::from_rgba(255, 232, 92, (235.0 * fade) as u8),
            );
            draw_circle(
                sp.x + ox,
                sp.y + oy - h * 0.45,
                1.8 * fade,
                Color::from_rgba(255, 255, 236, (220.0 * fade) as u8),
            );
        }
    }

    // 7d1. Illuminated Enemies & Bosses: Vivid Hostile CRIMSON-RED Outlines & Threat Rings!
    for e in &state.enemies {
        if !in_view(e.pos, 2.2) {
            continue;
        }
        let (vis, _) = engine::light_at(state, &lights, e.pos);
        let reveal = if e.kind.is_boss() {
            (vis * 1.4).clamp(0.75, 1.0)
        } else if e.carries_torch {
            (vis * 1.25).clamp(0.68, 1.0)
        } else {
            ((vis - 0.10) * 2.4).clamp(0.0, 1.0)
        };
        if reveal <= 0.08 {
            continue;
        }
        let sp = world_to_px(e.pos);
        let size = if e.kind.is_boss() {
            92.0
        } else if e.kind == EnemyKind::NecroTurret || e.kind == EnemyKind::Bloater {
            50.0
        } else {
            42.0
        };
        let threat_r = size * 0.44;
        if e.kind.is_boss() {
            let bpulse = 1.0 + 0.05 * (state.elapsed * 6.5).sin();
            draw_circle_lines(
                sp.x,
                sp.y + 6.0,
                threat_r * 1.18 * bpulse,
                3.0,
                Color::from_rgba(255, 42, 72, (235.0 * reveal) as u8),
            );
            draw_circle_lines(
                sp.x,
                sp.y + 6.0,
                threat_r * 1.04 * bpulse,
                1.8,
                Color::from_rgba(255, 198, 62, (215.0 * reveal) as u8),
            );
        } else {
            draw_circle_lines(
                sp.x,
                sp.y + 5.0,
                threat_r,
                2.0,
                Color::from_rgba(255, 48, 76, (215.0 * reveal) as u8),
            );
        }
        let tint = if app.settings.hit_flash && e.hit_flash > 0.0 {
            Color::new(2.0, 2.0, 2.0, reveal)
        } else if e.chill_timer > 0.0 {
            Color::from_rgba(148, 228, 255, (255.0 * reveal) as u8)
        } else if e.burn_timer > 0.0 && ((state.elapsed * 12.0) as u32).is_multiple_of(2) {
            Color::from_rgba(255, 168, 92, (255.0 * reveal) as u8)
        } else if e.bleed_timer > 0.0 && ((state.elapsed * 10.0) as u32).is_multiple_of(2) {
            Color::from_rgba(255, 104, 118, (255.0 * reveal) as u8)
        } else {
            Color::new(1.0, 1.0, 1.0, reveal)
        };
        let outline_col = if e.kind.is_boss() {
            Color::from_rgba(255, 46, 78, (255.0 * reveal) as u8)
        } else {
            Color::from_rgba(255, 56, 72, (240.0 * reveal) as u8)
        };
        draw_outlined_sprite(
            sprites.enemy_sprite(e.kind),
            sprites.enemy_mask(e.kind),
            sp,
            size,
            if e.kind.is_boss() { 3.0 } else { 2.0 },
            tint,
            outline_col,
        );
        if e.hp < e.max_hp && !e.kind.is_boss() {
            let ratio = (e.hp / e.max_hp).clamp(0.0, 1.0);
            let bar_w = 34.0;
            let bx = sp.x - bar_w * 0.5;
            let by = sp.y - size * 0.5 - 8.0;
            draw_rectangle(
                bx - 1.0,
                by - 1.0,
                bar_w + 2.0,
                7.0,
                Color::from_rgba(8, 6, 12, 235),
            );
            draw_rectangle(bx, by, bar_w, 5.0, Color::from_rgba(52, 16, 24, 230));
            draw_rectangle(
                bx,
                by,
                bar_w * ratio,
                5.0,
                Color::from_rgba(255, 52, 78, 255),
            );
        }
    }

    // 7d. Flickering Zombie Torches (multi-ring warm bloom!).
    for e in &state.enemies {
        if !e.carries_torch || !in_view(e.pos, 1.8) {
            continue;
        }
        let tp = world_to_px(e.pos + crate::domain::types::Vec2::new(0.45, -0.25));
        let spec = enemy_spec(e.kind);
        let flick = (state.elapsed * 14.0 + e.torch_phase).sin() * 2.0;
        let t_rgb = if e.chill_timer > 0.0 {
            RainbowColor::Blue.rgb()
        } else {
            spec.torch_rgb
        };
        let scale = if e.kind.is_boss() { 1.65 } else { 1.0 };
        draw_rectangle(
            tp.x - 1.5,
            tp.y + 2.0,
            3.0,
            8.0 * scale,
            Color::from_rgba(128, 86, 48, 225),
        );
        if glow_on {
            draw_circle(
                tp.x,
                tp.y - 1.0,
                (22.0 + flick * 1.4) * scale,
                rgb_to_mq(t_rgb, 34),
            );
            draw_circle(
                tp.x,
                tp.y - 1.0,
                (12.5 + flick) * scale,
                rgb_to_mq(t_rgb, 78),
            );
        }
        draw_circle(
            tp.x,
            tp.y - 1.0,
            (4.8 + flick * 0.4) * scale,
            rgb_to_mq(t_rgb, 245),
        );
        draw_circle(tp.x, tp.y - 2.0, 2.2 * scale, WHITE);
    }

    // 7e. Glowing Luminous Particles (Fire Embers, Lightning Arcs, Blade Slashes, Spores) above darkness!
    for (idx, p) in state.particles.iter().enumerate() {
        if !idx.is_multiple_of(step) || !in_view(p.pos, 0.8) {
            continue;
        }
        if !matches!(
            p.kind,
            ParticleKind::FlameEmber
                | ParticleKind::LightningArc
                | ParticleKind::HealNova
                | ParticleKind::BladeSlash
                | ParticleKind::SporeGlow
        ) {
            continue;
        }
        let sp = world_to_px(p.pos);
        let fade = (p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0);
        let alpha = (fade * 255.0) as u8;
        if glow_on {
            let halo_r = if p.kind == ParticleKind::FlameEmber {
                10.5 * fade + 3.0
            } else {
                8.5 * fade + 2.5
            };
            draw_circle(sp.x, sp.y, halo_r, rgb_to_mq(p.rgb, (fade * 74.0) as u8));
        }
        if p.kind == ParticleKind::BladeSlash {
            draw_line(
                sp.x - 7.0 * fade,
                sp.y - 5.0 * fade,
                sp.x + 7.0 * fade,
                sp.y + 5.0 * fade,
                2.5,
                rgb_to_mq(p.rgb, alpha),
            );
        } else {
            draw_rectangle(sp.x - 2.5, sp.y - 2.5, 5.0, 5.0, rgb_to_mq(p.rgb, alpha));
            draw_rectangle(
                sp.x - 1.0,
                sp.y - 1.0,
                2.0,
                2.0,
                Color::from_rgba(255, 255, 240, alpha),
            );
        }
    }

    // 7f. Powerup Pickups Glow + Dramatic Golden Beacon Pillars for Very Rare Light Relics!
    for pickup in &state.pickups {
        if !in_view(pickup.pos, 1.5) {
            continue;
        }
        if pickup.lifetime < 3.5 && ((pickup.age * 10.0) as u32).is_multiple_of(2) {
            continue;
        }
        let sp = world_to_px(pickup.pos);
        let bob = (pickup.age * 6.0).sin() * 3.0;
        let rgb = pickup.kind.rgb();
        let is_relic = pickup.kind.is_rare_light_relic();
        if glow_on {
            if is_relic {
                let pulse = 1.0 + 0.18 * (pickup.age * 7.0).sin();
                // Tall radiant light beam piercing the darkness!
                draw_rectangle(
                    sp.x - 11.0,
                    ay,
                    22.0,
                    (sp.y - ay).max(0.0),
                    rgb_to_mq(rgb, 36),
                );
                draw_rectangle(
                    sp.x - 4.0,
                    ay,
                    8.0,
                    (sp.y - ay).max(0.0),
                    rgb_to_mq(rgb, 85),
                );
                draw_circle(sp.x, sp.y + bob, 36.0 * pulse, rgb_to_mq(rgb, 55));
                draw_circle(sp.x, sp.y + bob, 22.0 * pulse, rgb_to_mq(rgb, 115));
                draw_circle_lines(sp.x, sp.y + bob, 26.0 * pulse, 2.0, WHITE);
            } else {
                draw_circle(sp.x, sp.y + bob, 19.0, rgb_to_mq(rgb, 42));
                draw_circle(sp.x, sp.y + bob, 12.0, rgb_to_mq(rgb, 75));
            }
        }
        // Re-draw crisp pickup icon with a golden-white loot diamond border so drops never look like attacks!
        let sz = if is_relic { 30.0 } else { 22.0 };
        draw_poly_lines(
            sp.x,
            sp.y + bob,
            4,
            sz * 0.78,
            0.0,
            2.0,
            Color::from_rgba(255, 236, 128, 225),
        );
        draw_texture_ex(
            sprites.powerup_sprite(pickup.kind),
            sp.x - sz * 0.5,
            sp.y - sz * 0.5 + bob,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(sz, sz)),
                ..Default::default()
            },
        );
        let color_already_claimed = state.one_per_color_mode
            && pickup.kind != PowerupKind::PrismMedkit
            && state.claimed_color_powerups[pickup
                .kind
                .rainbow_color()
                .unwrap_or(RainbowColor::Yellow)
                .index()]
            .is_some();
        let tag = if color_already_claimed {
            format!(
                "{} +MULT!",
                pickup
                    .kind
                    .rainbow_color()
                    .map_or("COLOR", RainbowColor::short_tag)
            )
        } else if is_relic {
            format!("* {} *", powerup_spec(pickup.kind).name.to_uppercase())
        } else {
            format!(
                "{} {:.1}x",
                powerup_spec(pickup.kind).badge,
                pickup.scarcity_mult
            )
        };
        draw_text(
            &tag,
            sp.x - if is_relic { 62.0 } else { 24.0 },
            sp.y + 24.0 + bob,
            if is_relic { 14.5 } else { 13.0 },
            rgb_to_mq(rgb, 255),
        );
    }

    // 7g. FRIENDLY Player Attacks (Bullets, Rail Slugs, Seeker Missiles, Sawblades)
    //     outlined in crisp COOL CYAN-WHITE so friendly fire never confuses with enemy bullets!
    for b in &state.player_bullets {
        if !in_view(b.pos, 1.2) {
            continue;
        }
        let sp = world_to_px(b.pos);
        let col = if b.is_rail {
            Color::from_rgba(148, 240, 255, 255)
        } else if b.is_missile {
            Color::from_rgba(68, 224, 255, 255)
        } else {
            b.color
                .map_or_else(|| weapon_color(b.weapon), |c| rgb_to_mq(c.rgb(), 255))
        };
        if glow_on {
            let outer_r = if b.is_rail {
                22.0
            } else if b.is_blade {
                18.0
            } else {
                13.5
            };
            draw_circle(sp.x, sp.y, outer_r, Color::new(col.r, col.g, col.b, 0.22));
            draw_circle(
                sp.x,
                sp.y,
                outer_r * 0.58,
                Color::new(col.r, col.g, col.b, 0.38),
            );
        }
        if b.is_rail {
            let dir = b.vel.normalized();
            let tail = vec2(sp.x - dir.x * 34.0, sp.y - dir.y * 34.0);
            draw_line(
                tail.x,
                tail.y,
                sp.x,
                sp.y,
                9.5,
                Color::from_rgba(168, 252, 255, 190),
            );
            draw_line(tail.x, tail.y, sp.x, sp.y, 4.0, WHITE);
            draw_circle(sp.x, sp.y, 5.2, WHITE);
        } else if b.is_missile {
            let dir = b.vel.normalized();
            let tail = vec2(sp.x - dir.x * 16.0, sp.y - dir.y * 16.0);
            draw_line(
                tail.x,
                tail.y,
                sp.x,
                sp.y,
                6.2,
                Color::from_rgba(180, 252, 255, 220),
            );
            draw_circle_lines(sp.x, sp.y, 6.2, 1.8, WHITE);
            draw_circle(sp.x, sp.y, 4.4, Color::from_rgba(124, 244, 255, 255));
            draw_circle(tail.x, tail.y, 2.8, Color::from_rgba(255, 184, 56, 220));
        } else if b.is_blade || b.weapon == WeaponId::Sawblade {
            let spin = state.elapsed * 16.0 + b.pos.x;
            draw_poly(
                sp.x,
                sp.y,
                6,
                10.5,
                spin.to_degrees(),
                Color::from_rgba(220, 242, 255, 255),
            );
            draw_poly_lines(
                sp.x,
                sp.y,
                6,
                11.8,
                spin.to_degrees(),
                2.2,
                Color::from_rgba(148, 250, 255, 255),
            );
            draw_circle(sp.x, sp.y, 3.8, col);
            draw_circle(sp.x, sp.y, 1.8, WHITE);
        } else {
            // Crisp cyan-white friendly outline around every player shot!
            draw_rectangle(
                sp.x - 5.5,
                sp.y - 5.5,
                11.0,
                11.0,
                Color::from_rgba(176, 252, 255, 235),
            );
            draw_rectangle(sp.x - 4.0, sp.y - 4.0, 8.0, 8.0, col);
            draw_rectangle(sp.x - 1.5, sp.y - 1.5, 3.0, 3.0, WHITE);
        }
    }

    // 7g2. Smart-Lock Optics glowing emerald laser sightline & lock-on reticle!
    if let Some(lock_pos) = state.player.locked_target_pos {
        if in_view(lock_pos, 2.0) {
            let tp = world_to_px(lock_pos);
            draw_line(
                pp.x,
                pp.y,
                tp.x,
                tp.y,
                2.4,
                Color::from_rgba(72, 255, 148, 86),
            );
            draw_line(
                pp.x,
                pp.y,
                tp.x,
                tp.y,
                1.0,
                Color::from_rgba(196, 255, 214, 190),
            );
            let pulse = 15.0 + 3.0 * (state.elapsed * 10.0).sin();
            draw_circle_lines(tp.x, tp.y, pulse, 1.8, Color::from_rgba(88, 255, 162, 220));
            draw_line(
                tp.x - pulse - 4.0,
                tp.y,
                tp.x - pulse + 4.0,
                tp.y,
                2.0,
                Color::from_rgba(88, 255, 162, 240),
            );
            draw_line(
                tp.x + pulse - 4.0,
                tp.y,
                tp.x + pulse + 4.0,
                tp.y,
                2.0,
                Color::from_rgba(88, 255, 162, 240),
            );
        }
    }

    // 7g3. Autonomous Hunter-Seeker EchoDrones with scouting light halos!
    for drone in &state.drones {
        if !in_view(drone.pos, 1.5) {
            continue;
        }
        let dp = world_to_px(drone.pos);
        if glow_on {
            draw_circle(dp.x, dp.y, 18.0, Color::from_rgba(86, 232, 255, 48));
            draw_circle(dp.x, dp.y, 10.0, Color::from_rgba(148, 246, 255, 86));
        }
        draw_circle_lines(dp.x, dp.y, 14.0, 1.8, Color::from_rgba(148, 252, 255, 225));
        draw_texture_ex(
            sprites.powerup_sprite(PowerupKind::EchoDrones),
            dp.x - 12.0,
            dp.y - 12.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(24.0, 24.0)),
                ..Default::default()
            },
        );
    }

    // 7g4. Phase Blink Dash expanding violet shockwave ring!
    if state.player.dash_flash_timer > 0.0 {
        let frac = 1.0 - (state.player.dash_flash_timer / 0.35).clamp(0.0, 1.0);
        let r = 16.0 + frac * 62.0;
        let alpha = ((1.0 - frac) * 220.0) as u8;
        draw_circle_lines(pp.x, pp.y, r, 3.0, Color::from_rgba(204, 120, 255, alpha));
        draw_circle_lines(
            pp.x,
            pp.y,
            r * 0.68,
            1.6,
            Color::from_rgba(245, 224, 255, alpha),
        );
    }

    // 7h. Whirling Blood Scythes (friendly spinning blades with cyan-white outer safety halo!)
    let blade_positions = state.player.blade_positions();
    for (idx, blade_pos) in blade_positions.iter().enumerate() {
        let sp = world_to_px(*blade_pos);
        let spin = -(state.elapsed * 14.0 + idx as f32 * 1.4);
        if glow_on {
            draw_circle(sp.x, sp.y, 20.0, Color::from_rgba(240, 28, 56, 54));
            draw_circle(sp.x, sp.y, 12.0, Color::from_rgba(255, 72, 92, 92));
        }
        draw_circle_lines(sp.x, sp.y, 15.0, 1.6, Color::from_rgba(168, 248, 255, 195));
        draw_texture_ex(
            sprites.powerup_sprite(PowerupKind::BloodScythe),
            sp.x - 15.0,
            sp.y - 15.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(30.0, 30.0)),
                rotation: spin,
                ..Default::default()
            },
        );
    }

    // 7i. Indigo Orbital Guard Shields.
    for orb in state.player.orbit_positions() {
        let sp = world_to_px(orb);
        let rgb = RainbowColor::Indigo.rgb();
        if glow_on {
            draw_circle(sp.x, sp.y, 16.0, rgb_to_mq(rgb, 56));
            draw_circle(sp.x, sp.y, 10.0, rgb_to_mq(rgb, 105));
        }
        draw_circle_lines(sp.x, sp.y, 8.2, 1.8, Color::from_rgba(186, 248, 255, 235));
        draw_circle(sp.x, sp.y, 6.8, rgb_to_mq(rgb, 255));
        draw_circle(sp.x, sp.y, 3.0, WHITE);
    }

    if !blink_skip && state.player.focus_active {
        draw_circle_lines(pp.x, pp.y, 34.0, 1.5, Color::from_rgba(48, 238, 255, 130));
        let core_px = state.player.hitbox_radius() * px_per_x;
        draw_circle(pp.x, pp.y, core_px.max(5.0), WHITE);
        draw_circle_lines(
            pp.x,
            pp.y,
            core_px.max(5.0) + 2.0,
            2.0,
            Color::from_rgba(48, 238, 255, 255),
        );
    }

    // 7j. HOSTILE ENEMY ATTACKS: High-Contrast 3-Layer Danger Outline (Black Rim -> Crimson Ring -> Hot Core)!
    for eb in &state.enemy_bullets {
        if !in_view(eb.pos, 0.5) {
            continue;
        }
        let sp = world_to_px(eb.pos);
        let col = match eb.style {
            EnemyBulletStyle::Acid => Color::from_rgba(184, 255, 64, 255),
            EnemyBulletStyle::Bloat => Color::from_rgba(218, 112, 255, 255),
            EnemyBulletStyle::Spiral => Color::from_rgba(255, 68, 170, 255),
            EnemyBulletStyle::Turret => Color::from_rgba(255, 146, 56, 255),
            EnemyBulletStyle::Boss => Color::from_rgba(255, 42, 86, 255),
        };
        if glow_on {
            draw_circle(sp.x, sp.y, 15.0, Color::from_rgba(255, 34, 68, 56));
            draw_circle(sp.x, sp.y, 10.5, Color::new(col.r, col.g, col.b, 0.44));
        }
        // Layer 1: Pitch-black contrast rim so enemy bullets pop over ANY tile, fire, or light!
        draw_circle(sp.x, sp.y, 8.6, Color::from_rgba(10, 4, 10, 245));
        // Layer 2: Blazing hostile crimson danger outline ring!
        draw_circle_lines(sp.x, sp.y, 8.6, 2.4, Color::from_rgba(255, 38, 68, 255));
        // Layer 3: Style-colored body + bright incandescent core!
        draw_circle(sp.x, sp.y, 6.0, col);
        draw_circle(sp.x, sp.y, 2.8, WHITE);
    }

    // Mask out any overhang around all 4 arena borders — extending well past 0..VIRTUAL_W/H
    // so off-viewport dungeon tiles/torches never peek into letterbox margins on wide/tall displays!
    let pad = 420.0;
    let bg = Color::from_rgba(6, 7, 12, 255);
    draw_rectangle(-pad, -pad, VIRTUAL_W + pad * 2.0, (ay + pad).max(0.0), bg);
    draw_rectangle(-pad, -pad, (ax + pad).max(0.0), VIRTUAL_H + pad * 2.0, bg);
    draw_rectangle(
        ax + ARENA_PX_W,
        -pad,
        (VIRTUAL_W + pad - (ax + ARENA_PX_W)).max(0.0),
        VIRTUAL_H + pad * 2.0,
        bg,
    );
    draw_rectangle(
        -pad,
        ay + ARENA_PX_H,
        VIRTUAL_W + pad * 2.0,
        (VIRTUAL_H + pad - (ay + ARENA_PX_H)).max(0.0),
        bg,
    );

    // Top bar: Procedural Boss HP Bar (unique name + mixed templates + ledger/terrain aura) or Wave HUD.
    if let Some(boss) = state.active_boss() {
        let ratio = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
        let (boss_title, boss_sub, boss_col) = if let Some(ref prof) = boss.boss_profile {
            (
                format!("{} {}", prof.name, prof.mix_badge()),
                prof.subtitle.clone(),
                rgb_to_mq(prof.aura_rgb, 255),
            )
        } else {
            let col = match boss.kind {
                EnemyKind::BossPyreJuggernaut => Color::from_rgba(255, 134, 42, 255),
                EnemyKind::BossPlagueArchon => Color::from_rgba(224, 78, 255, 255),
                _ => Color::from_rgba(255, 64, 96, 255),
            };
            (
                enemy_spec(boss.kind).name.to_uppercase(),
                b_spec.name.to_uppercase(),
                col,
            )
        };
        draw_text(&boss_title, ARENA_X, 22.0, 16.5, boss_col);
        draw_text(
            &boss_sub,
            ARENA_X,
            39.0,
            12.5,
            Color::from_rgba(186, 198, 228, 255),
        );
        draw_rectangle(
            ARENA_X + 516.0,
            13.0,
            240.0,
            22.0,
            Color::from_rgba(38, 18, 28, 255),
        );
        draw_rectangle(ARENA_X + 516.0, 13.0, 240.0 * ratio, 22.0, boss_col);
        draw_rectangle_lines(ARENA_X + 516.0, 13.0, 240.0, 22.0, 2.0, WHITE);
        draw_text(
            format!("{}  x{dmg_mult:.2}", format_mm_ss(state.elapsed)),
            ARENA_X + 768.0,
            31.0,
            17.5,
            Color::from_rgba(255, 212, 59, 255),
        );
    } else {
        let hit_tag = if incoming_hit > 1 {
            format!("  |  HIT -{incoming_hit}HP")
        } else {
            String::new()
        };
        draw_text(
            format!(
                "W{} {}  |  {}  |  DMG x{dmg_mult:.2}{hit_tag}  |  SEED {}",
                state.wave,
                b_spec.name.to_uppercase(),
                format_mm_ss(state.elapsed),
                state.seed
            ),
            ARENA_X,
            34.0,
            20.0,
            Color::from_rgba(48, 238, 255, 255),
        );
    }

    // Arena frame.
    let border_col = if app.settings.hit_flash && state.damage_flash_timer > 0.0 {
        Color::from_rgba(255, 64, 92, 255)
    } else if state.player.focus_active {
        Color::from_rgba(48, 238, 255, 255)
    } else {
        Color::from_rgba(78, 92, 136, 255)
    };
    draw_rectangle_lines(ax, ay, ARENA_PX_W, ARENA_PX_H, 3.0, border_col);

    if state.wave_banner_timer > 0.0 {
        let text = if boss_for_wave(state.wave).is_some() {
            format!(
                "WAVE {} : PROCEDURAL BOSS APPROACHES — {}",
                state.wave,
                b_spec.name.to_uppercase()
            )
        } else {
            format!("WAVE {} — {}", state.wave, b_spec.name.to_uppercase())
        };
        draw_rectangle(
            ax + 120.0,
            ay + 58.0,
            678.0,
            54.0,
            Color::from_rgba(16, 20, 38, 232),
        );
        draw_rectangle_lines(
            ax + 120.0,
            ay + 58.0,
            678.0,
            54.0,
            2.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text(
            text,
            ax + 144.0,
            ay + 92.0,
            21.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    }

    // Auto-showing non-blocking illustrated Powerup Card popup on every pickup!
    if let Some(ref showcase) = state.active_card_popup {
        draw_active_card_popup(showcase, sprites, app.anim_time);
    }

    draw_hud_panel(state, cam);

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
                "{}  |  252 Cards  |  CYAN=YOU/SHOTS  RED=ENEMY/DANGER  |  [P] Pause",
                b_spec.env_tip
            ),
            ARENA_X,
            686.0,
            15.0,
            Color::from_rgba(148, 162, 196, 255),
        );
    }

    if paused {
        draw_pause_box(app, state);
    }
}

/// Renders the auto-showing illustrated Powerup Card (or Color Resonance Multiplier Surge card)
/// smoothly sliding into the top-right corner of the arena without pausing combat!
fn draw_active_card_popup(showcase: &CardShowcase, sprites: &SpriteAtlas, anim_time: f32) {
    let elapsed = (showcase.max_timer - showcase.timer).max(0.0);
    let slide_in = (elapsed / 0.22).clamp(0.0, 1.0);
    let fade_out = (showcase.timer / 0.55).clamp(0.0, 1.0);
    let alpha = (slide_in.min(fade_out)).clamp(0.0, 1.0);
    let a = |v: u8| -> u8 { (f32::from(v) * alpha).round() as u8 };

    let card_w = 356.0;
    let card_h = 152.0;
    let slide_offset = (1.0 - slide_in) * 34.0;
    let cx = ARENA_X + ARENA_PX_W - card_w - 14.0 + slide_offset;
    let cy = ARENA_Y + 14.0;

    let accent_rgb = showcase
        .color
        .map_or_else(|| showcase.card.kind.rgb(), RainbowColor::rgb);
    let border_rgb = if showcase.is_mult_boost {
        [255, 218, 68]
    } else {
        showcase.card.rarity.frame_rgb()
    };

    // Soft outer card glow
    let pulse = 0.85 + 0.15 * (anim_time * 8.0).sin();
    draw_rectangle(
        cx - 4.0,
        cy - 4.0,
        card_w + 8.0,
        card_h + 8.0,
        rgb_to_mq(border_rgb, a((52.0 * pulse) as u8)),
    );
    // Ornate 32-bit dark stone card body
    draw_rectangle(cx, cy, card_w, card_h, Color::from_rgba(14, 17, 28, a(242)));
    draw_rectangle(
        cx + 4.0,
        cy + 4.0,
        card_w - 8.0,
        24.0,
        rgb_to_mq(accent_rgb, a(56)),
    );
    draw_rectangle_lines(cx, cy, card_w, card_h, 2.5, rgb_to_mq(border_rgb, a(255)));
    draw_rectangle_lines(
        cx + 4.0,
        cy + 4.0,
        card_w - 8.0,
        card_h - 8.0,
        1.0,
        rgb_to_mq(accent_rgb, a(165)),
    );

    // Header badge: Color slot + Rarity or Multiplier Surge
    let header_left = if showcase.is_mult_boost {
        "REPEAT COLOR -> MULTIPLIER BOOST!"
    } else if let Some(rc) = showcase.color {
        match rc {
            RainbowColor::Red => "RED POWERUP CARD",
            RainbowColor::Orange => "ORANGE POWERUP CARD",
            RainbowColor::Yellow => "YELLOW POWERUP CARD",
            RainbowColor::Green => "GREEN POWERUP CARD",
            RainbowColor::Blue => "BLUE POWERUP CARD",
            RainbowColor::Indigo => "INDIGO POWERUP CARD",
            RainbowColor::Violet => "VIOLET POWERUP CARD",
        }
    } else {
        "PRISMATIC RELIC CARD"
    };
    draw_text(
        header_left,
        cx + 12.0,
        cy + 21.0,
        14.0,
        if showcase.is_mult_boost {
            Color::from_rgba(255, 232, 92, a(255))
        } else {
            rgb_to_mq(accent_rgb, a(255))
        },
    );
    draw_text(
        if showcase.is_mult_boost {
            format!("+{:.2}x", showcase.mult_delta)
        } else {
            showcase.card.rarity.label().to_string()
        },
        cx + card_w - 94.0,
        cy + 21.0,
        13.5,
        rgb_to_mq(border_rgb, a(255)),
    );

    // Illustrated sprite portrait medallion on left
    let icon_box_x = cx + 12.0;
    let icon_box_y = cy + 36.0;
    draw_rectangle(
        icon_box_x,
        icon_box_y,
        74.0,
        74.0,
        Color::from_rgba(9, 12, 22, a(245)),
    );
    draw_circle(
        icon_box_x + 37.0,
        icon_box_y + 37.0,
        29.0,
        rgb_to_mq(accent_rgb, a(64)),
    );
    draw_rectangle_lines(
        icon_box_x,
        icon_box_y,
        74.0,
        74.0,
        1.5,
        rgb_to_mq(accent_rgb, a(225)),
    );
    draw_texture_ex(
        sprites.powerup_sprite(showcase.card.kind),
        icon_box_x + 11.0,
        icon_box_y + 11.0,
        Color::new(1.0, 1.0, 1.0, alpha),
        DrawTextureParams {
            dest_size: Some(vec2(52.0, 52.0)),
            ..Default::default()
        },
    );

    // Card title + power & light lines on right
    let tx = cx + 96.0;
    let max_tw = card_w - 108.0;
    draw_text(
        &showcase.card.title,
        tx,
        cy + 52.0,
        16.5,
        Color::from_rgba(255, 255, 255, a(255)),
    );
    draw_text_wrapped(
        &showcase.card.power_line,
        tx,
        cy + 71.0,
        max_tw,
        13.0,
        Color::from_rgba(206, 220, 244, a(245)),
    );
    draw_text_wrapped(
        &showcase.card.light_line,
        tx,
        cy + 104.0,
        max_tw,
        12.5,
        rgb_to_mq(accent_rgb, a(245)),
    );

    // Bottom status bar + decay progress strip
    draw_text(
        &showcase.card.bonus_tag,
        cx + 12.0,
        cy + card_h - 15.0,
        13.0,
        Color::from_rgba(255, 224, 96, a(255)),
    );
    let frac = (showcase.timer / showcase.max_timer.max(0.1)).clamp(0.0, 1.0);
    draw_rectangle(
        cx + 4.0,
        cy + card_h - 6.0,
        (card_w - 8.0) * frac,
        3.0,
        rgb_to_mq(border_rgb, a(230)),
    );
}

fn draw_hud_panel(state: &GameState, cam: crate::domain::types::Vec2) {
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

    let x = HUD_X + 14.0;
    let bar_w = HUD_W - 28.0;

    // 1. LIVE HIGH SCORE & CURRENT SCORE!
    let high_score = state.displayed_high_score();
    let is_new_best = state.summary.score > state.high_score_floor && state.summary.score > 0;
    let hi_label = if is_new_best {
        format!("HIGH SCORE  {high_score} *NEW!*")
    } else {
        format!("HIGH SCORE  {high_score}")
    };
    draw_text(
        &hi_label,
        x,
        ARENA_Y + 21.0,
        15.5,
        if is_new_best {
            Color::from_rgba(255, 232, 92, 255)
        } else {
            Color::from_rgba(166, 182, 218, 255)
        },
    );
    draw_text(
        format!("SCORE  {}", state.summary.score),
        x,
        ARENA_Y + 43.0,
        21.0,
        Color::from_rgba(255, 212, 59, 255),
    );

    // 2. ESCALATING EARLY-HIT MULTIPLIER + COUNTDOWN TIMER BAR (RESETS ON HIT!)
    let timer_ratio = if state.mult_timer_max > 0.0 {
        (state.mult_timer / state.mult_timer_max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let in_early_zone = timer_ratio >= 0.55;
    let mult_col = if state.score_mult >= 5.0 {
        Color::from_rgba(255, 118, 56, 255)
    } else if state.score_mult >= 2.0 {
        Color::from_rgba(255, 218, 68, 255)
    } else {
        Color::from_rgba(48, 238, 255, 255)
    };
    draw_rectangle(
        x - 4.0,
        ARENA_Y + 50.0,
        bar_w + 8.0,
        46.0,
        Color::from_rgba(11, 14, 24, 255),
    );
    draw_rectangle_lines(
        x - 4.0,
        ARENA_Y + 50.0,
        bar_w + 8.0,
        46.0,
        1.5,
        if in_early_zone {
            Color::from_rgba(255, 212, 59, 220)
        } else {
            Color::from_rgba(64, 78, 116, 220)
        },
    );
    draw_text(
        format!("MULT x{:.2}", state.score_mult),
        x + 2.0,
        ARENA_Y + 69.0,
        19.0,
        mult_col,
    );
    let timer_tag = if state.mult_timer > 0.0 {
        if in_early_zone {
            format!("{:.1}s EARLY!", state.mult_timer)
        } else {
            format!("{:.1}s HURRY", state.mult_timer)
        }
    } else {
        "HIT EARLY = ++MULT".to_string()
    };
    draw_text(
        &timer_tag,
        x + 128.0,
        ARENA_Y + 68.0,
        13.5,
        if in_early_zone {
            Color::from_rgba(72, 242, 148, 255)
        } else if state.mult_timer > 0.0 {
            Color::from_rgba(255, 152, 68, 255)
        } else {
            Color::from_rgba(138, 150, 182, 255)
        },
    );
    // Live multiplier timer bar with bright gold notch marking the Early-Hit Bonus zone!
    let tb_x = x + 2.0;
    let tb_y = ARENA_Y + 76.0;
    let tb_w = bar_w - 4.0;
    draw_rectangle(tb_x, tb_y, tb_w, 10.0, Color::from_rgba(28, 34, 52, 255));
    let fill_col = if in_early_zone {
        Color::from_rgba(72, 242, 148, 255)
    } else if timer_ratio > 0.25 {
        Color::from_rgba(255, 206, 58, 255)
    } else {
        Color::from_rgba(255, 68, 92, 255)
    };
    draw_rectangle(tb_x, tb_y, tb_w * timer_ratio, 10.0, fill_col);
    // 55% Early-Bonus threshold notch
    draw_line(
        tb_x + tb_w * 0.55,
        tb_y - 2.0,
        tb_x + tb_w * 0.55,
        tb_y + 12.0,
        1.5,
        WHITE,
    );
    draw_rectangle_lines(
        tb_x,
        tb_y,
        tb_w,
        10.0,
        1.0,
        Color::from_rgba(92, 108, 152, 220),
    );

    // 3. Time Scaling + Horde + HP/Shield + Blink Dash indicator.
    let incoming_hit = enemy_damage_for_time(state.elapsed);
    draw_text(
        format!(
            "TIME {} | DMG x{:.2} | HIT -{}",
            format_mm_ss(state.elapsed),
            time_damage_multiplier(state.elapsed),
            incoming_hit
        ),
        x,
        ARENA_Y + 114.0,
        14.0,
        if incoming_hit >= 4 {
            Color::from_rgba(255, 72, 92, 255)
        } else {
            Color::from_rgba(255, 168, 72, 255)
        },
    );

    draw_text(
        "HP",
        x,
        ARENA_Y + 132.0,
        13.5,
        Color::from_rgba(154, 166, 198, 255),
    );
    let max_hp = state.player.max_hp.max(1);
    let hp_pip_w = if max_hp > 10 {
        11.0
    } else if max_hp > 7 {
        14.0
    } else {
        16.0
    };
    let hp_step = hp_pip_w + 3.0;
    for i in 0..max_hp {
        let col = if i < state.player.hp {
            Color::from_rgba(255, 68, 96, 255)
        } else {
            Color::from_rgba(52, 26, 36, 255)
        };
        draw_rectangle(
            x + 30.0 + (i as f32) * hp_step,
            ARENA_Y + 121.0,
            hp_pip_w,
            11.0,
            col,
        );
    }
    if state.player.hp_regen_rate > 0.0 && state.player.hp < state.player.max_hp {
        let fill = state.player.hp_regen_progress.clamp(0.0, 1.0);
        let next_x = x + 30.0 + (state.player.hp as f32) * hp_step;
        draw_rectangle(
            next_x,
            ARENA_Y + 121.0,
            hp_pip_w * fill,
            11.0,
            Color::from_rgba(116, 246, 154, 215),
        );
    }

    draw_text(
        "SHD",
        x,
        ARENA_Y + 148.0,
        13.0,
        Color::from_rgba(92, 224, 255, 255),
    );
    let max_shd = state.player.max_shield.max(1);
    let shd_pip_w = 22.0;
    let shd_step = 26.0;
    for i in 0..max_shd {
        let sx = x + 30.0 + (i as f32) * shd_step;
        let sy = ARENA_Y + 137.0;
        if i < state.player.shield {
            draw_rectangle(sx, sy, shd_pip_w, 10.0, Color::from_rgba(88, 228, 255, 255));
        } else {
            draw_rectangle(sx, sy, shd_pip_w, 10.0, Color::from_rgba(18, 36, 52, 255));
            draw_rectangle_lines(
                sx,
                sy,
                shd_pip_w,
                10.0,
                1.0,
                Color::from_rgba(58, 126, 168, 220),
            );
            if i == state.player.shield && state.player.shield_regen_rate > 0.0 {
                let fill = state.player.shield_regen_progress.clamp(0.0, 1.0);
                draw_rectangle(
                    sx + 1.0,
                    sy + 1.0,
                    (shd_pip_w - 2.0) * fill,
                    8.0,
                    Color::from_rgba(74, 204, 245, 185),
                );
            }
        }
    }
    if state.player.hp_regen_rate > 0.0 || state.player.shield_regen_rate > 0.0 {
        draw_text(
            "REGEN",
            x + 30.0 + (max_shd as f32) * shd_step + 4.0,
            ARENA_Y + 147.0,
            11.5,
            Color::from_rgba(116, 246, 178, 240),
        );
    }

    let light_line = if state.player.stack(PowerupKind::BlinkDash) > 0 {
        if state.player.dash_cooldown <= 0.0 {
            format!(
                "LIGHT {:.1}m | [E] BLINK READY",
                state.player.effective_light_radius()
            )
        } else {
            format!(
                "LIGHT {:.1}m | BLINK {:.1}s",
                state.player.effective_light_radius(),
                state.player.dash_cooldown
            )
        }
    } else {
        format!(
            "LIGHT {:.1}m | MAP +{:.0}%",
            state.player.effective_light_radius(),
            state.player.night_sight * 100.0,
        )
    };
    draw_text(
        &light_line,
        x,
        ARENA_Y + 166.0,
        13.5,
        rgb_to_mq(state.player.lantern_rgb, 255),
    );

    // 4. DUNGEON RADAR MINI-MAP (shows entire 240x160 world + stone obstacles + torches!)
    let map_x = x;
    let map_y = ARENA_Y + 173.0;
    let map_w = bar_w;
    let map_h = 72.0;
    draw_rectangle(map_x, map_y, map_w, map_h, Color::from_rgba(8, 10, 18, 255));
    draw_rectangle_lines(
        map_x,
        map_y,
        map_w,
        map_h,
        1.5,
        Color::from_rgba(64, 78, 118, 255),
    );

    // Solid dungeon room obstacles on radar
    for obs in &state.obstacles {
        let ox = map_x + (obs.pos.x / ARENA_WIDTH) * map_w;
        let oy = map_y + (obs.pos.y / ARENA_HEIGHT) * map_h;
        let col = if obs.has_torch {
            Color::from_rgba(146, 132, 92, 220)
        } else {
            Color::from_rgba(78, 92, 102, 200)
        };
        draw_rectangle(ox - 1.5, oy - 1.5, 3.0, 3.0, col);
    }

    for feat in &state.env_features {
        let mx = map_x + (feat.pos.x / ARENA_WIDTH) * map_w;
        let my = map_y + (feat.pos.y / ARENA_HEIGHT) * map_h;
        if feat.state != EnvFeatureState::Dormant {
            draw_rectangle(mx - 2.0, my - 2.0, 4.0, 4.0, rgb_to_mq(feat.color, 255));
        } else {
            draw_rectangle(
                mx - 1.0,
                my - 1.0,
                2.0,
                2.0,
                Color::from_rgba(52, 62, 86, 180),
            );
        }
    }
    for e in &state.enemies {
        let ex = map_x + (e.pos.x / ARENA_WIDTH) * map_w;
        let ey = map_y + (e.pos.y / ARENA_HEIGHT) * map_h;
        if e.kind.is_boss() {
            draw_circle(ex, ey, 3.8, Color::from_rgba(255, 56, 86, 255));
        } else if e.carries_torch {
            draw_rectangle(
                ex - 1.0,
                ey - 1.0,
                2.5,
                2.5,
                Color::from_rgba(255, 162, 62, 220),
            );
        }
    }
    let vx = map_x + (cam.x / ARENA_WIDTH) * map_w;
    let vy = map_y + (cam.y / ARENA_HEIGHT) * map_h;
    let vw = (VIEWPORT_WIDTH / ARENA_WIDTH) * map_w;
    let vh = (VIEWPORT_HEIGHT / ARENA_HEIGHT) * map_h;
    draw_rectangle_lines(vx, vy, vw, vh, 1.0, Color::from_rgba(48, 238, 255, 180));
    let px = map_x + (state.player.pos.x / ARENA_WIDTH) * map_w;
    let py = map_y + (state.player.pos.y / ARENA_HEIGHT) * map_h;
    draw_circle(px, py, 2.5, WHITE);

    // 5. Rainbow Spectrum (1 Powerup Per Color Per Round - Repeat = +Multiplier!)
    let claimed_count = state
        .claimed_color_powerups
        .iter()
        .filter(|o| o.is_some())
        .count();
    draw_text(
        format!("COLOR SLOTS ({claimed_count}/7 | REPEAT=+MULT)"),
        x,
        ARENA_Y + 262.0,
        12.5,
        Color::from_rgba(164, 178, 212, 255),
    );
    for (idx, color) in RainbowColor::ALL.iter().enumerate() {
        let y = ARENA_Y + 282.0 + (idx as f32) * 21.0;
        let rgb = color.rgb();
        let claimed = state.claimed_color_powerups[idx];
        let dot_col = if claimed.is_some() {
            rgb_to_mq(rgb, 255)
        } else {
            rgb_to_mq(rgb, 110)
        };
        draw_rectangle(x, y - 9.0, 9.0, 9.0, dot_col);
        draw_text(color.short_tag(), x + 13.0, y, 13.0, dot_col);
        if let Some(id) = claimed {
            let cp = catalog_powerup(id);
            let short_name = if cp.name.len() > 21 {
                format!("{}..", &cp.name[..19])
            } else {
                cp.name.clone()
            };
            draw_text(&short_name, x + 48.0, y, 12.5, WHITE);
        } else {
            draw_text(
                "[OPEN - 36 CARDS]",
                x + 48.0,
                y,
                12.5,
                Color::from_rgba(98, 110, 142, 255),
            );
        }
    }

    // 6. Active Arsenal (Blades, Fire, Tracking, Movement, Firearms, Defense & Light Relics!)
    draw_text(
        "ACTIVE ARSENAL (BLADE/DEF/GUN/TRACK)",
        x,
        ARENA_Y + 436.0,
        12.0,
        Color::from_rgba(255, 168, 72, 255),
    );
    let active_specials: Vec<(PowerupKind, u8)> = PowerupKind::ALL
        .iter()
        .copied()
        .filter(|k| {
            !PowerupKind::STACKABLE.contains(k)
                && *k != PowerupKind::PrismMedkit
                && state.player.stack(*k) > 0
        })
        .map(|k| (k, state.player.stack(k)))
        .collect();

    if active_specials.is_empty() {
        draw_text(
            "Collect drops for Health, Shields,",
            x,
            ARENA_Y + 458.0,
            13.0,
            Color::from_rgba(116, 128, 158, 255),
        );
        draw_text(
            "Blades, Fire, Guns & Light Relics!",
            x,
            ARENA_Y + 476.0,
            13.0,
            Color::from_rgba(116, 128, 158, 255),
        );
    } else {
        for (idx, (kind, stacks)) in active_specials.iter().take(10).enumerate() {
            let col_i = idx % 2;
            let row_i = idx / 2;
            let ex = x + (col_i as f32) * 136.0;
            let ey = ARENA_Y + 456.0 + (row_i as f32) * 18.0;
            let spec = powerup_spec(*kind);
            let rgb = kind.rgb();
            draw_text(
                format!("{} {} L{}", spec.badge, spec.color_label, stacks),
                ex,
                ey,
                12.5,
                rgb_to_mq(rgb, 255),
            );
        }
    }

    draw_text(
        format!(
            "KILLS {} • HORDE {} • PEAK x{:.1}",
            state.summary.kills,
            state.enemies.len() + state.wave_spawns_remaining as usize,
            state.peak_score_mult
        ),
        x,
        ARENA_Y + ARENA_PX_H - 34.0,
        13.5,
        Color::from_rgba(176, 188, 220, 255),
    );
    draw_text(
        "[E] Blink • [F5] Save • [M] Sheet • [P]",
        x,
        ARENA_Y + ARENA_PX_H - 13.0,
        13.0,
        Color::from_rgba(214, 86, 255, 255),
    );
}

/// Draws a 32-bit sprite with a crisp 8-direction silhouette outline using its pre-baked white body mask.
fn draw_outlined_sprite(
    tex: &Texture2D,
    mask: &Texture2D,
    center: Vec2,
    size: f32,
    thickness: f32,
    tint: Color,
    outline: Color,
) {
    let half = size * 0.5;
    let params = DrawTextureParams {
        dest_size: Some(vec2(size, size)),
        ..Default::default()
    };
    if outline.a > 0.01 && thickness > 0.0 {
        let diag = thickness * 0.72;
        let offsets = [
            (-thickness, 0.0),
            (thickness, 0.0),
            (0.0, -thickness),
            (0.0, thickness),
            (-diag, -diag),
            (diag, -diag),
            (-diag, diag),
            (diag, diag),
        ];
        for (ox, oy) in offsets {
            draw_texture_ex(
                mask,
                center.x - half + ox,
                center.y - half + oy,
                outline,
                params.clone(),
            );
        }
    }
    draw_texture_ex(tex, center.x - half, center.y - half, tint, params);
}

fn draw_pause_box(app: &GuiApp, state: &GameState) {
    draw_rectangle(
        0.0,
        0.0,
        VIRTUAL_W,
        VIRTUAL_H,
        Color::from_rgba(6, 8, 14, 195),
    );
    draw_rectangle(330.0, 82.0, 620.0, 566.0, Color::from_rgba(16, 19, 30, 255));
    draw_rectangle_lines(
        330.0,
        82.0,
        620.0,
        566.0,
        3.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "PAUSED",
        566.0,
        132.0,
        40.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "WAVE {}  •  SEED {}  •  TIME {}  •  DMG x{:.2}",
            state.wave,
            state.seed,
            format_mm_ss(state.elapsed),
            time_damage_multiplier(state.elapsed)
        ),
        368.0,
        164.0,
        17.5,
        Color::from_rgba(48, 238, 255, 255),
    );

    let actions: [(&str, &str, Color); 5] = [
        (
            "RESUME RUN",
            "[P / Esc]",
            Color::from_rgba(72, 232, 142, 255),
        ),
        (
            "SETTINGS (AUDIO & GRAPHICS)",
            "[S]",
            Color::from_rgba(48, 238, 255, 255),
        ),
        (
            "MASTER DROP SHEET",
            "[M]",
            Color::from_rgba(214, 86, 255, 255),
        ),
        (
            "QUIT TO TITLE MENU",
            "[T]",
            Color::from_rgba(255, 178, 72, 255),
        ),
        (
            "QUIT GAME TO DESKTOP",
            "[Q]",
            Color::from_rgba(255, 68, 96, 255),
        ),
    ];

    for (idx, (label, key_hint, col)) in actions.iter().enumerate() {
        let rect = Rect::new(376.0, 188.0 + (idx as f32) * 56.0, 528.0, 46.0);
        let sel = app.pause_cursor == idx;
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if sel {
                Color::from_rgba(38, 48, 84, 255)
            } else {
                Color::from_rgba(22, 26, 42, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            2.0,
            if sel {
                *col
            } else {
                Color::from_rgba(58, 68, 104, 255)
            },
        );
        let prefix = if sel { "▶ " } else { "  " };
        draw_text(
            format!("{prefix}{label}"),
            rect.x + 16.0,
            rect.y + 30.0,
            21.0,
            if sel { *col } else { WHITE },
        );
        draw_text(
            key_hint,
            rect.x + rect.w - 102.0,
            rect.y + 29.0,
            17.0,
            Color::from_rgba(154, 166, 198, 255),
        );
    }

    draw_text(
        "SAVE MID-RUN PROGRESS [1 / 2 / 3]:",
        376.0,
        496.0,
        16.5,
        Color::from_rgba(154, 166, 198, 255),
    );
    for s in 1..=SAVE_SLOT_COUNT {
        let bx = 376.0 + ((s - 1) as f32) * 180.0;
        let by = 510.0;
        draw_rectangle(bx, by, 168.0, 44.0, Color::from_rgba(28, 58, 48, 255));
        draw_rectangle_lines(
            bx,
            by,
            168.0,
            44.0,
            2.0,
            Color::from_rgba(72, 232, 142, 255),
        );
        draw_text(
            format!("SAVE SLOT {s}"),
            bx + 26.0,
            by + 28.0,
            18.5,
            Color::from_rgba(72, 232, 142, 255),
        );
    }

    if let Some(ref status) = app.pause_status {
        draw_text(
            status,
            376.0,
            586.0,
            18.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    } else {
        draw_text(
            "Tip: Adjust volume, glow, or scanlines live in Settings!",
            376.0,
            586.0,
            16.5,
            Color::from_rgba(136, 148, 182, 255),
        );
    }
}

fn update_pause_overlay(app: &mut GuiApp, sounds: &SoundBank, vm: Vec2, clicked: bool) {
    let menu_count = 5usize;
    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.pause_cursor = (app.pause_cursor + menu_count - 1) % menu_count;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) {
        app.pause_cursor = (app.pause_cursor + 1) % menu_count;
        sounds.play_ui_blip(&app.settings);
    }

    let mut trigger: Option<usize> = None;
    for idx in 0..menu_count {
        let rect = Rect::new(376.0, 188.0 + (idx as f32) * 56.0, 528.0, 46.0);
        if rect.contains(vm) {
            app.pause_cursor = idx;
            if clicked {
                trigger = Some(idx);
            }
        }
    }

    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
        trigger = Some(0);
    } else if is_key_pressed(KeyCode::S) {
        trigger = Some(1);
    } else if is_key_pressed(KeyCode::M) {
        trigger = Some(2);
    } else if is_key_pressed(KeyCode::T) {
        trigger = Some(3);
    } else if is_key_pressed(KeyCode::Q) {
        trigger = Some(4);
    } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
        trigger = Some(app.pause_cursor);
    }

    if is_key_pressed(KeyCode::Key1) || is_key_pressed(KeyCode::F5) {
        sounds.play_ui_blip(&app.settings);
        app.save_current_run(1);
    } else if is_key_pressed(KeyCode::Key2) {
        sounds.play_ui_blip(&app.settings);
        app.save_current_run(2);
    } else if is_key_pressed(KeyCode::Key3) {
        sounds.play_ui_blip(&app.settings);
        app.save_current_run(3);
    }

    if clicked {
        for s in 1..=SAVE_SLOT_COUNT {
            let bx = 376.0 + ((s - 1) as f32) * 180.0;
            let rect = Rect::new(bx, 510.0, 168.0, 44.0);
            if rect.contains(vm) {
                sounds.play_ui_blip(&app.settings);
                app.save_current_run(s);
            }
        }
    }

    if let Some(choice) = trigger {
        sounds.play_ui_blip(&app.settings);
        match choice {
            0 => app.screen = GuiScreen::Playing,
            1 => {
                app.return_screen = GuiScreen::Paused;
                app.settings_cursor = 0;
                app.screen = GuiScreen::PauseSettings;
            }
            2 => {
                app.return_screen = GuiScreen::Paused;
                app.screen = GuiScreen::DropSheet;
            }
            3 => {
                app.finalize_run();
                app.screen = GuiScreen::Title;
            }
            _ => {
                app.finalize_run();
                #[cfg(target_arch = "wasm32")]
                {
                    app.screen = GuiScreen::Title;
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    app.should_quit = true;
                }
            }
        }
    }
}

/// Live In-Game Settings Overlay accessible directly from the Title or Pause Screen!
fn update_and_draw_pause_settings(
    app: &mut GuiApp,
    sounds: &mut SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    draw_rectangle(
        0.0,
        0.0,
        VIRTUAL_W,
        VIRTUAL_H,
        Color::from_rgba(6, 8, 14, 210),
    );
    draw_rectangle(240.0, 62.0, 800.0, 596.0, Color::from_rgba(16, 19, 30, 255));
    draw_rectangle_lines(
        240.0,
        62.0,
        800.0,
        596.0,
        3.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "SETTINGS — AUDIO & GRAPHICS (LIVE)",
        278.0,
        108.0,
        30.0,
        Color::from_rgba(48, 238, 255, 255),
    );
    draw_text(
        "Arrow Keys / Click to Adjust  •  Saved Automatically  •  Esc Back",
        278.0,
        134.0,
        16.5,
        Color::from_rgba(154, 166, 198, 255),
    );

    let row_count = 11usize;
    if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
        app.settings_cursor = (app.settings_cursor + row_count - 1) % row_count;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
        app.settings_cursor = (app.settings_cursor + 1) % row_count;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Escape) {
        let _ = app.settings.save(&app.cfg.settings_path);
        sounds.play_ui_blip(&app.settings);
        app.screen = app.return_screen;
        return;
    }

    let left = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
    let right = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
    let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);

    let rows: [(&str, String); 11] = [
        (
            "MASTER VOLUME",
            format!("<  {}%  >", app.settings.master_volume),
        ),
        ("SFX VOLUME", format!("<  {}%  >", app.settings.sfx_volume)),
        (
            "MUSIC VOLUME",
            format!("<  {}%  >", app.settings.music_volume),
        ),
        (
            "MUTE AUDIO",
            if app.settings.muted {
                "<  MUTED  >".to_string()
            } else {
                "<  ACTIVE  >".to_string()
            },
        ),
        (
            "LIGHT & EFFECT GLOW",
            if app.settings.bullet_glow {
                "<  ON (HIGHLIGHT)  >".to_string()
            } else {
                "<  OFF  >".to_string()
            },
        ),
        (
            "CRT SCANLINES",
            if app.settings.crt_scanlines {
                "<  ON  >".to_string()
            } else {
                "<  OFF  >".to_string()
            },
        ),
        (
            "SCREEN SHAKE",
            if app.settings.screen_shake {
                "<  ON  >".to_string()
            } else {
                "<  OFF  >".to_string()
            },
        ),
        (
            "HIT FLASH",
            if app.settings.hit_flash {
                "<  ON  >".to_string()
            } else {
                "<  OFF  >".to_string()
            },
        ),
        (
            "PARTICLE DENSITY",
            format!("<  {}  >", app.settings.particle_density.label()),
        ),
        #[cfg(target_arch = "wasm32")]
        (
            "FULLSCREEN MODE",
            if app.settings.fullscreen {
                "<  FULLSCREEN  >".to_string()
            } else {
                "<  WINDOWED  >".to_string()
            },
        ),
        #[cfg(not(target_arch = "wasm32"))]
        (
            "DISPLAY / RESOLUTION",
            "REOPEN LAUNCHER WINDOW (EXITS RUN)".to_string(),
        ),
        ("← BACK", "[Esc / Enter]".to_string()),
    ];

    let mut changed = false;
    let mut delta_for: Option<(usize, i32)> = None;

    for (idx, (label, val)) in rows.iter().enumerate() {
        let rect = Rect::new(274.0, 152.0 + (idx as f32) * 44.0, 732.0, 38.0);
        let hovered = rect.contains(vm);
        if hovered {
            app.settings_cursor = idx;
            if clicked {
                if idx <= 2 {
                    // Click left/right half of value bar to decrease/increase volume.
                    let dir = if vm.x < rect.x + rect.w * 0.72 { -1 } else { 1 };
                    delta_for = Some((idx, dir));
                } else {
                    delta_for = Some((idx, 1));
                }
            }
        }
        let sel = app.settings_cursor == idx;
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if sel {
                Color::from_rgba(36, 48, 84, 255)
            } else {
                Color::from_rgba(22, 26, 42, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            1.5,
            if sel {
                Color::from_rgba(48, 238, 255, 255)
            } else {
                Color::from_rgba(52, 62, 96, 255)
            },
        );
        draw_text(
            label,
            rect.x + 16.0,
            rect.y + 25.0,
            18.5,
            if sel {
                Color::from_rgba(255, 212, 59, 255)
            } else {
                WHITE
            },
        );
        draw_text(
            val,
            rect.x + 360.0,
            rect.y + 25.0,
            18.5,
            if idx == 9 {
                Color::from_rgba(255, 168, 72, 255)
            } else if idx == 10 {
                Color::from_rgba(72, 232, 142, 255)
            } else {
                Color::from_rgba(48, 238, 255, 255)
            },
        );
    }

    if left {
        delta_for = Some((app.settings_cursor, -1));
    } else if right || enter {
        delta_for = Some((app.settings_cursor, 1));
    }

    if let Some((idx, dir)) = delta_for {
        match idx {
            0 => {
                app.settings.master_volume =
                    (i32::from(app.settings.master_volume) + dir * 10).clamp(0, 100) as u8;
                changed = true;
            }
            1 => {
                app.settings.sfx_volume =
                    (i32::from(app.settings.sfx_volume) + dir * 10).clamp(0, 100) as u8;
                changed = true;
            }
            2 => {
                app.settings.music_volume =
                    (i32::from(app.settings.music_volume) + dir * 10).clamp(0, 100) as u8;
                changed = true;
            }
            3 => {
                app.settings.muted = !app.settings.muted;
                changed = true;
            }
            4 => {
                app.settings.bullet_glow = !app.settings.bullet_glow;
                changed = true;
            }
            5 => {
                app.settings.crt_scanlines = !app.settings.crt_scanlines;
                changed = true;
            }
            6 => {
                app.settings.screen_shake = !app.settings.screen_shake;
                changed = true;
            }
            7 => {
                app.settings.hit_flash = !app.settings.hit_flash;
                changed = true;
            }
            8 => {
                let all = ParticleDensity::ALL;
                let cur = all
                    .iter()
                    .position(|&p| p == app.settings.particle_density)
                    .unwrap_or(1);
                let next = ((cur as isize + dir as isize).rem_euclid(all.len() as isize)) as usize;
                app.settings.particle_density = all[next];
                changed = true;
            }
            9 => {
                let _ = app.settings.save(&app.cfg.settings_path);
                #[cfg(target_arch = "wasm32")]
                {
                    app.settings.fullscreen = !app.settings.fullscreen;
                    set_fullscreen(app.settings.fullscreen);
                    sounds.play_ui_blip(&app.settings);
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    app.finalize_run();
                    app.reopen_launcher = true;
                    return;
                }
            }
            _ => {
                let _ = app.settings.save(&app.cfg.settings_path);
                sounds.play_ui_blip(&app.settings);
                app.screen = app.return_screen;
                return;
            }
        }
    }

    if changed {
        let _ = app.settings.save(&app.cfg.settings_path);
        sounds.sync_music(&app.settings);
        sounds.play_ui_blip(&app.settings);
    }
}

/// Illustrated 3-Card Randomly Generated Powerup Draft Overlay!
fn update_and_draw_card_draft(
    app: &mut GuiApp,
    sprites: &SpriteAtlas,
    sounds: &SoundBank,
    vm: Vec2,
    clicked: bool,
) {
    let Some(cards) = app.game.as_ref().and_then(|g| g.pending_cards.clone()) else {
        app.screen = GuiScreen::Playing;
        return;
    };

    draw_rectangle(
        0.0,
        0.0,
        VIRTUAL_W,
        VIRTUAL_H,
        Color::from_rgba(4, 6, 12, 206),
    );
    draw_text(
        "CHOOSE A POWERUP CARD",
        VIRTUAL_W * 0.5 - 240.0,
        74.0,
        42.0,
        Color::from_rgba(255, 224, 78, 255),
    );
    draw_text(
        "Press [1 / 2 / 3], Arrow Keys + Enter, or Click a Card to Claim Its Power & Light",
        VIRTUAL_W * 0.5 - 356.0,
        106.0,
        18.5,
        Color::from_rgba(176, 192, 224, 255),
    );

    if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
        app.card_cursor = (app.card_cursor + 2) % 3;
        sounds.play_ui_blip(&app.settings);
    }
    if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
        app.card_cursor = (app.card_cursor + 1) % 3;
        sounds.play_ui_blip(&app.settings);
    }

    let mut chosen_idx: Option<usize> = None;
    let ready = app.card_lockout <= 0.0;

    for (idx, card) in cards.iter().enumerate() {
        let card_w = 356.0;
        let card_h = 466.0;
        let cx = 74.0 + (idx as f32) * 388.0;
        let hover_rect = Rect::new(cx, 134.0, card_w, card_h);
        let hovered = hover_rect.contains(vm);
        if hovered {
            app.card_cursor = idx;
            if clicked && ready {
                chosen_idx = Some(idx);
            }
        }
        let sel = app.card_cursor == idx;
        let lift = if sel { -12.0 } else { 0.0 };
        let cy = 142.0 + lift;

        let rgb = card.kind.rgb();
        let frame_rgb = card.rarity.frame_rgb();
        let pulse = 0.85 + 0.15 * (app.anim_time * 5.0 + idx as f32).sin();

        // Highlighted luminous glow aura behind rare/selected cards!
        if sel
            || matches!(
                card.rarity,
                PowerupRarity::VeryRare | PowerupRarity::MythicLight
            )
        {
            draw_rectangle(
                cx - 10.0,
                cy - 10.0,
                card_w + 20.0,
                card_h + 20.0,
                rgb_to_mq(frame_rgb, (56.0 * pulse) as u8),
            );
            draw_rectangle(
                cx - 4.0,
                cy - 4.0,
                card_w + 8.0,
                card_h + 8.0,
                rgb_to_mq(rgb, (88.0 * pulse) as u8),
            );
        }

        // Card body & gilded double border.
        draw_rectangle(
            cx,
            cy,
            card_w,
            card_h,
            if sel {
                Color::from_rgba(24, 29, 48, 255)
            } else {
                Color::from_rgba(14, 17, 28, 255)
            },
        );
        draw_rectangle_lines(cx, cy, card_w, card_h, 3.0, rgb_to_mq(frame_rgb, 255));
        draw_rectangle_lines(
            cx + 6.0,
            cy + 6.0,
            card_w - 12.0,
            card_h - 12.0,
            1.5,
            rgb_to_mq(rgb, 180),
        );

        // Top rarity banner + key badge.
        draw_rectangle(
            cx + 10.0,
            cy + 10.0,
            card_w - 20.0,
            32.0,
            rgb_to_mq(rgb, 48),
        );
        draw_text(
            format!("[{}]  {}", idx + 1, card.rarity.label()),
            cx + 22.0,
            cy + 32.0,
            18.0,
            rgb_to_mq(frame_rgb, 255),
        );

        // Big 8-bit Illustrated Graphic Portrait Box with radiant glow!
        let art_x = cx + 28.0;
        let art_y = cy + 54.0;
        let art_w = card_w - 56.0;
        let art_h = 152.0;
        draw_rectangle(art_x, art_y, art_w, art_h, Color::from_rgba(8, 10, 18, 255));
        draw_rectangle_lines(art_x, art_y, art_w, art_h, 2.0, rgb_to_mq(rgb, 210));
        let art_cx = art_x + art_w * 0.5;
        let art_cy = art_y + art_h * 0.5;
        draw_circle(art_cx, art_cy, 62.0 * pulse, rgb_to_mq(rgb, 44));
        draw_circle(art_cx, art_cy, 38.0 * pulse, rgb_to_mq(rgb, 84));
        draw_texture_ex(
            sprites.powerup_sprite(card.kind),
            art_cx - 48.0,
            art_cy - 48.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(96.0, 96.0)),
                ..Default::default()
            },
        );

        // Procedurally Generated Card Title!
        draw_text_wrapped(
            &card.title,
            cx + 22.0,
            cy + 236.0,
            card_w - 44.0,
            21.5,
            rgb_to_mq(rgb, 255),
        );

        // Power Effect section.
        draw_text(
            "POWER:",
            cx + 22.0,
            cy + 292.0,
            15.0,
            Color::from_rgba(255, 212, 59, 255),
        );
        draw_text_wrapped(
            &card.power_line,
            cx + 22.0,
            cy + 312.0,
            card_w - 44.0,
            16.5,
            WHITE,
        );

        // Light Effect section.
        draw_text(
            "LIGHT SOURCE:",
            cx + 22.0,
            cy + 368.0,
            15.0,
            Color::from_rgba(118, 242, 255, 255),
        );
        draw_text_wrapped(
            &card.light_line,
            cx + 22.0,
            cy + 388.0,
            card_w - 44.0,
            16.0,
            Color::from_rgba(176, 232, 224, 255),
        );

        // Bottom Scarcity / Level Pill.
        draw_rectangle(
            cx + 16.0,
            cy + card_h - 44.0,
            card_w - 32.0,
            30.0,
            rgb_to_mq(frame_rgb, 42),
        );
        draw_text(
            &card.bonus_tag,
            cx + 26.0,
            cy + card_h - 23.0,
            15.5,
            rgb_to_mq(frame_rgb, 255),
        );
    }

    if ready {
        if is_key_pressed(KeyCode::Key1) {
            chosen_idx = Some(0);
        } else if is_key_pressed(KeyCode::Key2) {
            chosen_idx = Some(1);
        } else if is_key_pressed(KeyCode::Key3) {
            chosen_idx = Some(2);
        } else if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            chosen_idx = Some(app.card_cursor);
        }
    }

    if let Some(pick) = chosen_idx {
        if let Some(ref mut game) = app.game {
            let _ = choose_powerup_card(game, pick);
            app.profile.drop_ledger = game.drop_ledger;
            let _ = app.profile.save(&app.cfg.save_path);
        }
        sounds.play_sfx(sounds.challenge.as_ref(), &app.settings, 0.85);
        app.screen = GuiScreen::Playing;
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
            "LOADOUT: {} + {}  •  SEED: {}",
            class_spec(state.player.class).name,
            weapon_spec(state.player.weapon).name,
            state.seed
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
            "TIME {} (PEAK DMG x{:.2})  •  WAVE {}  •  KILLS {}  •  GRAZES {}",
            format_mm_ss(state.elapsed),
            time_damage_multiplier(state.elapsed),
            state.summary.wave_reached,
            state.summary.kills,
            state.summary.grazes
        ),
        236.0,
        284.0,
        20.0,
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
            "Check Master Drop Sheet [M] or retry this exact Seed in Loadout!",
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
    #[cfg(target_arch = "wasm32")]
    {
        let secs = macroquad::miniquad::date::now();
        let raw = (secs * 1_000_000.0) as u64;
        if raw == 0 {
            0x517C_C1B7_2722_0A95
        } else {
            raw.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x517C_C1B7_2722_0A95, |d| d.as_nanos() as u64)
    }
}
