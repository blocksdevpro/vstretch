"use client";

import { useEffect, useRef, useState } from "react";
import { JumpLink } from "@/components/jump-link";
import s from "./versions.module.css";

/** Jumps between releases, and shows which one is being read. */
export function Versions({ versions }: { versions: string[] }) {
  const [current, setCurrent] = useState(versions[0]);
  const list = useRef<HTMLOListElement>(null);

  // The last release that started above a line in the upper part of the window. At the very end, the last of all.
  useEffect(() => {
    const look = () => {
      const { scrollHeight } = document.documentElement;
      const atEnd = window.innerHeight + window.scrollY >= scrollHeight - 2;
      const started = versions.filter((version) => document.getElementById(`v${version}`)!.getBoundingClientRect().top <= window.innerHeight * 0.28);
      setCurrent((atEnd ? versions : started).at(-1) ?? versions[0]);
    };
    look();
    window.addEventListener("scroll", look, { passive: true });
    return () => window.removeEventListener("scroll", look);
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
