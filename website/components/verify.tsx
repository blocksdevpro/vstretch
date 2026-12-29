import type { Release } from "@/lib/release";
import { repository } from "@/lib/site";
import { CopyButton } from "./copy-button";
import { Fold } from "./fold";
import section from "./section.module.css";
import s from "./verify.module.css";

const CHECK = "Get-FileHash .\\vstretch.exe -Algorithm SHA256";

/** For people who want to check the file. Quiet on purpose: nobody has to. */
export function Verify({ release }: { release: Release | null }) {
  return (
    <Fold title="Verify download" id="download-checks">
      <div className={s.verify}>
        <p>Windows may ask you to confirm a new app. To check the file, compare its hash with the <a className={section.link} href={release?.releaseUrl ?? `${repository}/releases/latest`}>release checksum</a>.</p>
        <div className={s.line}><code id="hash-command">{CHECK}</code><CopyButton text={CHECK} name="the command" from="hash-command" /></div>
        {release?.sha256 && <p>SHA-256 of {release.version.slice(1)}<code className={s.hash}>{release.sha256}</code></p>}
        <p>Signed builds are on the way. Keep Windows protection enabled.</p>
      </div>
    </Fold>
  );
}
