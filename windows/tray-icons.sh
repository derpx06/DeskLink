#!/bin/bash
# Draws Assets/Tray/*.ico from the symbol the Linux tray shows (needs rsvg-convert and ImageMagick). "dark" is for a dark taskbar.
set -eu
cd "$(dirname "$0")"
glyph=$(sed -n 's/^const GLYPH: &str = "\(.*\)";$/\1/p' ../src/tray.rs)
out=DeskLink/Assets/Tray; work=$(mktemp -d); mkdir -p $out
for bar in dark:#ffffff light:#1b1b1b; do
    ink=${bar#*:}
    for mark in connected:1 connecting:.7 offline:.45 live:1; do
        body="<path d='$glyph' fill='$ink' fill-rule='evenodd' opacity='${mark#*:}'/>"
        [ "${mark%:*}" = live ] && body="<mask id='m'><rect width='16' height='16' fill='#fff'/><circle cx='12' cy='3' r='3.5'/></mask><g mask='url(#m)'>$body</g><circle cx='12' cy='3' r='2.5' fill='#e5533d'/>"
        # The symbol fills its square a little less than Windows' own icons do.
        echo "<svg xmlns='http://www.w3.org/2000/svg' viewBox='.5 .5 14 14'>$body</svg>" > "$work/i.svg"
        for size in 16 20 24 32 40 48; do rsvg-convert -w $size -h $size "$work/i.svg" -o "$work/$size.png"; done
        magick "$work"/{16,20,24,32,40,48}.png "$out/${mark%:*}-${bar%%:*}.ico"
    done
done
# The taskbar menu's commands, in a blue that reads on a light and on a dark menu.
out=DeskLink/Assets/Menu; mkdir -p $out
for one in files:upload note:edit-note screen:device-phone history:history; do
    sed 's/#222/#5b72f2/; s/viewBox="0 0 960 960"/viewBox="100 100 760 760"/' "../src/icons/desklink-${one#*:}-symbolic.svg" > "$work/i.svg"
    for size in 16 20 24 32 48; do rsvg-convert -w $size -h $size "$work/i.svg" -o "$work/$size.png"; done
    magick "$work"/{16,20,24,32,48}.png "$out/${one%:*}.ico"
done
rm -r "$work"
