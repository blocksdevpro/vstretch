//! Notices edits of the settings file and a new executable, without reading
//! either again and again.

use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context, Error, Result};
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
    last_error,
    update::{Executable, ExecutableWatch},
};

/// A handle that is set when a file in one folder changes.
struct Watch(HANDLE);

impl Watch {
    fn open(folder: &Path, changes: FILE_NOTIFY_CHANGE) -> Result<Self> {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: path is nul-terminated and stays alive until the call returns.
        let handle = unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false, changes) }
            .context("could not watch a folder for changes")?;
        Ok(Self(handle))
    }

    /// Call only after the handle was set. Has to come before looking at the
    /// files, or a change in between is lost.
    fn wait_for_next(&self) -> Result<()> {
        // SAFETY: the handle is a live change notification until this is dropped.
        unsafe { FindNextChangeNotification(self.0) }
            .context("could not go on watching a folder for changes")
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: closed once, with the function that belongs to this handle.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

/// How long to wait before watching a folder again that couldn't be watched.
const WATCH_AGAIN: Duration = Duration::from_secs(60);

/// Watches the folder a file is in. Without a watch the app still works; it only
/// learns about changes later.
struct Folder {
    path: PathBuf,
    changes: FILE_NOTIFY_CHANGE,
    watch: Option<Watch>,
    open_at: Option<Instant>,
    /// Once is enough for the bug report.
    has_complained: bool,
}

impl Folder {
    fn of(file: &Path, changes: FILE_NOTIFY_CHANGE, now: Instant) -> Self {
        let mut folder = Self {
            path: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            changes,
            watch: None,
            open_at: None,
            has_complained: false,
        };
        folder.open(now);
        folder
    }

    fn handle(&self) -> Option<HANDLE> {
        self.watch.as_ref().map(|watch| watch.0)
    }

    /// The handle was set.
    fn notified(&mut self, now: Instant) {
        if let Some(Err(error)) = self.watch.as_ref().map(Watch::wait_for_next) {
            // The handle would stay set and never let the engine sleep.
            self.give_up(&error, now);
        }
    }

    /// Watches again when it is time to. True if something may have changed while
    /// nobody was looking.
    fn reopen(&mut self, now: Instant) -> bool {
        self.open_at.is_some_and(|at| at <= now) && self.open(now)
    }

    fn open(&mut self, now: Instant) -> bool {
        self.open_at = None;
        match Watch::open(&self.path, self.changes) {
            Ok(watch) => self.watch = Some(watch),
            Err(error) => self.give_up(&error, now),
        }
        self.watch.is_some()
    }

    fn give_up(&mut self, error: &Error, now: Instant) {
        self.watch = None;
        self.open_at = Some(now + WATCH_AGAIN);
        if !std::mem::replace(&mut self.has_complained, true) {
            last_error::record(&format!("{error:#}"));
        }
    }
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
    folder: Folder,
    /// The file as it was last read.
    seen: Stamp,
    read_at: Option<Instant>,
    tries: u32,
}

impl SettingsFile {
    pub(super) fn watch(path: PathBuf, now: Instant) -> Self {
        let changes =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
        Self {
            folder: Folder::of(&path, changes, now),
            seen: stamp(&path),
            read_at: None,
            tries: 0,
            path,
        }
    }

    pub(super) fn handle(&self) -> Option<HANDLE> {
        self.folder.handle()
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.read_at.into_iter().chain(self.folder.open_at).min()
    }

    /// The folder changed.
    pub(super) fn notified(&mut self, now: Instant) {
        self.folder.notified(now);
        self.check_now(now);
    }

    /// The window opened and wants to be sure.
    pub(super) fn check_now(&mut self, now: Instant) {
        if stamp(&self.path) != self.seen {
            self.tries = 0;
            self.read_at = Some(now + LET_WRITING_FINISH);
        }
    }

    /// Returns the settings once the changed file can be read and is valid.
    /// Until then the last valid settings stay in use.
    pub(super) fn update(&mut self, now: Instant) -> Option<Config> {
        if self.folder.reopen(now) {
            self.check_now(now);
        }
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
/// How often in a row an installer may be busy. A folder that vstretch can't
/// write to looks the same, and that one would never be done.
const MOST_LOOKS: u32 = 60;

pub(super) struct ExecutableFile {
    watch: ExecutableWatch,
    folder: Folder,
    look_at: Option<Instant>,
    looks: u32,
}

impl ExecutableFile {
    /// Reads the whole executable once, so call it after the app is up.
    pub(super) fn watch(path: &Path, now: Instant) -> Option<Self> {
        // A running program can't be overwritten, only moved away. So names are
        // enough, and a busy Downloads folder stays quiet.
        let folder = Folder::of(path, FILE_NOTIFY_CHANGE_FILE_NAME, now);
        ExecutableWatch::new(path.to_owned())
            .inspect_err(|error| last_error::record(&format!("own executable: {error:#}")))
            .ok()
            .map(|watch| Self {
                watch,
                folder,
                look_at: None,
                looks: 0,
            })
    }

    pub(super) fn handle(&self) -> Option<HANDLE> {
        self.folder.handle()
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.look_at.into_iter().chain(self.folder.open_at).min()
    }

    /// The folder changed.
    pub(super) fn notified(&mut self, now: Instant) {
        self.folder.notified(now);
        self.look_soon(now);
    }

    fn look_soon(&mut self, now: Instant) {
        self.looks = 0;
        self.look_at = Some(now + LET_INSTALLING_FINISH);
    }

    /// Looks again in a second, because someone is still busy.
    pub(super) fn look_again(&mut self, now: Instant) {
        self.look_at = Some(now + LOOK_AGAIN);
    }

    pub(super) fn is_replaced(&mut self, now: Instant) -> bool {
        if self.folder.reopen(now) {
            self.look_soon(now);
        }
        if self.look_at.is_none_or(|at| at > now) {
            return false;
        }
        self.look_at = None;
        match self.watch.check() {
            Executable::Same => false,
            Executable::Busy => {
                self.looks += 1;
                // After that the next change in the folder starts over.
                if self.looks < MOST_LOOKS {
                    self.look_again(now);
                }
                false
            }
            Executable::Replaced => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::WaitForSingleObject,
    };

    fn is_set(handle: Option<HANDLE>, patience: u32) -> bool {
        // SAFETY: the folder that owns the handle outlives the call.
        match unsafe { WaitForSingleObject(handle.unwrap(), patience) } {
            WAIT_OBJECT_0 => true,
            WAIT_TIMEOUT => false,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn asking_for_a_check_does_not_disturb_the_watch() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        fs::write(&path, "1").unwrap();
        let now = Instant::now();
        let mut file = SettingsFile::watch(path.clone(), now);
        file.check_now(now);
        assert_eq!(file.next_due(), None, "nothing is different");
        fs::write(&path, "22").unwrap();
        assert!(is_set(file.handle(), 5000));
        file.check_now(now);
        assert_eq!(file.next_due(), Some(now + LET_WRITING_FINISH));
        assert!(is_set(file.handle(), 0), "still has to be answered");
        // One write can be reported in several steps.
        while is_set(file.handle(), 200) {
            file.notified(now);
        }
        assert!(file.folder.watch.is_some());
        fs::write(&path, "333").unwrap();
        assert!(is_set(file.handle(), 5000));
    }

    #[test]
    fn a_folder_that_can_not_be_watched_is_tried_again_later() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("later");
        let path = folder.join("config.toml");
        let now = Instant::now();
        let mut file = SettingsFile::watch(path.clone(), now);
        assert!(file.handle().is_none());
        let again = now + WATCH_AGAIN;
        assert_eq!(file.next_due(), Some(again));
        fs::create_dir(&folder).unwrap();
        fs::write(&path, "1").unwrap();
        assert!(file.update(now).is_none());
        assert!(file.handle().is_none(), "not yet");
        assert!(file.update(again).is_none());
        assert!(file.handle().is_some());
        // What happened meanwhile counts too.
        assert_eq!(file.next_due(), Some(again + LET_WRITING_FINISH));
    }

    #[test]
    fn a_folder_that_stays_busy_lets_the_engine_sleep_again() {
        use std::os::windows::fs::OpenOptionsExt;

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("vstretch.exe");
        fs::write(&path, "old").unwrap();
        let mut now = Instant::now();
        let mut file = ExecutableFile::watch(&path, now).unwrap();
        let _installer = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(directory.path().join(".install.lock"))
            .unwrap();
        fs::write(&path, "newer").unwrap();
        for _ in 0..2 {
            file.notified(now);
            let mut looks = 0;
            while let Some(due) = file.next_due() {
                now = due;
                assert!(!file.is_replaced(now));
                looks += 1;
            }
            assert_eq!(looks, MOST_LOOKS);
        }
    }
}
