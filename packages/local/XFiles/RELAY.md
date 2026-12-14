# A host's relay (STUN/TURN) beside the node

**TESTED ON ONE MACHINE, ON LOOPBACK (coturn 4.19.2, 2026-12-13); NOT
TESTED on a public address, with TLS, or through a firewall.** What ran:
the node's credential (`/v1/ice`) accepted by the relay; a forged and an
ended credential refused (401); two peers in a headless Chromium connected
ONLY through the relay (`iceTransportPolicy: "relay"`, both ends `relay`
candidates) carrying 2 MiB compared byte for byte; `relay-usage.sh` (beside
this file) reading the relay's real log and the bytes appearing once in the
account's signed statement; no credential for an account with nothing
left. The TEST configuration differed from the one recommended below in
exactly three things, because both test peers were on the same machine: it
listened and relayed on 127.0.0.1 only, had no TLS, and had
`allow-loopback-peers`, **which a real relay must never have**. So the
`denied-peer-ip` list below, TLS (`turns:`), `external-ip` and the
firewall's port range are written from coturn's own `--help` of that
version and have NOT run. Option names were checked against
`turnserver --help` of 4.19.2; check them against yours.

A relay is optional. A host without one is a host like any other, and a
person's calls do not depend on any host's relay: `/v1/ice` is one source
of servers that a client adds to whatever the person configured themselves.

## What runs where

- `psinode` has no UDP and does not relay. The relay is its own process,
  run by the host's operator on a machine with a public address (it may be
  the node's machine).
- The node and the relay share **one secret**. The node hands a signed-in
  account a user name and a password that end in an hour
  (`<unix time it ends>:<account>.<app>`, `base64(HMAC-SHA1(secret, name))`);
  the relay recomputes the password from the name and the secret. The relay
  needs no list of accounts, no database, and nothing from the chain.
- The relay's record of each ended session (who, how many bytes) is posted
  to the node, which counts it into that account's month (`relay_bytes`:
  its allowance, its statement).

## 1. The secret

Make one, at least 32 random characters, on the operator's machine, e.g.
`openssl rand -hex 32`. It goes in two places and nowhere else: the relay's
configuration (`static-auth-secret`) and the node (`POST /config`, below).
No door of the node answers it back. Changing it ends every credential at
once; that is the only way to revoke one before its hour is over.

## 2. The relay (coturn `turnserver.conf`)

```
# Who may use it: only holders of a credential made with the shared secret.
use-auth-secret
static-auth-secret=<the secret>
realm=<the host's domain>

# Where it listens. 3478 UDP and TCP; 5349 TLS (for networks that pass only TLS).
listening-port=3478
tls-listening-port=5349
cert=/path/to/fullchain.pem
pkey=/path/to/privkey.pem
# The public address, where the machine is behind address translation.
# external-ip=<public address>/<private address>

# The ports relayed traffic uses: open exactly this range in the firewall.
min-port=49160
max-port=49999

# NOT AN OPEN RELAY, AND NOT A WAY INTO THE OPERATOR'S OWN NETWORK:
# refuse to relay to loopback, private, link-local and multicast addresses.
# (coturn 4.19 refuses loopback peers unless `allow-loopback-peers` is
# given: never give it. The 127/8 and ::1 lines below say it again.)
no-multicast-peers
denied-peer-ip=0.0.0.0-0.255.255.255
denied-peer-ip=10.0.0.0-10.255.255.255
denied-peer-ip=100.64.0.0-100.127.255.255
denied-peer-ip=127.0.0.0-127.255.255.255
denied-peer-ip=169.254.0.0-169.254.255.255
denied-peer-ip=172.16.0.0-172.31.255.255
denied-peer-ip=192.0.0.0-192.0.0.255
denied-peer-ip=192.168.0.0-192.168.255.255
denied-peer-ip=198.18.0.0-198.19.255.255
denied-peer-ip=224.0.0.0-255.255.255.255
denied-peer-ip=::1
denied-peer-ip=fc00::-fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff
denied-peer-ip=fe80::-febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff
# ...and the node's own public address, so the relay cannot be pointed at it:
# denied-peer-ip=<the node's public address>

# One account cannot take the relay for itself.
user-quota=12
total-quota=1200
max-bps=3000000

# Nothing but relaying.
no-cli
fingerprint
stale-nonce=600

# The record of ended sessions that the node is told of (step 4).
log-file=/var/log/turnserver/turn.log
simple-log
```

