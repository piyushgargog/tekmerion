const test = require("node:test");
const assert = require("node:assert/strict");
const d = require("./draft.js");

const reply = (message, status = 200, headers = {}) => ({ ok: status < 300, status, headers: new Headers(headers), json: async () => ({ message }) });
const quick = { wait: async () => {} };
const found = (o) => new Map(Object.entries(o).map(([n, status]) => [+n, { status }]));
const ref = (n, ...dois) => ({ n, dois });
const cites = (t) => d.readLines(t).map((l) => l.cites);
const texts = (t) => d.readLines(t).map((l) => l.text);
const list = (t) => d.parseRefs(t).map((r) => [r.n, r.dois[0] || null]);
// Two sentences, each with its own source: they must never share.
const apart = (t) => assert.deepEqual(cites(t), [[1], [2]], t);

test("finds DOIs in the ways people write them", () => {
  const one = (t) => d.findDois(t)[0];
  assert.equal(one("https://doi.org/10.1057/s41599-025-04787-y."), "10.1057/s41599-025-04787-y");
  assert.equal(one("Lancet (doi: 10.1016/S0140-6736(97)11096-0)."), "10.1016/s0140-6736(97)11096-0");
  for (const t of ["[doi:10.1000/ab]", "DOI:10.1000/AB", "`https://doi.org/10.1000/ab`", "**https://doi.org/10.1000/ab**", "<https://doi.org/10.1000/ab>", "[x](https://doi.org/10.1000/ab)",
    "doi.org/10.1000/ab?via=x", "https://doi.org/10.1000/ab#s1", "https://site.org/doi/10.1000/ab/full", "https://doi.org/10.1000%2Fab", "10.1000/ab\u200b", "10.1000/a\u00adb", "10.1000/ab—accessed", "10.1000/ab।"])
    assert.equal(one(t), "10.1000/ab", t);
  assert.deepEqual(d.findDois("No identifier here, 2025"), []);
  assert.deepEqual(d.findDois("Preprint 10.1000/a. Published 10.1000/b"), ["10.1000/a", "10.1000/b"]);
});
test("reads numbered lists in every common shape", () => {
  const want = [[1, "10.1000/a"], [2, "10.1000/b"]];
  for (const t of ["[1] A 10.1000/a\n[2] B 10.1000/b", "1. A 10.1000/a\n2. B 10.1000/b", "(1) A 10.1000/a\n(2) B 10.1000/b", "[1]A 10.1000/a\n[2]B 10.1000/b", "[1]\nA 10.1000/a\n[2]\nB 10.1000/b",
    "[1] A 10.1000/a [2] B 10.1000/b", "**[1]** A 10.1000/a\n**[2]** B 10.1000/b", "- [1] A 10.1000/a\n- [2] B 10.1000/b", "[१] A 10.1000/a\n[२] B 10.1000/b", "[1] A\n   https://doi.org/10.1000/a\n\n[2] B 10.1000/b",
    "[1] A. Journal,\n45. https://doi.org/10.1000/a\n[2] B 10.1000/b", "1. A. Journal,\n45. https://doi.org/10.1000/a\n2. B 10.1000/b", "1. A 10.1000/a\n[2] B 10.1000/b"])
    assert.deepEqual(list(t), want, t);
  assert.deepEqual(list("1. A 10.1000/a\n2. B, a book\n4. D 10.1000/d"), [[1, "10.1000/a"], [2, null], [4, "10.1000/d"]]);
  assert.deepEqual(list("[1] A 10.1057/s41599-\n025-1"), [[1, "10.1057/s41599-025-1"]]);
});
test("never guesses which paper a number means", async () => {
  assert.deepEqual(list("Smith. Good.\nhttps://doi.org/10.1000/good\nWang. Bad.\nhttps://doi.org/10.1000/bad"), []);
  const twice = d.parseRefs("[1] A 10.1000/a\n[2] B, a book\n[1] C 10.1000/bad");
  assert.deepEqual(twice.map((r) => [r.n, r.dois]), [[1, []], [2, []]]);
  assert.match((await d.checkRefs(twice, quick)).get(1).why, /two references/);
  assert.deepEqual(list("[1] A, a book\n\nFootnotes\n1. See 10.1000/bad"), [[1, null]]);
});
test("finds where the references start", () => {
  for (const h of ["References", "7. References", "VII. REFERENCES", "**References**", "## References:", "References and notes", "### 📚 References", "संदर्भ"])
    assert.equal(d.parseDraft(`It helps [1].\n\n${h}\n[1] No DOI here\n[2] B 10.1000/b`).refs.length, 2, h);
  assert.equal(d.parseDraft("It helps [1].\n\n[1] A, a book\n[2] B 10.1000/b").refs.length, 2);
  assert.equal(d.parseDraft("It helps [1].\n\nReferences\n[1] A 10.1000/a\n\nAppendix A\nSources\nOur own sheet.").refs.length, 1);
  const listed = d.parseDraft("1. Early study (10.1000/a) [1]\n2. Later study [2]\n\n[1] A 10.1000/a\n[2] B 10.1000/b");
  assert.deepEqual([listed.lines.length, listed.refs.length], [2, 2]);
});
test("reads citations in the ways people write them", () => {
  const is = (t, want) => assert.deepEqual(cites(t)[0], want, t);
  is("Shown [2, 3], [5–7].", [2, 3, 5, 6, 7]);
  for (const t of ["Shown [1]–[3].", "Shown [1] - [3].", "Shown [1--3].", "Shown [1\u22123].", "Shown [1\u20113].", "Shown (1)–(3).", "Shown [1–2]–[3]."]) is(t, [1, 2, 3]);
  is("Shown [1]–[2]–[4].", [1, 2, 3, 4]);
  for (const t of ["Shown [1, p. 42].", "Shown [see 1].", "Shown (LLMs) - [1].", "Shown [१]।", "Shown¹.", "Shown.¹"]) is(t, [1]);
  is("Shown [1 and 2].", [1, 2]);
});
test("leaves numbers alone that are not citations", () => {
  const body = (t) => d.readLines(t, new Set([1, 2, 3, 4])).map((l) => l.cites);
  assert.deepEqual(body("See Equation (1) here. It helped (2)."), [[], [2]]);
  assert.deepEqual(body("A range of [0, 1] was used. It helped (2)."), [[], [2]]);
  assert.deepEqual(body("It has three parts: (1) cost, (2) time and (3) care."), [[]]);
  assert.deepEqual(body("Compare group (1) - (4) here."), [[1, 4]]);
  assert.deepEqual(body("An area of 10 m² and 10³ units."), [[]]);
  assert.deepEqual(body("In 12 (12) classes it helped [1]."), [[1]]);
});
test("keeps two sentences apart, so a good source can't cover for a retracted one", () => {
  for (const t of ["AI helps [1]. Tutors differ [2].", "AI helps.[1] Tutors differ.[2]", "AI helps. [1] Tutors differ. [2]", "AI helps.(1) Tutors differ.(2)", "AI helps. **[1]** Tutors differ [2].",
    "AI helps [1]. **Tutors differ [2].**", "AI helps [1]. 'Tutors differ' [2].", "AI helps [1]. iPads differ [2].", "AI helps [1]. de Vries differs [2].", "AI helps [1]. [2024] surveys differ [2].",
    "A study [1] in the U.S. Tutors differ [2].", "It tested vitamin A [1] and B. Tutors differ [2].", "Others agree [1]. [2] reports a gain.", "यह मदद करता है [1]। दूसरा अलग था [2]।", "यह मदद करता है [1]. दूसरा अलग था [2]."]) apart(t);
});
test("keeps notes apart when each row is one point", () => {
  for (const t of ["AI helps [1]\nTutors differ [2]", "AI helps [1]\n30% differ [2]", "AI helps [1]\nchatGPT differs [2]", "AI helps [1]\n**Tutors** differ [2]", "1. AI helps [1]\n2. Tutors differ [2]", "- AI helps [1]\n- tutors differ [2]", "यह मदद करता है [1]\nदूसरा अलग था [2]", "[1] AI helps\n[2] Tutors differ"]) apart(t);
});
test("doesn't cut a sentence in the middle", () => {
  for (const t of ["Kestin et al. found gains [2].", "Dr. Rao tested 3.5 hours vs. none, see Fig. 2, in the U.S. and beyond [2].", "Work by J. K. Lee [2] agrees.", "A tutor\nhelped students [2]."]) assert.equal(texts(t).length, 1, t);
  assert.deepEqual(texts("The answer is no. Fine."), ["The answer is no.", "Fine."]);
  assert.deepEqual(cites("Gains were large in physics.\n(1) de Vries saw large gains. (2)"), [[1], [2]]);
});
test("reads Crossref notices, including its spelling slips", () => {
  const n = (...t) => d.readNotice({ "updated-by": t.map((type) => ({ type })) }), title = (t) => d.readNotice({ title: [t] });
  for (const t of ["retraction", "retration", "Withdrawal", "removal"]) assert.equal(n("correction", t), "retracted", t);
  assert.equal(n("expression_of_concern"), "concern");
  assert.equal(n("partial_retraction"), "concern");
  assert.equal(n("erratum"), "corrected");
  assert.equal(n("new_version"), "none");
  for (const t of ["RETRACTED ARTICLE: Something", "RETRACTED: X", "[Retracted] X", "(Retracted) X", "REMOVED: X", "WITHDRAWN: X"]) assert.equal(title(t), "retracted", t);
  for (const t of ["Retraction: X", "Retraction notice: X", "Statement of Retraction: X", "Retraction Note to: X", "Retraction"]) assert.equal(title(t), "notice", t);
  for (const t of ["Why papers are retracted", "Retracted papers keep being cited", "Removed barriers to learning"]) assert.equal(title(t), "none", t);
});
test("a failed look-up is never shown as fine", async () => {
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => reply(null, 404) })).status, "unknown");
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => { throw new TypeError("offline"); } })).status, "unknown");
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => reply(null, 500) })).status, "unknown");
  assert.equal((await d.lookUp("10.1000/a", { ...quick, get: async () => reply({ title: ["On &amp;lt;i&amp;gt;X&amp;lt;/i&amp;gt; &amp; Y"] }) })).title, "On X & Y");
});
test("waits and tries again when Crossref says slow down", async () => {
  let calls = 0; const waits = [];
  const r = await d.lookUp("10.1000/a", { wait: async (ms) => waits.push(ms), get: async () => (++calls === 1 ? reply(null, 429, { "retry-after": "3" }) : reply({ title: ["x"] })) });
  assert.equal(r.status, "none");
  assert.deepEqual(waits, [3000]);
});
test("tries again after a network error, because a browser hides a \"slow down\" answer", async () => {
  let calls = 0; const waits = [];
  const r = await d.lookUp("10.1000/a", { wait: async (ms) => waits.push(ms), get: async () => { if (++calls < 3) throw new TypeError("Failed to fetch"); return reply({ title: ["RETRACTED: x"] }); } });
  assert.deepEqual([r.status, waits], ["retracted", [2000, 4000]]);
});
test("asks once per DOI, stops at the limit, and encodes the DOI", async () => {
  const urls = [];
  const refs = [ref(1, "10.1000/a(1)"), ref(2, "10.1000/a(1)"), ref(3), ...Array.from({ length: 60 }, (_, i) => ref(i + 4, "10.1000/x" + i))];
  const out = await d.checkRefs(refs, { ...quick, get: async (u) => { urls.push(u); return reply({ title: ["x"] }); } });
  assert.equal(urls.length, d.MAX_REFS);
  assert.ok(urls[0].endsWith("10.1000%2Fa(1)"));
  assert.equal(out.get(2).status, "none");
  assert.equal(out.get(3).why, "no DOI found");
  assert.equal(out.get(63).status, "unknown");
});
test("with two DOIs in one reference, the worst answer counts", async () => {
  const get = async (u) => (u.endsWith("bad") ? reply({ title: ["RETRACTED: X"] }) : u.endsWith("gone") ? reply(null, 404) : reply({ title: ["x"] }));
  const out = await d.checkRefs([ref(1, "10.1000/ok", "10.1000/bad"), ref(2, "10.1000/gone", "10.1000/ok")], { ...quick, get });
  assert.deepEqual([out.get(1).status, out.get(2).status], ["retracted", "none"]);
});
test("an old check stops asking once a new one has started", async () => {
  const stop = new AbortController(); let calls = 0;
  await assert.rejects(d.checkRefs([1, 2, 3].map((n) => ref(n, "10.1000/" + n)), { signal: stop.signal, wait: async () => stop.abort(), get: async () => { calls++; return reply({ title: ["x"] }); } }));
  assert.equal(calls, 1);
});
test("decides what happens to a line", () => {
  const f = found({ 1: "retracted", 2: "none", 3: "corrected", 4: "unknown", 5: "concern", 6: "retracted", 7: "notice" });
  const s = (...c) => d.judgeLine(c, f);
  for (const [c, state] of [[[1], "falls"], [[1, 6], "falls"], [[1, 2], "stands"], [[1, 4], "check"], [[5, 2], "check"], [[7], "check"], [[4], "dark"], [[2, 9], "dark"], [[2, 3], "same"], [[], "bare"]]) assert.equal(s(...c).state, state, c);
  assert.equal(s(1, 2).why, "(1) was retracted, take it out. is (2) enough?");
  assert.equal(s(1, 6, 2, 3).why, "(1) and (6) were retracted, take them out. are (2) and (3) enough?");
});
test("the summary never sounds like good news when it isn't", () => {
  assert.match(d.summarise(found({ 1: "unknown", 2: "unknown" }), 0, 0), /^We couldn’t check any/);
  assert.equal(d.summarise(found({ 1: "none", 2: "unknown" }), 0, 1), "No retraction found in the 1 reference we checked. 1 reference was not checked. 1 line has no citation we could read.");
  assert.equal(d.summarise(found({ 1: "retracted", 2: "none" }), 2, 0, 1), "1 reference was retracted: 2 lines fall, 1 to check again.");
  assert.equal(d.summarise(found({ 1: "retracted" }), 0, 0), "1 reference was retracted.");
  assert.match(d.summarise(found({ 1: "concern", 2: "none" }), 0, 0, 1), /^1 reference has an expression of concern\./);
});
test("the sample draft parses as intended", () => {
  const r = d.parseDraft(d.SAMPLE);
  assert.deepEqual(r.lines.map((l) => l.cites), [[1], [1, 2], [3], [4], []]);
  assert.deepEqual(r.refs.map((x) => x.dois.length), [1, 1, 1, 0]);
});
test("a very large paste stays quick", () => {
  const start = Date.now();
  for (const t of ["Tutors help [1]. ".repeat(12000), "[".repeat(60000), "1. ".repeat(40000), "[1] ".repeat(30000), "group (1) ".repeat(8000)]) d.parseDraft(t);
  assert.ok(Date.now() - start < 3000);
});
