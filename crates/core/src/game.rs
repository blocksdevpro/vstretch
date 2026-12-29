//! The supported games, and finding their processes.

use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::Path};

use windows::{
    Win32::{
        Foundation::ERROR_NO_MORE_FILES,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
    core::{HRESULT, PWSTR},
};

use crate::platform::OwnedHandle;

/// A game vstretch can stretch for.
#[derive(Debug, PartialEq, Eq)]
pub struct Game {
    pub name: &'static str,
    /// Short enough for the line under the Stretch switch.
    pub short_name: &'static str,
    /// Matched without regard to case.
    executable: &'static str,
}

pub const GAMES: &[Game] = &[
    Game {
        name: "VALORANT",
        short_name: "VALORANT",
        executable: "VALORANT-Win64-Shipping.exe",
    },
    Game {
        name: "Counter-Strike 2",
        short_name: "CS2",
        executable: "cs2.exe",
    },
];

impl Game {
    /// The game this program is, going by its file name.
    fn by_executable(name: &str) -> Option<&'static Self> {
        GAMES
            .iter()
            .find(|game| name.eq_ignore_ascii_case(game.executable))
    }
}

/// The process whose window has the keyboard. `None` while focus is moving, or
/// when Windows won't say.
pub(crate) fn foreground_process() -> Option<u32> {
    // SAFETY: takes no arguments and returns a window that may be null.
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let mut process_id = 0;
    // SAFETY: a window that closed meanwhile is only reported as an error, and
    // process_id is writable for the whole call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    (process_id != 0).then_some(process_id)
}

/// What a process ID belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Program {
    Game(&'static Game),
    Other,
    /// Windows wouldn't say. Leave the session alone in that case, rather than
    /// reading an access error as Alt+Tab.
    Unknown,
}

pub(crate) fn program(process_id: u32) -> Program {
    let name = match executable_name(process_id) {
        Some(name) => Some(name),
        // Protected processes refuse a handle but still have a name in the list.
        None => processes().and_then(|mut processes| {
            processes.find_map(|(id, name)| (id == process_id).then_some(name))
        }),
    };
    match name {
        Some(name) => Game::by_executable(&name).map_or(Program::Other, Program::Game),
        None => Program::Unknown,
    }
}

fn executable_name(process_id: u32) -> Option<String> {
    // SAFETY: Windows validates the ID and returns a handle this function owns.
    let process = OwnedHandle(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?,
    );
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    // SAFETY: process owns a valid handle, and length reports the writable buffer
    // capacity in UTF-16 code units, as required by the API.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    let path = OsString::from_wide(&buffer[..length as usize]);
    Some(Path::new(&path).file_name()?.to_str()?.to_owned())
}

/// Every supported game that is open, focused or not. `None` when the list of
/// processes could not be read to its end.
pub(crate) fn open_games() -> Option<Vec<(u32, &'static Game)>> {
    let mut processes = processes()?;
    let games = processes
        .by_ref()
        .filter_map(|(id, name)| Some((id, Game::by_executable(&name)?)))
        .collect();
    processes.complete.then_some(games)
}

/// The file name of a running program. Works for those that can't be opened too.
pub(crate) fn process_name(id: u32) -> Option<String> {
    processes()?.find_map(|(process, name)| (process == id).then_some(name))
}

/// Walks one snapshot of the running processes.
struct Processes {
    snapshot: OwnedHandle,
    entry: PROCESSENTRY32W,
    started: bool,
    /// The walk reached the end rather than an error.
    complete: bool,
}

fn processes() -> Option<Processes> {
    // SAFETY: the returned handle is owned here and closed once.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    Some(Processes {
        snapshot: OwnedHandle(snapshot),
        entry: PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        },
        started: false,
        complete: false,
    })
}

impl Iterator for Processes {
    type Item = (u32, String);

    fn next(&mut self) -> Option<Self::Item> {
        // SAFETY: the snapshot stays open for as long as self, and dwSize
        // describes the writable entry passed to both calls.
        let next = unsafe {
            if std::mem::replace(&mut self.started, true) {
                Process32NextW(self.snapshot.0, &mut self.entry)
            } else {
                Process32FirstW(self.snapshot.0, &mut self.entry)
            }
        };
        if let Err(error) = next {
            self.complete = error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0);
            return None;
        }
        let name = &self.entry.szExeFile;
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        Some((
            self.entry.th32ProcessID,
            String::from_utf16_lossy(&name[..end]),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;

    #[test]
    fn process_list_shows_a_game_opening_and_closing() -> Result<()> {
        use std::{
            fs,
            os::windows::process::CommandExt,
            process::{Child, Command, Stdio},
            thread,
            time::Duration,
        };
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;

        const CHILD: &str = "VSTRETCH_GAME_PROCESS_TEST";
        if std::env::var_os(CHILD).is_some() {
            thread::sleep(Duration::from_secs(30));
            return Ok(());
        }
        struct StopChild(Child);
        impl Drop for StopChild {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let directory = tempfile::tempdir()?;
        let executable = directory.path().join("cs2.exe");
        fs::copy(std::env::current_exe()?, &executable)?;
        let mut child = StopChild(
            Command::new(&executable)
                .args([
                    "--exact",
                    "game::tests::process_list_shows_a_game_opening_and_closing",
                ])
                .env(CHILD, "1")
                .creation_flags(CREATE_NO_WINDOW.0)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        // A real game may be open meanwhile, so look for this one process.
        let id = child.0.id();
        let is_open = || {
            let games = open_games().expect("read the process list");
            games.iter().any(|(open, _)| *open == id)
        };
        assert!(is_open());
        assert_eq!(program(id), Program::Game(&GAMES[1]));
        child.0.kill()?;
        child.0.wait()?;
        assert!(!is_open());
        assert_eq!(program(std::process::id()), Program::Other);
        Ok(())
    }

    #[test]
    fn detects_only_game_executables() {
        for (name, game) in [
            ("VALORANT-Win64-Shipping.exe", &GAMES[0]),
            ("CS2.EXE", &GAMES[1]),
        ] {
            assert_eq!(Game::by_executable(name), Some(game));
        }
        for name in [
            "VALORANT.exe",
            "RiotClientServices.exe",
            "steam.exe",
            "cs2.exe.bak",
        ] {
            assert_eq!(Game::by_executable(name), None);
        }
    }
}
