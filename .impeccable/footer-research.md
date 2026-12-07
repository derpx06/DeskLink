# Footer: research, recommendation, drop-in code

Status: research and spec only. Nothing in `website/` was changed. The code below was rendered in headless Chromium at 1440 and 390 against the site's real fonts (Fraunces, Mona Sans, JetBrains Mono from `node_modules`): `footer-rest-1440.png` (the wordmark at rest, reduced motion) and `footer-390.png` sit next to this file.

## 1. Survey (17 sites fetched 2026-12-08; footers read from the served HTML)

| Site | What the footer does | Pattern worth taking |
|---|---|---|
| Cal.com | Mission line, help email, **System status**, language and theme selectors, huge link columns; the logo is drawn as a full-width CSS mask (`aspect-[101/22] w-full`) with `-mb-[7.5%]`, so the bottom is **cropped off** by the footer edge | Giant cropped wordmark, done with CSS only |
| Granola | Five link columns, "Made with ♥ in Shoreditch", then a full-width SVG wordmark (`viewBox 1498x316`, `w-full`) | Edge-to-edge wordmark as the last thing on the page; one warm human line |
| Zed | Faint grid/line SVGs behind (`opacity-8..20`), a big 824x258 mark at 30-40 % opacity, Sign Up/Sign In row, newsletter, Theme Builder | Wordmark as a texture, not a logo; very low contrast is fine when it is decoration |
| Linear | Small logo column, compact link grid, a **theme switcher** and a **status** section in the footer | Product-state in the footer (status, theme) |
| Resend | Postal address, a **live status pill** ("Status unknown" until the script runs), icon-only socials | A small live indicator with a dot |
| Warp | One-line positioning, link columns, socials, "SOC 2", **"Checking Status..."** pill, pixel icon | Same live-status pill |
| Vercel | Mega-footer (8+ columns), theme switcher, status | Shows the limit: past three columns it is a sitemap, not a footer |
| Supabase | Security badges, socials, newsletter **Subscribe**, mega columns | Closing trust line before the links |
| Cursor | Columns with ↗ on every external link, compliance badges, language menu | ↗ marks for off-site links |
| Clerk | Clean four-column grid, legal, © | Baseline: calm, nothing to learn |
| Dia (Browser Co.) | One illustration (svg) + small columns, "Designed and Built by The Browser Company of New York" | A crafted sign-off line |
| Family | Tiny: four short columns, © | Short is fine for a small product |
| Framer | Mega columns with "New" tags | Avoid for a one-product site |
| Oryzo | No footer content at all: "Scroll to continue" | The page can end on a moment, not a list |
| Raycast, Lovable, Rauno | Footers are client-rendered (not in the served HTML); Raycast ships `footer` / `footerLink` classes. From prior knowledge: Raycast ends on a dark band with a closing download CTA; Rauno's site is a minimal list with live-reactive details. Not measured. | Closing CTA band above the links |

