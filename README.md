# vstretch

**Stretched for the game. Native for everything else.**

vstretch is a small Windows app for people who play VALORANT and Counter-Strike 2 on a stretched resolution. When the game opens, it switches your screen to the size you picked. When the game closes, your normal resolution comes back.

![The vstretch settings window](assets/screenshot.png)

- **Automatic.** Works by itself for VALORANT and Counter-Strike 2.
- **One hotkey.** `Ctrl+Alt+S` stretches or goes native, even inside a game.
- **Only sizes that work.** It lists what your monitor really offers, and says how much wider each one looks.
- **Out of the way.** It waits in the tray. The settings window exists only while you have it open.

Free and open source. No account, no ads, no tracking.

## Install

You need 64-bit Windows 10 or 11. You don't need admin rights.

Open PowerShell and run:

```powershell
irm https://vstretch.blocksdev.pro/install.ps1 | iex
```

This downloads the latest release from GitHub, checks its SHA-256 checksum, puts it in `%LOCALAPPDATA%\vstretch\bin`, and adds a desktop and a Start menu shortcut. Then it opens vstretch. Run it again whenever you want to update or repair the installation. Your settings stay.

In Git Bash, use this instead:

```sh
curl -fsSL https://vstretch.blocksdev.pro/install.sh | sh
```

You can also [download `vstretch.exe`](https://vstretch.blocksdev.pro/download), put it in a folder where it can stay, and open it. It needs nothing else. Windows may ask you to confirm, because the file isn't signed yet.

## Use

1. Open vstretch and pick a size on the **Presets** page.
2. Set the same resolution in your game's video settings.
3. Play. vstretch stretches the screen when the game opens and goes native when it closes.

To switch by hand, use the hotkey, the **Stretch** switch in the window, or the tray icon.

The tray icon is a small **v** beside the clock. It turns wide and orange while your screen is stretched. Left-click it to open the window. Right-click it to stretch or go native, open Settings, or quit. Closing the window leaves vstretch running in the tray.

| Page | What you can set there |
| --- | --- |
| **Presets** | The size to stretch to, or a custom one |
| **Display** | Your native resolution and the refresh rates. Automatic is right for most people |
| **Games** | Whether to stretch when a game opens, and whether to go native on Alt+Tab |
| **Hotkeys** | The hotkey. Click the keys to change them |
| **General** | Start with Windows, updates, and details for a bug report |

Good to know:

- Alt+Tab keeps the screen stretched, unless you turn on **Go native on Alt+Tab**.
- If you switch by hand during a game, vstretch leaves your choice alone until that game closes.
- vstretch starts with Windows and waits in the tray. You can turn that off on the **General** page.
- Quitting vstretch goes native. So does restarting your PC: the stretched size is never saved as your Windows resolution.
- If vstretch is interrupted while your screen is stretched, it puts your resolution back the next time it starts.
- If your PC sleeps while stretched, vstretch stretches again after it wakes.

## If something is wrong

**I can't find vstretch.** Its icon may be behind the arrow beside the clock. Or open vstretch from Start again. If it is already running, its window opens.

**My size isn't in the list.** Your monitor doesn't offer it. Look at the end of the **Presets** page. Add the size as a custom resolution in NVIDIA Control Panel, AMD Software or Intel Graphics Software, and it shows up in vstretch.

**There are black bars.** vstretch asks Windows to fill the screen, but the graphics driver or the game can overrule it. When the driver does, vstretch says **Can’t fill the screen**.

- NVIDIA: in NVIDIA Control Panel, open **Adjust desktop size and position** and choose **Full-screen**.
- AMD: in AMD Software, open **Gaming → Display**, turn on **GPU Scaling**, and set **Scaling Mode** to **Full Panel**.
- Intel: in Intel Graphics Software, set the display's scaling to **Stretched**.
- In the game, choose fullscreen and the same resolution as your preset.

**The hotkey does nothing.** Another app may use the same keys. The **Hotkeys** page says so. Choose other keys there.

**It goes back to the wrong resolution.** Set your native resolution by hand on the **Display** page.

**My animated wallpaper looks broken while stretched.** Wallpaper Engine can show black lines or freeze when the resolution changes. Going native fixes it. We don't have a full fix yet.

**It says VCRUNTIME140.dll was not found.** That is version 1.3.2 or older. Install again with the command above.

Something else? Press **Copy details** on the **General** page and paste the result into a [new issue](https://github.com/blocksdevpro/vstretch/issues). It contains your graphics card and display modes, never your Windows user name.

## Is it safe with anti-cheat?

vstretch changes the Windows display resolution, and looks at which programs are running to see when a game opens. It doesn't read or write game memory, inject anything, or touch game files. We can't promise what an anti-cheat decides, and vstretch isn't approved by or connected to Riot Games or Valve.

## Updates

vstretch looks for a new version on GitHub now and then. When there is one, you can install it from the **General** page or the tray menu. It checks the download's SHA-256 checksum, replaces itself, and restarts. Nothing is installed until you say so.

Coming from 1.x? Your settings stay. The terminal interface and the update commands are gone, because the window does all of that now.

## Privacy

Your settings stay on your PC, in `%APPDATA%\vstretch\config.toml`. vstretch only contacts GitHub: `api.github.com` to see if there is a new version, and `github.com` to download it when you say so. It sends its own version number and nothing about you or your PC. GitHub sees your IP address, like any website you visit.

## For scripts and other hotkey apps

Opening `vstretch` without anything after it opens the window. These also work:

| Command | What it does |
| --- | --- |
| `vstretch --auto` or `-a` | Switches once between stretched and native, then exits. For AutoHotkey or PowerToys |
| `vstretch --background` | Starts in the tray without opening the window |
| `vstretch --diagnose` | Prints graphics card and display details. Changes nothing |
| `vstretch --version`, `--help` | Prints the version, or this list |

To install somewhere else, or without shortcuts, download the installer and run it with options:

```powershell
Invoke-WebRequest https://vstretch.blocksdev.pro/install.ps1 -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -InstallDir C:\Tools\vstretch -NoPath
```

| Option | What it does |
| --- | --- |
| `-InstallDir <folder>` | Installs to this folder |
| `-NoPath` | Doesn't add vstretch to your `PATH` |
| `-NoDesktopShortcut` | Only adds the Start menu shortcut |
| `-NoShortcut` | Adds no shortcuts |
| `-NoLaunch` | Doesn't open vstretch after a first installation |
| `-NoProgress` | Prints plain lines, for logs |

## Build from source

You need Windows, [Rust](https://rustup.rs) and the Visual Studio C++ build tools. `rust-toolchain.toml` picks the right Rust version by itself.

```powershell
git clone https://github.com/blocksdevpro/vstretch.git
cd vstretch
cargo build --release
```

The app is then at `target\release\vstretch.exe`. The first build takes a while.

[FUNCTIONS.md](FUNCTIONS.md) explains how the code is laid out, how to run the tests, and how to try changes without touching your own settings. See the [changelog](CHANGELOG.md) for what changed in each version.

## License

[MIT](LICENSE). The app includes the GPUI framework, the Inter typeface and Lucide icons. See [THIRD-PARTY.md](THIRD-PARTY.md).
