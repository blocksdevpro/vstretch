//! Adds sizes to the graphics driver that the monitor doesn't offer.
//!
//! NVIDIA only for now. The monitor keeps getting its own signal, and the card
//! scales the smaller picture up to it, so nothing unusual reaches the monitor.
//!
//! A size is tried first, and the driver keeps it only when someone says so. A
//! second vstretch does the trying: [`Trial`] is this side of it and [`run`] the
//! other. That one goes back by itself when it hears nothing, so a crash here
//! can't leave a screen that shows nothing. The driver's files, which take some
//! memory, are only loaded there too.

use std::{
    ffi::CString,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};

use super::{
    DesktopSnapshot, Mode, Size, available_modes, current_mode, desktop_snapshot, panel_mode,
    primary_adapter,
    win32::{
        self,
        nvapi::{CustomSize, Nvapi, Timing},
    },
};
use crate::platform;

/// The hidden option that starts the second vstretch. What it should do follows
/// in the same word: `try:1800x1440`, `remove:1800x1440@180` or `undo`.
pub const OPTION: &str = "--driver=";

/// How long the second process waits for an answer. A little longer than people
/// have, so that it only matters when the first one is stuck.
const LONGEST_TRIAL: Duration = Duration::from_secs(20);
/// Starting and changing the screen takes about a second.
const PATIENCE: Duration = Duration::from_secs(10);
/// Windows can need a moment until it reports the new size.
const SETTLE: Duration = Duration::from_secs(2);

/// Below this it isn't a desktop anyone could use to go back.
const SMALLEST: Size = Size::new(320, 200);

const KEEP: &str = "keep";

/// Starts every line the second vstretch says. The driver's own files may write
/// to the same output, and nobody should take that for an answer.
const MARK: &str = "vstretch-driver:";

/// One line from the second vstretch.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Said {
    /// The size is on screen and waits for an answer.
    Shown,
    /// The driver saved the size, at this rate. `Done` follows once the screen
    /// is back, or `Failed` if it isn't.
    Kept(u32),
    /// The screen is as before, and nothing was saved since.
    Done,
    Failed(String),
}

impl Said {
    fn write(&self) -> String {
        match self {
            Self::Shown => format!("{MARK}shown"),
            Self::Kept(rate) => format!("{MARK}kept:{rate}"),
            Self::Done => format!("{MARK}done"),
            Self::Failed(why) => format!("{MARK}failed:{}", why.replace(['\r', '\n'], " ")),
        }
    }

    /// `None` for a line that something else wrote.
    fn read(line: &str) -> Option<Self> {
        match line.strip_prefix(MARK)? {
            "shown" => Some(Self::Shown),
            "done" => Some(Self::Done),
            rest => match rest.split_once(':')? {
                ("kept", rate) => Some(Self::Kept(rate.parse().ok()?)),
                ("failed", why) => Some(Self::Failed(why.into())),
                _ => None,
            },
        }
    }

    fn expect(self, expected: Self) -> Result<()> {
        ensure!(self == expected, self.unexpected());
        Ok(())
    }

    /// Why this wasn't what had to come next.
    fn unexpected(self) -> anyhow::Error {
        match self {
            Self::Failed(why) => anyhow!(why),
            said => anyhow!("the second vstretch said {said:?} at the wrong time"),
        }
    }
}

/// A size that is on screen but not saved. Goes back when dropped.
pub struct Trial {
    helper: Helper,
    size: Size,
}

/// A size the driver has saved. That holds even if the way back failed.
#[derive(Debug)]
pub struct Kept {
    /// With the rate the driver saved it at, which finds it again later.
    pub mode: Mode,
    /// Whether the screen is as it was before the trial.
    pub restored: Result<()>,
}

impl Trial {
    /// Shows `size`. Blocks until it is on screen or the driver has refused.
    /// `executable` is this vstretch, wherever Windows moved the running one.
    pub fn start(executable: &Path, size: Size) -> Result<Self> {
        let task = format!("try:{}x{}", size.width, size.height);
        let mut helper = Helper::start(executable, &task)?;
        match helper.hear() {
            Ok(Said::Shown) => Ok(Self { helper, size }),
            Ok(said) => Err(said.unexpected()),
            Err(error) => {
                // The size may be on screen already.
                let _ = helper.go_back_without();
                Err(error)
            }
        }
    }

