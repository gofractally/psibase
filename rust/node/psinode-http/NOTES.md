# psinode-http: the HTTP server and the node-local services (notes)

Tasks T18 and T19 of `doc/rust-node-port-plan.md`. T18 (sockets, sections
with sockets, the run queue, timers, the watchdog) is in `psinode-native`
and is described in a section of `../psinode-native/NOTES.md`; this file is
T19 and the differential results of both.

"Verified" means compared with the C++ `psinode` 0.29.0 of
`<home>/psibase-cpp-reference`, run in place and never written to.
Everything ran on arm64 macOS, rustc 1.100.0, 2026-12-02.

## Result in one paragraph

A C++ node and the Rust node at the same block (44) of the same chain were
sent the same 449 requests over unix sockets: **446 answers are equal**
(status, header fields, body bytes); the 3 that differ are one text of the
PSIO library ("First difference"). That includes the native endpoints,
routing by host, GraphQL and `pack_action` of chain services, static
content, CORS, 63 requests at the edges of the HTTP parser (36 of which the
C++ answers by closing the connection, and so does this), 17 transactions
refused before inclusion (the `r-transact` refusal of the open trace
difference among them, now the C++ text), an endless loop interrupted after
1.0 s on both with the same trace, and WebSocket sessions with an echo
service. The limits (8,192 bytes of head, 20 MiB of body) and the idle
timeout (4.0 s in four situations) were measured equal. After the same
activity the node-local databases hold the same rows wherever a row is
deterministic. `cargo test` passes offline, with 413 recorded exchanges of a
C++ node among the tests; clippy is clean.

## What exists

| Where | What | Ports |
|---|---|---|
| `src/server.rs` | listeners (TCP, unix socket, TLS), one connection: read with limits, idle timer, keep-alive, pipelining, close; the connection after a `101` | `http.cpp`, `http_session_base.{hpp,cpp}`, `http_session.hpp`, `tcp_` / `unix_` / `tls_http_session.*`, the read and write loops of `websocket.hpp` |
| `src/tls.rs` | the accepting side of TLS: the certificate chain and the key from PEM files, TLS 1.3, rustls with `ring` ("TLS listeners" below) | the `ssl::context` of `programs/psinode/main.cpp`, `tls_http_session.{hpp,cpp}` |
| `src/parser.rs` | one HTTP/1.x request from a connection, as Beast's `request_parser` takes or refuses it; `Reader` (incremental) | the Beast parser as `http_session.hpp:101-113` configures it |
| `src/message.rs` | request and response, header fields, the bytes of a response | Beast `request<vector_body>`, `response<vector_body>`, `fields`, `keep_alive`, `prepare_payload`, `obsolete_reason` |
| `src/handle_request.rs` | `handle_request`, `HttpReplyBuilder`, `HttpSocket`, `autoReply`, the native endpoints, `stampBlock`, `callClose`, `HttpConfig` | `handle_request.cpp` (of the reference build, see "The reference is newer than this tree"), `close.cpp`, `http.hpp` |
| `src/websocket.rs` | `WebSocket` (a socket a service holds), `recv`, close; `WsSink`, the socket as the event hub sees it | `websocket.{hpp,cpp}` without P2P |
| `src/init.rs` | `initialize_database`, `load_local_packages`, `TempSocket`, the package reader | `programs/psinode/init.cpp`, the parts of `package.cpp` it uses |
| `src/node.rs` | `Node` (the state of the execution thread), `Executor`, the run loop, the database callbacks, session rows | `SharedState`, `main.cpp:1716-1747`, `:1962-2060` |
| `src/lib.rs` | `prepare`, `start`, `serve`, `start_session` | `main.cpp:1749`, `:2356-2393` |
| `src/bin/serve.rs` | `psinode-http-serve`: the test binary | |
| `tests/robustness.rs`, `tests/websocket.rs`, `tests/recorded.rs`, `tests/data/recorded-unbooted.json` | acceptance 5 and 6 | |
| `live/http_diff.py`, `live/compare_subjective.py` | the live differential (acceptance 1 to 4) | plan T19's harness |

## Where this crate is, and its dependencies

A member of the **node workspace** (`rust/node/psizam`): a request is
executed by `psinode-native`, which needs the node's wasmtime. `rust/Cargo.toml`
lists it in `exclude`.

No new third-party crate. Everything was in the node workspace's lock file
already except what `rust/node/psinode` brings (below): `tokio` 1.54.1 (`rt`,
`net`, `io-util`, `sync`, `time`, `macros`), `httparse` 1.10.1,
`tokio-tungstenite` / `tungstenite` 0.28.0 (`handshake` only, as
`psinode-net`), `futures-util`, `serde_json`, `zip` 9.8.1 (`deflate`, as
`rust/psibase`); dev: `tempfile`, `sha2`. For TLS: `tokio-rustls` 0.26.6
(`ring` only, no default features), pinned exactly; it, `rustls` 0.23.46
and `ring` 0.17.14 were in the lock file (reqwest, in `rust/psibase`, uses
rustls), and the lock file's one change is that `rustls` now depends on
`ring` beside `aws-lc-rs`. The node's TLS uses the `ring` provider by
name; nothing installs a process default, so reqwest keeps the provider
it had.

`psinode-http` depends on `rust/node/psinode-options` (a member of `rust/`) for
one thing: the test binary reads the C++ command line with it and builds
the `HostConfigRow` document a C++ node started the same way publishes.
(Until the merge into the node it named `rust/node/psinode`, which was that
crate then; `rust/node/psinode` is the node now and depends on this crate.) The
library itself takes the row from its caller (`Options::host_config`), so
the node binary decides.

