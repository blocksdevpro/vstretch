#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
#![cfg_attr(windows, windows_subsystem = "windows")]

//! Windows tray app with terminal and command-line controls for stretched displays.

mod autostretch;
mod config;
mod display;
mod game;
mod platform;
mod recovery;
mod startup;
mod tray;
mod tui;
mod update;
mod wake;

#[cfg(not(windows))]
compile_error!("vstretch is Windows-only (uses Win32 display APIs)");

use anyhow::{Context, Result};
use clap::Parser;
use config::Config;
use display::DisplayState;

/// Native ↔ stretch resolution switcher for FPS games (Valorant, CS2, …).
///
/// Run with no flags for the tray menu. Use `--tui` for the terminal interface.
#[derive(Parser)]
#[command(name = "vstretch", version)]
#[command(about = "Native ↔ stretch resolution switcher for FPS games")]
#[command(
    after_help = "Examples:\n  vstretch             Run in the system tray\n  vstretch --tui       Open the terminal interface\n  vstretch --auto      Toggle resolution (for hotkeys)\n  vstretch --diagnose  Print non-destructive GPU & display diagnostics"
)]
struct Cli {
    /// Open the terminal interface instead of the system tray
    #[arg(long, conflicts_with_all = ["auto", "check_update", "update", "diagnose", "background"])]
    tui: bool,

    /// Toggle native ↔ stretch without opening the TUI (for hotkeys)
    #[arg(short = 'a', long, conflicts_with_all = ["check_update", "update", "diagnose", "background"])]
    auto: bool,

    /// Print non-destructive GPU, display, and stretch preset diagnostics
    #[arg(long, conflicts_with_all = ["check_update", "update", "background"])]
    diagnose: bool,

    /// Check GitHub for a newer stable release
    #[arg(long, conflicts_with_all = ["update", "background"])]
    check_update: bool,

    /// Download, verify, and install the latest stable release
    #[arg(long, conflicts_with = "background")]
    update: bool,

    /// Start quietly in the system tray without launch feedback (used by Windows startup & updater)
    #[arg(long, hide = true)]
    background: bool,
}

fn main() {
    // A GUI-subsystem executable never flashes a console on double-click.
    // Attach before parsing so --help, --version, and errors still reach a terminal.
    let cli_args: Vec<_> = std::env::args_os().skip(1).collect();
    let has_cli_arguments = !cli_args.is_empty()
        && !(cli_args.len() == 1 && cli_args[0].eq_ignore_ascii_case("--background"));
    if has_cli_arguments {
        platform::attach_console();
    }
    let cli = Cli::parse();
    if cli.tui
        && let Err(error) = platform::ensure_console()
    {
        platform::show_error(&format!("{error:#}"));
        std::process::exit(1);
    }
    if let Err(error) = run(cli) {
        if has_cli_arguments {
            eprintln!("vstretch: {error:#}");
        } else {
            platform::show_error(&format!("{error:#}"));
        }
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    if cli.diagnose {
        let config = Config::load().unwrap_or_default();
        print!(
            "{}",
            display::diagnose(&config.stretch, config.native.as_ref())
        );
        return Ok(());
    }
    if cli.check_update || cli.update {
        match update::check()? {
            Some(release) if cli.update => {
                println!("Installing vstretch {}...", release.version);
                update::install(&release)?;
                println!(
                    "Updated to {}. A running tray will restart automatically; otherwise open vstretch.",
                    release.version
                );
            }
            Some(release) => println!(
                "vstretch {} is available. Run vstretch --update to install it.",
                release.version
            ),
            None => println!("vstretch {} is up to date.", env!("CARGO_PKG_VERSION")),
        }
        return Ok(());
    }

    let recovered = recovery::recover().context("recover interrupted display session")?;
    let result = (|| {
        if cli.auto {
            let config = Config::load().context("load configuration for the display toggle")?;
            let display = DisplayState::read(config.native.as_ref());
            // A hotkey that just recovered stretch must not immediately apply it again.
            let mode = match recovered {
                Some(mode) => mode,
                None => display.toggle(&config.stretch)?,
            };
            println!("{} [{}]", mode.label(), config.stretch.name());
            return Ok(None);
        }

        if cli.tui {
            tui::run()?;
            Ok(None)
        } else {
            tray::run(cli.background)
        }
    })();
    let restart = result?;
    recovery::finish().context("finish display session")?;
    if let Some(executable) = restart {
        std::process::Command::new(executable)
            .arg("--background")
            .spawn()
            .context("restart updated tray; open vstretch again")?;
    }
    Ok(())
}
