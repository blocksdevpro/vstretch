"use client";

import Link from "next/link";
import type { ComponentProps } from "react";

/** A link to a place on the same page, which glides there. Only for the jump:
    with smooth scrolling on all the time, going back would glide too. */
export function JumpLink({ onClick, ...props }: ComponentProps<typeof Link>) {
  return (
    <Link
      {...props}
      onClick={(event) => {
        onClick?.(event);
        if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
        const { style } = document.documentElement;
        style.scrollBehavior = "smooth";
        const done = () => {
          style.scrollBehavior = "";
          window.clearTimeout(timer);
          removeEventListener("scrollend", done);
        };
        const timer = window.setTimeout(done, 1500);
        addEventListener("scrollend", done);
      }}
    />
  );
}