Why each group: the first makes the node's credential the only key; the
port range is what the firewall opens; the `denied-peer-ip` lines are what
keep a credential from being used to reach machines behind the relay
(a relay will send packets to any address a client names unless told not
to); the quotas bound what one stolen credential can do in its hour.

## 3. The node

Through the node's own socket (the administrator's door, as `/config`
always is):

```
curl --unix-socket <node dir>/socket -H 'Host: x-files.<domain>' \
  -H 'Content-Type: application/json' http://localhost/config --data-binary '{
    "account": "<the host's account>",
    "relay": {
      "urls": ["stun:turn.<domain>:3478",
               "turn:turn.<domain>:3478?transport=udp",
               "turn:turn.<domain>:3478?transport=tcp",
               "turns:turn.<domain>:5349?transport=tcp"],
      "secret": "<the secret>"
    }
  }'
```

`/v1/whoami` then lists the feature `ice`, and `GET /v1/ice` answers a
signed-in account. `"relay": {"urls": []}` ends it. In the Hosts registry,
the host's listing says it offers relay (`setListing`, the `relay` service).

## 4. Telling the node what the relay carried

`POST /relay-usage` takes entries `{id, username, bytes}`: `id` is any name
that is the same every time the same session is reported (the node counts
an id once and remembers it for 40 days), `username` is the relay user name
exactly as the node issued it, `bytes` is what the relay sent plus what it
received for that session.

coturn (with `log-file=` and `simple-log`) writes, for each session, lines
of this form (as 4.19.2 wrote them here):

```
2026-12-13T00:17:45.197-0600 INFO usage: realm=<hostb.localhost>, username=<1797146262:walker.ipfs>, rp=40, rb=21588, sp=40, sb=… (session 017000000000000003)
```

**one about every 2,048 packets and one when the session ends, each with
what was carried since the one before** (not a running total: a 2 MiB
transfer here made two lines per session whose sum was the transfer). So
every such line is one entry, and a long call is counted while it goes on.
The `peer usage:` lines beside them are the other side of the same packets
and are not counted again.

**`relay-usage.sh <turn log> <node socket> <x-files host name>`** (beside
this file) posts them; run it every few minutes. It is safe to run over the
same lines again: an entry's id is the line's own time and session, and the
node counts an id once.

**It counts only sessions the relay let in.** coturn also writes a usage
line, under the user name the caller CLAIMED, for a session it refused (a
wrong or ended password: about 236 bytes each, seen here). A script that
counted those would let anybody add to somebody else's bill by knocking with
their name; this one takes a session only if the log has its
`allocation new` line, which the relay writes after the password checked.

Limits of this, to know:

- start a new log file when the relay restarts (its session numbers begin
  again), and keep a log whole while sessions that began in it are open
  (the script reads where each session began);
- what two accounts' ends of one call carry is counted to each of them, for
  its own end (each end has its own session at the relay);
- the figures are the relay's own. The account sees them in its statement
  and cannot recompute them (`XFILES.md`, "The statement").

## What the operator of a relay sees, and what a stolen credential is worth

- Sees: the addresses of both ends of every relayed call, when, and how
  much; and which account asked (the user name says so). Never what was
  said or shown: calls are encrypted end to end between the two browsers
  (DTLS-SRTP), and the relay passes sealed packets.
- A credential read off somebody's device works until its hour ends, only
  for relaying, only to addresses the configuration above allows, within
  the quotas; what it relays is counted to the account it names.
- An account is given at most 30 credentials an hour, and none once what
  it used this month costs more than it paid in advance plus the host's
  `credit_limit` (its listing on chain).
