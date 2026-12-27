//! Brings vstretch back after a panic.
//!
//! A panic ends a release build at once: the tray icon would be gone and the
//! screen could stay stretched. A new copy repairs both, because the engine
//! first undoes what an interrupted session left behind.

use std::{
    env, panic,
    process::{self, Command},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::CloseHandle,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

use vstretch_core::analytics;

use crate::launch::{AFTER_CRASH, BACKGROUND};

/// A copy that fails sooner than this would only fail again.
const SETTLED: Duration = Duration::from_secs(60);

/// Call once the tray runs. The second vstretch should just end.
pub fn restart_on_panic() {
    // Debug builds unwind, so a panic there doesn't have to end the process.
    if !cfg!(panic = "abort") {
        return;
    }
    let started = Instant::now();
    // After an update this path holds the new version, which is the one to start.
    let Ok(executable) = env::current_exe() else {
        return;
    };
    let noted = AtomicBool::new(false);
    let restarting = AtomicBool::new(false);
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        print(panic);
        if !noted.swap(true, Ordering::AcqRel) {
            analytics::note_crash(panic, started.elapsed());
        }
        // Two threads can panic at the same moment.
        if started.elapsed() < SETTLED || restarting.swap(true, Ordering::Relaxed) {
            return;
        }
        // Nobody is left to tell if this fails too.
        let _ = Command::new(&executable)
            .arg(BACKGROUND)
            .arg(format!("{AFTER_CRASH}{}", process::id()))
            .spawn();
    }));
}

/// Waits until the crashed copy is gone. Until then it holds the instance lock,
/// and this copy would take it for a running one.
pub fn wait_for(process_id: u32) {
    const LONGEST: u32 = 10_000;
    // SAFETY: OpenProcess checks the ID. A process that is gone is an error, and
    // the handle it returns is closed once, after the wait.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, process_id) {
            WaitForSingleObject(process, LONGEST);
            let _ = CloseHandle(process);
        }
    }
}
