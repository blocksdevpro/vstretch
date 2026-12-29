"use client";

import { useEffect, useId, useRef, useState } from "react";
import { Toggle } from "@/components/toggle";
import { Wordmark } from "@/components/wordmark";
import { isBuiltIn, type Size } from "@/lib/display";
import type { Vstretch } from "@/components/stage/use-vstretch";
import { Icon, type IconName } from "./icons";
import { FadeText } from "./controls";
import { CustomDialog, KeepDialog, LicensesDialog } from "./dialogs";
import { Display, Games, General, Hotkeys, Presets } from "./pages";
import s from "./app-window.module.css";

export const PAGES = ["presets", "display", "games", "hotkeys", "general"] as const satisfies readonly IconName[];
export type PageName = (typeof PAGES)[number];
export const titleOf = (page: PageName) => page[0]!.toUpperCase() + page.slice(1);

type Props = {
  id: string;
  app: Vstretch;
  open: boolean;
  asking: boolean;
  onAsk: (asking: boolean) => void;
  onClose: () => void;
  onPage?: (page: PageName) => void;
  /** Stands by itself: it brings its ground and its own Stretch switch, and fits any width. */
  alone?: boolean;
};

/**
 * The settings window, at the size it has on Windows. On the first screen it has
 * no ground of its own, and the Stretch switch at its foot is the one in the
 * stage: both are there before the window opens.
 */
export function AppWindow({ id, app, open, asking, onAsk, onClose, onPage, alone = false }: Props) {
  const [page, setPage] = useState<PageName>("presets");
  const sheet = useRef<HTMLDivElement>(null);
  const nav = useRef<HTMLElement>(null);
  /** The dialog that is open while `asking`, and the button that opened it. */
  const [dialog, setDialog] = useState<"custom" | "keep" | "licenses">("custom");
  const opener = useRef<Element | null>(null);
  const wasOpen = useRef(open);
  const group = useId();

  useEffect(() => {
    if (open && !wasOpen.current) nav.current?.querySelector<HTMLElement>("[aria-current]")?.focus({ preventScroll: true });
    wasOpen.current = open;
  }, [open]);

  const ask = (next: typeof dialog) => {
    if (!asking) opener.current = document.activeElement;
    setDialog(next);
    onAsk(true);
  };
  const tryOut = (size: Size) => {
    app.add(size, id);
    ask("keep");
  };

  // The size on trial can go by itself: with the hotkey, or when the other window tries one.
  const { answer } = app;
  const trial = app.trial?.by === id ? app.trial.size : null;
  const over = asking && dialog === "keep" && !trial;
  const left = !asking && trial !== null;
  useEffect(() => {
    if (over) onAsk(false);
    if (left) answer(false);
  }, [over, left, onAsk, answer]);

  // Back to the button that opened the dialog, or to the first one if that is gone. Not if the focus went on elsewhere.
  useEffect(() => {
    if (asking || !opener.current) return;
    const old = opener.current;
    opener.current = null;
    const back = sheet.current?.contains(old) ? (old as HTMLElement) : sheet.current?.querySelector("button");
    if (open && document.activeElement === document.body) back?.focus({ preventScroll: true });
  }, [asking, open]);

  const go = (next: PageName) => {
    setPage(next);
    sheet.current?.scrollTo(0, 0);
    onPage?.(next);
  };

  return (
    <div
      id={id}
      className={s.window}
      data-alone={alone}
      role="group"
      aria-label="vstretch settings window, a working demo"
    >
      {!alone && <h2 className="sr-only">Settings window</h2>}
      {/* Still works under the dialog, as in the app. Keys and focus stay with the dialog. */}
      <div className={s.bar} onMouseDown={asking ? (event) => event.preventDefault() : undefined}>
        <Wordmark x={10} />
        <span className={s.caption}>
          <button type="button" tabIndex={asking ? -1 : undefined} aria-label="Minimize" onClick={onClose}><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5h10" /></svg></button>
          <span aria-hidden="true"><svg viewBox="0 0 10 10"><rect x=".5" y=".5" width="9" height="9" rx="1" /></svg></span>
          <button type="button" tabIndex={asking ? -1 : undefined} aria-label="Close to tray" onClick={onClose}><svg viewBox="0 0 10 10" aria-hidden="true"><path d="m0 0 10 10M10 0 0 10" /></svg></button>
        </span>
      </div>
      <div className={s.body} inert={asking}>
        <div className={s.side}>
          <nav ref={nav} aria-label="Settings pages">
            <span className={s.pill} style={{ translate: `0 ${36 * PAGES.indexOf(page)}px` }} />
            {PAGES.map((name) => (
              <button key={name} type="button" aria-current={name === page ? "page" : undefined} onClick={() => go(name)}>
                <Icon name={name} />{titleOf(name)}
              </button>
            ))}
          </nav>
          {alone && (
            <button type="button" role="switch" aria-checked={app.stretched} aria-label="Stretch" className={s.foot} onClick={app.flip}>
              <span><b>Stretch</b><FadeText text={app.status} /></span>
              <Toggle on={app.stretched} signal />
            </button>
          )}
        </div>
        <div ref={sheet} className={s.sheet} data-sheet>
          <div key={page} className={s.page}>
            {page === "presets" && <Presets app={app} group={group} onCustom={() => ask("custom")} onAdd={tryOut} />}
            {page === "display" && <Display app={app} />}
            {page === "games" && <Games app={app} />}
            {page === "hotkeys" && <Hotkeys app={app} />}
            {page === "general" && <General app={app} onLicenses={() => ask("licenses")} />}
          </div>
        </div>
      </div>
      {asking && open && dialog === "custom" && (
        <CustomDialog
          app={app}
          onUse={(size, add) => {
            if (add) return tryOut(size);
            app.choose(size, !isBuiltIn(size));
            onAsk(false);
          }}
          onClose={() => onAsk(false)}
        />
      )}
      {asking && open && dialog === "keep" && trial && <KeepDialog size={trial} onAnswer={answer} />}
      {asking && open && dialog === "licenses" && <LicensesDialog onClose={() => onAsk(false)} />}
    </div>
  );
}
