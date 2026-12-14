//! Deterministic fixed-timestep bullet-hell simulation engine with dynamic lighting,
//! zombie torches, rainbow affinities, reactive biomes, and Master Drop Sheet scarcity scaling.

use std::f32::consts::{PI, TAU};

use crate::domain::config::{
    biome_spec, challenge_spec, class_spec, enemy_spec, powerup_spec, weapon_spec,
    zombie_color_affinity, ARENA_HEIGHT, ARENA_WIDTH, MAX_ENEMY_BULLETS, MAX_PARTICLES,
    MAX_PICKUPS, MAX_PLAYER_BULLETS,
};
use crate::domain::profile::Profile;
use crate::domain::state::{
    Enemy, EnemyBullet, EnemyBulletStyle, EnvFeatureKind, EnvFeatureState, GameState, LightSource,
    Particle, ParticleKind, Pickup, PlayerBullet,
};
use crate::domain::types::{ClassId, EnemyKind, MoveInput, PowerupKind, RainbowColor, Vec2};

const WALL_MARGIN: f32 = 0.6;
const GRAZE_RADIUS: f32 = 1.50;
const PICKUP_RADIUS: f32 = 1.05;
const PICKUP_LIFETIME: f32 = 18.0;

/// Advances the game simulation by `dt` seconds (clamped defensively against invalid values).
pub fn step(state: &mut GameState, dt_raw: f32, input: MoveInput) {
    if state.game_over {
        return;
    }
    if !dt_raw.is_finite() || dt_raw <= 0.0 {
        return;
    }
    let dt = dt_raw.min(0.1);
    state.elapsed += dt;

    update_timers(state, dt);
    update_player(state, dt, input);
    update_wave_spawner(state, dt);
    update_auto_fire(state, dt);
    update_player_bullets(state, dt);
    update_env_features(state, dt);
    update_enemies(state, dt);
    update_orbitals(state, dt);
    update_enemy_bullets(state, dt);
    update_pickups(state, dt);
    update_particles(state, dt);
    check_wave_completion(state);
    evaluate_mid_run_challenges(state);
}

/// Collects every active dynamic light source in the arena:
/// player lantern ring, zombie torches, rainbow pickups, colored ammo, active biome features,
/// orbital guards, and bright glow particles.
#[must_use]
pub fn collect_light_sources(state: &GameState) -> Vec<LightSource> {
    let mut lights = Vec::with_capacity(
        1 + state.enemies.len()
            + state.pickups.len()
            + state.env_features.len()
            + state.player_bullets.len() / 2,
    );

    // 1. Player softly lit lantern ring (expands & brightens via rainbow powerups).
    lights.push(LightSource {
        pos: state.player.pos,
        radius: state.player.effective_light_radius(),
        intensity: state.player.light_intensity,
        rgb: state.player.lantern_rgb,
    });

    // 2. Orbital Guard indigo shields cast gentle light around the player.
    for orb in state.player.orbit_positions() {
        lights.push(LightSource {
            pos: orb,
            radius: 2.3,
            intensity: 0.65,
            rgb: RainbowColor::Indigo.rgb(),
        });
    }

    // 3. Flickering torches held by zombies!
    for enemy in &state.enemies {
        if !enemy.carries_torch {
            continue;
        }
        let spec = enemy_spec(enemy.kind);
        let flicker = 0.88 + 0.16 * (state.elapsed * 9.5 + enemy.torch_phase).sin();
        let chill_dim = if enemy.chill_timer > 0.0 { 0.65 } else { 1.0 };
        lights.push(LightSource {
            pos: enemy.pos + Vec2::new(0.45, -0.25),
            radius: spec.torch_radius * flicker * chill_dim,
            intensity: 0.78 * flicker * chill_dim,
            rgb: if enemy.chill_timer > 0.0 {
                RainbowColor::Blue.rgb()
            } else {
                spec.torch_rgb
            },
        });
    }

    // 4. Activated environmental features (Braziers, Electrified Water, Ice Mirrors, Moss, Prisms, Runes).
    for feat in &state.env_features {
        if feat.state != EnvFeatureState::Dormant && feat.light_radius > 0.1 {
            let pulse = 0.92 + 0.10 * (state.elapsed * 6.0 + feat.pos.x).sin();
            lights.push(LightSource {
                pos: feat.pos,
                radius: feat.light_radius * pulse,
                intensity: 0.95,
                rgb: feat.color,
            });
        }
    }

    // 5. Rainbow pickups pulse softly in the darkness so drops can be spotted.
    for pickup in &state.pickups {
        let pulse = 0.85 + 0.20 * (pickup.age * 5.0).sin();
        lights.push(LightSource {
            pos: pickup.pos,
            radius: 2.6 * pulse,
            intensity: 0.72,
            rgb: pickup.kind.rgb(),
        });
    }

    // 6. Rainbow player ammo streaks colored light through the dark!
    for b in state.player_bullets.iter().take(48) {
        let rgb = b.color.map_or([210, 224, 245], RainbowColor::rgb);
        lights.push(LightSource {
            pos: b.pos,
            radius: if b.color.is_some() { 2.4 } else { 1.45 },
            intensity: if b.color.is_some() { 0.58 } else { 0.34 },
            rgb,
        });
    }

    // 7. Green spore trails & bright flashes leave lingering light pockets.
    for p in state.particles.iter().take(36) {
        if matches!(
            p.kind,
            ParticleKind::SporeGlow
                | ParticleKind::LightningArc
                | ParticleKind::HealNova
                | ParticleKind::FlameEmber
        ) {
            let fade = (p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0);
            lights.push(LightSource {
                pos: p.pos,
                radius: 2.1 * fade + 0.6,
                intensity: 0.55 * fade,
                rgb: p.rgb,
            });
        }
    }

    lights
}

/// Evaluates total visibility (`0.0` pitch black .. `1.0` brightly lit) and tinted light color at `pos`.
#[must_use]
pub fn light_at(state: &GameState, lights: &[LightSource], pos: Vec2) -> (f32, [f32; 3]) {
    let base_ambient = (1.0 - biome_spec(state.biome).ambient_darkness) + state.player.night_sight;
    let mut brightness = base_ambient.clamp(0.02, 0.45);
    let mut tint = [0.0_f32; 3];

    for light in lights {
        let r_sq = light.radius * light.radius;
        if r_sq <= 1e-4 {
            continue;
        }
        let d_sq = pos.dist_sq(light.pos);
        if d_sq >= r_sq {
            continue;
        }
        let norm = (d_sq / r_sq).sqrt();
        // Smooth quadratic falloff for soft lantern ring edges.
        let falloff = (1.0 - norm) * (1.0 - norm) * light.intensity;
        brightness += falloff;
        tint[0] += (f32::from(light.rgb[0]) / 255.0) * falloff;
        tint[1] += (f32::from(light.rgb[1]) / 255.0) * falloff;
        tint[2] += (f32::from(light.rgb[2]) / 255.0) * falloff;
    }

    (brightness.clamp(0.0, 1.0), tint)
}

fn update_timers(state: &mut GameState, dt: f32) {
    state.player.invuln_timer = (state.player.invuln_timer - dt).max(0.0);
    state.player.light_surge_timer = (state.player.light_surge_timer - dt).max(0.0);
    state.wave_banner_timer = (state.wave_banner_timer - dt).max(0.0);
    state.shake_timer = (state.shake_timer - dt).max(0.0);
    state.damage_flash_timer = (state.damage_flash_timer - dt).max(0.0);

    if state.combo_timer > 0.0 {
        state.combo_timer = (state.combo_timer - dt).max(0.0);
        if state.combo_timer <= 0.0 {
            state.combo = 1;
        }
    }

    for toast in &mut state.toasts {
        toast.timer -= dt;
    }
    state.toasts.retain(|t| t.timer > 0.0);
}

