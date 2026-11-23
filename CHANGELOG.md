# Changelog

## 0.3.0 (beta)

The first public release. It works and is still being shaped: expect rough
edges and please report them. LAN only: the away-from-home relay is built but
switched off.

- The Bucket has an Add folder button beside Add files, a storage limit you choose (1 to 100 GiB in the ⋯ menu, 10 GiB until you do; the page shows "2.9 MiB of 10 GiB"), and when the limit, this computer's disk or the phone's storage is full it pauses with a notice, deletes nothing and goes on by itself once there is room.
- Calmer colour everywhere: icon tiles, count badges, links, secondary buttons, the selected Settings row and the About version pill are neutral (colour is kept for status and the one primary action), cards, lists and dialogs are flat surfaces with no hue gradient, and only the Home hero keeps a very soft glow; every theme and accent follows through the tokens.
- The sidebar is refined: the phone card shows its glyph, battery (with a bolt while charging) and a plain status line ("Connected · Wi-Fi", "Can't reach · 21:55"); page rows have counts or a quiet dot, tooltips with their shortcut and a clearer hover; a small status above Send files shows sending, receiving, syncing or waiting for the phone, and Send files is quiet when no phone can take files; the narrow rail puts counts on the icons and rings the phone's tile with its battery.
- Terminals keep running when DeskLink quits or updates
- The top-bar menu has six tinted quick tiles in a 3x2 grid (Send files, Clipboard, Phone screen, Ring phone, Photo, Sound); desktop notices read "Pixel 9 · New file" with Open and Show in folder, are cut and escaped for any notification server, keep private text off a locked screen, and the tray menu uses plain sentence-case labels, four icon states and the same footer order (Open DeskLink, Pause notifications, Quit); the music row sits right under the phone's header.
- Page polish: one shared layout policy (insets of 16, 24 and 32 px; reading, list and grid pages with sensible widest sizes), Settings uses the full width beside its list with tabs as the only headings, Notifications has a slim offline banner and clear app header rows, Terminals cards are 360 px with an Open cue, Contacts show a number once with a person glyph for number-only names, and the Bucket strip draws folders as folders.
- The welcome tour has more in it: Notifications (with Reply), Files and the Bucket (Downloads/DeskLink), Notes and reminders, a Try it step with the real shortcuts, Choose your look (theme, style and accent, applied live with a preview and kept as in Settings), Privacy, and a final You're all set with Pair a phone, Open Settings and Take a look around; the progress bars fit a narrow window, and Settings, Help can replay the tour.
- The welcome tour is drawn: a window-wide soft ground, one large illustration per step (the app with a pulse, a phone's file and copy crossing to the computer, a phone steering the screen, one terminal on both) in a single restrained style from the colour tokens (it follows the accent, dark and high contrast), the three steps to start as numbered chips, and a drawn header on the pairing page; motion is slow and only while the window is in focus, and none with animations off.
- Home: widgets size to what they hold (Notes lists three notes on two lines, Clipboard keeps the last copies, an empty widget is one line and one action), app icons sit on a 36 px plate, no second Send files in Activity or second Send clipboard in an empty Clipboard, the music strip stacks its controls on a narrow card, one 12 px tile radius, and the page no longer measures wider than a 420 px window.
- The Phone screen window is a normal desktop window: Minimise, Maximise and Close in its title bar, no true full screen (it hid the header and every way back), and the picture sits on the dark stage colour.
- Home, Studio layout: the phone hero without a box (a serif device name, a drawing that follows the battery, link and width, with up to two notification cards on its screen when notifications are shown), the notifications beside it with Reply and Dismiss on hover, six round action buttons, Recent files and Notes side by side, and a Terminals card with a preview per open terminal; it adapts from 420 to 1920 px and switches phones from a chip when more than one is paired.
- Four themes in Settings > Appearance, chosen apart from Style and Accent: Mango (the default: espresso-cocoa dark and ripe-mango cream light, calm leaf, honey and papaya status colours), Classic (the earlier accent-tinted shell), Neutral (plain greys) and System look; dark uses a lighter, softer tonal accent with dark text on it, a Custom colour swatch (exact pick, a colour dialog) ends the accent row, and the tokens are documented in `docs/DESIGN-TOKENS.md`.
- Received files now go in their own `Downloads/DeskLink` folder ("Open received files" opens it; older files stay where they are); the Bucket card has an Add menu (files or a folder) and takes drops; a new or renamed folder is named in place; each Bucket item shows a sync badge, queued items come first, and failed ones show "Sync problem" with Retry.
- Empty, offline and error states have a quiet illustration (a file sliding to a phone, an open Bucket, a blank note with a pencil, a calm or muted bell, a terminal with a prompt, a locked card, a broken link) in the accent family: flat outlines in high contrast, still when animations are off, hidden from screen readers, with one friendly line and one action.
- Files: one accent family for file and folder tiles, card menus on hover or focus, a scrollbar cue on the filter chips and the Bucket strip when narrow, and one Open on the Bucket card (Send files stays the page's primary).
- Notes, Contacts and Settings: the divider between the list and the page is a draggable handle (a hairline at rest, an accent handle on hover, focus or drag; arrows, Shift+arrows, Home, End, double-click or Enter to reset), kept per page on this computer; the main sidebar is not resizable.
- The Bucket's All files is a grid of cards by default (4, 3, 2 or 1 columns as the window narrows; folders as tinted tiles, a select mark on hover or focus), with the table one click away on the same list/grid switch; a saved choice of the table is kept.
- Settings: a "Match the system look" switch in Appearance (off by default; this computer only) gives plain neutral window, sidebar and panel surfaces and exactly the system accent while the swatches show disabled; the tray icon and GNOME extension rows have their own Desktop integration tab; the System swatch is a light/dark split disc; the Preview sits flat under the swatches; the section list stays put while a page scrolls; the overview shows the phone, its connection and a status line per section.
- The open Bucket is a file manager: a search field, Add files and New folder, Sort by name, date or size and a grid or list switch (both remembered), "Recently used" tiles, and All files as a table with checkboxes, sortable columns, a bulk Move, Copy and Remove bar, a breadcrumb, and moved or deleted files muted with Remove from list.
- Dialogs share one footer (Cancel in the tinted secondary pill on the left, the action on the right, a red fill when it destroys something); Connection history and System check end in a Close button instead of a corner cross; the "parts not installed" banner is a calm, dismissible amber note on Home and Settings only, and toasts sit clear of the page edge.
- The desktop shell has a new look: a window and sidebar tinted from the accent colour, the page in one rounded inset panel, the phone card as a mini card with a glyph tile, Find anything as a pill, PHONE and TOOLS page groups with pill rows (the selected one raised), a Send files button above Settings, an icon rail under 1000sp and an edge-to-edge page when collapsed; high contrast stays plain.
- Home and Files in a card language: a device band, six tinted quick-action tiles, app-coloured notification avatars, calm one-line banners, Files cards for the Bucket (first on the page, with a preview strip) and a grid of preview cards for sent and received files.
- Home is a grid of widgets: a device card with an animated preview of the phone and what it plays, Clipboard, six quick actions, Notifications, Files, Notes, Terminals and Activity; the phone's music now shows inside the card, and the card says when the phone's Music controls are off.
- Home's "Everything DeskLink does" is calmer: one compact row per feature (icon, name, one button), no "Ready" chip (only a step, Off or Not available shows one), and the sentence in the row's tooltip, shown inline only when a step needs explaining.
- A calmer, more GNOME-like look: flat neutral greys, the system accent colour where libadwaita 1.6 reports one (blue otherwise), 6/10/14 px corners and lighter type weights, from one colour-token set (`ui_kit/tokens.rs`); every stylesheet is in the resource bundle in one load order. New `header_bar`, `quick_action` and `device_band` kit widgets wait for the page redesigns.
- Redesigned shell and Home: a 46 px header on every page, a live phone card in the sidebar (link-quality bars, a transfer line, drop files on it to send), a device band with a Now playing strip on wide windows, one row of quick actions, setup steps folded to one line, flat lists of what came in, and every feature on a new All actions page (search, whole-row open; Home's See all, the main menu and Find anything reach it)
- Settings in six sections, the same six on the phone: This device, Sharing (notifications, clipboard, calls, sound, files), Screen and control, Privacy and security (Unpair last), Updates and Advanced; every setting is kept and found by search, a pending Setup sits at the top of This device, switches use the accent colour, and the first section now opens from the list
- Settings look: underlined tabs for the parts of a section, rounded cards with a title and a line, thumbnail cards for the style (System, Light, Dark) and a new Accent colour (ten swatches, applied everywhere at once, kept on this computer only, with a live preview; high contrast keeps its own colours)
- Redesigned Files page: what is moving (only while something does, a failed send says the fix), then a flat "Sent and received" list with filter chips (one click opens a file, Show in folder or Send again on hover), the Bucket as a compact list like a file manager (breadcrumb, select mode with Done in the header) and the phone's photos strip; no drop box, the whole window takes dropped files and says so; Open Downloads and Send files are in the header bar
- Redesigned Notes & clipboard and Notifications: the Notes / Snippets / Clipboard history switcher and the tab's one action (New note, Add a snippet) are in the header bar; the notes list is flat rows (title, a line of the text, the time) beside an editor with Saved / Saving / Not saved, Copy, Send to phone and Delete, one empty state that teaches when there are no notes; Notifications are flat rows (the app's icon, title, app, words, time) with Reply and Dismiss and their keys (R, E) on hover and focus and always in a "..." menu, a click opens the row (all the words, the reply entry), Clear all is in the header, and each state says what to do (all caught up, off, no access on the phone, phone away with the reason).
- Notes rebuilt as a full Markdown notes app: Quick links (All notes, Pinned, Recent, Reminders, Tasks, Highlights, Tags, Saved searches), note cards with tags and colour labels, and an editor that styles Markdown as you type with a formatting toolbar, a floating selection toolbar, find and replace, Preview, an outline and Linked from panel, `[[note links]]`, `#tags`, `==highlights==`, a Tasks view that ticks boxes in the notes, per-note reminders (on this computer only), templates, export and copy as Markdown, plain or rich text; notes stay plain text, so nothing about syncing with the phone changed (colours, reminders and saved searches stay on this computer).
- Notes and Terminals as card grids: notes open as a grid of cards (a list beside the editor stays one click away, remembered) with Pinned, Reminders and Tasks filters, a read-only peek, one editing mode where the note is shown formatted as you write it (real checkboxes, marks hidden except on your line), a small wrapping toolbar, structured reminders and meetings (repeat, length, where, lead time, snooze, overdue); the Quick links, tags, templates, Preview, Send to phone and the outline panel are gone; terminals are cards with a coloured mini-terminal of their last lines.
- Notes polish: the grid is masonry (cards as tall as their text, about 250 px wide, a fade on long previews, "No text yet" for empty ones, the pin mark and time in a quiet footer with Preview, Pin and the menu over the time on hover or focus), previews read the Markdown properly (real bullets, numbers and checkboxes, no stray marks), a grid/list switch in the header, colour tints removed, and the editor never shows a Markdown mark: the caret skips them, Backspace takes a block's formatting off, Enter continues or ends lists, and copy gives clean text.
- Redesigned Terminals and Contacts: terminals are flat 64 px rows (name, where it started, the last line of output, and a status pill that says "Open on <phone>", "Only on this computer", "Waiting for your input", "Ended" or "Exited (n)", the same words as the phone) and a click anywhere opens one, with a slim bar (All terminals, size, Open in terminal window, End) over the live terminal, New terminal and its folder menu in the header, and states that say what to do (no terminals yet, no match, access off with Open settings, Session ended / Disconnected / Could not open with Restart and Close); Contacts is a flat list of initials and names beside the chosen contact (Call on phone, Message, Copy number, then its numbers, emails and note) or one at a time with Back on a narrow window, Dial pad and Refresh in the header, skeleton rows while the phone is asked, and the reason said when the phone is away; the dial pad has round keys and a Recent list with Clear recent.
- Redesigned first run: the welcome page puts what to do (three steps, where to get the phone app) beside the pairing code in its own panel, the pairing questions are one panel with the code to compare in a box, the welcome tour's progress, name and Skip sit in the header bar, and Get started is one flat list where the whole row does its action (and can replay the tour)
- One accent family: with the System accent every accent-coloured part (buttons, focus rings, links, selection, switches, progress, the phone card and quick-action tiles) follows it through the same tonal mapping as a chosen colour, dialogs, popovers and fields carry the same breath of the accent as the cards, quick-action tiles are one tonal tile (file-type tiles keep a softer hue), and contacts without a photo get a stable colour per name.
- Redesigned dialogs and windows: one dialog convention (Cancel left, an accent or error-fill primary, Escape always means the dismissing response), the update popup is flat and left-aligned with Remind me and Skip on the left, the session password says when the two entries differ, Find anything marks the text you typed and selects with a neutral overlay, the Phone Screen window keeps sound and Full screen in its header, and the keyboard shortcuts list on older libadwaita is read from the same file as the stock dialog.
- Update check (`src/update/`, `src/window/updates/`): once a day DeskLink fetches one signed manifest to learn whether a newer version exists and shows a popup when you open it, with how to update for the way you installed it (a command to copy, or the download page). It never downloads or installs anything and its request carries no identifier (a random install number is kept on this computer only, to decide your staged-rollout bucket, and is never sent); it does nothing in a build without an update address. Settings, Advanced has Check for updates, Check automatically, the channel and Skipped with Undo. Top-bar interface 11 adds the read-only `update_available`, `update_version`, `update_required` and `ShowUpdate()`.

**What it does**

- Phone screen on the desktop, with hardware H.264 where the phone supports it.
- Remote control of the computer's mouse and keyboard from the phone, only after you approve it.
- Shared terminals between phone and desk (the phone can start Claude Code or Codex), and a terminal
  window at the desk for each session.
- Phone notifications on the desktop, grouped by app, with replies and actions; clipboard sync both ways; text and link sharing.
- File transfer both ways, and a Bucket folder kept in step; contacts and calls on the computer; notes and
  snippets; media control both ways; the phone's microphone or sound here and this computer's sound there; Glide.
- Pairing by QR code or a six-digit code, no account. Optional session password, stay awake while a phone is
  paired, and 30 days of connection history.
- "Find anything" (Ctrl+K): one search over the actions, pages, phones, terminals, recent files, notes, snippets,
  clipboard history, contacts and settings.
- The GNOME top-bar menu is the complete remote for a paired phone (what is happening now first, four large
  tiles, plain offline and empty states). Top-bar interface 11.

- Send to phone in the file manager: Files shows a top-level "Send to phone" when python-nautilus is installed (otherwise Scripts > "Send to <phone>"), Nemo a top-level action for one phone, Dolphin a submenu for files and folders. Every refusal (folders, network or trash locations, missing or unreadable files, more than 500 files) is now shown as a notification instead of being silent; a phone that is not connected says its files wait. Settings > Files > "Show Send to phone in the file manager" (on by default) turns all of it off and removes every file it wrote; `desklink --remove-integration` does the same for a package's post-removal hook. In a Flatpak, Settings shows the commands to copy.
- Security: the send-files action re-checks every path when it runs (ordinary readable file, never DeskLink's own keys or state), accepts at most 500 files per request and 5 requests per 10 seconds.

**Connection**

- A ready phone that goes silent shows "Checking connection…" on every surface after 4 s; the desk probes after
  2 s and decides on corroborated evidence (8 s on both paths); the phone tells the desk when it is about to leave
  (Wi-Fi off, airplane mode, service end, network lost); a click on a quiet phone checks first and says
  "Can't reach <phone>" at once; background sends wait for the phone instead of being lost.
- Pairing from the phone now brings the connection up by itself; an unpair the phone never heard is answered
  the next time it connects.
- A finished transfer whose completion was lost is answered, not received twice.
- Reconnecting: a late old worker no longer ends a newer connection; features sent while the link is quiet keep their
  order; a responder phone with a live LAN link asks the desk to offer after 20 s of silence (at most every 30 s,
  doubling to 5 min), and the desk answers by offering and clearing "Can't reach".

**Look and feel**

- Home: a Notes card with the newest notes, New note and quick-add; two balanced columns on a big window;
  Everything DeskLink does in two columns; a calm Home while the phone is away.
- A narrow sidebar rail between the overlay and 1000sp; Files, Notes, Terminals, Contacts and Settings use a big
  window (the chosen contact, or the page list, beside the open one).
- Keep awake is off for new installs and holds the computer awake only while a phone is connected.
- Ctrl+F searches the current page; Ctrl+K stays the global search.
- Sentence-case Insert menu rows and "New note"; right-to-left readouts (terminal size, round trip) read correctly.

**Security and robustness**

- Pairing pins each device's certificate; unpaired links are capped per network; the listener serves private,
  link-local, unique-local and carrier-NAT (100.64.0.0/10, for hotspots and Tailscale) sources, and loopback;
  anything else is dropped before a byte is read. SECURITY.md says where the secrets are kept and that the
  Flatpak build is not a sandbox (shared terminals need host access). The relay's images are pinned and its TURN
  secret no longer sits on a command line. The debug-only verbs module is compiled out of release builds.
- One cleanup for every unpair, from either side: addresses, sync state, liveness, per-phone choices and open
  sessions are forgotten together.
- Hardening from the audits: config forward-compatibility, notes ancestors, bounded image decoding, private file
  modes, session-password binding, thumbnail markers, log caps.
- The Flatpak, CI and releases: checks run before a release is built, actions are pinned, `deny.toml` checks
  licences and advisories, THIRD_PARTY_LICENSES ships with the app.

**Not included** (removed before this release): browsing the phone's files, the presentation remote, Bluetooth,
run commands, automations, the drawing pad, the webcam and system volume.

Version 0.3.0 matches the Android app (0.3.0, versionCode 20300).
