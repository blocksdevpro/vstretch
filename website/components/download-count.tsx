"use client";

import { useEffect, useState } from "react";
import { fetchTotalDownloads } from "@/lib/release";

type DownloadCountProps = {
  href: string;
  initialCount: number | null;
  initialCheckedAt: string | null;
};

export function DownloadCount({ href, initialCount, initialCheckedAt }: DownloadCountProps) {
  const [count, setCount] = useState<number | null>(initialCount);
  const [live, setLive] = useState(false);

  useEffect(() => {
    const controller = new AbortController();
    const timeout = window.setTimeout(() => controller.abort(), 10000);

    void fetchTotalDownloads(controller.signal)
      .then((total) => {
        if (!controller.signal.aborted && total !== null) {
          setCount(total);
          setLive(true);
        }
      })
      .finally(() => {
        window.clearTimeout(timeout);
      });

    return () => {
      window.clearTimeout(timeout);
      controller.abort();
    };
  }, []);

  if (count === null) return null;

  const title = live
    ? "Total downloads across all releases (live from GitHub)"
    : initialCheckedAt
      ? `Total downloads across all releases, checked ${initialCheckedAt}`
      : "Total downloads across all releases";

  return (
    <a href={href} title={title} className="hover:text-primary">
      {count.toLocaleString("en-US")} downloads
    </a>
  );
}