fn update_player(state: &mut GameState, dt: f32, input: MoveInput) {
    let spec = class_spec(state.player.class);
    state.player.focus_active = input.focus;

    let move_vec = Vec2::new(
        if input.move_x.is_finite() {
            input.move_x
        } else {
            0.0
        },
        if input.move_y.is_finite() {
            input.move_y
        } else {
            0.0
        },
    );
    let dir = move_vec.normalized();
    if dir.len_sq() > 1e-4 {
        state.player.facing = dir;
    }

    let speed_mult = if input.focus {
        spec.focus_speed_mult
    } else {
        1.0
    };
    let speed = spec.move_speed * speed_mult;
    state.player.vel = dir.scale(speed);
    state.player.pos = state.player.pos + state.player.vel.scale(dt);

    state.player.pos.x = state
        .player
        .pos
        .x
        .clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN);
    state.player.pos.y = state
        .player
        .pos
        .y
        .clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN);

    state.player.orbit_angle = (state.player.orbit_angle + dt * 3.4) % TAU;
}

fn update_wave_spawner(state: &mut GameState, dt: f32) {
    if state.wave_spawns_remaining == 0 && !state.wave_boss_pending {
        return;
    }

    state.spawn_timer -= dt;
    if state.spawn_timer > 0.0 {
        return;
    }

    if state.wave_boss_pending && state.wave_spawns_remaining <= 5 {
        state.wave_boss_pending = false;
        spawn_enemy(state, EnemyKind::BossMarrowKing, None);
        state.push_toast("BOSS: THE MARROW KING EMERGES FROM THE DARK!", false);
        state.shake_timer = 0.35;
    }

    if state.wave_spawns_remaining > 0 {
        let kind = pick_enemy_kind(state);
        spawn_enemy(state, kind, None);
        state.wave_spawns_remaining -= 1;

        let base_interval = (1.05 - (state.wave as f32) * 0.065).max(0.28);
        let overdrive_mult = if state.loadout.overdrive { 0.78 } else { 1.0 };
        state.spawn_timer = base_interval * overdrive_mult * state.rng.range_f32(0.8, 1.2);
    }
}

fn pick_enemy_kind(state: &mut GameState) -> EnemyKind {
    let roll = state.rng.next_f32();
    match state.wave {
        1 => {
            if roll < 0.70 {
                EnemyKind::Shambler
            } else {
                EnemyKind::Spitter
            }
        }
        2 => {
            if roll < 0.48 {
                EnemyKind::Shambler
            } else if roll < 0.76 {
                EnemyKind::Spitter
            } else if roll < 0.92 {
                EnemyKind::Bloater
            } else {
                EnemyKind::NecroTurret
            }
        }
        _ => {
            if roll < 0.34 {
                EnemyKind::Shambler
            } else if roll < 0.56 {
                EnemyKind::Spitter
            } else if roll < 0.74 {
                EnemyKind::Bloater
            } else if roll < 0.90 {
                EnemyKind::Screamer
            } else {
                EnemyKind::NecroTurret
            }
        }
    }
}

/// Spawns a torch-bearing zombie safely away from the player (or at `override_pos`).
pub fn spawn_enemy(state: &mut GameState, kind: EnemyKind, override_pos: Option<Vec2>) {
    let spec = enemy_spec(kind);
    let pos = override_pos.unwrap_or_else(|| pick_edge_spawn(state));
    let wave_hp_scale = 1.0 + ((state.wave.saturating_sub(1)) as f32) * 0.16;
    let overdrive_scale = if state.loadout.overdrive { 1.15 } else { 1.0 };
    let hp = spec.base_hp * wave_hp_scale * overdrive_scale;
    let strafe_dir = if state.rng.chance(0.5) { 1.0 } else { -1.0 };

    let id = state.next_enemy_id;
    state.next_enemy_id = state.next_enemy_id.saturating_add(1);

    let initial_cooldown = if kind == EnemyKind::BossMarrowKing {
        1.1
    } else {
        spec.fire_cooldown * state.rng.range_f32(0.45, 0.95)
    };

    // Most zombies hold flickering torches so pools of torchlight stalk you through the darkness!
    let carries_torch = match kind {
        EnemyKind::BossMarrowKing | EnemyKind::NecroTurret | EnemyKind::Bloater => true,
        _ => state.rng.chance(0.82),
    };
    let torch_phase = state.rng.range_f32(0.0, TAU);

    state.enemies.push(Enemy {
        id,
        kind,
        pos,
        vel: Vec2::ZERO,
        hp,
        max_hp: hp,
        radius: spec.radius,
        fire_timer: initial_cooldown,
        pattern_phase: 0,
        pattern_angle: state.rng.range_f32(0.0, TAU),
        hit_flash: 0.0,
        burn_timer: 0.0,
        chill_timer: 0.0,
        strafe_dir,
        orbit_hit_cooldown: 0.0,
        carries_torch,
        torch_phase,
        cauterized: false,
        last_hit_color: None,
    });
}

fn pick_edge_spawn(state: &mut GameState) -> Vec2 {
    for _ in 0..8 {
        let side = state.rng.gen_index(4);
        let candidate = match side {
            0 => Vec2::new(state.rng.range_f32(1.0, ARENA_WIDTH - 1.0), 1.0),
            1 => Vec2::new(
                state.rng.range_f32(1.0, ARENA_WIDTH - 1.0),
                ARENA_HEIGHT - 1.0,
            ),
            2 => Vec2::new(1.0, state.rng.range_f32(1.0, ARENA_HEIGHT - 1.0)),
            _ => Vec2::new(
                ARENA_WIDTH - 1.0,
                state.rng.range_f32(1.0, ARENA_HEIGHT - 1.0),
            ),
        };
        if candidate.dist_sq(state.player.pos) > 49.0 {
            return candidate;
        }
    }
    let corners = [
        Vec2::new(1.0, 1.0),
        Vec2::new(ARENA_WIDTH - 1.0, 1.0),
        Vec2::new(1.0, ARENA_HEIGHT - 1.0),
        Vec2::new(ARENA_WIDTH - 1.0, ARENA_HEIGHT - 1.0),
    ];
    let mut best = corners[0];
    let mut best_d = -1.0_f32;
    for corner in corners {
        let d = corner.dist_sq(state.player.pos);
        if d > best_d {
            best_d = d;
            best = corner;
        }
    }
    best
}

