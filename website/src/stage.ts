import { gsap } from "gsap";

/** One device's pose on the stage, in fractions of the stage box (x, y = centre), plus scale, tilt and opacity. */
export interface Pose { x: number; y: number; s: number; ry?: number; rx?: number; rz?: number; o?: number; z?: number }
export interface Crop { s: number; x: number; y: number }
export type DeviceName = "laptop" | "tablet" | "phone";
export interface Layout { laptop: Pose; tablet: Pose; phone: Pose }

const off = (x: number, y: number): Pose => ({ x, y, s: 0.85, o: 0 });

/** Every arrangement the story uses. The desk is one object; chapters only move it. */
export const LAYOUTS: Record<string, Layout> = {
  dark:    { laptop: { x: 0.5, y: 0.55, s: 0.86, o: 0, rx: 14 }, tablet: off(0.5, 0.6), phone: off(0.5, 0.62) },
  hero:    { laptop: { x: 0.52, y: 0.48, s: 1.0, ry: -6, rx: 3 }, tablet: off(0.5, 0.6), phone: off(0.5, 0.62) },
  // One object at a time: each chapter owns the stage.
  laptop:  { laptop: { x: 0.5, y: 0.5, s: 1.14, ry: -3 }, tablet: off(0.5, 0.6), phone: off(0.5, 0.62) },
  phone:   { laptop: off(0.5, 0.5), tablet: off(0.5, 0.6), phone: { x: 0.5, y: 0.5, s: 1.55, ry: -4 } },
  tablet:  { laptop: off(0.5, 0.5), tablet: { x: 0.5, y: 0.5, s: 1.3, ry: -4 }, phone: off(0.5, 0.62) },
  // The one frame with two devices: the payoff.
  glide:   { laptop: { x: 0.3, y: 0.5, s: 0.92, ry: 4 }, tablet: off(0.5, 0.6), phone: { x: 0.8, y: 0.5, s: 1.2, ry: -4 } },
  gone:    { laptop: { x: 0.5, y: 0.6, s: 0.7, o: 0 }, tablet: { x: 0.5, y: 0.7, s: 0.6, o: 0 }, phone: { x: 0.5, y: 0.7, s: 0.7, o: 0 } },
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

  /** Zooms into a region of the shot so the real interface is legible at the size it is shown. */
  private zoom(img: HTMLElement, crop?: Crop, instant = false) {
    const c = crop ?? { s: 1, x: 50, y: 0 };
    gsap.to(img, { scale: c.s, transformOrigin: `${c.x}% ${c.y}%`, duration: instant ? 0 : 1.2, ease: "power2.inOut", overwrite: "auto" });
  }

  /** Cross-fades a device's screen to another real screenshot. */
  show(n: DeviceName, src: string | undefined, crop?: Crop) {
    if (!src) return;
    const screen = this.devices[n].querySelector<HTMLElement>(".screen")!;
    const top = screen.lastElementChild as HTMLImageElement | null;
    if (top && top.getAttribute("src") === src) { this.zoom(top, crop); return; }
    const img = new Image();
    img.alt = "";
    img.decoding = "async";
    img.src = src;
    img.style.opacity = "0";
    screen.appendChild(img);
    this.zoom(img, crop, true);
    const reveal = () => {
      gsap.to(img, { opacity: 1, duration: 0.6, ease: "power2.out", onComplete: () => {
        while (screen.children.length > 1) screen.firstElementChild!.remove();
      } });
    };
    if (img.complete) reveal(); else { img.onload = reveal; img.onerror = () => img.remove(); }
  }
}
