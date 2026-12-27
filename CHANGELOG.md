# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.0.0] - Unreleased

vstretch has a real window now. Your settings from 1.x are kept.

### Added

- A settings window with five pages: Presets, Display, Games, Hotkeys and General. It follows the Windows light or dark mode, and it only exists while it is open
- A Stretch switch in the window, with a line that says what your screen shows right now, including the game it is stretched for
- Rest the pointer on a page, the Stretch switch or a window button to see what it does and its keys
- Presets grouped by shape, with how much wider each one looks on your monitor
- Custom sizes. vstretch checks that your monitor offers the size, and remembers it
- Add sizes your monitor doesn't offer, such as 1800 × 1440, without opening NVIDIA Control Panel. vstretch shows the size, asks if you want to keep it, and goes back by itself if you don't answer within 15 seconds. NVIDIA only for now
- Change the hotkey by pressing the new keys in the window
- Set the native resolution, its refresh rate and the stretched refresh rate from a list of what your monitor offers
- Copy details for a bug report from the General page
- Read the licenses of vstretch and the software in it from the General page
- Anonymous usage data, to see what works on which hardware and what to fix first. It is on by default, and you can turn it off on the General page. The README lists everything that is sent
- A tray icon that turns wide and orange while the screen is stretched
- The installer opens vstretch after a first installation. Use `-NoLaunch` to skip that

### Changed

- Left-clicking the tray icon opens the window. Right-clicking it opens a short menu to stretch or go native, open Settings, or quit
- Opening vstretch while it is already running opens its window
- Quitting goes native, also after you stretched by hand
- Sizes your monitor doesn't offer are listed at the end of the Presets page, with a way to add them
- Updates are installed from the General page or the tray menu. They now use Windows' own networking, with its proxy settings, which also makes the app smaller
- Switching starts sooner, because the list of modes is only read again when the monitor may have changed
- Building from source needs Rust 1.100. The source is now split into `crates/core`, `crates/ui`, `crates/settings` and the app itself

### Removed

- The terminal interface
- All commands: `--tui`, `--auto`, `--diagnose`, `--update`, `--check-update`, `--version` and `--help`. The window and the hotkey do all of that now. Old shortcuts that still use one open the window

### Fixed

- A preset your monitor refuses is no longer saved. The old one stays
- Going native after a stretch with a lower refresh rate brings back the full rate of your monitor
- vstretch says so when the graphics driver leaves black bars around a stretch
- Changing the preset during a game no longer stops vstretch from going native when the game closes
- A broken recovery file no longer stops vstretch from starting
- The installer keeps variables such as `%USERPROFILE%` in your `PATH` as they are, and tells you when another copy of vstretch is still running

## [1.4.1] - 2026-12-10

### Added

- Expanded built-in stretch presets to 21 options, adding popular 1440p, 1080p, and EDID-friendly resolutions (`2304×1440`, `1800×1440`, `1620×1080`, `1568×1080`, `1350×1080`, `1280×1080`, `1080×1080`, `1400×1050`, `1280×800`, and `800×600`)

### Fixed

- Show immediate feedback when double-clicking `vstretch.exe` or opening the desktop/Start Menu shortcut: display a silent native Windows tray notification and open the tray menu automatically on launch, and wake the existing tray instance to open its menu when launched while already running
- Launch Windows startup entries and automatic update restarts quietly with `--background` so sign-in and updates stay unobtrusive in the tray
- Ensure in-app updates sync any other linked `vstretch.exe` copies referenced by Desktop/Start Menu shortcuts, Windows startup (`Run\Vstretch`), or `%LOCALAPPDATA%\vstretch\bin`, repair dead shortcuts and startup entries after moving the executable, stage updates on the same drive with closed handles, and match Windows startup paths case-insensitively
- Fall back to the named primary display device when Windows returns `0x0 @ 0Hz` for `ENUM_REGISTRY_SETTINGS` on multi-monitor setups

## [1.4.0] - 2026-12-09

### Added

