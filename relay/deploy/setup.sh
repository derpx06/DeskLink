#!/bin/bash
# Sets up, or updates, the whole DeskLink relay on one fresh Ubuntu 24.04 or
# Debian 12 server (ARM or x86). Safe to run again. See FREE-SERVER.md.
#
#   sudo ./setup.sh relay.example.com [gigabytes per day, default 300]
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
DOMAIN=${1:-} DAILY_GB=${2:-300}
say() { printf '\n== %s\n' "$*"; }
stop() { echo "setup.sh: $*" >&2; exit 1; }
[ "$(id -u)" = 0 ] || stop "run it with sudo"
[[ $DOMAIN =~ ^[a-z0-9-]+(\.[a-z0-9-]+)+$ ]] || stop "usage: sudo ./setup.sh relay.example.com [gigabytes per day]"
[[ $DAILY_GB =~ ^[1-9][0-9]*$ ]] || stop "the gigabytes per day must be a whole number"

say "Names"
PRIVATE=$(ip -4 route get 1.1.1.1 | sed -n 's/.* src \([^ ]*\).*/\1/p')
PUBLIC=$(getent ahostsv4 "$DOMAIN" | awk 'NR==1{print $1}')
[ -n "$PUBLIC" ] || stop "$DOMAIN has no address yet. Add an A record with this server's public IPv4 address, then run this again"
[ "$(getent ahostsv4 "turn.$DOMAIN" | awk 'NR==1{print $1}')" = "$PUBLIC" ] ||
	stop "turn.$DOMAIN must have the same A record as $DOMAIN ($PUBLIC)"
PUBLIC6=$(ip -6 route get 2606:4700:4700::1111 2>/dev/null | sed -n 's/.* src \([^ ]*\).*/\1/p' || true)
echo "$DOMAIN is $PUBLIC${PUBLIC6:+ and $PUBLIC6}, this server is $PRIVATE inside"

say "Firewall"
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -yq ca-certificates curl iptables iptables-persistent openssl unattended-upgrades
# Oracle's images end their INPUT chain with "reject everything else": ours go in front.
changed=
for tables in iptables ip6tables; do
	for port in "tcp 80" "tcp 443" "udp 3478" "udp 49160:49999"; do
		set -- $port
		$tables -C INPUT -p "$1" --dport "$2" -j ACCEPT 2>/dev/null && continue
		$tables -I INPUT -p "$1" --dport "$2" -j ACCEPT
		changed=1
	done
	# Only this server itself talks to these (HAProxy in front of them).
	for port in 3478 5349 8080 8443; do
		$tables -C INPUT ! -i lo -p tcp --dport "$port" -j DROP 2>/dev/null && continue
		$tables -I INPUT ! -i lo -p tcp --dport "$port" -j DROP
		changed=1
	done
done
# coturn allows its own inside address as a peer whenever the public one is mapped to
# it (external-ip), whatever denied-peer-ip says: so nothing it sends may go there.
# 65534 is the user it runs as.
own="OUTPUT -p udp -d $PRIVATE -m owner --uid-owner 65534 -j DROP"
iptables -C $own 2>/dev/null || { iptables -I $own && changed=1; }
[ -z "$changed" ] || netfilter-persistent save

say "Docker"
if ! docker compose version >/dev/null 2>&1; then
	. /etc/os-release
	install -m 0755 -d /etc/apt/keyrings
	curl -fsSL "https://download.docker.com/linux/$ID/gpg" -o /etc/apt/keyrings/docker.asc
	echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/$ID $VERSION_CODENAME stable" >/etc/apt/sources.list.d/docker.list
	apt-get update -q
	apt-get install -yq docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
fi

say "Configuration"
./configure.sh "$DOMAIN" "$DAILY_GB" "$PRIVATE" "$PUBLIC" "$PUBLIC6"

say "Start (the first build takes about ten minutes)"
cat >/etc/systemd/system/desklink-relay-host.service <<UNIT
[Unit]
Description=DeskLink relay: traffic budget and certificate copy
After=docker.service
Requires=docker.service
[Service]
ExecStart=$PWD/host-agent.sh
Restart=always
RestartSec=5
[Install]
WantedBy=multi-user.target
UNIT
compose="docker compose -f docker-compose.yml -f docker-compose.free.yml"
$compose pull --ignore-buildable -q
$compose up -d --build
systemctl daemon-reload
systemctl enable -q desklink-relay-host
systemctl restart desklink-relay-host

say "Check"
for _ in $(seq 30); do
	./check.sh >/dev/null 2>&1 && break
	sleep 5
done
./check.sh
