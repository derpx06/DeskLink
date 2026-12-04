---
name: DeskLink website
description: One lit night desk where a laptop, tablet and phone stay on stage while real app screens change with the scroll.
colors:
  ink: "#07080b"
  ink-2: "#0d0f14"
  ink-3: "#151821"
  ink-4: "#1d2130"
  text: "#eef0f7"
  dim: "rgb(238 240 247 / 0.62)"
  faint: "rgb(238 240 247 / 0.42)"
  line: "rgb(255 255 255 / 0.08)"
  line-strong: "rgb(255 255 255 / 0.14)"
  accent: "#a9b4ff"
  accent-ink: "#12163a"
  link-blue: "#4f88ff"
  link-teal: "#30bca2"
  command-ground: "#05060a"
typography:
  display:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(3rem, 1.6rem + 6.4vw, 6rem)"
    fontWeight: 700
    lineHeight: 0.95
    letterSpacing: "-0.04em"
  headline:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(2rem, 1.3rem + 3vw, 3.6rem)"
    fontWeight: 640
    lineHeight: 1.04
    letterSpacing: "-0.025em"
  title:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(1.25rem, 1.1rem + 0.6vw, 1.6rem)"
    fontWeight: 640
    lineHeight: 1.15
    letterSpacing: "-0.015em"
  body:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "clamp(1rem, 0.94rem + 0.25vw, 1.125rem)"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "Mona Sans Variable, system-ui, sans-serif"
    fontSize: "0.85rem"
    fontWeight: 500
  command:
    fontFamily: "JetBrains Mono Variable, ui-monospace, monospace"
    fontSize: "0.9rem"
    fontWeight: 400
    lineHeight: 1.7
rounded:
  sm: "6px"
  md: "14px"
  lg: "22px"
  xl: "26px"
  pill: "999px"
spacing:
  gutter: "clamp(1.25rem, 4vw, 4rem)"
  chapter: "clamp(5rem, 12vh, 9rem)"
  gap: "1rem"
  gap-lg: "2.4rem"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    rounded: "{rounded.pill}"
    padding: "0 1.4rem"
    height: "3rem"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.text}"
    rounded: "{rounded.pill}"
    padding: "0 1.4rem"
    height: "3rem"
  button-small:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
    rounded: "{rounded.pill}"
    padding: "0 1.1rem"
    height: "2.4rem"
  distro-tab:
    backgroundColor: "{colors.ink-2}"
    textColor: "{colors.dim}"
    rounded: "{rounded.pill}"
    height: "2.75rem"
    padding: "0 1.15rem"
  distro-tab-selected:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.accent-ink}"
  install-panel:
    backgroundColor: "{colors.ink-2}"
    rounded: "{rounded.lg}"
    padding: "1.6rem"
  command-block:
    backgroundColor: "{colors.command-ground}"
    textColor: "#dfe3ff"
    rounded: "{rounded.md}"
    typography: "{typography.command}"
  get-card:
    backgroundColor: "{colors.ink-3}"
    rounded: "{rounded.xl}"
    padding: "2rem"
  traveller-chip:
    backgroundColor: "rgb(21 24 33 / 0.92)"
    textColor: "{colors.text}"
    rounded: "14px"
    padding: "0.55rem 0.85rem"
---

# Design System: DeskLink website

## Overview

**Creative North Star: "The Night Desk"**

A single dark stage that stays fixed while the page scrolls past it. A laptop, a tablet and a phone sit on that stage showing real app screenshots; each chapter of copy on the left swaps what the screens show. Nothing is illustrated: devices are CSS frames around shipped screenshots. The page is dark, low-chroma and quiet, so the one periwinkle accent and the blue-to-teal light thread are the only things that glow.

Density is low and typographic. Chapters are a heading, a few sentences and one idea each, left-weighted at about 36rem; the right 58vw belongs to the stage. Below the Linux chapter the stage releases the floor and the page becomes ordinary flat sections on solid ink. Voice on the page is plain and short, which the visual system matches: hairlines instead of boxes, pills instead of rectangles, no ornament.

The incumbent build rejects the category default of a hero over rows of feature cards: feature content is told as pinned beats, and the only card-like surfaces are the install panel and the two download cards.

**Key Characteristics:**
- Near-black ink with graphite planes; depth by tone and hairline, not by shadow stacks.
- One UI accent (periwinkle). The blue-to-teal gradient is reserved for light that travels between devices.
- Mona Sans at two widths (wide for display moments, normal for text); mono only for commands.
- Pill geometry for every action and tab; generous radii (14 to 26px) for panels.
- Motion is GSAP scroll-scrubbed stage choreography; a complete static page exists without it.

## Colors

A near-black ink field, graphite planes, white text at three strengths, one periwinkle accent, and a blue-teal pair that only appears as the light thread.

