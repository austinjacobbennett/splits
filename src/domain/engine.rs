//! Deterministic fixed-timestep bullet-hell simulation engine with dynamic lighting,
//! zombie torches, rainbow affinities, reactive biomes, and Master Drop Sheet scarcity scaling.

use std::f32::consts::{PI, TAU};

use crate::domain::boss_gen::{generate_procedural_boss, BossTemplate, ProceduralBossProfile};
use crate::domain::catalog::{catalog_powerup, roll_catalog_powerup_for_color};
use crate::domain::config::{
    biome_spec, challenge_spec, class_spec, enemy_damage_for_time, enemy_hp_time_multiplier,
    enemy_spec, powerup_spec, time_damage_multiplier, wave_hp_multiplier, weapon_spec,
    zombie_color_affinity, ARENA_HEIGHT, ARENA_WIDTH, MAX_ACTIVE_ENEMIES, MAX_BLOOD_DECALS,
    MAX_DRONES, MAX_ENEMY_BULLETS, MAX_FIRE_PATCHES, MAX_PARTICLES, MAX_PICKUPS,
    MAX_PLAYER_BULLETS,
};
use crate::domain::profile::Profile;
use crate::domain::state::{
    BloodDecal, CardShowcase, Drone, DungeonObstacle, Enemy, EnemyBullet, EnemyBulletStyle,
    EnvFeatureKind, EnvFeatureState, FirePatch, GameState, LightSource, Particle, ParticleKind,
    Pickup, PlayerBullet, PowerupCard,
};
use crate::domain::types::{
    ClassId, EnemyKind, MoveInput, PowerupKind, RainbowColor, Vec2, WeaponId,
};

const WALL_MARGIN: f32 = 0.6;
const GRAZE_RADIUS: f32 = 1.50;
const PICKUP_RADIUS: f32 = 1.05;
const PICKUP_LIFETIME: f32 = 18.0;

/// Resolves smooth circle-vs-AABB sliding against all solid dungeon room obstacles.
#[must_use]
pub fn resolve_obstacle_collision(pos: Vec2, radius: f32, obstacles: &[DungeonObstacle]) -> Vec2 {
    let mut p = pos;
    for obs in obstacles {
        let min_x = obs.pos.x - obs.half_w;
        let max_x = obs.pos.x + obs.half_w;
        let min_y = obs.pos.y - obs.half_h;
        let max_y = obs.pos.y + obs.half_h;
        let closest_x = p.x.clamp(min_x, max_x);
        let closest_y = p.y.clamp(min_y, max_y);
        let dx = p.x - closest_x;
        let dy = p.y - closest_y;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq < radius * radius {
            if dist_sq > 1e-6 {
                let dist = dist_sq.sqrt();
                let push = radius - dist;
                p.x += (dx / dist) * push;
                p.y += (dy / dist) * push;
            } else {
                // Center fell inside the AABB: push out along the shallowest axis.
                let left_pen = (p.x - min_x) + radius;
                let right_pen = (max_x - p.x) + radius;
                let top_pen = (p.y - min_y) + radius;
                let bot_pen = (max_y - p.y) + radius;
                let min_pen = left_pen.min(right_pen).min(top_pen).min(bot_pen);
                if (min_pen - left_pen).abs() < 1e-5 {
                    p.x = min_x - radius;
                } else if (min_pen - right_pen).abs() < 1e-5 {
                    p.x = max_x + radius;
                } else if (min_pen - top_pen).abs() < 1e-5 {
                    p.y = min_y - radius;
                } else {
                    p.y = max_y + radius;
                }
            }
        }
    }
    Vec2::new(
        p.x.clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN),
        p.y.clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN),
    )
}

/// Checks if a projectile at `pos` with `radius` hits a solid obstacle; returns surface normal if hit.
fn bullet_hits_obstacle(pos: Vec2, radius: f32, obstacles: &[DungeonObstacle]) -> Option<Vec2> {
    for obs in obstacles {
        let min_x = obs.pos.x - obs.half_w;
        let max_x = obs.pos.x + obs.half_w;
        let min_y = obs.pos.y - obs.half_h;
        let max_y = obs.pos.y + obs.half_h;
        let closest_x = pos.x.clamp(min_x, max_x);
        let closest_y = pos.y.clamp(min_y, max_y);
        let dx = pos.x - closest_x;
        let dy = pos.y - closest_y;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq <= radius * radius {
            if dist_sq > 1e-6 {
                let dist = dist_sq.sqrt();
                return Some(Vec2::new(dx / dist, dy / dist));
            }
            let pen_x = (obs.half_w - (pos.x - obs.pos.x).abs()).max(0.0);
            let pen_y = (obs.half_h - (pos.y - obs.pos.y).abs()).max(0.0);
            return Some(if pen_x < pen_y {
                Vec2::new(if pos.x < obs.pos.x { -1.0 } else { 1.0 }, 0.0)
            } else {
                Vec2::new(0.0, if pos.y < obs.pos.y { -1.0 } else { 1.0 })
            });
        }
    }
    None
}

