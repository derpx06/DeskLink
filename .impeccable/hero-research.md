# Hero (first viewport) research, critique and new spec

Status: research + spec only. Nothing in `website/` was changed.
Inputs: `hz-d.png` (1440x900) and `hz-p.png` (390x844) of the current hero, `website/index.html` (`.hero` ... `.hud`), `website/src/page.css`, `website/src/hero.ts`, the existing Oryzo teardown in `.impeccable/oryzo-study/NOTES.md`, and a reference study of 20+ live heroes (section 1).

## 1. Reference study

How the numbers were gathered: live HTML/CSS fetched and grepped for screen.studio, linear.app, raycast.com, diabrowser.com, framer.com and granola.ai, so their sizes are measured. Oryzo comes from the earlier full teardown (`oryzo-study/NOTES.md`, rendered at 1440x900 and 390x844). Values marked (est.) are inferred from markup. Not reachable: humane.com (offline), arc.net (now a shutdown notice), Intel Unison (discontinued), Pushbullet (needs JS).

### 1a. Software and scene heroes (measured)

| Site | Overlay elements | Where text sits vs product | H1 / sub at 1440 | What-it-is line | Features in hero? |
|---|---|---|---|---|---|
| Oryzo.ai | wordmark, tagline, 3-line body, glass credit card, video thumb, scroll cue (6) | huge wordmark top-left; body in the empty right third beside the object; card bottom-left; centre left to the object | wordmark ~123 px cap; body 28.5 px; tagline 18 px caps | "MADE FOR MUGS. BUILT FOR TABLES." + body | no |
| Screen Studio | icon, H1, sub, CTA + "email me a link" + requirement small print, product video (6) | centred stack **above** the product; nothing overlays the product | 72 / 21 px, sub max 780 px | "The screen recorder for Mac that handles the hard parts..." | no |
| Raycast | announcement link, H1, sub, primary CTA, 2 text links, small print (6) | centred **over** a dark 3D render, in a reserved band (370 px top padding) with text-shadow | 64 / 18 px, H1 max 540 px | "...all within an extendable launcher" | no |
| Dia | promo, H1, one CTA, small print (4) | centred near the top (top ~116 px); the scene's centre stays clear for its wordmark | ~39 px serif (small on purpose: the scene wordmark is the display), no sub | "More than a browser. A better workday." + "Available for macOS and Windows" | no |
| Linear | "New" pill, H1, sub, screenshot (4) | left-aligned H1; sub on the baseline at right; product below | 64 / ~17 px | "The product development system for teams and agents" | no |
| Framer | badge, H1, sub, CTA, side links, video (6) | left-aligned, video below | 54 px | "Framer is the pro website builder..." | no |
| Granola | pill, banner, H1, sub, CTA, platform line, 3 bullets, mock (9) | left column, mock beside | ~86 px serif / 20 px | "The AI notepad for back-to-back meetings" | 3 plain proof bullets that answer the main objection; no cards |
| MS Phone Link | H1, sub, 2 platform buttons, laptop+phone image (5) | centred above the image | (est.) | "Use Phone Link to connect your Windows PC to your Android or iPhone." | no |
| KDE Connect | name, vague sub, Download + Donate, image (5) | centred above | (est.) | "Enabling communication between all your devices." (names no devices) | deferred to rows below |
| GSConnect | extensions.gnome.org listing only | - | - | "a complete implementation of KDE Connect..." (assumes prior knowledge) | - |

### 1b. Hardware and product-scene heroes (CSS and DOM read; no rendered shots)

