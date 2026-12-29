# vstretch

**Stretched for the game. Native for everything else.**

vstretch is a small Windows app for people who play VALORANT and Counter-Strike 2 on a stretched resolution. When the game opens, it switches your screen to the size you picked. When the game closes, your normal resolution comes back.

![The vstretch settings window](assets/screenshot.png)

- **Automatic.** Works by itself for VALORANT and Counter-Strike 2.
- **One hotkey.** `Ctrl+Alt+S` stretches or goes native, even inside a game.
- **Only sizes that work.** It lists what your monitor really offers, and says how much wider each one looks.
- **Out of the way.** It waits in the tray. The settings window exists only while you have it open.

Free and open source. No account, no ads.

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

**My size isn't in the list.** Your monitor doesn't offer it. You can still add it to your graphics card's driver:

- NVIDIA: open the list at the end of the **Presets** page and press **Add**, or type the size under **Custom…**. vstretch shows it for up to 15 seconds and asks if you want to keep it. Without an answer it goes back. Your monitor keeps getting its normal signal, and the graphics card does the stretching. **Remove** takes the size out again. vstretch never touches sizes you added in NVIDIA Control Panel yourself.
- AMD and Intel: add it as a custom resolution in AMD Software or Intel Graphics Software, and it shows up in vstretch. Intel may refuse this for a laptop's built-in screen. Then use a size from the list.

vstretch only adds a size when you press **Add**, and never while a supported game is open. Added sizes stay in the driver when you uninstall vstretch, so press **Remove** first if you don't want them.

**There are black bars.** vstretch asks Windows to fill the screen, but the graphics driver or the game can overrule it. When the driver does, vstretch says **Can’t fill the screen**.

- NVIDIA: in NVIDIA Control Panel, open **Adjust desktop size and position** and choose **Full-screen**.
- AMD: in AMD Software, open **Gaming → Display**, turn on **GPU Scaling**, and set **Scaling Mode** to **Full Panel**.
- Intel: in Intel Graphics Software, set the display's scaling to **Stretched**.
- In the game, choose fullscreen and the same resolution as your preset.
- In VALORANT, also set **Aspect Ratio Method** to **Fill**. **Letterbox** adds black bars.

**The hotkey does nothing.** Another app may use the same keys. The **Hotkeys** page says so. Choose other keys there.

**It goes back to the wrong resolution.** Set your native resolution by hand on the **Display** page.

**My animated wallpaper looks broken while stretched.** Wallpaper Engine can show black lines or freeze when the resolution changes. Going native fixes it. We don't have a full fix yet.

**It says VCRUNTIME140.dll was not found.** That is version 1.3.2 or older. Install again with the command above.

Something else? Press **Copy details** on the **General** page and paste the result into a [new issue](https://github.com/blocksdevpro/vstretch/issues). It contains your graphics card and display modes, never your Windows user name.

## Is it safe with anti-cheat?

vstretch changes the Windows display resolution, and looks at which programs are running to see when a game opens. It doesn't read or write game memory, inject anything, or touch game files. We can't promise what an anti-cheat decides, and vstretch isn't approved by or connected to Riot Games or Valve.

## Updates

vstretch looks for a new version on GitHub now and then. When there is one, you can install it from the **General** page or the tray menu. It checks the download's SHA-256 checksum, replaces itself, and restarts. Nothing is installed until you say so.

Coming from 1.x? Your settings stay. The terminal interface and all commands, such as `vstretch --auto`, are gone. The window and the hotkey do all of that now.

## Privacy

Your settings stay on your PC, in `%APPDATA%\vstretch\config.toml`.

vstretch contacts GitHub (`api.github.com`) to see if there is a new version, and downloads it from `github.com` when you say so.

It also shares **anonymous usage data**, which shows what works on which hardware and what to fix first. To stop it, turn off **Share anonymous usage** on the **General** page. That also deletes what was collected on your PC, and the ID.

| When | What is sent |
| --- | --- |
| Always, with everything below | A random ID made on your PC, the time, the vstretch and Windows versions, the country and language set in Windows, your graphics card's brand, and your native size and refresh rate |
| vstretch is installed, updated, or running that day | The version before, whether each setting is on or off, your stretch size and rate, and whether the hotkey is the default one |
| The screen stretches or goes native | The size and rate, what caused it, for which of the two games, how long switching took, and how long it stayed stretched |
| VALORANT or Counter-Strike 2 opens or closes | Which of the two, for how long, and whether the screen was stretched |
| You open the window or change a setting | Which setting, and its new value. A hotkey is only sent as "default" or "custom" |
| Something goes wrong | Which message you saw, such as "Can't use 1440 × 1080", the version that couldn't be installed, or the place in the source code where vstretch crashed and how long it had been running |

It never sends your name, your Windows or game account, file names, other apps, the keys of your hotkey, or the text of errors. The data goes to [PostHog](https://posthog.com/privacy) in the US, without a profile of you. PostHog and GitHub see your IP address, like any website you visit, and vstretch asks PostHog not to look up where it is.

You can read what is waiting to be sent in `%APPDATA%\vstretch\usage.json`, and the code in [`crates/core/src/analytics`](crates/core/src/analytics). If you build vstretch yourself, it shares nothing, because the PostHog key isn't in this repository.

## Installer options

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

You need Windows, [Rust](https://rustup.rs), the Visual Studio C++ build tools and the Windows SDK (`fxc.exe` for GPUI shaders). `rust-toolchain.toml` picks the right Rust version by itself.

```powershell
git clone https://github.com/blocksdevpro/vstretch.git
cd vstretch
cargo build --release
```

The app is then at `target\release\vstretch.exe`. The first build takes a while.

The code has four parts: `crates/core` switches the display and watches for games, `crates/ui` has the buttons and other controls, `crates/settings` has the pages, and `src` puts them together with the tray icon.

- `cargo test --workspace` runs the tests. They don't change your screen.
- `cargo run -p vstretch-settings --example preview` opens the window with made-up data, so you can try changes without touching your own settings.

See the [changelog](CHANGELOG.md) for what changed in each version.

## License

[MIT](LICENSE). The app includes the GPUI framework, the Inter typeface and Lucide icons. See [THIRD-PARTY.md](THIRD-PARTY.md).
