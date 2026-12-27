//! The text for a bug report. Goes on GitHub, so it must not say who sent it.

use std::fmt::Write;

use super::{HotkeyProblem, Snapshot};
use crate::{analytics::KEY, config::Profile, display, last_error, platform::WindowsVersion};

pub(super) fn write(snapshot: &Snapshot) -> String {
    compose(snapshot, last_error::get(), &Private::read())
}

/// `last_error` is what went wrong, and how many minutes ago.
fn compose(snapshot: &Snapshot, last_error: Option<(String, u64)>, private: &Private) -> String {
    let config = &snapshot.config;
    // Starts with a line that names the version.
    let mut text = display::diagnose(&config.stretch, config.native.as_ref());
    let WindowsVersion { build, release } = WindowsVersion::read();
    let _ = writeln!(text, "\nWindows build    : {build} ({release})");
    let _ = writeln!(text, "Settings         : {}", settings(snapshot));
    match last_error {
        Some((error, minutes)) => {
            let _ = writeln!(text, "Last error       : {minutes} min ago\n{error}");
        }
        None => {
            let _ = writeln!(text, "Last error       : none");
        }
    }
    private.hide(&text)
}

fn settings(snapshot: &Snapshot) -> String {
    let config = &snapshot.config;
    let size = |profile: &Profile| {
        let rate = profile
            .refresh
            .map_or("automatic Hz".into(), |rate| format!("{rate} Hz"));
        format!("{} at {rate}", profile.name())
    };
    let on = |on| if on { "on" } else { "off" };
    let mut parts = vec![
        format!("stretch {}", size(&config.stretch)),
        format!(
            "native {}",
            config.native.as_ref().map_or("automatic".into(), size)
        ),
        format!("games {}", on(config.auto_stretch)),
        format!("Alt+Tab {}", on(config.restore_on_alt_tab)),
        format!("hotkey {} {}", config.hotkey, on(config.hotkey_enabled)),
        format!("usage data {}", on(KEY.is_some() && config.share_usage)),
    ];
    if let Some(custom) = &config.custom {
        parts.push(format!("custom {}", custom.name()));
    }
    for added in &config.added {
        parts.push(format!("added {}", size(added)));
    }
    match snapshot.hotkey_problem {
        Some(HotkeyProblem::Taken) => parts.push("hotkey taken by another app".into()),
        Some(HotkeyProblem::Invalid) => parts.push("hotkey not valid".into()),
        None => {}
    }
    let starts = on(snapshot.starts_with_windows);
    parts.push(format!("start with Windows {starts}"));
    parts.join(", ")
}

/// Text that says whose PC this is.
struct Private {
    /// Folders below the home folder, with the variables that name them. They can
    /// be somewhere else, and `TEMP` can spell the home folder in another way.
    folders: Vec<(String, &'static str)>,
    home: String,
    user: String,
}

impl Private {
    fn read() -> Self {
        let variable = |name| std::env::var(name).unwrap_or_default();
        // The deepest first: the others contain them.
        let folders = ["TEMP", "TMP", "LOCALAPPDATA", "APPDATA"];
        Self {
            folders: folders.map(|name| (variable(name), name)).into(),
            home: variable("USERPROFILE"),
            user: variable("USERNAME"),
        }
    }

