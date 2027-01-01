# Changelog

## 0.4.1 (beta)

Smoother screen sharing, a new icon and a round of fixes. Works with 0.4.0 on the computer.

- A new app icon, in DeskLink's own colours.
- Steadier sharing on weak Wi-Fi, and a short Wi-Fi drop no longer ends a share, also with this device's sound on.
- The keyboard opens when needed: only for a tap in a text field on the computer.
- Pairing shows the code on a phone on its side and in a split screen.
- Search always shows its best match first.
- Files carry on after a bad moment: a step that did not get through is tried again.
- The find bar in a note leaves room for the words on a narrow phone.
- About is easy to find, with links to star DeskLink or help build it.

## 0.4.0 (beta)

Safer pairing, home-screen widgets in the app's own look, and a round of polish. Update DeskLink on the computer too: pairing by
code needs 0.4.0 on both.

- Polish: touch feedback in the shape of what is touched (chips, terminal and desk keys, cards, rows), a light vibration when you choose something, one outline and one divider style for every list, switches that stay readable on the accent in dark, and text in empty pages that breaks into even lines. "Reduce motion" turns the movement off.
- Moving files, on Files and Home, are rows of one card: arrow, name, percent, a thin bar, how it travels and a small cross; grey while paused.
- Clearer states: an unavailable computer screen card is quiet instead of bright, "Keep awake" shows off when it is off at the computer, a finished terminal has Restart on its card, an empty Your devices page has a button to pair, and saved addresses say "Answered in 4 ms" or what to check.

## 0.3.0 (beta)

The first public release. It works and is still being shaped; please report problems. LAN only: the
away-from-home relay is built but switched off. The version number is independent of `versionCode` (20300),
which only ever goes up.

- Needs Android 7.0 (API 24) or newer; Android 6.0 is no longer supported.
- Settings in six sections, the same as on the computer: This device, Sharing, Screen and control, Privacy and security, Updates and Advanced, as flat rows; every setting is still there, the update controls moved from About to Updates, and the first section is called "This device" (not "This computer"; the computer app uses the same name).
- Before Android asks for the camera, notifications, microphone, contacts, phone calls, location or saving files, DeskLink says why in one line and what it will and will not do, with Continue and Not now (and Open settings once Android has answered without asking). Not now is not asked again in the same session. Not primed on purpose, because they have their own explanation or settings page: battery exemption, Accessibility, notification access and Do Not Disturb access.
- Find my phone is now a full-screen call-style screen when DeskLink is in front: pulsing rings, "Ringing from <computer>", Stop ringing and Found it; it closes when the computer stops or after a minute. With another app in front or the screen off the ring is a heads-up alarm notification with Stop ringing and Found it buttons (not a call notification, and no full-screen intent). Showing the full screen over other apps and the lock screen is a documented option for a sideloaded build only (docs/PLAY_DATA_SAFETY.md), not built.
- Sheets, dialogs and first-run screens in the same flat style: the update sheet, computers, unlock, unpair, share and accessibility dialogs, the tour (four steps), welcome, setup and checklist (each permission has one Allow button or an On label), scan and pairing screens, the guide and About. Nothing was removed.
- The last system dialogs, toasts and old-style screens are in the same flat style: consent and confirm dialogs (contacts, encryption, Quick Settings tiles, location, screen and sound asks), messages as a flat bar, and the address list, trusted networks and notification apps as new screens (same saved settings); the foreground notification reads "Connected to A, B".
- Desk screen and Insert from phone in the same flat style: the screen's bars, notices and keys use the dark theme colours (still dark in both themes), the toolbar wraps on narrow screens, the computer's name and its words are never cut at large text, and Insert from phone lays out beside the picture on a short screen.
- Update prompts. When you open DeskLink, a sheet tells you if a newer version is available, with what changed and the
  right way to update for how you installed it (Google Play, F-Droid, a GitHub download). Not now, skip a version, or turn
  it off in Settings > Updates. DeskLink checks once a day (on Wi-Fi by default) for one signed file and sends nothing about
  you: the request carries no identifier (a random install number stays on this phone only to decide your rollout bucket and is never sent). It never downloads or installs anything by itself. Beta builds follow the Beta channel. Settings > Updates has Check for updates, Check automatically, Only on Wi-Fi, the channel and Undo for a skipped version. The
  computer's row says when its DeskLink is a different version.
