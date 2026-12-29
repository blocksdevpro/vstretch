import type { ReactNode } from "react";
import s from "./fold.module.css";

/** A line that opens. The browser's own, so it works without a script and find-in-page opens it. */
export function Fold({ title, id, children }: { title: string; id?: string; children: ReactNode }) {
  return (
    <details id={id} className={s.fold}>
      <summary><span>{title}</span><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.5v11M2.5 8h11" /></svg></summary>
      <div className={s.body}>{children}</div>
    </details>
  );
}
