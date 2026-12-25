"use client";

import { useState } from "react";
import { sampleReport } from "@/lib/sample-report";
import Phone from "./phone";
import type { Tab } from "./use-sentry";

// The app. It has the phone layout for now.
export default function App({ start }: { start: Tab }) {
  const [crossed, setCrossed] = useState<Set<string>>(new Set());
  return (
    <div className="sx mobile">
      <Phone report={sampleReport} crossed={crossed} onCrossed={setCrossed} start={start} />
    </div>
  );
}
