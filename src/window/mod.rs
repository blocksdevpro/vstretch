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
    App, AppContext, AsyncApp, Context, Entity, GraphicalEnvironment, Subscription, Window,
    WindowHandle, WindowId, WindowOptions, WindowingRequest, px, size,
};
use vstretch_settings::{Model, SettingsView, WINDOW_SIZE};
use vstretch_ui::{ActiveTheme, Theme, TitleBar};

use native::{NativeWindow, WindowIcons};
use spot::{Area, Spot};

/// What the window wants from its owner, who calls the method of that name when
/// it is this request's turn.
pub enum Request {
    /// Someone pressed the close button.
    Close,
    /// That specific window went away outside [`SettingsWindow::close`].
    Gone(WindowId),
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
    /// True while vstretch itself is moving the window, so Windows' re-entrant
    /// bounds callbacks don't overwrite the user's remembered place.
    placing: Rc<Cell<bool>>,
    /// True between restoring from a screen change while aside and the queued
    /// refresh placing it back, so both `WM_MOVE` and `WM_SIZE` don't record
    /// Windows' stale restore bounds.
    restoring: Rc<Cell<bool>>,
}

impl Last {
    fn place(&self, native: NativeWindow, area: Area, screen: spot::Screen) {
        struct Reset(Rc<Cell<bool>>);
        impl Drop for Reset {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        self.placing.set(true);
        let _reset = Reset(self.placing.clone());
        native.place(area, screen);
    }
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

    pub fn is_open(&self, cx: &AsyncApp) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| cx.update(|cx| open.handle.read(cx).is_ok()))
    }

    /// Opens the window, or brings the open one to the front.
    pub async fn open(&mut self, cx: &mut AsyncApp) -> Result<()> {
        if let Some(open) = &self.open {
            if cx.update(|cx| open.handle.read(cx).is_ok()) {
                open.native.bring_to_front();
                return Ok(());
            }
            // The window went away outside our close path.
            self.release(cx).await;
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
        self.last.restoring.set(false);
        cx.update(follow_animation_setting);
        let (width, height) = WINDOW_SIZE;
        let options = WindowOptions {
            titlebar: Some(TitleBar::options("vstretch")),
            window_min_size: Some(size(px(width), px(height))),
            // Windows would show it before there is anything to see.
            show: false,
            focus: false,
            ..Default::default()
        };
        let model = self.model.clone();
        let ask = self.ask.clone();
        let handle = cx
            .update(|cx| {
                cx.open_window(options, move |window, cx| {
                    window.on_window_should_close(cx, {
                        let ask = ask.clone();
                        move |_, _| {
                            // GPUI would close it at some later moment, and a click
                            // on the tray icon could slip in between.
                            ask(Request::Close);
                            false
                        }
                    });
                    cx.new(|cx| SettingsView::new(model, window, cx))
                })
            })
            .await
            .context("open the settings window")?;
        let finish = || -> Result<Open> {
            let native =
                cx.update(|cx| handle.update(cx, |_, window, _| NativeWindow::of(window)))??;

            if let Some(mut spot) = self.last.spot.get().or_else(first_spot)
                && let Some(screen) = native::screen_with(spot.area()).or_else(|| native.screen())
            {
                let area = spot.settle(screen);
                self.last.spot.set(Some(spot));
                self.last.place(native, area, screen);
            }

            let last = self.last.clone();
            let ask = self.ask.clone();
            let frame = cx.update(|cx| {
                handle.update(cx, |_, window, cx| {
                    cx.new(|cx| Frame::new(native, last, ask, window, cx))
                })
            })?;
            Ok(Open {
                handle,
                native,
                _frame: frame,
            })
        };
        match finish() {
            Ok(open) => Ok(open),
            Err(error) => {
                // Remove the leaked window so `release` can return to headless mode.
                let _ = cx.update(|cx| handle.update(cx, |_, window, _| window.remove_window()));
                Err(error)
            }
        }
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

    pub async fn gone(&mut self, id: WindowId, cx: &mut AsyncApp) {
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.handle.window_id() == id)
        {
            self.release(cx).await;
        }
    }

    async fn release(&mut self, cx: &mut AsyncApp) {
        self.open = None;
        self.last.restoring.set(false);
        // Fails only when it is already released.
        let _ = cx
            .update(|cx| cx.request_windowing(WindowingRequest::Headless))
            .await;
    }

    /// Windows changed something: the screen, the scale, or the animation setting.
    pub fn refresh(&self, cx: &mut AsyncApp) {
        struct ClearRestoring(Rc<Cell<bool>>);
        impl Drop for ClearRestoring {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _clear = ClearRestoring(self.last.restoring.clone());
        let Some(open) = &self.open else {
            return;
        };
        cx.update(follow_animation_setting);
        let native = open.native;
        let Some(screen) = native.screen() else {
            return;
        };
        let Some(mut spot) = self.last.spot.get() else {
            return;
        };
        let area = spot.settle(screen);
        self.last.spot.set(Some(spot));
        // These two get their place when they are restored.
        if !native.is_minimized() && !native.is_maximized() {
            self.last.place(native, area, screen);
        }
    }
}

/// In the middle of the screen with the tray.
fn first_spot() -> Option<Spot> {
    let screen = native::tray_screen()?;
    let (width, height) = native::outer_size(WINDOW_SIZE, screen.dpi);
    Some(Spot::new(
        Area::centered(width, height, screen.work),
        screen,
    ))
}

fn follow_animation_setting(cx: &mut App) {
    cx.set_reduce_motion(!native::animations_enabled());
}

/// Keeps the icons and the remembered place current while the window is open.
struct Frame {
    native: NativeWindow,
    last: Last,
    ask: Ask,
    icons: Option<WindowIcons>,
    /// The screen as it was when the window was minimized or maximized.
    aside: Option<spot::Screen>,
    _subscriptions: [Subscription; 3],
}

impl Frame {
    fn new(
        native: NativeWindow,
        last: Last,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = window.window_handle().window_id();
        let on_close = ask.clone();
        let mut frame = Self {
            native,
            last,
            ask,
            icons: None,
            aside: None,
            _subscriptions: [
                cx.observe_global::<Theme>(|frame, cx| frame.dress(cx)),
                cx.observe_window_bounds(window, |frame, _, cx| frame.moved(cx)),
                cx.on_window_closed(move |_, closed| {
                    if closed == id {
                        on_close(Request::Gone(id));
                    }
                }),
            ],
        };
        frame.dress(cx);
        frame
    }

    fn dress(&mut self, cx: &mut Context<Self>) {
        let dark = cx.theme().dark;
        let Some(screen) = self.native.screen() else {
            return;
        };
        let dpi = screen.dpi;
        if !self
            .icons
            .as_ref()
            .is_some_and(|icons| icons.fit(dark, dpi))
            // Without its own icons the window has the executable's.
            && let Ok(icons) = WindowIcons::set(self.native, dark, dpi)
        {
            self.icons = Some(icons);
        }
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = self.native.screen() else {
            return;
        };
        if !self
            .icons
            .as_ref()
            .is_some_and(|icons| icons.fit(cx.theme().dark, screen.dpi))
        {
            self.dress(cx);
        }
        if self.last.placing.get() {
            return;
        }
        let minimized = self.native.is_minimized();
        let maximized = self.native.is_maximized();
        if !minimized {
            self.last.maximized.set(maximized);
        }
        if minimized || maximized {
            self.aside = self.aside.or(Some(screen));
            return;
        }
        if self.aside.take().is_some_and(|before| before != screen) {
            // The screen changed while the window was aside; ignore both
            // WM_MOVE and WM_SIZE until the queued refresh settles it.
            self.last.restoring.set(true);
            (self.ask)(Request::Refresh);
            return;
        }
        if self.last.restoring.get() {
            return;
        }
        if let Some(area) = self.native.area(screen) {
            let spot = match self.last.spot.get() {
                Some(mut spot) => {
                    spot.moved(area, screen);
                    spot
                }
                None => Spot::new(area, screen),
            };
            self.last.spot.set(Some(spot));
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if self.icons.is_some() {
            self.native.clear_icons();
        }
    }
}
