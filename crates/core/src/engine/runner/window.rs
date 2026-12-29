//! The engine thread's hidden window, and what Windows sends to it.
//!
//! It is a real top-level window rather than a message-only one, because only
//! those hear that the display changed.

use std::{
    cell::Cell,
    marker::PhantomData,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EVENT_SYSTEM_FOREGROUND, GetMessageTime, MSG, PM_REMOVE, PeekMessageW,
                RegisterClassW, SetCoalescableTimer, WINEVENT_OUTOFCONTEXT, WM_DISPLAYCHANGE,
                WM_HOTKEY, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
            },
        },
    },
    core::w,
};

/// How often to make sure no change of the foreground window was missed.
/// Windows may be this late too, so the check can share a wake-up.
const CHECK_EVERY: Duration = Duration::from_secs(3);
const CHECK_TIMER: usize = 1;

/// What arrived since the last [`Window::receive`].
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Received {
    pub(super) display_changed: bool,
    pub(super) foreground_changed: bool,
    /// Time to make sure nothing was missed.
    pub(super) check: bool,
    /// When the hotkey was pressed.
    pub(super) hotkey: Option<Instant>,
}

thread_local! {
    /// Windows calls back in the middle of other calls, also while the engine
    /// is changing the display. So the callbacks only take notes here.
    static RECEIVED: Cell<Received> = const { Cell::new(Received {
        display_changed: false,
        foreground_changed: false,
        check: false,
        hotkey: None,
    }) };
}

fn note(change: impl FnOnce(&mut Received)) {
    let mut received = RECEIVED.get();
    change(&mut received);
    RECEIVED.set(received);
}

/// Belongs to the thread that opened it: its messages arrive nowhere else.
pub(super) struct Window {
    handle: HWND,
    foreground: HWINEVENTHOOK,
    _this_thread: PhantomData<*const ()>,
}

impl Window {
    pub(super) fn open() -> Result<Self> {
        // SAFETY: a null name means this executable, which stays loaded.
        let instance = unsafe { GetModuleHandleW(None) }?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: w!("vstretch.engine"),
            ..Default::default()
        };
        // SAFETY: the class name is a constant and on_message has the right type.
        // Registering twice in one process fails harmlessly: the class exists.
        unsafe { RegisterClassW(&class) };
        // SAFETY: the class was registered above, and every other argument is a
        // constant or null. The window is destroyed once, when this is dropped.
        let handle = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("vstretch.engine"),
                w!("vstretch"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
        }
        .context("could not create the engine's window")?;
        // SAFETY: on_foreground has the right type and lives in this executable.
        // The hook is removed when this is dropped, on the same thread.
        let foreground = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        let every = CHECK_EVERY.as_millis() as u32;
        // SAFETY: the window is alive, and its messages answer the timer.
        unsafe { SetCoalescableTimer(Some(handle), CHECK_TIMER, every, None, every) };
        Ok(Self {
            handle,
            foreground,
            _this_thread: PhantomData,
        })
    }

    pub(super) fn handle(&self) -> HWND {
        self.handle
    }

    /// Reads every waiting message and returns what it was about.
    pub(super) fn receive(&self) -> Received {
        let mut message = MSG::default();
        // SAFETY: message is writable for PeekMessageW, and DispatchMessageW only
        // borrows it. Callbacks for the hook run in here too.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: as above.
            unsafe { DispatchMessageW(&message) };
        }
        RECEIVED.take()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: both were created on this thread and are released once. The
        // timer goes with the window.
        unsafe {
            if !self.foreground.is_invalid() {
                let _ = UnhookWinEvent(self.foreground);
            }
            let _ = DestroyWindow(self.handle);
        }
        RECEIVED.take();
    }
}

/// When the message being handled was posted.
fn message_time() -> Instant {
    // SAFETY: both only read a number.
    let (posted, now) = unsafe { (GetMessageTime() as u32, GetTickCount()) };
    let age = Duration::from_millis(now.wrapping_sub(posted).into());
    let now = Instant::now();
    now.checked_sub(age).unwrap_or(now)
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_DISPLAYCHANGE => note(|received| received.display_changed = true),
        WM_HOTKEY => note(|received| received.hotkey = Some(message_time())),
        WM_TIMER => note(|received| received.check = true),
        // SAFETY: passes on exactly what Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    note(|received| received.foreground_changed = true);
}
