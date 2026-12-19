// A quiet dot field behind the sections ("walking through grass"): plain spring physics on one canvas. Dots sit every
// 26 px in page space between the hero and the footer; the pointer bends them, a click sends a ring, and the loop stops
// once every visible dot is home again, so an idle page costs nothing. Reduced motion: the dots stay still.
export {};
const main = document.querySelector<HTMLElement>("main.v2");
if (main) {
  const GAP = 26, REACH = 140, MAXOFF = 13, STEP = 1000 / 60, still = matchMedia("(prefers-reduced-motion: reduce)");
  const cv = document.createElement("canvas");
  cv.className = "grass"; cv.setAttribute("aria-hidden", "true");
  document.body.prepend(cv);
  const ctx = cv.getContext("2d")!;
  let W = 0, H = 0, dpr = 1, cols = 0, rows = 0, x0 = 0, top = 0, bottom = 0, faqY = 0;
  let s = new Float32Array(0), k = new Float32Array(0); // per dot: ox, oy, vx, vy | stiffness
  let px = -1e4, py = -1e4, pvx = 0, pvy = 0, raf = 0, last = 0, acc = 0;
  const rings: { x: number; y: number; t: number }[] = [];
  const pageY = (el: Element | null) => (el ? el.getBoundingClientRect().top + scrollY : 0);

  function layout() {
    dpr = Math.min(devicePixelRatio || 1, 2); W = innerWidth; H = innerHeight;
    cv.width = W * dpr; cv.height = H * dpr;
    top = pageY(main); bottom = top + main!.offsetHeight; faqY = pageY(document.getElementById("faq"));
    cols = Math.floor(W / GAP) + 1; x0 = (W - (cols - 1) * GAP) / 2;
    const n = cols * (rows = Math.ceil((bottom - top) / GAP) + 1);
    if (n * 4 !== s.length) { s = new Float32Array(n * 4); k = new Float32Array(n).map(() => 0.035 + Math.random() * 0.03); }
  }
  // rest brightness: two soft patches (the top of the sections, the last section), dimmer everywhere else
  const glow = (x: number, y: number) => {
    const g = (cy: number, ry: number) => Math.exp(-(((y - cy) / ry) ** 2) - (((x - W / 2) / (W * 0.55)) ** 2));
    return 0.13 * Math.max(0.28, g(top + 300, 650), g(faqY + 200, 700));
  };
  function frame(now: number) {
    raf = 0;
    acc = Math.min(acc + (last ? now - last : STEP), STEP * 4); last = now;
    const r0 = Math.max(0, Math.floor((scrollY - top) / GAP) - 1), r1 = Math.min(rows - 1, Math.ceil((scrollY + H - top) / GAP) + 1);
    let moving = false;
    for (; acc >= STEP; acc -= STEP) {
      for (const ring of rings) ring.t += STEP;
      while (rings.length && rings[0].t > 900) rings.shift();
      for (let r = r0; r <= r1; r++) for (let c = 0; c < cols; c++) {
        const i = r * cols + c, j = i * 4, hx = x0 + c * GAP, hy = top + r * GAP;
        let ax = -k[i] * s[j], ay = -k[i] * s[j + 1], held = false;
        const dx = hx + s[j] - px, dy = hy + s[j + 1] - py, d = Math.hypot(dx, dy);
        if (d < REACH && d > 0.01) {
          const f = (1 - d / REACH) ** 2; held = true;
          ax += (dx / d) * f * 2.2 + pvx * f * 0.08; ay += (dy / d) * f * 2.2 + pvy * f * 0.08;
        }
        for (const ring of rings) {
          const rx = hx - ring.x, ry = hy - ring.y, rd = Math.hypot(rx, ry), edge = ring.t * 0.45;
          const f = Math.max(0, 1 - Math.abs(rd - edge) / 26) * (1 - ring.t / 900);
          if (f > 0 && rd > 0.01) { ax += (rx / rd) * f * 3; ay += (ry / rd) * f * 3; }
        }
        let vx = (s[j + 2] + ax) * 0.86, vy = (s[j + 3] + ay) * 0.86, ox = s[j] + vx, oy = s[j + 1] + vy;
        const o = Math.hypot(ox, oy); if (o > MAXOFF) { ox *= MAXOFF / o; oy *= MAXOFF / o; }
        s[j] = ox; s[j + 1] = oy; s[j + 2] = vx; s[j + 3] = vy;
        // a dot held still by a resting pointer is at rest too: only motion keeps the loop alive
        if (Math.abs(vx) + Math.abs(vy) > 0.02 || (!held && Math.abs(ox) + Math.abs(oy) > 0.05)) moving = true;
        else if (held) s[j + 2] = s[j + 3] = 0;
        else s[j] = s[j + 1] = s[j + 2] = s[j + 3] = 0;
      }
      pvx *= 0.8; pvy *= 0.8;
    }
    draw(r0, r1);
    if (moving || rings.length) raf = requestAnimationFrame(frame); else last = 0;
  }
  function draw(r0: number, r1: number) {
    const night = document.documentElement.dataset.theme === "night";
    const [br, bg, bb] = night ? [226, 222, 242] : [76, 58, 150], tint = night ? [169, 180, 255] : [109, 74, 255];
    ctx.setTransform(dpr, 0, 0, dpr, 0, -scrollY * dpr);
    ctx.clearRect(0, scrollY, W, H);
    for (let r = r0; r <= r1; r++) for (let c = 0; c < cols; c++) {
      const j = (r * cols + c) * 4, hx = x0 + c * GAP, hy = top + r * GAP;
      const bend = Math.min(1, Math.hypot(s[j], s[j + 1]) / MAXOFF), a = glow(hx, hy) + bend * 0.35;
      const m = (q: number, t: number) => Math.round(q + (t - q) * bend);
      ctx.fillStyle = `rgba(${m(br, tint[0])},${m(bg, tint[1])},${m(bb, tint[2])},${a.toFixed(3)})`;
      ctx.beginPath(); ctx.arc(hx + s[j], hy + s[j + 1], 1.1 + bend * 0.9, 0, 6.283); ctx.fill();
    }
  }
  const kick = () => { if (!raf) raf = requestAnimationFrame(frame); };
  const redraw = () => { if (still.matches) { draw(...visible()); return; } kick(); };
  const visible = (): [number, number] => [Math.max(0, Math.floor((scrollY - top) / GAP) - 1), Math.min(rows - 1, Math.ceil((scrollY + H - top) / GAP) + 1)];
  addEventListener("pointermove", (e) => {
    const nx = e.clientX, ny = e.clientY + scrollY;
    if (px > -1e3) { pvx = pvx * 0.5 + (nx - px) * 0.5; pvy = pvy * 0.5 + (ny - py) * 0.5; }
    px = nx; py = ny; if (!still.matches) kick();
  }, { passive: true });
  const leave = () => { px = py = -1e4; if (!still.matches) kick(); };
  addEventListener("pointerup", (e) => { if (e.pointerType !== "mouse") leave(); }, { passive: true });
  addEventListener("pointercancel", leave, { passive: true });
  document.documentElement.addEventListener("pointerleave", leave);
  addEventListener("pointerdown", (e) => { if (still.matches) return; rings.push({ x: e.clientX, y: e.clientY + scrollY, t: 0 }); kick(); }, { passive: true });
  addEventListener("scroll", redraw, { passive: true });
  addEventListener("resize", () => { layout(); redraw(); });
  new ResizeObserver(() => { layout(); redraw(); }).observe(main);
  new MutationObserver(redraw).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  layout(); redraw();
}
