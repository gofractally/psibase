# psinode-http: the HTTP server and the node-local services (notes)

Tasks T18 and T19 of `doc/rust-node-port-plan.md`. T18 (sockets, sections
with sockets, the run queue, timers, the watchdog) is in `psinode-native`
and is described in a section of `../psinode-native/NOTES.md`; this file is
T19 and the differential results of both.

"Verified" means compared with the C++ `psinode` 0.29.0 of
`/Users/dlarimer/psibase-cpp-reference`, run in place and never written to.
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
| `src/server.rs` | listeners (TCP, unix socket, TLS behind a trait), one connection: read with limits, idle timer, keep-alive, pipelining, close; the connection after a `101` | `http.cpp`, `http_session_base.{hpp,cpp}`, `http_session.hpp`, `tcp_` / `unix_` / `tls_http_session.*`, the read and write loops of `websocket.hpp` |
| `src/parser.rs` | one HTTP/1.x request from a connection, as Beast's `request_parser` takes or refuses it; `Reader` (incremental) | the Beast parser as `http_session.hpp:101-113` configures it |
| `src/message.rs` | request and response, header fields, the bytes of a response | Beast `request<vector_body>`, `response<vector_body>`, `fields`, `keep_alive`, `prepare_payload`, `obsolete_reason` |
| `src/handle_request.rs` | `handle_request`, `HttpReplyBuilder`, `HttpSocket`, `autoReply`, the native endpoints, `stampBlock`, `callClose`, `HttpConfig` | `handle_request.cpp` (of the reference build, see "The reference is newer than this tree"), `close.cpp`, `http.hpp` |
| `src/websocket.rs` | `WebSocket` (a socket a service holds), `recv`, close | `websocket.{hpp,cpp}` without P2P and UI events |
| `src/init.rs` | `initialize_database`, `load_local_packages`, `TempSocket`, the package reader | `programs/psinode/init.cpp`, the parts of `package.cpp` it uses |
| `src/node.rs` | `Node` (the state of the execution thread), `Executor`, the run loop, the database callbacks, session rows | `SharedState`, `main.cpp:1716-1747`, `:1962-2060` |
| `src/lib.rs` | `prepare`, `start`, `serve`, `start_session` | `main.cpp:1749`, `:2356-2393` |
| `src/bin/serve.rs` | `psinode-http-serve`: the test binary | |
| `tests/robustness.rs`, `tests/websocket.rs`, `tests/recorded.rs`, `tests/data/recorded-unbooted.json` | acceptance 5 and 6 | |
| `live/http_diff.py`, `live/compare_subjective.py` | the live differential (acceptance 1 to 4) | plan T19's harness |

## Where this crate is, and its dependencies

A member of the **node workspace** (`rust/psinode-vm`): a request is
executed by `psinode-native`, which needs the node's wasmtime. `rust/Cargo.toml`
lists it in `exclude`.

No new third-party crate. Everything was in the node workspace's lock file
already except what `rust/psinode` brings (below): `tokio` 1.54.1 (`rt`,
`net`, `io-util`, `sync`, `time`, `macros`), `httparse` 1.10.1,
`tokio-tungstenite` / `tungstenite` 0.28.0 (`handshake` only, as
`psinode-net`), `futures-util`, `serde_json`, `zip` 9.8.1 (`deflate`, as
`rust/psibase`); dev: `tempfile`, `sha2`.

`psinode-http` depends on `rust/psinode-options` (a member of `rust/`) for
one thing: the test binary reads the C++ command line with it and builds
the `HostConfigRow` document a C++ node started the same way publishes.
(Until the merge into the node it named `rust/psinode`, which was that
crate then; `rust/psinode` is the node now and depends on this crate.) The
library itself takes the row from its caller (`Options::host_config`), so
the node binary decides.

