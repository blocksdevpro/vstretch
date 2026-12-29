"use client";

import { useEffect, useState } from "react";
import { fetchTotalDownloads } from "@/lib/release";

// GitHub is asked once per visit, not on every page.
let asked: Promise<number | null> | undefined;
let known: number | null = null;

/** The count from the last build, replaced by GitHub's current one as soon as that is there. */
export function DownloadCount({ initialCount }: { initialCount: number | null }) {
  const [count, setCount] = useState(() => known ?? initialCount);

  useEffect(() => {
    let here = true;
    asked ??= fetchTotalDownloads(AbortSignal.timeout(10000));
    void asked.then((total) => {
      known = total;
      if (here && total !== null) setCount(total);
    });
    return () => { here = false; };
  }, []);

  return count === null ? null : <span title="All releases together, counted by GitHub">{count.toLocaleString("en-US")} downloads</span>;
}
