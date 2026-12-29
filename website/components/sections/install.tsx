import Link from "next/link";
import { SendToPc } from "@/components/send-to-pc";
import { Setup } from "@/components/setup";
import type { Release } from "@/lib/release";
import { downloadEndpoint } from "@/lib/site";
import button from "@/components/button.module.css";
import section from "@/components/section.module.css";
import s from "@/components/setup.module.css";

export function Install({ release }: { release: Release | null }) {
  return (
    <section id="download" aria-labelledby="install-title" className={section.section}>
      <div className={section.inner}>
        <Setup release={release} heading="h3">
          <h2 id="install-title" className={section.title}>Ready for your next match.</h2>
          <p className={section.lead}>Free and open source. No account, no admin rights.</p>
          <div className={s.actions}>
            <Link href={downloadEndpoint} className={`${button.button} ${button.primary} ${button.pc}`}>Download for Windows</Link>
            <SendToPc className={`${button.button} ${button.primary} ${button.phone}`} />
          </div>
          <p className={s.facts}>{release ? `Version ${release.version.slice(1)}, ${release.size}, ` : "Latest release, "}for Windows 10 and 11, 64-bit</p>
        </Setup>
      </div>
    </section>
  );
}
