//! End-to-end gameplay, progression, loadout mixing, rendering, and adversarial break tests.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use splits::domain::config::{
    class_spec, ARENA_HEIGHT, ARENA_WIDTH, FIXED_DT, MAX_ENEMY_BULLETS, MAX_PARTICLES, MAX_PICKUPS,
    MAX_PLAYER_BULLETS,
};
use splits::domain::engine::{self, apply_powerup, spawn_enemy, spawn_pickup};
use splits::domain::profile::{Profile, RunSummary};
use splits::domain::state::{EnemyBullet, EnemyBulletStyle, GameState};
use splits::domain::types::{
    ChallengeId, ClassId, EnemyKind, Loadout, LoadoutError, MoveInput, PowerupKind, Rng, Vec2,
    WeaponId,
};
use splits::tui::input::{parse_raw_bytes, InputLatch, KeyEvent};
use splits::tui::renderer::{
    draw_challenges_screen, draw_game_over, draw_gameplay, draw_loadout_screen, draw_title_screen,
    Canvas, FRAME_HEIGHT, FRAME_WIDTH,
};

fn unique_temp_path(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("splits_test_{label}_{nanos}"))
}

#[test]
fn class_determines_default_starting_weapon_and_blocks_locked_mixing() {
    let profile = Profile::default();

    for class in ClassId::ALL {
        let default_weapon = class_spec(class).starting_weapon;
        let legal = Loadout::default_for_class(class);
        assert_eq!(legal.weapon, default_weapon);
        assert!(profile.validate_loadout(&legal).is_ok());

        for other_weapon in WeaponId::ALL {
            if other_weapon == default_weapon {
                continue;
            }
            let illegal = Loadout {
                class,
                weapon: other_weapon,
                starter_powerups: Vec::new(),
                overdrive: false,
            };
            assert_eq!(
                profile.validate_loadout(&illegal),
                Err(LoadoutError::WeaponLocked {
                    class,
                    weapon: other_weapon
                })
            );
        }
    }
}

#[test]
fn challenges_progressively_unlock_loadout_mixing_and_starting_flexibility() {
    let mut profile = Profile::default();

    // 1. Reach Wave 3 -> FirstBlood unlocks Carbine & Scattergun mixing onto any class.
    let u1 = profile.evaluate_run(&RunSummary {
        wave_reached: 3,
        ..RunSummary::default()
    });
    assert_eq!(u1, vec![ChallengeId::FirstBlood]);
    assert!(profile.is_weapon_allowed_for_class(ClassId::Pyro, WeaponId::Scattergun));
    assert!(profile.is_weapon_allowed_for_class(ClassId::Arcanist, WeaponId::Carbine));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::VoltCoil));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::Sawblade));

    // 2. Graze 25 bullets -> BulletDancer unlocks ALL base class weapons on any class.
    let u2 = profile.evaluate_run(&RunSummary {
        grazes: 25,
        ..RunSummary::default()
    });
    assert_eq!(u2, vec![ChallengeId::BulletDancer]);
    assert!(profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::VoltCoil));
    assert!(profile.is_weapon_allowed_for_class(ClassId::Breacher, WeaponId::CinderLance));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Breacher, WeaponId::Sawblade));

    // 3. Defeat Boss -> Kingslayer unlocks Sawblade Launcher for every class.
    let u3 = profile.evaluate_run(&RunSummary {
        bosses_defeated: 1,
        ..RunSummary::default()
    });
    assert_eq!(u3, vec![ChallengeId::Kingslayer]);
    for class in ClassId::ALL {
        assert!(profile.is_weapon_allowed_for_class(class, WeaponId::Sawblade));
    }

    // 4. Hoarder (12 powerups) + Untouchable (flawless wave) unlock Starter Powerup slots 1 & 2.
    assert_eq!(profile.starter_powerup_slots(), 0);
    profile.evaluate_run(&RunSummary {
        powerups_collected: 12,
        ..RunSummary::default()
    });
    assert_eq!(profile.starter_powerup_slots(), 1);
    profile.evaluate_run(&RunSummary {
        flawless_waves: 1,
        ..RunSummary::default()
    });
    assert_eq!(profile.starter_powerup_slots(), 2);

    // 5. GrimReaper (50 kills) unlocks Overdrive.
    assert!(!profile.overdrive_unlocked());
    profile.evaluate_run(&RunSummary {
        kills: 50,
        ..RunSummary::default()
    });
    assert!(profile.overdrive_unlocked());

    // Valid fully-mixed endgame loadout now passes validation!
    let mixed = Loadout {
        class: ClassId::Arcanist,
        weapon: WeaponId::Sawblade,
        starter_powerups: vec![PowerupKind::SplitShot, PowerupKind::ChainLightning],
        overdrive: true,
    };
    assert!(profile.validate_loadout(&mixed).is_ok());

    // Medkit is still rejected as a starter powerup, and >2 slots are rejected.
    let invalid_medkit = Loadout {
        starter_powerups: vec![PowerupKind::Medkit],
        ..mixed.clone()
    };
    assert_eq!(
        profile.validate_loadout(&invalid_medkit),
        Err(LoadoutError::InvalidStarterPowerup(PowerupKind::Medkit))
    );

    let too_many = Loadout {
        starter_powerups: vec![
            PowerupKind::SplitShot,
            PowerupKind::Pierce,
            PowerupKind::Ricochet,
        ],
        ..mixed
    };
    assert_eq!(
        profile.validate_loadout(&too_many),
        Err(LoadoutError::TooManyStarterPowerups {
            requested: 3,
            max_slots: 2
        })
    );
}