    fn hide(&self, text: &str) -> String {
        let mut text = text.to_owned();
        let home = (self.home.as_str(), "USERPROFILE");
        let folders = self
            .folders
            .iter()
            .map(|(path, name)| (path.as_str(), *name));
        for (path, name) in folders.chain([home]) {
            let path = without_end(path);
            for path in [
                path.to_owned(),
                path.replace('\\', "/"),
                path.replace('\\', "\\\\"),
            ] {
                text = replace(&text, &path, &format!("%{name}%"), false);
            }
        }
        // The folder can still have the name of an account that was renamed.
        let home = without_end(&self.home);
        let folder = home.rsplit(['\\', '/']).next().unwrap_or_default();
        for name in [folder, &self.user] {
            text = replace(&text, name, "<user>", true);
        }
        text
    }
}

/// The folder without separators at its end. Empty for a whole drive: that says
/// nothing about anyone, and is in every path.
fn without_end(folder: &str) -> &str {
    let folder = folder.trim().trim_end_matches(['\\', '/']);
    if folder.ends_with(':') { "" } else { folder }
}

/// Replaces every `from`, whatever its case. With `whole_words`, only where no
/// letter or digit touches it, so a short name leaves other words readable.
fn replace(text: &str, from: &str, to: &str, whole_words: bool) -> String {
    let text: Vec<char> = text.chars().collect();
    let from: Vec<char> = from.trim().chars().collect();
    if from.is_empty() {
        return text.into_iter().collect();
    }
    let same = |a: &char, b: &char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let is_word = |at: Option<&char>| at.is_some_and(|c| c.is_alphanumeric());
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        let end = at + from.len();
        let found = text
            .get(at..end)
            .is_some_and(|part| part.iter().zip(&from).all(|(a, b)| same(a, b)));
        let inside_word = whole_words
            && (is_word(at.checked_sub(1).map(|at| &text[at])) || is_word(text.get(end)));
        if found && !inside_word {
            out.push_str(to);
            at = end;
        } else {
            out.push(text[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, display::GpuVendor, engine::Update};

    #[test]
    fn hides_the_name_and_home_folder_in_every_spelling() {
        let private = Private {
            folders: Vec::new(),
            home: r"C:\Users\Zoë B\".into(),
            user: "zoeb".into(),
        };
        let text = r"failed to replace c:\users\ZOË B\AppData\x.toml, C:/Users/Zoë B/y,
            C:\\Users\\Zoë B\\z, D:\Zoë B\w, PC\ZoeB, zoebra";
        let hidden = private.hide(text);
        assert_eq!(
            hidden,
            r"failed to replace %USERPROFILE%\AppData\x.toml, %USERPROFILE%/y,
            %USERPROFILE%\\z, D:\<user>\w, PC\<user>, zoebra"
        );
    }

    #[test]
    fn an_unknown_user_changes_nothing() {
        let private = Private {
            folders: vec![(String::new(), "TEMP"), (r"D:\".into(), "TMP")],
            home: String::new(),
            user: String::new(),
        };
        let text = r"Panel 2560x1440 D:\x";
        assert_eq!(private.hide(text), text);
    }

    #[test]
    fn folders_that_are_somewhere_else_are_hidden_too() {
        let private = Private {
            folders: vec![
                (r"C:\Users\ZOB~1\AppData\Local\Temp".into(), "TEMP"),
                (r"C:\Users\Zoë B\AppData\Local".into(), "LOCALAPPDATA"),
                (r"\\server\zoe-profile\".into(), "APPDATA"),
            ],
            home: r"C:\Users\Zoë B".into(),
            user: String::new(),
        };
        let text = r"C:\Users\ZOB~1\AppData\Local\Temp\a, C:\Users\Zoë B\AppData\Local\b,
            \\server\zoe-profile\c, C:\Users\Zoë B\d";
        assert_eq!(
            private.hide(text),
            r"%TEMP%\a, %LOCALAPPDATA%\b,
            %APPDATA%\c, %USERPROFILE%\d"
        );
    }

    #[test]
    fn a_real_report_has_every_part_and_no_name() {
        // Not the last error of the whole process: other tests record some too.
        let error = r"failed to save C:\Users\Zoë B\config.toml for zoeb".to_owned();
        let private = Private {
            folders: Vec::new(),
            home: r"C:\Users\Zoë B".into(),
            user: "zoeb".into(),
        };
        let snapshot = Snapshot {
            config: Config::default(),
            current: None,
            native: None,
            panel: None,
            modes: [].into(),
            vendor: GpuVendor::Other,
            stretched: false,
            switching: None,
            waiting: false,
            stretched_for: None,
            running: Vec::new(),
            trial: None,
            refused: Vec::new(),
            notice: None,
            hotkey_problem: None,
            starts_with_windows: true,
            shares_usage: None,
            update: Update::Unknown,
        };
        let report = compose(&snapshot, Some((error, 3)), &private).to_lowercase();
        for part in [crate::VERSION, "windows build", "settings", "last error"] {
            assert!(report.contains(part), "no {part}: {report}");
        }
        assert!(report.contains("3 min ago"));
        assert!(report.contains(r"failed to save %userprofile%\config.toml for <user>"));
    }
}
