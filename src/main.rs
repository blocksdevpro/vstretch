#![cfg_attr(windows, windows_subsystem = "windows")]

//! vstretch: switches Windows between native and stretched resolutions.
//!
//! The tray icon is always there and costs almost nothing; the settings window
//! exists only while it is open. Both draw what [`vstretch_core::engine`] says.

mod app;
mod cli;
mod crash;
#[cfg(debug_assertions)]
mod demo;
mod icons;
mod tray;
mod window;

use std::{env, ffi::OsString, process::ExitCode};

use anyhow::Result;
use cli::Launch;
use vstretch_core::{VERSION, display::driver, engine, platform};

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let launch = match cli::parse(&arguments) {
        Ok(launch) => launch,
        Err(message) => {
            platform::attach_console();
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    // The app has no console, so that opening it never flashes one. Options
    // that print borrow the console they were typed in. The second vstretch only
    // talks to the first.
    let starts_app = matches!(launch, Launch::Window | Launch::Quiet { .. });
    if !starts_app && !matches!(launch, Launch::Driver(_)) {
        platform::attach_console();
    }
    match run(launch) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if starts_app {
                platform::show_error(&format!("{error:#}"));
            } else {
                eprintln!("vstretch: {error:#}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(launch: Launch) -> Result<()> {
    match launch {
        Launch::Window => app::run(false),
        Launch::Quiet { crashed } => {
            if let Some(process_id) = crashed {
                crash::wait_for(process_id);
            }
            app::run(true)
        }
        Launch::Flip => {
            println!("{}", engine::flip_once()?);
            Ok(())
        }
        Launch::Driver(task) => driver::run(&task),
        Launch::Diagnose => {
            println!("{}", engine::report(None).trim_end());
            Ok(())
        }
        Launch::Version => {
            println!("vstretch {VERSION}");
            Ok(())
        }
        Launch::Help => {
            println!("{}", cli::HELP);
            Ok(())
        }
    }
}