#[test]
fn powerup_pickups_from_zombies_directly_power_up_player_weapons() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 42, 0);
    state.wave_spawns_remaining = 0;

    // Spawn a target zombie to trigger auto-fire.
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(Vec2::new(24.0, 11.0)));

    // Baseline Carbine fires 1 bullet.
    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player_bullets.len(), 1);
    assert_eq!(state.player_bullets[0].pierce_left, 0);
    assert_eq!(state.player_bullets[0].bounces_left, 0);

    // Drop and pick up SplitShot x2, Pierce x1, Ricochet x1, OrbitalGuard x1.
    let player_pos = state.player.pos;
    spawn_pickup(&mut state, player_pos, PowerupKind::SplitShot);
    spawn_pickup(&mut state, player_pos, PowerupKind::SplitShot);
    spawn_pickup(&mut state, player_pos, PowerupKind::Pierce);
    spawn_pickup(&mut state, player_pos, PowerupKind::Ricochet);
    spawn_pickup(&mut state, player_pos, PowerupKind::OrbitalGuard);

    state.player_bullets.clear();
    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());

    assert_eq!(state.summary.powerups_collected, 5);
    assert_eq!(state.player.stack(PowerupKind::SplitShot), 2);
    assert_eq!(state.player.orbit_count(), 2);

    // Next volley after pickup fires 1 + 2 = 3 bullets with pierce=1 and bounce=1.
    state.player_bullets.clear();
    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player_bullets.len(), 3);
    assert!(state.player_bullets.iter().all(|b| b.pierce_left == 1));
    assert!(state.player_bullets.iter().all(|b| b.bounces_left == 1));
}

