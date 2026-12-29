"use client";

import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Toggle } from "@/components/toggle";
import { Icon } from "./icons";
import s from "./app-window.module.css";

export const cx = (...names: (string | false | null | undefined)[]) => names.filter(Boolean).join(" ");

export function PageTitle({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return <div className={s.title}><h3>{children}</h3>{action}</div>;
}

export function SectionLabel({ children, first }: { children: ReactNode; first?: boolean }) {
  return <p className={cx(s.label, first && s.first)}>{children}</p>;
}

export function Row({ title, detail, children, dimmed }: { title: string; detail?: string; children?: ReactNode; dimmed?: boolean }) {
  return (
    <div className={cx(s.row, detail && s.two)}>
      <span className={s.names}>{title}{detail && <small>{detail}</small>}</span>
      {children && <span className={cx(s.trail, dimmed && s.dimmed)} inert={dimmed}>{children}</span>}
    </div>
  );
}

export function Switch({ name, on, onChange, disabled }: { name: string; on: boolean; onChange: (on: boolean) => void; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={on} aria-label={name} disabled={disabled} className={s.switch} onClick={() => onChange(!on)}><Toggle on={on} /></button>;
}

export function Button({ primary, listening, className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { primary?: boolean; listening?: boolean }) {
  return <button type="button" className={cx(s.button, primary && s.primary, listening && s.listening, className)} {...rest} />;
}

/** A word in a row that does something. */
export function Link(props: ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" className={s.link} {...props} />;
}

/** The browser's own select, so keys, touch and screen readers work as people expect. */
export function Select({ name, value, options, onChange }: { name: string; value: string; options: [value: string, text: string][]; onChange: (value: string) => void }) {
  return (
    <span className={s.select}>
      <select aria-label={name} value={value} onChange={(event) => onChange(event.target.value)}>
        {options.map(([key, text]) => <option key={key} value={key}>{text}</option>)}
      </select>
      <Icon name="down" />
    </span>
  );
}

/** Old words leave in 80 ms, new ones arrive in 140. Nothing slides. */
export function FadeText({ text }: { text: string }) {
  const [old, setOld] = useState<string | null>(null);
  const last = useRef(text);
  useEffect(() => {
    if (last.current === text) return;
    setOld(last.current);
    last.current = text;
    const gone = window.setTimeout(() => setOld(null), 90);
    return () => window.clearTimeout(gone);
  }, [text]);
  return (
    <span className={s.fade}>
      {old !== null && <span className={s.leaving} aria-hidden="true">{old}</span>}
      <span key={text} className={s.arriving}>{text}</span>
    </span>
  );
}
