use std::process::ExitCode;

use clap::Parser;

use spektherum::PACKAGE_VERSION;
use spektherum::cli::{Cli, run_headless_png};
use spektherum::config::Preferences;
use spektherum::ui::{self, LaunchConfig};

fn main() -> ExitCode {
    let cli = Cli::parse();

    if cli.version {
        println!("Spektherum version {PACKAGE_VERSION}");
        return ExitCode::SUCCESS;
    }

    let prefs = Preferences::load();
    let (width, height) = cli.dimensions(&prefs);

    // Headless CLI export mode: `spektherum FILE PNG [WIDTH HEIGHT]`
    if let (Some(file), Some(png)) = (&cli.file, &cli.png) {
        return match run_headless_png(file, png, width, height, &prefs) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        };
    }

    let launch = LaunchConfig {
        initial_file: cli.file,
        width,
        height,
        preferences: prefs,
    };

    match ui::run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Failed to run Spektherum GUI: {err}");
            ExitCode::FAILURE
        }
    }
}
