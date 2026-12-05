import "@fontsource-variable/mona-sans";
import Lenis from "lenis";

// Hero: a ray-traced still (Blender/Cycles) with a depth map, so the pointer moves near things more than far ones.
// Scrolling the pinned hero pushes into the laptop screen, then dissolves into the close render; the page then continues.
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const zoomer = $<HTMLElement>("zoomer"), frameEl = $<HTMLElement>("frame"), wide = $<HTMLImageElement>("wide"), close = $<HTMLImageElement>("close"), gl = $<HTMLCanvasElement>("gl");
const titleEl = $<HTMLElement>("title"), over = $<HTMLElement>("over"), hero = $<HTMLElement>("hero"), loader = $<HTMLElement>("loader"), top = $<HTMLElement>("top");
const root = document.documentElement.style;
const ease = (x: number) => x * x * (3 - 2 * x), seg = (a: number, b: number, x: number) => ease(Math.min(1, Math.max(0, (x - a) / (b - a))));
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
// Which render set this screen gets: phones have their own tall render; everything else uses the wide one.
// Pick the render set by the screen's shape, not its pixel width: tall (phones, any width) -> 9:16 set,
// near-square or upright tablets -> 3:4 set, everything wider -> 16:10 set. Each is then cropped around the laptop.
const ds = document.documentElement.dataset, AR = innerWidth / innerHeight;
const nav = navigator as Navigator & { deviceMemory?: number; connection?: { saveData?: boolean; effectiveType?: string } };
const LIGHT = (nav.deviceMemory ?? 4) <= 2 || !!nav.connection?.saveData || /(^|-)2g|3g/.test(nav.connection?.effectiveType ?? "") || reduced;
const PHONE = AR < 0.66 && ds.phoneSet === "1", TABLET = AR >= 0.66 && AR < 1.15 && ds.tabletSet === "1";
const TABLET_L = !PHONE && !TABLET && AR >= 1.15 && AR < 1.46 && ds.tabletlSet === "1";
const ULTRA = !PHONE && !TABLET && !TABLET_L && AR >= 1.93 && ds.ultraSet === "1";
const ASPECT = PHONE ? 9 / 16 : TABLET ? 3 / 4 : TABLET_L ? 4 / 3 : ULTRA ? 21 / 9 : 16 / 10;
const BASE = PHONE ? "phone" : TABLET ? "tablet" : TABLET_L ? "tabletl" : ULTRA ? "ultra" : "desk";
// night is used for this screen shape only once its own night set has been rendered (data-night-<shape> on <html>)
const NIGHT = document.documentElement.dataset.theme === "night" && ds["night" + BASE[0].toUpperCase() + BASE.slice(1)] === "1";
const SET = (PHONE ? "/hero/phone/" : TABLET ? "/hero/tablet/" : TABLET_L ? "/hero/tabletl/" : ULTRA ? "/hero/ultra/" : "/hero/") + (NIGHT ? "night/" : "");
if (NIGHT) { const w0 = document.getElementById("wide") as HTMLImageElement; w0.removeAttribute("srcset"); w0.src = SET + "hero-wide.webp"; }
if (PHONE) document.documentElement.classList.add("v-phone");
if (TABLET) document.documentElement.classList.add("v-tablet");
if (TABLET_L) document.documentElement.classList.add("v-tabletl");
if (ULTRA) document.documentElement.classList.add("v-ultra");
if (PHONE || TABLET || TABLET_L || ULTRA) (document.getElementById("over") as HTMLElement).style.backgroundImage = `url(${SET}hero-wide.webp)`;

/* ---------- smooth scroll (inertia, like the reference sites) ---------- */
const lenis = reduced ? null : new Lenis({ lerp: 0.085, wheelMultiplier: 0.9 });
lenis?.stop();

