import { Fragment, type ReactNode } from "react";
import { Versions } from "@/components/changelog/versions";
import { Page } from "@/components/page";
import { readChangelog } from "@/lib/changelog";
import { pageMetadata } from "@/lib/metadata";
import { getLatestRelease } from "@/lib/release";
import { changelogEndpoint, repository } from "@/lib/site";
import page from "@/components/page.module.css";
import section from "@/components/section.module.css";
import s from "./changelog.module.css";

export const metadata = pageMetadata(changelogEndpoint, "Changelog · vstretch", "What changed in each release of vstretch, the stretched resolution app for Windows.");

/** The little Markdown the changelog uses: `code`, **bold** and [links](https://…). */
function inline(text: string): ReactNode {
  return text.split(/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\(https:[^)\s]+\))/).map((part, index) => {
    if (index % 2 === 0) return <Fragment key={index}>{part}</Fragment>;
    if (part.startsWith("`")) return <code key={index}>{part.slice(1, -1)}</code>;
    if (part.startsWith("**")) return <strong key={index}>{part.slice(2, -2)}</strong>;
    const [, label, href] = /^\[(.+)\]\((.+)\)$/.exec(part)!;
    return <a key={index} className={section.link} href={href}>{label}</a>;
  });
}

const readable = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

export default async function Changelog() {
  const [releases, published] = await Promise.all([readChangelog(), getLatestRelease()]);
  const latest = published?.version.slice(1) ?? releases[0]?.version;

  return (
    <Page>
      <h1 className={page.title}>Changelog</h1>
      <p className={section.lead}>What changed in each release.</p>
      <div className={s.columns}>
        <Versions versions={releases.map(({ version }) => version)} />
        <div>
          {releases.map(({ version, date, intro, groups }) => (
            <article key={version} id={`v${version}`} aria-labelledby={`title-${version}`} className={s.release}>
              <header>
                <h2 id={`title-${version}`}>{version}</h2>
                {version === latest && <span className={section.chip}>Latest</span>}
                <p><time dateTime={date}>{readable.format(new Date(date))}</time><a className={section.link} href={`${repository}/releases/tag/v${version}`} aria-label={`${version} on GitHub`}>On GitHub</a></p>
              </header>
              {intro && <p className={s.intro}>{inline(intro)}</p>}
              {groups.map(({ heading, items }) => (
                <section key={heading} aria-label={`${heading} in ${version}`} className={s.group}>
                  <h3>{heading}</h3>
                  <ul>{items.map((item) => <li key={item}>{inline(item)}</li>)}</ul>
                </section>
              ))}
            </article>
          ))}
        </div>
      </div>
    </Page>
  );
}
