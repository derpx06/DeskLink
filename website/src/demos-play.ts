export {};
/* The feature demos: each figure.v-demo is a short story told by CSS. Step k puts s1..sk on the figure (sections.css
   reads them); this file only moves the step on a timer, plays only while the demo is on screen, holds on hover and
   in a hidden tab, and loops. The markup ships every step class, so no script or reduced motion shows the last frame. */
const still = matchMedia("(prefers-reduced-motion: reduce)");

for (const fig of document.querySelectorAll<HTMLElement>(".v-demo[data-times]")) {
  const times = fig.dataset.times!.split(",").map(Number), caps = fig.dataset.caps!.split("|");
  const cap = fig.querySelector<HTMLElement>(".v-cap")!, pp = fig.querySelector<HTMLButtonElement>(".v-pp")!;
  const sr = document.createElement("span");                  // the whole story, once, for screen readers
  sr.className = "v-sr"; sr.textContent = caps.join(". ") + "."; cap.after(sr); cap.setAttribute("aria-hidden", "true");
  let at = times.length - 1, timer = 0, seen = false, held = false, stopped = false;

  const show = (k: number) => {
    at = k; cap.textContent = caps[k];
    for (let j = 1; j < times.length; j++) fig.classList.toggle("s" + j, j <= k);
  };
  const playing = () => seen && !held && !stopped && !document.hidden && !still.matches;
  const plan = () => { clearTimeout(timer); if (playing()) timer = window.setTimeout(next, times[at]); };
  const next = () => {
    if (at < times.length - 1) { show(at + 1); plan(); return; }
    fig.classList.add("v-fade");                               // the end: fade out, rewind unseen, fade back in
    timer = window.setTimeout(() => {
      fig.classList.add("v-reset"); show(0); void fig.offsetWidth; fig.classList.remove("v-reset", "v-fade"); plan();
    }, 450);
  };
  const rewind = () => { fig.classList.add("v-reset"); show(still.matches ? times.length - 1 : 0); void fig.offsetWidth; fig.classList.remove("v-reset", "v-fade"); };

  rewind();
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; plan(); }, { threshold: 0.45 }).observe(fig);
  if (matchMedia("(hover:hover)").matches) {
    fig.addEventListener("mouseenter", () => { held = true; plan(); });
    fig.addEventListener("mouseleave", () => { held = false; plan(); });
  }
  document.addEventListener("visibilitychange", plan);
  still.addEventListener("change", () => { rewind(); plan(); });
  pp.addEventListener("click", () => {
    stopped = !stopped; pp.setAttribute("aria-pressed", String(stopped));
    pp.setAttribute("aria-label", stopped ? "Play this demo" : "Pause this demo"); plan();
  });
}

// the chapter chips mark the chapter in the middle of the screen
{
  const chips = new Map([...document.querySelectorAll<HTMLAnchorElement>(".v-chips a")].map((a) => [a.hash.slice(1), a]));
  const io = new IntersectionObserver((es) => {
    for (const e of es) if (e.isIntersecting) for (const [id, a] of chips) {
      if (id !== e.target.id) { a.removeAttribute("aria-current"); continue; }
      a.setAttribute("aria-current", "true");
      const bar = a.parentElement!;                               // phones: keep the current chip in sight
      if (bar.scrollWidth > bar.clientWidth) bar.scrollTo({ left: a.offsetLeft - (bar.clientWidth - a.offsetWidth) / 2, behavior: "smooth" });
    }
  }, { rootMargin: "-45% 0px -50% 0px" });
  for (const id of chips.keys()) { const s = document.getElementById(id); if (s) io.observe(s); }
}
