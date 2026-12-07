# DeskLink site colour research (2026-12-08)

Scope: everything below the hero (the hero stays as is). Nothing in `website/` was changed.

## 1. How strong product sites handle colour

Method: I downloaded each homepage and the stylesheets it links (2026-12-08), then pulled the most frequent hex values and the colour custom properties. Hex values are what the sites serve. How they are used comes from token names and common design knowledge, not from screenshots, so treat the "approach" column as informed reading, not measurement. I did not fetch Humane or Rewind: neither site still presents the product it was known for.

| Site | Page / surface / text (served values) | Accent | Approach worth copying |
|---|---|---|---|
| Tailscale | warm-grey ramp `#faf9f8` `#f7f5f4` `#eeebea` · `#706e6d` `#444342` · `#2e2d2d` `#232222` `#1f1e1e` | blue `#3f5db3` | Neutrals are warm but nearly grey (saturation about 5%), so a cool blue accent sits on them without a clash. Cards are a lighter step of the **same** tint, not pure white. |
| Oryzo.ai | cream `#ffedd6` on warm black `#100904`, browns `#382416` `#6c5f51` | orange `#e07010` / `#dc5000`, olive `#4b5c3d` | Photo-warm site: background, text and accent all share one temperature, and the cream is used *on* dark, not as a large page fill. |
| Granola | `#fcfcf8`, `#f1efe7`, ink `#171717` / `#0e0f0c`, greys `#72726e` `#484844` | lime `#d1e043`, pink `#ff91e0` (small) | Off-white with a hint of warmth, a near-black ink, and the accent kept small. |
| Dia | `#fbfaf6` page, `#ffffff` raised, ink `#1b1b1b` / `#171717` | multi-colour, used in illustrations | The page is a barely warm off-white and white is only one step up, so cards don't read as stickers. |
| Arc | off-white `#fffcec`, `#0b0b0b`, greys `#f4f4f4` `#d2d2d2` | brand blues `#3139fb` `#2404aa` `#000354`, red `#fb3a4d` | Warm paper plus a strong blue, held together by keeping the neutrals warm and putting the blue on marks and type, not on large fills. |
| Linear | `#08090a` page, text `#e2e4e7`, muted `#9c9da1` `#62666d`, surfaces `#191d20` `#2e2e32` | periwinkle `#8fa4ff` | Dark screenshots on a dark page in **one** cool temperature. A 1px light hairline separates each screenshot from the page. |
| Raycast | ramp `#07080a` `#0c0d0f` `#111214` `#1b1c1e` `#2f3031`, text `#e6e6e6` / `#9c9c9d` | red `#ff6363` | Near-black ramp with 4 to 5 surface steps. Coloured light comes only from the accent glow. |
| Screen Studio | `#000` / `#111112` / `#1d1d1f`, Apple greys `#f5f5f7` `#86868b` `#6e6e73` | violet `#4d2ff5`, light `#9d8bff` | Dark product, dark page, one violet with a lighter on-dark version (the same pairing as `#4b56d8` / `#b7c0ff`). |
| Framer | `#000` `#141414` `#1f1f1f` `#242424`, `#f3f3f3` | blue `#0099ff` | Neutral black ramp with one saturated accent. |
| Vercel | `#ffffff` `#fafafa` `#eaeaea`, `#0a0a0a`, `#8f8f8f` | blue `#0070f3` | Pure neutral greys. Dark screenshots on white get a hairline and a soft neutral shadow, with no coloured halo. |
| Things | `#ffffff`, dark sections `#212224` | blue `#2576eb` / `#4f91fb`, yellow `#fcf9cf` | Switches to a dark section where dark screenshots appear, rather than floating them on white. |
| Teenage Engineering | `#0f0e12` `#272727` `#e5e5e5` `#f5f5f5` | red `#ed2024` | Strict greyscale with one signal colour. |
| Rabbit | `#000`, warm grey `#ebe8e2`, cool greys `#d5d8dc` | orange `#ff5c00` | Black and orange, one temperature. |
| Nothing | greys `#f4f4f4` `#b1b3b3` `#2f3234` (most colour is in images; low confidence) | none in CSS | Monochrome page that lets the product photography carry the colour. |

Patterns that recur:
1. **All the neutrals share one temperature** (Tailscale and Oryzo warm, Linear and Raycast cool). No site mixes warm paper with cool Apple greys.
2. **One brand accent, kept small.** An accent of the opposite temperature works when it covers under about 10% of the area and the neutrals are low in saturation (Tailscale, Arc).
3. **Cards are one lighter step of the page tint**, never pure `#fff` on a tinted page (Tailscale, Dia). The alternative is a white page with grey cards (Vercel).
4. **Dark screenshots on light pages** get a hairline and a soft shadow, or a dark section around them (Things). None of these sites puts a coloured glow behind them.
5. **Only one near-black per page.** Footer, dark cards and text ink are the same black, or steps on one ramp.