/// Advances the game simulation by `dt` seconds (clamped defensively against invalid values).
pub fn step(state: &mut GameState, dt_raw: f32, input: MoveInput) {
    if state.game_over || state.pending_cards.is_some() {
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
    update_blade_and_fire_powers(state, dt);
    update_drones(state, dt);
    update_player_bullets(state, dt);
    update_fire_patches(state, dt);
    update_env_features(state, dt);
    update_enemies(state, dt);
    update_orbitals(state, dt);
    update_blood_blades(state, dt);
    update_enemy_bullets(state, dt);
    update_pickups(state, dt);
    update_particles(state, dt);
    check_wave_completion(state);
    evaluate_mid_run_challenges(state);
}

/// Collects every active dynamic light source in the arena:
/// player lantern ring, dungeon wall/pillar torches, zombie torches, roaring fire pools,
/// spinning blood blades, autonomous hunter-seeker drones, rainbow pickups & rare light beacons,
/// colored ammo, hypersonic rail beams, active biome features, orbital guards, and bright glow particles.
#[must_use]
pub fn collect_light_sources(state: &GameState) -> Vec<LightSource> {
    let mut lights = Vec::with_capacity(
        1 + state.enemies.len()
            + state.obstacles.len() / 2
            + state.drones.len()
            + state.pickups.len()
            + state.env_features.len()
            + state.fire_patches.len()
            + state.player_bullets.len() / 2,
    );

    // 1. Player softly lit lantern ring (expands & brightens via rainbow & rare light powerups).
    lights.push(LightSource {
        pos: state.player.pos,
        radius: state.player.effective_light_radius(),
        intensity: state.player.light_intensity,
        rgb: state.player.lantern_rgb,
    });

    // 1b. Dungeon pillar & wall torches cast warm flickering amber pools across the stonework!
    for obs in &state.obstacles {
        if !obs.has_torch {
            continue;
        }
        // Only emit light for torches within reasonable proximity of the player to keep lighting snappy.
        if obs.pos.dist_sq(state.player.pos) > 36.0 * 36.0 {
            continue;
        }
        let flicker =
            0.88 + 0.14 * (state.elapsed * 10.5 + obs.pos.x * 0.7 + obs.pos.y * 0.4).sin();
        lights.push(LightSource {
            pos: obs.pos + Vec2::new(0.0, -obs.half_h * 0.45),
            radius: 6.4 * flicker,
            intensity: 0.90 * flicker,
            rgb: [255, 152, 54],
        });
    }

    // 2. Orbital Guard indigo shields, Whirling Blood Scythes, and Hunter-Seeker Drones.
    for orb in state.player.orbit_positions() {
        lights.push(LightSource {
            pos: orb,
            radius: 2.6,
            intensity: 0.72,
            rgb: RainbowColor::Indigo.rgb(),
        });
    }
    for blade in state.player.blade_positions() {
        lights.push(LightSource {
            pos: blade,
            radius: 2.5,
            intensity: 0.78,
            rgb: [255, 42, 72],
        });
    }
    for drone in &state.drones {
        lights.push(LightSource {
            pos: drone.pos,
            radius: 3.1,
            intensity: 0.85,
            rgb: [96, 238, 255],
        });
    }

    // 3. Roaring ground Fire Patches cast warm flickering pools of firelight!
    for fire in &state.fire_patches {
        let fade = (fire.lifetime / fire.max_lifetime.max(0.1)).clamp(0.2, 1.0);
        let flicker = 0.90 + 0.16 * (state.elapsed * 13.0 + fire.pos.x).sin();
        lights.push(LightSource {
            pos: fire.pos,
            radius: (fire.radius * 2.5 + 2.0) * flicker * fade,
            intensity: 1.05 * fade,
            rgb: [255, 132, 36],
        });
    }

    // 4. Flickering torches held by zombies & blended procedural boss auras!
    for enemy in &state.enemies {
        if !enemy.carries_torch {
            continue;
        }
        let spec = enemy_spec(enemy.kind);
        let flicker = 0.88 + 0.16 * (state.elapsed * 9.5 + enemy.torch_phase).sin();
        let chill_dim = if enemy.chill_timer > 0.0 { 0.65 } else { 1.0 };
        let base_rgb = enemy
            .boss_profile
            .as_ref()
            .map_or(spec.torch_rgb, |p| p.aura_rgb);
        let extra_r = if enemy.boss_profile.is_some() {
            1.2
        } else {
            0.0
        };
        lights.push(LightSource {
            pos: enemy.pos + Vec2::new(0.45, -0.25),
            radius: (spec.torch_radius + extra_r) * flicker * chill_dim,
            intensity: 0.85 * flicker * chill_dim,
            rgb: if enemy.chill_timer > 0.0 {
                RainbowColor::Blue.rgb()
            } else {
                base_rgb
            },
        });
    }

    // 5. Activated environmental features (Braziers, Electrified Water, Ice Mirrors, Moss, Prisms, Runes).
    for feat in &state.env_features {
        if feat.state != EnvFeatureState::Dormant && feat.light_radius > 0.1 {
            let pulse = 0.92 + 0.10 * (state.elapsed * 6.0 + feat.pos.x).sin();
            lights.push(LightSource {
                pos: feat.pos,
                radius: feat.light_radius * pulse,
                intensity: 1.0,
                rgb: feat.color,
            });
        }
    }

    // 6. Powerup pickups pulse in the dark (Very Rare Light Relics shine like beacons!).
    for pickup in &state.pickups {
        let pulse = 0.86 + 0.22 * (pickup.age * 5.5).sin();
        let (base_r, base_i) = if pickup.kind.is_rare_light_relic() {
            (6.2, 1.35)
        } else {
            (2.9, 0.82)
        };
        lights.push(LightSource {
            pos: pickup.pos,
            radius: base_r * pulse,
            intensity: base_i,
            rgb: pickup.kind.rgb(),
        });
    }

    // 7. Rainbow, blade, rail, and seeker player ammo streaks vivid colored light through the dark!
    for b in state.player_bullets.iter().take(56) {
        let rgb = if b.is_rail {
            [156, 240, 255]
        } else if b.is_missile {
            [68, 224, 255]
        } else if b.is_blade {
            [255, 92, 68]
        } else {
            b.color.map_or([210, 224, 245], RainbowColor::rgb)
        };
        lights.push(LightSource {
            pos: b.pos,
            radius: if b.is_rail {
                3.6
            } else if b.is_blade || b.applies_burn || b.is_missile {
                2.8
            } else if b.color.is_some() {
                2.5
            } else {
                1.55
            },
            intensity: if b.is_rail {
                1.05
            } else if b.is_blade || b.applies_burn || b.is_missile {
                0.76
            } else if b.color.is_some() {
                0.64
            } else {
                0.38
            },
            rgb,
        });
    }

    // 8. Luminous particles (fire embers, lightning arcs, blade slashes, spore glows) cast real light!
    for p in state.particles.iter().take(48) {
        if matches!(
            p.kind,
            ParticleKind::SporeGlow
                | ParticleKind::LightningArc
                | ParticleKind::HealNova
                | ParticleKind::FlameEmber
                | ParticleKind::BladeSlash
        ) {
            let fade = (p.lifetime / p.max_lifetime.max(0.01)).clamp(0.0, 1.0);
            lights.push(LightSource {
                pos: p.pos,
                radius: 2.3 * fade + 0.65,
                intensity: 0.65 * fade,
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
    let mut brightness = base_ambient.clamp(0.02, 0.72);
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

/// Registers a score-multiplier hit (kill, graze, or repeat-color pickup).
/// The earlier this triggers while `mult_timer` is still high, the larger the multiplier boost!
pub fn register_multiplier_hit(state: &mut GameState, base_gain: f32) -> f32 {
    let raw_delta = if state.mult_timer > 0.0 && state.mult_timer_max > 0.0 {
        let early_ratio = (state.mult_timer / state.mult_timer_max).clamp(0.0, 1.0);
        // Quadratic early-hit bonus: hitting immediately at full timer grants 3.0x base gain,
        // whereas hitting near timer expiration grants only 0.35x base gain.
        base_gain * (0.35 + 2.65 * early_ratio * early_ratio)
    } else {
        base_gain * 0.50
    };
    let delta = raw_delta * (1.0 + state.player.bonus_mult_gain_pct);
    state.score_mult = (state.score_mult + delta).min(25.0);
    state.peak_score_mult = state.peak_score_mult.max(state.score_mult);
    state.mult_timer = state.mult_timer_max;
    state.combo = (state.score_mult.floor() as u32).clamp(1, 25);
    state.combo_timer = state.mult_timer;
    delta
}

/// Triggers the `BlinkDash` active phase-blink (`[E]` or Right-Click in GUI).
/// Returns `true` if the player blinked.
pub fn trigger_blink_dash(state: &mut GameState) -> bool {
    if state.game_over || state.pending_cards.is_some() {
        return false;
    }
    if state.player.stack(PowerupKind::BlinkDash) == 0 || state.player.dash_cooldown > 0.0 {
        return false;
    }
    let blink_w = state.player.power_weight(PowerupKind::BlinkDash);
    let move_dir = if state.player.vel.len_sq() > 1e-3 {
        state.player.vel.normalized()
    } else {
        state.player.facing.normalized()
    };
    let dir = if move_dir.len_sq() <= 1e-4 {
        Vec2::new(1.0, 0.0)
    } else {
        move_dir
    };

    let origin = state.player.pos;
    let dist = (6.4 + 0.85 * blink_w).min(11.5);
    let raw_dest = Vec2::new(
        (origin.x + dir.x * dist).clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN),
        (origin.y + dir.y * dist).clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN),
    );
    let dest = resolve_obstacle_collision(raw_dest, 0.55, &state.obstacles);
    state.player.pos = dest;
    state.player.invuln_timer = state.player.invuln_timer.max(0.45);
    state.player.dash_cooldown = (3.2 - 0.35 * blink_w).max(1.1);
    state.player.dash_flash_timer = 0.35;
    state.player.light_surge_timer = state.player.light_surge_timer.max(2.2);

    clear_enemy_bullets_within(state, dest, 3.6 + 0.35 * blink_w);
    trigger_env_with_color(state, dest, RainbowColor::Violet, 3.8);
    spawn_colored_particles(state, origin, ParticleKind::GrazeSpark, [186, 112, 255], 7);
    spawn_colored_particles(state, dest, ParticleKind::Shockwave, [206, 128, 255], 10);
    true
}

fn update_timers(state: &mut GameState, dt: f32) {
    state.player.invuln_timer = (state.player.invuln_timer - dt).max(0.0);
    state.player.light_surge_timer = (state.player.light_surge_timer - dt).max(0.0);
    state.player.dash_cooldown = (state.player.dash_cooldown - dt).max(0.0);
    state.player.dash_flash_timer = (state.player.dash_flash_timer - dt).max(0.0);
    state.wave_banner_timer = (state.wave_banner_timer - dt).max(0.0);
    state.shake_timer = (state.shake_timer - dt).max(0.0);
    state.damage_flash_timer = (state.damage_flash_timer - dt).max(0.0);

    if let Some(popup) = state.active_card_popup.as_mut() {
        popup.timer -= dt;
        if popup.timer <= 0.0 {
            state.active_card_popup = None;
        }
    }

    // Passive HP regeneration from VitalityHeart & catalog health upgrades.
    if state.player.hp_regen_rate > 0.0 && state.player.hp < state.player.max_hp {
        state.player.hp_regen_progress += state.player.hp_regen_rate * dt;
        if state.player.hp_regen_progress >= 1.0 {
            state.player.hp_regen_progress -= 1.0;
            state.player.hp = (state.player.hp + 1).min(state.player.max_hp);
            let p = state.player.pos;
            spawn_colored_particles(state, p, ParticleKind::HealNova, [76, 246, 134], 6);
            state.push_toast("VITALITY REGEN! +1 HP", false);
        }
    } else {
        state.player.hp_regen_progress = 0.0;
    }

    // Auto-recharging energy shield from AegisBastion & catalog shield upgrades.
    if state.player.shield_regen_rate > 0.0 && state.player.shield < state.player.max_shield {
        state.player.shield_regen_progress += state.player.shield_regen_rate * dt;
        if state.player.shield_regen_progress >= 1.0 {
            state.player.shield_regen_progress -= 1.0;
            state.player.shield = (state.player.shield + 1).min(state.player.max_shield);
            let p = state.player.pos;
            spawn_colored_particles(state, p, ParticleKind::GrazeSpark, [72, 224, 255], 7);
            state.push_toast("AEGIS RECHARGED! +1 SHIELD", false);
        }
    } else {
        state.player.shield_regen_progress = 0.0;
    }

    if state.mult_timer > 0.0 {
        state.mult_timer = (state.mult_timer - dt).max(0.0);
        state.combo_timer = state.mult_timer;
        if state.mult_timer <= 0.0 {
            state.score_mult = 1.0;
            state.combo = 1;
            state.combo_timer = 0.0;
        }
    } else if state.combo_timer > 0.0 {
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
    let stride_w = state.player.power_weight(PowerupKind::PhantomStride);
    let wake_w = state.player.power_weight(PowerupKind::SlipstreamWake);
    let move_power_mult =
        (1.0 + 0.14 * stride_w + 0.12 * wake_w + state.player.bonus_speed_pct).min(2.45);
    let speed = spec.move_speed * speed_mult * move_power_mult;
    state.player.vel = dir.scale(speed);
    let raw_pos = state.player.pos + state.player.vel.scale(dt);
    state.player.pos = resolve_obstacle_collision(raw_pos, 0.55, &state.obstacles);

    // Movement powerup trails: Phantom Stride afterimages & Slipstream Afterburner fiery wake!
    if dir.len_sq() > 1e-4 {
        if stride_w > 0.0 && state.rng.chance(dt * 12.0) {
            let p = state.player.pos;
            spawn_colored_particles(state, p, ParticleKind::GrazeSpark, [88, 242, 232], 1);
        }
        if state.player.stack(PowerupKind::SlipstreamWake) > 0 {
            state.player.wake_timer -= dt;
            if state.player.wake_timer <= 0.0 {
                state.player.wake_timer = (0.36 - 0.03 * wake_w).max(0.16);
                let behind = state.player.pos - dir.scale(0.65);
                spawn_fire_patch(state, behind, 1.15 + 0.14 * wake_w, 2.4, false);
                trigger_env_with_color(state, behind, RainbowColor::Orange, 1.8);
            }
        }
    }

    // TargetLock smart optics continuously paint the nearest enemy with a glowing laser lock!
    if state.player.stack(PowerupKind::TargetLock) > 0 {
        let mut best_d = f32::INFINITY;
        let mut best_pos = None;
        for enemy in &state.enemies {
            let d = state.player.pos.dist_sq(enemy.pos);
            if d < best_d {
                best_d = d;
                best_pos = Some(enemy.pos);
            }
        }
        state.player.locked_target_pos = best_pos;
    } else {
        state.player.locked_target_pos = None;
    }

    state.player.orbit_angle = (state.player.orbit_angle + dt * 3.4) % TAU;
    let blade_speed = 5.4 + 0.45 * state.player.power_weight(PowerupKind::BloodScythe);
    state.player.blade_angle = (state.player.blade_angle - dt * blade_speed).rem_euclid(TAU);
}

fn update_wave_spawner(state: &mut GameState, dt: f32) {
    if state.wave_spawns_remaining == 0 && !state.wave_boss_pending {
        return;
    }

    state.spawn_timer -= dt;
    if state.spawn_timer > 0.0 {
        return;
    }

    if state.wave_boss_pending && state.wave_spawns_remaining <= 10 {
        state.wave_boss_pending = false;
        let profile = spawn_procedural_boss(state, None);
        state.push_toast(
            format!("BOSS: {} {}", profile.name, profile.mix_badge()),
            false,
        );
        // Wave 10+: Twin Procedural Boss nightmare!
        if state.wave >= 10 {
            let twin = spawn_procedural_boss(state, None);
            state.push_toast(
                format!("TWIN BOSS: {} {}", twin.name, twin.mix_badge()),
                false,
            );
        }
        state.shake_timer = 0.40;
    }

    if state.wave_spawns_remaining > 0 && state.enemies.len() < MAX_ACTIVE_ENEMIES {
        // Early waves spawn steady streams of weak Shamblers; Wave 3+ surges with multi-zombie packs!
        let pack_size: u32 = match state.wave {
            0..=1 => 2,
            2..=3 => 2,
            4..=5 => 3,
            _ => 4,
        }
        .min(state.wave_spawns_remaining)
        .min((MAX_ACTIVE_ENEMIES - state.enemies.len()) as u32);

        for _ in 0..pack_size {
            let kind = pick_enemy_kind(state);
            spawn_enemy(state, kind, None);
            state.wave_spawns_remaining -= 1;
        }

        let base_interval = match state.wave {
            0..=1 => 0.92,
            2 => 0.78,
            w => (0.76 * 0.87_f32.powi((w - 2).min(10) as i32)).max(0.20),
        };
        let overdrive_mult = if state.loadout.overdrive { 0.78 } else { 1.0 };
        state.spawn_timer = base_interval * overdrive_mult * state.rng.range_f32(0.8, 1.18);
    }
}

fn pick_enemy_kind(state: &mut GameState) -> EnemyKind {
    let roll = state.rng.next_f32();
    match state.wave {
        // Wave 1: Very easy start with lots of low-level Shamblers!
        1 => EnemyKind::Shambler,
        // Wave 2: Mostly Shamblers with a few Acid Spitters.
        2 => {
            if roll < 0.80 {
                EnemyKind::Shambler
            } else {
                EnemyKind::Spitter
            }
        }
        // Wave 3: Bloaters join + first Procedural Boss!
        3 => {
            if roll < 0.56 {
                EnemyKind::Shambler
            } else if roll < 0.80 {
                EnemyKind::Spitter
            } else {
                EnemyKind::Bloater
            }
        }
        // Wave 4: Screamers & Turrets enter the fray.
        4 => {
            if roll < 0.42 {
                EnemyKind::Shambler
            } else if roll < 0.65 {
                EnemyKind::Spitter
            } else if roll < 0.82 {
                EnemyKind::Bloater
            } else if roll < 0.94 {
                EnemyKind::Screamer
            } else {
                EnemyKind::NecroTurret
            }
        }
        // Wave 5+: Relentless high-threat elite mix.
        _ => {
            if roll < 0.28 {
                EnemyKind::Shambler
            } else if roll < 0.50 {
                EnemyKind::Spitter
            } else if roll < 0.70 {
                EnemyKind::Bloater
            } else if roll < 0.88 {
                EnemyKind::Screamer
            } else {
                EnemyKind::NecroTurret
            }
        }
    }
}

/// Spawns a procedurally generated boss based on the Master Drop Ledger and current Biome terrain,
/// mixing 2–3 of the 10 boss templates with a unique procedural name.
pub fn spawn_procedural_boss(
    state: &mut GameState,
    override_pos: Option<Vec2>,
) -> ProceduralBossProfile {
    let profile =
        generate_procedural_boss(&mut state.rng, state.biome, &state.drop_ledger, state.wave);
    spawn_enemy(state, profile.chassis, override_pos);
    if let Some(boss) = state.enemies.last_mut() {
        boss.hp *= profile.hp_mult;
        boss.max_hp = boss.hp;
        boss.boss_profile = Some(profile.clone());
    }
    profile
}

/// Spawns a torch-bearing zombie safely outside the player's immediate circle (or at `override_pos`).
pub fn spawn_enemy(state: &mut GameState, kind: EnemyKind, override_pos: Option<Vec2>) {
    let spec = enemy_spec(kind);
    let pos = override_pos.unwrap_or_else(|| pick_edge_spawn(state));
    let wave_hp_scale = wave_hp_multiplier(state.wave);
    let time_hp_scale = enemy_hp_time_multiplier(state.elapsed);
    let overdrive_scale = if state.loadout.overdrive { 1.15 } else { 1.0 };
    let hp = spec.base_hp * wave_hp_scale * time_hp_scale * overdrive_scale;
    let strafe_dir = if state.rng.chance(0.5) { 1.0 } else { -1.0 };

    let id = state.next_enemy_id;
    state.next_enemy_id = state.next_enemy_id.saturating_add(1);

    let initial_cooldown = if kind.is_boss() {
        1.0
    } else {
        spec.fire_cooldown * state.rng.range_f32(0.45, 0.95)
    };

    // Most zombies hold flickering torches so pools of torchlight stalk you through the darkness!
    let carries_torch = if kind.is_boss() {
        true
    } else {
        match kind {
            EnemyKind::NecroTurret | EnemyKind::Bloater => true,
            _ => state.rng.chance(0.84),
        }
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
        bleed_timer: 0.0,
        chill_timer: 0.0,
        strafe_dir,
        orbit_hit_cooldown: 0.0,
        carries_torch,
        torch_phase,
        cauterized: false,
        last_hit_color: None,
        boss_profile: None,
    });
}

fn pick_edge_spawn(state: &mut GameState) -> Vec2 {
    // Spawn on a ring just outside the player's active viewport anywhere on the 240x160 world!
    for _ in 0..10 {
        let angle = state.rng.range_f32(0.0, TAU);
        let dist = state.rng.range_f32(13.5, 19.5);
        let candidate = resolve_obstacle_collision(
            Vec2::new(
                (state.player.pos.x + angle.cos() * dist).clamp(1.2, ARENA_WIDTH - 1.2),
                (state.player.pos.y + angle.sin() * dist).clamp(1.2, ARENA_HEIGHT - 1.2),
            ),
            0.85,
            &state.obstacles,
        );
        if candidate.dist_sq(state.player.pos) > 64.0 {
            return candidate;
        }
    }
    // Safe fallback moving toward the center of the world from corner-camping players.
    let center = Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5);
    let away = (center - state.player.pos).normalized();
    let dir = if away.len_sq() > 1e-4 {
        away
    } else {
        Vec2::new(1.0, 0.0)
    };
    resolve_obstacle_collision(
        Vec2::new(
            (state.player.pos.x + dir.x * 15.0).clamp(1.2, ARENA_WIDTH - 1.2),
            (state.player.pos.y + dir.y * 15.0).clamp(1.2, ARENA_HEIGHT - 1.2),
        ),
        0.85,
        &state.obstacles,
    )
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
    let target_lock_w = state.player.power_weight(PowerupKind::TargetLock);
    let hollow_w = state.player.power_weight(PowerupKind::HollowPoint);
    let gatling_w = state.player.power_weight(PowerupKind::GatlingBarrel);
    let gatling_stacks = state.player.stack(PowerupKind::GatlingBarrel);
    let buckshot_stacks = state.player.stack(PowerupKind::BuckshotChoke);

    let focus_fire_bonus = if state.player.class == ClassId::Ranger && state.player.focus_active {
        1.20
    } else {
        1.0
    };
    let rate_mult = c_spec.fire_rate_mult
        * focus_fire_bonus
        * (1.0 + 0.22 * yellow_weight + 0.28 * gatling_w + state.player.bonus_rof_pct);
    state.player.fire_cooldown = (w_spec.fire_interval / rate_mult).max(0.045);
    state.player.shot_counter = state.player.shot_counter.wrapping_add(1);

    let split_stacks = state.player.stack(PowerupKind::SolarSplit);
    let bonus_pellet = if orange_weight >= 2.6 { 1 } else { 0 };
    let gatling_twin = usize::from(gatling_stacks >= 2);
    let total_pellets =
        usize::from(w_spec.pellets) + usize::from(split_stacks) + bonus_pellet + gatling_twin;
    let base_angle = aim_dir.angle();

    let speed_mult = 1.0 + 0.10 * yellow_weight + 0.15 * hollow_w;
    let time_dmg = time_damage_multiplier(state.elapsed);
    let light_relic_bonus = 1.0
        + 0.15 * f32::from(state.player.stack(PowerupKind::SolarCrown))
        + 0.20 * f32::from(state.player.stack(PowerupKind::Dawnbreaker));
    let damage_mult = (1.0 + 0.28 * red_weight)
        * (1.0 + 0.32 * hollow_w)
        * (1.0 + 0.22 * target_lock_w)
        * (1.0 + state.player.bonus_dmg_pct)
        * light_relic_bonus
        * time_dmg;
    let pierce = w_spec
        .base_pierce
        .saturating_add(state.player.stack(PowerupKind::VenomPierce));
    let bounces = w_spec
        .base_bounces
        .saturating_add(state.player.stack(PowerupKind::GlacialBounce));
    let chain_level = state.player.stack(PowerupKind::ArcHaste);
    let applies_burn = w_spec.applies_burn
        || state.player.stack(PowerupKind::CrimsonPower) > 0
        || state.player.stack(PowerupKind::HellfireNapalm) > 0;
    let applies_chill = state.player.stack(PowerupKind::GlacialBounce) > 0;
    let is_blade = state.player.weapon == WeaponId::Sawblade;
    let homing = w_spec.homing_strength
        + violet_weight * 1.6
        + target_lock_w * 3.4
        + state.player.bonus_homing;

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
            is_blade,
            is_rail: false,
            is_missile: false,
            chain_level,
            lifetime: w_spec.bullet_lifetime,
            is_spark: false,
            last_hit_enemy: None,
        });
    }

    // Gatling muzzle strobe flashes brighten the dark!
    if gatling_stacks > 0 && state.player.shot_counter.is_multiple_of(2) {
        let muzzle = state.player.pos + aim_dir.scale(0.8);
        spawn_colored_particles(state, muzzle, ParticleKind::FlameEmber, [255, 224, 92], 2);
    }

    // Trench Buckshot Choke: every 3rd volley erupts a heavy wide shotgun spread!
    if buckshot_stacks > 0 && state.player.shot_counter.is_multiple_of(3) {
        let buck_w = state.player.power_weight(PowerupKind::BuckshotChoke);
        let pellets = 2 + usize::from(buckshot_stacks);
        let spread = 0.68;
        for k in 0..pellets {
            if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                break;
            }
            let frac = (k as f32) / ((pellets.saturating_sub(1)).max(1) as f32) - 0.5;
            let angle = base_angle + frac * spread;
            state.player_bullets.push(PlayerBullet {
                pos: state.player.pos + Vec2::from_angle(angle).scale(0.65),
                vel: Vec2::from_angle(angle).scale(24.0 * speed_mult),
                damage: (11.5 + 3.2 * buck_w) * light_relic_bonus * time_dmg,
                weapon: WeaponId::Scattergun,
                color: Some(RainbowColor::Orange),
                pierce_left: 0,
                bounces_left: bounces,
                homing: target_lock_w * 1.2,
                applies_burn,
                applies_chill,
                is_blade: false,
                is_rail: false,
                is_missile: false,
                chain_level: 0,
                lifetime: 0.72,
                is_spark: false,
                last_hit_enemy: None,
            });
        }
        let muzzle = state.player.pos + aim_dir.scale(1.0);
        spawn_colored_particles(state, muzzle, ParticleKind::FlameEmber, [255, 168, 56], 6);
    }
}

