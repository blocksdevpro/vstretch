"use client";

import { useEffect, useState } from "react";

const SAYS = {
  before: "It starts by itself. If it doesn’t, use the button.",
  started: "It’s on its way. If nothing happens, use the button.",
  elsewhere: "It’s a Windows app, so open this page on your PC.",
};

/** Starts the download once. Coming back with the back button, or reloading, doesn't start another. */
export function StartDownload({ url }: { url: string }) {
  const [state, setState] = useState<keyof typeof SAYS>("before");

  useEffect(() => {
    if (!navigator.userAgent.includes("Windows")) return setState("elsewhere");
    if (window.history.state?.downloadStarted) return setState("started");
    // After the page has come in, so that the browser's own download panel isn't the first thing to see.
    const timer = window.setTimeout(() => {
      window.history.replaceState({ ...window.history.state, downloadStarted: true }, "");
      window.location.assign(url);
      setState("started");
    }, 700);
    return () => window.clearTimeout(timer);
  }, [url]);

  return <span aria-live="polite">{SAYS[state]}</span>;
}