    /// Adds the size to the driver. Fails only if nothing was saved.
    pub fn keep(mut self) -> Result<Kept> {
        // Closed right after the answer. A pipe that is broken already means that
        // the trial is over, and what it said last tells how that went.
        if let Some(mut answer) = self.helper.answer.take() {
            let _ = writeln!(answer, "{KEEP}");
        }
        let refresh = match self.helper.hear() {
            Ok(Said::Kept(refresh)) => refresh,
            Ok(Said::Done) => bail!("the trial was over before the answer arrived"),
            Ok(said) => return Err(said.unexpected()),
            Err(error) => {
                let _ = self.helper.go_back_without();
                return Err(error);
            }
        };
        let restored = match self.helper.hear() {
            Ok(said) => said.expect(Said::Done),
            Err(_) => self.helper.go_back_without(),
        };
        let mode = Mode {
            width: self.size.width,
            height: self.size.height,
            refresh,
        };
        Ok(Kept { mode, restored })
    }

    /// The screen is as before afterwards.
    pub fn undo(mut self) -> Result<()> {
        self.helper.answer = None;
        match self.helper.hear() {
            Ok(said) => said.expect(Said::Done),
            Err(_) => self.helper.go_back_without(),
        }
    }
}

/// Takes a size out of the driver that vstretch added. One that isn't there any
/// more counts as removed. A rate of 0 stands for one that nobody wrote down.
pub fn remove(executable: &Path, mode: Mode) -> Result<()> {
    let (width, height, refresh) = (mode.width, mode.height, mode.refresh);
    let task = format!("remove:{width}x{height}@{refresh}");
    Helper::start(executable, &task)?.hear()?.expect(Said::Done)
}

/// The second vstretch, seen from the first.
struct Helper {
    executable: PathBuf,
    process: Child,
    /// Closes when this side goes away, whatever the reason. That is a no.
    answer: Option<ChildStdin>,
    says: Receiver<String>,
    /// It didn't answer in time, so waiting for it once more is no use.
    is_stuck: bool,
}

impl Helper {
    fn start(executable: &Path, task: &str) -> Result<Self> {
        let mut process = Command::new(executable)
            .arg(format!("{OPTION}{task}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("start a second vstretch")?;
        let answer = process.stdin.take();
        let says = lines(process.stdout.take().context("hear the second vstretch")?);
        Ok(Self {
            executable: executable.into(),
            process,
            answer,
            says,
            is_stuck: false,
        })
    }

    /// Fails if it got stuck or stopped, so nobody knows what is on screen.
    fn hear(&mut self) -> Result<Said> {
        hear(&self.says, PATIENCE).map_err(|error| {
            self.is_stuck = error == RecvTimeoutError::Timeout;
            anyhow!(match error {
                RecvTimeoutError::Timeout => "the graphics driver didn't answer",
                RecvTimeoutError::Disconnected => "the second vstretch has stopped",
            })
        })
    }

    /// Ends this process, and goes back with another one. Any can do that.
    fn go_back_without(self) -> Result<()> {
        let executable = self.executable.clone();
        drop(self);
        Self::start(&executable, "undo")?.hear()?.expect(Said::Done)
    }
}

/// The next line that is meant for this side.
fn hear(says: &Receiver<String>, patience: Duration) -> Result<Said, RecvTimeoutError> {
    let end = Instant::now() + patience;
    loop {
        if let Some(said) = Said::read(&next_line(says, end)?) {
            return Ok(said);
        }
    }
}

/// Lines that wait already don't count after `end` either, or something that
/// never stops printing would never be too late.
fn next_line(says: &Receiver<String>, end: Instant) -> Result<String, RecvTimeoutError> {
    match end.saturating_duration_since(Instant::now()) {
        Duration::ZERO => Err(RecvTimeoutError::Timeout),
        left => says.recv_timeout(left),
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // It may still be going back, and nothing else may change the screen
        // before that is over. Its output closes when it ends.
        self.answer = None;
        let patience = if self.is_stuck {
            Duration::ZERO
        } else {
            PATIENCE
        };
        let end = Instant::now() + patience;
        loop {
            match next_line(&self.says, end) {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.process.kill();
                    break;
                }
            }
        }
        let _ = self.process.wait();
    }
}

/// What the second vstretch does. Its last line says how that went.
pub fn run(task: &str) -> Result<()> {
    let result = carry_out(task);
    say(match &result {
        Ok(()) => Said::Done,
        Err(error) => Said::Failed(format!("{error:#}")),
    });
    result
}

fn carry_out(task: &str) -> Result<()> {
    match task.split_once(':') {
        Some(("try", size)) => {
            let size = parse_size(size).with_context(|| format!("not a size: {size}"))?;
            Card::open()?.try_out(size)
        }
        Some(("remove", mode)) => {
            let mode = parse_mode(mode).with_context(|| format!("not a mode: {mode}"))?;
            NvDisplay::open()?.remove(mode)
        }
        _ if task == "undo" => {
            // Going back matters more than waiting for others.
            let _lock = platform::display_lock();
            NvDisplay::open()?.undo()
        }
        _ => bail!("don't know how to {task}"),
    }
}

fn parse_size(text: &str) -> Option<Size> {
    let (width, height) = text.split_once('x')?;
    Some(Size::new(width.parse().ok()?, height.parse().ok()?))
}

fn parse_mode(text: &str) -> Option<Mode> {
    let (size, refresh) = text.split_once('@')?;
    let Size { width, height } = parse_size(size)?;
    Some(Mode {
        width,
        height,
        refresh: refresh.parse().ok()?,
    })
}

/// The driver, and its number for the primary display. Going back and removing
/// need nothing else, so nothing else can get in their way.
struct NvDisplay {
    nvapi: Nvapi,
    id: u32,
}

impl NvDisplay {
    fn open() -> Result<Self> {
        let adapter = primary_adapter().context("find the primary display")?;
        let nvapi = Nvapi::load()?;
        let id = nvapi.display_id(&CString::new(adapter.device_name)?)?;
        Ok(Self { nvapi, id })
    }