| Site | Elements (excl. nav) | Placement | Sizes at 1440 | What-it-is |
|---|---|---|---|---|
| Oryzo.ai | ~9, **no button** | centre left to the WebGL object; everything pinned to corners and edges of a 16-col grid | wordmark 7/16 cols (~44% width); body ~28 px; tagline ~18 px | category noun only in the corner card ("cork coaster") |
| Apple MacBook Pro (PROLED page) | eyebrow, headline, price, Buy (4-5) | **top/bottom split**: copy centred at top, price + Buy platter at bottom (`margin-top:auto`), product video in the middle band | eyebrow 32 px over headline 80 px/1.05 | eyebrow names the product; headline is the claim |
| Apple Vision Pro | logo-as-h1, tagline, 2 CTAs (4) | bottom band: logo + tagline left, CTAs right, over a 45% bottom gradient; face and headset stay clear | logo 378x62; tagline 28 px | name only; the category comes in the next section |
| Nothing Phone (4a) Pro | buy box, ~9 | 12x6 widget grid, one screen per section | n/a | feature claim as the headline |
| Teenage Engineering OP-1 field | 3 lines, no CTA | centred over the tall product photo (est.) | ~53 px (3.67vw), body ~1.84vw | name + one lowercase line |
| rabbit r1 | name, sub, price, buy, trust lines, awards (~6) | text in the top 5-10%, device fills below | name 9vw (max 200 px); sub 24 px | "a pocket AI device..." in the sub |
| B&O Beoplay H100 | tiny name, big line, bottom bar (scroll, price, Shop) (6) | left 5/12 columns over a left gradient; bottom bar 96-100 px; the model stays clear | name ~12-14 px caps over a 64 px line | "The ultimate noise cancelling headphones." |
| Rivian home / R2 | headline, sub, 1 CTA / fixed bottom bar with line + 2 pills + scroll | left 380 px column from col 3 over video; R2: bottom bar | 44-56 px / 16 px | R2: "A Rivian designed to inspire adventurers..." |

Additional rules from these:
- **The centre belongs to the object.** None of these heroes puts text over the product. Text goes to a top band, a bottom band, a side column or the corners.
- **Top/bottom split** (name or claim at the top, action platter at the bottom, product in between) is the standard answer when the product sits in the middle of the frame. Mobile keeps it: name, then line, then product, then a CTA bar pinned at the bottom.
- **Name vs claim: one is big, never both.** Either the name is giant (rabbit, Oryzo, the Vision Pro logo) or it is a small eyebrow over a big claim (MacBook Pro 32/80, B&O 12/64).
- **Legibility comes from gradients and text-shadow, not cards.** Oryzo's one corner card is the exception.
- **At most two CTAs, one filled. Specs and trust lines go into a bottom bar or the next section, never floating callouts.**
- **No arrow labels on the product** in any of these heroes. The spec's two scene tags (3.2) break this rule on purpose; see the note there.

### 1c. Composition rules drawn from the study

1. **Overlay count is 4-6 elements, nav excluded.** Granola (9) is the busiest, and it uses bullets rather than cards. No reference puts floating feature cards in the hero. Features go to the next section.
2. **Name and category are separate jobs.** Either the H1 defines the product ("X is the Y", "The AI notepad for...") or the H1 is short and the sub's first clause defines it ("The screen recorder for Mac..."). By the end of the sub, the newcomer has the category noun and the platforms.
3. **When the scene already carries a big wordmark, the H1 shrinks and moves away from it.** Dia uses a ~39 px headline over a scene with a big wordmark. Oryzo puts its explanation in a body size (28.5 px) beside the object. Neither sets a second display headline in the same face next to the wordmark.
4. **Text overlaid on a render lives in a reserved band.** Raycast's band is the top 370 px, Dia's is the top ~116-200 px, and Oryzo uses the empty third beside the object. The product's silhouette and the wordmark are never covered. Text-shadow or a local scrim, not a full-width darkening.
5. **One filled button, with the platform in its label.** Secondary actions are text links. Requirements or availability go in small print under the CTA, not in badges.
6. **"Free" folds into the copy or the CTA; no hero shows a price or a badge row.**
7. **Centre stack on the product's axis is the default for a symmetric product shot** (Screen Studio, Raycast, Dia, Phone Link). Left alignment is for long definitional headlines next to a screenshot.
8. **Sub is 0.25-0.33x the H1, 17-21 px, measure 380-780 px, `text-wrap: balance`.**
9. **Mobile keeps the copy and the platform line.** It scales the H1 to 36-48 px (sans) and stacks; it drops decoration, never the explanation.
10. **In this category, the clearest picture is the literal pair, a laptop with a phone beside it** (Phone Link). DeskLink's scene has the pair, but the phone is unlit and unlabelled. Competitors are vague (KDE Connect), assume knowledge (GSConnect) or are tied to Windows (Phone Link). A hero that names "Android phone" + "Linux computer" + "free and open source" in the first screen is clearer than every one of them.

## 2. Critique of the current hero

