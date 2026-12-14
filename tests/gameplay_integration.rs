//! End-to-end gameplay, Master Drop Sheet, dynamic darkness, rainbow affinities, biomes,
//! progression, loadout mixing, settings, and adversarial break tests.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use splits::domain::config::{
    class_spec, zombie_color_affinity, ARENA_HEIGHT, ARENA_WIDTH, BASE_PLAYER_LIGHT_RADIUS,
    FIXED_DT, MAX_ENEMY_BULLETS, MAX_PARTICLES, MAX_PICKUPS, MAX_PLAYER_BULLETS,
};
use splits::domain::engine::{
    self, apply_powerup, apply_powerup_with_mult, collect_light_sources, light_at, spawn_enemy,
    spawn_pickup, trigger_env_with_color,
};
use splits::domain::profile::{DropLedger, Profile, RunSummary, DROP_MULT_MAX, DROP_MULT_MIN};
use splits::domain::state::{EnemyBullet, EnemyBulletStyle, EnvFeatureState, GameState};
use splits::domain::types::{
    BiomeKind, ChallengeId, ClassId, EnemyKind, Loadout, LoadoutError, MoveInput, PowerupKind,
    RainbowColor, Rng, Vec2, WeaponId,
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
                starting_biome: BiomeKind::OvergrownGraveyard,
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

    let u1 = profile.evaluate_run(&RunSummary {
        wave_reached: 3,
        ..RunSummary::default()
    });
    assert_eq!(u1, vec![ChallengeId::FirstBlood]);
    assert!(profile.is_weapon_allowed_for_class(ClassId::Pyro, WeaponId::Scattergun));
    assert!(profile.is_weapon_allowed_for_class(ClassId::Arcanist, WeaponId::Carbine));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::VoltCoil));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::Sawblade));

    let u2 = profile.evaluate_run(&RunSummary {
        grazes: 25,
        ..RunSummary::default()
    });
    assert_eq!(u2, vec![ChallengeId::BulletDancer]);
    assert!(profile.is_weapon_allowed_for_class(ClassId::Ranger, WeaponId::VoltCoil));
    assert!(profile.is_weapon_allowed_for_class(ClassId::Breacher, WeaponId::CinderLance));
    assert!(!profile.is_weapon_allowed_for_class(ClassId::Breacher, WeaponId::Sawblade));

    let u3 = profile.evaluate_run(&RunSummary {
        bosses_defeated: 1,
        ..RunSummary::default()
    });
    assert_eq!(u3, vec![ChallengeId::Kingslayer]);
    for class in ClassId::ALL {
        assert!(profile.is_weapon_allowed_for_class(class, WeaponId::Sawblade));
    }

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

    assert!(!profile.overdrive_unlocked());
    profile.evaluate_run(&RunSummary {
        kills: 50,
        ..RunSummary::default()
    });
    assert!(profile.overdrive_unlocked());

    let mixed = Loadout {
        class: ClassId::Arcanist,
        weapon: WeaponId::Sawblade,
        starter_powerups: vec![PowerupKind::SolarSplit, PowerupKind::ArcHaste],
        overdrive: true,
        starting_biome: BiomeKind::CrystalOssuary,
    };
    assert!(profile.validate_loadout(&mixed).is_ok());

    let invalid_medkit = Loadout {
        starter_powerups: vec![PowerupKind::PrismMedkit],
        ..mixed.clone()
    };
    assert_eq!(
        profile.validate_loadout(&invalid_medkit),
        Err(LoadoutError::InvalidStarterPowerup(
            PowerupKind::PrismMedkit
        ))
    );

    let too_many = Loadout {
        starter_powerups: vec![
            PowerupKind::CrimsonPower,
            PowerupKind::SolarSplit,
            PowerupKind::VenomPierce,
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
fn master_drop_sheet_tracks_running_counts_and_inversely_scales_multipliers() {
    let mut ledger = DropLedger::default();
    assert_eq!(ledger.total_drops(), 0);
    for kind in PowerupKind::ALL {
        assert!((ledger.multiplier_for(kind) - 1.0).abs() < 1e-6);
    }

    // Drop Red 30 times while Violet never drops -> Red weakens toward 0.55x, Violet strengthens!
    let mut prev_red_mult = ledger.multiplier_for(PowerupKind::CrimsonPower);
    for _ in 0..30 {
        let rolled = ledger.record_drop(PowerupKind::CrimsonPower);
        assert!(rolled <= prev_red_mult + 1e-6);
        prev_red_mult = rolled;
    }

    assert_eq!(ledger.count(PowerupKind::CrimsonPower), 30);
    assert_eq!(ledger.count(PowerupKind::VoidSiphon), 0);
    assert_eq!(ledger.total_drops(), 30);

    let common_mult = ledger.multiplier_for(PowerupKind::CrimsonPower);
    let rare_mult = ledger.multiplier_for(PowerupKind::VoidSiphon);
    assert!((DROP_MULT_MIN..0.75).contains(&common_mult));
    assert!((1.35..=DROP_MULT_MAX).contains(&rare_mult));

    // Rare drop grants significantly wider light and stronger power weight than common drop!
    let mut state_rare = GameState::new(Loadout::default_for_class(ClassId::Ranger), 1, 0);
    let mut state_common = GameState::new(Loadout::default_for_class(ClassId::Ranger), 1, 0);
    apply_powerup_with_mult(&mut state_rare, PowerupKind::SolarSplit, rare_mult);
    apply_powerup_with_mult(&mut state_common, PowerupKind::SolarSplit, common_mult);
    assert!(state_rare.player.light_radius > state_common.player.light_radius);
    assert!(
        state_rare.player.power_weight(PowerupKind::SolarSplit)
            > state_common.player.power_weight(PowerupKind::SolarSplit)
    );
}

#[test]
fn darkness_starts_pitch_black_with_player_ring_zombie_torches_and_rainbow_light_growth() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 42, 0);
    state.wave_spawns_remaining = 0;

    // Starting player light is small (soft ring around player).
    assert!((state.player.light_radius - BASE_PLAYER_LIGHT_RADIUS).abs() < 1e-4);

    let lights_start = collect_light_sources(&state);
    let (near_player, _) = light_at(&state, &lights_start, state.player.pos);
    let (far_corner, _) = light_at(&state, &lights_start, Vec2::new(1.0, 1.0));
    assert!(
        near_player > 0.75,
        "player ring should be softly lit ({near_player})"
    );
    assert!(
        far_corner < 0.12,
        "distant arena should start nearly pitch black ({far_corner})"
    );

    // Spawning a torch-holding zombie in the dark corner lights up its immediate torch pool!
    spawn_enemy(
        &mut state,
        EnemyKind::NecroTurret,
        Some(Vec2::new(2.0, 2.0)),
    );
    assert!(state.enemies[0].carries_torch);
    let lights_with_torch = collect_light_sources(&state);
    let (at_zombie_torch, _) = light_at(&state, &lights_with_torch, Vec2::new(2.4, 1.8));
    assert!(
        at_zombie_torch > 0.55,
        "zombie torch should illuminate surrounding darkness ({at_zombie_torch})"
    );

    // Rainbow powerups expand light radius (Orange/Blue), intensity (Yellow), and night-sight (Indigo).
    let r0 = state.player.light_radius;
    let i0 = state.player.light_intensity;
    let ns0 = state.player.night_sight;
    apply_powerup(&mut state, PowerupKind::SolarSplit);
    apply_powerup(&mut state, PowerupKind::ArcHaste);
    apply_powerup(&mut state, PowerupKind::AstralOrbit);
    assert!(state.player.light_radius > r0 + 1.5);
    assert!(state.player.light_intensity > i0 + 0.15);
    assert!(state.player.night_sight > ns0);
}

#[test]
fn rainbow_colors_affect_different_zombies_differently_and_red_cauterizes_bloaters() {
    assert!(zombie_color_affinity(RainbowColor::Red, EnemyKind::Bloater) > 1.3);
    assert!(zombie_color_affinity(RainbowColor::Red, EnemyKind::NecroTurret) < 1.0);
    assert!(zombie_color_affinity(RainbowColor::Yellow, EnemyKind::NecroTurret) > 1.3);
    assert!(zombie_color_affinity(RainbowColor::Green, EnemyKind::Screamer) > 1.3);
    assert!(zombie_color_affinity(RainbowColor::Green, EnemyKind::Spitter) < 1.0);
    assert!(zombie_color_affinity(RainbowColor::Blue, EnemyKind::Spitter) > 1.3);
    assert!(zombie_color_affinity(RainbowColor::Indigo, EnemyKind::BossMarrowKing) > 1.3);

    // Red ammo hitting a Bloater cauterizes it, halving its death ring from 8 bullets -> 4 bullets!
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 77, 0);
    state.wave_spawns_remaining = 0;
    apply_powerup(&mut state, PowerupKind::CrimsonPower);
    let bloater_pos = state.player.pos + Vec2::new(3.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Bloater, Some(bloater_pos));
    state.enemies[0].hp = 10.0;
    state.player.fire_cooldown = 0.0;

    for _ in 0..10 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
        if state.summary.kills > 0 {
            break;
        }
    }
    assert_eq!(state.summary.kills, 1);
    assert_eq!(
        state.enemy_bullets.len(),
        4,
        "Red-cauterized Bloater should release 4 death bullets instead of 8"
    );
}

