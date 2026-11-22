# Design tokens: the themes

Every colour the app draws is a `dl_*` token defined in `src/window/ui_kit/tokens.rs`
(`TOKENS`, the neutral base; `MANGO`, `NEUTRAL` and `SHELL_TINT`, the theme layers;
`HIGH_CONTRAST`, which no theme overrides). A **theme** is a complete palette of
grounds, surfaces, text, lines, status colours, tile tints and the shell wash; the
**accent** is a separate choice (System, ten swatches, or Custom) that works on any
theme. Style (System / Light / Dark) picks the column.

Settings > This device > Appearance: Style, Theme (four thumbnail cards), Accent.
Defaults on a fresh config: Theme **Mango**, Style **System**, Accent **System**
(pinned by `a_fresh_config_is_mango_and_old_choices_migrate`). The theme is the local
preference `appearance-theme` (never synced). Migration: nothing stored and "match the
system look" on -> System look; nothing stored and an earlier appearance/accent choice
-> Classic; otherwise Mango; the migrated value is stored.

## Rules

1. Depth comes from lightness steps (sidebar < window < panel < card < raised), never from hue.
2. The accent marks the primary action, selection, focus, links and progress only; nothing else is accent-coloured. No stylesheet holds a fixed blue or green (`the_stylesheets_hold_no_fixed_accent_colour`).
3. Status colours are calm (lightness ~0.78 on dark, ~0.46 on light) and always paired with a word or icon.
4. Text on any ground >= 4.5:1; large text, glyphs and shapes >= 3:1 (`every_theme_resolves_every_token_and_keeps_its_contrast` checks every theme, light and dark).
5. Built-in accents are derived tonally (OKLCH): dark = lighter, softer, dark text on the fill; the Custom colour is used exactly, with black or white text, whichever reads better.
6. High contrast ignores every theme and accent.

## Themes

| Theme | Idea |
|---|---|
| Mango | Warm and rich. Dark: espresso-cocoa grounds (hue ~55, chroma 0.011-0.014, L 0.17-0.29) with an amber glow from the top left; light: ripe-mango cream (ivory with an apricot cast), ink-brown text, soft apricot shadows. Leaf green, honey, papaya, mango-skin status colours. |
| Classic | The earlier look: the shell wash and the surfaces are the neutral greys with a share of the accent mixed in (window 5-8 %, panel 1-3 %, cards 2-7 %), so everything follows the accent. |
| Neutral | True neutral greys, no tint: charcoal (dark) and clean light greys (light); the accent is the only colour. |
| System look | libadwaita's plain surfaces (the neutral base, flat window, no wash) and the system's own accent; the swatches are disabled ("Following your system"). |


## Mango

| Token | Light | Dark | Dark text pair | Light ratio | Dark ratio |
|---|---|---|---|---|---|
| `dl_bg` | `#f8f3e9` | `#191410` |  |  |  |
| `dl_sidebar` | `#f2e8da` | `#130e0b` |  |  |  |
| `dl_sidebar_2` | `#f7efe3` | `#16100d` |  |  |  |
| `dl_surface` | `#fdfaf3` | `#251f1a` |  |  |  |
| `dl_surface_2` | `#f4ecde` | `#312a24` |  |  |  |
| `dl_panel` | `#fdfaf3` | `#1f1915` |  |  |  |
| `dl_window_tint` | `#fdf2df` | `#302416` |  |  |  |
| `dl_window_tint_2` | `#fbe1cc` | `#0f0a08` |  |  |  |
| `dl_text` | `#30241a` | `#ece5d9` | on `dl_surface` | 14.46 | 13.01 |
| `dl_text_dim` | `#5d5045` | `#b8b0a3` | on `dl_surface` | 7.46 | 7.58 |
| `dl_hint` | `#685b4f` | `#999186` | on `dl_surface` | 6.30 | 5.23 |
| `dl_text_faint` | `#8e8479` | `#807971` |  |  |  |
| `dl_outline` | `#887e74` | `#807971` | on `dl_surface` | 3.81 | 3.79 |
| `dl_hairline` | `rgba(110,70,20,0.13)` | `rgba(255,236,210,0.07)` |  |  |  |
| `dl_hairline_strong` | `rgba(110,70,20,0.22)` | `rgba(255,236,210,0.13)` |  |  |  |
| `dl_success` | `#34662f` | `#93c88c` | on `dl_surface` | 6.52 | 8.44 |
| `dl_success_container` | `#dff2dc` | `#1e2a1d` |  |  |  |
| `dl_warn` | `#775300` | `#dcaf61` | on `dl_surface` | 6.67 | 8.02 |
| `dl_warn_container` | `#f8e9d2` | `#2e2515` |  |  |  |
| `dl_error` | `#8b3c34` | `#f69c90` | on `dl_surface` | 7.21 | 7.81 |
| `dl_error_fill` | `#a8372e` | `#e88f84` |  |  |  |
| `dl_error_container` | `#fee4e0` | `#34211e` |  |  |  |
| `dl_live` | `#844500` | `#f1a366` | on `dl_surface` | 7.11 | 7.89 |
| `dl_live_container` | `#fee6d5` | `#322318` |  |  |  |
| `dl_inverse` | `#362c24` | `#e4ddd1` |  |  |  |
| `dl_on_inverse` | `#f2eee6` | `#1d1713` | on `dl_inverse` | 11.76 | 13.14 |
| `dl_card_glow` | `rgba(255,196,128,0.20)` | `rgba(255,190,110,0.05)` |  |  |  |
| `dl_panel_hi` | `rgba(255,255,255,0.8)` | `rgba(255,236,210,0.09)` |  |  |  |
| `dl_panel_shadow` | `rgba(150,90,30,0.30)` | `rgba(0,0,0,0.70)` |  |  |  |

