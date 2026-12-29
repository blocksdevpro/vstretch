//! Windows process identity, error dialogs, and named locks and events.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_INVALID_PARAMETER,
            FILETIME, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0,
            WAIT_TIMEOUT,
        },
        System::Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentProcess, GetProcessTimes,
            INFINITE, OpenEventW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, ReleaseMutex, SetEvent, WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MB_OK, MessageBoxW,
        },
    },
    core::{Error as WinError, HRESULT, PCWSTR, w},
};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

use crate::game;

/// Which Windows this is.
pub(crate) struct WindowsVersion {
    /// Such as `26100.4349`.
    pub(crate) build: String,
    /// Such as `24H2`.
    pub(crate) release: String,
}

impl WindowsVersion {
    pub(crate) fn read() -> Self {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key).ok();
        let text = |name| {
            key.as_ref()
                .and_then(|key| key.get_value::<String, _>(name).ok())
                .unwrap_or("?".into())
        };
        let revision: u32 = key
            .as_ref()
            .and_then(|key| key.get_value("UBR").ok())
            .unwrap_or(0);
        Self {
            build: format!("{}.{revision}", text("CurrentBuildNumber")),
            release: text("DisplayVersion"),
        }
    }
}

/// Keeps a valid Windows handle alive and closes it when its owner leaves scope.
pub struct OwnedHandle(pub(crate) HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: each handle is created or opened once and closed by its sole owner.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An event any thread can set to wake the one waiting on it.
pub struct Signal(OwnedHandle);

// SAFETY: an event handle belongs to the whole process, and Windows lets any
// thread set it or wait on it. It is closed once, when the last owner drops it.
unsafe impl Send for Signal {}
// SAFETY: as above; no method changes anything outside the kernel object.
unsafe impl Sync for Signal {}

impl Signal {
    /// Goes back to unset once a wait has seen it.
    pub fn new() -> Result<Self> {
        // SAFETY: an unnamed event with default security needs no other memory.
        let handle = unsafe { CreateEventW(None, false, false, None) }
            .context("could not create a wake-up event")?;
        Ok(Self(OwnedHandle(handle)))
    }

    pub fn set(&self) {
        // SAFETY: the handle stays open for as long as this value lives.
        let _ = unsafe { SetEvent(self.0.0) };
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0.0
    }
}

/// Holds the instance lock, or returns None when this config already has a tray.
pub fn tray_instance(config_path: &Path) -> Result<Option<OwnedHandle>> {
    let name = mutex_name(config_path, "Tray")?;
    // SAFETY: name is nul-terminated and stays alive until CreateMutexW returns.
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
        .context("could not create tray instance lock")?;
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let owned = OwnedHandle(handle);
    Ok(if exists { None } else { Some(owned) })
}

/// Auto-reset event signaled when a second launch asks the running tray to show itself.
pub fn tray_activation_event(config_path: &Path) -> Result<OwnedHandle> {
    let name = mutex_name(config_path, "Activate")?;
    // SAFETY: name is nul-terminated and stays alive until CreateEventW returns.
    let handle = unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }
        .context("could not create tray activation event")?;
    Ok(OwnedHandle(handle))
}

/// Signals an already-running tray instance for `config_path` to show its menu.
pub fn signal_running_tray(config_path: &Path) {
    let Ok(name) = mutex_name(config_path, "Activate") else {
        return;
    };
    // Allow the existing tray process to bring its popup menu to the foreground.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    // SAFETY: name is nul-terminated and remains valid for OpenEventW.
    if let Ok(handle) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) } {
        let owned = OwnedHandle(handle);
        let _ = unsafe { SetEvent(owned.0) };
    }
}

fn mutex_name(config_path: &Path, purpose: &str) -> Result<Vec<u16>> {
    let mut hash = DefaultHasher::new();
    std::path::absolute(config_path)?
        .to_string_lossy()
        .to_lowercase()
        .hash(&mut hash);
    Ok(format!("Local\\vstretch.{purpose}.{:x}", hash.finish())
        .encode_utf16()
        .chain(Some(0))
        .collect())
}

/// Releases the config file mutex before closing its handle.
pub struct ConfigFileLock(OwnedHandle);

impl Drop for ConfigFileLock {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after this thread acquires the mutex.
        let _ = unsafe { ReleaseMutex(self.0.0) };
    }
}

