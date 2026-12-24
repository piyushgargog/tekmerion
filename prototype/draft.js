// Checks a pasted draft: which lines rest on a retracted paper?
// Plain code, no AI. Only DOIs leave the browser, and they go to Crossref.
// When the text is unclear, the answer is "not checked", never a guess.
// (No regex lookbehind here: older iPhones refuse to load the file.)
const MAX_REFS = 40;
const GAP_MS = 260; // Crossref allows 5 requests a second for this kind of use, one at a time.

// Pasted text carries invisible characters and several kinds of hyphen and space.
const clean = (text) => text.normalize("NFC")
  .replace(/\r\n?|\u2028|\u2029/g, "\n")
  .replace(/[\u200b\u2060\ufeff\u00ad]/g, "")
  .replace(/\uf0b7/g, "•").replace(/[\ue000-\uf8ff]/g, "")
  .replace(/[\u2010\u2011\u2212]/g, "-")
  .replace(/[\u00a0\u2007\u202f]/g, " ");
const ascii = (s) => s.replace(/[०-९]/g, (c) => c.charCodeAt(0) - 0x966);

/* ---------- References ---------- */

function findDois(text) {
  const out = [], t = clean(text).replace(/%2F/gi, "/").replace(/%28/g, "(").replace(/%29/g, ")");
  for (const m of t.matchAll(/10\.\d{4,9}\/[^\s"<>`*|।—“”]+/g)) {
    let doi = m[0];
    // In a link, "?via=x", "#sec1" and "/full" aren't part of the DOI.
    if (t[m.index - 1] === "/") doi = doi.replace(/[?#].*/, "").replace(/(?:\/(?:full|fulltext|abstract|e?pdf|html|meta))+$|\.pdf$/i, "");
    doi = doi.replace(/[.,;:'’_]+$/, "");
    // Drop a closing bracket that was never opened, as in "(doi: 10.1000/x)".
    for (const [open, close] of ["()", "[]"]) while (doi.endsWith(close) && doi.split(close).length > doi.split(open).length) doi = doi.slice(0, -1).replace(/[.,;:_]+$/, "");
    doi = doi.toLowerCase();
    if (!out.includes(doi)) out.push(doi);
  }
  return out.slice(0, 3);
}

// "[1] ", "(1) ", "1. " or "1) ", with or without a bullet or bold marks around it.
const REF = /^\s*(?:[-•*]\s+)?[*_`]*(?:\[([\d०-९]{1,3})\]|\(([\d०-९]{1,3})\)|([\d०-९]{1,3})[.)](?=[\s*_`]|$|\p{Lu}))[*_`]*\s*/u;
const HEADING = /^[^\p{L}\d]*(?:(?:\d{1,2}|[ivx]+)[.)]?\s+)?(?:references(?: and notes| cited)?|bibliography|works cited|literature cited|reference list|sources|संदर्भ(?: सूची)?|सन्दर्भ(?: सूची)?)[^\p{L}]*$/iu;
const AFTER_REFS = /^[\s#*_]*(?:(?:foot|end)?notes|acknowledge?ments?|funding|figures|tables|परिशिष्ट|appendi(?:x|ces)(?:\s+[A-Z\d])?(?:\s*[:.–-].*)?)[\s*_:]*$/i;

// Reads a numbered list. A list without numbers gives nothing: guessing which paper is [2]
// could blame the wrong one. For the same reason a number used twice is left unchecked.
function parseRefs(text) {
  const refs = new Map();
  let cur = null, last = 0, kind = 0;
  // Two references can share a row: "[1] ... [2] ...". \u0001 marks a possible start inside a row.
  const rows = clean(text).split("\n").flatMap((r) => r.replace(/(\S)\s+(?=\[\d{1,3}\]\s*\p{L})/gu, "$1\n\u0001").split("\n"));
  for (let row of rows) {
    const inside = row[0] === "\u0001";
    if (inside) row = row.slice(1);
    if (!row.trim()) continue;
    if (cur && AFTER_REFS.test(row)) break;
    const m = row.match(REF), k = m ? [1, 2, 3].find((g) => m[g]) : 0, n = m ? +ascii(m[k]) : 0, rest = m ? row.slice(m[0].length) : "";
    // "45. " can be a volume number at the start of a wrapped row, so look at what follows.
    const name = /^["“‘'*_]*\p{L}/u.test(rest) && !/^\W*(?:https?:|doi\b|www\.)/i.test(rest);
    const starts = n > 0 && (!cur || (inside ? kind === 1 && n === last + 1
      : n === last + 1 ? (k === kind ? !/^[,;:)–-]/.test(rest) : name)
      : k === kind && (k === 1 || name)));
    if (starts) {
      kind = kind || k; last = n;
      if (refs.has(n)) { refs.get(n).clash = true; cur = { text: "" }; } // rows that follow belong to neither
      else refs.set(n, (cur = { text: rest.trim(), clash: false }));
    } else if (cur) {
      const more = row.trim(), cut = /10\.\d{4,9}\/\S*[-/_]$/.test(cur.text) && /^[\w(]/.test(more); // a DOI broken at a hyphen
      cur.text = (cur.text + (cut ? "" : " ") + more).trim();
    }
  }
  return [...refs].map(([n, r]) => { const dois = r.clash ? [] : findDois(r.text); return { n, text: r.text, dois, clash: r.clash }; });
}

// Splits the paste into the body and the reference list.
function splitDraft(text) {
  const rows = clean(text).split("\n"), from = (i) => rows.slice(i).join("\n");
  const cut = (i, skip) => ({ body: rows.slice(0, i).join("\n"), refs: from(i + skip) });
  const heads = rows.flatMap((r, i) => (HEADING.test(r) ? [i] : [])).reverse();
  if (heads.length) return cut(heads.find((i) => REF.test(rows.slice(i + 1).find((r) => r.trim()) || "")) ?? heads.find((i) => findDois(from(i + 1)).length) ?? heads[0], 1);
  // No heading: take the row numbered 1 that gives the longest clean list, the later one if equal.
  let best = null;
  const ones = rows.flatMap((r, i) => { const m = r.match(REF); return m && +ascii(m[1] || m[2] || m[3]) === 1 ? [i] : []; });
  ones.slice(-20).forEach((i) => {
    const list = parseRefs(from(i)).filter((x) => !x.clash);
    if (list.some((x) => x.dois.length) && (!best || list.length >= best.size)) best = { i, size: list.length };
  });
  return best ? cut(best.i, 0) : { body: rows.join("\n"), refs: "" };
}

/* ---------- Citations and lines ---------- */

const LOCATOR = /^(?:pp?\.?|pages?|sec\.?|section|ch\.?|chap\.?|chapter|figs?\.?|tables?|eqs?\.?|§)\s*[\w.–-]+$/i;

// "1", "2, 3", "5-7", "see 1", "1 and 2", "1, p. 42". Anything else is not a citation: null.
function readGroup(inside) {
  const nums = [];
  for (const part of ascii(inside).replace(/[*_`]/g, "").split(/[,;&]|\band\b/i)) {
    const p = part.trim().replace(/^(?:see(?: also)?|e\.g\.|cf\.?|refs?\.?)(?:\s+|$)/i, "");
    const m = p.match(/^(\d{1,3})(?:\s*(?:-{1,3}|–|—)\s*(\d{1,3}))?(?:(?:\s*:\s*|\s+pp?\.?\s*)[\w–-]+)?$/);
    if (m) { if (!+m[1]) return null; addRange(nums, +m[1], +m[2] || +m[1]); }
    else if (p && !(nums.length && LOCATOR.test(p))) return null;
  }
  return nums.length ? nums : null;
}
function addRange(nums, a, b) {
  const all = b > a && b - a <= 50 ? Array.from({ length: b - a + 1 }, (_, i) => a + i) : [a, b];
  for (const n of all) if (!nums.includes(n)) nums.push(n);
}

const SUPER = "⁰¹²³⁴⁵⁶⁷⁸⁹";
// "Equation (1)" is a label, not a citation. Words such as "group" stay out: "the control group (3)" is one.
const LABEL = /\b(?:equations?|eqs?\.?|figs?\.?|figures?|tables?|step|phase|panel)\s*(?:\(\d+\)\s*(?:[-–,]|and|to|or)?\s*)*$/i;

function findCites(body, known) {
  const hits = (re, make) => [...body.matchAll(re)].map(make).filter((h) => h && h.nums);
  const square = hits(/\[([^[\]]{1,80})\]/g, (m) => ({ at: m.index, raw: m[0], nums: readGroup(m[1]) }));
  let round = hits(/\(([^()]{1,80})\)/g, (m) => {
    const before = body.slice(Math.max(0, m.index - 60), m.index), after = body.slice(m.index + m[0].length);
    if (LABEL.test(before)) return null;
    const nums = readGroup(m[1]);
    // "(1) cost, (2) time" counts points, and so do rows that start (1), (2), (3).
    const row = (n) => new RegExp(`(?:^|\\n)\\s*\\(${n}\\)\\s+\\p{L}`, "u").test(body);
    const point = nums?.length === 1 && !/\)\s*(?:[,;&]|and|or)?\s*$/.test(before) && (/(?:[:;,]|\b(?:and|or))\s*$/.test(before)
      || (/(?:^|\n)\s*$/.test(before) && /^\s+\p{L}/u.test(after) && (row(nums[0] - 1) || row(nums[0] + 1))));
    return { at: m.index, raw: m[0], nums, point };
  });
  round = round.filter((h, i) => !h.point && !(round[i + 1]?.point && round[i + 1].nums[0] === h.nums[0] + 1));
  // "grades¹" is a citation. "m²" and "10²" are not.
  const raised = hits(new RegExp(`(\\p{L}[\\p{L}\\p{M}]{2,}|[.,;:)”"’])([${SUPER}]+(?:[,⁻–-][${SUPER}]+)*)`, "gu"), (m) => ({
    at: m.index + m[1].length, raw: m[2], nums: readGroup(m[2].replace(/⁻/g, "-").replace(new RegExp(`[${SUPER}]`, "g"), (c) => SUPER.indexOf(c))) }));
  const styles = [square, round, raised];
  const list = styles.find((s) => s.some((h) => h.nums.some((n) => known.has(n)))) || styles.find((s) => s.length) || [];
  // "[1]–[3]" means 1 to 3. With round brackets only "(1)–(3)" does: "(1) - (4)" may be two things.
  const range = list === round ? /^(?:-{1,3}|–|—)$/ : /^\s*(?:-{1,3}|–|—|to)\s*$/;
  list.forEach((h, i) => {
    const p = list[i - 1];
    if (p && range.test(body.slice(p.at + p.raw.length, h.at))) addRange(h.nums, p.nums[p.nums.length - 1], h.nums[0]);
  });
  return list;
}

