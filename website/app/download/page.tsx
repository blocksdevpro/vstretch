import { Page } from "@/components/page";
import { SendToPc } from "@/components/send-to-pc";
import { Setup } from "@/components/setup";
import { StartDownload } from "@/components/start-download";
import { pageMetadata } from "@/lib/metadata";
import { getLatestRelease } from "@/lib/release";
import { downloadEndpoint, repository } from "@/lib/site";
import button from "@/components/button.module.css";
import page from "@/components/page.module.css";
import section from "@/components/section.module.css";
import s from "@/components/setup.module.css";

export const metadata = pageMetadata(downloadEndpoint, "Download · vstretch", "Download the latest release of vstretch for Windows 10 and 11. Free and open source.");

export default async function Download() {
  const release = await getLatestRelease();
  // Pinned to the release whose checksum is on this page.
  const target = release?.downloadUrl ?? `${repository}/releases/latest/download/vstretch.exe`;

  return (
    <Page>
      <Setup release={release} heading="h2">
        <h1 className={page.title}>Download vstretch</h1>
        <p className={section.lead}><StartDownload url={target} /></p>
        <div className={s.actions}>
          <a href={target} className={`${button.button} ${button.primary} ${button.pc}`}>Download vstretch.exe</a>
          <SendToPc className={`${button.button} ${button.primary} ${button.phone}`} />
        </div>
        <p className={s.facts}>{release ? `Version ${release.version.slice(1)}, ${release.size}, ` : "Latest release, "}for Windows 10 and 11, 64-bit</p>
        <noscript><meta httpEquiv="refresh" content={`1;url=${target}`} /></noscript>
      </Setup>
    </Page>
  );
}
