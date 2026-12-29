import Link from "next/link";
import { PageTransition } from "@/components/page-transition";
import { Install } from "@/components/sections/install";
import { Questions } from "@/components/sections/questions";
import { Sizes } from "@/components/sections/sizes";
import { Wallpaper } from "@/components/sections/wallpaper";
import { Window } from "@/components/sections/window";
import { Works } from "@/components/sections/works";
import { SendToPc } from "@/components/send-to-pc";
import { SiteFooter } from "@/components/site-footer";
import { SiteHeader } from "@/components/site-header";
import { ScenePicture } from "@/components/stage/scene-picture";
import { Stage } from "@/components/stage/stage";
import { VstretchProvider } from "@/components/vstretch-provider";
import { pageMetadata } from "@/lib/metadata";
import { getLatestRelease } from "@/lib/release";
import { downloadEndpoint, repository } from "@/lib/site";
import button from "@/components/button.module.css";
import s from "./home.module.css";

export const metadata = pageMetadata(
  "/",
  "vstretch: stretched resolution, only while you play",
  "A free, open source Windows app that switches to your stretched resolution when VALORANT or Counter-Strike 2 opens, and back to native when you close the game.",
);

export default async function Home() {
  const release = await getLatestRelease();

  return (
    <>
      <SiteHeader over />
      <PageTransition>
        <div>
          <main id="main">
            <VstretchProvider>
              <Stage picture={<ScenePicture />}>
                <h1 id="hero-title" className={s.title}>Stretched, <br />only while you play.</h1>
                <p className={s.lead}>vstretch switches to your stretched resolution when VALORANT or <span className={s.whole}>Counter-Strike 2</span> opens, and back when you close the game.</p>
                <div className={s.actions}>
                  <Link href={downloadEndpoint} className={`${button.button} ${button.primary} ${button.pc}`}>Download for Windows</Link>
                  <SendToPc className={`${button.button} ${button.primary} ${button.phone}`} />
                  <a href={repository} className={`${button.button} ${s.quiet}`}>View source</a>
                </div>
                <p className={s.facts}>{release ? `Version ${release.version.slice(1)} for` : "For"} Windows 10 and 11</p>
              </Stage>
              <Works picture={<ScenePicture later />} wallpaper={<Wallpaper />} />
              <Window />
            </VstretchProvider>
            <Sizes />
            <Install release={release} />
            <Questions />
          </main>
          <SiteFooter />
        </div>
      </PageTransition>
    </>
  );
}
