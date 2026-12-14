//! Interactive TUI application state machine and fixed-timestep main loop.

use std::io::{self, Write};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::domain::config::{class_spec, FIXED_DT};
use crate::domain::engine;
use crate::domain::profile::Profile;
use crate::domain::state::GameState;
use crate::domain::types::{ClassId, Loadout, PowerupKind};
use crate::tui::input::{InputLatch, KeyAction, KeyEvent};
use crate::tui::renderer::{
    draw_challenges_screen, draw_game_over, draw_gameplay, draw_loadout_screen, draw_title_screen,
    Canvas, LoadoutRow, FRAME_HEIGHT, FRAME_WIDTH,
};
use crate::tui::terminal::{poll_key_actions, terminal_size, TerminalGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Title,
    Loadout,
    Challenges,
    Playing,
    Paused,
    GameOver,
}

pub struct AppConfig {
    pub save_path: PathBuf,
    pub seed_override: Option<u64>,
}

pub struct App {
    config: AppConfig,
    profile: Profile,
    screen: Screen,
    title_index: usize,
    loadout_row: usize,
    loadout: Loadout,
    starter_slots: [Option<PowerupKind>; 2],
    loadout_error: Option<String>,
    game: Option<GameState>,
    latch: InputLatch,
    tick_counter: u64,
    should_quit: bool,
}

impl App {
    pub fn new(config: AppConfig) -> Self {
        let profile = Profile::load_or_default(&config.save_path).unwrap_or_default();
        Self {
            config,
            profile,
            screen: Screen::Title,
            title_index: 0,
            loadout_row: 0,
            loadout: Loadout::default_for_class(ClassId::Ranger),
            starter_slots: [None, None],
            loadout_error: None,
            game: None,
            latch: InputLatch::default(),
            tick_counter: 0,
            should_quit: false,
        }
    }

    pub fn run(&mut self) -> io::Result<()> {
        let _guard = TerminalGuard::enter()?;
        let mut canvas = Canvas::new(FRAME_WIDTH, FRAME_HEIGHT);
        let mut stdout = io::stdout();

        let frame_duration = Duration::from_secs_f32(FIXED_DT);

        while !self.should_quit {
            let frame_start = Instant::now();
            self.tick_counter = self.tick_counter.wrapping_add(1);

            for action in poll_key_actions()? {
                self.handle_action(action);
            }

            if self.screen == Screen::Playing {
                self.latch.tick(FIXED_DT);
                let move_input = self.latch.sample();
                let mut just_finished = false;
                if let Some(ref mut game) = self.game {
                    let prev_unlocked = game.unlocked_this_run.len();
                    engine::step(game, FIXED_DT, move_input);
                    if game.ledger_dirty {
                        game.ledger_dirty = false;
                        self.profile.drop_ledger = game.drop_ledger;
                        let _ = self.profile.save(&self.config.save_path);
                    }
                    if game.unlocked_this_run.len() > prev_unlocked {
                        // Persist newly unlocked challenges immediately mid-run.
                        self.profile.completed_mask |= game.known_completed_mask;
                        let _ = self.profile.save(&self.config.save_path);
                    }
                    if game.game_over {
                        just_finished = true;
                    }
                }
                if just_finished {
                    self.finalize_run();
                }
            }

            // Render frame (or gentle resize prompt if terminal is tiny).
            let (cols, rows) = terminal_size();
            if cols < 78 || rows < 24 {
                let notice = format!(
                    "\x1b[2J\x1b[H\x1b[1;36mSPLITS\x1b[0m requires at least 98x27 terminal (currently {cols}x{rows}).\r\nResize your terminal window or press Q / Ctrl+C to quit."
                );
                stdout.write_all(notice.as_bytes())?;
                stdout.flush()?;
            } else {
                self.render(&mut canvas);
                let ansi = canvas.render_ansi();
                stdout.write_all(ansi.as_bytes())?;
                stdout.flush()?;
            }

            let elapsed = frame_start.elapsed();
            if elapsed < frame_duration {
                thread::sleep(frame_duration - elapsed);
            }
        }

        Ok(())
    }

