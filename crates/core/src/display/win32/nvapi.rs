//! The part of NVIDIA's public driver interface (NVAPI) that adds display sizes.
//!
//! Names, numbers and layouts come from NVIDIA's MIT-licensed headers at
//! <https://github.com/NVIDIA/nvapi>. `nvapi64.dll` is part of the driver, so it
//! is looked up while running and simply isn't there on other cards.
//!
//! [`Nvapi::try_size`] changes the screen without saving anything. The driver
//! keeps the size only after [`Nvapi::keep_tried_size`].

use std::{
    ffi::{CStr, c_char, c_void},
    fmt, mem,
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    core::{s, w},
};

const OK: i32 = 0;
const END_ENUMERATION: i32 = -7;

const INITIALIZE: u32 = 0x0150_e828;
const GET_ERROR_MESSAGE: u32 = 0x6c2d_048c;
const GET_DISPLAY_ID: u32 = 0xae45_7190;
const GET_TIMING: u32 = 0x1751_67e9;
const ENUM_CUSTOM_DISPLAY: u32 = 0xa207_2d59;
const TRY_CUSTOM_DISPLAY: u32 = 0x1f7d_b630;
const SAVE_CUSTOM_DISPLAY: u32 = 0x4988_2876;
const REVERT_CUSTOM_DISPLAY: u32 = 0xcbbd_40f0;
const DELETE_CUSTOM_DISPLAY: u32 = 0x552e_5b9b;

/// `NV_TIMING_OVERRIDE_CURRENT`: the signal on the cable now.
const CURRENT_TIMING: i32 = 0;
/// `NV_FORMAT_A8R8G8B8`, the 32-bit desktop.
const FORMAT_32_BIT: i32 = 21;

/// `MAKE_NVAPI_VERSION`: how the driver knows which layout it was handed.
const fn version<T>(number: u32) -> u32 {
    mem::size_of::<T>() as u32 | (number << 16)
}

/// `NV_TIMINGEXT`
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TimingExtra {
    flag: u32,
    /// The rate as Windows lists it, in Hz.
    pub rate: u16,
    /// The exact rate, in thousandths of a Hz.
    pub exact_rate: u32,
    aspect: u32,
    repeat: u16,
    status: u32,
    name: [u8; 40],
}

/// `NV_TIMING`: the signal the monitor gets.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    pub width: u16,
    horizontal_border: u16,
    horizontal_front_porch: u16,
    horizontal_sync: u16,
    pub total_width: u16,
    horizontal_polarity: u8,
    pub height: u16,
    vertical_border: u16,
    vertical_front_porch: u16,
    vertical_sync: u16,
    pub total_height: u16,
    vertical_polarity: u8,
    pub interlaced: u16,
    /// In units of 10 kHz.
    pub pixel_clock: u32,
    pub extra: TimingExtra,
}

#[cfg(test)]
impl Timing {
    pub fn for_tests(width: u16, height: u16, rate: u16) -> Self {
        // SAFETY: every field is a number, so zeros are valid.
        let mut timing: Self = unsafe { mem::zeroed() };
        (timing.width, timing.height, timing.extra.rate) = (width, height, rate);
        timing.extra.exact_rate = u32::from(rate) * 1000;
        timing.pixel_clock = 1;
        timing
    }
}

impl fmt::Display for Timing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} × {} at {:.3} Hz, {} × {} in total, {:.2} MHz",
            self.width,
            self.height,
            f64::from(self.extra.exact_rate) / 1000.0,
            self.total_width,
            self.total_height,
            f64::from(self.pixel_clock) / 100.0,
        )
    }
}

/// `NV_TIMING_INPUT`, with `NV_TIMING_FLAG` as its three words.
#[repr(C)]
struct TimingInput {
    version: u32,
    width: u32,
    height: u32,
    rate: f32,
    flag: [u32; 3],
    kind: i32,
}

/// `NV_CUSTOM_DISPLAY`: a desktop size, and the signal it is shown with.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct CustomSize {
    version: u32,
    pub width: u32,
    pub height: u32,
    depth: u32,
    format: i32,
    /// `x`, `y`, width and height, from 0 to 1.
    part: [f32; 4],
    horizontal_ratio: f32,
    vertical_ratio: f32,
    pub timing: Timing,
    flags: u32,
}

