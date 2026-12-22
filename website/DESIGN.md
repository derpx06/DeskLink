# DeskLink website design

One idea: one scene. The page opens on a violet sky with the name across it and the devices in front, and the same laptop, phone and
widgets then travel down through the features. The look is the app's own: milky white, violet, and real captures. The models were
Dia (giant name behind the window, floating header, white hill), Apple's Continuity page (cleanliness, the list of features),
Superlist (real places) and Craft (app windows running off coloured panels).

- **Themes** (`src/site.css`): light is milky white `#fbfaff` with ink `#17122e` and violet `#5b43e0`. Dark is the app's own dark theme (`DeskLinkTheme.kt`): warm charcoal `#121110`, `#1a1816`, `#232120`, `#2d2a27`, text greys `#b8b2a9`, blue `#a9b4ff` for links and icons. The site adds only light: a violet glow (`--g1`) and peach (`--g2`, "Link", the horizon). Dark colours are set in that one block and nowhere else. Tinted grounds (blue, wine, violet-black) were tried and rejected.
- **Type**: Fraunces (500-600, display cut) for headlines and the name, Mona Sans for everything else. Both are self-hosted Latin subsets. Commands (download page only) use the system's monospace.
- **Header**: three floating white pieces: name, links, tools. During the features the links give way to the list of features with the current one filled in (`html.told`); under 1000 px that list takes a second row. Five one-word entries only (Reply, Share, Screens, Widgets, Terminal); Share and Screens each cover two moments (`data-also`).
- **The hill**: the page's white ground is a hill the devices stand on. It stands behind the devices and rises over the sky when the scene starts; the buttons (`.lip`) stand on it. Its edge is lit: bright in the middle, gone at the sides, with a warm haze (`.halo`) that moves with it. The violet rises the same way for the widgets, and the footer mirrors it.
- **The scene** (`src/show.ts`, GSAP ScrollTrigger): pinned from the top of the page; places are the numbers in `WIDE` and `TALL`, one for each beat. Where the devices stand in the hero is worked out by `place()` in `index.html` before the first paint, and the scene starts from the same function. Flat only: no 3D, no tilt. No clock times, no terminal text outside the shared terminal's own moment, no labels above headings, no dust.
- **Pictures** (`public/app`): real captures of both apps, light and dark, with invented data. The desktop comes from a sealed sandbox run of the debug build, the phone and tablet from the Android store screenshot tests, the widgets (`public/widgets`) from the widget tests; widgets keep their white and violet look in both themes. The laptop in the two desk photos has the current app laid on its screen; do that again when the app changes.
- **Panels**: each of the four has its own tint from the violet family and a piece of the app that runs off its edge.
- **Reduced motion, data saver, no JavaScript**: the page is complete without the scene: the hero stands still and each feature is its words over a picture.
- **Light by night**: the dark theme is lit like a product photo: a charcoal room, violet and peach light behind the laptop, a thin bright rim on the hill, brushed edges on the devices.
- **One warm colour**: peach to pink. It colours "Link" in the name, "finally one.", the hill's edge and one corner of a panel. Text never uses it for a second phrase.
- **Feature cards** (`.wid` in `src/home.css`): call, reply, music, photos and battery are drawn in HTML, so they are sharp at any size. They show what the apps do, with invented people; the widgets on the phone's home screen are real captures.
- **The hero shows every device whole**: `place()` fits the laptop between the name and the buttons. Nothing may cover the devices.
- **Length**: the scene is 7 screens long; the owner asked for less scrolling.
- **The name**: "Desk" is white, "Link" is the warm gradient, with a clear gap between them; on phones they stand on two lines. The footer repeats it on every page.
- **Shared terminal** (`#terminal`): the last moment of the scene. The laptop's window is drawn in HTML with the same text as the real phone capture beside it.
- **Small motions** (end of `src/home.css` and `src/site.css`): each answers something the visitor did, and none of them loops. The filled pill slides along the list, the new theme opens as a circle out of its button, light follows the mouse on panels, answers open smoothly, the terminal prints its lines. All of them stop under reduced motion except colour changes.
- **Name**: Fraunces at weight 460, so the thin strokes show; the headline is 460 too.
- **Parallax**: with a mouse, one loop in `home.ts` eases every hero layer (far things follow the pointer, near ones lean away) and fades out with the scroll. On the scroll, `show.ts` moves the hero's layers from the first turn of the wheel, all in the page's direction. Below it, CSS `view()` timelines: anything that crops such a picture must use `overflow:clip`; `hidden` makes a scroll container and the motion stops.
- **Privacy**: one picture: the laptop and the phone under the arc of your own Wi-Fi, a thread between them, a lock on it.
- **Install**: a card for each device, each with its own device running off the edge. Under 1100 px the device stands below the button and the code is hidden.
- **Hero cards** answer clicks (pause, send, answer, end) and go back by themselves; they are decoration, so nothing depends on them.
- **The disc** (`.orb`): the light behind the devices after the hero. It rises once, then travels with them (`orb` in `show.ts`): violet, peach for copy and the sofa, blue for files and the terminal. Two pseudo-elements fade over the base, so only opacity changes.
- **Scenes act out their words**: the reply is typed and sent, the big file stops half-way, waits, and carries on, a finger taps the tablet. Each plays once when its scene arrives (`data-beat`).
- **Six small things** are drawn (`.vg`), not iconned: battery, lock switch, note, sound wave, shared link, pointer crossing to the phone. On phones they stand two in a row.
- **Section headings** light up from left to right as they reach reading height (`lit`); without scroll timelines or with reduced motion they are simply there.
- **Reading pages** (`.mast` in `doc.css`) open under the hero's sky, curve and lit rim, with the end of the title in the colours of "Link". No label above a title unless it says something new (a date, a version).
- **Between scenes**: words leave at `i + 1.28` and the next come at `i + .62`, so a half is never empty for long. A phone screen that replaces another slides up over it (`.p-term`); two screens never fade through each other. A widget is shown only once its own move has begun.
