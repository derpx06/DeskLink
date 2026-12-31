# DeskLink for Mac

A native window (Swift, SwiftUI and AppKit, in `macos/`) on the engine the Linux and Windows apps run too (`engine/`, Rust,
built as `libdesklink_engine.dylib`). How they talk: [`ENGINE-API.md`](ENGINE-API.md). macOS 14 (Sonoma) or newer, on Apple
silicon and Intel.

**State, 31 December 2026: written, not yet run.** No Mac was at hand. What was checked, and how, is under
[What was tested](#what-was-tested); until the first pass through the [checklist](#the-first-mac) nothing here is known to work
on a Mac.

## How it is built up

| Here | What it is |
|---|---|
| `macos/Sources/CDeskLink` | The engine's six functions as a C header |
| `macos/Sources/DeskLinkModel` | The shapes of what the engine says, and all that can be worked out without a window. Has the tests |
| `macos/Sources/DeskLink/App` | The engine's owner (`Desk`), what the window shows (`Shell`), menus, menu bar icon, notifications, dialogs, a device's screen |
| `macos/Sources/DeskLink/Pages`, `Views`, `Notes`, `Terminals` | The pages and what they are made of |
| `macos/Sources/DeskLink/Look` | Colours, type, the backdrop, small parts |
| `macos/bundle.py` | Builds the engine and the app, puts GStreamer in, signs, makes the image |
| `engine/src/os/macos` | What only a Mac needs of the engine, a file for each thing |

The rules are the Windows app's: the engine decides, the window draws. What cannot be done is a "need" of the engine's with its
reason and, where there is one, the button that mends it. The engine speaks on its own thread; the window takes it on the main one.
Calls that can take a while go through `desk.later`, never on the main thread.

### Choices, and why

| Choice | Why |
|---|---|
| macOS 14 at least | ScreenCaptureKit with sound, `SMAppService` and Swift's `@Observable` are all there and need no second way of doing it |
| ScreenCaptureKit, handed to GStreamer (`capture.rs`) | GStreamer's own source uses an interface Apple has given up, has no sound, and does not say why there is no picture |
| A device's picture in an `AVSampleBufferDisplayLayer` | macOS scales and colours it itself; no OpenGL, no window of GStreamer's |
| Software VP8 to send, OpenH264 and VP8 to show | The same as on Windows and Linux. The `applemedia` part is left out: with it GStreamer could pick another decoder than the one that was measured |
| AppKit's older text system (TextKit 1) for notes | Only there can Markdown's marks be hidden sign by sign while the text stays plain |
| AppKit owns the windows, SwiftUI draws in them | Closing hides the window and DeskLink goes on in the menu bar, which SwiftUI's own windows make hard |
| Keys in the login keychain only for an app signed by Apple's certificate | An unsigned build is a new app to the keychain each time and would ask for the password after every update. Such a build keeps the key in a file only the user can read, as on Linux |
| One image for each processor | Half the download, and each is started on its own kind of Mac in CI |
| Locking by Control-Command-Q, then by switching the display off | There is no public call. DeskLink looks whether the Mac did lock, and says so if not |

### Where things are kept

`~/Library/Application Support/desklink` (settings, pairings, notes), `~/Library/Caches/desklink` (GStreamer's list of parts),
`~/Downloads` for what is received unless another folder is chosen. The bundle's identifier is `derx06.desklink.com`; it must not
change: macOS ties every permission to it.

## Building

Needs Xcode 16 or newer, Rust 1.85 or newer, Python 3, and GStreamer's two packages for macOS
([runtime](https://gstreamer.freedesktop.org/data/pkg/osx/1.28.10/gstreamer-1.0-1.28.10-universal.pkg) and
[development](https://gstreamer.freedesktop.org/data/pkg/osx/1.28.10/gstreamer-1.0-devel-1.28.10-universal.pkg)).
[`.github/workflows/macos.yml`](../.github/workflows/macos.yml) is the exact recipe, with their checksums.

```sh
macos/bundle.py            # macos/build/DeskLink.app and macos/build/DeskLink-VERSION-ARCH.dmg
macos/bundle.py --no-dmg   # only the app
```

It ends with a check that everything in the app finds everything it needs in the app, for this processor and macOS 14.

Tests:

```sh
set -a; eval "$(macos/bundle.py --environment | sed 's/=\(.*\)/="\1"/')"; set +a
cargo test --locked --manifest-path engine/Cargo.toml
DESKLINK_ENGINE=$PWD/macos/build/engine swift test --package-path macos
```

### Signing

Without anything set, the app is signed "ad hoc". It runs, but Gatekeeper stops it on another Mac (System Settings, Privacy &
Security, Open Anyway), and macOS forgets the permissions with each new build. For a release:

| Variable | What it is |
|---|---|
| `DESKLINK_SIGN_IDENTITY` | The name of a "Developer ID Application" certificate in the keychain |
| `DESKLINK_NOTARY_KEY`, `DESKLINK_NOTARY_KEY_ID`, `DESKLINK_NOTARY_ISSUER` | The file (`.p8`), id and issuer of an App Store Connect API key |

Both need a membership of the Apple Developer Program. None of it belongs in the repository. CI signs ad hoc and publishes nothing.

## What works

"Written" means: the code is there and complete, and no Mac has run it yet.

| Feature | On a Mac |
|---|---|
| Pairing by QR code and by six digits, both confirming | Written |
| Files both ways, drag and drop, the Bucket, Finder's Services menu | Written |
| Notes, reminders, snippets, shared clipboard (text and pictures) | Written. Passwords that say so (`org.nspasteboard.ConcealedType`) are not shared |
| The phone's notifications here, with replies and buttons | Written. A message sent before the last quit cannot be answered |
| Calls: answer, decline, text back, dial, contacts | Written |
| A device's screen here, with mouse, keyboard and sound | Written |
| This Mac's screen on a device, controlled from it | Written. Needs Screen Recording, and Accessibility for control. The lock screen and protected films stay black: macOS gives them to nobody |
| This Mac's sound and microphone on a device | Written |
| Glide: this Mac's mouse and keyboard on a device | Written. Needs Accessibility. Off until switched on |
| Shared terminals | Written |
| What plays: Music and Spotify on this Mac; the device's media in Now Playing | Written. macOS shows other players to no app |
| Lock this Mac, ring it, keep it awake, join the device's Wi-Fi | Written. A closed MacBook sleeps unless it has power and a display |
| Start at login, updates (told, never installed by itself) | Written |

| Not on a Mac | Why |
|---|---|
| This Mac's notifications on the device | macOS lets no app read another's notifications |
| Unlocking with the device | macOS lets no app open its lock screen |
| A device as a second screen (Extend) | There is no public way to add a display |
| The device's microphone as this Mac's | It would need an audio driver of its own |
| Following the device's Do Not Disturb | There is no public way to read or switch Focus |
| Calls through this Mac by Bluetooth | Not written; not on Windows either |
| Full control (administrator prompts, lock screen) | macOS keeps those from every app |
| The phone's keyboard coming up by itself in a text field | Not written; not on Windows either. The keyboard button does it |

Each of these is told to the device as well, which then greys it with the reason, or is said where the switch would be.

### Keys

* From a device, Control, Alt and Super arrive as Control, Option and Command: a shortcut typed on the phone is the Mac's own.
* Glide sends Command as the device's Meta key. Command-Escape brings the pointer back.
* In a terminal, Option types what macOS has on it (as in Terminal); with an arrow or another named key it goes along as Alt.
* In a device's screen, Command-C, X, A and Z press Control with that letter there; Command-V types what is copied here.

## Permissions

macOS asks once for each, and the person can change them any moment in System Settings, Privacy & Security. DeskLink's own page
(Settings, Permissions) shows how each is now, and changes at once when it is given.

| Permission | For |
|---|---|
| Local Network (macOS 15 and newer) | Finding and reaching devices. Without it nothing works |
| Notifications | Showing the device's |
| Screen & System Audio Recording | Showing this Mac's screen, and its sound, on a device. macOS may want DeskLink opened again after it |
| Accessibility | A device's mouse and keys here, Glide, locking |
| Microphone | Only while it is shared |
| Automation (Music, Spotify) | What plays, and its buttons. Asked when one of them is running |

## What was tested

See the commit's date; this list is only true for the code as it was then.

| What | How | Result |
|---|---|---|
| Swift model (`DeskLinkModel`) | Compiled and its tests run on Linux with Swift 6.4 | passes |
| The rest of the Swift app | Type-checked on Linux with Swift 6.4 against rough stand-ins for SwiftUI and AppKit, written by hand for this. That finds wrong names in our own code; it says little about Apple's, so **CI is its first real compiler** | passes |
| The engine for Mac | `cargo check` for `aarch64-apple-darwin` and `x86_64-apple-darwin` on Linux: types and borrows, no linking, no running; its tests are compiled the same way and **not run** | passes, also under clippy (warnings only) |
| The Linux app after the changes to shared code | `cargo clippy -D warnings`, `cargo test` (2,719 tests, with a private X server) and the core crate's own tests | passes |
| The Windows engine after the same changes | `cargo check` for `x86_64-pc-windows-gnu` on Linux, no linking, no running | passes |
| The bundle's libraries | `bundle.py` run on Linux with LLVM's tools on GStreamer's real packages, a stand-in for the engine | whole, for both processors |
| Everything a person sees or does | Not at all | open |

## The first Mac

In this order; each step needs the ones before. Write down the macOS version and whether it is Apple silicon or Intel.

**Start**
1. Open the image, drag DeskLink to Applications, open it (ad hoc: Privacy & Security, Open Anyway). The window comes up within
   some seconds, with the welcome page and the serif letters in its title.
2. macOS asks about Notifications, and about the local network on macOS 15 and newer. Allow both. Settings, Permissions shows each
   as it is, and changes within a second or two when it is switched in System Settings.
3. Refuse the local network, open DeskLink again: Home must say what is wrong and offer the way to System Settings.
4. Close the window: DeskLink leaves the Dock, stays in the menu bar, says so once. Its menu bar panel opens and closes. Open
   DeskLink again from Applications: the same window comes.
5. Light and dark, both live; Increase Contrast; Reduce Motion; VoiceOver through Home, Notes and the pairing question.

**Pairing**

6. By QR code. Then unpair, and pair by code from the phone, and again from the Mac: both show the same six digits, and it pairs
   only after both said yes. "Pair" on a request that is waiting only shows it again.
7. Sleep and wake the Mac; change the Wi-Fi; lock the phone for ten minutes: it comes back by itself each time.

**Daily things**

8. Files both ways: small, 2 GB, twenty at once; drop on the window, on the menu bar panel; Finder's right-click, Services,
   Send with DeskLink. Quit in the middle and open again: it goes on.
9. Clipboard: text and a picture both ways. Copy a password from a password manager: it must not arrive.
10. Notifications: reply, a button, dismiss on either side. Ring the Mac from the phone, and the phone from the Mac.
11. A call: the bar, Answer, Decline, a text back.
12. Notes: headings, lists, a to-do ticked by a click, a table, code, a photo pasted and dropped, a file; undo and redo; a word typed
    with a dead key and with a Japanese or Chinese input method; the same note changed on the phone while it is open here. Look for
    marks that show, or a caret that jumps.
13. A terminal: `ls`, `vim`, `htop`; box lines without gaps; choose and copy; scroll back; paste three lines (it asks); a key held
    down repeats; open it on the phone at the same time. "Open in a terminal window" opens Terminal.

**Screens**

14. The phone's screen here: picture, colours beside the phone, sound, tap, long press, swipe, wheel and trackpad (is a line a line?
    `ScreenStage.units`), right-click is Back, typing, Command-V, full screen, turning the phone.
15. This Mac's screen on the phone. The first time macOS asks for Screen Recording: is the picture there after the restart macOS
    wants? A second display; a Retina display: does a tap land where the finger is, in all four corners? Scrolling
    (`SCROLL_POINTS` in `input.rs`). Dragging a window. Stop from macOS' own menu bar item: the phone must say it ended.
16. Typing from the phone, with umlauts and emoji, on a German or French layout; shortcuts with Command. A password field: macOS
    may hold back keys there.
17. Sound of this Mac on the phone, also when nothing plays for a minute. The microphone (it asks).
18. Lock from the phone, with the Control-Command-Q shortcut on and switched off in System Settings. After the lock: does the share
    go on without rebuilding itself, and come back when unlocked?
19. Glide on: the pointer leaves at the edge, stays hidden and still here, and comes back at the same height. Command-Escape.
    Command-Tab and Mission Control must not get through while it is away. Quit DeskLink while the pointer is away: mouse and
    keyboard must be free at once.

**The rest**

20. Music and Spotify: what plays shows on the phone, and its buttons work (macOS asks once for each). The phone's music in Control
    Centre, Now Playing; the keys on the keyboard.
21. Start at login on, log out and in: only the menu bar icon comes. Switch it off in System Settings: DeskLink shows it off.
22. Join the phone's hotspot from the Mac.
23. Keep awake, with the lid open for an hour.
24. Log out with a note open that was just typed in: the words are there afterwards.
25. Activity Monitor after a day: memory steady; under 1 % of the processor with nothing going on.

**With a certificate**

26. `DESKLINK_SIGN_IDENTITY` set: the app still finds all its parts (the hardened runtime is on now), shares its screen and sound,
    asks Music. Install a newer build over it: the permissions stay, and there is no keychain question.
27. Notarised: opens on a Mac that has never seen it without any detour.