#[test]
fn bloater_death_spawns_radial_bullet_ring_and_graze_rewards_close_dodges() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Arcanist), 99, 0);
    state.wave_spawns_remaining = 0;

    // Place a low-HP Bloater and kill it with burn on next tick.
    spawn_enemy(&mut state, EnemyKind::Bloater, Some(Vec2::new(22.0, 11.0)));
    state.enemies[0].hp = 0.2;
    state.enemies[0].burn_timer = 1.0;

    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.summary.kills, 1);
    assert_eq!(state.enemy_bullets.len(), 8);

    // Place an enemy bullet inside graze radius (~1.0 unit away, outside lethal hitbox).
    state.enemy_bullets.clear();
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos + Vec2::new(1.0, 0.0),
        vel: Vec2::new(0.0, 2.0),
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Spiral,
        grazed: false,
    });

    let score_before = state.summary.score;
    engine::step(
        &mut state,
        FIXED_DT,
        MoveInput {
            move_x: 0.0,
            move_y: 0.0,
            focus: true,
        },
    );
    assert_eq!(state.summary.grazes, 1);
    // Arcanist passive doubles graze points (30 instead of 15).
    assert_eq!(state.summary.score - score_before, 30);
    assert!(state.player.focus_active);
}

#[test]
fn breacher_passive_clears_wide_bullet_radius_on_damage() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Breacher), 7, 0);
    state.wave_spawns_remaining = 0;

    // One lethal bullet + one bullet 7 units away (within Breacher's 9.0 shockwave) + one far away.
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos,
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos + Vec2::new(7.0, 0.0),
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos + Vec2::new(12.0, 0.0),
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });

    let hp_before = state.player.hp;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player.hp, hp_before - 1);
    assert_eq!(state.enemy_bullets.len(), 1);
}

#[test]
fn pyro_passive_spawns_wildfire_sparks_on_burning_zombie_death() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Pyro), 11, 0);
    state.wave_spawns_remaining = 0;
    state.player.fire_cooldown = 10.0;

    spawn_enemy(&mut state, EnemyKind::Shambler, Some(Vec2::new(20.0, 11.0)));
    state.enemies[0].hp = 0.1;
    state.enemies[0].burn_timer = 2.0;

    engine::step(&mut state, FIXED_DT, MoveInput::default());
    let sparks = state.player_bullets.iter().filter(|b| b.is_spark).count();
    assert_eq!(sparks, 4);
}

#[test]
fn deterministic_simulation_replays_identically_and_respects_entity_caps() {
    let run_sim = || {
        let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 1337, 0);
        apply_powerup(&mut state, PowerupKind::SplitShot);
        apply_powerup(&mut state, PowerupKind::Overclock);
        apply_powerup(&mut state, PowerupKind::Ricochet);
        apply_powerup(&mut state, PowerupKind::OrbitalGuard);
        for tick in 0..600 {
            let angle = (tick as f32) * 0.05;
            let input = MoveInput {
                move_x: angle.cos(),
                move_y: angle.sin(),
                focus: tick % 40 < 15,
            };
            engine::step(&mut state, FIXED_DT, input);
            assert!(state.player_bullets.len() <= MAX_PLAYER_BULLETS);
            assert!(state.enemy_bullets.len() <= MAX_ENEMY_BULLETS);
            assert!(state.pickups.len() <= MAX_PICKUPS);
            assert!(state.particles.len() <= MAX_PARTICLES);
            assert!(state.player.pos.x >= 0.0 && state.player.pos.x <= ARENA_WIDTH);
            assert!(state.player.pos.y >= 0.0 && state.player.pos.y <= ARENA_HEIGHT);
        }
        (
            state.summary,
            state.player.pos,
            state.enemies.len(),
            state.game_over,
        )
    };

    let first = run_sim();
    let second = run_sim();
    assert_eq!(first, second);
    assert!(
        first.0.kills > 0,
        "auto-fire should slay zombies during run"
    );
}