## Classic

| Token | Light | Dark | Dark text pair | Light ratio | Dark ratio |
|---|---|---|---|---|---|
| `dl_bg` | `#fafafa` | `#161619` |  |  |  |
| `dl_sidebar` | `#ebebeb` | `#111114` |  |  |  |
| `dl_sidebar_2` | `#f2f2f2` | `#131316` |  |  |  |
| `dl_surface` | `#ffffff` | `#212124` |  |  |  |
| `dl_surface_2` | `#f0f0f0` | `#2c2c30` |  |  |  |
| `dl_panel` | `mix(#ffffff, accent, 1%)` | `mix(#1c1d20, accent, 3%)` |  |  |  |
| `dl_window_tint` | `mix(#f6f6f8, accent, 5%)` | `mix(#1e1e21, accent, 8%)` |  |  |  |
| `dl_window_tint_2` | `mix(#f1f1f4, accent, 8%)` | `mix(#0e0e11, accent, 6%)` |  |  |  |
| `dl_text` | `#1c1c1c` | `#e2e3e6` | on `dl_surface` | 17.04 | 12.51 |
| `dl_text_dim` | `#5a5a5a` | `#a4a4a8` | on `dl_surface` | 6.90 | 6.46 |
| `dl_hint` | `#666666` | `#8b8c8f` | on `dl_surface` | 5.74 | 4.78 |
| `dl_text_faint` | `#8f8f97` | `#747477` |  |  |  |
| `dl_outline` | `#8a8a8a` | `#76767a` | on `dl_surface` | 3.45 | 3.55 |
| `dl_hairline` | `rgba(0,0,0,0.10)` | `rgba(255,255,255,0.07)` |  |  |  |
| `dl_hairline_strong` | `rgba(0,0,0,0.18)` | `rgba(255,255,255,0.13)` |  |  |  |
| `dl_success` | `#0a6b42` | `#82cb9b` | on `dl_surface` | 6.57 | 8.38 |
| `dl_success_container` | `#e2eee9` | `#1a2b20` |  |  |  |
| `dl_warn` | `#7d5200` | `#d8b260` | on `dl_surface` | 6.82 | 8.00 |
| `dl_warn_container` | `#f2e9da` | `#2e2513` |  |  |  |
| `dl_error` | `#c01c28` | `#f19e97` | on `dl_surface` | 6.11 | 7.71 |
| `dl_error_fill` | `#e3928b` | `#e3928b` |  |  |  |
| `dl_error_container` | `#f5e6e7` | `#34211f` |  |  |  |
| `dl_live` | `#a84300` | `#eca56f` | on `dl_surface` | 6.06 | 7.78 |
| `dl_live_container` | `#f5e8df` | `#332216` |  |  |  |
| `dl_inverse` | `#323232` | `#dddee1` |  |  |  |
| `dl_on_inverse` | `#f2f2f2` | `#161618` | on `dl_inverse` | 11.45 | 13.43 |
| `dl_card_glow` | `transparent` | `transparent` |  |  |  |
| `dl_panel_hi` | `rgba(255,255,255,0)` | `rgba(255,255,255,0.09)` |  |  |  |
| `dl_panel_shadow` | `rgba(14,15,17,0.6)` | `rgba(0,0,0,0.7)` |  |  |  |

