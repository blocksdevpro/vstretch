//! Manages Vstretch's startup entry for the current Windows user.

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use winreg::{
    RegKey, RegValue,
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
};

use crate::update::strip_verbatim_prefix;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Vstretch";

/// Extracts the executable path from a Windows Run command such as
/// `"C:\Path\vstretch.exe" --background`, `"C:\Path\vstretch.exe"`, or `C:\Path\vstretch.exe`.
pub(crate) fn parse_run_executable(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = &rest[..end];
        (!path.is_empty()).then_some(path)
    } else {
        let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
        let path = &trimmed[..end];
        (!path.is_empty()).then_some(path)
    }
}

/// Returns the executable path currently recorded in `HKCU\...\Run\Vstretch`, if any.
pub(crate) fn registered_executable() -> Result<Option<PathBuf>> {
    Ok(read_run_value()?
        .as_deref()
        .and_then(parse_run_executable)
        .map(PathBuf::from))
}

/// Apply the default once; later launches leave the user's startup choice alone.
/// Upgrades legacy Run entries missing `--background` and repairs entries whose
/// target executable no longer exists on disk.
pub fn initialize(config: &mut crate::config::Config) -> Result<()> {
    match config.start_with_windows {
        None => {
            let before = run_entry()?;
            set_enabled(true)?;
            config
                .update_and_save(|next| next.start_with_windows = Some(true))
                .inspect_err(|_| {
                    // Nobody would remember that this was done, so it isn't.
                    let _ = put_back(before);
                })
        }
        Some(true) => {
            if needs_upgrade_or_repair()? {
                set_enabled(true)?;
            }
            Ok(())
        }
        Some(false) => Ok(()),
    }
}

fn clean_path(executable: &Path) -> Result<String> {
    let path = strip_verbatim_prefix(executable);
    let path = path
        .to_str()
        .context("startup executable path is not valid Unicode")?;
    ensure!(
        Path::new(path).is_absolute() && !path.contains('"'),
        "invalid startup executable path"
    );
    Ok(path.to_owned())
}

fn legacy_command(executable: &Path) -> Result<String> {
    Ok(format!("\"{}\"", clean_path(executable)?))
}

fn command(executable: &Path) -> Result<String> {
    let command = format!("{} --background", legacy_command(executable)?);
    ensure!(
        command.encode_utf16().count() <= 260,
        "startup executable path exceeds Windows' 260-character Run limit"
    );
    Ok(command)
}

fn read_run_value() -> Result<Option<String>> {
    let key = match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("read Windows startup settings"),
    };
    match key.get_value::<String, _>(VALUE) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("read Vstretch startup entry"),
    }
}

/// The entry exactly as it is, whatever kind of value that may be.
fn run_entry() -> Result<Option<RegValue>> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ);
    match key.and_then(|key| key.get_raw_value(VALUE)) {
        Ok(entry) => Ok(Some(entry)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("read Vstretch startup entry"),
    }
}

