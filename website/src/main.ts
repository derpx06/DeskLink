import "./styles/main.css";
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import Lenis from "lenis";
import QRCode from "qrcode";
import { Stage, type DeviceName } from "./stage";
import { Light } from "./light";
import { Fx, type Chip } from "./fx";
import { installPicker } from "./install";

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
  hero: { layout: "hero", screens: { laptop: shot("desk-home"), tablet: shot("tab-home"), phone: shot("phone-home") }, light: ["laptop", "phone"] },
  pair: { layout: "pair", screens: { laptop: shot("desk-pair"), phone: shot("phone-pair") }, light: ["laptop", "phone"] },
  files: { layout: "side", screens: { laptop: shot("desk-files"), phone: shot("phone-files") }, light: ["laptop", "phone"], fx: (f) => f.travel(chips.files, "laptop", "phone") },
  clipboard: { layout: "side", screens: { laptop: shot("desk-home"), phone: shot("phone-clipboard") }, light: ["phone", "laptop"], fx: (f) => f.travel(chips.clip, "phone", "laptop") },
  bucket: { layout: "side", screens: { laptop: shot("desk-bucket"), phone: shot("phone-bucket") }, light: ["laptop", "phone"], fx: (f) => f.travel(chips.bucket, "laptop", "phone") },
  insert: { layout: "phoneHero", screens: { laptop: shot("desk-files"), phone: shot("phone-insert") }, light: ["phone", "laptop"], fx: (f) => f.travel(chips.insert, "phone", "laptop") },
  notifications: { layout: "side", screens: { laptop: shot("desk-notifications"), phone: shot("phone-home") }, light: ["phone", "laptop"], fx: (f) => f.travel(chips.notes, "phone", "laptop") },
  calls: { layout: "side", screens: { laptop: shot("desk-contacts"), phone: shot("phone-home") }, light: ["phone", "laptop"], fx: (f) => f.travel(chips.calls, "phone", "laptop") },
  media: { layout: "side", screens: { laptop: shot("desk-media"), phone: shot("phone-home") }, light: ["laptop", "phone"], fx: (f) => f.travel(chips.media, "phone", "laptop") },
  view: { layout: "tablet", screens: { tablet: shot("tab-view"), laptop: shot("desk-home") }, light: ["laptop", "tablet"] },
  mirror: { layout: "mirror", screens: { laptop: shot("desk-phone-screen"), phone: shot("phone-home") }, light: ["phone", "laptop"] },
  glide: { layout: "glide", screens: { laptop: shot("desk-home"), phone: shot("phone-home") }, light: ["laptop", "phone"], fx: (f) => f.glide() },
  extend: { layout: "extend", screens: { laptop: shot("desk-home"), tablet: shot("tab-extend") }, light: ["laptop", "tablet"] },
  terminals: { layout: "work", screens: { laptop: shot("desk-terminals"), phone: shot("phone-terminals") }, light: ["laptop", "phone"], fx: (f) => f.travel(chips.term, "laptop", "phone") },
  notes: { layout: "work", screens: { laptop: shot("desk-notes"), phone: shot("phone-notes") }, light: ["phone", "laptop"] },
  find: { layout: "work", screens: { laptop: shot("desk-find"), phone: shot("phone-notes") }, light: null },
  more: { layout: "gone", light: null },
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

let active = "";
function enter(name: string) {
  if (name === active) return;
  active = name;
  const b = BEATS[name];
  stage.go(b.layout);
  for (const [d, src] of Object.entries(b.screens ?? {})) stage.show(d as DeviceName, src);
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
  light.strength = 0;
  light.reach = 0;
  light.start();
  const title = document.querySelector<HTMLElement>("[data-split]")!;
  const words = splitWords(title);
  const intro = gsap.timeline({ defaults: { ease: "expo.out" } });
  intro
    .set([".hero .lede", ".hero .actions", ".hero .facts"], { autoAlpha: 0, y: 18 })
    .set(words, { yPercent: 110, autoAlpha: 0 })
    .to(light, { strength: 1, duration: 0.6, ease: "power2.out" }, 0.25)
    .to(light, { reach: 1, duration: 1.3, ease: "power3.inOut" }, 0.35)
    .add(() => enter("hero"), 0.9)
    .to(words, { yPercent: 0, autoAlpha: 1, duration: 1.1, stagger: 0.08 }, 1.15)
    .to([".hero .lede", ".hero .actions", ".hero .facts"], { autoAlpha: 1, y: 0, duration: 1, stagger: 0.1 }, 1.6);

  /* ---------------- Chapters drive the desk ---------------- */
  const at = (el: Element | null, name: string, start = "top 60%") => el && ScrollTrigger.create({
    trigger: el, start, end: "bottom 40%",
    onEnter: () => enter(name), onEnterBack: () => enter(name),
  });
  at(document.querySelector("#top"), "hero", "top top");
  at(document.querySelector("#pair"), "pair");
  document.querySelectorAll<HTMLElement>("[data-beat]").forEach((el) => at(el, el.dataset.beat!, "top 55%"));
  at(document.querySelector("#more"), "more");
  ScrollTrigger.create({ trigger: "#linux", start: "top 80%", onEnter: () => enter("end"), onLeaveBack: () => enter("more") });

  // Headings rise into place once, the first time they are reached.
  gsap.utils.toArray<HTMLElement>(".chapter h2").forEach((h) => {
    gsap.from(h, { y: 40, autoAlpha: 0, duration: 1.1, ease: "expo.out", scrollTrigger: { trigger: h, start: "top 85%", once: true } });
  });

  addEventListener("resize", () => { stage.go(stage.current, true); ScrollTrigger.refresh(); });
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