    fn handle_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Press { key, shift } => {
                if self.screen == Screen::Playing {
                    if matches!(key, KeyEvent::CtrlC) {
                        self.should_quit = true;
                    } else if matches!(key, KeyEvent::Esc | KeyEvent::Char('p' | 'P')) {
                        self.screen = Screen::Paused;
                    } else {
                        self.latch.on_action(KeyAction::Press { key, shift });
                    }
                } else {
                    self.handle_key(key);
                }
            }
            KeyAction::Release { key } => {
                // Only gameplay movement consumes hardware Release events; menus ignore Release
                // so Windows Console never double-triggers menu navigation.
                if self.screen == Screen::Playing {
                    self.latch.on_key_release(key);
                }
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key == KeyEvent::CtrlC {
            self.should_quit = true;
            return;
        }

        match self.screen {
            Screen::Title => self.handle_title_key(key),
            Screen::Loadout => self.handle_loadout_key(key),
            Screen::Challenges => self.handle_challenges_key(key),
            Screen::Playing => self.handle_playing_key(key),
            Screen::Paused => self.handle_paused_key(key),
            Screen::GameOver => self.handle_game_over_key(key),
        }
    }

    fn handle_title_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Up | KeyEvent::Char('w' | 'W' | 'k') => {
                self.title_index = (self.title_index + 2) % 3;
            }
            KeyEvent::Down | KeyEvent::Char('s' | 'S' | 'j') => {
                self.title_index = (self.title_index + 1) % 3;
            }
            KeyEvent::Enter | KeyEvent::Char(' ') => match self.title_index {
                0 => {
                    self.sanitize_loadout_for_profile();
                    self.screen = Screen::Loadout;
                }
                1 => self.screen = Screen::Challenges,
                _ => self.should_quit = true,
            },
            KeyEvent::Char('q' | 'Q') => self.should_quit = true,
            _ => {}
        }
    }

    fn handle_loadout_key(&mut self, key: KeyEvent) {
        self.loadout_error = None;
        let row_count = LoadoutRow::ALL.len();
        match key {
            KeyEvent::Esc | KeyEvent::Char('q' | 'Q') => self.screen = Screen::Title,
            KeyEvent::Up | KeyEvent::Char('w' | 'W' | 'k') => {
                self.loadout_row = (self.loadout_row + row_count - 1) % row_count;
            }
            KeyEvent::Down | KeyEvent::Char('s' | 'S' | 'j') => {
                self.loadout_row = (self.loadout_row + 1) % row_count;
            }
            KeyEvent::Left | KeyEvent::Char('a' | 'A' | 'h') => {
                self.adjust_loadout_row(-1);
            }
            KeyEvent::Right | KeyEvent::Char('d' | 'D' | 'l') => {
                self.adjust_loadout_row(1);
            }
            KeyEvent::Enter | KeyEvent::Char(' ') => {
                if self.loadout_row == row_count - 1 {
                    self.start_run();
                } else {
                    self.adjust_loadout_row(1);
                }
            }
            _ => {}
        }
    }

    fn adjust_loadout_row(&mut self, delta: isize) {
        let Some(&row) = LoadoutRow::ALL.get(self.loadout_row) else {
            return;
        };
        match row {
            LoadoutRow::Class => {
                let classes = ClassId::ALL;
                let cur = classes
                    .iter()
                    .position(|&c| c == self.loadout.class)
                    .unwrap_or(0);
                let next = ((cur as isize + delta).rem_euclid(classes.len() as isize)) as usize;
                self.loadout.class = classes[next];
                // Keep mixed weapon if still legal, otherwise switch to the class's default weapon.
                if !self
                    .profile
                    .is_weapon_allowed_for_class(self.loadout.class, self.loadout.weapon)
                {
                    self.loadout.weapon = class_spec(self.loadout.class).starting_weapon;
                }
            }
            LoadoutRow::Weapon => {
                let allowed = self.profile.allowed_weapons_for_class(self.loadout.class);
                if allowed.len() <= 1 {
                    self.loadout_error = Some(
                        "Weapon locked to class! Complete First Blood or Bullet Dancer to mix weapons."
                            .to_string(),
                    );
                    return;
                }
                let cur = allowed
                    .iter()
                    .position(|&w| w == self.loadout.weapon)
                    .unwrap_or(0);
                let next = ((cur as isize + delta).rem_euclid(allowed.len() as isize)) as usize;
                self.loadout.weapon = allowed[next];
            }
            LoadoutRow::Starter1 => self.cycle_starter_slot(0, delta),
            LoadoutRow::Starter2 => self.cycle_starter_slot(1, delta),
            LoadoutRow::Overdrive => {
                if self.profile.overdrive_unlocked() {
                    self.loadout.overdrive = !self.loadout.overdrive;
                } else {
                    self.loadout_error = Some(
                        "Overdrive locked! Complete Grim Reaper (50 kills in one run) to unlock."
                            .to_string(),
                    );
                }
            }
            LoadoutRow::StartRun => self.start_run(),
        }
    }

    fn cycle_starter_slot(&mut self, slot_idx: usize, delta: isize) {
        let unlocked_slots = self.profile.starter_powerup_slots();
        if slot_idx >= unlocked_slots || slot_idx >= self.starter_slots.len() {
            self.loadout_error = Some(
                "Starter powerup slot locked! Complete Hoarder / Untouchable challenges to unlock."
                    .to_string(),
            );
            return;
        }
        // Options: None + all 8 stackable powerups.
        let mut options: Vec<Option<PowerupKind>> =
            Vec::with_capacity(PowerupKind::STACKABLE.len() + 1);
        options.push(None);
        for &p in &PowerupKind::STACKABLE {
            options.push(Some(p));
        }
        let current = self.starter_slots[slot_idx];
        let cur_idx = options.iter().position(|&o| o == current).unwrap_or(0);
        let next_idx = ((cur_idx as isize + delta).rem_euclid(options.len() as isize)) as usize;
        self.starter_slots[slot_idx] = options[next_idx];
        self.sync_starter_powerups();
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

    fn sanitize_loadout_for_profile(&mut self) {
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
        let seed = self.config.seed_override.unwrap_or_else(generate_run_seed);
        let game = GameState::with_ledger(
            self.loadout.clone(),
            seed,
            self.profile.completed_mask,
            self.profile.drop_ledger,
        );
        self.game = Some(game);
        self.latch.reset();
        self.screen = Screen::Playing;
    }

    fn handle_challenges_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Esc | KeyEvent::Enter | KeyEvent::Char(' ' | 'q' | 'Q') => {
                self.screen = Screen::Title;
            }
            _ => {}
        }
    }

    fn handle_playing_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Esc | KeyEvent::Char('p' | 'P') => {
                self.screen = Screen::Paused;
            }
            _ => self.latch.on_key(key),
        }
    }

    fn handle_paused_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Esc | KeyEvent::Char('p' | 'P') => {
                self.screen = Screen::Playing;
            }
            KeyEvent::Char('q' | 'Q') => {
                self.finalize_run();
                self.screen = Screen::Title;
            }
            _ => {}
        }
    }

    fn handle_game_over_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Enter | KeyEvent::Char('r' | 'R') => self.start_run(),
            KeyEvent::Char('l' | 'L') => {
                self.sanitize_loadout_for_profile();
                self.screen = Screen::Loadout;
            }
            KeyEvent::Char('c' | 'C') => self.screen = Screen::Challenges,
            KeyEvent::Char('q' | 'Q') | KeyEvent::Esc => self.screen = Screen::Title,
            _ => {}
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
            let _ = self.profile.save(&self.config.save_path);
        }
        self.screen = Screen::GameOver;
    }

    fn render(&self, canvas: &mut Canvas) {
        match self.screen {
            Screen::Title => {
                draw_title_screen(canvas, &self.profile, self.title_index, self.tick_counter)
            }
            Screen::Loadout => draw_loadout_screen(
                canvas,
                &self.profile,
                &self.loadout,
                self.starter_slots,
                self.loadout_row,
                self.loadout_error.as_deref(),
            ),
            Screen::Challenges => draw_challenges_screen(canvas, &self.profile),
            Screen::Playing => {
                if let Some(ref game) = self.game {
                    draw_gameplay(canvas, game, false);
                }
            }
            Screen::Paused => {
                if let Some(ref game) = self.game {
                    draw_gameplay(canvas, game, true);
                }
            }
            Screen::GameOver => {
                if let Some(ref game) = self.game {
                    draw_game_over(canvas, game, &self.profile);
                }
            }
        }
    }
}