#[test]
fn different_biomes_react_to_rainbow_ammo_and_colored_pickups() {
    // 1. Flooded Catacombs: Yellow electrifies WaterPool, Blue freezes WaterPool.
    let mut catacombs_loadout = Loadout::default_for_class(ClassId::Ranger);
    catacombs_loadout.starting_biome = BiomeKind::FloodedCatacombs;
    let mut catacombs = GameState::new(catacombs_loadout, 11, 0);
    let pool_pos = catacombs.env_features[0].pos;
    assert_eq!(catacombs.env_features[0].state, EnvFeatureState::Dormant);

    trigger_env_with_color(&mut catacombs, pool_pos, RainbowColor::Yellow, 0.5);
    assert_eq!(
        catacombs.env_features[0].state,
        EnvFeatureState::Electrified
    );
    assert!(catacombs.env_features[0].light_radius > 5.0);

    trigger_env_with_color(&mut catacombs, pool_pos, RainbowColor::Blue, 0.5);
    assert_eq!(catacombs.env_features[0].state, EnvFeatureState::Frozen);

    // 2. Ashen Bog: Red pickup dropped near TarPit ignites it into a blazing inferno!
    let mut bog_loadout = Loadout::default_for_class(ClassId::Ranger);
    bog_loadout.starting_biome = BiomeKind::AshenBog;
    let mut bog = GameState::new(bog_loadout, 22, 0);
    let tar_pos = bog.env_features[0].pos;
    spawn_pickup(&mut bog, tar_pos, PowerupKind::CrimsonPower);
    assert_eq!(bog.env_features[0].state, EnvFeatureState::Ignited);
    assert!(bog.env_features[0].light_radius > 7.0);

    // 3. Crystal Ossuary: Indigo charges PrismObelisk and refracts rainbow shots at zombies!
    let mut ossuary_loadout = Loadout::default_for_class(ClassId::Ranger);
    ossuary_loadout.starting_biome = BiomeKind::CrystalOssuary;
    let mut ossuary = GameState::new(ossuary_loadout, 33, 0);
    ossuary.wave_spawns_remaining = 0;
    ossuary.player.fire_cooldown = 99.0;
    let prism_pos = ossuary.env_features[0].pos;
    trigger_env_with_color(&mut ossuary, prism_pos, RainbowColor::Indigo, 0.5);
    assert_eq!(
        ossuary.env_features[0].state,
        EnvFeatureState::Refracting(RainbowColor::Indigo)
    );
    spawn_enemy(
        &mut ossuary,
        EnemyKind::Shambler,
        Some(prism_pos + Vec2::new(4.0, 0.0)),
    );
    engine::step(&mut ossuary, FIXED_DT, MoveInput::default());
    assert!(
        ossuary
            .player_bullets
            .iter()
            .any(|b| b.color == Some(RainbowColor::Indigo)),
        "Charged PrismObelisk should fire refracted Indigo bolts"
    );
}

#[test]
fn powerup_pickups_from_zombies_directly_power_up_player_weapons() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 42, 0);
    state.wave_spawns_remaining = 0;

    let target_pos = state.player.pos + Vec2::new(7.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(target_pos));

    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player_bullets.len(), 1);
    assert_eq!(state.player_bullets[0].pierce_left, 0);
    assert_eq!(state.player_bullets[0].bounces_left, 0);

    let player_pos = state.player.pos;
    spawn_pickup(&mut state, player_pos, PowerupKind::SolarSplit);
    spawn_pickup(&mut state, player_pos, PowerupKind::SolarSplit);
    spawn_pickup(&mut state, player_pos, PowerupKind::VenomPierce);
    spawn_pickup(&mut state, player_pos, PowerupKind::GlacialBounce);
    spawn_pickup(&mut state, player_pos, PowerupKind::AstralOrbit);

    assert_eq!(state.drop_ledger.total_drops(), 5);

    state.player_bullets.clear();
    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());

    assert_eq!(state.summary.powerups_collected, 5);
    assert_eq!(state.player.stack(PowerupKind::SolarSplit), 2);
    assert_eq!(state.player.orbit_count(), 2);

    state.player_bullets.clear();
    state.player.fire_cooldown = 0.0;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert!(state.player_bullets.len() >= 3);
    assert!(state.player_bullets.iter().all(|b| b.pierce_left == 1));
    assert!(state.player_bullets.iter().all(|b| b.bounces_left == 1));
    assert!(state.player_bullets.iter().all(|b| b.color.is_some()));
}

#[test]
fn bloater_death_spawns_radial_bullet_ring_and_graze_rewards_close_dodges() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Arcanist), 99, 0);
    state.wave_spawns_remaining = 0;

    let bloater_pos = state.player.pos + Vec2::new(5.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Bloater, Some(bloater_pos));
    state.enemies[0].hp = 0.2;
    state.enemies[0].burn_timer = 1.0;

    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.summary.kills, 1);
    assert_eq!(state.enemy_bullets.len(), 8);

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
    let expected_graze = (30.0 * state.score_mult).round() as u64;
    assert_eq!(state.summary.score - score_before, expected_graze);
    assert!(expected_graze > 30);
    assert!(state.player.focus_active);
}

#[test]
fn breacher_passive_clears_wide_bullet_radius_on_damage() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Breacher), 7, 0);
    state.wave_spawns_remaining = 0;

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

    let zombie_pos = state.player.pos + Vec2::new(3.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(zombie_pos));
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
        apply_powerup(&mut state, PowerupKind::SolarSplit);
        apply_powerup(&mut state, PowerupKind::ArcHaste);
        apply_powerup(&mut state, PowerupKind::GlacialBounce);
        apply_powerup(&mut state, PowerupKind::AstralOrbit);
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
            state.drop_ledger,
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
fn profile_save_load_roundtrip_preserves_master_drop_sheet_and_rejects_corrupt_files() {
    let path = unique_temp_path("profile_no_ext");
    let mut profile = Profile::default();
    profile.drop_ledger.record_drop(PowerupKind::CrimsonPower);
    profile.drop_ledger.record_drop(PowerupKind::CrimsonPower);
    profile.drop_ledger.record_drop(PowerupKind::VoidSiphon);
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

    let missing = unique_temp_path("definitely_missing.sav");
    assert_eq!(
        Profile::load_or_default(&missing).ok(),
        Some(Profile::default())
    );

    assert!(Profile::parse("").is_err());
    assert!(Profile::parse("garbage without equals").is_err());
    assert!(Profile::parse("version=999\nbest_score=10\n").is_err());
    assert!(Profile::parse("version=1\nbest_score=-50\n").is_err());
    assert!(Profile::parse("version=1\ndrop_counts=red:not_a_number\n").is_err());
    assert!(Profile::parse("version=1\ndrop_counts=missing_colon\n").is_err());

    // Backward-compatible: v1 save without drop_counts loads with zeroed ledger.
    let legacy = Profile::parse("version=1\nbest_score=42\nchallenges=first_blood\n");
    assert!(legacy.is_ok());
    if let Ok(p) = legacy {
        assert_eq!(p.best_score, 42);
        assert_eq!(p.drop_ledger.total_drops(), 0);
        assert!(p.is_completed(ChallengeId::FirstBlood));
    }
}

#[test]
fn break_adversarial_inputs_nan_dt_zero_seed_and_corner_spawn_safety() {
    let mut rng = Rng::new(0);
    let a = rng.next_u64();
    let b = rng.next_u64();
    assert_ne!(a, 0);
    assert_ne!(a, b);
    assert_eq!(rng.gen_index(0), 0);
    assert!((rng.range_f32(5.0, 2.0) - 5.0).abs() < 1e-6);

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
    latch.on_key(KeyEvent::Char('W'));
    let s1 = latch.sample();
    assert!(s1.move_y < 0.0 && s1.focus);

    latch.on_key(KeyEvent::Char('s'));
    let s2 = latch.sample();
    assert!(s2.move_y > 0.0);

    latch.on_key(KeyEvent::Char('x'));
    let s3 = latch.sample();
    assert_eq!(s3.move_x, 0.0);
    assert_eq!(s3.move_y, 0.0);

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
    assert!(canvas.render_ansi().contains("PLAY / LOADOUT"));

    let loadout = Loadout::default_for_class(ClassId::Ranger);
    draw_loadout_screen(&mut canvas, &profile, &loadout, [None, None], 1, None);
    assert!(canvas.render_ansi().contains("PRE-RUN LOADOUT"));

    draw_challenges_screen(&mut canvas, &profile);
    assert!(canvas.render_ansi().contains("First Blood"));

    let mut state = GameState::new(loadout, 77, profile.completed_mask);
    let boss_pos = state.player.pos + Vec2::new(0.0, -5.0);
    let pickup_pos = state.player.pos + Vec2::new(-5.0, -1.0);
    spawn_enemy(&mut state, EnemyKind::BossMarrowKing, Some(boss_pos));
    spawn_pickup(&mut state, pickup_pos, PowerupKind::SolarSplit);
    state.player.focus_active = true;
    draw_gameplay(&mut canvas, &state, false);
    assert!(canvas.render_ansi().contains("THE MARROW KING"));

    draw_gameplay(&mut canvas, &state, true);
    assert!(canvas.render_ansi().contains("PAUSED"));

    draw_game_over(&mut canvas, &state, &profile);
    assert!(canvas.render_ansi().contains("OVERRUN BY THE HORDE"));
}