/* ---------- pointer: smoothed, -1..1 ---------- */
let mx = 0, my = 0, sx = 0, sy = 0;
addEventListener("pointermove", (e) => { if (e.pointerType === "mouse" || e.pointerType === "pen") { mx = (e.clientX / innerWidth) * 2 - 1; my = (e.clientY / innerHeight) * 2 - 1; } }, { passive: true });
// phones and tablets: the room follows how the device is tilted (gyroscope/accelerometer), measured from how it was held
// when the first reading came, so any comfortable angle is "straight on". No reading (desktop, permission refused): drift.
let tilted = false, base: [number, number] | null = null;
const onTilt = (e: DeviceOrientationEvent) => {
  if (e.beta == null || e.gamma == null) return;
  const land = Math.abs((screen.orientation?.angle ?? 0) % 180) === 90;   // in landscape the axes swap
  const lr = land ? e.beta * Math.sign(screen.orientation?.angle || 90) : e.gamma, ud = land ? -e.gamma * Math.sign(screen.orientation?.angle || 90) : e.beta;
  if (!base) base = [lr, ud];
  base = [base[0] + (lr - base[0]) * 0.002, base[1] + (ud - base[1]) * 0.002];   // the rest angle follows slowly, so a new grip re-centres
  const c = (v: number) => Math.max(-1, Math.min(1, v / 18));            // +-18 degrees spans the full parallax
  mx = c(lr - base[0]); my = c(ud - base[1]); tilted = true;
};
addEventListener("deviceorientation", onTilt, { passive: true });
// iOS asks once, and only from a tap
const DOE = (window as unknown as { DeviceOrientationEvent?: { requestPermission?: () => Promise<string> } }).DeviceOrientationEvent;
if (DOE?.requestPermission) addEventListener("touchend", () => { DOE.requestPermission!().catch(() => {}); }, { once: true, passive: true });

/* ---------- WebGL depth parallax ---------- */
const DEPTH_STRENGTH = 0.1;   // max shift as a fraction of the frame, at the nearest depth
let WALL = 0.69, TITLE_D = 0.72, LAPTOP_D = 0.76;   // replaced by the render's own depth.json
let TITLE_TOP = 0.3, titleAlpha = 0, LID_PTS: [number, number][] = [];
const hull = (pts: [number, number][]) => { const p = [...pts].sort((a, b) => a[0] - b[0] || a[1] - b[1]); const cr = (o: number[], a: number[], b: number[]) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lo: [number, number][] = [], up: [number, number][] = [];
  for (const q of p) { while (lo.length > 1 && cr(lo[lo.length - 2], lo[lo.length - 1], q) <= 0) lo.pop(); lo.push(q); }
  for (const q of p.reverse()) { while (up.length > 1 && cr(up[up.length - 2], up[up.length - 1], q) <= 0) up.pop(); up.push(q); }
  return lo.slice(0, -1).concat(up.slice(0, -1)); };   // lid's top edge (fraction of the frame), title fade   // depth values (0..1) read from the depth render