## Neutral

| Token | Light | Dark | Dark text pair | Light ratio | Dark ratio |
|---|---|---|---|---|---|
| `dl_bg` | `#fafafa` | `#161619` |  |  |  |
| `dl_sidebar` | `#ebebeb` | `#111114` |  |  |  |
| `dl_sidebar_2` | `#f2f2f2` | `#131316` |  |  |  |
| `dl_surface` | `#ffffff` | `#212124` |  |  |  |
| `dl_surface_2` | `#f0f0f0` | `#2c2c30` |  |  |  |
| `dl_panel` | `#ffffff` | `#1c1d20` |  |  |  |
| `dl_window_tint` | `#f3f3f4` | `#1e1e21` |  |  |  |
| `dl_window_tint_2` | `#e8e8ea` | `#0e0e11` |  |  |  |
| `dl_text` | `#1c1c1c` | `#e2e3e6` | on `dl_surface` | 17.04 | 12.51 |
| `dl_text_dim` | `#5a5a5a` | `#a4a4a8` | on `dl_surface` | 6.90 | 6.46 |
| `dl_hint` | `#666666` | `#8b8c8f` | on `dl_surface` | 5.74 | 4.78 |
| `dl_text_faint` | `#8f8f97` | `#747477` |  |  |  |
| `dl_outline` | `#8a8a8a` | `#76767a` | on `dl_surface` | 3.45 | 3.55 |
| `dl_hairline` | `rgba(0,0,0,0.10)` | `rgba(255,255,255,0.07)` |  |  |  |
| `dl_hairline_strong` | `rgba(0,0,0,0.18)` | `rgba(255,255,255,0.13)` |  |  |  |
| `dl_success` | `#0a6b42` | `#82cb9b` | on `dl_surface` | 6.57 | 8.38 |
| `dl_success_container` | `#e2eee9` | `#1a2b20` |  |  |  |
| `dl_warn` | `#7d5200` | `#d8b260` | on `dl_surface` | 6.82 | 8.00 |
| `dl_warn_container` | `#f2e9da` | `#2e2513` |  |  |  |
| `dl_error` | `#c01c28` | `#f19e97` | on `dl_surface` | 6.11 | 7.71 |
| `dl_error_fill` | `#e3928b` | `#e3928b` |  |  |  |
| `dl_error_container` | `#f5e6e7` | `#34211f` |  |  |  |
| `dl_live` | `#a84300` | `#eca56f` | on `dl_surface` | 6.06 | 7.78 |
| `dl_live_container` | `#f5e8df` | `#332216` |  |  |  |
| `dl_inverse` | `#323232` | `#dddee1` |  |  |  |
| `dl_on_inverse` | `#f2f2f2` | `#161618` | on `dl_inverse` | 11.45 | 13.43 |
| `dl_card_glow` | `transparent` | `transparent` |  |  |  |
| `dl_panel_hi` | `rgba(255,255,255,0)` | `rgba(255,255,255,0.09)` |  |  |  |
| `dl_panel_shadow` | `rgba(14,15,17,0.6)` | `rgba(0,0,0,0.7)` |  |  |  |

## System look