#[test]
fn boss_defeat_unlocks_kingslayer_clears_bullets_and_drops_three_powerups() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 55, 0);
    state.wave = 3;
    state.wave_spawns_remaining = 0;
    state.wave_boss_pending = false;

    let boss_pos = state.player.pos + Vec2::new(0.0, -5.0);
    spawn_enemy(&mut state, EnemyKind::BossMarrowKing, Some(boss_pos));
    state.enemies[0].hp = 0.1;
    state.enemies[0].burn_timer = 1.0;
    state.enemy_bullets.push(EnemyBullet {
        pos: state.player.pos + Vec2::new(-5.0, -1.0),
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
    assert_eq!(state.drop_ledger.total_drops(), 3);
    assert!(state.unlocked_this_run.contains(&ChallengeId::Kingslayer));
}

#[test]
fn chain_lightning_cryo_and_void_siphon_work_as_designed() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 101, 0);
    state.wave_spawns_remaining = 0;
    apply_powerup(&mut state, PowerupKind::ArcHaste);
    apply_powerup(&mut state, PowerupKind::GlacialBounce);
    apply_powerup(&mut state, PowerupKind::VoidSiphon);
    state.player.hp = 2;

    let z1 = state.player.pos + Vec2::new(3.0, 0.0);
    let z2 = state.player.pos + Vec2::new(6.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(z1));
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(z2));
    let hp_second_before = state.enemies[1].hp;

    state.player.fire_cooldown = 0.0;
    for _ in 0..8 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }
    assert!(
        state.enemies.iter().any(|e| e.chill_timer > 0.0) || state.enemies.len() < 2,
        "Blue GlacialWave should chill hit enemies"
    );
    if state.enemies.len() == 2 {
        assert!(
            state.enemies[1].hp < hp_second_before,
            "Yellow ArcHaste should arc chain lightning damage to adjacent zombie"
        );
    }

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
    let z3 = state.player.pos + Vec2::new(8.0, 0.0);
    spawn_enemy(&mut state, EnemyKind::Shambler, Some(z3));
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

#[test]
fn huge_world_map_has_seed_deterministic_landmarks_and_scrolling_camera() {
    use splits::domain::config::{VIEWPORT_HEIGHT, VIEWPORT_WIDTH};
    use splits::domain::types::parse_or_hash_seed;

    const {
        assert!(ARENA_WIDTH >= 200.0 && ARENA_HEIGHT >= 140.0);
    }

    // Numeric seeds parse literally; word seeds hash deterministically; empty seed produces non-zero fallback.
    assert_eq!(parse_or_hash_seed("987654321"), 987_654_321);
    assert_eq!(
        parse_or_hash_seed("NIGHTFALL-42"),
        parse_or_hash_seed("  NIGHTFALL-42  ")
    );
    assert_ne!(
        parse_or_hash_seed("NIGHTFALL-42"),
        parse_or_hash_seed("NIGHTFALL-43")
    );
    assert_ne!(parse_or_hash_seed(""), 0);

    let seed_a = parse_or_hash_seed("CRYPT-ALPHA");
    let seed_b = parse_or_hash_seed("CRYPT-BETA");
    let state_a1 = GameState::new(Loadout::default_for_class(ClassId::Ranger), seed_a, 0);
    let state_a2 = GameState::new(Loadout::default_for_class(ClassId::Ranger), seed_a, 0);
    let state_b = GameState::new(Loadout::default_for_class(ClassId::Ranger), seed_b, 0);

    assert_eq!(state_a1.seed, seed_a);
    assert!(
        state_a1.env_features.len() >= 40,
        "huge map should populate rich landmarks across the world (got {})",
        state_a1.env_features.len()
    );
    let positions_a1: Vec<Vec2> = state_a1.env_features.iter().map(|f| f.pos).collect();
    let positions_a2: Vec<Vec2> = state_a2.env_features.iter().map(|f| f.pos).collect();
    let positions_b: Vec<Vec2> = state_b.env_features.iter().map(|f| f.pos).collect();
    assert_eq!(
        positions_a1, positions_a2,
        "same seed must yield identical map"
    );
    assert_ne!(
        positions_a1, positions_b,
        "different seeds must scatter landmarks differently"
    );

    // Landmarks span well beyond a single 34x22 viewport.
    let min_x = positions_a1
        .iter()
        .map(|p| p.x)
        .fold(f32::INFINITY, f32::min);
    let max_x = positions_a1
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_y = positions_a1
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    let max_y = positions_a1
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(max_x - min_x > ARENA_WIDTH * 0.65);
    assert!(max_y - min_y > ARENA_HEIGHT * 0.65);

    // Camera clamps cleanly at world edges and tracks player smoothly across the center.
    let mut cam_state = state_a1;
    let center_cam = cam_state.camera_origin();
    assert!((center_cam.x - (cam_state.player.pos.x - VIEWPORT_WIDTH * 0.5)).abs() < 1e-4);
    assert!((center_cam.y - (cam_state.player.pos.y - VIEWPORT_HEIGHT * 0.5)).abs() < 1e-4);

    cam_state.player.pos = Vec2::new(1.0, 1.0);
    assert_eq!(cam_state.camera_origin(), Vec2::ZERO);

    cam_state.player.pos = Vec2::new(ARENA_WIDTH - 1.0, ARENA_HEIGHT - 1.0);
    let far_cam = cam_state.camera_origin();
    assert!((far_cam.x - (ARENA_WIDTH - VIEWPORT_WIDTH)).abs() < 1e-4);
    assert!((far_cam.y - (ARENA_HEIGHT - VIEWPORT_HEIGHT)).abs() < 1e-4);
}

