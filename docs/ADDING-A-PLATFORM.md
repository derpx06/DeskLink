# Adding a platform (Windows, macOS)

DeskLink's desk app runs on Linux (GTK) and Windows (`windows/`, a native window on `engine/`; its interface is `docs/ENGINE-API.md`). The Mac's (`macos/`, `docs/MACOS.md`) is written the same way and waits for its first run on a Mac. This page is the checklist for a port: what to write, what to reuse, what to advertise, how to package and how to check it. It follows the readiness restructure (`docs/READINESS-SCAN.md`); the Linux app itself is unchanged by it.

A port needs **a new UI plus OS adapters**. The engine (pairing, links, WebRTC negotiation, features, files, notes, terminals' wire) is reused as it is.

## What is reused

| Layer | Where | Port work |
|---|---|---|
| Core logic: the `desklink-core` crate (packets, pairing QR, introductions, wire binding, caps data, permissions model, remote-session and file and terminal protocols, folders model, notes model/merge/wire, neutral screen and audio request types) | `core/` (its `src/lib.rs` header lists every module) | none; its own crate, so it cannot import the app; guarded to stay free of UI and OS code. A port depends on it with `desklink-core = { path = "core" }` |
| Engine | `src/device_links/` | none for the logic; OS calls go through `Platform` and `PeerBackend` |
| Shared fixtures | `testdata/*.json`, `../protocol/check-fixtures.sh` | none |
| UI | `src/window/`, `src/application/` (GTK4, libadwaita) | **new UI**; talk only to `DaemonHandle`, `DeviceView`, `DaemonEvent` |

The UI boundary is enforced: only `window/`, `application/`, `main.rs` and the listed glue may import GTK (`readiness_guards::only_window_and_the_gtk_glue_import_gtk`). A new toolkit replaces those, not the engine.

## Adapters to implement

All traits live in `src/platform/services.rs` (read the doc comment of each: it is the contract). The Linux adapters are in `src/platform/linux.rs`; `src/platform/fake.rs` has test fakes to copy from. The set is built once by `Platform::current()` (each system gives its own `adapters()`: `platform/linux.rs`, `engine/src/os/<system>/platform.rs`): the daemon is handed it and every other caller asks `Platform::current()`, so no OS call is reached any other way (`readiness_guards::os_services_are_reached_through_the_platform_except_the_allowlist`, whose allowlist is empty).

| # | Trait | What the OS must do | Linux adapter uses | Windows hint | macOS hint |
|---|---|---|---|---|---|
| 1 | `Capture` | say which screen halves it can do (`share` encode, `view` decode and show); say whether a virtual monitor is possible | GStreamer element probe, portal | Desktop Duplication / Windows.Graphics.Capture; no virtual monitor | ScreenCaptureKit; no virtual monitor |
| 2 | `InputInjector` | take a peer's pointer and keys after the person approves; `preauthorize` ahead of time. The live per-share session is the existing `DesktopSession` trait | RemoteDesktop portal, EIS, XTEST | `SendInput` (UIPI limits apply) | `CGEvent` with the Accessibility permission |
| 3 | `Clipboard` | tell if the clipboard holds a password; place text and a PNG a peer sent | arboard, GTK, password manager target hints | clipboard format `ExcludeClipboardContentFromMonitorProcessing` | `org.nspasteboard.ConcealedType` |
| 4 | `Notifier` | watch other apps' notifications for mirroring (if the OS allows), say why not, close one | bus monitor on `org.freedesktop.Notifications` | UserNotificationListener (needs consent) | not possible without private API: say why via `unavailable` |
| 5 | `Power` | hold a "do not sleep" request; dropping the guard releases it | logind inhibitor | `SetThreadExecutionState` / power request | `IOPMAssertion` |
| 6 | `LockControl` | `locked`, `idle_hint`, `lock`, `unlock`, `watch_resume` (main thread) | logind session | `LockWorkStation`, session notifications; unlock is usually not allowed: return `Err` | `CGSession`; unlock not allowed |
| 7 | `Pty` | own the shell sessions of shared terminals (`start_watch`, `start_server`) | `device_links/pty/` (forkpty, a detached host) | ConPTY host | `forkpty` host (the Unix code mostly carries over) |
| 8 | `Media` | list and control local players, pause and resume them for a call | MPRIS | System Media Transport Controls | MediaRemote is private: ask Music and Spotify by Apple events |
| 9 | `Tray` | show an indicator with a menu; `hosted()` says if it is really visible | StatusNotifierItem + dbusmenu | `Shell_NotifyIcon` | `NSStatusItem` |
| 10 | `PeerBackend` | the WebRTC connection: offer/answer, ICE, the data channels (`WebRtcChannel`), selected path, screen and audio tracks. `create_peer` in `src/device_links/webrtc/peer_backend.rs` is the one place a backend is chosen | `webrtcbin` (`DesktopWebRtcPeer`) | libwebrtc or GStreamer on Windows | GStreamer |

Rules for every adapter:

* No panic on a missing facility: return `None`, `false` or `Err(words for the person)`. The words show in Settings.
* Do not change timings, threading or error handling the contract states. The latency contract (RTP continuity, TWCC, the SDP without `a=ssrc`, the colour rewrite, the fixed frame clock) lives in `PeerBackend`'s implementation; a new backend must meet the numbers in `docs/ARCHITECTURE.md` section 9.2 and be measured the way `CLAUDE.md` describes.
* A trait is `Send + Sync`; only `TrayHandle` and `LockControl::watch_resume` are main-thread.
* Add a fake or reuse one from `fake.rs` and a test through `Platform`.

Not behind a trait (Linux code the port replaces or stubs): the lock-screen implementation `desktop_env.rs` (locker programs, screensavers: the `LockControl` adapter's richer sibling); the screen-share session start in `share_worker.rs` (portal or X11: it builds a neutral `ScreenSource::approved(handle, ...)` or `WholeScreen`, and the backend turns it into its own source); GTK imaging helpers (`thumbnails.rs`, `media_art.rs`, `daemon/clipboard.rs` pixbuf encode: the `GTK_ALLOW` list); `send_to` (file-manager menus); autostart and the GNOME top-bar extension. Glide and the GNOME extension are simply not advertised on another OS.

For a `PeerBackend` the screen and audio calls take `core::media` types, never a PipeWire fd or a GStreamer description: `ScreenSource::Approved { handle, stream_id, serial, virtual_size }` carries an opaque handle only the backend that made it can read, `ScreenSource::WholeScreen` means "read the whole screen yourself", and `ScreenRequest`, `AudioOutput`, `AudioSource` are plain values.

## Which caps an OS advertises

A peer decides what it offers the user from this computer's `caps` (identity packet) and its packet lists, never from the device type. A feature the OS cannot do is **not advertised**, and the peers grey it with the reason; nothing else is needed.

Four things have no packet type or half of their own to leave out, so an OS that lacks them **says so** in `caps` (`core/src/caps.rs`; `Caps.kt` on Android). Absent means "as before", so older builds keep working:

| String | The computer cannot | The peer |
|---|---|---|
| `extend.none` | be a second screen (Extend) | greys Extend, starts in Mirror |
| `mic.none` | use the phone as its microphone | greys the microphone row |
| `unlock.none` | be unlocked by the phone | never asks, greys Unlock |
| `dnd.none` | follow the phone's Do Not Disturb | greys the row |

The adapter lists them in `Platform.lacks`.

| Cap | Advertise when |
|---|---|
| `screen.share` | `Capture::screen_halves().share` |
| `screen.view` | `Capture::screen_halves().view` |
| `control.host` / `keepawake.host` | `InputInjector::available()` / `Power` works |
| `unlock.host` | `LockControl::unlock` can work and the person turned it on |
| `terminal.host` | `Pty` works |
| `glide.send` | the OS can capture and forward its pointer (Linux GNOME only today) |
| `media`, `clipboard`, `notify.*`, `files`, `notes` | derived from the registered packet lists (`features/registry.rs`); remove a type from the lists and the cap disappears |

Add the OS's own `cfg` where `device_links/caps.rs` (`compute_local`, which feeds `core::caps::local_caps` the registry lists and `Capture::screen_halves`) and `features/registry.rs` build the lists. Never add a branch on `device_type` strings: the guard `nothing_branches_on_device_type_strings_but_the_allowlist` fails.

## Identity and storage

The frozen identifiers (`org.desklink.mobile`, `derx06.desklink.com`, the `desklink` executable, the `~/.config/desklink/` storage root) belong to Linux. A new OS picks its own config root (Windows `%APPDATA%\DeskLink`, macOS `~/Library/Application Support/desklink`) behind `config::` and keeps the file formats unchanged. `src/config.rs.in` and meson are Linux packaging; a port gets its own build file and does not touch them.

## Packaging and signing

* Windows (done: `windows/`): an Inno Setup installer for one person, no administrator needed; signing is still open; it brings GStreamer along; the firewall rule for TCP 1716-1764 and UDP 1716 is asked for on Home; autostart through the Run key.
* macOS (written, `macos/bundle.py`): an app bundle and an image for each processor, GStreamer in it; a Developer ID signature, the hardened runtime and notarising when the credentials are there, ad hoc without (`docs/MACOS.md`, Signing); autostart through `SMAppService`.
* Both: updates use the existing signed-manifest check (`docs/UPDATES.md`); the install source tells the person what to do and never installs by itself.

## Running the shared fixtures and checks

```sh
cd DeskLink
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                # the app, including the fixtures under testdata/
cargo test --manifest-path core/Cargo.toml   # the core crate and the fixtures that need nothing of the app
(cd core && cargo fmt --check && cargo clippy --all-targets -- -D warnings)
cargo test readiness                      # the boundary guards
../protocol/check-fixtures.sh             # the desk and phone copies equal the workspace master
```

The fixtures (`testdata/*.json`: packet types, envelope, QR payload and proof, introductions, permissions, file-lane bodies, bucket version vectors, ...) are read by tests in the core and engine modules and must pass unchanged on the new OS; the phone runs the same files (`./gradlew testDebugUnitTest`). The two-peer WebRTC and screen tests run against the backend you provide: they are the acceptance test for a `PeerBackend`.

## Done means

1. `cargo test` green on the new OS with the same fixtures.
2. Every trait above implemented or deliberately returning "not available" with words.
3. The UI shows every feature the caps allow and greys the rest with the reason from the peer's caps.
4. Latency measured on a real device pair (the stopwatch method in `CLAUDE.md`), not only unit tests.
