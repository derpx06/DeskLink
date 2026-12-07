// The page background, "beacon": the static dot grid is CSS (.dotbg, free to paint, works with no JS and on touch).
// This canvas only lights the dots near something happening: a warm lamp pool under the pointer, and a single
// signal ring (a "beacon") when the pointer comes to rest or the reader clicks/taps. Nothing happening = no frames.
const GAP = 24, OFF = 12;                   // must match .dotbg background-size and its tile centre
const POOL = 200, POOL_A = 0.55;             // lamp pool radius (CSS px) and peak alpha of a lit dot
const SPEED = 300, REACH = 360, BAND = 30, RING_A = 0.5; // beacon ring: px/s, max radius, half-width, peak alpha
const REST_MS = 2600, MAX_RINGS = 3, STEPS = 8;           // rest before a beacon; alpha buckets (one fill per bucket)

const field = document.querySelector<HTMLElement>(".dotbg");
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const fine = matchMedia("(hover: hover) and (pointer: fine)").matches;
const ctx = field && (fine || !still) ? document.createElement("canvas").getContext("2d") : null;

if (field && ctx) {
  const cv = ctx.canvas, root = document.documentElement;
  field.append(cv);
  let w = 0, h = 0, raf = 0, last = 0, rest = 0, calm = 0;
  let px = 0, py = 0, tx = 0, ty = 0, pool = 0, poolTo = 0, lit = false; // eased pointer, pool strength
  let warm = "", sig = "";
  const rings: { x: number; y: number; t: number }[] = [];

  const size = () => {
    const dpr = Math.min(devicePixelRatio || 1, 2);          // DPR cap: 3x phones paint 2.25x fewer pixels
    w = innerWidth; h = innerHeight; cv.width = w * dpr; cv.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0); kick();
  };
  const kick = () => {
    if (raf) return;
    if (!last) {                                              // a fresh start: re-read colours, the theme may have flipped
      const s = getComputedStyle(root), night = root.dataset.theme === "night";
      warm = s.getPropertyValue(night ? "--amber" : "--amber-text").trim() || "#e0a868";
      sig = s.getPropertyValue("--acc").trim() || "#4b56d8";
    }
    raf = requestAnimationFrame(frame);                       // rAF itself stops while the tab is hidden
  };
  const ping = (x: number, y: number) => {
    if (still) return;
    if (rings.length >= MAX_RINGS) rings.shift();
    rings.push({ x, y, t: performance.now() }); kick();
  };

  const frame = (now: number) => {
    raf = 0;
    const dt = Math.min(64, last ? now - last : 16); last = now;
    const k = still ? 1 : 1 - Math.exp(-dt / 70), kp = still ? 1 : 1 - Math.exp(-dt / 180);
    px += (tx - px) * k; py += (ty - py) * k; pool += (poolTo - pool) * kp;
    while (rings.length && (now - rings[0].t) * SPEED / 1000 > REACH) rings.shift();
    ctx.clearRect(0, 0, w, h);

    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;     // one box around everything lit
    const grow = (x: number, y: number, r: number) => { x0 = Math.min(x0, x - r); y0 = Math.min(y0, y - r); x1 = Math.max(x1, x + r); y1 = Math.max(y1, y + r); };
    if (pool > 0.01) grow(px, py, POOL);
    const radii = rings.map((r) => (now - r.t) * SPEED / 1000);
    rings.forEach((r, i) => grow(r.x, r.y, radii[i] + BAND));

    const paths = Array.from({ length: STEPS * 2 }, () => new Path2D());  // [warm buckets..., signal buckets...]
    const ci0 = Math.max(0, Math.floor((x0 - OFF) / GAP)), ci1 = Math.min(Math.ceil(w / GAP), Math.ceil((x1 - OFF) / GAP));
    const cj0 = Math.max(0, Math.floor((y0 - OFF) / GAP)), cj1 = Math.min(Math.ceil(h / GAP), Math.ceil((y1 - OFF) / GAP));
    for (let j = cj0; j <= cj1; j++) for (let i = ci0; i <= ci1; i++) {
      const x = OFF + i * GAP, y = OFF + j * GAP;
      const d = ((x - px) ** 2 + (y - py) ** 2) / (POOL * POOL);   // squared distance: a soft, round falloff
      const a = d < 1 ? pool * (1 - d) * (1 - d) * POOL_A : 0;
      let b = 0;
      rings.forEach((r, n) => {
        const off = Math.abs(Math.hypot(x - r.x, y - r.y) - radii[n]) / BAND;
        if (off < 1) b = Math.max(b, (1 - off) * (1 - off) * (1 - radii[n] / REACH) * RING_A);
      });
      const v = Math.max(a, b);
      if (v < 0.03) continue;
      const q = Math.min(STEPS - 1, Math.floor(v / Math.max(POOL_A, RING_A) * STEPS));
      const p = paths[(b > a ? STEPS : 0) + q], rad = 0.9 + v * 2;
      p.moveTo(x + rad, y); p.arc(x, y, rad, 0, Math.PI * 2);
    }
    paths.forEach((p, n) => {
      ctx.fillStyle = n < STEPS ? warm : sig;
      ctx.globalAlpha = ((n % STEPS) + 0.5) / STEPS * Math.max(POOL_A, RING_A);
      ctx.fill(p);
    });

    const settled = Math.abs(tx - px) < 0.3 && Math.abs(ty - py) < 0.3 && Math.abs(poolTo - pool) < 0.01;
    if (rings.length || !settled) kick(); else last = 0;       // idle: the loop simply ends
  };

  const off = () => { lit = false; poolTo = 0; clearTimeout(rest); kick(); };
  if (fine) {
    addEventListener("pointermove", (e) => {
      if ((e.target as Element).closest?.(".hero")) return off();          // the room photo covers the grid there
      tx = e.clientX; ty = e.clientY;
      if (!lit) { lit = true; if (pool < 0.01) { px = tx; py = ty; } }       // arrive in place, do not fly in
      poolTo = calm ? 0.4 : 1; kick();
      clearTimeout(rest); rest = window.setTimeout(() => ping(px, py), REST_MS);   // one beacon per rest
    }, { passive: true });
    document.addEventListener("pointerout", (e) => { if (!e.relatedTarget) off(); });
    addEventListener("scroll", () => {                        // reading: the lamp dims while the page moves
      if (!lit) return;
      poolTo = 0.4; kick(); clearTimeout(calm);
      calm = window.setTimeout(() => { calm = 0; if (lit) { poolTo = 1; kick(); } }, 220);
    }, { passive: true });
  }
  addEventListener("click", (e) => { if (e.detail && !(e.target as Element).closest?.(".hero")) ping(e.clientX, e.clientY); }); // detail 0 = keyboard
  addEventListener("resize", size); size();
}
export {};