Measured on `hz-d.png` (1440x900). Scene landmarks: nav y 0-56; in-scene wordmark x 535-915, y 245-325 (about 26vw wide, ~70 px cap height); laptop screen x 515-925, y 322-570, keyboard deck to y ~640; the **phone** lies on the cutting mat at x 300-430, y 600-640; desk wood y 640-900. On a 12-column grid (72 px margins = `--pad` at 1440, 24 px gutters, 86 px columns) the wordmark and laptop sit exactly on **columns 5-8** (x 512-928). That centre axis is the scene's strongest structure and the flight dives straight down it.

What is wrong, in order of damage:

1. **Eleven things compete in one viewport.** Wordmark, headline, 3-line description, 2 CTAs, 4 feature cards, 3 corner labels, scroll pill, plus a 6-item nav. Every reference hero with a photographic/3D scene shows 3-5 overlay elements (section 1). The eye has no first stop after the wordmark: four equal-weight glass cards at mid-height pull it sideways before it reaches the headline.
2. **Two display headlines stacked on one axis.** The in-scene wordmark (Fraunces, ~80 px) and the h1 (Fraunces 560, ~44 px, `clamp(32px,2.9vw,58px)`) are the same face at two sizes 340 px apart, with the laptop between them. They read as two titles fighting, not as name + explanation. References always differentiate the name (logo/wordmark) from the explanatory line (different face, weight or a clearly subordinate size, typically 35-50% of the name).
3. **The text block is crammed under the laptop.** The h1 cap line starts ~10 px below the laptop's keyboard deck (y 648 vs 640); h1 + 3 description lines + CTA occupy y 645-855 in a 260 px strip. Nothing breathes; the block also covers the desk directly in front of the laptop that the flight then flies over.
4. **The phone, half of the product, is invisible.** It is a 130 px dark slab at x 300-430, y 600-640, sunk under the bottom scrim (`.hud::before`, 60% height, .86 black) and 10 px left of the headline's first letter. A newcomer sees "a laptop on a desk", so the scene alone says "desktop app"; only the copy says "phone". The scene is literally holding the answer to "what is this?" and the overlay hides it.
5. **Feature cards are at the wrong altitude.** Four 240 px frosted cards at y 308-565 (`top:35%` / `55%`, `left/right: 7vw`) sit on top of shelf props (pin jar, tablet stand, pencil cup, gamepad, cup) and were previously wired to them with leader lines that were then removed because "they pointed at shelf objects that mean nothing" (page.css comments, twice). Floating them without anchors makes them stickers. They also duplicate the description ("screen, terminals, clipboard and files") and the features section that follows (`.carry .fc` repeats the same card style with the same features). Body text in them is 12.5 px on a busy pegboard: unreadable at a glance.
6. **Corner labels are decoration posing as information.** "Linux + Android", "Free and open source", "Your Wi-Fi only" are the three most persuasive facts on the page, set in 12 px mono with hairlines and circles at the four corners, i.e. where nobody reads. Each also repeats the description. The fourth corner is the scroll pill, a different style (sans caps, pill, cream disc), so the "four corner marks" system is not even consistent.
7. **Headline copy says a mood, not a product.** "Your phone and desktop, finally one." names no platform, no verb, no category. The sentence that actually explains (the 3-line `.say`) is set at 18 px/.82 alpha, the weakest text on screen. The hierarchy is inverted: the vaguest line is the biggest.
8. **CTA pair is unbalanced and centred over the gap between two scene halves.** The primary pill is good; the secondary "Get the Android app" (periwinkle text link) is fine as a pattern but sits on a dark wood seam at y 830 next to a 52 px pill, and the scroll pill on the same baseline at the far right reads as a third button.
9. **Scrim fights the scene.** The 60%-height bottom gradient darkens the whole desk, the phone and the laptop deck, which flattens the photoreal lighting the scene was built for, to rescue legibility for a block that should not be that big.
10. **Phone (390x844) is broken, not just cluttered.** The text block is pinned to the top (`.pitch{inset: 76px 6vw ...}` in the `max-aspect-ratio:1/1` query): h1 y 75-140, description y 155-240 (4 lines), then the 52 px "Download for Linux" pill lands at y 262-315 **directly on top of the in-scene wordmark** (y 260-325), which shows through as a ghost behind the button, and "Get the Android app" sits on the laptop's top bar (y 330-345). Meanwhile y 630-844 (the empty desk, a quarter of the screen) holds nothing. The nav also shows brand + theme + a second Download pill, so the screen has two Download buttons 240 px apart.
11. **Inherited CSS layering.** The hero rules are restated 2-3 times (`.nt`, `.fn .nt::after`, `.pitch` centred override at line 333 over the left-aligned rule at 212, `.does`, `.sure`, `.what{display:none}` left in place). The next change should replace the block, not add a fourth override.

