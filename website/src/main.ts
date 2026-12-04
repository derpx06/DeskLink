import "./styles/main.css";
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import Lenis from "lenis";
import QRCode from "qrcode";
import { Stage, type DeviceName, type Crop } from "./stage";
import { Light } from "./light";
import { Fx, type Chip } from "./fx";
import { installPicker } from "./install";
import type { Desk } from "./desk3d";

gsap.registerPlugin(ScrollTrigger);

const doc = document.documentElement;
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
if (reduced) doc.classList.add("reduced");

installPicker(document);

// The Android link as a QR code, for visitors reading on their computer.
const qr = document.querySelector<HTMLElement>("[data-android-qr]");
if (qr) {
  QRCode.toString("https://github.com/derpx06/DeskLink/releases/latest", { type: "svg", margin: 0, color: { dark: "#07080B", light: "#FFFFFF" } })
    .then((svg) => { qr.innerHTML = svg; })
    .catch(() => qr.remove());
}

// The bar goes solid once the page moves.
const bar = document.querySelector<HTMLElement>("[data-bar]")!;
const solid = () => bar.toggleAttribute("data-solid", scrollY > 24);
addEventListener("scroll", solid, { passive: true });
solid();

/* ---------------- The desk ---------------- */

const shot = (name: string) => `${import.meta.env.BASE_URL}shots/${name}.webp`;

interface Beat {
  layout: string;
  screens?: Partial<Record<DeviceName, string>>;
  crop?: Partial<Record<DeviceName, Crop>>;
  light?: [DeviceName, DeviceName] | null;
  fx?: (fx: Fx) => void;
}

const chips = {
  files: [{ icon: "file", title: "Thesis-final.pdf", meta: "12.4 MB · fast lane" }, { icon: "file", title: "IMG_2041.jpg", meta: "3.1 MB" }] as Chip[],
  clip: [{ icon: "clip", title: "https://deskl.ink/…", meta: "Copied on the phone" }] as Chip[],
  bucket: [{ icon: "folder", title: "Bucket", meta: "3 files in step" }] as Chip[],
  insert: [{ icon: "camera", title: "Scanned page", meta: "Into your document" }] as Chip[],
  notes: [{ icon: "bell", title: "Mira", meta: "Running 5 min late" }, { icon: "bell", title: "Calendar", meta: "Stand-up in 10 minutes" }] as Chip[],
  calls: [{ icon: "phone", title: "Mira is calling", meta: "Answer on the phone" }] as Chip[],
  media: [{ icon: "play", title: "Now playing", meta: "Paused from the phone" }] as Chip[],
  term: [{ icon: "term", title: "~/api", meta: "Continue on your phone?" }] as Chip[],
};

const BEATS: Record<string, Beat> = {
  hero: { layout: "hero", screens: { laptop: shot("desk-home"), phone: shot("phone-home"), tablet: shot("tab-home") }, light: null },
  phone: { layout: "phone", screens: { phone: shot("phone-home") }, light: null },
  pair: { layout: "laptop", screens: { laptop: shot("desk-pair"), phone: shot("phone-pair") }, light: null },
  files: { layout: "laptop", screens: { laptop: shot("desk-files") }, light: null },
  alerts: { layout: "laptop", screens: { laptop: shot("desk-notifications") }, light: null },
  view: { layout: "tablet", screens: { tablet: shot("tab-view") }, light: null },
  glide: { layout: "glide", screens: { laptop: shot("desk-home"), phone: shot("phone-home") }, light: ["laptop", "phone"], fx: (f) => f.glide() },
  terminals: { layout: "laptop", screens: { laptop: shot("desk-terminals") }, light: null },
  bucket: { layout: "laptop", screens: { laptop: shot("desk-bucket") }, light: null },
  calls: { layout: "laptop", screens: { laptop: shot("desk-contacts") }, light: null },
  media: { layout: "laptop", screens: { laptop: shot("desk-media") }, light: null },
  mirror: { layout: "laptop", screens: { laptop: shot("desk-phone-screen") }, light: null },
  extend: { layout: "tablet", screens: { tablet: shot("tab-extend") }, light: null },
  notes: { layout: "laptop", screens: { laptop: shot("desk-notes") }, light: null },
  private: { layout: "laptop", screens: { laptop: shot("desk-home") }, light: null },
  end: { layout: "gone", light: null },
};

