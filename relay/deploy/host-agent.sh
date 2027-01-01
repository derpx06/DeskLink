#!/bin/bash
# Runs beside the containers as desklink-relay-host.service (setup.sh installs it):
#  1. the traffic budget. Every byte the server sends counts. At DAILY_GB no new
#     relayed connection is given out and coturn stops; at 105 % the rest stops
#     too, until midnight UTC. So a month can never pass 31 x 1.05 x DAILY_GB.
#  2. coturn's copy of Caddy's certificate, renewed when Caddy's is.
set -u
cd "$(dirname "$(readlink -f "$0")")" || exit 1
. ./.env
BUDGET=$((${DAILY_GB:?set DAILY_GB in .env} * 1000000000))
STATE=host/traffic PAUSE=host/turn-paused
COMPOSE=${COMPOSE:-docker compose -f docker-compose.yml -f docker-compose.free.yml}
DEV=${DEV:-$(ip -4 route get 1.1.1.1 | sed -n 's/.* dev \([^ ]*\).*/\1/p')}

sent() { cat "${SENT_FILE:-/sys/class/net/$DEV/statistics/tx_bytes}"; }

# host/traffic: day, bytes used that day, the counter when last read, stage.
traffic() {
	local today now day used last stage
	today=${TODAY:-$(date -u +%F)} now=$(sent) || return
	read -r day used last stage <"$STATE" 2>/dev/null || { day=$today used=0 last=$now stage=0; }
	# A counter lower than before began again with the server.
	[ "$now" -ge "$last" ] && used=$((used + now - last)) || used=$((used + now))
	if [ "$day" != "$today" ]; then
		day=$today used=0
		[ "$stage" = 0 ] || { rm -f "$PAUSE" && $COMPOSE up -d && stage=0; }
	fi
	if [ "$used" -ge "$BUDGET" ] && [ "$stage" -lt 1 ]; then
		echo "Today's ${DAILY_GB} GB are used: no relayed connections until midnight UTC"
		touch "$PAUSE" && $COMPOSE stop coturn && stage=1
	fi
	if [ "$used" -ge $((BUDGET + BUDGET / 20)) ] && [ "$stage" -lt 2 ]; then
		echo "105 % of today's traffic is used: everything stops until midnight UTC"
		$COMPOSE stop && stage=2
	fi
	echo "$day $used $now $stage" >"$STATE.new" && mv "$STATE.new" "$STATE"
}

certificate() {
	local from name="turn.$RELAY_DOMAIN"
	from=$(docker volume inspect -f '{{.Mountpoint}}' deploy_caddy_data 2>/dev/null)
	from=$(ls -t "$from"/caddy/certificates/*/"$name/$name.crt" 2>/dev/null | head -1)
	[ -n "$from" ] || return
	cmp -s "$from" coturn-certs/fullchain.pem && return
	install -d -m 0755 coturn-certs
	install -m 0600 -o 65534 "${from%.crt}.key" coturn-certs/privkey.pem
	install -m 0644 -o 65534 "$from" coturn-certs/fullchain.pem
	echo "New certificate for $name"
	# coturn opens its TLS port only at the start when it had none.
	[ -e "$PAUSE" ] || $COMPOSE restart coturn
}

case "${1:-}" in
once) traffic ;;
*)
	while :; do
		traffic
		certificate
		sleep 20
	done
	;;
esac