#[test]
fn profile_save_load_roundtrip_and_malformed_file_break_tests() {
    let path = unique_temp_path("profile_no_ext");
    let mut profile = Profile::default();
    profile.record_finished_run(&RunSummary {
        wave_reached: 4,
        kills: 65,
        grazes: 30,
        powerups_collected: 14,
        bosses_defeated: 1,
        flawless_waves: 1,
        score: 98765,
    });
    assert_eq!(profile.completed_count(), ChallengeId::ALL.len());

    let save_res = profile.save(&path);
    assert!(
        save_res.is_ok(),
        "save should succeed even without extension"
    );

    let loaded = Profile::load_or_default(&path);
    assert_eq!(loaded.ok(), Some(profile));
    let _ = fs::remove_file(&path);

    // Non-existent file returns clean default profile.
    let missing = unique_temp_path("definitely_missing.sav");
    assert_eq!(
        Profile::load_or_default(&missing).ok(),
        Some(Profile::default())
    );

    // Adversarial malformed inputs must fail cleanly without panicking.
    assert!(Profile::parse("").is_err());
    assert!(Profile::parse("garbage without equals").is_err());
    assert!(Profile::parse("version=999\nbest_score=10\n").is_err());
    assert!(Profile::parse("version=1\nbest_score=-50\n").is_err());
    assert!(Profile::parse("version=1\ntotal_kills=not_a_number\n").is_err());

    // Forward-compatibility: unknown keys & unknown challenge names are safely ignored.
    let forward = Profile::parse(
        "# comment\nversion=1\nbest_score=42\nfuture_field=hello\nchallenges=first_blood,future_challenge\n",
    );
    assert!(forward.is_ok());
    if let Ok(p) = forward {
        assert_eq!(p.best_score, 42);
        assert!(p.is_completed(ChallengeId::FirstBlood));
        assert_eq!(p.completed_count(), 1);
    }
}

#[test]
fn break_adversarial_inputs_nan_dt_zero_seed_and_corner_spawn_safety() {
    // Seed 0 must not lock RNG to 0.
    let mut rng = Rng::new(0);
    let a = rng.next_u64();
    let b = rng.next_u64();
    assert_ne!(a, 0);
    assert_ne!(a, b);
    assert_eq!(rng.gen_index(0), 0);
    assert!((rng.range_f32(5.0, 2.0) - 5.0).abs() < 1e-6);

    // NaN / Inf / negative / huge dt and NaN movement inputs must never corrupt state.
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 0, 0);
    let initial_pos = state.player.pos;
    engine::step(
        &mut state,
        f32::NAN,
        MoveInput {
            move_x: f32::NAN,
            move_y: f32::INFINITY,
            focus: false,
        },
    );
    assert_eq!(state.player.pos, initial_pos);

    engine::step(&mut state, -5.0, MoveInput::default());
    assert_eq!(state.player.pos, initial_pos);

    engine::step(
        &mut state,
        1000.0,
        MoveInput {
            move_x: 1.0,
            move_y: 0.0,
            focus: false,
        },
    );
    assert!(state.player.pos.x.is_finite());
    assert!(state.player.pos.x <= ARENA_WIDTH);

    // Corner-camping spawn safety: spawning 30 zombies while player hugs (0.6, 0.6)
    // must never spawn a zombie directly on top of the player.
    state.player.pos = Vec2::new(0.6, 0.6);
    state.enemies.clear();
    for _ in 0..30 {
        spawn_enemy(&mut state, EnemyKind::Shambler, None);
    }
    for enemy in &state.enemies {
        assert!(
            enemy.pos.dist_sq(state.player.pos) > 16.0,
            "enemy spawned too close to corner-camping player at {:?}",
            enemy.pos
        );
    }
}

