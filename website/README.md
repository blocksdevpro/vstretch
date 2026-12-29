# vstretch website

The site at [vstretch.blocksdev.pro](https://vstretch.blocksdev.pro): a Next.js static export with plain CSS modules. No UI library and no CSS framework.

`main` deploys to production through Vercel. The site describes vstretch 2.0, so it belongs on `main` together with the 2.0 release, not before.

## Develop

Run these in `website`:

```powershell
bun install
bun run dev        # http://127.0.0.1:4173
```

## Build and check

```powershell
bun run typecheck
bun run build      # writes out/
bun run check      # tests out/
```

`scripts/check-site.mjs` tests the export: headings, ids, links, pictures, titles, canonical addresses, that the installers match the repository's, that the download, version and checksum belong to one release, the wording about signing and anti-cheat, the length of the first page, and the contrast of the theme in light and dark. Layout, motion and keyboard still need a real browser.

## What comes from where

- **Version, size, checksum, download address:** GitHub's latest stable release, read at build time by `lib/release.ts`. Publish a release first, then build or rebuild production, or the site shows and offers the one before. Without GitHub the pages link to the latest release and show no numbers.
- **Download count:** from the build, then refreshed once per visit in the browser.
- **Changelog:** the root `CHANGELOG.md`. An entry without a date isn't out yet and is left out.
- **`/install.ps1`, `/install.sh`:** copied from the repository root before each build.
- **`/privacy.html`:** the old address, redirected to `/privacy` in `vercel.json`.
- **Analytics:** Vercel Web Analytics. The privacy page describes what it stores, so change both together. What the app itself shares is listed there too, the same as in the root `README.md`.

## Structure

- `app/`: one folder per page, the theme (`globals.css`), icons, sitemap and robots.
- `components/stage/`: the first screen. The picture, the opponent and the switch are placed in parts of the picture's height; the numbers are explained in `stage.module.css`.
- `components/app-window/`: a working copy of the 2.0 settings window, at the app's own sizes. Used on the first screen and in its own section.
- `components/vstretch-provider.tsx`: what the demos share: the chosen size, the switch and the hotkey.
- `components/sections/`: the rest of the first page.
- `components/page.tsx`, `setup.tsx`: the frame of the other pages, and everything about getting vstretch.
- `lib/`: addresses, release data, changelog, presets.
- `scripts/scene/`: how the pictures are made. `scripts/share/share.html`: the picture for shared links, saved as `public/share.jpg`.

## Rules

- The theme is Stone and orange, the app's own colors (`crates/ui/src/theme.rs`). Orange means "stretched" and nothing else; the crosshair is the one exception. The site follows the system's light or dark mode.
- Inter 400, 500 and 600. The name is the drawn wordmark, never with the v icon next to it.
- Scrolling is the browser's own. Things that move with it use CSS scroll timelines, so a browser without them, or a visitor who wants less motion, simply sees the finished page.
- No game art, maps, characters or logos. No promises about FPS, aim, bans or anti-cheat.
