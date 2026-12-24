//! Where the settings window belongs, in screen pixels.
//!
//! Switching the resolution can leave a window outside the screen, so it moves
//! back inside each time. The place someone chose is remembered apart from the
//! place it had to move to: going native again puts it back where it was.

/// A window's visible edges, or the part of a screen that windows may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub fn centered(width: i32, height: i32, within: Self) -> Self {
        Self {
            left: within.left + (within.width - width) / 2,
            top: within.top + (within.height - height) / 2,
            width,
            height,
        }
        .inside(within)
    }

    /// Moves the area inside `bounds`, and shrinks it only if it can't fit.
    pub fn inside(self, bounds: Self) -> Self {
        let width = self.width.min(bounds.width);
        let height = self.height.min(bounds.height);
        Self {
            left: self
                .left
                .clamp(bounds.left, bounds.left + bounds.width - width),
            top: self
                .top
                .clamp(bounds.top, bounds.top + bounds.height - height),
            width,
            height,
        }
    }

    fn scaled(self, from: u32, to: u32) -> Self {
        let scale =
            |length: i32| (f64::from(length) * f64::from(to) / f64::from(from)).round() as i32;
        Self {
            width: scale(self.width),
            height: scale(self.height),
            ..self
        }
    }
}

/// The monitor a window is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub monitor: isize,
    /// Without the taskbar.
    pub work: Area,
    pub dpi: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Where the person left the window, at `dpi`.
    chosen: Area,
    dpi: u32,
    /// Where the window was put last, and the screen that was worked out for.
    put: Area,
    screen: Screen,
}

impl Spot {
    pub fn new(area: Area, screen: Screen) -> Self {
        Self {
            chosen: area,
            dpi: screen.dpi,
            put: area,
            screen,
        }
    }

    /// Where the person left the window.
    pub fn area(&self) -> Area {
        self.chosen
    }

    /// The window is at `area` now. Counts as someone's choice unless the screen
    /// itself changed: Windows moves windows around then, and
    /// [`Spot::settle`] follows.
    pub fn moved(&mut self, area: Area, screen: Screen) {
        let same_monitor = screen.monitor == self.screen.monitor;
        if area == self.put || (same_monitor && screen != self.screen) {
            return;
        }
        *self = Self::new(area, screen);
    }

    /// Where the window belongs on `screen`, which may have changed.
    pub fn settle(&mut self, screen: Screen) -> Area {
        self.put = self.chosen.scaled(self.dpi, screen.dpi).inside(screen.work);
        self.screen = screen;
        self.put
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: i32, top: i32, width: i32, height: i32) -> Area {
        Area {
            left,
            top,
            width,
            height,
        }
    }

    fn screen(width: i32, height: i32) -> Screen {
        Screen {
            monitor: 1,
            work: area(0, 0, width, height - 48),
            dpi: 96,
        }
    }

    #[test]
    fn starts_in_the_middle_and_never_outside() {
        let work = area(0, 0, 2560, 1392);
        assert_eq!(Area::centered(782, 480, work), area(889, 456, 782, 480));
        assert_eq!(
            Area::centered(1564, 960, area(0, 0, 1280, 912)),
            area(0, 0, 1280, 912)
        );
    }

    #[test]
    fn a_smaller_screen_moves_the_window_and_the_old_one_brings_it_back() {
        let native = screen(2560, 1440);
        let stretched = screen(1920, 1440);
        let left_at = area(1700, 900, 782, 480);
        let mut spot = Spot::new(left_at, native);

        let moved = spot.settle(stretched);
        assert_eq!(moved, area(1138, 900, 782, 480));
        spot.moved(moved, stretched);
        assert_eq!(spot.settle(native), left_at);
    }

    #[test]
    fn a_window_moved_on_the_stretched_screen_stays_there() {
        let mut spot = Spot::new(area(1700, 900, 782, 480), screen(2560, 1440));
        let stretched = screen(1920, 1440);
        spot.settle(stretched);
        let dragged = area(200, 100, 782, 480);
        spot.moved(dragged, stretched);
        assert_eq!(spot.settle(screen(2560, 1440)), dragged);
    }

    #[test]
    fn what_windows_does_during_a_switch_is_not_a_choice() {
        let native = screen(2560, 1440);
        let left_at = area(1700, 900, 782, 480);
        let mut spot = Spot::new(left_at, native);
        spot.moved(area(0, 0, 782, 480), screen(1920, 1440));
        assert_eq!(spot.settle(native), left_at);
    }

    #[test]
    fn dragging_to_another_monitor_is_a_choice() {
        let mut spot = Spot::new(area(1700, 900, 782, 480), screen(2560, 1440));
        let second = Screen {
            monitor: 2,
            work: area(2560, 0, 1920, 1032),
            dpi: 96,
        };
        let there = area(3000, 100, 782, 480);
        spot.moved(there, second);
        assert_eq!(spot.settle(second), there);
    }

    #[test]
    fn another_scale_keeps_the_size_that_people_see() {
        let mut spot = Spot::new(area(100, 100, 782, 480), screen(2560, 1440));
        let larger = Screen {
            dpi: 144,
            ..screen(2560, 1440)
        };
        assert_eq!(spot.settle(larger), area(100, 100, 1173, 720));
        // Working it out again must not scale it twice.
        assert_eq!(spot.settle(larger), area(100, 100, 1173, 720));
    }
}