#[test]
fn input_parser_and_latch_handle_arrows_shift_focus_brake_and_garbage_bytes() {
    let events = parse_raw_bytes(b"\x1b[A\x1b[B\x1b[C\x1b[D\x1b\x03\r\n\t\x7f\xff\xfeW ");
    assert_eq!(
        events,
        vec![
            KeyEvent::Up,
            KeyEvent::Down,
            KeyEvent::Right,
            KeyEvent::Left,
            KeyEvent::Esc,
            KeyEvent::CtrlC,
            KeyEvent::Enter,
            KeyEvent::Enter,
            KeyEvent::Tab,
            KeyEvent::Backspace,
            KeyEvent::Char('W'),
            KeyEvent::Char(' '),
        ]
    );

    let mut latch = InputLatch::default();
    // Shift+W enables upward move + focus.
    latch.on_key(KeyEvent::Char('W'));
    let s1 = latch.sample();
    assert!(s1.move_y < 0.0 && s1.focus);

    // Opposite key immediately reverses direction instead of cancelling to 0.
    latch.on_key(KeyEvent::Char('s'));
    let s2 = latch.sample();
    assert!(s2.move_y > 0.0);

    // Brake clears movement cleanly.
    latch.on_key(KeyEvent::Char('x'));
    let s3 = latch.sample();
    assert_eq!(s3.move_x, 0.0);
    assert_eq!(s3.move_y, 0.0);

    // Space toggles focus on and off; NaN dt is safely ignored.
    latch.tick(1.0);
    assert!(!latch.sample().focus);
    latch.on_key(KeyEvent::Char(' '));
    assert!(latch.sample().focus);
    latch.tick(f32::NAN);
    assert!(latch.sample().focus);
}

#[test]
fn all_tui_screens_render_cleanly_without_panics() {
    let mut canvas = Canvas::new(FRAME_WIDTH, FRAME_HEIGHT);
    let mut profile = Profile::default();
    profile.complete(ChallengeId::FirstBlood);

    draw_title_screen(&mut canvas, &profile, 0, 12);
    let title_ansi = canvas.render_ansi();
    assert!(title_ansi.contains("PLAY / LOADOUT"));

    let loadout = Loadout::default_for_class(ClassId::Ranger);
    draw_loadout_screen(&mut canvas, &profile, &loadout, [None, None], 1, None);
    let loadout_ansi = canvas.render_ansi();
    assert!(loadout_ansi.contains("PRE-RUN LOADOUT"));

    draw_challenges_screen(&mut canvas, &profile);
    let ch_ansi = canvas.render_ansi();
    assert!(ch_ansi.contains("First Blood"));

    let mut state = GameState::new(loadout, 77, profile.completed_mask);
    spawn_enemy(
        &mut state,
        EnemyKind::BossMarrowKing,
        Some(Vec2::new(17.0, 6.0)),
    );
    spawn_pickup(&mut state, Vec2::new(10.0, 10.0), PowerupKind::SplitShot);
    state.player.focus_active = true;
    draw_gameplay(&mut canvas, &state, false);
    let play_ansi = canvas.render_ansi();
    assert!(play_ansi.contains("THE MARROW KING"));

    draw_gameplay(&mut canvas, &state, true);
    let pause_ansi = canvas.render_ansi();
    assert!(pause_ansi.contains("PAUSED"));

    draw_game_over(&mut canvas, &state, &profile);
    let over_ansi = canvas.render_ansi();
    assert!(over_ansi.contains("OVERRUN BY THE HORDE"));
}

#[test]
fn boss_defeat_unlocks_kingslayer_clears_bullets_and_drops_three_powerups() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 55, 0);
    state.wave = 3;
    state.wave_spawns_remaining = 0;
    state.wave_boss_pending = false;

    spawn_enemy(
        &mut state,
        EnemyKind::BossMarrowKing,
        Some(Vec2::new(17.0, 6.0)),
    );
    state.enemies[0].hp = 0.1;
    state.enemies[0].burn_timer = 1.0;
    state.enemy_bullets.push(EnemyBullet {
        pos: Vec2::new(10.0, 10.0),
        vel: Vec2::new(1.0, 0.0),
        radius: 0.3,
        lifetime: 3.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });

    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.summary.bosses_defeated, 1);
    assert!(state.enemy_bullets.is_empty());
    assert_eq!(state.pickups.len(), 3);
    assert!(state.unlocked_this_run.contains(&ChallengeId::Kingslayer));
}

