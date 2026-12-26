import { test } from "node:test";
import assert from "node:assert/strict";
import { crossOut, keepSources, toggleSource, type Crossed } from "./crossed.ts";
import { sampleReport as report } from "./sample-report.ts";

const all = report.sources.map((s) => s.id);
const gone = (crossed: Crossed) => [...crossed.keys()].sort();

test("a slider never brings back a source the user crossed out", () => {
  const mine = toggleSource(new Map(), "3");
  for (let keep = 0; keep <= all.length; keep++) assert.ok(keepSources(report, mine, all, keep).has("3"), `keep ${keep}`);
});

test("a slider counts only the sources the user left in", () => {
  const mine = toggleSource(new Map(), "3");
  assert.deepEqual(gone(keepSources(report, mine, all, 2)), ["1", "3"]);
  assert.deepEqual(gone(keepSources(report, mine, all, 4)), ["3"]);
});

test("a slider brings back what it crossed out itself, weakest last", () => {
  const down = keepSources(report, new Map(), all, 0);
  assert.deepEqual(gone(down), all);
  assert.deepEqual(gone(keepSources(report, down, all, 3)), ["1"]); // (1) was retracted
  assert.deepEqual(gone(keepSources(report, down, all, 4)), []);
});

test("the user can bring back a source a slider crossed out, and cross out one more", () => {
  const down = keepSources(report, new Map(), all, 3);
  assert.deepEqual(gone(toggleSource(down, "1")), []);
  // Naming a source the slider had taken makes it the user's.
  assert.ok(keepSources(report, crossOut(down, ["1"]), all, 4).has("1"));
});
