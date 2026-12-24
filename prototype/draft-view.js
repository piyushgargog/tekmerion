// The "Check your own draft" part of the page. Pasted text is only ever set as text, never as HTML.
(() => {
  const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
  const TAG = { retracted: ["Retracted", "bad"], concern: ["Expression of concern", "bad"], corrected: ["Corrected, not retracted", ""], none: ["No retraction found", ""], unknown: ["Not checked", "dim"] };
  let running = null;

  function mark(state) {
    const t = document.createElement("template");
    t.innerHTML = `<svg class="mark" viewBox="0 0 32 32" aria-hidden="true"><path d="${MARK[state]}"/></svg>`;
    return t.content.firstChild;
  }
  function lineRow({ text, cites }, found) {
    const v = judgeLine(cites, found), li = make("li", "line " + v.state), txt = make("span", "txt");
    txt.append(make("span", "cut", text)); li.append(txt);
    const pen = MARK[v.state];
    if (v.why) li.append(make("p", pen ? "why pen" : "note", v.why));
    if (pen) li.append(mark(v.state));
    return [li, v.state];
  }
  function refRow(ref, r) {
    const li = make("li", "src" + (r.status === "retracted" ? " crossed" : "")), p = make("p"), [label, cls] = TAG[r.status];
    p.append(make("span", "cut", `(${ref.n}) ${(r.title || ref.text).slice(0, 220)}`));
    li.append(p, make("p", "is " + cls, label + (r.why ? ": " + r.why : "")));
    return li;
  }
  async function run() {
    running?.abort();
    const mine = (running = new AbortController());
    $("out").hidden = true;
    const { refs, lines } = parseDraft($("text").value), cited = lines.filter((l) => l.cites.length);
    if (!$("text").value.trim()) return void ($("say").textContent = "Paste a draft first, or try the sample.");
    if (!refs.length) return void ($("say").textContent = "We couldn’t find a numbered reference list. Put it at the end, under the word “References”, with each one starting like [1].");
    if (!cited.length) return void ($("say").textContent = "We couldn’t find citations like [1] or (1) in the text.");
    let found;
    try { found = await checkRefs(refs, { signal: mine.signal, onStep: (i, n) => { $("say").textContent = `Asking Crossref about reference ${i} of ${n}...`; } }); }
    catch { return; } // a newer check has started
    if (running !== mine) return;
    const rows = cited.map((l) => lineRow(l, found)), falls = rows.filter(([, s]) => s === "falls").length;
    $("dlines").replaceChildren(...rows.map(([li]) => li));
    $("drefs").replaceChildren(...refs.map((r) => refRow(r, found.get(r.n))));
    $("say").textContent = summarise(found, falls, lines.length - cited.length);
    $("out").hidden = false;
    $("linesh").focus({ preventScroll: true });
  }
  $("go").addEventListener("click", run);
  $("try").addEventListener("click", () => { $("text").value = SAMPLE; run(); });

  // The source buttons belong to the report above, so hide them while it is off screen.
  new IntersectionObserver(([e]) => $("bar").classList.toggle("away", !e.isIntersecting), { rootMargin: "0px 0px -140px" }).observe(document.querySelector(".desk"));
})();
