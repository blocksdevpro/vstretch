"use client";

import { useEffect, useRef, useState } from "react";
import { JumpLink } from "@/components/jump-link";
import s from "./versions.module.css";

/** Jumps between releases, and shows which one is being read. */
export function Versions({ versions }: { versions: string[] }) {
  const [current, setCurrent] = useState(versions[0]);
  const list = useRef<HTMLOListElement>(null);

  // The release that crosses a line in the upper part of the window. At the very end, the last one.
  useEffect(() => {
    const watch = new IntersectionObserver((entries) => {
      for (const entry of entries) if (entry.isIntersecting) setCurrent(entry.target.id.slice(1));
    }, { rootMargin: "-28% 0px -72% 0px" });
    for (const version of versions) watch.observe(document.getElementById(`v${version}`)!);
    return () => watch.disconnect();
  }, [versions]);

  // On a phone the list is a row that scrolls sideways, so the current one is brought into sight.
  useEffect(() => {
    const row = list.current!;
    const link = row.querySelector<HTMLElement>('[aria-current="true"]');
    if (!link || row.scrollWidth <= row.clientWidth) return;
    row.scrollTo({ left: link.offsetLeft - (row.clientWidth - link.offsetWidth) / 2 });
  }, [current]);

  return (
    <nav aria-label="Versions" className={s.versions}>
      <ol ref={list}>
        {versions.map((version) => (
          <li key={version}><JumpLink href={`#v${version}`} aria-current={version === current ? "true" : undefined}>{version}</JumpLink></li>
        ))}
      </ol>
    </nav>
  );
}