const stageEl = document.querySelector<HTMLElement>("[data-stage]")!;
const stage = new Stage(stageEl);
const light = new Light(stageEl.querySelector<HTMLCanvasElement>("[data-light]")!);
const fx = new Fx(stage);
let lightPair: [DeviceName, DeviceName] | null = ["laptop", "phone"];
// The thread leaves and enters through the screens' facing edges, never across their middles.
light.ends = () => {
  if (!lightPair) return null;
  const [a, b] = lightPair;
  const ca = stage.anchor(a), cb = stage.anchor(b);
  const aLeft = ca.x <= cb.x;
  return [stage.anchor(a, aLeft ? 0.92 : 0.08, 0.42), stage.anchor(b, aLeft ? 0.08 : 0.92, 0.42)];
};

/* ---------------- The 3D desk (falls back to the CSS devices without WebGL) ---------------- */

let desk: Desk | null = null;
const loaderEl = document.querySelector<HTMLElement>("[data-loader]");
const loaderBar = document.querySelector<HTMLElement>("[data-loader-bar]");
const hasWebGL = () => { try { return !!document.createElement("canvas").getContext("webgl2"); } catch { return false; } };

const ready: Promise<void> = (async () => {
  if (reduced || !hasWebGL()) return;
  try {
    const { Desk } = await import("./desk3d");
    const d = new Desk(stageEl.querySelector<HTMLCanvasElement>("[data-gl]")!);
    const urls = Object.values(BEATS).flatMap((b) => Object.values(b.screens ?? {}));
    await d.preload([...urls, shot("tab-home")], (p) => { if (loaderBar) loaderBar.style.transform = `scaleX(${p})`; }, import.meta.env.BASE_URL);
    d.show("laptop", shot("desk-home")); d.show("phone", shot("phone-home")); d.show("tablet", shot("tab-home"));
    desk = d;
    stageEl.classList.add("gl");
    d.resize();
  } catch { desk = null; stageEl.classList.remove("gl"); }
})();
// Never hold the page hostage: show it after 9 s whatever has loaded.
const loaded = Promise.race([ready, new Promise<void>((r) => setTimeout(r, 9000))]).then(() => {
  loaderEl?.setAttribute("data-done", "");
  setTimeout(() => loaderEl?.remove(), 900);
});

let active = "";
function enter(name: string) {
  if (name === active) return;
  active = name;
  const b = BEATS[name];
  if (desk) {
    desk.go(name, b.screens);
    document.querySelectorAll<HTMLElement>("[data-beat]").forEach((el) => el.toggleAttribute("data-active", el.dataset.beat === name));
    return;
  }
  stage.go(b.layout);
  for (const [d, src] of Object.entries(b.screens ?? {})) stage.show(d as DeviceName, src, b.crop?.[d as DeviceName]);
  lightPair = b.light === undefined ? lightPair : b.light;
  gsap.to(light, { strength: b.light ? 1 : 0, duration: 0.8 });
  fx.stop();
  b.fx?.(fx);
  document.querySelectorAll<HTMLElement>("[data-beat]").forEach((el) => el.toggleAttribute("data-active", el.dataset.beat === name));
}

/* ---------------- Reduced motion: a calm, complete page ---------------- */