let glOk = false, draw = (_x: number, _y: number) => {};
let glFrame = (_v: TexImageSource, _x: number, _y: number) => {}, glStill = () => {};
let LID_C: [number, number] = [0.5, 0.5], texGen = 0;
const loadImg = (src: string) => new Promise<HTMLImageElement>((ok, no) => { const i = new Image(); i.decoding = "async"; i.onload = () => ok(i); i.onerror = no; i.src = src; });
async function initGL() {
  const g = gl.getContext("webgl", { premultipliedAlpha: false, antialias: false });
  if (!g || LIGHT) return;
  const [col, dep, dj] = await Promise.all([loadImg(wide.currentSrc || wide.src), loadImg(SET + "depth-wide.webp"),
    fetch(SET + "depth.json").then((r) => r.json()).catch(() => null) as Promise<{ wall: number; lid: number } | null>]);
  // the title floats between the wall and the laptop: nearer than the wall, further than the lid, so the lid hides its base
  if (dj) { WALL = dj.wall; LAPTOP_D = dj.lid; TITLE_D = dj.wall + (dj.lid - dj.wall) * 0.86; }   // well in front of the wall (solid letters), just behind the lid
  const sh = (type: number, src: string) => { const s = g.createShader(type)!; g.shaderSource(s, src); g.compileShader(s); return s; };
  const pr = g.createProgram()!;
  g.attachShader(pr, sh(g.VERTEX_SHADER, "attribute vec2 p;varying vec2 v;void main(){v=p*.5+.5;v.y=1.-v.y;gl_Position=vec4(p,0,1);}"));
  // the title lives inside the picture, at its own depth: the wall is behind it, the laptop in front of it
  g.attachShader(pr, sh(g.FRAGMENT_SHADER, `#ifdef GL_FRAGMENT_PRECISION_HIGH
    precision highp float;
    #else
    precision mediump float;
    #endif
    varying vec2 v;uniform sampler2D c,d,t,l;uniform vec2 m,pc,cy,dy,dr;uniform float s,w0,tz,ta,lz,fm;
    /* in flight one video frame holds both: colour on top, its depth strip below (cy/dy map 0..1 onto texel centres of each part) */
    /* dr: the flight's depth band was stretched over the full grey range before encoding (more levels than the codec's noise) */
    float D(vec2 q){q=clamp(q,0.,1.);return dr.x+dr.y*texture2D(d,vec2(q.x,dy.y+q.y*dy.x)).r;}
    /* occlusion-aware parallax: walk the view ray from the nearest depth to the farthest and take the first surface it
       meets (so near things cover what is behind them and nothing stretches like a rubber sheet), then refine the hit */
    /* the room's depth lives in a narrow band (about 0.69..0.93 in every set, nearer as the camera flies in): march only
       that band, finely, or a 1/16 step jumps right over the phone and the lid's edge */
    const float NEAR=1.,FAR=.6;
    vec2 P(vec2 v,float w){vec2 k=m*s;float z0=NEAR;
      for(int i=1;i<=24;i++){float z=NEAR-(NEAR-FAR)*float(i)/24.;
        if(D(v-(z-w)*k)>=z){float a=z,b=z0;for(int j=0;j<6;j++){float h=.5*(a+b);if(D(v-(h-w)*k)>=h)a=h;else b=h;}return v-(a-w)*k;}
        z0=z;}
      return v-(FAR-w)*k;}
    /* wall uncovered behind a near object has no picture: rather than smear the edge pixel across it, reflect the wall
       beside it across the edge's centre (found by bisection), starting past the edge's blur so its outline isn't copied */
    vec2 F(vec2 v,vec2 u,float w){vec2 k=m*s;float kl=length(k);if(kl<1e-5)return u;vec2 e=k/kl*.0024;
      float A=D(u+e),B=D(u-e),zn=max(A,B),zf=min(A,B),a=D(u);
      float g=clamp((zn-zf-.02)/.03,0.,1.)*(1.-clamp((clamp((a-zf)/max(zn-zf,1e-4),0.,1.)-.75)/.2,0.,1.));
      if(g<=0.)return u;float sg=A>B?1.:-1.,zm=.5*(zn+zf),lo=-1.,hi=1.;
      for(int i=0;i<6;i++){float t=.5*(lo+hi);if(D(u+sg*t*e)>=zm)hi=t;else lo=t;}
      vec2 eu=u+sg*.5*(lo+hi)*e;return mix(u,2.*eu-(v-(zf-w)*k)-sg*1.5*e,g);}
    void main(){float w=mix(w0,D(pc),fm);   /* in flight the pivot is the laptop screen itself: it stays put, the room moves around it */
      vec2 u=F(v,P(v,w),w);u=1.-abs(1.-abs(u));   /* past the frame's border: reflect, never smear the last pixel */
      vec4 img=texture2D(c,vec2(u.x,cy.y+u.y*cy.x));vec4 ti=texture2D(t,clamp(v-(tz-w)*m*s,0.,1.));
      float behind=1.-texture2D(l,clamp(v-(lz-w)*m*s,0.,1.)).r;   /* the lid's exact outline from the render: wherever the lid is, it covers the letters */gl_FragColor=vec4(mix(img.rgb,ti.rgb,ti.a*ta*behind),1.);}`));
  g.linkProgram(pr); g.useProgram(pr);
  const b = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, b); g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), g.STATIC_DRAW);
  const loc = g.getAttribLocation(pr, "p"); g.enableVertexAttribArray(loc); g.vertexAttribPointer(loc, 2, g.FLOAT, false, 0, 0);
  const tex = (img: HTMLImageElement, unit: number) => { const t = g.createTexture(); g.activeTexture(g.TEXTURE0 + unit); g.bindTexture(g.TEXTURE_2D, t);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, img); return t; };
  const tC = tex(col, 0), tD = tex(dep, 1);
  const up = (t: WebGLTexture | null, unit: number, src: TexImageSource) => { texGen++; g.activeTexture(g.TEXTURE0 + unit); g.bindTexture(g.TEXTURE_2D, t); g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, src); };
  const udr = g.getUniformLocation(pr, "dr"), ufm = g.getUniformLocation(pr, "fm"), upc = g.getUniformLocation(pr, "pc"), ucy = g.getUniformLocation(pr, "cy"), udy = g.getUniformLocation(pr, "dy");
  // a packed frame: one upload, and the same texture is bound as both colour and depth
  glFrame = (v, x, y) => { up(tC, 0, v); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, tC);
    const H = PACK.h + PACK.dh; g.uniform2f(ucy, (PACK.h - 1) / H, 0.5 / H); g.uniform2f(udy, (PACK.dh - 1) / H, (PACK.h + 0.5) / H);
    g.uniform2f(udr, PACK.dmap[0], PACK.dmap[1]); g.uniform1f(ufm, 1); g.uniform2f(upc, x, y); };
  glStill = () => { up(tC, 0, col); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, tD); g.uniform2f(ucy, 1, 0); g.uniform2f(udy, 1, 0); g.uniform2f(udr, 0, 1); g.uniform1f(ufm, 0); };
  g.uniform2f(ucy, 1, 0); g.uniform2f(udy, 1, 0); g.uniform2f(udr, 0, 1);
  g.uniform1i(g.getUniformLocation(pr, "c"), 0); g.uniform1i(g.getUniformLocation(pr, "d"), 1); g.uniform1i(g.getUniformLocation(pr, "t"), 2); g.uniform1i(g.getUniformLocation(pr, "l"), 3);
  // title texture, drawn at the frame's pixel size; its top edge sits so the lid covers the lower quarter of the letters
  await document.fonts.load('800 100px "Mona Sans Variable"');
  const tc = document.createElement("canvas"), tg2 = tc.getContext("2d")!;
  const drawTitleTex = () => {
    tc.width = gl.width; tc.height = gl.height; const lidW = LID_PTS.length ? Math.max(...LID_PTS.map((q) => q[0])) - Math.min(...LID_PTS.map((q) => q[0])) : 0.3;
    const fs = 0.182 * lidW * tc.width, top = TITLE_TOP * tc.height - 0.66 * fs;   // the whole word fits inside the lid's width, so every letter dips behind it   // the lid takes only the bottom edge of the letters   // the lid covers the lower part of the letters
    tg2.clearRect(0, 0, tc.width, tc.height); tg2.font = `800 ${fs}px "Mona Sans Variable", sans-serif`; tg2.textBaseline = "top";
    (tg2 as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing = `${-0.035 * fs}px`;
    const wD = tg2.measureText("DESK").width, wL = tg2.measureText("LINK").width, x0 = (tc.width - wD - wL) / 2;
    tg2.shadowColor = "rgba(20,10,4,.45)"; tg2.shadowBlur = fs * 0.08; tg2.shadowOffsetY = fs * 0.03;
    tg2.fillStyle = "#fdecd6"; tg2.fillText("DESK", x0, top);
    tg2.shadowColor = "rgba(150,162,255,.55)"; tg2.shadowBlur = fs * 0.16; tg2.shadowOffsetY = 0; tg2.fillStyle = "#b7c0ff"; tg2.fillText("LINK", x0 + wD, top);
    g.activeTexture(g.TEXTURE2); const tt = g.createTexture(); g.bindTexture(g.TEXTURE_2D, tt);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, tc); };
  g.uniform1f(g.getUniformLocation(pr, "tz"), TITLE_D); g.uniform1f(g.getUniformLocation(pr, "lz"), LAPTOP_D); const uta = g.getUniformLocation(pr, "ta");
  // lid mask: the convex outline of the lid's corners as rendered, white inside
  const drawLidMask = () => {
    const mc = document.createElement("canvas"); mc.width = gl.width; mc.height = gl.height; const mg = mc.getContext("2d")!;
    mg.fillStyle = "#000"; mg.fillRect(0, 0, mc.width, mc.height);
    if (LID_PTS.length > 2) { const hp = hull(LID_PTS); mg.fillStyle = "#fff"; mg.beginPath(); hp.forEach(([x, y], i) => (i ? mg.lineTo(x * mc.width, y * mc.height) : mg.moveTo(x * mc.width, y * mc.height))); mg.closePath(); mg.fill(); }
    g.activeTexture(g.TEXTURE3); const lt = g.createTexture(); g.bindTexture(g.TEXTURE_2D, lt);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, mc); };
  g.uniform1f(g.getUniformLocation(pr, "s"), DEPTH_STRENGTH); g.uniform1f(g.getUniformLocation(pr, "w0"), WALL);
  const um = g.getUniformLocation(pr, "m");
  const size = () => { const r = frameEl.getBoundingClientRect(), dpr = Math.min(devicePixelRatio, 2); gl.width = Math.round(frameEl.offsetWidth * dpr); gl.height = Math.round(frameEl.offsetHeight * dpr); void r; g.viewport(0, 0, gl.width, gl.height); };
  await lidP.catch(() => {}); size(); drawTitleTex(); drawLidMask(); addEventListener("resize", () => { size(); drawTitleTex(); drawLidMask(); });
  let lastKey = "";   // ray-marching every pixel is not free: draw only when the view, the title or the frame changed
  draw = (x, y) => { const key = `${x.toFixed(4)},${y.toFixed(4)},${titleAlpha.toFixed(3)},${texGen},${gl.width}`;
    if (key === lastKey) return; lastKey = key;
    g.uniform2f(um, x, y); g.uniform1f(uta, titleAlpha); g.drawArrays(g.TRIANGLE_STRIP, 0, 4); };
  titleEl.style.display = "none";   // the HTML title is only the fallback without WebGL
  glOk = true; draw(0, 0); gl.classList.add("on");
}