#[test]
fn damage_scales_monotonically_with_elapsed_time_for_player_and_zombies() {
    use splits::domain::config::{
        enemy_damage_for_time, enemy_hp_time_multiplier, time_damage_multiplier,
    };

    assert!((time_damage_multiplier(0.0) - 1.0).abs() < 1e-6);
    assert!((time_damage_multiplier(-10.0) - 1.0).abs() < 1e-6);
    assert!((time_damage_multiplier(f32::NAN) - 1.0).abs() < 1e-6);
    assert!(time_damage_multiplier(60.0) > time_damage_multiplier(0.0) + 0.35);
    assert!(time_damage_multiplier(180.0) > time_damage_multiplier(60.0));
    assert!(enemy_hp_time_multiplier(180.0) > enemy_hp_time_multiplier(0.0));

    assert_eq!(enemy_damage_for_time(0.0), 1);
    assert_eq!(enemy_damage_for_time(119.0), 1);
    assert_eq!(enemy_damage_for_time(120.0), 2);
    assert_eq!(enemy_damage_for_time(180.0), 3);
    assert_eq!(enemy_damage_for_time(240.0), 4);
    // Past 4:00 damage escalates rapidly!
    assert!(enemy_damage_for_time(300.0) >= 6);
    assert!(enemy_damage_for_time(360.0) >= 9);
    assert!(enemy_damage_for_time(420.0) > enemy_damage_for_time(360.0));
    assert!(
        time_damage_multiplier(300.0) - time_damage_multiplier(240.0)
            > time_damage_multiplier(120.0) - time_damage_multiplier(60.0),
        "player damage should accelerate faster in late game"
    );

    // Player bullet damage at t=180s is strictly higher than at t=0s.
    let mut early = GameState::new(Loadout::default_for_class(ClassId::Ranger), 777, 0);
    early.wave_spawns_remaining = 0;
    let e_pos = early.player.pos + Vec2::new(6.0, 0.0);
    spawn_enemy(&mut early, EnemyKind::Shambler, Some(e_pos));
    early.player.fire_cooldown = 0.0;
    engine::step(&mut early, FIXED_DT, MoveInput::default());
    let early_bullet_dmg = early.player_bullets[0].damage;

    let mut late = GameState::new(Loadout::default_for_class(ClassId::Ranger), 777, 0);
    late.wave_spawns_remaining = 0;
    late.elapsed = 180.0;
    let l_pos = late.player.pos + Vec2::new(6.0, 0.0);
    spawn_enemy(&mut late, EnemyKind::Shambler, Some(l_pos));
    let late_zombie_hp = late.enemies[0].hp;
    late.player.fire_cooldown = 0.0;
    engine::step(&mut late, FIXED_DT, MoveInput::default());
    let late_bullet_dmg = late.player_bullets[0].damage;

    assert!(
        late_bullet_dmg > early_bullet_dmg * 2.0,
        "player bullet damage should scale strongly with time ({early_bullet_dmg} -> {late_bullet_dmg})"
    );
    assert!(
        late_zombie_hp > early.enemies[0].max_hp * 1.5,
        "zombie HP should also scale over time"
    );

    // Incoming zombie bullet deals 2 HP at t=130s (instead of 1 HP at t=0s).
    let mut hurt = GameState::new(Loadout::default_for_class(ClassId::Breacher), 12, 0);
    hurt.wave_spawns_remaining = 0;
    hurt.elapsed = 130.0;
    hurt.player.hp = 6;
    hurt.enemy_bullets.push(EnemyBullet {
        pos: hurt.player.pos,
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 2.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    engine::step(&mut hurt, FIXED_DT, MoveInput::default());
    assert_eq!(hurt.player.hp, 4, "hit at 2:10 should deal 2 HP damage");
}

#[test]
fn mid_run_save_slots_roundtrip_full_state_and_reject_corrupt_or_invalid_slots() {
    use splits::domain::save_slot::{
        delete_run_slot, list_save_slots, load_run_slot, parse_run, save_run_slot, serialize_run,
        RunSaveError,
    };

    let dir = unique_temp_path("saves_dir");
    let profile_path = dir.join("profile.sav");
    assert!(fs::create_dir_all(&dir).is_ok());

    let mut loadout = Loadout::default_for_class(ClassId::Arcanist);
    loadout.starting_biome = BiomeKind::CrystalOssuary;
    loadout.overdrive = true;
    let mut state = GameState::new(loadout, 0xDEAD_BEEF_1234, 0b10101);
    state.wave = 4;
    state.elapsed = 187.5;
    state.player.pos = Vec2::new(42.25, 118.75);
    state.player.hp = 3;
    state.summary.score = 12_345;
    state.summary.kills = 48;
    apply_powerup(&mut state, PowerupKind::SolarSplit);
    apply_powerup(&mut state, PowerupKind::AstralOrbit);
    let enemy_pos = state.player.pos + Vec2::new(5.5, -2.0);
    spawn_enemy(&mut state, EnemyKind::Screamer, Some(enemy_pos));
    let pickup_pos = state.player.pos + Vec2::new(-3.0, 2.0);
    spawn_pickup(&mut state, pickup_pos, PowerupKind::VenomPierce);

    // Save to slot 2 and verify slot listing + exact deterministic replay after load!
    assert!(save_run_slot(&profile_path, 2, &state).is_ok());
    let listing = list_save_slots(&profile_path);
    assert!(listing[0].is_none());
    assert!(listing[2].is_none());
    let meta = listing[1].as_ref();
    assert!(meta.is_some());
    if let Some(m) = meta {
        assert_eq!(m.slot, 2);
        assert_eq!(m.seed, 0xDEAD_BEEF_1234);
        assert_eq!(m.wave, 4);
        assert_eq!(m.score, 12_345);
        assert_eq!(m.biome, BiomeKind::CrystalOssuary);
        assert_eq!(m.hp, 3);
    }

    let loaded_res = load_run_slot(&profile_path, 2);
    assert!(loaded_res.is_ok());
    if let Ok(mut loaded) = loaded_res {
        assert_eq!(loaded.seed, state.seed);
        assert_eq!(loaded.wave, state.wave);
        assert!((loaded.elapsed - state.elapsed).abs() < 1e-4);
        assert!((loaded.player.pos.x - state.player.pos.x).abs() < 1e-4);
        assert!((loaded.player.pos.y - state.player.pos.y).abs() < 1e-4);
        assert_eq!(loaded.enemies.len(), state.enemies.len());
        assert_eq!(loaded.pickups.len(), state.pickups.len());
        assert_eq!(loaded.env_features.len(), state.env_features.len());
        assert_eq!(loaded.drop_ledger, state.drop_ledger);

        // Stepping both original and loaded states produces identical deterministic simulation!
        let mut original = state.clone();
        for _ in 0..30 {
            let input = MoveInput {
                move_x: 0.6,
                move_y: -0.8,
                focus: false,
            };
            engine::step(&mut original, FIXED_DT, input);
            engine::step(&mut loaded, FIXED_DT, input);
        }
        assert_eq!(original.summary, loaded.summary);
        assert!((original.player.pos.x - loaded.player.pos.x).abs() < 1e-3);
        assert!((original.player.pos.y - loaded.player.pos.y).abs() < 1e-3);
    }

    // Slot boundary validation & delete.
    assert!(matches!(
        save_run_slot(&profile_path, 0, &state),
        Err(RunSaveError::InvalidSlot(0))
    ));
    assert!(matches!(
        load_run_slot(&profile_path, 4),
        Err(RunSaveError::InvalidSlot(4))
    ));
    assert!(delete_run_slot(&profile_path, 2).is_ok());
    assert!(list_save_slots(&profile_path)[1].is_none());

    // Malformed save text is cleanly rejected.
    let serialized = serialize_run(&state);
    assert!(parse_run(&serialized).is_ok());
    assert!(parse_run("").is_err());
    assert!(parse_run("version=999\nseed=1\n").is_err());
    assert!(parse_run("version=1\nplayer_x=NaN\n").is_err());
    assert!(parse_run("version=1\nelapsed=-5.0\n").is_err());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn virtual_camera_is_right_side_up_and_aligns_with_mouse_viewport() {
    use macroquad::prelude::{vec3, Camera};
    use splits::gui::game_app::{build_virtual_camera, compute_viewport_for};

    // Regression test for upside-down game window bug:
    // macroquad's Camera2D::matrix() applies invert_y = -1.0 when rendering to screen,
    // so virtual y=0 MUST map to positive OpenGL NDC y (+1.0 at 16:9, top of window)
    // and virtual y=720 MUST map to negative OpenGL NDC y (-1.0 at 16:9, bottom of window).
    for (sw, sh) in [
        (1280.0_f32, 720.0_f32),
        (1920.0, 1080.0),
        (2560.0, 1080.0),
        (1024.0, 768.0),
    ] {
        let cam = build_virtual_camera(sw, sh);
        let mat = cam.matrix();

        let top_left = mat.transform_point3(vec3(0.0, 0.0, 0.0));
        let bottom_right = mat.transform_point3(vec3(1280.0, 720.0, 0.0));
        let center = mat.transform_point3(vec3(640.0, 360.0, 0.0));

        assert!(
            top_left.y > 0.0 && bottom_right.y < 0.0,
            "camera flipped upside down for {sw}x{sh}: top_left={top_left:?}, bottom_right={bottom_right:?}"
        );
        assert!(
            top_left.x < 0.0 && bottom_right.x > 0.0,
            "camera flipped horizontally for {sw}x{sh}: top_left={top_left:?}, bottom_right={bottom_right:?}"
        );
        assert!(center.x.abs() < 1e-4 && center.y.abs() < 1e-4);

        // Verify exact pixel alignment between rendered NDC and mouse viewport math!
        let (scale, off_x, off_y) = compute_viewport_for(sw, sh);
        let rendered_top_px = (0.5 - top_left.y * 0.5) * sh;
        let rendered_left_px = (top_left.x * 0.5 + 0.5) * sw;
        let rendered_bottom_px = (0.5 - bottom_right.y * 0.5) * sh;
        let rendered_right_px = (bottom_right.x * 0.5 + 0.5) * sw;

        assert!((rendered_left_px - off_x).abs() < 1e-3);
        assert!((rendered_top_px - off_y).abs() < 1e-3);
        assert!((rendered_right_px - (off_x + 1280.0 * scale)).abs() < 1e-3);
        assert!((rendered_bottom_px - (off_y + 720.0 * scale)).abs() < 1e-3);
    }
}

#[test]
fn powerup_cards_generate_three_unique_illustrated_cards_and_draft_applies_chosen_power() {
    use splits::domain::engine::choose_powerup_card;

    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 321, 0);
    state.wave_spawns_remaining = 0;
    state.card_draft_enabled = true;

    let pos = state.player.pos;
    spawn_pickup(&mut state, pos, PowerupKind::BloodScythe);
    engine::step(&mut state, FIXED_DT, MoveInput::default());

    let cards = state.pending_cards.clone();
    assert!(
        cards.is_some(),
        "pickup in card-draft mode should open 3 cards"
    );
    if let Some(c) = cards {
        assert_eq!(c[0].kind, PowerupKind::BloodScythe);
        assert_ne!(c[0].kind, c[1].kind);
        assert_ne!(c[1].kind, c[2].kind);
        assert_ne!(c[0].kind, c[2].kind);
        for card in &c {
            assert!(!card.title.is_empty());
            assert!(!card.power_line.is_empty());
            assert!(!card.light_line.is_empty());
        }
    }

    // Simulation pauses cleanly while cards are open.
    let t_before = state.elapsed;
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.elapsed, t_before);

    // Choosing card 0 equips BloodScythe and resumes simulation.
    let picked = choose_powerup_card(&mut state, 0);
    assert!(picked.is_some());
    assert!(state.pending_cards.is_none());
    assert_eq!(state.player.stack(PowerupKind::BloodScythe), 1);
    assert!(state.player.blade_count() >= 2);
}

#[test]
fn rare_light_relics_expand_circle_and_brighten_entire_map_and_block_starter_cheats() {
    use splits::domain::config::powerup_spec;
    use splits::domain::types::PowerupRarity;

    assert_eq!(
        powerup_spec(PowerupKind::SolarCrown).rarity,
        PowerupRarity::VeryRare
    );
    assert_eq!(
        powerup_spec(PowerupKind::Dawnbreaker).rarity,
        PowerupRarity::MythicLight
    );
    assert!(powerup_spec(PowerupKind::SolarCrown).drop_weight <= 3);
    assert!(powerup_spec(PowerupKind::Dawnbreaker).drop_weight <= 2);

    // Very rare light relics cannot be smuggled into starter loadout slots!
    let mut profile = Profile::default();
    profile.complete(ChallengeId::Hoarder);
    let mut cheat = Loadout::default_for_class(ClassId::Ranger);
    cheat.starter_powerups = vec![PowerupKind::Dawnbreaker];
    assert_eq!(
        profile.validate_loadout(&cheat),
        Err(LoadoutError::InvalidStarterPowerup(
            PowerupKind::Dawnbreaker
        ))
    );

    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 909, 0);
    let r0 = state.player.light_radius;
    let ns0 = state.player.night_sight;
    let (far_dark_before, _) =
        light_at(&state, &collect_light_sources(&state), Vec2::new(2.0, 2.0));

    apply_powerup(&mut state, PowerupKind::SolarCrown);
    assert!(
        state.player.light_radius >= r0 + 3.0,
        "SolarCrown should massively expand the player's light circle"
    );

    apply_powerup(&mut state, PowerupKind::Dawnbreaker);
    assert!(
        state.player.night_sight >= ns0 + 0.13,
        "Dawnbreaker should permanently brighten the entire map"
    );
    let (far_dark_after, _) = light_at(&state, &collect_light_sources(&state), Vec2::new(2.0, 2.0));
    assert!(
        far_dark_after > far_dark_before + 0.12,
        "distant corner of 240x160 map should be visibly brighter after Dawnbreaker"
    );
}

