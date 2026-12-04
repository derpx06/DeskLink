/**
 * The light that links two devices: a curved thread with particles flowing along it.
 * Blue at the sender, teal at the receiver (the icon's two colours). 2D canvas, capped DPR,
 * drawn only while something is visible.
 */
export interface Point { x: number; y: number; visible?: boolean }

interface Particle { t: number; speed: number; size: number }

export class Light {
  private ctx: CanvasRenderingContext2D;
  private dpr = Math.min(window.devicePixelRatio || 1, 2);
  private particles: Particle[] = [];
  private raf = 0;
  private last = 0;
  /** 0..1 how bright the thread is; the scroll and the intro drive it. */
  strength = 0;
  /** 0..1 how much of the thread is drawn from the start (the intro grows it). */
  reach = 1;
  /** Particles per second along the thread; 0 for a still link. */
  flow = 18;
  /** Where the light goes from and to; refreshed every frame by the owner. */
  ends: () => [Point, Point] | null = () => null;

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d")!;
    this.resize();
    window.addEventListener("resize", () => this.resize());
  }

  resize() {
    const r = this.canvas.getBoundingClientRect();
    this.canvas.width = Math.round(r.width * this.dpr);
    this.canvas.height = Math.round(r.height * this.dpr);
  }

  start() {
    if (this.raf) return;
    this.last = performance.now();
    const tick = (now: number) => {
      this.raf = requestAnimationFrame(tick);
      this.frame(Math.min(0.05, (now - this.last) / 1000));
      this.last = now;
    };
    this.raf = requestAnimationFrame(tick);
  }

  stop() { cancelAnimationFrame(this.raf); this.raf = 0; this.clear(); }

  private clear() { this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height); }

  private curve(a: Point, b: Point) {
    // A gentle arc that rises between the devices, like a cable lifted off the desk.
    const mx = (a.x + b.x) / 2, my = Math.min(a.y, b.y) - Math.abs(b.x - a.x) * 0.22;
    return { a, c: { x: mx, y: my }, b };
  }

  private at(q: ReturnType<Light["curve"]>, t: number) {
    const u = 1 - t;
    return { x: u * u * q.a.x + 2 * u * t * q.c.x + t * t * q.b.x, y: u * u * q.a.y + 2 * u * t * q.c.y + t * t * q.b.y };
  }

  private frame(dt: number) {
    this.clear();
    const ends = this.ends();
    if (!ends || this.strength < 0.01) { this.particles.length = 0; return; }
    const [a0, b0] = ends;
    if (a0.visible === false || b0.visible === false) return;
    const d = this.dpr;
    const a = { x: a0.x * d, y: a0.y * d }, b = { x: b0.x * d, y: b0.y * d };
    const q = this.curve(a, b);
    const ctx = this.ctx;

    const grad = ctx.createLinearGradient(a.x, a.y, b.x, b.y);
    grad.addColorStop(0, `rgba(79,136,255,${0.9 * this.strength})`);
    grad.addColorStop(1, `rgba(48,188,162,${0.9 * this.strength})`);

    // The thread, drawn up to `reach`, with a soft halo under a crisp core.
    const steps = 64, end = Math.max(0.001, this.reach);
    ctx.lineCap = "round";
    for (const [width, alpha] of [[10 * d, 0.12], [3.2 * d, 0.35], [1.2 * d, 1]] as const) {
      ctx.beginPath();
      for (let i = 0; i <= steps; i++) {
        const p = this.at(q, (i / steps) * end);
        if (i === 0) ctx.moveTo(p.x, p.y); else ctx.lineTo(p.x, p.y);
      }
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = grad;
      ctx.lineWidth = width;
      ctx.stroke();
    }
    ctx.globalAlpha = 1;

    // Particles: spawned at the sender, ride the curve, fade at the receiver.
    if (this.flow > 0 && this.reach >= 1) {
      if (Math.random() < this.flow * dt) this.particles.push({ t: 0, speed: 0.35 + Math.random() * 0.45, size: (1.2 + Math.random() * 2.2) * d });
    }
    ctx.globalCompositeOperation = "lighter";
    for (const p of this.particles) {
      p.t += p.speed * dt;
      const pos = this.at(q, p.t);
      const fade = Math.sin(Math.PI * Math.min(1, p.t)) * this.strength;
      const g = ctx.createRadialGradient(pos.x, pos.y, 0, pos.x, pos.y, p.size * 4);
      g.addColorStop(0, `rgba(205,215,255,${fade})`);
      g.addColorStop(0.35, `rgba(120,170,255,${0.45 * fade})`);
      g.addColorStop(1, "rgba(48,188,162,0)");
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.arc(pos.x, pos.y, p.size * 4, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalCompositeOperation = "source-over";
    this.particles = this.particles.filter((p) => p.t < 1);
  }
}
