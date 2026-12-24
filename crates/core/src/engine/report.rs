//! The text for a bug report. Goes on GitHub, so it must not say who sent it.

use std::fmt::Write;

use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

use super::{HotkeyProblem, Snapshot, last_error};
use crate::{
    config::{Config, Profile},
    display,
};

pub(super) fn write(snapshot: Option<&Snapshot>) -> String {
    let config = match snapshot {
        Some(snapshot) => snapshot.config.clone(),
        None => Config::load().unwrap_or_default(),
    };
    // Starts with a line that names the version.
    let mut text = display::diagnose(&config.stretch, config.native.as_ref());
    let _ = writeln!(text, "\nWindows build    : {}", windows_build());
    let _ = writeln!(text, "Settings         : {}", settings(&config, snapshot));
    match last_error::get() {
        Some((error, minutes)) => {
            let _ = writeln!(text, "Last error       : {minutes} min ago\n{error}");
        }
        None => {
            let _ = writeln!(text, "Last error       : none");
        }
    }
    Private::read().hide(&text)
}

/// Such as `26100.4349 (24H2)`.
fn windows_build() -> String {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key) else {
        return "unknown".into();
    };
    let text = |name| key.get_value::<String, _>(name).unwrap_or("?".into());
    let revision: u32 = key.get_value("UBR").unwrap_or(0);
    let build = text("CurrentBuildNumber");
    format!("{build}.{revision} ({})", text("DisplayVersion"))
}

fn settings(config: &Config, snapshot: Option<&Snapshot>) -> String {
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
    ];
    if let Some(custom) = &config.custom {
        parts.push(format!("custom {}", custom.name()));
    }
    if let Some(snapshot) = snapshot {
        match snapshot.hotkey_problem {
            Some(HotkeyProblem::Taken) => parts.push("hotkey taken by another app".into()),
            Some(HotkeyProblem::Invalid) => parts.push("hotkey not valid".into()),
            None => {}
        }
        let starts = on(snapshot.starts_with_windows);
        parts.push(format!("start with Windows {starts}"));
    }
    parts.join(", ")
}

/// Text that says whose PC this is.
struct Private {
    home: String,
    user: String,
}

impl Private {
    fn read() -> Self {
        let variable = |name| std::env::var(name).unwrap_or_default();
        Self {
            home: variable("USERPROFILE"),
            user: variable("USERNAME"),
        }
    }

    fn hide(&self, text: &str) -> String {
        // The folder can still have the name of an account that was renamed.
        let folder = self.home.rsplit(['\\', '/']).next().unwrap_or_default();
        let mut text = text.to_owned();
        for home in [
            self.home.clone(),
            self.home.replace('\\', "/"),
            self.home.replace('\\', "\\\\"),
        ] {
            text = replace(&text, &home, "%USERPROFILE%", false);
        }
        for name in [folder, &self.user] {
            text = replace(&text, name, "<user>", true);
        }
        text
    }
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

    #[test]
    fn hides_the_name_and_home_folder_in_every_spelling() {
        let private = Private {
            home: r"C:\Users\Zoë B".into(),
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
            home: String::new(),
            user: String::new(),
        };
        assert_eq!(private.hide("Panel 2560x1440"), "Panel 2560x1440");
    }

    #[test]
    fn a_real_report_has_every_part_and_no_name() {
        let error = format!(
            "failed to save {}\\config.toml",
            std::env::var("USERPROFILE").unwrap_or_default()
        );
        last_error::record(&error);
        let report = write(None).to_lowercase();
        for part in [crate::VERSION, "windows build", "settings", "last error"] {
            assert!(report.contains(part), "no {part}: {report}");
        }
        let private = Private::read();
        assert!(!report.contains(&private.home.to_lowercase()));
        let user = private.user.to_lowercase();
        let words = report.split(|c: char| !c.is_alphanumeric());
        assert!(!words.into_iter().any(|word| word == user));
    }
}