#[test]
fn blood_blades_and_fire_pools_slice_burn_and_emit_dynamic_light() {
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 505, 0);
    state.wave_spawns_remaining = 0;
    apply_powerup(&mut state, PowerupKind::BloodScythe);
    apply_powerup(&mut state, PowerupKind::SawVolley);
    apply_powerup(&mut state, PowerupKind::HellfireNapalm);
    apply_powerup(&mut state, PowerupKind::EmberNova);

    // Trigger SawVolley & EmberNova immediately and place a zombie right in blade sweep.
    state.player.saw_volley_timer = 0.01;
    state.player.ember_nova_timer = 0.01;
    let blade_pos = state.player.blade_positions()[0];
    spawn_enemy(&mut state, EnemyKind::Bloater, Some(blade_pos));

    for _ in 0..8 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }

    assert!(
        !state.blood_decals.is_empty(),
        "blades should leave crimson blood decals on the floor"
    );
    assert!(
        state.player_bullets.iter().any(|b| b.is_blade),
        "SawVolley should launch spinning blade projectiles"
    );
    assert!(
        !state.fire_patches.is_empty(),
        "EmberNova / HellfireNapalm should ignite roaring ground fire patches"
    );
    // Fire patches and spinning blades emit dynamic light!
    let lights = collect_light_sources(&state);
    assert!(lights.len() >= 4);
}

#[test]
fn exponential_waves_easy_start_and_three_progressive_boss_types() {
    use splits::domain::config::{boss_for_wave, wave_hp_multiplier, wave_spawn_count};

    // Wave 1 starts with tougher early zombies (>= 1.0x HP, >= 20 Shamblers) and no early bosses!
    assert!(wave_spawn_count(1, false) >= 20);
    assert!(wave_hp_multiplier(1) >= 1.0);
    assert_eq!(boss_for_wave(1), None);
    assert_eq!(boss_for_wave(2), None);
    assert_eq!(boss_for_wave(3), None);

    // Fewer bosses in early rounds: progressive boss introduction across Waves 4, 7, 10, 12+.
    assert_eq!(boss_for_wave(4), Some(EnemyKind::BossMarrowKing));
    assert_eq!(boss_for_wave(5), None);
    assert_eq!(boss_for_wave(6), None);
    assert_eq!(boss_for_wave(7), Some(EnemyKind::BossPyreJuggernaut));
    assert_eq!(boss_for_wave(8), None);
    assert_eq!(boss_for_wave(9), None);
    assert_eq!(boss_for_wave(10), Some(EnemyKind::BossPlagueArchon));
    assert!(boss_for_wave(12).is_some());

    // Exponential escalation of wave spawn counts and HP!
    assert!(wave_spawn_count(6, false) > wave_spawn_count(3, false) * 2);
    assert!(wave_hp_multiplier(7) > wave_hp_multiplier(3) * 2.0);

    // Verify all 3 bosses spawn and fight cleanly without panics!
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 808, 0);
    state.wave_spawns_remaining = 0;
    let p = state.player.pos;
    spawn_enemy(
        &mut state,
        EnemyKind::BossPyreJuggernaut,
        Some(p + Vec2::new(6.0, 0.0)),
    );
    spawn_enemy(
        &mut state,
        EnemyKind::BossPlagueArchon,
        Some(p + Vec2::new(-6.0, 0.0)),
    );
    for e in &mut state.enemies {
        e.fire_timer = 0.01;
    }
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert!(!state.enemy_bullets.is_empty());
    assert!(state.active_boss().is_some());
}

