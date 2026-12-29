import Link from "next/link";
import { getLatestRelease } from "@/lib/release";
import { changelogEndpoint, downloadEndpoint, privacyEndpoint, repository } from "@/lib/site";
import { DownloadCount } from "./download-count";
import { Wordmark } from "./wordmark";
import s from "./site-footer.module.css";

export async function SiteFooter() {
  const release = await getLatestRelease();
  return (
    <footer className={s.footer}>
      <div className={s.top}>
        <Link href="/" className={s.home} aria-label="vstretch, home"><Wordmark x={18} /></Link>
        <nav aria-label="Footer" className={s.links}>
          <Link href={downloadEndpoint}>Download</Link>
          <Link href={changelogEndpoint}>Changelog</Link>
          <Link href={privacyEndpoint}>Privacy</Link>
          <a href={repository}>GitHub</a>
          <a href={`${repository}/blob/main/LICENSE`}>MIT license</a>
        </nav>
      </div>
      <div className={s.bottom}>
        <p>Not affiliated with Riot Games or Valve.</p>
        <p className={s.right}><DownloadCount initialCount={release?.totalDownloads ?? null} /><span>Made by <a href="https://www.blocksdev.pro/">blocksdev</a></span></p>
      </div>
    </footer>
  );
}