impl CustomSize {
    /// A desktop of this size on an unchanged signal, so the graphics card has
    /// to scale the picture.
    pub fn new(width: u32, height: u32, timing: Timing) -> Self {
        Self {
            version: version::<Self>(1),
            width,
            height,
            depth: 32,
            format: FORMAT_32_BIT,
            part: [0.0, 0.0, 1.0, 1.0],
            horizontal_ratio: 1.0,
            vertical_ratio: 1.0,
            timing,
            flags: 0,
        }
    }
}

impl fmt::Display for CustomSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} × {} on {}", self.width, self.height, self.timing)
    }
}

// Checked against NVIDIA's header with the C compiler. A wrong layout would hand
// the driver nonsense.
const _: () = {
    assert!(mem::size_of::<TimingExtra>() == 64);
    assert!(mem::size_of::<Timing>() == 96);
    assert!(mem::size_of::<TimingInput>() == 32);
    assert!(mem::size_of::<CustomSize>() == 144);
    assert!(mem::offset_of!(TimingExtra, exact_rate) == 8);
    assert!(mem::offset_of!(TimingExtra, name) == 24);
    assert!(mem::offset_of!(Timing, height) == 12);
    assert!(mem::offset_of!(Timing, interlaced) == 24);
    assert!(mem::offset_of!(Timing, pixel_clock) == 28);
    assert!(mem::offset_of!(Timing, extra) == 32);
    assert!(mem::offset_of!(TimingInput, kind) == 28);
    assert!(mem::offset_of!(CustomSize, horizontal_ratio) == 36);
    assert!(mem::offset_of!(CustomSize, timing) == 44);
};

type Query = unsafe extern "C" fn(u32) -> *const c_void;

/// The NVIDIA driver, ready to be asked.
pub struct Nvapi {
    query: Query,
}

/// Looks up one driver function, with the type NVIDIA's header gives it.
macro_rules! function {
    ($nvapi:expr, $id:expr, fn($($argument:ty),*)) => {{
        // SAFETY: the driver returns null or the function with this number.
        let pointer = unsafe { ($nvapi.query)($id) };
        if pointer.is_null() {
            bail!("this NVIDIA driver can't do that ({:#010x})", $id);
        }
        // SAFETY: the pointer is not null, and the header declares this type.
        unsafe {
            mem::transmute::<*const c_void, unsafe extern "C" fn($($argument),*) -> i32>(pointer)
        }
    }};
}

impl Nvapi {
    /// Fails if there is no NVIDIA driver.
    pub fn load() -> Result<Self> {
        // SAFETY: only System32 is searched, so this is the driver's own file. It
        // stays loaded, because the driver keeps threads of its own.
        let query = unsafe {
            let library = LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .context("find the NVIDIA driver")?;
            let query = GetProcAddress(library, s!("nvapi_QueryInterface"))
                .context("open the NVIDIA driver")?;
            mem::transmute::<unsafe extern "system" fn() -> isize, Query>(query)
        };
        let nvapi = Self { query };
        let initialize = function!(nvapi, INITIALIZE, fn());
        // SAFETY: it takes no arguments and may be called more than once.
        nvapi.check(unsafe { initialize() }, "start NVAPI")?;
        Ok(nvapi)
    }

    /// The driver's own number for a display such as `\\.\DISPLAY1`.
    pub fn display_id(&self, device_name: &CStr) -> Result<u32> {
        let get = function!(self, GET_DISPLAY_ID, fn(*const c_char, *mut u32));
        let mut id = 0;
        // SAFETY: the name ends with a zero, and `id` can be written to.
        let status = unsafe { get(device_name.as_ptr(), &mut id) };
        self.check(status, "find the display")?;
        Ok(id)
    }