| Token | Light | Dark | Dark text pair | Light ratio | Dark ratio |
|---|---|---|---|---|---|
| `dl_bg` | `#fafafa` | `#161619` |  |  |  |
| `dl_sidebar` | `#ebebeb` | `#111114` |  |  |  |
| `dl_sidebar_2` | `#f2f2f2` | `#131316` |  |  |  |
| `dl_surface` | `#ffffff` | `#212124` |  |  |  |
| `dl_surface_2` | `#f0f0f0` | `#2c2c30` |  |  |  |
| `dl_text` | `#1c1c1c` | `#e2e3e6` | on `dl_surface` | 17.04 | 12.51 |
| `dl_text_dim` | `#5a5a5a` | `#a4a4a8` | on `dl_surface` | 6.90 | 6.46 |
| `dl_hint` | `#666666` | `#8b8c8f` | on `dl_surface` | 5.74 | 4.78 |
| `dl_text_faint` | `#8f8f97` | `#747477` |  |  |  |
| `dl_outline` | `#8a8a8a` | `#76767a` | on `dl_surface` | 3.45 | 3.55 |
| `dl_hairline` | `rgba(0,0,0,0.10)` | `rgba(255,255,255,0.07)` |  |  |  |
| `dl_hairline_strong` | `rgba(0,0,0,0.18)` | `rgba(255,255,255,0.13)` |  |  |  |
| `dl_success` | `#0a6b42` | `#82cb9b` | on `dl_surface` | 6.57 | 8.38 |
| `dl_success_container` | `#e2eee9` | `#1a2b20` |  |  |  |
| `dl_warn` | `#7d5200` | `#d8b260` | on `dl_surface` | 6.82 | 8.00 |
| `dl_warn_container` | `#f2e9da` | `#2e2513` |  |  |  |
| `dl_error` | `#c01c28` | `#f19e97` | on `dl_surface` | 6.11 | 7.71 |
| `dl_error_fill` | `#e3928b` | `#e3928b` |  |  |  |
| `dl_error_container` | `#f5e6e7` | `#34211f` |  |  |  |
| `dl_live` | `#a84300` | `#eca56f` | on `dl_surface` | 6.06 | 7.78 |
| `dl_live_container` | `#f5e8df` | `#332216` |  |  |  |
| `dl_inverse` | `#323232` | `#dddee1` |  |  |  |
| `dl_on_inverse` | `#f2f2f2` | `#161618` | on `dl_inverse` | 11.45 | 13.43 |
| `dl_card_glow` | `transparent` | `transparent` |  |  |  |
| `dl_panel_hi` | `rgba(255,255,255,0)` | `rgba(255,255,255,0.09)` |  |  |  |
| `dl_panel_shadow` | `rgba(14,15,17,0.6)` | `rgba(0,0,0,0.7)` |  |  |  |

Ratios are the token on `dl_surface` (`dl_on_inverse` on `dl_inverse`); status tokens are
also measured on their containers and on the window grounds by the test. Tile tints
(`dl_tint_*`, fill and glyph), avatars (`dl_av_*`), terminal and viewer chrome, and the
rest of the set are in `tokens.rs`; Mango's warm-leaning tints are in the `MANGO` table.

## Files (one row, one tile)

Every file list shows the same row (`ui_kit/file_row.rs`); the Android Files
screens match it.

- **Picture**: 44 px square (row), radius 10, the file's real preview (image,
  first page of a PDF, a video frame) cropped to cover; with none, a neutral
  tile (text colour at 7 %) with one 20 px glyph in the dim text colour, the
  same for every kind (no per-type hue); a folder gets the folder glyph.
- **Name**: one line, heading weight, ellipsis in the middle (the extension stays).
- **Meta**: caption size, secondary colour: `source · size · age`
  ("From this computer · 2.5 KiB · 2 h ago"; folders: "Folder · source · age").
- **Row**: 8 px padding, 12 px between picture and words, radius 10, no fill at
  rest, 5 % text-colour fill on hover/pressed, a 7 % hairline between rows,
  2 px accent focus ring inside the row. No dead space below the last row: a
  card is as tall as its rows.
- **Selection** (lists with selection): the hover fill at 12 % plus the check at the row's start.
- **Missing file**: the same row at 60 % opacity, the broken-file glyph, meta says "Missing".
- A larger tile (grid) is the same picture at 4:3, same radius and neutral rules.

Adopted everywhere a file is listed: Home Recent files, the Files page
(Sent and received, with Show in folder / Send again on hover; a missing file
is the 60 % row with Remove from list), the Bucket table (its columns are
extra) and its naming row, Find anything results, the moving-transfer cards
(the glyph picture) and the viewer's header (the same row, picture 32 px to
fit the 47 px bar). The Bucket's grid tiles and the Files strip are the larger
picture with the same neutral rules (no tint for a folder or a type).
Notifications carry no file attachments. On a narrow window (360 px) the page
header drops Minimise/Maximise (only Close stays) and tightens its gutters so
the title keeps its words.
