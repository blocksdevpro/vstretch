//! Notices edits of the settings file and a new executable, without reading
//! either again and again.

use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification, FindFirstChangeNotificationW,
            FindNextChangeNotification,
        },
    },
    core::PCWSTR,
};

use crate::{
    config::Config,
    engine::last_error,
    update::{Executable, ExecutableWatch},
};

/// A handle that is set when a file in one folder changes.
struct Folder(HANDLE);

impl Folder {
    fn watch(folder: &Path, changes: FILE_NOTIFY_CHANGE) -> Result<Self> {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: path is nul-terminated and stays alive until the call returns.
        let handle = unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false, changes) }
            .context("could not watch a folder for changes")?;
        Ok(Self(handle))
    }

    /// Has to come before looking at the files, or a change in between is lost.
    fn wait_for_next(&self) {
        // SAFETY: the handle is a live change notification until this is dropped.
        let _ = unsafe { FindNextChangeNotification(self.0) };
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: closed once, with the function that belongs to this handle.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

/// Watches the folder `file` is in. Without a watch the app still works; it
/// only learns about changes later.
fn watch_folder_of(file: &Path, changes: FILE_NOTIFY_CHANGE) -> Option<Folder> {
    let watch = file
        .parent()
        .context("no folder to watch")
        .and_then(|folder| Folder::watch(folder, changes));
    watch
        .inspect_err(|error| last_error::record(&format!("{error:#}")))
        .ok()
}

/// Enough to see that a file is another one than before.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// An editor may write a file in several steps.
const LET_WRITING_FINISH: Duration = Duration::from_millis(100);
/// A file that is open elsewhere or half written gets this many more tries.
/// After that the next change of the file starts over.
const TRIES: u32 = 5;
const TRY_AGAIN: Duration = Duration::from_millis(400);

pub(super) struct SettingsFile {
    path: PathBuf,
    folder: Option<Folder>,
    /// The file as it was last read.
    seen: Stamp,
    read_at: Option<Instant>,
    tries: u32,
}

impl SettingsFile {
    pub(super) fn watch(path: PathBuf) -> Self {
        let changes =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
        Self {
            folder: watch_folder_of(&path, changes),
            seen: stamp(&path),
            read_at: None,
            tries: 0,
            path,
        }
    }

    pub(super) fn handle(&self) -> Option<HANDLE> {
        self.folder.as_ref().map(|folder| folder.0)
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.read_at
    }

    /// The folder changed, or the window opened and wants to be sure.
    pub(super) fn look(&mut self, now: Instant) {
        if let Some(folder) = &self.folder {
            folder.wait_for_next();
        }
        if stamp(&self.path) != self.seen {
            self.tries = 0;
            self.read_at = Some(now + LET_WRITING_FINISH);
        }
    }

    /// Returns the settings once the changed file can be read and is valid.
    /// Until then the last valid settings stay in use.
    pub(super) fn update(&mut self, now: Instant) -> Option<Config> {
        if self.read_at.is_none_or(|at| at > now) {
            return None;
        }
        self.read_at = None;
        let stamp = stamp(&self.path);
        match Config::load() {
            Ok(config) => {
                self.seen = stamp;
                Some(config)
            }
            Err(error) => {
                self.tries += 1;
                if self.tries < TRIES {
                    self.read_at = Some(now + TRY_AGAIN);
                } else {
                    self.seen = stamp;
                    last_error::record(&format!("settings file: {error:#}"));
                }
                None
            }
        }
    }
}

/// An installer needs a moment to put everything in place.
const LET_INSTALLING_FINISH: Duration = Duration::from_millis(500);
const LOOK_AGAIN: Duration = Duration::from_secs(1);

pub(super) struct ExecutableFile {
    watch: ExecutableWatch,
    folder: Option<Folder>,
    look_at: Option<Instant>,
}

impl ExecutableFile {
    /// Reads the whole executable once, so call it after the app is up.
    pub(super) fn watch(path: &Path) -> Option<Self> {
        // A running program can't be overwritten, only moved away. So names are
        // enough, and a busy Downloads folder stays quiet.
        let folder = watch_folder_of(path, FILE_NOTIFY_CHANGE_FILE_NAME);
        ExecutableWatch::new(path.to_owned())
            .inspect_err(|error| last_error::record(&format!("own executable: {error:#}")))
            .ok()
            .map(|watch| Self {
                watch,
                folder,
                look_at: None,
            })
    }

    pub(super) fn handle(&self) -> Option<HANDLE> {
        self.folder.as_ref().map(|folder| folder.0)
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.look_at
    }

    pub(super) fn look(&mut self, now: Instant) {
        if let Some(folder) = &self.folder {
            folder.wait_for_next();
        }
        self.look_at = Some(now + LET_INSTALLING_FINISH);
    }

    /// Looks again in a second, for as long as someone is still busy.
    pub(super) fn look_again(&mut self, now: Instant) {
        self.look_at = Some(now + LOOK_AGAIN);
    }

    pub(super) fn is_replaced(&mut self, now: Instant) -> bool {
        if self.look_at.is_none_or(|at| at > now) {
            return false;
        }
        self.look_at = None;
        match self.watch.check() {
            Executable::Same => false,
            Executable::Busy => {
                self.look_again(now);
                false
            }
            Executable::Replaced => true,
        }
    }
}
