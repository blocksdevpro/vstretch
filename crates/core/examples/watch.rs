//! Runs the engine without a tray or window and prints what it says.
//!
//! `VSTRETCH_CONFIG=C:\some\test.toml cargo run -p vstretch-core --example watch -- 60`
//!
//! Quits after that many seconds. It never touches the display, so it refuses
//! to run with settings that could.

use std::{env, sync::mpsc, time::Duration};

use anyhow::{Context, Result, ensure};
use vstretch_core::{
    config::Config,
    engine::{self, Command, Event, Snapshot, Start},
};

fn main() -> Result<()> {
    ensure!(
        env::var_os("VSTRETCH_CONFIG").is_some(),
        "set VSTRETCH_CONFIG, so your own settings stay out of this"
    );
    let config = Config::load()?;
    ensure!(
        !config.auto_stretch && !config.hotkey_enabled,
        "turn off auto_stretch and hotkey_enabled in the test settings"
    );
    let seconds = env::args().nth(1).context("how many seconds?")?.parse()?;

    let (sender, events) = mpsc::channel();
    let started = engine::start(false, move |event| {
        let _ = sender.send(event);
    })?;
    let Start::Running(engine, mut snapshot) = started else {
        println!("already running");
        return Ok(());
    };
    describe(&snapshot);
    engine.send(Command::Refresh);
    let mut left = Duration::from_secs(seconds);
    loop {
        match events.recv_timeout(left) {
            Ok(Event::Changed(next)) => {
                snapshot = next;
                describe(&snapshot);
            }
            Ok(Event::OpenWindow) => println!("open window"),
            Ok(Event::Exit(restart)) => {
                println!("exit, then start {restart:?}");
                return Ok(());
            }
            Err(_) => {
                ensure!(!snapshot.stretched, "quitting would change the display");
                left = Duration::from_secs(10);
                engine.send(Command::Quit);
            }
        }
    }
}

fn describe(now: &Snapshot) {
    println!(
        "{} | running {:?} | hotkey {:?} | starts {} | update {:?} | {} modes",
        now.status(),
        now.running,
        now.hotkey_problem,
        now.starts_with_windows,
        now.update,
        now.modes.len(),
    );
}
