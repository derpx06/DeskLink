/* The scene: the hero's laptop, phone and widgets, moved through the features by the scroll with GSAP. The same elements all the way,
   pinned from the top of the page. Loaded when the page is idle; until then, with reduced motion or without a script, the hero stands
   still and the features follow it as plain sections. Time runs in beats: 0 = leaving the hero, i + 1 = the words of beat i. */
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
gsap.registerPlugin(ScrollTrigger);

type Spot = [x: number, y: number, size: number];
type Plan = { box: [number, number]; lap: Spot[]; pho: Spot[]; tab: Spot[]; note: Spot[]; clip: Spot[]; f1: Spot[]; f2: Spot[]; ext: { lap: number[]; tab: number[] }; wid: Record<string, Spot>; orb: Spot[] };
/* places in a box of this size around the middle of the scene, one for each beat */
const WIDE: Plan = { box: [1440, 810],
  orb: [[-40, 352, .95], [262, 150, .74], [-276, 150, .74], [262, 150, .74], [30, 352, .95], [-250, 150, .74], [0, 508, 1.08], [-40, 352, .95]],
  lap: [[-80, 16, .45], [285, 4, .49], [-298, 4, .49], [285, 4, .49], [-250, -6, .4], [-430, -110, .25], [-1500, -60, .3], [-80, 2, .47]],
  pho: [[318, 50, .57], [-74, 78, .61], [48, 78, .61], [-74, 78, .61], [-74, 900, .61], [620, 900, .5], [0, 206, .94], [330, 40, .6]],
  tab: [[1100, 900, .34], [1100, 900, .34], [1100, 900, .34], [1100, 900, .34], [310, 22, .39], [-240, 30, .53], [-1300, 200, .4], [-1300, 900, .4]],
  note: [[-74, -10, .5], [436, -112, 1.1]], clip: [[-330, -20, .9], [44, 60, .62]], f1: [[-62, 0, .6], [235, -60, 1]], f2: [[-62, 90, .6], [385, 50, 1]], ext: { lap: [0, 0, 1230, 0], tab: [-1005, 0, 0, 0] },
  wid: { t: [-440, 2, .9], a: [-418, 222, .9], n: [424, -30, .9], d2: [444, 144, .9], m: [336, 322, .68] } };
const TALL: Plan = { box: [412, 870],
  orb: [[0, 48, .36], [0, 30, .36], [0, 30, .36], [0, 30, .36], [0, -4, .36], [0, 14, .36], [0, 20, .4], [0, 48, .36]],
  lap: [[-6, -30, .225], [6, -50, .225], [-6, -50, .225], [6, -50, .225], [0, -96, .205], [-70, -120, .13], [-500, -80, .2], [-6, -30, .225]],
  pho: [[116, 66, .36], [-116, 52, .36], [116, 52, .36], [-116, 52, .36], [-116, 900, .36], [118, 900, .3], [0, 24, .63], [116, 66, .36]],
  tab: [[400, 900, .24], [400, 900, .24], [400, 900, .24], [400, 900, .24], [0, 124, .235], [0, 52, .32], [-600, 60, .25], [-600, 900, .2]],
  note: [[-116, 0, .26], [70, -98, .66]], clip: [[-60, -50, .5], [116, 50, .38]], f1: [[-116, 10, .3], [50, -90, .56]], f2: [[-116, 50, .3], [98, -30, .56]], ext: { lap: [0, 0, 0, 1100], tab: [0, -900, 0, 0] },
  wid: { n: [0, -112, .68], t: [0, 20, .68], a: [0, 184, .68] } };
const END = 8.3, BEATS = 8;

