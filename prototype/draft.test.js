const test = require("node:test");
const assert = require("node:assert/strict");
const d = require("./draft.js");

const reply = (message, status = 200, headers = {}) => ({ ok: status < 300, status, headers: new Headers(headers), json: async () => ({ message }) });
const quick = { wait: async () => {} };
const found = (o) => new Map(Object.entries(o).map(([n, status]) => [+n, { status }]));

test("finds DOIs in the ways people write them", () => {
  assert.equal(d.findDoi("https://doi.org/10.1057/s41599-025-04787-y."), "10.1057/s41599-025-04787-y");
  assert.equal(d.findDoi("Lancet (doi: 10.1016/S0140-6736(97)11096-0)."), "10.1016/s0140-6736(97)11096-0");
  assert.equal(d.findDoi("[doi:10.1000/ab]"), "10.1000/ab");
  assert.equal(d.findDoi("No identifier here, 2025"), null);
});
test("reads numbered and wrapped reference lists", () => {
  const r = d.parseRefs("[1] First paper.\n    https://doi.org/10.1000/a\n[2] Second 10.1000/b\n[3] Third");
  assert.deepEqual(r.map((x) => [x.n, x.doi]), [[1, "10.1000/a"], [2, "10.1000/b"], [3, null]]);
});
test("reads citation lists and ranges", () => {
  assert.deepEqual(d.citesIn("A [1], b [2, 3] and c [5–7].", "square"), [1, 2, 3, 5, 6, 7]);
  assert.deepEqual(d.citesIn("A study (2025) said so (4).", "round"), [4]);
});
test("round brackets count only when no square ones are used", () => {
  assert.deepEqual(d.parseDraft("In 12 (12) classes it helped [1].\nReferences\n[1] x").lines[0].cites, [1]);
});
test("splits sentences without breaking on short forms", () => {
  assert.deepEqual(d.sentences("Kestin et al. found gains [2]. Others disagree. See Fig. 2 for more."), ["Kestin et al. found gains [2].", "Others disagree.", "See Fig. 2 for more."]);
});
test("a citation after the full stop stays with its own line", () => {
  assert.deepEqual(d.sentences("It helps. [1] It can hurt. [2, 3] Nobody knows."), ["It helps. [1]", "It can hurt. [2, 3]", "Nobody knows."]);
});
test("finds the references without a heading", () => {
  const r = d.parseDraft("It helps [1].\n\n[1] Paper 10.1000/a");
  assert.equal(r.lines.length, 1);
  assert.equal(r.refs[0].doi, "10.1000/a");
});
test("reads Crossref notices, including its spelling slips", () => {
  const n = (...t) => d.readNotice({ "updated-by": t.map((type) => ({ type })) });
  assert.equal(n("correction", "retraction"), "retracted");
  assert.equal(n("retration"), "retracted");
  assert.equal(n("Withdrawal"), "retracted");
  assert.equal(n("expression_of_concern"), "concern");
  assert.equal(n("partial_retraction"), "concern");
  assert.equal(n("erratum"), "corrected");
  assert.equal(n("new_version"), "none");
  assert.equal(d.readNotice({ title: ["RETRACTED ARTICLE: Something"] }), "retracted");
  assert.equal(d.readNotice({ title: ["Why papers are retracted"] }), "none");
});
test("a failed look-up is never shown as fine", async () => {
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => reply(null, 404) })).status, "unknown");
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => { throw new TypeError("offline"); } })).status, "unknown");
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => reply(null, 500) })).status, "unknown");
});
test("waits and tries again when Crossref says slow down", async () => {
  let calls = 0; const waits = [];
  const r = await d.lookUp("10.1000/a", { wait: async (ms) => waits.push(ms), get: async () => (++calls === 1 ? reply(null, 429, { "retry-after": "3" }) : reply({ title: ["x"] })) });
  assert.equal(r.status, "none");
  assert.deepEqual(waits, [3000]);
});
test("asks once per DOI, stops at the limit, and encodes the DOI", async () => {
  const urls = [];
  const refs = [{ n: 1, doi: "10.1000/a(1)" }, { n: 2, doi: "10.1000/a(1)" }, { n: 3, doi: null }, ...Array.from({ length: 60 }, (_, i) => ({ n: i + 4, doi: "10.1000/x" + i }))];
  const out = await d.checkRefs(refs, { ...quick, get: async (u) => { urls.push(u); return reply({ title: ["x"] }); } });
  assert.equal(urls.length, d.MAX_REFS);
  assert.ok(urls[0].endsWith("10.1000%2Fa(1)"));
  assert.equal(out.get(2).status, "none");
  assert.equal(out.get(3).why, "no DOI found");
  assert.equal(out.get(63).status, "unknown");
});
test("decides what happens to a line", () => {
  const f = found({ 1: "retracted", 2: "none", 3: "corrected", 4: "unknown", 5: "concern", 6: "retracted" });
  const s = (...c) => d.judgeLine(c, f);
  assert.equal(s(1).state, "falls");
  assert.equal(s(1, 6).state, "falls");
  assert.equal(s(1, 2).state, "stands");
  assert.equal(s(1, 4).state, "check");
  assert.equal(s(5, 2).state, "check");
  assert.equal(s(4).state, "dark");
  assert.equal(s(2, 9).state, "dark");
  assert.equal(s(2, 3).state, "same");
  assert.equal(s().state, "bare");
  assert.equal(s(1, 6, 2).why, "(1) and (6) were retracted, still has (2)");
});
test("the sample draft parses as intended", () => {
  const r = d.parseDraft(d.SAMPLE);
  assert.deepEqual(r.lines.map((l) => l.cites), [[1], [1, 2], [3], [4], []]);
  assert.deepEqual(r.refs.map((x) => !!x.doi), [true, true, true, false]);
});
test("the summary never sounds like good news when nothing was checked", () => {
  assert.match(d.summarise(found({ 1: "unknown", 2: "unknown" }), 0, 0), /^We couldn’t check any/);
  assert.equal(d.summarise(found({ 1: "none", 2: "unknown" }), 0, 1), "No retraction found in the 1 reference we checked. 1 reference was not checked. 1 line has no citation.");
  assert.equal(d.summarise(found({ 1: "retracted", 2: "none" }), 2, 0), "1 reference was retracted, and 2 lines fall.");
});
test("never guesses numbers for a list that has none", () => {
  assert.deepEqual(d.parseRefs("Smith. Good paper.\nhttps://doi.org/10.1000/good\nWang. Bad paper.\nhttps://doi.org/10.1000/bad"), []);
});
test("a volume number at the start of a wrapped row is not a new reference", () => {
  const f = (t) => d.parseRefs(t).map((x) => [x.n, x.doi]);
  assert.deepEqual(f("[1] Smith. Journal,\n45. https://doi.org/10.1000/a\n[2] B 10.1000/b"), [[1, "10.1000/a"], [2, "10.1000/b"]]);
  assert.deepEqual(f("1. Smith. Journal,\n45. https://doi.org/10.1000/a\n2. B 10.1000/b"), [[1, "10.1000/a"], [2, "10.1000/b"]]);
});
test("drops link extras but keeps odd DOIs", () => {
  assert.equal(d.findDoi("https://doi.org/10.1000/abc?via=x#sec"), "10.1000/abc");
  assert.equal(d.findDoi("[paper](https://doi.org/10.1000/abc)"), "10.1000/abc");
});
test("one point on each row stays one line, so one good source can't cover for another line", () => {
  assert.deepEqual(d.sentences("ChatGPT helps a lot [1]\nTutors help too [2]"), ["ChatGPT helps a lot [1]", "Tutors help too [2]"]);
  assert.deepEqual(d.sentences("1. ChatGPT helps a lot [1]\n2. Tutors help too [2]"), ["ChatGPT helps a lot [1]", "Tutors help too [2]"]);
  assert.deepEqual(d.sentences("A tutor\nhelped students [2]. The answer is no. Fine."), ["A tutor helped students [2].", "The answer is no.", "Fine."]);
});
test("reads a range written as two brackets", () => {
  assert.deepEqual(d.citesIn("Shown before [1]–[3], [5].", "square"), [1, 2, 3, 5]);
  assert.deepEqual(d.citesIn("Shown before (1)-(3).", "round"), [1, 2, 3]);
});
test("finds the heading when it is numbered or bold", () => {
  for (const h of ["7. References", "VII. REFERENCES", "**References**", "## References:", "References and notes"])
    assert.equal(d.parseDraft(`It helps [1].\n\n${h}\n[1] No DOI here\n[2] B 10.1000/b`).refs.length, 2, h);
});
test("an old check stops asking once a new one has started", async () => {
  const stop = new AbortController(); let calls = 0;
  const refs = [1, 2, 3].map((n) => ({ n, doi: "10.1000/" + n }));
  await assert.rejects(d.checkRefs(refs, { signal: stop.signal, wait: async () => stop.abort(), get: async () => { calls++; return reply({ title: ["x"] }); } }));
  assert.equal(calls, 1);
});
