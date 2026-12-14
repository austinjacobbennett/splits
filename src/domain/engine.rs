//! Deterministic fixed-timestep bullet-hell simulation engine.

use std::f32::consts::{PI, TAU};
use std::ops::{Add, Sub};

use crate::domain::config::{
    challenge_spec, class_spec, enemy_spec, powerup_spec, weapon_spec, ARENA_HEIGHT, ARENA_WIDTH,
    MAX_ENEMY_BULLETS, MAX_PARTICLES, MAX_PICKUPS, MAX_PLAYER_BULLETS,
};
use crate::domain::profile::Profile;
use crate::domain::state::{
    Enemy, EnemyBullet, EnemyBulletStyle, GameState, Particle, ParticleKind, Pickup, PlayerBullet,
};
use crate::domain::types::{ClassId, EnemyKind, MoveInput, PowerupKind, Vec2};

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
    update_enemies(state, dt);
    update_orbitals(state, dt);
    update_enemy_bullets(state, dt);
    update_pickups(state, dt);
    update_particles(state, dt);
    check_wave_completion(state);
    evaluate_mid_run_challenges(state);
}

fn update_timers(state: &mut GameState, dt: f32) {
    state.player.invuln_timer = (state.player.invuln_timer - dt).max(0.0);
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
    state.player.pos = state.player.pos.add(state.player.vel.scale(dt));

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

    // Spawn Wave Boss once the horde is half-cleared on boss waves.
    if state.wave_boss_pending && state.wave_spawns_remaining <= 5 {
        state.wave_boss_pending = false;
        spawn_enemy(state, EnemyKind::BossMarrowKing, None);
        state.push_toast("BOSS: THE MARROW KING AWAKENS!", false);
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

/// Spawns a zombie at a perimeter point safely away from the player (or at `override_pos`).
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
    // Fallback: pick the corner farthest from the player so spawning is always fair.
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

    // Only auto-fire when there is at least one target in the arena.
    let Some(aim_dir) = nearest_enemy_direction(state) else {
        state.player.fire_cooldown = 0.05;
        return;
    };

    let c_spec = class_spec(state.player.class);
    let w_spec = weapon_spec(state.player.weapon);

    let haste_stacks = state.player.stack(PowerupKind::Overclock);
    let focus_fire_bonus = if state.player.class == ClassId::Ranger && state.player.focus_active {
        1.20
    } else {
        1.0
    };
    let rate_mult =
        c_spec.fire_rate_mult * focus_fire_bonus * (1.0 + 0.20 * f32::from(haste_stacks));
    state.player.fire_cooldown = (w_spec.fire_interval / rate_mult).max(0.055);

    let split_stacks = state.player.stack(PowerupKind::SplitShot);
    let total_pellets = usize::from(w_spec.pellets) + usize::from(split_stacks);
    let base_angle = aim_dir.angle();

    let speed_mult = 1.0 + 0.10 * f32::from(haste_stacks);
    let pierce = w_spec
        .base_pierce
        .saturating_add(state.player.stack(PowerupKind::Pierce));
    let bounces = w_spec
        .base_bounces
        .saturating_add(state.player.stack(PowerupKind::Ricochet));
    let chain_level = state.player.stack(PowerupKind::ChainLightning);
    let applies_chill = state.player.stack(PowerupKind::CryoRounds) > 0;

    let spread_total = if total_pellets <= 1 {
        0.0
    } else {
        (w_spec.spread_rad + 0.12 * f32::from(split_stacks)).min(1.35)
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

        state.player_bullets.push(PlayerBullet {
            pos: state.player.pos.add(Vec2::from_angle(angle).scale(0.55)),
            vel,
            damage: w_spec.damage,
            weapon: state.player.weapon,
            pierce_left: pierce,
            bounces_left: bounces,
            homing: w_spec.homing_strength,
            applies_burn: w_spec.applies_burn,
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
        let diff = p.sub(state.player.pos).normalized();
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
                let desired = target.sub(b_pos).normalized().scale(speed);
                let steer = (homing * dt).clamp(0.0, 0.35);
                let blended = state.player_bullets[i]
                    .vel
                    .scale(1.0 - steer)
                    .add(desired.scale(steer))
                    .normalized()
                    .scale(speed);
                state.player_bullets[i].vel = blended;
            }
        }

        let new_pos = state.player_bullets[i]
            .pos
            .add(state.player_bullets[i].vel.scale(dt));
        state.player_bullets[i].pos = new_pos;
        state.player_bullets[i].lifetime -= dt;

        // Arena boundary check / Ricochet bounce.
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
                spawn_particles(state, p, ParticleKind::HitSpark, 2);
            }
        }

        // Collision against enemies.
        if !remove {
            let b_pos = state.player_bullets[i].pos;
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
                let damage = state.player_bullets[i].damage;
                let applies_burn = state.player_bullets[i].applies_burn;
                let applies_chill = state.player_bullets[i].applies_chill;
                let chain_level = state.player_bullets[i].chain_level;
                let enemy_id = state.enemies[enemy_idx].id;
                let enemy_pos = state.enemies[enemy_idx].pos;

                apply_damage_to_enemy(state, enemy_idx, damage, applies_burn, applies_chill);
                spawn_particles(state, enemy_pos, ParticleKind::HitSpark, 3);

                if chain_level > 0 {
                    trigger_chain_lightning(state, enemy_pos, enemy_id, damage * 0.55, chain_level);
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
            let mid = origin.add(target_pos).scale(0.5);
            spawn_particles(state, mid, ParticleKind::LightningArc, 2);
            spawn_particles(state, target_pos, ParticleKind::LightningArc, 2);
            apply_damage_to_enemy(state, idx, damage, false, false);
        }
    }
}