/* ---------- loader ---------- */
// the loader's animation is pure CSS (transforms only, on the compositor); script marks it slow (the shared
// part pulses) when loading outlasts the 0.6 s intro, and opens the screen once both are done
const t0 = performance.now(), INTRO_MS = 600, ldNum = $<HTMLElement>("ldnum");
let born = -1, shown = 0, ceiling = 0.3;   // the % eases toward how far loading has really got
const tick = () => {
  shown += (ceiling - shown) * 0.12; ldNum.textContent = String(Math.round(shown * 100));
  if (!loader.classList.contains("done")) requestAnimationFrame(tick);
};
requestAnimationFrame(tick);
const slow = setTimeout(() => loader.classList.add("slow"), INTRO_MS + 200);
const ready = async () => {
  await wide.decode().catch(() => {}); ceiling = 0.6;
  await initGL().catch(() => {}); ceiling = 0.9;
  // the fly-through video keeps loading after the page opens (scrolling zooms the still until it arrives)
  await Promise.race([allFrames, new Promise((ok) => setTimeout(ok, 300))]);
  if (new URLSearchParams(location.search).has("loader")) return;   // test hook: ?loader holds the loading screen
  clearTimeout(slow); ceiling = 1;
  setTimeout(() => { born = performance.now(); ldNum.textContent = "100"; loader.classList.add("done"); lenis?.start(); $<HTMLElement>("dapple").style.opacity = "0.12"; },
    Math.max(150, INTRO_MS - (performance.now() - t0)));
};
// the heavy set-up (WebGL, textures) waits until the desk and the phone have arrived
setTimeout(() => (wide.complete && wide.naturalWidth ? ready() : wide.addEventListener("load", ready, { once: true })), 300);

