//! Entrypoint for SPLITS.
//!
//! Double-clicking `splits.exe` (or running `splits` with no flags) opens the separate
//! Pre-Launch Settings window (Resolution, Volume, Graphics). Clicking Launch spawns
//! `splits --game` in the dedicated 8-bit Game window. Pass `--tui` for terminal mode.

#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
use std::env;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::process::ExitCode;

#[cfg(not(target_arch = "wasm32"))]
use splits::domain::profile::Profile;
#[cfg(not(target_arch = "wasm32"))]
use splits::domain::settings::GameSettings;
use splits::gui::game_app::run_game_window;
#[cfg(not(target_arch = "wasm32"))]
use splits::gui::launcher::run_launcher_window;
use splits::gui::launcher::LauncherConfig;
#[cfg(not(target_arch = "wasm32"))]
use splits::tui::app::{App, AppConfig};

#[cfg(target_arch = "wasm32")]
fn main() {
    run_game_window(LauncherConfig {
        save_path: PathBuf::from("splits_profile.sav"),
        settings_path: PathBuf::from("splits_settings.cfg"),
        seed_override: None,
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> ExitCode {
    match parse_args(env::args().skip(1)) {
        Ok(CliAction::Help) => {
            print_help();
            ExitCode::SUCCESS
        }
        Ok(CliAction::Version) => {
            println!("splits {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(CliAction::Launcher(cfg)) => {
            run_launcher_window(cfg);
            ExitCode::SUCCESS
        }
        Ok(CliAction::Game(cfg)) => {
            run_game_window(cfg);
            ExitCode::SUCCESS
        }
        Ok(CliAction::Tui(config)) => {
            let mut app = App::new(config);
            if let Err(err) = app.run() {
                eprintln!("splits: {err}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("splits: {msg}\nRun 'splits --help' for usage.");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum CliAction {
    Help,
    Version,
    Launcher(LauncherConfig),
    Game(LauncherConfig),
    Tui(AppConfig),
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_args<I>(mut args: I) -> Result<CliAction, String>
where
    I: Iterator<Item = String>,
{
    let mut save_path: Option<PathBuf> = None;
    let mut settings_path: Option<PathBuf> = None;
    let mut seed_override: Option<u64> = None;
    let mut direct_game = false;
    let mut tui_mode = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--game" | "--play" => direct_game = true,
            "--tui" => tui_mode = true,
            "--save-path" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--save-path requires a file path argument".to_string())?;
                save_path = Some(PathBuf::from(value));
            }
            "--settings-path" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--settings-path requires a file path argument".to_string())?;
                settings_path = Some(PathBuf::from(value));
            }
            "--seed" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--seed requires an unsigned integer argument".to_string())?;
                let parsed = value
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --seed value '{value}' (expected u64)"))?;
                seed_override = Some(parsed);
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }

    let resolved_save = save_path.unwrap_or_else(Profile::default_save_path);
    let resolved_settings = settings_path.unwrap_or_else(GameSettings::default_settings_path);

    if tui_mode {
        return Ok(CliAction::Tui(AppConfig {
            save_path: resolved_save,
            seed_override,
        }));
    }

    let cfg = LauncherConfig {
        save_path: resolved_save,
        settings_path: resolved_settings,
        seed_override,
    };
    if direct_game {
        Ok(CliAction::Game(cfg))
    } else {
        Ok(CliAction::Launcher(cfg))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn print_help() {
    println!(
        "SPLITS {} — 8-bit roguelike bullet-hell zombie shooter\n\n\
         USAGE:\n  splits [OPTIONS]\n\n\
         MODES:\n  \
           (default)               Open the Pre-Launch Settings Launcher window\n  \
           --game, --play          Launch the 8-bit Game window directly\n  \
           --tui                   Launch the terminal 8-bit TUI mode\n\n\
         OPTIONS:\n  \
           --save-path <PATH>      Override profile save path\n  \
           --settings-path <PATH>  Override launcher settings path\n  \
           --seed <U64>            Use a deterministic RNG seed for runs\n  \
           -V, --version           Print version\n  \
           -h, --help              Print this help message",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn to_args<'a>(slice: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
        slice.iter().map(|s| (*s).to_string())
    }

    #[test]
    fn parses_modes_and_flags() {
        assert!(matches!(
            parse_args(to_args(&[])),
            Ok(CliAction::Launcher(_))
        ));
        assert!(matches!(
            parse_args(to_args(&["--game", "--seed", "42"])),
            Ok(CliAction::Game(LauncherConfig {
                seed_override: Some(42),
                ..
            }))
        ));
        assert!(matches!(
            parse_args(to_args(&["--tui", "--save-path", "/tmp/x.sav"])),
            Ok(CliAction::Tui(_))
        ));
        assert!(matches!(
            parse_args(to_args(&["--help"])),
            Ok(CliAction::Help)
        ));
        assert!(matches!(
            parse_args(to_args(&["-V"])),
            Ok(CliAction::Version)
        ));
    }

    #[test]
    fn rejects_invalid_cli_arguments_cleanly() {
        assert!(parse_args(to_args(&["--unknown"])).is_err());
        assert!(parse_args(to_args(&["--seed"])).is_err());
        assert!(parse_args(to_args(&["--seed", "abc"])).is_err());
        assert!(parse_args(to_args(&["--save-path"])).is_err());
        assert!(parse_args(to_args(&["--settings-path"])).is_err());
    }
}
