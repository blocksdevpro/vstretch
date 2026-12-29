import type { CSSProperties } from "react";
import { GROUPS, label, percentWider, stretchOf } from "@/lib/display";
import section from "@/components/section.module.css";
import s from "./sizes.module.css";

const COLUMNS = [
  { name: "Native", looks: "Normal width", stretch: 1, sizes: "Your desktop" },
  ...[...GROUPS].sort((a, b) => stretchOf(a.sizes[0]!) - stretchOf(b.sizes[0]!)).map(({ name, sizes }) => ({
    name,
    looks: `Looks ${percentWider(sizes[0]!)}% wider`,
    stretch: stretchOf(sizes[0]!),
    sizes: sizes.slice(0, 3).map(label).join(", "),
  })),
];

export function Sizes() {
  return (
    <section id="sizes" aria-labelledby="sizes-title" className={section.section}>
      <div className={section.inner}>
        <div className={section.rise}>
          <h2 id="sizes-title" className={section.title}>As wide as you like.</h2>
          <p className={section.lead}>Everything looks wider. You don’t see more, and hitboxes stay the same.</p>
        </div>
        <ul className={s.sizes}>
          {COLUMNS.map(({ name, looks, stretch, sizes }) => (
            <li key={name} style={{ "--s": stretch.toFixed(4) } as CSSProperties} data-stretched={stretch > 1}>
              <div className={s.view} aria-hidden="true">
                <picture>
                  <source type="image/avif" media="(prefers-color-scheme: dark)" srcSet="/scene/close-dark-640.avif 640w, /scene/close-dark-1026.avif 1026w" sizes="(max-width: 899px) 52vw, 27vw" />
                  <source type="image/avif" srcSet="/scene/close-light-640.avif 640w, /scene/close-light-1026.avif 1026w" sizes="(max-width: 899px) 52vw, 27vw" />
                  <img src="/scene/close-light-640.avif" width={1026} height={1370} alt="" loading="lazy" draggable={false} />
                </picture>
                <span className={s.wider} /><span className={s.normal} />
              </div>
              <h3>{name}</h3>
              <p>{looks}</p>
              <small>{sizes}</small>
            </li>
          ))}
        </ul>
        <p className={s.note}>On a 16:9 monitor. You can add your own sizes too.</p>
      </div>
    </section>
  );
}
