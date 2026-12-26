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
    env,
    ffi::CString,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};

use super::{
    Mode, Screen, Size, available_modes, current_mode, panel_mode, primary_adapter,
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
const SHOWN: &str = "shown";
const DONE: &str = "done";
const FAILED: &str = "failed: ";

/// A size that is on screen but not saved. Goes back when dropped.
pub struct Trial(Helper);

impl Trial {
    /// Shows `size`. Blocks until it is on screen or the driver has refused.
    pub fn start(size: Size) -> Result<Self> {
        let mut helper = Helper::start(&format!("try:{}x{}", size.width, size.height))?;
        helper.wait_for(SHOWN)?;
        Ok(Self(helper))
    }

    /// Adds the size to the driver. The screen is as before afterwards.
    pub fn keep(mut self) -> Result<()> {
        if let Some(answer) = &mut self.0.answer {
            writeln!(answer, "{KEEP}").context("answer the trial")?;
        }
        self.0.wait_for(DONE)
    }

    /// The screen is as before afterwards.
    pub fn undo(mut self) -> Result<()> {
        self.0.answer = None;
        if self.0.wait_for(DONE).is_ok() {
            return Ok(());
        }
        drop(self);
        // It was killed or got stuck. Any other process can still go back.
        Helper::start("undo")?.wait_for(DONE)
    }
}

/// Takes a size out of the driver that vstretch added. One that isn't there any
/// more counts as removed.
pub fn remove(mode: Mode) -> Result<()> {
    let (width, height, refresh) = (mode.width, mode.height, mode.refresh);
    Helper::start(&format!("remove:{width}x{height}@{refresh}"))?.wait_for(DONE)
}

/// The second vstretch, seen from the first.
struct Helper {
    process: Child,
    /// Closes when this side goes away, whatever the reason. That is a no.
    answer: Option<ChildStdin>,
    says: Receiver<String>,
}

impl Helper {
    fn start(task: &str) -> Result<Self> {
        let mut process = Command::new(env::current_exe().context("locate vstretch.exe")?)
            .arg(format!("{OPTION}{task}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("start a second vstretch")?;
        let answer = process.stdin.take();
        let says = lines(process.stdout.take().context("hear the second vstretch")?);
        Ok(Self {
            process,
            answer,
            says,
        })
    }

    fn wait_for(&mut self, word: &str) -> Result<()> {
        match self.says.recv_timeout(PATIENCE) {
            Ok(line) if line == word => Ok(()),
            Ok(line) => bail!("{}", line.strip_prefix(FAILED).unwrap_or(&line).to_owned()),
            Err(RecvTimeoutError::Timeout) => bail!("the graphics driver didn't answer"),
            Err(RecvTimeoutError::Disconnected) => bail!("the second vstretch has stopped"),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // It may still be going back, and nothing else may change the screen
        // before that is over. Its output closes when it ends.
        self.answer = None;
        let end = Instant::now() + PATIENCE;
        loop {
            match self
                .says
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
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
    match &result {
        Ok(()) => say(DONE),
        Err(error) => say(&format!("{FAILED}{error:#}").replace(['\r', '\n'], " ")),
    }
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
            Card::open()?.remove(mode)
        }
        _ if task == "undo" => {
            let card = Card::open()?;
            card.nvapi.undo_tried_size(card.display)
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

/// The driver, and the primary display as it was found.
struct Card {
    nvapi: Nvapi,
    display: u32,
    desktop: Mode,
    /// What the monitor gets now, and goes on getting.
    signal: Timing,
    panel: Mode,
}

impl Card {
    fn open() -> Result<Self> {
        let adapter = primary_adapter().context("find the primary display")?;
        let desktop = current_mode()?;
        let panel = panel_mode()?;
        let nvapi = Nvapi::load()?;
        let display = nvapi.display_id(&CString::new(adapter.device_name)?)?;
        let signal =
            nvapi.current_timing(display, (panel.width, panel.height), panel.refresh as f32)?;
        Ok(Self {
            nvapi,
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
            say(SHOWN);
            let answer = lines(io::stdin()).recv_timeout(LONGEST_TRIAL);
            answer.is_ok_and(|answer| answer == KEEP)
        };
        let kept = match keep {
            true => self.nvapi.keep_tried_size(self.display),
            false => Ok(()),
        };
        let back = self.go_back();
        shown.and(kept).and(back)
    }

    fn show(&self, size: Size) -> Result<()> {
        let _lock = platform::display_lock()?;
        let custom = CustomSize::new(size.width, size.height, self.signal);
        self.nvapi.try_size(self.display, custom)?;
        ensure!(
            wait_until(|desktop| desktop.size() == size),
            "the driver accepted {size} but didn't show it"
        );
        // The driver may keep the shape of the picture, and nobody should judge a
        // size by its black bars. This has to be the same change as any stretch:
        // after only setting the scaling, the driver refuses to save the size.
        Screen::read(); // The size is new, so list the modes again.
        let mode = Mode {
            width: size.width,
            height: size.height,
            refresh: self.panel.refresh,
        };
        win32::apply_mode(mode, Some(win32::STRETCH_SCALING), None, false)
            .context("fill the screen")?;
        ensure!(
            wait_until(|desktop| desktop.size() == size),
            "{size} didn't stay on screen"
        );
        Ok(())
    }

    fn go_back(&self) -> Result<()> {
        let _lock = platform::display_lock()?;
        let undone = self.nvapi.undo_tried_size(self.display);
        if wait_until(|desktop| desktop == self.desktop) {
            return Ok(());
        }
        win32::apply_mode(self.desktop, None, None, false)
            .context("go back through Windows")
            .and(undone)
    }

    /// Only the one that vstretch added: that size on the monitor's own signal,
    /// at that rate. The driver lists what people added themselves too.
    fn remove(&self, mode: Mode) -> Result<()> {
        let _lock = platform::display_lock()?;
        let added = self.nvapi.added_sizes(self.display)?;
        match added.into_iter().find(|added| is_ours(added, mode)) {
            Some(added) => self.nvapi.remove_size(self.display, added),
            None => Ok(()),
        }
    }
}

fn is_ours(added: &CustomSize, mode: Mode) -> bool {
    let signal = &added.timing;
    (added.width, added.height) == (mode.width, mode.height)
        && u32::from(signal.extra.rate).abs_diff(mode.refresh) <= 1
        && u32::from(signal.width) >= mode.width
        && u32::from(signal.height) >= mode.height
        && (signal.width, signal.height) != (mode.width as u16, mode.height as u16)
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
    // Never faster than the monitor runs now.
    ensure!(
        signal.extra.exact_rate <= (panel.refresh + 1) * 1000,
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
fn say(line: &str) {
    let mut output = io::stdout();
    let _ = writeln!(output, "{line}").and_then(|()| output.flush());
}

fn lines(from: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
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
}
