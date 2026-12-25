// The report shown on the page, and the rule that decides what falls.
// Written by hand from the papers' own abstracts and results. No AI runs here.
const SOURCES = {
  1: { name: "Wang and Fan 2025", short: "Wang", what: "Combines 51 studies", flag: "Retracted, April 2026", url: "https://doi.org/10.1057/s41599-025-04787-y",
       quote: "ChatGPT has a large positive impact on improving learning performance" },
  2: { name: "Kestin et al. 2025", short: "Kestin", what: "Harvard physics trial", url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC12179260/",
       quote: "students learn significantly more in less time when using the AI tutor" },
  3: { name: "Bastani et al. 2025", short: "Bastani", what: "Nearly 1,000 maths students", url: "https://pmc.ncbi.nlm.nih.gov/articles/PMC12232635/",
       quote: "when access is subsequently taken away, students actually perform worse than those who never had access" },
  4: { name: "LLAMA LIMA 2026", short: "LLAMA", what: "Combines 37 maths studies, not peer reviewed yet", url: "https://arxiv.org/abs/2601.18685", includes: [3],
       quote: "Results indicate a robust overall positive effect" },
};
// from: sources that back the line. restsOn: other lines it depends on.
// repair: what the line becomes if it falls, and the sources the new line needs.
const LINES = [
  { id: "a", text: "AI tutors can help students learn.", from: [1, 2] },
  { id: "b", text: "ChatGPT has a large positive effect on learning.", from: [1],
    repair: { text: "It depends how AI is used. A well-built tutor helped. A plain chatbot hurt later exam scores.", from: [2, 3] } },
  { id: "c", text: "So its broad use should be encouraged.", restsOn: ["b"] },
  { id: "d", text: "AI can raise maths scores.", from: [3, 4], note: "2 sources, but (4) already counts (3)" },
  { id: "e", text: "Take a plain chatbot away, and exam scores can drop.", from: [3] },
];
const list = (n) => n.map((i) => `(${i})`).join(" and ");
// crossed: Set of source numbers. Returns { lineId: { state, why } }
function judge(crossed, lines = LINES, sources = SOURCES) {
  const out = {};
  const visit = (id) => {
    if (out[id]) return out[id];
    const line = lines.find((l) => l.id === id);
    if (line.from) {
      const left = line.from.filter((n) => !crossed.has(n)), gone = line.from.filter((n) => crossed.has(n));
      if (!gone.length) out[id] = { state: "same", why: line.note || "" };
      else if (!left.length) out[id] = { state: "falls", why: line.from.length > 1 ? "Lost all its sources" : "Lost its only source" };
      else {
        const inside = left.filter((n) => (sources[n].includes || []).some((k) => gone.includes(k)));
        out[id] = left.every((n) => sources[n].flag)
          ? { state: "check", why: `Only ${list(left)} left, and it was retracted` }
          : inside.length === left.length
          ? { state: "check", why: `Only ${list(inside)} left, and it counted ${list(gone)} too` }
          : { state: "stands", why: `${list(left)} still backs it` };
      }
    } else {
      const bad = line.restsOn.filter((k) => ["falls", "check"].includes(visit(k).state));
      out[id] = bad.length ? { state: "check", why: "Rests on a line that " + (bad.some((k) => out[k].state === "falls") ? "fell" : "needs checking") } : { state: "same", why: "" };
    }
    return out[id];
  };
  lines.forEach((l) => visit(l.id));
  return out;
}
// The new line for a fallen one, or null if a source it needs is crossed out or retracted.
function repairFor(line, crossed, sources = SOURCES) {
  if (!line.repair || line.repair.from.some((n) => crossed.has(n) || sources[n].flag)) return null;
  return line.repair;
}
if (typeof module !== "undefined") module.exports = { SOURCES, LINES, judge, repairFor };
