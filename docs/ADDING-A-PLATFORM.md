# Adding a platform (Windows, macOS)

DeskLink's desk app is Linux only today. This page is the checklist for a port: what to write, what to reuse, what to advertise, how to package and how to check it. It follows the readiness restructure (`docs/READINESS-SCAN.md`); the Linux app itself is unchanged by it.

A port needs **a new UI plus OS adapters**. The engine (pairing, links, WebRTC negotiation, features, files, notes, terminals' wire) is reused as it is.

## What is reused

| Layer | Where | Port work |
|---|---|---|
| Core logic (packets, pairing QR, introductions; the pure set in `src/readiness_guards.rs` `PURE`) | `src/core/`, plus the pure modules named in `core/mod.rs` | none; guarded to stay free of UI and OS code |
| Engine | `src/device_links/` | none for the logic; OS calls go through `Platform` and `PeerBackend` |
| Shared fixtures | `testdata/*.json`, `../protocol/check-fixtures.sh` | none |
| UI | `src/window/`, `src/application/` (GTK4, libadwaita) | **new UI**; talk only to `DaemonHandle`, `DeviceView`, `DaemonEvent` |

The UI boundary is enforced: only `window/`, `application/`, `main.rs` and the listed glue may import GTK (`readiness_guards::only_window_and_the_gtk_glue_import_gtk`). A new toolkit replaces those, not the engine.

## Adapters to implement

All traits live in `src/platform/services.rs` (read the doc comment of each: it is the contract). The Linux adapters are in `src/platform/linux.rs`; `src/platform/fake.rs` has test fakes to copy from. Build the set once at start-up (`Platform::linux()` today; add `Platform::windows()` or `macos()` and choose in `Platform`'s constructor by `cfg`) and hand it to `DaemonHandle::start`.

| # | Trait | What the OS must do | Linux adapter uses | Windows hint | macOS hint |
|---|---|---|---|---|---|
| 1 | `Capture` | say which screen halves it can do (`share` encode, `view` decode and show); say whether a virtual monitor is possible | GStreamer element probe, portal | Desktop Duplication / Windows.Graphics.Capture; no virtual monitor | ScreenCaptureKit; no virtual monitor |
| 2 | `InputInjector` | take a peer's pointer and keys after the person approves; `preauthorize` ahead of time. The live per-share session is the existing `DesktopSession` trait | RemoteDesktop portal, EIS, XTEST | `SendInput` (UIPI limits apply) | `CGEvent` with the Accessibility permission |
| 3 | `Clipboard` | tell if the clipboard holds a password; place text and a PNG a peer sent | arboard, GTK, password manager target hints | clipboard format `ExcludeClipboardContentFromMonitorProcessing` | `org.nspasteboard.ConcealedType` |
| 4 | `Notifier` | watch other apps' notifications for mirroring (if the OS allows), say why not, close one | bus monitor on `org.freedesktop.Notifications` | UserNotificationListener (needs consent) | not possible without private API: say why via `unavailable` |
| 5 | `Power` | hold a "do not sleep" request; dropping the guard releases it | logind inhibitor | `SetThreadExecutionState` / power request | `IOPMAssertion` |
| 6 | `LockControl` | `locked`, `idle_hint`, `lock`, `unlock`, `watch_resume` (main thread) | logind session | `LockWorkStation`, session notifications; unlock is usually not allowed: return `Err` | `CGSession`; unlock not allowed |
| 7 | `Pty` | own the shell sessions of shared terminals (`start_watch`, `start_server`) | `device_links/pty/` (forkpty, a detached host) | ConPTY host | `forkpty` host (the Unix code mostly carries over) |
| 8 | `Media` | list and control local players, pause and resume them for a call | MPRIS | System Media Transport Controls | MediaRemote |
| 9 | `Tray` | show an indicator with a menu; `hosted()` says if it is really visible | StatusNotifierItem + dbusmenu | `Shell_NotifyIcon` | `NSStatusItem` |
| 10 | `PeerBackend` | the WebRTC connection: offer/answer, ICE, the data channels (`WebRtcChannel`), selected path, screen and audio tracks. `create_peer` in `src/device_links/webrtc/peer_backend.rs` is the one place a backend is chosen | `webrtcbin` (`DesktopWebRtcPeer`) | libwebrtc or GStreamer on Windows | libwebrtc |

Rules for every adapter:

* No panic on a missing facility: return `None`, `false` or `Err(words for the person)`. The words show in Settings.
* Do not change timings, threading or error handling the contract states. The latency contract (RTP continuity, TWCC, the SDP without `a=ssrc`, the colour rewrite, the fixed frame clock) lives in `PeerBackend`'s implementation; a new backend must meet the numbers in `docs/ARCHITECTURE.md` section 9.2 and be measured the way `CLAUDE.md` describes.
* A trait is `Send + Sync`; only `TrayHandle` and `LockControl::watch_resume` are main-thread.
* Add a fake or reuse one from `fake.rs` and a test through `Platform`.

Not yet behind a trait (still Linux code the port must replace or stub; each is a `DIRECT_OS_CALLS` entry in `readiness_guards.rs` and shrinks as call sites move): the lock queries in `desktop_env.rs`, `glide/worker.rs`, `walk_away.rs`, `window/calls.rs`; player pausing in `calls.rs`; clipboard placing in the transfer, remote-session and packet paths; the screen-share session start in `share_worker.rs` (portal or X11); GTK imaging helpers (`thumbnails.rs`, `media_art.rs`); `send_to` (file-manager menus); autostart and the GNOME top-bar extension. Glide and the GNOME extension are simply not advertised on another OS.

## Which caps an OS advertises

A peer decides what it offers the user from this computer's `caps` (identity packet) and its packet lists, never from the device type. A feature the OS cannot do is **not advertised**, and the peers grey it with the reason; nothing else is needed.

| Cap | Advertise when |
|---|---|
| `screen.share` | `Capture::screen_halves().share` |
| `screen.view` | `Capture::screen_halves().view` |
| `control.host` / `keepawake.host` | `InputInjector::available()` / `Power` works |
| `unlock.host` | `LockControl::unlock` can work and the person turned it on |
| `terminal.host` | `Pty` works |
| `glide.send` | the OS can capture and forward its pointer (Linux GNOME only today) |
| `media`, `clipboard`, `notify.*`, `files`, `notes` | derived from the registered packet lists (`features/registry.rs`); remove a type from the lists and the cap disappears |

Add the OS's own `cfg` where `device_links/caps.rs` (`compute_local`) and `features/registry.rs` build the lists. Never add a branch on `device_type` strings: the guard `nothing_branches_on_device_type_strings_but_the_allowlist` fails.

## Identity and storage

The frozen identifiers (`org.desklink.mobile`, `derx06.desklink.com`, the `desklink` executable, the `~/.config/desklink/` storage root) belong to Linux. A new OS picks its own config root (Windows `%APPDATA%\DeskLink`, macOS `~/Library/Application Support/DeskLink`) behind `config::` and keeps the file formats unchanged. `src/config.rs.in` and meson are Linux packaging; a port gets its own build file and does not touch them.

## Packaging and signing

* Windows: an MSI or MSIX, Authenticode-signed; ship the GStreamer runtime (or the chosen WebRTC library); a firewall rule for TCP 1716-1764 and UDP 1716 (the LAN listener and discovery); autostart through the Run key.
* macOS: a notarised, hardened-runtime app bundle with a Developer ID signature; entitlements for network client/server and screen recording; the Accessibility and Screen Recording permissions are asked from the person on first use (the adapter's `Err` text says what to enable); autostart through a login item.
* Both: updates use the existing signed-manifest check (`docs/UPDATES.md`); the install source tells the person what to do and never installs by itself.

## Running the shared fixtures and checks

```sh
cd DeskLink
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                # includes the shared fixtures under testdata/
cargo test readiness                      # the boundary guards
../protocol/check-fixtures.sh             # the desk and phone copies equal the workspace master
```

The fixtures (`testdata/*.json`: packet types, envelope, QR payload and proof, introductions, permissions, file-lane bodies, bucket version vectors, ...) are read by tests in the core and engine modules and must pass unchanged on the new OS; the phone runs the same files (`./gradlew testDebugUnitTest`). The two-peer WebRTC and screen tests run against the backend you provide: they are the acceptance test for a `PeerBackend`.

## Done means

1. `cargo test` green on the new OS with the same fixtures.
2. Every trait above implemented or deliberately returning "not available" with words.
3. The UI shows every feature the caps allow and greys the rest with the reason from the peer's caps.
4. Latency measured on a real device pair (the stopwatch method in `CLAUDE.md`), not only unit tests.
