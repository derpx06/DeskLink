import { gsap } from "gsap";

/** One device's pose on the stage, in fractions of the stage box (x, y = centre), plus scale, tilt and opacity. */
export interface Pose { x: number; y: number; s: number; ry?: number; rx?: number; rz?: number; o?: number; z?: number }
export type DeviceName = "laptop" | "tablet" | "phone";
export interface Layout { laptop: Pose; tablet: Pose; phone: Pose }

const off = (x: number, y: number): Pose => ({ x, y, s: 0.85, o: 0 });

/** Every arrangement the story uses. The desk is one object; chapters only move it. */
export const LAYOUTS: Record<string, Layout> = {
  dark:      { laptop: { x: 0.5, y: 0.55, s: 0.86, o: 0, rx: 14 }, tablet: off(0.2, 0.6), phone: off(0.82, 0.62) },
  hero:      { laptop: { x: 0.5, y: 0.46, s: 1, ry: -8, rx: 4 }, tablet: { x: 0.16, y: 0.66, s: 0.86, ry: 16, z: -60 }, phone: { x: 0.86, y: 0.64, s: 1, ry: -14, rz: 2 } },
  pair:      { laptop: { x: 0.4, y: 0.46, s: 0.86, ry: -4 }, tablet: off(0.1, 0.7), phone: { x: 0.86, y: 0.54, s: 1.12, ry: -10 } },
  side:      { laptop: { x: 0.42, y: 0.47, s: 0.94, ry: -6 }, tablet: off(0.1, 0.72), phone: { x: 0.86, y: 0.58, s: 1.15, ry: -12 } },
  phoneHero: { laptop: { x: 0.36, y: 0.44, s: 0.84, ry: -10, o: 0.9 }, tablet: off(0.1, 0.72), phone: { x: 0.8, y: 0.54, s: 1.45, ry: -8 } },
  tablet:    { laptop: { x: 0.3, y: 0.4, s: 0.7, ry: 10, o: 0.55, z: -120 }, tablet: { x: 0.6, y: 0.56, s: 1.35, ry: -10, rx: 6 }, phone: off(0.9, 0.7) },
  mirror:    { laptop: { x: 0.48, y: 0.47, s: 1.02, ry: -4 }, tablet: off(0.1, 0.72), phone: { x: 0.88, y: 0.6, s: 1.05, ry: -16 } },
  glide:     { laptop: { x: 0.36, y: 0.47, s: 0.96, ry: 6 }, tablet: off(0.1, 0.72), phone: { x: 0.8, y: 0.5, s: 1.2, ry: -6 } },
  extend:    { laptop: { x: 0.3, y: 0.46, s: 0.78, ry: 8 }, tablet: { x: 0.72, y: 0.5, s: 0.9, ry: -14 }, phone: off(0.95, 0.7) },
  work:      { laptop: { x: 0.44, y: 0.45, s: 0.98, ry: -6 }, tablet: off(0.1, 0.7), phone: { x: 0.86, y: 0.6, s: 1.1, ry: -12 } },
  rest:      { laptop: { x: 0.5, y: 0.5, s: 0.7, ry: -4, o: 0.25 }, tablet: { x: 0.2, y: 0.6, s: 0.6, ry: 14, o: 0.2 }, phone: { x: 0.8, y: 0.6, s: 0.7, ry: -14, o: 0.25 } },
  gone:      { laptop: { x: 0.5, y: 0.6, s: 0.7, o: 0 }, tablet: { x: 0.2, y: 0.7, s: 0.6, o: 0 }, phone: { x: 0.8, y: 0.7, s: 0.7, o: 0 } },
};

/** Base widths are set in CSS; scale multiplies them. Phones on narrow screens get a tighter composition. */
export class Stage {
  readonly el: HTMLElement;
  readonly devices: Record<DeviceName, HTMLElement>;
  current = "dark";

  constructor(el: HTMLElement) {
    this.el = el;
    const q = (n: DeviceName) => el.querySelector<HTMLElement>(`[data-device="${n}"]`)!;
    this.devices = { laptop: q("laptop"), tablet: q("tablet"), phone: q("phone") };
  }

  private target(pose: Pose, d: HTMLElement) {
    const r = this.el.getBoundingClientRect();
    const w = d.offsetWidth, h = d.offsetHeight;
    return {
      x: pose.x * r.width - w / 2,
      y: pose.y * r.height - h / 2,
      scale: pose.s,
      rotationY: pose.ry ?? 0,
      rotationX: pose.rx ?? 0,
      rotationZ: pose.rz ?? 0,
      z: pose.z ?? 0,
      autoAlpha: pose.o ?? 1,
    };
  }

  /** Moves every device to a layout; `instant` for resize and first paint. */
  go(name: string, instant = false, duration = 1.1) {
    const layout = LAYOUTS[name] ?? LAYOUTS.hero;
    this.current = name;
    (Object.keys(this.devices) as DeviceName[]).forEach((n, i) => {
      const t = this.target(layout[n], this.devices[n]);
      if (instant) gsap.set(this.devices[n], t);
      else gsap.to(this.devices[n], { ...t, duration, delay: i * 0.04, ease: "expo.out", overwrite: "auto" });
    });
  }

  /** The centre of a device's screen right now, in stage pixels: where light and travellers start and land. */
  anchor(n: DeviceName, fx = 0.5, fy = 0.5) {
    const s = this.devices[n].querySelector<HTMLElement>(".screen")!.getBoundingClientRect();
    const r = this.el.getBoundingClientRect();
    return { x: s.left - r.left + s.width * fx, y: s.top - r.top + s.height * fy, visible: Number(gsap.getProperty(this.devices[n], "autoAlpha")) > 0.4 };
  }

  /** Cross-fades a device's screen to another real screenshot. */
  show(n: DeviceName, src: string | undefined) {
    if (!src) return;
    const screen = this.devices[n].querySelector<HTMLElement>(".screen")!;
    const top = screen.lastElementChild as HTMLImageElement | null;
    if (top && top.getAttribute("src") === src) return;
    const img = new Image();
    img.alt = "";
    img.decoding = "async";
    img.src = src;
    img.style.opacity = "0";
    screen.appendChild(img);
    const reveal = () => {
      gsap.to(img, { opacity: 1, duration: 0.6, ease: "power2.out", onComplete: () => {
        while (screen.children.length > 1) screen.firstElementChild!.remove();
      } });
    };
    if (img.complete) reveal(); else { img.onload = reveal; img.onerror = () => img.remove(); }
  }
}