fn update_auto_fire(state: &mut GameState, dt: f32) {
    state.player.fire_cooldown -= dt;
    if state.player.fire_cooldown > 0.0 {
        return;
    }

    let Some(aim_dir) = nearest_enemy_direction(state) else {
        state.player.fire_cooldown = 0.05;
        return;
    };

    let c_spec = class_spec(state.player.class);
    let w_spec = weapon_spec(state.player.weapon);

    // Scarcity-weighted power levels from the Master Drop Sheet!
    let red_weight = state.player.power_weight(PowerupKind::CrimsonPower);
    let orange_weight = state.player.power_weight(PowerupKind::SolarSplit);
    let yellow_weight = state.player.power_weight(PowerupKind::ArcHaste);
    let violet_weight = state.player.power_weight(PowerupKind::VoidSiphon);

    let focus_fire_bonus = if state.player.class == ClassId::Ranger && state.player.focus_active {
        1.20
    } else {
        1.0
    };
    let rate_mult = c_spec.fire_rate_mult * focus_fire_bonus * (1.0 + 0.22 * yellow_weight);
    state.player.fire_cooldown = (w_spec.fire_interval / rate_mult).max(0.055);

    let split_stacks = state.player.stack(PowerupKind::SolarSplit);
    let bonus_pellet = if orange_weight >= 2.6 { 1 } else { 0 };
    let total_pellets = usize::from(w_spec.pellets) + usize::from(split_stacks) + bonus_pellet;
    let base_angle = aim_dir.angle();

    let speed_mult = 1.0 + 0.10 * yellow_weight;
    let damage_mult = 1.0 + 0.28 * red_weight;
    let pierce = w_spec
        .base_pierce
        .saturating_add(state.player.stack(PowerupKind::VenomPierce));
    let bounces = w_spec
        .base_bounces
        .saturating_add(state.player.stack(PowerupKind::GlacialBounce));
    let chain_level = state.player.stack(PowerupKind::ArcHaste);
    let applies_burn = w_spec.applies_burn || state.player.stack(PowerupKind::CrimsonPower) > 0;
    let applies_chill = state.player.stack(PowerupKind::GlacialBounce) > 0;
    let homing = w_spec.homing_strength + violet_weight * 1.6;

    let spread_total = if total_pellets <= 1 {
        0.0
    } else {
        (w_spec.spread_rad + 0.12 * f32::from(split_stacks)).min(1.40)
    };

    for i in 0..total_pellets {
        if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
            break;
        }
        let offset = if total_pellets == 1 {
            0.0
        } else {
            let frac = (i as f32) / ((total_pellets - 1) as f32) - 0.5;
            frac * spread_total
        };
        let angle = base_angle + offset;
        let vel = Vec2::from_angle(angle).scale(w_spec.bullet_speed * speed_mult);
        let color = state.player.next_ammo_color();

        state.player_bullets.push(PlayerBullet {
            pos: state.player.pos + Vec2::from_angle(angle).scale(0.55),
            vel,
            damage: w_spec.damage * damage_mult,
            weapon: state.player.weapon,
            color,
            pierce_left: pierce,
            bounces_left: bounces,
            homing,
            applies_burn,
            applies_chill,
            chain_level,
            lifetime: w_spec.bullet_lifetime,
            is_spark: false,
            last_hit_enemy: None,
        });
    }
}

fn nearest_enemy_direction(state: &GameState) -> Option<Vec2> {
    let mut best_dist = f32::INFINITY;
    let mut best_pos = None;
    for enemy in &state.enemies {
        let d = state.player.pos.dist_sq(enemy.pos);
        if d < best_dist {
            best_dist = d;
            best_pos = Some(enemy.pos);
        }
    }
    best_pos.map(|p| {
        let diff = (p - state.player.pos).normalized();
        if diff.len_sq() <= 1e-4 {
            state.player.facing
        } else {
            diff
        }
    })
}

fn update_player_bullets(state: &mut GameState, dt: f32) {
    let mut i = 0;
    while i < state.player_bullets.len() {
        let homing = state.player_bullets[i].homing;
        if homing > 0.0 && !state.enemies.is_empty() {
            let b_pos = state.player_bullets[i].pos;
            let mut nearest_pos = None;
            let mut best_d = f32::INFINITY;
            for enemy in &state.enemies {
                if state.player_bullets[i].last_hit_enemy == Some(enemy.id) {
                    continue;
                }
                let d = b_pos.dist_sq(enemy.pos);
                if d < best_d {
                    best_d = d;
                    nearest_pos = Some(enemy.pos);
                }
            }
            if let Some(target) = nearest_pos {
                let speed = state.player_bullets[i].vel.len().max(1.0);
                let desired = (target - b_pos).normalized().scale(speed);
                let steer = (homing * dt).clamp(0.0, 0.35);
                let blended = (state.player_bullets[i].vel.scale(1.0 - steer)
                    + desired.scale(steer))
                .normalized()
                .scale(speed);
                state.player_bullets[i].vel = blended;
            }
        }

        let new_pos = state.player_bullets[i].pos + state.player_bullets[i].vel.scale(dt);
        state.player_bullets[i].pos = new_pos;
        state.player_bullets[i].lifetime -= dt;

        // Green ammo leaves glowing luminous spore trails in the darkness!
        if state.player_bullets[i].color == Some(RainbowColor::Green) && state.rng.chance(dt * 8.0)
        {
            spawn_colored_particles(
                state,
                new_pos,
                ParticleKind::SporeGlow,
                RainbowColor::Green.rgb(),
                1,
            );
        }

        // Colored ammo interacts with biome environment features as it flies through them!
        if let Some(ammo_color) = state.player_bullets[i].color {
            trigger_env_with_color(state, new_pos, ammo_color, 0.55);
        }

        let mut remove = state.player_bullets[i].lifetime <= 0.0;
        if !remove {
            let mut bounced = false;
            if state.player_bullets[i].pos.x < 0.4
                || state.player_bullets[i].pos.x > ARENA_WIDTH - 0.4
            {
                if state.player_bullets[i].bounces_left > 0 {
                    state.player_bullets[i].vel.x = -state.player_bullets[i].vel.x;
                    state.player_bullets[i].pos.x = state.player_bullets[i]
                        .pos
                        .x
                        .clamp(0.45, ARENA_WIDTH - 0.45);
                    state.player_bullets[i].bounces_left -= 1;
                    state.player_bullets[i].last_hit_enemy = None;
                    bounced = true;
                } else {
                    remove = true;
                }
            }
            if !remove
                && (state.player_bullets[i].pos.y < 0.4
                    || state.player_bullets[i].pos.y > ARENA_HEIGHT - 0.4)
            {
                if state.player_bullets[i].bounces_left > 0 {
                    state.player_bullets[i].vel.y = -state.player_bullets[i].vel.y;
                    state.player_bullets[i].pos.y = state.player_bullets[i]
                        .pos
                        .y
                        .clamp(0.45, ARENA_HEIGHT - 0.45);
                    state.player_bullets[i].bounces_left -= 1;
                    state.player_bullets[i].last_hit_enemy = None;
                    bounced = true;
                } else {
                    remove = true;
                }
            }
            if bounced {
                let p = state.player_bullets[i].pos;
                let rgb = state.player_bullets[i]
                    .color
                    .map_or([255, 232, 92], RainbowColor::rgb);
                spawn_colored_particles(state, p, ParticleKind::HitSpark, rgb, 2);
            }
        }

        if !remove {
            let b_pos = state.player_bullets[i].pos;
            let b_vel = state.player_bullets[i].vel;
            let last_hit = state.player_bullets[i].last_hit_enemy;
            let mut hit_idx = None;
            for (idx, enemy) in state.enemies.iter().enumerate() {
                if last_hit == Some(enemy.id) {
                    continue;
                }
                let hit_r = enemy.radius + 0.35;
                if b_pos.dist_sq(enemy.pos) <= hit_r * hit_r {
                    hit_idx = Some(idx);
                    break;
                }
            }

            if let Some(enemy_idx) = hit_idx {
                let base_damage = state.player_bullets[i].damage;
                let ammo_color = state.player_bullets[i].color;
                let applies_burn = state.player_bullets[i].applies_burn;
                let applies_chill = state.player_bullets[i].applies_chill;
                let chain_level = state.player_bullets[i].chain_level;
                let enemy_id = state.enemies[enemy_idx].id;
                let enemy_kind = state.enemies[enemy_idx].kind;
                let enemy_pos = state.enemies[enemy_idx].pos;

                // Rainbow color vs zombie archetype affinity & special effects!
                let affinity = ammo_color.map_or(1.0, |c| zombie_color_affinity(c, enemy_kind));
                let final_damage = base_damage * affinity;

                apply_damage_to_enemy(
                    state,
                    enemy_idx,
                    final_damage,
                    applies_burn || ammo_color == Some(RainbowColor::Red),
                    applies_chill || ammo_color == Some(RainbowColor::Blue),
                    ammo_color,
                );

                // Special rainbow-vs-zombie reactions:
                if let Some(color) = ammo_color {
                    if enemy_idx < state.enemies.len() {
                        match (color, enemy_kind) {
                            (RainbowColor::Red, EnemyKind::Bloater) => {
                                state.enemies[enemy_idx].cauterized = true;
                            }
                            (RainbowColor::Orange, EnemyKind::Shambler) => {
                                let kb = b_vel.normalized().scale(1.1);
                                state.enemies[enemy_idx].pos.x = (state.enemies[enemy_idx].pos.x
                                    + kb.x)
                                    .clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN);
                                state.enemies[enemy_idx].pos.y = (state.enemies[enemy_idx].pos.y
                                    + kb.y)
                                    .clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN);
                            }
                            (RainbowColor::Yellow, EnemyKind::NecroTurret) => {
                                state.enemies[enemy_idx].fire_timer += 0.55;
                            }
                            (RainbowColor::Green, EnemyKind::Screamer) => {
                                state.enemies[enemy_idx].fire_timer += 0.35;
                            }
                            _ => {}
                        }
                    }
                }

                let spark_rgb = ammo_color.map_or([255, 232, 92], RainbowColor::rgb);
                spawn_colored_particles(state, enemy_pos, ParticleKind::HitSpark, spark_rgb, 3);

                if chain_level > 0 {
                    trigger_chain_lightning(
                        state,
                        enemy_pos,
                        enemy_id,
                        final_damage * 0.55,
                        chain_level,
                    );
                }

                if state.player_bullets[i].pierce_left > 0 {
                    state.player_bullets[i].pierce_left -= 1;
                    state.player_bullets[i].last_hit_enemy = Some(enemy_id);
                } else {
                    remove = true;
                }
            }
        }

        if remove {
            state.player_bullets.swap_remove(i);
        } else {
            i += 1;
        }
    }
}

