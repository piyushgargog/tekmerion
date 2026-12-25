// Draws the report and plays the cross-out once when the page opens.
const $ = (id) => document.getElementById(id);
const crossed = new Set();
const MARK = {
  stands: "M5 18 L12 25 L27 6",
  falls: "M7 7 L25 25 M25 7 L7 25",
  check: "M9 11 C9 3 23 3 23 11 C23 17 16 16 16 21 M16 27 L16 27.2",
};
const WHY = { stands: "", falls: "", check: "check again! " };
let demo = null; // the timers of the opening demo, or null once it is over
let touched = false; // true once the visitor has crossed something out

const cites = (nums) => ` <span class="cites">(${nums.map((n) => `<span class="cite" data-c="${n}">${n}</span>`).join(", ")})</span>`;

$("lines").innerHTML = LINES.map((l) => `<li class="line" id="l-${l.id}"><span class="txt"><span class="cut">${l.text}</span></span>${l.from ? cites(l.from) : ""}<p class="note"></p><p class="why pen"></p><div class="slot"></div></li>`).join("");
$("srcs").innerHTML = Object.entries(SOURCES).map(([n, s]) => `<li class="src" id="s-${n}"><p class="nm"><span class="cut">(${n}) ${s.name}</span></p>${s.flag ? `<p class="flag">${s.flag}</p>` : ""}<p class="q">${s.what}. “...${s.quote}...” <a href="${s.url}" target="_blank" rel="noopener" aria-label="Open paper: ${s.name}">Open paper</a></p></li>`).join("");
$("pick").innerHTML = Object.entries(SOURCES).map(([n, s]) => `<button type="button" data-n="${n}" aria-pressed="false" aria-label="Cross out source ${n}, ${s.name}${s.flag ? ", " + s.flag : ""}"><span class="who">(${n}) ${s.short}<svg viewBox="0 0 100 20" preserveAspectRatio="none" aria-hidden="true"><path d="M1 15 C28 9 58 13 99 5"/></svg></span>${s.flag ? "<small>Retracted</small>" : ""}</button>`).join("");

function drawLine(l, v) {
  const el = $("l-" + l.id);
  if (el.dataset.now === v.state + v.why) return; // unchanged, so don't replay its marks
  el.dataset.now = v.state + v.why;
  el.className = "line " + v.state;
  el.querySelector(".mark")?.remove();
  if (MARK[v.state]) el.insertAdjacentHTML("beforeend", `<svg class="mark" viewBox="0 0 32 32" aria-hidden="true"><path d="${MARK[v.state]}"/></svg>`);
  el.querySelector(".note").textContent = v.state === "same" ? v.why : "";
  el.querySelector(".why").textContent = v.state === "same" ? "" : (WHY[v.state] + v.why).toLowerCase();
}

function drawFix(l, v) {
  const slot = $("l-" + l.id).querySelector(".slot");
  const fix = v.state === "falls" ? repairFor(l, crossed) : null;
  const html = v.state !== "falls" ? "" : fix
    ? `<div class="fix"><b>New line</b>${fix.text}${cites(fix.from)}<p class="note">Rewritten by hand. Our AI agents will do this step.</p></div>`
    : `<div class="fix"><p class="note">Next, our AI agents would look for new proof. If they find none, you decide.</p></div>`;
  if (slot.dataset.now !== html) { slot.innerHTML = html; slot.dataset.now = html; }
}

function draw() {
  const r = judge(crossed), count = { stands: 0, falls: 0, check: 0, same: 0 };
  for (const l of LINES) { count[r[l.id].state]++; drawLine(l, r[l.id]); drawFix(l, r[l.id]); }
  document.querySelectorAll("[data-c]").forEach((c) => c.classList.toggle("off", crossed.has(+c.dataset.c)));
  document.querySelectorAll("[data-n]").forEach((b) => { const on = crossed.has(+b.dataset.n); b.setAttribute("aria-pressed", on); $("s-" + b.dataset.n).classList.toggle("crossed", on); });
  const up = count.stands + count.same;
  $("sum").textContent = demo ? (crossed.size ? "The journal took paper (1) back in April 2026. Out it goes." : "Every line here rests on a source.")
    : !touched ? "One line fell. Your turn: cross out any source."
    : !crossed.size ? "Nothing crossed out. Tap a source."
    : `${count.falls} ${count.falls === 1 ? "line falls" : "lines fall"}, ${count.check} to check again, ${up} still ${up === 1 ? "stands" : "stand"}`;
  $("act").hidden = !demo && !crossed.size;
  $("act").textContent = demo ? "Skip" : "Put back";
}

function endDemo() { demo?.forEach(clearTimeout); demo = null; }

$("pick").addEventListener("click", (e) => {
  const b = e.target.closest("[data-n]");
  if (!b) return;
  endDemo(); touched = true;
  const n = +b.dataset.n;
  crossed.has(n) ? crossed.delete(n) : crossed.add(n);
  draw();
});
$("act").addEventListener("click", () => {
  if (demo) { endDemo(); crossed.add(1); }
  else { touched = true; crossed.clear(); $("pick").querySelector("button").focus({ preventScroll: true }); }
  draw();
});

// With reduced motion the same steps play, but the styles show each one without movement.
demo = [setTimeout(() => { crossed.add(1); draw(); }, 1700), setTimeout(() => { endDemo(); draw(); }, 6200)];
draw();