export function start() {
  const show = document.querySelector<HTMLElement>(".show")!, stage = show.querySelector<HTMLElement>(".stage")!, root = document.documentElement, q = gsap.utils.selector(show);
  // the page changes height when the scene is pinned, so somebody already reading further down is left where they are
  const y0 = scrollY, below = show.getBoundingClientRect().bottom < innerHeight, h0 = root.scrollHeight; show.classList.add("live"); if (below) scrollTo({ top: y0 + root.scrollHeight - h0, behavior: "instant" });
  const beats = q(".beat") as HTMLElement[], list = document.querySelector<HTMLElement>(".list")!, items = [...list.querySelectorAll("a")];

  gsap.matchMedia().add({ tall: "(max-aspect-ratio: 9/10)", wide: "(min-aspect-ratio: 9/10)" }, (ctx) => {
    const P = ctx.conditions!.tall ? TALL : WIDE, fit = () => Math.min(ctx.conditions!.tall ? 1.24 : 1.7, stage.clientWidth / P.box[0], stage.clientHeight / (stage.clientHeight < 520 ? 900 : P.box[1]));
    const at = (s: Spot) => ({ x: () => s[0] * fit(), y: () => s[1] * fit(), scale: () => s[2] * fit() }), hero = (n: string) => ({ x: () => window.place(true)[n][0], y: () => window.place(true)[n][1], scale: () => window.place(true)[n][2] });
    const tl = gsap.timeline({ defaults: { ease: "power2.inOut", duration: .56, immediateRender: false }, scrollTrigger: { trigger: show, start: 0, end: "bottom bottom", scrub: .3, invalidateOnRefresh: true, onUpdate: (s) => mark(s.progress * END), onRefresh: (s) => mark(s.progress * END) } });
    const first = { immediateRender: true };
    // what can be seen when: [from, how long the fade in takes, until, how long the fade out takes]. Worked out from the time alone,
    // so it is the same scrolling down, scrolling back up, after a jump and after a resize (GSAP's own fades did not come back)
    const seen: [HTMLElement, number, number, number, number][] = [];
    const see = (n: string | HTMLElement, a: number, da: number, b = 99, db = .1) => (typeof n === "string" ? q(n) as HTMLElement[] : [n]).forEach((e) => seen.push([e, a, da, b, db]));
    const look = () => { const t = tl.time(); const all = new Map<HTMLElement, number>(); for (const [e, a, da, b, db] of seen) all.set(e, Math.max(all.get(e) ?? 0, Math.min(1, (t - a) / da, 1 - (t - b) / db))); for (const [e, o] of all) { const s = o.toFixed(3); if (e.style.opacity !== String(+s)) { e.style.opacity = s; e.style.visibility = o > 0 ? "visible" : "hidden"; } } };

    // leaving the hero: the white hill rises behind the devices while the same hill in front of them sinks, and they float free of it
    const vh = () => stage.clientHeight, vw = () => stage.clientWidth, far = () => q(".back")[0].offsetTop + vw() * .09;
    tl.fromTo(q(".halo,.back"), { y: 0 }, { y: () => -far(), duration: .74, ease: "sine.in", ...first }, 0)
      .fromTo(q(".lip"), { y: 0 }, { y: () => -vh() * .05, duration: .14, ease: "none", ...first }, 0)
      .fromTo(q(".say"), { y: 0 }, { y: () => -vh() * .07, duration: .15, ease: "none", ...first }, 0)
      .fromTo(q(".name"), { y: 0 }, { y: () => -vh() * .22, duration: .74, ease: "none", ...first }, 0)
      .fromTo(q(".lap"), hero("lap"), { ...at(P.lap[0]), duration: .8, ease: "sine.inOut", ...first }, 0).fromTo(q(".pho"), hero("pho"), { ...at(P.pho[0]), duration: .74, ease: "sine.out", ...first }, 0)
      .fromTo(q(".orb"), { ...at(P.orb[0]), y: () => vh() * .9 }, { ...at(P.orb[0]), duration: .6, ease: "sine.out", ...first }, .3).fromTo(q(".tab"), at(P.tab[0]), { ...at(P.tab[0]), duration: .01, ...first }, 0);
    see(".lip > *", -1, .1, 0, .11); see(".say", -1, .1, .02, .13); see(".tab", 3.9, .01); see(".orb", .42, .3);
    // the hero's widgets go home, into the phone
    const inn = (s: Spot, k = .3): Spot => [s[0], s[1], s[2] * k];
    (ctx.conditions!.tall ? ["t", "a", "n"] : ["t", "a", "n", "m"]).forEach((n, i) => tl.fromTo(q("." + n + ".wid"), hero(n), { ...at(inn(P.pho[0])), duration: .44, ease: "sine.in", ...first }, i * .04));

    for (let i = 1; i < BEATS; i++) for (const [n, k] of [[".orb", P.orb], [".lap", P.lap], [".pho", P.pho], [".tab", P.tab]] as const) if (k[i] + "" !== k[i - 1] + "") tl.fromTo(q(n), at(k[i - 1]), at(k[i]), i + .22);
    // the words
    beats.forEach((e, i) => { tl.fromTo(e.children, { y: 34 }, { y: 0, duration: .26, stagger: .04, ease: "power2.out" }, i + .62); see(e, i + .62, .2, i < BEATS - 1 ? i + (i === 5 || i === 6 ? 1.22 : 1.28) : 99, .12); }); // sooner where the violet or the white rises behind them
    // what is on each screen
    see(".w-term", 6.4, .1); see(".p-term", 7.2, .01); tl.fromTo(q(".p-term"), { clipPath: "inset(100% 0% 0% 0%)" }, { clipPath: "inset(0% 0% 0% 0%)", duration: .34, ease: "power3.out" }, 7.2); // slides up over the widgets, as an app opens
    see(".w-notif", 1.4, .2, 2.4, .2); see(".p-act", 2.4, .2, 5.9); see(".p-files", 3.4, .2, 5.9); see(".lap .w-files", 3.4, .2, 5.4, .2); see(".lap .w-ext", 4.3, .1, 5.62); see(".tab .w-ext", 4.2, .01); see(".mirror", 5.4, .2); see(".mirror .w-home", 5.4, .01); see(".p-wid", 5.9, .1, 7.6, .01);
    // what passes between them
    const fly = (n: string, k: Spot[], t: number) => { tl.fromTo(q(n), at(k[0]), { ...at(k[1]), duration: .42 }, t); see(n, t, .08, Math.ceil(t) + .24, .12); };
    fly(".msg", P.note, 1.72); fly(".clip", P.clip, 2.72); fly(".f1", P.f1, 3.7); fly(".f2", P.f2, 3.8);
    // the window that is dragged from the laptop onto the tablet: one picture in each screen, moving together
    const [ax, ay, bx, by] = P.ext.lap, [cx, cy, dx, dy] = P.ext.tab; tl.fromTo(q(".lap .w-ext"), { x: ax, y: ay }, { x: bx, y: by, duration: .38 }, 4.6).fromTo(q(".tab .w-ext"), { x: cx, y: cy }, { x: dx, y: dy, duration: .38, ...first }, 4.6);
    // the widgets: the hero's violet rises again, they come out of the phone, and the white follows
    const tide = (n: string, t: number) => tl.fromTo(q(".tide " + n), { y: 0 }, { y: () => -(vh() + vw() * .09), duration: .6, ease: "power1.inOut", ...first }, t);
    tide(".violet", 6.12); tide(".milk", 7.18);
    const home = inn([.15, .15, .15].map((k, j) => P.pho[6][j] + (P.pho[7][j] - P.pho[6][j]) * k) as Spot, .2); // where the phone is as they reach it
    Object.entries(P.wid).forEach(([n, s], i) => { const e = q(".wid." + n), t = 6.52 + i * .05; tl.fromTo(e, at(inn(P.pho[6], .3)), { ...at(s), duration: .34, ease: "power3.out" }, t).fromTo(e, at(s), { ...at(home), duration: .24, ease: "power2.in" }, 7.16); see(".wid." + n, t + .01, .08, 7.35, .06); });
    for (const n of [".a.wid", ".n.wid", ".t.wid", ".m.wid"]) { if (n === ".a.wid" || !ctx.conditions!.tall) see(n, -1, .1, .34, .13); }
    tl.set({}, {}, END); tl.eventCallback("onUpdate", look); look();
    return () => seen.forEach(([e]) => { e.style.opacity = e.style.visibility = ""; });
    // play it through once: rebuilt halfway down after a turn of the screen, pieces that had not played yet would never be put away
  });

  // the bar: the list of features while they are on, with the one you are at
  let now = -2;
  function mark(t: number) {
    const i = t < .8 ? -1 : Math.min(BEATS - 1, Math.floor(t - .45)), out = scrollY > show.offsetHeight - innerHeight * .6, k = out ? BEATS : i; if (k === now) return; now = k;
    const on = k > -1 && k < BEATS; root.classList.toggle("told", on); list.inert = !on; const id = on ? "#" + (beats[k].id || " ") : "";
    root.dataset.beat = on ? beats[k].id : "";
    items.forEach((a) => { if (a.hash === id || a.dataset.also === id) { a.setAttribute("aria-current", "true"); list.style.setProperty("--x", a.offsetLeft + "px"); list.style.setProperty("--w", a.offsetWidth + "px"); list.scrollTo({ left: a.offsetLeft - (list.clientWidth - a.offsetWidth) / 2, behavior: "smooth" }); } else a.removeAttribute("aria-current"); });
  }
  addEventListener("scroll", () => { if ((scrollY > show.offsetHeight - innerHeight * .6) !== (now === BEATS)) mark(scrollY / (show.offsetHeight - innerHeight) * END); }, { passive: true });

  // turning the device or resizing the window changes the length of the scene: stay at the same moment of it
  let span = show.offsetHeight - stage.clientHeight, y = scrollY; addEventListener("scroll", () => { y = scrollY; }, { passive: true });
  addEventListener("resize", () => { const n = show.offsetHeight - stage.clientHeight; if (n !== span && y < span) { y = y / span * n; scrollTo({ top: y, behavior: "instant" }); } span = n; });

  // links to a feature go to the moment its words are up
  const go = (hash: string, behavior: ScrollBehavior) => { const i = hash === "#features" ? 0 : beats.findIndex((b) => b.id && "#" + b.id === hash); if (i < 0) return false; scrollTo({ top: (i + 1.06) / END * (show.offsetHeight - stage.clientHeight), behavior }); return true; };
  document.addEventListener("click", (e) => { const a = (e.target as Element).closest<HTMLAnchorElement>("a[href^='#']"); if (a && !e.metaKey && !e.ctrlKey && go(a.hash, "smooth")) { e.preventDefault(); history.replaceState(null, "", a.hash); } });
  // opened with a link to a part of the page: the scene has just made the page longer, so go there again
  if (location.hash && (!below || (performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined)?.type === "navigate") && !go(location.hash, "instant")) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: "instant" });
}
