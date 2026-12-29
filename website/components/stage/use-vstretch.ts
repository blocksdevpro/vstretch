"use client";

import { useCallback, useEffect, useState } from "react";
import { FIRST_SIZE, PANEL, label, same, type Size } from "@/lib/display";

export const DEFAULT_HOTKEY = "Ctrl+Alt+S";
/** Long enough to read the headline before the screen shows what it means. */
const SHOWS_ITSELF_AFTER = 1800;

const NAMED_KEYS: Record<string, string> = {
  Space: "Space", Tab: "Tab", Enter: "Enter", Escape: "Esc", Backspace: "Backspace", Delete: "Delete", Insert: "Insert",
  Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
};

/** The pressed keys in the app's spelling, or null while only modifiers are down. */
export function readHotkey(event: KeyboardEvent): { keys: string | null; hasModifier: boolean } {
  const { code } = event;
  // The letter on the key, which isn't in the same place on every keyboard.
  const letter = /^[a-z]$/i.test(event.key) ? event.key.toUpperCase() : /^Key([A-Z])$/.exec(code)?.[1];
  const key = letter ?? /^Digit(\d)$/.exec(code)?.[1] ?? (/^F\d{1,2}$/.test(code) ? code : NAMED_KEYS[code]);
  // AltGr types letters on many keyboards and also reports Ctrl+Alt.
  const typing = event.getModifierState("AltGraph");
  const held = [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Win"].filter(Boolean);
  return { keys: key && !typing ? [...held, key].join("+") : null, hasModifier: held.length > 0 };
}

const SETTINGS = {
  /** In hertz. Null leaves it to vstretch. */
  nativeRate: null as number | null,
  stretchedRate: null as number | null,
  nativeOnAltTab: false,
  startup: true,
  sharing: true,
  update: "Not checked yet.",
};

/** What vstretch does, for one pretend monitor. */
export function useVstretch() {
  const [on, setOn] = useState(false);
  const [size, setSize] = useState<Size>(FIRST_SIZE);
  const [custom, setCustom] = useState<Size | null>(null);
  const [added, setAdded] = useState<Size[]>([]);
  /** A size the monitor doesn't offer, on screen until someone says whether to keep it. `by` is the window that asks. */
  const [trial, setTrial] = useState<{ size: Size; by: string } | null>(null);
  const [native, setNative] = useState<Size | null>(null);
  const [settings, setSettings] = useState(SETTINGS);
  const [auto, setAuto] = useState(true);
  const [hotkey, setHotkey] = useState(DEFAULT_HOTKEY);
  const [hotkeyOn, setHotkeyOn] = useState(true);
  const [listening, setListening] = useState(false);
  const [touched, setTouched] = useState(false);

  const flip = useCallback(() => {
    setTouched(true);
    if (trial) setTrial(null);
    else setOn((now) => !now);
  }, [trial]);

  const choose = useCallback((next: Size, isCustom = false) => {
    setTouched(true);
    if (isCustom) setCustom(next);
    setTrial(null);
    setSize((now) => (same(now, next) ? now : next));
  }, []);

  const add = (next: Size, by: string) => {
    setTouched(true);
    setTrial({ size: next, by });
  };
  /** Kept, the size is picked too. Either way the screen goes back to what it was doing. */
  const answer = (keep: boolean) => {
    if (keep && trial) {
      setAdded([...added, trial.size]);
      setSize(trial.size);
    }
    setTrial(null);
  };
  const remove = (old: Size) => {
    setAdded(added.filter((other) => !same(other, old)));
    if (!same(old, size)) return;
    setOn(false);
    setSize(FIRST_SIZE);
  };

  const change = useCallback((next: Partial<typeof SETTINGS>) => setSettings((now) => ({ ...now, ...next })), []);

  const stretched = on || trial !== null;
  const shown = trial?.size ?? size;

  // The screen shows once, by itself, what the switch does. Never after the
  // visitor has touched something, scrolled on, or asked for less motion.
  useEffect(() => {
    if (touched || stretched) return;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const show = window.setTimeout(() => {
      if (!document.hidden && window.scrollY < 80) setOn(true);
    }, SHOWS_ITSELF_AFTER);
    return () => window.clearTimeout(show);
  }, [touched, stretched]);

  useEffect(() => {
    if (!hotkeyOn || listening) return;
    const press = (event: KeyboardEvent) => {
      if (event.repeat || (event.target as Element | null)?.closest?.("input, textarea")) return;
      if (readHotkey(event).keys !== hotkey) return;
      event.preventDefault();
      flip();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [flip, hotkey, hotkeyOn, listening]);

  const status = trial ? `Trying ${label(trial.size)}` : stretched ? label(size) : auto ? "Native until a game opens" : `Native, ${label(native ?? PANEL)}`;

  return {
    stretched, shown, size, custom, added, trial, native, settings, auto, hotkey, hotkeyOn, listening, touched, status,
    flip, choose, add, answer, remove, change, setNative, setAuto, setHotkey, setHotkeyOn, setListening, touch: () => setTouched(true),
  };
}

export type Vstretch = ReturnType<typeof useVstretch>;
