import { test } from "node:test";
import assert from "node:assert/strict";
import { judge, repairFor } from "./judge.ts";
import { sampleReport as report } from "./sample-report.ts";

const states = (...ids: string[]) => Object.fromEntries(Object.entries(judge(report, new Set(ids))).map(([k, v]) => [k, v.state]));

test("nothing crossed out: every line stands", () => {
  assert.deepEqual(states(), { a: "stands", b: "stands", c: "stands", d: "stands", e: "stands" });
});

test("a line with another independent source stays, one with none falls, one resting on it is checked", () => {
  assert.deepEqual(states("1"), { a: "stands", b: "falls", c: "check", d: "stands", e: "stands" });
});

test("a source that already counted the crossed-out one is not independent", () => {
  assert.deepEqual(states("3"), { a: "stands", b: "stands", c: "stands", d: "check", e: "falls" });
});

test("a line is only checked, not passed, when the source left is retracted", () => {
  assert.equal(states("2").a, "check");
});

test("a line that lost all its sources falls", () => {
  assert.equal(states("3", "4").d, "falls");
});

test("a repair is offered only while its own sources hold", () => {
  const line = report.lines.find((l) => l.id === "b")!;
  assert.ok(repairFor(report, line, new Set(["1"])));
  assert.equal(repairFor(report, line, new Set(["1", "3"])), null);
});

test("every claim a line or repair names exists", () => {
  const known = new Set(report.claims.map((c) => c.id));
  for (const l of report.lines) for (const id of [...l.claimIds, ...(l.repair?.claimIds ?? [])]) assert.ok(known.has(id), id);
});