/// Triggers an environment reaction when colored ammo or a rainbow pickup contacts a biome feature.
pub fn trigger_env_with_color(
    state: &mut GameState,
    pos: Vec2,
    color: RainbowColor,
    extra_reach: f32,
) {
    let mut fx_events: Vec<(Vec2, [u8; 3], ParticleKind)> = Vec::new();
    let mut toast_msg: Option<&'static str> = None;

    for feat in &mut state.env_features {
        let reach = feat.radius + extra_reach;
        if pos.dist_sq(feat.pos) > reach * reach {
            continue;
        }

        let new_state = match (feat.kind, color) {
            (EnvFeatureKind::Brazier, RainbowColor::Red | RainbowColor::Orange) => Some((
                EnvFeatureState::Ignited,
                RainbowColor::Orange.rgb(),
                7.0,
                16.0,
                ParticleKind::FlameEmber,
                "BRAZIER IGNITED! WARM LIGHT PIERCES THE DARK",
            )),
            (EnvFeatureKind::Brazier, RainbowColor::Blue) => Some((
                EnvFeatureState::Frozen,
                RainbowColor::Blue.rgb(),
                5.4,
                12.0,
                ParticleKind::SporeGlow,
                "BRAZIER FROSTED INTO CHILL LANTERN!",
            )),
            (EnvFeatureKind::WaterPool, RainbowColor::Yellow) => Some((
                EnvFeatureState::Electrified,
                RainbowColor::Yellow.rgb(),
                7.6,
                10.0,
                ParticleKind::LightningArc,
                "WATER POOL ELECTRIFIED! SHOCKWAVE FLASH!",
            )),
            (EnvFeatureKind::WaterPool, RainbowColor::Blue) => Some((
                EnvFeatureState::Frozen,
                RainbowColor::Blue.rgb(),
                6.6,
                14.0,
                ParticleKind::SporeGlow,
                "WATER FROZEN INTO RADIANT ICE MIRROR!",
            )),
            (EnvFeatureKind::WaterPool, RainbowColor::Red | RainbowColor::Orange) => Some((
                EnvFeatureState::Ignited,
                RainbowColor::Orange.rgb(),
                5.8,
                10.0,
                ParticleKind::FlameEmber,
                "SCALDING STEAM ILLUMINATES THE CATACOMBS!",
            )),
            (EnvFeatureKind::TarPit, RainbowColor::Red | RainbowColor::Orange) => Some((
                EnvFeatureState::Ignited,
                RainbowColor::Red.rgb(),
                8.2,
                14.0,
                ParticleKind::FlameEmber,
                "TAR PIT IGNITED! BLAZING INFERNO!",
            )),
            (EnvFeatureKind::TarPit, RainbowColor::Green) => Some((
                EnvFeatureState::Bloomed,
                RainbowColor::Green.rgb(),
                6.2,
                13.0,
                ParticleKind::SporeGlow,
                "TOXIC SPORE MIRE BLOOMS!",
            )),
            (EnvFeatureKind::TarPit, RainbowColor::Blue) => Some((
                EnvFeatureState::Frozen,
                RainbowColor::Blue.rgb(),
                6.0,
                13.0,
                ParticleKind::SporeGlow,
                "TAR CRYSTALLIZED INTO FROST GLASS!",
            )),
            (EnvFeatureKind::MossPillar, RainbowColor::Green) => Some((
                EnvFeatureState::Bloomed,
                RainbowColor::Green.rgb(),
                6.2,
                15.0,
                ParticleKind::SporeGlow,
                "BIOLUMINESCENT MOSS GROVE BLOOMED!",
            )),
            (EnvFeatureKind::MossPillar, RainbowColor::Red | RainbowColor::Orange) => Some((
                EnvFeatureState::Ignited,
                RainbowColor::Orange.rgb(),
                6.4,
                10.0,
                ParticleKind::FlameEmber,
                "MOSS TORCHED INTO EMBER LIGHT!",
            )),
            (EnvFeatureKind::GraveRune, RainbowColor::Violet | RainbowColor::Indigo) => Some((
                EnvFeatureState::VoidRift,
                color.rgb(),
                6.0,
                14.0,
                ParticleKind::HealNova,
                "GRAVE RUNE AWAKENED! UV LOOT MAGNET ACTIVE!",
            )),
            (EnvFeatureKind::PrismObelisk, c) => Some((
                EnvFeatureState::Refracting(c),
                c.rgb(),
                if matches!(c, RainbowColor::Indigo | RainbowColor::Violet) {
                    8.4
                } else {
                    7.4
                },
                14.0,
                ParticleKind::LightningArc,
                "CRYSTAL PRISM CHARGED! REFRACTING RAINBOW BEAMS!",
            )),
            _ => None,
        };

        if let Some((st, rgb, light_r, duration, pkind, msg)) = new_state {
            let changed = feat.state != st;
            feat.state = st;
            feat.color = rgb;
            feat.light_radius = light_r;
            feat.state_timer = duration;
            if changed {
                fx_events.push((feat.pos, rgb, pkind));
                toast_msg = Some(msg);
            }
        }
    }

    for (p, rgb, kind) in fx_events {
        spawn_colored_particles(state, p, kind, rgb, 6);
    }
    if let Some(msg) = toast_msg {
        state.push_toast(msg, false);
    }
}

