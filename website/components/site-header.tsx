import Link from "next/link";
import { changelogEndpoint, downloadEndpoint, repository } from "@/lib/site";
import { SkipLink } from "./skip-link";
import { Wordmark } from "./wordmark";
import s from "./site-header.module.css";

/** `over` is for pages that begin with a picture: the header lies on it and gets its own ground further down. */
export function SiteHeader({ over = false }: { over?: boolean }) {
  return (
    <>
      <SkipLink className={s.skip} />
      <header className={s.header} data-over={over}>
        <Link href="/" className={s.home} aria-label="vstretch, home"><Wordmark x={18} /></Link>
        <nav aria-label="Main" className={s.nav}>
          <Link href={changelogEndpoint}>Changelog</Link>
          <a href={repository}>GitHub</a>
          <Link href={downloadEndpoint} className={s.download}>Download</Link>
        </nav>
      </header>
    </>
  );
}
