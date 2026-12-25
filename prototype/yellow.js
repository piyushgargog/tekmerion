// More movement for the yellow page, and a table of which line rests on which source.
// The rule for what falls stays in report.js and app.js. Load before motion.js, so the table fades in too.
(() => {
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const pick = document.getElementById("pick"), bar = document.getElementById("bar");
  const pickFor = (n) => pick.querySelector(`[data-n="${n}"]`);
  const restart = (el, name) => { el.classList.remove(name); void el.offsetWidth; el.classList.add(name); };

  /* ---------- The table ---------- */
  const nums = Object.keys(SOURCES).map(Number);
  const map = document.createElement("section");
  map.className = "paper"; map.id = "map"; map.setAttribute("aria-labelledby", "maph");
  const head = nums.map((n) => `<th role="columnheader" scope="col" data-col="${n}"><button type="button" aria-label="Cross out source ${n}, ${SOURCES[n].short}">(${n})<span>${SOURCES[n].short}</span></button></th>`).join("");
  const rows = LINES.map((l, i) => {
    const rests = l.restsOn ? `<small>Rests on line ${l.restsOn.map((id) => LINES.findIndex((x) => x.id === id) + 1).join(", ")}</small>` : "";
    const cells = nums.map((n, k) => `<td role="cell" data-col="${n}">${l.from?.includes(n)
      ? `<i class="dot" style="--k:${i * 2 + k}" role="img" aria-label="rests on (${n})"></i>` : `<i class="none" aria-hidden="true"></i>`}</td>`).join("");
    return `<tr role="row" data-id="${l.id}" style="--i:${i}"><th role="rowheader" scope="row"><b>${i + 1}.</b> ${l.text}${rests}</th>${cells}<td role="cell"><span class="badge">Stands</span></td></tr>`;
  }).join("");
  map.innerHTML = `<h2 id="maph">What rests on what</h2><p class="hint2">Tap a source number to cross it out.</p>
    <table role="table"><thead><tr role="row"><th role="columnheader" scope="col">Line</th>${head}<th role="columnheader" scope="col">Now</th></tr></thead><tbody>${rows}</tbody></table>
    <p id="tally"><span><b data-count="stands">0</b> stand</span><span><b data-count="falls">0</b> fall</span><span><b data-count="check">0</b> to check</span></p>`;
  document.querySelector(".desk").after(map);

  const table = map.querySelector("table"), tally = map.querySelector("#tally");
  table.querySelectorAll("thead button").forEach((b) => b.addEventListener("click", () => pickFor(b.parentElement.dataset.col).click()));

  const WORD = { same: "Stands", stands: "Stands", falls: "Fell", check: "Check" };
  const LOOK = { same: "stands", stands: "stands", falls: "falls", check: "check" };
  function update() {
    const crossed = new Set(nums.filter((n) => pickFor(n).getAttribute("aria-pressed") === "true"));
    const now = judge(crossed), count = { stands: 0, falls: 0, check: 0 };
    table.querySelectorAll("tbody tr").forEach((row) => {
      const state = now[row.dataset.id].state, look = LOOK[state], badge = row.querySelector(".badge");
      count[look]++;
      if (row.dataset.look && row.dataset.look !== look) { restart(row, "hit"); restart(badge, "flip-in"); }
      row.dataset.look = look;
      badge.textContent = WORD[state];
    });
    table.querySelectorAll("[data-col]").forEach((c) => c.classList.toggle("gone", crossed.has(+c.dataset.col)));
    table.querySelectorAll("thead button").forEach((b) => b.setAttribute("aria-pressed", crossed.has(+b.parentElement.dataset.col)));
    for (const key of Object.keys(count)) {
      const el = tally.querySelector(`[data-count="${key}"]`);
      if (el.textContent !== String(count[key])) { el.textContent = count[key]; restart(el, "bump"); }
    }
  }
  new MutationObserver(update).observe(pick, { subtree: true, attributeFilter: ["aria-pressed"] });
  update();

  if (still) return;

  // Rows slide in once the table is on screen.
  if ("IntersectionObserver" in window) {
    table.classList.add("waiting");
    new IntersectionObserver(([e], watcher) => {
      if (!e.isIntersecting) return;
      table.classList.replace("waiting", "play");
      watcher.disconnect();
    }, { rootMargin: "0px 0px -15% 0px" }).observe(table);
  }

  /* ---------- Heading words drop in, then a red pen underlines the point ---------- */
  const split = (node, from) => {
    const words = node.textContent.trim().split(" ").map((w, i) => {
      const span = document.createElement("span");
      span.className = "word"; span.style.setProperty("--k", from + i); span.textContent = w;
      return span;
    });
    const box = document.createElement("span");
    box.append(...words.flatMap((w, i) => (i ? [" ", w] : [w])));
    node.replaceWith(box, " ");
    return box;
  };
  const h1 = document.querySelector("h1");
  split(h1.firstChild, 0);
  split(h1.querySelector(".nb").firstChild, 4).classList.add("under");

  /* ---------- The bar's sentence slides up when it changes ---------- */
  const sum = document.getElementById("sum");
  new MutationObserver(() => restart(sum, "say")).observe(sum, { childList: true });

  /* ---------- A ring where you tap a button ---------- */
  addEventListener("pointerdown", (e) => {
    const b = e.target.closest("button, .jump a");
    if (!b) return;
    const ring = document.body.appendChild(document.createElement("i"));
    ring.className = "ripple" + (bar.contains(b) ? " light" : "");
    ring.style.left = e.clientX + "px"; ring.style.top = e.clientY + "px";
    ring.addEventListener("animationend", () => ring.remove());
  });
})();
