# DeskLink Android design contract (2026-11-22)

Visual source of truth: `home-design.html` in this folder (open in a browser; phone + tablet, link states, light/dark). Published copy: https://claude.ai/artifact/CVpsccFoeLo88umHcu8QKY. Where this file and the HTML differ, the HTML wins.

## Principles
Calm, atmospheric, elegant. One accent blue. Neutral glass surfaces with hairlines. Gradients ONLY on: the app mark, the cover tile, the current-tab pill, primary/play controls, and the page glow. Icons carry a very light hue tint; cards and buttons stay neutral. Generous space (4/8 grid). No card around the connected computer.

## Tokens
- Dark: bg #0A0C11, glass rgba(255,255,255,.055), glass-2 .09, hairline .09, text #F1F3F8, dim #A2A9BB, faint #69718A, accent #6F9BFF / #8FB4FF, ok #5FE0B0, warn #FFC16B, bad #FF8585.
- Light: bg #F6F4F0, glass white .7, hairline rgba(24,28,40,.09), text #15181F, dim #5A6173, faint #99A0B0, accent #2F5FDB, ok #14966A, warn #B0700C, bad #C93D3D.
- Page glow: blue radial from the top-left (accent 35%), teal radial right (rgba(80,210,190,.16)), faint violet bottom-left. Connecting = amber glow, unreachable = red glow. On the phone the glow is part of the scrolling content (scrolls away) and drifts slowly; on wide windows it is fixed behind everything including the rail. High-contrast palettes: no glow, solid surfaces.
- Icon hues (tile 11%, glyph 82% hue + 18% text): clipboard #4F86F7, link #19A98C, notes #E0952B, bucket #8B6CF0, unlock #2F9BD6, ring #E0517A, lock #3AA05A, more neutral #8A93A8; Computer screen #4F86F7, Send files #19A98C, Terminals #8B6CF0.
- Radii 12/16/20/26/28. Type: Inter; Home name 46 sp light + bold suffix (tablet 62); titles 28 semibold; section 15 semibold; body 14; meta 12-13; terminal mono.

## Home (phone, top to bottom)
Greeting row (app mark + Good morning/afternoon/evening + "Welcome back"; search + profile). Connected computer, no card: status dot "Connected · Wi-Fi · 33 ms", big name, "2 terminals open · clipboard in sync", Now Playing chip (cover, title, artist, thin progress, pause; opens Now Playing; hidden when nothing plays or offline), three equal buttons (Computer screen / Send files / Terminals). Shortcuts, 4 columns, NO cards, tinted icon tiles + label: Clipboard, Link, Notes, Bucket, Unlock, Ring, Lock, More (Phone screen lives under More). Notes row. Just arrived: three document preview tiles. Terminals: dark preview block with last lines + cursor.
No bottom scrim/fade behind the shortcuts; the floating bar blurs what is behind it.

## Navigation
Phone: floating frosted bar, 12 dp side margins, 26 dp radius, all five tabs labelled, current tab on a soft blue pill behind the icon (slides with a spring), Settings attention dot. Tablet: borderless rail that dissolves into the page, same pill, Settings pinned at the bottom.

## Other screens
Files (filters, Bucket row, groups, tablet detail pane with scrolling PDF + "Page n of N" dark pill), Notes (list + editor pane), Terminals (preview blocks + live terminal pane with Esc/Tab/Ctrl+C/arrows), Settings (grouped list + Permissions pane, Allow), Now Playing (large cover, seek, controls, volume).

## Motion
Enter 280 ms ease-out, 6 dp rise, 40 ms stagger (max 6), once per visit; exit 160 ms; press scale .97 spring + haptic on toggles/Allow; tab pill spring; colour crossfade 300 ms; number tween 400 ms; glow drift 14 s (only while window focused). Reduced motion (system animator scale 0 or app setting) collapses everything to short fades. Onboarding: staged, animated welcome (logo settles with the glow, layered illustrations with parallax, staggered text, morphing page indicator, permission rows animate to a check).

## Added 2026-11-22 (owner)
- **Header mark = the real DeskLink launcher icon** (blue monitor + teal phone, coral overlap, on a white tile; drawables `ic_launcher_foreground/background` / `desklink_mark`), not a generic glyph. The mark appears ONCE per screen: on the PHONE in the greeting header; on the TABLET at the top of the rail, and the tablet greeting is text only (no icon).
- **Accent themes**: Settings > Appearance offers Theme (System/Dark/Light) and Accent colour (Blue default, Teal, Violet, Rose, Amber, Green) plus "Match wallpaper colours" (Material You dynamic colour on Android 12+, off by default) and Reduce motion (follows system). The accent drives buttons, links, current-tab pill, play control, glow and gradients through the tokens; changing it animates (colour cross-fade ~600 ms, glow ~800 ms) everywhere at once. Persist as a preference; high-contrast palettes ignore the accent choice.
- **Dynamic and easy**: layouts adapt to window size/orientation/fold/split-screen/floating windows (phone bar vs rail, one vs two columns, two-pane master/detail), content respects font and display size, every primary task is reachable in at most two taps from Home, large touch targets (>= 48 dp), clear labels (no jargon), undo for destructive actions, helpful empty/error states that name the fix.