**In the node** (`rust/psinode/src/http.rs`; `rust/psinode/NOTES.md`, "The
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
| `perf` | GET | callback `get_perf`; default: the C++ object with `memory`, `tasks`, `events` null |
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
`Psibase-Block-Id`, `Psibase-In-Block`, added to
`Access-Control-Expose-Headers`; not on a 304 or a reply a cache may store);
the sibling-subdomain CORS rewrite; `Strict-Transport-Security` on TLS
except for localhost names; `Connection` / `Keep-Alive: timeout=N` by the
request's version and the node's state; `Content-Length` always the body's
size.

## Limits and timeouts, with their sources

| What | Value | C++ source | Verified |
|---|---|---|---|
| Head (request line + fields) | 8,192 bytes; one more: closed | Beast `basic_parser` default `header_limit` | bisected on both: 8,192 |
| Body | 20 MiB (`max_request_size`); a larger `Content-Length` is refused when read, a chunked body when it passes | `main.cpp:2094`, `http_session.hpp:108` | 20 MiB + 1 declared, and 20 MiB + 64 KiB chunked: closed on both; exactly 20 MiB: both answer (500, see "In the C++") |
| Idle timeout | `--http-timeout` / `http-timeout` in the config file; none by default (-1 s). From the accept, and from the end of every reply, the next request must be in, whole; not running while a request is served; running while the reply is written | `http_session_base.cpp:62-95`, `:176-181`, `http_session.hpp:83` | with 4 s: silent connection, half a head, half a body, idle after a reply: closed after 4.0 s on both; a byte every 0.5 s: closed after 4.03 s on both |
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

Until then a node that also applies blocks gives the block work to the same
queue: queries run between blocks. **A service that never returns from a
query stops the node** (the C++ loses one of four HTTP threads to it): there
is no time limit on `serve` in either.

## Results, by acceptance item

