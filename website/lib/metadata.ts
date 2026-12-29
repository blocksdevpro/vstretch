import type { Metadata } from "next";

const image = { url: "/share.jpg", width: 1200, height: 630, alt: "An opponent in a stone yard, 33% wider than normal, next to the words: Stretched, only while you play." };

/** Title, description and canonical address of a page, the same for search and for shared links. */
export function pageMetadata(path: string, title: string, description: string): Metadata {
  return {
    title,
    description,
    alternates: { canonical: path },
    openGraph: { title, description, url: path, type: "website", siteName: "vstretch", locale: "en_US", images: [image] },
    twitter: { card: "summary_large_image", title, description, images: [image] },
  };
}
