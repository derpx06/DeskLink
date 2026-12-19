import "./footer";
import "@fontsource-variable/mona-sans";
import "@fontsource-variable/fraunces/opsz.css";
import "@fontsource-variable/fraunces/opsz-italic.css";
import "@fontsource-variable/jetbrains-mono";
import Lenis from "lenis";
import { initStory } from "./story";
initStory();

// Hero: a ray-traced still (Blender/Cycles) with a depth map, so the pointer moves near things more than far ones.
// Scrolling the pinned hero pushes into the laptop screen, then dissolves into the close render; the page then continues.
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const hud = document.querySelector<HTMLElement>(".hud")!, hudLinks = [...hud.querySelectorAll<HTMLElement>("a,button")], HOLD = 0.75, tour = $<HTMLElement>("tour"); let tourStep = -1;
const zoomer = $<HTMLElement>("zoomer"), frameEl = $<HTMLElement>("frame"), wide = $<HTMLImageElement>("wide"), close = $<HTMLImageElement>("close"), gl = $<HTMLCanvasElement>("gl");
const titleEl = $<HTMLElement>("title"), over = $<HTMLElement>("over"), hero = $<HTMLElement>("hero"), loader = $<HTMLElement>("loader"), top = $<HTMLElement>("top");
const root = document.documentElement.style;
// a custom property on <html> restyles the whole page when written: write only real changes, rounded
const cssVar: Record<string, string> = {}, setVar = (k: string, v: number) => { const t = v.toFixed(3); if (cssVar[k] !== t) { cssVar[k] = t; root.setProperty(k, t); } };
const ease = (x: number) => x * x * (3 - 2 * x), seg = (a: number, b: number, x: number) => ease(Math.min(1, Math.max(0, (x - a) / (b - a))));
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
// Which render set this screen gets: phones have their own tall render; everything else uses the wide one.
// Pick the render set by the screen's shape, not its pixel width: tall (phones, any width) -> 9:16 set,
// near-square or upright tablets -> 3:4 set, everything wider -> 16:10 set. Each is then cropped around the laptop.
const ds = document.documentElement.dataset, AR = innerWidth / innerHeight;
const nav = navigator as Navigator & { deviceMemory?: number; connection?: { saveData?: boolean; effectiveType?: string } };
// the 3D, the leaves and the flight stay on with "reduce motion" (phones often report it whenever system animations are
// turned down, and it took every effect away): they follow the pointer, the tilt and the scroll, nothing loops on its own
const LIGHT = (nav.deviceMemory ?? 4) <= 2 || !!nav.connection?.saveData || /(^|-)2g|3g/.test(nav.connection?.effectiveType ?? "");
const pick = (ar: number) => ar < 0.66 && ds.phoneSet === "1" ? "phone" : ar >= 0.66 && ar < 1.15 && ds.tabletSet === "1" ? "tablet"
  : ar >= 1.15 && ar < 1.46 && ds.tabletlSet === "1" ? "tabletl" : ar >= 1.93 && ds.ultraSet === "1" && !matchMedia("(hover: none)").matches ? "ultra" : "desk";
const W0 = innerWidth, BASE = pick(AR), PHONE = BASE === "phone", TABLET = BASE === "tablet", TABLET_L = BASE === "tabletl", ULTRA = BASE === "ultra";
const ASPECT = PHONE ? 9 / 16 : TABLET ? 3 / 4 : TABLET_L ? 4 / 3 : ULTRA ? 21 / 9 : 16 / 10;
// the set is chosen once (a height-only change, like a phone URL bar, never reloads); a screen that changes shape enough to want another one (a tablet turned, a resized window) reloads
let reshape = 0;
addEventListener("resize", () => { clearTimeout(reshape); reshape = window.setTimeout(() => { if (innerWidth !== W0 && pick(innerWidth / innerHeight) !== BASE) location.reload(); }, 400); });
// night is used for this screen shape only once its own night set has been rendered (data-night-<shape> on <html>)
const NIGHT = document.documentElement.dataset.theme === "night" && ds["night" + BASE[0].toUpperCase() + BASE.slice(1)] === "1";
const SET = (PHONE ? "hero/phone/" : TABLET ? "hero/tablet/" : TABLET_L ? "hero/tabletl/" : ULTRA ? "hero/ultra/" : "hero/") + (NIGHT ? "night/" : "");
if (NIGHT) document.documentElement.classList.add("hero-night");
if (NIGHT) { const w0 = document.getElementById("wide") as HTMLImageElement; w0.parentElement!.querySelectorAll("source").forEach((e) => e.remove()); w0.removeAttribute("srcset"); w0.src = SET + "hero-wide.webp"; (document.getElementById("close") as HTMLImageElement).src = "hero/screen-full-night.webp"; }
// the theme switched while the hero is on screen: its render (day or night) is chosen at load, so fade out and come back
// with the other one, if this screen shape has it. Further down the page nothing changes until the next visit.
new MutationObserver(() => {
  const want = document.documentElement.dataset.theme === "night" && ds["night" + BASE[0].toUpperCase() + BASE.slice(1)] === "1";
  if (want === NIGHT || scrollY > innerHeight * 0.6) return;
  document.documentElement.classList.add("reswap"); setTimeout(() => { scrollTo(0, 0); location.reload(); }, 280);
}).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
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
  const c = (v: number) => Math.max(-1.8, Math.min(1.8, v / 6));         // +-6 degrees is full pointer travel; tilt may go 1.8x further
  mx = c(lr - base[0]); my = c(ud - base[1]); tilted = true;
};
addEventListener("deviceorientation", onTilt, { passive: true });
// iOS asks once, and only from a tap
const DOE = (window as unknown as { DeviceOrientationEvent?: { requestPermission?: () => Promise<string> } }).DeviceOrientationEvent;
if (DOE?.requestPermission) addEventListener("touchend", () => { DOE.requestPermission!().catch(() => {}); }, { once: true, passive: true });

/* ---------- WebGL depth parallax ---------- */
// max shift as a fraction of the frame, at the nearest depth: phones and tablets a little more than a computer (past this the
// near things deform at their edges)
const DEPTH_STRENGTH = !matchMedia("(hover: none)").matches ? 0.1 : 0.13;
let WALL = 0.69, TITLE_D = 0.72, LAPTOP_D = 0.76;   // replaced by the render's own depth.json
let TITLE_TOP = 0.3, titleAlpha = 0, LID_PTS: [number, number][] = [];
const hull = (pts: [number, number][]) => { const p = [...pts].sort((a, b) => a[0] - b[0] || a[1] - b[1]); const cr = (o: number[], a: number[], b: number[]) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lo: [number, number][] = [], up: [number, number][] = [];
  for (const q of p) { while (lo.length > 1 && cr(lo[lo.length - 2], lo[lo.length - 1], q) <= 0) lo.pop(); lo.push(q); }
  for (const q of p.reverse()) { while (up.length > 1 && cr(up[up.length - 2], up[up.length - 1], q) <= 0) up.pop(); up.push(q); }
  return lo.slice(0, -1).concat(up.slice(0, -1)); };   // lid's top edge (fraction of the frame), title fade   // depth values (0..1) read from the depth render
