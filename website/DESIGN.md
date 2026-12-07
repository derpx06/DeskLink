---
name: DeskLink website
description: A dark 3D room flies into the DeskLink screen, then the page turns to warm paper and shows the real app, one feature at a time.
colors:
  paper: "#fffaf4"
  ink: "#1b1614"
  sand: "#f5eadc"
  deep-indigo: "#1c2042"
  cream: "#fdecd6"
  warm-stone: "#6b6259"
  warm-stone-quiet: "#6f655b"
  hairline: "rgba(27,22,20,.12)"
  indigo: "#4b56d8"
  periwinkle: "#a9b4ff"
  periwinkle-light: "#b7c0ff"
  periwinkle-mist: "#c9cfff"
  card-white: "#ffffff"
typography:
  display:
    fontFamily: "Fraunces Variable, serif"
    fontSize: "clamp(56px, 8vw, 128px)"
    fontWeight: 600
    lineHeight: 1
    letterSpacing: "-0.03em"
  headline:
    fontFamily: "Fraunces Variable, serif"
    fontSize: "clamp(34px, 3vw + 12px, 64px)"
    fontWeight: 560
    lineHeight: 1.04
    letterSpacing: "-0.025em"
    fontVariation: "\"opsz\" 96"
  numeral:
    fontFamily: "Fraunces Variable, serif"
    fontSize: "clamp(34px, 4vw, 64px)"
    fontWeight: 500
    lineHeight: 1
    letterSpacing: "-0.03em"
  pitch:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(30px, 2.7vw, 54px)"
    fontWeight: 650
    lineHeight: 1.03
    letterSpacing: "-0.04em"
  title:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "21px"
    fontWeight: 650
    letterSpacing: "-0.02em"
  lead:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(18px, .4vw + 14px, 21px)"
    fontWeight: 400
    lineHeight: 1.5
  body:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "JetBrains Mono Variable, ui-monospace, monospace"
    fontSize: "13px"
    fontWeight: 500
    lineHeight: 1.4
  command:
    fontFamily: "JetBrains Mono Variable, ui-monospace, monospace"
    fontSize: "13.5px"
    fontWeight: 400
    lineHeight: 1.55
rounded:
  field: "10px"
  window: "14px"
  panel: "20px"
  step: "22px"
  card: "26px"
  slab: "clamp(24px, 3vw, 40px)"
  pill: "99px"
spacing:
  gutter: "clamp(20px, 5vw, 72px)"
  section: "clamp(96px, 13vh, 150px)"
  section-head: "clamp(36px, 6vh, 64px)"
  grid-gap: "16px"
  content-max: "1300px"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.card-white}"
    rounded: "{rounded.pill}"
    padding: ".62em 1.2em"
  button-primary-hover:
    backgroundColor: "#3b302a"
  button-on-dark:
    backgroundColor: "{colors.cream}"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: ".85em 1.6em"
  button-on-dark-hover:
    backgroundColor: "{colors.card-white}"
  github-pill:
    backgroundColor: "transparent"
    rounded: "{rounded.pill}"
    padding: ".42em .9em"
  step-card:
    backgroundColor: "rgba(255,255,255,.55)"
    rounded: "{rounded.step}"
    padding: "28px"
  feature-card:
    backgroundColor: "{colors.card-white}"
    rounded: "{rounded.card}"
    padding: "28px 28px 0"
  private-card:
    backgroundColor: "{colors.deep-indigo}"
    textColor: "{colors.cream}"
    rounded: "{rounded.slab}"
    padding: "clamp(64px, 10vh, 120px) clamp(24px, 6vw, 104px)"
  footer:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.cream}"
    rounded: "{rounded.slab}"
  window-crop:
    backgroundColor: "#1e1e20"
    rounded: "{rounded.window}"
  device-tab:
    backgroundColor: "transparent"
    textColor: "{colors.warm-stone}"
    rounded: "{rounded.pill}"
    padding: ".85em 1.3em"
  device-tab-selected:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
  command-line:
    backgroundColor: "#f5f5f7"
    textColor: "{colors.ink}"
    typography: "{typography.command}"
    rounded: "{rounded.field}"
    padding: "12px 12px 12px 16px"
  beta-tag:
    backgroundColor: "{colors.sand}"
    textColor: "{colors.warm-stone}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "5px 8px"
