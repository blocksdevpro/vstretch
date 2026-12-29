import type { ReactNode } from "react";
import { PageTransition } from "./page-transition";
import { SiteFooter } from "./site-footer";
import { SiteHeader } from "./site-header";
import s from "./page.module.css";

/** Header, content and footer of every page but the first one. */
export function Page({ children }: { children: ReactNode }) {
  return (
    <>
      <SiteHeader />
      <PageTransition>
        <div className={s.frame}>
          <main id="main" className={s.main}>{children}</main>
          <SiteFooter />
        </div>
      </PageTransition>
    </>
  );
}
