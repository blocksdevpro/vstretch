import { ViewTransition, type ReactNode } from "react";

/** Goes around what changes from page to page. The header and the timing are in globals.css. */
export function PageTransition({ children }: { children: ReactNode }) {
  return <ViewTransition enter="page-in" exit="page-out" default="none">{children}</ViewTransition>;
}
