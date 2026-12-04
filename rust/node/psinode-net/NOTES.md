# psinode-net: notes

The message types and their framing (task T05) are described in
`rust/node/psinode-difftest/NOTES.md`. This file is about the peer link.

## The peer link (task T15 of `doc/rust-node-port-plan.md`)

"Verified" below means checked against a running C++ `psinode` 0.29.0
(`/Users/dlarimer/psibase-cpp-reference`, run in place, never written to) or
against bytes it produced. Where something rests only on reading the C++
sources or on Rust tests against a scripted peer, it says so.

### What exists

| File | What | C++ it stands for |
|---|---|---|
| `src/connector.rs` | `PeerUrl`, `build_request`, `check_reply`, `Connector`, `TlsConnector` | `XPeers::connect` + `onP2P`, `XHttp::websocket`, `send_request.cpp` |
| `src/connection.rs` | `Connection`, `LinkConfig`, `CloseCode`, `LinkError`, `DisconnectReason`, `XPeersState`, the read / write / close task | `http::WebSocket` in p2p mode (`websocket.hpp`, `websocket.cpp`), `connection_base` |
| `src/peer_manager.rs` | `PeerManager`, `PeerEvents`, `PeerEvent`, `SendTicket` | `peer_manager.hpp` |
| `src/routing_base.rs` | `RoutingBase`, `NetEvent` | `routing_base.hpp` |
| `src/reconnect.rs` | `UrlRow`, `ReconnectConfig` | the URL table and timers of `XPeers.cpp` |
| `tests/link.rs` | 19 tests against scripted fake peers (offline) | |
| `tests/live.rs` | 3 ignored tests against a live C++ node | |
| `live/p2p_live.py` | boots the C++ nodes, runs `tests/live.rs`, compares | |

### How to run

From `rust/node`. `external/psio` must exist (see `psinode-difftest/NOTES.md`).

```sh
# Offline: codec goldens, the link against fake peers, the reconnect rule.
perl -e 'alarm 600; exec @ARGV' cargo test -p psinode-net
perl -e 'alarm 600; exec @ARGV' cargo clippy --no-deps -p psinode-net --all-targets

# Live, against C++ nodes booted from an existing build (about 4 minutes).
# Needs ws-relay: cargo build -p psinode-difftest
perl -e 'alarm 570; exec @ARGV' python3 psinode-net/live/p2p_live.py \
      --build /Users/dlarimer/psibase-cpp-reference --time-limit 540
```

The live script makes a new `/tmp/psinode-rs-p2p-*` directory for
everything (node databases, the compiled-service cache, recordings), gives
every node a unix socket inside it and node `a` one loopback TCP port chosen
by the system, kills every child by PID however it ends, lists any process
whose command line still names the directory (and fails if there is one),
and deletes the directory on success (`--keep` keeps it). It copies the
compiled-service cache of earlier capture runs
(`/tmp/psinode-rs-fixtures-cache/native-aot`) into its own directory if that
exists; this only saves compile time. The three live tests can also be run
by hand against any node: see the head of `tests/live.rs`.

### The handshake, as observed on the wire

1. **Transport.** A unix socket path, or TCP to the host of the URL.
   `x-peers` turns `host:port` into `http://host:port`; `https://` means
   TLS. The C++ node resolves and connects to the *request host*,
   `x-peers.<host>`, not the URL's host (`send_request.cpp`,
   `StringEndpoint{host, ...}`), and uses that name for SNI.
2. **Upgrade request.** Byte for byte what C++ node `b` sent to a listener
   that only reads, and what the Rust connector sent to the same listener
   (the key replaced; verified equal):

   ```text
   GET /p2p HTTP/1.1\r\n
   Host: x-peers.psibase.localhost\r\n
   Connection: Upgrade\r\n
   Upgrade: websocket\r\n
   Sec-WebSocket-Key: <24 characters: base64 of 16 random bytes>\r\n
   Sec-WebSocket-Version: 13\r\n
   \r\n
   ```

   For a TCP URL the host is `x-peers.<host>[:port]`. With a stored login
   token, `Authorization: Bearer <token>` comes directly after `Host`
   (from the code: Beast writes fields in the order they were set; not
   observed, the test nodes run with `--p2p`). No subprotocol, no
   extension, no `Origin`, no `User-Agent`.