    /// The signal the monitor gets now, which has this size and rate.
    pub fn current_timing(
        &self,
        display: u32,
        (width, height): (u32, u32),
        rate: f32,
    ) -> Result<Timing> {
        let get = function!(self, GET_TIMING, fn(u32, *mut TimingInput, *mut Timing));
        let mut input = TimingInput {
            version: version::<TimingInput>(1),
            width,
            height,
            rate,
            flag: [0; 3],
            kind: CURRENT_TIMING,
        };
        // SAFETY: every field is a number, so zeros are valid.
        let mut timing: Timing = unsafe { mem::zeroed() };
        // SAFETY: both structures have the layout from NVIDIA's header.
        let status = unsafe { get(display, &mut input, &mut timing) };
        self.check(status, "read the monitor's signal")?;
        Ok(timing)
    }

    /// Every size that was added to the driver for this display, by anyone.
    pub fn added_sizes(&self, display: u32) -> Result<Vec<CustomSize>> {
        let get = function!(self, ENUM_CUSTOM_DISPLAY, fn(u32, u32, *mut CustomSize));
        let mut sizes = Vec::new();
        // Nobody adds this many. A driver that never says it is done would go on
        // forever.
        for index in 0..1024 {
            // SAFETY: every field is a number, so zeros are valid.
            let mut size: CustomSize = unsafe { mem::zeroed() };
            size.version = version::<CustomSize>(1);
            // SAFETY: the structure has the layout and version from the header.
            let status = unsafe { get(display, index, &mut size) };
            if status == END_ENUMERATION {
                break;
            }
            self.check(status, "list the added sizes")?;
            sizes.push(size);
        }
        Ok(sizes)
    }

    /// **Changes the screen** to this size, without saving it.
    pub fn try_size(&self, display: u32, mut size: CustomSize) -> Result<()> {
        let attempt = function!(self, TRY_CUSTOM_DISPLAY, fn(*mut u32, u32, *mut CustomSize));
        let mut display = display;
        // SAFETY: one display and one size, as the count says.
        let status = unsafe { attempt(&mut display, 1, &mut size) };
        self.check(status, "try the size")
    }

    /// Saves the size that is being tried, for this monitor on this port only.
    pub fn keep_tried_size(&self, display: u32) -> Result<()> {
        let save = function!(self, SAVE_CUSTOM_DISPLAY, fn(*mut u32, u32, u32, u32));
        let mut display = display;
        // SAFETY: one display, as the count says.
        let status = unsafe { save(&mut display, 1, 1, 1) };
        self.check(status, "save the size")
    }

    /// **Changes the screen** back to what it was before [`Self::try_size`].
    pub fn undo_tried_size(&self, display: u32) -> Result<()> {
        let revert = function!(self, REVERT_CUSTOM_DISPLAY, fn(*mut u32, u32));
        let mut display = display;
        // SAFETY: one display, as the count says.
        let status = unsafe { revert(&mut display, 1) };
        self.check(status, "undo the size")
    }

    /// Removes one size from the driver. Takes it as [`Self::added_sizes`] lists it.
    pub fn remove_size(&self, display: u32, mut size: CustomSize) -> Result<()> {
        let delete = function!(
            self,
            DELETE_CUSTOM_DISPLAY,
            fn(*mut u32, u32, *mut CustomSize)
        );
        let mut display = display;
        // SAFETY: one display, as the count says, and one size.
        let status = unsafe { delete(&mut display, 1, &mut size) };
        self.check(status, "remove the size")
    }

    fn check(&self, status: i32, what: &str) -> Result<()> {
        if status == OK {
            return Ok(());
        }
        let name = self.message(status).unwrap_or_default();
        bail!("could not {what}: the NVIDIA driver says {name} ({status})")
    }

    fn message(&self, status: i32) -> Result<String> {
        let get = function!(self, GET_ERROR_MESSAGE, fn(i32, *mut c_char));
        let mut text = [0 as c_char; 64];
        // SAFETY: `NvAPI_ShortString` is 64 characters.
        if unsafe { get(status, text.as_mut_ptr()) } != OK {
            bail!("no message");
        }
        text[63] = 0;
        // SAFETY: the last character was just set to zero.
        Ok(unsafe { CStr::from_ptr(text.as_ptr()) }
            .to_string_lossy()
            .into_owned())
    }
}