## 2. What is wrong with the current combination

Current hues (from `src/page.css`): warm cream and ink (hue about 30°); indigo, periwinkle and the deep card (`#4b56d8`, `#b7c0ff`, `#a9b4ff`, `#c9cfff`, `#3a43b8`, `#1c2042`, glows `rgba(124,138,255,…)`, hue about 233°); cool Apple greys (`#f5f5f7`, `#c7c7cc`, `rgba(28,31,34,…)`, `#353a3f`); app greys `#1e1e20` (hue 240°); green `#5fd39a` / `#a9e8c4`; teal `#1f6a5a`; blue `#3a76f0`. That is **six or seven families, with five shades of periwinkle and four different blacks**.

- **Temperature clash at large areas.** The cream paper (`#fffaf4`, hue 33°, fully saturated at L 98%) and the indigo "Private" card (`#1c2042`, hue 234°) are near-complements, and the card is a full-bleed block. A complementary accent is fine at small sizes, but at this size it reads as a second site. The periwinkle glows (`rgba(124,138,255,.22–.32)`) laid over cream mix towards a dull lavender-grey, which is what complementary colours do when they are blended.
- **Three different near-blacks.** The ink is `#1b1614` (warm brown), the app windows are `#1e1e20` (cool), and the deep card is `#1c2042` (blue). All three sit at about 9 to 18% lightness, so the eye compares them directly and sees three "blacks" that don't match (the deep card against the ink is only 1.14:1).
- **White cards on cream.** `#ffffff` on `#fffaf4` is 1.04:1. That is too little difference in lightness to read as elevation, and enough difference in hue for the white to look blue-grey next to the cream: the cards look pasted on. `#f5f5f7`, used for the command lines, is a cool grey sitting inside a warm card.
- **Saturation.** The paper is a fully saturated cream (S 100% at L 98%), the accent is fairly saturated (S 64%), and the text greys are barely saturated. The cream tints every white around it, so anything neutral looks off by comparison.
- **The hero bridge breaks.** The hero is walnut, amber and cream with one periwinkle word. Below it, the page drops the amber completely and promotes the periwinkle from one word to big surfaces. The page's dominant colour therefore jumps from warm to cool at the first dark element after the hero.
- **The screenshots themselves are fine** (16:1 against the paper). The problem is the periwinkle halo behind them, which lets the cool app colour bleed onto the page. A warm shadow and a hairline would hold them instead.

## 3. Proposed palette

Principle: **one warm neutral ramp (walnut to cream) carries every surface and all text. Indigo is the only accent, and it appears only as type, links, focus rings and marks, never as a large fill. Amber, taken from the hero's lamp and wood, is the only coloured light: the glows behind screenshots and inside the dark card.** Green appears only as status. The screenshots keep their own `#1e1e20` and sit on a hairline and a warm shadow, with no halo.

Hues (5): warm neutral (about 30°), amber (32°), indigo (235°), status green (155°), and a reserved error red. The red is not used today and is listed only so it is not invented later.

### Day

| Token | Value | Role and tie-in |
|---|---|---|
| `--bg` | `#f7f2eb` | Page. Warm stone, less saturated than `#fffaf4` (S 43% vs 100%): it reads as the pegboard and cream in daylight, not as yellowed paper. |
| `--bg-alt` | `#efe7dc` | Alternate band (was `--sand`). |
| `--surface` | `#fffcf8` | Cards. One lighter step of the same tint, so they lift without looking blue. |
| `--raised` | `#ffffff` | Menus, inputs and the QR well only: small areas, where pure white is fine. |
| `--well` | `#f1ebe3` | Command-line wells, replacing the cool `#f5f5f7`. |
| `--fg` | `#1b1614` | Ink, the same as the hero. |
| `--fg2` | `#5c534a` | Secondary text. |
| `--fg3` | `#6e6358` | Tertiary text and labels. |
| `--line` | `rgba(27,22,20,.12)` (`#ddd8d1` solid) | Hairline. |
| `--acc` | `#4b56d8` | Accent: links, focus, active dot, the "Link" italic. Matches the app screenshots. |
| `--acc-text` | `#3d47c2` | Accent for body-size link text (more contrast). |
| `--acc-on-dark` | `#b7c0ff` | The hero wordmark's periwinkle. This one value replaces `#a9b4ff` and `#c9cfff`. |
| `--amber` | `#e0a868` | Coloured light: glows, the Private card's lamp, the progress bar's warm end. Never used as text on light. |
| `--amber-text` | `#9a5a1c` | Amber when it has to be text on light (optional, e.g. a small label). |
| `--ok` | `#1f7a55` on light, `#5fd39a` on dark | Status only (copied, connected). |
| `--private` | `#2a201a` | The Private card: walnut, a lighter step of the ink. Replaces the indigo `#1c2042`. Glow `radial-gradient(… rgba(224,168,104,.22), transparent)` from the top right, like the hero's low sun. |
| `--private-fg` / `--private-fg2` | `#fdecd6` / `rgba(253,236,214,.74)` (= `#c6b7a5`) | Text on the Private card. |
| `--footer` | `#1b1614` | Footer: the hero's ink, which closes the page with the same room colour it opened with. |
| `--footer-fg2` | `rgba(253,236,214,.64)` (= `#ac9f90`) | Footer muted text. Raised from .62 for margin. |
| `--glass` | `rgba(255,252,248,.82)` + `blur(16px) saturate(1.2)` | Floating notes over light areas. |
| `--glass-line` | `rgba(27,22,20,.10)` | Note border. |
| `--shot-shadow` | `0 0 0 1px rgba(27,22,20,.10), 0 30px 70px -34px rgba(60,38,20,.45)` | Screenshots: a hairline plus a warm shadow, replacing the periwinkle halo. |
| `--glow` | `radial-gradient(50% 50% at 50% 55%, rgba(224,168,104,.20), transparent 70%)` | Optional warm halo behind the screens (lamp light, not app light). |

