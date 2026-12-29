//! A stand-in for the engine, only in debug builds. Set `VSTRETCH_DEMO=1` to try
//! the tray and the window in every state without changing the screen.

use std::{
    env,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use vstretch_core::{
    config::Config,
    display::{GpuVendor, Mode, Size},
    engine::{Command, Event, Handle, Restart, Snapshot, Start, Target, Update},
};

pub fn requested() -> bool {
    env::var_os("VSTRETCH_DEMO").is_some()
}

pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Start {
    let first = Arc::new(first_snapshot());
    let now = Arc::new(Mutex::new((*first).clone()));
    let send = Arc::new(Mutex::new(on_event));
    let handle = Handle::new(move |command| {
        let (now, send) = (now.clone(), send.clone());
        // Like the real one, it answers from another thread.
        thread::spawn(move || {
            let change = |edit: &dyn Fn(&mut Snapshot)| {
                let snapshot = {
                    let mut now = now.lock().unwrap();
                    edit(&mut now);
                    Arc::new(now.clone())
                };
                (send.lock().unwrap())(Event::Changed(snapshot));
            };
            match command {
                Command::Flip { delay, .. } => {
                    change(&|now| {
                        now.switching = Some(match now.stretched {
                            true => Target::Native,
                            false => Target::Stretch,
                        });
                    });
                    thread::sleep(delay + Duration::from_millis(400));
                    change(&|now| {
                        now.switching = None;
                        now.stretched = !now.stretched;
                        now.current = match now.stretched {
                            true => Some(mode(now.stretch_size())),
                            false => now.native,
                        };
                    });
                }
                Command::Preset(size) => change(&|now| {
                    now.config.stretch.width = size.width;
                    now.config.stretch.height = size.height;
                }),
                Command::CheckForUpdates => {
                    change(&|now| now.update = Update::Ready("2.1.0".into()))
                }
                Command::InstallUpdate { show_window } => {
                    change(&|now| now.update = Update::Installing("2.1.0".into()));
                    thread::sleep(Duration::from_secs(1));
                    // The "new version" is this same file.
                    let restart = env::current_exe().ok().map(|executable| Restart {
                        executable,
                        show_window,
                    });
                    (send.lock().unwrap())(Event::Exit(restart));
                }
                Command::UseHotkey(on) => change(&|now| now.config.hotkey_enabled = on),
                Command::ShareUsage(on) => change(&|now| now.shares_usage = Some(on)),
                Command::Quit => (send.lock().unwrap())(Event::Exit(None)),
                _ => {}
            }
        });
    });
    Start::Running(handle, first)
}

fn mode(size: Size) -> Mode {
    Mode {
        width: size.width,
        height: size.height,
        refresh: 180,
    }
}

fn first_snapshot() -> Snapshot {
    let native = mode(Size::new(2560, 1440));
    let mut config = Config::default();
    config.stretch.width = 1920;
    config.stretch.height = 1440;
    Snapshot {
        config,
        current: Some(native),
        native: Some(native),
        panel: Some(native),
        modes: [(2560, 1440), (1920, 1440), (1440, 1080), (1280, 960)]
            .map(|(width, height)| mode(Size::new(width, height)))
            .into(),
        vendor: GpuVendor::Nvidia,
        stretched: false,
        switching: None,
        waiting: true,
        stretched_for: None,
        running: Vec::new(),
        trial: None,
        refused: Vec::new(),
        notice: None,
        hotkey_problem: None,
        starts_with_windows: true,
        shares_usage: Some(true),
        update: Update::Latest,
    }
}
