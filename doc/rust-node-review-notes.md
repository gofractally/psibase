# Rust node port: notes for review

> **2026-12-03: the crates moved.** Every node crate is now under `rust/node/`
> (one workspace with a virtual manifest; `rust/psinode-X` here is
> `rust/node/psinode-X`, `rust/psitest` is `rust/node/psitest`), and
> `psinode-admission` and `psinode-vm` are one crate, `rust/node/psizam`
> (`psizam::admission`, and `psizam::engine` behind the feature `engine`).
> The paths below are as they were when each part was written.
> gofractally/psibase#2389.

Kept while the port is worked on unattended (from 2026-12-02). The plan is
`rust-node-port-plan.md`. Each crate has its own `NOTES.md` with the detail;
this file is the short list of what needs a person.

## Found in the C++ node (reproduced in Rust as it is, unless marked fixed)

Listed most serious first. Four were fixed on 2026-12-02 at your request
(0, 1 and 6b below, and psitri's compactor copy order: psitri
`docs/rust_port_review_notes.md`); the others are unchanged in the C++:
each is either a consensus rule as the network runs it, or needs your
decision. Where the fixes are: psizam `main` 6ad3a93 (1), pinned by
`bytemaster/head`; psitri `main` 19a25d80 (compactor), **not yet pinned by
psibase** (my first pin broke head's configure and was reverted; it is the
candidate branch `candidate/psitri-pin`, held until one crash-suite failure
has a name); the two consensus fixes are the candidate branch
`candidate/consensus-proof-and-votes`. Pushes to `bytemaster/head` now go
through the session that gates it, as candidates it builds on x86 first.

0. **BFT: a proof of irreversibility does not have to hold distinct
   producers, and it is not covered by the block signature.** **Fixed
   2026-12-02 at your request, in both nodes**: Rust in `rust-node`
   (`bft.rs` `verify_msig`, `fork_db_snapshot.rs`
   `verify_snapshot_signatures`); C++ as the candidate branch
   `candidate/consensus-proof-and-votes` (`e645f2606`), which the session
   that gates `bytemaster/head` builds and lands. Commits must be strictly
   ascending by producer; prepares in a view change are counted by distinct
   producer (a repeat is tolerated: an unfixed sender in a BFT-to-CFT joint
   consensus can list one twice; that sender is fixed too); snapshot
   signatures are counted by distinct producer in any order, because
   senders have always sent arrival order and `psibase create-snapshot`
   can repeat one. **Your call:** whether prepares and snapshot signatures
   should be strict too, once no unfixed node is left. Not covered by the
   block signature: unchanged. What it was: `verifyMsig`
   (`bft.hpp:153-174`) compares every producer of a `BlockConfirm` with
   `prevAccount`, which is never advanced, so the "ascending order" check
   that is meant to make them unique checks nothing; and
   `validate_aux_consensus_data` then commits without counting. Whoever
   relays a BFT block can replace its `auxConsensusData` with one
   producer's commit repeated, and the receiver treats the block named by
   `commitNum` as irreversible. **Run live (2026-12-02):** a C++ node behind
   a relay that rewrote every proof that way, and withheld the bare
   prepares and commits, advanced its irreversible block through all 8
   blocks of the BFT phase and logged nothing. The same applies to the
   `prepares` of a view change. The fix is `prevAccount = prod;` in the
   loop. The Rust node reproduces the rule as it is, so the two accept the
   same blocks; say if the Rust node should be strict instead.
   (`rust/psinode/NOTES.md`, "In the C++", 1.)
0a. **A relayed block with a genuine header and signature and a changed
   body stops the receiving node.** The id covers the header only, so
   `insert` takes the block; it fails when executed; the bad copy stays
   under the block's id, so the genuine block is "already known". On a
   single-producer chain (the block commits itself, so it is already the
   root of fork choice) the node exits at once with "Consensus failure:
   failed to switch forks, because there is no viable head block"; on a
   chain with more producers it exits when a later header makes the block
   irreversible ("invalid block made irreversible by a subsequent block").
   A restart forgets the bad copy and the node recovers. **Run live** for
   the single-producer case: the C++ node and the Rust node behind
   identical corrupting relays logged the same reason, the same consensus
   failure, both exited with status 1, both recovered after a restart.
   (`rust/psinode/NOTES.md`, "In the C++", 2.)

1. **Stack cost undercount (psizam parser), and the native stack running out
   before the budget.** **Fixed 2026-12-02 at your request**: psizam `main`
   `6ad3a93`, pinned by psibase `bytemaster/head` `934bbb98c`; the Rust port
   in `rust-node` `4d032a0e7`. With the fix both implementations stop the
   function below at its budget, at the same depth (130 calls at 1 MiB,
   2,090 at 16 MiB), in every engine configuration; measured on arm64 only,
   **not rerun on x86-64**. It is a consensus change with no version switch:
   I judged one unnecessary because no module built in the tree changes cost
   (checked against the records made before the fix), and head already
   breaks compatibility with older chains. **Say so if you want it behind a
   `vmVersion`.** A C++ node built before the fix (the frozen reference
   included) and a fixed node disagree only about modules of this shape.
   What it was: After two instructions that end reachable code in one
   block (for example two `br 0`), psizam stops counting operand bytes for the
   rest of the function. A function with 1,000 live operands costs 16 budget
   bytes and about 7.9 KB of native frame. At the default 1 MiB budget such a
   call overflows the native stack at depth 16,980 where the budget would
   allow 65,536. The call still traps, but the depth at which it traps is then
   set by native frame size, which differs between x86-64 and arm64, and by
   one frame between two builds of the same engine on one machine. A
   transaction that recurses to just that depth succeeds on one node and
   fails on another. **Measured on both architectures (2026-12-02):** the
   same module and call overflow at depth 16,980 on arm64 and 16,844 on
   x86-64 for the large shape, and at 190,649 against 174,762 (8.3% apart)
   for the small one. A function whose stack cost is counted correctly
   overflows at the same depth on both. The fix is in psizam's parser and is
   a consensus change. (`rust/psinode-admission/NOTES.md` 5.1,
   `rust/psinode-vm/NOTES.md`.)
