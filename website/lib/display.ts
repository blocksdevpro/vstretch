// The monitor the demo plays on, and the sums the app does with it.
// Mirrors crates/core/src/config/presets.rs, crates/settings/src/presets.rs
// and the 2560 × 1440 fixture the app's own tests use.

export type Size = readonly [width: number, height: number];

export const PANEL: Size = [2560, 1440];
export const PANEL_RATE = 180;
const EVERY_RATE = [180, 144, 120, 100, 60];
const SOME_RATES = [180, 120, 60];

const OFFERED: Record<string, number[]> = {
  "2560x1440": EVERY_RATE, "1920x1440": SOME_RATES, "1920x1200": SOME_RATES, "1600x1200": SOME_RATES,
  "1920x1080": EVERY_RATE, "1680x1050": EVERY_RATE, "1600x1024": EVERY_RATE, "1600x900": EVERY_RATE,
  "1440x1080": EVERY_RATE, "1440x900": EVERY_RATE, "1366x768": EVERY_RATE, "1360x768": EVERY_RATE,
  "1280x1024": EVERY_RATE, "1280x960": EVERY_RATE, "1280x800": EVERY_RATE, "1280x768": EVERY_RATE,
  "1280x720": EVERY_RATE, "1152x864": EVERY_RATE, "1024x768": EVERY_RATE, "800x600": EVERY_RATE,
};

const BUILT_IN: Size[] = [
  [2304, 1440], [1920, 1440], [1800, 1440], [1920, 1200], [1600, 1200], [1728, 1080], [1620, 1080],
  [1568, 1080], [1440, 1080], [1350, 1080], [1280, 1080], [1080, 1080], [1680, 1050], [1400, 1050],
  [1280, 1024], [1280, 960], [1440, 900], [1152, 864], [1280, 800], [1024, 768], [800, 600],
];

export const id = ([w, h]: Size) => `${w}x${h}`;
export const label = ([w, h]: Size) => `${w}\u00a0×\u00a0${h}`;
export const same = (a: Size, b: Size) => a[0] === b[0] && a[1] === b[1];
/** A size that vstretch added has one rate, the monitor's own. */
export const rates = (size: Size) => OFFERED[id(size)] ?? [PANEL_RATE];
const has = (sizes: readonly Size[], size: Size) => sizes.some((other) => same(other, size));
const offers = (size: Size, added: readonly Size[]) => id(size) in OFFERED || has(added, size);
export const isBuiltIn = (size: Size) => has(BUILT_IN, size);

/** How much wider things get than on the native size: 1.3333 for 1920 × 1440 on a 16:9 screen. */
export const stretchOf = (size: Size, native: Size | null = null) => (native ?? PANEL)[0] / (native ?? PANEL)[1] / (size[0] / size[1]);
export const percentWider = (size: Size, native: Size | null = null) => Math.round((stretchOf(size, native) - 1) * 100);

// Drivers round sizes, so 1568 × 1080 still counts as 16:11.
const SHAPES: Size[] = [[1, 1], [5, 4], [4, 3], [16, 11], [3, 2], [16, 10], [5, 3], [16, 9]];
const divisor = (a: number, b: number): number => (b ? divisor(b, a % b) : a);
/** "4:3", or nothing for a shape that has no simple name. */
export function shape([w, h]: Size) {
  const known = SHAPES.find(([a, b]) => Math.abs(w / h / (a / b) - 1) <= 0.005);
  if (known) return known.join(":");
  const d = divisor(w, h);
  return Math.max(w, h) / d <= 50 ? `${w / d}:${h / d}` : "";
}
export const looks = (size: Size, native: Size | null) => (shape(size) ? `${shape(size)}, looks` : "Looks") + ` ${percentWider(size, native)}% wider`;

type Picked = { size: Size; custom: Size | null; native: Size | null; added: readonly Size[] };
type Group = { name: string; heading: string; sizes: Size[] };

/** What the Presets page lists: a size the person made comes first, then shape by shape. */
export function presetList({ size: inUse, custom, native, added }: Picked): { groups: Group[]; missing: Size[] } {
  const [width, height] = native ?? PANEL;
  const suits = (size: Size) => size[0] <= width && size[1] <= height && percentWider(size, native) >= 1;
  const listed = (size: Size) => same(size, inUse) || (suits(size) && offers(size, added));
  const own: Size[] = [];
  for (const size of [custom, ...added, inUse]) if (size && !isBuiltIn(size) && !has(own, size)) own.push(size);

  const groups: Group[] = [];
  const mine = own.filter(listed);
  if (mine.length) groups.push({ name: "Custom", heading: mine.length > 1 ? "Custom" : `Custom, looks ${percentWider(mine[0]!, native)}% wider`, sizes: mine });
  for (const name of new Set(["4:3", "5:4", "16:10", ...BUILT_IN.map(shape)])) {
    const sizes = BUILT_IN.filter((size) => shape(size) === name && listed(size));
    if (sizes.length) groups.push({ name, heading: looks(sizes[0]!, native), sizes });
  }
  return { groups, missing: [...own, ...BUILT_IN].filter((size) => suits(size) && !listed(size)) };
}
export const FIRST_SIZE: Size = [1920, 1440];
export const GROUPS = presetList({ size: FIRST_SIZE, custom: null, native: null, added: [] }).groups;
export const NATIVE_SIZES: Size[] = [[1920, 1080], [1600, 900], [1366, 768], [1360, 768]];

type Verdict = { text: string; size: Size | null; add?: boolean };
/** What the Custom resolution dialog says about the numbers typed so far. */
export function verdict(width: number, height: number, { native, added }: Pick<Picked, "native" | "added">): Verdict {
  const size: Size = [width, height];
  const most = native ?? PANEL;
  if (!width || !height || (!offers(size, added) && (width < 320 || height < 200))) return { text: "Type a width and a height.", size: null };
  if (width > most[0] || height > most[1]) return { text: `Must fit inside ${label(most)}.`, size: null };
  if (percentWider(size, native) < 1) return { text: "This wouldn’t look any wider than native.", size: null };
  if (!offers(size, added)) return { text: "Your monitor doesn’t offer this size, but vstretch can add it.", size, add: true };
  return { text: looks(size, native), size };
}
