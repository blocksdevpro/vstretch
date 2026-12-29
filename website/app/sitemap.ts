import type { MetadataRoute } from "next";
import { changelogEndpoint, downloadEndpoint, privacyEndpoint, siteUrl } from "@/lib/site";

export const dynamic = "force-static";

export default function sitemap(): MetadataRoute.Sitemap {
  return ["/", downloadEndpoint, changelogEndpoint, privacyEndpoint].map((path) => ({ url: new URL(path, siteUrl).href }));
}
