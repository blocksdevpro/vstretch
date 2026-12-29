//! Adds a display size to the NVIDIA driver on a real screen, and removes it.
//!
//! ```text
//! cargo run -p vstretch-core --example add_size -- --change-my-screen
//! ```
//!
//! It runs the same code as the app, for about half a minute:
//!
//! 1. Tries 1800 × 1440 in a process that then crashes, and waits for the
//!    screen to come back by itself.
//! 2. Tries it again, keeps it, stretches to it, goes native and removes it.
//!
//! Watch whether the picture fills the screen each time: Windows can only say
//! what it asked for. `VSTRETCH_CONFIG` must name test settings, because the
//! record for crash recovery goes next to them.

use std::{
    env,
    process::{self, Command},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use vstretch_core::{
    config::Profile,
    display::{
        self, Mode, Screen, Size, current_mode,
        driver::{self, Trial},
        panel_mode,
    },
};

const SIZE: Size = Size::new(1800, 1440);
/// Long enough to look at.
const LOOK: Duration = Duration::from_secs(4);
/// Windows tells every program about the new size.
const SETTLE: Duration = Duration::from_millis(1500);

const CRASH: &str = "--crash";

fn main() -> Result<()> {
    let argument = env::args().nth(1).unwrap_or_default();
    if let Some(task) = argument.strip_prefix(driver::OPTION) {
        return driver::run(task);
    }
    match argument.as_str() {
        CRASH => {
            let _trial = Trial::start(&env::current_exe()?, SIZE)?;
            look("trying")?;
            thread::sleep(LOOK);
            process::abort();
        }
        "--change-my-screen" => change_screen(),
        _ => bail!("this changes your screen, so say --change-my-screen"),
    }
}

/// Puts everything back, also when a step in between fails.
struct PutBack {
    native: Mode,
    added: Mode,
}

impl Drop for PutBack {
    fn drop(&mut self) {
        if current_mode().ok() != Some(self.native) {
            println!("back      {:?}", display::change_mode(self.native));
        }
        if is_offered() {
            println!("remove    {:?}", remove(self.added));
        }
    }
}

fn remove(added: Mode) -> Result<()> {
    driver::remove(&env::current_exe()?, added)
}

fn change_screen() -> Result<()> {
    ensure!(
        env::var_os("VSTRETCH_CONFIG").is_some(),
        "set VSTRETCH_CONFIG, so your own settings stay out of this"
    );
    let native = panel_mode()?;
    look("before")?;
    ensure!(current_mode()? == native, "go native first");
    ensure!(!is_offered(), "this size is there already");
    let signal = cable();
    ensure!(
        !signal.is_empty(),
        "Windows doesn't say what the monitor gets"
    );
    let mut put_back = PutBack {
        native,
        added: Mode {
            width: SIZE.width,
            height: SIZE.height,
            refresh: native.refresh,
        },
    };

    println!("\n1. crash during a trial");
    let crashed = Command::new(env::current_exe()?).arg(CRASH).status()?;
    println!("          {crashed}");
    thread::sleep(2 * SETTLE);
    look("after")?;
    ensure!(!crashed.success(), "it was supposed to crash");
    ensure!(current_mode()? == native, "the screen did not come back");

    println!("\n2. keep it, use it, remove it");
    let trial = Trial::start(&env::current_exe()?, SIZE)?;
    look("trying")?;
    ensure!(current_mode()?.size() == SIZE, "another size is on screen");
    ensure!(cable() == signal, "trying it changed the monitor's signal");
    thread::sleep(LOOK);
    let kept = trial.keep()?;
    put_back.added = kept.mode;
    kept.restored?;
    look("kept")?;
    ensure!(current_mode()? == native, "keeping it did not go back");
    ensure!(is_offered(), "Windows doesn't list the size");
    thread::sleep(SETTLE);

    let profile = Profile::new(SIZE.width, SIZE.height);
    let stretched = display::stretch(Screen::read().stretch(&profile, None))?;
    look("stretched")?;
    ensure!(!stretched.bars, "there are black bars");
    ensure!(cable() == signal, "stretching changed the monitor's signal");
    thread::sleep(LOOK);
    display::restore_native(native, &profile)?;
    look("native")?;
    thread::sleep(SETTLE);
    remove(put_back.added).context("remove the size")?;
    look("removed")?;
    ensure!(!is_offered(), "the size is still there");
    ensure!(current_mode()? == native, "the screen is not back");
    println!("\nall good");
    Ok(())
}

fn is_offered() -> bool {
    let modes = Screen::read().modes;
    modes.iter().any(|mode| mode.size() == SIZE)
}

fn look(when: &str) -> Result<()> {
    println!(
        "{when:<9} desktop {}, cable {}, scaling {}, offered {}",
        current_mode()?.label(),
        cable(),
        reported("CCD scaling"),
        is_offered(),
    );
    Ok(())
}

/// What the monitor really gets, unlike `panel_mode`, which is its own mode
/// whatever happens.
fn cable() -> String {
    reported("CCD wire signal")
}

fn reported(name: &str) -> String {
    let report = display::diagnose(&Profile::new(SIZE.width, SIZE.height), None);
    let mut lines = report.lines().filter_map(|line| line.split_once(':'));
    lines
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default()
}