What works and must stay: the scene itself, the in-scene wordmark and its depth placement behind the lid, the single cream primary CTA style (`.hud .btn` lamp gradient), the centre axis, and the flight.

## 3. New hero spec

### 3.1 Principle
The scene already says "DeskLink" (wordmark) and "a Linux desktop" (laptop running GNOME). The overlay has exactly three jobs: **point at the phone**, **say in one sentence what happens between the two**, and **offer the download**. Everything else moves below the fold (it already exists there: the features section and `#get`).

One axis (columns 5-8, the wordmark/laptop axis), read top to bottom: **name (scene wordmark) -> the two devices (scene + two tags) -> what it does (h1 + one line) -> get it (CTA)**.

### 3.2 Element list (final)

| # | Element | Keep / new | Why it earns its place |
|---|---|---|---|
| 1 | Nav (logo, Features, Privacy, FAQ, theme, GitHub, Download) | keep as is | standard; the Download pill there is the persistent CTA after the hero |
| 2 | In-scene wordmark "DeskLink" | keep as is | the name; the largest thing, first read |
| 3 | Scene tag **"Your Android phone"** pinned to the phone | new | the phone is half the product and is invisible today |
| 4 | Scene tag **"Your Linux computer"** pinned to the laptop | new | makes the pair explicit; names both platforms in the scene itself |
| 5 | h1 (one line on desktop) | rewrite | what it does, plainly, naming both platforms |
| 6 | Sub line (one line, two at most) | rewrite, shorten | how (Wi-Fi), what moves, the two trust facts (free/open source, no account) |
| 7 | CTA row: primary "Download for Linux" + secondary "Get the Android app" | keep, restyle secondary | install both halves |
| 8 | Scroll cue | keep, demote | the flight is the show; one quiet hint |

**About the two tags (a deliberate exception).** No reference hero labels its product. They don't need to: the product is the obvious subject of the photo. Here the phone is a 130 px dark slab that newcomers miss, and the brief is "understand it from the hero alone". Two 12 px mono tags pinned to real objects are the smallest fix. They are not feature cards: they carry no features, they sit on the objects they name, and they leave first in the flight. If the owner rejects them, the fallback is to relight the phone in the render (a soft key light, screen on) and drop both tags. The h1 still names both devices.

**Delete:** `.fn` and all four `.nt.n1-n4` cards; all three `.orn` corner labels (`o-tl`, `o-tr`, `o-bl`) and their CSS; `.what`, `.does`, `.sure` rules (unused/hidden); the duplicate `.fn .nt::after/::before{display:none}` blocks and the earlier left-aligned `.pitch` rule (line ~212) once the new block lands. Net: 11 overlay elements -> 6 (tags, h1, sub, CTA pair, cue), nav unchanged.

### 3.3 Copy

- Tag 3: `Your Android phone`
- Tag 4: `Your Linux computer`
- h1: **"Use your Android phone from your Linux desktop."**
  Alternative if the owner wants the two-way idea stated: "Your Android phone and Linux desktop, working as one." (keep one; the first is plainer and has a verb.)
- Sub: **"Share screens, terminals, clipboard and files over your own Wi-Fi. Free, open source, no account."**
- Primary CTA: `Download for Linux` (download glyph, as now)
- Secondary CTA: `Get the Android app ->` (text link with arrow, not a second pill)
- Cue: `Scroll` (mono 11 px caps) with the existing nudging chevron, no pill

Why this copy: the reference heroes that explain a product to a newcomer in one viewport all put the category/platform nouns in the largest explanatory line and keep trust facts to a short tail, not to separate badges (section 1). "Free, open source, no account" replaces three corner labels and is read because it sits in the sentence people are already reading.

### 3.4 Desktop layout, 1440x900

Grid: 12 columns, margins 72 px (`--pad`), gutter 24 px, column 86 px. Column n starts at x = 72 + (n-1) x 110. Laptop and wordmark occupy columns 5-8 (x 512-928). Scale everything from 1440 with `vw` and clamp to 1280-1920 as noted.

