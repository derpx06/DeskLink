#!/usr/bin/env python3
"""Two DeskLink computers on two networks, a relay and coturn between them.

    relay/lab/lab.py [case ...]        (no case: all of them)

Everything runs in user, network and mount namespaces of its own: no root, no
way out to the real network, no session or system bus, and fresh identities.
The peers are the test binary's `lab_peer` (src/device_links/relay_link/lab.rs).

     a -- nata --+            +-- natb -- b
  192.168.10.x   |  internet  |   192.168.20.x
                 +-- (main) --+
                 |            |
        natc ----+           vcn --- srv  10.0.0.9, seen as 5.5.5.10 (as on Oracle's cloud)

The server runs what setup.sh deploys: HAProxy, Caddy, coturn and the relay with
the files of relay/deploy, only with a certificate authority of its own.
"""
import hashlib, os, re, signal, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORK = Path(os.environ["LAB_WORK"])          # logs and scratch
PEER = os.environ["LAB_PEER"]                # the desktop test binary
OLD = os.environ.get("LAB_PEER_OLD", PEER)   # the same test in the released source, for the mixed cases
RELAY = os.environ["LAB_RELAY_BIN"]
IMAGES = Path(os.environ["LAB_IMAGES"])      # the unpacked images: coturn, haproxy, caddy
SERVER, INSIDE = "5.5.5.10", "10.0.0.9"
DOMAIN = "relay.lab.test"
DEPLOY = HERE.parent / "deploy"


def sh(command, check=True):
    done = subprocess.run(["bash", "-c", command], capture_output=True, text=True)
    if check and done.returncode:
        raise SystemExit(f"{command}\n{done.stdout}{done.stderr}")
    return done.stdout


def inside(ns, command):
    return f"ip netns exec {ns} {command}"