    fn undo(&self) -> Result<()> {
        self.nvapi.undo_tried_size(self.id)
    }

    /// Only the one that vstretch added: that size on the monitor's own signal,
    /// at that rate. The driver lists what people added themselves too.
    fn remove(&self, mode: Mode) -> Result<()> {
        let _lock = platform::display_lock()?;
        let added = self.nvapi.added_sizes(self.id)?;
        match added.into_iter().find(|added| is_ours(added, mode)) {
            Some(added) => self.nvapi.remove_size(self.id, added),
            None => Ok(()),
        }
    }
}

/// The primary display as it was found.
struct Card {
    display: NvDisplay,
    desktop: DesktopSnapshot,
    /// What the monitor gets now, and goes on getting.
    signal: Timing,
    panel: Mode,
}

impl Card {
    fn open() -> Result<Self> {
        let display = NvDisplay::open()?;
        let desktop = desktop_snapshot()?;
        let panel = panel_mode()?;
        let size = (panel.width, panel.height);
        let signal = display
            .nvapi
            .current_timing(display.id, size, panel.refresh as f32)?;
        Ok(Self {
            display,
            desktop,
            signal,
            panel,
        })
    }

    fn try_out(&self, size: Size) -> Result<()> {
        check(size, self.panel, &self.signal, &available_modes())?;
        let shown = self.show(size);
        let keep = shown.is_ok() && {
            say(Said::Shown);
            let answer = lines(io::stdin()).recv_timeout(LONGEST_TRIAL);
            answer.is_ok_and(|answer| answer == KEEP)
        };
        // Nobody else may change the screen between saving the size and going
        // back. Without the lock it still has to go back.
        let lock = platform::display_lock();
        let kept = match (&lock, keep) {
            (Ok(_), true) => self.display.nvapi.keep_tried_size(self.display.id),
            (Err(error), true) => Err(anyhow!("{error:#}")),
            (_, false) => Ok(()),
        };
        let is_saved = keep && kept.is_ok();
        if is_saved {
            // Before anything else can go wrong: it has to be remembered now.
            say(Said::Kept(self.signal.extra.rate.into()));
        }
        let back = self.go_back(is_saved);
        shown.and(kept).and(back)
    }

    fn show(&self, size: Size) -> Result<()> {
        let _lock = platform::display_lock()?;
        let custom = CustomSize::new(size.width, size.height, self.signal);
        self.display.nvapi.try_size(self.display.id, custom)?;
        ensure!(
            wait_until(|desktop| desktop.size() == size),
            "the driver accepted {size} but didn't show it"
        );
        // The driver may keep the shape of the picture, and nobody should judge a
        // size by its black bars. This has to be the same change as any stretch:
        // after only setting the scaling, the driver refuses to save the size.
        win32::refresh_modes(); // The size is new.
        let mode = Mode {
            width: size.width,
            height: size.height,
            refresh: self.signal.extra.rate.into(),
        };
        win32::apply_mode(mode, Some(win32::STRETCH_SCALING), None, false)
            .context("fill the screen")?;
        ensure!(
            wait_until(|desktop| desktop.size() == size),
            "{size} didn't stay on screen"
        );
        Ok(())
    }