### Night

| Token | Value | Role and tie-in |
|---|---|---|
| `--bg` | `#15110e` | Page: the hero room after dark (kept). |
| `--bg-alt` | `#1b1612` | Alternate band. |
| `--surface` | `#201a16` | Cards. |
| `--raised` | `#2a231e` | Menus, inputs, the active pill. |
| `--well` | `#120e0c` | Command wells (kept). |
| `--fg` | `#f3e9dc` | Cream text. |
| `--fg2` | `#bcae9f` | Secondary text. |
| `--fg3` | `#a39585` | Tertiary text. |
| `--line` | `rgba(253,236,214,.12)` (`#312b26` solid) | Hairline. |
| `--acc` / `--acc-text` | `#b7c0ff` | Accent text and links (the wordmark's periwinkle). |
| `--acc-fill` | `#4b56d8` | Accent as a fill (dots, progress), matching the app. |
| `--amber` | `#e0a868` | Glows. It also passes as text (8.9:1) if needed. |
| `--ok` | `#5fd39a` | Status. |
| `--private` | `#2a201a` + ring `0 0 0 1px rgba(253,236,214,.10)` | The same walnut as in day; the ring separates it from the page. |
| `--footer` | `#0f0c0a` | One step below the page, so the page still ends. |
| `--footer-fg2` | `rgba(253,236,214,.64)` | Footer muted text. |
| `--glass` | `rgba(32,26,22,.86)` + blur | Floating notes. Use .86 rather than .82: at .82 over pure white, `--fg2` is only 4.5:1. |
| `--glass-line` | `rgba(253,236,214,.12)` | Note border. |
| `--shot-shadow` | `0 0 0 1px rgba(253,236,214,.10), 0 40px 90px -40px rgba(0,0,0,.8)` | `#1e1e20` screenshots against `#15110e` are only 1.13:1, so the cream hairline is what outlines them (Linear's method). |

### WCAG contrast (computed with the WCAG 2.x relative-luminance formula)

Day
| Text | Background | Ratio |
|---|---|---|
| fg `#1b1614` | bg `#f7f2eb` | 16.10 |
| fg | surface `#fffcf8` | 17.53 |
| fg2 `#5c534a` | bg / surface / bg-alt `#efe7dc` | 6.76 / 7.36 / 6.14 |
| fg3 `#6e6358` | bg / surface / bg-alt | 5.25 / 5.72 / 4.77 |
| acc `#4b56d8` | bg / surface | 5.21 / 5.67 |
| acc-text `#3d47c2` | bg / surface | 6.55 / 7.13 |
| white | acc `#4b56d8` (accent button) | 5.80 |
| amber-text `#9a5a1c` | bg / surface | 4.89 / 5.33 |
| ok `#1f7a55` | bg / surface | 4.75 / 5.17 |
| cream `#fdecd6` | private `#2a201a` | 13.75 |
| private-fg2 (`#c6b7a5`) | private | 8.12 |
| acc-on-dark `#b7c0ff` | private | 9.09 |
| amber `#e0a868` | private | 7.55 |
| cream | footer `#1b1614` | 15.49 |
| footer-fg2 (`#ac9f90`) | footer | 6.93 |
| acc-on-dark | footer | 10.24 |
| ink | cream button `#fdecd6` | 15.49 |
| fg / fg2 | glass over the worst case (pure black behind) | 11.52 / 4.84 |

Night
| Text | Background | Ratio |
|---|---|---|
| fg `#f3e9dc` | bg `#15110e` / surface `#201a16` / raised `#2a231e` | 15.65 / 14.34 / 12.89 |
| fg2 `#bcae9f` | bg / surface / raised | 8.67 / 7.94 / 7.14 |
| fg3 `#a39585` | bg / surface / raised | 6.43 / 5.89 / 5.30 |
| acc `#b7c0ff` | bg / surface / raised | 10.73 / 9.83 / 8.84 |
| amber `#e0a868` | bg / surface | 8.91 / 8.17 |
| ok `#5fd39a` | private / surface | 8.54 / about 9 |
| fg | footer `#0f0c0a` | 16.24 |
| fg3 / footer-fg2 | footer | 6.68 / 7.53 |
| fg | glass over the page | 14.62 |

For comparison, the current values: `#6b6259` on `#fffaf4` is 5.75, `#4b56d8` on `#fffaf4` is 5.59, and white cards against the paper are 1.04.

### Paste-ready CSS

```css
:root{
  --bg:#f7f2eb;--bg-alt:#efe7dc;--surface:#fffcf8;--raised:#ffffff;--well:#f1ebe3;
  --fg:#1b1614;--fg2:#5c534a;--fg3:#6e6358;--line:rgba(27,22,20,.12);
  --acc:#4b56d8;--acc-text:#3d47c2;--acc-on-dark:#b7c0ff;--acc-fill:#4b56d8;
  --amber:#e0a868;--amber-text:#9a5a1c;--ok:#1f7a55;--ok-on-dark:#5fd39a;
  --ink:#1b1614;--cream:#fdecd6;
  --private:#2a201a;--private-fg:#fdecd6;--private-fg2:rgba(253,236,214,.74);
  --private-glow:radial-gradient(80% 70% at 90% 0%,rgba(224,168,104,.22),rgba(224,168,104,0) 60%);
  --footer:#1b1614;--footer-fg:#fdecd6;--footer-fg2:rgba(253,236,214,.64);--footer-line:rgba(253,236,214,.14);
  --glass:rgba(255,252,248,.82);--glass-line:rgba(27,22,20,.10);
  --shot-shadow:0 0 0 1px rgba(27,22,20,.10),0 30px 70px -34px rgba(60,38,20,.45);
  --glow:radial-gradient(50% 50% at 50% 55%,rgba(224,168,104,.20),rgba(224,168,104,0) 70%);
  --paper:var(--bg);--sand:var(--bg-alt);--deep:var(--private); /* aliases for existing rules */
}
html[data-theme=night]{
  --bg:#15110e;--bg-alt:#1b1612;--surface:#201a16;--raised:#2a231e;--well:#120e0c;
  --fg:#f3e9dc;--fg2:#bcae9f;--fg3:#a39585;--line:rgba(253,236,214,.12);
  --acc:#b7c0ff;--acc-text:#b7c0ff;--acc-fill:#4b56d8;
  --ok:#5fd39a;
  --private:#2a201a;
  --footer:#0f0c0a;
  --glass:rgba(32,26,22,.86);--glass-line:rgba(253,236,214,.12);
  --shot-shadow:0 0 0 1px rgba(253,236,214,.10),0 40px 90px -40px rgba(0,0,0,.8);
  --glow:radial-gradient(50% 50% at 50% 55%,rgba(224,168,104,.10),rgba(224,168,104,0) 70%);
}
```

Rules to retire when this is applied: the hard-coded `#fff` card and well backgrounds (`.card`, `#get .cmd`, `#get .apk`, `.try input`); `#f5f5f7`, `#c7c7cc`, `rgba(28,31,34,…)`, `#353a3f` (cool greys); `#a9b4ff` and `#c9cfff` (fold into `--acc-on-dark`); the periwinkle glows `rgba(124,138,255,…)` on `.duo`, `.pic`, `.cv` and `.private` (use `--glow` / `--private-glow`); `#1f6a5a` (use `--ok`); `#3a43b8` (use `--acc-text`). `#3a76f0` (the avatar in the mock notification) and the screenshot greys `#1e1e20`, `#202024`, `#2b2b30` belong to the depicted UI, so they stay.

## Sources (homepages and their linked CSS, fetched 2026-12-08)
https://tailscale.com · https://oryzo.ai (plus the earlier teardown in `.impeccable/oryzo-study/NOTES.md`) · https://granola.ai · https://diabrowser.com · https://arc.net · https://linear.app · https://raycast.com · https://screen.studio · https://framer.com · https://vercel.com · https://culturedcode.com/things · https://teenage.engineering · https://nothing.tech · https://rabbit.tech
Contrast formula: WCAG 2.2, section 1.4.3, relative luminance (https://www.w3.org/TR/WCAG22/#dfn-relative-luminance).
