"use client";

import { useState, useSyncExternalStore } from "react";
import type { Crossed } from "@/lib/crossed";
import { sampleReport } from "@/lib/sample-report";
import Phone from "./phone";
import type { Tab } from "./use-sentry";
import Web from "./web";

// Keep in step with the width in sentry.css.
const SMALL = "(max-width: 899px), (max-height: 520px)";

const watch = (changed: () => void) => {
  const query = matchMedia(SMALL);
  query.addEventListener("change", changed);
  return () => query.removeEventListener("change", changed);
};

// One app, two layouts: the phone one on small screens, the web one otherwise.
export default function App({ start }: { start: Tab }) {
  const [crossed, setCrossed] = useState<Crossed>(new Map());
  const small = useSyncExternalStore(watch, () => matchMedia(SMALL).matches, () => false);
  const Layout = small ? Phone : Web;
  return (
    <div className={`sx ${small ? "mobile" : "desktop"}`}>
      <Layout report={sampleReport} crossed={crossed} onCrossed={setCrossed} start={start} />
    </div>
  );
}
