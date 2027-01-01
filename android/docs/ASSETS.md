# Visual assets

One icon family, one licence, no stock illustration.

## Sources

| What | Source | Licence | Files |
|---|---|---|---|
| All UI icons (Material Symbols **Rounded**, weight 400, grade 0, optical size 24; fill 1 only for media transport buttons and the pinned pin) | Google Material Symbols, Android vectors from https://github.com/google/material-design-icons (`symbols/android/<name>/materialsymbolsrounded/<name>[_fill1]_24px.xml`) | Apache-2.0 (`LICENSES/Apache-2.0.txt`; the repository's LICENSE checked) | `res/drawable/sym_*.xml`, `ic_*.xml` (except `ic_notification`), `widget_ic_*.xml`, device and shortcut icons, `share_plugin_action_24dp`, `touchpad_plugin_action_24dp`, `shortcut_*.xml`. Each file's comment names its glyph. |
| Five spot illustrations (welcome, pair, files empty state, permission sheet, success) | Drawn for DeskLink; no third-party art | Project licence | `res/drawable/illus_*_fill.xml` + `illus_*_line.xml`; `ui/compose/illustration/Illustration.kt` |
| App mark, launcher icon (adaptive, monochrome, legacy PNGs), splash, notification small icon | Drawn for DeskLink: a display and a phone that overlap. The coloured ones come from `scripts/icon.py` in the repository root | Project licence | `desklink_mark.xml`, `splash_icon.xml`, `drawable-v26/ic_launcher_*.xml`, `mipmap-*/ic_launcher*.png`, `ic_notification.xml`, `icon.svg`, `adaptive_icon.svg` |

| Fonts: Instrument Serif Regular + Italic (titles, device names) | https://github.com/Instrument/instrument-serif, files from https://github.com/google/fonts/tree/main/ofl/instrumentserif | SIL OFL 1.1, copyright 2022 The Instrument Serif Project Authors (`LICENSES/OFL-1.1-InstrumentSerif.txt`) | `res/font/instrument_serif_regular.ttf`, `instrument_serif_italic.ttf`, family `@font/instrument_serif` |
| Fonts: Geist 400/500/600 (UI text) | https://github.com/vercel/geist-font, variable file from https://github.com/google/fonts/tree/main/ofl/geist, cut into static weights with `fontTools.varLib.instancer` (static files because minSdk 24 ignores variable axes below API 26) | SIL OFL 1.1, copyright 2024 The Geist Project Authors (`LICENSES/OFL-1.1-Geist.txt`) | `res/font/geist_regular.ttf`, `geist_medium.ttf`, `geist_semibold.ttf`, family `@font/geist` |
| Fonts: Geist Mono 400/500 (labels, codes, terminals) | https://github.com/vercel/geist-font, https://github.com/google/fonts/tree/main/ofl/geistmono, same cut | SIL OFL 1.1, same copyright and licence text as Geist | `res/font/geist_mono_regular.ttf`, `geist_mono_medium.ttf`, family `@font/geist_mono` |

Added font size: about 0.69 MB (Instrument Serif 141 KB, Geist 271 KB, Geist Mono 204 KB). The older Inter and
JetBrains Mono files are still in `res/font/` until the typography tokens stop using them; delete them then
(about 1.9 MB) together with their OFL files and README lines.

## Icon hierarchy

One family (Material Symbols Rounded, weight 400, optical size 24, fill 0), tinted by a token at the call site, never a
fixed colour.

| Place | Size | Tint |
|---|---|---|
| Inline with a label: rows in a group, menu items, chips, banners | 20 dp (24 dp in a list row's leading slot, one x position down the list) | `textDim`; `accent` when active or selected |
| Buttons | 18 dp | the button's content colour |
| Top bar and icon buttons | 24 dp in a 48 dp target | `text` or `textDim` |
| Tile (a feature or a device, 36 to 44 dp rounded square, one per row or tile) | 20 to 24 dp glyph | `onAccentContainer` on `accentContainer`; never a hue per feature |
| Empty state and status heroes | 48 dp, or a `SpotIllustration` where the spec allows one | `textFaint` or the status colour |

Rules: tiles are only for things you open (a device, a feature entry, a file type); anything that is an attribute or an
action is inline. No glyph is scaled off its size (a 24 icon is never drawn at 32). Selected navigation uses the fill 1
variant (`sym_*` has fill 1 only for `keep_filled`; add the glyph's `_fill1` file when the nav needs one). At weight 400
the stroke is 2 dp at 24; if the mockups' lighter 1.7 stroke is wanted, Material Symbols weight 300 SVGs
(`symbols/web/<name>/materialsymbolsrounded/<name>_wght300_24px.svg`) can feed the same generator.

## Why the illustrations are drawn here (no unDraw, Open Doodles, Humaaans)

The design spec (section 7 and 15.6) allows five line illustrations: 2 dp round strokes in text-3, one flat
accent-container fill, subjects only phone, computer, link, bucket and note, no people, no gradients. Stock
collections are multicolour figure scenes (30 KB or more as a VectorDrawable) that cannot follow the theme and break
those rules. Each piece here is under 1.5 KB.

## Conventions

- Icons: 960 unit viewport, `android:tint="?attr/colorControlNormal"`, white fill. Keep the resource name when the
  glyph changes. Never add a second family (earlier: Material Icons filled, Material Symbols, a hand-drawn
  `ic_stroke_*` set).
- Widgets and notification icons that cannot take a tint keep an explicit fill.
- Illustrations are two layers, tinted at the call site: `SpotIllustration(Illustration.Pair)` fills with
  `tokens.accentContainer` and lines with `tokens.textDim`. The fill is offset a few units from the lines on purpose.
- Regenerate icons: `python3 -I scripts/assets/ms_gen.py <dir of downloaded xml> src/main/res/drawable`; the glyph
  for each name is in `scripts/assets/ms_map.py`.
- Review: `AssetSheetShotsTest` writes `assets-asset-sheet-{light,dark}.png` (every icon by name, every
  illustration, the marks) into `~/.cache/android-ui/shots/`.

## Left as is

- Emoji in the notes page-icon picker (`PageLook.kt`) and the date emoji of the notes slash command are user
  content stored in notes, not UI icons. The spec's "no emoji" rule applies to UI; this is for the owner to decide.
- The onboarding scenes are drawn and animated in Compose (`OnboardingScenes.kt`, not an asset).