Patterns, ranked by how often the strong ones use them:
1. **Giant wordmark at the very bottom, cropped by the footer edge** (Cal.com, Granola, Zed, and the wider 2025-26 trend). It must be edge to edge (about 90-100 % of the viewport) or it reads as a big logo, not a wordmark.
2. **A closing ask above the links** (Raycast, Supabase, Warp's one-liner): one sentence, one button.
3. **Three or four short link columns**, mono or small-caps headings, ↗ on external links.
4. **One live or alive detail**: status pill with a dot (Resend, Warp, Cal, Linear), theme or language switch, a clock.
5. **Colour**: dark surface after a light page, the brand colour only as a glow and in the wordmark.
6. **Motion**: little. Hover underlines, a pulsing dot; the wordmark is the only place anything big moves.
7. **Mobile**: columns become 2-up, the wordmark stays edge to edge and gets smaller with the viewport (vw units), base row stacks.

## 2. Recommendation for DeskLink: "the light rests where Desk meets Link"

One dark violet slab with rounded top corners closing the light page. A closing ask and three link columns, a base row with a tiny animated "desk ·---- phone" signal, and then `DeskLink` set edge to edge in Fraunces at 26.5vw, cropped by the footer's bottom edge. The wordmark is filled by a soft violet light, not a flat colour. At rest the brightest point sits on the seam between **Desk** and ***Link*** (the "kL"), which is the product in one picture. When the footer scrolls into view, the light runs once from the left of "Desk" to the right of "Link" and settles back on the seam. After that it follows the pointer, or a tap on touch.

Why this one: it uses the strongest pattern of the survey (a cropped giant wordmark) and makes it about linking two things. It costs one CSS gradient and two custom properties (no canvas, no WebGL, no per-frame work at rest). It also reuses the page's existing violet tokens and the italic `Desk<em>Link</em>` brand treatment.

### Structure (top to bottom)
1. `.fx-top`, a two-column grid (1.2fr / 1fr, aligned to the bottom). Left: the h2 ask, a lede, and the actions (button + text link). Right: the three link columns, right-aligned.
2. `.fx-base`: a hairline rule, then three items: the signal (`desk ●┄┄ phone · same Wi‑Fi, nothing in between`, mono), the version and licence line, and "Back to top ↑".
3. `.fx-word`: `Desk<em>Link</em>`, `aria-hidden`, cropped by the footer edge (`margin-bottom:-.11em` + `overflow:hidden`).

### Copy
- h2: "Your phone is right there." / *"Bring it to your desk."* (second line italic, light violet)
- Lede: "Pair them in about a minute. DeskLink is free, open source, and everything stays on your own Wi‑Fi."
- Actions: **Get DeskLink** (to `#get`) · "Read the code ↗" (GitHub)
- Columns: **Product**: Features, Privacy, Questions · **Download**: Linux, Android, All releases · **Project**: Source code, Report a problem, GPL‑3.0 licence (same targets as today; `data-t="android"` kept for `demos.ts`)
- Base: "desk ·---- phone · same Wi‑Fi, nothing in between" | "DeskLink 0.3 beta. Free and open source, made for Linux and Android." | "Back to top ↑"

### Sizes

| | 1440 | 390 |
|---|---|---|
| Footer padding | 128 top, 72 sides (`--pad`), 0 bottom | 72 top, 20 sides |
| h2 | 63 px Fraunces 560, opsz 96, lh 1.02 | 40 px, wraps to three lines |
| Lede | 18 px / 1.55, max 42ch | 16 px |
| Button | `.btn.big` 17 px | same |
| Column heads | 11 px mono caps, +.08em, `#c4b5fd` | same |
| Links | 15 px, gap 12 | same; columns 2-up, Project wraps under |
| Base row | 13 px, mono signal 12 px, 112 px above it | stacked, signal tail hidden |
| Wordmark | 26.5vw = 382 px, lh .8, -.045em tracking, opsz 144; about 1365 px wide; about 1/4 cropped | 103 px, about 355 px wide |
| Total height | about 875 px | about 960 px |

### Colours
- Surface `#1c1830` (`--footer`), two violet glows: `rgba(109,74,255,.30)` top right and `.34` bottom centre behind the wordmark. Top corners have a 24-40 px radius, as today.
- Text `#f7f5fc`; links at 84 %; muted text at 62 % (about 6:1 on the surface); headings and the italic line `#c4b5fd`.
- Button: `#f7f5fc` on `#1c1830` text, with a violet glow `0 16px 40px -14px rgba(109,74,255,.95)`.
- Wordmark fill: a radial gradient `#fff → #c4b5fd 30% → rgba(139,108,255,.6) 62% → rgba(196,181,253,.13)`, clipped to the text.

### The interaction
- **Pointer / touch:** `pointermove` and `pointerdown` on the footer set `--fx/--fy` (percentages of the wordmark box), rAF-throttled. `--fx/--fy` are registered with `@property`, so CSS eases them over .5 s with no JS animation loop. On `pointerleave` the light returns to the seam (50 %, 35 %). On touch, a tap lights that spot and a drag trails it until the browser takes the scroll.
- **First view:** an IntersectionObserver (at 50 % visible) adds `.lit` once, and a 1.9 s keyframe animation moves `--fx` from -25 % to 118 % and back to 50 % (a light crossing from Desk to Link). After that the observer disconnects.
- **`prefers-reduced-motion: reduce`:** no run, no easing, and the signal dot stays still. The light still sits on the seam and jumps to the pointer (direct manipulation, no autonomous motion).
- **Cost:** one listener, at most one style write per frame while the pointer moves, and nothing at rest. Without JS the footer still works and the light rests on the seam.

## 3. Drop-in code

### 3a. `index.html`: replace lines 247-259 (`<footer class="end" id="end"> ... </footer>`) with

```html
  <footer class="fx" id="end">
    <div class="fx-top">
      <div>
        <h2>Your phone is right there.<br><em>Bring it to your desk.</em></h2>
        <p class="fx-lede">Pair them in about a minute. DeskLink is free, open source, and everything stays on your own Wi‑Fi.</p>
        <div class="fx-acts">
          <a class="btn big" href="#get">Get DeskLink</a>
          <a href="https://github.com/derpx06/DeskLink" rel="noopener">Read the code ↗</a>
        </div>
      </div>
      <nav class="fx-cols" aria-label="Footer">
        <div><b>Product</b><a href="#features">Features</a><a href="#private">Privacy</a><a href="#faq">Questions</a></div>
        <div><b>Download</b><a href="#get">Linux</a><a href="#get" data-t="android">Android</a><a href="https://github.com/derpx06/DeskLink/releases" rel="noopener">All releases</a></div>
        <div><b>Project</b><a href="https://github.com/derpx06/DeskLink" rel="noopener">Source code</a><a href="https://github.com/derpx06/DeskLink/issues" rel="noopener">Report a problem</a><a href="https://github.com/derpx06/DeskLink/blob/master/COPYING" rel="noopener">GPL‑3.0 licence</a></div>
      </nav>
    </div>
    <div class="fx-base">
      <p class="fx-sig">desk <i aria-hidden="true"></i> phone <span>· same Wi‑Fi, nothing in between</span></p>
      <p>DeskLink 0.3 beta. Free and open source, made for Linux and Android.</p>
      <a href="#">Back to top ↑</a>
    </div>
    <p class="fx-word" aria-hidden="true">Desk<em>Link</em></p>
  </footer>
```

The class changes from `end` to `fx` on purpose: `page.css` has about a dozen stacked `.end` / `footer.end` overrides (lines 26, 192-208, 236-243, 313, 348, 380-381, 504, 620, 630, 636), several of them `!important`. A new class keeps all of them away from the new footer. Delete them when convenient. They become dead code; nothing else uses `.end`. `id="end"` is kept.

### 3b. `src/page.css`: append at the end

```css
/* ---------- footer (.impeccable/footer-research.md): closing ask, links, a signal line, and a giant cropped wordmark the pointer lights ---------- */
@property --fx{syntax:"<percentage>";inherits:false;initial-value:50%}
@property --fy{syntax:"<percentage>";inherits:false;initial-value:35%}
footer.fx{position:relative;z-index:5;overflow:hidden;isolation:isolate;color:#f7f5fc;padding:clamp(72px,9vw,128px) var(--pad) 0;
  border-radius:clamp(24px,3vw,40px) clamp(24px,3vw,40px) 0 0;
  background:radial-gradient(55% 45% at 88% 0%,rgba(109,74,255,.30),transparent 70%),radial-gradient(70% 40% at 50% 100%,rgba(109,74,255,.34),transparent 72%),#1c1830}
.fx-top,.fx-base{max-width:1296px;margin-inline:auto}
.fx-top{display:grid;grid-template-columns:minmax(0,1.2fr) minmax(0,1fr);gap:56px clamp(40px,6vw,120px);align-items:end}
.fx h2{margin:0;font:560 clamp(40px,4.4vw,68px)/1.02 "Fraunces Variable",serif;font-variation-settings:"opsz" 96;letter-spacing:-.025em;color:#f7f5fc;text-wrap:balance}
.fx h2 em{color:#c4b5fd}
.fx-lede{margin:20px 0 32px;max-width:42ch;font:400 clamp(16px,1.25vw,18px)/1.55 var(--sans);color:rgba(247,245,252,.72)}
.fx-acts{display:flex;flex-wrap:wrap;align-items:center;gap:14px 26px}
footer.fx .btn{background:#f7f5fc;color:#1c1830!important;box-shadow:0 0 0 1px rgba(196,181,253,.4),0 16px 40px -14px rgba(109,74,255,.95)}
footer.fx .btn:hover{background:#fff}
.fx-acts a:not(.btn){font-weight:550}
.fx-cols{display:grid;grid-template-columns:repeat(3,auto);justify-content:end;gap:32px clamp(32px,4.5vw,80px)}
.fx-cols div{display:flex;flex-direction:column;align-items:flex-start;gap:12px}
.fx-cols b{margin-bottom:4px;font:500 11px/1 var(--mono);letter-spacing:.08em;text-transform:uppercase;color:#c4b5fd}
.fx a:not(.btn){color:rgba(247,245,252,.84);font-size:15px;text-decoration:none;
  background:linear-gradient(currentColor,currentColor) 0 100%/0 1px no-repeat;transition:color .15s,background-size .3s var(--ez)}
.fx a:not(.btn):hover{color:#fff;background-size:100% 1px}
.fx :focus-visible{outline:2px solid #c4b5fd;outline-offset:3px;border-radius:3px}
.fx-base{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:14px 28px;margin-top:clamp(64px,8vw,112px);padding-top:20px;
  border-top:1px solid rgba(247,245,252,.12);font:400 13px/1.5 var(--sans);color:rgba(247,245,252,.62)}
.fx-base p{margin:0}
.fx-base a:not(.btn){font-size:13px}
.fx-sig{display:flex;align-items:center;gap:10px;font:500 12px/1 var(--mono)!important;color:rgba(247,245,252,.72)}
.fx-sig i{position:relative;width:64px;height:1px;background:repeating-linear-gradient(90deg,rgba(196,181,253,.55) 0 4px,transparent 4px 8px)}
.fx-sig i::after{content:"";position:absolute;left:0;top:-2.5px;width:6px;height:6px;border-radius:50%;background:#c4b5fd;box-shadow:0 0 10px #8b6cff}
.fx-word{display:block;margin:clamp(20px,3vw,40px) calc(var(--pad) * -1) -.11em;white-space:nowrap;text-align:center;user-select:none;-webkit-user-select:none;
  font:600 26.5vw/.8 "Fraunces Variable",serif;font-variation-settings:"opsz" 144;letter-spacing:-.045em;
  color:transparent;-webkit-background-clip:text;background-clip:text;
  background-image:radial-gradient(1.5em 1.1em at var(--fx) var(--fy),#fff,#c4b5fd 30%,rgba(139,108,255,.6) 62%,rgba(196,181,253,.13))}
.fx-word em{font-style:italic;padding-right:.04em}
@media (prefers-reduced-motion:no-preference){
  .fx-word{transition:--fx .5s var(--ez),--fy .5s var(--ez)}
  .fx-word.lit{animation:fxrun 1.9s var(--ez)}
  .fx-sig i::after{animation:fxping 2.4s ease-in-out infinite alternate}
}
@keyframes fxrun{from{--fx:-25%;--fy:45%}60%{--fx:118%;--fy:45%}}
@keyframes fxping{to{transform:translateX(58px)}}
@media (max-width:900px){
  .fx-top{grid-template-columns:1fr;align-items:start}
  .fx-cols{justify-content:start}
}
@media (max-width:560px){
  .fx-cols{grid-template-columns:1fr 1fr}
  .fx-base{flex-direction:column;align-items:flex-start}
  .fx-sig span{display:none}
}
```

`footer.fx .btn` beats `.btn` / `footer .btn` by specificity. Only `color` needs `!important` because the base `.btn` sets `color:#fff!important`. The `.btn::after` sweep from line 632 still applies and looks right on the light button.

### 3c. `src/footer.ts` (new, 24 lines), and add `import "./footer";` next to `initStory();` at the top of `src/hero.ts`

```ts
// footer: the giant wordmark is lit where the pointer is (a tap on touch); on first view a light runs once from "Desk" to "Link"
const word = document.querySelector<HTMLElement>(".fx-word");
const foot = word?.closest("footer");
if (word && foot) {
  let raf = 0;
  const set = (x: number, y: number) => { word.style.setProperty("--fx", `${x}%`); word.style.setProperty("--fy", `${y}%`); };
  const aim = (e: PointerEvent) => {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => {
      const r = word.getBoundingClientRect();
      set(Math.round(((e.clientX - r.left) / r.width) * 100), Math.round(((e.clientY - r.top) / r.height) * 100));
    });
  };
  foot.addEventListener("pointermove", aim, { passive: true });
  foot.addEventListener("pointerdown", aim, { passive: true });
  foot.addEventListener("pointerleave", () => { cancelAnimationFrame(raf); set(50, 35); });
  new IntersectionObserver(([en], io) => {
    if (!en.isIntersecting) return;
    io.disconnect();
    word.classList.add("lit");   // CSS runs it only without prefers-reduced-motion
    word.addEventListener("animationend", () => word.classList.remove("lit"), { once: true });
  }, { threshold: 0.5 }).observe(word);
}
export {};
```

## 4. Skipped on purpose
- Live clock, status pill, theme or language switch: DeskLink has no service to report and one language. The signal line is the honest "alive" detail.
- Newsletter, socials row, mega columns: nothing to subscribe to, and GitHub is the only channel.
- A canvas or WebGL wordmark: the gradient-clip version is a few lines and costs nothing at rest.
