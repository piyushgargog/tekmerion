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

// Retracted sources go first, so turning a dial down drops the weakest proof first.
export const weakestFirst = (report: Report, ids: string[]) =>
  [...ids].sort((a, b) => Number(!!sourceById(report, b).retracted) - Number(!!sourceById(report, a).retracted));

// Keeps `keep` of these sources and crosses out the rest; other sources stay as they were.
export function keepSources(report: Report, crossed: ReadonlySet<string>, ids: string[], keep: number) {
  const next = new Set(crossed);
  weakestFirst(report, ids).forEach((id, i) => (i < ids.length - keep ? next.add(id) : next.delete(id)));
  return next;
}