---

# Design System: DeskLink website

## Overview

**Creative North Star: "From the Workshop to the Page"**

The site opens in a dark, warm room: a rendered laptop on an engineering desk mat in front of a pegboard, with the DeskLink wordmark lit over it. Scrolling flies the camera into the laptop's screen until the real DeskLink window fills the view and a short tour explains it. Then the room hands over to the page: one warm paper surface on which the real app is shown, one feature per section, at the size it really has on a screen.

The page is calm, warm and typographic. Fraunces, the serif bundled in the DeskLink app itself, carries the wordmark, every section headline and the proof numbers; Mona Sans does all the reading; JetBrains Mono is kept for small facts and commands. Colour is two warm neutrals (ink and paper) and one cool family (indigo on paper, periwinkle on dark). Dark surfaces after the hero are contained objects sitting on the paper, never a change of page colour.

**Key Characteristics:**
- One page colour change only: ink in the hero, paper from the first section on, eased over 0.8s.
- Real screenshots only; desktop crops shown at their own pixel size (1x, with a 2x source), never scaled down.
- Fraunces for headlines and numbers, Mona Sans for words, mono for small facts.
- Pills for every action; generous rounded rectangles (14 to 26px) for windows and cards; viewport-scaled slabs (24 to 40px) for the dark Private card and footer.
- Motion is scroll-led: the scrubbed 3D flight in the hero, a short scroll-driven settle for pictures below it.

## Colors

Warm ink and paper with a cool indigo-periwinkle accent family, and a faint film grain over everything.

### Primary
- **Workshop Indigo** (`indigo`): the accent on paper. Focus rings, links inside the install panel, the italic "Link" of the wordmark once the bar turns solid, the clipboard field's focus border.
- **Periwinkle** (`periwinkle`): the accent on dark. Focus rings on ink, indigo and the hero; the clipboard preview's device label.
- **Periwinkle Light** (`periwinkle-light`): the italic "Link" in the hero title, the bar over the hero and the footer wordmark; the tour's numbered pins.
- **Periwinkle Mist** (`periwinkle-mist`): secondary links and icon strokes on dark ("Get the Android app", "Read the code", the Private card's code links, the hero's feature-chip icons, check marks).

### Secondary
- **Deep Indigo** (`deep-indigo`): the Private card's ground, lit from its top-right corner by a 32% periwinkle radial.

