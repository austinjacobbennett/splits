//! Native 2D 8-bit pixel-art Game window with massive 240x160 scrolling world,
//! real-time 2D darkness lightmap, 8-bit radar mini-map, editable world seeds,
//! 3-slot mid-run Save/Resume, time-scaled damage, and Master Drop Sheet.

use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::*;

use crate::domain::config::{
    biome_spec, challenge_spec, class_spec, enemy_damage_for_time, enemy_spec, powerup_spec,
    time_damage_multiplier, weapon_spec, ARENA_HEIGHT, ARENA_WIDTH, FIXED_DT, VIEWPORT_HEIGHT,
    VIEWPORT_WIDTH,
};
use crate::domain::engine::{self, collect_light_sources};
use crate::domain::profile::Profile;
use crate::domain::save_slot::{
    delete_run_slot, list_save_slots, load_run_slot, save_run_slot, SaveSlotMeta, SAVE_SLOT_COUNT,
};
use crate::domain::settings::GameSettings;
use crate::domain::state::{
    EnemyBulletStyle, EnvFeatureKind, EnvFeatureState, GameState, LightSource,
};
use crate::domain::types::{
    parse_or_hash_seed, BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, MoveInput,
    PowerupKind, RainbowColor, WeaponId,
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
        let base_vis = ((1.0 - ambient_dark) + state.player.night_sight).clamp(0.02, 0.45);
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
    seed_input: String,
    loadout_error: Option<String>,
    save_slots: [Option<SaveSlotMeta>; SAVE_SLOT_COUNT],
    save_slot_index: usize,
    pause_status: Option<String>,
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
            pause_status: None,
            game: None,
            accumulator: 0.0,
            focus_toggled: false,
            anim_time: 0.0,
            should_quit: false,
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
        self.game = Some(GameState::with_ledger(
            self.loadout.clone(),
            seed,
            self.profile.completed_mask,
            self.profile.drop_ledger,
        ));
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
            GuiScreen::Paused => {
                draw_gameplay_scene(&app, &sprites, &mut lightmap, true);
                update_pause_overlay(&mut app, &sounds, vm, clicked);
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
        "VAST 240x160 DARKNESS WORLD  •  SEEDS & SAVES  •  TIME-SCALED DAMAGE",
        VIRTUAL_W * 0.5 - 352.0,
        148.0,
        19.0,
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
        (
            "SETTINGS (LAUNCHER)".to_string(),
            "Re-open Resolution, Volume & Graphics window",
        ),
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
            4 => app.reopen_launcher = true,
            _ => app.should_quit = true,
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
        let y = 112.0 + (idx as f32) * 63.0;
        let rgb = kind.rgb();

        draw_rectangle(42.0, y, 1196.0, 56.0, Color::from_rgba(16, 19, 30, 255));
        draw_rectangle_lines(42.0, y, 1196.0, 56.0, 1.5, rgb_to_mq(rgb, 180));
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

    let cam = state.camera_origin();
    let b_spec = biome_spec(state.biome);
    let dmg_mult = time_damage_multiplier(state.elapsed);
    let incoming_hit = enemy_damage_for_time(state.elapsed);

    // Top bar: Biome, Wave, Time, Damage Scaling, Seed (or Boss HP).
    if let Some(boss) = state.active_boss() {
        let ratio = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
        draw_text(
            "THE MARROW KING",
            ARENA_X,
            34.0,
            25.0,
            Color::from_rgba(255, 64, 96, 255),
        );
        draw_rectangle(
            ARENA_X + 230.0,
            14.0,
            450.0,
            24.0,
            Color::from_rgba(38, 18, 28, 255),
        );
        draw_rectangle(
            ARENA_X + 230.0,
            14.0,
            450.0 * ratio,
            24.0,
            Color::from_rgba(255, 56, 86, 255),
        );
        draw_rectangle_lines(ARENA_X + 230.0, 14.0, 450.0, 24.0, 2.0, WHITE);
        draw_text(
            format!("{}  DMG x{dmg_mult:.2}", format_mm_ss(state.elapsed)),
            ARENA_X + 700.0,
            33.0,
            21.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    } else {
        let hit_tag = if incoming_hit > 1 {
            format!("  •  HIT -{incoming_hit}HP")
        } else {
            String::new()
        };
        draw_text(
            format!(
                "W{} {}  •  {}  •  DMG x{dmg_mult:.2}{hit_tag}  •  SEED {}",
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

    // 0. World-locked scrolling tiled biome floor (moves smoothly as you traverse 240x160!).
    let tile_units = 2.0_f32;
    let first_tx = (cam.x / tile_units).floor() as i32;
    let last_tx = ((cam.x + VIEWPORT_WIDTH) / tile_units).ceil() as i32;
    let first_ty = (cam.y / tile_units).floor() as i32;
    let last_ty = ((cam.y + VIEWPORT_HEIGHT) / tile_units).ceil() as i32;
    let floor_a = rgb_to_mq(b_spec.floor_a, 255);
    let floor_b = rgb_to_mq(b_spec.floor_b, 255);

    for ty in first_ty..=last_ty {
        for tx in first_tx..=last_tx {
            let wx0 = (tx as f32 * tile_units).max(cam.x);
            let wy0 = (ty as f32 * tile_units).max(cam.y);
            let wx1 = ((tx + 1) as f32 * tile_units).min(cam.x + VIEWPORT_WIDTH);
            let wy1 = ((ty + 1) as f32 * tile_units).min(cam.y + VIEWPORT_HEIGHT);
            if wx1 <= wx0 || wy1 <= wy0 {
                continue;
            }
            let col = if app.settings.hit_flash && state.damage_flash_timer > 0.14 {
                Color::from_rgba(84, 18, 28, 255)
            } else if (tx + ty).rem_euclid(2) == 0 {
                floor_a
            } else {
                floor_b
            };
            draw_rectangle(
                ax + (wx0 - cam.x) * px_per_x,
                ay + (wy0 - cam.y) * px_per_y,
                (wx1 - wx0) * px_per_x + 0.5,
                (wy1 - wy0) * px_per_y + 0.5,
                col,
            );
        }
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

    // 2. Particles in view.
    let step = app.settings.particle_density.draw_step();
    for (idx, p) in state.particles.iter().enumerate() {
        if !idx.is_multiple_of(step) || !in_view(p.pos, 0.5) {
            continue;
        }
        let sp = world_to_px(p.pos);
        let alpha = ((p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0) * 255.0) as u8;
        draw_rectangle(sp.x - 3.0, sp.y - 3.0, 6.0, 6.0, rgb_to_mq(p.rgb, alpha));
    }

    // 3. Rainbow Powerup Pickups in view.
    for pickup in &state.pickups {
        if !in_view(pickup.pos, 1.0) {
            continue;
        }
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

    // 4. Zombies & Boss in view.
    for e in &state.enemies {
        if !in_view(e.pos, 2.0) {
            continue;
        }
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

    // 7. Self-luminous emitters above darkness (clipped to viewport).
    for e in &state.enemies {
        if !e.carries_torch || !in_view(e.pos, 1.5) {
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

    for pickup in &state.pickups {
        if !in_view(pickup.pos, 1.0) {
            continue;
        }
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

    for b in &state.player_bullets {
        if !in_view(b.pos, 0.6) {
            continue;
        }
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

    for orb in state.player.orbit_positions() {
        let sp = world_to_px(orb);
        let rgb = RainbowColor::Indigo.rgb();
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 13.0, rgb_to_mq(rgb, 80));
        }
        draw_circle(sp.x, sp.y, 7.0, rgb_to_mq(rgb, 255));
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
        if app.settings.bullet_glow {
            draw_circle(sp.x, sp.y, 11.0, Color::new(col.r, col.g, col.b, 0.30));
        }
        draw_circle(sp.x, sp.y, 6.0, col);
        draw_circle(sp.x, sp.y, 2.5, WHITE);
    }

    // Mask out any slight overhang around arena border so huge-world clipping stays razor clean.
    draw_rectangle(
        0.0,
        ARENA_Y,
        ARENA_X,
        ARENA_PX_H,
        Color::from_rgba(6, 7, 12, 255),
    );
    draw_rectangle(
        ARENA_X + ARENA_PX_W,
        ARENA_Y,
        HUD_X - (ARENA_X + ARENA_PX_W),
        ARENA_PX_H,
        Color::from_rgba(6, 7, 12, 255),
    );
    draw_rectangle(
        0.0,
        ARENA_Y + ARENA_PX_H,
        VIRTUAL_W,
        VIRTUAL_H - (ARENA_Y + ARENA_PX_H),
        Color::from_rgba(6, 7, 12, 255),
    );

    // Arena frame (turns crimson if near true world edge!).
    let border_col = if app.settings.hit_flash && state.damage_flash_timer > 0.0 {
        Color::from_rgba(255, 64, 92, 255)
    } else if state.player.focus_active {
        Color::from_rgba(48, 238, 255, 255)
    } else {
        Color::from_rgba(78, 92, 136, 255)
    };
    draw_rectangle_lines(ax, ay, ARENA_PX_W, ARENA_PX_H, 3.0, border_col);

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
                "{}  •  [F5] Quick-Save  •  [M] Drop Sheet  •  [P/Esc] Pause",
                b_spec.env_tip
            ),
            ARENA_X,
            686.0,
            16.0,
            Color::from_rgba(148, 162, 196, 255),
        );
    }

    if paused {
        draw_pause_box(app, state);
    }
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

    let x = HUD_X + 16.0;
    draw_text(
        format!("SCORE  {}", state.summary.score),
        x,
        ARENA_Y + 28.0,
        23.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "TIME {}  •  DMG x{:.2}",
            format_mm_ss(state.elapsed),
            time_damage_multiplier(state.elapsed)
        ),
        x,
        ARENA_Y + 52.0,
        17.0,
        Color::from_rgba(255, 168, 72, 255),
    );
    draw_text(
        format!("COMBO x{}  •  GRAZE {}", state.combo, state.summary.grazes),
        x,
        ARENA_Y + 74.0,
        16.0,
        Color::from_rgba(48, 238, 255, 255),
    );

    // HP & Shield bars.
    draw_text(
        "HP",
        x,
        ARENA_Y + 104.0,
        16.0,
        Color::from_rgba(154, 166, 198, 255),
    );
    for i in 0..state.player.max_hp {
        let col = if i < state.player.hp {
            Color::from_rgba(255, 68, 96, 255)
        } else {
            Color::from_rgba(52, 26, 36, 255)
        };
        draw_rectangle(
            x + 30.0 + (i as f32) * 22.0,
            ARENA_Y + 90.0,
            17.0,
            15.0,
            col,
        );
    }
    if state.player.shield > 0 {
        for i in 0..state.player.shield {
            draw_rectangle(
                x + 200.0 + (i as f32) * 20.0,
                ARENA_Y + 91.0,
                15.0,
                13.0,
                Color::from_rgba(88, 224, 255, 255),
            );
        }
    }

    draw_text(
        format!(
            "LANTERN {:.1}m ({:.0}%)  •  {}",
            state.player.effective_light_radius(),
            state.player.light_intensity * 100.0,
            weapon_spec(state.player.weapon).short_name
        ),
        x,
        ARENA_Y + 128.0,
        15.5,
        rgb_to_mq(state.player.lantern_rgb, 255),
    );

    // 8-BIT WORLD RADAR MINI-MAP (shows entire 240x160 world!)
    let map_x = x;
    let map_y = ARENA_Y + 140.0;
    let map_w = HUD_W - 32.0;
    let map_h = 104.0;
    draw_rectangle(map_x, map_y, map_w, map_h, Color::from_rgba(8, 10, 18, 255));
    draw_rectangle_lines(
        map_x,
        map_y,
        map_w,
        map_h,
        1.5,
        Color::from_rgba(64, 78, 118, 255),
    );

    // Biome landmarks on radar (lit ones glow bright; dormant ones are faint dots).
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
    // Zombie torch blips & Boss ping on radar.
    for e in &state.enemies {
        let ex = map_x + (e.pos.x / ARENA_WIDTH) * map_w;
        let ey = map_y + (e.pos.y / ARENA_HEIGHT) * map_h;
        if e.kind == EnemyKind::BossMarrowKing {
            draw_circle(ex, ey, 3.5, Color::from_rgba(255, 56, 86, 255));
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
    // Active camera viewport box on radar.
    let vx = map_x + (cam.x / ARENA_WIDTH) * map_w;
    let vy = map_y + (cam.y / ARENA_HEIGHT) * map_h;
    let vw = (VIEWPORT_WIDTH / ARENA_WIDTH) * map_w;
    let vh = (VIEWPORT_HEIGHT / ARENA_HEIGHT) * map_h;
    draw_rectangle_lines(vx, vy, vw, vh, 1.0, Color::from_rgba(48, 238, 255, 180));
    // Player dot on radar.
    let px = map_x + (state.player.pos.x / ARENA_WIDTH) * map_w;
    let py = map_y + (state.player.pos.y / ARENA_HEIGHT) * map_h;
    draw_circle(px, py, 2.5, WHITE);

    draw_text(
        format!(
            "WORLD 240x160  POS {:.0},{:.0}",
            state.player.pos.x, state.player.pos.y
        ),
        x,
        map_y + map_h + 16.0,
        14.0,
        Color::from_rgba(130, 142, 174, 255),
    );

    // Rainbow Spectrum + Live Scarcity Multipliers.
    draw_text(
        "RAINBOW SPECTRUM & MULT",
        x,
        ARENA_Y + 282.0,
        14.5,
        Color::from_rgba(164, 178, 212, 255),
    );

    for (idx, kind) in PowerupKind::STACKABLE.iter().enumerate() {
        let stacks = state.player.stack(*kind);
        let live_mult = state.drop_ledger.multiplier_for(*kind);
        let y = ARENA_Y + 306.0 + (idx as f32) * 32.0;
        let spec = powerup_spec(*kind);
        let rgb = kind.rgb();
        let active_col = if stacks > 0 {
            rgb_to_mq(rgb, 255)
        } else {
            rgb_to_mq(rgb, 125)
        };
        draw_text(spec.badge, x, y, 16.0, active_col);
        for pip in 0..PowerupKind::MAX_STACK {
            let pc = if pip < stacks {
                rgb_to_mq(rgb, 255)
            } else {
                Color::from_rgba(36, 42, 62, 255)
            };
            draw_rectangle(x + 46.0 + f32::from(pip) * 21.0, y - 12.0, 16.0, 12.0, pc);
        }
        let mult_col = if live_mult >= 1.25 {
            Color::from_rgba(255, 212, 59, 255)
        } else if live_mult <= 0.80 {
            Color::from_rgba(255, 110, 120, 255)
        } else {
            Color::from_rgba(148, 162, 196, 255)
        };
        draw_text(format!("{live_mult:.2}x"), x + 160.0, y, 15.5, mult_col);
        draw_text(
            format!("#{}", state.drop_ledger.count(*kind)),
            x + 218.0,
            y,
            14.5,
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
        ARENA_Y + ARENA_PX_H - 36.0,
        16.0,
        Color::from_rgba(176, 188, 220, 255),
    );
    draw_text(
        "[F5] Save Slot 1  •  [M] Sheet",
        x,
        ARENA_Y + ARENA_PX_H - 14.0,
        14.5,
        Color::from_rgba(214, 86, 255, 255),
    );
}

fn draw_pause_box(app: &GuiApp, state: &GameState) {
    draw_rectangle(
        0.0,
        0.0,
        VIRTUAL_W,
        VIRTUAL_H,
        Color::from_rgba(6, 8, 14, 185),
    );
    draw_rectangle(
        360.0,
        148.0,
        560.0,
        404.0,
        Color::from_rgba(16, 19, 30, 255),
    );
    draw_rectangle_lines(
        360.0,
        148.0,
        560.0,
        404.0,
        3.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        "PAUSED",
        572.0,
        200.0,
        40.0,
        Color::from_rgba(255, 212, 59, 255),
    );
    draw_text(
        format!(
            "SEED: {}  •  TIME {}  •  DMG x{:.2}",
            state.seed,
            format_mm_ss(state.elapsed),
            time_damage_multiplier(state.elapsed)
        ),
        412.0,
        236.0,
        19.0,
        Color::from_rgba(48, 238, 255, 255),
    );

    draw_text("[P / Esc]   Resume Run", 420.0, 286.0, 22.0, WHITE);
    draw_text(
        "[1 / 2 / 3] Save Run to Slot 1, 2, or 3",
        420.0,
        326.0,
        22.0,
        Color::from_rgba(72, 232, 142, 255),
    );
    draw_text(
        "[M]         Master Drop Sheet",
        420.0,
        366.0,
        22.0,
        Color::from_rgba(214, 86, 255, 255),
    );
    draw_text(
        "[Q]         Abandon to Title",
        420.0,
        406.0,
        22.0,
        Color::from_rgba(255, 76, 102, 255),
    );

    // Clickable Save Slot 1/2/3 quick buttons.
    for s in 1..=SAVE_SLOT_COUNT {
        let bx = 408.0 + ((s - 1) as f32) * 158.0;
        let by = 436.0;
        draw_rectangle(bx, by, 146.0, 44.0, Color::from_rgba(32, 62, 52, 255));
        draw_rectangle_lines(
            bx,
            by,
            146.0,
            44.0,
            2.0,
            Color::from_rgba(72, 232, 142, 255),
        );
        draw_text(
            format!("SAVE SLOT {s}"),
            bx + 18.0,
            by + 28.0,
            18.0,
            Color::from_rgba(72, 232, 142, 255),
        );
    }

    if let Some(ref status) = app.pause_status {
        draw_text(
            status,
            408.0,
            518.0,
            19.0,
            Color::from_rgba(255, 212, 59, 255),
        );
    }
}

fn update_pause_overlay(app: &mut GuiApp, sounds: &SoundBank, vm: Vec2, clicked: bool) {
    if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
        sounds.play_ui_blip(&app.settings);
        app.screen = GuiScreen::Playing;
        return;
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
    } else if is_key_pressed(KeyCode::M) {
        sounds.play_ui_blip(&app.settings);
        app.return_screen = GuiScreen::Paused;
        app.screen = GuiScreen::DropSheet;
    } else if is_key_pressed(KeyCode::Q) {
        sounds.play_ui_blip(&app.settings);
        app.finalize_run();
        app.screen = GuiScreen::Title;
    }

    if clicked {
        for s in 1..=SAVE_SLOT_COUNT {
            let bx = 408.0 + ((s - 1) as f32) * 158.0;
            let rect = Rect::new(bx, 436.0, 146.0, 44.0);
            if rect.contains(vm) {
                sounds.play_ui_blip(&app.settings);
                app.save_current_run(s);
            }
        }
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
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x517C_C1B7_2722_0A95, |d| d.as_nanos() as u64)
}