/// Triggers periodic Razor Saw Volley, Inferno Nova, Seeker Micro-Missiles, and Railgun Slugs.
fn update_blade_and_fire_powers(state: &mut GameState, dt: f32) {
    let time_dmg = time_damage_multiplier(state.elapsed);
    let saw_stacks = state.player.stack(PowerupKind::SawVolley);
    if saw_stacks > 0 {
        state.player.saw_volley_timer -= dt;
        if state.player.saw_volley_timer <= 0.0 {
            let saw_w = state.player.power_weight(PowerupKind::SawVolley);
            let interval = (2.25 - 0.22 * saw_w).max(0.85);
            state.player.saw_volley_timer = interval;
            let count = 3 + usize::from(saw_stacks);
            let base = state.player.facing.angle();
            for k in 0..count {
                if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                    break;
                }
                let angle = base + (k as f32) * (TAU / (count as f32));
                state.player_bullets.push(PlayerBullet {
                    pos: state.player.pos + Vec2::from_angle(angle).scale(0.8),
                    vel: Vec2::from_angle(angle).scale(21.0),
                    damage: (22.0 + 5.0 * saw_w) * time_dmg,
                    weapon: WeaponId::Sawblade,
                    color: Some(RainbowColor::Orange),
                    pierce_left: 2 + saw_stacks / 2,
                    bounces_left: 2,
                    homing: 0.0,
                    applies_burn: state.player.stack(PowerupKind::HellfireNapalm) > 0,
                    applies_chill: false,
                    is_blade: true,
                    is_rail: false,
                    is_missile: false,
                    chain_level: 0,
                    lifetime: 2.6,
                    is_spark: false,
                    last_hit_enemy: None,
                });
            }
            spawn_colored_particles(
                state,
                state.player.pos,
                ParticleKind::BladeSlash,
                [255, 168, 86],
                8,
            );
        }
    }

    let nova_stacks = state.player.stack(PowerupKind::EmberNova);
    if nova_stacks > 0 {
        state.player.ember_nova_timer -= dt;
        if state.player.ember_nova_timer <= 0.0 {
            let nova_w = state.player.power_weight(PowerupKind::EmberNova);
            let interval = (3.4 - 0.30 * nova_w).max(1.35);
            state.player.ember_nova_timer = interval;
            let count = 8 + usize::from(nova_stacks) * 2;
            let origin = state.player.pos;
            for k in 0..count {
                if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                    break;
                }
                let angle = (k as f32) * (TAU / (count as f32)) + state.elapsed;
                state.player_bullets.push(PlayerBullet {
                    pos: origin + Vec2::from_angle(angle).scale(0.9),
                    vel: Vec2::from_angle(angle).scale(16.5),
                    damage: (16.0 + 4.5 * nova_w) * time_dmg,
                    weapon: WeaponId::CinderLance,
                    color: Some(RainbowColor::Yellow),
                    pierce_left: 1,
                    bounces_left: 0,
                    homing: 0.0,
                    applies_burn: true,
                    applies_chill: false,
                    is_blade: false,
                    is_rail: false,
                    is_missile: false,
                    chain_level: 0,
                    lifetime: 0.95,
                    is_spark: true,
                    last_hit_enemy: None,
                });
            }
            spawn_fire_patch(state, origin, 2.2 + 0.25 * nova_w, 4.5, false);
            trigger_env_with_color(state, origin, RainbowColor::Orange, 6.5);
            state.player.light_surge_timer = state.player.light_surge_timer.max(2.2);
            spawn_colored_particles(state, origin, ParticleKind::FlameEmber, [255, 198, 48], 14);
        }
    }

    // TRACKING: Seeker Micro-Missiles launch twisting heat-seeking salvos!
    let seeker_stacks = state.player.stack(PowerupKind::SeekerSwarm);
    if seeker_stacks > 0 {
        state.player.seeker_timer -= dt;
        if state.player.seeker_timer <= 0.0 && !state.enemies.is_empty() {
            let seeker_w = state.player.power_weight(PowerupKind::SeekerSwarm);
            state.player.seeker_timer = (2.05 - 0.18 * seeker_w).max(0.80);
            let count = 2 + usize::from(seeker_stacks);
            let base = state.player.facing.angle();
            let origin = state.player.pos;
            for k in 0..count {
                if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                    break;
                }
                let angle = base + ((k as f32) - (count as f32 - 1.0) * 0.5) * 0.65;
                state.player_bullets.push(PlayerBullet {
                    pos: origin + Vec2::from_angle(angle).scale(0.8),
                    vel: Vec2::from_angle(angle).scale(19.0),
                    damage: (18.5 + 5.2 * seeker_w) * time_dmg,
                    weapon: WeaponId::VoltCoil,
                    color: Some(RainbowColor::Blue),
                    pierce_left: 0,
                    bounces_left: 0,
                    homing: 11.5,
                    applies_burn: false,
                    applies_chill: true,
                    is_blade: false,
                    is_rail: false,
                    is_missile: true,
                    chain_level: 0,
                    lifetime: 2.8,
                    is_spark: false,
                    last_hit_enemy: None,
                });
            }
            spawn_colored_particles(state, origin, ParticleKind::GrazeSpark, [72, 228, 255], 7);
        }
    }

    // FIREARM: Hyper-Velocity Rail Slug fires a blinding high-pierce rail bolt!
    let rail_stacks = state.player.stack(PowerupKind::RailSlug);
    if rail_stacks > 0 {
        state.player.rail_timer -= dt;
        if state.player.rail_timer <= 0.0 {
            if let Some(aim_dir) = nearest_enemy_direction(state) {
                let rail_w = state.player.power_weight(PowerupKind::RailSlug);
                state.player.rail_timer = (2.65 - 0.24 * rail_w).max(1.05);
                if state.player_bullets.len() < MAX_PLAYER_BULLETS {
                    let origin = state.player.pos + aim_dir.scale(0.8);
                    state.player_bullets.push(PlayerBullet {
                        pos: origin,
                        vel: aim_dir.scale(44.0),
                        damage: (42.0 + 14.0 * rail_w) * time_dmg,
                        weapon: WeaponId::Carbine,
                        color: Some(RainbowColor::Blue),
                        pierce_left: 6 + rail_stacks,
                        bounces_left: 0,
                        homing: 0.0,
                        applies_burn: false,
                        applies_chill: true,
                        is_blade: false,
                        is_rail: true,
                        is_missile: false,
                        chain_level: 1,
                        lifetime: 0.90,
                        is_spark: false,
                        last_hit_enemy: None,
                    });
                    state.player.light_surge_timer = state.player.light_surge_timer.max(1.2);
                    spawn_colored_particles(
                        state,
                        origin,
                        ParticleKind::LightningArc,
                        [156, 240, 255],
                        8,
                    );
                }
            }
        }
    }
}

