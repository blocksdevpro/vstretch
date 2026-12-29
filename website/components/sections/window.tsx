"use client";

import { useRef, useState } from "react";
import { AppWindow, titleOf, type PageName } from "@/components/app-window/app-window";
import { useApp } from "@/components/vstretch-provider";
import { TrayIcon } from "@/components/tray-icon";
import button from "@/components/button.module.css";
import section from "@/components/section.module.css";
import s from "./window.module.css";

const ABOUT: Record<PageName, string> = {
  presets: "The sizes your monitor offers, and how much wider they look.",
  display: "Automatic is right for most people. If it isn’t for you, set the resolution and refresh rate yourself.",
  games: "Stretch when a game opens. If you like, go native on Alt+Tab too.",
  hotkeys: "One hotkey, even inside a game. Click the keys to choose others.",
  general: "Start with Windows, look for updates, and copy the details for a bug report.",
};

export function Window() {
  const app = useApp();
  const [page, setPage] = useState<PageName>("presets");
  const [open, setOpen] = useState(true);
  const [asking, setAsking] = useState(false);
  const reopen = useRef<HTMLButtonElement>(null);

  const close = () => {
    setAsking(false);
    setOpen(false);
    // The buttons that had the focus are gone.
    requestAnimationFrame(() => reopen.current?.focus({ preventScroll: true }));
  };

  return (
    <section id="window" aria-labelledby="window-title" className={section.section}>
      <div className={`${section.inner} ${s.columns}`}>
        <div className={section.rise}>
          <h2 id="window-title" className={section.title}>One small window.</h2>
          <p className={section.lead}>Click around, this one works.</p>
          <p className={s.about} aria-live="polite"><b>{titleOf(page)}</b><span key={page}>{ABOUT[page]}</span></p>
        </div>
        <div className={`${s.place} ${section.rise}`}>
          <div className={s.window} data-open={open} inert={!open}>
            <AppWindow id="settings" alone app={app} open={open} asking={asking} onAsk={setAsking} onClose={close} onPage={setPage} />
          </div>
          <div className={s.closed} data-open={!open} inert={open}>
            <TrayIcon stretched={app.stretched} />
            <p>Closed. It keeps running in the tray.</p>
            <button ref={reopen} type="button" className={`${button.button} ${button.quiet}`} onClick={() => setOpen(true)}>Open it again</button>
          </div>
        </div>
      </div>
    </section>
  );
}
