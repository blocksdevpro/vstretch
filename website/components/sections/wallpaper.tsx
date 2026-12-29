/** The pretend desktop's background, rendered for this site: scripts/scene/wallpaper.py. */
export function Wallpaper() {
  const sizes = "(max-width: 899px) 100vw, 62vw";
  return (
    <picture>
      <source type="image/avif" media="(prefers-color-scheme: dark)" srcSet="/scene/wall-dark-800.avif 800w, /scene/wall-dark-1600.avif 1600w" sizes={sizes} />
      <img src="/scene/wall-light-800.avif" srcSet="/scene/wall-light-800.avif 800w, /scene/wall-light-1600.avif 1600w" sizes={sizes} width={1600} height={900} alt="" loading="lazy" draggable={false} />
    </picture>
  );
}
