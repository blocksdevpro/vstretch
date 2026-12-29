"use client";

/** Moves the focus itself: an address with #main in the history would be one the router doesn't know when the visitor goes back. */
export function SkipLink({ className }: { className?: string }) {
  return (
    <a
      href="#main"
      className={className}
      onClick={(event) => {
        event.preventDefault();
        const main = document.getElementById("main")!;
        main.tabIndex = -1;
        main.focus();
      }}
    >
      Skip to content
    </a>
  );
}