if (reduced) {
  stage.go("hero", true);
  light.strength = 0.8;
  light.flow = 0;
  light.start();
  addEventListener("resize", () => stage.go("hero", true));
} else {
  /* ---------------- Smooth scroll ---------------- */
  const lenis = new Lenis({ lerp: 0.09, wheelMultiplier: 0.95 });
  lenis.on("scroll", ScrollTrigger.update);
  gsap.ticker.add((t) => lenis.raf(t * 1000));
  gsap.ticker.lagSmoothing(0);
  ScrollTrigger.config({ ignoreMobileResize: true });
  document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]').forEach((a) => a.addEventListener("click", (e) => {
    const id = a.getAttribute("href")!;
    const target = id === "#top" ? 0 : document.querySelector<HTMLElement>(id);
    if (target === null) return;
    e.preventDefault();
    lenis.scrollTo(target, { offset: -64, duration: 1.4 });
  }));

  /* ---------------- The opening: darkness, a point of light, the desk ---------------- */
  stage.go("dark", true);
  light.strength = 0; light.reach = 0; light.start();
  // The opening: darkness, the desk comes up, the laptop opens, the wordmark arrives.
  const first = document.querySelectorAll<HTMLElement>(".scene--hero [data-blur], .scene--hero .hero__actions, .hint");
  gsap.set(first, { autoAlpha: 0 });
  const wmEl = document.querySelector<HTMLElement>("[data-wordmark]");
  if (wmEl) gsap.set(wmEl, { autoAlpha: 0, filter: "blur(18px)" });
  loaded.then(() => {
    desk?.wake();
    enter("hero");
    const intro = gsap.timeline({ delay: 0.5, defaults: { ease: "power3.out" } });
    if (wmEl) intro.to(wmEl, { autoAlpha: 1, filter: "blur(0px)", duration: 1.4 }, 0.6);
    intro.to(first, { autoAlpha: 1, duration: 1, stagger: 0.12 }, 1.6);
  });

  /* ---------------- Scenes drive the desk ---------------- */
  const rail = document.createElement("div");
  rail.className = "rail"; rail.setAttribute("aria-hidden", "true"); rail.innerHTML = "<i></i>";
  document.body.append(rail);
  gsap.to(rail.firstElementChild, { scaleY: 1, ease: "none", scrollTrigger: { trigger: document.body, start: "top top", end: "bottom bottom", scrub: 0.3 } });

  document.querySelectorAll<HTMLElement>("[data-scene]").forEach((el) => {
    const name = el.dataset.scene!;
    ScrollTrigger.create({
      trigger: el, start: "top 55%", end: "bottom 45%",
      onEnter: () => enter(name), onEnterBack: () => enter(name),
      onUpdate: (st) => desk?.setScrub(name, st.progress),
    });
    // Text blurs in, holds, blurs out: never a hard cut, with an empty beat between scenes.
    const items = el.querySelectorAll<HTMLElement>("[data-blur], .hero__actions");
    if (items.length) {
      const tl = gsap.timeline({ scrollTrigger: { trigger: el, start: "top top", end: "bottom bottom", scrub: 0.4 } });
      if (name !== "hero") tl.fromTo(items, { autoAlpha: 0, filter: "blur(14px)", y: 24 }, { autoAlpha: 1, filter: "blur(0px)", y: 0, stagger: 0.04, duration: 0.14, ease: "power2.out" }, 0.04);
      tl.to(items, { autoAlpha: 0, filter: "blur(14px)", y: -24, duration: 0.12, ease: "power2.in" }, 0.84);
    }
  });
  // The wordmark shrinks and travels to the logo slot: the hero becomes the nav.
  const wm = document.querySelector<HTMLElement>("[data-wordmark]");
  if (wm) gsap.to(wm, { scale: 0.07, y: () => -(wm.offsetTop - 18), ease: "power2.inOut", scrollTrigger: { trigger: ".scene--hero", start: "top top", end: "60% top", scrub: 0.4 } });
  ScrollTrigger.create({ trigger: "#linux", start: "top 80%", onEnter: () => enter("end"), onLeaveBack: () => enter("private") });

  addEventListener("resize", () => { stage.go(stage.current, true); ScrollTrigger.refresh(); });

  /* ---------------- Tilt: the desk leans with the pointer, and with the phone in your hand ---------------- */
  const rx = gsap.quickTo(stageEl, "rotationX", { duration: 0.9, ease: "power3.out" });
  const ry = gsap.quickTo(stageEl, "rotationY", { duration: 0.9, ease: "power3.out" });
  gsap.set(stageEl, { transformPerspective: 1400 });
  const lean = (x: number, y: number) => { desk?.setLean(x, y); if (desk) return; ry(Math.max(-1, Math.min(1, x)) * 5); rx(Math.max(-1, Math.min(1, y)) * -4); };
  if (matchMedia("(hover: hover)").matches) {
    addEventListener("pointermove", (e) => lean((e.clientX / innerWidth - 0.5) * 2, (e.clientY / innerHeight - 0.5) * 2), { passive: true });
  }
  // Phones with a motion sensor: tilt follows the horizon. iOS asks permission for this, so it is simply skipped there.
  let base: [number, number] | null = null;
  addEventListener("deviceorientation", (e) => {
    if (e.beta == null || e.gamma == null) return;
    base ??= [e.beta, e.gamma];
    lean((e.gamma - base[1]) / 25, (e.beta - base[0]) / 25);
  }, { passive: true });
}

function splitWords(el: HTMLElement) {
  const out: HTMLElement[] = [];
  const walk = (node: Node) => {
    [...node.childNodes].forEach((n) => {
      if (n.nodeType === Node.TEXT_NODE) {
        const frag = document.createDocumentFragment();
        (n.textContent ?? "").split(/(\s+)/).forEach((part) => {
          if (!part) return;
          if (/^\s+$/.test(part)) { frag.append(part); return; }
          const mask = document.createElement("span");
          mask.className = "mask";
          const w = document.createElement("span");
          w.className = "word";
          w.textContent = part;
          mask.append(w);
          frag.append(mask);
          out.push(w);
        });
        n.replaceWith(frag);
      } else if (n.nodeType === Node.ELEMENT_NODE && (n as Element).tagName !== "BR") walk(n);
    });
  };
  el.setAttribute("aria-label", el.textContent?.replace(/\s+/g, " ").trim() ?? "");
  walk(el);
  return out;
}
