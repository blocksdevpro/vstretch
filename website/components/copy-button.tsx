"use client";

import { useEffect, useState } from "react";
import s from "./copy-button.module.css";

/** Copies `text`, and says so on the button. Where the browser refuses, it selects the text in `from` instead. */
export function CopyButton({ text, name, from }: { text: string; name: string; from: string }) {
  const [state, setState] = useState<"idle" | "copied" | "selected">("idle");

  useEffect(() => {
    if (state === "idle") return;
    const timer = window.setTimeout(() => setState("idle"), state === "copied" ? 2000 : 5000);
    return () => window.clearTimeout(timer);
  }, [state]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setState("copied");
    } catch {
      const source = document.getElementById(from);
      if (source) getSelection()?.selectAllChildren(source);
      setState("selected");
    }
  }

  const says = { idle: "Copy", copied: "Copied", selected: "Press Ctrl+C" }[state];
  return (
    <button type="button" className={s.copy} aria-label={state === "idle" ? `Copy ${name}` : undefined} onClick={copy}>
      <svg viewBox="0 0 16 16" aria-hidden="true">{state === "copied" ? <path d="m3.5 8.5 3 3 6-7" /> : <><rect x="5.5" y="5.5" width="8" height="8" rx="1.5" /><path d="M10.5 5.5V4A1.5 1.5 0 0 0 9 2.5H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5h1.5" /></>}</svg>
      <span aria-live="polite">{says}</span>
    </button>
  );
}