3. **Reply.** `101`, `Upgrade: websocket`, `Connection: Upgrade`,
   `Sec-WebSocket-Accept`. The connector checks what
   `isWebSocketHandshake(request, reply)` checks, and refuses a selected
   subprotocol or extension. Other statuses (from the code): `401` / `403`
   not accepted as a peer, `426` not a WebSocket request, `400`
   cross-origin.
4. **Service messages**, binary, from each side's `x-peers`:
   `IdMessage{nodeId: u64, connectionId: i32}` (14 bytes) then
   `HostnamesMessage{hosts}`. The accepting side answers the host names
   with `CheckDuplicatesMessage` (2 bytes). The Rust connector sends the
   first two right after the `101`; `XPeersState` records what the peer
   says (`PeerInfo::identity`). Verified: the C++ node logged `x-http::recv
   succeeded` twice and its `/peers` listed the Rust peer with the host
   names it had sent (`["rs", "psibase.localhost"]`).
5. **Native messages.** `InitMessage{version: 0}` (`01 04 00000000`) from
   both sides, sent by `RoutingBase::connect`. Then the layers above the
   link speak: a node with an empty chain says `HelloRequest{id: 0, num: 1,
   committed: true}` (41 bytes; the live test sends it, the link does not)
   and is sent every block from 2 on, one `BlockMessage` each, with no
   request. The producer also sent one `RouteUpdateMessage` for itself, its
   own `HelloRequest` (its head), and a `StateChecksumMessage` per
   checkpoint.

The order between the service messages and the native ones is not fixed in
the C++ node: they come from two threads. In seven recorded C++ sessions
(`psinode-difftest/fixtures`) the connecting side sent `Id, Init, Hello,
Hostnames` six times (or with a route update in between) and `Init, Hello,
Id, Hostnames` once; the accepting side sends `Id, Hostnames, Init, ...`.
What is fixed is the order within each kind (`Id` before `Hostnames`;
`Init` before everything native), and the Rust link keeps that: it sends
`Id, Hostnames, Init`, then whatever the layer above sends.

### Limits and behaviour, with their C++ sources