#[test]
fn tracking_movement_and_firearm_powerups_and_cards_work_as_designed() {
    use splits::domain::engine::trigger_blink_dash;

    let new_ten = [
        PowerupKind::SeekerSwarm,
        PowerupKind::TargetLock,
        PowerupKind::EchoDrones,
        PowerupKind::PhantomStride,
        PowerupKind::BlinkDash,
        PowerupKind::SlipstreamWake,
        PowerupKind::HollowPoint,
        PowerupKind::GatlingBarrel,
        PowerupKind::BuckshotChoke,
        PowerupKind::RailSlug,
    ];

    // 1. Every new powerup roundtrips its key and builds an illustrated PowerupCard cleanly.
    let mut card_state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 616, 0);
    for kind in new_ten {
        assert_eq!(PowerupKind::from_key(kind.key()), Some(kind));
        let card = card_state.build_powerup_card(kind, 1.15);
        assert_eq!(card.kind, kind);
        assert!(!card.title.is_empty());
        assert!(!card.power_line.is_empty());
        assert!(!card.light_line.is_empty());
        assert!(!card.bonus_tag.is_empty());
    }

    // 2. Movement powers: PhantomStride + SlipstreamWake boost speed & leave blazing fire wake,
    //    while BlinkDash teleports with i-frames, clears enemy bullets, and respects cooldown!
    let mut base = GameState::new(Loadout::default_for_class(ClassId::Ranger), 701, 0);
    let mut fast = GameState::new(Loadout::default_for_class(ClassId::Ranger), 701, 0);
    base.wave_spawns_remaining = 0;
    fast.wave_spawns_remaining = 0;
    apply_powerup(&mut fast, PowerupKind::PhantomStride);
    apply_powerup(&mut fast, PowerupKind::SlipstreamWake);
    apply_powerup(&mut fast, PowerupKind::BlinkDash);
    fast.player.wake_timer = 0.01;

    let run_right = MoveInput {
        move_x: 1.0,
        move_y: 0.0,
        focus: false,
    };
    for _ in 0..10 {
        engine::step(&mut base, FIXED_DT, run_right);
        engine::step(&mut fast, FIXED_DT, run_right);
    }
    assert!(
        fast.player.pos.x > base.player.pos.x + 1.0,
        "PhantomStride + SlipstreamWake must move noticeably faster"
    );
    assert!(
        !fast.fire_patches.is_empty(),
        "SlipstreamWake must ignite fire patches behind a running player"
    );

    // Blink Dash teleports forward, clears bullets at arrival, grants i-frames, and prevents spam.
    let before_blink = fast.player.pos;
    fast.enemy_bullets.push(EnemyBullet {
        pos: before_blink + Vec2::new(7.0, 0.0),
        vel: Vec2::ZERO,
        radius: 0.3,
        lifetime: 3.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    assert!(trigger_blink_dash(&mut fast));
    assert!(fast.player.pos.x > before_blink.x + 5.0);
    assert!(fast.player.invuln_timer >= 0.40);
    assert!(fast.player.dash_cooldown > 1.0);
    assert!(
        fast.enemy_bullets.is_empty(),
        "BlinkDash shockwave must clear enemy bullets at arrival"
    );
    assert!(
        !trigger_blink_dash(&mut fast),
        "BlinkDash must not double-trigger during cooldown"
    );

    // 3. Tracking & Firearm powers: TargetLock laser, SeekerSwarm missiles, EchoDrones,
    //    HollowPoint, GatlingBarrel, BuckshotChoke (3rd shot), and RailSlug!
    let mut combat = GameState::new(Loadout::default_for_class(ClassId::Ranger), 702, 0);
    combat.wave_spawns_remaining = 0;
    for kind in [
        PowerupKind::TargetLock,
        PowerupKind::SeekerSwarm,
        PowerupKind::EchoDrones,
        PowerupKind::HollowPoint,
        PowerupKind::GatlingBarrel,
        PowerupKind::BuckshotChoke,
        PowerupKind::RailSlug,
    ] {
        apply_powerup(&mut combat, kind);
    }
    combat.player.seeker_timer = 0.01;
    combat.player.rail_timer = 0.01;
    combat.player.shot_counter = 2; // Next volley is #3 -> triggers BuckshotChoke!
    combat.player.fire_cooldown = 0.0;
    let target_pos = combat.player.pos + Vec2::new(10.0, 0.0);
    spawn_enemy(&mut combat, EnemyKind::BossMarrowKing, Some(target_pos));

    let boss_hp_before = combat.enemies[0].hp;
    let mut saw_missile = false;
    let mut saw_rail = false;
    let mut saw_buckshot = false;
    let mut saw_homing = false;
    for _ in 0..16 {
        engine::step(&mut combat, FIXED_DT, MoveInput::default());
        saw_missile |= combat.player_bullets.iter().any(|b| b.is_missile);
        saw_rail |= combat.player_bullets.iter().any(|b| b.is_rail);
        saw_buckshot |= combat
            .player_bullets
            .iter()
            .any(|b| b.weapon == WeaponId::Scattergun);
        saw_homing |= combat.player_bullets.iter().any(|b| b.homing > 3.0);
    }

    assert!(
        combat.player.locked_target_pos.is_some(),
        "TargetLock must paint nearest zombie with laser lock"
    );
    assert_eq!(
        combat.drones.len(),
        1,
        "EchoDrones must deploy autonomous drone"
    );
    assert!(saw_missile, "SeekerSwarm must launch homing micro-missiles");
    assert!(
        saw_rail,
        "RailSlug must fire hypersonic high-pierce rail slugs"
    );
    assert!(
        saw_buckshot,
        "BuckshotChoke must erupt a shotgun volley on every 3rd shot"
    );
    assert!(saw_homing, "TargetLock must grant strong bullet homing");
    assert!(
        combat.enemies[0].hp < boss_hp_before - 100.0,
        "combined firearms & tracking weapons should deal heavy damage to boss"
    );
}

#[test]
fn procedural_bosses_mix_ten_templates_based_on_ledger_and_terrain_with_unique_names() {
    use splits::domain::boss_gen::{generate_procedural_boss, BossTemplate};
    use splits::domain::engine::spawn_procedural_boss;
    use splits::domain::profile::DropLedger;
    use splits::domain::types::Rng;
    use std::collections::HashSet;

    assert_eq!(BossTemplate::ALL.len(), 10);

    // 1. Wave 3 mixes 2 distinct templates; Wave 7 mixes 3 distinct templates!
    let mut fire_ledger = DropLedger::default();
    for _ in 0..25 {
        fire_ledger.record_drop(PowerupKind::HellfireNapalm);
    }
    let mut blade_ledger = DropLedger::default();
    for _ in 0..25 {
        blade_ledger.record_drop(PowerupKind::BloodScythe);
    }

    let mut rng_w3 = Rng::new(12345);
    let b_w3 = generate_procedural_boss(&mut rng_w3, BiomeKind::AshenBog, &fire_ledger, 3);
    assert_eq!(b_w3.templates.len(), 2);
    assert_ne!(b_w3.templates[0], b_w3.templates[1]);
    assert!(b_w3.ledger_trait.contains("FLAME-TEMPERED"));
    assert!(b_w3.subtitle.contains("CINDER") || b_w3.subtitle.contains("TAR"));

    let mut rng_w7 = Rng::new(12345);
    let b_w7 = generate_procedural_boss(&mut rng_w7, BiomeKind::CrystalOssuary, &blade_ledger, 7);
    assert_eq!(b_w7.templates.len(), 3);
    let uniq: HashSet<BossTemplate> = b_w7.templates.iter().copied().collect();
    assert_eq!(uniq.len(), 3);
    assert!(b_w7.ledger_trait.contains("BLADE-SCARRED"));
    assert!(b_w7.subtitle.contains("SPIRE") || b_w7.subtitle.contains("OSSUARY"));

    // 2. Across varied seeds & biomes, generator produces diverse procedural names & all 10 templates appear!
    let mut seen_names = HashSet::new();
    let mut seen_templates = HashSet::new();
    for i in 0..60u64 {
        let biome = BiomeKind::ALL[(i as usize) % BiomeKind::ALL.len()];
        let mut r = Rng::new(1000 + i * 7919);
        let prof = generate_procedural_boss(&mut r, biome, &fire_ledger, 7);
        seen_names.insert(prof.name.clone());
        for &t in &prof.templates {
            seen_templates.insert(t);
        }
    }
    assert!(
        seen_names.len() >= 25,
        "expected rich procedural name variety, got {}",
        seen_names.len()
    );
    assert_eq!(
        seen_templates.len(),
        10,
        "all 10 boss templates should be reachable across procedural combinations"
    );

    // 3. Execute EVERY ONE of the 10 BossTemplates live in engine::step cleanly!
    for &tpl in &BossTemplate::ALL {
        let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 999, 0);
        state.wave = 7;
        state.wave_spawns_remaining = 0;
        let bpos = state.player.pos + Vec2::new(8.0, 0.0);
        let mut prof = spawn_procedural_boss(&mut state, Some(bpos));
        prof.templates = vec![tpl];
        state.enemies[0].boss_profile = Some(prof);
        state.enemies[0].fire_timer = 0.01;
        engine::step(&mut state, FIXED_DT, MoveInput::default());
        assert!(
            !state.enemy_bullets.is_empty(),
            "BossTemplate::{tpl:?} must fire enemy bullets"
        );
        assert!(
            state.enemies[0].pos.x.is_finite() && state.enemies[0].pos.y.is_finite(),
            "BossTemplate::{tpl:?} must stay at valid finite coordinates"
        );
    }
}