### Neutral
- **Workshop Ink** (`ink`): the hero room, the footer slab, primary buttons and the selected device tab on paper, all headline text on paper.
- **Warm Paper** (`paper`): the page from the first section to the footer; the solid bar is this at 82% with a 20px blur.
- **Cream** (`cream`): text on ink and indigo, and the button fill on dark grounds.
- **Sand** (`sand`): quiet fills on paper (the Beta tag, the hovered item in the phone menu).
- **Warm Stone** (`warm-stone`): secondary text on paper (sentences under headlines, card copy, the proof row's mono captions, FAQ answers).
- **Warm Stone Quiet** (`warm-stone-quiet`): the quietest text (the "Native packages for" caption, footer column heads, the `$` before commands).
- **Hairline** (`hairline`): every divider and card outline on paper. On dark it becomes cream at 10 to 20%.
- **Card White** (`card-white`): the Also-included cards and install panels, one step brighter than the paper.

### Named Rules
**The One Turn Rule.** The page background changes once, ink to paper, as the first section reaches three quarters of the screen height. Sections paint nothing themselves; anything dark below the hero is a contained, rounded object on the paper.
**The Two Blues Rule.** Indigo is the accent on paper; periwinkle and its lighter steps are the accent on dark. Never put periwinkle on paper or indigo on ink.
**The Glow, Not Fill Rule.** Periwinkle lights pictures from behind (a soft radial at 22 to 28% under every screenshot) rather than filling large areas.

## Typography

**Display Font:** Fraunces Variable (with serif), the app's own display serif, optical size 96 for headlines.
**Body Font:** Mona Sans Variable (with system-ui, sans-serif).
**Label/Mono Font:** JetBrains Mono Variable (with ui-monospace, monospace).

**Character:** A soft, high-contrast serif for what is said loudly, over a plain grotesque for what is read. Mono marks small facts as facts.

### Hierarchy
- **Display** (Fraunces 600, clamp 56 to 128px, 1): the footer wordmark, with an italic periwinkle "Link". The hero title is the same treatment scaled to the scene (7.2% of the frame width).
- **Headline** (Fraunces 560, clamp 34 to 64px, 1.04, -0.025em, opsz 96): every section h2. Two larger steps exist: Get and Questions at clamp 40 to 76px, Private at clamp 44 to 96px with line-height 1 and max 14ch.
- **Numeral** (Fraunces 500, clamp 34 to 64px, 1): the proof row's "0" and "GPL-3.0".
- **Pitch** (Mona Sans 650, clamp 30 to 54px, 1.03, -0.04em): the hero h1 over the room, cream with a soft text shadow.
- **Title** (Mona Sans 650, 20 to 24px, -0.02em): card titles, step titles, Private promise titles.
- **Lead** (Mona Sans 400, clamp 18 to 21px, 1.5, max 40ch): the sentence beside each feature headline.
- **Body** (Mona Sans 400, 16px, 1.5 to 1.6, max 42 to 60ch): card copy, FAQ answers, install notes.
- **Label** (JetBrains Mono 500, 13px, 1.4): proof captions, the packages caption, Private code links, the Beta tag (11px).
- **Command** (JetBrains Mono 400, 13.5px, 1.55): install commands.

### Named Rules
**The App's Serif Rule.** Fraunces appears where the app itself would use it: the wordmark, section headlines, big numbers. Never for sentences, buttons or labels.
**The Mono Is For Facts Rule.** Mono only carries small factual text: captions under numbers, code links, commands, device labels. Never headlines or body.

## Layout

A single column of full-width sections on one surface. The gutter is the `gutter` clamp; wide sections hold content to the `content-max` width (Private 1440px, Get and Questions 1200px). Sections breathe with the `section` clamp top and bottom; the proof row and Get open with more (up to 200px).

The order is fixed by role: proof row right under the hero (four numerals with hairline separators, then an OS logo row in greyscale that colours on hover); three numbered steps; three big feature rows (headline and lead side by side, the real crop centred under them); an Also-included grid of six columns where cards span 2, 4 or 6; the Private card; Get (two columns: tabs and distribution pills on the left, a sticky command panel on the right); Questions (two columns); the footer slab.

Breakpoints: at 980px grids collapse (proof to 2x2, steps and cards to one column, feature text stacks); at 900px Get and Questions stack and the sticky panel releases; at 820px the nav links give way to the phone menu and the phone beside a crop is hidden; on upright screens (aspect at most 1:1) the hero copy moves above and below the laptop.

## Elevation & Depth

Depth comes from photography and tone first: the hero is a rendered room with a vignette, a slow dappled leaf shadow and a fixed 6% film grain over the whole page. On paper, surfaces are flat with hairline outlines; only screenshots and floating menus cast shadows, and those shadows are warm, soft and downward.

### Shadow Vocabulary
- **Window** (`0 0 0 1px rgba(0,0,0,.08), 0 30px 70px -34px rgba(40,28,18,.4)`): every desktop screenshot window.
- **Device** (`inset 0 0 0 1px rgba(255,255,255,.16), inset 0 0 0 2px #000, 0 26px 50px -28px rgba(40,28,18,.5)`): the phone and tablet frames around phone screenshots.
- **Menu** (`0 0 0 1px hairline, 0 24px 60px -20px rgba(27,22,20,.45)`): the phone menu panel.
- **Bar** (`0 1px 0 hairline` with `saturate(180%) blur(20px)`): the solid top bar on paper.

### Named Rules
**The Flat Paper Rule.** Cards, steps and panels on paper are flat with a hairline; the only things that cast a shadow are screenshots and things that float over the page.

## Shapes

Rounded and soft throughout. Actions, tabs, chips and tags are full pills (99px). Containers step up with their size: fields and command lines 10px, windows 14px (`clamp(8px,.9vw,14px)` when a window is fluid), install panels 20px, steps 22px, feature cards 26px. The two dark slabs on paper, the Private card and the footer, use a viewport-scaled corner (24 to 40px; the footer rounds its top corners only). Phone and tablet frames use elliptical percentage corners so they keep real device proportions at any size. Lists and FAQ rows are separated by top hairlines, not boxes.

## Components

### Buttons
- **Shape:** pill (99px), weight 600.
- **Primary (on paper):** ink fill, white text, `.62em 1.2em`; hover warms to #3b302a. The big variant is 17px at `.85em 1.6em`.
- **On dark (hero, bar over the hero, Private card, footer):** cream fill, ink text; hover goes to white.
- **Text link beside a button:** periwinkle mist, weight 600, underline on hover only.

### GitHub pill and phone menu
The bar holds Features, Privacy, FAQ, a GitHub pill (outlined in the current text colour at 28%, with the GitHub mark) and Download. Below 820px they fold into a native `details` menu: a 42px round outlined button whose three lines turn into a cross, opening an 18px paper panel of 16px links that highlight in sand.

### Proof row
Four numerals in Fraunces over mono captions, divided by vertical hairlines, then "Native packages for" and a wrapping row of distribution logos with names.

### Steps
A real three-step sequence: 22px cards at 55% white with a hairline, each numbered by a 36px ink disc with a cream mono numeral.

### Feature row
Headline and lead side by side, aligned to their baseline, then one real crop of the app centred beneath at its own pixel size on a periwinkle glow. Where the feature crosses devices a phone frame stands beside the crop (`duo`), never over the words.

### Clipboard preview
A 14px white field with a mono label; what is typed appears in a dark 18px "phone" card labelled in periwinkle mono, which settles in with a 0.45s nudge. A line under it says nothing is sent.

### Also-included cards
26px white cards with a hairline in a six-column grid (span 2, 4 or 6). Title and copy at the top; the picture below is cut off by the card's bottom edge on its own periwinkle glow. Hover darkens the outline only.

### Private card
A deep indigo slab with a periwinkle corner light, a Fraunces headline in cream, four promises over cream hairlines, each ending in a mono periwinkle-mist link to the code that proves it; a cream "Star on GitHub" button closes it.

### Get it
A pill track holding two device tabs (selected is ink fill with paper text), then distribution pills (radio group, logo plus name, checked has an ink outline). The command panel is a 20px white card; each command is a 10px light line with a `$` prompt and an ink pill Copy button that turns green (#1f6a5a) for 1.5s once copied.

### Questions
Native `details` with hairline rules; a "+" that turns 45 degrees on open.

### Skip link
Paper pill-cornered (12px) link fixed off-screen, dropping to 16px from the top on focus.

### Hero flight (signature)
A scroll-pinned stage (265vh) whose camera flight is a rendered video scrubbed by scroll, with a gentle pointer tilt (`perspective(1400px)`); smooth scrolling by Lenis. Copy (pitch, feature chips with icons, three check-marked promises) fades as the flight starts; captions and two numbered notes on the finished desktop then step in with `--in` easing over 0.42s. A loader shows the desk and phone icon linking up with a percentage.

## Do's and Don'ts

### Do:
- **Do** keep one page colour change: ink for the hero, paper for everything after it (The One Turn Rule).
- **Do** show desktop screenshots at their own pixel size with a 2x source; scale only phone screenshots inside device frames.
- **Do** set every section headline in Fraunces 560 at optical size 96, and every sentence in Mona Sans.
- **Do** use indigo for accents on paper and periwinkle for accents on dark, with a 2px focus outline at 3px offset in the matching one.
- **Do** put a soft periwinkle radial behind every screenshot.
- **Do** link each privacy promise to the code that keeps it.

### Don't:
- **Don't** paint a full-bleed section band a different colour; dark content below the hero is a rounded slab on the paper.
- **Don't** shrink desktop crops to fit; crop tighter or use the mobile crop instead.
- **Don't** illustrate or mock up app screens; use the real captures.
- **Don't** show testimonials, user counts, star counts or benchmark numbers.
- **Don't** add shadows to cards, steps or panels on paper (The Flat Paper Rule).
- **Don't** use mono for headlines or body text.