| Rule | Source | Rust | Verified |
|---|---|---|---|
| One protocol message per WebSocket message, written binary; the kind of a received message is not examined | `websocket.hpp` (`QueueItem::binary`), `handleP2P` | same | live: only binary seen; fake peer: a text message is taken |
| First byte < 64: native; >= 64 or empty: `x-peers` | `websocket.cpp:95-120` | `connection.rs` `read_loop` | live (both kinds flow); fake peer |
| Largest message read: 16 MiB (16,777,216 bytes) exactly; one byte more fails the connection with close code **1009** and the log line "The WebSocket message exceeded the locally configured limit" (warning) | Beast's default `read_message_max`; nothing sets it | `LinkConfig::max_message_size`; close 1009; `LinkError::MessageTooBig` | **live: a 16 MiB message of an unhandled type was read and ignored, the connection stayed; 16 MiB + 1 got close 1009 and that log line.** The plan marked the limit as inferred. Fake peer: the edge at a small limit, single frame and fragmented |
| A malformed WebSocket frame fails the connection with close code 1002 | Beast | same; `LinkError::Protocol` | fake peer only (5 kinds of bad frame). Not provoked against the C++ node |
| A body that does not decode: warning with the decoder's text, the peer is disconnected | `routing_base.hpp:102-133` | `RoutingBase::recv` → `disconnect(peer, Error)` | live from the peer's side (C++ logged "pssz: record fixed region truncated" and closed); fake peer for the Rust side |
| `InitMessage` with another version: disconnected, nothing logged above debug | `routing_base.hpp:161-169` | same | live, fake peer |
| A type below 64 with no handler: ignored | `recv_impl` | same | live (the 16 MiB message), fake peer |
| A service message that does not decode, an unknown service type, an empty message: the service call fails (warning), the connection stays | `XPeers::recvP2P`, `handleMessage` | logged, connection stays | fake peer only |
| Close codes: normal 1000, duplicate and error 1008, shutdown 1001, restart 1012 | `translate_close_code` | `CloseCode::websocket_code` | **The C++ node does not send them** ("TODO: propagate code"): live, it closed with **1000** after a malformed message and after a wrong version. The Rust link sends the translated code |
| Messages accepted for writing before a close are written before the close frame | `WebSocketImpl::close`, state `draining` | the writer drains the outbox on a local close | fake peer |
| A close by the peer is logged at info ("The WebSocket stream was gracefully closed at both endpoints"), anything else at warning | `WebSocket::error` | info for a close, warn for an error | live: that line, at info, for every Rust close |
| No pings, no idle timeout, no handshake timeout, no write timeout | no `set_option` on the stream anywhere; no timer in `send_request.cpp` | pings and idle timeout exist and are **off** by default; see "differences" for the two timeouts that are on | live: 65 s with neither side pinging |
| Pings from the peer are answered | Beast | tungstenite | fake peer (the other way round) |
| Receives are handled one at a time; the next message of a connection is read only after the previous one was handled | `peer_manager::async_recv` | one bounded event queue for all peers (`event_capacity`, default 8); a full queue stops the reads | fake peer: a peer writing 38 MiB stalled until the consumer read |
| The outbox is an unbounded deque; block sends wait for the previous write | `async_write`, `blocknet` `send_handler` | bounded outbox (`outbox_capacity`, default 256 messages); `async_send` fails with `Full`, `send().await` waits | fake peer |
| Reconnect to configured peers: 30 s base, +30 s per failed attempt, at most 300 s; a connection that outlived the window is replaced at once | `XPeers.cpp` `timeoutBase/Delta/Max`, `removeUrl`, `onTimer` | `reconnect.rs`, `PeerManager::add_url` | Rust only (unit test of the rule; fake peer with scaled-down times). Not compared with a C++ node's timing |
| Peer ids are an `int` counting from 0 in the order connections are added | `peer_manager::add_connection` | same | fake peer |
| Duplicate-connection detection | `XPeers.cpp:272-475` | messages recorded, nothing closed (needs an incoming connection from the same node to exist) | not exercised; `DuplicateConnectionMessage` never occurred |

### The API for T16

```rust
let (peers, events) = PeerManager::new(PeerManagerConfig { connector: ConnectorConfig {
    node_id, hosts, tls, ..Default::default() }, ..Default::default() });
let mut net = RoutingBase::new(peers.clone(), events);

peers.connect("/path/to/socket").await?;      // one attempt (POST /connect)
peers.add_url("https://node.example")?;       // kept connected (the `peers` option)

while let Some(event) = net.next_event().await {
    match event {
        NetEvent::Connect { peer, info } => { /* InitMessage is already queued:
                                                 routing connect, then consensus connect */ }
        NetEvent::Message { peer, message } => { /* a decoded `Message` */ }
        NetEvent::Disconnect { peer, reason } => { /* exactly one per Connect */ }
    }
}
net.async_send(peer, &message)?;              // queue; Err(Full) if the peer does not read
net.send(peer, &message).await?;              // wait for room and for the write (block sender)
peers.disconnect(peer, CloseCode::Error);     // C++ peers().disconnect(peer)
peers.peer(peer);                             // ConnectionInfo + what its x-peers said
peers.shutdown(false).await;                  // close all (1001), wait, at most close_timeout
```

* `PeerEvents::recv` / `RoutingBase::next_event` are cancel-safe, so they
  can sit in a `select!` beside timers.
