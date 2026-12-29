"use client";

import { createContext, use, type ReactNode } from "react";
import { useVstretch, type Vstretch } from "./stage/use-vstretch";

const App = createContext<Vstretch | null>(null);

/** One pretend vstretch for the whole landing page: a size picked further down is the one the first screen uses. */
export function VstretchProvider({ children }: { children: ReactNode }) {
  return <App value={useVstretch()}>{children}</App>;
}

export function useApp() {
  const app = use(App);
  if (!app) throw new Error("useApp needs a VstretchProvider around it");
  return app;
}
