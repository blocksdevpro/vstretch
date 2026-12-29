import s from "./tray-icon.module.css";

/** The icon beside the clock: a narrow v, wide and orange while the screen is stretched. Never next to the name. */
export function TrayIcon({ stretched }: { stretched: boolean }) {
  return <svg className={s.icon} data-stretched={stretched} viewBox="0 0 256 160" aria-hidden="true"><path d="M0 0H57.249L128 108.848L198.751 0H256L152 160H104Z" /></svg>;
}