* Events of all peers come through one queue in the order the C++ chain
  thread would see the calls; for one peer always `Connect`, messages in
  wire order, `Disconnect`. After `disconnect(peer, ..)` no further message
  of that peer is delivered (C++ `if (!c->closed)`); its `Disconnect` event
  follows when the close has finished.
* `RoutingBase::recv` consumes `InitMessage`, ignores unhandled types and
  disconnects on a frame that does not decode, as `routing_base::recv`
  does. T16's `shortest_path_routing` builds on it: its `connect` is "after
  `NetEvent::Connect`".
* `PeerManager` itself deals in framed bytes (`PeerEvent::Message { data
  }`, `async_send(id, Vec<u8>)`), like the C++ class; a mock link for T16's
  replay tests can produce `NetEvent`s directly.
* `Message` values for signed messages carry the signature unverified:
  `routing_base::recv(SignedMessage<T>)` verifies through `chain()`, which
  is T16's.
* For replaying captures there is no need for sockets: `RoutingBase::recv`
  is the only stateful piece, and it only needs a `PeerManager` to call
  `disconnect` on.

### What differs from the C++ node

1. **Handshake interleaving** (above): `Id, Hostnames, Init, Hello` where
   C++ node `b` in the same run sent `Id, Init, Hello, Hostnames`. Both
   occur among C++ nodes; nothing depends on it (the two kinds go to two
   different consumers). The native messages are byte-identical; the
   `IdMessage` differs in the random node id; the host names are this
   node's.
2. **After the handshake the link sends nothing by itself.** C++ node `b`,
   following the same producer, sent `RequestRoutesMessage`,
   `RouteUpdateMessage` and re-broadcast every `StateChecksumMessage` it
   received. Those come from `shortest_path_routing` and `blocknet`, the
   layers above the link: T16. The producer logged nothing about their
   absence and kept sending blocks.
3. **Timeouts the C++ node does not have**: connect (30 s), upgrade and
   service handshake (30 s), close (5 s: after that the transport is
   dropped; the C++ p2p socket waits for the peer indefinitely). Each is a
   field of `ConnectorConfig` / `LinkConfig`. Write timeout, pings and idle
   timeout exist and default to off.
4. **Bounded queues** (outbox, events) where the C++ has an unbounded
   outbox and a one-message read-ahead per connection.
5. **Close codes are sent** (1008 for a malformed message, 1001 / 1012 on
   shutdown / restart); the C++ node always sends 1000.
6. **`ws://` and `wss://` URLs** are taken as `http` / `https`.
   `XPeers::connect` tests for those schemes, but `splitURL` never returns
   them, so the C++ node treats `ws://host` as a unix-socket path.
7. **Resolution fallback.** The C++ node resolves only `x-peers.<host>`.
   The connector tries that, then `<host>`, then loopback for a
   `*.localhost` name, so an address literal works. The `Host` header is
   the C++ one in every case.
8. **A message read but not yet taken by the consumer is dropped when the
   link fails or is closed locally** in that moment. The C++ node has at
   most one such message and handles it first.
9. **`direct_routing` is not ported**: `psinode` uses
   `shortest_path_routing` (T16). A `ProducerMessage` frame is ignored, as
   the C++ node ignores it.
10. **The service handshake lives in the connector**, not in a service.
    Since T20 a node with its node-local services does not use this
    connector at all: its peers are the real `x-peers`' (the WebSocket
    hand-over, `../psinode/NOTES.md`, "Peers through services (T20)"). The
    connector, the connection task, the manager and `reconnect.rs` remain
    as the link of a node *without* local services (a binary with no
    `share/psibase/packages` beside it), and of this crate's own tests and
    live script; the message types, the framing and `decode_native` are
    used by both links.

### Changed by the sync task (T16, T17)

