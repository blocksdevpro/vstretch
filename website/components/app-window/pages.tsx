"use client";

import { useEffect, useState } from "react";
import { NATIVE_SIZES, PANEL, PANEL_RATE, id, label, presetList, rates, same, shape, type Size } from "@/lib/display";
import { DEFAULT_HOTKEY, readHotkey, type Vstretch } from "@/components/stage/use-vstretch";
import { Button, Link, PageTitle, Row, SectionLabel, Select, Switch, cx } from "./controls";
import { Icon } from "./icons";
import s from "./app-window.module.css";

const AUTOMATIC = "auto";
const hertz = (rate: number) => `${rate}\u00a0Hz`;
/** `automatic` is the rate it comes to when none is picked. */
function RateSelect({ name, value, offered, automatic, onChange }: { name: string; value: number | null; offered: number[]; automatic: number; onChange: (rate: number | null) => void }) {
  return (
    <Select
      name={name}
      value={value !== null && offered.includes(value) ? String(value) : AUTOMATIC}
      options={[[AUTOMATIC, `Automatic (${hertz(automatic)})`], ...offered.map((rate): [string, string] => [String(rate), hertz(rate)])]}
      onChange={(picked) => onChange(Number(picked) || null)}
    />
  );
}

export function Presets({ app, group, onCustom, onAdd }: { app: Vstretch; group: string; onCustom: () => void; onAdd: (size: Size) => void }) {
  const [more, setMore] = useState(false);
  const { groups, missing } = presetList(app);
  const one = missing.length === 1;
  return (
    <>
      <PageTitle action={<Button onClick={onCustom}>Custom…</Button>}>Presets</PageTitle>
      <div role="radiogroup" aria-label="Stretch resolution">
        {groups.map(({ name, heading, sizes }, index) => (
          <div key={name}>
            <SectionLabel first={index === 0}>{heading}</SectionLabel>
            <div className={s.card}>
              {sizes.map((size) => (
                <div key={id(size)} className={cx(s.row, s.choice)}>
                  <input type="radio" name={group} value={id(size)} aria-label={label(size)} checked={same(size, app.size)} onChange={() => app.choose(size)} />
                  <span className={s.names}>{label(size)}</span>
                  {app.added.some((other) => same(other, size)) && <Link aria-label={`Remove ${label(size)}`} onClick={() => app.remove(size)}>Remove</Link>}
                  <Icon name="check" className={s.check} />
                </div>
              ))}
            </div>
          </div>
        ))}
      </div>
      {missing.length > 0 && (
        <div className={cx(s.card, s.apart)}>
          <button type="button" className={cx(s.row, s.two, s.expander)} aria-expanded={more} onClick={() => setMore(!more)}>
            <span className={s.names}>{missing.length} size{!one && "s"} your monitor doesn’t offer<small>Add {one ? "it" : "one"}, and see if it looks right.</small></span>
            <Icon name="down" className={s.chevron} />
          </button>
          {more && (
            <div ref={bringIntoView} className={s.missing}>
              {missing.map((size) => (
                <Row key={id(size)} title={label(size)}>{shape(size)}<Link aria-label={`Add ${label(size)}`} onClick={() => onAdd(size)}>Add</Link></Row>
              ))}
            </div>
          )}
        </div>
      )}
    </>
  );
}

