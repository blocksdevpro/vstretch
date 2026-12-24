//! The settings window, which exists only while it is open.
//!
//! Closing it also lets go of the graphics card. Opening and closing take a
//! moment, so [`SettingsWindow`] does one at a time: its owner awaits each call
//! and takes the next request from its queue only then.

mod native;
mod spot;

use std::{cell::Cell, rc::Rc};

use anyhow::{Context as _, Result};
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, GraphicalEnvironment, Subscription,
    TitlebarOptions, Window, WindowHandle, WindowOptions, WindowingRequest, px, size,
};
use vstretch_settings::{Model, SettingsView, WINDOW_SIZE};
use vstretch_ui::{ActiveTheme, Theme};

use native::{NativeWindow, WindowIcons};
use spot::{Area, Spot};

/// What the window wants from its owner, who calls the method of that name when
/// it is this request's turn.
pub enum Request {
    /// Someone pressed the close button.
    Close,
    Refresh,
}

type Ask = Rc<dyn Fn(Request)>;

pub struct SettingsWindow {
    model: Entity<Model>,
    last: Last,
    open: Option<Open>,
    ask: Ask,
    /// Fonts and controls load with the first window. Most days nobody opens one.
    ready: bool,
}

struct Open {
    handle: WindowHandle<SettingsView>,
    native: NativeWindow,
    _frame: Entity<Frame>,
}

/// How the window was left. Shared with the open window, which keeps it current.
#[derive(Clone, Default)]
struct Last {
    spot: Rc<Cell<Option<Spot>>>,
    maximized: Rc<Cell<bool>>,
}

impl SettingsWindow {
    pub fn new(model: Entity<Model>, ask: impl Fn(Request) + 'static) -> Self {
        Self {
            model,
            last: Last::default(),
            open: None,
            ask: Rc::new(ask),
            ready: false,
        }
    }

    /// Opens the window, or brings the open one to the front.
    pub async fn open(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if let Some(open) = &self.open {
            open.native.bring_to_front();
            return Ok(());
        }
        if !self.ready {
            cx.update(vstretch_ui::init)?;
            self.ready = true;
        }
        let graphics = WindowingRequest::Windowed(GraphicalEnvironment::detect());
        cx.update(|cx| cx.request_windowing(graphics))
            .await
            .context("start the graphics card")?;
        match self.create(cx).await {
            Ok(open) => {
                let maximized = self.last.maximized.get();
                open.native.show(maximized);
                self.open = Some(open);
                Ok(())
            }
            Err(error) => {
                self.release(cx).await;
                Err(error)
            }
        }
    }

    /// Makes the window in its place, but hidden.
    async fn create(&self, cx: &mut AsyncApp) -> Result<Open> {
        cx.update(follow_animation_setting);
        let (width, height) = WINDOW_SIZE;
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("vstretch".into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(width), px(height))),
            // Windows would show it before there is anything to see.
            show: false,
            focus: false,
            ..Default::default()
        };
        let model = self.model.clone();
        let handle = cx
            .update(|cx| {
                cx.open_window(options, move |window, cx| {
                    cx.new(|cx| SettingsView::new(model, window, cx))
                })
            })
            .await
            .context("open the settings window")?;
        let native =
            cx.update(|cx| handle.update(cx, |_, window, _| NativeWindow::of(window)))??;

        let mut spot = self.last.spot.get().unwrap_or_else(first_spot);
        let screen = native::screen_with(spot.area());
        let area = spot.settle(screen);
        self.last.spot.set(Some(spot));
        native.place(area, screen);

        let last = self.last.clone();
        let ask = self.ask.clone();
        let frame = cx.update(|cx| {
            handle.update(cx, |_, window, cx| {
                window.on_window_should_close(cx, {
                    let ask = ask.clone();
                    move |_, _| {
                        // GPUI would close it at some later moment, and a click
                        // on the tray icon could slip in between.
                        ask(Request::Close);
                        false
                    }
                });
                cx.new(|cx| Frame::new(native, last, ask, window, cx))
            })
        })?;
        Ok(Open {
            handle,
            native,
            _frame: frame,
        })
    }

    pub async fn close(&mut self, cx: &mut AsyncApp) {
        if let Some(open) = &self.open {
            // An error means that it is already gone.
            let _ = cx.update(|cx| {
                open.handle
                    .update(cx, |_, window, _| window.remove_window())
            });
            self.release(cx).await;
        }
    }

    async fn release(&mut self, cx: &mut AsyncApp) {
        self.open = None;
        // Fails only when it is already released.
        let _ = cx
            .update(|cx| cx.request_windowing(WindowingRequest::Headless))
            .await;
    }

    /// Windows changed something: the screen, the scale, or the animation setting.
    pub fn refresh(&self, cx: &mut AsyncApp) {
        let Some(open) = &self.open else {
            return;
        };
        cx.update(follow_animation_setting);
        let native = open.native;
        let screen = native.screen();
        let Some(mut spot) = self.last.spot.get() else {
            return;
        };
        let area = spot.settle(screen);
        self.last.spot.set(Some(spot));
        // These two get their place when they are restored.
        if !native.is_minimized() && !native.is_maximized() {
            native.place(area, screen);
        }
    }
}

/// In the middle of the screen with the tray.
fn first_spot() -> Spot {
    let screen = native::tray_screen();
    let (width, height) = native::outer_size(WINDOW_SIZE, screen.dpi);
    Spot::new(Area::centered(width, height, screen.work), screen)
}

fn follow_animation_setting(cx: &mut App) {
    cx.set_reduce_motion(!native::animations_enabled());
}

/// Keeps the title bar and the remembered place current while the window is open.
struct Frame {
    native: NativeWindow,
    last: Last,
    ask: Ask,
    icons: Option<WindowIcons>,
    /// Minimized or maximized, so its place says nothing about where it belongs.
    aside: bool,
    _subscriptions: [Subscription; 2],
}

impl Frame {
    fn new(
        native: NativeWindow,
        last: Last,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut frame = Self {
            native,
            last,
            ask,
            icons: None,
            aside: false,
            _subscriptions: [
                cx.observe_global::<Theme>(|frame, cx| frame.dress(cx)),
                cx.observe_window_bounds(window, |frame, _, cx| frame.moved(cx)),
            ],
        };
        frame.dress(cx);
        frame
    }

    fn dress(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        self.native.tint(theme);
        let dpi = self.native.screen().dpi;
        if !self
            .icons
            .as_ref()
            .is_some_and(|icons| icons.fit(theme.dark, dpi))
            // Without its own icons the window has the executable's.
            && let Ok(icons) = WindowIcons::set(self.native, theme.dark, dpi)
        {
            self.icons = Some(icons);
        }
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        let screen = self.native.screen();
        if self
            .icons
            .as_ref()
            .is_some_and(|icons| !icons.fit(cx.theme().dark, screen.dpi))
        {
            self.dress(cx);
        }
        let minimized = self.native.is_minimized();
        let maximized = self.native.is_maximized();
        if !minimized {
            self.last.maximized.set(maximized);
        }
        if minimized || maximized {
            self.aside = true;
            return;
        }
        if let (Some(mut spot), Some(area)) = (self.last.spot.get(), self.native.area(screen)) {
            spot.moved(area, screen);
            self.last.spot.set(Some(spot));
        }
        if std::mem::take(&mut self.aside) {
            // The screen may have become smaller while the window was away.
            (self.ask)(Request::Refresh);
        }
    }
}