#[test]
fn high_score_early_hit_multiplier_timer_and_reset_on_hit_behave_accurately() {
    use splits::domain::engine::register_multiplier_hit;
    use splits::domain::save_slot::{parse_run, serialize_run};

    // 1. Early-hit escalation: hitting while timer is near full boosts multiplier MUCH more than late!
    let mut early_state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 404, 0);
    let mut late_state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 404, 0);
    early_state.score_mult = 1.5;
    late_state.score_mult = 1.5;
    early_state.mult_timer = early_state.mult_timer_max * 0.95;
    late_state.mult_timer = late_state.mult_timer_max * 0.10;

    let early_delta = register_multiplier_hit(&mut early_state, 0.50);
    let late_delta = register_multiplier_hit(&mut late_state, 0.50);
    assert!(
        early_delta > late_delta * 3.0,
        "hitting early ({early_delta:.3}) must scale dramatically higher than hitting late ({late_delta:.3})"
    );
    assert!(early_state.score_mult > late_state.score_mult);
    assert_eq!(early_state.mult_timer, early_state.mult_timer_max);

    // 2. Live High Score counter stays at floor until beaten, then rises live!
    early_state.high_score_floor = 500;
    early_state.summary.score = 120;
    assert_eq!(early_state.displayed_high_score(), 500);
    early_state.summary.score = 840;
    assert_eq!(early_state.displayed_high_score(), 840);

    // 3. Save/load preserves score_mult and mult_timer!
    let snap = serialize_run(&early_state);
    let loaded = match parse_run(&snap) {
        Ok(s) => s,
        Err(err) => panic!("expected valid snapshot, got {err}"),
    };
    assert!((loaded.score_mult - early_state.score_mult).abs() < 0.01);
    assert!((loaded.mult_timer - early_state.mult_timer).abs() < 0.01);

    // 4. Getting hit IMMEDIATELY resets multiplier & timer to 1.0x / 0.0s!
    early_state.wave_spawns_remaining = 0;
    early_state.player.invuln_timer = 0.0;
    assert!(early_state.score_mult > 2.5);
    early_state.enemy_bullets.push(EnemyBullet {
        pos: early_state.player.pos,
        vel: Vec2::ZERO,
        radius: 0.35,
        lifetime: 2.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    engine::step(&mut early_state, FIXED_DT, MoveInput::default());
    assert_eq!(
        early_state.score_mult, 1.0,
        "taking a hit must immediately reset score_mult to 1.0"
    );
    assert_eq!(early_state.mult_timer, 0.0);
    assert_eq!(early_state.combo, 1);

    // 5. Letting the timer expire cleanly resets score_mult to 1.0!
    late_state.wave_spawns_remaining = 0;
    late_state.mult_timer = 0.05;
    for _ in 0..5 {
        engine::step(&mut late_state, FIXED_DT, MoveInput::default());
    }
    assert_eq!(late_state.score_mult, 1.0);
    assert_eq!(late_state.mult_timer, 0.0);
}

#[test]
fn rainbow_catalog_has_252_unique_powerups_36_per_color_including_42_defense_cards() {
    use splits::domain::catalog::{
        catalog_powerup, roll_catalog_powerup_for_color, CATALOG_COUNT, POWERUPS_PER_COLOR,
    };
    use splits::domain::types::{RainbowColor, Rng};
    use std::collections::HashSet;

    assert_eq!(CATALOG_COUNT, 252);
    assert_eq!(POWERUPS_PER_COLOR, 36);

    let mut names = HashSet::new();
    let mut color_counts = [0usize; 7];
    let mut defense_per_color = [0usize; 7];
    for id in 0..(CATALOG_COUNT as u16) {
        let cp = catalog_powerup(id);
        assert_eq!(cp.id, id);
        assert!(!cp.name.is_empty());
        assert!(!cp.power_line.is_empty());
        assert!(!cp.light_line.is_empty());
        assert!(
            names.insert(cp.name.clone()),
            "duplicate catalog powerup name: {}",
            cp.name
        );
        color_counts[cp.color.index()] += 1;
        if cp.archetype.is_defense()
            || cp.mods.bonus_max_hp > 0
            || cp.mods.bonus_max_shield > 0
            || cp.mods.shield_regen_rate > 0.0
            || cp.mods.hp_regen_rate > 0.0
        {
            defense_per_color[cp.color.index()] += 1;
        }
    }
    assert_eq!(names.len(), 252);
    for (idx, &cnt) in color_counts.iter().enumerate() {
        assert_eq!(
            cnt, 36,
            "color index {idx} must have exactly 36 distinct powerups"
        );
        assert!(
            defense_per_color[idx] >= 6,
            "color index {idx} must include at least 6 Health/Shield cards (got {})",
            defense_per_color[idx]
        );
    }

    // Rolling for a specific color always returns a powerup of that exact color!
    let mut rng = Rng::new(777);
    for &color in &RainbowColor::ALL {
        let mut seen = HashSet::new();
        for _ in 0..100 {
            let rolled = roll_catalog_powerup_for_color(&mut rng, color);
            assert_eq!(rolled.color, color);
            seen.insert(rolled.id);
        }
        assert!(
            seen.len() >= 18,
            "rolling {color:?} should sample richly across its 36 cards"
        );
    }
}

#[test]
fn one_powerup_per_color_per_round_auto_shows_card_and_repeat_color_boosts_multiplier() {
    use splits::domain::engine::collect_pickup_one_per_color;
    use splits::domain::save_slot::{parse_run, serialize_run};
    use splits::domain::types::RainbowColor;

    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 707, 0);
    state.one_per_color_mode = true;
    state.wave_spawns_remaining = 0;

    // 1. First Red drop claims Red slot, applies powerup, and auto-shows illustrated card!
    collect_pickup_one_per_color(&mut state, PowerupKind::CrimsonPower, 1.2);
    let claimed_red = state.claimed_color_powerups[RainbowColor::Red.index()];
    assert!(
        claimed_red.is_some(),
        "first Red drop must claim the Red color slot"
    );
    let first_popup = match &state.active_card_popup {
        Some(p) => p.clone(),
        None => panic!("collecting a powerup must auto-show active_card_popup"),
    };
    assert!(!first_popup.is_mult_boost);
    assert_eq!(first_popup.color, Some(RainbowColor::Red));
    assert!(!first_popup.card.title.is_empty());

    let stacks_after_first: u32 = state.player.powerups.iter().map(|&s| u32::from(s)).sum();
    assert_eq!(stacks_after_first, 1);

    // 2. Second Red drop (even a different Red archetype like BloodScythe) does NOT grant a 2nd powerup,
    //    instead increases the live Score Multiplier & shows the Multiplier Resonance Card!
    let mult_before = state.score_mult;
    collect_pickup_one_per_color(&mut state, PowerupKind::BloodScythe, 1.15);
    assert_eq!(
        state.claimed_color_powerups[RainbowColor::Red.index()],
        claimed_red,
        "Red color slot must stay locked to the first claimed Red powerup"
    );
    let stacks_after_repeat: u32 = state.player.powerups.iter().map(|&s| u32::from(s)).sum();
    assert_eq!(
        stacks_after_repeat, stacks_after_first,
        "repeat color pickup must NOT grant a second powerup"
    );
    assert!(
        state.score_mult > mult_before + 0.3,
        "repeat color pickup must increase live score multiplier (before={mult_before}, after={})",
        state.score_mult
    );
    let boost_popup = match &state.active_card_popup {
        Some(p) => p.clone(),
        None => panic!("repeat color pickup must show multiplier resonance card"),
    };
    assert!(boost_popup.is_mult_boost);
    assert!(boost_popup.mult_delta > 0.3);

    // 3. Picking up a different color (Blue) claims Blue cleanly without interfering with Red!
    collect_pickup_one_per_color(&mut state, PowerupKind::GlacialBounce, 1.0);
    assert!(state.claimed_color_powerups[RainbowColor::Blue.index()].is_some());
    assert_eq!(
        state
            .claimed_color_powerups
            .iter()
            .filter(|o| o.is_some())
            .count(),
        2
    );

    // 4. PrismMedkit heals & shows popup without locking any rainbow color slot!
    state.player.hp = state.player.max_hp - 1;
    collect_pickup_one_per_color(&mut state, PowerupKind::PrismMedkit, 1.0);
    assert_eq!(state.player.hp, state.player.max_hp);
    assert_eq!(
        state
            .claimed_color_powerups
            .iter()
            .filter(|o| o.is_some())
            .count(),
        2
    );

    // 5. Save/load roundtrips claimed_color_powerups and catalog stat bonuses!
    let snap = serialize_run(&state);
    let loaded = match parse_run(&snap) {
        Ok(s) => s,
        Err(err) => panic!("expected valid save snapshot, got {err}"),
    };
    assert_eq!(loaded.claimed_color_powerups, state.claimed_color_powerups);

    // 6. Auto-showing card popup decays cleanly on its own without pausing gameplay!
    for _ in 0..300 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }
    assert!(
        state.active_card_popup.is_none(),
        "active_card_popup should fade out cleanly after its duration"
    );
}

