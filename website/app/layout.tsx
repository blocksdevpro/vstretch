import type { Metadata, Viewport } from "next";
import { Inter } from "next/font/google";
import { Analytics } from "@vercel/analytics/next";
import { siteUrl } from "@/lib/site";
import "./globals.css";

// The display cut at large sizes and the text cut at small ones come from one file.
const inter = Inter({ subsets: ["latin"], axes: ["opsz"], variable: "--font-inter", display: "swap" });

export const metadata: Metadata = {
  metadataBase: new URL(siteUrl),
  applicationName: "vstretch",
  openGraph: { type: "website", siteName: "vstretch", locale: "en_US" },
  twitter: { card: "summary_large_image" },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#faf9f8" },
    { media: "(prefers-color-scheme: dark)", color: "#1c1917" },
  ],
};

// Before the first paint, for button.module.css: a Windows tablet looks like a phone to the CSS.
const markWindows = 'if (navigator.userAgent.includes("Windows")) document.documentElement.dataset.windows = ""';

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en" suppressHydrationWarning>
      <head><script dangerouslySetInnerHTML={{ __html: markWindows }} /></head>
      <body className={inter.variable}>{children}<Analytics /></body>
    </html>
  );
}