let ZOOM = 2.38, FOCUS_X = 0.5;
// Frame layout in script (no aspect-ratio / container units needed): cover the screen with the set's own aspect,
// keep the laptop centred when the sides are trimmed; a tall screen without its own set shows the whole wide frame instead.
const layout = () => {
  const vw = innerWidth, vh = innerHeight, fallbackTall = ASPECT > 1 && vw / vh < 1;
  // cover, but never trim more than ~15% top+bottom or sides: on extreme shapes (ultrawide, very tall) the rest is the same room, blurred
  let w = fallbackTall ? vw : Math.max(vw, vh * ASPECT); let h = w / ASPECT;
  document.documentElement.classList.toggle("letterbox", fallbackTall);   // only until a tall screen's own set exists
  const spare = w - vw, shift = spare > 0 ? Math.max(-spare / 2, Math.min(spare / 2, (0.5 - FOCUS_X) * w)) : 0;
  Object.assign(frameEl.style, { width: `${w}px`, height: `${h}px`, left: `${(vw - w) / 2 + shift}px`, top: `${(vh - h) * (fallbackTall ? 0.47 : 0.5)}px` });
  frameEl.style.setProperty("--fw", `${w}px`);
};
layout(); addEventListener("resize", layout);
/* ---------- exact lid outline from the render: the title passes behind the lid ---------- */
const lidP = fetch(SET + "lid.json").then((r) => r.json()).then((j: { pts: [number, number][] }) => {
  // the lid is a box: take its four outermost corners in the frame (top-left, top-right, bottom-right, bottom-left)
  const p = j.pts, by = (f: (q: [number, number]) => number) => p.reduce((a, b) => (f(b) > f(a) ? b : a));
  const tl = by((q) => -q[0] - q[1]), tr = by((q) => q[0] - q[1]), br = by((q) => q[0] + q[1]), bl = by((q) => -q[0] + q[1]);
  const lidTop = Math.min(tl[1], tr[1]); TITLE_TOP = lidTop; LID_PTS = p; FOCUS_X = (tl[0] + tr[0] + br[0] + bl[0]) / 4;
  const place = () => { const fs = parseFloat(getComputedStyle(titleEl).fontSize); titleEl.style.top = `${lidTop * frameEl.offsetHeight - 0.98 * fs}px`; };   // clear of the lid: no cut-out, so nothing can ever ghost
  place(); addEventListener("resize", place); layout();
  const cx = (tl[0] + tr[0] + br[0] + bl[0]) / 4, cy = (tl[1] + tr[1] + br[1] + bl[1]) / 4; LID_C = [cx, cy]; const lw = Math.max(tr[0], br[0]) - Math.min(tl[0], bl[0]);
  frameEl.style.transformOrigin = `${cx * 100}% ${cy * 100}%`; ZOOM = Math.min(3.2, 0.72 / lw);   // light-mode zoom stops with the screen at ~72% of the view, never past its edges
  over.style.clipPath = `polygon(${[tl, tr, br, bl].map((q) => `${(q[0] * 100).toFixed(2)}% ${(q[1] * 100).toFixed(2)}%`).join(",")})`;
}).catch(() => {});