2. **psizam admits `br_table`s the engine cannot compile.** Only the default
   label's operand types are checked. Such a module passes admission and then
   fails to compile in wasmtime, in both nodes. `PsizamPolicy.hpp` says
   admission refuses whatever wasmtime refuses.
3. **memory16 modules pass chain admission and run**, and out-of-bounds loads
   and stores in them succeed instead of trapping (both nodes agree). Whether
   chain services should be allowed this is your decision.
4. **Undefined behaviour in psizam's export section parser**
   (`parser.hpp:822`): the export kind byte is loaded as an out-of-range enum.
5. **`getDelta` in `NativeFunctions.cpp` may charge the wrong `(service, db)`
   entry**, and **a condition in `bft.hpp` `set_producers`** that resets the
   second view vector when the producer sets are equal looks inverted. Both
   are from reading (the plan, section 7); neither was run.
6. **A second change of verify services while the first is pending looks
   like it would reject the producer's own block** (`ForkDb.hpp:583-584`
   takes the current producers' auth state as the base where
   `initAuthState`, `:404-407`, takes the pending one's). From reading; not
   run. And `kvOpen`'s "database access disabled during proof verification"
   cannot be reached. (`rust/psinode-native/NOTES.md`, "In the C++".)
6a. **Envelopes carrying a `WasmProducerMessage` are not forwarded**
   (`shortest_path_routing.hpp:597-642`, "Wrong message type"): pending
   transactions forwarded between producers reach direct neighbours only.
   And **after a restart a node's irreversible block is the oldest block
   with a stored revision** (every block with a state checkpoint keeps one),
   not the block that was irreversible: seen on both nodes. Details and four
   smaller items: `rust/psinode/NOTES.md`, "In the C++".
6b. **A producer keeps nothing on disk about what it voted for or
   signed** (found while porting production, 2026-12-02). **Fixed
   2026-12-02 at your request, in both nodes** (Rust: `consensus_record.rs`
   and hooks in `cft.rs` / `bft.rs`; C++: `ConsensusRecord.hpp`, candidate
   commit `37a24d5f3`). A file `consensus-record` in the node directory,
   the same bytes in both languages, written (temp file, full sync,
   rename, directory sync) before any signed consensus message leaves and
   read at start: CFT term and vote; BFT view, `best_confirm`,
   `best_prepared` with its prepares. Cost here: 8.5 ms median, 22 ms p99
   per write; a BFT producer writes twice a block. **Decisions that are
   yours:** (a) a producer on an existing chain that finds no record signs
   nothing for 30 s and then starts one, so producers upgraded all at once
   pause the chain for 30 s; the alternative is to refuse until an
   operator says so; (b) the record is keyed by producer name and not by
   chain: a node directory reused for another chain keeps the old one;
   (c) a corrupt record stops the node from starting; (d) state-checkpoint
   signatures and the database's own durability (sync level none) are not
   covered. Tested with SIGKILL after a vote, a prepare and a commit, not
   with power loss. What it was: CFT: the term
   and `voted_for` are in memory (`cft.hpp:100`); after a restart the term
   is the head block's and the vote is empty, so a producer that restarts
   within a term can vote twice in it. BFT: `best_confirm`, which
   `is_forbidden_fork` consults before every prepare and commit, is a
   member (`bft.hpp:319`) and empty in a new process. The Rust producer
   does exactly the same; say if it should persist them instead (it would
   then refuse things a restarted C++ producer signs). And **a state
   signature that was stored and not yet sent when the producer stopped is
   never sent** (`ForkDb.hpp:1818-1839` returns it only when it is new):
   with one producer that checkpoint stays unverified on every other node.
   Seen once in 12 SIGKILLs of the Rust producer. (`rust/psinode/NOTES.md`,
   "Production", "In the C++".)
7. Small: a node that serves a peer which synced from genesis and never
   sent a block reads and unpacks block 2 (the boot block, megabytes) at
   every new head, to learn that block 1 has the zero id
   (`blocknet::on_fork_switch` -> `get_common_ancestor(last_received)` ->
   `get_block_id(1)`); the Rust node did the same (0.27 s per block in a
   debug build, measured on a producer) and now caches it;
   `create-snapshot` leaves a partial file when it fails;
   `push_transaction?wait_for=applied` returns before the next push sees the
   effect; `psibase install` with no package source exits 0.

### Found in the C++ configuration and logging (T21, T22; reproduced, nothing changed)

