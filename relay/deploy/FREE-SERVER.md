# The relay on one free server

One command turns a fresh Ubuntu 24.04 server into the whole thing: the relay,
TURN (coturn), certificates, firewall, a traffic budget and a health check. It
is written for Oracle Cloud's Always Free ARM server; it works the same on any
Ubuntu or Debian server with a public IPv4 address.

You need: a server, a domain name (or a subdomain), about 30 minutes.

## 1. The server (Oracle Always Free)

1. Create an account at <https://www.oracle.com/cloud/free/>. **The home region
   cannot be changed later**, and free servers exist only there: for users in
   India choose Mumbai or Hyderabad.
2. Compute > Instances > Create: image **Canonical Ubuntu 24.04**, shape
   **VM.Standard.A1.Flex** with **1 OCPU and 4 GB**, not the largest free size:
   Oracle takes back servers that look idle, which is CPU, network *and* memory
   all under 20 % for 7 days. Look at `free -m` after a day: with less than
   800 MB used, set the shape to 2 GB (Edit shape), so memory stays above 20 %.
3. "Out of host capacity" means the region has no free ARM server at the
   moment. Try another availability domain, or again later.
4. Networking > your VCN > Security list > Add ingress rules, source `0.0.0.0/0`
   (and the same for `::/0` if you use IPv6): TCP 80, TCP 443, UDP 3478,
   UDP 49160-49999.

## 2. The name

Two A records with the server's public IPv4 address: `relay.example.com` and
`turn.relay.example.com`. Choose the name once and keep it: it is built into the
apps, and two devices find each other only through the same name. Moving to
another server later is only a change of these two records.

## 3. Set up

```sh
git clone https://github.com/derpx06/DeskLink.git && cd DeskLink/relay/deploy
sudo ./setup.sh relay.example.com
```

Run the same command again to update (`git pull` first). It ends with the
health check, which you can run at any time:

```sh
sudo ./check.sh
```

The TURN secret is made on the server, in `.env`, and never leaves it.

## 4. What it can cost

Nothing, as long as it stays inside the free 10 TB a month. `host-agent.sh`
counts every byte the server sends. After 300 GB in one day no new relayed
connections are given out and TURN stops; at 315 GB everything stops until
midnight UTC. A month is so at most 31 x 315 GB = 9.8 TB. Another budget:
`sudo ./setup.sh relay.example.com 200`. While it is used up, devices on one
Wi-Fi and direct connections go on; the apps say why the others do not.

`sudo journalctl -u desklink-relay-host` shows when that happened.

## 5. When something is wrong

| Check says | Usually |
|---|---|
| the relay does not answer | the A record, or TCP 80/443 in the security list |
| TURN over UDP failed | UDP 3478 or 49160-49999 in the security list |
| TURN over TLS failed | the certificate for `turn.` is not there yet: wait two minutes |
| the budget is not being kept | `sudo systemctl status desklink-relay-host` |

Logs: `sudo docker compose -f docker-compose.yml -f docker-compose.free.yml logs --tail 50`.