fn put_back(entry: Option<RegValue>) -> Result<()> {
    let Some(entry) = entry else {
        return set_enabled(false);
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .and_then(|key| key.set_raw_value(VALUE, &entry))
        .context("put back the Vstretch startup entry")
}

fn needs_upgrade_or_repair() -> Result<bool> {
    let Some(value) = read_run_value()? else {
        return Ok(false);
    };
    let executable = std::env::current_exe().context("locate vstretch.exe")?;
    let legacy = legacy_command(&executable)?;
    if value.eq_ignore_ascii_case(&legacy) {
        return Ok(true);
    }
    // If the recorded Run target was moved or deleted, repair it to the live executable.
    if let Some(target) = parse_run_executable(&value)
        && !Path::new(target).exists()
    {
        return Ok(true);
    }
    Ok(false)
}

pub fn enabled() -> Result<bool> {
    let executable = std::env::current_exe().context("locate vstretch.exe")?;
    let expected = command(&executable)?;
    let legacy = legacy_command(&executable)?;
    Ok(matches!(
        read_run_value()?.as_deref(),
        Some(value) if value.eq_ignore_ascii_case(&expected) || value.eq_ignore_ascii_case(&legacy)
    ))
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    set_enabled_for_path(
        enabled,
        &std::env::current_exe().context("locate vstretch.exe")?,
    )
}

pub(crate) fn set_enabled_for_path(enabled: bool, executable: &Path) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .context("open Windows startup settings")?;
    if enabled {
        key.set_value(VALUE, &command(executable)?)
            .context("enable Start with Windows")?;
    } else {
        match key.delete_value(VALUE) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("disable Start with Windows"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "temporarily changes the Vstretch startup entry, then restores its original value"]
    fn windows_startup_entry_round_trips() -> Result<()> {
        use winreg::enums::KEY_QUERY_VALUE;

        struct RestoreEntry {
            key: RegKey,
            previous: Option<RegValue>,
        }
        impl RestoreEntry {
            fn restore(&self) -> Result<()> {
                match &self.previous {
                    Some(value) => self.key.set_raw_value(VALUE, value)?,
                    None => match self.key.delete_value(VALUE) {
                        Ok(()) => {}
                        Err(error) if error.kind() == ErrorKind::NotFound => {}
                        Err(error) => return Err(error.into()),
                    },
                }
                Ok(())
            }
        }
        impl Drop for RestoreEntry {
            fn drop(&mut self) {
                let _ = self.restore();
            }
        }

        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
        let previous = match key.get_raw_value(VALUE) {
            Ok(value) => Some(value),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let restore = RestoreEntry { key, previous };
        set_enabled(true)?;
        ensure!(enabled()?, "Windows startup entry did not enable");
        ensure!(
            restore.key.get_value::<String, _>(VALUE)? == command(&std::env::current_exe()?)?,
            "Windows startup entry contains the wrong command"
        );
        set_enabled(true)?;
        set_enabled(false)?;
        ensure!(!enabled()?, "Windows startup entry did not disable");
        set_enabled(false)?;
        restore.restore()?;
        println!("Start with Windows enabled and disabled successfully; original entry restored.");
        Ok(())
    }

    #[test]
    fn quotes_startup_paths_with_spaces_and_keeps_unicode() {
        assert_eq!(
            command(Path::new(r"C:\Users\Player Name\游戏\vstretch.exe")).unwrap(),
            "\"C:\\Users\\Player Name\\游戏\\vstretch.exe\" --background"
        );
        assert_eq!(
            command(Path::new(r"\\?\C:\Tools\vstretch.exe")).unwrap(),
            "\"C:\\Tools\\vstretch.exe\" --background"
        );
        assert_eq!(
            command(Path::new(r"\\?\UNC\server\share\vstretch.exe")).unwrap(),
            r#""\\server\share\vstretch.exe" --background"#
        );
    }

    #[test]
    fn parses_quoted_legacy_and_background_run_entries() {
        assert_eq!(
            parse_run_executable(r#""C:\Users\Player Name\vstretch.exe" --background"#),
            Some(r"C:\Users\Player Name\vstretch.exe")
        );
        assert_eq!(
            parse_run_executable(r#""C:\Users\Player Name\vstretch.exe""#),
            Some(r"C:\Users\Player Name\vstretch.exe")
        );
        assert_eq!(
            parse_run_executable(r"C:\Tools\vstretch.exe --background"),
            Some(r"C:\Tools\vstretch.exe")
        );
        assert_eq!(parse_run_executable("   "), None);
    }

    #[test]
    fn rejects_relative_quoted_and_overlong_paths() {
        assert!(command(Path::new("vstretch.exe")).is_err());
        assert!(command(Path::new("C:\\bad\"path.exe")).is_err());
        assert!(command(Path::new(&format!("C:\\{}\\vstretch.exe", "a".repeat(260)))).is_err());
    }
}
