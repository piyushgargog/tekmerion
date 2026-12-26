import { test } from "node:test";
import assert from "node:assert/strict";
import { describe, lastCrossOut, lineStatus } from "./run-view.ts";
import { sampleRun as steps } from "./sample-run.ts";

test("each step names who is working", () => {
  assert.deepEqual(steps.map((s) => describe(s).active.join("+")), [
    "Planner", "Discovery+Extractor", "Skeptic", "Writer", "Analyst", "",
    "Discovery+Extractor", "Skeptic", "Writer", "Analyst", "",
  ]);
});

test("a cross-out shows the source, the line that fell and the new search", () => {
  assert.equal(lastCrossOut(steps, 5), null);
  const out = lastCrossOut(steps, 6)!;
  assert.deepEqual(out.sources.map((s) => s.id), ["1"]);
  assert.deepEqual(out.fallen.map((l) => l.id), ["b"]);
  assert.deepEqual(steps[6].targets, [out.fallen[0].text]);
});

test("the fallen line is repaired, and the line resting on it is checked", () => {
  const at = (i: number, id: string) => lineStatus(steps[i], lastCrossOut(steps, i), steps[i].lines.find((l) => l.id === id)!);
  assert.equal(at(6, "b"), "repairing");
  assert.equal(at(10, "b"), "new");
  assert.equal(at(10, "c"), "check");
  assert.equal(at(10, "a"), "plain");
});

test("the repaired line does not rest on the crossed-out source", () => {
  const end = steps.at(-1)!;
  const line = end.lines.find((l) => l.id === "b")!;
  for (const id of line.claims) assert.ok(!end.crossed_out.includes(end.claims.find((c) => c.id === id)!.source_id));
});

test("a stuck run says what went wrong", () => {
  const stuck = { ...steps[1], state: { ask_user: { stage: "search" as const, problem: "no paper found" } } };
  assert.deepEqual(describe(stuck), { active: ["Discovery", "Extractor"], headline: "Stuck, and needs you.", items: ["no paper found"] });
});

test("the Writer counts only claims it may use", () => {
  const writing = steps[3];
  const [a, b, c, ...rest] = writing.claims;
  const run = {
    ...writing,
    // (1) is retracted and (2) is crossed out; one claim from (3) failed its check and one was never checked.
    sources: writing.sources.map((s) => ({ ...s, retracted: s.id === "1" })),
    crossed_out: ["2"],
    claims: [a, b, { ...c, review: { verdict: "not_supported" as const, origin: null, disputed_by: [] } }, { ...rest[0], review: null }, rest[1]],
  };
  assert.equal(describe(run).headline, "Writing from 1 checked claim");
  assert.deepEqual(describe(run).items, [rest[1].text]);
});