fn apply_damage_to_enemy(
    state: &mut GameState,
    idx: usize,
    damage: f32,
    applies_burn: bool,
    applies_chill: bool,
) {
    if idx >= state.enemies.len() {
        return;
    }
    state.enemies[idx].hp -= damage;
    state.enemies[idx].hit_flash = 0.12;
    if applies_burn {
        state.enemies[idx].burn_timer = 3.2;
    }
    if applies_chill {
        state.enemies[idx].chill_timer = 2.8;
    }
}

fn update_enemies(state: &mut GameState, dt: f32) {
    let cryo_stacks = state.player.stack(PowerupKind::CryoRounds);
    let chill_factor = (0.65 - 0.05 * f32::from(cryo_stacks)).max(0.35);

    let mut i = 0;
    while i < state.enemies.len() {
        state.enemies[i].hit_flash = (state.enemies[i].hit_flash - dt).max(0.0);
        state.enemies[i].orbit_hit_cooldown = (state.enemies[i].orbit_hit_cooldown - dt).max(0.0);

        if state.enemies[i].burn_timer > 0.0 {
            state.enemies[i].burn_timer = (state.enemies[i].burn_timer - dt).max(0.0);
            state.enemies[i].hp -= 9.5 * dt;
            if state.rng.chance(dt * 4.0) {
                let p = state.enemies[i].pos;
                spawn_particles(state, p, ParticleKind::FlameEmber, 1);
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
        let to_player = state.player.pos.sub(state.enemies[i].pos);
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
                    dir.scale(0.6).add(tangent.scale(0.6)).normalized()
                } else {
                    tangent
                }
            }
            EnemyKind::NecroTurret => {
                let center = Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5);
                let to_center = center.sub(state.enemies[i].pos);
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
                let delta = target.sub(state.enemies[i].pos);
                if delta.len() > 0.6 {
                    delta.normalized()
                } else {
                    Vec2::ZERO
                }
            }
        };

        let speed = spec.speed * slowed;
        state.enemies[i].vel = move_dir.scale(speed);
        let next_pos = state.enemies[i].pos.add(state.enemies[i].vel.scale(dt));
        state.enemies[i].pos = Vec2::new(
            next_pos.x.clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN),
            next_pos.y.clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN),
        );

        // Enemy bullet-hell patterns.
        state.enemies[i].fire_timer -= dt * slowed;
        if state.enemies[i].fire_timer <= 0.0 {
            fire_enemy_pattern(state, i);
        }

        // Melee contact damage with player.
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
    let to_player_angle = state.player.pos.sub(enemy_pos).angle();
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
                    // Rotating 6-arm spiral curtain.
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
                    // 12-bullet ring with intentional dodgeable spacing.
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
                    // Aimed 5-way crimson fan + occasional Shambler minion if room permits.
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
                            Some(enemy_pos.add(Vec2::new(1.5, 0.5))),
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

    spawn_particles(state, dead.pos, ParticleKind::ZombieBurst, 6);

    // Bloater death: 8-way radial bullet ring!
    if dead.kind == EnemyKind::Bloater {
        for k in 0..8 {
            let angle = (k as f32) * (TAU / 8.0);
            spawn_enemy_bullet(
                state,
                dead.pos,
                Vec2::from_angle(angle).scale(6.8),
                EnemyBulletStyle::Bloat,
            );
        }
    }

    // Pyro passive: Wildfire — burning zombies explode into 4 player ember sparks!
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

    // Vampiric Pulse powerup trigger.
    let vamp_stacks = state.player.stack(PowerupKind::VampiricPulse);
    if vamp_stacks > 0 {
        state.player.vamp_kill_counter = state.player.vamp_kill_counter.saturating_add(1);
        let threshold = 13u32.saturating_sub(u32::from(vamp_stacks)).max(6);
        if state.player.vamp_kill_counter >= threshold {
            state.player.vamp_kill_counter = 0;
            heal_or_shield(state);
            let nova_radius = 6.0 + f32::from(vamp_stacks) * 1.1;
            clear_enemy_bullets_within(state, state.player.pos, nova_radius);
            spawn_particles(state, state.player.pos, ParticleKind::HealNova, 10);
            state.push_toast("VAMPIRIC NOVA! +1 HP & BULLETS CLEARED", false);
        }
    }

    // Boss death rewards & bullet clear!
    if dead.kind == EnemyKind::BossMarrowKing {
        state.summary.bosses_defeated = state.summary.bosses_defeated.saturating_add(1);
        state.enemy_bullets.clear();
        state.shake_timer = 0.55;
        spawn_particles(state, dead.pos, ParticleKind::Shockwave, 14);
        state.push_toast("THE MARROW KING FALLS! +3 POWERUPS!", false);
        for offset in [
            Vec2::new(-1.4, 0.0),
            Vec2::new(0.0, 0.8),
            Vec2::new(1.4, 0.0),
        ] {
            let kind = roll_powerup_kind(state);
            spawn_pickup(state, dead.pos.add(offset), kind);
        }
        return;
    }

    // Regular zombie powerup drop roll.
    let drop_boost = if state.loadout.overdrive { 1.5 } else { 1.0 };
    if state.rng.chance((spec.drop_chance * drop_boost).min(1.0)) {
        let kind = roll_powerup_kind(state);
        spawn_pickup(state, dead.pos, kind);
    }
}