`src/connection.rs`: three `log::trace!` lines, target `p2p-link` (the
start and end of each write with its size; each native message read).
Nothing else. They located a starvation that was not the link's: with the
link's tasks on the same current-thread runtime as block execution, a
multi-megabyte write got one socket buffer per pass of the scheduler.
**Run the link on worker threads** (`../psinode/NOTES.md`, "Threads"). And
a consumer that stops reading `PeerEvents` before `shutdown` has finished
holds the connection tasks (they report their end through that queue)
until `shutdown`'s own limit: keep draining it.

### Why tokio-tungstenite

`tokio-tungstenite 0.28` / `tungstenite 0.28` on `tokio 1.49`, with
`futures-util 0.3.30`, `httparse 1.10`, `log 0.4`, `rand 0.9`: every one of
them was already in `rust/Cargo.lock` at that version (`clpsi` uses
tokio-tungstenite with the same feature set, `psinode-difftest` uses
tungstenite), so nothing new is downloaded or compiled twice.

* The link needs WebSocket framing with limits, automatic pong and a close
  handshake, on an arbitrary async stream (unix socket, TCP, a TLS session
  from the caller). `WebSocketStream::from_partially_read` gives exactly
  that and nothing else.
* The HTTP upgrade is written by hand (30 lines) rather than by
  tungstenite's client or by `hyper`: the request must be byte for byte the
  C++ one (header order, no extras), tungstenite's client writes its own
  header order, and `hyper` would bring a connection pool and an HTTP state
  machine for one request. `httparse` reads the reply.
* `fastwebsockets` is not in the lock file and would need `hyper` for the
  upgrade; its advantage (throughput) does not matter at one block a
  second.
* No TLS library in this crate: `TlsConnector` is a one-method trait.
  `tokio-rustls 0.26` is in the lock file (through `clpsi`); a
  `rustls`-backed implementation is about 20 lines in the node binary
  (T17), which also owns the trust store (`--tls-trustfile`).

`rust/Cargo.toml` is unchanged. `rust/Cargo.lock`: seven lines, the new
dependency names in the `psinode-net` entry; no package added, no version
changed.

### What an incoming listener needs

Not built (not required for M1). It is small, because everything after the
upgrade is shared:

1. An HTTP server that takes `GET /p2p` with `Host: x-peers.<node host>` on
   the node's listener (unix, TCP, TLS). In the plan this is T19's HTTP
   server and T20's `x-peers`; until then a 60-line accept loop would do:
   read the request with `httparse`, apply `checkP2PAuth` (`p2p = on`, or a
   login token of a peer user: needs the token check of `x-admin` /
   `transact`, which is not ported), refuse a cross-origin `Origin` with
   `400`, answer `426` to a non-upgrade request, write the `101` with
   `derive_accept_key`.
2. `Connection::from_upgraded(stream, leftover, Role::Server, info, config)`
   with `outgoing: false`, then the same two service messages, then
   `PeerManager::add_connection`.
3. In `XPeersState::recv`: an accepting side answers `HostnamesMessage`
   with `CheckDuplicatesMessage`, and with both directions present the
   duplicate rule of `XPeers.cpp:272-475` becomes reachable and must be
   ported (which of two connections to the same node id closes).
4. Tests: the fake peers of `tests/link.rs` turned round, and a C++ node
   told to `POST /connect` to the Rust listener (the live script already
   does that against its raw listener to record the C++ request).

### Results of the live run (2026-12-02, psinode 0.29.0)

`live/p2p_live.py` was run three times: a short one (20 s connected) while
the script was being written, in which one check failed because of a
mistake in the script (a string compared with a number), and two full ones
(65 s connected), which passed all 27 checks, the second with the code as
it is here. Numbers from that last run:

**Acceptance 1, a live C++ node** (the Rust peer connected straight to
producer `a` over its unix socket):

