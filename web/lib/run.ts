// What the agents save after every step. Copied from crates/agents (record.rs and run.rs, PR #25,
// not merged yet). Change this file when those types change.
export type Stage = "search" | "check" | "write" | "link";
export type RunState = "awaiting_approval" | "done" | { working: Stage } | { ask_user: { stage: Stage; problem: string } };

export type RunSource = { id: string; title: string; retracted: boolean };
export type Review = { verdict: "supported" | "not_supported" | "unclear"; origin: string | null; disputed_by: string[] };
export type RunClaim = { id: string; text: string; quote: string; source_id: string; review: Review | null };
export type RunLine = { id: string; text: string; claims: string[]; rests_on: string[]; linked_by: "agent" | "user" };

export type Run = {
  id: string;
  question: string;
  plan: string[];
  state: RunState;
  targets: string[]; // what to search for now
  repair: string[]; // ids of the lines being repaired
  crossed_out: string[]; // source ids the user crossed out
  tries: number;
  sources: RunSource[];
  claims: RunClaim[];
  lines: RunLine[];
};