#[test]
fn dungeon_obstacles_block_movement_and_enemy_bullets_and_ricochet_player_shots() {
    use splits::domain::state::{DungeonObstacle, ObstacleKind, PlayerBullet};

    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 909, 0);
    state.wave_spawns_remaining = 5;
    state.spawn_timer = 99.0;

    // 1. Procedural dungeon rooms populate abundant solid obstacles + torches while keeping center clear!
    assert!(
        state.obstacles.len() >= 20,
        "expected abundant dungeon room obstacles, got {}",
        state.obstacles.len()
    );
    let center = Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5);
    assert!(
        state
            .obstacles
            .iter()
            .all(|o| o.pos.dist_sq(center) >= 12.0 * 12.0),
        "starting chamber center must remain clear of obstacles"
    );
    assert!(
        state.obstacles.iter().any(|o| o.has_torch),
        "dungeon should include torch-lit columns/walls"
    );
    let lights = collect_light_sources(&state);
    assert!(
        lights.len() >= 5,
        "player lantern + 4 framing dungeon torch columns must emit dynamic light"
    );

    // 2. Place a test stone pillar right in front of the player to verify solid collision,
    //    enemy bullet cover, and player bullet ricochet!
    let pillar = DungeonObstacle {
        kind: ObstacleKind::StonePillar,
        pos: center + Vec2::new(4.0, 0.0),
        half_w: 1.35,
        half_h: 1.35,
        has_torch: false,
        vine_variant: 0,
    };
    state.obstacles = vec![pillar];
    state.player.pos = center;

    // Walk right directly into the pillar: player must stop outside the pillar's left edge!
    let walk_right = MoveInput {
        move_x: 1.0,
        move_y: 0.0,
        focus: false,
    };
    for _ in 0..45 {
        engine::step(&mut state, FIXED_DT, walk_right);
    }
    assert!(
        state.player.pos.x <= pillar.pos.x - pillar.half_w - 0.50,
        "solid stone pillar must prevent player from walking through it (px={})",
        state.player.pos.x
    );

    // 3. Enemy bullet fired into the pillar shatters on impact (tactical cover)!
    state.enemy_bullets.clear();
    state.enemy_bullets.push(EnemyBullet {
        pos: pillar.pos + Vec2::new(2.0, 0.0),
        vel: Vec2::new(-12.0, 0.0),
        radius: 0.32,
        lifetime: 3.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    for _ in 0..10 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }
    assert!(
        state.enemy_bullets.is_empty(),
        "stone dungeon obstacle must block incoming enemy bullets"
    );

    // 4. Player bullet with bounces_left=1 ricochets off the stone pillar instead of passing through!
    state.player_bullets.clear();
    state.player_bullets.push(PlayerBullet {
        pos: pillar.pos + Vec2::new(-2.0, 0.0),
        vel: Vec2::new(20.0, 0.0),
        damage: 10.0,
        weapon: WeaponId::Carbine,
        color: Some(splits::domain::types::RainbowColor::Blue),
        pierce_left: 0,
        bounces_left: 1,
        homing: 0.0,
        applies_burn: false,
        applies_chill: false,
        is_blade: false,
        is_rail: false,
        is_missile: false,
        chain_level: 0,
        lifetime: 2.0,
        is_spark: false,
        last_hit_enemy: None,
    });
    for _ in 0..8 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
    }
    assert_eq!(state.player_bullets.len(), 1);
    assert_eq!(state.player_bullets[0].bounces_left, 0);
    assert!(
        state.player_bullets[0].vel.x < 0.0,
        "bouncing player bullet must reflect off solid stone obstacle"
    );
}

#[test]
fn health_and_shield_upgrades_regen_and_early_boss_throttling_work() {
    use splits::domain::save_slot::{parse_run, serialize_run};
    use splits::domain::state::EnemyBullet;

    // 1. VitalityHeart raises max_hp, heals, and passively regenerates missing HP over time!
    let mut state = GameState::new(Loadout::default_for_class(ClassId::Ranger), 909, 0);
    state.enemies.clear();
    state.wave_spawns_remaining = 1;
    state.spawn_timer = 999.0;
    let base_max_hp = state.player.max_hp;
    state
        .player
        .add_powerup_stack(PowerupKind::VitalityHeart, 1.0);
    assert!(
        state.player.max_hp >= base_max_hp + 2,
        "VitalityHeart must raise max HP"
    );
    assert!(
        state.player.hp_regen_rate > 0.0,
        "VitalityHeart must enable passive HP regeneration"
    );
    state.player.hp = state.player.max_hp - 1;
    let hp_before_regen = state.player.hp;
    // Step enough simulation time (~15s) to regenerate 1 HP cleanly.
    for _ in 0..950 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
        if state.player.hp > hp_before_regen {
            break;
        }
    }
    assert!(
        state.player.hp > hp_before_regen,
        "passive HP regeneration must restore missing HP over time"
    );

    // 2. AegisBastion raises max_shield cap (>3), grants shields, and auto-recharges broken shield!
    let base_max_shd = state.player.max_shield;
    state
        .player
        .add_powerup_stack(PowerupKind::AegisBastion, 1.0);
    assert!(
        state.player.max_shield > base_max_shd,
        "AegisBastion must raise max shield capacity"
    );
    assert!(
        state.player.shield >= 2,
        "AegisBastion must grant active energy shields"
    );
    assert!(
        state.player.shield_regen_rate > 0.0,
        "AegisBastion must enable auto-recharging energy shield"
    );
    state.player.shield = 0;
    for _ in 0..600 {
        engine::step(&mut state, FIXED_DT, MoveInput::default());
        if state.player.shield > 0 {
            break;
        }
    }
    assert!(
        state.player.shield >= 1,
        "energy shield must auto-recharge after breaking"
    );

    // 3. IronCarapace grants extended i-frames and clears nearby enemy bullets on shield break!
    state
        .player
        .add_powerup_stack(PowerupKind::IronCarapace, 1.0);
    assert!(state.player.bonus_invuln_secs > 0.0);
    state.player.shield = 1;
    state.player.invuln_timer = 0.0;
    let p = state.player.pos;
    // Place one colliding bullet and one nearby bullet within the 7.5m IronCarapace shockwave!
    state.enemy_bullets.clear();
    state.enemy_bullets.push(EnemyBullet {
        pos: p,
        vel: Vec2::ZERO,
        radius: 0.4,
        lifetime: 3.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    state.enemy_bullets.push(EnemyBullet {
        pos: p + Vec2::new(4.5, 0.0),
        vel: Vec2::ZERO,
        radius: 0.4,
        lifetime: 3.0,
        style: EnemyBulletStyle::Boss,
        grazed: false,
    });
    engine::step(&mut state, FIXED_DT, MoveInput::default());
    assert_eq!(state.player.shield, 0, "shield must absorb incoming hit");
    assert!(
        state.enemy_bullets.is_empty(),
        "IronCarapace shield break must clear nearby hostile bullets"
    );
    assert!(
        state.player.invuln_timer > 0.9,
        "IronCarapace must grant extended post-hit invulnerability"
    );

    // 4. Save/load roundtrips dynamic defense fields cleanly!
    let snap = serialize_run(&state);
    let loaded = match parse_run(&snap) {
        Ok(s) => s,
        Err(err) => panic!("failed to parse saved run with defense stats: {err}"),
    };
    assert_eq!(loaded.player.max_shield, state.player.max_shield);
    assert!((loaded.player.shield_regen_rate - state.player.shield_regen_rate).abs() < 0.001);
    assert!((loaded.player.hp_regen_rate - state.player.hp_regen_rate).abs() < 0.001);
    assert!((loaded.player.bonus_invuln_secs - state.player.bonus_invuln_secs).abs() < 0.001);

    // 5. Wave 1 Shambler is tougher to kill earlier (>= 40 HP)!
    let mut wave1 = GameState::new(Loadout::default_for_class(ClassId::Ranger), 111, 0);
    wave1.enemies.clear();
    let wp = wave1.player.pos;
    spawn_enemy(
        &mut wave1,
        EnemyKind::Shambler,
        Some(wp + Vec2::new(8.0, 0.0)),
    );
    assert!(
        wave1.enemies[0].max_hp >= 40.0,
        "Wave 1 Shambler should be harder to kill earlier (got {:.1} HP)",
        wave1.enemies[0].max_hp
    );

    // 6. Early-round boss (Wave 4) shoots far less often than a late-round boss (Wave 10)!
    let mut early_boss = GameState::new(Loadout::default_for_class(ClassId::Ranger), 222, 0);
    early_boss.wave = 4;
    early_boss.wave_spawns_remaining = 0;
    early_boss.enemies.clear();
    let ep = early_boss.player.pos;
    spawn_enemy(
        &mut early_boss,
        EnemyKind::BossMarrowKing,
        Some(ep + Vec2::new(10.0, 0.0)),
    );
    early_boss.enemies[0].fire_timer = 0.05;

    let mut late_boss = GameState::new(Loadout::default_for_class(ClassId::Ranger), 222, 0);
    late_boss.wave = 10;
    late_boss.wave_spawns_remaining = 0;
    late_boss.enemies.clear();
    let lp = late_boss.player.pos;
    spawn_enemy(
        &mut late_boss,
        EnemyKind::BossMarrowKing,
        Some(lp + Vec2::new(10.0, 0.0)),
    );
    late_boss.enemies[0].fire_timer = 0.05;

    let mut early_shots = 0usize;
    let mut late_shots = 0usize;
    for _ in 0..360 {
        // Keep player invulnerable & count newly fired enemy bullets.
        early_boss.player.invuln_timer = 1.0;
        late_boss.player.invuln_timer = 1.0;
        let eb_before = early_boss.enemy_bullets.len();
        let lb_before = late_boss.enemy_bullets.len();
        engine::step(&mut early_boss, FIXED_DT, MoveInput::default());
        engine::step(&mut late_boss, FIXED_DT, MoveInput::default());
        early_shots += early_boss.enemy_bullets.len().saturating_sub(eb_before);
        late_shots += late_boss.enemy_bullets.len().saturating_sub(lb_before);
        early_boss.enemy_bullets.clear();
        late_boss.enemy_bullets.clear();
    }
    assert!(
        late_shots > early_shots * 2,
        "early-round boss (wave 4: {early_shots} shots) must shoot far less often than late-round boss (wave 10: {late_shots} shots)"
    );
}
