import * as THREE from "three";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";
import { RGBELoader } from "three/examples/jsm/loaders/RGBELoader.js";

/**
 * The desk: a real 3D table with the three devices on it, built from primitives (no downloaded models).
 * The page's chapters only move the camera; the screens show real DeskLink captures.
 * Units are metres. The desk top is y = 0.
 */
export type DeviceName = "laptop" | "tablet" | "phone";

interface Shot { env?: "night" | "day"; pos: [number, number, number]; look: [number, number, number]; fov: number; light?: [number, number] }

const V = (a: [number, number, number]) => new THREE.Vector3(...a);

// Where the camera stands for each chapter. Tuned by eye against the layout (copy left, stage right).
const SHOTS: Record<string, Shot> = {
  dark:      { pos: [0.1, 0.12, 0.55], look: [-0.1, 0.1, -0.1], fov: 30, light: [6,0.1] },
  hero:      { pos: [0.28, 0.33, 0.95], look: [-0.02, 0.07, 0.0], fov: 30, light: [20,0.6] },
  pair:      { pos: [0.4, 0.3, 0.3], look: [0.3, 0.0, 0.1], fov: 26, light: [12,2.2] },
  files:     { pos: [-0.12, 0.24, 0.7], look: [-0.12, 0.09, -0.14], fov: 30, light: [26,0.4] },
  clipboard: { pos: [0.31, 0.26, 0.2], look: [0.3, 0.0, 0.1], fov: 24, light: [14,1.4] },
  notifications: { env: "day", pos: [-0.12, 0.24, 0.7], look: [-0.12, 0.09, -0.14], fov: 30, light: [24,0.5] },
  view:      { pos: [0.62, 0.3, 0.2], look: [0.62, 0.0, 0.0], fov: 28, light: [16,1.2] },
  mirror:    { pos: [-0.12, 0.24, 0.7], look: [-0.12, 0.09, -0.14], fov: 30, light: [24,0.5] },
  glide:     { pos: [0.1, 0.3, 0.62], look: [0.08, 0.02, 0.02], fov: 32, light: [10,2.6] },
  terminals: { pos: [-0.12, 0.24, 0.7], look: [-0.12, 0.09, -0.14], fov: 30, light: [20,0.3] },
  notes:     { env: "day", pos: [-0.12, 0.24, 0.7], look: [-0.12, 0.09, -0.14], fov: 30, light: [26,0.6] },
  end:       { env: "day", pos: [0.1, 0.5, 1.2], look: [0.05, 0.0, 0.0], fov: 30, light: [12,1.0] },
};

// Which devices are on the desk in each chapter; the others have slid out of frame.
const PRESENT: Record<string, DeviceName[]> = {
  dark: ["laptop"], hero: ["laptop"], pair: ["laptop", "phone"], files: ["laptop"], clipboard: ["laptop", "phone"],
  notifications: ["laptop"], view: ["laptop", "tablet"], mirror: ["laptop"], glide: ["laptop", "phone"],
  terminals: ["laptop"], notes: ["laptop"], end: ["laptop", "phone", "tablet"],
};

const INK = 0x07080b;
const PERIWINKLE = 0xa9b4ff;

export class Desk {
  private renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(30, 1, 0.02, 20);
  private pos = V(SHOTS.dark.pos);
  private look = V(SHOTS.dark.look);
  private fov = SHOTS.dark.fov;
  private target: Shot = SHOTS.dark;
  private lean = { x: 0, y: 0 };
  private clock = new THREE.Clock();
  private raf = 0;
  private visible = true;
  private screens: Record<DeviceName, Screen>;
  private groups = {} as Record<DeviceName, THREE.Group>;
  private home = {} as Record<DeviceName, THREE.Vector3>;
  private hinge!: THREE.Group;
  private lid = 1.5;
  private present = new Set<DeviceName>(['laptop']);
  private loader = new THREE.TextureLoader();
  private cache = new Map<string, THREE.Texture>();
  private glide = new THREE.Group();
  private pointer: THREE.Mesh;
  private glideCurve: THREE.CatmullRomCurve3;
  private glideOn = false;
  private lights: { key: THREE.SpotLight; strip: THREE.PointLight };
  private brightness = 0;
  private pmrem: THREE.PMREMGenerator;
  private envs: Record<string, THREE.Texture> = {};
  private envNow = 'night';
  private envLevel = 0;
  private woodMat!: THREE.MeshStandardMaterial;
  private mood = { key: 20, strip: 0.6 };

