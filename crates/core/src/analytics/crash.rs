//! Remembers where vstretch crashed, for the next start to report.
//!
//! Only the place in the source code is kept. The message of a panic can hold
//! anything, so it stays out.

use std::{
    fs,
    panic::PanicHookInfo,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::KEY;
use crate::{VERSION, config::Config};

const FILE: &str = "crash.json";

/// Whether the person shares usage data. Off until the settings were read.
static MAY_NOTE: AtomicBool = AtomicBool::new(false);

/// Follows the switch in the window, for a panic that can't ask any more.
pub(super) fn allow(may_share: bool) {
    MAY_NOTE.store(may_share, Ordering::Relaxed);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Crash {
    version: String,
    file: String,
    line: u32,
    column: u32,
    thread: String,
    ran_for_seconds: u64,
}

/// Call from the panic hook, after vstretch ran for `ran_for`. Writes nothing
/// unless usage data is shared.
pub fn note_crash(panic: &PanicHookInfo, ran_for: Duration) {
    if KEY.is_none() || !MAY_NOTE.load(Ordering::Relaxed) {
        return;
    }
    let Some(place) = panic.location() else {
        return;
    };
    let crash = Crash {
        version: VERSION.into(),
        file: short(place.file()),
        line: place.line(),
        column: place.column(),
        thread: thread::current().name().unwrap_or("unnamed").into(),
        ran_for_seconds: ran_for.as_secs(),
    };
    // Nobody is left to tell if this fails.
    let _ = Config::config_path().and_then(|path| crash.write(&path.with_file_name(FILE)));
}

impl Crash {
    fn write(&self, file: &Path) -> Result<()> {
        Ok(fs::write(file, serde_json::to_vec(self)?)?)
    }

    /// Reads the last crash, and forgets it.
    pub(super) fn take(folder: &Path) -> Option<Self> {
        let file = folder.join(FILE);
        let crash = fs::read(&file).ok()?;
        fs::remove_file(&file).ok()?;
        serde_json::from_slice(&crash).ok()
    }

    pub(super) fn properties(&self) -> Value {
        let place = format!("{}:{}", self.file, self.line);
        json!({
            // The version that crashed. An update may have come in between.
            "$app_version": self.version,
            "$exception_level": "fatal",
            "$exception_fingerprint": format!("panic {place}"),
            "$exception_list": [{
                "type": "panic",
                "value": place,
                "mechanism": { "handled": false, "synthetic": false },
                "stacktrace": { "type": "raw", "frames": [{
                    "platform": "custom",
                    "lang": "rust",
                    "function": self.thread,
                    "filename": self.file,
                    "lineno": self.line,
                    "colno": self.column,
                    "resolved": true,
                    "in_app": self.file.starts_with("crates/") || self.file.starts_with("src/"),
                }] },
            }],
            "run_duration_seconds": self.ran_for_seconds,
        })
    }
}

/// The path without the folders of whoever built vstretch, such as
/// `gpui-0.3.0/src/window.rs`.
fn short(file: &str) -> String {
    let file = file.replace('\\', "/");
    if let Some((_, rest)) = file.split_once("/registry/src/")
        && let Some((_, rest)) = rest.split_once('/')
    {
        return rest.into();
    }
    if let Some((_, rest)) = file.split_once("/library/") {
        return format!("library/{rest}");
    }
    let is_absolute = file.starts_with('/') || file.contains(':');
    match file.rsplit_once('/') {
        Some((_, name)) if is_absolute => name.into(),
        _ => file,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_never_names_the_folders_of_a_pc() {
        for (file, expected) in [
            (r"crates\core\src\game.rs", "crates/core/src/game.rs"),
            (
                r"C:\Users\someone\.cargo\registry\src\index.crates.io-1949\gpui-0.3.0\src\window.rs",
                "gpui-0.3.0/src/window.rs",
            ),
            (
                "/rustc/0a1b/library/core/src/option.rs",
                "library/core/src/option.rs",
            ),
            (r"C:\Users\someone\vstretch\src\main.rs", "main.rs"),
        ] {
            assert_eq!(short(file), expected);
        }
    }

    #[test]
    fn a_crash_is_reported_once() -> Result<()> {
        let folder = tempfile::tempdir()?;
        assert_eq!(Crash::take(folder.path()), None);
        let crash = Crash {
            version: "2.0.0".into(),
            file: "crates/core/src/game.rs".into(),
            line: 12,
            column: 5,
            thread: "vstretch-engine".into(),
            ran_for_seconds: 90,
        };
        crash.write(&folder.path().join(FILE))?;
        assert_eq!(Crash::take(folder.path()), Some(crash));
        assert_eq!(Crash::take(folder.path()), None);
        fs::write(folder.path().join(FILE), "{")?;
        assert_eq!(Crash::take(folder.path()), None);
        assert_eq!(fs::read_dir(folder.path())?.count(), 0);
        Ok(())
    }
}
