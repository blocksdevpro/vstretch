import s from "./toggle.module.css";

/** What every switch on the site looks like. Whoever uses it brings the button. */
export function Toggle({ on, signal, large }: { on: boolean; signal?: boolean; large?: boolean }) {
  return <span className={s.track} data-on={on} data-signal={signal} data-large={large}><i /></span>;
}
