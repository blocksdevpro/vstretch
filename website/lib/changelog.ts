import { readFile } from "node:fs/promises";
import { resolve } from "node:path";

export type ReleaseNotes = { version: string; date: string; intro: string; groups: { heading: string; items: string[] }[] };

/** The dated releases in the repository's CHANGELOG.md. One without a date isn't out yet, and stays out. */
export async function readChangelog(): Promise<ReleaseNotes[]> {
  const raw = await readFile(resolve(process.cwd(), "../CHANGELOG.md"), "utf8");
  const releases: ReleaseNotes[] = [];
  let current: ReleaseNotes | null = null;

  for (const line of raw.split(/\r?\n/)) {
    if (line.startsWith("## ")) {
      const [, version, date] = /^## \[(.+?)\] - (\d{4}-\d{2}-\d{2})/.exec(line) ?? [];
      current = version && date ? { version, date, intro: "", groups: [] } : null;
      if (current) releases.push(current);
    } else if (current && line.startsWith("### ")) {
      current.groups.push({ heading: line.slice(4).trim(), items: [] });
    } else if (line.startsWith("- ")) {
      current?.groups.at(-1)?.items.push(line.slice(2).trim());
    } else if (current && !current.groups.length) {
      current.intro = `${current.intro} ${line}`.trim();
    }
  }
  return releases;
}
