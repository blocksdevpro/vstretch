"use client";

import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { FadeText } from "@/components/app-window/controls";
import { TrayIcon } from "@/components/tray-icon";
import { useApp } from "@/components/vstretch-provider";
import { label, stretchOf } from "@/lib/display";
import section from "@/components/section.module.css";
import s from "./works.module.css";

const STEPS = [
  { title: "Your desktop stays native.", text: "vstretch waits in the tray, beside the clock." },
  { title: "Open the game, and the screen stretches.", text: "vstretch switches to the size you picked." },
  { title: "Close it, and everything is back.", text: "Your normal resolution returns by itself." },
];

/** A screen that plays an evening while the visitor scrolls: desktop, game, desktop. */
export function Works({ picture, wallpaper }: { picture: ReactNode; wallpaper: ReactNode }) {
  const { size, native } = useApp();
  const [step, setStep] = useState(0);
  const steps = useRef<HTMLOListElement>(null);
  const playing = step === 1;

  // The step that crosses the reading line, a little under the middle, is the one on the screen.
  useEffect(() => {
    const items = [...steps.current!.children];
    const watch = new IntersectionObserver((entries) => {
      for (const entry of entries) if (entry.isIntersecting) setStep(items.indexOf(entry.target));
    }, { rootMargin: "-58% 0px -42% 0px" });
    items.forEach((item) => watch.observe(item));
    return () => watch.disconnect();
  }, []);

  return (
    <section id="how" aria-labelledby="how-title" className={section.section}>
      <div className={section.inner}>
        <h2 id="how-title" className={section.title}>It works by itself.</h2>
        <div className={s.columns}>
          <div className={s.stick} aria-hidden="true">
            <div className={s.monitor} data-playing={playing} style={{ "--s": playing ? stretchOf(size, native).toFixed(4) : 1 } as CSSProperties}>
              <div className={s.screen}>
                {wallpaper}
                <div className={s.paper}><i /><i /><b /><i /><i /><i /></div>
                <div className={s.taskbar}>
                  <span className={s.apps}><i /><i /><i data-game><svg viewBox="0 0 16 16"><path d="M8 1v4M8 11v4M1 8h4M11 8h4" /></svg></i><i /></span>
                  <span className={s.tray}><svg viewBox="0 0 16 16"><path d="m4 10 4-4 4 4" /></svg><TrayIcon stretched={playing} /><time>{step < 2 ? "20:58" : "23:41"}</time></span>
                </div>
                <div className={s.game}>
                  <div className={s.scene}>{picture}</div>
                  <svg className={s.crosshair} viewBox="0 0 18 18"><path d="M9 0v7M9 11v7M0 9h7M11 9h7" /><path d="M9 1v5M9 12v5M1 9h5M12 9h5" /></svg>
                </div>
              </div>
            </div>
            <p className={s.status}><TrayIcon stretched={playing} /><FadeText text={playing ? label(size) : "Native until a game opens"} /></p>
          </div>
          <ol ref={steps} className={s.steps}>
            {STEPS.map(({ title, text }, index) => (
              <li key={title} data-now={index === step}><h3>{title}</h3><p>{text}</p></li>
            ))}
          </ol>
        </div>
      </div>
    </section>
  );
}
