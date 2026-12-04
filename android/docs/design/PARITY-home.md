# Home and Now Playing: HTML vs app (2026-11-22)

Source: `home-design.html` measured in headless Chromium (computed styles and boxes of the phone mock, light and dark), 1 CSS px = 1 dp/sp.
App: `HomeScreen.kt`, `HomeMediaUi.kt`, `NotesHomeCard.kt`, `BucketHomeCard.kt`, `components/DesignParts.kt`, `DeskLinkType` (`DeskLinkTheme.kt`).
Where a row says "deviation", the reason is given; everything else is the same number.

## Page
| Element | HTML | App |
|---|---|---|
| Side margins (phone) | `.pad` 12 | `pageStart/pageEnd` 12 |
| Tablet columns | `.tcols` padding 18 30 20 6, gap 34, column gap 26 | same (`pageStart` 6, `pageEnd` 30, top 18, gap 34/26) |
| Gap between sections (phone) | 32 | 32 |
| Top (below status bar) | `.pad` 10 + `.hd` 6 | 10 + 6 (greeting `padding(top = 6)`) |
| Section title to content | 16 (`.h` 20 tall, margin) | 16 (`HomeSection` is 20 tall, 48 dp action reaches over it) |
| Hero content inset | 2 each side | `DeviceHeader` padding 2 |

## Greeting row
| Element | HTML | App |
|---|---|---|
| Mark | 40x40, radius 12, white gradient, 1 dp hairline, pad 5 | `AppMark` radius 0.3 x size = 12, pad 0.125 x size = 5, 1 dp hairline |
| Mark to text | gap 11 | 11 |
| Greeting | 15 / 650, -0.015em | 15 / 600 (-0.225 sp). Deviation: Inter 650 is not bundled, 600 is the nearest cut |
| "Welcome back" | 11.5 / 500 dim | 11.5 / 500 dim |
| Search, profile | 38x38 circle, glass, 1 dp hairline, icon 18, 8 apart | 38 drawn in 48 dp targets (a11y), icon 18, targets pulled 2 dp together = 8 apart |

## Computer (no card)
| Element | HTML | App |
|---|---|---|
| Status dot | 8x8, gap 8 | 8x8, gap 8 |
| "Connected" | 12 / 600, +0.01em, ok colour | 12 / 600, +0.12 sp, `mint` token |
| "· Wi-Fi · 33 ms" | 12 / 500 dim | 12 / 500 dim |
| Status to name | 9 | 9 |
| Name | 46 / lh 46 / 300, -0.05em, bold suffix 700 (tablet 62) | 46 / lh 46, -2.3 sp (tablet 62, -3.1). Deviation: Inter Light is not bundled, the Regular cut stands in for 300 |
| Name to summary | 7 | 7 |
| Summary | 14 / 400 dim | 14 / 400 dim (`rowSummary`) |
| Summary to chip, chip to buttons | 13, 13 | 13, 13 |
| Monitor chip (top right) | absolute, does not add height | overlay at the top right, 48 dp target, does not add height |

## Now Playing chip
| Element | HTML | App |
|---|---|---|
| Box | glass, 1 dp hairline, radius 20, padding 10/12/10/10, gap 11, height 61.2 | same, padding 10 / 5.5 / 5 (the 48 dp play target takes the rest), gap 11, height 61 |
| Cover | 38x38, radius 12 | 38x38, radius 12 (neutral tile when there is no cover) |
| Title | 13 / 600 | 13 / 600 |
| Artist | 11.5 / 400 dim | 11.5 / 400 dim |
| Progress | 2 dp, radius 2, 6 under the artist, fg fill | 2 dp, 6, `text` fill, glides 280 ms |
| Play/pause | 34x34 circle, fg on bg | 34 drawn in a 48 dp target, `inverse` / `onInverse`, 16 dp morphing glyph |

## Three buttons
| Element | HTML | App |
|---|---|---|
| Grid | 3 columns, gap 9 | 3 equal, gap 9 (stacked at a large font) |
| Button | height 84, radius 20, glass, hairline, padding 0 4 | min 84, radius 20, glass, hairline, padding 4 / 12 |
| Icon tile | 38x38, radius 13, strong glass (`glass-2`), icon 21 hue | 38x38, radius 13, `glassStrong`, icon 21 hue-tinted |
| Tile to label | 8 | 8 |
| Label | 12 / 600, lh 14.4, centred | 12 / 600, lh 14.4, centred, 2 lines at most |