fn generate_run_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x517C_C1B7_2722_0A95, |d| d.as_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::{ChallengeId, WeaponId};

    #[test]
    fn starter_slot_two_is_independent_of_empty_slot_one() {
        let mut app = App::new(AppConfig {
            save_path: PathBuf::from("/tmp/splits_nonexistent_unit_test.sav"),
            seed_override: Some(1),
        });
        app.profile.complete(ChallengeId::Hoarder);
        app.profile.complete(ChallengeId::Untouchable);
        app.screen = Screen::Loadout;

        // Move to Starter2 (row index 3) while Starter1 is still None, and pick a powerup.
        app.loadout_row = 3;
        app.handle_key(KeyEvent::Right);

        // Slot 2 should now be selected without shifting into Slot 1.
        assert_eq!(app.starter_slots[0], None);
        assert_eq!(app.starter_slots[1], Some(PowerupKind::CrimsonPower));
        assert_eq!(
            app.loadout.starter_powerups,
            vec![PowerupKind::CrimsonPower]
        );
    }

    #[test]
    fn weapon_row_blocks_mixing_until_challenge_unlocked_then_allows_mixing() {
        let mut app = App::new(AppConfig {
            save_path: PathBuf::from("/tmp/splits_nonexistent_unit_test_2.sav"),
            seed_override: Some(1),
        });
        app.screen = Screen::Loadout;
        app.loadout_row = 1; // Weapon row

        // Locked initially for Ranger.
        app.handle_key(KeyEvent::Right);
        assert_eq!(app.loadout.weapon, WeaponId::Carbine);
        assert!(app.loadout_error.is_some());

        // Unlock BulletDancer + Kingslayer -> Ranger can now cycle into other weapons.
        app.profile.complete(ChallengeId::BulletDancer);
        app.profile.complete(ChallengeId::Kingslayer);
        app.handle_key(KeyEvent::Right);
        assert_ne!(app.loadout.weapon, WeaponId::Carbine);
        assert!(app.loadout_error.is_none());
    }

    #[test]
    fn windows_release_events_stop_movement_and_do_not_double_fire_menus() {
        let mut app = App::new(AppConfig {
            save_path: PathBuf::from("/tmp/splits_nonexistent_unit_test_3.sav"),
            seed_override: Some(1),
        });
        assert_eq!(app.title_index, 0);

        // Windows emits both Press and Release for Down: menu must advance only once.
        app.handle_action(KeyAction::Press {
            key: KeyEvent::Down,
            shift: false,
        });
        app.handle_action(KeyAction::Release {
            key: KeyEvent::Down,
        });
        assert_eq!(app.title_index, 1);

        // During gameplay, Press starts movement and Release stops it immediately.
        app.start_run();
        app.handle_action(KeyAction::Press {
            key: KeyEvent::Char('d'),
            shift: true,
        });
        let moving = app.latch.sample();
        assert!(moving.move_x > 0.0 && moving.focus);

        app.handle_action(KeyAction::Release {
            key: KeyEvent::Char('d'),
        });
        assert_eq!(app.latch.sample().move_x, 0.0);
    }
}
