# READINESS scan (2026-11-24)

Read-only scan of `src/` (about 232 000 lines, 1 file per module counted once) taken before the readiness restructure. Goal of the restructure: change nothing visible in the Linux app, but make the code modular enough that a later Windows or macOS app needs a new UI plus OS adapters only.

Counts are matching lines per top-level module (`grep -E`, tests included, so read them as relative size, not exact). Re-run with the patterns in the first column.

## Counts by dependency kind

| Dependency | Where (lines) |
|---|---|
| GTK / libadwaita / gdk (`gtk::`, `adw::`, `gdk::`) | `window/` about 3 900 (its job); `remote_control.rs` 113 (a GTK window outside `window/`); `about.rs` 14; `link_glyph.rs` 13; `thumbnails.rs` 12; `daemon/clipboard.rs` 11; `media_art.rs` 9; `folders/worker.rs` 8; `theme_hint.rs` 7; `dnd.rs` 7; `glide/input_packets.rs` 6 (`gdk::Key`); and about 40 files with 1 to 5 lines, nearly all `gtk::glib`/`gtk::gio` used as the GLib re-export |
| glib / gio (`glib::`, `gio::`) | 32 files under `device_links/` (timers, `gio::File`, `Bytes`), `shell_dbus` 90, `tray.rs` 31, `send_to.rs` 49, `desk_notifications.rs` 48, `mpris.rs` 36; the rest is UI |
| GStreamer (`gst::`, `gstreamer_*`) | `device_links/webrtc/` 521 (peer_connection, screen, audio, ice, capture); `platform/` 22; `thumbnails.rs` 16; `media_art.rs` 14; `caps.rs` 2 |
| D-Bus (zbus, ashpd, `gio::DBus*`) | `webrtc/` 17 (portals), `tray.rs` 11, `shell_dbus` 9, `platform/` 7, `mpris.rs` 7, `dbus_names.rs` 6, `logind.rs` 5, `glide/` 5 |
| logind (`logind`, `login1`) | `desktop_env.rs` 19, `logind.rs` 17, `daemon/` 16, `platform/` 10, `glide/` 5, `unlock.rs` 4, `walk_away.rs` 3, `desk_features.rs` 3 |
| `Command::new` (Linux tools) | `daemon/` 6, `send_to/` 5, `pty/` 5, `window/guide.rs` 2, `update/` 2, `desktop_env.rs` 2, `window/calls.rs` 1, `tray.rs` 1, `webrtc/` 1 |
| Linux paths and env (`/run`, `/proc`, `/sys`, `XDG_*`, `WAYLAND_DISPLAY`) | `pty/` 24, `platform/` 19, `webrtc/` 15, `daemon/` 10, `send_to*` 13, `main.rs` 8, `window/terminal_view.rs` 5 |
| `libc` / `nix` | `pty/` 56, `signals.rs` 37, `webrtc/` 34, `eis.rs` 15, `daemon/` 13, `folders/` 11, `send_to/` 10, `desktop_env.rs` 10, `lan_scope.rs` 8 |

## Direction today

```
window/ (GTK) ──► DaemonHandle ──► daemon/ ──► features ──► FeatureTransport ──► webrtc/coordinator ──► peer_connection (webrtcbin)
```

This holds for the UI (the UI never touches the network, and `device_links/` never imports `window/`). It does not hold for OS services: the features and the daemon reach straight into portals, logind, D-Bus, GStreamer sources, arboard, `libc` and `Command::new`, so there is no seam where a Windows adapter could plug in. GTK leaks into `device_links/` only as the GLib re-export (`gtk::glib`, `gtk::gio`) plus three real exceptions: `glide` (`gdk::Key` in the key translation), `folders/disk.rs` (`gio::File` trash and URI), `daemon/clipboard.rs` and `media_art.rs` (pixbuf decoding).

## Pure-logic modules and their violations today

Pure modules (the guard in step 2): `packet.rs`, `caps.rs`, `permissions/{model,effective}.rs`, `webrtc/remote_session/message.rs`, `webrtc/file_protocol.rs`, `folders/model.rs`, `notes/{model,merge,wire}.rs`, `introductions/mod.rs`, `pairing_qr.rs`, `webrtc/terminal_protocol.rs`. Only `folders/model.rs` imports a UI crate (`gtk::glib::DateTime` to format a date); every other file is clean already, so the core extraction is cheap.

`deviceType` branching outside `peer_words`/icons: `caps.rs:160` (`is_phone_like`), `config/mod.rs:633` (replacement-candidate rule, laptop/desktop vs phone), `desk_menu.rs:102` (menu glyph). The `granted_device_types & 3` hits are portal device flags, not peer kinds.

## Size verdict

The tree is 232 kLOC; moving every OS-touching line behind a trait is several days. The highest-value subset, done in this order:

1. Guard tests with a shrinking allowlist (cheap, locks the direction).
2. OS-service traits with Linux adapters and fakes, one at a time, in this order of Linux code volume: Pty (about 6 kLOC, already `LocalSession`/`RemoteSession`), Capture, InputInjector, Clipboard (1.8 kLOC), Media, Notifier, Tray, Power, LockControl (small). Where a service is entangled with GTK or the GLib main loop the trait covers the call surface and the code moves unchanged behind it.
3. `PeerBackend` over webrtcbin: 521 `gst` lines across `coordinator`, `screen`, `audio`; a full trait would risk the latency contract, so this stops at a thin adapter boundary unless a clean cut shows up.
4. `core` as a module tree with `pub(crate)` boundaries, not a crate (the `gtk::glib` in `folders/model.rs` and the meson/`build.rs` resource handling make a workspace split a separate job).

## Move list

| What | From | To |
|---|---|---|
| Service traits and `Platform` | scattered | `platform/services.rs`, `platform/fake.rs`, `platform/linux/` |
| Lock/unlock | `device_links/logind.rs` | `platform/linux/lock.rs` behind `LockControl` |
| Keep awake | `device_links/daemon/power.rs` | `Power` |
| Notifications | `device_links/desk_notifications.rs` | `Notifier` |
| Clipboard I/O | `device_links/daemon/clipboard.rs` | `Clipboard` |
| MPRIS | `device_links/mpris.rs`, `phone_mpris.rs` | `Media` |
| Tray | `tray.rs` | `Tray` |
| Portals (pointer/keys) | `webrtc/remote_desktop_portal.rs`, `eis.rs` | `InputInjector` |
| Screen capture | `webrtc/capture.rs`, `virtual_display.rs`, `x11_desktop.rs` | `Capture` |
| PTY host | `device_links/pty/` | `Pty` |
| webrtcbin | `webrtc/peer_connection/` | `PeerBackend` adapter boundary |
| Pure modules | listed above | `core/` re-exports |
| `gtk::glib::DateTime` in `folders/model.rs` | model | a small `fn(i64) -> String` seam, then removed from the allowlist |
