# Background interaction below the hero: research and recommendation

Date: 2026-12-08. Scope: the fixed `.dotbg` field (`website/src/page.css` ~l.577, pointer code at the end of `website/src/micro.ts`).
The current version is a 24 px dot grid at `--fg` 9 %, with a 220 px CSS mask that shows an indigo copy of the grid around the pointer.

## 1. Survey

Sources are marked as verified (a primary write-up or a fetched page) or as observation (what the live site is known to do, not checked against its code this session).

| Site | What the background does | Technique | Reads as |
|---|---|---|---|
| **Vercel** (2023 homepage, Rauno's write-up: verified) | CSS grid guides with "+" crosses at the intersections ("print centre marks"), plus a GLSL hero gradient that fades in after load. Reduced motion pauses the loops, but direct interactions are not reduced. | Static CSS/SVG structure plus one late shader | Premium. The structure carries it and the motion is a garnish. |
| **Linear** (observation; no primary source found) | Dark, near-static surfaces with soft top glows and masked grids. The app's flip-dot matrix (vgarmes write-up) is a loader, not a background. | CSS gradients and masks | Premium because almost nothing moves |
| **Stripe** (verified via reverse-engineering, bram.us) | Animated mesh gradient ("minigl": a small WebGL wrapper with noise-deformed plane colours from CSS vars) | WebGL noise mesh | Premium once, now a cliché. A 2020 forum report says the WebGL version "sucks up a ton of battery". |
| **Raycast** (observation plus third-party design notes) | Near-black with pools of cyan/violet light behind feature art. No cursor field. | Static radial gradients | Premium and calm |
| **Resend** (verified: Spline blog) | One 3D glass cube (Spline embed) with light rays on black. The background itself is plain. | One hero object | Premium, but only because it is one object |
| **Clerk** (secondary: 21st.dev, design.md) | Grid and geometric layers with slight parallax. A dot field "expands on hover". | CSS grid, hover scale | Fine, generic dev-tool look |
| **Arc / The Browser Company** (verified: freeCodeCamp inspection) | A solid colour plus a noise/grain texture image, with nothing interactive | Grain overlay | Premium and tactile. Costs nothing. |
| **Rauno.me** (observation and essay) | Quiet page. The craft goes into interactions that follow intent, not into a background. | n/a | Premium through restraint |
| **Paco Coursey / paco.me** (observation) | Plain typographic page with no background effect | n/a | Premium through restraint |
| **Joyco / Codrops "subtle shader background"** (verified) | Halftone dot grid. Dots under the cursor grow and brighten and leave a fading trail. A radial plus vertical mask keeps it to one corner, there is a slow time pulse, and each dot takes one colour, sampled at its centre. | R3F shader, dot grid | Good when masked. Busy when full-screen. |
| **Lusion** (Awwwards: verified awards; the cursor is "reactive") | A full WebGL scene with a reactive cursor | WebGL, physics | Spectacular for a studio, wrong for a product page |
| **basement.studio** (verified: Next.js, R3F, 3D site) | An immersive 3D scene mixed with web content | Three.js | Studio showpiece |
| **Oryzo** (our own teardown, `.impeccable/oryzo-study`) | A fixed WebGL canvas; scenes change per section | WebGL scene graph | Premium but very heavy (63 viewports) |
| **Teenage Engineering** (observation) | Flat light grey, product photos, no background motion | n/a | Premium. The product is the decoration. |
| **Framer marketplace** (verified: many listings) | Luminous grid, dot-grid reveal, ripple dots, fluid cursor, light rays | Assorted | This is where techniques turn into templates |

## 2. Techniques classified

| Technique | Cost | Premium or gimmicky | Notes |
|---|---|---|---|
| Static grid or grain (Vercel, Arc, Linear) | ~0 | Premium | It gives structure and texture, and it never competes with content |
| Cursor spotlight on a grid (what we have now, plus Framer "luminous grid") | Low (CSS mask) | Neutral, and turning generic | Everyone ships it. Indigo on a warm page also says "SaaS template". |
| Halftone dots reacting to the cursor (Joyco) | Low on canvas, medium on WebGL | Premium if masked and sparse | The colour must come from the brand's own light |
| Ripple on click or tap | Low | Premium if it is rare and means something; gimmicky if every click ripples loudly | Good for touch, where hover does not exist |
| Connection lines between nodes (particles.js "constellation") | Medium (O(n²) pairs) | **Gimmicky**: a 2014 cliché that reads as "blockchain/AI" | It is the obvious "connection" metaphor, which is exactly why to avoid it |
| Flow fields / particle drift | Medium | Pretty but restless. It always moves, so it pulls the eye from the text. | Fails "content first" |
| Noise mesh gradient (Stripe) | High (WebGL, constant frames) | Cliché now, and it drains battery | Fails "cheap on phones" |
| Scroll-tied gradients or parallax (Clerk) | Low | Fine. It can feel floaty. | Best used for one section, not the page background |
| Fluid sim or 3D scene (Lusion, basement, Oryzo) | High | Spectacular, a showpiece | Wrong for a calm product page and for phones |

Patterns in what reads as premium:
- The motion is caused by the reader and stops when they stop (Vercel's rule that direct interactions are not reduced).
- It is one colour of real light, not a gradient rainbow.
- It is masked or local rather than full-screen.
- It is rare and specific: one ring, not constant drift.
- The metaphor is the product's own.

Patterns in what reads as gimmicky:
- Constant ambient motion
- A cursor trail behind every move
- Constellation lines
- Effects that keep rendering while nothing changes

## 3. Recommendation: "Beacon", a desk lamp that answers with a signal

**The idea.** The dot grid stays as the page's quiet paper texture. The pointer becomes the desk lamp from the hero: the dots near it warm up in the lamp's amber, which carries the photoreal room's light down the page. When the hand rests, the field sends one **beacon**: a single indigo ring moves outward through the dots and fades. A click or tap sends one too. This is exactly what DeskLink does on the Wi-Fi: the desk sends discovery beacons and the phone answers. So the background tells the product story without a diagram. Amber is the warmth and indigo is the signal, and indigo stays rare (one ring per rest), which keeps the palette rule "indigo sparingly".

**Why it beats the current version.**
- Indigo under every pointer move overuses the accent and reads as template.
- Amber ties the page to the hero.
- The ring gives the interaction a meaning (signal) and a rhythm (rest, then beacon) instead of a flashlight.
- It costs less: the CSS grid is still the base, and the canvas draws only the lit dots and only while something changes.

### Visual spec
- **Base grid** (CSS, unchanged except alpha): 24 px pitch, dots centred at 12 px in each tile, radius 1 px fading to 1.6 px, colour `--fg` at **8 %** (day #1b1614, night #f3e9dc).
- **Lamp pool:** radius 200 CSS px with a soft round falloff `(1 - d²/R²)²`.
  - Lit dot colour: night `--amber` #e0a868, day `--amber-text` #9a5a1c. Plain amber on cream #f7f2eb is too pale.
  - Peak alpha 0.55, quantised into 8 steps. Lit dot radius 0.9 + 2·v px (about 2 px at the centre).
- **Beacon ring:** colour `--acc` (day #4b56d8, night #b7c0ff).
  - Speeds out at 300 px/s to a radius of 360 px (1.2 s).
  - Band half-width 30 px, peak alpha 0.5, fading linearly with radius.
  - At most 3 rings at once.
- **Where it shows:** inside `.dotbg` (fixed, z-index 0, behind content). It is off over `.hero`, which covers the grid. Cards and sections that paint their own background hide it naturally.

### Interaction spec
| Input | Behaviour |
|---|---|
| Pointer move (fine pointer) | The pool follows with exponential easing (τ 70 ms). It fades in over τ 180 ms and appears in place, without flying in from the corner. |
| Pointer rests 2.6 s | One beacon from the rest point. It does not repeat until the pointer moves again. |
| Click | One beacon from the click point. Keyboard activation (`detail === 0`) gives none. |
| Scroll | The pool dims to 40 % while the page moves and comes back 220 ms after scrolling stops. This keeps reading first. |
| Pointer leaves the window or enters the hero | The pool fades out, and the pending beacon is cancelled |
| Touch / no hover | Only the static CSS grid, plus one beacon per tap. No idle animation. |
| `prefers-reduced-motion: reduce` | Fine pointer: the pool follows the pointer directly with no easing and no rings, because direct manipulation is not reduced. Touch: no canvas at all. |
| Day/night toggle | Colours are re-read from the CSS vars at each fresh activation |

### Performance approach
- **Zero idle cost.** No loop runs unless the pool is easing or a ring is alive. A resting pointer costs nothing. Tested: 0 rAF calls during a 500 ms rest.
- **Canvas 2D** with devicePixelRatio capped at 2. The canvas is sized to the viewport.
- **It only touches dots inside one box around the active effects.** That is at most ~16×16 dots for the pool and ~31×31 at the ring's full reach, not the ~2,300 on a 1440×900 screen.
- **One `fill()` per colour and alpha step** (≤16 fills a frame through `Path2D`), not one per dot.
- **Hidden tab:** rAF stops by itself. `dt` is clamped to 64 ms so the loop does not jump when the tab comes back.
- **No WebGL anywhere**, so phones only ever draw ~70 frames per tap.

## 4. Implementation

### `website/src/beacon.ts` (102 lines; strict tsc clean; smoke-tested in headless Chromium)
```ts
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
```

### CSS: replace the `.dotbg` and `.dotbg::after` rules in `page.css`
```css
/* the background: a quiet field of dots (paper texture); beacon.ts lights the ones near the pointer in lamp amber and sends a rare indigo "beacon" ring */
.dotbg{position:fixed;inset:0;z-index:0;pointer-events:none;
  background-image:radial-gradient(circle,color-mix(in srgb,var(--fg) 8%,transparent) 1px,transparent 1.6px);background-size:24px 24px}
.dotbg canvas{position:absolute;inset:0;width:100%;height:100%}
```

### Wiring
- Delete the last block of `micro.ts` (the comment "the dot field lights up round the pointer" and the code under it). Then add `import "./beacon";` (story.ts already does `import "./micro"`, so it can go next to that, or at the top of micro.ts).
- `index.html` stays the same. The canvas is appended into the existing `<div class="dotbg" aria-hidden="true">`.
- `GAP`/`OFF` must match `background-size` (24 px) and the tile centre (12 px). The two are coupled only by these constants.

### Verified this session
- Strict `tsc` passes with the site's compiler options.
- Headless Chromium against a stub page:
  - The canvas mounts. The pool lights dots after a pointer move.
  - 0 animation frames while the pointer rests.
  - A beacon animates after the 2.6 s rest.
  - The canvas clears fully after the pointer leaves.
  - Day and night screenshots look right.
- Not checked:
  - The real page, including the stacking of its sections over `.dotbg`.
  - A real phone (tap rings, URL-bar resizes, which reallocate the canvas: cheap, one frame).

### Optional, not included
- A 2–3 % static grain layer (an SVG `feTurbulence` data URI) on `.dotbg` for paper tactility, as on Arc. Add it only if the flat cream still feels digital, and check text contrast afterwards.

## Sources
- Rauno Freiberg, Vercel homepage craft notes: https://rauno.me/craft/vercel
- Codrops, subtle shader dot background (Joyco): https://tympanus.net/codrops/2024/10/31/how-to-code-a-subtle-shader-background-effect-with-react-three-fiber/
- Stripe gradient reverse-engineering: https://www.bram.us/2021/10/13/how-to-create-the-stripe-website-gradient-effect ; battery note: https://greensock.com/forums/topic/24837-animating-gradients/
- Arc grain inspection: https://www.freecodecamp.org/news/grainy-css-backgrounds-using-svg-filters/
- Resend cube (Spline): https://blog.spline.design/how-resend-uses-spline-for-3d-design
- Clerk dot hover: https://21st.dev/aceternity/canvas-reveal-effect/default ; Clerk design notes: https://clerk.com/design.md
- Linear flip-dot loader: https://vgarmes.github.io/writing/flip-dot-matrix
- Lusion awards: https://awwwards.com/case-study-for-lusion-by-lusion-winner-of-site-of-the-month-may.html
- basement.studio 2025 site: https://deepwiki.com/basementstudio/website-2k25
- Raycast wallpaper/light: https://raycast.com/blog/making-a-raycast-wallpaper
- Framer luminous grid / dot reveal / ripple dots: https://www.framer.com/marketplace/components/luminous-grid/
- Canvas performance: https://developer.mozilla.org/en-US/docs/Web/API/Canvas_API/Tutorial/Optimizing_canvas ; https://web.dev/articles/canvas-performance
- Grain contrast caution: https://www.figma.com/resource-library/film-grain/
