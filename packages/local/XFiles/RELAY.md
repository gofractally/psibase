# A host's relay (STUN/TURN) beside the node

**UNTESTED.** No relay was installed where this was written, so nothing
below has run: not the configuration, not the script. The option names are
coturn's as its documentation gives them, written from memory; check each
against the `turnserver` you install (`turnserver --help`, its
`turnserver.conf` sample) before relying on it. What IS tested is the node's
side: `GET /v1/ice` and `POST /relay-usage` of `x-files` (`XFILES.md`, "The
relay"; `service/src/tests.rs`, `public_files_statements_and_the_relay`).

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
no-loopback-peers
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
no-tlsv1
no-tlsv1_1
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

coturn writes a line when a session ends, of this kind (**check the exact
form your version writes**):

```
<time>: session 001000000000000001: usage: realm=<…>, username=<1797144188:alice.chat>, rp=…, rb=<bytes received>, sp=…, sb=<bytes sent>
```

A script of this shape, run every few minutes, posts them. It is safe to
run over the same lines again: an id is counted once.

```sh
#!/bin/sh
# relay-usage.sh <turn log> <node socket> <x-files host name>
# UNTESTED: written without a relay to try it on.
# Posts each ended relay session in the log to the node, once.
set -eu
LOG=$1; SOCKET=$2; HOST=$3
awk '
  /session [0-9]+: usage:/ {
    id = ""; user = ""; rb = 0; sb = 0
    for (i = 1; i <= NF; i++) {
      if ($i == "session") { id = $(i + 1); sub(/:$/, "", id) }
      if ($i ~ /^username=</) { user = $i; sub(/^username=</, "", user); sub(/>,?$/, "", user) }
      if ($i ~ /^rb=/) { v = $i; sub(/^rb=/, "", v); sub(/,$/, "", v); rb = v + 0 }
      if ($i ~ /^sb=/) { v = $i; sub(/^sb=/, "", v); sub(/,$/, "", v); sb = v + 0 }
    }
    # Only names of the node'"'"'s own making: digits, a colon, account.app.
    if (id != "" && user ~ /^[0-9]+:[a-z0-9-]+\.[a-z0-9-]+$/)
      printf "%s{\"id\":\"%s %s\",\"username\":\"%s\",\"bytes\":%d}", (n++ ? "," : ""), FILENAME, id, user, rb + sb
  }
  BEGIN { printf "{\"entries\":[" } END { printf "]}" }
' "$LOG" > "$LOG.report"
curl -sS --fail --unix-socket "$SOCKET" -H "Host: $HOST" -H 'Content-Type: application/json' \
  --data-binary @"$LOG.report" http://localhost/relay-usage
```

Limits of this, to know:

- at most 1,000 entries a post: rotate the log, or split the report;
- a session's id in the log may be reused after the relay restarts, so the
  id posted here is the log file's name and the session's number together:
  rotate the log when the relay restarts;
- a session that has not ended is not in the log yet: a long call is counted
  when it ends. coturn can also publish running totals to a redis database;
  a script reading those could post interim figures under one id only if
  the node summed differences, which this version does not: use the ended
  sessions;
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
- An account is given at most 30 credentials an hour, and none once its
  month's transfer at the host is used.