/// Coordinates short reads and replacements across copies of vstretch.
pub fn config_file_lock(config_path: &Path) -> Result<ConfigFileLock> {
    let name = mutex_name(config_path, "ConfigFile")?;
    named_lock(&name, "config file lock")
}

/// Every copy of vstretch changes the same primary display.
pub fn display_lock() -> Result<ConfigFileLock> {
    let name: Vec<u16> = "Local\\vstretch.Display"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    named_lock(&name, "display lock")
}

fn named_lock(name: &[u16], what: &str) -> Result<ConfigFileLock> {
    // SAFETY: name is nul-terminated; the returned handle is owned until it closes.
    let handle = OwnedHandle(
        unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }
            .with_context(|| format!("could not create {what}"))?,
    );
    // SAFETY: handle owns a valid mutex for the entire wait.
    match unsafe { WaitForSingleObject(handle.0, INFINITE) } {
        // An abandoned mutex is also acquired. Atomic file replacement lets a
        // new process continue after the previous owner crashed.
        WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(ConfigFileLock(handle)),
        WAIT_FAILED => {
            Err(WinError::from_thread()).with_context(|| format!("could not acquire {what}"))
        }
        status => bail!("unexpected {what} status: {}", status.0),
    }
}

/// Creation time distinguishes a live owner from a reused Windows process ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub created: u64,
}

fn process_created(handle: HANDLE) -> Result<u64> {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: handle is valid; every output points to a writable FILETIME.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .context("read display session owner's creation time")?;
    Ok((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

pub fn current_process_identity() -> Result<ProcessIdentity> {
    Ok(ProcessIdentity {
        pid: std::process::id(),
        // SAFETY: Windows' current-process pseudo-handle needs no CloseHandle.
        created: process_created(unsafe { GetCurrentProcess() })?,
    })
}

pub fn process_is_alive(identity: ProcessIdentity) -> Result<bool> {
    // SAFETY: OpenProcess validates the ID and returns an owned handle.
    let handle = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            identity.pid,
        )
    } {
        Ok(handle) => OwnedHandle(handle),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {
            return Ok(false);
        }
        // Another vstretch that runs as administrator, or a Windows service that
        // got the ID after a restart. Only the name tells them apart.
        Err(error) if error.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => {
            let name = game::process_name(identity.pid);
            return Ok(name.is_some_and(|name| name.to_lowercase().starts_with("vstretch")));
        }
        Err(error) => return Err(error).context("check display session owner"),
    };
    // SAFETY: the process handle stays alive throughout this nonblocking query.
    match unsafe { WaitForSingleObject(handle.0, 0) } {
        WAIT_OBJECT_0 => Ok(false),
        WAIT_TIMEOUT => Ok(process_created(handle.0)? == identity.created),
        WAIT_FAILED => Err(WinError::from_thread()).context("check display session owner"),
        status => bail!("unexpected process wait status: {}", status.0),
    }
}

pub fn show_error(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings are nul-terminated and stay alive while the dialog runs.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("vstretch"),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_owner_checks_process_creation_time() -> Result<()> {
        let current = current_process_identity()?;
        assert!(process_is_alive(current)?);
        assert!(!process_is_alive(ProcessIdentity {
            created: current.created + 1,
            ..current
        })?);
        Ok(())
    }

    #[test]
    fn a_windows_process_is_no_recovery_owner() -> Result<()> {
        // The kernel's own process, which nobody may look into.
        let system = ProcessIdentity { pid: 4, created: 1 };
        assert!(!process_is_alive(system)?);
        Ok(())
    }

    #[test]
    fn only_one_tray_instance_holds_the_lock() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let first = tray_instance(&path).unwrap();
        assert!(first.is_some());
        assert!(tray_instance(&path).unwrap().is_none());
        drop(first);
        assert!(tray_instance(&path).unwrap().is_some());
    }

    #[test]
    fn signal_running_tray_sets_the_activation_event() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        let event = tray_activation_event(&path).unwrap();
        // SAFETY: `event` stays open until the test ends, here and below.
        assert_eq!(unsafe { WaitForSingleObject(event.0, 0) }, WAIT_TIMEOUT);
        signal_running_tray(&path);
        assert_eq!(unsafe { WaitForSingleObject(event.0, 0) }, WAIT_OBJECT_0);
        // Auto-reset clears immediately after a successful wait.
        assert_eq!(unsafe { WaitForSingleObject(event.0, 0) }, WAIT_TIMEOUT);
    }
}