- Automatic background update checks in the system tray (on startup and every hour) plus a Check for updates / Install update tray menu button that verifies SHA-256, replaces `vstretch.exe`, and restarts the tray automatically
- Non-destructive `vstretch --diagnose` CLI report showing the active primary GPU vendor (AMD, Intel, NVIDIA), CCD vs EDID modes, scaling state, and per-preset `CDS_TEST` results
- Automatic first-run fallback to the best supported stretch preset when `1440×1080` is not in the display's EDID, plus `(n/a)` availability indicators in the tray menu and TUI preset picker

### Fixed

- Detect the true panel native resolution via CCD `DISPLAYCONFIG_TARGET_PREFERRED_MODE` (including under AMD/Intel Display Scaling and on 90°/270°-rotated handheld panels) instead of losing native mode while stretched
- Match fractional CCD refresh rates (`143.998 Hz`, `59.94 Hz`, etc.) and per-resolution refresh caps against enumerated driver modes, and fall back to raw adapter modes (`EDS_RAWMODE`) and driver-chosen refresh rates on `DISP_CHANGE_BADMODE` instead of failing (e.g. `1440x1080 @ 59Hz`)
- Select driver-enumerated `DEVMODEW` entries (preserving color depth, orientation, and Intel per-scaling entries), fall back cleanly when AMD/Intel drivers reject GDI `DM_DISPLAYFIXEDOUTPUT`, and reinforce or restore full-screen scaling via temporary CCD `SetDisplayConfig` (`DISPLAYCONFIG_SCALING_STRETCHED`)
- Return the actual applied display mode through recovery so ±1 Hz driver refresh normalization no longer breaks automatic restore on game exit or crash recovery
- Skip failing non-primary adapter paths on hybrid multi-GPU systems, retry `QueryDisplayConfig` on `ERROR_INSUFFICIENT_BUFFER`, fall back gracefully when monitor interface IDs are absent, and list supported stretch presets with GPU-specific hints when a resolution is unavailable

## [1.3.3] - 2026-12-09

### Fixed

- Statically link the Windows C runtime (`+crt-static`) so `vstretch.exe` runs on clean Windows installs and Windows Sandbox without requiring `VCRUNTIME140.dll` or the Visual C++ Redistributable, and verify the release binary's PE imports in CI

## [1.3.2] - 2026-11-27

### Fixed

- Bring stretch back after the PC sleeps or its monitors turn off and on; Windows resets the display while resuming, which previously left the game on the native resolution until stretched again. An automatic session keeps its desktop restore target, and a game that ended during sleep is not stretched again

## [1.3.1] - 2026-10-08

### Changed

- Add colored installer steps, animated network loaders, download progress, and clear completion and failure messages, with plain output for logs
- Match the Git Bash installer to the PowerShell UI, with a bootstrap loader, GitHub mirror fallback, and clearer download errors
- Reorganize the native tray menu with an app version and display header, top-level Toggle mode, Native, Stretch, and Stretch presets actions, plus Automatic switching and Settings submenus
- Align resolutions, preset aspect ratios, and hotkey labels in the menu's right-hand column; show the saved hotkey beside Enable hotkey
- Update the README with current menu behavior, configuration defaults, hotkey setup, and the pinned Rust build and CI commands

### Fixed

- Refresh desktop and Start Menu shortcuts and their icons during installation and updates, preserve startup opt-outs, and repoint existing startup entries on reinstall
- Restart a running tray after executable replacement, restoring its owned desktop mode and releasing its tray icon and hotkey first; coordinate installers and updaters with one installation lock
- Display the ampersand in the Auto-stretch Valorant & CS2 menu label correctly on Windows
- Keep website footers at the bottom of the viewport on short pages and preserve the download, changelog, and privacy content widths

## [1.3.0] - 2026-10-06