/* ---------- day / night switch: saved, then the page re-lights behind the loader ---------- */
document.getElementById("theme")?.addEventListener("click", () => {
  const next = document.documentElement.dataset.theme === "night" ? "day" : "night";
  localStorage.setItem("theme", next); loader.classList.remove("done"); setTimeout(() => location.reload(), 380);
});

/* ---------- reveals and card spotlight ---------- */
const io = new IntersectionObserver((es) => es.forEach((e) => { if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); } }), { rootMargin: "0px 0px -10% 0px" });
document.querySelectorAll(".reveal").forEach((el, i) => { (el as HTMLElement).style.transitionDelay = `${(i % 4) * 60}ms`; io.observe(el); });
document.querySelectorAll<HTMLElement>(".f").forEach((c) => c.addEventListener("pointermove", (e) => {
  const r = c.getBoundingClientRect(); c.style.setProperty("--mx", `${e.clientX - r.left}px`); c.style.setProperty("--my", `${e.clientY - r.top}px`);
}));
document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]').forEach((a) => a.addEventListener("click", (e) => {
  const id = a.getAttribute("href")!; if (id.length < 2) return; e.preventDefault(); lenis ? lenis.scrollTo(id, { duration: 1.6 }) : document.querySelector(id)?.scrollIntoView({ behavior: "smooth" });
}));

/* ---------- camera flight: rendered frames scrubbed by scroll ---------- */
const seqCv = document.getElementById("seq") as HTMLCanvasElement, sctx = seqCv.getContext("2d")!;
const FL = new URLSearchParams(location.search).get("fl") || (PHONE ? "phone" : TABLET ? "tablet" : TABLET_L ? "tabletl" : ULTRA ? "ultra" : "desk") + (NIGHT ? "-night" : "");   // ?fl=<name>: test a preview flight
// The flight ships as one short H.264 video (a keyframe every 8 frames): ~0.7 MB where 72 separate images were ~3 MB.
// It is downloaded whole before the scroll unlocks, then scrubbed by seeking; each seeked frame is drawn into the canvas.
let seqN = 0, framesLoaded = 0, vidReady = false, fps = 24, want = -1, onScreen = -1, seeking = false;
let framesReady: () => void = () => {}; const allFrames = new Promise<void>((ok) => { framesReady = ok; });
const mkVid = () => { const v = document.createElement("video"); v.muted = true; v.playsInline = true; v.preload = "auto"; return v; };
// each frame carries its own depth as a grey strip under the picture (one file, one seek, depth exactly frame-locked):
// the pointer parallax keeps working while the laptop floats
const vid = mkVid();
let PACK = { h: 0, dh: 0, dmap: [0, 1] as [number, number] }, glVid = false;
const pcAt = (n: number): [number, number] => { const k = seqN > 1 ? n / (seqN - 1) : 0, e = endBox ? [endBox.x + endBox.w / 2, endBox.cy] : LID_C; return [LID_C[0] + (e[0] - LID_C[0]) * k, LID_C[1] + (e[1] - LID_C[1]) * k]; };
const upFrame = () => { const [x, y] = pcAt(onScreen); glFrame(vid, x, y); };
const paint = () => {
  const W = frameEl.offsetWidth, H = frameEl.offsetHeight, dpr = Math.min(devicePixelRatio, 2);
  if (seqCv.width !== Math.round(W * dpr)) { seqCv.width = Math.round(W * dpr); seqCv.height = Math.round(H * dpr); }
  const vw = vid.videoWidth, vh = PACK.h || vid.videoHeight, s = Math.max(seqCv.width / vw, seqCv.height / vh), w = vw * s, h = vh * s;
  sctx.drawImage(vid, 0, 0, vw, vh, (seqCv.width - w) / 2, (seqCv.height - h) / 2, w, h);   // the picture only, not its depth strip
};
const seekTo = (n: number) => { seeking = true; onScreen = n; vid.currentTime = (n + 0.5) / fps; };
const seeked = () => {
  if (glOk && PACK.dh > 0) { if (glVid) upFrame(); } else paint();
  seeking = false; if (want !== onScreen) seekTo(want); };   // one seek in flight; the latest wish wins