## Shortcuts
| Element | HTML | App |
|---|---|---|
| Grid | 4 columns, gap 26 / 8 | 4 columns (2 at a large font), row gap 26, column gap 8 |
| Tile | 56x56, radius 19, hue 11 % | 56x56, radius 19, `hueTint` (11 %) |
| Icon | 23, hue 82 % + text 18 % | 23, `hueTint.glyph` |
| Tile to label | 10 | 10 |
| Label | 12 / 500 dim | 12 / 500 dim |
| Section title / action | 15 / 600 dim; 12 / 600 accent | 15 / 600 dim; 12 / 600 `accentText`. Deviation: the link colour is the contrast-checked accent text (`accent-2` #4A78EE is 4.2:1 on the light page) |

## Notes row
| Element | HTML | App |
|---|---|---|
| Row | padding 15 0, gap 14, height 94 | `ListRow(flat)` padding 15 0, gap 14 |
| Thumbnail | 50x64, radius 12, glass, hairline, pad 10/8, lines 3 dp, 5 apart, first amber 60 % | same |
| Title | 14.5 / 650, -0.01em | 14.5 / 600 (-0.145 sp) |
| Meta | 12 / 500 dim | 12 / 500 dim |
| Chevron | 16 faint | 16 faint |

## Just arrived
| Element | HTML | App |
|---|---|---|
| Grid | 3 columns, gap 12 | 3 (2 at a large font), gap 12 |
| Tile art | 3:4, radius 16, band 42 % + pale page, 4 lines from 52 % | 3:4, radius 16, `FileTone` band 42 % + page, 4 lines (3 dp, 7 apart) from 52 %, a real thumbnail when there is one |
| Badge | 9 / 800, +0.04em, `rgba(10,12,17,.7)`, radius 6, pad 2/6, 8 from corner | same (800 falls back to Bold) |
| Art to name | 10 | 3 + 7 |
| Name | 12.5 / 650, one line | 12.5 / 600, one line, ellipsis |
| Size | 11 / 500 dim | 11 / 500 dim |
| Green "new" dot | 9 dp, top right of the first tile | not drawn: the app has no "unseen" state to say it with |

## Terminals
| Element | HTML | App |
|---|---|---|
| Title | 14.5 / 700, inset 2 | 14.5 / 700, inset 2 |
| Size line | 11.5 / 500 dim | 11.5 / 500 dim |
| Header to block | 8 | 8 |
| Block | radius 18, pad 13/15, 1 dp hairline | radius 18, pad 13/15, 1 dp hairline, `terminalBg` |
| Text | 11 mono, lh 18.15; time dim, check and PASS green, `$` blue | 11 mono, lh 18.15, same colours |
| Cursor | 6x12, at the end of the last line | 6x12, at the end of the last line |

## Now Playing screen
| Element | HTML | App |
|---|---|---|
| Padding, gaps | 8 22 28, gap 22 | 22 side, 28 bottom, 22 between parts |
| Top label | 12.5 / 600 dim | 12.5 / 600 dim |
| Cover | radius 26, glow shadow | radius 26, accent glow shadow |
| Title | 24 / 700, -0.025em (tablet 30) | 24 / 700 (tablet 30), no equaliser |
| Artist | 13 / 500 dim | 13 / 500 dim |
| Seek | 4 dp track, 14 dp thumb, fg | 4 dp track, 14 dp thumb, `text` |
| Times | 11 / 600 faint, tabular, 8 under | same |
| Controls | prev/next 52, glyph 24; play 72, glyph 28, gap 22 | 52 / 24; 72 / 28; gap 22 |
| Volume | icons 18 faint, gap 12, 4 dp track | same |

## Not in this slice
The floating bar (`.dock`) is the shell's: HTML 65 dp tall, 26 radius, 12 margins; the app bar is 68 dp tall (`FloatingBarHeight`), 26, 12.