    /// Call with the display lock held.
    fn go_back(&self, is_saved: bool) -> Result<()> {
        let undone = self.display.undo();
        let is_back = |desktop: Mode| desktop.matches_approx(self.desktop.mode);
        if wait_until(is_back) {
            return Ok(());
        }
        let DesktopSnapshot {
            mode,
            scaling,
            ccd_scaling,
            ..
        } = self.desktop;
        win32::apply_mode(mode, scaling, ccd_scaling, false).context("go back through Windows")?;
        ensure!(wait_until(is_back), "{} didn't come back", mode.label());
        // Once the size is saved, the driver may have nothing left to undo.
        if is_saved { Ok(()) } else { undone }
    }
}

fn is_ours(added: &CustomSize, mode: Mode) -> bool {
    let signal = &added.timing;
    let gets = Size::new(signal.width.into(), signal.height.into());
    let is_rate = mode.refresh == 0 || u32::from(signal.extra.rate).abs_diff(mode.refresh) <= 1;
    Size::new(added.width, added.height) == mode.size()
        && is_rate
        && gets.width >= mode.width
        && gets.height >= mode.height
        && gets != mode.size()
}

/// Refuses everything that isn't a smaller picture on the monitor's own signal.
fn check(size: Size, panel: Mode, signal: &Timing, offered: &[Mode]) -> Result<()> {
    ensure!(
        size.width >= SMALLEST.width && size.height >= SMALLEST.height,
        "{size} is too small to use"
    );
    ensure!(
        size.width <= panel.width && size.height <= panel.height && size != panel.size(),
        "{size} isn't smaller than {}",
        panel.size()
    );
    ensure!(
        !offered.iter().any(|mode| mode.size() == size),
        "{size} is there already"
    );
    // A turned monitor gets a signal of another shape. Nobody has tried that.
    let gets = Size::new(signal.width.into(), signal.height.into());
    ensure!(
        gets == panel.size() && signal.interlaced == 0,
        "the monitor gets {signal} instead of {}",
        panel.label()
    );
    ensure!(
        signal.extra.exact_rate > 0 && signal.extra.rate > 0 && signal.pixel_clock > 0,
        "the driver doesn't say what the monitor gets: {signal}"
    );
    // Never faster than the monitor runs now.
    let off_by = u64::from(signal.extra.exact_rate).abs_diff(u64::from(panel.refresh) * 1000);
    ensure!(
        off_by <= 1000,
        "the monitor runs at {} Hz, not at {signal}",
        panel.refresh
    );
    Ok(())
}

fn wait_until(is_so: impl Fn(Mode) -> bool) -> bool {
    let end = Instant::now() + SETTLE;
    loop {
        if current_mode().is_ok_and(&is_so) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Nobody may be listening any more, and that must not stop the way back.
fn say(said: Said) {
    let mut output = io::stdout();
    // Something else may have left a line without an end.
    let _ = writeln!(output, "\n{}", said.write()).and_then(|()| output.flush());
}

/// Not every line has to be text: other files in the process may print too.
fn lines(from: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(from).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            if sender.send(line.trim_end().to_owned()).is_err() {
                return;
            }
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Mode = Mode {
        width: 2560,
        height: 1440,
        refresh: 180,
    };

    fn signal(width: u16, height: u16, rate: u16) -> Timing {
        Timing::for_tests(width, height, rate)
    }

    fn verdict(width: u32, height: u32) -> Result<()> {
        let offered = [
            PANEL,
            Mode {
                width: 1920,
                ..PANEL
            },
        ];
        let size = Size::new(width, height);
        check(size, PANEL, &signal(2560, 1440, 180), &offered)
    }

    #[test]
    fn only_a_smaller_picture_on_the_same_signal_is_tried() {
        assert!(verdict(1800, 1440).is_ok());
        assert!(verdict(1500, 1080).is_ok());
        assert!(verdict(2560, 1440).is_err(), "the monitor's own size");
        assert!(verdict(2561, 1440).is_err(), "too wide");
        assert!(verdict(1800, 1441).is_err(), "too tall");
        assert!(verdict(1920, 1440).is_err(), "offered already");
        assert!(verdict(319, 240).is_err(), "too small");
        assert!(verdict(0, 0).is_err());

        let size = Size::new(1800, 1440);
        let ok = |signal| check(size, PANEL, &signal, &[]).is_ok();
        assert!(ok(signal(2560, 1440, 180)));
        assert!(!ok(signal(1440, 2560, 180)), "turned");
        assert!(!ok(signal(1920, 1080, 180)), "another signal");
        assert!(!ok(signal(2560, 1440, 240)), "faster than now");
        assert!(!ok(signal(2560, 1440, 144)), "slower than now");
    }

    #[test]
    fn a_signal_the_driver_does_not_know_is_refused() {
        let is_refused = |change: fn(&mut Timing)| {
            let mut signal = signal(2560, 1440, 180);
            change(&mut signal);
            check(Size::new(1800, 1440), PANEL, &signal, &[]).is_err()
        };
        assert!(!is_refused(|_| {}));
        // A panel that Windows lists at 180 Hz and that runs a little slower.
        assert!(!is_refused(|signal| signal.extra.exact_rate = 179_962));
        assert!(is_refused(|signal| signal.extra.exact_rate = 0));
        assert!(is_refused(|signal| signal.extra.rate = 0));
        assert!(is_refused(|signal| signal.pixel_clock = 0));
        assert!(is_refused(|signal| signal.extra.exact_rate = u32::MAX));
        let endless = Mode {
            refresh: u32::MAX,
            ..PANEL
        };
        let signal = signal(2560, 1440, 180);
        assert!(check(Size::new(1800, 1440), endless, &signal, &[]).is_err());
    }

    #[test]
    fn sizes_people_added_themselves_are_not_touched() {
        let mode = Mode {
            width: 1800,
            ..PANEL
        };
        let is_ours =
            |width, height, timing| is_ours(&CustomSize::new(width, height, timing), mode);
        assert!(is_ours(1800, 1440, signal(2560, 1440, 180)));
        assert!(
            !is_ours(1800, 1440, signal(1800, 1440, 180)),
            "its own signal"
        );
        assert!(
            !is_ours(1800, 1440, signal(2560, 1440, 144)),
            "another rate"
        );
        assert!(
            !is_ours(1920, 1440, signal(2560, 1440, 180)),
            "another size"
        );
        // Added to the settings by hand, without a rate.
        let any_rate = Mode { refresh: 0, ..mode };
        let is_ours = |timing| super::is_ours(&CustomSize::new(1800, 1440, timing), any_rate);
        assert!(is_ours(signal(2560, 1440, 144)));
        assert!(!is_ours(signal(1800, 1440, 144)), "its own signal");
    }

    #[test]
    fn tasks_are_read_back_as_written() {
        assert_eq!(parse_size("1800x1440"), Some(Size::new(1800, 1440)));
        assert_eq!(
            parse_mode("1800x1440@180").unwrap().label(),
            "1800x1440 @ 180Hz"
        );
        for odd in ["", "1800", "x", "1800x", "-1800x1440", "1800x1440@180"] {
            assert_eq!(parse_size(odd), None, "{odd}");
        }
        assert_eq!(parse_mode("1800x1440"), None);
        assert!(carry_out("format:c").is_err());
        assert!(carry_out("").is_err());
    }

    #[test]
    fn every_line_is_read_back_and_nothing_else_is() {
        for said in [
            Said::Shown,
            Said::Kept(165),
            Said::Done,
            Said::Failed("no: really".into()),
        ] {
            assert_eq!(Said::read(&said.write()), Some(said));
        }
        let two_lines = Said::Failed("first\r\nsecond".into()).write();
        assert_eq!(two_lines.lines().count(), 1);
        for odd in [
            "",
            "done",
            "shown",
            "vstretch-driver:",
            "vstretch-driver:kept:",
        ] {
            assert_eq!(Said::read(odd), None, "{odd}");
        }
    }

    #[test]
    fn what_others_print_does_not_count_and_does_not_buy_time() {
        let (sender, says) = mpsc::channel();
        let short = Duration::from_millis(50);
        for line in ["done", "NVAPI ready", "", "vstretch-driver:shown"] {
            sender.send(line.to_owned()).unwrap();
        }
        assert_eq!(hear(&says, short), Ok(Said::Shown));
        let chatter = sender.clone();
        thread::spawn(move || while chatter.send("still here".into()).is_ok() {});
        assert_eq!(hear(&says, short), Err(RecvTimeoutError::Timeout));
        drop(says);
        let bytes: &[u8] = b"\xff\xfe\r\nvstretch-driver:done\r\n";
        let says = lines(bytes);
        assert_eq!(hear(&says, PATIENCE), Ok(Said::Done));
        assert_eq!(hear(&says, PATIENCE), Err(RecvTimeoutError::Disconnected));
    }

    /// Stands in for the second vstretch. Writes down what it was asked to do.
    struct Second {
        folder: tempfile::TempDir,
    }

    impl Second {
        /// `try_out` is what a trial does, as lines of a batch file.
        fn new(try_out: &str) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let script = format!(
                "@echo off\n\
                 echo %* >> \"%~dp0asked.txt\"\n\
                 echo %* | %SystemRoot%\\System32\\findstr.exe undo > nul && goto undo\n\
                 {try_out}\n\
                 exit /b\n\
                 :undo\n\
                 echo vstretch-driver:done\n"
            );
            let script = script.replace('\n', "\r\n");
            std::fs::write(folder.path().join("second.cmd"), script).unwrap();
            Self { folder }
        }

        fn start(&self) -> Result<Trial> {
            let executable = self.folder.path().join("second.cmd");
            Trial::start(&executable, Size::new(1800, 1440))
        }

        fn undos(&self) -> usize {
            let asked = std::fs::read_to_string(self.folder.path().join("asked.txt"));
            asked.unwrap().matches("undo").count()
        }
    }

    const SHOW: &str = "echo stray\necho vstretch-driver:shown\nset /p answer=";

    #[test]
    fn a_kept_size_has_the_rate_the_driver_saved() {
        let second = Second::new(&format!(
            "{SHOW}\n\
             if \"%answer%\"==\"keep\" echo vstretch-driver:kept:179\n\
             echo vstretch-driver:done"
        ));
        let kept = second.start().unwrap().keep().unwrap();
        assert_eq!(kept.mode.label(), "1800x1440 @ 179Hz");
        assert!(kept.restored.is_ok());
        second.start().unwrap().undo().unwrap();
        assert_eq!(second.undos(), 0);
    }

    #[test]
    fn a_saved_size_counts_even_if_the_screen_does_not_come_back() {
        let failed =
            format!("{SHOW}\necho vstretch-driver:kept:180\necho vstretch-driver:failed:stuck");
        let second = Second::new(&failed);
        let kept = second.start().unwrap().keep().unwrap();
        assert_eq!(kept.restored.unwrap_err().to_string(), "stuck");
        assert_eq!(second.undos(), 0);
        // It crashed after saving. Another one goes back.
        let second = Second::new(&format!("{SHOW}\necho vstretch-driver:kept:180"));
        assert!(second.start().unwrap().keep().unwrap().restored.is_ok());
        assert_eq!(second.undos(), 1);
    }

    #[test]
    fn an_answer_that_comes_too_late_keeps_nothing() {
        let second = Second::new("echo vstretch-driver:shown\necho vstretch-driver:done");
        let error = second.start().unwrap().keep().unwrap_err();
        assert!(error.to_string().contains("was over"), "{error}");
        assert_eq!(second.undos(), 0);
    }

    #[test]
    fn only_a_second_vstretch_that_is_gone_needs_another_one() {
        // It says itself what went wrong.
        let second = Second::new(&format!("{SHOW}\necho vstretch-driver:failed:no way back"));
        let error = second.start().unwrap().undo().unwrap_err();
        assert_eq!(error.to_string(), "no way back");
        assert_eq!(second.undos(), 0);
        let second = Second::new("echo vstretch-driver:failed:refused");
        assert_eq!(second.start().err().unwrap().to_string(), "refused");
        assert_eq!(second.undos(), 0);

        let second = Second::new(SHOW);
        second.start().unwrap().undo().unwrap();
        assert_eq!(second.undos(), 1);
        let second = Second::new("echo nothing useful");
        assert!(second.start().is_err());
        assert_eq!(second.undos(), 1);
    }

    #[test]
    fn a_stuck_second_vstretch_is_not_waited_for_twice() {
        let second = Second::new(":again\ngoto again");
        let executable = second.folder.path().join("second.cmd");
        let mut helper = Helper::start(&executable, "try:1800x1440").unwrap();
        helper.is_stuck = true;
        let began = Instant::now();
        drop(helper);
        assert!(began.elapsed() < PATIENCE / 2);
    }
}