/// Updates autonomous `EchoDrones` hunter-seeker drones that chase & zap zombies independently.
fn update_drones(state: &mut GameState, dt: f32) {
    let target_count = usize::from(state.player.stack(PowerupKind::EchoDrones)).min(MAX_DRONES);
    while state.drones.len() < target_count {
        let idx = state.drones.len();
        let phase = (idx as f32) * (TAU / target_count.max(1) as f32);
        let offset = Vec2::from_angle(phase).scale(2.8);
        state.drones.push(Drone {
            pos: state.player.pos + offset,
            vel: Vec2::ZERO,
            fire_timer: 0.35 + (idx as f32) * 0.15,
            orbit_phase: phase,
        });
    }
    if state.drones.len() > target_count {
        state.drones.truncate(target_count);
    }
    if state.drones.is_empty() {
        return;
    }

    let drone_w = state.player.power_weight(PowerupKind::EchoDrones);
    let time_dmg = time_damage_multiplier(state.elapsed);
    let fire_interval = (0.72 - 0.06 * drone_w).max(0.32);
    let mut shots: Vec<(Vec2, Vec2)> = Vec::new();

    for idx in 0..state.drones.len() {
        state.drones[idx].orbit_phase = (state.drones[idx].orbit_phase + dt * 2.4) % TAU;
        let d_pos = state.drones[idx].pos;

        // Pick closest zombie within 22 units of the player, otherwise escort player.
        let mut best_enemy: Option<Vec2> = None;
        let mut best_d = 22.0 * 22.0;
        for enemy in &state.enemies {
            let dist_player = state.player.pos.dist_sq(enemy.pos);
            if dist_player < best_d {
                let d_drone = d_pos.dist_sq(enemy.pos);
                if d_drone < best_d {
                    best_d = d_drone;
                    best_enemy = Some(enemy.pos);
                }
            }
        }

        let desired_pos = if let Some(target) = best_enemy {
            target + Vec2::from_angle(state.drones[idx].orbit_phase).scale(4.2)
        } else {
            state.player.pos + Vec2::from_angle(state.drones[idx].orbit_phase).scale(3.4)
        };
        let delta = desired_pos - d_pos;
        let move_dir = delta.normalized();
        let speed = if delta.len() > 0.4 { 15.5 } else { 4.0 };
        state.drones[idx].vel = move_dir.scale(speed);
        let next = d_pos + state.drones[idx].vel.scale(dt);
        state.drones[idx].pos = Vec2::new(
            next.x.clamp(WALL_MARGIN, ARENA_WIDTH - WALL_MARGIN),
            next.y.clamp(WALL_MARGIN, ARENA_HEIGHT - WALL_MARGIN),
        );

        state.drones[idx].fire_timer -= dt;
        if state.drones[idx].fire_timer <= 0.0 {
            if let Some(target) = best_enemy {
                let aim = (target - state.drones[idx].pos).normalized();
                if aim.len_sq() > 1e-4 {
                    shots.push((state.drones[idx].pos, aim));
                    state.drones[idx].fire_timer = fire_interval;
                }
            } else {
                state.drones[idx].fire_timer = 0.2;
            }
        }
    }

    for (origin, aim) in shots {
        if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
            break;
        }
        state.player_bullets.push(PlayerBullet {
            pos: origin,
            vel: aim.scale(26.0),
            damage: (11.5 + 3.0 * drone_w) * time_dmg,
            weapon: WeaponId::VoltCoil,
            color: Some(RainbowColor::Yellow),
            pierce_left: 0,
            bounces_left: 0,
            homing: 4.5,
            applies_burn: false,
            applies_chill: false,
            is_blade: false,
            is_rail: false,
            is_missile: false,
            chain_level: 0,
            lifetime: 1.25,
            is_spark: true,
            last_hit_enemy: None,
        });
    }
}

