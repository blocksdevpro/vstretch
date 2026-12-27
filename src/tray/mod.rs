//! The tray icon and its short menu.
//!
//! Everything here runs on the main thread, inside the message loop that GPUI
//! already has. Clicks are only passed on as [`Action`]s: Windows can deliver
//! them while GPUI is busy, so nothing may act on them right away.

mod icon;
mod menu;
mod theme;

use anyhow::{Context, Result};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, menu::MenuEvent,
};
use vstretch_core::engine::Snapshot;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{EndMenu, SendMessageW},
};

use icon::Picture;
use menu::TrayMenu;

/// What someone asked for in the tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    OpenSettings,
    Flip,
    InstallUpdate,
    Quit,
}

/// Removes the icon when dropped.
pub struct Tray {
    icon: TrayIcon,
    menu: TrayMenu,
    stretched: bool,
    /// What Explorer took last. `None` when it refused, so it is tried again.
    picture: Option<Picture>,
    desired_tooltip: String,
    shown_tooltip: Option<String>,
}

impl Tray {
    /// `windows_changed` runs when Windows' theme, scale, screen or animation
    /// setting may be different. Call [`Tray::refresh`] soon after.
    pub fn new(
        snapshot: &Snapshot,
        act: impl Fn(Action) + Clone + Send + Sync + 'static,
        windows_changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let menu = TrayMenu::new(snapshot)?;
        let picture = Picture::now(snapshot.stretched);
        let tooltip = tooltip(snapshot);
        let icon = TrayIconBuilder::new()
            .with_icon(picture.load()?)
            .with_tooltip(&tooltip)
            .with_menu(Box::new(menu.root.clone()))
            .with_menu_on_left_click(false)
            .build()
            .context("could not create the tray icon")?;
        theme::follow_windows(HWND(icon.window_handle()), windows_changed)?;

        TrayIconEvent::set_event_handler(Some({
            let act = act.clone();
            move |event| {
                // A double click ends in the same request twice, which opens one window.
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    act(Action::OpenSettings);
                }
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(action) = menu::action(event.id()) {
                act(action);
            }
        }));
        Ok(Self {
            icon,
            menu,
            stretched: snapshot.stretched,
            picture: Some(picture),
            desired_tooltip: tooltip.clone(),
            shown_tooltip: Some(tooltip),
        })
    }

    pub fn update(&mut self, snapshot: &Snapshot) {
        // The menu can only refuse a change it already has.
        let _ = self.menu.update(snapshot);
        self.stretched = snapshot.stretched;
        self.desired_tooltip = tooltip(snapshot);
        self.refresh();
    }

    /// Picks the icon and tooltip again for the taskbar's color and scale, or
    /// after Explorer restarts.
    pub fn refresh(&mut self) {
        let picture = Picture::now(self.stretched);
        if self.picture != Some(picture) {
            let taken = picture
                .load()
                .is_ok_and(|icon| self.icon.set_icon(Some(icon)).is_ok());
            self.picture = taken.then_some(picture);
        }
        if self.shown_tooltip.as_deref() != Some(self.desired_tooltip.as_str()) {
            let taken = self.icon.set_tooltip(Some(&self.desired_tooltip)).is_ok();
            self.shown_tooltip = taken.then(|| self.desired_tooltip.clone());
        }
    }

    /// Whether Explorer has the icon, in the taskbar or behind its arrow.
    pub fn is_shown(&self) -> bool {
        self.icon.rect().is_some()
    }

    /// Explorer can be too busy to take the icon while someone signs in, and
    /// doesn't ask for it later. This offers it again.
    pub fn show_again(&self) {
        let message = theme::taskbar_created();
        if message == 0 {
            return;
        }
        let window = HWND(self.icon.window_handle());
        // SAFETY: the window belongs to this thread and lives as long as `icon`.
        unsafe { SendMessageW(window, message, None, None) };
    }

    /// Closes the open menu. True when there was one: Windows is then still
    /// inside it, and the tray must not go away before the next message.
    pub fn close_menu(&self) -> bool {
        // SAFETY: ends a menu of this thread, or fails when there is none.
        unsafe { EndMenu() }.is_ok()
    }
}

/// Short enough for the 127 characters Windows shows.
fn tooltip(snapshot: &Snapshot) -> String {
    format!("vstretch: {}", snapshot.status())
}
