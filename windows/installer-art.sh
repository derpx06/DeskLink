#!/bin/bash
# Draws the setup's background, installer-light.png and installer-dark.png, in the app's own colours and type (needs rsvg-convert).
# DeskLink.iss puts its words in the free part on the left.
set -eu
cd "$(dirname "$0")"
fonts=$(mktemp -d)
printf '<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd"><fontconfig><dir>%s</dir><cachedir>%s</cachedir></fontconfig>' "$(realpath ../src/fonts)" "$fonts" > "$fonts/fonts.conf"
draw() { # name ground words accent end-of-the-gradient
    cat > "$fonts/i.svg" <<S
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 400">
<defs><linearGradient id="h" x2=".5" y2="1"><stop stop-color="#5560E8"/><stop offset="1" stop-color="$5"/></linearGradient>
<linearGradient id="g" x2=".4" y2="1"><stop stop-color="#fff" stop-opacity=".4"/><stop offset="1" stop-color="#fff" stop-opacity=".08"/></linearGradient>
<clipPath id="c"><rect x="376" y="24" width="240" height="352" rx="24"/></clipPath></defs>
<rect width="640" height="400" fill="$2"/>
<text x="38" y="96" font-family="Instrument Serif" font-size="66" letter-spacing="-1.5" fill="$3">Desk<tspan font-style="italic" fill="$4">Link</tspan></text>
<g clip-path="url(#c)"><rect x="376" y="24" width="240" height="352" fill="url(#h)"/>
<g transform="translate(404 92)"><rect width="300" height="200" rx="16" fill="#10122E"/><rect x="6" y="6" width="288" height="188" rx="11" fill="url(#h)"/><rect x="6" y="6" width="288" height="188" rx="11" fill="url(#g)"/>
<rect x="22" y="24" width="52" height="6" rx="3" fill="#fff" opacity=".9"/><rect x="22" y="44" width="112" height="62" rx="9" fill="#fff" opacity=".24"/><rect x="144" y="44" width="112" height="62" rx="9" fill="#fff" opacity=".18"/><rect x="22" y="116" width="234" height="44" rx="9" fill="#fff" opacity=".14"/></g>
<g transform="translate(478 172) rotate(8 56 114)"><rect x="-4" y="6" width="120" height="236" rx="24" fill="#10122E" opacity=".25"/><rect width="112" height="228" rx="21" fill="#10122E"/><rect x="5" y="5" width="102" height="218" rx="16" fill="url(#h)"/><rect x="5" y="5" width="102" height="218" rx="16" fill="url(#g)"/>
<rect x="17" y="21" width="36" height="5" rx="2.5" fill="#fff" opacity=".9"/><rect x="17" y="36" width="78" height="46" rx="8" fill="#fff" opacity=".28"/><rect x="17" y="91" width="36" height="30" rx="6" fill="#fff" opacity=".2"/><rect x="59" y="91" width="36" height="30" rx="6" fill="#fff" opacity=".2"/><rect x="17" y="130" width="78" height="30" rx="6" fill="#fff" opacity=".15"/></g></g></svg>
S
    FONTCONFIG_FILE=$fonts/fonts.conf rsvg-convert -w 1280 "$fonts/i.svg" -o "installer-$1.png"
}
draw light '#F9F8F5' '#1B1916' '#3B47D1' '#2E37B4'
draw dark '#1C1B19' '#EDEAE5' '#A9B4FF' '#2A33A8'
rm -r "$fonts"
