const test = require("node:test");
const assert = require("node:assert/strict");
const { SOURCES, LINES, judge, repairFor } = require("./report.js");

const states = (...n) => Object.fromEntries(Object.entries(judge(new Set(n))).map(([k, v]) => [k, v.state]));
const line = (id) => LINES.find((l) => l.id === id);

test("nothing crossed out: every line is as written", () => {
  assert.deepEqual(new Set(Object.values(states())), new Set(["same"]));
});
test("crossing the retracted paper: one falls, one needs checking, the rest hold", () => {
  assert.deepEqual(states(1), { a: "stands", b: "falls", c: "check", d: "same", e: "same" });
});
test("a line left with only a retracted paper needs checking", () => {
  assert.equal(states(2).a, "check");
  assert.match(judge(new Set([2])).a.why, /retracted/);
});
test("two sources count as one when one already includes the other", () => {
  assert.equal(states(3).d, "check");
  assert.equal(states(4).d, "stands");
});
test("a line falls only when all its sources are gone", () => {
  assert.equal(states(1, 2).a, "falls");
  assert.equal(states(3, 4).d, "falls");
});
test("crossing everything leaves nothing standing", () => {
  const all = Object.values(states(1, 2, 3, 4));
  assert.ok(all.every((s) => s === "falls" || s === "check"));
});
test("a repair is offered only while every source it needs is still there", () => {
  assert.ok(repairFor(line("b"), new Set([1])));
  assert.equal(repairFor(line("b"), new Set([1, 2])), null);
  assert.equal(repairFor(line("b"), new Set([1, 3])), null);
  assert.equal(repairFor(line("e"), new Set([3])), null);
});
test("every source and line that is named exists, and no repair uses a retracted paper", () => {
  for (const l of LINES) {
    for (const n of [...(l.from || []), ...(l.repair?.from || [])]) assert.ok(SOURCES[n], `${l.id} names source ${n}`);
    for (const k of l.restsOn || []) assert.ok(line(k), `${l.id} rests on ${k}`);
    for (const n of l.repair?.from || []) assert.ok(!SOURCES[n].flag);
  }
});