fn roll_powerup_kind(state: &mut GameState) -> PowerupKind {
    // Slightly boost Medkit weight if player is hurt.
    let hurt_bonus = if state.player.hp < state.player.max_hp {
        12
    } else {
        0
    };
    let mut total_weight = 0u32;
    for kind in PowerupKind::ALL {
        let mut w = powerup_spec(kind).drop_weight;
        if kind == PowerupKind::Medkit {
            w += hurt_bonus;
        }
        total_weight += w;
    }
    let mut pick = (state.rng.next_u64() as u32) % total_weight.max(1);
    for kind in PowerupKind::ALL {
        let mut w = powerup_spec(kind).drop_weight;
        if kind == PowerupKind::Medkit {
            w += hurt_bonus;
        }
        if pick < w {
            return kind;
        }
        pick -= w;
    }
    PowerupKind::SplitShot
}

pub fn spawn_pickup(state: &mut GameState, pos: Vec2, kind: PowerupKind) {
    if state.pickups.len() >= MAX_PICKUPS {
        state.pickups.remove(0);
    }
    let clamped = Vec2::new(
        pos.x.clamp(1.0, ARENA_WIDTH - 1.0),
        pos.y.clamp(1.0, ARENA_HEIGHT - 1.0),
    );
    state.pickups.push(Pickup {
        pos: clamped,
        kind,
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
    for orb_pos in orbs {
        // Erase enemy bullets colliding with orbital shields.
        let mut bi = 0;
        while bi < state.enemy_bullets.len() {
            if state.enemy_bullets[bi].pos.dist_sq(orb_pos) <= orb_r * orb_r {
                let p = state.enemy_bullets[bi].pos;
                state.enemy_bullets.swap_remove(bi);
                spawn_particles(state, p, ParticleKind::GrazeSpark, 2);
            } else {
                bi += 1;
            }
        }
        // Damage zombies colliding with orbital shields.
        for ei in 0..state.enemies.len() {
            if state.enemies[ei].orbit_hit_cooldown > 0.0 {
                continue;
            }
            let r = state.enemies[ei].radius + 0.55;
            if state.enemies[ei].pos.dist_sq(orb_pos) <= r * r {
                state.enemies[ei].orbit_hit_cooldown = 0.35;
                apply_damage_to_enemy(state, ei, 14.0, false, false);
                spawn_particles(state, orb_pos, ParticleKind::HitSpark, 2);
            }
        }
    }
}

fn update_enemy_bullets(state: &mut GameState, dt: f32) {
    let hit_r = state.player.hitbox_radius();
    let mut i = 0;
    while i < state.enemy_bullets.len() {
        let next_pos = state.enemy_bullets[i]
            .pos
            .add(state.enemy_bullets[i].vel.scale(dt));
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

        // Bullet Graze check!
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
            spawn_particles(state, next_pos, ParticleKind::GrazeSpark, 2);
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

    // Breacher passive: Reactive Plate clears nearby bullets!
    let clear_radius = if state.player.class == ClassId::Breacher {
        9.0
    } else {
        3.2
    };
    clear_enemy_bullets_within(state, state.player.pos, clear_radius);
    spawn_particles(state, state.player.pos, ParticleKind::Shockwave, 10);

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

        let to_player = state.player.pos.sub(state.pickups[i].pos);
        let d_sq = to_player.len_sq();

        if d_sq <= magnet_r_sq && d_sq > 1e-4 {
            let pull_speed = 13.5;
            let step_vec = to_player.normalized().scale(pull_speed * dt);
            state.pickups[i].pos = state.pickups[i].pos.add(step_vec);
        }

        if state.pickups[i].pos.dist_sq(state.player.pos) <= PICKUP_RADIUS * PICKUP_RADIUS {
            let pickup = state.pickups.swap_remove(i);
            apply_powerup(state, pickup.kind);
        } else {
            i += 1;
        }
    }
}

/// Applies a picked-up powerup directly to the player's build.
pub fn apply_powerup(state: &mut GameState, kind: PowerupKind) {
    state.summary.powerups_collected = state.summary.powerups_collected.saturating_add(1);
    let spec = powerup_spec(kind);

    if kind == PowerupKind::Medkit {
        heal_or_shield(state);
        spawn_particles(state, state.player.pos, ParticleKind::HealNova, 6);
        state.push_toast(format!("+ {}!", spec.name.to_uppercase()), false);
        return;
    }

    let idx = kind.index();
    let current = state.player.powerups[idx];
    if current < PowerupKind::MAX_STACK {
        let next = current + 1;
        state.player.powerups[idx] = next;
        state.push_toast(format!("+ {} LV.{}", spec.name.to_uppercase(), next), false);
    } else {
        // Max-stack overflow reward: bonus score + shield pip so pickups stay rewarding.
        state.summary.score = state.summary.score.saturating_add(250);
        if state.player.shield < 3 {
            state.player.shield += 1;
        }
        state.push_toast(
            format!("{} MAX! +250 PTS & SHIELD", spec.name.to_uppercase()),
            false,
        );
    }
    spawn_particles(state, state.player.pos, ParticleKind::GrazeSpark, 5);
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
        p.pos = p.pos.add(p.vel.scale(dt));
        p.lifetime -= dt;
    }
    state.particles.retain(|p| p.lifetime > 0.0);
}

fn spawn_particles(state: &mut GameState, origin: Vec2, kind: ParticleKind, count: usize) {
    for _ in 0..count {
        if state.particles.len() >= MAX_PARTICLES {
            state.particles.remove(0);
        }
        let angle = state.rng.range_f32(0.0, TAU);
        let speed = state.rng.range_f32(2.0, 9.5);
        let max_lifetime = state.rng.range_f32(0.18, 0.42);
        state.particles.push(Particle {
            pos: origin,
            vel: Vec2::from_angle(angle).scale(speed),
            kind,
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
