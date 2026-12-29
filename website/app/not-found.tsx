import type { Metadata } from "next";
import Link from "next/link";
import { PageTransition } from "@/components/page-transition";
import { SiteFooter } from "@/components/site-footer";
import { SiteHeader } from "@/components/site-header";
import button from "@/components/button.module.css";
import section from "@/components/section.module.css";
import s from "./not-found.module.css";

export const metadata: Metadata = { title: "Page not found · vstretch", description: "There is no page at this address." };

export default function NotFound() {
  return (
    <>
      <SiteHeader over />
      <PageTransition>
        <div>
          <main id="main" className={s.yard}>
            <picture>
              <source type="image/avif" media="(prefers-color-scheme: dark)" srcSet="/scene/empty-dark-1600.avif 1600w, /scene/empty-dark-2560.avif 2560w" sizes="296vh" />
              <img src="/scene/empty-light-1600.avif" srcSet="/scene/empty-light-1600.avif 1600w, /scene/empty-light-2560.avif 2560w" sizes="296vh" width={2560} height={864} alt="" draggable={false} />
            </picture>
            <div className={section.shade} />
            <div className={s.words}>
              <h1>Nobody here.</h1>
              <p>And no page either. The address may be wrong, or the page has moved.</p>
              <Link href="/" className={`${button.button} ${button.primary}`}>Go to the homepage</Link>
            </div>
          </main>
          <SiteFooter />
        </div>
      </PageTransition>
    </>
  );
}
