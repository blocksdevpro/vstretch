//! Ties the engine, the tray and the settings window together.
//!
//! Everything that happens goes through one queue and is handled one at a time
//! on the main thread, so a click while the window is still opening or closing
//! waits for its turn and always ends in the right state.

use std::{cell::RefCell, process::Command as Process, rc::Rc, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use futures::{
    StreamExt,
    channel::mpsc::{self, UnboundedReceiver, UnboundedSender},
    future::{Either, select},
};
use gpui::{AppContext, AsyncApp, Entity, QuitMode, WindowId, WindowingRequest};
use vstretch_core::{
    engine::{self, Command, Control, Event, Handle, Restart, Snapshot, Start},
    platform,
};
use vstretch_settings::Model;
use vstretch_ui::Assets;

use crate::{
    crash,
    launch::BACKGROUND,
    tray::{Action, Tray},
    window::{Request, SettingsWindow},
};

enum Signal {
    Engine(Event),
    Tray(Action),
    /// The theme, scale, screen or animation setting may be different.
    WindowsChanged,
    CloseWindow,
    /// That specific window was already closed by GPUI / Windows.
    WindowGone(WindowId),
    /// Time to look whether Explorer has the tray icon.
    CheckTray,
}

/// A sender that works from any thread, and does nothing once the app is gone.
#[derive(Clone)]
struct Queue(UnboundedSender<Signal>);

impl Queue {
    fn send(&self, signal: Signal) {
        let _ = self.0.unbounded_send(signal);
    }
}

/// Runs vstretch until someone quits, or hands over to the copy that already
/// runs. A `quiet` start opens no window, neither here nor there.
pub fn run(quiet: bool) -> Result<()> {
    let (sender, signals) = mpsc::unbounded();
    let queue = Queue(sender);
    let start = start_engine(quiet, {
        let queue = queue.clone();
        move |event| queue.send(Signal::Engine(event))
    })?;
    let Start::Running(engine, snapshot) = start else {
        return Ok(());
    };
    crash::restart_on_panic();

    let ended = Rc::new(RefCell::new(Ok(None)));
    gpui_platform::application()
        .with_assets(Assets)
        .with_windowing(WindowingRequest::Headless)
        .with_quit_mode(QuitMode::Explicit)
        .run({
            let ended = ended.clone();
            move |cx| {
                cx.spawn(async move |cx| {
                    let result = follow(engine, snapshot, quiet, queue, signals, cx).await;
                    *ended.borrow_mut() = result;
                    cx.update(|cx| cx.quit());
                })
                .detach();
            }
        });
    // The tray, the window and the instance lock are gone by now, so the new
    // version finds everything free.
    match ended.replace(Ok(None))? {
        Some(restart) => start_updated(&restart),
        None => Ok(()),
    }
}

/// Handles signals until the engine has stopped.
async fn follow(
    engine: Handle,
    snapshot: Arc<Snapshot>,
    quiet: bool,
    queue: Queue,
    mut signals: UnboundedReceiver<Signal>,
    cx: &mut AsyncApp,
) -> Result<Option<Restart>> {
    let tray = Tray::new(
        &snapshot,
        {
            let queue = queue.clone();
            move |action| queue.send(Signal::Tray(action))
        },
        {
            let queue = queue.clone();
            move || queue.send(Signal::WindowsChanged)
        },
    );
    let mut tray = match tray {
        Ok(tray) => tray,
        Err(error) => {
            // Without a tray there is no way to reach vstretch. Let the engine
            // put the screen back before giving up. Send Quit twice so a failed
            // restore cannot leave this waiting forever.
            engine.send(Command::Quit);
            engine.send(Command::Quit);
            let mut timeout = Box::pin(pause(Duration::from_secs(5), cx));
            while let Either::Left((Some(signal), rest)) = select(signals.next(), timeout).await {
                timeout = rest;
                if let Signal::Engine(Event::Exit(_)) = signal {
                    break;
                }
            }
            return Err(error);
        }
    };
    let model = cx.update(|cx| {
        cx.new(|_| Model {
            snapshot,
            engine: engine.clone(),
        })
    });
    let mut window = SettingsWindow::new(model.clone(), {
        let queue = queue.clone();
        move |request| {
            queue.send(match request {
                Request::Close => Signal::CloseWindow,
                Request::Gone(id) => Signal::WindowGone(id),
                Request::Refresh => Signal::WindowsChanged,
            })
        }
    });
    let mut tray_check = Duration::from_secs(1);
    check_tray_after(tray_check, &queue, cx);
    if !quiet {
        open(&mut window, &engine, cx).await;
    }

    while let Some(signal) = signals.next().await {
        match signal {
            Signal::Engine(Event::Changed(snapshot)) => {
                tray.update(&snapshot);
                show(snapshot, &model, cx);
            }
            Signal::Engine(Event::OpenWindow) | Signal::Tray(Action::OpenSettings) => {
                open(&mut window, &engine, cx).await;
            }
            Signal::Tray(Action::Flip) => engine.send(Command::Flip {
                delay: Duration::ZERO,
                by: Control::Tray,
            }),
            Signal::Tray(Action::InstallUpdate) => {
                engine.send(Command::InstallUpdate { show_window: false })
            }
            Signal::Tray(Action::Quit) => engine.send(Command::Quit),
            Signal::WindowsChanged => {
                tray.refresh();
                window.refresh(cx);
            }
            Signal::CloseWindow => window.close(cx).await,
            Signal::WindowGone(id) => window.gone(id, cx).await,
            Signal::CheckTray => {
                // Signing in is the busiest moment of the day. A minute is plenty.
                if !tray.is_shown() && tray_check < Duration::from_secs(60) {
                    tray.show_again();
                    tray_check *= 2;
                    check_tray_after(tray_check, &queue, cx);
                }
            }
            Signal::Engine(Event::Exit(restart)) => {
                window.close(cx).await;
                if tray.close_menu() {
                    pause(Duration::from_millis(50), cx).await;
                }
                return Ok(restart);
            }
        }
    }
    Ok(None)
}

fn show(snapshot: Arc<Snapshot>, model: &Entity<Model>, cx: &mut AsyncApp) {
    cx.update(|cx| {
        model.update(cx, |model, cx| {
            model.snapshot = snapshot;
            cx.notify();
        });
    });
}

async fn open(window: &mut SettingsWindow, engine: &Handle, cx: &mut AsyncApp) {
    if !window.is_open(cx) {
        engine.send(Command::Refresh);
    }
    if let Err(error) = window.open(cx).await {
        // The dialog waits for an answer, and the tray should work meanwhile.
        std::thread::spawn(move || {
            platform::show_error(&format!("vstretch can’t open its window: {error:#}"));
        });
    }
}

fn check_tray_after(wait: Duration, queue: &Queue, cx: &mut AsyncApp) {
    let queue = queue.clone();
    cx.spawn(async move |cx| {
        pause(wait, cx).await;
        queue.send(Signal::CheckTray);
    })
    .detach();
}

async fn pause(length: Duration, cx: &mut AsyncApp) {
    cx.background_executor().timer(length).await;
}

fn start_updated(restart: &Restart) -> Result<()> {
    let mut process = Process::new(&restart.executable);
    if !restart.show_window {
        process.arg(BACKGROUND);
    }
    process
        .spawn()
        .context("vstretch is updated but didn't start again. Open it from the Start menu.")?;
    Ok(())
}

#[cfg(not(debug_assertions))]
fn start_engine(quiet: bool, on_event: impl Fn(Event) + Send + 'static) -> Result<Start> {
    engine::start(quiet, on_event)
}

/// Debug builds can run without touching the display: see [`crate::demo`].
#[cfg(debug_assertions)]
fn start_engine(quiet: bool, on_event: impl Fn(Event) + Send + 'static) -> Result<Start> {
    match crate::demo::requested() {
        true => Ok(crate::demo::start(on_event)),
        false => engine::start(quiet, on_event),
    }
}
