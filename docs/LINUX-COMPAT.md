# DeskLink 0.3 on Linux: distributions and desktops

What builds and runs where, and what each feature does on each desktop. Rows
that cannot work say so in **Settings → Advanced → System check** and in
`desklink --check`, with the one step to fix them (`src/platform/`). Longer
background: `phone_connect/docs/LINUX-SUPPORT.md` and `DESKTOP-INTEGRATION.md`.

Checked 2026-11-15 and 2026-11-16. **R** = run (in a container of the distribution, or a
nested session on the author's machine), **T** = unit test with a faked desktop,
**C** = code reading only.

## Distributions

Each one (2026-11-16, phase 2.5): a Docker container of the distribution
(host network), its own packages installed from `packaging/` (Debian
`control` with `mk-build-deps`, the RPM spec's BuildRequires and Requires, the
PKGBUILD's depends), built with meson as an ordinary user (`cargo build
--release` inside, the distribution's own Rust), `meson install` into `/usr`,
the whole test suite as that user under Xvfb, `desklink --check`, then the
installed binary in a headless X11 session (Xvfb, a private D-Bus session bus,
no portal backend, no notification daemon, no tray, no window manager) holding
a copy of a paired desk's identity, connected to the Android emulator, and
every feature in the next table driven end to end. Evidence and screenshots:
`phone_connect/.tools/screenshots/p25-distro/INDEX.md`.

| Distribution | GTK / adw / GStreamer / VTE / glib | Rust | meson build | Tests (uid 1000) | `--check` | Feature smoke with a phone |
|---|---|---|---|---|---|---|
| Ubuntu 24.04 LTS | 4.14 / 1.5 / 1.24 / 0.76 / 2.80 | 1.85 (`rustc-1.85`) | yes, 4.5 min R | 1672 of 1673, then all after the GStreamer 1.24 fix below R | exit 0 R | all R |
| Ubuntu 26.04 LTS | 4.22 / 1.9 / 1.28 / 0.84 / 2.88 | 1.93 | yes, 4 min R | 1675 of 1675 R | exit 0 R | all R |
| Debian 13 | 4.18 / 1.7 / 1.26 / 0.80 / 2.84 | 1.85 | yes, 4.5 min R | 1675 of 1675 R | exit 0 R | all R |
| Fedora 45 | 4.24 / 1.10 / 1.28 / 0.84 / 2.90 | 1.99 | yes, 3 min R | 1675 of 1675 R | exit 0 R | all R, installed with no H.264 decoder: the desk offers VP8 only and the phone's screen still shows |
| openSUSE Tumbleweed (20261111) | 4.24 / 1.10 / 1.28 / 0.84 / 2.90 | 1.99 | yes, 3.5 min R | 1675 of 1675 R | exit 0 R | all R; H.264 through `openh264dec` (libav is Packman-only) |
| Arch (2026-11-16) | 4.24 / 1.10 / 1.28 / 0.84 / 2.90 | 1.100 | yes, 3.5 min R (exactly the PKGBUILD's depends) | 1675 of 1675 R | exit 0 R | all R |

The smoke, on each: feature-ready over WebRTC; a phone notification listed
on the desk; clipboard both ways; 100 MiB both ways with matching SHA-256 (the
received file in `~/Downloads`); a shared terminal started at the desk (xterm
running `desklink --attach-terminal`), listed on the phone and typed into from
it; a contact added on the phone reaching the desk; ring, nudge and a link both
ways; the phone's screen shown in the Phone Screen window; the app restarted
and feature-ready again in about 3 s. The emulator encodes its screen as VP8
(no hardware H.264), so the desk's H.264 receive chain was run through the unit
test that feeds it an x264 stream, where the distribution ships x264.

Found and fixed in these runs: GStreamer 1.24 keeps the phone's receiver
report on the phone's RTP source, so a reopened desk share never raised its
bitrate on Ubuntu 24.04; without `xdg-user-dirs` (a bare window manager, a
minimal install) received files went to a hidden state folder and the Open
Downloads buttons did nothing, now `~/Downloads`; the media setup step said
"Video and sound support is missing" when only PipeWire was absent; Debian
packaging lacked `libxml2-utils` (xmllint) for the resource bundle. The
earlier chroot failures (prefs on libadwaita 1.5, the transfer test that drops
to `nobody`, the relay test) all pass as an ordinary user with a network.

Floor (checked by `src/meson.build`): GTK 4.12, libadwaita 1.5, GStreamer 1.22,
OpenSSL 3.0, Rust 1.85; VTE 0.76 optional. Ubuntu 24.04 is the oldest native
target; Debian 12 and Ubuntu 22.04 are below it (use the Flatpak).

## Desktops

`yes` works · `diff` works, differently (the cell says how) · `no` not possible
there; the System check and the feature's own row say why and give the step.

| Feature | GNOME (W/X11) | Plasma 6 Wayland | Plasma X11 | Xfce, Cinnamon, MATE, Budgie (X11) | wlroots: sway, Hyprland, labwc, river, niri | COSMIC | Plain X11 WM, no portal |
|---|---|---|---|---|---|---|---|
| Pair, LAN link, files, phone notifications, terminals | yes R | yes R | yes | yes R (Xfce, Cinnamon, MATE) | yes R(sway) | yes | yes R |
| Tray / panel | own top-bar extension (or AppIndicator) R | System Tray R | System Tray | Xfce status tray R; Cinnamon's XApp Status with `xapp-sn-watcher` R; Debian MATE has no watcher: the notification fallback R (the row says so) | Waybar tray; swaybar hosts it but draws the icon dark on its bar R | Notifications Tray | needs a tray host (snixembed); else the window reopens from a notification |
| Clipboard both ways | yes (via Xwayland) R | yes R (wl-clipboard: `wl-paste` reads Wayland apps' copies, `wl-copy` places the phone's) (5) | yes | yes R | yes R on sway with wl-clipboard (5); without Xwayland only phone → desk, said (1) | as wlroots | yes |
| Send to phone from the file manager | Files: Scripts | Dolphin menu | Dolphin menu | Thunar "Send To", Nemo and Caja Scripts (2) | "Open With" entry | "Open With" entry | "Open With" entry |
| Search from the desktop | Activities search | KRunner | KRunner | in-app palette | in-app palette | in-app palette | in-app palette |
| This screen on the phone, phone controls it | yes (portal) R | yes (portal) R | yes, X11 capture + XTest after approval at the desk | same as Plasma X11 R (Xfce, Cinnamon, MATE); the Flatpak builds its own `ximagesrc` | yes: portal picture, DeskLink's own input after approval at the desk (6); the input run on sway, Hyprland, labwc and niri (7) | diff: view only unless its portal has RemoteDesktop | yes, X11 capture R(check) |
| Phone screen on this computer | yes | yes | yes | yes | yes | yes | yes |
| Phone as a second display (Extend) | Wayland only | yes, no per-monitor scale | on a spare video output (6) | on a spare video output (6) | sway, Hyprland (6); labwc, river, niri no | no | on a spare video output (6) |
| Glide (pointer onto the phone) | GNOME 45+ on Wayland; on X11 yes (6) | Plasma 6.1+ | yes (6) | yes (6) | yes: sway, Hyprland, labwc, niri (7); river, Wayfire by the same protocols, not run | yes (7) | yes (6) |
| Sound with the phone | PipeWire, or PulseAudio itself (8) | same | same | same | same | same | same |
| Lock from the phone | yes | yes | yes | yes (their screensavers) | yes with swaylock, hyprlock, gtklock or waylock installed (started by DeskLink when nothing answers logind) | yes | needs xss-lock or a locker |
| Unlock with the phone | yes | yes | yes | limited: not promised | swaylock/hyprlock yes; others refused, said | limited | i3lock & co. refused, said |
| Start at login | yes R | yes R | yes | yes R | no: the `exec` line to add is shown, and the setup step does not offer it R | yes | no: the line is shown |
| Keep awake while linked | yes (logind/elogind) | yes | yes | yes | yes | yes | yes |
| Do Not Disturb shared | yes R | yes R (4) | yes | Xfce, Cinnamon, MATE yes R; Budgie no, said | with swaync or dunst R; mako no, said | yes (its settings file) | with dunst R |

1. New in this pass: a "Shared clipboard" row (Limited) when a Wayland session
   has no `DISPLAY`; DeskLink reads the clipboard through X11 because Wayland
   lets only the focused window read it. T
2. New: Nemo (`~/.local/share/nemo/scripts`) and Caja (`~/.config/caja/scripts`)
   get the same per-phone scripts as Nautilus; Thunar gets one entry per phone in
   `~/.local/share/Thunar/sendto` (its Send To menu). T
3. New: with ScreenCast but no RemoteDesktop (xdg-desktop-portal-wlr,
   -hyprland) the share opens a ScreenCast-only session and the phone gets the
   view-only state it already had for a GNOME grant without remote interaction.
   The row is Limited ("can watch this screen but not control it"), the
   approve-control button is off with that reason, Extend gives its own reason.
   Before: no share at all. T + R(see below)
6. New (2026-12-18), none of it yet run in a real login with a phone:
   - Control on wlroots (`webrtc/wlr_input.rs`): virtual pointer and keyboard
     with a keymap that grows for any character. Run against a headless
     sway 1.12: click, "Hi é!" typed, Ctrl+A, scroll, absolute motion.
   - Glide on X11 (`glide/x11.rs`: XFixes barrier, raw motion, pointer and
     keyboard grab). Run against Xvfb: edge crossing, motion, click, key,
     hand-back without a bounce.
   - Glide on wlroots (`glide/wlr.rs`: one-pixel layer-shell strip, pointer
     lock, relative motion, shortcuts inhibitor). Run against a headless sway.
   - Extend on sway/Hyprland (`webrtc/wlr_extend.rs`, `screen/wlr_capture.rs`):
     a headless output made and removed by the compositor, read with
     wlr-screencopy. Run against a headless sway: size, place, frames, removal.
     Hyprland not run (it will not start nested here).
   - Extend on X11 (`webrtc/x11_extend.rs`): a spare unplugged output (empty
     HDMI/DisplayPort) switched on right of a wider screen; a RandR monitor
     with no output cannot be reached by the pointer. Only the refusal without
     a spare output was run (Xvnc).
   Neither wlroots nor X11 asks anybody, so control and Extend there need the
   device approved at the desk first. T + headless runs as above
5. New (phase 2.6): on a Wayland session that is not GNOME, `wl-paste --watch`
   wakes the clipboard poll and the text and password hint are read with
   `wl-paste`; a phone's copy goes through `wl-copy` first. KWin hands a
   Wayland app's copy to Xwayland only for a focused X11 window, and wlroots
   hands Xwayland's to Wayland apps the same way, so the X11 selection alone
   missed most copies on Plasma and every phone copy on sway. R (sway, Plasma)
4. DND uses the running desktop's own switch only (`dnd_desktop.rs`): GNOME,
   Cinnamon and MATE through GSettings, Plasma through `plasmanotifyrc` and the
   notification server's `Inhibited`, Xfce through xfconf, COSMIC through its
   settings file, small compositors through swaync or dunst. Run against each
   real service (2026-12-23) by `dnd_desktop::tests::live_switch_turns_on_and_off`;
   COSMIC's panel was not watched reading the file. Budgie and mako have no
   switch DeskLink knows; the row says so.
7. New (2026-12-23), run headless or nested by the live tests in `glide/wlr.rs`
   and `webrtc/wlr_input.rs`, not in a real login with a phone: labwc locks the
   pointer for windows only, so there every screen is covered by an invisible
   surface while the phone has the mouse. COSMIC tells no relative motion
   either: the pointer is followed under the cover and put back to the middle
   (`wp_pointer_warp_v1`). COSMIC has no virtual pointer, so the phone cannot
   control it, and no way to add a screen for Extend; labwc, river and niri have
   none for Extend either.
8. New (2026-12-23): `webrtc/pulse.rs`, used when a `pulseaudio` process serves
   the sound. Run against a private PulseAudio 17: the phone's sound, this
   computer's sound, and the phone as a microphone (needs `pactl`). A Flatpak
   cannot see that process and still asks for PipeWire.

## Real desktop sessions (phase 2.6, 2026-11-16)

GNOME 50.1 (Ubuntu 26.04, Wayland), KDE Plasma 6.3 (Wayland), Xfce 4.20,
Cinnamon and MATE 1.27 (X11) and sway 1.10, each in its own qemu/KVM VM with
autologin, DeskLink installed with meson and paired with the Android
emulator: window, light/dark following the desktop, 360 px, 150-200 %,
notifications and their click/buttons, tray, start at login after a re-login,
file chooser, default applications, links, screen share and control through
each desktop's portal or X11, terminals, files and clipboard both ways, the
GNOME top-bar extension. Fixed on the way: the Open With helpers made DeskLink
the default for text, images and PDFs where nothing pins defaults; a click on
a notification did nothing outside GNOME; "desklink" as the app name; dark
themes on Xfce, MATE and Cinnamon ignored; Wayland-app copies on Plasma and
phone copies on sway; a blank shortcuts row on libadwaita < 1.8; the sidebar
title clipped by Xfce's window icon; Start at login offered on sway and shown
on when its entry was gone; wrong tray advice for MATE and Cinnamon; the
view-only refusal on sway naming a GNOME switch. Details and evidence:
`phone_connect/docs/LINUX-SUPPORT.md`, `.tools/screenshots/p26-de/INDEX.md`.

## Real desktop sessions, desktop to desktop (VirtualBox, 2026-12-01)

Ubuntu 24.04 (GStreamer 1.24.2) in a VirtualBox VM with autologin into each of: GNOME 46 on Wayland and on Xorg,
Plasma 5.27 on Wayland and on X11 (Ubuntu 24.04's KDE is Plasma 5, not 6), and Xfce 4.18 on X11. Desk A was the live
session, desk B a second fresh identity in a network namespace over a private veth. Every row below was done with the
real portal dialog or X11 path of that session, with screenshots (`~/.cache/vm-sessions/` at the time).

- Start, autologin, session type, `desklink --check`, onboarding, every page and Settings section, the pairing dialog
  and its matching code, Your devices, notifications, tray and its menu, start at login, clipboard both ways, files both
  ways (sha256 equal), reconnect after killing one side (about 4 s): pass on all five sessions.
- Screen share through the portal (GNOME Wayland, GNOME Xorg, Plasma Wayland), with control through the RemoteDesktop
  portal: pass, 4-6 fps on a mostly static desktop, nothing lost. Plasma X11 and Xfce use the X11 path (`ximagesrc`,
  XTest) after approval at the desk.
- Lock from the peer: pass on GNOME, Plasma Wayland and Xfce. Keep-awake held a logind inhibitor.
- Not testable in a VM: sound (no audio device), Extend and Glide (rows only, correctly "missing" on Plasma 5),
  unlock with the peer, phone-only features (the peer was a computer, so they read "Not available on <peer>").

Fixed because of this run: DeskLink aborted (SIGABRT) the moment a portal share was granted on GStreamer 1.24,
because `videorate drop-only` asserts a duration that PipeWire screen-cast buffers do not carry (a frame now gets one
first); Plasma on X11 could neither share nor be controlled, because the KDE portal answers and then refuses the session
(Plasma on X11 now always takes the X11 path); the tray menu said "Ring phone" and "Insert from phone" for any peer;
Home asked to turn on Terminal access and Unlock for a computer peer that cannot use either.

Known and left: the screen window shows the Android Back/Home/Recents bar when the peer is a computer; Settings >
Appearance cards overlap at about 1100x700 with a GTK warning; a second desklink instance prints a
`g_application_get_is_remote` critical; killed instances leave a `wl-paste --watch` helper running.

## Next to KDE Connect and GSConnect

Plasma ships `kdeconnectd`; GSConnect's daemon can run on GNOME even with its
extension off (its Files helper starts it over D-Bus). Both use UDP 1716 with
`SO_REUSEADDR`, as DeskLink does, and TCP from 1716 up.

- **TCP:** DeskLink takes the first free port in 1716-1764 and announces it in
  its identity; no clash. C
- **Broadcast beacons** (phone → `255.255.255.255:1716`) reach every socket. R
- **Unicast beacons** (the phone's announcement to the address it last reached
  the desk on, used when a paired desk has no link) reach only **one** socket
  among IPv4 listeners on the same port, the last bound. Measured (and pinned
  by `a_unicast_datagram_reaches_one_of_two_sockets_sharing_a_port`): two IPv4
  `SO_REUSEADDR` sockets get one copy between them; a dual-stack IPv6 socket
  does **not** take IPv4 unicast from DeskLink's IPv4 socket, in either bind
  order. GSConnect on this laptop holds `[::]:1716` (dual-stack) and KDE
  Connect binds dual-stack too, so they do not take DeskLink's IPv4 beacons;
  they do get IPv6 ones, which DeskLink never listened for. A slow reconnect
  here is therefore not explained by GSConnect stealing IPv4 beacons. R
- New: the probe reads `/proc/net/udp` and names any other program with an
  IPv4 socket on 1716 (KDE Connect, GSConnect, Valent, Zorin Connect, or its
  command name); the "Finding your phone" row turns Limited and stays as a
  banner until dismissed: "<app> also listens for phones on this computer and
  can take the messages your phone sends DeskLink... Turn <app> off, then
  restart DeskLink." Probed at start, 5 s later and when the System check
  opens. T
- Not done (needs the phone): a port DeskLink owns alone. The desk would bind
  an exclusive UDP port (no `SO_REUSEADDR`) and announce it as `udpPort` in
  its identity; the phone would send its unicast beacons there (broadcasts stay
  on 1716 for first discovery, `_desklink._udp` mDNS unchanged), plus an IPv6
  listener so IPv6 unicast beacons are heard at all.

## Nested and headless sessions run for this table

All in their own network namespace (loopback only), private D-Bus, HOME and
runtime dir; never the live session. `desklink --check` in each, window
screenshotted.

| Session | Result |
|---|---|
| Plasma 6.7 Wayland: nested `kwin_wayland` (X11 backend inside Xvfb) + `plasmashell`, xdg-desktop-portal-kde | Window up; tray icon in the System Tray (tray row ok); share, Extend, Glide, unlock rows ok through the KDE portal; sound missing (no PipeWire in the sandbox, install line given). Without Xwayland the new clipboard row says so. |
| sway (headless, pixman) + xdg-desktop-portal-wlr + PipeWire, Arch chroot | Window up; share row **limited, view only**; Extend and Glide missing with reasons; start-at-login gives the `exec` line; tray row names Waybar/swaybar. The ignored test `a_real_portal_share_is_view_only_without_remote_desktop` opened a real ScreenCast-only session through xdpw: `remote desktop: false; stream 1280x860 node 46; devices 0`. |
| Xfce (xfwm4, xfce4-panel, xfce4-notifyd, Xvfb), Arch chroot | Window up; DeskLink's icon in the panel's Status Tray (tray ok); notifications ok; share ok through X11 capture; Extend/Glide missing with reasons. |
| Plain X11, no desktop name, portal without backends, no tray, no notification daemon (each distribution) | Window up, daemon running; share ok through X11 capture; tray and notifications limited with each step (`apt install dunst`...). |

## Still needs a real install or the owner

- A real phone share on sway/Hyprland (now with control), and on Plasma 6
  Wayland (portal dialog, control, Extend without scale).
- Everything in note 6 in a real login with the phone: control, Glide and
  Extend on Xfce, Cinnamon, MATE, sway and Hyprland.
- Cinnamon, MATE and Budgie sessions (only their `XDG_CURRENT_DESKTOP` logic
  and X11 path were exercised), COSMIC, and lock/unlock on each lock screen.
- The tray icon on each panel applet, and the Thunar/Nemo/Caja menus with a
  paired phone.
