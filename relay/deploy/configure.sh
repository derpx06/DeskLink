#!/bin/bash
# Writes this server's own files (none is in git). Called by setup.sh and the lab:
#   configure.sh <domain> <GB per day> <private IPv4> <public IPv4> [public IPv6]
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
DOMAIN=$1 DAILY_GB=$2 PRIVATE=$3 PUBLIC=$4 PUBLIC6=${5:-} OUT=${OUT:-.}
umask 077
mkdir -p "$OUT/host" "$OUT/coturn-certs"
chmod 755 "$OUT/host" "$OUT/coturn-certs"

# The secret is made here once and never leaves this server.
SECRET=$(sed -n 's/^DESKLINK_RELAY_TURN_SECRET=//p' "$OUT/.env" 2>/dev/null || true)
cat >"$OUT/.env" <<ENV
RELAY_DOMAIN=$DOMAIN
DAILY_GB=$DAILY_GB
DESKLINK_RELAY_CF_TOKEN=
DESKLINK_RELAY_TURN_SECRET=${SECRET:-$(openssl rand -hex 32)}
ENV

sed -e "s/relay\.example\.com/$DOMAIN/g" -e 's/^turn_backend = .*/turn_backend = "coturn"/' \
	-e 's|^# turn_pause_file = .*|turn_pause_file = "/host/turn-paused"|' \
	-e '/^urls = \[/,/^\]/c\urls = [\n  "stun:'"$DOMAIN"':3478",\n  "turn:'"$DOMAIN"':3478?transport=udp",\n  "turn:'"$DOMAIN"':443?transport=tcp",\n  "turns:turn.'"$DOMAIN"':443?transport=tcp",\n]' \
	config.example.toml >"$OUT/config.toml"

{
	sed "s/^realm=.*/realm=$DOMAIN/" turnserver.conf
	echo
	echo "# This server (configure.sh)"
	echo "listening-ip=127.0.0.1"
	echo "listening-ip=$PRIVATE"
	echo "relay-ip=$PRIVATE"
	[ "$PUBLIC" = "$PRIVATE" ] || echo "external-ip=$PUBLIC/$PRIVATE"
	echo "denied-peer-ip=$PUBLIC"
	[ "$PUBLIC" = "$PRIVATE" ] || echo "denied-peer-ip=$PRIVATE"
	if [ -n "$PUBLIC6" ]; then
		echo "listening-ip=$PUBLIC6"
		echo "relay-ip=$PUBLIC6"
		echo "denied-peer-ip=$PUBLIC6"
	fi
} >"$OUT/host/turnserver.conf"
# The containers' own users read these; neither holds a secret.
chmod 644 "$OUT/config.toml" "$OUT/host/turnserver.conf"