/// Deposits a persistent crimson blood splatter on the ground and sprays arterial droplets.
pub fn spawn_blood_splatter(state: &mut GameState, pos: Vec2, heavy: bool) {
    let decal_count = if heavy { 2 } else { 1 };
    for _ in 0..decal_count {
        if state.blood_decals.len() >= MAX_BLOOD_DECALS {
            state.blood_decals.remove(0);
        }
        let jitter = Vec2::new(
            state.rng.range_f32(-0.55, 0.55),
            state.rng.range_f32(-0.55, 0.55),
        );
        let p = Vec2::new(
            (pos.x + jitter.x).clamp(0.8, ARENA_WIDTH - 0.8),
            (pos.y + jitter.y).clamp(0.8, ARENA_HEIGHT - 0.8),
        );
        let radius = if heavy {
            state.rng.range_f32(0.55, 1.15)
        } else {
            state.rng.range_f32(0.32, 0.68)
        };
        let shade = state.rng.gen_index(3) as u8;
        state.blood_decals.push(BloodDecal {
            pos: p,
            radius,
            shade,
        });
    }
    let droplets = if heavy { 9 } else { 4 };
    spawn_colored_particles(state, pos, ParticleKind::BloodDrop, [214, 18, 38], droplets);
}

/// Spawns a blazing ground fire pool that illuminates the darkness and roasts targets.
pub fn spawn_fire_patch(
    state: &mut GameState,
    pos: Vec2,
    radius: f32,
    duration: f32,
    hurts_player: bool,
) {
    if state.fire_patches.len() >= MAX_FIRE_PATCHES {
        state.fire_patches.remove(0);
    }
    let p = Vec2::new(
        pos.x.clamp(1.0, ARENA_WIDTH - 1.0),
        pos.y.clamp(1.0, ARENA_HEIGHT - 1.0),
    );
    state.fire_patches.push(FirePatch {
        pos: p,
        radius,
        lifetime: duration,
        max_lifetime: duration,
        tick_timer: 0.08,
        hurts_player,
    });
    spawn_colored_particles(state, p, ParticleKind::FlameEmber, [255, 148, 36], 5);
}