fn update_env_features(state: &mut GameState, dt: f32) {
    let mut refracted_shots: Vec<(Vec2, RainbowColor)> = Vec::new();
    let mut electric_pulses: Vec<Vec2> = Vec::new();
    let mut rune_pulls: Vec<Vec2> = Vec::new();

    for feat in &mut state.env_features {
        if feat.state == EnvFeatureState::Dormant {
            continue;
        }
        feat.state_timer -= dt;
        feat.action_cooldown = (feat.action_cooldown - dt).max(0.0);
        if feat.state_timer <= 0.0 {
            feat.state = EnvFeatureState::Dormant;
            feat.light_radius = 0.0;
            feat.color = [90, 100, 120];
            continue;
        }

        match feat.state {
            EnvFeatureState::Ignited => {
                // Burns zombies standing near blazing Braziers / Tar Pits.
                let r_sq = (feat.radius + 1.1) * (feat.radius + 1.1);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.hp -= 16.0 * dt;
                        enemy.burn_timer = enemy.burn_timer.max(2.0);
                    }
                }
            }
            EnvFeatureState::Electrified => {
                // Zaps zombies wading through electrified water!
                if feat.action_cooldown <= 0.0 {
                    feat.action_cooldown = 0.45;
                    electric_pulses.push(feat.pos);
                    let r_sq = (feat.radius + 1.4) * (feat.radius + 1.4);
                    for enemy in &mut state.enemies {
                        if enemy.pos.dist_sq(feat.pos) <= r_sq {
                            enemy.hp -= 14.0;
                            enemy.hit_flash = 0.14;
                            enemy.fire_timer += 0.25;
                        }
                    }
                }
            }
            EnvFeatureState::Frozen => {
                // Deep-chills zombies crossing frozen water/tar.
                let r_sq = (feat.radius + 1.2) * (feat.radius + 1.2);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.chill_timer = enemy.chill_timer.max(2.6);
                    }
                }
            }
            EnvFeatureState::Bloomed => {
                // Bioluminescent spores slow & melt zombies inside the grove.
                let r_sq = (feat.radius + 1.4) * (feat.radius + 1.4);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.chill_timer = enemy.chill_timer.max(1.8);
                        enemy.hp -= 8.0 * dt;
                    }
                }
            }
            EnvFeatureState::VoidRift => {
                // Magnetically pulls drops & drains zombies near Grave Runes.
                rune_pulls.push(feat.pos);
                let r_sq = (feat.radius + 1.5) * (feat.radius + 1.5);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.hp -= 11.0 * dt;
                    }
                }
            }
            EnvFeatureState::Refracting(color) => {
                // Charged Crystal Prisms fire refracted rainbow split-bolts at nearby zombies!
                if feat.action_cooldown <= 0.0 && !state.enemies.is_empty() {
                    feat.action_cooldown = 0.85;
                    refracted_shots.push((feat.pos, color));
                }
            }
            EnvFeatureState::Dormant => {}
        }
    }

    for pos in electric_pulses {
        spawn_colored_particles(
            state,
            pos,
            ParticleKind::LightningArc,
            RainbowColor::Yellow.rgb(),
            3,
        );
    }

    // Awakened Grave Runes pull distant pickups toward the player!
    if !rune_pulls.is_empty() {
        for pickup in &mut state.pickups {
            let dir = (state.player.pos - pickup.pos).normalized();
            pickup.pos = pickup.pos + dir.scale(5.5 * dt);
        }
    }

    // Fire refracted rainbow prism bolts!
    for (origin, color) in refracted_shots {
        if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
            break;
        }
        let mut best_target = None;
        let mut best_d = f32::INFINITY;
        for enemy in &state.enemies {
            let d = origin.dist_sq(enemy.pos);
            if d < best_d {
                best_d = d;
                best_target = Some(enemy.pos);
            }
        }
        if let Some(target) = best_target {
            let dir = (target - origin).normalized();
            state.player_bullets.push(PlayerBullet {
                pos: origin,
                vel: dir.scale(22.0),
                damage: 16.0,
                weapon: state.player.weapon,
                color: Some(color),
                pierce_left: 1,
                bounces_left: 1,
                homing: 1.5,
                applies_burn: color == RainbowColor::Red,
                applies_chill: color == RainbowColor::Blue,
                chain_level: u8::from(color == RainbowColor::Yellow),
                lifetime: 1.4,
                is_spark: true,
                last_hit_enemy: None,
            });
        }
    }
}

fn trigger_chain_lightning(
    state: &mut GameState,
    origin: Vec2,
    source_id: u32,
    damage: f32,
    chain_level: u8,
) {
    let max_targets = usize::from(chain_level) + 1;
    let max_range_sq = 7.0 * 7.0;

    let mut candidates: Vec<(usize, f32)> = state
        .enemies
        .iter()
        .enumerate()
        .filter(|(_, e)| e.id != source_id && e.hp > 0.0)
        .map(|(idx, e)| (idx, origin.dist_sq(e.pos)))
        .filter(|(_, d)| *d <= max_range_sq)
        .collect();
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1));

    let chosen_ids: Vec<u32> = candidates
        .into_iter()
        .take(max_targets)
        .map(|(idx, _)| state.enemies[idx].id)
        .collect();

    for target_id in chosen_ids {
        if let Some(idx) = state.enemies.iter().position(|e| e.id == target_id) {
            let target_pos = state.enemies[idx].pos;
            let mid = (origin + target_pos).scale(0.5);
            spawn_colored_particles(
                state,
                mid,
                ParticleKind::LightningArc,
                RainbowColor::Yellow.rgb(),
                2,
            );
            spawn_colored_particles(
                state,
                target_pos,
                ParticleKind::LightningArc,
                RainbowColor::Yellow.rgb(),
                2,
            );
            apply_damage_to_enemy(state, idx, damage, false, false, Some(RainbowColor::Yellow));
        }
    }
}

fn apply_damage_to_enemy(
    state: &mut GameState,
    idx: usize,
    damage: f32,
    applies_burn: bool,
    applies_chill: bool,
    color: Option<RainbowColor>,
) {
    if idx >= state.enemies.len() {
        return;
    }
    state.enemies[idx].hp -= damage;
    state.enemies[idx].hit_flash = 0.12;
    if let Some(c) = color {
        state.enemies[idx].last_hit_color = Some(c);
    }
    if applies_burn {
        state.enemies[idx].burn_timer = 3.2;
    }
    if applies_chill {
        state.enemies[idx].chill_timer = 2.8;
    }
}

fn update_enemies(state: &mut GameState, dt: f32) {
    let cryo_weight = state.player.power_weight(PowerupKind::GlacialBounce);
    let chill_factor = (0.65 - 0.05 * cryo_weight).max(0.32);

    let mut i = 0;
    while i < state.enemies.len() {
        state.enemies[i].hit_flash = (state.enemies[i].hit_flash - dt).max(0.0);
        state.enemies[i].orbit_hit_cooldown = (state.enemies[i].orbit_hit_cooldown - dt).max(0.0);

        if state.enemies[i].burn_timer > 0.0 {
            state.enemies[i].burn_timer = (state.enemies[i].burn_timer - dt).max(0.0);
            state.enemies[i].hp -= 9.5 * dt;
            if state.rng.chance(dt * 4.0) {
                let p = state.enemies[i].pos;
                spawn_colored_particles(
                    state,
                    p,
                    ParticleKind::FlameEmber,
                    RainbowColor::Orange.rgb(),
                    1,
                );
            }
        }

        let slowed = if state.enemies[i].chill_timer > 0.0 {
            state.enemies[i].chill_timer = (state.enemies[i].chill_timer - dt).max(0.0);
            chill_factor
        } else {
            1.0
        };

        if state.enemies[i].hp <= 0.0 {
            let dead = state.enemies.swap_remove(i);
            handle_enemy_death(state, &dead);
            continue;
        }

        let spec = enemy_spec(state.enemies[i].kind);
        let to_player = state.player.pos - state.enemies[i].pos;
        let dist = to_player.len().max(1e-4);
        let dir = to_player.scale(1.0 / dist);

        let move_dir = match state.enemies[i].kind {
            EnemyKind::Shambler | EnemyKind::Bloater => dir,
            EnemyKind::Spitter => {
                if dist > 10.5 {
                    dir
                } else if dist < 6.5 {
                    dir.scale(-0.7)
                } else {
                    Vec2::new(-dir.y, dir.x).scale(state.enemies[i].strafe_dir * 0.65)
                }
            }
            EnemyKind::Screamer => {
                let tangent = Vec2::new(-dir.y, dir.x).scale(state.enemies[i].strafe_dir);
                if dist > 12.0 {
                    (dir.scale(0.6) + tangent.scale(0.6)).normalized()
                } else {
                    tangent
                }
            }
            EnemyKind::NecroTurret => {
                let center = Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5);
                let to_center = center - state.enemies[i].pos;
                if to_center.len() > 8.5 {
                    to_center.normalized()
                } else {
                    Vec2::ZERO
                }
            }
            EnemyKind::BossMarrowKing => {
                let target = Vec2::new(
                    ARENA_WIDTH * 0.5 + (state.elapsed * 0.7).cos() * 7.5,
                    ARENA_HEIGHT * 0.28 + (state.elapsed * 0.9).sin() * 3.5,
                );
                let delta = target - state.enemies[i].pos;
                if delta.len() > 0.6 {
                    delta.normalized()
                } else {
                    Vec2::ZERO
                }
            }
        };

        let speed = spec.speed * slowed;
        state.enemies[i].vel = move_dir.scale(speed);
        let next_pos = state.enemies[i].pos + state.enemies[i].vel.scale(dt);
        state.enemies[i].pos = Vec2::new(
            next_pos.x.clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN),
            next_pos.y.clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN),
        );

        state.enemies[i].fire_timer -= dt * slowed;
        if state.enemies[i].fire_timer <= 0.0 {
            fire_enemy_pattern(state, i);
        }

        let contact_r = state.enemies[i].radius + state.player.hitbox_radius();
        if state.enemies[i].pos.dist_sq(state.player.pos) <= contact_r * contact_r {
            damage_player(state);
        }

        i += 1;
    }
}