### Primary
- **Periwinkle Signal** (#a9b4ff, `--accent`): the only UI accent. Primary buttons, selected distro tab, focus ring, text selection, tick bullets, link underline on hover, the "beta" tag, copy-button done state. Its glow (`rgb(169 180 255 / 0.55)`) appears only under the primary button.
- **Signal Ink** (#12163a, `--accent-ink`): text on any periwinkle fill.

### Secondary
- **Link Blue** (#4f88ff) and **Link Teal** (#30bca2): the gradient of the light thread drawn on the stage canvas between devices, plus a 10% blue radial wash at the top right of the body. Never used for buttons, text or borders.

### Neutral
- **Night Ink** (#07080b, `--ink`): page ground, theme-color, scrollbar track.
- **Graphite 2 / 3 / 4** (#0d0f14, #151821, #1d2130): panels, tab fills, device bezels and screens, scrollbar thumb. Each step is one plane higher.
- **Command Black** (#05060a): the code well, darker than the page so commands read as recessed.
- **Paper White** (#eef0f7, `--text`): primary text. **Dim** (62% alpha) for body copy; **Faint** (42% alpha) for facts, notes, table headings.
- **Hairline** (8% white) and **Hairline Strong** (14% white): every divider and outlined control.

### Named Rules
**The One Signal Rule.** Periwinkle is the only interface accent. If a new element needs emphasis, use Paper White, weight or a hairline before reaching for color.
**The Travelling Light Rule.** Blue-to-teal exists only for things in transit between devices (the thread, the traveller chip). It never decorates a button, heading or border.

## Typography

**Display and Body Font:** Mona Sans Variable (with system-ui, sans-serif). Wide cut via `font-stretch`.
**Command Font:** JetBrains Mono Variable (with ui-monospace, monospace), commands and inline code only.

**Character:** A grotesque with a wide, assertive display cut over a plain text cut. The width axis does the work a second typeface would, so the page stays one family.

### Hierarchy
- **Display** (700, clamp 3rem to 6rem, 0.95, -0.04em): hero headline only. The second line switches to `font-stretch: 125%` at weight 780.
- **Headline** (640, clamp 2rem to 3.6rem, 1.04, -0.025em, stretch 112%, max 18ch): chapter titles. The second clause is wrapped in `.dim` so the sentence reads in two strengths. The Get heading steps up to clamp 2.6rem to 5rem at stretch 125%.
- **Title** (640, clamp 1.25rem to 1.6rem, 1.15): beat headings, card titles, the desktop table heading.
- **Body** (400, clamp 1rem to 1.125rem, 1.6, max 60ch): Dim colour; Paper White only for list lead words. Lede is clamp 1.06rem to 1.3rem at max 30ch.
- **Label** (500 to 640, 0.72 to 0.95rem): nav links, table headers, copy button, the beta tag (0.72rem, pill outline).
- **Command** (JetBrains Mono, 0.9rem, 1.7): install commands, comments in Faint.

### Named Rules
**The Two-Strength Headline Rule.** Every chapter headline is a Paper White clause followed by a Dim clause. No third colour.
**The Width Is The Emphasis Rule.** Emphasis in display type comes from `font-stretch`, not from italics or colour.

## Layout

A fixed stage on the right (58vw wide, full height below the 4rem bar) with chapters scrolling on the left in a column of `min(36rem, 42vw)`. Page gutter is `clamp(1.25rem, 4vw, 4rem)`. Chapters are spaced by `clamp(5rem, 12vh, 9rem)` top and bottom; beats are 64svh tall with inactive beats at 28% opacity. The hero is 100svh, copy vertically centered and left-weighted.

From the Linux chapter on, sections sit on solid ink above the stage (z-index 3, with a 40px ink fade at the seam), set in max-widths of 46 to 72rem with 2.4rem vertical gaps. Lists use `auto-fit` / `auto-fill` grids with minimum 17 to 22rem columns, divided by top hairlines rather than boxed.

At 900px and below the stage becomes a 46svh band pinned under the bar with a fade-out gradient, devices shrink (laptop 74vw, tablet 52vw, phone 22vw), and copy aligns to the bottom of each beat beneath it. Below 760px the nav links hide and the GitHub label collapses to an icon. Without script or with reduced motion the stage becomes a static 70svh block and beats are fully opaque with no minimum height.

Touch targets are at least 2.4rem (small button) and normally 2.75 to 3rem.

## Elevation & Depth

Depth is mostly tonal: ink, then three graphite planes, separated by 8% hairlines. Shadows exist only where an object is physically lifted off the stage or is the primary action, and are always large, soft, downward and dark.

### Shadow Vocabulary
- **Primary glow** (`0 10px 30px -10px rgb(169 180 255 / 0.55), inset 0 1px 0 rgb(255 255 255 / 0.35)`): primary button; grows to `0 16px 40px -12px ... 0.7` on hover.
- **Device lift** (`0 40px 70px -24px rgb(0 0 0 / 0.95)` for tablet and phone, `0 40px 80px -30px rgb(0 0 0 / 0.9)` for the laptop lid): seats the devices on the stage. Each also carries an inset 1px white hairline at 9 to 10%.
- **Traveller lift** (`0 20px 40px -18px rgb(0 0 0 / 0.9), 0 0 0 1px rgb(169 180 255 / 0.12)`): the chip that carries a file or clipboard between devices.
- **Bar glass** (`rgb(7 8 11 / 0.72)` with `backdrop-filter: blur(14px) saturate(1.2)`): the top bar once the page scrolls.

### Named Rules
**The Lifted-Only Rule.** Only devices, the traveller chip and the primary button cast a shadow. Panels, cards and tabs rely on tone and hairline.

## Shapes

Soft and rounded, with real-device proportions. Every action and tab is a full pill (999px). Containers use one of 14px (code well, QR tile), 22px (install panel) or 26px (download cards). Inline code and focus outlines use 6px. Device frames use viewport-relative radii (laptop 1.2vw, tablet 1.6vw, phone 2.2vw) so they scale with the stage; screens inside are inset with their own smaller radius. Lists and FAQ rows are separated by 1px top hairlines, not outlined boxes. Bullets are small periwinkle dots in a soft ring.

## Components

### Buttons
- **Shape:** pill (999px), 3rem tall, 0 1.4rem padding, weight 640.
- **Primary:** Periwinkle Signal fill, Signal Ink text, primary glow. Hover lifts 1px and deepens the glow; active settles back.
- **Ghost:** transparent, Paper White text, 1px inset Hairline Strong ring; hover turns the ring periwinkle. Used for the Android action beside the Linux one.
- **Small:** 2.4rem tall, 0.92rem, the top-bar Download.

### Distro tabs
Pill tabs, 2.75rem tall, Graphite 2 fill with hairline, Dim text. Selected is solid periwinkle with Signal Ink text at weight 620. Implemented as an ARIA tablist controlling the install panel.

### Install panel and command block
A 22px Graphite 2 panel holding explanatory Dim text and a Command Black well (14px) with a mono `pre` and a divided copy button (min 5.5rem; text turns periwinkle when copied). Comments inside commands are Faint.

### Navigation
Fixed 4rem bar, transparent over the hero and glass once scrolled. Brand is the icon plus "DeskLink" at stretch 112%, weight 680. Links are Dim, turn Paper White on hover, no underline. GitHub link and Download button sit at the right.

### Desktop support table
Plain table, no fills: hairline row dividers, Faint 0.85rem headers, row headers at weight 600, "Yes" in Paper White, "View only" in Faint.

### Download cards
26px, vertical gradient Graphite 3 to Graphite 2, hairline border, 2rem padding. The Android card holds a white 14px QR tile (hidden on touch devices where scanning it makes no sense).

### FAQ
Native `details` with hairline top rules, weight-600 summaries, and a CSS chevron that rotates 180 degrees on open (0.3s, expo-out).

### Device stage (signature)
Three CSS device frames (laptop with lid and base, tablet, phone) showing real WebP screenshots (`object-fit: cover`, top aligned, crossfaded 0.6s). A canvas layer draws the blue-to-teal light thread between them; a white pointer cursor and a Graphite chip ("traveller") animate across to show control and transfers. Device moves use `expo.out` over 1.1s with 40ms stagger; the pointer and traveller use `power1/2.inOut` over 1.5 to 2.4s.

## Do's and Don'ts

### Do:
- **Do** show product UI only as real screenshots inside the device frames.
- **Do** keep periwinkle (#a9b4ff) as the sole UI accent and put Signal Ink (#12163a) on every periwinkle fill.
- **Do** write chapter headlines as a Paper White clause plus a Dim clause.
- **Do** separate content with 8% white hairlines and pill or 14 to 26px rounded shapes.
- **Do** keep a complete static page for no-script and reduced motion, with the stage inline and beats fully visible.
- **Do** keep focus visible: 2px periwinkle outline, 3px offset.

### Don't:
- **Don't** return to a hero over rows of identical feature cards; new features become beats on the stage or hairline list rows.
- **Don't** use the blue-to-teal gradient on static UI; it is for light in transit only.
- **Don't** add shadows to panels, cards or tabs (see the Lifted-Only Rule).
- **Don't** set body text below Dim contrast on ink; Faint is for secondary notes only.
- **Don't** use mono outside commands and inline code.
- **Don't** draw illustrated stand-ins for app screens.