Details and the capture that shows each are in `rust/psinode/NOTES.md` and
`rust/psinode-config/NOTES.md`.

- `PUT /config` with `http_timeout: -1` writes `http-timeout = -1 us`, which
  psinode then refuses to read: the node does not restart until the line is
  fixed by hand.
- `PUT /config` with a huge `service_threads` returns 200, then the node logs
  `vector` and exits.
- Any change through x-admin comments out every config key except the host
  options and seven kept ones: `usage-*`, `proof-timeout-ms`,
  `max-websockets`, `ui-events` and `transaction-traces` silently revert to
  defaults at the next start.
- A logger's filter never sees `Message`; a pipe logger's `command` is missing
  from the JSON, so the admin API cannot round-trip it; `{Indent}` and the
  JSON format have small formatting faults.
- x-admin stops the node on any unknown config key or argument.
- The `psibase` CLI cannot read a P-256 private key file with a compressed
  public point, which is the form the node generates.
- `listen`, `key` and `tls-trustfile` on the command line hide the config
  file's values, while `mount`, `pkcs11-module` and `usage-trusted-proxy` add.
- Unloading a PKCS #11 module (SoftHSM) on a thread that later exits
  segfaults; the node should unload only on a long-lived thread.

## Decisions made without you (please check)

- **There is a node workspace, and its root is `rust/psinode-vm`.**
  `psinode-native` moved into it (it needs the node's wasmtime) and the
  replay tool is a new crate in it, `rust/psinode-replay`, not part of
  `psinode-difftest` as the plan says (that crate has to stay in `rust/`).
  The crates without wasmtime stay members of `rust/` and are used from the
  node workspace as path dependencies. The node workspace's lock file has
  `rust/psibase`'s dependency tree at newer versions than `rust/Cargo.lock`
  (resolved offline); unifying the two is yours to decide.

- **The node work is on branch `rust-node`**, not on `bytemaster/head`: the
  new crates change the Rust workspace other sessions build from. It is
  rebased on head from time to time.
- **`rust/psinode-vm` is its own cargo workspace.** Joining `rust/` would
  move locked dependencies the service toolchain uses (`libm`, `semver`,
  `wat`, ...). The node crates that depend on wasmtime will be in that
  workspace; the others are members of `rust/` for now. This probably wants
  to become one node workspace separate from the service tooling.
- **Admission is a statement-for-statement port of psizam's parser with no
  dependencies**, not built on `wasmparser`: the spec validator refuses
  modules psizam admits, and the stack costs come from psizam's own operand
  tracking.
- **Corrections to the existing Rust SDK** (`rust/psibase`): `SocketRow` was
  in the wrong database; `Consensus::wasmConfig` is `BlockHeaderWasmConfig`;
  some header and row fields became public; `AccountNumber` and
  `MethodNumber` are ordered.
- **The Rust prover refuses four key encodings the C++ loads** (an embedded
  public key that belongs to another private key, in PKCS #8 and SEC1; a
  hybrid point; trailing bytes after the DER). The first two give a prover
  that can never make a valid signature. A few lines in
  `rust/psinode-prover/src/keys.rs` reverse it.
- **Crypto is pure Rust, pinned exactly** (`k256`, `p256`, `aes-gcm`,
  `scrypt`, `cryptoki` for PKCS #11); OpenSSL is not linked. Rust signs
  deterministically (RFC 6979) where OpenSSL does not, so signatures are
  checked by verification both ways, not byte equality.
- **TLS listeners use rustls with the `ring` provider** (`tokio-rustls`
  0.26.6, `rustls` 0.23.46, `ring` 0.17.14, pinned exactly; all three were
  in the lock file through reqwest). TLS 1.3 only, no ALPN, no client
  certificate, as the C++ context. Two deliberate differences: a TLS
  listener without `tls-cert` stops the start (the C++ node listens and
  fails every handshake), and a client has the HTTP idle time to finish
  the handshake (the C++ has no timer there). Error texts for unusable
  files start with the C++ call's name; the rest is not OpenSSL's.
  `tls-trustfile` and outgoing TLS are not there.
  `rust/node/psinode-http/NOTES.md`, "TLS listeners".
- **Config and logging are in a new crate, `psinode-config`.**
- **The first milestone used a native outgoing-only peer connector.** In C++
  the `/p2p` handshake is done by the `x-peers` wasm service; since T20 the
  Rust node does it the same way (the C++ build's `x-peers`, unchanged, on
  the Rust node's native side), and the native connector is what a node
  without node-local services falls back to.
- **The sync and consensus modules are in a new crate, `rust/psinode`**
  (member of the node workspace, binary `psinode-rs`), as `impl Node` blocks
  named after the C++ headers, not in `psinode-net` behind a `Chain` trait
  as the plan says: `psinode-net` cannot depend on the crate that executes
  blocks. The node is a synchronous state machine with an action queue; one
  thread (the main thread) decides and executes blocks, the peer link's
  reads and writes are on two worker threads.
- **`psinode-rs` takes the C++ command line and config file** (integrated
  2026-12-02, branch `rust-node-integrate`). Options it has no subsystem
  for are read, checked and named in its log ("not implemented in
  psinode-rs yet: <option>"); the list is in `rust/psinode/NOTES.md`, "The
  binary". `--peer <url>` turned out to be a C++ option too (a service
  option that x-admin reads), so the node reads it the way x-admin does,
  from the command line and from `peer =` in the config file; a service
  option x-admin does not know stops the node, as it stops the C++ node.
  Its log goes through the config file's `[logger.*]` sections in the C++
  formats. Six options are its own (`--status-interval`, `--dump-state`,
  `--dump-dbs`, `--artifacts`, `--reconnect-seconds`, `--stop-at-block`):
  not in `--help`, which stays byte-identical to the C++, and matched by
  whole name only so that no C++ command line reads differently.
- **The option code is a crate, `rust/psinode-options`** (it was
  `rust/psinode` on branch `rust-node`), in the `rust/` workspace; the node
  is `rust/psinode` in the node workspace and uses it. The HTTP server crate
  will need it too and the node will depend on that crate, so it could not
  stay inside the node's crate.
- **One binary syncs and serves HTTP** (the merge of `rust-node-http`).
  The HTTP server is part of the node's run loop (its state executes
  services, so it lives on the execution thread); requests run between
  blocks. Without `share/psibase/packages` beside the binary (a build
  directory) the node runs without HTTP and says so. The Rust node's own
  status report is `/native/admin/rs/status`, a name the C++ does not
  have. Since T20 the services are told the node's peers, as in the C++,
  and x-peers opens the connections.
- **The node signs with the keys of `--key`** (software keys; a key can be
  added through `POST /native/admin/keys`, which rewrites the config file's
  `key` lines). Each must prove its own claim at start. Other nodes'
  signatures are still verified by the chain's verify services. PKCS #11
  modules and the secrets file are read and reported, not used.
- **Production (branch `rust-node-produce`, 2026-12-02).** `push_boot`
  reaches the node through a pointer that the run loop lends to each HTTP
  job (`producer::NodeLoan`, one `unsafe` block). A producer does not defer
  a transaction whose code is not compiled (the C++ does): it compiles on
  the execution thread. Nothing is persisted that the C++ does not persist
  (item 6b above). On that branch the Rust producers only dialled and a
  C++ node that does not produce connected two of them; since the merge
  with T20 (`rust-node-merge2`) a Rust producer's peers are x-peers' like
  any node's, in both directions. The complete list: `rust/psinode/NOTES.md`,
  "Production", "Judgment calls", and "Production with peers through
  services".
- **Where the C++ behaviour is a defect (items 0, 0a above) the Rust node
  does the same**, so that both accept and reject the same blocks.
- **Threads (T32, branch `rust-node-threads`, 2026-12-03; phases 0 and 1
  done, the node still serves on its one thread).**
  - *The C++ mutexes are not ported* (your requirement). The head and the
    published node-local databases are read through a lock-free published
    value with a version counter and per-reader 128-byte slots
    (`rust/psinode-native/src/published.rs`: the only new `unsafe`, eight
    blocks, each with its argument; stress-tested, not sanitizer-tested:
    this machine has no nightly toolchain). There is **one writer thread**;
    the C++ gate that lets any thread use the writer in turn does not
    exist. A thread that is not the writer cannot write the store at all.
  - *`SharedDatabase` did not become `Send + Sync`*, as the brief said it
    should: it stayed one thread's handle (it carries the thread's session,
    its readers and the node thread's callbacks), and what crosses threads
    is a new `SharedDatabaseRef` (`Send + Sync + Clone`) that a thread
    attaches through. Making the handle itself `Sync` would have put a lock
    or an atomic on every read of the head.
  - *A request's subjective writes, decided for phase 2 and not built*: a
    section on a thread that is not the writer takes no lock and keeps its
    writes aside; a request that has something to publish is run again
    whole on the node thread. A request that is answered inside its own
    `serve` keeps its socket's number and row in its own thread. Measured
    today: every request takes the node-local write lock six times and
    publishes three times, for nothing another request needs
    (`rust/psinode-http/NOTES.md`, "Threads (T32)").
  - *Socket numbers*: no service of the tree depends on the order numbers
    are given in; each thread can take them from a block of its own
    (phase 4). The test service `x-socklist`, which lists every socket,
    would see a different list.
  - *Deliberate differences from the C++ that phases 2 and 4 will bring*
    (recorded now so that they are decisions, not accidents): a query has
    a time limit (`http-timeout`, enforced by interrupting the engine) and
    an inline budget with a request header as a hint, neither of which the
    C++ has; new node options for the workers, budgets and queue sizes;
    for UI events, **the chain thread never waits for delivery** (the C++
    waits up to `socket-lag-budget`, once per episode) and **a subscriber
    is closed the moment it would need more than a fixed share of memory**
    (the C++ keeps a subscriber that does not read at all until it reads
    again: measured). The messages a client sees stay the C++'s.
  - *Measured, not yet acted on*: the Rust node costs about 110 kB per
    WebSocket (it held 100,000 idle ones: 11 GB) against the C++ node's 7
    to 10 kB; the C++ node spends 17 to 18 allocations, 21 to 22 mutex
    acquisitions and about 60 microseconds of CPU per subscriber per
    block event and starts closing subscribers between 10,000 and 30,000 on
    this machine (`rust/psinode-http/NOTES.md`, "Baseline").
  - *std's bounded channel in place of a hand-written ring* was the plan
    for phase 2; phase 2 wrote the ring instead (next item: the condition
    for the channel, reading its implementation in this toolchain, could
    not be met: the toolchain is installed without the library's source).
- **Threads, phase 2 (T32, branch `rust-node-threads2`, 2026-12-03):
  queries run on service threads and query workers.** The whole account is
  `rust/psinode-http/NOTES.md`, "Phase 2 as built"; what you should check:
  - **New options, none of them in the C++ node** (each read from the
    command line and the config file, kept when the node rewrites the
    file, absent from `--help`, which stays the C++ text, and absent from
    the host configuration document, because x-admin stops a node on a key
    it does not know; `PSINODE_RS_HELP=1 psinode-rs --help` prints them):

    | option | default | what |
    |---|---|---|
    | `query-threads` | 2 | threads without sockets that run the queries a service thread does not run itself; 0: those run on the node thread |
    | `query-inline-budget` | 4000 (microseconds) | how long a query may run on the thread that holds its connection |
    | `query-queue-size` | 64 | queries one service thread may have waiting at one query thread; one more is a `503` |
    | `node-queue-size` | 1024 | requests one service thread may have with the node thread; one more is a `503` |
    | `connection-idle-buffer` | 0 (bytes) | read buffer a connection keeps while idle |
    | `connection-send-buffer` | 65536 | `SO_SNDBUF` of accepted connections (0: the system's) |
    | `connection-recv-buffer` | 16384 | `SO_RCVBUF` of accepted connections (0: the system's) |

  - **`service-threads` means more here.** In the C++ it is the number of
    threads that run actions posted by services (HTTP has four threads of
    its own, fixed). Here it is the number of threads that hold HTTP
    connections and run queries, and (since 2026-12-05) also the number of
    workers of the run queue. Default 1, as the option's. A value of 0 is
    taken as 1 (logged); the C++ node with 0 makes no thread and never runs
    a posted run. A value whose threads do not fit the store's 64 sessions
    (more than 55 with two query threads) is refused at start. The run
    queue has at most 2 workers whatever `service-threads` is (one thread
    produces blocks; `run_pool.rs`, `MAX_RUN_WORKERS`): Rust only for now,
    the C++ pool still has `service-threads` threads.
  - **Posted runs (2026-12-05, branch `claude/rust-spec-threads`).** The
    C++ pool thread runs a row's action and its continuation, and
    serializes the continuation's section with the node-local databases'
    mutex. Here a worker runs only the action of a speculative or verify
    row and the node thread runs every continuation, every `rpc` row and
    the timer: the node-local databases keep one writer and no lock was
    added. A row's time limit on a worker is the thread's budget
    (`budget.rs`), not a watchdog; the failure is the same text. What a
    worker cannot do (node-local writes, sockets that are not its own)
    needs a node-local service, which a speculative or verify run cannot
    reach; a run that tried would fail with a text naming the call, and
    is never run again on the node thread. `rust/node/psinode/NOTES.md`,
    "The run queue's workers".
  - **The inline budget's default is 4 ms, not the 2 ms of the brief.**
    A query that exceeds the budget is thrown away and run again on a
    worker. Measured on the dev chain with four service threads busy:
    on the loaded machine 3 to 4 % of `GET`s and 10 to 17 % of GraphQL
    queries ran longer than 2 ms and 0.4 % longer than 4 ms; on the
    quieter machine 0.2 % and 0.7 % longer than 2 ms. With eight threads
    most runs are over 2 ms on either. So 2 ms is right for a node with
    as many service threads as it has free performance cores and wrong
    otherwise; 4 ms repeats under 2 % of the work in every case measured
    but one. It is an option.
  - **A request header nobody else has: `Psibase-Query-Budget:
    <milliseconds>`.** A hint that the node enforces (at or under the
    inline budget: the query is cut off there and the timeout is the
    answer; above: straight to a query thread, cut off at min(hint,
    `http-timeout`)). The C++ node ignores it; both pass it to the service
    like any header. Nothing equivalent exists for queries over a
    WebSocket: that needs the services' message format to carry it.
  - **A query now has a time limit, which the C++ does not have:**
    `http-timeout` on a query thread (none if the option is unset). The
    answer is `500 transaction timed out`, what any failed `serve`
    answers with the text of `TimeoutException`. I did not invent a status
    for it (`503` or `504` would be defensible).
  - **`503` with `Retry-After: 1` is new**: when a queue between threads
    is full. The C++ node queues without a bound.
  - **A query that is cut off, or that turns out to need the node thread,
    is run again from the start elsewhere.** That is safe only because
    nothing of the first run is visible outside its thread
    (`psinode-native/tests/threads.rs`,
    `psinode-http/tests/threads.rs`). What a service can notice: its code
    ran twice for one request (console output and CPU; log records of the
    abandoned run are dropped). A service that counts calls in memory it
    does not own cannot exist (it has no such memory).
  - **Socket numbers of requests served by a service thread come from
    that thread's block** (`n << 20` upwards), not the lowest free number;
    their rows are visible to that thread only. `x-socklist` (a test
    service that scans the table) does not list them.
  - **Log records at a different time**: a service thread writes the
    records of a run after the run, not during it.
  - **A module is loaded once per process** and shared by the threads; a
    service thread never loads one (the request goes to a query thread).
  - **`unsafe` added**: `psinode-http/src/ring.rs` (the queue between two
    threads: four blocks, each with its argument; `tests/ring.rs`), and in
    a test only, `tests/alloc.rs` (a counting global allocator cannot be
    written without `unsafe impl GlobalAlloc`). `socket2` (already in the
    lock file as tokio's dependency) is a new direct dependency of
    `psinode-http`, for `SO_SNDBUF` / `SO_RCVBUF` without `unsafe`.
  - **Not a ring: service thread to node thread.** It is the node's
    existing job queue with a bound on what each thread may have there.
  - **The per-thread module cache of `psinode-vm` lost its mutex**
    (`RefCell`): it was taken once per instantiation by the one thread
    that owns the cache.
  - **Not done in this phase**, and why: WebSockets still live on the node
    thread (phase 4); a pushed transaction still runs whole on the node
    thread (phase 3); the allocation count per request is listed and held,
    not zero (the request path is the node thread's unchanged code, about
    450 allocations a request in the HTTP crate's test and about 1,000 on
    the dev chain; the engine and the storage engine take about 106
    mutexes a request, none of them ours); Linux's `SO_REUSEPORT` path was
    exercised on macOS only (it compiles and passes the tests there, where
    the kernel does not spread connections).

## Not verified anywhere yet

- x86-64 Linux was run once (2026-12-02, psiber.net, g++ 15.2 and clang 20):
  psitri's Rust tests at main 5b3c56cf (96 pass, the 64-byte cache-line
  layout read and written in both directions with the C++), the admission
  crate (recorded and live against the C++ built there: no difference), the
  message codec and fixtures, and the VM cases (float, SIMD, relaxed SIMD
  and arithmetic identical to arm64; only the native-stack depths above
  differ). Work after those commits has run on arm64 macOS only.
- A store written on one cache-line size is refused on the other with an
  "incompatible version" message (as in the C++); nothing converts one.
- That Rust rejects exactly the malformed peer frames the C++ rejects.
- Agreement of the VM layer with a running `psinode` (it is compared with a
  reference tool built from the same C++ sources and the same engine library).

## Status

| Task | State | Evidence |
|---|---|---|
| T00 fixtures | done | `rust/psinode-difftest/NOTES.md` |
| T01 protocol types, T02 hashing | done | blocks, rows and ids equal a C++ chain's |
| T05 peer message codec | done | 2,768 captured frames re-encode identically |
| T04 wasmtime engine, T07 admission | done | 444 cases agree with the C++ reference; admission agrees on about 290,000 inputs |
| T03 storage, T08 database layer | done | `rust/psinode-storage/NOTES.md` |
| T15 peer link | done | `rust/psinode-net/NOTES.md` |
| T09 native functions, T10 contexts, T11 block context, T12 auth and verify, T13 replay (milestone M0) | done | four C++ chains (383 blocks) replay to the C++ state: 291 signed state checksums, 8,200 rows, 173 transaction traces, 114 native-function cases equal; `rust/psinode-native/NOTES.md` |
| T14 fork database, T16 sync and follower-side consensus, T17 the node binary (**milestone M1: reached**) | done | `psinode-rs`, started with the C++ command line and config file, syncs from live C++ nodes and follows them. Last runs (2026-12-02, integrated binary): 380 block ids and 1,485 rows equal to a C++ producer after catch-up, two SIGTERM restarts and 130 s of following (lag 0 blocks); `psibase create-snapshot` of its directory byte-identical to the producer's; through CFT, BFT, a view change, CFT and an election with the same 55 commits in the same order as a C++ follower; the same reason and the same action as a C++ node for five kinds of corrupted block; a C++ node synced 328 blocks through it. **SIGKILL**: with psitri `e52df935` a killed node recovers its store on restart: 20 kills per run (5 mid-sync and 5 mid-follow, for `database-sync` none and for flush), two runs, every restart resumed from a head not behind the last it had reported and both nodes ended byte-identical to the C++ producer (362 block ids, 1,419 rows), their stores readable by the C++ `psitest`. `rust/psinode/NOTES.md`, `rust/psinode/PROGRESS.md` |
| T21 provers and keys | done as a library (`rust/psinode-prover`) | signatures cross-verified with the C++; key files and the secrets file read both ways; the node signs with `--key` values (T23: every block signature, state signature and consensus message of the live production runs was verified by C++ nodes) |
| T22 logging, configuration, command line | done as libraries (`rust/psinode-options`, `rust/psinode-config`) and used by the node | `--help` byte-identical; 301 command lines and config files taken or refused as by the C++ (160 host configurations equal, 120 of 122 messages equal), also through the node's binary; 83 config files rewritten byte-identically; log lines identical. Not done: the plan's acceptance through a Rust node's own x-admin (`test_config.py`, `test_shutdown.py`), which needs T19; file name patterns and rotation of the file logger |
| M1 limits | open | (a C++ node can connect *to* it since T20, and snapshots are transferred since T26;) no fork occurred in any live run; the gate was run at the brief's size (hundreds of blocks, minutes), not the plan's (2,000 blocks, 30 minutes); SIGKILL was tested as a process kill, not as a power loss, and only for `database-sync` none and flush; a full store was not tried; everything on arm64 macOS |
| Integration of the node with the configuration (branch `rust-node-integrate`) | done | one `rust/psinode`; every C++ option read, those without a subsystem named in the log; the run loop takes subsystems (`run::Subsystem`, `NodeHandle`) |
| T18 sockets, run queue, watchdog; T19 local services and the HTTP server | done and **merged into the node** (2026-12-02) | one `psinode-rs` syncs and serves: the node-local services are installed as the C++ installs them, requests execute on the node thread between blocks. `http_diff.py` with that binary: 446 of 449 answers equal to a C++ node's on a stopped state (the 3 others are one PSIO wording); **716 of 726 while both nodes follow a live producer** over 114 blocks, compared at equal `Psibase-Block` (the others: that wording, and `GET /peers`, below). The live gate with HTTP listening and local services installed: single 32, bad 34, cluster 17, through 7, kill 22 (20 SIGKILLs), all checks passed, objective state still byte-identical to the C++ nodes'. `rust/psinode/NOTES.md`, "The HTTP server in the node", "Results of the HTTP merge" |
| HTTP limits | open | (since T32 phase 2, row below: queries run on `service-threads` service threads and query workers, with a time limit;) before that: queries ran on the execution thread (`service-threads` was read and reported; a service that never returned from a query stopped the node); TLS, mounts and files, the log stream, UI events and usage metering are not wired (`push_boot` and the key endpoints are, since T23; the PKCS #11 ones answer as a node without a module); a configuration change through x-admin changes only the HTTP idle timeout (the config file is not rewritten, loggers and listeners are not reloaded); subjective state of the unified node was not compared with a C++ node's |
| **Next** (the owner's order) | | 1. Block production and voting (T23 to T25): done, rows below. 2. Incoming peers through x-peers (T20): done, next row. 3. Snapshots (T26) are merged. The two were merged on `rust-node-merge2` (row "Merge of T20 with T23 to T25"). Beside these: thread-capable storage handles so that queries leave the execution thread (`rust/psinode/NOTES.md`, "Threads") |
| T20 incoming peers, peers through x-peers | **done** (2026-12-02, branch `rust-node-peers`, merged on `rust-node-merge2`) | a peer connection is a WebSocket x-peers owns, handed to the node's peer manager (`socketEnableP2P`); `socketOpen` is ported (outgoing HTTP and WebSocket of a service; no TLS). Live, `sync_live.py --phase peers`: **102 checks, 0 failed**: C++ nodes started with `--peer <rust node>` dial it over a unix socket and over loopback TCP and are served the chain (block 573, 1,916 rows byte-identical); `GET /peers` on both ends as a C++ pair; `POST /connect` / `/disconnect`: 15 of 15 answers alike; the reconnect schedule equal to a C++ node's (30.0 s, 90.0 s); two Rust nodes and a C++ node dialling each other end with one connection per pair, as three C++ nodes do, (made, ended) equal, nothing after 45 s; a C++ node far behind that dials in is served a snapshot; 11 kinds of misbehaving `/p2p` client handled as by the C++ in 10, better in 1 (the C++ keeps a dead socket), socket set back at its baseline. The eight older phases with peers through the services: 6, 32, 34, 17, 22, 4, 64, 34 checks, all passed; the `http` phase is now **720 of 726** (the 6 are one PSSZ wording). Open: TLS; `x-proxy` not run; a Rust node that is behind answers a peer's close frame late (blocks are applied inside the read handler). `rust/psinode/NOTES.md`, "Peers through services (T20)" |
| T26 snapshots | merged (2026-12-02, `rust-node-snapshot` `6782456b2`) | snapshot files load as with the C++ tool and corrupted ones are refused with the same words; snapshots received from and served to C++ nodes; with the unified binary and the frozen reference: `snapshot` 64 of 64, `snapshot-cluster` 34 of 34 checks. Not there: making a snapshot file, signing a checkpoint (needs T23) |
| C++ reference | frozen | `/Users/dlarimer/psibase-cpp-reference` (a copy of the build tree of 2026-12-02 14:48); every script and note names it |
| T23 block production (**milestone M3: reached for a sole producer**) | done (branch `rust-node-produce`, 2026-12-02) | `psinode-rs -p a` boots a chain (`psibase boot` of the frozen reference against its `push_boot`), produces on the second, takes transactions over HTTP, signs blocks and state checkpoints. `sync_live.py --phase produce`, last run: 39 checks, 0 failed. A C++ node dialled before the boot followed from genesis: 141 blocks, none rejected, 110 of 110 signed state checksums verified, state and `create-snapshot` byte-identical (1,257 rows; 39,524,074 bytes); a second C++ node synced the whole chain from the Rust producer later; `psinode-replay` equal. The capture's `single` activity (171 steps, a producer key rotation, failing transactions, an endless loop) on the Rust producer and on a C++ producer of a second chain: the last answer of each of 163 pushing steps equal (five chain-specific values masked, each named). Two SIGKILLs mid-production per run (18 in all): recovered, no block lost, no second block at a height; SIGTERM 0.15 s. `--phase produce-dev`: the 70 dev packages and a block signing key, 13 checks, 0 failed, the same psibase command results as against a C++ producer |
| T24 CFT as a producer | done | `--phase produce-cft`: CFT sets [ra,ca,cb] -> [ra,rb,ca] -> [ra,rb,rc] (r: Rust, c: C++): 45 checks, 0 failed. Five leaders stopped per run: Rust -> C++ elected, C++ -> Rust elected, Rust -> Rust, C++ -> C++; every node committed the same blocks; state byte-identical on all six |
| T25 BFT as a producer, joint consensus (**milestone M4: reached in mixed clusters; the C++ consensus unit tests are not ported**) | done | `--phase produce-bft`: CFT -> BFT with 1, 2, 3 Rust producers of 4 -> CFT: 72 checks, 0 failed (four runs: 74, 76 and 72 checks, by how many leaders and victims a run had). Four to six view changes per run (Rust and C++ leaders stopped), SIGKILL of a Rust producer mid-round two or three times, five consensus changes; all 7 nodes on one block with byte-identical state; from the logs no Rust producer signed two blocks at one height in one term (last run: 88/83, 64/63, 38/34 prepares/commits). `tests/bft_producer.rs`: a producer and three scripted peers, the conflicting-block rule |
| Production limits | open | (the listener came with the merge, next row;) the plan's C++ tests (`test_psibase.py`, `test_txqueue.py`, `block_size_limit.py`, `test_usage.py`, `cross_engine.py`) and consensus unit tests / fuzzers not run or ported; serial pushes only (no load); no fork occurred live; PKCS #11 keys not used by the node; no deferral of uncompiled code; debug builds on arm64 macOS only. `rust/psinode/NOTES.md`, "Production", "Not verified" |
| Merge of T20 with T23 to T25: a Rust producer with peers through services | **done** (2026-12-02, branch `rust-node-merge2`, not pushed) | one owner of the database callbacks (`psinode-http` `Node::new` installs all seven; the node's two, `nextTransaction` and `socketP2P`, are given in the `HttpConfig`); producer messages go through one action queue to whichever link the peer is on. **Found and fixed**: a WebSocket of the Rust node read only between two writes, so two Rust nodes that wrote a large message to each other at once (two neighbouring producers forwarding the 11 MB boot block) stopped talking for good, silently; the first mesh runs still passed. Live with the final binary, C++ reference frozen: the 13 older phases all pass (`single` 32, `bad` 34, `cluster` 17, `through` 6, `kill` 22, `http` 4, `snapshot` 64, `snapshot-cluster` 34, `peers` 102, `produce` 39, `produce-dev` 13, `produce-cft` 49, `produce-bft` 75; two of them after a change of the *script*, which had relied on the Rust node's old connector retrying every second); new phases: `produce-peers` 52 of 52 (C++ nodes dial a Rust producer over a unix socket and TCP and follow from genesis, byte-identical; SIGTERM 0.13 s and SIGKILL with 4 incoming peers; a C++ node far behind gets a snapshot a Rust producer signed), `produce-cft-mesh` 64 of 64 and `produce-bft-mesh` 129 of 129 (no hub: every two producers direct neighbours, C++ dials Rust, Rust dials C++, Rust dials Rust; the same leader stops, view changes, SIGKILLs and set changes; all nodes byte-identical; no C++ node logged anything about a peer; a transaction pushed to a producer that is not the leader forwarded in all four pairings). **Not as the brief words it**: a transaction pushed to a node that is *not a producer* is not forwarded by a C++ node either (shown with two C++ nodes: "Transaction expired"); the Rust node does the same in all four pairings. Open: a restarted Rust producer computes every retained checkpoint's checksum again on the chain thread (as the C++ does, but 0.07 to 0.3 s each in a debug build); a peer that dialled over TCP does not dial again after its peer was killed (C++ and Rust alike: x-peers). `rust/psinode/NOTES.md`, "Production with peers through services" |
| T32 phase 2: queries on service threads and query workers | **done** (2026-12-03, branch `rust-node-threads2`, not pushed) | `service-threads` threads hold the HTTP connections and execute read requests against the published head without a lock of the node's own; `query-threads` workers take what exceeds the inline budget (4 ms; a client may say `Psibase-Query-Budget`), through single-producer rings; what writes node-local state, native endpoints, upgrades and pushed transactions go to the node thread as before. Per request the node-local write lock and publications went from 6 and 3 to 0. Live with 1, 4 and 16 service threads: `http` (720 of 726 answers equal at 1; at 4 and 16 the 2 more are `GET /config`, which reports the option), `peers` 102 to 105 checks, `produce` 39, `single` 37, `kill` 22, 0 failed; `compare.py` 180 of 180. Measured (the quieter of two series; the machine is shared): `GET` 3,784 a second with one service thread, 5,749 with two, 5,978 with four (C++, four HTTP threads: 4,972 to 5,364), GraphQL 1,505, 2,694 and 3,326 (C++: about 1,500); on the loaded machine 2,144 and 3,146 `GET`s with one and four threads (C++: 2,353 and 3,825). More than four threads do not help, and two give most of it, because every instance of a service costs an `mmap` and an `mprotect` under the process's address-space lock (the engine's cost, the same in the C++). An idle WebSocket holds 1.6 kB (was 110 kB; C++ 8.5 kB). Transfers per second did not change (phase 3). Not zero as asked: 452 to 996 allocations and about 106 mutex acquisitions per request, all in the engine, the storage engine and the unchanged execution path. `rust/psinode-http/NOTES.md`, "Phase 2 as built", "Phase 2: measured" |
