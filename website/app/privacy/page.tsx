import { Page } from "@/components/page";
import { pageMetadata } from "@/lib/metadata";
import { privacyEndpoint, repository } from "@/lib/site";
import page from "@/components/page.module.css";
import section from "@/components/section.module.css";
import s from "./privacy.module.css";

export const metadata = pageMetadata(privacyEndpoint, "Privacy · vstretch", "What vstretch keeps on your PC, the anonymous usage data it shares, how to turn that off, and what this website counts.");

/** The same list as in the repository's README. Change them together. */
const SENT = [
  { when: "Always, with everything below", what: "A random ID made on your PC, the time, the vstretch and Windows versions, the country and language set in Windows, your graphics card’s brand, and your native size and refresh rate" },
  { when: "vstretch is installed, updated, or running that day", what: "The version before, whether each setting is on or off, your stretch size and rate, and whether the hotkey is the default one" },
  { when: "The screen stretches or goes native", what: "The size and rate, what caused it, for which of the two games, how long switching took, and how long it stayed stretched" },
  { when: "VALORANT or Counter-Strike 2 opens or closes", what: "Which of the two, for how long, and whether the screen was stretched" },
  { when: "You open the window or change a setting", what: "Which setting, and its new value. A hotkey is only sent as “default” or “custom”" },
  { when: "Something goes wrong", what: "Which message you saw, such as “Can’t use 1440 × 1080”, the version that couldn’t be installed, or the place in the source code where vstretch crashed and how long it had been running" },
];

export default function Privacy() {
  return (
    <Page>
      <h1 className={page.title}>Privacy</h1>
      <p className={section.lead}>vstretch has no accounts and no ads. The app shares anonymous usage data, which you can turn off. This website counts visits without cookies.</p>
      <div className={s.parts}>
        <section aria-labelledby="on-your-pc">
          <h2 id="on-your-pc">On your PC</h2>
          <div>
            <p>vstretch keeps your settings in <code>%APPDATA%\vstretch\config.toml</code>. Next to it is a short-lived recovery record, which brings your display back if the app is interrupted.</p>
            <p>To know when to stretch, it checks whether VALORANT or Counter-Strike 2 is running and in front.</p>
          </div>
        </section>
        <section aria-labelledby="usage-data">
          <h2 id="usage-data">Anonymous usage data</h2>
          <div>
            <p>The app shares anonymous usage data, which shows what works on which hardware and what to fix first. <strong>It is on by default.</strong></p>
            <p>To stop it, turn off <strong>Share anonymous usage</strong> on the General page. That also deletes what was collected on your PC, and the ID.</p>
            <dl className={s.sent}>
              {SENT.map(({ when, what }) => <div key={when}><dt>{when}</dt><dd>{what}</dd></div>)}
            </dl>
            <p>It never sends your name, your Windows or game account, file names, other apps, the keys of your hotkey, or the text of errors.</p>
            <p>The data goes to <a className={section.link} href="https://posthog.com/privacy">PostHog</a> in the US, without a profile of you. PostHog sees your IP address, like any website you visit, and vstretch asks it not to look up where that is.</p>
            <p>You can read what is waiting to be sent in <code>%APPDATA%\vstretch\usage.json</code>, and <a className={section.link} href={`${repository}/tree/main/crates/core/src/analytics`}>the code that sends it</a>. If you build vstretch yourself, it shares nothing, because the PostHog key isn’t in the repository.</p>
          </div>
        </section>
        <section aria-labelledby="updates">
          <h2 id="updates">Updates</h2>
          <div>
            <p>The app contacts <code>api.github.com</code> to see if there is a new version, and downloads it from <code>github.com</code> when you say so. The installer gets the same file from GitHub and checks its SHA-256.</p>
            <p>GitHub sees your IP address too, and the version of vstretch that asks.</p>
          </div>
        </section>
        <section aria-labelledby="this-website">
          <h2 id="this-website">This website</h2>
          <div>
            <p>We use Vercel Web Analytics to see how many people visit and which pages they open. It uses no cookies. For each page view it stores the time, the address of the page, the page you came from, your rough location, and your browser, system and type of device.</p>
            <p>To count a visitor once, Vercel makes a code from the request and throws it away within 24 hours. The numbers we see are not tied to you or your IP address. <a className={section.link} href="https://vercel.com/docs/analytics/privacy-policy">How Vercel handles this</a></p>
            <p>The download count at the bottom of each page comes from GitHub, straight to your browser. <a className={section.link} href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub’s privacy statement</a> covers that, and every link to GitHub you open.</p>
          </div>
        </section>
        <section aria-labelledby="questions">
          <h2 id="questions">Questions</h2>
          <div>
            <p><a className={section.link} href={`${repository}/issues`}>Ask on GitHub</a>. If something here changes, you will read it on this page.</p>
            <p>Last changed on <time dateTime="2026-12-29">29 December 2026</time>.</p>
          </div>
        </section>
      </div>
    </Page>
  );
}
