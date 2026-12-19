// footer: the giant wordmark is lit where the pointer is (a tap on touch); on first view a light runs once from "Desk" to "Link"
const word = document.querySelector<HTMLElement>(".fx-word");
const foot = word?.closest("footer");
if (word && foot) {
  let raf = 0;
  const set = (x: number, y: number) => { word.style.setProperty("--fx", `${x}%`); word.style.setProperty("--fy", `${y}%`); };
  const aim = (e: PointerEvent) => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => {
      const r = word.getBoundingClientRect();
      set(Math.round(((e.clientX - r.left) / r.width) * 100), Math.round(((e.clientY - r.top) / r.height) * 100));
    });
  };
  foot.addEventListener("pointermove", aim, { passive: true });
  foot.addEventListener("pointerdown", aim, { passive: true });
  foot.addEventListener("pointerleave", () => { cancelAnimationFrame(raf); set(50, 35); });
  new IntersectionObserver(([en], io) => {
    if (!en.isIntersecting) return;
    io.disconnect();
    word.classList.add("lit");   // CSS runs it only without prefers-reduced-motion
    word.addEventListener("animationend", () => word.classList.remove("lit"), { once: true });
  }, { threshold: 0.5 }).observe(word);
}

// footer scene: the layers settle as the scene scrolls into view and lean away from a mouse over the footer. One rAF loop,
// eased the same at any refresh rate, running only while the scene is on screen and something is still moving.
const scene = document.querySelector<HTMLElement>(".fx-scene");
const still = matchMedia("(prefers-reduced-motion: reduce)");
if (scene && foot && !still.matches && !(navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData) {
  const fine = matchMedia("(hover: hover) and (pointer: fine)").matches;
  const now = { p: 0, x: 0, y: 0 }, aim = { p: 0, x: 0, y: 0 };
  let on = false, raf = 0, last = 0;
  const progress = () => { const r = scene.getBoundingClientRect(); return Math.min(1, Math.max(0, (innerHeight - r.top) / r.height)); };
  const tick = (t: number) => {
    raf = 0;
    const dt = last ? Math.min((t - last) / 1000, 0.05) : 0.016; last = t;
    aim.p = progress();
    const f = 1 - Math.exp(-dt * 7);
    let moving = false;
    for (const k of ["p", "x", "y"] as const) { now[k] += (aim[k] - now[k]) * f; if (Math.abs(aim[k] - now[k]) > 0.0005) moving = true; else now[k] = aim[k]; }
    scene.style.setProperty("--p", now.p.toFixed(4));
    scene.style.setProperty("--px", now.x.toFixed(4));
    scene.style.setProperty("--py", now.y.toFixed(4));
    if (on && moving) raf = requestAnimationFrame(tick); else last = 0;
  };
  const kick = () => { if (on && !raf) raf = requestAnimationFrame(tick); };
  scene.style.setProperty("--p", String(progress()));
  now.p = progress();
  new IntersectionObserver(([en]) => { on = en.isIntersecting; kick(); }, { rootMargin: "10% 0px" }).observe(scene);
  addEventListener("scroll", kick, { passive: true });
  addEventListener("resize", kick, { passive: true });
  if (fine) {
    foot.addEventListener("pointermove", (e) => { aim.x = (e.clientX / innerWidth) * 2 - 1; aim.y = Math.min(1, Math.max(-1, ((e.clientY - scene.getBoundingClientRect().top) / scene.offsetHeight) * 2 - 1)); kick(); }, { passive: true });
    foot.addEventListener("pointerleave", () => { aim.x = 0; aim.y = 0; kick(); });
  } else if ("DeviceOrientationEvent" in window && typeof (DeviceOrientationEvent as unknown as { requestPermission?: unknown }).requestPermission !== "function") {
    // a phone's tilt, relative to how it was held at first; only where no permission prompt is needed (never on iOS)
    let rest: [number, number] | null = null;
    const clamp = (v: number) => Math.max(-1, Math.min(1, v / 20));
    addEventListener("deviceorientation", (e) => {
      if (!on || e.gamma == null || e.beta == null) return;
      rest ??= [e.gamma, e.beta];
      aim.x = clamp(e.gamma - rest[0]); aim.y = clamp(e.beta - rest[1]); kick();
    }, { passive: true });
  }
  still.addEventListener("change", () => { if (still.matches) { on = false; ["--p", "--px", "--py"].forEach((v) => scene.style.removeProperty(v)); } });
}
export {};

// night: the footer's own night layers (cut from the hero's night render), once published (data-night-foot="1" on <html>).
// Without them the day layers are darkened in CSS (html:not(.foot-night)).
const de = document.documentElement;
const nightFoot = () => {
  const n = de.dataset.theme === "night" && de.dataset.nightFoot === "1";
  de.classList.toggle("foot-night", n);
  for (const im of document.querySelectorAll<HTMLImageElement>(".fx-scene img.fs-l"))
    for (const a of ["srcset", "src"]) { const v = im.getAttribute(a); if (v) im.setAttribute(a, n ? v.replace(/foot\/(?!night\/)/g, "foot/night/") : v.replace(/foot\/night\//g, "foot/")); }
};
nightFoot();
new MutationObserver(nightFoot).observe(de, { attributes: true, attributeFilter: ["data-theme"] });