**In the node** (`rust/node/psinode/src/http.rs`; `rust/node/psinode/NOTES.md`, "The
HTTP server in the node"): the node's run loop is the execution thread, so
it does not call `start` and `Node::run`. Three things were added for it:
`start_on` (`x-http::startSession` and the listeners, with the caller's
`Executor`), `Node::turn` (what `Node::run` does between two jobs, for a
caller with a loop of its own), and `HttpConfig::extra_get` (targets under
`/native/` that the C++ does not have, looked at after every C++ target:
the node's status report). `psinode-http-serve` stays as the test binary of
this crate's own tests; `live/http_diff.py` takes the node's binary with
`PSINODE_HTTP_RS=<psinode-rs>`.

### Why not hyper

The task prefers hyper 1.x. I wrote HTTP/1.1 on `httparse` instead, for one
reason: **what the C++ does with a request it cannot parse is to close the
connection without a reply** (`http_session_base.cpp:105-109`), at limits
that are Beast's, and hyper answers such requests itself (400, 431, 413)
and has limits of its own. "Refuse at the same sizes" and "same answers for
malformed requests" are acceptance items; with hyper each would be a listed
difference. The cost is about 450 lines (`parser.rs`), 63 differential
cases at the parser's edges (all equal) and a robustness test set. What
Beast takes that a strict parser would not, found by the differential and
reproduced: obsolete line folding, a repeated `Content-Length` with equal
values (as fields or as a list), bytes above 0x7F in the target, any number
of hex digits in a chunk size; what it refuses that a lenient one takes: an
empty line before the request line, bare LF, two spaces in the request line.

## Native endpoints

Every request goes to `x-http::serve` first. Only when the service ends
without replying and without keeping the socket, and the target starts with
`/native/`, does the node answer itself (`HttpSocket::auto_reply`). So the
native endpoints exist on the hosts `x-http` leaves unanswered (`x-admin`),
and are 404 pages of the service elsewhere. All are under `/native/admin/`
(`handle_request.cpp:716-870` of this tree):

| Target | Method | Here |
|---|---|---|
| `status` | GET | the list of state names; `needgenesis` is cleared once the head state has a head block |
| `perf` | GET | callback `get_perf`; default: the C++ object with `memory` and `tasks` of this process on macOS (`src/perf.rs`), null elsewhere, and `events` null |
| `metrics` | GET | callback `get_metrics`; default: an empty OpenMetrics exposition |
| `keys` | GET, POST `application/json` | callbacks `get_keys`, `new_key`; default: `[]`, and a refusal |
| `keys/devices` | GET | callback; default `[]` |
| `keys/unlock`, `keys/lock` | POST `application/json` | callbacks; default: refusal |
| `push_boot` | POST `application/octet-stream` | callback; default: decodes the body, then "this node does not produce blocks" |
| `log` | WebSocket | **not ported**: answered 404 (the log is the node binary's) |
| anything else | | 404 "The resource '...' was not found." |

Method, `Content-Type` and cross-origin checks are the C++'s, with its
texts. `HttpConfig::with_native_defaults()` gives a node that holds no key
and produces nothing; the node binary replaces the callbacks
(`HttpConfig` is `http_config`).

## Routing, and what the node adds to a reply

The node does no routing: `x-http` does, from the `Host` the node passes
(without its port), and the node-local databases. What the node does to a
request (`handle_request.cpp:1003-1050`): the target must be origin-form,
`*` or `http(s)://` absolute-form, else 400 "Invalid request target"; the
method must be one of GET, POST, HEAD, PUT, DELETE, OPTIONS, else 405 with
`Allow: GET, POST, OPTIONS` and CORS headers; `Proxy-Authorization` and
`Sec-WebSocket-Extensions` are not passed on; `Host` and `Content-Type`
must be UTF-8 (400).

What it does to a service's reply (`HttpReplyBuilder::service_reply`):
`Server`; the service's headers, each name once except `Set-Cookie`;
`Content-Type` from the reply; the block stamp (`Psibase-Block`,
`Psibase-Block-Id`, added to
`Access-Control-Expose-Headers`; not on a 304 or a reply a cache may store);
the sibling-subdomain CORS rewrite; `Strict-Transport-Security` on TLS
except for localhost names; `Connection` / `Keep-Alive: timeout=N` by the
request's version and the node's state; `Content-Length` always the body's
size.

## A query that names a block (gofractally/psibase#2425; Rust first, the C++ twin follows)

`src/parking.rs` (the rules, the list, its unit tests), `Svc::park` and
`Svc::park_tick` in `src/server.rs`, `tests/parking.rs`,
`programs/psinode/tests/test_at_least_block.py` (a real node:
`rust-node-at-least-block`).

A query may carry `Psibase-At-Least-Block: N` (one field, decimal digits, a
block number; anything else and the header is as if absent). It is a
request to wait, never a condition for answering.

| the published head, the request | what happens |
|---|---|
| head >= N | runs at once |
| head < N, N - head <= 3, a session with fewer than 8 parked | **parked** until block N is published or `block interval + 500 ms` (1.5 s) after the request's arrival, then runs against the head as it is |
| N - head > 3 | runs at once (`tooFar`) |
| no session | runs at once (`noSession`) |
| the session has 8 parked | runs at once (`sessionLimit`) |

The answer of a request that was parked has `Psibase-Waited:
<milliseconds>`, whichever way its wait ended, and the name is added to
`Access-Control-Expose-Headers` after what is there (`set_waited`); an
answer that was not parked has no such header, and a service cannot set it
(`service_reply` removes it). Which way the wait ended is told by the stamp:
`Psibase-Block` below N, the block did not come.

**What a query is** (`parking::is_query`): a `GET`, or a `POST` whose path
ends in `/graphql`, that is not the node thread's (`is_node_request`: a
native endpoint, an upgrade to a WebSocket, a target that is not a path).
A pushed transaction, any other `POST`, `HEAD`, `PUT`, `DELETE` and
`OPTIONS` are never parked, whatever they carry. Nothing in the code told
queries from other requests before this (the stamp is put on every reply a
service sends); the rule is the issue's "a GET or a GraphQL POST", with the
path as the test of GraphQL.

**What a session is** (`parking::session_of`): the node has no notion of
one. `x-http` gives a request's credential to `r-transact`, which is the
only thing that can say whose it is, and that is a service's run. So the
node counts by the credential a request *presents*, unchecked: the
`Authorization` field, else the cookie `__Host-SESSION`, else the cookie
`__Secure-ANON` (the three `XHttp.cpp`'s `identifyUser` looks for), kept as
a hash under a key of the process. A request that presents none is not
parked. **Open:** a client may present a credential that is no session and
is parked all the same, eight at a time for each one it invents. What that
costs the node is a record and a connection that waits at most 1.5 s, on
no thread; a connection already serves one request at a time. If parking
is to be for signed-in users only, `session_of` is the one function to
change, and it then needs the answer of a service (or the usage record of
the connection's last request, which is the account once a request was
authenticated).

**Where it runs.** The issue has "the thread that publishes a block's state
to the query workers hands the records for that block to them; nothing on
the thread that executes blocks". In this node the publication is one
atomic swap on the thread that executes blocks (`Published::publish` in
`set_head`), so that thread cannot be the one that hands anything over. It
does nothing and is told nothing: each service thread keeps the records of
its own connections' parked requests (`ParkingList`: by block and by
deadline) and, **only while it has any**, looks at the version of the
published head every millisecond (`parking::TICK`; one load of a line that
only a publication writes, on a timer of the thread's runtime). When the
version has changed it reads the head it would run a query on and gives
every record whose block has come to its connection (`Delivered::Released`,
the way a worker's answer reaches a connection); the same look ends the
waits whose deadline has passed. So a parked request holds no thread, a
timeout needs no thread, and a release is at most a millisecond behind the
publication. The request then runs as any query does: inline, or on a
worker. A request reads the head before it parks and the next look reads it
again whatever version the last look saw (`park_seen`), so a block published
in between is not missed.

The one thing every service thread shares is the count of parked requests
per session (`Sessions`: a mutex, taken when a request is parked and when it
leaves the list; a request that is not parked takes it only if it was
refused for the limit).

**The index.** "Block N is published" is "block N is indexed" here: `x-index`
runs on the thread that executes the block, inside the block's
`write_revision` (`psinode-native/src/event_indexer.rs`), and its writes are
in the revision that becomes the head. There is no second progress to wait
for. (The C++ node has an indexer thread and needs the second condition.)

**Counters.** Six in each service thread's `ThreadStats` (`parked`,
`parkedAtBlock`, `parkedWaitEnded`, `unparkedSessionLimit`,
`unparkedNoSession`, `unparkedTooFar` in `/native/admin/rs/threads`), summed
in `/native/admin/perf` as `queryWaits` (`parked`, `atBlock`, `waitEnded`,
`sessionLimit`, `noSession`, `tooFar`; null before the server has started).
A request whose head was at N already, and one whose header is not a block
number, are counted in none.

`/native/admin/perf` also has `callbackFailures` (`onTransaction`, `onBlock`,
`callback`): the callbacks of the chain's notify rows that failed since the
node started, one for each "<kind> failed: ..." line of the log
(`psinode_native::health::counters::CallbackFailures`, added to in
`BlockContext::notify`). These are the node's, not a thread's, and are not
part of `queryWaits`. A failed callback changes nothing else: the block goes
on.

**Time.** The log's response time of a parked request has its wait in it
(it is how long the client waited); the health record's request time
(`ThreadStats::answer_us`) has not: a wait the client asked for is not the
node's time to answer. A connection's task is not larger for a request that
waits: the wait is in `session`, before `Svc::serve`, and holds a ticket and
a time (`tests/alloc.rs`: 1865 bytes for an idle connection, ceiling 2048).

**For gofractally/psibase#2419** (the `block` level of a push): the reply to
a request always leaves through the service thread that owns the
connection, also when a worker or a callback in block execution made it. So
that thread's `ParkingList` can hold the finished reply until the block is
published: a record need not have a session (`park(block, None, ...)`), and
`T` is whatever the thread needs to go on. Not built here.

**Not done:** no limit on parked requests over all sessions (see "open"
above); a request with a server that executes nothing on its service threads
(`ThreadsConfig::local` is `None`, a test's setting) is never parked.

## Limits and timeouts, with their sources

| What | Value | C++ source | Verified |
|---|---|---|---|
| Head (request line + fields) | 8,192 bytes; one more: closed | Beast `basic_parser` default `header_limit` | bisected on both: 8,192 |
| Body | 20 MiB (`max_request_size`); a larger `Content-Length` is refused when read, a chunked body when it passes | `main.cpp:2094`, `http_session.hpp:108` | 20 MiB + 1 declared, and 20 MiB + 64 KiB chunked: closed on both; exactly 20 MiB: both answer (500, see "In the C++") |
| Idle timeout | `--http-timeout` / `http-timeout` in the config file; none by default (-1 s). From the accept, and from the end of every reply, the next request must be in, whole; not running while a request is served; running while the reply is written | `http_session_base.cpp:62-95`, `:176-181`, `http_session.hpp:83` | with 4 s: silent connection, half a head, half a body, idle after a reply: closed after 4.0 s on both; a byte every 0.5 s: closed after 4.03 s on both. **One difference, meant:** when the timer fires, the Rust node looks at the socket once more (what tokio has read-ready, then a `recv(MSG_PEEK)` of its own as the last thing before the close: `bytes_waiting`) and closes only a connection with nothing in it; a request whose first bytes arrived while the timer fired (or while the thread was executing something else) is served, and a request has the idle time again from its first bytes to be in whole. The C++ closes at the timer whatever has arrived, which a client that reuses a connection `http-timeout` after its last request sees as "connection closed without response" (`programs/psinode/tests/psinode.py`, `API.request`, has the client's side of it; `live/keepalive_sweep.py` measures it: lost replies of 1968 at gaps of 3.8 to 4.2 s, Rust 11 before, 1 after (a send that met the closed socket), C++ 1) |
| Replies queued by pipelining | C++: 8, and reading pauses while a service holds a request. Here: one request at a time | `http_session_base.hpp:44` | three and twelve pipelined requests answered in order |
| WebSocket message | 16 MiB | Beast default `read_message_max` | not compared |
| Time of a query (`serve`) | none | `handle_request.cpp` "TODO: time limit" | from reading |
| Time of a posted run | the `RunRow`'s `maxTime` (the proof timeout for `verify` runs) | `BlockContext.cpp:549-552` | an endless loop pushed as a transaction: C++ 1.005 s, Rust 1.009 s, the same trace ("transaction timed out") |

A request the parser refuses, an idle timeout and a failed read close the
connection without a reply, as the C++ does. `Connection: close`, HTTP/1.0
without keep-alive and a node that is shutting down close after the reply.

## The socket model, as the server uses it

(The model itself is in `../psinode-native/NOTES.md`.)

* **A request** gets an `HttpSocket`, added to the socket set with the
  serving context as owner (`autoClose` set, one close lock). The service
  answers with `socketSend`; the reply goes to the connection at once. When
  the context ends the lock is released; the socket closes unless the
  service cleared `autoClose` in a section (a deferred reply). `on_close`
  posts to the execution thread: `x-http::close` if the service asked for
  it, the socket and its row are removed, and if nothing was sent the node
  answers (the native endpoints, the failure's text, or "service did not
  send a response").
* **A deferred reply** (a transaction that is tried first): the socket stays
  in the set; a later run (the continuation of the posted run) sends on it
  and it closes with that run.
* **A WebSocket**: the `101` reply replaces the request's socket by a
  `WebSocket` with the same number and flags; the connection is told to
  switch. A message is given to `x-http::recv` when the service has set the
  `recv` flag, and the connection is not read further until then. A close
  or error of the connection is `asyncClose`.
* **A client that goes away** while a service holds its request is not
  noticed until something is written (as in C++, which does not read while
  a request is served); the reply is dropped and the socket closes with its
  context as usual.

## Where a query runs (threads)

`node::Executor` is the one way onto the execution layer: the I/O side
posts a closure and gets plain data back through a channel. Behind it today
is `Node::run`: **one execution thread** that owns the database handles,
runs requests, WebSocket messages, closes, posted runs and the timer one at
a time, and looks at the run queue between jobs. One I/O thread (a
current-thread tokio runtime) owns every connection.

What changes when storage handles can cross threads (the C++ serves queries
on 4 HTTP threads and posted runs on `--service-threads`, each with a
`SystemContext` from a pool, while the chain thread executes blocks):

1. `Executor::post` gets a pool of threads, each with its own `Node` view;
   the I/O side does not change;
2. `Sockets` becomes shared (`Arc`, its mutex back; `Socket: Send + Sync`),
   and `on_close` / `on_lock` post to the pool instead of `Node::post_local`;
3. the run queue's cursor and its set of running ids go behind the C++'s
   mutex and condition variable; `Node::run`'s polling goes away;
4. `HttpConfig`'s status and callbacks become `Sync`.

(Since then: queries run on service threads and query workers, "Phase 2 as
built"; and the action of a posted speculative or verify run executes on a
worker of the run queue, `src/run_pool.rs`, with the queue's cursor and its
running ids still the node thread's and no mutex: `../psinode/NOTES.md`,
"The run queue's workers".)

Until then a node that also applies blocks gives the block work to the same
queue: queries run between blocks. **A service that never returns from a
query stops the node** (the C++ loses one of four HTTP threads to it): there
is no time limit on `serve` in either.

## Results, by acceptance item

Commands. Capture and live comparison (about 8 minutes; the scratch
directory is new; `p2p-tap`, `ws-relay` and `state-dump.wasm` as
`../psinode-difftest/NOTES.md` says, here another worktree's builds):

```sh
cd rust/node && cargo build --offline -p psinode-http     # the Rust node
S=$(mktemp -d /tmp/psinode-rs-http-XXXXXX)
# from the repository root
perl -e 'alarm 1750; exec @ARGV' python3 rust/node/psinode-difftest/capture/capture_chain.py \
    --build <home>/psibase-cpp-reference --out $S/cap/out --work $S/cap/work --keep \
    --scenario single --time-limit 1650 --follow-seconds 5 --transfers 4 --no-conformance \
    --loop-service --follower-hook rust/node/psinode-http/live/http_diff.py \
    --tools <dir of p2p-tap and ws-relay> --state-dump <state-dump.wasm>
# -> $S/cap/out/single/http-diff.txt, http-exchanges.json, rust.subjective.dump.end

# the comparison again on the kept capture (restarts the C++ follower in place)
PSINODE_HTTP_LIVE=1 perl -e 'alarm 1500; exec @ARGV' \
    python3 rust/node/psinode-http/live/http_diff.py --capture $S/cap
# sections: PSINODE_HTTP_SECTIONS=corpus,transactions,watchdog,websocket,limits,timeouts

# the node-local databases (after the capture: the follower is stopped)
perl -e 'alarm 200; exec @ARGV' <home>/psibase-cpp-reference/psitest <state-dump.wasm> \
    $S/cap/work/single/1 $S/cap/out/single/b.local.statedump 1 64 65
python3 rust/node/psinode-http/live/compare_subjective.py \
    $S/cap/out/single/b.local.statedump $S/cap/out/single/rust.subjective.dump.end

# the recorded fixture of the offline test
PSINODE_HTTP_LIVE=1 perl -e 'alarm 600; exec @ARGV' python3 rust/node/psinode-http/live/http_diff.py \
    --record-unbooted rust/node/psinode-http/tests/data/recorded-unbooted.json

# tests and clippy, from rust/node/psizam
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-native -p psinode-replay -p psinode-http
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets \
    -p psinode-http -p psinode-native -p psinode-replay -- -D warnings
```

How the two nodes get the same state: the capture's `single` scenario has a
C++ producer `a` and a C++ follower (node `1`, no producer name). When `a`
has stopped, the follower stays at its head and the hook runs: the Rust
node installs the local services into a new database, applies the captured
chain (`a.snapshot` and `tap-a.p2pcap`) up to the follower's head with
`psinode-replay`'s library, running what each block's callbacks posted
after each block, and serves. It is given the follower's config file and
options (`--host 1 --host psibase.localhost --p2p`). The numbers below are
of the capture `/tmp/psinode-rs-http-IIC0vt/cap3` (head block 44; chain:
`Minimal`, `Explorer`, `AuthSig`, `TokenUsers`, one more package installed,
transfers, a key rotation, the loop service).

**1. Same answers: 446 of 449.**

| Group | Requests | Equal |
|---|---|---|
| native endpoints | 37 | 34 |
| root, `/common/*`, every service's `/`, a missing file, `/graphql`, `/action_templates`; GraphQL queries to 13 services in two encodings; `pack_action`; schemas; static content as a browser asks; hosts (none, unknown, with port, upper case, nested, not UTF-8, absolute-form); methods; CORS | 321 | 321 |
| the parser's edges and the limits | 63 | 63 |
| transactions refused before inclusion (item 2) and the endless loop (item 4) | 17 | 17 |
| WebSocket: installing the echo service (2), six sessions, three upgrade requests nobody takes | 11 | 11 |

What the C++ answered: 200 (147), 302 (18), 308 (12), 400 (5), 404 (170),
405 (24), 415 (6), 500 (21), closed without a reply (36), no answer within
the time given (4), WebSocket sessions (6).

Compared: status; every header field as (lower-case name, value), sorted,
except `Server` (Beast's version string in C++; plan 2.12) and `Date`
(neither sends one); the body, byte for byte. 21 are **not** compared byte
for byte, each for a reason: `perf` and `metrics` (process statistics:
status and headers but `Content-Length` only); `x-admin`'s `/config` and
the upgrade request on it (each node's own socket path replaced by a
placeholder, the rest byte for byte: with the same config file the
documents are otherwise equal); the 17 transaction answers (a body that is
a trace is compared as JSON without `totalTime`: 5 are traces; 8 are texts
and byte-equal; 4 are "no answer within the time given" on both).

**First difference** (the only kind, 3 requests): `POST
/native/admin/push_boot` on `x-admin` with `Content-Type:
application/octet-stream` (or none) and the body `ff ff ff ff ff ff ff ff
ff`.

> C++: `500`, `exception: pssz: invalid first list offset`
> Rust: `500`, `exception: pssz: invalid sequence offset table`

Both nodes decode the body as a PSSZ `vector<SignedTransaction>` before
anything else and report the decoder's failure; the two PSIO
implementations word the same failure differently
(`external/psio`, not this crate). Status and headers but the length are
equal. Nothing was done to make the texts meet; `tests/recorded.rs` names
the three as known. (With a body that decodes, the C++ answer is the
producer's and this node's default is "this node does not produce blocks":
not compared, needs T23.)

**The open trace difference of `psinode-native`** (`ff3dd69f…`-style: a
claim without a proof): `POST /push_transaction` now answers `500`,
`service 'transact+1' aborted with message: proofs and claims must have
same size` on both, for `wait_for=applied` and `final`, and the same for a
proof without a claim.

**2. Transactions refused before inclusion: 16 of 16** (8 transactions ×
`wait_for=applied` / `final`): a claim without a proof and a proof without a
claim (refused by `r-transact`'s handler), an action on a missing service,
a missing method, an insufficient balance, a bad signature (each tried as a
posted speculative run whose continuation answers on the deferred socket
with the trace: equal without times), an unknown sender, no actions
(refused with a text). With `wait_for=final` a transaction that fails its
trial is never answered by either node (both given 6 s).

(That is the comparison as it was run. Since gofractally/psibase#2419
there is no `applied`: `live/http_diff.py` pushes these at `block` and at
`final`, the body is a `PushReply`
(`packages/system/Transact/PUSH-LEVELS.md`), and a transaction that fails
its trial is answered at once at either level, `outcome: "trial_failed"`.
Not run again against the C++ node since.)

**3. Subjective state and callbacks.** During the replay with the local
services installed **no notification callback fails** (0, counted with
`PSINODE_RS_LOG_CALLBACKS`; without them every `r-transact` callback
failed with `unknown service account: x-db`). Rows after the capture's
HTTP activity on both (`compare_subjective.py`):

| Database | Owner | Equal | Different | Only C++ | Only Rust | |
|---|---|---|---|---|---|---|
| `subjective` | `x-admin`, `x-http`, `x-packages`, `x-sites` | 84 | 0 | 0 | 0 | the installed local services: pages, registered servers, package manifests |
| `subjective` | `r-transact` | 5 | 5 | 0 | 0 | different: its login key (16 random bytes) and the 4 records of failed transactions, which hold a trace (equal length; they differ in 18 to 30 runs of at most 3 bytes: the action times) |
| `nativeSubjective` | code and code-by-hash rows | 36 | 0 | 0 | 0 | the 17 local services and the echo service installed through `x-admin` |
| `nativeSubjective` | `ConsensusChangeRow` | 3 | 0 | 0 | 0 | |
| `nativeSubjective` | `SnapshotRow` (table 11) | 0 | 0 | 28 | 0 | written by the C++ fork database when state checksums are signed: consensus (T14, T25), not here |
| `nativeSubjective` | `UsageRow` (table 20) | 0 | 0 | 37 | 0 | usage metering: not ported when this was measured; ported since (`../psinode/NOTES.md`, "Usage metering") |
| `writeOnly` | `r-transact` | 2 | 0 | 0 | 0 | were "only in C++" before |
| `writeOnly` | `events`, its index | 2 | 0 | 802 | 15 | the C++ history indexer (T27); here the chain's `events` service writes its own rows, as before |

Not deterministic, and why: the login key (random); action times in stored
traces (clock); usage records (clock, client addresses); `SnapshotRow`s
hold signatures.

**4. Watchdog and limits.** See the table of limits. The loop: a service
whose every action is `(loop (br 0))` is deployed by the capture
(`--loop-service`); a transaction calling it is pushed to both nodes;
`r-transact` posts a speculative run with its time limit; both answer after
1.0 s (C++ 1.005 s, Rust 1.009 s) with status 200 and the same trace, whose
error is `transaction timed out`. In `psinode-native`'s tests the same
through `setMaxCpuTime` and through a `RunRow`'s `maxTime`.

**5. Robustness** (Rust only; `tests/robustness.rs`, `tests/websocket.rs`,
11 tests, under 20 s): 18 kinds of malformed request closed without a reply and
the node answering after each; truncated requests; a head and bodies at and
over the limits (a 20 MiB chunked upload is read in linear time); twelve
pipelined requests; a request after a malformed one is not served; a
silent, a stalled and a one-byte-at-a-time client dropped at the timeout;
200 clients that hang up before or while their request is served; 240
connections open at once (120 unix, 120 TCP), two rounds; listeners (path
in use, stale path, TLS without an acceptor; TLS itself: `tests/tls.rs`); 40 WebSockets dropped without
a close frame, in the middle of a frame, or sending garbage. After each:
the socket set and the socket table hold the log socket only, and no
connection is open. Memory is bounded by construction: a connection buffers
at most a head (8,192 bytes) or one declared body or chunk up to the body
limit, reads nothing while its request is served, and holds one request.

**6. Tests.** `psinode-http`: 21 (9 unit, 9 + 2 integration, 1 recorded:
413 exchanges of a C++ node without a chain, 410 equal, the 3 `push_boot`
texts known). `psinode-native`: 44 (24 from before; 8 new unit tests of the
watchdog and 12 in `tests/sockets_watchdog.rs`). `psinode-replay`: 5, also with the captures (383 blocks, as
before). The integration tests need the C++ build's local service packages
(`PSINODE_HTTP_PREFIX`, default the reference build) and print SKIPPED
without them. Clippy `-D warnings`: clean for the three crates.

## The reference is newer than this tree

The reference build was rebuilt on 2026-12-02 from a tree that has
gofractally/psibase#2357 (`<home>/psibase-tokens`, HEAD
`7583f1608`): every reply of a service carries `Psibase-Block` and
`Psibase-Block-Id`. This worktree's C++ sources do not have it
(`libraries/psibase_http/handle_request.cpp`, `Socket.{hpp,cpp}`,
`BlockContext.{hpp,cpp}`, `NativeFunctions.cpp` differ). The binary is the
oracle, so the feature is ported from that tree: `BlockStamp`,
`Socket::send_at`, `BlockContext::head_stamp` / `reporting_in_block`
(the latter gone again with `Psibase-In-Block`: gofractally/psibase#2419),
`stamp_block`. Without it 320 of the first 376 comparisons differed, 307 of
them by those headers alone.

## Deviations from the plan, and judgment calls

1. **`httparse`, not hyper** (above).
2. **The corpus is written, not recorded from the Python tests through a
   proxy** (plan F4): the Python tests need block production and test
   packages; the corpus here covers the same surfaces on a chain that
   stands still. The Python tests themselves were not run against the Rust
   binary (it produces nothing and is not `psinode`'s command line beyond
   the options).
3. **A follower hook in `capture_chain.py`** rather than a second harness:
   `--follower-hook FILE` calls `run(capture, scenario, a, b, out, heads)`
   while the follower is alive at its head; `--loop-service` deploys the
   endless-loop service. `finish_two_nodes` takes the producer's snapshot
   before the hook when there is one.
4. **Same state by replay**, not by copying a database: a C++ node
   restarted on a copy of a stopped node's directory aborted here (below).
5. **One request at a time per connection** where the C++ queues up to 8
   replies it writes itself. The order on the wire is the same.
6. **Listeners are bound before the I/O thread starts**, so `Server::start`
   fails with the reason; no listener at all is an error (C++
   `server_impl::start` returns false and psinode goes on without).
7. **`Sockets::add` never hands out a reserved number** (0, 1) even if the
   log socket was not set; the C++ would.
8. **`init.rs` reads packages itself** (`zip`), in the archive's order, and
   resolves the template depth-first as `DirectoryRegistry::resolveInfo`.
   `sortPackages` is not ported: the order was checked against the C++
   node's "Loading ..." lines for `XDefault` (the same 18, same order) and
   by the rows (equal). More than one version of a package in the
   directory is refused.
9. **`HostConfigRow` validation** (`onValidateHostConfig`) is not installed:
   a service can store a document the node cannot read. The idle timeout of
   a changed document is applied; listeners, loggers, the config file and
   service threads are the node binary's (`HttpConfig::on_host_config`).
10. **A shutdown request** sets the status, calls `on_shutdown` and is kept
    in `Node::shutdown`; stopping is the caller's (the test binary stops).
11. **WebSocket transport details**: outgoing messages are one frame each
    (Beast fragments at 4,096 bytes); pings are answered by the library.
12. **The environment rows** are the process's variables as `std::env`
    gives them.

## Not ported (each answers as a node without it)

* `sendFile` bodies and the file store (T29; mounts and `readFile` are
  there: `../psinode/MOUNTS.md`): a
  file reply is "The file is not on this node" (404), as the C++ answers
  for a file it does not have.
* TLS for outgoing requests (`socketOpen` with `tls`): the socket fails
  like a connection that was refused, with a warning that says why. The
  rest of `socketOpen` is ported: "Outgoing requests and peer connections
  (T20)" below.
* The log stream `/native/admin/log`. (Usage metering is ported:
  `../psinode/NOTES.md`, "Usage metering"; quotas are stored by x-usage
  and enforced by nobody, as in the C++.)
  (UI events and `socketSubscribe` are ported: "UI events as built".)
* `tls-trustfile`, and with it everything of outgoing TLS (the item
  above). What it needs: a rustls client configuration made from the
  trust files, or from the system's roots when none is given (C++
  `set_default_verify_paths`; no crate for that is used yet); the
  handshake in `send_request::connect` after the TCP connection, with
  the request's host as the server name and the name checked (C++
  `host_name_verification`, `SSL_set_tlsext_host_name`); `tls` allowed
  with an explicit IP endpoint; `HttpClientSocketInfo` and `WebSocketInfo`
  as the C++ fills them; a test server.
* Client certificates on the accepting side: the C++ does not ask for
  one either.
* Listener reload on a configuration change; restart through
  `PendingShutdownRow`.

## TLS listeners (gofractally/psibase#2389, gap e)

`ListenSpec::Tls` with a `server::TlsAcceptor`; `tls::Acceptor` is the
node's. As the C++ context (`ssl::context::tlsv13`, then
`use_certificate_chain_file`, `use_private_key_file`):

| | C++ | here |
|---|---|---|
| protocol | TLS 1.3 only | the same |
| ALPN | none set; HTTP/1.1 | the same |
| client certificate | not asked for | the same |
| `tls-cert` | PEM: the server's certificate, then its chain | the same |
| `tls-key` | PEM: the first private key; must be the certificate's | the same (PKCS #8, PKCS #1, SEC 1); a key known to be another's is refused |
| a file that cannot be used | Boost's exception ends the start | an error that ends the start; it begins with the C++ call's name, the rest is not OpenSSL's text |
| a failed handshake (plain HTTP on the port, TLS 1.2, garbage) | the session is dropped, no reply | the same; rustls sends an alert record first where TLS has one |
| a client that never finishes the handshake | no timer until the handshake is done | dropped after the idle time (`http-timeout`) |
| a request over TLS | `is_secure()`: `HttpSocketInfo::tls`, `Strict-Transport-Security` unless a localhost name | the same (`Peer::secure`, as before: the listener sets it) |
| a WebSocket over TLS | `WebSocketInfo::tls` | the same |

`tests/tls.rs` (5 tests; the certificate, its CA and the keys are fixtures
in `tests/data/tls`, made for the tests and used nowhere else): a request
and three on one connection, with a client that trusts only the fixture
CA and checks the name; x-http's redirect of an unbooted node is
`https://x-admin...` over TLS and `http://...` on the unix socket; the
`Strict-Transport-Security` header; the version and no ALPN; a plain
request, garbage, silence and a TLS 1.2 client dropped without a reply;
wss with the echo service, its socket row marked TLS; every way the two
files can be unusable.

## In the C++ (reproduced or avoided, not fixed)

1. (Was: `/native/admin/keys/devices`, `keys/unlock`, `keys/lock` with the
   wrong method answered 405 and then went on to the handler, which sent a
   second response on the connection. Fixed in the C++ by
   gofractally/psibase#2558: the three `send(...)` in `handle_request.cpp`
   now `return`. Neither node runs the handler.)
2. **A body of exactly the limit cannot be served**: with 20 MiB `x-http`
   traps (`wasm trap: wasm unreachable instruction executed`, 500) on both
   nodes; the limit the node enforces is above what the service can take.
3. **No time limit on a query** (`TODO: time limit`): see "Where a query
   runs".
4. (Was: `wait_for=final` on a transaction that fails its trial is never
   answered. Since gofractally/psibase#2419 the service answers it at once,
   `outcome: "trial_failed"`.)
5. **A C++ node started on a copy of a cleanly stopped node's database
   directory aborted** (`sal: retain of control block ... whose reference
   count was zero`), once, on a copy of `/tmp/psinode-rs-exec-cap2/work/single/a`
   that `create-snapshot` and `psitest` had read. Restarting a stopped
   follower in place works. A node stopped with SIGTERM leaves "database
   was not shut down cleanly". Neither was investigated.

## Not verified

* **Linux, x86-64.**
* **TCP against the C++** (both nodes were compared over unix sockets; the
  TCP listener is tested alone), IPv6. TLS against the C++, and with a
  browser: the TLS tests use a rustls client.
* **A larger chain** (`DevDefault` with its UI sites): the capture has few
  services with pages; static content compared is `x-admin`'s and the 404s
  and redirects of the others.
* **Deferred replies other than `push_transaction`**, `x-http::close`
  notifications (the echo service's sockets are removed; that `close` ran
  is not asserted), the timer through `x-timer` (only with a stub service).
* **The second and later messages of a WebSocket under back-pressure**
  beyond "two messages before reading".
* **A node that applies blocks while it serves** (the other worker's node
  binary): a reply sent from a block's callback. (`Psibase-In-Block`,
  which this named, is gone: gofractally/psibase#2419. What `onBlock`
  answers is held until the block is the head and is tested with a node
  that produces: `programs/psinode/tests/test_block_reply.py`.)
* **`push_boot` on a node that produces**, the key endpoints with keys.
* That the reference build is the commit named above (its tree may have
  had uncommitted changes when it was built).

## In a node that produces (branch `rust-node-produce`)

The node (`../psinode/src/producer.rs`, `install_native_endpoints`)
replaces three of the native defaults when it
builds its `HttpConfig`: `push_boot` (the node's `push_boot`: `psibase
boot` works against it), `GET /native/admin/keys` (the claims of the
node's keys) and `POST /native/admin/keys` (a new software key, or one
given as `rawData`; the `key` lines of the config file are rewritten). The
PKCS #11 endpoints keep the defaults. `../psinode/NOTES.md`, "Production".

**The database callbacks have one owner: `Node::new`** (`src/node.rs`),
which builds the whole `DatabaseCallbacks` and calls `set_callbacks` once.
Five are this crate's (`run_queue`, `host_config`, `shutdown`,
`socket_open`; `validate_host_config` is not set). Two belong to the node
that embeds the crate and are given in the `HttpConfig`, to be forwarded:
`HttpConfig::next_transaction` (C++ `onChangeNextTransaction`: a producer's
"transactions available"; added by the merge of production and T20, where
production had wrapped the installed set from outside and so dropped
`socket_open` and `socket_p2p`) and `HttpConfig::socket_p2p` (below).
Nothing else may call `set_callbacks` on a database that has an HTTP side.

## Outgoing requests and peer connections (T20)

Added on branch `rust-node-peers`; what the node does with it and the live
results are in `../psinode/NOTES.md`, "Peers through services (T20)".

**`src/send_request.rs`** is `send_request.cpp`, the connector behind the
native function `socketOpen` (`DatabaseCallbacks::socket_open`, set by
`Node::new`). `HttpClientSocket` is the C++ class of that name: made and
added to the socket set at once (so the service has its number), then, on
the I/O thread, connect (the endpoint given, or the request's `Host`
resolved; 30 s at most, which the C++ leaves to the system), the request as
Beast writes it, one reply (`httparse` for the head; `Content-Length`,
chunks, or to the end of the stream; `max_request_size`). The reply goes to
`x-http::recv(socket, packed HttpReply, 0)` under the socket's `recv` lock;
a failure is `Sockets::async_close`, which the service hears as
`x-http::close`. A reply that answers a WebSocket handshake (C++
`isWebSocketHandshake(request, reply)`: the accept key of the request's
key) first replaces the socket by a `WebSocket` with the same number, and
the connection goes on as one in the client role (`websocket_session` with
`Role::Client`). The server gives outgoing connections its I/O thread
(`server::Client`); one opened before the server started (in
`x-http::startSession`) waits until it has.

**`src/websocket.rs`**: a WebSocket can become a peer connection
(`Socket::enable_p2p`, C++ `WebSocket::enableP2P`): it then is a
`psinode_native::socket::ConnectionBase` (C++ `net::connection_base`) for
the node's peer manager. Messages whose first byte is below 64 go to the
manager's read, one at a time (`P2PState`, as the C++); the others to the
service. The manager's writes have a completion (`WsCommand::Message {
written }`, called on the I/O thread when the frame has been flushed, or
with `false` if it never will be) and are counted: a peer with 4,096
unwritten messages is closed (`P2P_OUTBOX_CAPACITY`; the C++ queue has no
bound).

**A WebSocket reads while it writes** (`server.rs`, `websocket_session`;
changed by the merge with production). The session has an outbox (C++
`WebSocket::outbox`), gives the stream one message at a time and, in one
wait, takes commands, flushes the message in flight and, when the
execution side has asked for the next message, reads. Until the merge it
wrote each message to its end before it looked at the connection again:
two Rust nodes that wrote a message larger than the connection's buffers
to each other at the same moment both waited for the other to read, for
good (found live: two neighbouring Rust producers forwarding the boot
block to each other; `../psinode/NOTES.md`, "What the merge found").
A close from the execution side goes out when the outbox is empty.
`tests/p2p.rs`,
`two_nodes_that_write_a_large_message_to_each_other_at_once_both_get_it`.

**Stopping**: `Node::closing` refuses `socketOpen` from the moment the node
begins to stop (x-peers dials a peer again in its close handler); a
WebSocket sends a close frame and waits up to a second for the peer's, so
that what the peer was writing is taken. The stop gives the close no code
of its own, so the frame is what any close of that socket carries, the same
in both node programs but for (b) and (c) below: the code and reason its
service kept for it (`socketSend` with the close flag,
gofractally/psibase#2817), else 1000 and no reason; and where a close of
the event hub's is already being written (1008, 1013), the hub's code and
reason, not the service's.

**Where the two node programs differ at a close**, three narrow orders of
events (`libraries/psibase/common/include/psibase/WebSocket.hpp`, at the
close flag): (a) the hub closes a socket AFTER its service's close was
asked: this node's connection takes no further command once it is closing,
so it writes what the service kept, else 1000, and sets no one-second
limit; the C++ writes the hub's code. (b) The node stops before a
connection has taken the hub's close: this node writes what the service
kept, else 1000; the C++ writes the hub's code. (c) The node stops while
messages the socket accepted wait to be written: this node writes the
close frame at once and they are not sent; the C++ writes them first (so
it was before a service could give a code).

**Not held by a test in the C++ half**: that a close payload of the wrong
form fails the call where the send is one the node holds for its block
(`NativeFunctions::socketSend` checks it before `Sockets::holdForBlock`).
This node's half holds it: `websocket.rs`,
`a_close_payload_sent_in_a_blocks_callback_is_refused_at_the_call`.

**Seen and left as they are** (gofractally/psibase#2817):
- The sign of a token that was passed over, which `x-http` puts on a reply
  in both node programs (`doc/src/default-apps/x-http.md`), and an upstream
  `WWW-Authenticate` value it is joined to. A value in which a second
  challenge follows the first with no comma between
  (`Basic realm="up" Bearer error="x"`) is passed on whole: only the first
  word of a list member names a scheme, so nothing there is read as a
  challenge of the sign's form. No test holds this value.
- The same, for a value that ends inside a quoted string that is never
  closed (`Basic realm="up`): the sign is joined after it, and a reader
  that holds the value to the grammar takes the sign for part of that
  string. Whoever writes such a value can already keep the sign off its own
  answers by the cache rule.
- `../psinode/NOTES.md` says "code 1000" of the close frame of a peer
  connection in two places ("Stopping", and "Close frames" under "Judgment
  calls", where it says "always"). That holds for a peer connection
  as things are: `x-peers` gives its sockets no close payload, and the code
  the peer manager closes with is not passed on. It is no rule of every
  WebSocket: one whose service gave a payload carries that (above). Those
  two places are left as written.

**Tests**: `send_request::tests` (the request's bytes, the handshake check,
where a request goes, replies read against a small server: length, chunks,
end of stream, `101` with bytes after it, limits and failures);
`tests/p2p.rs` (two nodes with the C++ build's services: `POST /connect`
on one, both peer managers get the connection and read the other's
`InitMessage` and nothing of x-peers' own messages, `/peers` on both ends,
the row is `P2PSocketInfo`, 200 messages in order, a write's completion,
`/disconnect` ends both reads and leaves no socket; a dial that fails and a
server that answers `404` give the C++ answer "Could not open p2p
connection" and leave no socket).

**Differences from the C++ here**: no outgoing TLS; a connect timeout of 30 s; the
bound on the manager's unwritten messages; the C++ logs a failed write to a
peer as a warning ("Broken pipe"), this node logs the connection's end at
info.

## Threads, sockets and what a service can observe (plan T32, phase 0)

Written before any of T32 was built, from `packages/local/XHttp`, `XPeers`,
`XAdmin`, `XUsage`, `XEvents`, `XProxy`, `libraries/psibase/native/src/Socket.cpp`
and the socket functions of `NativeFunctions.cpp` (this tree, the source of
the reference build), and from the Rust port of them (`psinode-native`,
`socket.rs`). It decides how sockets can be given to threads (phase 4) and
what "a request that only reads" means (phase 2).

### What a service can observe about sockets

1. **The number.** `x-http::serve(socket, request)`, `recv(socket, data,
   flags)` and `close(socket)` are given it; `socketOpen` returns it. The
   C++ and the Rust port give the **lowest free number from 2 up**
   (`Sockets::add`: `available.find_next(unreservedStart - 1)`), under the
   one mutex of the socket set, so a number is reused as soon as its socket
   is removed. Numbers 0 (`producer_multicast`) and 1 (`log`) are reserved.
2. **The row.** `SocketRow{fd, info}` in `nativeSession`, key
   `(socketTable, fd)`, written by the node when the socket is added and
   removed when it goes; `info` is `HttpSocketInfo{endpoint, tls}`,
   `WebSocketInfo`, `HttpClientSocketInfo`, `P2PSocketInfo`,
   `ProducerMulticastSocketInfo` or `LogSocketInfo`. Any local service may
   read any row and may scan the table. A service may rewrite one row in one
   way: `WebSocketInfo` to `P2PSocketInfo` (`verifySocketRow`), which hands
   the socket to the peer manager (`socketEnableP2P`).
3. **`socketSend(fd, data, flags)`**: any privileged local service, in a
   subjective context whose mode has sockets, may send to *any* number; the
   result is 0 or `EBADF`. Who owns a socket is not native: `x-http` keeps
   it in its own tables (`TempPendingRequestTable` in `temporary`,
   `HeldRequestTable` and `ResponseHandlerTable` in `session`) and
   checks the sender there (`send`, `sendReply`, `accept`, `setCallback`,
   `autoClose`, `asyncClose`, `giveSocket`, `takeSocket`, `isSecure`).
4. **`socketSetFlags(fd, mask, value)`**: `notifyClose`, `autoClose`, `recv`
   are the socket's; `lockClose` is the calling context's (its
   `SocketAutoCloseSet`). Inside a section the change is kept with the
   section and applied when it is published; if a socket began to close
   meanwhile the commit answers `false` and the service runs the section
   again. Errors: `EBADF`, `ENOTSUP` (a socket that cannot close itself),
   `EACCES` (closing).
5. **`autoClose`**: a request's socket is added with `autoClose` set and one
   close lock held by the serving context; when the context ends the lock
   goes and the socket closes unless the service cleared the flag
   (`x-http::autoClose(socket, false)`: a deferred reply, which moves the
   request's row from `temporary` to `session`).
6. **Callbacks**: `recv` runs when the service has set the `recv` flag and a
   message is there (the flag is cleared before the call and the connection
   is not read until the service sets it again: `x-http::recv` does, after
   the owner's callback returned). `close(socket)` runs once, if
   `notifyClose` is set, before the row is removed. Both run in a context of
   their own on the head state.
7. **`SocketIdentityRow`** (`nativeSession`, written by `x-http::serve` for
   every request with a session, a visitor cookie or an app host): native
   takes it as a call (`applySocketIdentity`) and stores nothing.
8. **`socketSubscribe`** (UI events), `socketOpen` (an outgoing request or
   WebSocket; the socket is added to the caller's close set).

### Who looks at what (all of the services of this tree)

| Service | What it does with a socket number or row |
|---|---|
| `x-http` | reads the row of the request's own socket (`insecureTransport`, `getUrl`, `isSecure`); in `recv`, the row of the socket the message came on; its own tables are keyed by the number |
| `x-admin` | `isAdmin` / `checkAuth`: the row of the request's own socket, for the endpoint (loopback, unix, an admin address) |
| `x-usage` | the row of the request's own socket (`sessionDirect`, read) |
| `x-peers` | its `PeerConnection` rows are keyed by the number; **sends the number to the peer** (`IdMessage{nodeId, socket}`, compared in `DuplicateConnectionMessage`); its GraphQL (`peers`) gives each connection's number and reads **the row of that connection's socket**, in whatever request asks; `asyncClose` by number |
| `x-events`, `x-proxy`, `x-echo` (test) | tables keyed by the number; `send`, `asyncClose` by number |
| `x-socklist` (test package `XSocketList.psi`, `test_websocket.py`) | **scans the whole table** and returns every row |

### What would be visible if sockets were owned by different threads

* **The allocation order is not relied on by any service.** Every use above
  is a lookup by a number the service was given or stored. What a number has
  to be: unique among the sockets that exist, at least 2, an `int32`, stable
  for the life of the socket, and not reused while any table still holds it
  (the C++ reuses at once, so services already remove their rows in
  `close`). **Each thread taking numbers from a block of its own satisfies
  all of it.** What changes for an observer: numbers are no longer the
  smallest possible (a client sees them in `x-peers`'s GraphQL and in logs;
  a peer sees them in `IdMessage`, as an opaque token), and two sockets
  opened one after the other on different threads are not consecutive. The
  recorded HTTP differentials compare some replies that contain socket
  numbers (`peers`); they need the numbers normalised when sockets move.
* **A row must be readable from another thread when another thread can know
  the number.** That is every long-lived socket: a WebSocket (`x-peers`
  reads its peers' rows in any request; `x-http::send` is called by
  whatever context has something to say), an outgoing request, a request
  whose reply is deferred (the reply is sent by a later run, on the node
  thread, which reads `isSecure`). So **the socket table stays one table**,
  written in one order (by the node thread, as the node-local databases
  are), and such sockets are added and removed through it.
  A request that is answered inside its own `serve` is different: nobody
  outside the serving context ever learns its number (it is in no published
  table, and its `temporary` rows die with the context). Its row can live
  in the serving thread alone. The only thing that could tell is a scan of
  the whole table from another thread while the request runs (`x-socklist`,
  a test service), which would not list requests that other threads are
  serving at that instant; in the C++ it lists them or not depending on
  which thread got the mutex first.
* **`socketSend` to another thread's socket** has to be handed over (a
  message in that thread's ring). The C++ gives no order between two
  contexts that send to one socket (whoever takes the socket set's mutex
  first); per sender the order of its own sends must be kept, and a ring per
  pair of threads keeps it.
* **Flags and close locks** are the socket's and the context's. A context
  that changes the flags of a socket another thread owns (`asyncClose` by
  `x-peers` from a query; `setCallback` after `accept`) is the same
  hand-over. `commitSubjective` answering `false` (the socket began to
  close) already exists as the way to say "run the section again".
* **`recv` and `close` callbacks** would run on the owning thread. They read
  and write `session` tables (`x-http::recv` opens a section on
  `ResponseHandlerTable` for every message; `accept` and `setCallback`
  write it). A row another thread wrote must be there before the first
  message is delivered: the node-local databases are published in one order
  and a thread takes the newest before each context, so a socket whose
  `accept` was published before its connection is read is seen with its
  handler.
* **What a service cannot see and may therefore change**: which thread owns
  a socket; the order of numbers; the moment a row appears relative to
  other threads' requests.

### What every request does to the node-local databases (why "a request
### that only reads" needs care)

Read from `x-http::serve` and counted on the Rust node (phase 1,
`SubjectiveStats`; the numbers are in "Threads (T32)" below): for one
`GET` of a chain service's query, on the path `x-http` -> `http-server` ->
the service -> `x-http::sendReply`:

* the node **writes** `nativeSession` twice (the socket's row, added and
  removed);
* `x-http::serve` opens **sections that only read** (`TransportPolicyTable`,
  the socket's row, `IdentityGateTable`), and `sendReply` opens one that
  changes a socket flag (`lockClose`) and no row (it is published all the
  same: a section with a socket change is). In the C++ and in the Rust
  node today each of them takes the write lock of the node-local databases
  (`subjectiveMutex`), because a context that has a writer cannot say in
  advance that it will not write;
* `x-http` puts and removes rows of `temporary` (who owns the request),
  which no other context sees;
* `identifyUser` puts a `SocketIdentityRow`, which is a call, not a write.

Counted on the Rust node, which follows the C++ here: four sections and
two direct writes per request, three of the six publishing ("Threads
(T32)" below). So in the C++ every request takes `subjectiveMutex` six
times and the socket set's mutex about as often. None of it is needed to answer a
request that is answered inside its `serve`: the socket's row is the
thread's own, a section that publishes nothing needs no lock (it reads one
published snapshot), and `temporary` is the context's. The plan for phase 2
follows from that ("Threads (T32)").

### The traffic on sockets, and how each kind exists today (owner, 2026-12-03)

The owner's description of the workload: every connected socket gets a
message about once a second, on a block; passive sockets hold a set of
subscriptions; some events happen every block (the block header) but most
are tagged with an audience (a logged-in user); some sockets are active (a
user navigates, GraphQL queries come in); and events may stream between
blocks, as each transaction is applied. So three kinds of traffic:

1. **request/response** (queries, over HTTP or over the socket);
2. **an event for everyone, every block** (the block header);
3. **events tagged with an audience**, delivered to the sockets subscribed
   as one of the accounts named.

How 2 and 3 exist in the reference build (`gofractally/psibase#2311`; read
from `libraries/psibase/common/include/psibase/UiEvent.hpp`,
`native/include/psibase/UiEvents.hpp`, `native/src/UiEvents.cpp`,
`packages/local/XEvents`, `programs/psinode/main.cpp`,
`programs/psinode/tests/test_ui_events.py`):

* **It is native, not a loop in wasm.** No service calls `socketSend` per
  subscriber. A service emits an event with the `emitEvent` host function
  while a transaction executes; the node delivers it. The option is
  `--ui-events` (default on; `--max-websockets`, default 4,096 subscribed
  sockets; `--socket-lag-budget`, default 50 ms).
* **What an event carries.** `UiEvent{audience, body}`; `body` is
  `UiEventBody{service, type, data}` (`service` is overwritten by the node
  with the caller of `emitEvent`; `type` is a 64-bit value, 8 bits of kind
  (`ui`, `history`) and one of 56 event bits; `data` at most 2,048 bytes
  that the node does not look at). `audience` is either `EventReaders{up to
  64 accounts}` or `EventKey` (all zeros: public; any other key names a
  group and is delivered to nobody yet). The default is no readers: nobody.
  A subscriber is sent the `body` only; the audience is not sent. An event
  has **no number and no status**; it is not stored (a `history` event is
  also given to the indexer, `EventIndexer.cpp`, and is then found through
  its service's queries).
* **The node's own event**: `BlockEvent{blockNum, time, producer,
  commitNum, blockId, previous, ...}`, public, in the name of `transact`
  with event bit 55, added by the node as the last event of every block it
  delivers. "Subscribing to it is how a connection is told of every block".
  This is kind 2: the same bytes for every subscriber.
* **How a socket subscribes.** `GET /subscribe` on `x-events` upgrades (one
  socket per browser, for every app). The client sends binary messages,
  each a packed `EventSocketRequest{token?, unsubscribe?, subscribe?,
  query?}`. `x-events::recv` (wasm, once per client message, never per
  event) keeps the socket's filters in its `EventSocketTable` (`session`)
  and calls the host function `socketSubscribe(socket,
  UiSubscription{filters})`; a filter is `{service, mask, user, sub,
  from}`.
* **How the user is bound to the socket.** By `token` in a message on the
  socket (a browser cannot put a header on a WebSocket): `x-events` checks
  it with `r-transact::getBoundSession`, exactly as the same token in
  `Authorization: Bearer` on a request to that host would be checked, and
  from then on writes the account into the `user` of the filters it makes
  ("the node-local service that calls socketSubscribe has verified it; the
  node trusts it"). A token is made by `POST /login` on `transact` with a
  signed `loginSys` transaction (`psibase login`). A filter carries the
  account it was made as, and a socket has the filters of one account at
  a time, beside those it asked as nobody. On a node with the identity
  gate a socket without an account is refused, and a guest gets block
  events only.
  Nothing of the request that opens the socket says who it is: no cookie and
  no header is read there. The token is looked up when it is sent, and the
  token the socket keeps is looked up again before each later message that
  brings no token and asks a subscribe or a query: one that has ended (a
  change of the account's authority, gofractally/psibase#2817) closes the
  socket, `4401` `invalid_token`, and nothing of the message is applied. A
  message that only unsubscribes gets no look. **A filter lives only as
  long as the socket is the account that made it**: a message after which
  the socket is not the account it was (the empty token, another
  account's, a guest's) drops every filter made as that account, whatever
  else it carries. What the socket asked as nobody stays where the token
  comes WITH a query, a subscribe or an unsubscribe. A message that
  brings a token ALONE (no other member) and makes the socket somebody
  else drops every filter the socket has, what it asked as nobody too:
  the node is given the empty set. A token of the same account drops
  nothing. **A socket's sign-in
  ends when its token ends** (gofractally/psibase#3381): the socket is
  held to the token
  of its last `token` message that the node took, and is closed, `4401`
  `invalid_token`, when that one ends. Given up (`POST /logout`):
  r-transact tells x-events, which closes the sockets held to it. The
  account's number moved, or the token expired: x-events is not run when
  an event is delivered, so it gives the hub, with the socket's filters,
  the END FILTER (`ui_events.rs`, `SignInEnd`: the accounts service's
  event `AuthSeqMoved` for the account, the block after the look, the
  token's expiry), and the hub closes the socket when a head block
  carries that event (of that block the socket is sent nothing more from
  the transaction that carries it on, whatever it says meanwhile: `held`),
  or when it has something to send and the clock is past the expiry. No
  look and no timer. Where the chain goes on from another branch
  (`branch_taken`), the hub closes each socket whose end begins above the
  first block of the branch taken, `1012` `branch switched`, not `4401`:
  its token was looked at on the branch that was left, and the client
  connects again. What stays: filters made under another token of the
  same account than the socket's last (the socket of a page of many
  apps) end with the socket's own token, not with theirs; a socket
  without a filter is closed at its next subscribe or query; what the
  hub did not see (a block dropped under load: `lose`; the blocks of a
  branch the node ran earlier and goes back to: `head_is`) ends nothing:
  every socket is told to read again and none is closed.
* **Who writes, and when an event becomes visible: per transaction.** The
  chain thread is the only writer of one ring (`EventStream`: one mapping,
  records of 16-byte multiples, positions are 64-bit byte counts). An emit
  that some socket could want is one copy from wasm memory to the ring's
  tail; with no subscriber nothing is written. **A transaction that
  succeeded** stores the tail in `published` and wakes the dispatch thread
  if and only if it sleeps (no allocation, no mutex); a transaction that
  failed takes the tail back. So a subscriber of a **producer** sees an
  event when its transaction has been applied in the block being built, and
  a subscriber of a **follower** when the transaction is applied in the
  received block: between blocks, not at block boundaries. Beside events
  the ring holds control records: `blockStart`, `transactionEnd`,
  `blockEnd` (the block is the head), `blockAbandoned`, `headChanged`.
* **What marks an event as not final; what happens when its block is
  abandoned.** Nothing per event. A message to a client is
  `EventsOfBlock{block, sub, events}`: the block number is all it says, and
  a block can be delivered in several such messages (one per published
  batch). A block that is given up after part of it was sent (it failed; a
  fork switch replaced it) is **taken back**: exactly the connections that
  were sent part of it get `EventsReset{block}` = "what you hold is to be
  read again; your subscriptions continue with the blocks after `block`".
  The same message tells a socket that subscribed in the middle of a block
  whose earlier events were not written. There is **no retraction of single
  events, no pending / in-block / irreversible status, and no cursor other
  than the block number**: a filter's `from` (the block after the one a
  query on the socket was answered at) lets the node replay the few blocks
  it keeps, and `EventsGap{sub, oldest}` says it no longer has them (the
  client asks again). `BlockEvent.commitNum` is how a client learns what is
  irreversible. Whatever the reason a connection ends, the client reads its
  state again and subscribes again.
* **`takeEvents` of the tester** (`tester.hpp`, `psitest`) is the same
  events read synchronously: "the events of the blocks finished since
  `takeEvents` was last called", every event written whether or not anyone
  subscribed, with no sockets. It corresponds to the ring's content up to
  the last `blockEnd`, not to what a socket is sent mid-block.
* **Delivery.** A dispatch thread of the hub's own reads from its cursor to
  `published`, checks each event where it lies, and matches it through an
  index `topics: {service, account or 0 for public} -> [(subscriber,
  mask)]` (`UiEventDispatcher::deliver`, `match`): **the cost follows the
  events of the batch and the subscribers of their topics, not the number
  of sockets.** Each matched connection is given small entries that point
  into the ring (no copy); the connection, on its HTTP thread, copies its
  events out of the ring into its own buffer behind a header that makes
  the whole a packed `EventsOfBlock`, and writes. So for kind 2 the bytes
  are the same for everyone but are **copied once per socket**, and each
  socket's message is framed separately.
* **A socket that does not read.** Its queue of entries is bounded; when it
  cannot take what it is given ("queue full"), or when the dispatch thread
  is over its lag budget and this socket has the most waiting ("shed": the
  hundredth with the most backlog), or when the ring came round to what it
  has not copied out, it is unsubscribed and closed ("too slow"). The chain
  thread waits for the dispatch thread at most the lag budget, once, after
  a transaction, and then goes on: sockets cannot stop the chain.
* **Queries on the socket** (kind 1): `EventSocketRequest.query{sub,
  service, target, method, contentType, body}` is answered by `x-events`
  with a `QueryResult` read at the head, and subscribes the socket to what
  changes the answer from the next block on ("a query, and with it the
  subscription"). The service does not evaluate anything per block per
  socket: the page applies the events to what it holds.
* **What a page may ask** (gofractally/psibase#3424). `x-events` keeps the
  `Origin` of the request that opened the socket (which host it names is
  read at the handshake as the rule reads it: a text that names no host
  of the network opens no socket). Of the services a message names in its
  `query` or its `subscribe`, up to the first that is refused, it asks the
  chain's HTTP service whether the rule between two apps' hosts refuses
  that page (`hostsRefusal`, by way of `x-http`; `x-events` reads no
  rule): at most 64 asks a message, before the token and before the gated
  mode, charged to nobody. A
  message that names a refused one is refused whole, before its token is
  looked at: with a query, the query is answered 403 in the rule's words
  and the socket stays open; with none, the socket is closed, `4403` and
  those words. No filter is made, so the hub is told nothing. A socket
  that names no page is asked nothing. All of it is in the wasm services:
  neither node program has a part in it.

**What the Rust node has of it** (since gofractally/psibase#2389, gap b):
the history indexer on the node, the hub with a dispatch thread, the
sinks and the limits, on the thread model the node has (WebSockets are
objects of the node thread; their connections are on the service
threads). See "UI events as built" below and
`../psinode-native/NOTES.md`, "Events". The phase 4 shape below (each
service thread scanning the chain's buffer for its own sockets, no
dispatch thread) is still the plan and is not built.

### UI events as built (2026-12-03; not phase 4)

(Since 2026-12-06, gap 11: a transaction's events are handed to the hub
when the transaction is applied, and delivered then. What follows describes
the hand-off of a whole block, which is still how a block's own event and
the blocks of a catch-up run go. `../psinode/UI-EVENTS.md`.)

* **Chain (node) thread**: `ForkDb` hands the block's event buffer to
  `UiEventHub::publish` when the block is the head: one `Vec` moved into
  an unbounded channel, bounded by a count (64 blocks; one more is dropped
  and the subscribers are reset). It never waits, and what it does per
  block does not depend on the number of subscribers. `socketSubscribe`
  (called by `x-events::recv`, which runs on the node thread, once per
  client message) puts the socket's sink and the subscription in the same
  channel, so a subscription and the blocks around it are in one order.
* **Dispatch thread** (`ui-events`, the hub's own): checks each event
  once, matches it through `(service, account) -> subscriptions`, builds
  each subscriber's `EventsOfBlock` (one copy of the bodies per
  subscription that is sent them) and gives it to the socket's `WsSink`.
* **`WsSink`** puts the message in the socket's command queue (the same
  queue the service's `socketSend` uses, so a query's answer goes out
  before the events that follow it) and wakes the connection's task on
  its service thread. It counts the bytes given and not yet written
  (`ui_written` from the connection after each flush). **A socket that
  has something waiting and would hold more than 256 kB
  (`MAX_UI_PENDING_BYTES`), or has written nothing for 5 s, refuses the
  message**: the dispatcher unsubscribes it and closes it, `1008 "too
  slow"`; what waited for it is dropped, and the connection ends within
  1 s whatever the peer does. A socket with nothing waiting takes a
  message of any size. Over `max-websockets`: answer-only, then `1013
  "too many subscribers"`.
* **Memory per subscribed socket that is sent nothing**: about 0.9 kB on
  the dispatch thread (measured with three filters in two subscriptions:
  `ui_events::tests::memory_per_idle_subscriber`, 200,000 subscribers,
  including the test's own sink object), plus the `WsSink` (one small
  allocation, made at the first subscription). A WebSocket that never
  subscribes holds nothing for events.
* **Not done here, and why it is phase 4**: one dispatch thread serves
  every socket (the C++ shape), each message crosses to a service thread
  through the socket's mutex-guarded queue, and the bodies are copied
  once per subscription rather than once per thread.

### The chain thread's wait in the C++ (confirmed from `UiEvents.cpp:1057-1092`)

After a transaction is published, `UiEventHub` looks at the dispatch
thread's cursor with one load. If the budget is 0 or the hub is not
running it never waits. If the dispatcher has read up to the transaction
before, nothing happens and `late` is cleared. Otherwise, **unless it is
already `late`**, the chain thread waits on a condition variable for at most
`lagBudgetMs` (50) for the dispatcher to get there; if it does not, `late`
is set and the chain thread **does not wait again until the dispatcher has
caught up once**. So: one wait of at most the budget per episode of
lateness, not one per transaction. The dispatcher, for its part, measures
how late it comes to each transaction (`eventClockMs() >= writtenMs +
lagBudgetMs`) and then closes the hundredth (at least one) of the
subscribers with the most waiting ("too slow (shed)"), before every
transaction it comes to late.

### Phase 4: the shape that was decided, and what it has to get right

Decided by the owner (2026-12-03): **N service threads, each with its M
sockets and a thread-local index from audience to its sockets; each thread
scans the buffer the chain thread produces. No dispatch thread. Throughput
is the guide: the chain thread never waits for anything on the event path.
Memory is fixed: a socket that would make the node's memory grow is dropped
at that moment.** (A dedicated dispatcher feeding per-thread rings was the
alternative: it keeps one reader for the chain thread to look at, at the
price of a second hop, a queue per thread and a thread that all deliveries
go through. It was dropped because each thread has to resolve the audience
against its own sockets anyway, and the ring already allows any number of
readers.)

The protocol a client sees stays exactly the C++'s (`EventSocketMessage`:
`EventsSubscribed`, `EventsOfBlock`, `EventsReset`, `QueryResult`,
`EventsGap`; filters, subscription numbers, "too slow"), and the ring is
ported as it is (one mapping, the node thread its only writer, records
never edited, `published` stored after each successful transaction, the
tail taken back after a failed one, the control records).

* **The chain thread, per event**: one copy from wasm memory into the ring.
  **Per transaction that emitted**: one store of `published`, and the
  wake-up below. It reads no reader's cursor and never waits. (Deliberate
  difference from the C++, which waits up to 50 ms once per episode; a
  node whose threads fall behind sheds sockets instead.)
* **Each service thread** keeps a cursor, reads from it to `published`,
  and for every record: a control record updates its own view of the block
  (which block is being built, which of ITS sockets were sent part of it:
  those get `EventsReset(block before)` on `blockAbandoned` /
  `headChanged`); an event is checked where it lies and its audience looked
  up in the thread's index `(service, account) -> its sockets with their
  masks`, plus the list for public events of that service. After reading it
  checks `intact(pos)` (the writer may have come round) as the C++
  dispatcher does.
* **Checking a record N times** (the C++ dispatcher's `wellFormed`: a
  bounded PSSZ validation of at most about 2.6 KB): a few hundred
  nanoseconds per event per thread, and only the audience part is needed
  to decide that a thread has no recipient (the body is validated when
  there is one). A shared "validated up to" mark written by the first
  thread to get there would save that and cost a shared line written by
  whichever thread is first, per batch: more than it saves. Not worth it.
* **One fixed-up copy per thread per run that has a recipient there**, not
  per socket: the ring cannot be sent verbatim (nobody edits a record, and
  the service and kind are written into the copy: `copyRun`). Sockets on
  one thread that match different subsets of a run are sent slices of that
  one copy: the message is `[frame header][this socket's prefix: block,
  sub, the offsets of its events][body slices]` as one vectored write, each
  body an `iovec` into the thread's copy. No copy per socket unless the
  write is partial. (With TLS every socket's bytes are encrypted
  separately, from the shared copy: no extra copy, but no shared write
  either.)
* **Waking an idle thread.** A thread that goes to sleep with subscribers
  sets its bit in one shared word (`sleepers`) and looks at `published`
  once more before it sleeps; the chain thread, after storing `published`,
  loads that word (one load per publication, not N) and, if it is not
  zero, takes the bits and writes one byte to the pipe / `eventfd` of each
  thread named: at most one system call per sleeping thread per sleep,
  none for threads that are running. (Store then load on both sides,
  `SeqCst`: the same argument as the head's.) A timer tick per thread
  instead (wake every millisecond while subscribed) would avoid even that
  load at the price of a thousand wake-ups a second per idle thread and up
  to a millisecond of latency; the word costs the chain thread about a
  nanosecond when nobody sleeps. A thread that was woken reads everything
  published up to the moment it runs: n transactions that finish meanwhile
  cost one wake-up, never one system call per event.
* **A thread inside a long query** delays only its own sockets: it scans
  when the query ends. The bound is the query time limit (`http-timeout`,
  phase 2) and the ring's lifetime (5 s) and capacity: a thread that comes
  back to find its cursor written over, or the records expired, cannot say
  what its sockets missed and sends each subscribed socket `EventsReset`
  (the C++: "a dispatch thread that the writer came round to tells its
  subscribers to read again"). So the query limit should be set below the
  ring's lifetime, and this is the one place a time bound is still needed.
* **A subscription that starts in the middle of a block**, as the C++ does
  it: a subscription without a query is in effect from the next block
  (`EventsSubscribed{block}`: "the events of every block after `block`
  follow"; events of the block being built are not sent to it,
  `sub.from > dispatching`). With no subscriber at all the writer writes
  no events; the block that was in progress when the first socket
  subscribed is then incomplete, its `blockEnd` carries `eventsSkipped`,
  and whoever subscribed meanwhile is told `EventsReset(that block)` and is
  exact from the next block on. A subscription made by a query names
  `from` = the block after the one the answer was read at, and the blocks
  from there to the present are replayed from the few the node keeps (each
  thread keeps the positions of the last few blocks as it scans; if they
  are gone: `EventsGap`). "No subscriber at all" needs one shared count
  (written on subscribe and unsubscribe, read by the writer per emit), and
  `--max-websockets` is that same count.
* **Fixed memory.** The ring (one mapping); per thread: its fixed-up
  copies of the runs of the last 5 s that some socket of it has not
  finished writing (bounded by the ring's own size), its index; **per
  subscribed socket, proposed: 1 KB of node memory** = the connection's
  state and task in the thread's slab (about 512 bytes), 16 pending
  entries of 16 bytes inline (a run in the thread's copy and how much of
  it is written), the WebSocket read state. Incoming frames are small and
  rare (a subscription, a query): their buffer is lent from a per-thread
  pool of 4 KB buffers while a frame is incomplete, not owned. A socket is
  dropped ("too slow") at the moment it would need more: a 17th pending
  entry, a pending entry whose run has expired, a partial write that is
  still there when its run expires. Totals: **2,000 sockets: 2 MB;
  100,000 sockets: 100 MB**, plus the kernel's socket buffers, which are
  not the node's to bound. (Today: the Rust node about 110 kB per
  WebSocket, the C++ about 7 to 10 kB idle and about 100 kB subscribed:
  table below.)
* **What the 1 kB is, precisely** (correction, owner and coordinator,
  2026-12-03, written during phase 2; no code yet). An event can be larger
  than 1 kB (up to `maxUiEventSize`, about 2.6 kB, and a socket's message
  for a block can hold a run of several), so the budget above must not be
  read as a budget for event bytes:
  * **The 1 kB per subscribed socket is for the socket's state and its
    pending entries** (small references to runs in the ring or in the
    thread's one shared copy), **never for event bytes. A socket holds no
    copy of an event in user space.**
  * **Event bytes go from the thread's one shared copy to the kernel with a
    vectored write.** A socket's allowance for bytes it has not read yet is
    its **kernel send buffer, set explicitly** (`SO_SNDBUF`, a node option).
    It must hold the largest single frame, so at least a few times
    `maxUiEventSize`. Default I would choose: **16 kB** (six events of the
    largest size; the smallest value at which a block's run for one socket
    normally goes out in one write). Worst case if every socket stalls with
    its buffer full: **2,000 sockets: 32 MB; 100,000 sockets: 1.6 GB** of
    kernel memory, beside the 2 MB and 100 MB of user space above. (Linux
    accounts twice the requested value for its own bookkeeping, so the
    kernel's figure there can read up to 3.2 GB at 100,000; an operator
    who expects that many stalled sockets sets 8 kB: 0.8 GB, at the price
    of more frames per large block.) Phase 2 sets and reports the send and
    receive buffer sizes of every connection already (options
    `connection-send-buffer` / `connection-recv-buffer`; "Phase 2 as
    built").
  * **A write that cannot be completed** (the kernel buffer is full) means
    the reader is behind by its whole allowance: by the owner's rule
    ("dropping any socket that would cause our memory demands to grow") the
    socket is dropped then, with the existing too-slow close. **No
    remainder is buffered in user space.** (This replaces "a partial write
    that is still there when its run expires" above: there is no partial
    write to keep.) A run larger than the allowance is split into frames no
    larger than a fixed fraction of it (a quarter: 4 kB at the default,
    which still holds the largest single event), so that a healthy socket
    never fails for a large block alone.
* **Does a client keep every guarantee it has today?** The messages and
  their meaning: yes. What differs: (1) the chain never slows down for
  sockets, so under overload more sockets are reset or closed where the C++
  would first have held the chain for up to 50 ms; (2) a slow socket is
  closed when its fixed share is used up, which is earlier than the C++,
  which today keeps a subscriber that does not read at all until it reads
  again (measured below); (3) when a thread is lapped, the sockets of that
  thread are told to read again, not all sockets; (4) there is no order
  between messages to sockets on different threads (there is none in the
  C++ either: each connection writes on its own strand).

Per delivered event message, per socket (a public event to S subscribers on
N threads):

| | C++ today | the Rust shape |
|---|---|---|
| heap allocations | **17 to 18 measured** (`count_calls.c`, 1,000 and 2,000 subscribers, one block event a second each, the idle node's rate subtracted). From reading: the outbox `deque`, the posted handler, `std::vector<QueueItem> mine`, Beast's write operation and its buffers; the rest was not attributed | 0 per socket; 0 per thread in steady state (the copy buffer is reused) |
| mutex acquisitions | **21 to 22 measured**. From reading: the socket's mutex in `uiEvents`, again in the write (twice or more) and at its completion, the executor's queue; the rest not attributed (includes the allocator's and asio's own) | 0 |
| copies of the event's bytes | 1 per socket (`copyRun` into `uiBodies`) | 1 per thread that has a recipient |
| writes to a cache line another thread writes | several per socket: the `weak_ptr` lock (the control block's count, twice), the socket's mutex and outbox (dispatch thread, then an HTTP thread), the executor's queue | 0 per socket; per batch: the chain thread's store of `published`, at most one bit per sleeping thread |
| CPU | **58 to 66 microseconds per socket per block** (node CPU over idle: 65 ms per block at 1,000, 115 ms at 2,000, 591 ms at 10,000) | to be measured in phase 4; the floor is one `writev` per socket |

**What a measurement in phase 4 must show**: the same fan-out run
(`sock_bench.py --do fanout`): CPU per socket per block, the last socket's
delay after the block, at 1, 4, 16 threads; the same with a query load on
the threads (delivery delay against query length); zero allocations and
zero mutex acquisitions per delivered event with the counting allocator of
phase 2; and the slow-reader run with resident memory flat.

### Baseline (T32, phase 0), measured 2026-12-03

One machine (Apple M5 Max, 18 cores, 128 GB, macOS 26.3.1), shared: **the
1-minute load average was 60 to 180 during the request and idle-socket
runs** (the nodes got a third of a core to one core; those numbers are
lower bounds and the two nodes cannot be ranked by them) and 15 to 40
during the fan-out runs. C++: the frozen reference build
(`<home>/psibase-cpp-reference`, psinode 0.29.0). Rust:
`psinode-rs` at `6269d0f27`, release. Both: single producer, a fresh dev
chain (70 packages) booted as `tps_bench.py` does, `service-threads = 4`
in the config, `--usage-metering off`. Client: `psibase-sockload`, 4
threads, over the node's unix socket; it used 0.00 to 0.15 of a core in
every run (the client was not the limit). Descriptors: the shell's soft
limit is 1,048,576 and `kern.maxfilesperproc` is 245,760, which is what a
process gets; `kern.ipc.somaxconn` is 128 (the tool retries a refused
connect); the loopback port range is 49,152 to 65,535, which is why the
tool uses the unix socket.

Commands (from the repository root):

```sh
(cd rust && cargo build --release --offline -p psibase-load)        # psibase-sockload
(cd rust/node && cargo build --release --offline -p psinode)
S="python3 rust/node/psinode-http/live/sock_bench.py --work /tmp/psinode-rs-threads-p0"
perl -e 'alarm 1500; exec @ARGV' $S --impl rust --label r1 --idle-list 1000,2000,10000,30000,100000
perl -e 'alarm 1500; exec @ARGV' $S --impl cpp  --label r1 --idle-list 1000,2000,10000,30000,100000
# per-block events (C++ only: the Rust node has no UI events)
perl -e 'alarm 1700; exec @ARGV' $S --impl cpp --label ev --ui-events --do fanout,stalled,mixture --fanout-list 1000,2000,10000,30000,100000 --seconds 20
perl -e 'alarm 900; exec @ARGV' $S --impl cpp --label slow --ui-events --do slow --active-sockets 2000 --seconds 30
cc -O2 -dynamiclib -o /tmp/count_calls.dylib rust/node/psinode-http/live/count_calls.c
perl -e 'alarm 900; exec @ARGV' $S --impl cpp --label cnt --ui-events --count-calls /tmp/count_calls.dylib --do fanout --fanout-list 1000,2000,4000
```

**1. Request and response** (closed loop, 8 s per point, two runs each,
alternating; requests per second, p50 / p99 in ms; blocks were produced
every second throughout, worst interval in any run 1.25 s on the Rust
node, 1.08 s on the C++):

| | connections | Rust run 1 | Rust run 2 | C++ run 1 | C++ run 2 |
|---|---|---|---|---|---|
| `GET /common/tapos/head` (`transact`) | 1 | 501, 0.57 / 55 | 737, 0.54 / 27 | 816, 0.90 / 8.7 | 917, 0.80 / 6.7 |
| | 4 | 1,490, 2.4 / 8.7 | 485, 2.2 / 164 | 864, 1.7 / 39 | 1,037, 1.5 / 41 |
| | 16 | 882, 11 / 279 | 594, 8.7 / 221 | 1,026, 11 / 59 | 939, 8.7 / 111 |
| | 64 | 801, 49 / 360 | 545, 102 / 426 | 944, 61 / 213 | 1,357, 39 / 164 |
| GraphQL `POST` (`explorer`, the last block) | 1 | 345, 1.5 / 35 | 290, 1.2 / 70 | 302, 2.8 / 12 | 334, 2.7 / 10 |
| | 4 | 808, 3.8 / 25 | 200, 4.6 / 205 | 291, 4.4 / 107 | 824, 4.0 / 25 |
| | 16 | 1,008, 16 / 33 | 256, 41 / 246 | 414, 35 / 107 | 976, 16 / 31 |
| | 64 | 205, 147 / 1,573 | 359, 180 / 377 | 385, 172 / 279 | 950, 70 / 94 |

The node's own CPU in these points was 0.3 to 1.0 cores for the Rust node
(it has one thread to give) and 0.8 to 3.2 for the C++; with a load
average over 100 on 18 cores a thread gets a fraction of a core, which is
most of what these numbers show. **The cost of one query** from the p50 at
one connection, where nothing queues: `GET` about 0.55 ms on the Rust node
and 0.85 ms on the C++; the GraphQL query about 1.2 to 1.5 ms and 2.7 ms.
(`PERF.md` measured 2,800 and 3,800 `GET`s a second at 64 connections on a
less loaded machine.) That is the number to size "content per subscriber"
with: 2,000 sockets each re-evaluating one such query per block would be
1.1 to 3 core-seconds per second.

**2. WebSockets, request and response shape** (kept for comparison: 2,000
sockets on `x-echo`, each sending one 32-byte message a second, 20 s; every
message runs `x-http::recv`, `x-echo::recv` and `x-http::send` in wasm):

| | Rust run 1 | Rust run 2 | C++ run 1 | C++ run 2 |
|---|---|---|---|---|
| echoes per second (of 2,000) | 1,999 | 1,982 | 2,000 | 2,000 |
| latency p50 / p99 / max, ms | 0.64 / 148 / 304 | 78 / 311 / 355 | 0.46 / 59 / 128 | 0.30 / 3.1 / 14 |
| node CPU, cores | 0.46 | 0.35 | 0.73 | 0.82 |
| block interval, median (max), s | 1.000 (1.246) | 1.012 (1.091) | 1.001 (1.009) | 1.001 (1.007) |

The Rust node keeps up with 2,000 messages a second on its one thread
(about 0.2 ms of CPU each) but its tail is the block it is executing, and
in run 2 it was at its limit under the machine's load (p50 78 ms: a
queue).

**3. Idle WebSockets held** (`x-echo`, opened at 2,000 a second, held 8 s;
resident memory of the node; "per socket" is against the memory before the
first socket of the run, because neither node gives memory back):

| sockets | Rust: held, MB | Rust: kB per socket | C++: held, MB | C++: kB per socket | blocks on time |
|---|---|---|---|---|---|
| 1,000 | 748 (no growth: reused from the echo run) | | 891 (no growth) | | both |
| 2,000 | 817 | 35 | 891 | 0.3 | both |
| 10,000 | 1,831 | 111 (119 in run 2) | 896 (954 in run 2) | 0.5 (7.1 in run 2) | both |
| 30,000 | 4,536 | 129 | 1,097 (29,930 connected, 70 refused) | 7.0 | both (max 1.05 s) |
| 100,000 | **11,307, all connected, in 56 s** | 108 | not run (the run stops at the first size with refusals) | | Rust: yes, max 1.11 s |

The Rust node holds 100,000 idle WebSockets and makes its blocks, at
**about 110 kB per socket** (two tasks, the channel pair to the node thread
and tungstenite's buffers per connection): 11 GB. The C++ node costs about
7 to 10 kB per idle socket. The Rust figure is what phase 4 has to bring
down by a factor of 100.

**4. An event for everyone, every block** (C++ only: N sockets subscribed
on `x-events` `/subscribe` to the node's `BlockEvent`; time from the node's
"Produced block" log line (millisecond resolution) to the socket having the
message, median over 23 blocks (worst block)):

| subscribers | first socket, ms | median socket, ms | 99th percentile, ms | last socket, ms | node CPU per block over idle | block interval max, s |
|---|---|---|---|---|---|---|
| 1,000 | 2.8 (6.2) | 5.6 (9.2) | 6.8 (9.9) | 6.9 (10.3) | 65 ms | 1.006 |
| 2,000 | 3.1 (11) | 6.3 (24) | 8.4 (25) | 10.2 (25) | 115 ms | 1.013 |
| 10,000 | 3.7 (19) | 20 (58) | 34 (84) | 36 (84) | 591 ms | 1.011 |
| 30,000 | **no block reached every socket**: the node closed 6,933 of them as "too slow (shed)" | | | | 1,416 ms | 1.011 |

(`--max-websockets` was raised from its default 4,096 to 200,000 for
these.) The C++ delivers a block's event to 10,000 sockets in 36 ms and
spends 58 to 66 microseconds of CPU per socket per block doing it, with 17
to 18 allocations and 21 to 22 mutex acquisitions per socket per block
(measured, table above); block production is not disturbed. Between 10,000
and 30,000 subscribers on this machine its dispatcher falls more than 50 ms
behind and it starts closing sockets.

**The Rust node had no per-block message at all when this was measured** (no UI events then; no
service of the reference build pushes per block by calling `socketSend` in
a loop). The closest thing that can be measured on it is the echo above.

**5. The mixture** (C++: 2,000 subscribers of the block event; 200 of them
signed in as one account (`psibase login`, the token in their first
message) and subscribed to `ui-emitter` too, which was pushed one
`priv{audience: [that account]}` transaction a second; 100 connections each
sending one GraphQL query a second): every block reached all 2,000 sockets,
the last one 10.9 ms (worst 16.8 ms) after the block; the 200 signed-in
sockets received 7,200 event messages while they were connected: 36 each,
which is about one per block (26 blocks in the window) plus one for each
audience event applied in that time (12 were pushed): **an audience event
arrives as a message of its own, when its transaction has been applied,
not with the end of the block** (read from the count; the arrival times of
those messages were not recorded); the queries were answered
at 100 a second, p50 74 ms, p99 156 ms; node 0.44 cores; blocks on time
(max 1.013 s). What this run does not have: a different account per socket
(it has one account for the 200: creating hundreds of accounts was not
done), and the latency of an audience event from its transaction (the
pushes were made with the CLI, whose own time is larger than what would be
measured).

**6. A subscriber that does not read** (C++): with one small block event a
second a socket that never reads is not noticed in 20 s (20 of 2,000 never
read; none was closed; the kernel's buffer takes the bytes). With volume
(2,000 subscribers of `ui-emitter`, 500 of which never read, and one
transaction a second emitting 50 public events of 1,000 bytes, 30 s): the
node's resident memory was 885 MB before, 1,081 MB once the 2,000 sockets
were subscribed (**about 98 kB per subscribed socket**), and then grew by
4 MB in 22 s (about 8 kB per stalled socket: their queues of entries; the
events themselves stay in the ring). **None of the 500 was closed while it
did not read**: the count of subscribers stayed 2,000 for the 30 s
(`psinode_events_sockets_shed_total` 0, `dispatch_late_total` 0). All 500
were closed "too slow (expired)" in the same 200 ms at the end, when the
client began to read them: the node finds a run expired when it comes to
write it, and a connection whose write does not complete never comes to
the next. Block production was not affected (max interval 1.007 s). So the
C++ bounds what a stalled subscriber costs (its entries) but keeps the
socket, its 98 kB and its place among the subscribers for as long as it
stays connected.

## Threads (T32): where it stands and what phase 2 builds

**After phase 1 the node still serves on the node thread**; what changed is
underneath (`../psinode/NOTES.md`, "Threads" (b)): the database's shared
types cross threads and the head is read without a lock.

### What a request does to the node-local databases today (measured)

`psinode-rs` (phase 1 build, release), a fresh dev chain, one connection,
`/native/admin/rs/threads` read before and after 11,114 `GET
/common/tapos/head` and 5,313 GraphQL queries (`sock_bench.py --do stats`).
Per request, the same for both kinds:

| | per request |
|---|---|
| sections opened (`checkoutSubjective` at depth 0) | 4.00 |
| of those, sections that took the write lock | 4.00 (the serving context has the writer, so every section locks) |
| sections that published | 1.00 (`x-http::sendReply`: it changes a flag of the request's socket, `lockClose`, and no row; a section with a socket change is published, as in the C++) |
| direct writes of a native row | 2.00 (the socket's row: added, removed) |
| times the thread took newer published node-local databases | 3.00 (after each of the three publications) |
| heads published meanwhile | 8 in about 7 s (one a block) |

So a request that reads nothing but chain state takes the write lock of the
node-local databases **six times** (four sections, two direct writes) and
publishes them **three times**, in the C++ under `subjectiveMutex`. None of
the three publications changes a row another request needs: the socket's
row and its flag are the request's own. That is what phase 2 removes from
the path (decision 3 and 4 of `../psinode-native/NOTES.md`, "The node-local
databases on a thread that is not the writer").

Phase 1 did not make the request path slower: on the same machine a few
minutes apart (load average 40), base `6269d0f27` against the phase 1
build, `GET` at 1 connection 993 and 2,677 against 2,879 a second, at 16
connections 2,830 and 2,518 against 3,180; GraphQL at 1 connection 1,347
and 1,007 against 1,290, at 16 connections 1,194 and 1,058 against 1,228
and 1,170 (6 s per point; the spread between two runs of one build is
larger than the difference between the builds).

### The thread-shared types a request will touch on a service thread

| Type | What the request does with it | Lock? |
|---|---|---|
| `published::Published<ConstRevisionPtr>` (the head) | one load of its version; on a new block, R1..R4 and the thread's own copy | none |
| `published::Published<IndependentRevision>` (node-local databases) | the same | none |
| `storage::SharedRoot` / psitri `SharedTree` (the trees of the revision) | read through the thread's own handles and its own engine read session | none of ours; psitri takes the session's own mutex per call (uncontended: the session is the thread's) |
| the engines (`vm_engine::runtimes`) and the artifact store | instantiation from the thread's `WasmCache`; the store only when a module is first needed | wasmtime's own, in instantiation (not measured yet) |
| `Limits` (`idle_timeout_us`, an atomic) | one relaxed load per reply | none |
| the log | one record per request at `info` | the logger's (to be measured; the level can exclude it) |

### Phase 2, as it is to be built (requirements collected 2026-12-03)

From the brief and the owner's additions during phase 0:

1. **Two kinds of thread.** *Service threads* (`service-threads`) own
   connections for their whole life (and, in phase 4, scan the event ring);
   they run a query **inline only within a small budget**. *Query workers*
   (a new option) have a read session, a `SystemContext` and instances of
   their own and no sockets; they run everything longer. The reply returns
   to the thread that owns the connection.
2. **The budget is enforced** with the engine's epoch interruption. A
   request may carry a hint (a new request header; the C++ node has none):
   at or under the inline budget it runs inline and is cut off at its hint;
   over it, it goes straight to a worker and is cut off at min(hint,
   `http-timeout`). Without a hint the inline budget applies first, and a
   query that exceeds it is cut off and run again on a worker.
3. **Is running a cut-off query again safe?** From what phase 0 and 1
   found: **yes, by construction, on a thread that is not the writer.** A
   query's effects are (a) its reply, which the thread holds back until the
   context has ended; (b) rows of `temporary`, which die with the context;
   (c) writes to the node-local databases, which on such a thread are kept
   aside and never published by it (a request that has something to
   publish is given to the node thread whole, before anything of it is
   visible); (d) `socketSend` to another socket, `socketOpen`, P2P: each
   ends the local attempt and sends the request to the node thread before
   it takes effect. So when a query is cut off on a service thread nothing
   of it exists outside that thread, and a second run sees the same state
   (or a newer head). On the **node thread** this is not so (a section it
   committed is published), so a request that was given to the node thread
   is never restarted. Restarts are to be counted.
4. Anything that must reach the node (a pushed transaction, a native
   endpoint under `/native/`, an upgrade to a WebSocket, a deferred reply,
   an outgoing request, a section that publishes) goes to the node thread
   as today, through bounded queues; a full queue is a 503.
5. **Tunables are options, not constants** (owner): the number of query
   workers, the inline budget, the queue capacities, per-socket and
   per-thread buffer budgets, beside the existing `service-threads` and
   `http-timeout`. Cautions that apply when they are added: a key that
   `x-admin` does not know in the host configuration document has made the
   services refuse the configuration before, so new options stay out of
   that document (command line and config file only) unless the reference
   build's `x-admin` is shown to tolerate them; `psinode-rs --help` is
   compared with the reference build's text in a test, which has to list
   the Rust-only options deliberately; and each is a difference from the
   C++ node to record in `doc/rust-node-review-notes.md`.
   Constants that are properties of the design and stay constants:
   `published::MAX_READERS` (64: the store has 64 session slots), the
   128-byte alignment of per-thread lines, the publication protocol.
   Phase 1 added no tunable.
6. Requirements to verify (the brief): the same answers at 1, 4 and 16
   threads; no allocation and no lock per request on the inline path; no
   false sharing; the scaling curve against the C++; the query time limit;
   shutdown; and the stand-in for event delay: the longest time a service
   thread is away from its loop, with and without the workers.

Built in phase 2: next section. `PROGRESS.md` has the state.

## Phase 2 as built (T32; branch `rust-node-threads2`, 2026-12-03)

Files: `src/threads.rs` (the two kinds of thread, a thread's equipment
`LocalExec`, the workers, the counters), `src/server.rs` (service threads,
the acceptor, connections), `src/ring.rs` (the queue between two threads),
`src/node.rs` (`Node::new_thread`, the replies of the node thread);
`../psinode-native/src/budget.rs` (the time budget), `db.rs` and
`socket.rs` (what a thread that is not the writer keeps to itself),
`vm_engine.rs` (modules loaded once per process);
`../psizam/src/engine/{runtime,cache}.rs` (one interrupt flag for all the
instances of a thread; a tick of every engine);
`../psinode-options/src/options.rs` (`thread_options`).

### Where a request runs

*(Superseded on 2026-12-06: no run ends "needs the node thread" any more,
and a pushed transaction is served by the thread that owns its connection.
A request's socket lives on the thread that served it, also when the
service keeps it; another thread's service reaches it by message; a run is
started again elsewhere only while nothing of it has left its thread.
`threads.rs` (the head of the file) and `../psinode/NOTES.md`, "HTTP off
the node thread, stage 2d", say how. What follows is phase 2 as it was
built.)*

```
            accept                               reply (ring)
 acceptor ----ring----> service thread i <---------------------- query worker j
 (or the thread's        |  one task per connection                ^
  own listener,          |  inline run: budget = min(hint, inline) |
  SO_REUSEPORT)          |-- hint > inline budget, or cut off -----+   (ring, 503 if full)
                         |   without a hint, or a module to load
                         |-- /native/, Upgrade, POST /push_transaction,
                         |   or a run that ended "needs the node thread"
                         v                       reply (ring)
                    node thread (its job queue; at most node-queue-size per service thread, else 503)
```

1. **Inline** (`Svc::serve`, `LocalExec::run`): `handle_request` exactly as
   the node thread runs it, on the thread's own node view
   (`Node::new_thread`): the published head through the thread's reader,
   a `SystemContext` and module cache of its own, a socket set of its own.
   The reply is held back until the run has ended and the result is one of
   `Reply`, `NeedsNode`, `TimedOut`, `Elsewhere`.
2. **What stays in the thread.** `temporary` is a `storage::Delta` of the
   `Database` with a mark per section level (the thread's session cannot
   write a tree). The row of the request's socket is in a `Delta` of the
   thread's database handle, merged under the thread's reads of
   `nativeSession` and gone when the socket is removed. Socket numbers come
   from the thread's block (`thread_socket_base`: thread *n* gives
   `n << 20` upwards; the node's own set stays the lowest free number).
   Socket flag changes of a section are applied to the thread's own socket
   at the commit, without a publication. Changes of the chain's state are
   kept aside as on any thread and dropped with the context.
3. **What ends the local run** ("needs the node thread",
   `SharedDatabase::set_needs_node`): a write of a node-local row (in a
   section or direct), `socketSend` / `socketSetFlags` to a number that is
   not in the thread's set, `socketOpen`, a peer connection, a reply that
   upgrades to a WebSocket, making trees of chain changes. Each fails at
   that point, before anything left the thread; the request then goes to
   the node thread whole. A request that produced no reply and no failure
   goes there too.
4. **The budget** (`psinode_native::budget`): one clock thread looks at
   every thread's deadline once a tick (an eighth of the inline budget,
   between 50 microseconds and 1 ms) and cuts a run off by raising the
   thread's flag, which is the interrupt flag of every instance the thread
   makes, and ticking the engines. No registration per run, no list of
   instances, no lock: two stores to a line of the thread's own per run.
   Loading or compiling a module is taken off the clock, as the watchdog's
   `BillingPause`.
5. **The hint**: request header `Psibase-Query-Budget: <milliseconds>`
   (decimal; a value that is not a positive number is no hint). **New with
   this node; the C++ node enforces nothing and passes the header to the
   service like any other, as this node does too.** At or under the inline
   budget: inline, cut off at the hint, and the timeout is the answer.
   Above it: straight to a worker, cut off at min(hint, `http-timeout`).
   No hint: the inline budget; a run cut off there runs again on a worker
   (a restart, counted) with `http-timeout` as its limit (no limit if the
   node has none: `http-timeout` unset). **Cut off means stopped before it
   answered**: the clock raises the thread's flag when the limit has
   passed, whatever the thread is doing then, and a run counts as cut off
   only if `serve` failed with the timeout and the service had not sent
   its reply. A query that answered in the instants before the clock
   looked has its answer (`200`), is not counted as a timeout and is not
   run again. (As first built, the flag alone decided: under load a
   finished query's `200` was sent as "the timeout" and counted as one,
   and without a hint a finished query was run a second time on a worker.
   That was the failure of `tests/threads.rs` on a busy machine,
   gofractally/psibase#2389.) **Over a WebSocket** nothing is
   possible without changing services: a message is opaque bytes for
   `x-http::recv`, which is the node thread's in this phase; a budget
   would have to be a field of the services' own message format. (What
   the node could do alone is give every `recv` run the inline budget and
   restart it on a worker; that waits for WebSockets to leave the node
   thread, phase 4.)
6. **The timeout answer** is what a failed `serve` answers anywhere in this
   node: `500`, `text/html`, body `transaction timed out` (the text of
   `TimeoutException`). The connection stays usable; the thread serves the
   next request.
7. **Modules** are loaded once per process (`vm_engine::loaded`, a map
   behind a mutex that a thread takes only when its own cache misses) and
   never on a service thread when there are workers: a run that meets a
   module nobody has loaded ends `Elsewhere` and runs on a worker, which
   loads it for every thread. (Measured before this was added: the first
   request on each service thread was away from its loop for 24 to 125 ms
   loading `x-http` and the services behind it.)
8. **Query workers** (`threads::worker`): plain threads, no runtime. Each
   has one ring from every service thread and one back; it takes one query
   from each ring in turn, runs it with `LocalExec::run` under the limit it
   came with, pushes the result (with the request itself, which is the
   owning thread's memory and, for "needs the node thread", goes on from
   there) and wakes the service thread. With nothing to do it parks; a
   service thread unparks it only if it is parked (one load).
9. **The node thread** gets a request as a job, as before. The reply comes
   back through a ring per service thread (`Node::thread_reply`); a reply
   closure that is dropped without a call closes the connection.

### Queues, and what happens when one is full

| From, to | What | Bound | Full |
|---|---|---|---|
| acceptor to service thread | accepted descriptors | ring, 1,024 per thread | the next thread is tried; if none has room the connection is closed and counted |
| service thread to worker | a query (`WorkItem`) | ring, `query-queue-size` per pair | the next worker is tried; if none has room: `503`, `Retry-After: 1` |
| worker to service thread | the result (`WorkDone`) | ring, same size | the worker waits for the service thread (which never waits for a worker) |
| service thread to node thread | a job | at most `node-queue-size` of a thread's requests unanswered | `503`, `Retry-After: 1` |
| node thread to service thread | the reply | ring, `node-queue-size` | cannot be: the thread counts what it has there |

`ring.rs`: single producer, single consumer, the slots one allocation made
at start, each side's position alone in a 128-byte line, no allocation and
no lock or system call per operation; `tests/ring.rs` is its stress test
(20 million values through capacities 1 to 1,024 in a release build, each
checked for order, content and exactly one drop). **Chosen over
`std::sync::mpsc::sync_channel`** because the brief's condition for the
latter (show from its implementation in this machine's toolchain that a
send and a receive neither allocate nor lock) cannot be met here: stable
1.100.0 is installed without the standard library's source.

**Judgment call, recorded:** the direction service thread to node thread is
not a ring. It is the node's existing job queue (`Executor::post`: a boxed
closure into the loop's channel), bounded by the count above. A ring there
needs the node loop to scan a ring per thread and replaces the `Executor`
interface that WebSockets, outgoing connections and the HTTP crate's own
test loop also use; phase 3 (pushed transactions through a ring, with the
version they were read at) is where that pays. A request for the node
thread therefore costs one allocation (the job) and whatever the channel
does, as before phase 2; nothing can grow beyond the bound.

**Wake-ups.** A service thread is woken through a
`futures_util::task::AtomicWaker` registered by the thread's root future
(the future of `block_on`): waking it is a flag and an unpark of the
runtime's driver (one `kevent` when the thread sleeps), no mutex, no queue
of tokio's. Workers and the budget clock park (`std::thread::park`: a
dispatch semaphore on macOS) and are unparked only when they are parked.

### A connection (`server.rs`)

* One task of its thread, and an entry in the thread's table (`Conns`):
  generation, waker, idle deadline, the delivery it waits for. A reply
  from another thread names the connection by index and generation; one
  for a connection that has gone is dropped.
* **No timer per connection**: the thread's one timer looks at a dense
  array of deadlines every 50 ms (`TICK`). (tokio's timer wheel takes its
  driver's mutex for every `sleep` that is created or reset: two per
  request before.) An idle timeout is therefore up to 50 ms late.
* **No watch channel on the request path**: a connection reads its
  thread's copy of the server's state (a `Cell`), which the thread's loop
  refreshes when it is woken. (`watch::Receiver::borrow` takes a read lock;
  it was taken twice per request before.) WebSockets and outgoing
  connections still wait on the watch channel.
* **No buffer while idle**: the read buffer is taken from the thread's pool
  when the connection is polled for bytes and given back at once if none
  came (`Svc::poll_fill`), and after a request unless the client pipelined
  (`connection-idle-buffer` lets a connection keep a small one).
* `SO_SNDBUF` / `SO_RCVBUF` are set on every accepted connection
  (`connection-send-buffer`, default 65,536; `connection-recv-buffer`,
  default 16,384; 0 leaves the system's). The kernel allocates buffer
  memory for bytes in flight, so an idle connection costs none of it; the
  sizes are the bound on what a stalled one can hold: at the defaults
  about 82 kB, so **164 MB at 2,000 and 8.2 GB at 100,000 if every
  connection stalls with both buffers full**. (Request bodies up to
  `max_request_size` flow through the 16 kB window; replies larger than
  the send buffer are written in several writes.) For the WebSockets of
  phase 4 the send buffer becomes the per-socket allowance described
  above, at 16 kB.
* **A WebSocket** becomes a task of its own at the upgrade and the
  request's task ends. The library's read buffer is `connection-idle-buffer`
  (at least 256 bytes) instead of its default 128 KiB; the commands of the
  node thread for the connection are a queue that holds nothing when empty
  (`websocket::Commands`) instead of a tokio channel (2.3 kB at creation).
  WebSocket messages stay jobs of the node thread through `Executor::post`
  (one message per socket at a time, so at most a few jobs per socket).

### Transport seam (QUIC later; not implemented)

A connection is `BoxStream` (bytes both ways, in order) and a `Peer`;
`session(svc, stream, peer)` is everything above the transport. A
transport with several streams per connection gives each request stream to
`session` as its own `BoxStream`; the thread table, the budget, the rings
and the reply path do not know what carried the bytes. What QUIC adds
below that line: the endpoint's UDP socket per service thread (the same
ownership rule: a connection id routes to the thread that accepted it),
its timers in the thread's timer, and flow-control credit in place of
`SO_RCVBUF`.

### Thread-shared types a request touches on the inline path

| Type | What the request does | Lock |
|---|---|---|
| `Published<ConstRevisionPtr>`, `Published<IndependentRevision>` | one load of the version each time the head or the node-local databases are read; the thread's copy when it changed | none |
| psitri trees of the revision | read through the thread's own handles and read session | none of ours; inside psitri: measured below |
| `budget::ThreadBudget` (the thread's line) | two stores per run; the clock reads it once a tick | none |
| `ThreadStats` (the thread's block, 128-byte aligned) | plain load and store by its owner | none |
| `Limits` (`idle_timeout_us`, `shutdown`) | relaxed loads | none |
| `Shared::stop_flag` | not read per request (the thread's `Cell` copy is) | none |
| the engines, compiled modules (`Arc`) | instantiation from the thread's cache | the engine's own: measured below |
| the logger | one record per request at `debug` ("x-http::serve succeeded"; it was `info` before gofractally/psibase#2401), written after the run | the logger's mutex, once per record |
| rings, `AtomicWaker` | not touched by an inline request | none |
| `UsageRecord` (usage metering, added after phase 2) | four relaxed atomic adds to the record of the request's identity (eight with a host); the records are found through the connection and the thread's own `UsageCache` | none: 0 acquisitions of the meter's mutex and 0 allocations added per request, `tests/alloc.rs`; the atomics are shared by the threads that serve the same identity (`../psinode/NOTES.md`, "Usage metering") |

### False sharing

Everything a thread writes per request is the thread's own heap (`Rc`,
`Cell`, its `Vec`s: allocated by the thread, referenced by nobody else) or
one of these, each alone in 128-byte-aligned memory: `ThreadStats` (inside
`ThreadShared` / `WorkerShared`, after the fields other threads write),
`budget::Line` (the deadline), a reader's slot of each published value
(phase 1), each ring's `head` and `tail`. Counters are per thread and
summed on read (`ServerStats` is now such a sum; it was five atomics every
connection wrote). Two exceptions, both written only by their owner:
the thread's interrupt flag is an `Arc<AtomicBool>` (the engine's type),
whose reference count the owner changes at every instantiation and whose
24-byte allocation is not aligned; and a ring's slots, which are the
hand-over itself.

## Phase 2: measured (2026-12-03)

Everything below was measured on the shared Mac (18 cores: 6 performance,
12 efficiency) **while other sessions compiled and ran nodes: the load
average was between 13 and 55 for most of it** (once 79 to 106; each
table says what it was; before each series the 1-minute average was waited
for to fall under 20, for at most ten minutes, and the series then ran
whatever it was). Two hours on the machine became quieter (7 to 12) and
the scaling series, the budget run and one pair of transfer runs were
repeated; both are reported. Two runs of the same thing on the loaded
machine differ by up to a factor of 1.6 (the two C++ runs of the first
table): read those tables for their shape, not their last digit. Release
builds; the dev chain of `tps_bench.py` (70 packages), the node producing
a block a second throughout; requests over the unix socket from
`psibase-sockload` (closed loop); the two nodes alternating.

```sh
(cd rust/node && cargo build --release --offline -p psinode -p psinode-http -p psinode-replay -p psitest)
(cd rust && cargo build --release --offline -p psibase-load)
S="python3 rust/node/psinode-http/live/sock_bench.py --cache /tmp/psinode-rs-threads2-cache"
# the curve (one fresh node per row)
for t in 1 2 4 8 16; do perl -e 'alarm 600; exec @ARGV' $S --work /tmp/psinode-rs-threads2-m1/r$t --impl rust --label r$t --service-threads $t --do get --connections-list 1,64 --get-seconds 8; done
perl -e 'alarm 600; exec @ARGV' $S --work /tmp/psinode-rs-threads2-m1/c --impl cpp --label c --do get --connections-list 1,64 --get-seconds 8
# the same while the node takes transfers; short queries beside long ones; idle sockets
perl -e 'alarm 800; exec @ARGV' $S --work W --impl rust --service-threads 4 --do getload --connections-list 16 --get-seconds 8 --load-connections 16 --accounts 16
perl -e 'alarm 800; exec @ARGV' $S --work W --impl rust --service-threads 4 --rs-extra "--query-inline-budget 700" --do budget --connections-list 4 --get-seconds 8
perl -e 'alarm 1500; exec @ARGV' $S --work W --impl rust --service-threads 4 --do idle --idle-list 2000,100000 --hold 8
# mutex acquisitions and allocations by thread and call site
cc -O2 -dynamiclib -o /tmp/count_locks.dylib rust/node/psinode-http/live/count_locks.c
COUNT_LOCKS_FILE=/tmp/x.locks COUNT_LOCKS_SITES=http- perl -e 'alarm 900; exec @ARGV' $S --work W --impl rust --service-threads 4 --count-calls /tmp/count_locks.dylib --do get --connections-list 1,4 --get-seconds 6
```

### 1. Requests per second against the number of service threads

`GET /common/tapos/head` (`transact`) and a GraphQL query (`explorer`: the
last block), 8 s per point, 1 and 64 keep-alive connections. Every request
was answered `200`; none went to the node thread after a local attempt;
blocks kept their interval in every run (worst 1.02 s).

| node | threads | `GET`, 1 connection: req/s, p50 / p99 ms | `GET`, 64 connections: req/s, p50 / p99 ms, node cores | GraphQL, 1 connection | GraphQL, 64 connections | runs cut off and repeated at 64 connections (`GET`, GraphQL) | load average |
|---|---|---|---|---|---|---|---|
| Rust | 1 | 1,287, 0.73 / 1.7 | 2,144, 28.67 / 49.2, 0.96 | 944, 0.99 / 2.3 | 992, 65.53 / 98.3, 0.95 | 22 of 20,306, 9 of 10,277 | 17 to 18 |
| Rust | 2 | 1,980, 0.41 / 1.2 | 2,654, 24.57 / 45.1, 1.79 | 856, 1.15 / 2.2 | 1,764, 34.81 / 55.3, 1.88 | 41 of 26,560, 30 of 18,151 | 24 to 30 |
| Rust | 4 | 2,199, 0.40 / 1.2 | 3,146, 19.45 / 36.9, 2.79 | 1,024, 0.90 / 1.9 | 2,472, 25.60 / 38.9, 3.39 | 98 of 32,656, 83 of 25,235 | 20 to 25 |
| Rust | 8 | 1,892, 0.45 / 1.5 | 2,338, 22.53 / 122.9, 3.88 | 466, 1.28 / 21.5 | 1,670, 19.45 / 229.4, 3.72 | 2,889 of 23,372, 2,379 of 16,980 | 18 to 25 |
| Rust | 16 | 2,350, 0.38 / 1.0 | 2,192, 4.35 / 180.2, 4.40 | 1,183, 0.80 / 1.5 | 1,963, 4.09 / 155.6, 6.10 | 5,539 of 21,992, 5,390 of 20,149 | 31 to 40 |
| C++, first run | 4 HTTP threads | 1,250, 0.77 / 1.9 | 2,353, 25.60 / 51.2, 2.63 | 350, 2.69 / 9.2 | 934, 69.63 / 98.3, 3.25 | none (it has no budget) | 21 to 27 |
| C++, second run | 4 HTTP threads | 1,549, 0.46 / 4.6 | 3,825, 15.87 / 34.8, 2.98 | 386, 2.30 / 10.2 | 807, 73.73 / 172.0, 2.81 | none (it has no budget) | 15 to 17 |

**What the curve says** (this series, taken at a load average of 17 to
40; the quieter series is below). From 1 to 4 threads requests per second
rise by 1.5 times (`GET`) and 2.5 times (GraphQL) while the node uses 2.9
and 3.5 times the CPU; beyond 4 threads they fall. The reason is in the
second table: **a query's own run time grows with the number of threads
that are running queries**, from 0.4 ms alone to 1 to 2 ms with four and
2 to 8 ms with eight or sixteen:

| service threads | `GET` runs under 0.5 ms | 0.5 to 1 | 1 to 2 | 2 to 4 | 4 to 8 | over 8 ms | GraphQL runs under 1 ms | 1 to 2 | 2 to 4 | 4 to 8 | over 8 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 63.0 % | 34.7 % | 1.9 % | 0.2 % | 0.1 % | 0.0 % | 63.1 % | 36.1 % | 0.7 % | 0.1 % | 0.0 % |
| 2 | 15.4 % | 72.7 % | 11.5 % | 0.2 % | 0.2 % | 0.0 % | 46.5 % | 52.6 % | 0.7 % | 0.2 % | 0.0 % |
| 4 | 0.2 % | 30.6 % | 66.2 % | 2.6 % | 0.3 % | 0.0 % | 0.4 % | 90.0 % | 9.2 % | 0.3 % | 0.1 % |
| 8 | 0.5 % | 2.1 % | 5.5 % | 72.3 % | 19.0 % | 0.5 % | 0.3 % | 26.2 % | 53.8 % | 16.8 % | 2.9 % |
| 16 | 0.1 % | 0.3 % | 1.2 % | 59.2 % | 38.8 % | 0.4 % | 0.0 % | 0.8 % | 58.3 % | 40.6 % | 0.3 % |

**The same series two hours later, with the machine quieter** (load average in the table):

| node | threads | `GET`, 1 connection: req/s, p50 / p99 ms | `GET`, 64 connections: req/s, p50 / p99 ms, node cores | GraphQL, 1 connection | GraphQL, 64 connections | runs cut off and repeated at 64 connections (`GET`, GraphQL) | load average |
|---|---|---|---|---|---|---|---|
| Rust | 1 | 3,179, 0.30 / 0.6 | 3,784, 17.41 / 27.6, 0.99 | 1,401, 0.67 / 1.3 | 1,505, 40.96 / 61.4, 0.99 | 2 of 37,501, 7 of 15,251 | 8 to 12 |
| Rust | 2 | 3,300, 0.30 / 0.5 | 5,749, 11.26 / 19.5, 1.95 | 1,442, 0.67 / 1.3 | 2,694, 23.55 / 36.9, 1.95 | 8 of 57,712, 14 of 27,068 | 8 to 10 |
| Rust | 4 | 3,108, 0.30 / 0.7 | 5,978, 10.24 / 20.5, 3.19 | 1,428, 0.67 / 1.2 | 3,326, 19.45 / 28.7, 3.58 | 36 of 59,259, 40 of 33,535 | 10 to 10 |
| Rust | 8 | 3,099, 0.32 / 0.6 | 3,963, 15.87 / 27.6, 4.41 | 1,307, 0.70 / 1.7 | 3,300, 19.45 / 38.9, 5.89 | 169 of 39,984, 303 of 33,446 | 9 to 11 |
| C++, first run | 4 HTTP threads | 2,856, 0.34 / 0.6 | 4,972, 11.78 / 24.6, 3.21 | 601, 1.66 / 2.3 | 1,507, 43.01 / 51.2, 3.66 | none (it has no budget) | 8 to 10 |
| C++, second run | 4 HTTP threads | 2,789, 0.34 / 0.7 | 5,364, 11.26 / 22.5, 3.27 | 605, 1.66 / 2.4 | 1,492, 43.01 / 53.2, 3.63 | none (it has no budget) | 9 to 10 |

| service threads | `GET` runs under 0.5 ms | 0.5 to 1 | 1 to 2 | 2 to 4 | 4 to 8 | over 8 ms | GraphQL runs under 1 ms | 1 to 2 | 2 to 4 | 4 to 8 | over 8 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 99.3 % | 0.6 % | 0.1 % | 0.0 % | 0.0 % | 0.0 % | 98.0 % | 1.8 % | 0.1 % | 0.1 % | 0.0 % |
| 2 | 96.7 % | 3.1 % | 0.1 % | 0.1 % | 0.0 % | 0.0 % | 95.6 % | 4.1 % | 0.1 % | 0.1 % | 0.0 % |
| 4 | 10.3 % | 84.5 % | 5.0 % | 0.1 % | 0.1 % | 0.0 % | 11.7 % | 87.6 % | 0.6 % | 0.1 % | 0.0 % |
| 8 | 0.3 % | 0.2 % | 56.5 % | 42.4 % | 0.4 % | 0.1 % | 0.2 % | 18.1 % | 80.3 % | 1.2 % | 0.2 % |

On the quieter machine the same shape is clearer and every number is
higher: **one service thread answers 3,780 `GET`s or 1,500 GraphQL
queries a second, two answer 5,750 and 2,690 (1.5 and 1.8 times), four
5,980 and 3,330, eight fewer `GET`s again**; the C++ node's four HTTP
threads answer 4,970 to 5,360 `GET`s and 1,500 GraphQL queries. With one
connection a `GET` takes 0.30 ms here against 0.34 ms on the C++ node
(3,100 to 3,300 a second against 2,800) and a GraphQL query 0.67 ms
against 1.66 (1,400 against 600). Two threads run their queries as fast as
one (97 % under half a millisecond); with four, a query takes twice as
long; with eight, four to eight times.


So the threads do not wait for each other in this code (they share
nothing on this path; next sections) and still slow each other down. A
profile of the node (`sample`, 5 s, 4 service threads, 8 connections) says
where: of one service thread's samples, **39 % are `memmove` called from
wasm code** (the first touch of a fresh instance's memory: page faults),
**23 % `mmap`** (an instance's memory wiped when it ends) and **7 %
`mprotect`** (its size set when it starts); 5 % are waiting for I/O and
the rest, a quarter, is everything else (the services, the database, this
crate). A `GET` makes 7.7 instances (measured below). `mmap`, `mprotect`
and a page fault each take the process's address-space lock in the kernel,
the first two exclusively, and the engine's pool takes six of its own
mutexes per instance. That is the same engine and the same cost in the C++
node (`../psinode/PERF.md`: instance creation and end are 58 % of a
transfer on both), whose four HTTP threads give 2,350 to 3,830 `GET`s a
second here against this node's 3,150 with four service threads; for
GraphQL this node gives 2.6 to 3 times the C++ node's (2,470 against 810
to 930).

**Past four threads restarts add to it**: a run that takes longer than
the inline budget is thrown away and repeated on a worker, and with every
run slowed to 2 to 8 ms a fifth (8 threads) to two fifths (16) of them
were. The budget is wall-clock time; under contention it punishes exactly
the queries that are already slow. An operator sets `service-threads` to
what the machine has free (here: 2 to 4), and the next lever for scaling is the
engine's (an instance's memory reset without `mmap`; fewer instances per
request), not this crate's. One experiment in that direction was run and
is not conclusive: `linear_memory_keep_resident` at 8 MiB instead of 256
KiB gave 2,030 and 2,350 `GET`s a second at 4 and 8 threads (load average
21 to 50) against 3,230 at 8 threads with the default in the same series;
the switch was not kept.

**Why the inline budget's default is 4 ms and not 2.** A query that runs
over the budget is thrown away and run again, so the budget has to sit
above what a healthy query takes *while the other threads are busy*:

| share of runs longer than | 2 ms: `GET`, GraphQL | 4 ms: `GET`, GraphQL |
|---|---|---|
| 4 threads, loaded machine | 2.9 %, 9.6 % (an earlier series: 4 %, 12 to 17 %) | 0.4 %, 0.4 % |
| 4 threads, quieter machine | 0.2 %, 0.7 % | 0.1 %, 0.1 % |
| 8 threads, quieter machine | 42.9 %, 81.7 % | 0.5 %, 1.4 % |
| 8 threads, loaded machine | 91.8 %, 73.5 % | 19.5 %, 19.7 % |

At 2 ms the node is fine with up to four service threads on a machine
that has the cores, and repeats a tenth to most of its work otherwise; at
4 ms it repeats under 2 % in every case but the last. It is an option
(`query-inline-budget`), and for phase 4, whose loop wants the threads
back quickly, the better answer than a small budget is fewer service
threads than performance cores, where runs stay under a millisecond.

### 2. Mutex acquisitions and allocations per request

`live/count_locks.c` (dyld interposition of `pthread_mutex_lock`,
`pthread_mutex_trylock`, `pthread_rwlock_*lock`, `malloc`, `calloc`,
`realloc`, counted per thread by name, mutexes also by call site for the
service threads) under the release node; `std::sync::Mutex` of this
toolchain is a `pthread_mutex_t`. Four service threads, `GET
/common/tapos/head`, per request the service threads executed (14,832 at
4 connections; the same within 4 % at 1 connection and for GraphQL):

| thread | mutex acquisitions per request | allocations per request |
|---|---|---|
| service threads (`http-*`) | **113.4** | 996 |
| query workers (`query-*`): the restarted queries only | 1.8 | 16 |
| node thread (`main`): its own loop and blocks, not the requests | 0.4 | 1.8 |
| storage compactor | 1.1 | 1.1 |
| acceptor | 0 | 0 |

By the function that takes the lock, on the service threads:

| per request | where | whose | shared between threads |
|---|---|---|---|
| 59.6 | `psitri::engines::big::Gate::enter` (cursor `lower_bound`, `is_subtree`, `get_value_range`) | the storage engine's: the mutex of the thread's own read session, one per cursor operation | no (never contended) |
| 15.4 | `ModuleAffinityIndexAllocator::alloc` (memory and table slot) | wasmtime's instance pool | **yes** |
| 15.4 | `ModuleAffinityIndexAllocator::free_many` (two call sites) | wasmtime's instance pool | **yes** |
| 15.4 | `MemoryPool::take_memory_image_slot`, `return_memory_image_slot` | wasmtime's instance pool | **yes** |
| 7.7 | `psizam::engine::cache::ModuleCache::get` | this workspace's: the thread's own module cache | no; **removed after this measurement** (a `RefCell`: the cache is one thread's) |
| 0 | `psinode-http`, `psinode-native`, tokio, the logger | | |

So: **no mutex of this node's own code on the inline path** (after the
module cache's was removed), 7.7 instantiations per `GET` at six pool
mutexes each, and the storage engine's per-session gate. What the brief
asked to be said about the two named parties: **wasmtime** takes 46
mutexes per request, all of them the instance pool's and all shared by
every thread; **the logger** takes none for these requests, because
there is no record: the node logs a served request only when its reply
was not sent inside the call to `serve` (`handle_request`), as the C++
does. (The logger has a mutex, `psinode::logging`'s, taken once per
record: a service that writes to the log socket, or a failed `serve`,
costs one acquisition per record, after the run, when the thread writes
the run's records out.)
tokio is built with `parking_lot` here, whose mutexes are not calls into
a library and are not in these counts: from reading, a request touches
one of them, the readiness registration of the connection
(`ScheduledIo::waiters`) when the connection goes back to waiting for
bytes; the per-request timer and watch-channel locks are gone
("A connection").

**Allocations.** `tests/alloc.rs` (a counting global allocator with a
counter per thread; the test node, which has no chain: `GET
/common/rootdomain` of `x-admin`): **452.0 allocations per request on the
thread that owns the connection, the same in two windows of 10,000
requests, 0 bytes kept; no other thread allocates per request** (the node
thread's own loop allocates a few hundred times a second whatever
arrives). The test fails above 500. By crate, from a backtrace per
allocation over 30 more requests (the test prints every site):

| per request | where |
|---|---|
| 138 | psitri (cursor seek 52, `Batch::push` 50, `get_value` 13, `is_subtree` 12, the delta store 11) |
| 112 | psinode-native (`Bucket::key` 36, the native functions' call frames 13, `set_retval` 9, `BucketSet::add` 8, handles 12, contexts and rows the rest) |
| 88 | wasmtime (instance, store, registry and pool bookkeeping of 4 instances) |
| 53 | psio (encoding and decoding actions, rows and keys) |
| 36 | psinode-http (the request's and the reply's fields and bodies, the reply builder, the socket object) |
| 14 | psibase (`Action::clone` 10, header and reply decoding) |
| 11 | psizam::engine, psinode-storage |

On the dev chain a `GET /common/tapos/head` is 996 allocations (the table
above; more services run). **The requirement "nothing allocated after
warm-up" is not met and was not attempted in this phase**: every site but
the 36 of this crate is the execution path the node thread has always
used (contexts, the engine, the storage cursor); what this phase did is
make the count a tested number that does not grow, and keep the new code
out of it (the thread's rings, table, pool, budget and counters allocate
nothing per request; the one allocation `LocalExec::run` adds is the box
of the held-back reply's closure).

### 3. The same requests while the node takes transfers

`tps_bench.py`'s transfer load (16 accounts, 16 connections, signed,
waiting for each to be applied) for the whole time, and beside it the
closed-loop requests on 16 connections, 8 s per point (load average 14 to
20). Block interval: worst 1.03 s on either node.

| node | `GET` req/s, p50 / p99 ms | GraphQL req/s, p50 / p99 ms | transfers accepted per second meanwhile, p50 / p99 ms | node cores |
|---|---|---|---|---|
| Rust, 4 service threads | 3,416, 4.6 / 7.9 | 2,428, 6.7 / 9.2 | 199, 55 / 194 | 3.5 to 3.9 |
| Rust, 1 service thread | 1,219, 12.8 / 28.7 | 620, 24.6 / 69.6 | 162, 97 / 191 | 1.7 to 1.8 |
| C++ (4 HTTP threads) | 1,698, 9.2 / 25.6 | 766, 19.5 / 51.2 | 260, 53 / 140 | 3.5 to 4.2 |

With four service threads the Rust node answers twice the `GET`s and three
times the GraphQL queries of the C++ node at a third of the latency, and
takes fewer transfers meanwhile (199 against 260 a second): a pushed
transaction still runs whole on the node thread (phase 3), and the four
service threads take the address-space lock it needs (section 1). No
request failed on either node.

### 4. Away from the loop: short queries beside long ones

Four service threads, two workers, **`query-inline-budget 700`** (so that
the two kinds of query fall on either side of it: a `GET` takes 0.4 to 1
ms here, the GraphQL query 1 to 2), clock tick 87 microseconds; `GET`s on
4 connections for the whole time and beside them, 8 s each, the GraphQL
query on 4 connections without a hint, with `Psibase-Query-Budget: 50`
and with `Psibase-Query-Budget: 0.3` (load average 20 to 21):

| GraphQL beside the `GET`s | what happened to the GraphQL queries | their rate, p50 / p99 ms |
|---|---|---|
| no hint | cut off inline and run again on a worker (17,846 restarts in the window, `GET`s that ran over included) | 768/s, 4.9 / 11.8; all `200` |
| hint 50 ms | straight to a worker, no inline attempt | 1,038/s, 3.8 / 7.9; all `200` |
| hint 0.3 ms | run inline, cut off at 0.3 ms: 31,637 answered `500 transaction timed out`, 17 finished in time | 3,956/s, 0.8 / 2.6 |

The `GET`s beside them: 1,783 a second, p50 1.9 ms, p99 7.7 ms, all
`200`. No request reached the node thread (7 in the whole run: the
harness's own readings), no `503`.

**How long a service thread was away from its loop** (the length of every
inline run, 127,422 of them, cut off or not):

| a run took | share of the runs (load average 20 to 21; 127,422 runs) | the same two hours later (load average 9 to 10; 203,056 runs) |
|---|---|---|
| under 0.5 ms | 7.7 % | 15.3 % |
| 0.5 to 1 ms | 68.6 % | 77.5 % |
| 1 to 2 ms | 23.4 % | 7.2 % |
| 2 to 4 ms | 0.27 % | 0.064 % |
| 4 to 8 ms | 0.12 % | 0.013 % |
| over 8 ms | 0.013 % (16 runs); the longest 23.7 ms | 4 runs; the longest 9.1 ms |

(In the quieter run the `GET`s beside the long queries ran at 3,481 a
second, p50 0.70 ms, p99 5.1 ms; the GraphQL rows were 1,013, 1,240 and
3,594 a second, the last all `500`.)

**The requirement (at most the inline budget plus one hand-over) is met
for three quarters of the runs on the loaded machine and nine tenths on
the quieter one, and is not a bound**: with a budget of 0.7 ms, 23.4 %
(loaded) and 7.2 % (quieter) of the runs came back between 1 and 2 ms,
and 0.4 % and 0.08 % later than 2 ms. The hand-over itself is not in
these times at all (a ring push; the thread looks at its rings after every
run). What makes a run overstay, from the construction and the counters
(not separately measured):

* **the clock's own lateness.** It sleeps a tick at a time
  (`std::thread::sleep(87 us)`); on a machine at load 20 the clock thread
  waits for a core like everybody else, and macOS rounds short sleeps. 98,555
  runs were cut off in this run; each waited for the clock to look;
* **the end of the run after the flag.** The instance stops at its next
  loop iteration or function entry, a host function in progress (a
  database read) finishes first, and then the run's instances are torn
  down: the same `mmap` per instance that section 1 found to be the
  contended part (a `GET` has 7.7);
* **the thread itself losing its core**, which is what the tail is: 16
  runs in 127,422 over 8 ms, the same order as with no budget at all
  (section 1's tables have the same tail at every thread count).

With the default budget (4 ms, tick 500 microseconds) the same table reads:
99.6 % of runs within 4 ms at four threads (section 1). What phase 4 can
rely on: a service thread is back at its loop within the budget plus a
millisecond or two almost always, and within tens of milliseconds in the
worst case seen, on a machine with twice as many runnable threads as
cores; a hard bound needs a clock that is not at the mercy of the
scheduler (a real-time thread, or the loop's own timer checked by the
engine at every epoch tick), which this phase did not build.

**Without workers** (`--query-threads 0`, same run): a query cut off at
the budget runs again on the node thread (48,618 requests there in the
run; GraphQL 523 to 560 a second, the `GET`s 1,378), and a module is
loaded on the service thread that first needs it.

### 5. Memory per connection

**Where the 110 kB of phase 0 went** (`tests/alloc.rs`,
`an_idle_websocket_holds_a_small_fixed_amount`: every allocation of 20
sockets that is still there while they are idle, by the site that made
it; the same test before the changes of this phase):

| before, bytes | what | after |
|---|---|---|
| 131,072 | tungstenite's read buffer (`WebSocketConfig::read_buffer_size`, default 128 KiB, allocated when the socket is made) | 256 (`connection-idle-buffer`, at least 256; a larger frame grows it by what it needs) |
| 2,336 | the tokio channel from the node thread to the connection (its first block of 32 commands and the channel) | 160 (`websocket::Commands`: an `Arc`, a mutex, an empty queue) |
| 1,408 | the request's task, kept for the life of the WebSocket | 0 (the WebSocket is a task of its own and the request's ends) |
| 960 + 456 | the WebSocket's future and tungstenite's state | 1,280 + 456 (the future is now the task) |
| about 500 | the handshake reply and its serialized bytes, alive in the request's task | 0 |
| 16,384 | (HTTP: the connection's read buffer, reserved before every read) | 0 while idle (the thread's pool) |
| 256 | tokio's registration of the stream | 256 |
| 248 | the socket object on the node thread | 248 |

In that test (a debug build): **an idle keep-alive HTTP connection holds
1,745 bytes, an idle WebSocket 2,736** (limits in the test: 2,048 and
3,072), and everything is returned when they close. The target of the
brief (about 2 kB) is met for HTTP and, in a release build, for a
WebSocket:

**The node's footprint with idle WebSockets** (`sock_bench.py --do idle`,
release, four service threads, sockets opened at 2,000 a second through
the echo service and held; `footprint`'s figure, which counts dirty and
compressed memory: on this machine resident size alone misses what the
system compressed; load average 13 to 23; blocks on time throughout, worst
interval 1.01 s):

| | Rust, phase 0 (resident) | Rust now | C++ (same day) |
|---|---|---|---|
| 100,000 sockets held: footprint | about 11 GB more than before | **+159 MB** (193 to 351 MB) | +848 MB (228 to 1,076 MB) |
| per socket | about 110 kB | **1.6 kB** | 8.5 kB |
| per socket, by resident size | 110 kB | 2.2 kB | 8.9 kB |
| 2,000 sockets held | about 220 MB more | not separable: the node's footprint was still falling after boot (324 to 290 MB while they were held); at 1.6 kB each it is 3.2 MB | +17 MB (8.7 kB per socket) |
| after they closed | | 224 MB (32 MB above before) | 852 MB (624 MB above before) |

These are user-space bytes. The kernel's socket buffers are not in a
process's footprint; they hold bytes in flight only, and their limits are
now set (`connection-send-buffer` 65,536, `connection-recv-buffer`
16,384: "A connection" above has what that bounds at 2,000 and 100,000).
**Not done:** the buffers of a WebSocket that is active are tungstenite's
own (its read buffer keeps the size of the largest frame it has seen, its
write buffer what was queued); they are not borrowed from the thread's
pool. That is phase 4's connection, which does not use tungstenite's
buffers at all.

### 6. Transfers per second (the measurement of `../psinode/PERF.md`, again)

`tps_bench.py run --connections 16 --seconds 60 --warmup 15 --followers ''
--gets 0`, the two nodes alternating, `service-threads = 4` in the config
file (so the Rust node has four service threads and two workers):

| pair | node | accepted | failed | accepted per second in the window | p50 / p99 ms | node cores | block interval: median, worst s | load average before / at the start / at the end |
|---|---|---|---|---|---|---|---|---|
| 1 (invalid: the machine) | C++ | 6,899 | 1,646 | 45 | 76 / 727 | 0.40 | 1.01, 1.23 | 26 / 33 / 79 |
| 1 (invalid: the machine) | Rust | 4,456 | 1,428 | 64 | 184 / 992 | 0.32 | 1.00, 1.15 | 92 / 106 / 101 |
| 2 | C++ | 25,062 | 0 | 357 | 43 / 154 | 2.23 | 1.00, 1.02 | 53 / 56 / 32 |
| 2 | Rust | 23,238 | 0 | 298 | 48 / 100 | 0.99 | 1.00, 1.04 | 17 / 18 / 15 |
| 3 | C++ | 32,783 | 0 | 422 | 34 / 94 | 2.34 | 1.00, 1.02 | 14 / 14 / 17 |
| 3 | Rust | 25,647 | 0 | 332 | 46 / 86 | 1.01 | 1.00, 1.03 | 17 / 23 / 14 |
| 4 | C++ | 46,163 | 0 | 594 | 25 / 67 | 2.53 | 1.00, 1.04 | 10 / 12 / 10 |
| 4 | Rust | 33,205 | 0 | 428 | 36 / 63 | 1.02 | 1.00, 1.01 | 7 / 6 / 8 |

**What moving `serve` off the node thread did to the transfer rate:
nothing measurable.** Before (PERF.md): Rust 341 a second against the
C++ node's 433, a ratio of 0.79. Now, in the three pairs that count: Rust
298, 332, 428 against C++ 357, 422, 594, ratios 0.83, 0.79 and 0.72 (the last pair on a
quiet machine, load average 7 to 10, which is why both are faster there).
The first pair ran while another session took the machine to a load
average of 79 to 106; both nodes dropped a fifth of the transfers as
expired, and those two rows say nothing; pair 4 was run in its place. The
reason nothing moved is what phase 3 is for: a pushed transaction is
still executed whole on the node thread, which is the one core this load
saturates (node CPU 1.0 core on the Rust node against 2.2 to 2.5 on the
C++, which runs the speculative first execution on its HTTP threads); the
only thing that left the node thread is the `GET /common/tapos/head`
before each push. Block interval: 1.00 s median on both, worst 1.04 s on
either in the valid runs.

### 7. Same answers, at 1, 4 and 16 service threads

```sh
# the HTTP crate's own tests (recorded exchanges of a C++ node, robustness, WebSockets, peers, threads)
cd rust/node
for t in 1 4 16; do PSINODE_HTTP_TEST_THREADS=$t cargo test --offline -p psinode-http; done
PSINODE_HTTP_TEST_THREADS=4 PSINODE_HTTP_REUSEPORT=1 cargo test --offline -p psinode-http   # a listener per thread
PSINODE_HTTP_TEST_LOCAL=0 cargo test --offline -p psinode-http                              # everything on the node thread
# live, against the frozen C++ build
for t in 4 1 16; do for phase in http peers produce single; do
  PSINODE_RS_EXTRA="--service-threads $t" perl -e 'alarm 1700; exec @ARGV' python3 rust/node/psinode/live/sync_live.py \
     --build $B --state-dump $SD --psinode-rs $R/psinode-rs --tools $R --time-limit 1450 --phase $phase
done; done
PSINODE_RS_EXTRA="--service-threads 4" ... --phase kill
```

* `psinode-http`'s tests: all pass at 1, 2 (the default of the test
  node), 4 (also with a listener per thread) and 16 service threads, and
  with local execution off. `tests/recorded.rs` (the recorded exchanges
  of a C++ node) is among them. One failure was seen once in five full
  runs, with local execution off and the machine at load 35:
  `clients_that_hang_up_leave_nothing_behind` got `ECONNREFUSED` from the
  unix socket (200 connects in a row against a listen backlog of 128
  while nine tests ran at once); alone it passed twice. (Seen again in a
  full run on 2026-12-05. The test node's `connect` now tries again for a
  moment when the backlog is full: the pace was the test's.)
* Live phases (`sync_live.py`, release build, the final binary):

  | phase | 1 thread | 4 threads | 16 threads |
  |---|---|---|---|
  | `http` | 4 checks, 0 failed (720 of 726 answers equal) | 4 checks, 1 failed: 718 of 726 answers equal; the 2 others are `GET /config` (below) | 4 checks, 1 failed: 718 of 726 answers equal; the 2 others are `GET /config` (below) |
  | `peers` | 105 checks, 0 failed | 102 checks, 0 failed | 102 checks, 0 failed |
  | `produce` | 39 checks, 0 failed | 39 checks, 0 failed | 39 checks, 0 failed |
  | `single` | 37 checks, 0 failed | 37 checks, 0 failed | 37 checks, 0 failed |
  | `kill` | not run | 22 checks, 0 failed | not run |

  With `--service-threads` other than 1 the `http` phase reports **2 more
  different answers, both `GET /config` of `x-admin`**: the document says
  `"service_threads":4` (or 16) on the Rust node, which was started with
  that option, and `1` on the C++ follower, which was not. That is the
  option, not an answer; with 1 the phase is as before phase 2 (720 of 726
  equal, the 6 others the known PSSZ error wording).
* `rust/node/psitest/compare.py`: **25 modules, 180 cases, 180 equal, 0 different** (release `psitest-rs` of this build against the frozen reference; the command of `../psitest/NOTES.md`).

### 8. Requirements, one by one

| requirement | state | how it was verified, or why it is not met |
|---|---|---|
| service threads: a runtime, connections, read session, `SystemContext`, instance cache, buffers of their own; a read-only request executes on its thread against the published head | met | `tests/threads.rs`, `a_query_runs_on_the_thread_that_owns_its_connection`: 200 requests on one connection are 200 runs on its thread, none on the node thread; section 1 (requests spread evenly over the threads) |
| one listener per thread with `SO_REUSEPORT` where the platform allows, else one acceptor round-robin | built; the Linux path **not run on Linux** | on macOS the acceptor (every live run); the per-thread listeners pass the tests when forced (`PSINODE_HTTP_REUSEPORT=1`), where the kernel gives all connections to one of them |
| query workers with the same equipment and no sockets; bounded hand-over both ways without allocation or mutex per operation; reply written by the owning thread; a full queue is a `503` | met | `src/ring.rs` and `tests/ring.rs`; `tests/threads.rs`, `a_full_queue_is_a_503_and_nothing_grows` (24 clients against one place: every reply `200` or `503`, the count of `503`s equal to the thread's counter); a pop and a push are a few atomic operations by reading, and a worker's wake is a load unless it is parked |
| the inline budget, the hint header, limits enforced by epoch interruption, restart of a query cut off without a hint, restarts counted, the timeout answer, the thread serves on | met | `tests/threads.rs`, `the_budget_decides_where_a_query_runs_and_when_it_is_cut_off`; section 4 |
| a restart is safe: nothing of the cut-off run is visible outside the thread | met | `psinode-native/tests/threads.rs` (the database: no row, no publication, the same head); `tests/threads.rs` (the node: the node thread's request count, section counts, publications and head version are identical before and after 20 or more restarts; no socket or socket row left) |
| what must reach the node thread does, through a bounded queue per service thread and direction | met, with the judgment call that the direction to the node thread is a bound on its existing job queue | `tests/threads.rs` (a native endpoint without a local attempt; `PUT /config` after one); section 3 (pushed transactions) |
| node-local write lock and publications per read request: from 6 and 3 to 0 | **met** | `tests/threads.rs`: the service threads' own counts of locked sections, published sections and direct writes are 0 and the node thread's do not move; live, section 1: "node thread: 1 request" per window (the harness's reading) |
| idle connection: about 2 kB of user space, buffers borrowed while a request or frame is in flight; before and after at 2,000 and 100,000 | met for an idle connection (1.6 kB per WebSocket at 100,000; 1.7 kB per HTTP connection in the test); **not met for an active WebSocket's buffers** | section 5 |
| options, not constants; the host configuration document; the `--help` test; the review notes | met | `psinode-options` tests (`thread_options_are_read_from_the_command_line_and_the_config_file`; `--help` is still the C++ text, the options are in `PSINODE_RS_HELP=1`'s), `psinode/tests/{cli,settings}.rs`; `doc/rust-node-review-notes.md`. Constants that remain, each a property of the design: the acceptor's ring (1,024 connections per thread), the thread timer's period (50 ms), the read chunk and the buffer pool (16 kB; 64 buffers per thread), the clock tick's derivation from the budget, the modules per thread cache (128), the block of socket numbers per thread (2^20) |
| the transport behind a session/stream interface | as before: `BoxStream` and `Peer` | "Transport seam" |
| same answers at 1, 4, 16 threads; `compare.py` 180 of 180 | section 7 | |
| allocation: nothing on the service thread after warm-up, or every site listed and the count held | **listed and held** (452 per request in the test, 996 on the dev chain) | section 2; `tests/alloc.rs` |
| locks: zero on the inline path, with what wasmtime and the logger do | **zero of this node's own; 46 of wasmtime's and 60 of psitri's per request** | section 2 |
| false sharing: what a thread writes per request is in 128-byte-aligned memory nobody else writes; counters per thread | met by construction, with the two exceptions named | "False sharing"; not measured (no tool here that shows cache-line contention) |
| away from the loop at most the inline budget plus one hand-over, exposed on `/native/admin/rs/threads` | **exposed; met for most runs, not as a bound** | section 4 (`maxAwayNs`, `times`, `overruns` per thread) |
| scaling curve at 1, 2, 4, 8 threads against the C++; the same under transfer load; block interval 1 s | measured; **the curve flattens at 4 threads and falls after** | sections 1 and 3 |
| the transfer measurement, three runs alternating | measured (one pair invalid, one more run in its place) | section 6 |
| SIGTERM closes every thread's connections, exit within 5 s; the `kill` phase | met | `http` phase: "SIGTERM with 5 open HTTP connections (one with half a request) and requests in flight" |

### 9. Not verified

* Nothing ran on Linux or x86: the `SO_REUSEPORT` listeners, the ring's
  orderings on a strongly ordered machine (the stress test ran on arm64
  only), the budget clock's timing.
* No sanitizer or Miri run (stable toolchain only), as in phase 1; the
  ring's argument is at the code and in its stress test.
* The budget under a host function that runs long (a large scan): the
  flag is seen when the function returns. No test has such a query.
* A query that needs the node thread *after* a worker ran it under a hint
  runs on the node thread without the hint's limit.
* The `503` for a full node queue (`node-queue-size`): by reading; no
  test fills it.
* More than one acceptor-fed listener under connection storms beyond the
  2,000 a second of the idle run; the acceptor's ring overflowing.
* What the numbers are on an idle machine. The quietest series here ran
  at a load average of 7 to 12 on 18 cores of two kinds; most ran at 13
  to 55.
