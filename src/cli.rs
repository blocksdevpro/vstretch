//! What the command line asks for.
//!
//! The settings window replaced most of it. What is left are the options that
//! shortcuts, startup entries, scripts and bug reports still use.

use std::ffi::OsString;

use vstretch_core::display::driver;

pub const HELP: &str = "\
vstretch switches Windows between native and stretched resolutions.

Usage: vstretch [option]

  (none)        Start, or open the settings window
  --background  Start in the tray without opening the window
  -a, --auto    Stretch or go native once, for scripts and hotkey tools
  --diagnose    Print display details for a bug report
  -V, --version Print the version
  -h, --help    Print this help";

/// Added by the panic hook to `--background`. Not for people, so not in the help.
pub const AFTER_CRASH: &str = "--after-crash=";

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Start, or bring up the window of the copy that already runs.
    Window,
    /// Start in the tray, or do nothing when a copy already runs. After a crash,
    /// `crashed` is the process that has to be gone first.
    Quiet {
        crashed: Option<u32>,
    },
    Flip,
    /// The second vstretch, which tries new sizes for the first. Not for people
    /// either. `driver::run` reads what it should do.
    Driver(String),
    Diagnose,
    Version,
    Help,
}

/// Reads the arguments after the program's name. An error is one line to print.
pub fn parse(arguments: &[OsString]) -> Result<Launch, String> {
    let words: Vec<_> = arguments
        .iter()
        .map(|word| word.to_string_lossy())
        .collect();
    let words: Vec<&str> = words.iter().map(|word| word.as_ref()).collect();
    match words[..] {
        // `--tui` opened the terminal interface up to 1.4, which the window replaced.
        [] | ["--tui"] => Ok(Launch::Window),
        ["--background"] => Ok(Launch::Quiet { crashed: None }),
        ["--background", crashed] if crashed.starts_with(AFTER_CRASH) => Ok(Launch::Quiet {
            crashed: crashed[AFTER_CRASH.len()..].parse().ok(),
        }),
        [task] if task.starts_with(driver::OPTION) => {
            Ok(Launch::Driver(task[driver::OPTION.len()..].into()))
        }
        ["--auto" | "-a"] => Ok(Launch::Flip),
        ["--diagnose"] => Ok(Launch::Diagnose),
        ["--version" | "-V"] => Ok(Launch::Version),
        ["--help" | "-h"] => Ok(Launch::Help),
        _ => Err(format!(
            "vstretch doesn't know '{}'. See vstretch --help.",
            words.join(" ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(line: &str) -> Result<Launch, String> {
        let words: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();
        parse(&words)
    }

    #[test]
    fn keeps_every_option_older_versions_and_scripts_use() {
        assert_eq!(launch(""), Ok(Launch::Window));
        assert_eq!(launch("--tui"), Ok(Launch::Window));
        assert_eq!(launch("--background"), Ok(Launch::Quiet { crashed: None }));
        assert_eq!(launch("--auto"), Ok(Launch::Flip));
        assert_eq!(launch("-a"), Ok(Launch::Flip));
    }

    #[test]
    fn a_crashed_copy_is_named_only_with_a_quiet_start() {
        let crashed = Some(4711);
        assert_eq!(
            launch("--background --after-crash=4711"),
            Ok(Launch::Quiet { crashed })
        );
        assert!(launch("--after-crash=4711").is_err());
    }

    #[test]
    fn the_second_process_gets_its_task_as_it_is() {
        let task = Launch::Driver("try:1800x1440".into());
        assert_eq!(launch("--driver=try:1800x1440"), Ok(task));
        assert!(launch("--driver=undo --auto").is_err());
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert!(launch("--update").unwrap_err().contains("--update"));
        assert!(launch("--auto --background").is_err());
        assert!(launch("1440x1080").is_err());
    }
}
