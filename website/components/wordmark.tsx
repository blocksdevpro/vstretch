import s from "./wordmark.module.css";

// Each letter with a nudge of under a third of a pixel, so that at x = 18 every
// upright starts on a whole pixel. That is what keeps the edges clean.
const LETTERS: [string, number][] = [
  ["M0 20.2H15.61L43.2 60.12L70.79 20.2H86.4L49.08 74.2H37.32Z", 0],
  ["M136.38 37.91H124.56C123.41 32.46 118.86 28.98 112.83 28.98C109.26 28.98 100.82 30.1 100.82 35.05C100.82 44.68 138.07 38.34 138.07 58.81C138.06 71.05 122.81 75.3 112.72 75.3C100.9 75.3 89.79 68.49 88.1 56.81H99.96C101.39 62.35 106.64 65.42 112.72 65.42C116.57 65.42 126.37 64.22 126.37 58.81C126.37 49.84 89.12 56.01 89.12 35.05C89.12 23.42 103.08 19.1 112.83 19.1C124.63 19.1 134.94 26.34 136.38 37.91Z", 0],
  ["M150.76 5.2H162.76V20.2H174.8V30.52H162.76V57.68C162.76 61.15 165.49 63.88 168.96 63.88H174.59V74.2H168.96C158.4 74.2 150.76 66.67 150.76 57.08V30.52H142.19V20.2H150.76Z", 0.44],
  ["M181.88 74.2V20.2H193.52V28C197.68 22.5 203.76 20.2 211.74 20.2H214.02V30.52H212.5C200.96 30.52 193.88 37.71 193.88 46.86V74.2Z", -0.68],
  ["M270.72 47.2V52.04H228.64C230.34 59.72 236.08 64.98 243.42 64.98C247.91 64.98 251.8 63.01 254.54 59.73H268.11C263.83 69.16 254.68 75.3 243.42 75.3C227.72 75.3 216.12 63.36 216.12 47.2C216.12 31.04 227.72 19.1 243.42 19.1C259.12 19.1 270.72 31.04 270.72 47.2ZM228.55 42.76H258.29C256.7 34.86 250.89 29.42 243.42 29.42C235.96 29.42 230.14 34.86 228.55 42.76Z", 0],
  ["M282.99 5.2H294.99V20.2H307.03V30.52H294.99V57.68C294.99 61.15 297.72 63.88 301.19 63.88H306.82V74.2H301.19C290.63 74.2 282.99 66.67 282.99 57.08V30.52H274.42V20.2H282.99Z", 0.21],
  ["M360.45 38.29H347.98C345.76 32.88 341.5 29.42 336.33 29.42C328.68 29.42 323.03 36.98 323.03 47.2C323.03 57.42 328.68 64.98 336.33 64.98C341.33 64.98 345.48 61.75 347.75 56.65H360.3C357 67.8 347.85 75.3 336.33 75.3C321.78 75.3 311.03 63.36 311.03 47.2C311.03 31.04 321.78 19.1 336.33 19.1C348.04 19.1 357.29 26.84 360.45 38.29Z", 0],
  ["M368.05 74.2V-.8H380.05V28.6C383.71 22.6 389.2 19.1 398.35 19.1C409.24 19.1 416.05 28.71 416.05 40.7V74.2H404.05V41.1C404.05 35.13 398.62 30.72 391.26 30.72C384.47 30.72 380.05 37.01 380.05 45.52V74.2Z", -0.85],
];
/** From the drawing: where the small letters begin, how tall they are, the middle of the v, and the full width. */
const TOP = 20.2, TALL = 54, MIDDLE = 43.2, WIDE = 416.65;

/**
 * The drawn name. Its wide v is the logo, so no icon ever sits beside it.
 * `x` is the height of the small letters in whole pixels. The drawing is laid
 * on the pixel grid from there: both ends of the letters and the middle of the v.
 */
export function Wordmark({ x, className }: { x: number; className?: string }) {
  const unit = TALL / x;
  const above = Math.ceil(TOP / unit), before = Math.ceil(MIDDLE / unit) - MIDDLE / unit;
  const width = Math.ceil(WIDE / unit + before), height = above + x + 1;
  const box = [-before * unit, TOP - above * unit, width * unit, height * unit].map((n) => Number(n.toFixed(3)));
  return (
    <svg className={className} width={width} height={height} viewBox={box.join(" ")} fill="currentColor" shapeRendering="geometricPrecision" aria-hidden="true">
      {[-0.9, 0.9].map((dx) => <path key={dx} className={s.fringe} d={LETTERS[0]![0]} transform={`translate(${dx})`} />)}
      {LETTERS.map(([d, dx], i) => <path key={i} d={d} transform={dx ? `translate(${dx})` : undefined} />)}
    </svg>
  );
}