### Added
- Built-in global hotkey `Ctrl+Alt+S` to toggle Native ↔ Stretch from anywhere, even in-game, with `Toggle (Ctrl+Alt+S)` and `Hotkey enabled` tray menu items
- `hotkey` and `hotkey_enabled` settings in `config.toml` with validation, live re-register on change, actionable menu error on conflict, and unregister on Exit
- Same-domain website download and installer endpoints, changelog and privacy pages, and revised download verification copy; the changelog page reads this file at build time

### Changed

- Pin local builds and Windows CI to Rust 1.99 with rustfmt and Clippy; validate pushes and pull requests targeting main and develop

## [1.2.0] - 2026-10-05

### Added
- System tray launch without a console window, with Native and Stretch modes, presets, and Exit
- Automatic stretch for Valorant and CS2, keeping stretch active across Alt+Tab and restoring the previous desktop when the game exits
- Opt-in Restore desktop on Alt+Tab setting, disabled by default for new and existing configs
- Start with Windows enabled on the first tray launch through a per-user startup entry, with a remembered opt-out
- `--tui` to open the existing terminal interface
- Background update checks at TUI startup, with an update banner and confirmation prompt
- Download and install newer stable releases from the TUI with `u`, verifying SHA-256 before replacing the executable
- `--version`, `--check-update`, and `--update` commands
- PowerShell installer with a user PATH entry, plus a `curl ... | sh` entry point for Git Bash on Windows
- Per-user Start Menu shortcut created and repaired by the installer, with `-NoShortcut` to opt out
- Consistent terracotta V icon shared by the system tray, executable, installer shortcut, and website (`assets/icon.svg`, `assets/icon.ico`)

### Fixed
- Keep stretch changes temporary so they do not become Windows' saved desktop mode after reboot
- Recover interrupted display sessions on the next launch, preserving the original mode and scaling and respecting live owners, external changes, and monitor replacement
- Repair an older saved stretch default when the user explicitly chooses Native
- Skip display changes when the requested resolution, refresh rate, and explicit scaling are already active, including repeated Stretch/Native selections

## [1.1.1] - 2026-09-27

### Fixed
- Detect the primary monitor's panel mode and refresh rate instead of using the first active display
- Report the requested mode and actual display change error instead of the misleading "operation completed successfully" message
- Request full-screen scaling when applying stretch so 4:3 resolutions fill a widescreen display

## [1.1.0] - 2026-08-29

### Added
- Optional `[native]` override in config when panel auto-detect is wrong or you want a fixed restore target
- TUI action **Change default native…** with a picker over real Windows display modes (plus Auto-detect)
- Clearer mode badge: `NATIVE` / `STRETCH` / `PANEL` / `OTHER`
- Automatic migration from the old multi-profile config format on load

### Changed
- Config is now a single `[stretch]` target plus optional `[native]`, instead of a named profile map
- Stretch refresh prefers the panel Hz (not the native override Hz) unless `refresh` is set on `[stretch]`
- Config writes are atomic and include a short header comment
- README documents the new config shape and native picker

### Fixed
- More reliable native restore when a custom native size/refresh is configured
- Safer validation for zero width/height/refresh values

## [1.0.0] - 2026-08-05

### Added
- Initial public release: Windows TUI to toggle native ↔ stretch for FPS games
- `vstretch --auto` quiet toggle for hotkeys
- Popular stretch presets and first-run config under `%APPDATA%\vstretch\config.toml`

[2.0.0]: https://github.com/blocksdevpro/vstretch/compare/v1.4.1...develop
[1.4.1]: https://github.com/blocksdevpro/vstretch/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/blocksdevpro/vstretch/compare/v1.3.3...v1.4.0
[1.3.3]: https://github.com/blocksdevpro/vstretch/compare/v1.3.2...v1.3.3
[1.3.2]: https://github.com/blocksdevpro/vstretch/compare/v1.3.1...v1.3.2
[1.3.1]: https://github.com/blocksdevpro/vstretch/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/blocksdevpro/vstretch/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/blocksdevpro/vstretch/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/blocksdevpro/vstretch/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/blocksdevpro/vstretch/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/blocksdevpro/vstretch/releases/tag/v1.0.0