let glOk = false, glErr = "", draw = (_x: number, _y: number) => {};
let adapt = (_dt: number) => {};
// low end: weak hardware starts on a smaller canvas; a device still slow at the smallest one gives up only motion
// nobody asked for (the swaying leaves, the idle drift), never the 3D or the shadows themselves
const WEAK = (navigator.hardwareConcurrency || 8) <= 4 || ((navigator as Navigator & { deviceMemory?: number }).deviceMemory ?? 8) <= 4;
let flightPx = 0, useFlightPx = false, resizeGL = () => {};   // in flight the canvas is sized to the video's picture, not the still
let lowEnd = false; const TOUCH = matchMedia("(hover: none)").matches;   // set up with WebGL: adjusts its pixel budget to how fast frames really are
let glFrame = (_v: TexImageSource, _x: number, _y: number, _n: number) => {}, glStill = () => {}, leavesOn = false;
let LID_C: [number, number] = [0.5, 0.5], texGen = 0;
const loadImg = (src: string) => new Promise<HTMLImageElement>((ok, no) => { const i = new Image(); i.decoding = "async"; i.onload = () => ok(i); i.onerror = no; i.src = src; });
async function initGL() {
  const g = gl.getContext("webgl", { premultipliedAlpha: false, antialias: false });
  if (!g || LIGHT) return;
  const [col, dep, dj] = await Promise.all([loadImg(wide.currentSrc || wide.src), loadImg(SET + "depth-wide.webp"),
    fetch(SET + "depth.json").then((r) => r.json()).catch(() => null) as Promise<{ wall: number; lid: number; dmap?: [number, number]; bg?: string; sun?: string } | null>]);
  // the wall behind the laptop, phone, cup and plant, rendered without them: shown where one of them slides off what it covered
  const bgImg = dj?.bg ? await loadImg(SET + dj.bg).catch(() => null) : null, stillMap = dj?.dmap ?? [0, 1];
  // the live tree shadow: the leaves (one picture for every set), the sun's share of each pixel, each frame's camera -> leaf plane
  const [lvImg, sunImg, poses] = await Promise.all([dj?.sun ? loadImg("hero/leaves.webp").catch(() => null) : null, dj?.sun ? loadImg(SET + dj.sun).catch(() => null) : null,
    dj?.sun ? fetch(`hero/fl/${FL}/poses.json`).then((r) => r.json()).catch(() => null) as Promise<{ tanv: number; sun: number; A: number[][] } | null> : null]);
  const leafReady = !!(lvImg && sunImg && poses);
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
    varying vec2 v;uniform sampler2D c,d,t,l,b,lv,sn,lm;uniform vec2 m,pc,cy,dy,dr,by,sy;uniform float s,w0,tz,ta,lz,fm,hb,tv,asp,sr,tm,ls,pass;uniform mat4 A;
    /* in flight one video frame holds both: colour on top, its depth strip below (cy/dy map 0..1 onto texel centres of each part) */
    /* dr: the flight's depth band was stretched over the full grey range before encoding (more levels than the codec's noise) */
    float D(vec2 q){q=clamp(q,0.,1.);return dr.x+dr.y*texture2D(d,vec2(q.x,dy.y+q.y*dy.x)).r;}
    /* occlusion-aware parallax: walk the view ray from the nearest depth to the farthest and take the first surface it
       meets (so near things cover what is behind them and nothing stretches like a rubber sheet), then refine the hit */
    /* the room's depth lives in a narrow band (about 0.69..0.93 in every set, nearer as the camera flies in): march only
       that band, finely, or a 1/16 step jumps right over the phone and the lid's edge */
    const float NEAR=1.,FAR=.6;
    vec2 P(vec2 v,float w){vec2 k=m*s;float z0=NEAR;if(dot(k,k)<1e-10)return v;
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
    vec2 R(vec2 q){return 1.-abs(1.-abs(q));}   /* past the frame's border: reflect, never smear the last pixel */
    vec3 C(vec2 q){q=R(q);return texture2D(c,vec2(q.x,cy.y+q.y*cy.x)).rgb;}
    vec3 G0(vec2 q){q=R(q);return texture2D(b,vec2(q.x,by.y+q.y*by.x)).rgb;}
    /* the background is a touch lighter beside each hidden object (its contact shadow and occlusion go with it): match it
       to the real wall a little further out, where the picture shows plain wall, before using it */
    vec3 G(vec2 q,float z){float r=.009;vec3 sc=vec3(0.),sg=vec3(0.);
      for(int i=0;i<8;i++){float an=float(i)*.785;vec2 o=q+r*vec2(cos(an),sin(an));float wt=1.-clamp(abs(D(o)-z)/.01,0.,1.);sc+=wt*C(o);sg+=wt*G0(o);}
      /* in flight the background strip is smaller than the picture: an unsharp mask brings its wall back to the picture's
         crispness, so the strip a near object uncovers does not read as a smudge (none at rest: that background is full size) */
      vec3 g0=G0(q);if(fm>.5){float o=.0007;g0+=.7*(g0-.25*(G0(q+vec2(o,0.))+G0(q-vec2(o,0.))+G0(q+vec2(0.,o))+G0(q-vec2(0.,o))));}
      return g0*clamp((sc+.004)/(sg+.004),.6,1.4);}
    /* with a background layer: where the ray lands on a depth edge (wall the near object covered in the render), show
       the background at the far side's depth: the real wall, shadows included. Without one, the mirror fill above. */
    vec3 S(vec2 v,float w,vec2 u){if(hb<.5)return C(F(v,u,w));vec3 col=C(u);vec2 k=m*s;float kl=length(k);if(kl<1e-5)return col;
      vec2 e=k/kl*.0024;float A=D(u+e),B=D(u-e),zn=max(A,B),zf=min(A,B),a=w+dot(v-u,k)/(kl*kl);   /* a: where the ray hit (u=v-(a-w)k): a ray that met the near surface hit at its depth, one that clipped the step's side hit short of it */
      float g=clamp((zn-zf-.02)/.03,0.,1.)*(1.-clamp((clamp((a-zf)/max(zn-zf,1e-4),0.,1.)-.8)/.12,0.,1.));
      /* the wall right beside a near object carries that object's soft edge (anti-aliasing, focus blur): once the object
         has moved further than that edge is wide, the edge would be left behind on the wall, so the wall there comes from
         the background layer, which has no object in it. At rest (no movement) the picture is untouched. */
      float zu=D(u),r=.003,zm=max(max(D(u+vec2(r,0.)),D(u-vec2(r,0.))),max(D(u+vec2(0.,r)),D(u-vec2(0.,r))));
      float h=clamp((zm-zu-.015)/.02,0.,1.)*clamp((zm-zu)*kl/r,0.,1.);
      if(h>0.)col=mix(col,G(u,zu),h);
      return g>0.?mix(col,G(v-(zf-w)*k,zf),g):col;}
    /* the tree's shadow, cast live: rebuild the point a pixel shows from its depth (camera space), carry it into the leaf
       plane (which faces the sun, so its ray to the sun crosses the plane at the point's own x, y), and see how much of
       the sun's disc gets through the leaves there: the farther the plane, the softer the shadow. The breeze: boughs sway
       on long slow waves, sprays bob faster, single leaves flutter. Only the sun's share of each pixel is darkened. */
    float LV(vec2 u){float e=D(u),Z=.4+(1.-(.98093*e*e-.23302*e+.08356))*2.8;   /* the depth file's grey is not linear in distance: decode measured against Blender's own rays (7 mm rms) */
     vec3 p=(A*vec4(vec3((2.*u.x-1.)*tv*asp,(1.-2.*u.y)*tv,-1.)*Z,1.)).xyz;vec2 q=p.xy;
      q+=.014*vec2(sin(tm*1.1+q.y*2.3),cos(tm*.8+q.x*1.9));
      q+=.005*vec2(sin(tm*2.9+q.x*9.+q.y*5.),cos(tm*2.5+q.y*8.-q.x*4.));
      q+=.0016*vec2(sin(tm*6.7+q.x*43.+q.y*7.),cos(tm*6.1+q.y*39.-q.x*5.));
      vec2 tq=vec2(q.x+1.6,1.6-q.y)/3.2;float r=max(abs(p.z)*sr,.0015)/3.2,a=2.*texture2D(lv,tq).r;
      for(int i=0;i<6;i++){float an=float(i)*1.047;vec2 o=vec2(cos(an),sin(an));a+=texture2D(lv,tq+o*r).r+texture2D(lv,tq+o.yx*vec2(-1.,1.)*r*.5).r;}
      return a/14.;}
    /* pass 1: the tree's shadow (the sun's share times the leaves' cover) over the picture's own coordinates, into a
       quarter-size texture: it is soft, so a quarter of the pixels carry all of it, and the main pass reads it once */
    void main(){if(pass>.5){float sd=texture2D(sn,vec2(v.x,sy.y+v.y*sy.x)).r*(1.-LV(v));gl_FragColor=vec4(sd,sd,sd,1.);return;}
      float w=mix(w0,D(pc),fm);   /* in flight the pivot is the laptop screen itself: it stays put, the room moves around it */
      vec2 u=P(v,w);vec4 img=vec4(S(v,w,u),1.);
      if(ls>.5)img.rgb*=1.-texture2D(lm,vec2(clamp(u.x,0.,1.),1.-clamp(u.y,0.,1.))).r;   /* drawn into a framebuffer, the mask is stored bottom-up */vec4 ti=texture2D(t,clamp(v-(tz-w)*m*s,0.,1.));
      float behind=1.-texture2D(l,clamp(v-(lz-w)*m*s,0.,1.)).r;   /* the lid's exact outline from the render: wherever the lid is, it covers the letters */gl_FragColor=vec4(mix(img.rgb,ti.rgb,ti.a*ta*behind),1.);}`));
  g.linkProgram(pr); g.useProgram(pr);
  const b = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, b); g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), g.STATIC_DRAW);
  const loc = g.getAttribLocation(pr, "p"); g.enableVertexAttribArray(loc); g.vertexAttribPointer(loc, 2, g.FLOAT, false, 0, 0);
  const tex = (img: HTMLImageElement, unit: number) => { const t = g.createTexture(); g.activeTexture(g.TEXTURE0 + unit); g.bindTexture(g.TEXTURE_2D, t);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, img); return t; };
  const tC = tex(col, 0), tD = tex(dep, 1), tB = tex(bgImg ?? col, 4), tL = tex(lvImg ?? col, 5), tS = tex(sunImg ?? col, 6);
  // the video has its own texture, so leaving the flight only rebinds the still's instead of uploading it again
  const tV = tex(col, 0); let tvW = 0, tvH = 0;
  // a computer on the full pack times its first 12 uploads: a median over 10 ms means its GPU struggles with 10 Mpx frames,
  // and it gets the light pack from the next visit (ponytail: next visit, not a live swap; swap live if it matters)
  const upMs: number[] = [];
  const upV = (v: HTMLVideoElement) => { texGen++; g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, tV); const t0 = performance.now();
    g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, v); tvW = v.videoWidth; tvH = v.videoHeight;   // texImage2D, not texSubImage2D: only it takes Chrome's GPU-to-GPU video copy (docs/research/hero-performance.md)
    if (!LITE && upMs.length < 12 && true) { upMs.push(performance.now() - t0);
      if (upMs.length === 12 && upMs.sort((p, q) => p - q)[6] > 10) localStorage.setItem("heroLite", "1"); } };
  const uby = g.getUniformLocation(pr, "by"), uhb = g.getUniformLocation(pr, "hb"), udr = g.getUniformLocation(pr, "dr"), ufm = g.getUniformLocation(pr, "fm"), upc = g.getUniformLocation(pr, "pc"), ucy = g.getUniformLocation(pr, "cy"), udy = g.getUniformLocation(pr, "dy");
  // a packed frame: one upload, and the same texture is bound as both colour and depth
  const usy = g.getUniformLocation(pr, "sy"), uA = g.getUniformLocation(pr, "A"), uls = g.getUniformLocation(pr, "ls");
  const mA = (n: number) => { if (!poses) return; const r = poses.A[Math.max(0, Math.min(n, poses.A.length - 1))];
    g.uniformMatrix4fv(uA, false, [r[0], r[4], r[8], 0, r[1], r[5], r[9], 0, r[2], r[6], r[10], 0, r[3], r[7], r[11], 1]); };
  if (poses) { g.uniform1f(g.getUniformLocation(pr, "tv"), poses.tanv); g.uniform1f(g.getUniformLocation(pr, "sr"), poses.sun); }
  g.uniform1f(g.getUniformLocation(pr, "asp"), col.width / col.height);
  glFrame = (v, x, y, n) => { upV(v as HTMLVideoElement); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, tV);
    g.activeTexture(g.TEXTURE4); g.bindTexture(g.TEXTURE_2D, tV);   // the background is the frame's third strip, the sun's share the fourth
    g.activeTexture(g.TEXTURE6); g.bindTexture(g.TEXTURE_2D, tV);
    const H = PACK.h + PACK.dh + PACK.bh + PACK.sh; g.uniform2f(usy, (PACK.sh - 1) / H, (PACK.h + PACK.dh + PACK.bh + 0.5) / H);
    leavesOn = leafReady && PACK.sh > 0; g.uniform1f(uls, leavesOn ? 1 : 0); mA(n); g.uniform2f(ucy, (PACK.h - 1) / H, 0.5 / H); g.uniform2f(udy, (PACK.dh - 1) / H, (PACK.h + 0.5) / H);
    g.uniform2f(uby, (PACK.bh - 1) / H, (PACK.h + PACK.dh + 0.5) / H); g.uniform1f(uhb, PACK.bh > 0 ? 1 : 0);
    g.uniform2f(udr, PACK.dmap[0], PACK.dmap[1]); g.uniform1f(ufm, 1); g.uniform2f(upc, x, y); };
  glStill = () => { texGen++; g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, tC); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, tD); g.uniform2f(ucy, 1, 0); g.uniform2f(udy, 1, 0); g.uniform2f(udr, stillMap[0], stillMap[1]);
    g.activeTexture(g.TEXTURE4); g.bindTexture(g.TEXTURE_2D, tB); g.uniform2f(uby, 1, 0); g.uniform1f(uhb, bgImg ? 1 : 0); g.uniform1f(ufm, 0);
    g.activeTexture(g.TEXTURE6); g.bindTexture(g.TEXTURE_2D, tS); g.uniform2f(usy, 1, 0); leavesOn = leafReady; g.uniform1f(uls, leavesOn ? 1 : 0); mA(0); };
  glStill();
  g.uniform2f(ucy, 1, 0); g.uniform2f(udy, 1, 0); g.uniform2f(udr, stillMap[0], stillMap[1]); g.uniform2f(uby, 1, 0); g.uniform1f(uhb, bgImg ? 1 : 0);
  g.uniform1i(g.getUniformLocation(pr, "c"), 0); g.uniform1i(g.getUniformLocation(pr, "d"), 1); g.uniform1i(g.getUniformLocation(pr, "t"), 2); g.uniform1i(g.getUniformLocation(pr, "l"), 3); g.uniform1i(g.getUniformLocation(pr, "b"), 4); g.uniform1i(g.getUniformLocation(pr, "lv"), 5); g.uniform1i(g.getUniformLocation(pr, "sn"), 6); g.uniform1i(g.getUniformLocation(pr, "lm"), 7);
  // title texture, drawn at the frame's pixel size; its top edge sits so the lid covers the lower quarter of the letters
  await Promise.all([document.fonts.load('600 100px "Fraunces Variable"'), document.fonts.load('italic 600 100px "Fraunces Variable"')]);
  const tc = document.createElement("canvas"), tg2 = tc.getContext("2d")!;
  const drawTitleTex = () => {
    tc.width = gl.width; tc.height = gl.height; const lidW = LID_PTS.length ? Math.max(...LID_PTS.map((q) => q[0])) - Math.min(...LID_PTS.map((q) => q[0])) : 0.3;
    // the app's own title style (Fraunces, as in "Pixel 9"): "Desk" upright, "Link" in italic periwinkle; sized so the word spans the lid
    const fD = (z: number) => `600 ${z}px "Fraunces Variable", serif`, fL = (z: number) => `italic 600 ${z}px "Fraunces Variable", serif`;
    tg2.clearRect(0, 0, tc.width, tc.height); tg2.textBaseline = "top"; (tg2 as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing = "0px";
    let fs = 100; tg2.font = fD(fs); const w1 = tg2.measureText("Desk").width; tg2.font = fL(fs); const w2 = tg2.measureText("Link").width;
    fs = (100 * 0.94 * lidW * tc.width) / (w1 + w2); const top = TITLE_TOP * tc.height - 0.8 * fs;   // the lid covers the lower part of the letters
    (tg2 as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing = `${-0.02 * fs}px`; tg2.font = fD(fs);
    // centred on what is seen, not on the frame: a phone trims the frame's sides unevenly to keep the laptop in view
    const vcx = Math.min(0.75, Math.max(0.25, (innerWidth / 2 - frameEl.offsetLeft) / (frameEl.offsetWidth || 1)));
    const wD = tg2.measureText("Desk").width; tg2.font = fL(fs); const wL = tg2.measureText("Link").width; tg2.font = fD(fs); const x0 = vcx * tc.width - (wD + wL) / 2;
    tg2.shadowColor = "rgba(20,10,4,.45)"; tg2.shadowBlur = fs * 0.08; tg2.shadowOffsetY = fs * 0.03;
    tg2.fillStyle = NIGHT ? "#f6f2ff" : "#fdecd6"; tg2.fillText("Desk", x0, top); tg2.font = fL(fs);
    // night: the slots behind glow violet, so "Link" gets a dark drop first (it parts from the wall), then a lighter lavender
    if (NIGHT) { tg2.shadowColor = "rgba(6,4,14,.75)"; tg2.shadowBlur = fs * 0.1; tg2.shadowOffsetY = fs * 0.03; tg2.fillStyle = "#e2dbff"; tg2.fillText("Link", x0 + wD + 0.02 * fs, top); }
    tg2.shadowColor = NIGHT ? "rgba(167,139,250,.7)" : "rgba(150,162,255,.55)"; tg2.shadowBlur = fs * 0.16; tg2.shadowOffsetY = 0; tg2.fillStyle = NIGHT ? "#e2dbff" : "#b7c0ff"; tg2.fillText("Link", x0 + wD + 0.02 * fs, top);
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
  // the leaf-shadow mask: a quarter of the canvas each way, redrawn only when the leaves or the frame move
  const MW = () => Math.max(64, gl.width >> 2), MH = () => Math.max(64, gl.height >> 2);
  const tM = g.createTexture(); g.activeTexture(g.TEXTURE7); g.bindTexture(g.TEXTURE_2D, tM);
  g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
  g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
  const fbM = g.createFramebuffer(), upass = g.getUniformLocation(pr, "pass"); let maskKey = "";
  // a pixel budget, not the device's pixel ratio: every pixel runs the depth march and the leaf shadow, and a tablet at 2x
  // was 4 M of them, 30 times a second. The pictures are ~2 Mpx renders, so past this budget there is no detail left to gain.
  // full quality: the canvas gets as many pixels as the render itself has (more would only stretch it; fewer was the
  // softness), weak hardware starts at 70 % of that, and slow frames may take it down to half, never further
  const SRC = col.width * col.height, srcPx = () => (useFlightPx && flightPx) || SRC, MAXF = WEAK ? 0.7 : 1, MINF = 0.5; let BF = MAXF;
  // the budget follows the device: frames that keep running long (a weak GPU) take the canvas down a step, ample headroom
  // brings it back. Judged over ~1 s of drawn frames, so one hiccup (a decode, a GC) moves nothing.
  let slow = 0, fast = 0;
  adapt = (dt: number) => { if (dt > 250 || document.hidden) return;   // a tab switch or a wake is a pause, not a slow frame
    if (dt > 26) { slow++; fast = 0; } else if (dt < 18) { fast++; slow = Math.max(0, slow - 1); }
    if (slow > 45 && BF > MINF) { BF = Math.max(MINF, BF * 0.8); slow = 0; size(); }
    else if (slow > 45 && !lowEnd) { lowEnd = true; slow = 0; }   // smallest canvas and still slow: the leaves move at ~15 fps
    else if (fast > 120 && lowEnd) { lowEnd = false; fast = 0; }   // the device caught up (a render or a build finished): leaves and drift come back
    else if (fast > 120 && BF < MAXF) { BF = Math.min(MAXF, BF * 1.25); fast = 0; size(); } };
  const size = () => { const fw = frameEl.offsetWidth, fh = frameEl.offsetHeight, dpr = Math.min(devicePixelRatio, 2, Math.sqrt(BF * srcPx() / Math.max(1, fw * fh))); gl.width = Math.round(fw * dpr); gl.height = Math.round(fh * dpr); g.viewport(0, 0, gl.width, gl.height);
    g.activeTexture(g.TEXTURE7); g.bindTexture(g.TEXTURE_2D, tM); g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, MW(), MH(), 0, g.RGBA, g.UNSIGNED_BYTE, null); maskKey = ""; };
  resizeGL = size; await lidP.catch(() => {}); size(); drawTitleTex(); drawLidMask(); addEventListener("resize", () => { size(); drawTitleTex(); drawLidMask(); });
  let lastKey = "", lastDraw = 0;   // ray-marching every pixel is not free: draw only when the view, the title or the frame changed
  const utm = g.getUniformLocation(pr, "tm");
  // leaves always move while seen: ~30 fps, or ~15 on a device that runs slow (draws then capped at ~30 a second)
  draw = (x, y) => { const live = leavesOn && scrollY < hero.offsetHeight && !document.hidden, now = performance.now(), lb = lowEnd ? 66 : 33;
    const key = `${x.toFixed(4)},${y.toFixed(4)},${titleAlpha.toFixed(3)},${texGen},${gl.width},${live ? Math.floor(now / lb) : 0}`;
    if (key === lastKey || now - lastDraw < (lowEnd ? 30 : 15)) return; lastKey = key; lastDraw = now;   // at most ~60 a second, even on 120 Hz screens
    g.uniform1f(utm, now / 1000);
    const mk = `${texGen},${gl.width},${live ? Math.floor(now / lb) : 0}`;
    if (leavesOn && mk !== maskKey) { maskKey = mk;   // the mask texture is the target here, so it must not also be bound for reading
      g.activeTexture(g.TEXTURE7); g.bindTexture(g.TEXTURE_2D, null); g.bindFramebuffer(g.FRAMEBUFFER, fbM);
      g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, tM, 0); g.viewport(0, 0, MW(), MH());
      g.uniform1f(upass, 1); g.drawArrays(g.TRIANGLE_STRIP, 0, 4);
      g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, gl.width, gl.height); g.bindTexture(g.TEXTURE_2D, tM); g.uniform1f(upass, 0); }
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
  shown += (ceiling - shown) * 0.12; ldNum.textContent = String(Math.round(shown * 100)); loader.style.setProperty("--lp", shown.toFixed(3));
  if (!loader.classList.contains("done")) requestAnimationFrame(tick);
};
// the page under the loader is not reachable by keyboard until it opens
const under = document.querySelectorAll<HTMLElement>("header.top, main");
under.forEach((e) => (e.inert = true));
const open = () => { loader.classList.add("done"); document.documentElement.classList.add("opened"); under.forEach((e) => (e.inert = false)); };
requestAnimationFrame(tick);
const slow = setTimeout(() => loader.classList.add("slow"), INTRO_MS + 200);
const ready = async () => {
  await wide.decode().catch(() => {}); ceiling = 0.6;
  await initGL().catch((e) => { glErr = String(e); }); ceiling = 0.9;
  // the fly-through video keeps loading after the page opens (scrolling zooms the still until it arrives)
  await Promise.race([allFrames, new Promise((ok) => setTimeout(ok, 300))]);
  if (new URLSearchParams(location.search).has("loader")) return;   // test hook: ?loader holds the loading screen
  clearTimeout(slow); ceiling = 1;
  setTimeout(() => { born = performance.now(); ldNum.textContent = "100"; open(); lenis?.start(); $<HTMLElement>("dapple").style.opacity = "0.12"; },
    Math.max(150, INTRO_MS - (performance.now() - t0)));
};
// the heavy set-up (WebGL, textures) waits until the desk and the phone have arrived
// never trap anyone under the loader: a slow network or a stuck GPU opens the page after 6 s anyway
setTimeout(() => { if (!loader.classList.contains("done") && !new URLSearchParams(location.search).has("loader")) { born = performance.now(); open(); lenis?.start(); } }, 6000);
setTimeout(() => (wide.complete && wide.naturalWidth ? ready() : wide.addEventListener("load", ready, { once: true })), 300);

let ZOOM = 2.38, FOCUS_X = 0.5, LID_W = 0.3;
// Frame layout in script (no aspect-ratio / container units needed): cover the screen with the set's own aspect,
// keep the laptop centred when the sides are trimmed; a tall screen without its own set shows the whole wide frame instead.
const layout = () => {
  const vw = innerWidth, vh = innerHeight, fallbackTall = ASPECT > 1 && vw / vh < 1;
  // cover, but never trim more than ~15% top+bottom or sides: on extreme shapes (ultrawide, very tall) the rest is the same room, blurred
  let w = fallbackTall ? vw : Math.max(vw, vh * ASPECT); let h = w / ASPECT;
  document.documentElement.classList.toggle("letterbox", fallbackTall);   // only until a tall screen's own set exists
  // the laptop is the subject: centred on every screen. Where the frame is too narrow to slide it to the middle (a tall
  // phone trims the sides), it is enlarged just enough (at most 1.45x) that the laptop sits centred with no edge showing.
  if (!fallbackTall) { const need = vw / (2 * Math.max(0.05, Math.min(FOCUS_X, 1 - FOCUS_X))); if (need > w) { w = Math.min(need, w * 1.45); h = w / ASPECT; } }
  const left = Math.max(vw - w, Math.min(0, vw / 2 - FOCUS_X * w));
  const top = fallbackTall ? (vh - h) * 0.47 : h > vh ? Math.max(vh - h, Math.min(0, vh * 0.52 - LID_C[1] * h)) : (vh - h) / 2;
  Object.assign(frameEl.style, { width: `${w}px`, height: `${h}px`, left: `${left}px`, top: `${top}px` });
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
  const cx = (tl[0] + tr[0] + br[0] + bl[0]) / 4, cy = (tl[1] + tr[1] + br[1] + bl[1]) / 4; LID_C = [cx, cy]; layout(); const lw = Math.max(tr[0], br[0]) - Math.min(tl[0], bl[0]); LID_W = lw;
  frameEl.style.transformOrigin = `${cx * 100}% ${cy * 100}%`; ZOOM = Math.min(3.2, 0.72 / lw);   // light-mode zoom stops with the screen at ~72% of the view, never past its edges
  over.style.clipPath = `polygon(${[tl, tr, br, bl].map((q) => `${(q[0] * 100).toFixed(2)}% ${(q[1] * 100).toFixed(2)}%`).join(",")})`;
}).catch(() => {});

/* ---------- in-page links ---------- */
document.querySelectorAll<HTMLAnchorElement>('a[href^="#"]').forEach((a) => a.addEventListener("click", (e) => {
  const id = a.getAttribute("href")!; if (id.length < 2) return; e.preventDefault(); const t = document.querySelector<HTMLElement>(id); if (t) { t.tabIndex = -1; t.focus({ preventScroll: true }); } jumpUntil = performance.now() + 2500; lenis ? lenis.scrollTo(id, { duration: 1.6 }) : document.querySelector(id)?.scrollIntoView({ behavior: reduced ? "auto" : "smooth" });
}));

/* ---------- camera flight: rendered frames scrubbed by scroll ---------- */
const seqCv = document.getElementById("seq") as HTMLCanvasElement, sctx = seqCv.getContext("2d")!;
// phones and tablets get a lighter copy of the larger packs: every frame of the flight is uploaded to the GPU whole, and a
// 2560 x 4000 frame (10 Mpx) was too much for a tablet 50 times a second (stalls, skipped frames, both directions)
const LITE = (matchMedia("(hover: none)").matches || WEAK || localStorage.getItem("heroLite") === "1") && !NIGHT && (TABLET || TABLET_L || !(PHONE || ULTRA));
const FL = new URLSearchParams(location.search).get("fl") || (PHONE ? "phone" : TABLET ? "tablet" : TABLET_L ? "tabletl" : ULTRA ? "ultra" : "desk") + (NIGHT ? "-night" : LITE ? "-lite" : "");   // ?fl=<name>: test a preview flight
// The flight ships as one short H.264 video (a keyframe every 8 frames): ~9-13 MB per screen shape (fetched whole, then scrubbed from memory; the reversed copy only once the flight is 30% in).
// It is downloaded whole before the scroll unlocks, then scrubbed by seeking; each seeked frame is drawn into the canvas.
let seqN = 0, framesLoaded = 0, vidReady = false, fps = 24, want = -1, onScreen = -1, seeking = false;
let framesReady: () => void = () => {}; const allFrames = new Promise<void>((ok) => { framesReady = ok; });
const mkVid = () => { const v = document.createElement("video"); v.muted = true; v.playsInline = true; v.preload = "auto"; return v; };
// each frame carries its own depth as a grey strip under the picture (one file, one seek, depth exactly frame-locked):
// the pointer parallax keeps working while the laptop floats
const vid = mkVid();
// the same flight backwards (frame i is frame n-1-i there): scrolling up plays it forwards, as smoothly as scrolling down
const vidR = mkVid(); let revReady = false, playingR = false, src: HTMLVideoElement = vid, vidAt = -1, revAt = -1;
let PACK = { h: 0, dh: 0, bh: 0, sh: 0, dmap: [0, 1] as [number, number] }, glVid = false;
const pcAt = (n: number): [number, number] => { const k = seqN > 1 ? n / (seqN - 1) : 0, e = endBox ? [endBox.x + endBox.w / 2, endBox.cy] : LID_C; return [LID_C[0] + (e[0] - LID_C[0]) * k, LID_C[1] + (e[1] - LID_C[1]) * k]; };
const upFrame = () => { const [x, y] = pcAt(onScreen); glFrame(src, x, y, onScreen); };
const paint = () => {
  const W = frameEl.offsetWidth, H = frameEl.offsetHeight, dpr = Math.min(devicePixelRatio, 2);
  if (seqCv.width !== Math.round(W * dpr)) { seqCv.width = Math.round(W * dpr); seqCv.height = Math.round(H * dpr); }
  const vw = src.videoWidth, vh = PACK.h || src.videoHeight, s = Math.max(seqCv.width / vw, seqCv.height / vh), w = vw * s, h = vh * s;
  sctx.drawImage(src, 0, 0, vw, vh, (seqCv.width - w) / 2, (seqCv.height - h) / 2, w, h);   // the picture only, not its depth strip
};
const seekTo = (n: number) => { seeking = true; onScreen = n; vidAt = n; src = vid; vid.currentTime = (n + 0.5) / fps; };
const seeked = () => {
  if (glOk && PACK.dh > 0) { if (glVid) upFrame(); } else paint();   // always show what arrived: while scrolling the wish changes every frame
  seeking = false; };   // the next frame's drawSeq decides: play on towards the wish, or seek
/* scrolling forward plays the video instead of seeking it: a phone or tablet decoder plays smoothly but seeks slowly
   (each seek flushes the decoder and decodes from the last keyframe). Played at a speed matched to how far behind it is,
   every frame on the way is shown, as it is presented. Backwards (video cannot play in reverse) or far off: seek. */
const RVFC = "requestVideoFrameCallback" in HTMLVideoElement.prototype;
type VF = (now: number, md: { mediaTime: number }) => void;
let playing = false;
const rate = () => Math.max(0.5, Math.min(2.5, (want - onScreen) / 2));   // the flight needs ~2.1x; 2.5 x 24 fps = 60 decoded frames a second, what H.264 level 5.1 guarantees
const stopPlay = () => { if (playing) { playing = false; vid.pause(); } };
const onVF: VF = (_t, md) => {
  if (!playing) return;
  onScreen = vidAt = Math.min(seqN - 1, Math.round(md.mediaTime * fps));
  if (glOk && PACK.dh > 0) { if (glVid) upFrame(); } else paint();
  if (onScreen >= want || onScreen >= seqN - 1) stopPlay();
  else { vid.playbackRate = rate(); (vid as HTMLVideoElement & { requestVideoFrameCallback(cb: VF): number }).requestVideoFrameCallback(onVF); } };
vid.addEventListener("seeked", seeked);
const rvfc = (v: HTMLVideoElement, cb: VF) => (v as HTMLVideoElement & { requestVideoFrameCallback(cb: VF): number }).requestVideoFrameCallback(cb);
let revGen = 0;   // each backwards run: a frame callback from an earlier one (fired late, with an old position) is ignored
const stopRev = () => { revGen++; if (playingR) { playingR = false; vidR.pause(); } };
const rateR = () => Math.max(0.5, Math.min(2.5, (onScreen - want) / 2));
const revCb = (gen: number): VF => (_t, md) => {
  if (!playingR || gen !== revGen) return;
  onScreen = revAt = Math.max(0, seqN - 1 - Math.round(md.mediaTime * fps));
  if (glOk && PACK.dh > 0) { if (glVid) upFrame(); } else paint();
  if (onScreen <= want || onScreen <= 0) stopRev(); else { vidR.playbackRate = rateR(); rvfc(vidR, revCb(gen)); } };
// start backwards: put the reverse copy on the frame showing now (one seek), then play it
const playRev = () => { revGen++; playingR = true; vidR.playbackRate = rateR(); rvfc(vidR, revCb(revGen)); vidR.play().catch(() => { playingR = false; }); };
// already paused on this frame (it just caught up with the scroll): play on, no seek; else seek there first
const startRev = () => { src = vidR; if (revAt === onScreen) playRev(); else { seeking = true; revAt = onScreen; vidR.currentTime = (seqN - 1 - onScreen + 0.5) / fps; } };
vidR.addEventListener("seeked", () => { seeking = false; if (want < onScreen) playRev(); });
(LIGHT ? Promise.reject(new Error("light")) : fetch(`hero/fl/${FL}/manifest.json`)).then((r) => r.json()).then(async (m: { n: number; fps: number; video: string; rev?: string; h?: number; dh?: number; bh?: number; sh?: number; dmap?: [number, number] }) => {
  seqN = m.n; fps = m.fps; PACK = { h: m.h ?? 0, dh: m.dh ?? 0, bh: m.bh ?? 0, sh: m.sh ?? 0, dmap: m.dmap ?? [0, 1] };   // no depth strip: a plain picture, drawn in 2D
  const get = async (name: string, v: HTMLVideoElement) => {   // whole file into a blob, with loader progress in "frames"
    const r = await fetch(`hero/fl/${FL}/${name}`), total = Number(r.headers.get("content-length")) || 1, rd = r.body!.getReader(), parts: Uint8Array[] = [];
    for (;;) { const { done, value } = await rd.read(); if (done) break; parts.push(value); framesLoaded += value.length * seqN / total; }
    v.src = URL.createObjectURL(new Blob(parts as BlobPart[], { type: "video/mp4" }));
    await new Promise((ok, no) => { v.onloadeddata = ok; v.onerror = no; }); };
  await get(m.video, vid);
  vidReady = true; framesLoaded = seqN; want = 0; seekTo(0); framesReady();
  flightPx = vid.videoWidth * (PACK.h || vid.videoHeight);
  revName = m.rev && RVFC ? m.rev : "";
}).catch(() => framesReady());
// the reverse copy is fetched once the visitor is 30 % into the flight (only then can scrolling back matter): a visitor who
// never scrolls back never downloads it; until it arrives, scrolling back seeks the forward video
let revName = "";
const loadRev = () => { const n = revName; revName = ""; fetch(`hero/fl/${FL}/${n}`).then((r) => r.blob()).then((b) => {
  vidR.src = URL.createObjectURL(b); vidR.onloadeddata = () => { revReady = true; }; }).catch(() => {}); };
const drawSeq = (q: number) => {
  if (!vidReady) return false;
  if (revName && q > 0.3) loadRev();
  want = Math.round(q * (seqN - 1)); if (seeking) return true;
  if (playing) {   // the video runs on its own clock: hold it to the wish by where it really is, not by the last frame drawn
    const cur = Math.floor(vid.currentTime * fps);
    if (want < onScreen && revReady) stopPlay();   // turned back: the reverse copy takes over next frame
    else if (cur >= want || vid.ended || want < onScreen) { stopPlay(); if (onScreen !== want) seekTo(want); }
    else vid.playbackRate = Math.max(0.5, Math.min(2.5, (want - cur) / 2));   // a fling: up to 8x (muted video may), frames shown as they come
    return true; }
  if (playingR) {   // backwards on the reverse copy's clock, the same way
    const cur = seqN - 1 - Math.floor(vidR.currentTime * fps);
    if (want > onScreen) stopRev();
    else if (cur <= want || vidR.ended) { stopRev(); if (onScreen !== want) seekTo(want); }
    else vidR.playbackRate = Math.max(0.5, Math.min(2.5, (cur - want) / 2));
    return true; }
  if (RVFC && want > onScreen && vidAt !== onScreen) seekTo(onScreen);   // back from the reverse copy: the forward video catches up first
  else if (RVFC && want > onScreen) {
    src = vid;
    if (!playing) { playing = true; vid.playbackRate = rate(); (vid as HTMLVideoElement & { requestVideoFrameCallback(cb: VF): number }).requestVideoFrameCallback(onVF);
      vid.play().catch(() => { playing = false; }); } }
  // backwards: land on the keyframe at or before the wish (one frame to decode, every 8th frame is one: -g 8), then the
  // branch above plays the few frames up to it. Seeking between keyframes decoded up to 8 frames for one picture.
  else if (RVFC && revReady && want < onScreen) startRev();
  else if (want !== onScreen) seekTo(want);   // no reverse copy (yet): the exact frame
  return true;
};

/* where the screen sits in the flight's last frame (exported by the render) */
let endBox: { x: number; y: number; w: number; cy: number } | null = null;
fetch(`hero/fl/${FL}/end.json`).then((r) => r.json()).then((j: { pts: [number, number][] }) => {
  const xs = j.pts.map((q) => q[0]), ys = j.pts.map((q) => q[1]);
  endBox = { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), cy: (Math.min(...ys) + Math.max(...ys)) / 2 };
}).catch(() => {});
// test hook: ?at=0.5 jumps to that point of the hero scroll (for checking frames)
const at = new URLSearchParams(location.search).get("at");
if (at) addEventListener("load", () => setTimeout(() => scrollTo(0, Number(at) * (hero.offsetHeight - innerHeight)), 50));

/* ---------- frame loop ---------- */
let last = performance.now(), qS = 0, heroSeen = false, jumpUntil = 0;
const frame = (now: number) => {
  if (born < 0) { last = now; requestAnimationFrame(frame); return; }   // the page sleeps under the loader: only the loading animation runs
  adapt(now - last); const dt = Math.min(0.05, (now - last) / 1000); last = now;
  lenis?.raf(now);
  // touch screens have no hover: the view drifts on its own, like a handheld camera
  if (!tilted && TOUCH) { const tt = now / 1000; mx = Math.sin(tt * 0.35) * 0.8; my = Math.sin(tt * 0.27 + 1) * 0.5; }
  const k = 1 - Math.exp(-dt * 3.2); sx += (mx - sx) * k; sy += (my - sy) * k;
  // every size this frame needs is read here, before anything is written: a read after a style write forces the browser
  // to recompute style/layout mid-frame (it did, several times a frame)
  const heroH = hero.offsetHeight, fW = frameEl.offsetWidth || 1, fH = frameEl.offsetHeight, fL = frameEl.offsetLeft;
  // the fly-in is part of the page, not skippable (menu links jump freely; a visit that opened lower down never saw the hero)
  // the flight takes the first part of the pinned scroll; the last HOLD screens keep the finished desktop up while the tour
  // points things out on it
  const spanH = Math.max(1, heroH - innerHeight * (1 + HOLD));
  if (scrollY < spanH * 0.5) heroSeen = true;
  // with "reduce motion" the page never holds the scroll back: the flight follows, the scroll stays 1:1
  // the scroll may lead the flight a little, never run away from it, either way: however hard the fling (down, or back up
  // into the hero from the page), the page waits while the flight plays, at the speed the device can draw it
  if (!reduced && heroSeen && vidReady && now > jumpUntil) {
    const hi = qS < 0.995 ? Math.min(1, qS * 0.9 + 0.3) * spanH : Infinity, lo = qS > 0.005 ? Math.max(0, qS * 0.9 - 0.3) * spanH : 0;   // a loose leash: the scroll never feels stopped
    const to = scrollY > hi + 1 ? hi : scrollY < lo - 1 ? lo : -1;
    if (to >= 0) { if (lenis) lenis.scrollTo(to, { immediate: true, force: true }); else scrollTo(0, to); } }
  // below the hero (reading the page): nothing of it is on screen, so only the smooth scroll and the bar run
  if (scrollY > heroH) { top.classList.toggle("solid", true); requestAnimationFrame(frame); return; }
  const span = spanH, p = Math.min(1, Math.max(0, scrollY / span));
  const age = born < 0 ? 0 : (now - born) / 1000;
  const focus = seg(0, 0.8, age), push = 1 + 0.045 * seg(0.2, 1.6, age), breathe = 1 + 0.004 * Math.sin(age * 0.6);
  const flying = vidReady;
  // flight runs over 0..90% of the pinned scroll, eased in time, and never faster than the whole flight in ~1.4 s either way,
  // so a fast scroll still shows every part of it
  { const tq = Math.min(1, p / 0.9); let dq = (tq - qS) * (1 - Math.exp(-dt * 7)); const lim = dt / 1.0;
    if (tq !== qS) dq = Math.sign(tq - qS) * Math.max(Math.abs(dq), Math.min(Math.abs(tq - qS), dt * 0.35));   // no slow creep at the end, either way (the scroll waits on it)
    qS += Math.max(-lim, Math.min(lim, dq)); }
  const q = qS;
  const zoom = flying ? 1 : 1 + (ZOOM / push - 1) * ease(Math.min(1, p / 0.85));
  // the flight never brings the screen wider than the view (tall phones crop the 9:16 frame's sides): the frame is held
  // back so the screen stops exactly as wide as the screen. Width along the flight ~ 1/distance, so 1/width is interpolated.
  const wq = flying && endBox ? 1 / ((1 - q) / LID_W + q / endBox.w) : 0, fit = wq ? Math.max(innerWidth / fW, Math.min(1, innerWidth / (wq * fW))) : 1;   // never narrower than the view
  // the sharp screen takes over only once the flight has really reached its last frame, so the two screens line up exactly
  // end hand-off in two steps: (1) the sharp screen fades in exactly on top of the rendered one, (2) then it grows to fill the view
  const gate = flying ? seg(0.985, 1, qS) : 1;
  const dim = (flying ? seg(0.88, 0.92, p) : seg(0.7, 0.85, p)) * gate, grow = seg(0.92, 1, p) * gate;
  const toSeq = flying ? seg(0.0, 0.05, p) : 0;                          // the still hands over to the flight as soon as you scroll
  // with per-frame depth the flight plays inside the depth shader itself (still -> video the moment you scroll), so it stays 3D
  const glFlight = flying && glOk && PACK.dh > 0, vidOn = glFlight && p > 0.002;
  if (vidOn !== glVid) { glVid = vidOn; useFlightPx = vidOn; resizeGL(); if (vidOn) { if (onScreen >= 0) upFrame(); } else glStill(); }
  if (flying) { drawSeq(q); seqCv.style.opacity = glFlight ? "0" : String(toSeq); }
  // 3D on every scroll: in flight the depth parallax never switches off (its pivot is the laptop screen, which so stays
  // put for the sharp-screen hand-off), and the scroll itself swings the view along an arc, so the layers part as you
  // scroll even with a still pointer; scrolling back retraces it exactly. Only the flat CSS tilt settles before the hand-off.
  const calm = glFlight ? 1 : 1 - seg(0, 0.045, p);
  const arc = glFlight ? Math.sin(Math.PI * Math.min(1, q / 0.95)) : 0;
  // pointer (or tilt) plus the scroll arc, capped: past ~1.25 the gap a near object leaves behind it starts to show
  // in flight the depth only holds up to a smaller swing; a set without its background strip yet (layers still rendering)
  // has nothing at all behind a near object that slides aside, so it moves least
  // phones and tablets: a touch more pointer/tilt response at rest; the flight moves the same everywhere
  const fk = glFlight ? (PACK.bh > 0 ? 0.5 : 0.3) : 1, pk = TOUCH ? 1.3 : 1, ak = 1, cap = 1.25;   // in flight the same on every device: past this the near edges deform
  let px = (sx * calm * pk + arc * 0.5 * ak) * fk, py = (sy * calm * pk - arc * 0.25 * ak) * fk; const mag = Math.hypot(px, py);
  if (mag > cap) { px *= cap / mag; py *= cap / mag; }   // past this the picture smears at the laptop/phone edges
  const tilt = glFlight ? 1 - seg(0.82, 0.9, p) : calm;
  frameEl.style.opacity = String(born < 0 ? 0 : endBox ? 1 : 1 - dim);   // the room stays; the sharp screen settles on top of it
  wide.style.opacity = gl.style.opacity = over.style.opacity = String(glFlight ? 1 : 1 - toSeq);   // the lid cut-out belongs to the opening image and leaves with it
  frameEl.style.filter = focus < 1 ? `blur(${(1 - focus) * 12}px)` : "none";
  const S = push * breathe * zoom * 1.015 * fit, aL = fL + LID_C[0] * fW * (1 - S), aR = aL + fW * S;   // edges after scaling about the laptop
  const tx = fit < 1 ? (aL > 0 ? -aL : aR < innerWidth ? innerWidth - aR : 0) : 0;   // held back: keep the frame's sides on the view's sides
  frameEl.style.transform = `translateX(${tx}px) perspective(1400px) rotateY(${sx * tilt * (tilted ? 3.4 : 2.6)}deg) rotateX(${-sy * tilt * (tilted ? 2.4 : 1.8)}deg) scale(${S})`;
  if (glOk) draw(px, py);
  // layers that are not in the depth image move by their own depth: title between wall and laptop, laptop matte with the laptop
  const W = fW, H = fH;
  const shift = (d: number) => `translate(${(d - WALL) * px * DEPTH_STRENGTH * W}px, ${(d - WALL) * py * DEPTH_STRENGTH * H}px)`;
  titleEl.style.transform = shift(TITLE_D); if (glOk) over.style.transform = shift(LAPTOP_D);
  if (endBox && dim + grow === 0) { if (zoomer.style.transform !== "none") zoomer.style.transform = "none"; }   // nothing to line up yet: no measuring
  else if (endBox) { zoomer.style.transform = "none"; const r = frameEl.getBoundingClientRect(), s0 = (endBox.w * r.width) / innerWidth, e = ease(grow);
    const st = zoomer.parentElement!.getBoundingClientRect(), x0 = r.left - st.left + endBox.x * r.width, y0 = r.top - st.top + endBox.y * r.height, s = s0 + (1 - s0) * e;
    const yEnd = (innerHeight - innerWidth / 1.6) / 2;   // ends centred, as wide as the screen
    const X = x0 * (1 - e), Y = y0 * (1 - e) + yEnd * e;
    close.style.transform = `translate(${X}px, ${Y}px) scale(${s})`;
    // the room flies past with the screen: the whole frame zooms by the same amount around the screen, so nothing cuts to black
    zoomer.style.transform = e > 0 ? `translate(${X}px, ${Y}px) scale(${s / s0}) translate(${-x0}px, ${-y0}px)` : "none"; }
  // no screen position known (an older render set): stay on the rendered screen rather than overlay a mismatched copy
  close.style.opacity = endBox ? String(dim) : "0";
  if (!endBox) frameEl.style.opacity = String(born < 0 ? 0 : 1);
  const u = seg(0.5, 0.95, age) * (1 - seg(0, 0.12, p)); setVar("--u", u);
  // faded out = its links out of reach (no clicks, not in the tab order); the headline stays readable to screen readers
  if (hud.classList.contains("off") !== u < 0.05) { const off = u < 0.05; hud.classList.toggle("off", off); hudLinks.forEach((a) => (a.tabIndex = off ? -1 : 0)); }
  titleEl.style.opacity = String(1 - seg(0.0, 0.07, p)); titleAlpha = seg(0.25, 0.9, age) * (1 - seg(0.0, 0.07, p));
  setVar("--p", seg(0.93, 1, p));
  // the tour: what DeskLink is, told along the flight, then the finished desktop explained (one step at a time, not scrubbed)
  { const hold = Math.min(1, Math.max(0, (scrollY - span) / (HOLD * innerHeight)));
    const step = p < 0.06 ? 0 : p < 0.45 ? 1 : p < 0.9 ? 2 : hold < 0.35 ? 3 : 4;
    if (step !== tourStep) { tourStep = step; tour.dataset.step = String(step); top.classList.toggle("over", step >= 3); } }
  top.classList.toggle("solid", scrollY > heroH - innerHeight * 0.5);
  requestAnimationFrame(frame);
};
requestAnimationFrame(frame);

// ?debug: what the hero is doing on this device (for checking a phone or tablet without its console)
if (location.search.includes("debug")) {
  const el = Object.assign(document.createElement("pre"), { style: "position:fixed;left:8px;bottom:8px;z-index:99999;margin:0;padding:8px 10px;border-radius:10px;background:rgba(0,0,0,.75);color:#9f9;font:11px/1.35 monospace;pointer-events:none;white-space:pre-wrap;max-width:94vw" });
  document.body.appendChild(el); let n = 0, t0 = performance.now();
  const tick = () => { n++; requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  setInterval(() => { const dt = (performance.now() - t0) / 1000, f = Math.round(n / dt); n = 0; t0 = performance.now();
    const c = gl.getContext("webgl") as WebGLRenderingContext | null, ri = c?.getExtension("WEBGL_debug_renderer_info");
    el.textContent = [`set ${BASE}  light ${LIGHT}  reduced ${reduced}  touch ${TOUCH}  weak ${WEAK}`,
      `gl ${glOk}${glErr ? " ERR " + glErr : ""}  leaves ${leavesOn}  lowEnd ${lowEnd}  video ${vidReady}  rev ${revReady}`,
      `frame ${onScreen}/${want}  ${playing ? "playing" : playingR ? "reversing" : seeking ? "seeking" : "still"}  pack ${FL}  rev ${revReady ? "ready" : revName ? "later" : "loading/none"}`,
      `canvas ${gl.width}x${gl.height}  dpr ${devicePixelRatio}  fps ${f}  tilt ${tilted} ${mx.toFixed(2)},${my.toFixed(2)}`,
      `gpu ${ri && c ? c.getParameter(ri.UNMASKED_RENDERER_WEBGL) : "?"}`].join("\n"); }, 1000);
}