fn update_fire_patches(state: &mut GameState, dt: f32) {
    let time_dmg = time_damage_multiplier(state.elapsed);
    let napalm_w = state.player.power_weight(PowerupKind::HellfireNapalm);
    let mut ember_spawns = Vec::new();
    let mut i = 0;
    while i < state.fire_patches.len() {
        state.fire_patches[i].lifetime -= dt;
        if state.fire_patches[i].lifetime <= 0.0 {
            state.fire_patches.swap_remove(i);
            continue;
        }
        state.fire_patches[i].tick_timer -= dt;
        let fp = state.fire_patches[i];
        if state.rng.chance(dt * 7.0) {
            let jitter = Vec2::new(
                state.rng.range_f32(-fp.radius * 0.7, fp.radius * 0.7),
                state.rng.range_f32(-fp.radius * 0.7, fp.radius * 0.7),
            );
            ember_spawns.push(fp.pos + jitter);
        }
        if fp.tick_timer <= 0.0 {
            state.fire_patches[i].tick_timer = 0.25;
            let r_sq = (fp.radius + 0.5) * (fp.radius + 0.5);
            if fp.hurts_player {
                if state.player.pos.dist_sq(fp.pos) <= fp.radius * fp.radius {
                    damage_player(state);
                }
            } else {
                let tick_dmg = (10.5 + 3.2 * napalm_w) * time_dmg;
                for ei in 0..state.enemies.len() {
                    if state.enemies[ei].pos.dist_sq(fp.pos) <= r_sq {
                        apply_damage_to_enemy(
                            state,
                            ei,
                            tick_dmg,
                            true,
                            false,
                            Some(RainbowColor::Orange),
                        );
                    }
                }
            }
        }
        i += 1;
    }
    for ep in ember_spawns {
        spawn_colored_particles(state, ep, ParticleKind::FlameEmber, [255, 178, 48], 1);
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

        // Green ammo, fire ammo, missiles, and rail slugs leave glowing luminous trails!
        if state.player_bullets[i].is_rail && state.rng.chance(dt * 45.0) {
            spawn_colored_particles(
                state,
                new_pos,
                ParticleKind::LightningArc,
                [156, 240, 255],
                1,
            );
        } else if state.player_bullets[i].is_missile && state.rng.chance(dt * 18.0) {
            spawn_colored_particles(state, new_pos, ParticleKind::GrazeSpark, [68, 224, 255], 1);
        } else if state.player_bullets[i].color == Some(RainbowColor::Green)
            && state.rng.chance(dt * 8.0)
        {
            spawn_colored_particles(
                state,
                new_pos,
                ParticleKind::SporeGlow,
                RainbowColor::Green.rgb(),
                1,
            );
        } else if state.player_bullets[i].applies_burn && state.rng.chance(dt * 9.0) {
            spawn_colored_particles(state, new_pos, ParticleKind::FlameEmber, [255, 162, 42], 1);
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

        // Solid dungeon obstacles block normal bullets and ricochet bouncing shots!
        // Hypersonic rail slugs punch straight through stone walls.
        if !remove && !state.player_bullets[i].is_rail {
            let b_pos = state.player_bullets[i].pos;
            if let Some(normal) = bullet_hits_obstacle(b_pos, 0.22, &state.obstacles) {
                if state.player_bullets[i].bounces_left > 0 {
                    let v = state.player_bullets[i].vel;
                    let dot = v.x * normal.x + v.y * normal.y;
                    if dot < 0.0 {
                        state.player_bullets[i].vel =
                            Vec2::new(v.x - 2.0 * dot * normal.x, v.y - 2.0 * dot * normal.y);
                    } else if normal.x.abs() >= normal.y.abs() {
                        state.player_bullets[i].vel.x = -v.x;
                    } else {
                        state.player_bullets[i].vel.y = -v.y;
                    }
                    state.player_bullets[i].pos = resolve_obstacle_collision(
                        b_pos + normal.scale(0.28),
                        0.24,
                        &state.obstacles,
                    );
                    state.player_bullets[i].bounces_left -= 1;
                    state.player_bullets[i].last_hit_enemy = None;
                    let rgb = state.player_bullets[i]
                        .color
                        .map_or([220, 232, 248], RainbowColor::rgb);
                    spawn_colored_particles(state, b_pos, ParticleKind::HitSpark, rgb, 3);
                } else {
                    spawn_colored_particles(
                        state,
                        b_pos,
                        ParticleKind::HitSpark,
                        [178, 192, 196],
                        2,
                    );
                    remove = true;
                }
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
                let hit_r = enemy.radius
                    + if state.player_bullets[i].is_blade {
                        0.55
                    } else if state.player_bullets[i].is_rail {
                        0.48
                    } else {
                        0.35
                    };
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
                let is_blade = state.player_bullets[i].is_blade;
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

                // Blades inflict heavy bleeding & spray fountains of blood!
                if is_blade {
                    if enemy_idx < state.enemies.len() {
                        state.enemies[enemy_idx].bleed_timer = 3.5;
                    }
                    spawn_blood_splatter(state, enemy_pos, true);
                    spawn_colored_particles(
                        state,
                        enemy_pos,
                        ParticleKind::BladeSlash,
                        [255, 86, 102],
                        4,
                    );
                } else if state.rng.chance(0.45) {
                    spawn_blood_splatter(state, enemy_pos, false);
                }

                // Hellfire Napalm ignites roaring ground fire pools on hits!
                let napalm = state.player.stack(PowerupKind::HellfireNapalm);
                if napalm > 0 && state.rng.chance(0.28 + 0.08 * f32::from(napalm)) {
                    spawn_fire_patch(
                        state,
                        enemy_pos,
                        1.55 + 0.20 * f32::from(napalm),
                        4.2,
                        false,
                    );
                }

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
    let time_dmg = time_damage_multiplier(state.elapsed);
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
                let r_sq = (feat.radius + 1.1) * (feat.radius + 1.1);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.hp -= 16.0 * time_dmg * dt;
                        enemy.burn_timer = enemy.burn_timer.max(2.0);
                    }
                }
            }
            EnvFeatureState::Electrified => {
                if feat.action_cooldown <= 0.0 {
                    feat.action_cooldown = 0.45;
                    electric_pulses.push(feat.pos);
                    let r_sq = (feat.radius + 1.4) * (feat.radius + 1.4);
                    for enemy in &mut state.enemies {
                        if enemy.pos.dist_sq(feat.pos) <= r_sq {
                            enemy.hp -= 14.0 * time_dmg;
                            enemy.hit_flash = 0.14;
                            enemy.fire_timer += 0.25;
                        }
                    }
                }
            }
            EnvFeatureState::Frozen => {
                let r_sq = (feat.radius + 1.2) * (feat.radius + 1.2);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.chill_timer = enemy.chill_timer.max(2.6);
                    }
                }
            }
            EnvFeatureState::Bloomed => {
                let r_sq = (feat.radius + 1.4) * (feat.radius + 1.4);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.chill_timer = enemy.chill_timer.max(1.8);
                        enemy.hp -= 8.0 * time_dmg * dt;
                    }
                }
            }
            EnvFeatureState::VoidRift => {
                rune_pulls.push(feat.pos);
                let r_sq = (feat.radius + 1.5) * (feat.radius + 1.5);
                for enemy in &mut state.enemies {
                    if enemy.pos.dist_sq(feat.pos) <= r_sq {
                        enemy.hp -= 11.0 * time_dmg * dt;
                    }
                }
            }
            EnvFeatureState::Refracting(color) => {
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

    if !rune_pulls.is_empty() {
        for pickup in &mut state.pickups {
            let dir = (state.player.pos - pickup.pos).normalized();
            pickup.pos = pickup.pos + dir.scale(5.5 * dt);
        }
    }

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
                damage: 16.0 * time_dmg,
                weapon: state.player.weapon,
                color: Some(color),
                pierce_left: 1,
                bounces_left: 1,
                homing: 1.5,
                applies_burn: color == RainbowColor::Red,
                applies_chill: color == RainbowColor::Blue,
                is_blade: false,
                is_rail: false,
                is_missile: false,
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
            state.enemies[i].hp -= 10.5 * time_damage_multiplier(state.elapsed) * dt;
            if state.rng.chance(dt * 5.0) {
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

        if state.enemies[i].bleed_timer > 0.0 {
            state.enemies[i].bleed_timer = (state.enemies[i].bleed_timer - dt).max(0.0);
            state.enemies[i].hp -= 13.5 * time_damage_multiplier(state.elapsed) * dt;
            if state.rng.chance(dt * 6.5) {
                let p = state.enemies[i].pos;
                spawn_colored_particles(state, p, ParticleKind::BloodDrop, [214, 18, 38], 1);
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
                if dist > 11.5 {
                    dir
                } else {
                    Vec2::ZERO
                }
            }
            EnemyKind::BossMarrowKing => {
                let target = Vec2::new(
                    (state.player.pos.x + (state.elapsed * 0.7).cos() * 8.5)
                        .clamp(3.0, ARENA_WIDTH - 3.0),
                    (state.player.pos.y - 5.5 + (state.elapsed * 0.9).sin() * 3.5)
                        .clamp(3.0, ARENA_HEIGHT - 3.0),
                );
                let delta = target - state.enemies[i].pos;
                if delta.len() > 0.6 {
                    delta.normalized()
                } else {
                    Vec2::ZERO
                }
            }
            EnemyKind::BossPyreJuggernaut => {
                // Relentlessly stalks and charges the player, leaving scorching fire pools behind!
                if state.rng.chance(dt * 1.4) {
                    let fp = state.enemies[i].pos;
                    spawn_fire_patch(state, fp, 1.85, 3.6, true);
                }
                let tangent = Vec2::new(-dir.y, dir.x).scale(state.enemies[i].strafe_dir * 0.30);
                (dir + tangent).normalized()
            }
            EnemyKind::BossPlagueArchon => {
                // Circles menacingly at mid-range weaving dense twin bullet-hell curtains.
                let tangent = Vec2::new(-dir.y, dir.x).scale(state.enemies[i].strafe_dir);
                if dist > 9.5 {
                    (dir.scale(0.7) + tangent.scale(0.6)).normalized()
                } else if dist < 6.0 {
                    (dir.scale(-0.5) + tangent.scale(0.8)).normalized()
                } else {
                    tangent
                }
            }
        };

        // Procedural boss template movement flair (e.g., PyreButcher fire trail on any chassis).
        let (boss_speed_mult, has_pyre_trail) =
            if let Some(ref prof) = state.enemies[i].boss_profile {
                (
                    prof.speed_mult,
                    prof.templates.contains(&BossTemplate::PyreButcher)
                        && state.enemies[i].kind != EnemyKind::BossPyreJuggernaut,
                )
            } else {
                (1.0, false)
            };
        if has_pyre_trail && state.rng.chance(dt * 1.1) {
            let fp = state.enemies[i].pos;
            spawn_fire_patch(state, fp, 1.75, 3.2, true);
        }

        let speed = spec.speed * slowed * boss_speed_mult;
        state.enemies[i].vel = move_dir.scale(speed);
        let next_pos = state.enemies[i].pos + state.enemies[i].vel.scale(dt);
        let enemy_rad = state.enemies[i].radius.min(0.85);
        state.enemies[i].pos = resolve_obstacle_collision(next_pos, enemy_rad, &state.obstacles);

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

fn fire_procedural_boss_template(
    state: &mut GameState,
    idx: usize,
    tpl: BossTemplate,
    enemy_pos: Vec2,
    to_player_angle: f32,
    overdrive_speed: f32,
) {
    let phase = state.enemies[idx].pattern_phase;
    let base = state.enemies[idx].pattern_angle;
    match tpl {
        BossTemplate::MarrowSpiral => {
            for arm in 0..6 {
                let angle = base + (arm as f32) * (TAU / 6.0);
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(7.6 * overdrive_speed),
                    EnemyBulletStyle::Boss,
                );
            }
            state.enemies[idx].pattern_angle = (base + 0.30) % TAU;
            state.enemies[idx].fire_timer = 0.58;
        }
        BossTemplate::PyreButcher => {
            for k in -3..=3 {
                let angle = to_player_angle + (k as f32) * 0.14;
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(10.0 * overdrive_speed),
                    EnemyBulletStyle::Turret,
                );
            }
            spawn_fire_patch(state, enemy_pos, 2.2, 4.0, true);
            state.enemies[idx].fire_timer = 0.85;
        }
        BossTemplate::ArchonCurtain => {
            let dir_sign = if phase.is_multiple_of(2) { 1.0 } else { -1.0 };
            for arm in 0..8 {
                let angle = base + (arm as f32) * (TAU / 8.0);
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(8.2 * overdrive_speed),
                    EnemyBulletStyle::Spiral,
                );
            }
            state.enemies[idx].pattern_angle = (base + 0.28 * dir_sign).rem_euclid(TAU);
            state.enemies[idx].fire_timer = 0.52;
        }
        BossTemplate::SawReaper => {
            for k in -4..=4 {
                let angle = to_player_angle + (k as f32) * 0.17;
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(10.8 * overdrive_speed),
                    EnemyBulletStyle::Boss,
                );
            }
            spawn_blood_splatter(state, enemy_pos, true);
            state.enemies[idx].fire_timer = 0.78;
        }
        BossTemplate::StormConduit => {
            for arm in 0..4 {
                let angle = base + (arm as f32) * (TAU / 4.0);
                for tier in [7.2_f32, 10.6_f32] {
                    spawn_enemy_bullet(
                        state,
                        enemy_pos,
                        Vec2::from_angle(angle).scale(tier * overdrive_speed),
                        EnemyBulletStyle::Turret,
                    );
                }
            }
            state.enemies[idx].pattern_angle = (base + 0.42) % TAU;
            spawn_colored_particles(
                state,
                enemy_pos,
                ParticleKind::LightningArc,
                [255, 232, 64],
                5,
            );
            state.enemies[idx].fire_timer = 0.62;
        }
        BossTemplate::FrostWarden => {
            for k in 0..12 {
                let angle = base + (k as f32) * (TAU / 12.0);
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(6.8 * overdrive_speed),
                    EnemyBulletStyle::Spiral,
                );
            }
            state.enemies[idx].pattern_angle = (base + 0.26) % TAU;
            state.enemies[idx].fire_timer = 0.82;
        }
        BossTemplate::PlagueBroodmother => {
            for k in -2..=2 {
                let angle = to_player_angle + (k as f32) * 0.22;
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(8.6 * overdrive_speed),
                    EnemyBulletStyle::Acid,
                );
            }
            if state.enemies.len() < 24 {
                let summon = if phase.is_multiple_of(2) {
                    EnemyKind::Bloater
                } else {
                    EnemyKind::Screamer
                };
                spawn_enemy(state, summon, Some(enemy_pos + Vec2::new(1.8, -1.0)));
            }
            state.enemies[idx].fire_timer = 1.05;
        }
        BossTemplate::VoidStalker => {
            // Phase-skips to a flank around the player and fires a tight violet fan!
            let blink_angle = to_player_angle + PI + state.rng.range_f32(-0.9, 0.9);
            let target = Vec2::new(
                (state.player.pos.x + blink_angle.cos() * 9.0).clamp(3.0, ARENA_WIDTH - 3.0),
                (state.player.pos.y + blink_angle.sin() * 9.0).clamp(3.0, ARENA_HEIGHT - 3.0),
            );
            state.enemies[idx].pos = target;
            spawn_colored_particles(state, target, ParticleKind::Shockwave, [166, 92, 255], 8);
            let aim = (state.player.pos - target).angle();
            for k in -2..=2 {
                let angle = aim + (k as f32) * 0.13;
                spawn_enemy_bullet(
                    state,
                    target,
                    Vec2::from_angle(angle).scale(11.4 * overdrive_speed),
                    EnemyBulletStyle::Bloat,
                );
            }
            state.enemies[idx].fire_timer = 0.95;
        }
        BossTemplate::SiegeJuggernaut => {
            for k in 0..18 {
                let angle = base + (k as f32) * (TAU / 18.0);
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(6.4 * overdrive_speed),
                    EnemyBulletStyle::Boss,
                );
            }
            state.enemies[idx].pattern_angle = (base + 0.18) % TAU;
            state.enemies[idx].fire_timer = 1.02;
        }
        BossTemplate::SolarEclipse => {
            for k in 0..14 {
                let angle = base + (k as f32) * (TAU / 14.0);
                spawn_enemy_bullet(
                    state,
                    enemy_pos,
                    Vec2::from_angle(angle).scale(8.8 * overdrive_speed),
                    EnemyBulletStyle::Turret,
                );
            }
            state.enemies[idx].pattern_angle = (base - 0.24).rem_euclid(TAU);
            spawn_colored_particles(
                state,
                enemy_pos,
                ParticleKind::FlameEmber,
                [255, 224, 108],
                6,
            );
            state.enemies[idx].fire_timer = 0.74;
        }
    }
    state.enemies[idx].pattern_phase = phase.wrapping_add(1);
}