/** The row that opens is the last on the page. Its first items come into view, or nothing would seem to happen. */
function bringIntoView(items: HTMLElement | null) {
  const sheet = items?.closest("[data-sheet]");
  if (!items || !sheet) return;
  const hidden = items.getBoundingClientRect().top + 140 - sheet.getBoundingClientRect().bottom;
  if (hidden > 0) sheet.scrollBy({ top: hidden, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
}

export function Display({ app }: { app: Vstretch }) {
  const { nativeRate, stretchedRate } = app.settings;
  const offered = rates(app.size);
  return (
    <>
      <PageTitle>Display</PageTitle>
      <div className={s.card}>
        <Row title="Native resolution" detail="What your screen goes back to.">
          <Select
            name="Native resolution"
            value={app.native ? id(app.native) : AUTOMATIC}
            options={[[AUTOMATIC, `Automatic (${label(PANEL)})`], ...NATIVE_SIZES.map((size): [string, string] => [id(size), label(size)])]}
            onChange={(value) => {
              const native = NATIVE_SIZES.find((size) => id(size) === value) ?? null;
              app.setNative(native);
              if (!native) app.change({ nativeRate: null });
            }}
          />
        </Row>
        {app.native && (
          <Row title="Native refresh rate">
            <RateSelect name="Native refresh rate" value={nativeRate} offered={rates(app.native)} automatic={PANEL_RATE} onChange={(rate) => app.change({ nativeRate: rate })} />
          </Row>
        )}
        <Row title="Stretched refresh rate">
          <RateSelect
            name="Stretched refresh rate"
            value={stretchedRate}
            offered={offered}
            automatic={nativeRate && offered.includes(nativeRate) ? nativeRate : PANEL_RATE}
            onChange={(rate) => app.change({ stretchedRate: rate })}
          />
        </Row>
      </div>
    </>
  );
}

export function Games({ app }: { app: Vstretch }) {
  return (
    <>
      <PageTitle>Games</PageTitle>
      <div className={s.card}>
        <Row title="Stretch when a game opens" detail="Goes native when the game closes.">
          <Switch name="Stretch when a game opens" on={app.auto} onChange={app.setAuto} />
        </Row>
        <Row title="Go native on Alt+Tab" detail="Stretches again when you return to the game.">
          <Switch name="Go native on Alt+Tab" on={app.settings.nativeOnAltTab} onChange={(on) => app.change({ nativeOnAltTab: on })} disabled={!app.auto} />
        </Row>
      </div>
      <SectionLabel>Games to stretch</SectionLabel>
      <div className={s.card}>
        <Row title="VALORANT" />
        <Row title="Counter-Strike 2" />
      </div>
    </>
  );
}

export function Hotkeys({ app }: { app: Vstretch }) {
  const [needsModifier, setNeedsModifier] = useState(false);
  const { listening, setListening, setHotkey } = app;

  useEffect(() => {
    if (!listening) return;
    const press = (event: KeyboardEvent) => {
      const { keys, hasModifier } = readHotkey(event);
      // Tab still leaves, so nobody gets stuck here.
      if (keys === "Tab" || keys === "Shift+Tab") return setListening(false);
      event.preventDefault();
      event.stopPropagation();
      if (keys === "Esc") return setListening(false);
      if (!keys || event.repeat) return;
      if (!hasModifier) return setNeedsModifier(true);
      setHotkey(keys);
      setListening(false);
    };
    window.addEventListener("keydown", press, true);
    return () => window.removeEventListener("keydown", press, true);
  }, [listening, setHotkey, setListening]);

  // Leaving the page stops listening, or the demo's hotkey would stay off.
  useEffect(() => () => setListening(false), [setListening]);

  const detail = listening ? (needsModifier ? "Add Ctrl, Alt, Shift or Win." : "Esc cancels.") : "Click the keys to change them.";
  return (
    <>
      <PageTitle>Hotkeys</PageTitle>
      <div className={s.card}>
        <Row title="Use a hotkey" detail="Works everywhere, even in a game.">
          <Switch name="Use a hotkey" on={app.hotkeyOn} onChange={app.setHotkeyOn} />
        </Row>
        <Row title="Stretch or go native" detail={detail} dimmed={!app.hotkeyOn}>
          {app.hotkey !== DEFAULT_HOTKEY && !listening && (
            <Link onClick={() => setHotkey(DEFAULT_HOTKEY)}>Reset</Link>
          )}
          <Button
            listening={listening}
            aria-label={listening ? undefined : `Change hotkey, now ${app.hotkey}`}
            onClick={() => { setNeedsModifier(false); setListening(!listening); }}
            onBlur={() => setListening(false)}
          >
            {listening ? "Press the keys…" : app.hotkey}
          </Button>
        </Row>
      </div>
    </>
  );
}

export function General({ app, onLicenses }: { app: Vstretch; onLicenses: () => void }) {
  const [copied, setCopied] = useState(false);
  const { change } = app;
  const { startup, sharing, update } = app.settings;
  const checking = update === "Checking…";

  useEffect(() => {
    if (!checking) return;
    const timer = window.setTimeout(() => change({ update: "You have the latest version." }), 900);
    return () => window.clearTimeout(timer);
  }, [checking, change]);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);

  return (
    <>
      <PageTitle>General</PageTitle>
      <div className={s.card}>
        <Row title="Start with Windows" detail="Waits in the tray until you need it.">
          <Switch name="Start with Windows" on={startup} onChange={(on) => change({ startup: on })} />
        </Row>
        <Row title="Share anonymous usage" detail="Helps find problems. Never names or files.">
          <Switch name="Share anonymous usage" on={sharing} onChange={(on) => change({ sharing: on })} />
        </Row>
      </div>
      <SectionLabel>About</SectionLabel>
      <div className={s.card}>
        <Row title="vstretch 2.0.0" detail={update}>
          <Button disabled={checking} onClick={() => change({ update: "Checking…" })}>Check for updates</Button>
        </Row>
        <Row title="Report a problem" detail="Copies your GPU and display details to paste on GitHub.">
          <Button
            className={s.copy}
            onClick={() => {
              navigator.clipboard?.writeText("This is the demo on the vstretch website. In the app, this copies your GPU and display details.").then(() => setCopied(true), () => {});
            }}
          >
            {copied ? "Copied" : "Copy details"}
          </Button>
        </Row>
        <Row title="Licenses" detail="vstretch, GPUI, Inter, Lucide and other software.">
          <Button onClick={onLicenses}>View licenses</Button>
        </Row>
      </div>
    </>
  );
}
