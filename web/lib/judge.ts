// What falls when sources are crossed out. Plain code, no AI.
// The same rule as prototype/report.js. Once the backend has it (#4), ask the backend instead.
import type { Line, Report, Verdict } from "./types.ts";

// The crossed out source ids: a set, or the map in crossed.ts.
type Has = Pick<ReadonlySet<string>, "has">;

export function sourcesOf(report: Report, claimIds: string[]): string[] {
  return [...new Set(claimIds.map((id) => report.claims.find((c) => c.id === id)!.sourceId))];
}

const list = (ids: string[]) => ids.map((i) => `(${i})`).join(" and ");

function fromSources(report: Report, line: Line, crossed: Has): Verdict {
  const all = sourcesOf(report, line.claimIds);
  const left = all.filter((id) => !crossed.has(id));
  const gone = all.filter((id) => crossed.has(id));
  if (!gone.length) return { state: "stands", changed: false, why: line.note ?? "" };
  if (!left.length) return { state: "falls", changed: true, why: all.length > 1 ? "Lost all its sources" : "Lost its only source" };

  const source = (id: string) => report.sources.find((s) => s.id === id)!;
  if (left.every((id) => source(id).retracted)) {
    return { state: "check", changed: true, why: `Only ${list(left)} left, and it was retracted` };
  }
  // A source that already counted a crossed-out one is not independent proof.
  if (left.every((id) => source(id).includes?.some((k) => gone.includes(k)))) {
    return { state: "check", changed: true, why: `Only ${list(left)} left, and it counted ${list(gone)} too` };
  }
  return { state: "stands", changed: true, why: `${list(left)} still backs it` };
}

export function judge(report: Report, crossed: Has): Record<string, Verdict> {
  const out: Record<string, Verdict> = {};
  const visit = (id: string): Verdict => {
    if (out[id]) return out[id];
    const line = report.lines.find((l) => l.id === id)!;
    out[id] = { state: "stands", changed: false, why: "" }; // stops two lines that rest on each other looping
    const own = line.claimIds.length ? fromSources(report, line, crossed) : out[id];
    const bad = (line.restsOn ?? []).map(visit).filter((v) => v.state !== "stands");
    out[id] = own.state === "stands" && bad.length
      ? { state: "check", changed: true, why: "Rests on a line that " + (bad.some((v) => v.state === "falls") ? "fell" : "needs checking") }
      : own;
    return out[id];
  };
  report.lines.forEach((l) => visit(l.id));
  return out;
}

// The new line for a fallen one, or null if a source it needs is crossed out or retracted.
export function repairFor(report: Report, line: Line, crossed: Has): Line["repair"] | null {
  if (!line.repair) return null;
  const unusable = sourcesOf(report, line.repair.claimIds).some((id) => crossed.has(id) || report.sources.find((s) => s.id === id)!.retracted);
  return unusable ? null : line.repair;
}
