#!/bin/bash
# Is the relay healthy? Run it on the server; it exits with 1 if anything is wrong.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
. ./.env
bad=0
try() {
	local what=$1
	shift
	if "$@" >/dev/null 2>&1; then echo "ok      $what"; else echo "FAILED  $what"; bad=1; fi
}
compose="docker compose -f docker-compose.yml -f docker-compose.free.yml"
# An allocation with the same kind of credentials the apps get, and nothing more:
# the peer is refused, as it is this server.
allocate() {
	$compose exec -T coturn turnutils_uclient -n 1 -m 1 -c -W "$DESKLINK_RELAY_TURN_SECRET" -u check "$@" 2>&1 |
		grep -q "403 (Forbidden\|error 403"
}
try "the relay answers on https://$RELAY_DOMAIN" curl -fsS -m 10 "https://$RELAY_DOMAIN/healthz"
try "TURN over UDP 3478" allocate -e "$RELAY_DOMAIN" "$RELAY_DOMAIN"
try "TURN over TCP 443" allocate -t -p 443 -e "$RELAY_DOMAIN" "$RELAY_DOMAIN"
try "TURN over TLS 443" allocate -t -S -p 443 -e "$RELAY_DOMAIN" "turn.$RELAY_DOMAIN"
PRIVATE=$(sed -n 's/^relay-ip=\([0-9.]*\)$/\1/p' host/turnserver.conf)
try "TURN cannot reach this server itself" iptables -C OUTPUT -p udp -d "$PRIVATE" -m owner --uid-owner 65534 -j DROP
try "the traffic budget is being kept" systemctl is-active -q desklink-relay-host
if read -r day used _ stage <host/traffic; then
	echo "        $((used / 1000000000)) of $DAILY_GB GB sent on $day (UTC)$([ "$stage" = 0 ] || echo ', PAUSED until midnight UTC')"
fi
exit $bad
