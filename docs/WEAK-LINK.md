# This computer's screen over a weak line

Applies to every share this computer sends (`src/device_links/webrtc/screen/`), on Linux and Windows.

## What was wrong

The encoder was told a bitrate, but a picture's packets left all at once. On a slow line one full picture filled the
queue on the way, the overflow was lost, every loss cost another full picture, and the share stood still.

## What it does now

- **`pace.rs`, `Line`** learns what the line carries from the far side's arrival reports (transport-wide congestion
  control): packets that arrive slower than they left are standing in a queue.
- **`pace.rs`, `Pace`** sends the picture's packets at about that speed. The wait is on the encoder's thread, so only the
  newest picture waits and no queue of old ones grows. On a line that is fast enough nothing is held back.
- **Repairs keep to their share** (`FOR_REPAIRS`, a quarter of the line). They bypass the payloader, so unheld they
  put 7.5 Mbps into a 300 kbps line.
- **A late picture is sent rough** and settles afterwards.
- **A lost packet is waited for 300 ms** (`REPAIR_WAIT_MS`); `faststart-min-packets` keeps that wait off the first picture.

## Measured

Computer to computer on Linux, a page of real code at 1080p30, scrolled for 3 s and still for 1 s, 40 s in all (30 s for
the first and the fifth). "Frozen": the time spent in gaps of over a second between pictures.

| Line | Before | Now |
|---|---|---|
| good | 949 of 950 pictures, first after 0.13 s | nothing frozen, first after 0.11 s |
| 1 Mbps | 5.6 s frozen | 1.1 s |
| 300 kbps | 35.3 s frozen, 16 pictures | 5.3 s, about 230 pictures |
| 8 Mbps, 3 % lost | 24.1 s frozen, 149 pictures | none, 936 of 950 |
| 4 Mbps, far away | nothing frozen | nothing frozen |
| 8 Mbps, then 500 kbps, then 8 | 7.6 s frozen | 1.3 s |

## Measuring it again

`peer_connection/tests/weak_link.rs`, in a network of its own so nothing else is slowed:

```sh
DESKLINK_WEAK="0=rate 1mbit delay 25ms limit 80" DESKLINK_WEAK_SECONDS=40 \
  unshare -rn sh -c "ip link set lo up; <test binary> this_computers_screen_over_a_weak_link --ignored --nocapture"
```

`DESKLINK_WEAK` is the line over time, `<second>=<netem words>` separated by `;`. `DESKLINK_WEAK_PAGE` is a grey PGM of
1920x3240 to scroll; without it the page is random strokes, about four times the bits of real text.