#[test]
fn chain_lightning_cryo_and_vampiric_pulse_work_as_designed() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 101, 0);
    state.wave_spawns_remaining = 0;
    apply_powerup(&mut state, PowerupKind::ChainLightning);
    apply_powerup(&mut state, PowerupKind::CryoRounds);
    apply_powerup(&mut state, PowerupKind::VampiricPulse);
    state.player.hp = 2;

    // Two adjacent zombies: shooting the first should arc ChainLightning to the second and chill the first.
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(Vec2::new(20.0, 11.0)));
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(Vec2::new(23.0, 11.0)));
    let hp_second_before = state.enemies[1].hp;

    state.player.fire_cooldown = 0.0;
    for _ in 0..8 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }
    assert!(
        state.enemies.iter().any(|e| e.chill_timer > 0.0) || state.enemies.len() < 2,
        "CryoRounds should chill hit enemies"
    );
    if state.enemies.len() == 2 {
        assert!(
            state.enemies[1].hp < hp_second_before,
            "ChainLightning should arc damage to adjacent zombie"
        );
    }

    // VampiricPulse heals +1 HP and clears nearby bullets once kill counter hits threshold (12 for Lv.1).
    state.enemies.clear();
    state.player.vamp_kill_counter = 11;
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos + Vec2::new(3.0, 0.0),
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Spiral,
        grazed: false,
    });
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(Vec2::new(25.0, 11.0)));
    state.enemies[0].hp = 0.1;
    state.enemies[0].burn_timer = 1.0;

    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player.hp, 3);
    assert!(state.enemy_bullets.is_empty());
}

#[test]
fn launcher_settings_persist_clamp_and_compute_audio_gains_cleanly() {
    use splits::domain::settings::{GameSettings, ParticleDensity, Resolution};

    let path = unique_temp_path("settings.cfg");
    let custom = GameSettings {
        resolution: Resolution::R1920x1080,
        fullscreen: true,
        vsync: false,
        master_volume: 50,
        sfx_volume: 80,
        music_volume: 40,
        muted: false,
        crt_scanlines: false,
        bullet_glow: true,
        screen_shake: false,
        hit_flash: true,
        particle_density: ParticleDensity::Low,
    };

    assert!((custom.effective_sfx_gain() - 0.40).abs() < 1e-4);
    assert!((custom.effective_music_gain() - 0.20).abs() < 1e-4);

    assert!(custom.save(&path).is_ok());
    let loaded = GameSettings::load_or_default(&path);
    assert_eq!(loaded.ok(), Some(custom.clone()));
    let _ = fs::remove_file(&path);

    let muted = GameSettings {
        muted: true,
        ..custom
    };
    assert_eq!(muted.effective_sfx_gain(), 0.0);
    assert_eq!(muted.effective_music_gain(), 0.0);

    // Out-of-range volume clamps cleanly; corrupt configs fail without panicking.
    let clamped = GameSettings::parse("version=1\nmaster_volume=250\n");
    assert!(clamped.is_ok());
    if let Ok(s) = clamped {
        assert_eq!(s.master_volume, 100);
    }
    assert!(GameSettings::parse("").is_err());
    assert!(GameSettings::parse("version=99\n").is_err());
    assert!(GameSettings::parse("version=1\nresolution=9999x9999\n").is_err());
    assert!(GameSettings::parse("version=1\nfullscreen=maybe\n").is_err());
}

#[test]
fn procedural_wav_encoder_and_window_icon_produce_valid_binary_assets() {
    use splits::gui::audio::encode_wav_pcm16;
    use splits::gui::sprites::build_window_icon;

    let wav = encode_wav_pcm16(&[0.0, 0.5, -0.5, 2.0, -2.0]);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(wav.len(), 44 + 5 * 2);

    let icon = build_window_icon();
    assert!(icon.small.iter().any(|&b| b != 0));
    assert!(icon.medium.iter().any(|&b| b != 0));
    assert!(icon.big.iter().any(|&b| b != 0));
}