| Check | Result |
|---|---|
| Connected | 65.0 s, until the Rust side closed |
| `BlockMessage`s received | 78: blocks 2..=79, in order, no gap, each one's `previous` the id of the one before (asserted in the test) |
| Block ids (computed in Rust) equal to the id `a` logged ("Produced block") for that number | 78 of 78 |
| Blocks produced while the peer was connected, received as produced | 65 of 65 produced before the close; 0 missing |
| `a`'s head over HTTP afterwards | 81 (the peer left at 79) |
| Other messages received | 1 `HelloRequest`, 1 `RouteUpdateMessage`, 65 `StateChecksumMessage`; `IdMessage`, `HostnamesMessage`, `CheckDuplicatesMessage` taken by `XPeersState` |
| Requests for blocks | none: the protocol has none (plan 4.6); the empty-chain hello is the only thing sent |
| `a`'s `/peers` during the run | lists the peer with `hosts: ["rs", "psibase.localhost"]` |
| `a`'s log for the peer (157 lines) | nothing above info; "Connected", two `x-http::recv succeeded`, and at the close "The WebSocket stream was gracefully closed at both endpoints" at info |
| Errors in `a`'s log during the run | 0 |
| The same over loopback TCP (`http://psibase.localhost:<port>`, `Host: x-peers.psibase.localhost:<port>`) | 10 s, 106 blocks (the chain from 2), clean close, nothing above info |

**Acceptance 2, the bytes a C++ peer sends** (C++ node `b` and the Rust
peer, each through its own `ws-relay` to `a`; the request through a
listener that only reads):

| | C++ node `b` | Rust | |
|---|---|---|---|
| Upgrade request | 143 bytes and a 24-character key | the same bytes | identical, key excluded |
| Handshake messages | `Id, Init, Hello, Hostnames` | `Id, Hostnames, Init, Hello` | the same four; order differs between kinds (difference 1) |
| `InitMessage` | `010400000000` | `010400000000` | identical |
| `HelloRequest` (empty chain) | `2002020124` + 32 zero bytes + `01000000` | the same | identical |
| `IdMessage` | 14 bytes | 14 bytes | random node id differs; socket number 3 in both |
| `HostnamesMessage` | `["1", "psibase.localhost"]` | `["rs", "psibase.localhost"]` | this node's names |
| After the handshake | 3 `RequestRoutesMessage`, 1 `RouteUpdateMessage`, 84 `StateChecksumMessage` | nothing | difference 2: routing and gossip, T16 |
| Close | (not closed in the run) | close frame 1000 | |
| What `a` sent it | blocks, 1 `CheckDuplicates`, 1 `Hello`, `Hostnames`, `Id`, `Init`, 4 `RouteUpdate`, state checksums | the same types (1 `RouteUpdate`: `b` asks for routes again, the Rust link does not) | no type sent to Rust that was not sent to `b` |

**What `a` does with a bad peer** (from the peer's side and from `a`'s
log):

| Sent | The peer saw | `a` logged |
|---|---|---|
| a message of 16 MiB + 1 | close frame 1009 | warning "The WebSocket message exceeded the locally configured limit" |
| a message of exactly 16 MiB, type 7 | nothing; still connected after 6 s | nothing |
| a hello cut to 10 bytes | close frame 1000 | warning "pssz: record fixed region truncated" |
| `InitMessage{version: 1}` | close frame 1000 | "Received message: init: version=1" (debug), then the close |

`a` kept running and producing through all of it.