  constructor(private canvas: HTMLCanvasElement) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: false, powerPreference: "high-performance" });
    this.renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.6));
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 0.9;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.scene.background = new THREE.Color(INK);
    this.scene.fog = new THREE.Fog(INK, 1.1, 3.2);

    this.pmrem = new THREE.PMREMGenerator(this.renderer);
    this.scene.environmentIntensity = 0;

    this.lights = this.buildLights();
    this.buildDesk();
    this.screens = {
      laptop: this.buildLaptop(),
      phone: this.buildPhone(),
      tablet: this.buildTablet(),
    };
    ({ pointer: this.pointer, curve: this.glideCurve } = this.buildGlide());

    this.resize();
    addEventListener("resize", () => this.resize());
    new IntersectionObserver((e) => { this.visible = e[0].isIntersecting; }).observe(canvas);
    this.frame();
  }

  /* ---------------- Scene ---------------- */

  private buildLights() {
    const key = new THREE.SpotLight(0xffd9b0, 20, 4, 0.55, 0.9, 1.6);
    key.position.set(-0.4, 1.1, 0.5);
    key.target.position.set(0, 0, 0);
    key.castShadow = true;
    key.shadow.mapSize.set(2048, 2048);
    key.shadow.bias = -0.0004;
    key.shadow.radius = 6;
    this.scene.add(key, key.target);

    const rim = new THREE.DirectionalLight(0x6f86ff, 0.45);
    rim.position.set(0.8, 0.5, -0.8);
    this.scene.add(rim);

    // The strip of light along the back of the desk: the signal colour, once.
    const strip = new THREE.PointLight(PERIWINKLE, 0.6, 1.6, 2);
    strip.position.set(0.1, 0.2, -0.5);
    this.scene.add(strip);
    return { key, strip };
  }

  private buildDesk() {
    // Walnut-dark table from CC0 PBR maps (Poly Haven, see public/tex/LICENSES.md).
    this.woodMat = new THREE.MeshStandardMaterial({ color: 0x3a2217, roughness: 0.55, metalness: 0, dithering: true });
    const top = new THREE.Mesh(new RoundedBoxGeometry(3.6, 0.05, 1.8, 3, 0.012), this.woodMat);
    top.position.set(0, -0.025, 0);
    top.receiveShadow = true;
    this.scene.add(top);
  }

  /** Wood maps and both lighting environments; resolved before the reveal. */
  private async loadLook(base: string) {
    const tl = new THREE.TextureLoader();
    const wrap = (t: THREE.Texture, srgb: boolean) => {
      t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(5, 2.6); t.anisotropy = 8;
      if (srgb) t.colorSpace = THREE.SRGBColorSpace; return t;
    };
    const [diff, nor, rough] = await Promise.all([
      tl.loadAsync(`${base}tex/wood-diff.jpg`), tl.loadAsync(`${base}tex/wood-nor.jpg`), tl.loadAsync(`${base}tex/wood-rough.jpg`),
    ]);
    const m = this.woodMat;
    m.map = wrap(diff, true); m.normalMap = wrap(nor, false); m.roughnessMap = wrap(rough, false);
    m.color.set(0x9aa6d6); m.roughness = 1; m.needsUpdate = true;
    const hl = new RGBELoader();
    const [night, day] = await Promise.all([hl.loadAsync(`${base}tex/night.hdr`), hl.loadAsync(`${base}tex/day.hdr`)]);
    this.envs.night = this.pmrem.fromEquirectangular(night).texture;
    this.envs.day = this.pmrem.fromEquirectangular(day).texture;
    night.dispose(); day.dispose();
    this.scene.environment = this.envs.night;
  }

  private body(w: number, h: number, d: number, r = 0.006) {
    const m = new THREE.Mesh(
      new RoundedBoxGeometry(w, h, d, 4, r),
      new THREE.MeshStandardMaterial({ color: 0x23262f, roughness: 0.32, metalness: 0.85 }),
    );
    m.castShadow = m.receiveShadow = true;
    return m;
  }

  private buildLaptop() {
    const g = new THREE.Group();
    g.position.set(-0.12, 0, 0);
    const base = this.body(0.33, 0.012, 0.23);
    base.position.y = 0.006;
    g.add(base);
    // Keyboard well and trackpad as shallow darker slabs.
    const keys = new THREE.Mesh(new THREE.BoxGeometry(0.29, 0.0012, 0.1), new THREE.MeshStandardMaterial({ color: 0x0c0d12, roughness: 0.8 }));
    keys.position.set(0, 0.0126, -0.035);
    const pad = new THREE.Mesh(new THREE.BoxGeometry(0.1, 0.0012, 0.065), new THREE.MeshStandardMaterial({ color: 0x1a1c24, roughness: 0.4, metalness: 0.6 }));
    pad.position.set(0, 0.0126, 0.07);
    g.add(keys, pad);

    const hinge = new THREE.Group();
    hinge.position.set(0, 0.012, -0.115);
    hinge.rotation.x = -0.28;
    const lid = this.body(0.33, 0.21, 0.007);
    lid.position.y = 0.105;
    hinge.add(lid);
    g.add(hinge);
    this.hinge = hinge;
    hinge.rotation.x = 1.5;
    this.groups.laptop = g; this.home.laptop = g.position.clone();
    const screen = new Screen(0.314, 0.196);
    screen.mesh.position.set(0, 0.105, 0.0036);
    hinge.add(screen.mesh);
    this.scene.add(g);
    return screen;
  }

  private buildPhone() {
    const g = new THREE.Group();
    g.position.set(0.3, 0, 0.1);
    g.rotation.y = -0.35;
    this.groups.phone = g; this.home.phone = g.position.clone();
    const b = this.body(0.072, 0.008, 0.158, 0.009);
    b.position.y = 0.004;
    g.add(b);
    const screen = new Screen(0.066, 0.146);
    screen.mesh.rotation.x = -Math.PI / 2;
    screen.mesh.position.y = 0.0082;
    g.add(screen.mesh);
    this.scene.add(g);
    return screen;
  }

  private buildTablet() {
    const g = new THREE.Group();
    g.position.set(0.62, 0, 0.0);
    g.rotation.y = 0.25;
    this.groups.tablet = g; this.home.tablet = g.position.clone();
    const b = this.body(0.175, 0.006, 0.109, 0.006);
    b.position.y = 0.003;
    g.add(b);
    const screen = new Screen(0.167, 0.101);
    screen.mesh.rotation.x = -Math.PI / 2;
    screen.mesh.position.y = 0.0062;
    g.add(screen.mesh);
    this.scene.add(g);
    return screen;
  }

  /** Glide: a ribbon of light across the desk with a pointer that rides it from the laptop onto the phone. */
  private buildGlide() {
    const curve = new THREE.CatmullRomCurve3([
      V([0.045, 0.004, 0.02]), V([0.12, 0.012, 0.045]), V([0.2, 0.01, 0.09]), V([0.27, 0.008, 0.1]),
    ]);
    const ribbon = new THREE.Mesh(
      new THREE.TubeGeometry(curve, 48, 0.0018, 8, false),
      new THREE.MeshBasicMaterial({ color: PERIWINKLE, transparent: true, opacity: 0.55 }),
    );
    const pointer = new THREE.Mesh(
      new THREE.ConeGeometry(0.006, 0.016, 3),
      new THREE.MeshBasicMaterial({ color: 0xffffff }),
    );
    pointer.rotation.z = Math.PI;
    this.glide.add(ribbon, pointer);
    this.glide.visible = false;
    this.scene.add(this.glide);
    return { pointer, curve };
  }

  /* ---------------- Control ---------------- */

  /** Moves the camera to a chapter's shot and swaps the screens. */
  go(name: string, screens: Partial<Record<DeviceName, string>> = {}) {
    this.target = SHOTS[name] ?? SHOTS.hero;
    this.present = new Set(PRESENT[name] ?? ['laptop']);
    this.glideOn = name === "glide";
    this.glide.visible = this.glideOn;
    (Object.keys(screens) as DeviceName[]).forEach((d) => this.show(d, screens[d]!));
  }

  show(d: DeviceName, url: string) {
    const hit = this.cache.get(url);
    if (hit) { this.screens[d].show(hit); return; }
    this.loader.load(url, (t) => {
      t.colorSpace = THREE.SRGBColorSpace;
      t.anisotropy = 8;
      t.generateMipmaps = true;
      this.cache.set(url, t);
      this.screens[d].show(t);
    });
  }

  /** Pointer or phone tilt, -1..1: the camera drifts a little so the desk feels solid. */
  setLean(x: number, y: number) { this.lean.x = x; this.lean.y = y; }

  /** The first reveal: light comes up on the desk. */
  wake() { this.brightness = 0; this.waking = true; }
  private waking = false;

  resize() {
    const r = this.canvas.getBoundingClientRect();
    this.renderer.setSize(r.width, r.height, false);
    this.camera.aspect = r.width / Math.max(1, r.height);
    // Wide stage: push the desk to the right so the copy on the left stays clear.
    if (r.width > 900) this.camera.setViewOffset(r.width, r.height, -r.width * 0.3, 0, r.width, r.height);
    else this.camera.clearViewOffset();
    this.camera.updateProjectionMatrix();
  }

  /** Loads every capture before the reveal; reports 0..1. */
  async preload(urls: string[], onProgress: (p: number) => void, base = "./") {
    let done = 0;
    const uniq = [...new Set(urls)];
    const look = this.loadLook(base).catch(() => {});
    await Promise.all(uniq.map((u) => new Promise<void>((ok) => {
      this.loader.load(u, (t) => {
        t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 8;
        this.cache.set(u, t); onProgress(++done / uniq.length); ok();
      }, undefined, () => { onProgress(++done / uniq.length); ok(); });
    })));
    await look;
    onProgress(1);
    this.renderer.compile(this.scene, this.camera);
  }

  /* ---------------- Loop ---------------- */

  private frame = () => {
    this.raf = requestAnimationFrame(this.frame);
    if (!this.visible) return;
    const dt = Math.min(this.clock.getDelta(), 0.05);
    const k = 1 - Math.exp(-2.6 * dt); // weighted, never snappy
    this.pos.lerp(V(this.target.pos), k);
    this.look.lerp(V(this.target.look), k);
    this.fov += (this.target.fov - this.fov) * k;
    // Narrow stages (phones) need a wider lens to keep the subject in frame.
    const narrow = this.camera.aspect < 1 ? 1 + (1 - this.camera.aspect) * 0.9 : 1;
    this.camera.fov = this.fov * narrow;
    this.camera.updateProjectionMatrix();
    this.camera.position.set(this.pos.x + this.lean.x * 0.03, this.pos.y + this.lean.y * -0.015, this.pos.z);
    this.camera.lookAt(this.look);

    if (this.waking) {
      this.brightness = Math.min(1, this.brightness + dt * 0.7);
      this.renderer.toneMappingExposure = 0.1 + 0.8 * this.brightness;
      if (this.brightness >= 1) this.waking = false;
    }
    const [mk, ms] = this.target.light ?? [20, 0.6];
    this.mood.key += (mk - this.mood.key) * k;
    this.mood.strip += (ms - this.mood.strip) * k;
    // Lighting environment: dip to dark, swap, come back up. The key light warms toward day.
    const wantEnv = this.target.env ?? "night";
    if (this.envs[wantEnv]) {
      if (wantEnv !== this.envNow) {
        this.envLevel += (0 - this.envLevel) * k * 2;
        if (this.envLevel < 0.02) { this.envNow = wantEnv; this.scene.environment = this.envs[wantEnv]; }
      } else {
        this.envLevel += ((wantEnv === "day" ? 0.9 : 0.55) - this.envLevel) * k;
      }
      this.scene.environmentIntensity = this.envLevel;
    }
    this.lights.key.intensity = this.mood.key;
    this.lights.strip.intensity = this.mood.strip;
    (Object.keys(this.groups) as DeviceName[]).forEach((n) => {
      const g = this.groups[n], h = this.home[n];
      const away = !this.present.has(n);
      const tx = away ? h.x + (n === "laptop" ? 0 : 1.1) : h.x;
      g.position.x += (tx - g.position.x) * k;
      g.position.y += ((away && n !== "laptop" ? 0.02 : 0) - g.position.y) * k;
    });
    // The laptop opens once, when the light comes up.
    const lidTarget = this.waking || this.brightness >= 1 ? -0.28 : 1.5;
    this.lid += (lidTarget - this.lid) * (1 - Math.exp(-2.2 * dt));
    this.hinge.rotation.x = this.lid;
    // The laptop opens once, when the light comes up.
    Object.values(this.screens).forEach((s) => s.tick(dt));

    if (this.glideOn) {
      const t = (this.clock.elapsedTime * 0.28) % 1.4;
      const u = Math.min(1, t / 1.0);
      this.pointer.position.copy(this.glideCurve.getPoint(u));
      this.pointer.visible = t < 1.15;
    }
    this.renderer.render(this.scene, this.camera);
  };

  dispose() { cancelAnimationFrame(this.raf); this.renderer.dispose(); }
}