class Net:
    """The internet, the server and up to three home networks."""

    def __init__(self):
        sh("mount -t tmpfs none /run && mkdir -p /run/netns && ip link set lo up")
        sh("sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1")
        Path("/run/hosts").write_text(f"127.0.0.1 localhost\n{SERVER} {DOMAIN} turn.{DOMAIN}\n")
        sh("mount --bind /run/hosts /etc/hosts")
        # Oracle gives a server a private address and maps the public one to it.
        self.join("vcn", "5.5.5", None)
        sh(inside("vcn", "sysctl -qw net.ipv4.ip_forward=1"))
        sh(f"ip netns add srv && ip -n srv link set lo up && ip link add eth0 netns srv type veth peer name lan netns vcn")
        sh(f"ip -n vcn addr add 10.0.0.1/24 dev lan && ip -n vcn link set lan up")
        sh(f"ip -n srv addr add {INSIDE}/24 dev eth0 && ip -n srv link set eth0 up && ip -n srv route add default via 10.0.0.1")
        sh(inside("vcn", f"iptables -t nat -A PREROUTING -d {SERVER} -j DNAT --to-destination {INSIDE}"))
        sh(inside("vcn", f"iptables -t nat -A POSTROUTING -s {INSIDE} -o wan -j SNAT --to-source {SERVER}"))
        for number, home in ((1, "nata"), (2, "natb"), (3, "natc")):
            self.join(home, f"5.5.{number}", None)
            sh(inside(home, "sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1"))
            sh(inside(home, f"ip link add lan type bridge && ip -n {home} link set lan up"))
            sh(f"ip -n {home} addr add 192.168.{number}0.1/24 dev lan")
        for host, number in (("a", 1), ("b", 2)):
            sh(f"ip netns add {host} && ip -n {host} link set lo up")
            self.plug(host, number)

    def join(self, ns, prefix, prefix6):
        sh(f"ip netns add {ns} && ip -n {ns} link set lo up")
        sh(f"ip link add w{ns} type veth peer name wan netns {ns}")
        sh(f"ip addr add {prefix}.1/24 dev w{ns} && ip link set w{ns} up")
        sh(f"ip -n {ns} addr add {prefix}.10/24 dev wan && ip -n {ns} link set wan up")
        sh(f"ip -n {ns} route add default via {prefix}.1")
        if prefix6:
            sh(f"ip addr add {prefix6}1/64 dev w{ns} nodad")
            sh(f"ip -n {ns} addr add {prefix6}10/64 dev wan nodad && ip -n {ns} route add default via {prefix6}1")

    def plug(self, host, number, address=2):
        """Connects `host` to home network `number`, leaving any other."""
        home = {1: "nata", 2: "natb", 3: "natc"}[number]
        sh(f"ip -n {host} link del eth0", check=False)
        sh(f"ip link add eth0 netns {host} type veth peer name p{host} netns {home}")
        sh(f"ip -n {home} link set p{host} master lan up")
        sh(f"ip -n {host} addr add 192.168.{number}0.{address}/24 dev eth0")
        sh(f"ip -n {host} link set eth0 up && ip -n {host} route add default via 192.168.{number}0.1")

    def ipv6(self, host, number):
        """A real IPv6 address behind a firewall that lets nothing in uninvited."""
        home = {1: "nata", 2: "natb"}[number]
        sh(f"ip addr add 2a00:{number}::1/64 dev w{home} nodad")
        sh(f"ip -n {home} addr add 2a00:{number}::10/64 dev wan nodad && ip -n {home} route add default via 2a00:{number}::1")
        sh(f"ip route add 2a00:{number}0::/64 via 2a00:{number}::10")
        sh(f"ip -n {home} addr add 2a00:{number}0::1/64 dev lan nodad")
        sh(f"ip -n {host} addr add 2a00:{number}0::2/64 dev eth0 nodad && ip -n {host} route add default via 2a00:{number}0::1")
        for rule in ("-m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT", "-i wan -p ipv6-icmp -j ACCEPT", "-i wan -j DROP"):
            sh(inside(home, f"ip6tables -A FORWARD {rule}"))

    def nat(self, home, symmetric=False, allow="any"):
        flush = "iptables -t nat -F; iptables -F FORWARD; iptables -F INPUT; true"
        sh(inside(home, f'sh -c "{flush}"'))
        sh(inside(home, f"iptables -t nat -A POSTROUTING -o wan -j MASQUERADE {'--random-fully' if symmetric else ''}"))
        # As every home router: nothing comes in that was not asked for.
        sh(inside(home, "iptables -A FORWARD -i wan -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT"))
        sh(inside(home, "iptables -A FORWARD -i wan -j DROP"))
        # Nor is it answered by the router itself: a refused packet would take the port hole punching needs.
        sh(inside(home, "iptables -A INPUT -i wan -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT"))
        sh(inside(home, "iptables -A INPUT -i wan -j DROP"))
        if allow == "tcp":
            sh(inside(home, "iptables -A FORWARD -o wan -p udp -j DROP"))
        elif allow == "443":
            sh(inside(home, "iptables -A FORWARD -o wan -p tcp --dport 443 -j ACCEPT"))
            sh(inside(home, "iptables -A FORWARD -o wan -j DROP"))

    def cut(self, home, on=True):
        sh(f"ip -n {home} link set wan {'down' if on else 'up'}")
        if not on:
            number = {"nata": 1, "natb": 2, "natc": 3}[home]
            sh(f"ip -n {home} route replace default via 5.5.{number}.1")


