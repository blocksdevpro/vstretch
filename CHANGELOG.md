# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/blocksdevpro/vstretch/compare/v1.3.3...develop
[1.3.3]: https://github.com/blocksdevpro/vstretch/compare/v1.3.2...v1.3.3
[1.3.2]: https://github.com/blocksdevpro/vstretch/compare/v1.3.1...v1.3.2
[1.3.1]: https://github.com/blocksdevpro/vstretch/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/blocksdevpro/vstretch/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/blocksdevpro/vstretch/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/blocksdevpro/vstretch/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/blocksdevpro/vstretch/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/blocksdevpro/vstretch/releases/tag/v1.0.0
