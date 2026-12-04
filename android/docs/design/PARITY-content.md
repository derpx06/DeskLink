# Content screens: parity with `home-design.html` (Files, Notes, Terminals)

1 CSS px = 1 dp / 1 sp. HTML values are the final cascade of `home-design.html`; app values are in `DeskLinkType` (`tabTitle`, `itemTitle`, ...), `DesignParts.kt`, `ContentParts.kt`, `FilesDesign.kt`, `DeskLinkFixed`.

| Element | HTML | App |
|---|---|---|
| Page side padding (phone) | `.pad` 12 | list content padding 12 dp |
| Page padding top / bottom | 10 / 100 | 10 dp (after the status bar, min 16 dp gap) / 100 dp + floating-bar inset |
| Gap between blocks | 32 (tablet list 14) | `pageGap(wide)` 32 / 14 |
| Tablet list pane padding | `.split>.l` 6 28 0 4 | start 4, end 28 |
| Tablet split | .82fr : 1.18fr | `TwoPane(listFraction = 0.41)` |
| Tab title | 300 36/1.05, -0.04em | `DeskLinkType.tabTitle` 36 Light, -1.44 sp |
| Subtitle | 500 13 dim, mt 6 | `tabSub` 13 Medium, 6 dp above |
| Header circle button `.ib` | 38 round, glass + hairline, 18 glyph | `CircleIconButton`: 38 dp circle in a 48 dp target |
| Filter chip `.fl` | 600 12.5, pad 7 11, 1 hairline, round; gap 6 | `FilterChips` / `DeskLinkType.chip`, same padding, gap 6 (the chip sits in a 48 dp target; the first chip "All" is narrower than 48 so it is inset ~4 dp) |
| Chip selected | fill `--fg`, text `--bg` | fill `tokens.text`, text `tokens.bg` (eased) |
| Bucket row `.bkt` | pad 14, gap 14, radius 24, glass + hairline | same; art tile 58 x 58 radius 16 (hue tile with the bucket glyph: the design's cover image is content) |
| Bucket title / line | 700 15 / 500 13 dim, mt 2 | 15 Bold / `tabSub`, 2 dp |
| Chevron | 16 faint | 16 dp `textFaint` |
| Group label `.group` | 600 12 faint, pad 14 0 2 | `GroupLabel` / `group` 12 SemiBold, 14 above, 2 below |
| List row `.item` | gap 14, pad 15 0, hairline under (not last) | `ListRow`: gap 14, 15 dp vertical, `Hairline` full width |
| Row title / meta | 650 14.5 -0.01em / 500 12 dim, one line, ellipsis | `itemTitle` 14.5 SemiBold (600: Inter has no 650) / `itemMeta` 12 Medium; two to three lines only above font 1.3 |
| Selected row `.item.sel` | glass, radius 18, spread 12 each side | animated glass wash, radius 18, spread 12 dp |
| Thumbnail `.th` | 54 x 70 radius 12, pastel 160deg gradient, 3 lines (4 incl. shadows) 3 high, 9 in, 13 down, 7 apart, 1 hairline | `FileThumb`: 54 x 70 radius 12, `DeskLinkFixed.sheetA/B/C` vertical gradient (160deg approximated), 4 lines 3 dp at 9 / 13 / 7 pitch, 1 dp hairline; picture when decoded |
| Note thumbnail `.ni2` | 50 x 64 radius 12 glass, pad 10 8, gap 5, 4 lines 3 high (first amber 60 %, third 70 %) | `NoteThumb` same |
| Note time | 500 11 dim | `itemMeta` at 11 sp, `textDim` |
| Terminal card header `.tch` | name 700 14.5, meta 500 11.5 dim, baseline, mb 8 | `cardName` / `cardMeta`; with the menu (48 dp target) the row is centred and 48 tall |
| Terminal block `.tpv` | #06080C radius 18, pad 13 15, 11/1.65 mono, #C7D0E2, `$` #7AA2FF, PASS and tick #5FE0B0, time #6B7488, inner 1 hairline, cursor 6 x 12 blinking 1.1 s | same colours (`DeskLinkFixed.term*`), `monoPreview` 11/18, `termLine` colouring, cursor 6 x 12 (blink off under reduced motion and while the window is unfocused) |
| Card spacing | `.tcard+.tcard` 16 | 16 dp |
| Selected card | 2 ring `--accent-2` | 2 dp ring `accentText`, eased |
| Detail pane `.split>.d` | glass 55 %, hairline 70 %, radius 28, pad 24, gap 14, margin-right 22, split pad 18 | `DetailPane` same; outer end 22, bottom 18, top = status inset (min 16) |
| Pane title / meta `.dh` | 700 20/1.2 -0.02em / 500 12.5 dim | `paneTitle` / `paneMeta` |
| PDF well `.pages` | `--bg2`, radius 16, pad 14, gap 12; page white radius 4, aspect .72 | `bg2`, radius 16, content padding 14, gap 12, page radius 4 |
| Page pill | rgba(14,16,22,.84), 1 rgba(255,255,255,.14), 700 11.5 white, pad 6 14, bottom 6 | `DeskLinkFixed.pill` / `pillEdge`, `pagePill`, same padding, bottom 6 |
| Pane buttons `.pb` | pad 11 18, 700 13, round; primary `--fg` on `--bg`; Share glass-2 + hairline; text accent, pad-x 8 | `PaneButton` INVERSE / GLASS / TEXT, same (inside a 48 dp target) |
| Editor | title 700 22/1.2 -0.02em; body 400 14/1.7 dim | `editorTitle`, `editorBody` (dim) in the pane's editor |
| Terminal pane `.term` | #06080C radius 16, pad 14 16, 12/1.65 mono | live pane / output block same box; `monoPane` 12/20 |
| Keys `.keys i` | 600 12, glass-2 + hairline, radius 12, pad 10 14, min 44, gap 6 | `Key`: same, in a 48 dp target, gap 6 |
| Row / pane motion | fade 0.28 s, 6 px rise; transform .15 s | `Modifier.enter`, `pressScale`, eased selection |

## Known deviations (and why)
- Notes and Terminals headers stay above their list (Files' header scrolls with it): their lists are separate components (Snippets, Clipboard, a grid).
- Notes keeps the Notes / Snippets / Clipboard segments and the search field under the header (functions the design does not show).
- Terminals has "+" as in the design; search is a second round button; the folder chooser is the "+" long-press.
- Row, chip and button visuals are smaller than 48 dp where the design is; their touch targets are 48 dp.
- The Bucket art tile is a tinted glyph tile; the design shows the user's cover image.