Commands. Capture and live comparison (about 8 minutes; the scratch
directory is new; `p2p-tap`, `ws-relay` and `state-dump.wasm` as
`../psinode-difftest/NOTES.md` says, here another worktree's builds):

```sh
cd rust/psinode-vm && cargo build --offline -p psinode-http     # the Rust node
S=$(mktemp -d /tmp/psinode-rs-http-XXXXXX)
# from the repository root
perl -e 'alarm 1750; exec @ARGV' python3 rust/psinode-difftest/capture/capture_chain.py \
    --build /Users/dlarimer/psibase-cpp-reference --out $S/cap/out --work $S/cap/work --keep \
    --scenario single --time-limit 1650 --follow-seconds 5 --transfers 4 --no-conformance \
    --loop-service --follower-hook rust/psinode-http/live/http_diff.py \
    --tools <dir of p2p-tap and ws-relay> --state-dump <state-dump.wasm>
# -> $S/cap/out/single/http-diff.txt, http-exchanges.json, rust.subjective.dump.end

# the comparison again on the kept capture (restarts the C++ follower in place)
PSINODE_HTTP_LIVE=1 perl -e 'alarm 1500; exec @ARGV' \
    python3 rust/psinode-http/live/http_diff.py --capture $S/cap
# sections: PSINODE_HTTP_SECTIONS=corpus,transactions,watchdog,websocket,limits,timeouts

# the node-local databases (after the capture: the follower is stopped)
perl -e 'alarm 200; exec @ARGV' /Users/dlarimer/psibase-cpp-reference/psitest <state-dump.wasm> \
    $S/cap/work/single/1 $S/cap/out/single/b.local.statedump 1 64 65
python3 rust/psinode-http/live/compare_subjective.py \
    $S/cap/out/single/b.local.statedump $S/cap/out/single/rust.subjective.dump.end

# the recorded fixture of the offline test
PSINODE_HTTP_LIVE=1 perl -e 'alarm 600; exec @ARGV' python3 rust/psinode-http/live/http_diff.py \
    --record-unbooted rust/psinode-http/tests/data/recorded-unbooted.json

# tests and clippy, from rust/psinode-vm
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
| `nativeSubjective` | `UsageRow` (table 20) | 0 | 0 | 37 | 0 | usage metering (T28), not ported |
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
in use, stale path, TLS without an acceptor); 40 WebSockets dropped without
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
gofractally/psibase#2357 (`/Users/dlarimer/psibase-tokens2`, HEAD
`7583f1608`): every reply of a service carries `Psibase-Block` and
`Psibase-Block-Id`. This worktree's C++ sources do not have it
(`libraries/psibase_http/handle_request.cpp`, `Socket.{hpp,cpp}`,
`BlockContext.{hpp,cpp}`, `NativeFunctions.cpp` differ). The binary is the
oracle, so the feature is ported from that tree: `BlockStamp`,
`Socket::send_at`, `BlockContext::head_stamp` / `reporting_in_block`,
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

* `sendFile` bodies and the file store, mounts and `readFile` (T29): a
  file reply is "The file is not on this node" (404), as the C++ answers
  for a file it does not have.
* TLS for outgoing requests (`socketOpen` with `tls`): the socket fails
  like a connection that was refused, with a warning that says why. The
  rest of `socketOpen` is ported: "Outgoing requests and peer connections
  (T20)" below.
* The log stream `/native/admin/log`; UI events and `socketSubscribe`
  (T27); usage metering and quotas (T28).
* TLS itself: `server::TlsAcceptor` is a trait the caller fills; no TLS
  library is linked and `tls-cert` / `tls-key` / `tls-trustfile` are not
  read here.
* Listener reload on a configuration change; restart through
  `PendingShutdownRow`.

## In the C++ (reproduced or avoided, not fixed)

1. **`/native/admin/keys/devices`, `keys/unlock`, `keys/lock` with the
   wrong method** answer 405 and then go on to the handler
   (`handle_request.cpp:833-862`: `send(...)` without `return`), which
   sends a second response on the connection. From reading; a client that
   reads one reply sees the 405 (equal). Here the handler is not run.
2. **A body of exactly the limit cannot be served**: with 20 MiB `x-http`
   traps (`wasm trap: wasm unreachable instruction executed`, 500) on both
   nodes; the limit the node enforces is above what the service can take.
3. **No time limit on a query** (`TODO: time limit`): see "Where a query
   runs".
4. **`wait_for=final` on a transaction that fails its trial is never
   answered** (the client's timeout ends it).
5. **A C++ node started on a copy of a cleanly stopped node's database
   directory aborted** (`sal: retain of control block ... whose reference
   count was zero`), once, on a copy of `/tmp/psinode-rs-exec-cap2/work/single/a`
   that `create-snapshot` and `psitest` had read. Restarting a stopped
   follower in place works. A node stopped with SIGTERM leaves "database
   was not shut down cleanly". Neither was investigated.

## Not verified

* **Linux, x86-64.**
* **TCP against the C++** (both nodes were compared over unix sockets; the
  TCP listener is tested alone), IPv6, TLS.
* **A larger chain** (`DevDefault` with its UI sites): the capture has few
  services with pages; static content compared is `x-admin`'s and the 404s
  and redirects of the others.
* **Deferred replies other than `push_transaction`**, `x-http::close`
  notifications (the echo service's sockets are removed; that `close` ran
  is not asserted), the timer through `x-timer` (only with a stub service).
* **The second and later messages of a WebSocket under back-pressure**
  beyond "two messages before reading".
* **A node that applies blocks while it serves** (the other worker's node
  binary): the block stamp of a reply sent from a transaction callback
  (`Psibase-In-Block`) is ported from reading and never produced here.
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
WebSocket sends a close frame (code 1000, as the C++ always does) and waits
up to a second for the peer's, so that what the peer was writing is taken.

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

**Differences from the C++ here**: no TLS; a connect timeout of 30 s; the
bound on the manager's unwritten messages; the C++ logs a failed write to a
peer as a warning ("Broken pipe"), this node logs the connection's end at
info.
