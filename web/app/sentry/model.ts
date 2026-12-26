// Small helpers over the sample report, shared by the screens.
import { sourcesOf } from "@/lib/judge";
import type { Report, State } from "@/lib/types";

export const STATE_LABEL: Record<State, string> = { stands: "Stands", check: "Check", falls: "Fell" };
export const STATE_ICON = { stands: "check", check: "warn", falls: "cross" } as const;

export const sourceById = (report: Report, id: string) => report.sources.find((s) => s.id === id)!;
export const lineNumber = (report: Report, id: string) => report.lines.findIndex((l) => l.id === id) + 1;

// The lines that quote a source directly.
export const linesUsing = (report: Report, sourceId: string) =>
  report.lines.filter((l) => sourcesOf(report, l.claimIds).includes(sourceId));
