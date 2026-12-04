import { gsap } from "gsap";
import type { Stage, DeviceName } from "./stage";

/** Small drawn icons for the travelling chips (one stroke family, 1.6px). */
const ICONS: Record<string, string> = {
  file: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/></svg>',
  clip: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><rect x="8" y="3" width="8" height="4" rx="1.2"/><path d="M8 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"/></svg>',
  folder: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
  camera: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5"/></svg>',
  bell: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M6 16V11a6 6 0 1 1 12 0v5l1.5 2h-15z"/><path d="M10 20a2 2 0 0 0 4 0"/></svg>',
  phone: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a1 1 0 0 1-1 1A16 16 0 0 1 4 5a1 1 0 0 1 1-1z"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M8 5v14l11-7z"/></svg>',
  term: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9l3 3-3 3M12 15h5"/></svg>',
};

export interface Chip { icon: keyof typeof ICONS; title: string; meta: string }

/** Things that travel between devices: a chip lifts off one screen and lands on the other. */
export class Fx {
  private el: HTMLElement;
  private pointer: HTMLElement;
  private loop: gsap.core.Timeline | null = null;

  constructor(private stage: Stage) {
    this.el = stage.el.querySelector<HTMLElement>("[data-traveller]")!;
    this.pointer = stage.el.querySelector<HTMLElement>("[data-pointer]")!;
  }

  stop() {
    this.loop?.kill();
    this.loop = null;
    gsap.to([this.el, this.pointer], { autoAlpha: 0, duration: 0.3 });
  }

  /** A chip flying from one device to another, repeated while the beat is active. */
  travel(chips: Chip[], from: DeviceName, to: DeviceName) {
    this.stop();
    const tl = gsap.timeline({ repeat: -1, repeatDelay: 0.6, delay: 0.5 });
    chips.forEach((c) => {
      tl.add(() => {
        this.el.innerHTML = `<div class="chip">${ICONS[c.icon]}<span><b>${c.title}</b><br><i>${c.meta}</i></span></div>`;
      });
      const path = { t: 0 };
      tl.fromTo(this.el, { autoAlpha: 0, scale: 0.8 }, { autoAlpha: 1, scale: 1, duration: 0.35, ease: "back.out(2)" });
      tl.to(path, {
        t: 1, duration: 1.5, ease: "power2.inOut",
        onUpdate: () => this.place(path.t, from, to),
      }, "<");
      tl.to(this.el, { scale: 0.85, autoAlpha: 0, duration: 0.35, ease: "power2.in" }, ">-0.2");
      tl.to({}, { duration: 0.7 });
    });
    this.loop = tl;
  }

  private place(t: number, from: DeviceName, to: DeviceName) {
    const a = this.stage.anchor(from, 0.5, 0.45), b = this.stage.anchor(to, 0.5, 0.45);
    const lift = Math.abs(b.x - a.x) * 0.28;
    const u = 1 - t;
    const cx = (a.x + b.x) / 2, cy = Math.min(a.y, b.y) - lift;
    const x = u * u * a.x + 2 * u * t * cx + t * t * b.x;
    const y = u * u * a.y + 2 * u * t * cy + t * t * b.y;
    const w = this.el.offsetWidth, h = this.el.offsetHeight;
    gsap.set(this.el, { x: x - w / 2, y: y - h / 2 });
  }

  /** Glide: the pointer runs to the laptop's right edge and carries on onto the phone. */
  glide() {
    this.stop();
    const st = { t: 0 };
    const tl = gsap.timeline({ repeat: -1, repeatDelay: 0.9, delay: 0.4 });
    tl.set(this.pointer, { autoAlpha: 1 });
    tl.to(st, { t: 1, duration: 2.4, ease: "power1.inOut", onUpdate: () => {
      const a = this.stage.anchor("laptop", 0.35, 0.55);
      const edge = this.stage.anchor("laptop", 1, 0.5);
      const b = this.stage.anchor("phone", 0.5, 0.4);
      const t = st.t;
      let x: number, y: number;
      if (t < 0.55) { const k = t / 0.55; x = a.x + (edge.x - a.x) * k; y = a.y + (edge.y - a.y) * k; }
      else { const k = (t - 0.55) / 0.45; x = edge.x + (b.x - edge.x) * k; y = edge.y + (b.y - edge.y) * k - Math.sin(k * Math.PI) * 18; }
      gsap.set(this.pointer, { x, y });
    } });
    tl.to(this.pointer, { autoAlpha: 0, duration: 0.3 }, ">0.3");
    this.loop = tl;
  }
}
