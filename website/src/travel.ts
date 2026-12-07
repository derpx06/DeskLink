// One desktop through the page (the Oryzo idea: one object stays on screen, scroll gives it a pose per section).
// It is the hero's last frame, the real screenshot: it detaches where the hero left it, a camera moves over it
// while the feature words change, then it lifts away whole before the cards.
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
gsap.registerPlugin(ScrollTrigger);

const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
const carry = document.querySelector<HTMLElement>(".carry"), priv = document.querySelector<HTMLElement>("#private"), close = document.querySelector<HTMLImageElement>("#close");

// a pose: object centre x/y and width in px, tilt, corner, opacity; camera centre and width as parts of the screenshot
type Pose = { x: number; y: number; w: number; ry: number; rx: number; r: number; o: number; cx: number; cy: number; cw: number };
const A = 1.6;   // the screenshot is 4096x2560

if (carry && priv && close) {
  const trav = document.createElement("div"); trav.className = "trav"; trav.setAttribute("aria-hidden", "true");
  const img = document.createElement("img"); img.src = close.getAttribute("src")!; img.alt = ""; img.decoding = "async";
  trav.append(img); document.body.append(trav);

  let knots: [number, Pose][] = [], start = 0, hand: Pose | null = null;
  const lerp = (a: number, b: number, t: number) => a + (b - a) * t, ease = (t: number) => t * t * (3 - 2 * t);
  const fit = (): Pose => {
    const iw = innerWidth, ih = innerHeight, top = innerWidth < 820 ? 300 : 290, w = Math.min(iw * 0.92, (ih - top - 36) * A, 1240);
    // phones: the frame sits right under the words, leaving the lower half for the phone picture
    const stack = iw < 820 || (iw < 1000 && ih > iw * 1.1);
    const y = stack ? 236 + w / A / 2 : top + (ih - top - 36) / 2 + 8;
    return { x: iw / 2, y, w, ry: 0, rx: 0, r: 14, o: 1, cx: 0.5, cy: 0.5, cw: 1 };
  };
  const build = () => {
    const ih = innerHeight, iw = innerWidth, f = fit(), L = carry.offsetHeight - ih;
    start = carry.getBoundingClientRect().top + scrollY - ih;
    const at = (o: Partial<Pose>): Pose => ({ ...f, ...o });
    const win = at({ cx: 0.363, cy: 0.517, cw: 0.64 }), quick = at({ cx: 0.465, cy: 0.447, cw: 0.3 }), menu = at({ cx: 0.82, cy: 0.21, cw: 0.36 });
    const gone = { ...menu, y: -ih * 0.35, w: menu.w * 0.6, o: 0 };   // leaves whole, upwards, before the cards come in
    knots = [[0, f], [ih, win], [ih + L * 0.27, win], [ih + L * 0.4, quick], [ih + L * 0.6, quick], [ih + L * 0.73, menu], [ih + L, menu], [ih + L + ih * 0.7, gone]];
    hand = null;
  };
  const pose = (d: number): Pose => {
    if (d <= 0) return hand ?? knots[0][1];
    for (let k = 1; k < knots.length; k++) {
      const [d1, b] = knots[k]; if (d > d1) continue;
      const [d0, a0] = knots[k - 1], a = k === 1 && hand ? hand : a0, t = ease((d - d0) / Math.max(1, d1 - d0)), o = {} as Pose;
      for (const key in b) (o as any)[key] = lerp((a as any)[key], (b as any)[key], t);
      return o;
    }
    return knots[knots.length - 1][1];
  };
  const heroStage = close.closest<HTMLElement>(".hero > .stage");
  const draw = (d: number) => {
    // one desktop at a time: once this one has taken over, the hero's copy (scrolling away under it) is hidden
    if (heroStage) heroStage.style.visibility = d > 0 ? "hidden" : "";
    carry.classList.toggle("settled", d >= innerHeight * 0.92);   // the words wait for the desktop to land under them
    if (d < 0 || d > knots[knots.length - 1][0]) { trav.style.visibility = "hidden"; return; }
    if (d < innerHeight * 0.02) {   // the hand-off: take over exactly where the hero left its screen
      const r = close.getBoundingClientRect();
      if (r.width > 0) hand = { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, ry: 0, rx: 0, r: 0, o: 1, cx: 0.5, cy: 0.5, cw: 1 };
    }
    const p = pose(d), h = p.w / A, cw = Math.min(1, p.cw), cx = Math.min(1 - cw / 2, Math.max(cw / 2, p.cx)), cy = Math.min(1 - cw / 2, Math.max(cw / 2, p.cy));
    trav.style.visibility = p.o > 0.01 ? "visible" : "hidden";
    trav.style.opacity = String(p.o); trav.style.width = `${p.w}px`; trav.style.height = `${h}px`; trav.style.borderRadius = `${p.r}px`;
    trav.style.transform = `translate(${p.x - p.w / 2}px,${p.y - h / 2}px) perspective(1600px) rotateY(${p.ry}deg) rotateX(${p.rx}deg)`;
    const iw2 = p.w / cw;
    img.style.width = `${iw2}px`; img.style.transform = `translate(${p.w / 2 - cx * iw2}px,${h / 2 - cy * iw2 / A}px)`;
  };

  build();
  const prog = { d: 0 };
  ScrollTrigger.create({
    trigger: document.body, start: 0, end: "max", invalidateOnRefresh: true, onRefresh: build,
    onUpdate: () => gsap.to(prog, { d: scrollY - start, duration: reduced ? 0 : 0.5, ease: "power3.out", overwrite: true, onUpdate: () => draw(prog.d) }),
  });
  draw(scrollY - start);

  // the words and cards around it arrive with the scroll
  if (!reduced) {
    for (const h of gsap.utils.toArray<HTMLElement>("main section:not(.carry) h2"))
      gsap.from(h, { y: 56, opacity: 0, ease: "power3.out", scrollTrigger: { trigger: h, start: "top 90%", end: "top 62%", scrub: 0.6 } });
    for (const el of gsap.utils.toArray<HTMLElement>(".also .card, .facts li, #get .gpanel, #get .line, #faq details"))
      gsap.from(el, { y: 70, opacity: 0, ease: "power3.out", scrollTrigger: { trigger: el, start: "top 96%", end: "top 70%", scrub: 0.6 } });
    // each device stands up out of a tilt as it scrolls in; the second screen slides in from the side
    for (const im of gsap.utils.toArray<HTMLElement>(".also .cv > *")) {
      const side = im.closest(".c-full") !== null;
      gsap.fromTo(im, { rotateX: side ? 0 : 24, xPercent: side ? 14 : 0, yPercent: 12, scale: 0.92, transformPerspective: 1200, transformOrigin: "50% 100%" },
        { rotateX: 0, xPercent: 0, yPercent: 0, scale: 1, ease: "power2.out", scrollTrigger: { trigger: im.closest(".card")!, start: "top 92%", end: "top 35%", scrub: 0.8 } });
    }
  }
}
