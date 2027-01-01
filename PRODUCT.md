# DeskLink — product

<!-- impeccable:product-schema 1 -->

## Platform

web

## What it is
DeskLink joins a Linux computer and an Android phone or tablet into one desk over the local network: files, clipboard, notifications, notes, terminals and screens move between them, and either device can see and control the other. Free and open source (GPL-3.0-or-later). Version 0.3.

## Who it is for
Normal users first (owner, 2026-12-07): everyday people on a Linux computer with an Android phone or tablet beside it, not only developers. They want the two to work as one, the way Apple Continuity works for Mac owners, without an account or a cloud. Developers, students and Linux enthusiasts are welcome, but the page must not need technical knowledge to follow.

## Positioning
Phone and desk as one (owner, 2026-12-07): everything works both ways, smoothly, on any Linux. The breadth and the feeling of one desk is the claim, ahead of privacy or speed.

## What is true (claims allowed)
- Local network only in 0.3; no account, no sign-in, no analytics, no ads.
- Pairing by QR code or six-digit code; paired devices pin each other's certificates; features run over authenticated, encrypted WebRTC.
- Sensitive features are off until enabled; notifications Android marks secret are never sent.
- Desktop: Flatpak bundle (any distro), AUR, Nix; Debian/Ubuntu and Fedora/openSUSE build recipes in the repo (packages not yet published). GNOME and Plasma full; Cinnamon, MATE, Xfce full (control approved at the desk); COSMIC, Sway, Hyprland view only.
- Android 7.0 or newer.
- Grew out of KDE Connect; does not interoperate with it.

## Never claim
"sandboxed" Flatpak, Play Store or F-Droid availability, or any feature removed in 0.3 (phone file browsing, presenter, Bluetooth, run commands, drawing pad, webcam, system volume, SMS, automations, Type).

"End-to-end encrypted" is allowed (owner, 2026-12-15): the link is mutual TLS straight between the paired devices (and an end-to-end layer through the optional relay), with no server in the middle that could read it.

## Brand
Name: DeskLink. Never presented as a KDE product; no KDE artwork. Icon: a screen and a phone in periwinkle and white on near-black ink, coral #FF6F5E where they meet; drawn everywhere by scripts/icon.py. App accent for marketing assets: periwinkle #A9B4FF on near-black (owner's choice, 2026-12-04).

## Voice
Plain, confident, short. Names actions the way the apps do. No hype words.

## Evidence on Hand
Real app screenshots only (owner, 2026-12-07): desktop captures in the default look (website/public/shots/real-*.webp, Neutral theme, blue accent, demo data, device "Pixel 9") and Android captures (website/public/shots/phone-*.webp, tab-*.webp). No testimonials, user counts, star counts or measured benchmarks are to be shown.