fn fire_enemy_pattern(state: &mut GameState, idx: usize) {
    let enemy_pos = state.enemies[idx].pos;
    let kind = state.enemies[idx].kind;
    let spec = enemy_spec(kind);
    let to_player_angle = (state.player.pos - enemy_pos).angle();
    let overdrive_speed = if state.loadout.overdrive { 1.15 } else { 1.0 };

    match kind {
        EnemyKind::Shambler | EnemyKind::Bloater => {
            state.enemies[idx].fire_timer = 999.0;
        }
        EnemyKind::Spitter => {
            for offset in [-0.24_f32, 0.0, 0.24] {
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(to_player_angle + offset).scale(8.8 * overdrive_speed),
                    EnemyBulletStyle::Acid,
                );
            }
            state.enemies[idx].fire_timer = spec.fire_cooldown;
        }
        EnemyKind::Screamer => {
            let base = state.enemies[idx].pattern_angle;
            for arm in 0..2 {
                let angle = base + (arm as f32) * PI;
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(7.6 * overdrive_speed),
                    EnemyBulletStyle::Spiral,
                );
            }
            state.enemies[idx].pattern_angle = (base + 0.52) % TAU;
            state.enemies[idx].fire_timer = spec.fire_cooldown;
        }
        EnemyKind::NecroTurret => {
            let phase = state.enemies[idx].pattern_phase;
            let base = state.enemies[idx].pattern_angle;
            if phase.is_multiple_of(2) {
                for arm in 0..4 {
                    let angle = base + (arm as f32) * (TAU / 4.0);
                    spawn_enemy_bullet(
                        state,
                        enemy_pos,
                        Vec2::from_angle(angle).scale(7.4 * overdrive_speed),
                        EnemyBulletStyle::Turret,
                    );
                }
                state.enemies[idx].pattern_angle = (base + 0.35) % TAU;
            } else {
                for k in -2..=2 {
                    let angle = to_player_angle + (k as f32) * 0.19;
                    spawn_enemy_bullet(
                        state,
                        enemy_pos,
                        Vec2::from_angle(angle).scale(9.2 * overdrive_speed),
                        EnemyBulletStyle::Turret,
                    );
                }
            }
            state.enemies[idx].pattern_phase = phase.wrapping_add(1);
            state.enemies[idx].fire_timer = spec.fire_cooldown;
        }
        EnemyKind::BossMarrowKing => {
            let phase = state.enemies[idx].pattern_phase;
            let base = state.enemies[idx].pattern_angle;
            match phase % 4 {
                0 | 1 => {
                    for arm in 0..6 {
                        let angle = base + (arm as f32) * (TAU / 6.0);
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(7.2 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    state.enemies[idx].pattern_angle = (base + 0.28) % TAU;
                    state.enemies[idx].fire_timer = 0.58;
                }
                2 => {
                    for k in 0..12 {
                        let angle = base + (k as f32) * (TAU / 12.0);
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(6.8 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    state.enemies[idx].fire_timer = 1.05;
                }
                _ => {
                    for k in -2..=2 {
                        let angle = to_player_angle + (k as f32) * 0.17;
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(9.5 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    if state.enemies.len() < 14 {
                        spawn_enemy(
                            state,
                            EnemyKind::Shambler,
                            Some(enemy_pos + Vec2::new(1.5, 0.5)),
                        );
                    }
                    state.enemies[idx].fire_timer = 1.1;
                }
            }
            state.enemies[idx].pattern_phase = phase.wrapping_add(1);
        }
    }
}

fn spawn_enemy_bullet(state: &mut GameState, pos: Vec2, vel: Vec2, style: EnemyBulletStyle) {
    if state.enemy_bullets.len() >= MAX_ENEMY_BULLETS {
        return;
    }
    state.enemy_bullets.push(EnemyBullet {
        pos,
        vel,
        radius: 0.32,
        lifetime: 6.0,
        style,
        grazed: false,
    });
}

fn handle_enemy_death(state: &mut GameState, dead: &Enemy) {
    let spec = enemy_spec(dead.kind);
    state.summary.kills = state.summary.kills.saturating_add(1);

    let overdrive_mult = if state.loadout.overdrive { 2 } else { 1 };
    let score_gain = u64::from(spec.score) * u64::from(state.combo) * overdrive_mult;
    state.summary.score = state.summary.score.saturating_add(score_gain);
    state.combo = (state.combo + 1).min(20);
    state.combo_timer = 3.2;

    let burst_rgb = dead
        .last_hit_color
        .map_or([102, 214, 96], RainbowColor::rgb);
    spawn_colored_particles(state, dead.pos, ParticleKind::ZombieBurst, burst_rgb, 6);

    // Bloater death: 8-way radial ring (halved to 4 if cauterized by Red ammo, slower if chilled by Blue!).
    if dead.kind == EnemyKind::Bloater {
        let count = if dead.cauterized { 4 } else { 8 };
        let bullet_speed = if dead.chill_timer > 0.0 { 4.2 } else { 6.8 };
        for k in 0..count {
            let angle = (k as f32) * (TAU / (count as f32));
            spawn_enemy_bullet(
                state,
                dead.pos,
                Vec2::from_angle(angle).scale(bullet_speed),
                EnemyBulletStyle::Bloat,
            );
        }
    }

    // Pyro passive: Wildfire — burning zombies explode into 4 lit orange/red ember sparks!
    if state.player.class == ClassId::Pyro && dead.burn_timer > 0.0 {
        for k in 0..4 {
            if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                break;
            }
            let angle = (k as f32) * (TAU / 4.0) + 0.4;
            state.player_bullets.push(PlayerBullet {
                pos: dead.pos,
                vel: Vec2::from_angle(angle).scale(16.0),
                damage: 12.0,
                weapon: state.player.weapon,
                color: Some(RainbowColor::Orange),
                pierce_left: 0,
                bounces_left: 0,
                homing: 0.0,
                applies_burn: true,
                applies_chill: false,
                chain_level: 0,
                lifetime: 0.55,
                is_spark: true,
                last_hit_enemy: Some(dead.id),
            });
        }
    }

    // Violet Void Siphon trigger (also surges lantern light!).
    let vamp_stacks = state.player.stack(PowerupKind::VoidSiphon);
    if vamp_stacks > 0 {
        let charge = if dead.last_hit_color == Some(RainbowColor::Violet)
            && matches!(dead.kind, EnemyKind::Shambler | EnemyKind::Bloater)
        {
            2
        } else {
            1
        };
        state.player.vamp_kill_counter = state.player.vamp_kill_counter.saturating_add(charge);
        state.player.light_surge_timer = state.player.light_surge_timer.max(1.4);
        let threshold = 13u32.saturating_sub(u32::from(vamp_stacks)).max(6);
        if state.player.vamp_kill_counter >= threshold {
            state.player.vamp_kill_counter = 0;
            heal_or_shield(state);
            let nova_radius = 6.0 + state.player.power_weight(PowerupKind::VoidSiphon) * 1.2;
            clear_enemy_bullets_within(state, state.player.pos, nova_radius);
            state.player.light_surge_timer = 3.5;
            spawn_colored_particles(
                state,
                state.player.pos,
                ParticleKind::HealNova,
                RainbowColor::Violet.rgb(),
                10,
            );
            state.push_toast("VOID SIPHON NOVA! +1 HP & LIGHT SURGE!", false);
        }
    }

    // Boss death rewards & bullet clear!
    if dead.kind == EnemyKind::BossMarrowKing {
        state.summary.bosses_defeated = state.summary.bosses_defeated.saturating_add(1);
        state.enemy_bullets.clear();
        state.shake_timer = 0.55;
        state.player.light_surge_timer = 4.0;
        spawn_colored_particles(state, dead.pos, ParticleKind::Shockwave, [255, 212, 59], 14);
        state.push_toast("THE MARROW KING FALLS! +3 RAINBOW DROPS!", false);
        for offset in [
            Vec2::new(-1.4, 0.0),
            Vec2::new(0.0, 0.8),
            Vec2::new(1.4, 0.0),
        ] {
            let kind = roll_powerup_kind(state);
            spawn_pickup(state, dead.pos + offset, kind);
        }
        return;
    }

    // Random zombie powerup drop roll (tracked on the Master Drop Sheet!).
    let drop_boost = if state.loadout.overdrive { 1.5 } else { 1.0 };
    if state.rng.chance((spec.drop_chance * drop_boost).min(1.0)) {
        let kind = roll_powerup_kind(state);
        spawn_pickup(state, dead.pos, kind);
    }
}

fn roll_powerup_kind(state: &mut GameState) -> PowerupKind {
    let hurt_bonus = if state.player.hp < state.player.max_hp {
        10
    } else {
        0
    };
    let mut total_weight = 0u32;
    for kind in PowerupKind::ALL {
        let mut w = powerup_spec(kind).drop_weight;
        if kind == PowerupKind::PrismMedkit {
            w += hurt_bonus;
        }
        total_weight += w;
    }
    let mut pick = (state.rng.next_u64() as u32) % total_weight.max(1);
    for kind in PowerupKind::ALL {
        let mut w = powerup_spec(kind).drop_weight;
        if kind == PowerupKind::PrismMedkit {
            w += hurt_bonus;
        }
        if pick < w {
            return kind;
        }
        pick -= w;
    }
    PowerupKind::SolarSplit
}

/// Spawns a powerup pickup, immediately recording the drop on the Master Drop Sheet
/// and stamping its live inverse-frequency scarcity multiplier.
pub fn spawn_pickup(state: &mut GameState, pos: Vec2, kind: PowerupKind) {
    if state.pickups.len() >= MAX_PICKUPS {
        state.pickups.remove(0);
    }
    let clamped = Vec2::new(
        pos.x.clamp(1.0, ARENA_WIDTH - 1.0),
        pos.y.clamp(1.0, ARENA_HEIGHT - 1.0),
    );
    let scarcity_mult = state.drop_ledger.record_drop(kind);
    state.ledger_dirty = true;

    // Dropped rainbow pickups also react with nearby biome features!
    if let Some(rc) = kind.rainbow_color() {
        trigger_env_with_color(state, clamped, rc, 1.4);
    }

    state.pickups.push(Pickup {
        pos: clamped,
        kind,
        scarcity_mult,
        lifetime: PICKUP_LIFETIME,
        age: 0.0,
    });
}

fn update_orbitals(state: &mut GameState, _dt: f32) {
    let orbs = state.player.orbit_positions();
    if orbs.is_empty() {
        return;
    }
    let orb_r = 0.85;
    let orb_dmg = 14.0 * (1.0 + 0.18 * state.player.power_weight(PowerupKind::AstralOrbit));
    for orb_pos in orbs {
        let mut bi = 0;
        while bi < state.enemy_bullets.len() {
            if state.enemy_bullets[bi].pos.dist_sq(orb_pos) <= orb_r * orb_r {
                let p = state.enemy_bullets[bi].pos;
                state.enemy_bullets.swap_remove(bi);
                spawn_colored_particles(
                    state,
                    p,
                    ParticleKind::GrazeSpark,
                    RainbowColor::Indigo.rgb(),
                    2,
                );
            } else {
                bi += 1;
            }
        }
        for ei in 0..state.enemies.len() {
            if state.enemies[ei].orbit_hit_cooldown > 0.0 {
                continue;
            }
            let r = state.enemies[ei].radius + 0.55;
            if state.enemies[ei].pos.dist_sq(orb_pos) <= r * r {
                state.enemies[ei].orbit_hit_cooldown = 0.35;
                let affinity = zombie_color_affinity(RainbowColor::Indigo, state.enemies[ei].kind);
                apply_damage_to_enemy(
                    state,
                    ei,
                    orb_dmg * affinity,
                    false,
                    false,
                    Some(RainbowColor::Indigo),
                );
                spawn_colored_particles(
                    state,
                    orb_pos,
                    ParticleKind::HitSpark,
                    RainbowColor::Indigo.rgb(),
                    2,
                );
            }
        }
    }
}

fn update_enemy_bullets(state: &mut GameState, dt: f32) {
    let hit_r = state.player.hitbox_radius();
    let mut i = 0;
    while i < state.enemy_bullets.len() {
        let next_pos = state.enemy_bullets[i].pos + state.enemy_bullets[i].vel.scale(dt);
        state.enemy_bullets[i].pos = next_pos;
        state.enemy_bullets[i].lifetime -= dt;

        let out_of_bounds = next_pos.x < 0.0
            || next_pos.x > ARENA_WIDTH
            || next_pos.y < 0.0
            || next_pos.y > ARENA_HEIGHT;
        if out_of_bounds || state.enemy_bullets[i].lifetime <= 0.0 {
            state.enemy_bullets.swap_remove(i);
            continue;
        }

        let b_rad = state.enemy_bullets[i].radius;
        let dist_sq = next_pos.dist_sq(state.player.pos);
        let lethal_r = hit_r + b_rad;

        if dist_sq <= lethal_r * lethal_r {
            state.enemy_bullets.swap_remove(i);
            damage_player(state);
            continue;
        }

        if !state.enemy_bullets[i].grazed
            && state.player.invuln_timer <= 0.0
            && dist_sq <= GRAZE_RADIUS * GRAZE_RADIUS
        {
            state.enemy_bullets[i].grazed = true;
            state.summary.grazes = state.summary.grazes.saturating_add(1);
            let graze_points = if state.player.class == ClassId::Arcanist {
                30
            } else {
                15
            };
            let overdrive_mult = if state.loadout.overdrive { 2 } else { 1 };
            state.summary.score = state
                .summary
                .score
                .saturating_add(graze_points * overdrive_mult);
            state.combo = (state.combo + 1).min(20);
            state.combo_timer = 3.2;
            if state.player.class == ClassId::Arcanist
                || state.player.stack(PowerupKind::VoidSiphon) > 0
            {
                state.player.light_surge_timer = state.player.light_surge_timer.max(1.5);
            }
            spawn_colored_particles(state, next_pos, ParticleKind::GrazeSpark, [64, 240, 255], 2);
        }

        i += 1;
    }
}

fn damage_player(state: &mut GameState) {
    if state.player.invuln_timer > 0.0 || state.game_over {
        return;
    }

    state.took_damage_this_wave = true;
    state.player.invuln_timer = 1.25;
    state.damage_flash_timer = 0.28;
    state.shake_timer = 0.30;
    state.combo = 1;
    state.combo_timer = 0.0;

    if state.player.shield > 0 {
        state.player.shield -= 1;
        state.push_toast("SHIELD ABSORBED HIT!", false);
    } else {
        state.player.hp -= 1;
    }

    let clear_radius = if state.player.class == ClassId::Breacher {
        9.0
    } else {
        3.2
    };
    clear_enemy_bullets_within(state, state.player.pos, clear_radius);
    spawn_colored_particles(
        state,
        state.player.pos,
        ParticleKind::Shockwave,
        [255, 72, 96],
        10,
    );

    if state.player.hp <= 0 {
        state.player.hp = 0;
        state.game_over = true;
    }
}

fn clear_enemy_bullets_within(state: &mut GameState, center: Vec2, radius: f32) {
    let r_sq = radius * radius;
    state.enemy_bullets.retain(|b| b.pos.dist_sq(center) > r_sq);
}

fn update_pickups(state: &mut GameState, dt: f32) {
    let magnet_r = class_spec(state.player.class).magnet_radius;
    let magnet_r_sq = magnet_r * magnet_r;

    let mut i = 0;
    while i < state.pickups.len() {
        state.pickups[i].lifetime -= dt;
        state.pickups[i].age += dt;
        if state.pickups[i].lifetime <= 0.0 {
            state.pickups.swap_remove(i);
            continue;
        }

        let to_player = state.player.pos - state.pickups[i].pos;
        let d_sq = to_player.len_sq();

        if d_sq <= magnet_r_sq && d_sq > 1e-4 {
            let pull_speed = 13.5;
            let step_vec = to_player.normalized().scale(pull_speed * dt);
            state.pickups[i].pos = state.pickups[i].pos + step_vec;
        }

        if state.pickups[i].pos.dist_sq(state.player.pos) <= PICKUP_RADIUS * PICKUP_RADIUS {
            let pickup = state.pickups.swap_remove(i);
            apply_powerup_with_mult(state, pickup.kind, pickup.scarcity_mult);
        } else {
            i += 1;
        }
    }
}

/// Applies a powerup at default `1.0x` multiplier (helper for starter slots & tests).
pub fn apply_powerup(state: &mut GameState, kind: PowerupKind) {
    apply_powerup_with_mult(state, kind, 1.0);
}

/// Applies a picked-up rainbow powerup scaled by its Master Drop Sheet scarcity multiplier.
pub fn apply_powerup_with_mult(state: &mut GameState, kind: PowerupKind, scarcity_mult: f32) {
    state.summary.powerups_collected = state.summary.powerups_collected.saturating_add(1);
    let spec = powerup_spec(kind);
    let mult = scarcity_mult.clamp(0.55, 2.0);

    // Picking up a rainbow drop also pulses nearby biome environment features in its color!
    if let Some(rc) = kind.rainbow_color() {
        let p = state.player.pos;
        trigger_env_with_color(state, p, rc, 4.5);
    } else {
        // Prismatic Medkit pulses all nearby Prism Obelisks & Braziers!
        let p = state.player.pos;
        trigger_env_with_color(state, p, RainbowColor::Orange, 6.0);
        trigger_env_with_color(state, p, RainbowColor::Indigo, 6.0);
    }

    if kind == PowerupKind::PrismMedkit {
        heal_or_shield(state);
        state.player.add_powerup_stack(kind, mult);
        spawn_colored_particles(
            state,
            state.player.pos,
            ParticleKind::HealNova,
            [245, 250, 255],
            10,
        );
        state.push_toast(
            format!("+ {} ({:.2}x) LIGHT FLASH!", spec.name.to_uppercase(), mult),
            false,
        );
        return;
    }

    let current = state.player.stack(kind);
    let rarity_tag = if mult >= 1.25 {
        "RARE!"
    } else if mult <= 0.80 {
        "COMMON"
    } else {
        "BALANCED"
    };
    if current < PowerupKind::MAX_STACK {
        state.player.add_powerup_stack(kind, mult);
        let next = state.player.stack(kind);
        state.push_toast(
            format!(
                "+ [{}] {} LV.{} ({:.2}x {rarity_tag})",
                spec.color_label,
                spec.name.to_uppercase(),
                next,
                mult
            ),
            false,
        );
    } else {
        let bonus = (250.0 * mult).round() as u64;
        state.summary.score = state.summary.score.saturating_add(bonus);
        if state.player.shield < 3 {
            state.player.shield += 1;
        }
        state.player.light_surge_timer = 3.0;
        state.push_toast(
            format!(
                "[{}] {} MAX! +{bonus} PTS & SHIELD",
                spec.color_label,
                spec.name.to_uppercase()
            ),
            false,
        );
    }
    spawn_colored_particles(
        state,
        state.player.pos,
        ParticleKind::GrazeSpark,
        kind.rgb(),
        6,
    );
}

fn heal_or_shield(state: &mut GameState) {
    if state.player.hp < state.player.max_hp {
        state.player.hp += 1;
    } else if state.player.shield < 3 {
        state.player.shield += 1;
    }
}

fn update_particles(state: &mut GameState, dt: f32) {
    for p in &mut state.particles {
        p.pos = p.pos + p.vel.scale(dt);
        p.lifetime -= dt;
    }
    state.particles.retain(|p| p.lifetime > 0.0);
}

fn spawn_colored_particles(
    state: &mut GameState,
    origin: Vec2,
    kind: ParticleKind,
    rgb: [u8; 3],
    count: usize,
) {
    for _ in 0..count {
        if state.particles.len() >= MAX_PARTICLES {
            state.particles.remove(0);
        }
        let angle = state.rng.range_f32(0.0, TAU);
        let speed = if kind == ParticleKind::SporeGlow {
            state.rng.range_f32(0.4, 1.8)
        } else {
            state.rng.range_f32(2.0, 9.5)
        };
        let max_lifetime = if kind == ParticleKind::SporeGlow {
            state.rng.range_f32(0.75, 1.35)
        } else {
            state.rng.range_f32(0.18, 0.42)
        };
        state.particles.push(Particle {
            pos: origin,
            vel: Vec2::from_angle(angle).scale(speed),
            kind,
            rgb,
            lifetime: max_lifetime,
            max_lifetime,
        });
    }
}

fn check_wave_completion(state: &mut GameState) {
    if state.wave_spawns_remaining == 0 && !state.wave_boss_pending && state.enemies.is_empty() {
        if !state.took_damage_this_wave {
            state.summary.flawless_waves = state.summary.flawless_waves.saturating_add(1);
            state.summary.score = state.summary.score.saturating_add(300);
            state.push_toast("FLAWLESS WAVE! +300 BONUS", false);
        }
        let next_wave = state.wave.saturating_add(1);
        state.configure_wave(next_wave);
        let b_name = biome_spec(state.biome).name;
        state.push_toast(format!("ENTERING {b_name} — WAVE {next_wave}"), false);
    }
}

fn evaluate_mid_run_challenges(state: &mut GameState) {
    let mut temp_profile = Profile {
        completed_mask: state.known_completed_mask,
        ..Profile::default()
    };
    let newly_unlocked = temp_profile.evaluate_run(&state.summary);
    if !newly_unlocked.is_empty() {
        state.known_completed_mask = temp_profile.completed_mask;
        for ch in newly_unlocked {
            state.unlocked_this_run.push(ch);
            let spec = challenge_spec(ch);
            state.push_toast(
                format!("CHALLENGE UNLOCKED: {} — {}", spec.name, spec.reward),
                true,
            );
        }
    }
}