const C = "\ue000"; // stands in for one citation while the text is cut into lines
const BULLET = /^\s*(?:[-•*]|[\d०-९]{1,2}[.)])\s+/;
const OPEN = /^["“‘'«([*_#`\s]+/;
const NAME = /^(?:(?:de|del|della|di|da|dos|la|le|van|von|der|den|ter|ten|el|al|bin|ibn)[\s'’-]+)+\p{Lu}/u;
const lower = (s) => { const t = s.replace(OPEN, ""); return /^\p{Ll}+(?!\p{L})/u.test(t) && !NAME.test(t); }; // "the", but not "iPads" or "de Vries"
const UNFINISHED = /(?:[,(–-]|\b(?:and|or|of|the|in|by|with|an?|to|for|on|that|from|as|at|is|are|but|than|between|et al\.))\s*$/i;
const SHORT = /(?:^|[\s(])(?:[Ee]t al|[Ee]\.g|[Ii]\.e|[Cc]f|vs|[Ff]igs?|[Ee]qs?|[Aa]pprox|[DM]r|Mrs|Ms|Prof|No|[Vv]ol|pp?|St|Jr|ca|[Rr]esp|[Cc]h|[Ss]ec|[Ee]ds?)$/;

// Joins wrapped rows, and keeps notes that put one point on each row apart.
function blocks(marked) {
  const out = [];
  for (const para of marked.split(/\n\s*\n/)) {
    const rows = para.split("\n").filter((r) => r.trim());
    const wrapped = rows.slice(1).some(lower);
    let now = "";
    rows.forEach((row, i) => {
      const prev = rows[i - 1] || "", bullet = BULLET.test(row), start = row.replace(OPEN, "");
      // A citation at the start of a row belongs to the row above, unless every point starts with one.
      const hangs = start[0] === C && (!/^\ue000[\s*_]*\p{L}/u.test(start) || (/[.!?।॥]["”’'»)*_`]*\s*$/.test(prev) && rows[0].replace(OPEN, "")[0] !== C));
      const uncased = /^\p{Lo}/u.test(start), cited = /\ue000["”’'»)*_`.]*\s*$/.test(prev);
      const apart = i > 0 && (bullet || (!hangs && !lower(row) && (cited || (!wrapped && !uncased && !UNFINISHED.test(prev)))));
      if (apart) { out.push(now); now = ""; }
      now += " " + (bullet ? row.replace(BULLET, "") : row).trim();
    });
    if (now.trim()) out.push(now);
  }
  return out.map((b) => b.replace(/\s+/g, " ").trim()).filter(Boolean);
}

// Cuts one block into sentences. A citation right after the full stop stays with its own sentence.
function cutBlock(s) {
  const out = [];
  let start = 0;
  for (const m of s.matchAll(/([.!?।॥]+)(["”’'»)\]*_`⁰¹²³⁴⁵⁶⁷⁸⁹]*)((?:[\s*_]*\ue000[\s*_,;&–-]*)+[.।]?["”’'»*_`]*)?\s*/gu)) {
    const before = s.slice(start, m.index), end = m.index + m[0].length, next = s.slice(end), cites = m[3] || "";
    if (!next || !before.trim() || SHORT.test(before)) continue;
    const citedLast = /\ue000["”’'»)*_`\s]*$/.test(before), initial = /(?:^|[\s.(])\p{Lu}$/u.test(before);
    let at = end;
    if (initial && !before.includes(C)) continue; // "J. Smith"
    if (cites) {
      const loose = /^[*_]*\s/.test(cites);
      if (loose && (lower(next) || citedLast)) at = m.index + m[1].length + m[2].length; // "It helps. [2] found more."
      else if (lower(next)) continue;
    } else if (!/[।॥]/.test(m[1])) {
      if (!/\s$/.test(m[0]) && !(citedLast && /^\p{L}/u.test(next))) continue; // "3.5"
      if (!citedLast && lower(next)) continue;
    }
    out.push(s.slice(start, at)); start = at;
  }
  out.push(s.slice(start));
  return out.map((x) => x.trim()).filter((x) => /[\p{L}\d\ue000]/u.test(x));
}

function readLines(body, known = new Set()) {
  body = clean(body);
  const hits = findCites(body, known);
  let marked = "", at = 0, used = 0;
  for (const h of hits) { marked += body.slice(at, h.at) + C; at = h.at + h.raw.length; }
  marked += body.slice(at);
  return blocks(marked).flatMap(cutBlock).map((piece) => {
    const cites = [];
    const text = piece.replace(/\ue000/g, () => { const h = hits[used++]; for (const n of h.nums) if (!cites.includes(n)) cites.push(n); return h.raw.replace(/\s+/g, " "); });
    return { text, cites: cites.sort((a, b) => a - b) };
  });
}

function parseDraft(text) {
  const { body, refs } = splitDraft(text), list = parseRefs(refs);
  return { refs: list, lines: readLines(body, new Set(list.map((r) => r.n))) };
}

/* ---------- Crossref ---------- */

// Crossref lists notices in "updated-by". Its data holds spelling slips such as "retration".
// Some publishers only change the title, as in "RETRACTED: ..." or "[Retracted] ...".
function readNotice(work) {
  const types = (work["updated-by"] || []).map((u) => String(u.type || "").toLowerCase());
  const title = ((work.title || [])[0] || "").trim();
  if (types.some((t) => /retract|retrat|retrac|withdraw|remov/.test(t) && !/partial/.test(t))) return "retracted";
  if (/^\W*(?:retracted|withdrawn|removed)(?:\s+(?:article|paper|chapter|study|manuscript))?\s*[:\])–—-]/i.test(title) || /^\W*RETRACTED\b/.test(title)) return "retracted";
  if (/^\W*(?:statement of |notice of )?(?:retraction|withdrawal)(?:\s+(?:notice|note|statement))?\s*(?:$|[:.\])–—-]|(?:to|of)\b)/i.test(title)) return "notice";
  if (types.some((t) => /concern|partial/.test(t))) return "concern";
  if (types.some((t) => /correct|corrig|^err/.test(t))) return "corrected";
  return "none";
}

// Titles can hold tags and entities, as in "&amp;lt;i&amp;gt;". The page shows them as plain text.
const plain = (t) => t.replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/<\/?[a-z][^<>]*>/gi, "").replace(/\s+/g, " ").trim();

async function lookUp(doi, { get = fetch, wait = (ms) => new Promise((r) => setTimeout(r, ms)), signal } = {}) {
  for (let tries = 0; ; tries++) {
    if (signal?.aborted) throw new Error("A newer check has started");
    const stop = new AbortController(), timer = setTimeout(() => stop.abort(), 15000), pass = () => stop.abort();
    signal?.addEventListener("abort", pass);
    let r;
    try { r = await get("https://api.crossref.org/works/" + encodeURIComponent(doi), { signal: stop.signal }); }
    catch (e) {
      clearTimeout(timer);
      if (signal?.aborted) throw e;
      // When Crossref says "slow down", a browser can't read that answer and reports a network error. So try again.
      if (tries < 2 && !stop.signal.aborted && globalThis.navigator?.onLine !== false) { await wait(2000 * (tries + 1)); continue; }
      return { status: "unknown", why: "Crossref could not be reached" };
    }
    if (!r.ok) clearTimeout(timer);
    if (r.status === 404) return { status: "unknown", why: "not in Crossref" };
    if ((r.status === 429 || r.status >= 500) && tries < 2) { await wait(Math.min(10, +r.headers.get("retry-after") || 2 * (tries + 1)) * 1000); continue; }
    if (!r.ok) return { status: "unknown", why: "Crossref gave an error" };
    try { const w = (await r.json()).message; return { status: readNotice(w), title: plain((w.title || [])[0] || "") }; }
    catch (e) { if (signal?.aborted) throw e; return { status: "unknown", why: "Crossref's answer could not be read" }; }
    finally { clearTimeout(timer); }
  }
}

const RANK = ["retracted", "notice", "concern", "corrected", "none", "unknown"];

async function checkRefs(refs, { onStep = () => {}, wait = (ms) => new Promise((r) => setTimeout(r, ms)), ...rest } = {}) {
  const seen = new Map(), out = new Map();
  let asked = 0;
  for (const [i, ref] of refs.entries()) {
    onStep(i + 1, refs.length);
    if (ref.clash) { out.set(ref.n, { status: "unknown", why: "two references have this number" }); continue; }
    if (!ref.dois.length) { out.set(ref.n, { status: "unknown", why: "no DOI found" }); continue; }
    const answers = [];
    for (const doi of ref.dois) {
      if (!seen.has(doi)) {
        if (asked >= MAX_REFS) { answers.push({ status: "unknown", why: `only the first ${MAX_REFS} are checked` }); continue; }
        if (asked++) await wait(GAP_MS);
        seen.set(doi, await lookUp(doi, { wait, ...rest }));
      }
      answers.push(seen.get(doi));
    }
    // A preprint and its published version can share a reference. The worst answer counts.
    out.set(ref.n, answers.reduce((a, b) => (RANK.indexOf(b.status) < RANK.indexOf(a.status) ? b : a)));
  }
  return out;
}

const nums = (a) => a.map((n) => `(${n})`).join(a.length > 2 ? ", " : " and ");
const be = (a) => (a.length > 1 ? "were" : "was");

// What happens to one line once we know about its sources.
function judgeLine(cites, found) {
  const having = (...s) => cites.filter((n) => s.includes(found.get(n)?.status || "unknown"));
  const bad = having("retracted"), fine = having("none", "corrected"), notice = having("notice"), concern = having("concern"), dark = having("unknown");
  if (!cites.length) return { state: "bare", why: "" };
  if (bad.length === cites.length) return { state: "falls", why: bad.length > 1 ? "all its sources were retracted" : "its only source was retracted" };
  if (bad.length && fine.length) return { state: "stands", why: `${nums(bad)} ${be(bad)} retracted, take ${bad.length > 1 ? "them" : "it"} out. ${fine.length > 1 ? "are" : "is"} ${nums(fine)} enough?` };
  if (bad.length) { const rest = [...notice, ...concern, ...dark]; return { state: "check", why: `${nums(bad)} ${be(bad)} retracted, and ${nums(rest)} ${rest.length > 1 ? "need" : "needs"} a look` }; }
  if (notice.length) return { state: "check", why: `${nums(notice)} ${notice.length > 1 ? "are retraction notices" : "is a retraction notice"}, not the paper` };
  if (concern.length) return { state: "check", why: `${nums(concern)} ${concern.length > 1 ? "have" : "has"} an expression of concern` };
  if (dark.length) return { state: "dark", why: `Not checked: ${nums(dark)}` };
  return { state: "same", why: "No retraction found" };
}

const count = (n, one, many) => `${n} ${n === 1 ? one : many}`;

// One plain summary. It must never sound like good news when nothing was checked.
function summarise(found, falls, bare, check = 0) {
  const all = [...found.values()], of = (s) => all.filter((r) => r.status === s).length;
  const bad = of("retracted"), dark = of("unknown"), concern = of("concern");
  if (dark === all.length) return "We couldn’t check any of these references, so we can’t say anything about them.";
  return [
    bad ? `${count(bad, "reference was", "references were")} retracted${falls + check ? `: ${count(falls, "line falls", "lines fall")}, ${check} to check again` : ""}.` : "",
    concern ? `${count(concern, "reference has", "references have")} an expression of concern.` : "",
    bad ? "" : `No retraction found in the ${count(all.length - dark, "reference", "references")} we checked.`,
    dark ? `${count(dark, "reference was", "references were")} not checked.` : "",
    bare ? `${count(bare, "line has", "lines have")} no citation we could read.` : "",
  ].filter(Boolean).join(" ");
}

const SAMPLE = `ChatGPT has a large positive effect on learning [1]. AI tutors can help students learn physics [1, 2]. Students can do worse on exams once a plain chatbot is taken away [3]. A review of 37 maths studies also found a positive effect [4]. Teachers will need time to adapt.

References
[1] Wang and Fan (2025). The effect of ChatGPT on students' learning performance, learning perception, and higher-order thinking. https://doi.org/10.1057/s41599-025-04787-y
[2] Kestin et al. (2025). AI tutoring outperforms in-class active learning. https://doi.org/10.1038/s41598-025-97652-6
[3] Bastani et al. (2025). Generative AI without guardrails can harm learning. https://doi.org/10.1073/pnas.2422633122
[4] LLAMA LIMA (2026). arXiv:2601.18685`;

if (typeof module !== "undefined") module.exports = { findDois, parseRefs, splitDraft, readLines, parseDraft, readNotice, lookUp, checkRefs, judgeLine, summarise, SAMPLE, MAX_REFS };
