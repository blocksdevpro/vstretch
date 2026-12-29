//! The settings window with a made-up engine behind it, for working on the
//! design. Clicks work and take about as long as on a real screen, but nothing
//! on this PC changes. Every command the window sends is printed.
//!
//! ```text
//! cargo run -p vstretch-settings --example preview -- --page games --state game --light
//! ```

#[path = "support/engine.rs"]
mod engine;
#[path = "support/monitors.rs"]
mod monitors;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use futures::StreamExt as _;
use gpui::{App, AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
use vstretch_core::{
    config::Profile,
    display::{GpuVendor, Mode, Size},
    engine::{HotkeyProblem, Notice, Snapshot, Target, Trial, Update},
    game::GAMES,
};
use vstretch_settings::{Model, PageName, SettingsView, WINDOW_SIZE};
use vstretch_ui::{Assets, Theme, TitleBar, theme};

use monitors::{OFFER_1080P, OFFER_1440P, snapshot};

const HELP: &str = "\
Usage: preview [--page PAGE] [--state STATE] [--dark | --light]

Pages:  presets, display, games, hotkeys, general
States:
  native      nothing going on (default)
  stretched   stretched by hand
  game        stretched for VALORANT
  switching   on its way to stretched, and stuck there
  refused     the monitor refuses every size
  recording   listening for a new hotkey
  taken       another app has the hotkey
  custom      the custom size dialog
  own-size    stretched to a custom size
  expanded    the sizes the monitor doesn't offer
  keep        a new size on trial, for 12 seconds
  added       the same with that size added
  by-hand     a native size set by hand
  update      version 2.1.0 is ready
  licenses    the license texts
  empty       Windows lists no sizes
  unknown     Windows doesn't know what native is
  amd         the same monitor on an AMD card
  1080p       a laptop with few sizes
  ultrawide   3440 × 1440

Without --dark or --light it follows Windows.";

#[derive(Clone, Copy, PartialEq)]
enum State {
    Native,
    Stretched,
    Game,
    Switching,
    Refused,
    Recording,
    Taken,
    Custom,
    OwnSize,
    Expanded,
    Keep,
    Added,
    ByHand,
    Update,
    Licenses,
    Empty,
    Unknown,
    Amd,
    Laptop,
    Ultrawide,
}

impl State {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "native" => Self::Native,
            "stretched" => Self::Stretched,
            "game" => Self::Game,
            "switching" => Self::Switching,
            "refused" => Self::Refused,
            "recording" => Self::Recording,
            "taken" => Self::Taken,
            "custom" => Self::Custom,
            "own-size" => Self::OwnSize,
            "expanded" => Self::Expanded,
            "keep" => Self::Keep,
            "added" => Self::Added,
            "by-hand" => Self::ByHand,
            "update" => Self::Update,
            "licenses" => Self::Licenses,
            "empty" => Self::Empty,
            "unknown" => Self::Unknown,
            "amd" => Self::Amd,
            "1080p" => Self::Laptop,
            "ultrawide" => Self::Ultrawide,
            _ => return None,
        })
    }

    /// Where there is something to see.
    fn page(self) -> PageName {
        match self {
            Self::Recording | Self::Taken => PageName::Hotkeys,
            Self::Game => PageName::Games,
            Self::ByHand => PageName::Display,
            Self::Update | Self::Licenses => PageName::General,
            _ => PageName::Presets,
        }
    }

    fn snapshot(self) -> Snapshot {
        let mut now = match self {
            Self::Laptop => snapshot((1920, 1080), 144, OFFER_1080P),
            Self::Ultrawide => snapshot(
                (3440, 1440),
                165,
                &[
                    (3440, 1440, &[165, 60]),
                    (2560, 1440, &[165, 60]),
                    (2560, 1080, &[165, 60]),
                    (1920, 1440, &[60]),
                    (1920, 1200, &[165, 60]),
                    (1440, 1080, &[165, 60]),
                ],
            ),
            Self::Empty => snapshot((2560, 1440), 180, &[]),
            _ => snapshot((2560, 1440), 180, OFFER_1440P),
        };
        match self {
            Self::Stretched | Self::Recording | Self::Custom | Self::Expanded => stretch(&mut now),
            Self::Game => {
                stretch(&mut now);
                now.running = vec![&GAMES[0]];
                now.stretched_for = Some(&GAMES[0]);
            }
            Self::Switching => now.switching = Some(Target::Stretch),
            Self::Refused => now.notice = Some(Notice::CantUse(Size::new(1920, 1440))),
            Self::Taken => now.hotkey_problem = Some(HotkeyProblem::Taken),
            Self::OwnSize => {
                stretch(&mut now);
                now.current = Some(mode(1280, 768, 180));
                now.config.stretch = Profile::new(1280, 768);
                now.config.custom = Some(Profile::new(1280, 768));
            }
            Self::Keep => {
                now.stretched = true;
                now.trial = Some(Trial {
                    size: Size::new(1800, 1440),
                    ends: Instant::now() + Duration::from_secs(12),
                });
            }
            Self::Added => {
                let new = Profile::new(1800, 1440);
                now.config.stretch = new.clone();
                now.config.added = vec![new];
                let modes = now.modes.iter().copied();
                now.modes = modes.chain([mode(1800, 1440, 180)]).collect();
            }
            Self::ByHand => {
                now.config.native = Some(Profile::new(1920, 1080));
                now.native = Some(mode(1920, 1080, 180));
                now.current = now.native;
            }
            Self::Update => now.update = Update::Ready("2.1.0".into()),
            Self::Unknown => {
                now.native = None;
                now.panel = None;
            }
            Self::Amd => now.vendor = GpuVendor::Amd,
            Self::Laptop => now.config.stretch = Profile::new(1280, 960),
            Self::Native | Self::Licenses | Self::Empty | Self::Ultrawide => {}
        }
        now
    }
}

