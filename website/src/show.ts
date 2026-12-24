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
  const show = document.querySelector<HTMLElement>(".show")!, stage = show.querySelector<HTMLElement>(".stage")!, lip = show.querySelector<HTMLElement>(".lip")! /* the height that is always in view */, root = document.documentElement, q = gsap.utils.selector(show);
  // the page changes height when the scene is pinned, so somebody already reading further down is left where they are
  const y0 = scrollY, below = show.getBoundingClientRect().bottom < innerHeight, h0 = root.scrollHeight; show.classList.add("live"); if (below) scrollTo({ top: y0 + root.scrollHeight - h0, behavior: "instant" });
  const beats = q(".beat") as HTMLElement[], list = document.querySelector<HTMLElement>(".list")!, items = [...list.querySelectorAll("a")];

  // the bar: the list of features while they are on, with the one you are at
  // sizes are read when the window changes and kept: asking for them in the middle of a frame makes the browser lay the page out again there and then
  let now = -2, span = 0, edge = 0, spots: [number, number][] = [], room = 0, y = scrollY;
  addEventListener("scroll", () => { y = scrollY; }, { passive: true });
  const size = () => { const h = show.offsetHeight; span = h - stage.clientHeight; edge = h - innerHeight * .6; room = list.clientWidth; spots = items.map((a) => [a.offsetLeft, a.offsetWidth]); };
  size(); void document.fonts.ready.then(size);
  function mark(t: number) {
    const i = t < .8 ? -1 : Math.min(BEATS - 1, Math.floor(t - .45)), out = y > edge, k = out ? BEATS : i; if (k === now) return; now = k;
    const on = k > -1 && k < BEATS; root.classList.toggle("told", on); list.inert = !on; const id = on ? "#" + (beats[k].id || " ") : "";
    stage.dataset.beat = on ? beats[k].id : "";
    items.forEach((a, j) => { const [x, w] = spots[j]; if (a.hash === id || a.dataset.also === id) { a.setAttribute("aria-current", "true"); if (room) { list.style.setProperty("--x", x + "px"); list.style.setProperty("--w", w + "px"); list.scrollTo({ left: x - (room - w) / 2, behavior: "smooth" }); } } else a.removeAttribute("aria-current"); });
  }

  gsap.matchMedia().add({ tall: "(max-aspect-ratio: 9/10)", wide: "(min-aspect-ratio: 9/10)" }, (ctx) => {
    const P = ctx.conditions!.tall ? TALL : WIDE, sure = () => lip.clientHeight, fit = () => Math.min(ctx.conditions!.tall ? 1.24 : 1.7, stage.clientWidth / P.box[0], sure() / (sure() < 520 ? 900 : P.box[1]));
    // a device is laid out at the largest size it will be shown (Z, by zoom, in place()) and only ever made smaller: its picture is drawn once and stays sharp
    const z = (n: string) => window.Z[n] ?? 1, at = (s: Spot, n = "") => ({ x: () => s[0] * fit() / z(n), y: () => s[1] * fit() / z(n), scale: () => s[2] * fit() / z(n) }), hero = (n: string) => ({ x: () => window.place(true)[n][0] / z(n), y: () => window.place(true)[n][1] / z(n), scale: () => window.place(true)[n][2] / z(n) });
    const tl = gsap.timeline({ paused: true, defaults: { ease: "power2.inOut", duration: .56, immediateRender: false, force3D: true } });
    const first = { immediateRender: true };
    // what can be seen when: [from, how long the fade in takes, until, how long the fade out takes]. Worked out from the time alone,
    // so it is the same scrolling down, scrolling back up, after a jump and after a resize (GSAP's own fades did not come back)
    const seen: [HTMLElement, number, number, number, number][] = [];
    const see = (n: string | HTMLElement, a: number, da: number, b = 99, db = .1) => (typeof n === "string" ? q(n) as HTMLElement[] : [n]).forEach((e) => seen.push([e, a, da, b, db]));
    const words = new Set<Element>([...beats, ...q(".say, .lip > *")]);
    const look = () => { const t = tl.time(); const all = new Map<HTMLElement, number>(), near = new Set<HTMLElement>(); for (const [e, a, da, b, db] of seen) { all.set(e, Math.max(all.get(e) ?? 0, Math.min(1, (t - a) / da, 1 - (t - b) / db))); if (t > a - .8 && t < b + .8) near.add(e); } for (const [e, o] of all) {
      // a picture about to be seen (or just gone) is kept, all but transparent: bringing it back at the last moment made the browser draw it again, a flash and a late frame each time.
      // One that is further off is put away: kept all the way, they filled a phone's graphics memory, and what was on the screen went missing instead
      const s = String(+Math.max(words.has(e) || !near.has(e) ? 0 : .004, o).toFixed(3)); if (e.style.opacity === s) continue;
      e.style.opacity = s; e.style.visibility = +s ? "visible" : "hidden"; e.classList.toggle("gone", o < .5);
    } };

    // leaving the hero: the white hill rises behind the devices while the same hill in front of them sinks, and they float free of it
    const vh = () => stage.clientHeight, vw = () => stage.clientWidth, far = () => q(".back")[0].offsetTop + vw() * .09;
    tl.fromTo(q(".halo,.back"), { y: 0 }, { y: () => -far(), duration: .74, ease: "sine.in", ...first }, 0)
      .fromTo(q(".lip"), { y: 0 }, { y: () => -vh() * .05, duration: .14, ease: "none", ...first }, 0)
      .fromTo(q(".say"), { y: 0 }, { y: () => -vh() * .02, duration: .15, ease: "none", ...first }, 0)
      .fromTo(q(".name"), { y: 0 }, { y: () => -vh() * .22, duration: .74, ease: "none", ...first }, 0)
      .fromTo(q(".lap"), hero("lap"), { ...at(P.lap[0], "lap"), duration: .8, ease: "sine.inOut", ...first }, 0).fromTo(q(".pho"), hero("pho"), { ...at(P.pho[0], "pho"), duration: .74, ease: "sine.out", ...first }, 0)
      .fromTo(q(".orb"), { ...at(P.orb[0], "orb"), y: () => vh() * .9 / z("orb") }, { ...at(P.orb[0], "orb"), duration: .6, ease: "sine.out", ...first }, .3).fromTo(q(".tab"), at(P.tab[0], "tab"), { ...at(P.tab[0], "tab"), duration: .01, ...first }, 0);
    see(".lip > *", -1, .1, 0, .11); see(".say", -1, .1, .02, .13); see(".tab", 3.9, .01); see(".orb", .42, .3);
    // the hero's widgets slide off to their own side, solid, as a notification is swiped away: crossing the devices, they covered what is on the screens
    const off = (x: number, s: number) => (x < 0 ? -1 : 1) * (vw() / 2 + 270 * s);
    const inn = (s: Spot, k = .3): Spot => [s[0], s[1], s[2] * k];
    (ctx.conditions!.tall ? ["t", "a", "n"] : ["t", "a", "n", "m"]).forEach((n) => tl.fromTo(q("." + n + ".wid"), hero(n), { x: () => { const p = window.place(true)[n]; return off(p[0], p[2]); }, y: hero(n).y, scale: hero(n).scale, duration: .42, ease: "power2.in", ...first }, 0));

    for (let i = 1; i < BEATS; i++) for (const [n, k] of [["orb", P.orb], ["lap", P.lap], ["pho", P.pho], ["tab", P.tab]] as const) if (k[i] + "" !== k[i - 1] + "") tl.fromTo(q("." + n), at(k[i - 1], n), at(k[i], n), i + .16);
    // the words
    beats.forEach((e, i) => { tl.fromTo(e.children, { y: 34 }, { y: 0, duration: .26, stagger: .04, ease: "power2.out" }, i + .62); see(e, i + .62, .2, i < BEATS - 1 ? i + (i === 5 || i === 6 ? 1.12 : 1.28) : 99, .12); }); // sooner where the violet or the white rises behind them
    // what is on each screen
    // each slides up over the last one, as an app opens, and down again to close. Fading, the words of two screens lay on top of each other
    const shut = { yPercent: 130 }, wide = { yPercent: 0 };
    const open = (n: string, t: number, until = 99, close = false) => { see(n, t, .01, until + (close ? .3 : 0), .01); tl.fromTo(q(n), shut, { ...wide, duration: .34, ease: "power2.out" }, t); if (close) tl.fromTo(q(n), wide, { ...shut, duration: .3, ease: "power2.in" }, until); };
    see(".w-term", 6.4, .1); open(".p-term", 7.24);
    open(".w-notif", 1.36, 2.3, true); open(".p-act", 2.36, 5.9); open(".p-files", 3.36, 5.9); open(".lap .w-files", 3.36, 5.3, true); open(".lap .w-ext", 4.3, 5.62); see(".tab .w-ext", 4.2, .01); open(".mirror", 5.36); see(".mirror .w-home", 5.36, .01); see(".p-wid", 5.9, .1, 7.6, .01);
    // what passes between them
    const fly = (n: string, k: Spot[], t: number) => { tl.fromTo(q(n), at(k[0]), { ...at(k[1]), duration: .46 }, t); if (n === ".clip") see(n, t, .16, 3.12, .12); else see(n, t, .01, Math.ceil(t) + .12, .12); }; // out from behind the phone, solid, and gone before the laptop moves on
    fly(".msg", P.note, 1.72); fly(".clip", P.clip, 2.72); fly(".f1", P.f1, 3.7); fly(".f2", P.f2, 3.8);
    // the window that is dragged from the laptop onto the tablet: one picture in each screen, moving together
    const [ax, ay, bx, by] = P.ext.lap, [cx, cy, dx, dy] = P.ext.tab; tl.fromTo(q(".lap .w-ext"), { x: ax, y: ay }, { x: bx, y: by, duration: .38 }, 4.6).fromTo(q(".tab .w-ext"), { x: cx, y: cy }, { x: dx, y: dy, duration: .38, ...first }, 4.6);
    // the widgets: the hero's violet rises again, they come out of the phone, and the white follows
    const tide = (n: string, t: number) => tl.fromTo(q(".tide " + n), { y: 0 }, { y: () => -(vh() + vw() * .09), duration: .6, ease: "power1.inOut", ...first }, t);
    tide(".violet", 6.12); tide(".milk", 7.18);
    const home = inn([.3, .3, .3].map((k, j) => P.pho[6][j] + (P.pho[7][j] - P.pho[6][j]) * k) as Spot, .2); // where the phone is as they reach it
    Object.entries(P.wid).forEach(([n, s], i) => { const e = q(".wid." + n), t = 6.52 + i * .05, tall = ctx.conditions!.tall, side = { ...at(s), x: () => off(1, s[2] * fit()) }; tl.fromTo(e, tall ? side : at(inn(P.pho[6], .3)), { ...at(s), duration: .34, ease: "power3.out" }, t).fromTo(e, at(s), { ...(tall ? side : at(home)), duration: .24, ease: "power2.in" }, tall ? 7 + i * .03 : 7.14); see(".wid." + n, t, .01, 7.37, .01); }); // from behind the phone and back; on a phone's screen, where they lie over it, in from the side and out again
    for (const n of [".a.wid", ".n.wid", ".t.wid", ".m.wid"]) { if (n === ".a.wid" || !ctx.conditions!.tall) see(n, -1, .1, .42, .01); }
    tl.set({}, {}, END);
    // the scene follows the scroll on a spring, not step by step: a notch of the wheel or a flick of the finger becomes one even glide, without a jump at its start or a dead stop at its end
    let to = 0, t = 0, v = 0, on = false; const W = 9;
    const draw = () => { tl.time(t); look(); stage.classList.toggle("off", t > 1); mark(t); };
    const tick = (_: number, ms: number) => { const dt = Math.min(ms, 50) / 1000, d = t - to, e = Math.exp(-W * dt), j = (v + W * d) * dt; t = to + (d + j) * e; v = (v - W * j) * e; if (Math.abs(t - to) < .0006 && Math.abs(v) < .004) { t = to; v = 0; on = false; gsap.ticker.remove(tick); } draw(); };
    const st = ScrollTrigger.create({ trigger: show, start: 0, end: "bottom bottom", onUpdate: (s) => { to = s.progress * END; if (!on) { on = true; gsap.ticker.add(tick); } },
      // the places are worked out again for the new window, as ScrollTrigger does for a timeline of its own
      onRefresh: (s) => { size(); window.place(true); tl.revert({ kill: false } as never); tl.invalidate(); for (const c of tl.getChildren(true, true, false)) if (c.vars.immediateRender) c.render(0, true, true); t = to = s.progress * END; v = 0; draw(); } });
    return () => { st.kill(); gsap.ticker.remove(tick); seen.forEach(([e]) => { e.style.opacity = e.style.visibility = ""; e.classList.remove("gone"); }); };
    // play it through once: rebuilt halfway down after a turn of the screen, pieces that had not played yet would never be put away
  });

  addEventListener("scroll", () => { if ((y > edge) !== (now === BEATS)) mark(y / span * END); }, { passive: true });

  // turning the device or resizing the window changes the length of the scene: stay at the same moment of it
  addEventListener("resize", () => { const was = span; size(); if (span !== was && y < was) { y = y / was * span; scrollTo({ top: y, behavior: "instant" }); } });

  // links to a feature go to the moment its words are up
  const go = (hash: string, behavior: ScrollBehavior) => { const i = hash === "#features" ? 0 : beats.findIndex((b) => b.id && "#" + b.id === hash); if (i < 0) return false; scrollTo({ top: (i + 1.06) / END * (show.offsetHeight - stage.clientHeight), behavior }); return true; };
  document.addEventListener("click", (e) => { const a = (e.target as Element).closest<HTMLAnchorElement>("a[href^='#']"); if (a && !e.metaKey && !e.ctrlKey && go(a.hash, "smooth")) { e.preventDefault(); history.replaceState(null, "", a.hash); } });
  // opened with a link to a part of the page: the scene has just made the page longer, so go there again
  if (location.hash && (!below || (performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined)?.type === "navigate") && !go(location.hash, "instant")) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: "instant" });
}
