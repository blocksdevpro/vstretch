import type { ReactNode } from "react";
import type { Release } from "@/lib/release";
import { installPsEndpoint, installShEndpoint } from "@/lib/site";
import { InstallCommand } from "./install-command";
import { Verify } from "./verify";
import section from "./section.module.css";
import s from "./setup.module.css";

/** Getting vstretch: `children` with the button, what comes after it, the one line, and the check. */
export function Setup({ release, heading: Heading, children }: { release: Release | null; heading: "h2" | "h3"; children: ReactNode }) {
  return (
    <div className={s.setup}>
      <div className={s.get}>{children}</div>
      <div>
        <Heading className={s.heading}>Then</Heading>
        <ol className={s.steps}>
          <li>Open it. It waits beside the clock, sometimes behind the small arrow.</li>
          <li>Pick a size, and set the same one in your game’s video settings.</li>
          <li>Play.</li>
        </ol>
      </div>
      <div className={s.about}>
        <Heading className={s.heading}>Or install with one line</Heading>
        <p>Checks the file and adds the shortcuts. Read the script: <a className={section.link} href={installPsEndpoint}>PowerShell</a>, <a className={section.link} href={installShEndpoint}>Git Bash</a>.</p>
      </div>
      <div>
        <InstallCommand />
        <Verify release={release} />
      </div>
    </div>
  );
}