fn stretch(now: &mut Snapshot) {
    now.stretched = true;
    now.waiting = false;
    now.current = Some(mode(1920, 1440, 180));
}

fn mode(width: u32, height: u32, refresh: u32) -> Mode {
    Mode {
        width,
        height,
        refresh,
    }
}

struct Arguments {
    page: PageName,
    state: State,
    theme: Option<Theme>,
}

impl Arguments {
    /// `None` when something isn't an argument.
    fn read() -> Option<Self> {
        let mut page = None;
        let mut state = State::Native;
        let mut theme = None;
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--page" => {
                    let name = arguments.next()?;
                    let found = PageName::ALL
                        .into_iter()
                        .find(|page| page.title().eq_ignore_ascii_case(&name));
                    page = Some(found?);
                }
                "--state" => state = State::parse(&arguments.next()?)?,
                "--dark" => theme = Some(Theme::dark()),
                "--light" => theme = Some(Theme::light()),
                _ => return None,
            }
        }
        Some(Self {
            page: page.unwrap_or(state.page()),
            state,
            theme,
        })
    }
}

fn main() {
    let Some(arguments) = Arguments::read() else {
        eprintln!("{HELP}");
        std::process::exit(2);
    };
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| {
            if let Err(error) = open(arguments, cx) {
                eprintln!("{error:#}");
                cx.quit();
            }
        });
}

fn open(arguments: Arguments, cx: &mut App) -> anyhow::Result<()> {
    let Arguments { page, state, theme } = arguments;
    vstretch_ui::init(cx)?;
    if let Some(theme) = theme {
        theme::pin(theme, cx);
    }

    let first = state.snapshot();
    let (engine, mut changes) = engine::start(first.clone(), state == State::Refused);
    let model = cx.new(|_| Model {
        snapshot: Arc::new(first),
        engine,
    });
    let follow = model.downgrade();
    cx.spawn(async move |cx| {
        while let Some(snapshot) = changes.next().await {
            let updated = follow.update(cx, |model, cx| {
                model.snapshot = snapshot;
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        }
    })
    .detach();

    let content = size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, content, cx))),
        titlebar: Some(TitleBar::options("vstretch preview")),
        // Stays out of the way of whatever is being typed elsewhere.
        focus: false,
        ..Default::default()
    };
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let mut view = SettingsView::new(model, window, cx);
            view.open_page(page, cx);
            match state {
                State::Recording => view.record_hotkey(window, cx),
                State::Custom => view.open_custom_dialog(window, cx),
                State::Licenses => view.open_licenses_dialog(window, cx),
                State::Expanded => view.show_missing_sizes(true, cx),
                _ => {}
            }
            view
        })
    });
    cx.spawn(async move |cx| {
        if let Err(error) = window.await {
            eprintln!("{error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    Ok(())
}