vid.addEventListener("seeked", seeked);
(LIGHT ? Promise.reject(new Error("light")) : fetch(`/hero/fl/${FL}/manifest.json`)).then((r) => r.json()).then(async (m: { n: number; fps: number; video: string; h?: number; dh?: number; dmap?: [number, number] }) => {
  seqN = m.n; fps = m.fps; PACK = { h: m.h ?? 0, dh: m.dh ?? 0, dmap: m.dmap ?? [0, 1] };   // no depth strip: a plain picture, drawn in 2D
  const get = async (name: string, v: HTMLVideoElement) => {   // whole file into a blob, with loader progress in "frames"
    const r = await fetch(`/hero/fl/${FL}/${name}`), total = Number(r.headers.get("content-length")) || 1, rd = r.body!.getReader(), parts: Uint8Array[] = [];
    for (;;) { const { done, value } = await rd.read(); if (done) break; parts.push(value); framesLoaded += value.length * seqN / total; }
    v.src = URL.createObjectURL(new Blob(parts as BlobPart[], { type: "video/mp4" }));
    await new Promise((ok, no) => { v.onloadeddata = ok; v.onerror = no; }); };
  await get(m.video, vid);
  vidReady = true; framesLoaded = seqN; want = 0; seekTo(0); framesReady();
}).catch(() => framesReady());
const drawSeq = (q: number) => {
  if (!vidReady) return false;
  want = Math.round(q * (seqN - 1)); if (!seeking && want !== onScreen) seekTo(want);
  return true;
};

/* where the screen sits in the flight's last frame (exported by the render) */
let endBox: { x: number; y: number; w: number; cy: number } | null = null;
fetch(`/hero/fl/${FL}/end.json`).then((r) => r.json()).then((j: { pts: [number, number][] }) => {
  const xs = j.pts.map((q) => q[0]), ys = j.pts.map((q) => q[1]);
  endBox = { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), cy: (Math.min(...ys) + Math.max(...ys)) / 2 };
}).catch(() => {});
// test hook: ?at=0.5 jumps to that point of the hero scroll (for checking frames)
const at = new URLSearchParams(location.search).get("at");
if (at) addEventListener("load", () => setTimeout(() => scrollTo(0, Number(at) * (hero.offsetHeight - innerHeight)), 50));