- A new look: Material 3 colours and shapes, a full-width navigation bar, tonal buttons and chips, with a high-contrast palette.
- Home: a compact header with three equal buttons, eight one-tap quick actions, a Recently list, and a full-screen All actions list (search, six groups) that holds everything DeskLink does.
- Files: the running transfer is a slim card that stays on top, the Bucket is one row with a preview of its newest items, files are flat rows grouped by day, and the Bucket screens and notices use the same flat style.
- Notes and Terminals: flat lists. Notes are rows with a time and a one-line preview (pinned first, New in the header, the editor says where a note is saved); snippets copy with one tap; terminals are rows with where they run, their size and a status pill, with New terminal as the first row; the terminal screen uses the design colours and its key row fades where it scrolls.
- Connection: comes back by itself after sleep, a network change or a restart; says clearly when it cannot.
- The Bucket: one folder kept in step with the computer, two folders deep, with progress and resume; a failed
  listing is never read as "everything was deleted"; names that differ only in capitals are not synced.
- Files: transfers that resume after a lost link and never arrive twice; a shared file keeps working after the share
  screen closes; "Send again" when Android no longer lets DeskLink read a file.
- Notes, snippets, contacts and calls on the computer (off until turned on); a call the computer asks for needs your
  Allow on the phone, and USSD/MMI codes are refused.
- Sound: the phone's microphone or sound on the computer, and the computer's sound on the phone, when you allow it.
- Glide: the computer's pointer and keyboard continue onto the phone.
- Accessibility on demand (sideloaded installs with `WRITE_SECURE_SETTINGS` granted once over adb): DeskLink's accessibility
  service is switched on only while the computer controls the phone, glides, types or locks it, and off again after a
  minute of no use, so payment and banking apps that refuse to run beside an enabled accessibility service work in between.
  Settings > Screen and control has "Keep accessibility off when not in use" (on by default). Without the permission nothing changes;
  the setup steps now say that such apps may refuse to run while it is on.
- Privacy: secret notifications are never sent, private ones go without text unless allowed; the pairing code, the
  session password and the computer's screen are excluded from screenshots and recents; accessibility has a plain
  explanation and consent first; the clipboard workaround that read the system log is debug-only; release builds
  log errors only.
- Security: other apps can no longer make the phone send to the computer unasked or read its private data; strangers on the
  Wi-Fi are limited like on the computer; unpairing forgets everything held for that computer.
- Home-screen widgets: computer status, quick actions (screen, files, clipboard, ring, lock), notes (titles hidden while the
  phone is locked), transfers and a new-terminal launcher (only where terminal access is on); they follow the wallpaper
  colours on Android 12 and newer and say plainly when the computer cannot be reached.
- Connection: tells the computer when it is about to leave (Wi-Fi off, airplane mode, service end, task removed,
  network lost) so the computer checks the link at once; the computer says "Checking connection…" and "Can't reach"
  within seconds.
- Settings and Terminals use a tablet / unfolded layout (the page list beside the page, sessions side by side).
- Typing into the phone through the editor's input connection, with a notice when no field is selected.
- Release builds are checked for the classes WebRTC looks up by name (the R8 guard).
- One phone / computer vocabulary in the app's words.
- Reconnecting: a phone that waits for the computer's offer asks it to offer after 20 s of silence on a live link (at
  most every 30 s, doubling to 5 min while it fails); a recovery that could not start no longer blocks the next one.
- Sentence case ("New note"); large-text layouts (Home quick actions two across from 1.2x text, the Notes empty state);
  right-to-left terminal readouts read correctly.
- The Terminals tab refreshes itself when Terminal access is turned on at the computer; the update sheet refreshes on
  first open.
- Removed: browsing the phone's files, the presentation remote, Bluetooth, run commands, automations, the drawing
  pad, the TV remote.
