"use client";

import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { AppWindow } from "@/components/app-window/app-window";
import { FadeText } from "@/components/app-window/controls";
import { JumpLink } from "@/components/jump-link";
import { Toggle } from "@/components/toggle";
import { percentWider, stretchOf } from "@/lib/display";
import { useApp } from "@/components/vstretch-provider";
import section from "@/components/section.module.css";
import s from "./stage.module.css";

/** Without this much room the window isn't offered. The same condition is in the CSS. */
const NO_WINDOW = "(max-width: 1099px), (max-aspect-ratio: 5/4)";
/** Keys that move around a page. The demo's hotkey is not one of them. */
const MOVES = /^(Tab|Enter| |Arrow.*|Home|End|Page.*)$/;

/**
 * The first screen is the visitor's screen. Everything behind the words is one
 * picture, and the app's own switch stretches it the way vstretch does.
 *
 * The bar at the bottom and the settings window are one panel. It grows from one
 * into the other, and the Stretch switch stays on it all the way.
 */
export function Stage({ picture, children }: { picture: ReactNode; children: ReactNode }) {
  const app = useApp();
  const [open, setOpen] = useState(false);
  const [asking, setAsking] = useState(false);
  const stage = useRef<HTMLElement>(null);
  const settings = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);

  const close = () => {
    setOpen(false);
    setAsking(false);
  };

  // Back to the button that opened the window, once it can take the focus again.
  useEffect(() => {
    if (wasOpen.current && !open) settings.current?.focus({ preventScroll: true });
    wasOpen.current = open;
  }, [open]);

  // Focus follows the window for everyone, its ring only for people on the keyboard.
  // Browsers show it whenever a script moves the focus, also after a click.
  useEffect(() => {
    const point = () => stage.current?.setAttribute("data-pointer", "");
    const press = (event: KeyboardEvent) => MOVES.test(event.key) && stage.current?.removeAttribute("data-pointer");
    window.addEventListener("pointerdown", point, true);
    window.addEventListener("keydown", press, true);
    return () => {
      window.removeEventListener("pointerdown", point, true);
      window.removeEventListener("keydown", press, true);
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    const narrow = matchMedia(NO_WINDOW);
    narrow.addEventListener("change", close);
    return () => narrow.removeEventListener("change", close);
  }, [open]);

  return (
    <section
      ref={stage}
      className={s.stage}
      aria-labelledby="hero-title"
      data-stretched={app.stretched}
      data-open={open}
      style={{ "--stretch": app.stretched ? stretchOf(app.shown, app.native).toFixed(4) : 1 } as CSSProperties}
    >
      <div className={s.inner}>
        <div className={s.scene} aria-hidden="true">{picture}</div>
        <svg className={s.crosshair} viewBox="0 0 18 18" aria-hidden="true"><path d="M9 0v7M9 11v7M0 9h7M11 9h7" /><path d="M9 1v5M9 12v5M1 9h5M12 9h5" /></svg>

        <div className={section.shade} aria-hidden="true" />
        <div className={s.words} inert={open}>{children}</div>

        <div className={s.measure} aria-hidden="true">
          <span className={s.wider} />
          <span className={s.outer} /><span className={s.outer} />
          <span className={s.normal} />
          <span className={s.reading}><FadeText text={app.stretched ? `${percentWider(app.shown, app.native)}% wider` : "Normal width"} /></span>
        </div>

        <JumpLink href="#how" className={s.more} tabIndex={open ? -1 : undefined}>How it works<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M4 9l4 4 4-4" /></svg></JumpLink>

        <p id="stretch-status" className="sr-only" aria-live={app.touched ? "polite" : "off"}>{app.status}</p>
        <div className={s.dock} onKeyDown={(event) => event.key === "Escape" && !event.ctrlKey && !event.altKey && open && !app.listening && close()}>
          <span className={s.panel} />
          <button
            type="button"
            role="switch"
            aria-checked={app.stretched}
            aria-label="Stretch"
            aria-describedby="stretch-status"
            className={s.flip}
            inert={asking}
            onClick={app.flip}
          >
            <span className={s.what}><b>Stretch</b><FadeText text={app.status} /></span>
            <span className={s.keys} data-off={!app.hotkeyOn}>{app.hotkey.split("+").map((key) => <kbd key={key}>{key}</kbd>)}</span>
            <span className={s.carrier}><span className={s.toggle}><Toggle on={app.stretched} signal large /></span></span>
          </button>
          <button
            ref={settings}
            type="button"
            className={s.settings}
            aria-expanded={open}
            aria-controls="vstretch-window"
            inert={open}
            onClick={() => { app.touch(); setOpen(true); }}
          >
            <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M2.5 6.5h8M15.5 6.5h2M2.5 13.5h2M9.5 13.5h8" /><circle cx="13" cy="6.5" r="2.5" /><circle cx="7" cy="13.5" r="2.5" /></svg>
            Settings
          </button>
          <div className={s.window} inert={!open}>
            <AppWindow id="vstretch-window" app={app} open={open} asking={asking} onAsk={setAsking} onClose={close} />
          </div>
        </div>
      </div>
    </section>
  );
}
