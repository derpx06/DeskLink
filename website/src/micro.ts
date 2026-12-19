// Small answers to the reader's hand: a scroll line, a pulled button, tilting cards, a light on the Private card, a copy pop.
const still = matchMedia("(prefers-reduced-motion: reduce)").matches, fine = matchMedia("(hover: hover) and (pointer: fine)").matches;
const root = document.documentElement, prog = document.querySelector<HTMLElement>(".prog");

if (prog) {
  const line = () => prog.style.setProperty("--sp", String(scrollY / Math.max(1, root.scrollHeight - innerHeight)));
  addEventListener("scroll", line, { passive: true }); line();
}

document.addEventListener("click", (e) => {   // the copy button gives a small pop as it says "Copied"
  const b = (e.target as Element).closest<HTMLElement>("[data-copy]");
  if (b && !still) { b.classList.remove("pop"); void b.offsetWidth; b.classList.add("pop"); }
});

if (fine && !still) {
  // big buttons lean a few pixels toward the pointer
  for (const b of document.querySelectorAll<HTMLElement>(".btn.big")) {
    b.addEventListener("pointermove", (e) => { const r = b.getBoundingClientRect(); b.style.setProperty("--mx", `${((e.clientX - r.left) / r.width - 0.5) * 8}px`); b.style.setProperty("--my", `${((e.clientY - r.top) / r.height - 0.5) * 6}px`); });
    b.addEventListener("pointerleave", () => { b.style.removeProperty("--mx"); b.style.removeProperty("--my"); });
  }
}


