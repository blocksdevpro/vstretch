"use client";

import { useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { label, verdict, type Size } from "@/lib/display";
import { repository } from "@/lib/site";
import type { Vstretch } from "@/components/stage/use-vstretch";
import { Button, cx } from "./controls";
import s from "./app-window.module.css";

/** Esc and a click beside it dismiss it. The focus goes to what asks for it, or to the dialog, and Tab keeps it inside. */
function Dialog({ title, wide, onDismiss, onSubmit, children }: { title: string; wide?: boolean; onDismiss: () => void; onSubmit: () => void; children: ReactNode }) {
  const id = useId();
  const dialog = useRef<HTMLFormElement>(null);

  useEffect(() => {
    const first = dialog.current?.querySelector<HTMLElement>("[data-first]") ?? dialog.current;
    first?.focus({ preventScroll: true });
    if (first instanceof HTMLInputElement) first.select();
  }, []);

  /** From the last stop to the first one, and back. */
  const goRound = (event: KeyboardEvent) => {
    const stops = [...dialog.current!.querySelectorAll<HTMLElement>("input, button:enabled, a, [tabindex='0']")];
    const now = document.activeElement as HTMLElement;
    const next = event.shiftKey ? (now === stops[0] || !stops.includes(now)) && stops.at(-1) : now === stops.at(-1) && stops[0];
    if (!next) return;
    event.preventDefault();
    next.focus();
  };

  return (
    <div className={s.scrim} onPointerDown={(event) => event.target === event.currentTarget && onDismiss()}>
      <form
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        tabIndex={-1}
        className={cx(s.dialog, wide && s.wide)}
        onKeyDown={(event) => {
          if (event.key === "Tab") return goRound(event);
          if (event.key !== "Escape") return;
          event.stopPropagation();
          onDismiss();
        }}
        onSubmit={(event: FormEvent) => {
          event.preventDefault();
          onSubmit();
        }}
      >
        <h3 id={id}>{title}</h3>
        {children}
      </form>
    </div>
  );
}

export function CustomDialog({ app, onUse, onClose }: { app: Vstretch; onUse: (size: Size, add?: boolean) => void; onClose: () => void }) {
  const [width, setWidth] = useState(String(app.custom?.[0] ?? 1280));
  const [height, setHeight] = useState(String(app.custom?.[1] ?? 768));
  const { size, text, add } = verdict(Number(width), Number(height), app);
  const digits = (value: string) => value.replace(/\D/g, "").slice(0, 4);
  return (
    <Dialog title="Custom resolution" onDismiss={onClose} onSubmit={() => size && onUse(size, add)}>
      <div className={s.fields}>
        <input data-first aria-label="Width" inputMode="numeric" value={width} onChange={(event) => setWidth(digits(event.target.value))} />
        <span aria-hidden="true">×</span>
        <input aria-label="Height" inputMode="numeric" value={height} onChange={(event) => setHeight(digits(event.target.value))} />
      </div>
      <p role="status">{text}</p>
      <div className={s.actions}>
        <Button onClick={onClose}>Cancel</Button>
        <Button type="submit" primary disabled={!size}>{add ? "Add" : "Use"}</Button>
      </div>
    </Dialog>
  );
}

/** Asks whether a new size looks right, while it is on screen. No answer is a no. */
export function KeepDialog({ size, onAnswer }: { size: Size; onAnswer: (keep: boolean) => void }) {
  const [left, setLeft] = useState(15);
  const answer = useRef(onAnswer);
  answer.current = onAnswer;

  useEffect(() => {
    if (left === 0) return answer.current(false);
    const timer = window.setTimeout(() => setLeft(left - 1), 1000);
    return () => window.clearTimeout(timer);
  }, [left]);

  return (
    <Dialog title={`Keep ${label(size)}?`} onDismiss={() => onAnswer(false)} onSubmit={() => onAnswer(true)}>
      <p>Keep it if the picture fills your screen. It goes back in {left} second{left !== 1 && "s"}.</p>
      <div className={s.actions}>
        <Button onClick={() => onAnswer(false)}>Go back</Button>
        <Button type="submit" primary>Keep</Button>
      </div>
    </Dialog>
  );
}

const OTHERS = [
  "GPUI (2022-2025 Zed Industries, Inc.): Apache License 2.0",
  "Inter 4.001 (2016 The Inter Project Authors): SIL Open Font License 1.1",
  "Lucide Icons (2026 Lucide Icons and Contributors) and Feather icons (2013-present Cole Bemis): ISC and MIT licenses",
  "NVIDIA NVAPI header definitions (NVIDIA Corporation): MIT license",
  "option-ext: Mozilla Public License 2.0",
];

export function LicensesDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog title="Licenses" wide onDismiss={onClose} onSubmit={onClose}>
      <div data-first className={s.licenses} role="region" aria-label="Licenses" tabIndex={0}>
        <p>vstretch is under the MIT license. vstretch.exe also contains work by other people under their own licenses:</p>
        <ul>{OTHERS.map((other) => <li key={other}>{other}</li>)}</ul>
        <p>The app shows the full texts here. They are also in <a href={repository}>the source</a>.</p>
      </div>
      <div className={s.actions}><Button type="submit" primary>Close</Button></div>
    </Dialog>
  );
}