/* ---------- frame loop ---------- */
let last = performance.now(), qS = 0;
const frame = (now: number) => {
  if (born < 0) { last = now; requestAnimationFrame(frame); return; }   // the page sleeps under the loader: only the loading animation runs
  const dt = Math.min(0.05, (now - last) / 1000); last = now;
  lenis?.raf(now);
  // touch screens have no hover: the view drifts on its own, like a handheld camera
  if (!tilted && matchMedia("(hover: none)").matches) { const tt = now / 1000; mx = Math.sin(tt * 0.35) * 0.55; my = Math.sin(tt * 0.27 + 1) * 0.35; }
  const k = 1 - Math.exp(-dt * 3.2); sx += (mx - sx) * k; sy += (my - sy) * k;
  const span = Math.max(1, hero.offsetHeight - innerHeight), p = Math.min(1, Math.max(0, scrollY / span));
  const age = born < 0 ? 0 : (now - born) / 1000;
  const focus = seg(0, 0.8, age), push = 1 + 0.045 * seg(0.2, 1.6, age), breathe = 1 + 0.004 * Math.sin(age * 0.6);
  const flying = vidReady;
  qS += (Math.min(1, p / 0.9) - qS) * (1 - Math.exp(-dt * 7)); const q = qS;   // flight runs over 0..90% of the pinned scroll, eased in time
  const zoom = flying ? 1 : 1 + (ZOOM / push - 1) * ease(Math.min(1, p / 0.85));
  // the sharp screen takes over only once the flight has really reached its last frame, so the two screens line up exactly
  // end hand-off in two steps: (1) the sharp screen fades in exactly on top of the rendered one, (2) then it grows to fill the view
  const gate = flying ? seg(0.985, 1, qS) : 1;
  const dim = (flying ? seg(0.88, 0.92, p) : seg(0.7, 0.85, p)) * gate, grow = seg(0.92, 1, p) * gate;
  const toSeq = flying ? seg(0.0, 0.05, p) : 0;                          // the still hands over to the flight as soon as you scroll
  // with per-frame depth the flight plays inside the depth shader itself (still -> video the moment you scroll), so it stays 3D
  const glFlight = flying && glOk && PACK.dh > 0, vidOn = glFlight && p > 0.002;
  if (vidOn !== glVid) { glVid = vidOn; if (vidOn) { if (onScreen >= 0) upFrame(); } else glStill(); }
  if (flying) { drawSeq(q); seqCv.style.opacity = glFlight ? "0" : String(toSeq); }
  // 3D on every scroll: in flight the depth parallax never switches off (its pivot is the laptop screen, which so stays
  // put for the sharp-screen hand-off), and the scroll itself swings the view along an arc, so the layers part as you
  // scroll even with a still pointer; scrolling back retraces it exactly. Only the flat CSS tilt settles before the hand-off.
  const calm = glFlight ? 1 : 1 - seg(0, 0.045, p);
  const arc = glFlight ? Math.sin(Math.PI * Math.min(1, q / 0.95)) : 0;
  // pointer (or tilt) plus the scroll arc, capped: past ~1.25 the gap a near object leaves behind it starts to show
  let px = sx * calm + arc * 0.5, py = sy * calm - arc * 0.25; const mag = Math.hypot(px, py);
  if (mag > 1.25) { px *= 1.25 / mag; py *= 1.25 / mag; }
  const tilt = glFlight ? 1 - seg(0.82, 0.9, p) : calm;
  frameEl.style.opacity = String(born < 0 ? 0 : endBox ? 1 : 1 - dim);   // the room stays; the sharp screen settles on top of it
  wide.style.opacity = gl.style.opacity = over.style.opacity = String(glFlight ? 1 : 1 - toSeq);   // the lid cut-out belongs to the opening image and leaves with it
  frameEl.style.filter = focus < 1 ? `blur(${(1 - focus) * 12}px)` : "none";
  frameEl.style.transform = `perspective(1400px) rotateY(${sx * tilt * 2.6}deg) rotateX(${-sy * tilt * 1.8}deg) scale(${push * breathe * zoom * 1.015})`;
  if (glOk) draw(px, py);
  // layers that are not in the depth image move by their own depth: title between wall and laptop, laptop matte with the laptop
  const W = frameEl.offsetWidth, H = frameEl.offsetHeight;
  const shift = (d: number) => `translate(${(d - WALL) * px * DEPTH_STRENGTH * W}px, ${(d - WALL) * py * DEPTH_STRENGTH * H}px)`;
  titleEl.style.transform = shift(TITLE_D); if (glOk) over.style.transform = shift(LAPTOP_D);
  if (endBox) { zoomer.style.transform = "none"; const r = frameEl.getBoundingClientRect(), s0 = (endBox.w * r.width) / innerWidth, e = ease(grow);
    const x0 = r.left + endBox.x * r.width, y0 = r.top + endBox.y * r.height, s = s0 + (1 - s0) * e;
    const yEnd = (innerHeight - innerWidth / 1.6) / 2;   // ends centred, as wide as the screen
    const X = x0 * (1 - e), Y = y0 * (1 - e) + yEnd * e;
    close.style.transform = `translate(${X}px, ${Y}px) scale(${s})`;
    // the room flies past with the screen: the whole frame zooms by the same amount around the screen, so nothing cuts to black
    zoomer.style.transform = e > 0 ? `translate(${X}px, ${Y}px) scale(${s / s0}) translate(${-x0}px, ${-y0}px)` : "none"; }
  // no screen position known (an older render set): stay on the rendered screen rather than overlay a mismatched copy
  close.style.opacity = endBox ? String(dim) : "0";
  if (!endBox) frameEl.style.opacity = String(born < 0 ? 0 : 1);
  root.setProperty("--u", String(seg(0.5, 0.95, age) * (1 - seg(0, 0.12, p))));
  titleEl.style.opacity = String(1 - seg(0.0, 0.07, p)); titleAlpha = seg(0.25, 0.9, age) * (1 - seg(0.0, 0.07, p));
  root.setProperty("--p", String(seg(0.93, 1, p) * (1 - seg(0.98, 1.0, p) * 0)));
  top.classList.toggle("solid", scrollY > hero.offsetHeight - innerHeight * 0.5);
  requestAnimationFrame(frame);
};
requestAnimationFrame(frame);