**Acceptance 3, fault tests** (`tests/link.rs`, 19 tests, no C++): the
upgrade request; refusals (401, 426, wrong accept key, not HTTP, an
unoffered extension, no such socket); a peer that never answers the upgrade
(times out); ordered delivery, identity, drain-then-close; a close by the
peer; an abrupt close; a peer that closes while this side writes; an
oversize message (16 MiB + 1 from the frame header; the edge at a small
limit, in one frame and in fragments); five malformed frames; malformed and
unhandled protocol messages; a slow consumer (the peer's writes stall);
a peer that does not read (outbox full, write timeout; close deadline); a
silent peer (kept by default, dropped with pings and an idle timeout, kept
if it answers pings); peer numbering and shutdown; the reconnect schedule;
TCP; the TLS plug; URL parsing. Every test has a 30 s limit of its own; the
file runs in 7.5 s.

**Acceptance 4**: `cargo test -p psinode-net`: 25 passed (2 unit, 4 golden,
19 link), 3 ignored (the live ones); `cargo clippy --no-deps -p psinode-net
--all-targets`: no finding.

### Judgment calls

1. **The link lives in `psinode-net`**, in modules named after the C++
   files, not in a crate of its own: T16 builds directly on it.
2. **`peer_manager` and `routing_base` are here, not left for T16** (whose
   scope in the plan lists them): the brief for T15 asks for the
   manager-level API, and the live test needs the typed layer. T16 gets
   them finished.
3. **The hello is not the link's.** The live test sends the one hello of an
   empty chain itself; the hello exchange is `blocknet` (T16).
4. **The service handshake is sent**, although the plan's T15 says frames
   of type 64 and above are simply dropped: the brief asks for what a peer
   sends, and with it the C++ node's `/peers` shows the Rust node's host
   names. `ConnectorConfig::service_handshake = false` turns it off.
5. **The main live run goes straight to the C++ node** (so that the close
   the node logs is the Rust link's own), and a second, shorter run goes
   through `ws-relay` for the wire comparison, beside C++ node `b` on its
   own relay.
6. **Logging through the `log` crate**, target `p2p`, with the C++ phrases
   ("Connected", "Sending message: ...", "Received message: ...", "Invalid
   message"). No logger is installed by the crate.
7. **The live script's node log format** adds `{Channel}` and `{PeerId}` to
   the test harness's format, to tie log lines to one connection.
8. **65 s, not the plan's 10 minutes**, for the connected run: the brief's
   figure. `--seconds 600` runs the longer one (raise `--time-limit` and
   the outer alarm with it).
9. **Existing files were not reformatted.** The new files are
   `rustfmt`-clean; `messages.rs` and `tests/golden.rs` were not before
   and are untouched.
10. **`rust-version`** of the workspace says 1.64; the new code uses
    `let ... else` (1.65) and was built only with stable 1.100. tokio 1.49
    itself needs a newer compiler than 1.64.

### What was not verified

* **TLS.** No TLS session was opened: the test nodes have no certificate,
  and the crate has no TLS implementation, only the plug (`TlsConnector`),
  which is exercised by a stand-in that passes bytes through and records
  the server name. That the C++ node uses `x-peers.<host>` for SNI is from
  the code.
* **The bearer token.** Its position in the request is from the code; no
  node that requires a token was run.
* **Reconnect timing against C++.** The rule is ported from `XPeers.cpp`
  and tested in Rust; no C++ node's reconnect schedule was timed.
* **Ten minutes of idle traffic.** The plan's acceptance for T15 says 10
  minutes; the run here is 65 s (the task brief's figure), on a chain that
  produces a block a second.
* **"Frames equal those `p2p-tap` records at the same heights."** Not
  compared frame by frame against a tap in the same run. What was compared:
  every received block's id (computed in Rust from the received bytes)
  with the id the producer logged for that height; and that the producer
  sent the Rust peer the same message types it sent C++ node `b`.
* **Malformed WebSocket frames against the C++ node** (only an oversize
  message and malformed protocol messages were sent to it).
* **Duplicate connections**, `DuplicateConnectionMessage`.
* **A peer on a real network**: loss, slow links, a half-open TCP
  connection. With the C++ defaults (no ping, no idle timeout) a half-open
  connection is never noticed, in either implementation; T17 should
  probably turn `ping_interval` / `idle_timeout` on and say so.
* **Accept / reject parity of the codec on malformed input** remains as in
  `psinode-difftest/NOTES.md`: the two malformed messages sent live were
  refused by both, which is two points, not a proof.
* **Long runs and many peers**: one manager, at most three connections at
  a time, minutes not days.
