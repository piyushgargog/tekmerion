// Checks a pasted draft: which lines rest on a retracted paper?
// Plain code, no AI. Only DOIs leave the browser, and they go to Crossref.
const MAX_REFS = 40;
const GAP_MS = 260; // Crossref allows 5 requests a second for this kind of use, one at a time.

function findDoi(text) {
  const m = text.match(/(https?:\S*?)?(10\.\d{4,9}\/[^\s"<>]+)/);
  if (!m) return null;
  // In a link, "?" and "#" start extras such as "?via=x" that aren't part of the DOI.
  let doi = (m[1] ? m[2].replace(/[?#].*/, "") : m[2]).replace(/[.,;:'’”]+$/, "");
  // Drop a closing bracket that was never opened, as in "(doi: 10.1000/x)".
  for (const [open, close] of ["()", "[]"]) while (doi.endsWith(close) && doi.split(close).length > doi.split(open).length) doi = doi.slice(0, -1).replace(/[.,;:]+$/, "");
  return doi.toLowerCase();
}

const REF_START = /^\s*(?:\[(\d{1,3})\]|\((\d{1,3})\)|(\d{1,3})[.)])\s+/;

// Reads a numbered list. A list without numbers gives nothing: guessing which paper is [2]
// could blame the wrong one.
function parseRefs(text) {
  const refs = new Map();
  let last = null, kind = 0;
  for (const row of text.split(/\r?\n/)) {
    const m = row.match(REF_START), k = m ? [1, 2, 3].find((g) => m[g]) : 0, n = m ? +m[k] : 0;
    // "45. " can also be a volume number at the start of a wrapped row, so "1." lists must count up by one.
    if (m && (!kind || (k === kind && (k < 3 || n === last + 1))) && !refs.has(n)) { kind = k; last = n; refs.set(n, row.slice(m[0].length).trim()); }
    else if (last !== null && row.trim()) refs.set(last, refs.get(last) + " " + row.trim());
  }
  return [...refs].map(([n, t]) => ({ n, text: t, doi: findDoi(t) }));
}

const HEADING = /^[\s#*_]*(?:(?:\d{1,2}|[ivx]+)[.)]?\s+)?(?:references(?: and notes)?|bibliography|works cited|reference list|sources)[\s*_:.]*$/i;

// Splits the paste into the body and the reference list.
function splitDraft(text) {
  const rows = text.split(/\r?\n/);
  let at = rows.findLastIndex((r) => HEADING.test(r));
  if (at >= 0) return { body: rows.slice(0, at).join("\n"), refs: rows.slice(at + 1).join("\n") };
  at = rows.findIndex((r) => REF_START.test(r) && findDoi(r));
  return at < 0 ? { body: text, refs: "" } : { body: rows.slice(0, at).join("\n"), refs: rows.slice(at).join("\n") };
}

const SHORT = /(?:\b(?:et al|e\.g|i\.e|cf|vs|[Ff]igs?|[Ee]qs?|approx|Dr|Prof|No|[Vv]ol|pp)|\b[A-Z])\.$/;
const BULLET = /^\s*(?:[-•*]|\d{1,2}[.)])\s+/;

function sentences(body) {
  const out = [];
  // Notes often put one point on each row with no full stop, so a citation at the end of a row ends the point.
  const text = body.replace(/([\])])[ \t]*\r?\n(?=\s*["“‘]?[A-Z])/g, "$1\n\n");
  for (const block of text.split(/\n\s*\n|\r?\n(?=\s*(?:[-•*]|\d{1,2}[.)])\s)/)) {
    const para = block.replace(BULLET, "");
    // Keep "[2, 3]" in one piece, so the space inside it is not a place to split.
    const words = para.replace(/\s+/g, " ").replace(/[\[(]\d[\d ,;–-]*[\])]/g, (c) => c.replace(/ /g, "\u00a0")).trim().split(" ").filter(Boolean);
    let now = [];
    words.forEach((w, i) => {
      now.push(w);
      const next = words[i + 1];
      if (!next) return;
      const ends = /[.!?]["”’)\]]*$/.test(w) || (/^[\[(][\d\s,;–-]+[\])]$/.test(w) && /[.!?]["”’)]*$/.test(now[now.length - 2] || ""));
      // "...learning. [1] Next": the citation belongs to the line before it.
      if (ends && !SHORT.test(w) && !/^[\[(]\d/.test(next) && /^["“‘(]?[A-Z0-9]/.test(next)) { out.push(now.join(" ").replace(/\u00a0/g, " ")); now = []; }
    });
    if (now.length) out.push(now.join(" ").replace(/\u00a0/g, " "));
  }
  return out;
}

function citesIn(sentence, style) {
  const re = style === "round" ? /\((\d{1,3}(?:\s*[-–,;]\s*\d{1,3})*)\)/g : /\[(\d{1,3}(?:\s*[-–,;]\s*\d{1,3})*)\]/g;
  const nums = new Set();
  const joined = sentence.replace(/([\])])\s*[-–]\s*([\[(])(?=\d)/g, "–"); // "[1]–[3]" means 1 to 3
  for (const m of joined.matchAll(re)) for (const part of m[1].split(/[,;]/)) {
    const [a, b] = part.split(/[-–]/).map((x) => parseInt(x, 10));
    if (b > a && b - a <= 50) for (let n = a; n <= b; n++) nums.add(n);
    else { nums.add(a); if (b) nums.add(b); }
  }
  return [...nums];
}

function parseDraft(text) {
  const { body, refs } = splitDraft(text);
  const style = /\[\d{1,3}(?:\s*[-–,;]\s*\d{1,3})*\]/.test(body) ? "square" : "round";
  return { refs: parseRefs(refs), lines: sentences(body).map((t) => ({ text: t, cites: citesIn(t, style) })) };
}

// Crossref lists notices in "updated-by". Its data holds spelling slips such as "retration".
function readNotice(work) {
  const types = (work["updated-by"] || []).map((u) => String(u.type || "").toLowerCase());
  const title = (work.title || [])[0] || "";
  if (types.some((t) => /^(retract|retrat|retrac|withdraw|remov)/.test(t)) || /^\s*(retracted|withdrawn)\b/i.test(title)) return "retracted";
  if (types.some((t) => /concern|partial/.test(t))) return "concern";
  if (types.some((t) => /correct|corrig|^err/.test(t))) return "corrected";
  return "none";
}

async function lookUp(doi, { get = fetch, wait = (ms) => new Promise((r) => setTimeout(r, ms)), signal } = {}) {
  for (let tries = 0; ; tries++) {
    if (signal?.aborted) throw new Error("A newer check has started");
    const stop = new AbortController(), timer = setTimeout(() => stop.abort(), 15000), pass = () => stop.abort();
    signal?.addEventListener("abort", pass);
    let r;
    try { r = await get("https://api.crossref.org/works/" + encodeURIComponent(doi), { signal: stop.signal }); }
    catch (e) { clearTimeout(timer); if (signal?.aborted) throw e; return { status: "unknown", why: "Crossref could not be reached" }; }
    if (!r.ok) clearTimeout(timer);
    if (r.status === 404) return { status: "unknown", why: "not in Crossref" };
    if ((r.status === 429 || r.status >= 500) && tries < 2) { await wait(Math.min(10, +r.headers.get("retry-after") || 2 * (tries + 1)) * 1000); continue; }
    if (!r.ok) return { status: "unknown", why: "Crossref gave an error" };
    try { const w = (await r.json()).message; return { status: readNotice(w), title: (w.title || [])[0] || "" }; }
    catch (e) { if (signal?.aborted) throw e; return { status: "unknown", why: "Crossref's answer could not be read" }; }
    finally { clearTimeout(timer); }
  }
}

async function checkRefs(refs, { onStep = () => {}, wait = (ms) => new Promise((r) => setTimeout(r, ms)), ...rest } = {}) {
  const seen = new Map(), out = new Map();
  let asked = 0;
  for (const [i, ref] of refs.entries()) {
    onStep(i + 1, refs.length);
    if (!ref.doi) { out.set(ref.n, { status: "unknown", why: "no DOI found" }); continue; }
    if (!seen.has(ref.doi)) {
      if (asked >= MAX_REFS) { out.set(ref.n, { status: "unknown", why: `only the first ${MAX_REFS} are checked` }); continue; }
      if (asked++) await wait(GAP_MS);
      seen.set(ref.doi, await lookUp(ref.doi, { wait, ...rest }));
    }
    out.set(ref.n, seen.get(ref.doi));
  }
  return out;
}

const nums = (a) => a.map((n) => `(${n})`).join(a.length > 2 ? ", " : " and ");

// What happens to one line once we know about its sources.
function judgeLine(cites, found) {
  const of = (n) => found.get(n)?.status || "missing";
  const bad = cites.filter((n) => of(n) === "retracted"), fine = cites.filter((n) => ["none", "corrected"].includes(of(n)));
  const concern = cites.filter((n) => of(n) === "concern"), dark = cites.filter((n) => ["unknown", "missing"].includes(of(n)));
  if (!cites.length) return { state: "bare", why: "" };
  if (bad.length === cites.length) return { state: "falls", why: bad.length > 1 ? "all its sources were retracted" : "its only source was retracted" };
  if (bad.length && fine.length) return { state: "stands", why: `${nums(bad)} was retracted, still has ${nums(fine)}`.replace(/(and|,) (\(\d+\)) was/, "$1 $2 were") };
  if (bad.length) return { state: "check", why: `${nums(bad)} ${bad.length > 1 ? "were" : "was"} retracted, and ${nums(concern.concat(dark))} ${concern.length + dark.length > 1 ? "need" : "needs"} a look` };
  if (concern.length) return { state: "check", why: `${nums(concern)} ${concern.length > 1 ? "have warnings" : "has a warning"} on ${concern.length > 1 ? "them" : "it"}` };
  if (dark.length) return { state: "dark", why: `Not checked: ${nums(dark)}` };
  return { state: "same", why: "No retraction found" };
}

const count = (n, one, many) => `${n} ${n === 1 ? one : many}`;

// One plain summary. It must never sound like good news when nothing was checked.
function summarise(found, falls, bare) {
  const all = [...found.values()], bad = all.filter((r) => r.status === "retracted").length, dark = all.filter((r) => r.status === "unknown").length;
  if (dark === all.length) return "We couldn’t check any of these references, so we can’t say anything about them.";
  return [
    bad ? `${count(bad, "reference was", "references were")} retracted, and ${count(falls, "line falls", "lines fall")}.` : `No retraction found in the ${count(all.length - dark, "reference", "references")} we checked.`,
    dark ? `${count(dark, "reference was", "references were")} not checked.` : "",
    bare ? `${count(bare, "line has", "lines have")} no citation.` : "",
  ].filter(Boolean).join(" ");
}

const SAMPLE = `ChatGPT has a large positive effect on learning [1]. AI tutors can help students learn physics [1, 2]. Students can do worse on exams once a plain chatbot is taken away [3]. A review of 37 maths studies also found a positive effect [4]. Teachers will need time to adapt.

References
[1] Wang and Fan (2025). The effect of ChatGPT on students' learning performance, learning perception, and higher-order thinking. https://doi.org/10.1057/s41599-025-04787-y
[2] Kestin et al. (2025). AI tutoring outperforms in-class active learning. https://doi.org/10.1038/s41598-025-97652-6
[3] Bastani et al. (2025). Generative AI without guardrails can harm learning. https://doi.org/10.1073/pnas.2422633122
[4] LLAMA LIMA (2026). arXiv:2601.18685`;

if (typeof module !== "undefined") module.exports = { findDoi, parseRefs, splitDraft, sentences, citesIn, parseDraft, readNotice, lookUp, checkRefs, judgeLine, summarise, SAMPLE, MAX_REFS };