fn fire_enemy_pattern(state: &mut GameState, idx: usize) {
    let enemy_pos = state.enemies[idx].pos;
    let kind = state.enemies[idx].kind;
    let spec = enemy_spec(kind);
    let to_player_angle = (state.player.pos - enemy_pos).angle();
    let overdrive_speed = if state.loadout.overdrive { 1.15 } else { 1.0 };
    let early_round_boss = kind.is_boss() && state.wave <= 6;

    // Early-round bosses (Wave <= 6) skip shooting on odd phases so players aren't overwhelmed
    // by boss gunfire early on — stalking & pressuring instead of bullet-spamming!
    if early_round_boss && !state.enemies[idx].pattern_phase.is_multiple_of(2) {
        state.enemies[idx].pattern_phase = state.enemies[idx].pattern_phase.wrapping_add(1);
        state.enemies[idx].fire_timer = 1.65;
        return;
    }

    // Procedurally mixed bosses rotate cleanly through their 2–3 combined BossTemplates!
    if let Some(tpl) = state.enemies[idx].boss_profile.as_ref().and_then(|p| {
        if p.templates.is_empty() {
            None
        } else {
            let phase = state.enemies[idx].pattern_phase as usize;
            Some(p.templates[phase % p.templates.len()])
        }
    }) {
        fire_procedural_boss_template(state, idx, tpl, enemy_pos, to_player_angle, overdrive_speed);
        if early_round_boss {
            state.enemies[idx].fire_timer *= 2.15;
        }
        return;
    }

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
                            Vec2::from_angle(angle).scale(7.4 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    state.enemies[idx].pattern_angle = (base + 0.28) % TAU;
                    state.enemies[idx].fire_timer = 0.56;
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
                    state.enemies[idx].fire_timer = 1.0;
                }
                _ => {
                    for k in -2..=2 {
                        let angle = to_player_angle + (k as f32) * 0.17;
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(9.6 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    if state.enemies.len() < 18 {
                        spawn_enemy(
                            state,
                            EnemyKind::Shambler,
                            Some(enemy_pos + Vec2::new(1.5, 0.5)),
                        );
                    }
                    state.enemies[idx].fire_timer = 1.05;
                }
            }
            state.enemies[idx].pattern_phase = phase.wrapping_add(1);
        }
        EnemyKind::BossPyreJuggernaut => {
            let phase = state.enemies[idx].pattern_phase;
            let base = state.enemies[idx].pattern_angle;
            match phase % 3 {
                0 => {
                    // Colossal blazing cleaver wave aimed toward the player.
                    for k in -3..=3 {
                        let angle = to_player_angle + (k as f32) * 0.14;
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(10.2 * overdrive_speed),
                            EnemyBulletStyle::Turret,
                        );
                    }
                    spawn_fire_patch(state, enemy_pos, 2.3, 4.2, true);
                    state.enemies[idx].fire_timer = 0.85;
                }
                1 => {
                    // Expanding 14-bolt inferno ring.
                    for k in 0..14 {
                        let angle = base + (k as f32) * (TAU / 14.0);
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(7.6 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    state.enemies[idx].pattern_angle = (base + 0.22) % TAU;
                    state.enemies[idx].fire_timer = 0.92;
                }
                _ => {
                    // Summons burning Bloater + Shambler vanguard.
                    if state.enemies.len() < 22 {
                        spawn_enemy(
                            state,
                            EnemyKind::Bloater,
                            Some(enemy_pos + Vec2::new(2.0, -1.0)),
                        );
                        spawn_enemy(
                            state,
                            EnemyKind::Shambler,
                            Some(enemy_pos + Vec2::new(-2.0, 1.0)),
                        );
                    }
                    state.enemies[idx].fire_timer = 1.15;
                }
            }
            state.enemies[idx].pattern_phase = phase.wrapping_add(1);
        }
        EnemyKind::BossPlagueArchon => {
            let phase = state.enemies[idx].pattern_phase;
            let base = state.enemies[idx].pattern_angle;
            match phase % 4 {
                0 | 1 => {
                    // Counter-rotating twin 8-arm bullet-hell spirals!
                    let dir_sign = if phase.is_multiple_of(2) { 1.0 } else { -1.0 };
                    for arm in 0..8 {
                        let angle = base + (arm as f32) * (TAU / 8.0);
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(8.4 * overdrive_speed),
                            EnemyBulletStyle::Spiral,
                        );
                    }
                    state.enemies[idx].pattern_angle = (base + 0.26 * dir_sign).rem_euclid(TAU);
                    state.enemies[idx].fire_timer = 0.44;
                }
                2 => {
                    // 16-shot radial crimsonnova + aimed 5-way sniper lance.
                    for k in 0..16 {
                        let angle = base + (k as f32) * (TAU / 16.0);
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(7.0 * overdrive_speed),
                            EnemyBulletStyle::Boss,
                        );
                    }
                    for k in -2..=2 {
                        let angle = to_player_angle + (k as f32) * 0.12;
                        spawn_enemy_bullet(
                            state,
                            enemy_pos,
                            Vec2::from_angle(angle).scale(11.4 * overdrive_speed),
                            EnemyBulletStyle::Bloat,
                        );
                    }
                    state.enemies[idx].fire_timer = 0.90;
                }
                _ => {
                    if state.enemies.len() < 24 {
                        spawn_enemy(
                            state,
                            EnemyKind::Screamer,
                            Some(enemy_pos + Vec2::new(1.8, 1.2)),
                        );
                    }
                    state.enemies[idx].fire_timer = 0.85;
                }
            }
            state.enemies[idx].pattern_phase = phase.wrapping_add(1);
        }
    }
    if early_round_boss {
        state.enemies[idx].fire_timer *= 2.15;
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

    // Escalate early-hit score multiplier BEFORE awarding kill points so fast kills pay off!
    let base_mult_gain = if dead.kind.is_boss() { 1.5 } else { 0.45 };
    register_multiplier_hit(state, base_mult_gain);

    let overdrive_mult = if state.loadout.overdrive { 2.0 } else { 1.0 };
    let score_gain = ((spec.score as f32) * state.score_mult * overdrive_mult).round() as u64;
    state.summary.score = state.summary.score.saturating_add(score_gain);

    let burst_rgb = dead
        .last_hit_color
        .map_or([102, 214, 96], RainbowColor::rgb);
    spawn_colored_particles(state, dead.pos, ParticleKind::ZombieBurst, burst_rgb, 6);
    // Every kill leaves a bloody gore splatter — massive if bleeding, hollow-point, or boss!
    let heavy_gore = dead.bleed_timer > 0.0
        || dead.kind.is_boss()
        || state.player.stack(PowerupKind::HollowPoint) > 0;
    spawn_blood_splatter(state, dead.pos, heavy_gore);

    // Hellfire Napalm leaves roaring fire pools on slain enemies!
    let napalm = state.player.stack(PowerupKind::HellfireNapalm);
    if napalm > 0 && state.rng.chance(0.45 + 0.10 * f32::from(napalm)) {
        spawn_fire_patch(state, dead.pos, 1.65 + 0.25 * f32::from(napalm), 4.6, false);
    }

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

    // Pyro passive: Wildfire — burning zombies explode into 4 lit orange/red ember sparks + fire pool!
    if state.player.class == ClassId::Pyro && dead.burn_timer > 0.0 {
        spawn_fire_patch(state, dead.pos, 1.5, 3.2, false);
        for k in 0..4 {
            if state.player_bullets.len() >= MAX_PLAYER_BULLETS {
                break;
            }
            let angle = (k as f32) * (TAU / 4.0) + 0.4;
            state.player_bullets.push(PlayerBullet {
                pos: dead.pos,
                vel: Vec2::from_angle(angle).scale(16.0),
                damage: 12.0 * time_damage_multiplier(state.elapsed),
                weapon: state.player.weapon,
                color: Some(RainbowColor::Orange),
                pierce_left: 0,
                bounces_left: 0,
                homing: 0.0,
                applies_burn: true,
                applies_chill: false,
                is_blade: false,
                is_rail: false,
                is_missile: false,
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

    // Boss death rewards & bullet clear (applies to all procedural & classic Boss archetypes!).
    if dead.kind.is_boss() {
        state.summary.bosses_defeated = state.summary.bosses_defeated.saturating_add(1);
        state.enemy_bullets.clear();
        state.shake_timer = 0.60;
        state.player.light_surge_timer = 4.5;
        spawn_colored_particles(state, dead.pos, ParticleKind::Shockwave, [255, 212, 59], 16);
        let b_name = dead
            .boss_profile
            .as_ref()
            .map_or_else(|| spec.name.to_uppercase(), |p| p.name.clone());
        state.push_toast(format!("{b_name} FALLS! +3 POWERUP DROPS!"), false);
        for (idx, offset) in [
            Vec2::new(-1.4, 0.0),
            Vec2::new(0.0, 0.8),
            Vec2::new(1.4, 0.0),
        ]
        .iter()
        .enumerate()
        {
            // Bosses have a small bonus chance on drop #2 to drop a Very Rare Light Relic!
            let kind = if idx == 1 && state.rng.chance(0.22) {
                if state.rng.chance(0.60) {
                    PowerupKind::SolarCrown
                } else {
                    PowerupKind::Dawnbreaker
                }
            } else {
                roll_powerup_kind(state)
            };
            spawn_pickup(state, dead.pos + *offset, kind);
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
    let orb_dmg = 14.0
        * (1.0 + 0.18 * state.player.power_weight(PowerupKind::AstralOrbit))
        * time_damage_multiplier(state.elapsed);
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

/// Sweeps whirling crimson Blood Scythes around the player, cleaving hordes & spraying blood!
fn update_blood_blades(state: &mut GameState, _dt: f32) {
    let blades = state.player.blade_positions();
    if blades.is_empty() {
        return;
    }
    let blade_w = state.player.power_weight(PowerupKind::BloodScythe);
    let blade_dmg = (18.0 + 6.5 * blade_w) * time_damage_multiplier(state.elapsed);
    for blade_pos in blades {
        for ei in 0..state.enemies.len() {
            if state.enemies[ei].orbit_hit_cooldown > 0.0 {
                continue;
            }
            let r = state.enemies[ei].radius + 0.85;
            if state.enemies[ei].pos.dist_sq(blade_pos) <= r * r {
                state.enemies[ei].orbit_hit_cooldown = 0.24;
                state.enemies[ei].bleed_timer = 4.0;
                let e_pos = state.enemies[ei].pos;
                apply_damage_to_enemy(state, ei, blade_dmg, false, false, Some(RainbowColor::Red));
                spawn_blood_splatter(state, e_pos, true);
                spawn_colored_particles(
                    state,
                    blade_pos,
                    ParticleKind::BladeSlash,
                    [255, 58, 86],
                    4,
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
        if bullet_hits_obstacle(next_pos, b_rad * 0.75, &state.obstacles).is_some() {
            state.enemy_bullets.swap_remove(i);
            spawn_colored_particles(state, next_pos, ParticleKind::HitSpark, [162, 178, 184], 2);
            continue;
        }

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
            register_multiplier_hit(state, 0.25);
            let graze_points = if state.player.class == ClassId::Arcanist {
                30.0
            } else {
                15.0
            };
            let overdrive_mult = if state.loadout.overdrive { 2.0 } else { 1.0 };
            let pts = (graze_points * state.score_mult * overdrive_mult).round() as u64;
            state.summary.score = state.summary.score.saturating_add(pts);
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

    let prev_mult = state.score_mult;
    state.took_damage_this_wave = true;
    state.player.invuln_timer = 1.25 + state.player.bonus_invuln_secs;
    state.player.shield_regen_progress = 0.0;
    state.damage_flash_timer = 0.28;
    state.shake_timer = 0.30;
    state.score_mult = 1.0;
    state.mult_timer = 0.0;
    state.combo = 1;
    state.combo_timer = 0.0;

    let incoming = enemy_damage_for_time(state.elapsed);
    let mut shield_broke = false;
    if state.player.shield > 0 {
        state.player.shield -= 1;
        shield_broke = true;
        state.push_toast("SHIELD ABSORBED HIT! MULTIPLIER RESET!", false);
    } else {
        state.player.hp -= incoming;
        if prev_mult >= 1.25 {
            state.push_toast(
                format!("HIT! MULTIPLIER x{prev_mult:.1} RESET TO x1.0!"),
                false,
            );
        } else if incoming > 1 {
            state.push_toast(format!("HEAVY HIT! -{incoming} HP (TIME SCALING)"), false);
        }
    }

    let carapace_clear = if state.player.stack(PowerupKind::IronCarapace) > 0 && shield_broke {
        7.5
    } else {
        0.0
    };
    let clear_radius = if state.player.class == ClassId::Breacher {
        9.0
    } else {
        3.2_f32.max(carapace_clear)
    };
    clear_enemy_bullets_within(state, state.player.pos, clear_radius);
    spawn_blood_splatter(state, state.player.pos, true);
    spawn_colored_particles(
        state,
        state.player.pos,
        ParticleKind::Shockwave,
        if shield_broke {
            [72, 224, 255]
        } else {
            [255, 72, 96]
        },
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
            if state.one_per_color_mode {
                collect_pickup_one_per_color(state, pickup.kind, pickup.scarcity_mult);
            } else if state.card_draft_enabled && pickup.kind != PowerupKind::PrismMedkit {
                let cards = state.generate_card_draft(pickup.kind, pickup.scarcity_mult);
                state.pending_cards = Some(cards);
                return;
            } else {
                apply_powerup_with_mult(state, pickup.kind, pickup.scarcity_mult);
            }
        } else {
            i += 1;
        }
    }
}

/// Collects a powerup under the **One Powerup Per Color Per Round** rule:
/// - **First time claiming a rainbow color** this round: rolls 1 of the 30 catalog powerups for
///   that color (252 total across the 7 rainbow colors), locks that color slot, applies its core
///   archetype + unique catalog stat perks, and immediately shows its illustrated `CardShowcase`!
/// - **Repeat color pickup**: does NOT grant a second powerup — instead boosts the live Score
///   Multiplier (respecting the early-hit timer), pulses the lantern, and displays a glowing
///   Color Resonance Multiplier card!
/// - **`PrismMedkit`**: heals +1 HP (or Shield) and flashes a Medkit card without locking a color.
pub fn collect_pickup_one_per_color(state: &mut GameState, kind: PowerupKind, scarcity_mult: f32) {
    let mult = scarcity_mult.clamp(0.55, 2.2);

    if kind == PowerupKind::PrismMedkit {
        apply_powerup_with_mult(state, kind, mult);
        let spec = powerup_spec(kind);
        state.active_card_popup = Some(CardShowcase {
            card: PowerupCard {
                kind,
                rarity: spec.rarity,
                title: "PRISMATIC MEDKIT".to_string(),
                power_line: spec.power_summary.to_string(),
                light_line: spec.light_summary.to_string(),
                bonus_tag: format!("+1 HP / SHIELD  |  {mult:.2}x"),
                scarcity_mult: mult,
            },
            color: None,
            timer: 3.0,
            max_timer: 3.0,
            is_mult_boost: false,
            mult_delta: 0.0,
            new_mult: state.score_mult,
        });
        return;
    }

    let color = kind.rainbow_color().unwrap_or(RainbowColor::Yellow);
    let slot_idx = color.index();

    if let Some(claimed_id) = state.claimed_color_powerups[slot_idx] {
        // Color already claimed this round -> boost Score Multiplier instead of adding a 2nd powerup!
        state.summary.powerups_collected = state.summary.powerups_collected.saturating_add(1);
        let p = state.player.pos;
        trigger_env_with_color(state, p, color, 4.5);
        state.player.light_surge_timer = state.player.light_surge_timer.max(1.8);

        let delta = register_multiplier_hit(state, 0.85 * mult);
        let bonus_pts = (100.0 * state.score_mult).round() as u64;
        state.summary.score = state.summary.score.saturating_add(bonus_pts);
        spawn_colored_particles(state, p, ParticleKind::HealNova, color.rgb(), 9);

        let existing = catalog_powerup(claimed_id);
        let color_name = color.name().to_uppercase();
        state.push_toast(
            format!(
                "{color_name} RESONANCE! +{delta:.2}x MULT (NOW x{:.2})",
                state.score_mult
            ),
            false,
        );
        state.active_card_popup = Some(CardShowcase {
            card: PowerupCard {
                kind: existing.archetype,
                rarity: existing.rarity,
                title: format!("{color_name} RESONANCE +{delta:.2}x"),
                power_line: format!(
                    "{color_name} SLOT CLAIMED ({}) - MULTIPLIER SURGE!",
                    existing.name.to_uppercase()
                ),
                light_line: format!(
                    "LIVE MULTIPLIER NOW x{:.2}  (+{bonus_pts} PTS)",
                    state.score_mult
                ),
                bonus_tag: format!("+{delta:.2}x MULT  |  NOW x{:.2}", state.score_mult),
                scarcity_mult: mult,
            },
            color: Some(color),
            timer: 2.8,
            max_timer: 2.8,
            is_mult_boost: true,
            mult_delta: delta,
            new_mult: state.score_mult,
        });
        return;
    }

    // First time claiming this rainbow color this round -> roll 1 of 30 unique catalog powerups!
    let cp = roll_catalog_powerup_for_color(&mut state.rng, color);
    state.claimed_color_powerups[slot_idx] = Some(cp.id);

    // Apply core archetype + unique catalog stat modifiers (and rare light bonus if dropped orb was rare).
    let applied_kind = if kind.is_rare_light_relic() {
        kind
    } else {
        cp.archetype
    };
    apply_powerup_with_mult(state, applied_kind, mult);
    state.player.apply_catalog_mods(cp.mods, mult);

    let color_name = color.name().to_uppercase();
    let card_num = usize::from(cp.id) + 1;
    let total_cards = crate::domain::catalog::CATALOG_COUNT;
    state.active_card_popup = Some(CardShowcase {
        card: PowerupCard {
            kind: applied_kind,
            rarity: cp.rarity,
            title: cp.name.to_uppercase(),
            power_line: cp.power_line.clone(),
            light_line: cp.light_line.clone(),
            bonus_tag: format!(
                "{color_name} SLOT CLAIMED  |  #{card_num:03}/{total_cards}  |  {mult:.2}x"
            ),
            scarcity_mult: mult,
        },
        color: Some(color),
        timer: 4.0,
        max_timer: 4.0,
        is_mult_boost: false,
        mult_delta: 0.0,
        new_mult: state.score_mult,
    });
}

/// Resolves the active 3-card powerup draft by choosing card `index` (`0..3`).
pub fn choose_powerup_card(state: &mut GameState, index: usize) -> Option<PowerupCard> {
    let cards = state.pending_cards.take()?;
    let chosen = cards[index.min(2)].clone();
    apply_powerup_with_mult(state, chosen.kind, chosen.scarcity_mult);
    Some(chosen)
}

/// Applies a powerup at default `1.0x` multiplier (helper for starter slots & tests).
pub fn apply_powerup(state: &mut GameState, kind: PowerupKind) {
    apply_powerup_with_mult(state, kind, 1.0);
}

/// Applies a picked-up powerup scaled by its Master Drop Sheet scarcity multiplier.
pub fn apply_powerup_with_mult(state: &mut GameState, kind: PowerupKind, scarcity_mult: f32) {
    state.summary.powerups_collected = state.summary.powerups_collected.saturating_add(1);
    let spec = powerup_spec(kind);
    let mult = scarcity_mult.clamp(0.55, 2.2);

    // Picking up a drop pulses nearby biome environment features in its color!
    if let Some(rc) = kind.rainbow_color() {
        let p = state.player.pos;
        trigger_env_with_color(
            state,
            p,
            rc,
            if kind.is_rare_light_relic() {
                10.0
            } else {
                4.5
            },
        );
    } else {
        // Prismatic Medkit & Dawnbreaker pulse all nearby Prism Obelisks & Braziers!
        let p = state.player.pos;
        let reach = if kind == PowerupKind::Dawnbreaker {
            16.0
        } else {
            6.0
        };
        trigger_env_with_color(state, p, RainbowColor::Orange, reach);
        trigger_env_with_color(state, p, RainbowColor::Indigo, reach);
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
    let rarity_tag = if kind.is_rare_light_relic() {
        spec.rarity.label()
    } else if mult >= 1.25 {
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
            kind.is_rare_light_relic(),
        );
    } else {
        let bonus = (250.0 * mult).round() as u64;
        state.summary.score = state.summary.score.saturating_add(bonus);
        if state.player.shield < state.player.max_shield {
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
    let burst_count = if kind.is_rare_light_relic() { 18 } else { 7 };
    let burst_kind = if kind.is_rare_light_relic() || kind.is_defense() {
        ParticleKind::HealNova
    } else if kind.is_fire() {
        ParticleKind::FlameEmber
    } else if kind.is_blade() {
        ParticleKind::BladeSlash
    } else {
        ParticleKind::GrazeSpark
    };
    spawn_colored_particles(state, state.player.pos, burst_kind, kind.rgb(), burst_count);
}

fn heal_or_shield(state: &mut GameState) {
    if state.player.hp < state.player.max_hp {
        state.player.hp += 1;
    } else if state.player.shield < state.player.max_shield {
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
