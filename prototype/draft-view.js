// The "Check your own draft" part of the page. Pasted text is only ever set as text, never as HTML.
(() => {
  const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const TAG = { retracted: ["Retracted", "bad"], concern: ["Expression of concern", "bad"], corrected: ["Corrected, not retracted", ""], none: ["No retraction found", ""], unknown: ["Not checked", "dim"], notice: ["This is a retraction notice, not the paper", "bad"] };
  let running = null;

  function mark(state) {
    const t = document.createElement("template");
    t.innerHTML = `<svg class="mark" viewBox="0 0 32 32" aria-hidden="true"><path d="${MARK[state]}"/></svg>`;
    return t.content.firstChild;
  }
  function lineRow({ text, cites }, found) {
    // A line that cites a retracted paper never gets a tick, even with another source left:
    // we can't tell whether that one is enough.
    const v = judgeLine(cites, found), look = v.state === "stands" ? "check" : v.state;
    const li = make("li", "line " + look), txt = make("span", "txt");
    txt.append(make("span", "cut", text)); li.append(txt);
    const pen = MARK[look];
    if (v.why) li.append(make("p", pen ? "why pen" : "note", v.why));
    if (pen) li.append(mark(look));
    return [li, look];
  }
  function refRow(ref, r, cited) {
    const li = make("li", "src" + (r.status === "retracted" ? " crossed" : "")), p = make("p"), [label, cls] = TAG[r.status];
    p.append(make("span", "cut", `(${ref.n}) ${(r.title || ref.text).slice(0, 220)}`));
    const lost = r.status === "retracted" && !cited ? ". We couldn’t find where your text cites it, so look yourself." : "";
    li.append(p, make("p", "is " + cls, label + (r.why ? ": " + r.why : "") + lost));
    return li;
  }
  async function run() {
    running?.abort();
    const mine = (running = new AbortController());
    $("out").hidden = true;
    const { refs, lines } = parseDraft($("text").value), cited = lines.filter((l) => l.cites.length);
    if (!$("text").value.trim()) return void ($("say").textContent = "Paste a draft first, or try the sample.");
    if (!refs.length) return void ($("say").textContent = "We couldn’t find a numbered reference list. Put it at the end, under the word “References”, with each one starting like [1].");
    let found;
    try { found = await checkRefs(refs, { signal: mine.signal, onStep: (i, n) => { $("say").textContent = `Asking Crossref about reference ${i} of ${n}...`; } }); }
    catch { return; } // a newer check has started
    if (running !== mine) return;
    const rows = cited.map((l) => lineRow(l, found)), of = (state) => rows.filter(([, s]) => s === state).length, used = new Set(cited.flatMap((l) => l.cites));
    $("dlines").replaceChildren(...rows.map(([li]) => li));
    $("drefs").replaceChildren(...refs.map((r) => refRow(r, found.get(r.n), used.has(r.n))));
    $("say").textContent = cited.length ? summarise(found, of("falls"), lines.length - cited.length, of("check"))
      : "We couldn’t find citations like [1] in the text, so this covers only your list. " + summarise(found, 0, 0);
    $("dlines").parentElement.hidden = !cited.length;
    $("out").hidden = false;
    (cited.length ? $("linesh") : $("refsh")).focus({ preventScroll: true });
  }
  $("go").addEventListener("click", run);
  $("try").addEventListener("click", () => { $("text").value = SAMPLE; run(); });

  // The source buttons belong to the report above. Hide them once the draft part reaches the middle of the screen.
  new IntersectionObserver(([e]) => $("bar").classList.toggle("away", e.isIntersecting || e.boundingClientRect.top < 0), { rootMargin: "0px 0px -45% 0px" }).observe($("draft"));
})();