| Element | Columns / x | y (top of box) | Size | Notes |
|---|---|---|---|---|
| Wordmark (scene) | 5-8 | 245-325 | as rendered | untouched |
| Tag "Your Linux computer" | starts col 9 (x ~952), label left-aligned | label centre y ~400; leader runs left 28 px to a 6 px dot at the lid's right edge (x ~925, y 400) | label: JetBrains Mono 500, 12 px, caps off, tracking .02em, cream .9; pill padding 6/11, bg rgba(28,20,14,.5) + blur 10 px, 1 px cream .18 border | sits on the pegboard gap between laptop and gamepad, clear of the gamepad (x 980-1090, y 320-410: put the label at y 430-456 if it touches) |
| Tag "Your Android phone" | label right edge at col 3 end (x ~378), right-aligned | label y ~548-572; a 1 px cream .5 leader drops 30 px from label to a 6 px dot on the phone screen (x ~365, y ~612) | same as above | dot is on the phone, label above it on the desk-back/pegboard base, clear of the pencil cup (x 60-120) |
| h1 | cols 3-10 centred (x 292-1148), one line | 686 (34 px below the keyboard deck at 640... leave >=40 px: cap top at 684) | Mona Sans 620, `clamp(28px, 2.35vw, 40px)` = 34 px at 1440, line-height 1.1, tracking -.02em, cream #fdecd6 | **sans, not Fraunces**: the scene wordmark owns the serif. 34 px = 0.43x the wordmark cap, i.e. clearly subordinate (Dia does the same: a ~39 px headline over a scene wordmark, rule 3). Max width 30ch. |
| Sub | cols 4-9 centred (x 402-1038), max 62ch | h1 bottom + 12 px (~734) | Mona Sans 400, `clamp(16px, 1.15vw, 18px)`, line-height 1.45, cream .78 | about 100 characters, so 2 lines at 636 px; centred, `text-wrap: balance` |
| CTA row | centred on col 6/7 boundary (x 720) | sub bottom + 24 px (~808 with a 2-line sub) | primary pill 48 px tall, 16 px label (current `.btn.big` minus ~4 px); gap 28 px; secondary link 16 px 600, periwinkle #c9cfff, arrow glyph | bottom of row at y ~852 leaves 48 px to the viewport edge; at 900 px height that is the minimum, so the whole block is anchored **bottom: 48px** and the h1 position is derived from it (not the other way round) |
| Scroll cue | col 12, right-aligned to x 1368 | baseline aligned with the CTA row centre (y ~832) | mono 11 px caps, cream .6, chevron 10 px, no pill, no border | reads as a hint, not a third button |

Vertical budget check at 900 px: block = h1 38 + 12 + sub 52 + 24 + CTA 48 = 174 px; bottom 48 -> top at y 678. Laptop deck ends y 640: 38 px clear. At 1440x800 (short laptops) the block would hit the deck: below `max-height: 820px` drop the sub to one line by cutting it to "Screens, terminals, clipboard and files, over your own Wi-Fi." and reduce the h1 to 30 px; below 720 px tall hide the sub.

Scrim: replace the full-width 60% `.hud::before` gradient with a soft ellipse behind the text only: `radial-gradient(60% 100% at 50% 100%, rgba(16,10,6,.82), rgba(16,10,6,0) 70%)` over the bottom 300 px, so the phone (x 300-430, y 600-640) and the laptop deck keep their light. Text-shadow on h1/sub: `0 1px 16px rgba(0,0,0,.5)`.

Wide screens (>= 1920 or the `ultra` crop): same rules; h1 caps at 40 px, sub at 18 px; tags re-anchored from the ultra image's measured coordinates (see 3.7).

### 3.5 Phone layout, 390x844 (and upright screens, `max-aspect-ratio: 1/1`)

Scene landmarks (phone crop): nav y 0-56; wordmark y ~260-325; laptop screen y 325-550, keyboard to ~620; empty dark desk y 630-844. The phone on the desk is **not in frame** in the phone crop.

Split the overlay around the scene instead of stacking it on top of the wordmark:

| Element | x | y | Size | Notes |
|---|---|---|---|---|
| h1 | 24 px margins, centred | top 84 px (28 px under the nav) | Mona Sans 620, `clamp(26px, 7.2vw, 34px)` = 28 px, line-height 1.1, 2 lines max | **above the wordmark**; its bottom must stay >= 20 px above the wordmark's top. Smaller than the usual 36-48 px mobile H1 (rule 9) on purpose: the scene wordmark is the display type, and the band above it is only ~190 px tall. Derive the limit from `TITLE_TOP`/lid data in hero.ts rather than hard-coding 260. |
| Sub | 24 px margins, centred, max 34ch | h1 bottom + 10 px | 15 px / 1.45, cream .78, max 3 lines | uses the short form if it would cross the limit: "Screens, terminals, clipboard and files, over your Wi-Fi. Free and open source." |
| Tags | hidden | | | the phone is out of frame; the h1 already names both devices |
| CTA stack | centred | anchored bottom: max(28px, safe-area + 16px) | primary pill full-width minus 48 px (342 px), 52 px tall; secondary link 15 px below it, 10 px gap | sits on the empty desk (y ~720-816), never over the laptop |
| Scroll cue | hidden | | | the CTA stack occupies the bottom; the flight starts on the first swipe anyway |
| Nav | logo + menu only on the hero | | | hide the nav Download pill while the hero CTA is visible (toggle with the existing `.hud.off` state) so there is one Download button per screen |

Scrims on phone: top gradient 0-260 px (.8 -> 0) behind h1/sub, bottom gradient 640-844 px (0 -> .85) behind the CTAs; the middle (wordmark + laptop) stays clean.

Tablets upright (600-1000 px wide, `max-aspect-ratio:1/1`): same split; h1 one line where it fits (max 34 px); sub kept (remove the current rule at page.css:284 that hides it).

### 3.6 Z-order (back to front)

1. Scene image / `#gl` canvas with the in-scene wordmark (wordmark between wall and lid, as now)
2. Tags 3-4: **inside `.frame`**, positioned in frame percentages, moved by the same depth shift as the laptop (`shift(LAPTOP_D)`) so they stay glued to the objects through pointer parallax and the zoom
3. `.vig` and `#dapple` (light), unchanged
4. `.hud` scrim (the new ellipse / phone gradients)
5. `.pitch` (h1, sub, CTA) and the cue
6. Nav

### 3.7 Anchoring the tags
Tag positions are object positions in the picture, not viewport positions, and each picture crop (`hero/`, `tablet/`, `tabletl/`, `ultra/`, `phone/`) frames the desk differently. Store per-crop anchor points next to `lid.json` (e.g. `anchors.json`: `{ "phone": [x, y], "laptop": [x, y] }` as fractions of the image) measured from each render; place the dot at the anchor and the label offset from it. Hide a tag when its anchor falls outside the visible frame or within 24 px of an overlay box.

### 3.8 Entrance and the scroll flight

Entrance (after the loader; `age` in seconds from `born`, as hero.ts already uses for `--u`):
- 0.25-0.9 s: wordmark (existing `titleAlpha`)
- 0.5 s: h1 fades in and rises 8 px (0.6 s, `--ez`)
- 0.6 s: sub, same motion
- 0.7 s: CTA row
- 0.95 s: tag dots pop (scale 0 -> 1, 0.25 s), labels 0.1 s after each, phone tag first, then laptop tag
- 1.6 s: scroll cue

Flight (progress `p`, as in hero.ts):
- p 0-0.02: scroll cue gone (it has done its job)
- p 0-0.04: tags fade out (they are pinned to objects that start to grow; they must not ride the zoom)
- p 0-0.07: wordmark fades (existing)
- p 0-0.10: h1 and sub fade, drift up 16 px and blur 0 -> 6 px (Oryzo's exit: blur-through, not a slide)
- p 0.02-0.12: CTA row fades last (the download stays reachable longest), then `.hud.off` disables pointer events, as now
- Reduced motion: no drift or blur, plain opacity on the same ranges.

### 3.9 Acceptance checks (to run after implementing)
- 1440x900, 1280x800, 1920x1080, 2560x1080 (ultra), 1024x1366 (tablet upright), 390x844, 360x740: no overlay box intersects the wordmark box or the laptop screen box; the h1 is fully above the wordmark on upright screens; CTA row bottom >= 40 px from the viewport edge.
- One Download button visible per screen on phones.
- A first-time viewer test: show the 1440 screenshot for 5 seconds, ask "what does it do and what do you need?" The answer should contain "Android phone", "Linux", and one feature.
