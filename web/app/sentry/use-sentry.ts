"use client";

import { useRef, useState } from "react";
import { toggleSource, type Crossed } from "@/lib/crossed";
import { judge } from "@/lib/judge";
import type { Report, State } from "@/lib/types";
import type { AgentsView } from "./agents";
import type { Mode } from "./control";
import { lineNumber } from "./model";

export type Tab = "home" | "report" | "lines" | "sources" | "agents";
export type Sheet = { kind: "source"; id: string } | { kind: "alerts" } | null;
export type Toast = { key: number; state: State; title: string; text: string } | null;

// What one screen is showing and what you can do on it. The phone and web layouts share it.
export function useSentry(report: Report, crossed: Crossed, onCrossed: (next: Crossed) => void, start: Tab) {
  const [tab, setTab] = useState<Tab>(start);
  const [source, setSource] = useState(report.sources[0].id);
  const [line, setLine] = useState(report.lines[1].id);
  const [mode, setMode] = useState<Mode>("bulb");
  const [run, setRun] = useState<AgentsView>({ tab: "activity", step: 0, playing: false });
  const [sheet, setSheet] = useState<Sheet>(null);
  const [live, setLive] = useState<string | null>(null);
  const [asked, setAsked] = useState(true); // the "retracted source" question on the full screen view
  const [toast, setToast] = useState<Toast>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const verdicts = judge(report, crossed);
  const hit = report.lines.filter((l) => verdicts[l.id].state !== "stands");

  // Every change goes through here, so the screen can tell you what it did.
  function change(next: Crossed) {
    const before = judge(report, crossed);
    const after = judge(report, next);
    const moved = report.lines.filter((l) => before[l.id].state !== after[l.id].state);
    const worst = moved.find((l) => after[l.id].state === "falls") ?? moved[0];
    onCrossed(next);
    if (!worst) return;
    const state = after[worst.id].state;
    clearTimeout(timer.current);
    setToast({
      key: (toast?.key ?? 0) + 1,
      state,
      title: `Line ${lineNumber(report, worst.id)} ${state === "falls" ? "fell" : state === "check" ? "needs a check" : "stands again"}`,
      text: after[worst.id].why || "Its proof is back",
    });
    timer.current = setTimeout(() => setToast(null), 2600);
  }

  function toggle(id: string) {
    change(toggleSource(crossed, id));
  }

  function openLine(id: string) {
    setLine(id);
    setMode("bulb");
    setTab("lines");
  }

  function openLive(id: string) {
    setLive(id);
    setAsked(true);
  }

  return {
    report, crossed, verdicts, hit, change, toggle, openLine, openLive,
    tab, setTab, source, setSource, line, setLine, mode, setMode, run, setRun,
    sheet, setSheet, live, setLive, asked, setAsked, toast,
  };
}
export type Sentry = ReturnType<typeof useSentry>;
