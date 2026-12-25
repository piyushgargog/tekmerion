// A MOCK run, written by hand so the live view can be built before the agents are connected.
// No agent ran. Each entry is what the loop would save after one step.
import type { Run, RunClaim, RunLine, RunSource } from "./run.ts";
import { sampleReport } from "./sample-report.ts";

const CLAIM_TEXT: Record<string, string> = {
  wang: "ChatGPT has a large positive effect on learning.",
  kestin: "An AI tutor helped students learn more in less time.",
  "bastani-raise": "GPT-4 raised practice scores while students had it.",
  "bastani-drop": "Scores dropped once a plain chatbot was taken away.",
  llama: "Across maths studies, AI had a positive effect.",
};

// The retraction isn't known yet when the first report is written: the real Writer never cites a retracted source.
const sources: RunSource[] = sampleReport.sources.map((s) => ({ id: s.id, title: s.name, retracted: false }));
const found: RunClaim[] = sampleReport.claims.map((c) => ({ id: c.id, text: CLAIM_TEXT[c.id], quote: c.quote, source_id: c.sourceId, review: null }));
const checked: RunClaim[] = found.map((c) => ({ ...c, review: { verdict: "supported", origin: null, disputed_by: [] } }));
const written: RunLine[] = sampleReport.lines.map((l) => ({ id: l.id, text: l.text, claims: l.claimIds, rests_on: [], linked_by: "agent" }));
const linked: RunLine[] = written.map((l) => ({ ...l, rests_on: sampleReport.lines.find((x) => x.id === l.id)!.restsOn ?? [] }));

const fallen = sampleReport.lines.find((l) => l.id === "b")!;
const repaired: RunLine[] = linked.map((l) => (l.id === "b" ? { ...l, text: fallen.repair!.text, claims: fallen.repair!.claimIds } : l));
const retracted: RunSource[] = sources.map((s) => ({ ...s, retracted: s.id === "1" }));

const plan = [
  "Find studies on how ChatGPT affects learning.",
  "Find trials of AI tutors against normal classes.",
  "Find what happens to scores when the AI is taken away.",
];
const start: Run = {
  id: "mock", question: sampleReport.question, plan, state: "awaiting_approval",
  targets: [], repair: [], crossed_out: [], tries: 0, sources: [], claims: [], lines: [],
};
const searching: Run = { ...start, state: { working: "search" }, targets: plan };
const checking: Run = { ...searching, state: { working: "check" }, sources, claims: found };
const writing: Run = { ...checking, state: { working: "write" }, claims: checked };
const linking: Run = { ...writing, state: { working: "link" }, lines: written };
const done: Run = { ...linking, state: "done", lines: linked };
// The user crosses out source (1). Only the line that fell goes back to search.
const again: Run = { ...done, state: { working: "search" }, targets: [fallen.text], repair: ["b"], crossed_out: ["1"] };
const recheck: Run = { ...again, state: { working: "check" }, sources: retracted };
const rewrite: Run = { ...recheck, state: { working: "write" } };
const relink: Run = { ...rewrite, state: { working: "link" }, lines: repaired };
const redone: Run = { ...relink, state: "done", repair: [] };

export const sampleRun: Run[] = [start, searching, checking, writing, linking, done, again, recheck, rewrite, relink, redone];
