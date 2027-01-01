#!/bin/bash
# This computer's screen over a line of 3 Mbit/s, as the relay gives (max-bps):
#   relay/lab/share.sh target/debug/deps/desklink-<hash>
# No root: a network of its own, whose packets to itself go through lo.
[ "$2" = inside ] || exec unshare -Urn "$0" "$(realpath "$1")" inside
ip link set lo up
ip link add home type dummy
ip addr add 192.168.77.2/24 dev home
ip link set home up
ip route add default via 192.168.77.1
tc qdisc add dev lo root handle 1: netem delay 40ms limit 10000
tc qdisc add dev lo parent 1: handle 2: tbf rate "${RATE:-3mbit}" burst 32k latency 200ms
exec xvfb-run -a "$1" --ignored --exact --nocapture \
	device_links::webrtc::peer_connection::tests::a_share_fits_a_three_megabit_line
