//! CLI entrypoint for SPLITS.

#![forbid(unsafe_code)]

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use splits::domain::profile::Profile;
use splits::tui::app::{App, AppConfig};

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
        Ok(CliAction::Run(config)) => {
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

enum CliAction {
    Help,
    Version,
    Run(AppConfig),
}

fn parse_args<I>(mut args: I) -> Result<CliAction, String>
where
    I: Iterator<Item = String>,
{
    let mut save_path: Option<PathBuf> = None;
    let mut seed_override: Option<u64> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--save-path" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--save-path requires a file path argument".to_string())?;
                save_path = Some(PathBuf::from(value));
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

    Ok(CliAction::Run(AppConfig {
        save_path: save_path.unwrap_or_else(Profile::default_save_path),
        seed_override,
    }))
}

fn print_help() {
    println!(
        "SPLITS {} — 8-bit roguelike bullet-hell zombie shooter (pure std Rust)\n\n\
         USAGE:\n  splits [OPTIONS]\n\n\
         OPTIONS:\n  \
           --save-path <PATH>  Override profile save path\n  \
           --seed <U64>        Use a deterministic RNG seed for runs\n  \
           -V, --version       Print version\n  \
           -h, --help          Print this help message\n\n\
         CONTROLS:\n  \
           WASD / Arrows       Move (weapons auto-aim at nearest zombie)\n  \
           Shift+WASD / Space  Focus-Slow (tight hitbox to weave bullets)\n  \
           X                   Instant brake\n  \
           P / Esc             Pause",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_args<'a>(slice: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
        slice.iter().map(|s| (*s).to_string())
    }

    #[test]
    fn parses_help_version_seed_and_save_path() {
        assert!(matches!(
            parse_args(to_args(&["--help"])),
            Ok(CliAction::Help)
        ));
        assert!(matches!(
            parse_args(to_args(&["-V"])),
            Ok(CliAction::Version)
        ));
        let run = parse_args(to_args(&["--save-path", "/tmp/x.sav", "--seed", "42"]));
        assert!(matches!(
            run,
            Ok(CliAction::Run(AppConfig {
                seed_override: Some(42),
                ..
            }))
        ));
    }

    #[test]
    fn rejects_invalid_cli_arguments_cleanly() {
        assert!(parse_args(to_args(&["--unknown"])).is_err());
        assert!(parse_args(to_args(&["--seed"])).is_err());
        assert!(parse_args(to_args(&["--seed", "abc"])).is_err());
        assert!(parse_args(to_args(&["--save-path"])).is_err());
    }
}