class Lab:
    def __init__(self, name):
        self.folder = WORK / name
        sh(f"rm -rf {self.folder}; mkdir -p {self.folder}/caddy")
        self.net, self.running = Net(), {}
        sh(f"OUT={self.folder} {DEPLOY}/configure.sh {DOMAIN} 300 {INSIDE} {SERVER}")
        self.secret = re.search("SECRET=(.*)", (self.folder / ".env").read_text())[1]
        self.pause = self.folder / "host" / "turn-paused"
        config = self.folder / "config.toml"
        config.write_text(config.read_text().replace('"/host/', f'"{self.folder}/host/').replace("/var/lib/desklink-relay", str(self.folder)))
        caddyfile = (DEPLOY / "Caddyfile.free").read_text().replace("{\n", "{\n\tlocal_certs\n\tskip_install_trust\n", 1)
        for image in ("coturn", "caddy", "haproxy"):
            sh(f"mkdir -p {IMAGES}/{image}/lab && mount --bind {self.folder} {IMAGES}/{image}/lab && mount --rbind /dev {IMAGES}/{image}/dev")
        (self.folder / "Caddyfile").write_text(caddyfile)
        sh(f"cp {DEPLOY}/haproxy.cfg {self.folder}/ && cp /etc/hosts {IMAGES}/caddy/etc/hosts")

    def start(self, name, ns, command, env=None):
        log = open(self.folder / f"{name}.log", "a")
        clean = {"PATH": os.environ["PATH"], "HOME": os.environ["HOME"], "LANG": "C.UTF-8", "TMPDIR": str(self.folder)}
        self.running[name] = subprocess.Popen(["ip", "netns", "exec", ns, *command], env={**clean, **(env or {})},
                                              stdout=log, stderr=log, stdin=subprocess.DEVNULL)

    def stop(self, name):
        process = self.running.pop(name)
        process.send_signal(signal.SIGTERM)
        try:
            process.wait(5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()

    def relay(self):
        self.start("relay", "srv", [RELAY, "--config", str(self.folder / "config.toml")],
                   {"DESKLINK_RELAY_TURN_SECRET": self.secret})

    def coturn(self):
        folder = self.folder / "caddy/caddy/certificates/local" / f"turn.{DOMAIN}" / f"turn.{DOMAIN}"
        sh(f"cp {folder}.crt {self.folder}/coturn-certs/fullchain.pem && cp {folder}.key {self.folder}/coturn-certs/privkey.pem")
        conf = self.folder / "host/turnserver.conf"
        conf.write_text(conf.read_text().replace("/etc/coturn/certs/", "/lab/coturn-certs/"))
        self.start("coturn", "srv", ["chroot", IMAGES / "coturn", "/usr/bin/turnserver", "-c", "/lab/host/turnserver.conf",
                                     f"--static-auth-secret={self.secret}", "--log-file=stdout"])
        # As setup.sh, where coturn has a user of its own (here all of the lab is one).
        rule = re.search('own="(OUTPUT .*)"', (DEPLOY / "setup.sh").read_text())[1]
        sh(inside("srv", "iptables -I " + rule.replace("$PRIVATE", INSIDE).replace("-m owner --uid-owner 65534 ", "")))
        self.until("coturn listens", lambda: ":3478" in sh(inside("srv", "ss -Hlnu"), check=False) and ":5349" in sh(inside("srv", "ss -Hlnt")), 10)

    def servers(self):
        self.relay()
        self.start("caddy", "srv", ["chroot", IMAGES / "caddy", "/usr/bin/caddy", "run", "--config", "/lab/Caddyfile", "--adapter", "caddyfile"],
                   {"RELAY_DOMAIN": DOMAIN, "XDG_DATA_HOME": "/lab/caddy", "XDG_CONFIG_HOME": "/lab/caddy"})
        self.start("haproxy", "srv", ["chroot", IMAGES / "haproxy", "/usr/local/sbin/haproxy", "-f", "/lab/haproxy.cfg"], {"RELAY_DOMAIN": DOMAIN})
        root = self.folder / "caddy/caddy/pki/authorities/local/root.crt"
        cert = self.folder / f"caddy/caddy/certificates/local/turn.{DOMAIN}/turn.{DOMAIN}.key"
        self.until("certificates", lambda: root.exists() and cert.exists(), 20)
        self.coturn()
        self.root = root
        self.until("the relay answers through HAProxy and Caddy", lambda: "ok" == sh(
            inside("natc", f"curl -s -m 2 --cacert {root} https://{DOMAIN}/healthz"), check=False), 20)

    def peers(self):
        for role in "ab":
            self.peer(role)
        self.began = time.time()

    def peer(self, role, released=False):
        """`released`: the app as it ships today (LAB_PEER_OLD, the relay compiled out)."""
        other = "ab".replace(role, "")
        self.start(role, role, [OLD if released else PEER, "--ignored", "--exact", "device_links::relay_link::lab::lab_peer", "--nocapture"],
                   {**({} if released else {"DESKLINK_RELAY_LAB": "1"}), "LAB_DIR": str(self.folder), "LAB_ROLE": role, "LAB_OTHER": other,
                    "LAB_RELAY": f"wss://{DOMAIN}/v1", "SSL_CERT_FILE": str(self.root), "GST_DEBUG": os.environ.get("GST_DEBUG", "")})

    def lines(self, role):
        text = (self.folder / f"{role}.log").read_text(errors="replace")
        return [line for line in text.splitlines() if line.startswith("LAB ")]

    def state(self, role):
        found = [line for line in self.lines(role) if " relay=" in line]
        return found[-1] if found else ""

    def tell(self, role, command):
        with open(self.folder / f"{role}.cmd", "a") as out:
            out.write(command + "\n")

    def until(self, what, test, seconds):
        began = time.time()
        while time.time() - began < seconds:
            if test():
                took = time.time() - began
                print(f"    {what}: {took:.1f} s", flush=True)
                return took
            for name, process in self.running.items():
                if process.poll() is not None:
                    raise AssertionError(f"{name} ended ({process.returncode}), see {self.folder}/{name}.log")
            time.sleep(0.1)
        raise AssertionError(f"{what}: not within {seconds} s\n      a: {self.state('a')}\n      b: {self.state('b')}")

    def ready(self, path, seconds=40, what=None):
        both = lambda: all("ready=true" in self.state(role) and f'path=Some("{path}")' in self.state(role) for role in "ab")
        return self.until(what or f"both ready, path {path}", both, seconds)

    def away(self, seconds=60, what="both know the other is gone"):
        return self.until(what, lambda: all("ready=false" in self.state(role) for role in "ab"), seconds)

    def send(self, role, megabytes):
        """Starts sending random bytes; returns what waits for the same bytes to arrive."""
        name = f"from-{role}-{megabytes}.bin"
        data = os.urandom(megabytes << 20)
        (self.folder / name).write_bytes(data)
        self.tell(role, f"send {self.folder / name}")
        other = "ab".replace(role, "")
        want = hashlib.sha256(data).hexdigest()

        def arrived():
            found = [path for path in (self.folder / f"{other}.home").rglob(name) if path.stat().st_size == len(data)]
            return any(hashlib.sha256(path.read_bytes()).hexdigest() == want for path in found)

        def wait(seconds):
            assert not arrived(), "it was over before anything was interrupted"
            took = self.until(f"{megabytes} MB from {role} arrived whole", arrived, seconds)
            print(f"      {megabytes * 8.39 / max(took, 0.1):.1f} Mbit/s", flush=True)
            return took
        return wait

    def close(self):
        for name in list(self.running):
            self.stop(name)


def connect(lab, path, seconds=40, **nats):
    for home in ("nata", "natb", "natc"):
        lab.net.nat(home, **nats.get(home, {}))
    lab.servers()
    lab.peers()
    return lab.ready(path, seconds)


SYM, TCP, ONLY443 = {"symmetric": True}, {"allow": "tcp"}, {"allow": "443"}


def ipv6_direct(lab):
    """Both have IPv6: straight across, no server in the path."""
    lab.net.ipv6("a", 1)
    lab.net.ipv6("b", 2)
    connect(lab, "direct", nata=SYM, natb=SYM)

def stun_direct(lab):
    """Ordinary home routers, IPv4 only: hole punching."""
    connect(lab, "direct")

def stun_direct_slow(lab):
    """The same with 200 ms between the two: the relay, nearer, must not win."""
    for home in ("nata", "natb"):
        sh(inside(home, "tc qdisc add dev wan root netem delay 50ms"))
        sh(f"tc qdisc add dev w{home} root netem delay 50ms")
    connect(lab, "direct")

def one_symmetric(lab):
    """Mobile data against an ordinary router."""
    connect(lab, "turn", nata=SYM)

def both_symmetric(lab):
    """The worst NATs on both sides: relayed over UDP, never TCP, which UDP-capable networks do not need."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    tcp = sh(inside("srv", "ss -Htn state established '( sport = :3478 or sport = :5349 )'"))
    assert not tcp, f"relayed over TCP:\n{tcp}"

def udp_blocked(lab):
    """One network lets no UDP out."""
    connect(lab, "turn", nata=TCP)

def only_443(lab):
    """One network lets only port 443 out."""
    connect(lab, "turn", nata=ONLY443)


def server_ports(lab):
    """TURN on every port the apps use, and nothing private behind it."""
    for home in ("nata", "natb"):
        lab.net.nat(home)
    lab.servers()
    tool = f"chroot {IMAGES}/coturn /usr/bin/"
    # A machine of the internet that answers what TURN sends it.
    sh(inside("natc", f"sh -c '{tool}turnutils_peer -L 5.5.3.10 -p 9999 >/dev/null 2>&1 &'"))
    number = 0

    def ask(options, server, peer):
        nonlocal number
        number += 1
        return sh(f"cd /; timeout 15 " + inside("nata", f"{tool}turnutils_uclient -n 2 -m 1 -c -W {lab.secret} -u probe{number} -e {peer} -r 9999 {options} {server}") + " 2>&1", check=False)

    for what, options, server in (("UDP 3478", "", DOMAIN), ("TCP 443", "-t -p 443", DOMAIN), ("TLS 443", "-t -S -p 443", f"turn.{DOMAIN}")):
        said = ask(options, SERVER, "5.5.3.10")
        assert re.search("tot_recv_msgs=[1-9]", said), f"{what} does not relay:\n{said[-600:]}"
        print(f"    relays over {what}", flush=True)
    # Something on the server itself that would answer.
    sh(inside("srv", f"sh -c '{tool}turnutils_peer -L {INSIDE} -p 9999 >/dev/null 2>&1 &'"))
    for peer in (INSIDE, "10.0.0.1", SERVER, "127.0.0.1", "169.254.169.254", "192.168.10.2", "100.64.0.1"):
        said = ask("", SERVER, peer)
        denied = f"A peer IP {peer} denied" in (lab.folder / "coturn.log").read_text()
        assert (denied or "error 403" in said or peer in (INSIDE, SERVER)) and not re.search("tot_recv_msgs=[1-9]", said), f"{peer} is not refused:\n{said[-600:]}"
    print("    refuses private addresses and the server's own", flush=True)


def slow_and_lossy(lab):
    """Relayed over 4G as it is on a train: 150 ms more, 3 % lost, both ways."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    sh(inside("nata", "tc qdisc add dev wan root netem delay 75ms 20ms loss 3%"))
    sh("tc qdisc add dev wnata root netem delay 75ms 20ms loss 3%")
    lab.send("a", 5)(180)
    assert "ready=true" in lab.state("a"), lab.state("a")

def connect_slow_and_lossy(lab):
    """The connection itself is made over that line."""
    sh(inside("nata", "tc qdisc add dev wan root netem delay 75ms 20ms loss 3%"))
    sh("tc qdisc add dev wnata root netem delay 75ms 20ms loss 3%")
    connect(lab, "turn", 60, nata=SYM, natb=SYM)

def limited_line(lab):
    """A 4 Mbit/s line: how much of it a relayed connection fills."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    sh(inside("nata", "tc qdisc add dev wan root tbf rate 4mbit burst 32k latency 200ms"))
    took = lab.send("a", 8)(90)
    assert 8 * 8.39 / took > 1.5, "slower than it was on 1 January 2027 (1.9 Mbit/s)"

def both_udp_blocked(lab):
    """Neither network lets UDP out: not possible through one server; it must say so."""
    for home in ("nata", "natb", "natc"):
        lab.net.nat(home, **(TCP if home != "natc" else {}))
    lab.servers()
    lab.peers()
    lab.until("both met through the relay and say why", lambda: any("blocks the connection" in lab.state(role) for role in "ab"), 300)

def used_up(lab):
    """The day's traffic budget is spent: no TURN, and it says so."""
    for home in ("nata", "natb", "natc"):
        lab.net.nat(home, symmetric=True)
    lab.servers()
    lab.pause.touch()
    lab.peers()
    lab.until("says that today's share is used up", lambda: any("used up" in lab.state(role) for role in "ab"), 300)
    lab.pause.unlink()
    lab.tell("a", "retry")
    lab.tell("b", "retry")
    lab.ready("turn", 60, "works again when the budget is back")

def relay_restart(lab):
    """The relay restarts: a direct connection never notices, and the next one finds it again."""
    connect(lab, "direct")
    lab.stop("relay")
    time.sleep(15)
    assert all("ready=true" in lab.state(role) for role in "ab"), "the direct connection fell with the relay"
    lab.relay()
    lab.until("both back at the relay", lambda: all("relay=Online" in lab.state(role) for role in "ab"), 90)
    lab.send("a", 5)(60)

def turn_restart(lab):
    """coturn restarts under a relayed connection: it is made again by itself."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    lab.stop("coturn")
    lab.away()
    lab.coturn()
    lab.ready("turn", 120, "relayed again")

def network_switch(lab):
    """Wi-Fi to mobile data in the middle of a file."""
    connect(lab, "direct", natc=SYM)
    sh(inside("natb", "tc qdisc add dev wan root tbf rate 40mbit burst 256k latency 100ms"))
    wait = lab.send("b", 60)
    time.sleep(3)
    lab.net.plug("a", 3)
    lab.tell("a", "network")
    lab.until("a noticed", lambda: "ready=false" in lab.state("a"), 60)
    lab.ready("turn", 90, "connected from the new network")
    wait(300)

def interrupted_file(lab):
    """A large file, the line dead for 40 s in the middle: whole, and not from the start again."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    sh(inside("nata", "tc qdisc add dev wan root tbf rate 80mbit burst 256k latency 100ms"))
    wait = lab.send("a", 20)
    time.sleep(10)
    lab.net.cut("nata")
    time.sleep(40)
    lab.net.cut("nata", on=False)
    wait(300)

def coming_home(lab):
    """From mobile data into the same Wi-Fi: the connection moves to the Wi-Fi."""
    connect(lab, "turn", nata=SYM)
    lab.net.plug("a", 2, 3)
    lab.tell("a", "network")
    lab.ready("lan", 60, "on the Wi-Fi")
    lab.until("near, as unlock and the fast lane need", lambda: all("nearby=true" in lab.state(role) for role in "ab"), 20)
    lab.send("a", 50)(60)
    time.sleep(30)
    assert all("ready=true" in lab.state(role) and 'Some("lan")' in lab.state(role) for role in "ab"), "did not stay on the Wi-Fi"

def leaving_home(lab):
    """From the same Wi-Fi out onto mobile data and back, twice."""
    lab.net.plug("a", 2, 3)
    connect(lab, "lan", natc=SYM)
    for turn in (1, 2):
        lab.net.plug("a", 3)
        lab.tell("a", "network")
        lab.ready("turn", 120, f"away {turn}")
        lab.net.plug("a", 2, 3)
        lab.tell("a", "network")
        lab.ready("lan", 90, f"home {turn}")

def sleep_and_wake(lab):
    """One computer sleeps for 100 s."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    lab.running["b"].send_signal(signal.SIGSTOP)
    lab.until("a knows", lambda: "ready=false" in lab.state("a"), 90)
    time.sleep(60)
    lab.running["b"].send_signal(signal.SIGCONT)
    lab.tell("b", "woke")
    lab.ready("turn", 90, "awake again")

def quiet(lab):
    sent = lambda: int(sh("ip netns exec srv cat /sys/class/net/eth0/statistics/tx_bytes"))
    time.sleep(10)
    before = sent()
    time.sleep(300)
    per = (sent() - before) / 300
    print(f"    {per:.0f} bytes a second for a pair, {per * 86400 * 30 / 1e6:.0f} MB in 30 days", flush=True)


def quiet_direct(lab):
    """What an idle pair costs the server in bytes out, connected directly."""
    connect(lab, "direct")
    quiet(lab)


def quiet_relayed(lab):
    """The same through TURN."""
    connect(lab, "turn", nata=SYM, natb=SYM)
    quiet(lab)


def released_beside_relay(lab):
    """Today's app without the relay beside a later one with it, then updated in place."""
    lab.net.plug("a", 2, 3)
    for home in ("nata", "natb", "natc"):
        lab.net.nat(home)
    lab.servers()
    lab.peer("a", released=True)
    lab.peer("b")
    lab.ready("lan", 60, "today's app and the later one connect")
    lab.send("a", 20)(60)
    lab.send("b", 20)(60)
    lab.net.plug("a", 3)
    lab.tell("a", "network")
    lab.away()
    time.sleep(20)
    lab.net.plug("a", 2, 3)
    lab.tell("a", "network")
    lab.ready("lan", 90, "back on the same Wi-Fi")
    lab.stop("a")
    lab.net.plug("a", 3)
    lab.peer("a")
    lab.ready("direct", 90, "updated, away from home, never paired again")


CASES = [server_ports, ipv6_direct, stun_direct, stun_direct_slow, one_symmetric, both_symmetric, udp_blocked, only_443,
         slow_and_lossy, connect_slow_and_lossy, limited_line, both_udp_blocked, used_up, relay_restart, turn_restart,
         network_switch, interrupted_file, coming_home, leaving_home, sleep_and_wake, quiet_direct, quiet_relayed, released_beside_relay]


def run(case):
    lab = None
    try:
        lab = Lab(case.__name__)
        case(lab)
    except (AssertionError, SystemExit) as error:
        raise SystemExit(f"    FAILED {error}")
    finally:
        if lab:
            lab.close()


def main():
    known = {case.__name__: case for case in CASES}
    if sys.argv[1:2] == ["--inside"]:
        return run(known[sys.argv[2]])
    failed = []
    for name in sys.argv[1:] or known:
        print(f"{name}: {known[name].__doc__.splitlines()[0]}", flush=True)
        # Fresh namespaces per case; everything in them ends with it.
        done = subprocess.run(["unshare", "-Urnmpf", "--mount-proc", "--kill-child", sys.executable, __file__, "--inside", name])
        failed += [name] * (done.returncode != 0)
        print(f"  {'FAILED' if done.returncode else 'ok'}", flush=True)
    raise SystemExit(f"failed: {', '.join(failed)}" if failed else 0)


main()
