#![cfg_attr(windows, windows_subsystem = "windows")]

//! vstretch: switches Windows between native and stretched resolutions.
//!
//! The tray icon is always there and costs almost nothing; the settings window
//! exists only while it is open. Both draw what [`vstretch_core::engine`] says.

mod app;
mod crash;
#[cfg(debug_assertions)]
mod demo;
mod icons;
mod launch;
mod tray;
mod window;

use std::{env, process::ExitCode};

use launch::Launch;
use vstretch_core::{display::driver, platform};

fn main() -> ExitCode {
    let result = match Launch::read(env::args_os().skip(1)) {
        Launch::Window => app::run(false),
        Launch::Quiet { crashed } => {
            if let Some(process_id) = crashed {
                crash::wait_for(process_id);
            }
            app::run(true)
        }
        // It tells the first vstretch itself how it went. No dialog here.
        Launch::Driver(task) => {
            return match driver::run(&task) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            platform::show_error(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}