/** A screen that cross-fades between two captures. */
class Screen {
  readonly mesh = new THREE.Group();
  private a: THREE.Mesh;
  private b: THREE.Mesh;
  private fade = 1;

  constructor(w: number, h: number) {
    const mat = () => new THREE.MeshBasicMaterial({ transparent: true, toneMapped: false, color: 0x000000 });
    this.a = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat());
    this.b = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat());
    this.b.position.z = 0.0002;
    this.mesh.add(this.a, this.b);
  }

  show(tex: THREE.Texture) {
    const am = this.a.material as THREE.MeshBasicMaterial;
    const bm = this.b.material as THREE.MeshBasicMaterial;
    if (bm.map === tex) return;
    if (!am.map) { am.map = tex; am.color.set(0xffffff); am.needsUpdate = true; return; }
    am.map = bm.map ?? am.map; // what was showing becomes the base
    am.color.set(0xffffff); am.needsUpdate = true;
    bm.map = tex; bm.color.set(0xffffff); bm.opacity = 0; bm.needsUpdate = true;
    this.fade = 0;
  }

  tick(dt: number) {
    if (this.fade >= 1) return;
    this.fade = Math.min(1, this.fade + dt / 0.6);
    (this.b.material as THREE.MeshBasicMaterial).opacity = this.fade;
  }
}
