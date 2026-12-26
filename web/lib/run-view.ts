// Turns saved steps into what the screen says. It reads only the run, so a live run,
// a saved run and the mock all play the same way.
import type { Run, RunClaim, RunLine, RunSource, Stage } from "./run.ts";

export const AGENTS = ["Planner", "Discovery", "Extractor", "Skeptic", "Writer", "Analyst"] as const;
export type Agent = (typeof AGENTS)[number];

const WHO: Record<Stage, Agent[]> = { search: ["Discovery", "Extractor"], check: ["Skeptic"], write: ["Writer"], link: ["Analyst"] };

export type Moment = { active: Agent[]; headline: string; items: string[] };

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
const numbers = (run: Run, ids: string[]) => ids.map((id) => run.lines.findIndex((l) => l.id === id) + 1).join(", ");

// The claims the Writer may use: supported by their quote, from a source that is neither retracted nor crossed
// out. The same rule as usable() in crates/agents/src/writer.rs.
export function usableClaims(run: Run): RunClaim[] {
  const out = new Set([...run.crossed_out, ...run.sources.filter((s) => s.retracted).map((s) => s.id)]);
  return run.claims.filter((c) => c.review?.verdict === "supported" && !out.has(c.source_id));
}

export function describe(run: Run): Moment {
  const { state } = run;
  if (state === "awaiting_approval") {
    return { active: ["Planner"], headline: `The plan has ${plural(run.plan.length, "part")}. Waiting for you to approve it.`, items: run.plan };
  }
  if (state === "done") {
    return { active: [], headline: `Done. The report has ${plural(run.lines.length, "line")}.`, items: [] };
  }
  if ("ask_user" in state) {
    return { active: WHO[state.ask_user.stage], headline: "Stuck, and needs you.", items: [state.ask_user.problem] };
  }
  const repairing = run.repair.length > 0;
  switch (state.working) {
    case "search":
      return { active: WHO.search, headline: repairing ? "Looking for new proof" : "Looking for papers and quotes", items: run.targets };
    case "check": {
      const open = run.claims.filter((c) => !c.review);
      return {
        active: WHO.check,
        headline: open.length ? `Checking ${plural(open.length, "claim")} against their sources` : "Every claim already has a check",
        items: open.map((c) => c.text),
      };
    }
    case "write": {
      if (repairing) return { active: WHO.write, headline: `Rewriting line ${numbers(run, run.repair)}`, items: run.targets };
      const claims = usableClaims(run);
      return { active: WHO.write, headline: `Writing from ${plural(claims.length, "checked claim")}`, items: claims.map((c) => c.text) };
    }
    case "link":
      return { active: WHO.link, headline: "Mapping what each line rests on", items: run.lines.map((l) => l.text) };
  }
}

export type CrossOut = { before: Run; sources: RunSource[]; fallen: RunLine[] };

// The latest cross-out up to this step, or null if nothing has been crossed out.
export function lastCrossOut(steps: Run[], index: number): CrossOut | null {
  for (let i = index; i > 0; i--) {
    const fresh = steps[i].crossed_out.filter((id) => !steps[i - 1].crossed_out.includes(id));
    if (!fresh.length) continue;
    return {
      before: steps[i - 1],
      sources: fresh.map((id) => steps[index].sources.find((s) => s.id === id)!),
      fallen: steps[i - 1].lines.filter((l) => steps[i].repair.includes(l.id)),
    };
  }
  return null;
}

export type LineStatus = "repairing" | "new" | "check" | "plain";

export function lineStatus(run: Run, crossOut: CrossOut | null, line: RunLine): LineStatus {
  if (run.repair.includes(line.id) && crossOut?.before.lines.some((l) => l.id === line.id && l.text === line.text)) return "repairing";
  if (!crossOut) return "plain";
  const rewritten = (id: string) => crossOut.fallen.some((l) => l.id === id);
  if (rewritten(line.id)) return "new";
  return line.rests_on.some(rewritten) ? "check" : "plain";
}
