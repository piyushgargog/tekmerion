"use client";

import { useState } from "react";
import type { Crossed } from "@/lib/crossed";
import { sampleReport } from "@/lib/sample-report";
import Phone from "./phone";
import { ThemeButton } from "./ui";
import type { Tab } from "./use-sentry";

// One phone on a small screen. On a wide one, three side by side that share the crossed out sources.
const PHONES: Tab[] = ["home", "lines", "sources"];

export default function Showcase() {
  const [crossed, setCrossed] = useState<Crossed>(new Map());
  return (
    <main className="sx showcase">
      <header className="intro">
        <div>
          <h1>Tekmerion on a phone</h1>
          <p>The mobile layout, three screens at once. They share the same sample report.</p>
        </div>
        <ThemeButton />
      </header>
      <div className="phones">
        {PHONES.map((start) => <Phone key={start} start={start} report={sampleReport} crossed={crossed} onCrossed={setCrossed} />)}
      </div>
    </main>
  );
}
