"use client";

import { useState } from "react";
import { siteUrl } from "@/lib/site";

/** A phone can't run a Windows app, so there the main button passes the link on. */
export function SendToPc({ className }: { className?: string }) {
  const [done, setDone] = useState(false);

  async function send() {
    try {
      if (navigator.share) return await navigator.share({ title: "vstretch", url: siteUrl });
      await navigator.clipboard.writeText(siteUrl);
      setDone(true);
      window.setTimeout(() => setDone(false), 2500);
    } catch {
      // The visitor closed the share sheet.
    }
  }

  return <button type="button" className={className} onClick={send}><span aria-live="polite">{done ? "Link copied" : "Send it to your PC"}</span></button>;
}
