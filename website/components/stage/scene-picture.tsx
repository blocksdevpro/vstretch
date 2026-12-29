// Every version is as tall as the stage, and the sides are cropped. Where the
// opponent stands in them is in stage.module.css, in parts of the height.
// Rendered for vstretch in Blender.
const VERSIONS = [
  { name: "tall", media: ["(max-aspect-ratio: 7/10)"], widths: [1080, 1560], ratio: 0.75 },
  { name: "mid", media: ["(max-aspect-ratio: 5/4)", "(max-width: 799px)"], widths: [1300, 2600], ratio: 1.25 },
  { name: "wide", media: [""], widths: [2960, 3840], ratio: 2.96 },
];

/** `later` is for the pictures further down: the browser fetches them when they come close, mostly from its cache. */
export function ScenePicture({ later = false }: { later?: boolean }) {
  return (
    <picture>
      {VERSIONS.flatMap(({ name, media, widths, ratio }) => ["dark", "light"].map((mode) => (
        <source
          key={name + mode}
          type="image/avif"
          media={media.map((when) => [mode === "dark" && "(prefers-color-scheme: dark)", when].filter(Boolean).join(" and ")).join(", ") || undefined}
          srcSet={widths.map((width) => `/scene/${name}-${mode}-${width}.avif ${width}w`).join(", ")}
          sizes={`max(${Math.round(ratio * 100)}vh, ${Math.round(ratio * 700)}px)`}
        />
      )))}
      <source media="(prefers-color-scheme: dark)" srcSet="/scene/wide-dark.webp" />
      <img src="/scene/wide-light.webp" width={2560} height={864} alt="" fetchPriority={later ? undefined : "high"} loading={later ? "lazy" : undefined} draggable={false} />
    </picture>
  );
}
