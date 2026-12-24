export {};
// Day and night: the head script picks before paint (a saved choice, else the system's); the switch swaps and saves it.
// Until someone chooses, the page follows the system as it changes.
const root = document.documentElement, dark = matchMedia("(prefers-color-scheme: dark)");
// the colour of the phone's own status bar goes with the page, not with the phone's setting
const metas = [...document.querySelectorAll<HTMLMetaElement>("meta[name=theme-color]")], [lit, dim] = metas.map((m) => m.content);
const label = () => {
  const night = root.dataset.theme === "night";
  metas.forEach((m) => { m.content = night ? dim : lit; });
  document.querySelectorAll<HTMLButtonElement>(".theme").forEach((b) => b.setAttribute("aria-label", night ? "Switch to light mode" : "Switch to dark mode"));
};
const saved = () => { try { return localStorage.getItem("theme"); } catch { return null; } };
dark.addEventListener("change", () => { if (!saved()) { root.dataset.theme = dark.matches ? "night" : "day"; label(); } });
for (const b of document.querySelectorAll<HTMLButtonElement>(".theme")) b.addEventListener("click", () => {
  const swap = () => { root.dataset.theme = root.dataset.theme === "night" ? "day" : "night"; try { localStorage.setItem("theme", root.dataset.theme); } catch {} label(); };
  if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return swap();
  // the new theme opens as a circle out of the button
  const r = b.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2, far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(swap).ready.then(() => root.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] }, { duration: 650, easing: "cubic-bezier(.4,0,.1,1)", pseudoElement: "::view-transition-new(root)" })).catch(() => {});
});
label();

/* small answers to the mouse, on every page: a pill that slides along the main links, and large buttons that lean towards the pointer */
if (matchMedia("(hover: hover) and (pointer: fine)").matches && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const links = document.querySelector<HTMLElement>(".links");
  links?.addEventListener("pointerover", (e) => { const a = (e.target as Element).closest("a"); if (a) { links.style.setProperty("--x", a.offsetLeft + "px"); links.style.setProperty("--w", a.offsetWidth + "px"); } });
  for (const b of document.querySelectorAll<HTMLElement>(".btn.big")) {
    b.addEventListener("pointermove", (e) => { const r = b.getBoundingClientRect(); b.style.setProperty("--bx", ((e.clientX - r.left) / r.width - .5) * 12 + "px"); b.style.setProperty("--by", ((e.clientY - r.top) / r.height - .5) * 8 + "px"); });
    b.addEventListener("pointerleave", () => { b.style.removeProperty("--bx"); b.style.removeProperty("--by"); });
  }
}
