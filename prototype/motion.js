// Movement and extra taps on top of the report. The rule for what falls stays in report.js and app.js.
(() => {
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const bar = document.getElementById("bar"), pick = document.getElementById("pick");
  const pickFor = (n) => pick.querySelector(`[data-n="${n}"]`);

  /* ---------- Fade in on scroll ---------- */
  // Marked with data attributes, because app.js rewrites the class of each line.
  if (!still && "IntersectionObserver" in window) {
    const seen = new IntersectionObserver((entries) => {
      entries.filter((e) => e.isIntersecting).forEach((e, i) => {
        e.target.style.setProperty("--wait", Math.min(i, 6) * 90 + "ms");
        e.target.dataset.shown = "";
        seen.unobserve(e.target);
      });
    }, { rootMargin: "0px 0px -8% 0px" });
    const watch = (els) => els.forEach((el) => { el.dataset.reveal = ""; seen.observe(el); });
    watch(document.querySelectorAll("header, h1, .jump, .paper, .line, .src, #draft > *, footer p"));
    // Results of a draft check arrive later.
    for (const id of ["dlines", "drefs"]) {
      const list = document.getElementById(id);
      if (list) new MutationObserver(() => watch(list.querySelectorAll("li:not([data-reveal])"))).observe(list, { childList: true });
    }
  }

  /* ---------- Red line showing how far you have scrolled ---------- */
  const progress = document.body.appendChild(document.createElement("div"));
  progress.id = "progress";
  progress.setAttribute("aria-hidden", "true");
  const measure = () => {
    const room = document.documentElement.scrollHeight - innerHeight;
    progress.style.transform = `scaleX(${room > 0 ? Math.min(scrollY / room, 1) : 0})`;
  };
  addEventListener("scroll", measure, { passive: true });
  addEventListener("resize", measure);
  measure();

  /* ---------- A cross-out button on each source card ---------- */
  const cards = [...document.querySelectorAll("#srcs .src")].map((card) => {
    const n = card.id.slice(2), b = card.appendChild(document.createElement("button"));
    b.type = "button"; b.className = "flip";
    b.addEventListener("click", () => pickFor(n).click()); // same path as the bar, so app.js does the work
    return [n, b];
  });
  const sync = () => cards.forEach(([n, b]) => {
    const on = pickFor(n).getAttribute("aria-pressed") === "true";
    b.textContent = on ? "Put it back" : "Cross out this source";
    b.setAttribute("aria-label", `${on ? "Put back" : "Cross out"} source ${n}`);
    b.setAttribute("aria-pressed", on);
  });
  new MutationObserver(sync).observe(pick, { subtree: true, attributeFilter: ["aria-pressed"] });
  sync();

  /* ---------- Tap a line to see which sources hold it up ---------- */
  let hintTimer = null;
  document.getElementById("lines").addEventListener("click", (e) => {
    const line = e.target.closest(".line");
    if (!line) return;
    clearTimeout(hintTimer);
    const used = [...line.querySelectorAll(":scope > .cites [data-c]")].map((c) => c.dataset.c);
    pick.querySelectorAll("[data-n]").forEach((b) => b.classList.toggle("hint", used.includes(b.dataset.n)));
    hintTimer = setTimeout(() => pick.querySelectorAll(".hint").forEach((b) => b.classList.remove("hint")), 1800);
  });

  /* ---------- Keep the change on screen ---------- */
  const behaviour = still ? "auto" : "smooth";
  const barTop = () => innerHeight - (bar.classList.contains("away") ? 0 : bar.offsetHeight);
  const states = () => new Map([...document.querySelectorAll("#lines .line")].map((l) => [l, l.dataset.now]));
  let before = null;
  // A real tap on the bar can change lines that are off screen. Bring the first one into view.
  pick.addEventListener("click", () => { before = states(); }, true);
  pick.addEventListener("click", (e) => {
    if (!e.isTrusted || !before) return;
    const table = document.getElementById("map")?.getBoundingClientRect();
    if (table && table.top < barTop() * 0.6 && table.bottom > 120) return; // reading the table: it shows the change itself
    const changed = [...before].filter(([l, was]) => l.dataset.now !== was).map(([l]) => l);
    const visible = changed.some((l) => { const r = l.getBoundingClientRect(); return r.top >= 0 && r.top < barTop() - 40; });
    if (changed.length && !visible) scrollBy({ top: changed[0].getBoundingClientRect().top - 12, behavior: behaviour });
  });
  // On a small screen the opening demo writes its new line behind the bar. Scroll just enough,
  // but only if the visitor hasn't touched anything.
  let busy = false;
  for (const type of ["pointerdown", "wheel", "touchstart", "keydown"]) addEventListener(type, () => { busy = true; }, { once: true, passive: true });
  new MutationObserver((_, watcher) => {
    const fix = document.querySelector("#lines .fix");
    if (!fix) return;
    watcher.disconnect();
    setTimeout(() => {
      const hidden = fix.getBoundingClientRect().bottom - barTop() + 12;
      const room = fix.closest(".line").getBoundingClientRect().top - 12; // never push the fallen line off the top
      if (!busy && scrollY < 10 && hidden > 0 && room < barTop()) scrollBy({ top: Math.min(hidden, room), behavior: behaviour });
    }, 1500);
  }).observe(document.getElementById("lines"), { childList: true, subtree: true });
})();
