# psinode (Rust): the node, its configuration, and how both were checked (notes)

One document for the crate `rust/node/psinode` (the node, binary `psinode-rs`)
and for what it reads before it starts, `rust/node/psinode-options`. It replaces
the two `NOTES.md` that the branches `rust-node` (configuration, plan task
T22) and `rust-node-sync` (the node, plan tasks T14, T16, T17: milestone M1)
each had for a crate named `rust/node/psinode`, and adds what integrating them
did (branch `rust-node-integrate`): the binary runs with the real
configuration, recovers after SIGKILL, and, after the merge of
`rust-node-http`, **serves HTTP while it syncs** ("The HTTP server in the
node"; the server's own notes are `../psinode-http/NOTES.md`). Since
branch `rust-node-produce` it also **produces**: it boots a chain, produces
and signs blocks, and is a voting producer under CFT and BFT beside C++
producers ("Production", plan T23 to T25). Since branch `rust-node-peers`
(plan T20) **its peers are x-peers'**, as a C++ node's are: it takes C++
nodes that dial it, over unix sockets and TCP, and serves them ("Peers
through services (T20)", at the end). The two were merged on branch
`rust-node-merge2`: a Rust producer has incoming peers, and Rust and C++
producers are each other's direct neighbours ("Production with peers
through services (the merge of T20 and T23 to T25)", the last section).
The logger and config file notes are `../psinode-config/NOTES.md`,
the keys' `../psinode-prover/NOTES.md`, the storage layer's
`../psinode-storage/NOTES.md`, the execution layer's and the fork
database's `../psinode-native/NOTES.md`, the peer link's
`../psinode-net/NOTES.md`.

"Verified" means compared with the C++ `psinode` 0.29.0 of
`<home>/psibase-cpp-reference` (run in place, never written to),
live or through recordings of what it did. **That directory is a frozen
copy** of the build tree `<home>/psibase-cpp-reference`, taken
2026-12-02 14:48 (`REFERENCE.txt` in it; its `psinode` was built 12:18 that
day). Every result in this document dated before that was obtained against
the live tree as it was at the time of the run, which other sessions were
rebuilding (twice a rebuild changed a result: the notes say where); the
path is written as the frozen copy throughout because that is what to use
now. The frozen copy lacks `rust/release/cargo-psibase`,
`_deps/simdjson-src/include` and `native/external/psizam-wasmtime/cargo/
release/libpsizam_wasmtime_shim.a` (the two `cpp-reference/build.sh` of
`psizam::admission` and `psizam::engine` need the last two to rebuild their
C++ reference tools), `native/libraries/net/test/` (the C++ consensus
tests) and `share/psibase/services`; nothing the live gate, the HTTP
differential or the option check uses is missing. Where something rests only on
reading the C++ sources it says so. Everything ran on arm64 macOS, rustc
1.100.0, one machine, nodes on unix sockets. `PROGRESS.md` has the order in
which things were done and every run.

## The crates

All of these are members of one workspace, `rust/node` (a virtual manifest;
since 2026-12-03, gofractally/psibase#2389). `rust/` holds the SDK and the
tooling and names no node crate.

| Crate | What |
|---|---|
| `rust/node/psinode` | the node: `Node`, routing, blocknet, CFT, BFT, the run loop, settings, the log bridge, the status endpoint; binary `psinode-rs` |
| `rust/node/psinode-options` | the port of the part of `boost::program_options` psinode uses, the option table, listen specs, the host configuration JSON, config file rewriting, `psinode-config-tool`, the differential check and its record. A library; `psinode` re-exports its modules (`psinode::options`, `::program_options`, `::listen`, `::ip`, `::config`, `::startup`) |
| `rust/node/psinode-config` | the config file reader and editor, the logger filter and format languages, the logger configuration, a logging core |
| `rust/node/psinode-prover` | keys and provers |
| `rust/node/psinode-http` | the HTTP server (listeners, parser, `x-http::serve`, native endpoints, WebSocket upgrade), the installation of the node-local services; the node uses it as a library (`src/http.rs`); its test binary `psinode-http-serve` remains |
| `rust/node/psinode-native` | execution, `ForkDb`, sockets, the run queue, the watchdog |
| `rust/node/psinode-storage`, `rust/node/psinode-net`, `rust/node/psinode-difftest` | storage over psitri (git revision `e52df935`), the peer link, test tooling |
| `rust/node/psizam` | `psizam::admission` (whether a module may run; no dependency) and, behind the cargo feature `engine`, `psizam::engine` (the wasm engine on the pinned wasmtime fork). Until 2026-12-03 the crates `psinode-admission` and `psinode-vm` |

Why the option code is a crate of its own and not modules of `rust/node/psinode`
(the brief allowed either): the node needs the execution layer, so it is in
the node workspace; the HTTP server crate (`rust/node/psinode-http`) reads the
same command line and listen specs and the node depends on it, so the
option code has to be below both; and its 301-entry check then builds in seconds without
wasmtime. What changes for code written against the `rust-node` branch:
`psinode::run::prepare` is `psinode_options::startup::prepare` (also
`psinode::startup::prepare`), and a crate that the node will depend on must
name `psinode-options`, not `psinode`, in its `Cargo.toml`.

## What exists

| Where | What | Ports |
|---|---|---|
| `src/main.rs` | `psinode-rs`: options, loggers, settings, then the dump or the node | `main.cpp:2401-2830` |
| `src/settings.rs` | what the node does with its options; the list of options it reads and does not act on | `main.cpp:1588-1760` (the parts about options), `DbConfig` |
| `src/logging.rs` | the `log` crate's records as C++ log records, to the configured loggers | the use of `log.cpp` by the node |
| `src/run.rs` | the database (opened as the C++ opens it; recovered if it was not closed), the config file made from the template, the keys check, the loop: the peer link, signals, timers, the subsystems (`Subsystem`, `NodeHandle`) | `main.cpp:1588-1716`, `:1948-1960` |
| `src/http.rs` | the HTTP server as a part of the run loop: its executor, its turn after every event, the node-local services, the Rust node's status targets | `main.cpp:1716-1749`, `:2356-2393` |
| `src/peer_manager.rs` | the peer manager over the connections x-peers hands to the node (a WebSocket of the HTTP server, accepted on `/p2p` or opened by `socketOpen`): peer ids, `InitMessage`, one read at a time, writes with completions, disconnect | `peer_manager.hpp`, `main.cpp:2357-2360` |
| `src/status.rs` | the status report, the status endpoint of a node without HTTP (a `Subsystem`), the state dump | (new) |
| `src/node.rs` | `Node`: the one object the C++ composes from mixins; the receive path of `routing_base` (dispatch, signature verification, "an error disconnects the peer") | `node.hpp`, `routing_base.hpp:102-219`, `peer_manager.hpp` as seen from above |
| `src/shortest_path_routing.rs` | the whole class: neighbour, route, source and selected tables, feasibility, retraction, seqno requests and their cache, `RequestRoutes`, envelopes (to this node; forwarded, with `validate_message`), deferred delivery, the broadcast forms, `incrementSeqno` and its timer | `shortest_path_routing.hpp` |
| `src/producer.rs` | block production: `start_leader` and the block timer, the transaction loop, `push_boot`, `set_producer_id`, `for_each_key`, signing a message, the producer broadcast forms, the producer socket and `WasmProducerMessage`, the native endpoints `push_boot` and `keys`, the node's deadlines. "Production" | `blocknet.hpp:256-280`, `:603-702`, `:739-999`, `:1388-1399`; `message_serializer.hpp`; `shortest_path_routing.hpp:232-262`; `main.cpp:1949-1959`, `:2101-2254` |
| `src/blocknet.rs` | connection states *start* and *ready*: the hello exchange, receiving blocks, sending blocks, `update_last_received`, `switch_fork`, `reset_producers`, `on_fork_switch`, `do_gc`, `peer_has_block`, state checksum messages | `blocknet.hpp:382-533`, `:1007-1191` |
| `src/create_snapshot.rs`, `src/bin/psinode-rs-create-snapshot.rs`, `tests/create_snapshot.rs` | a snapshot file from a database: the C++ program's file byte for byte, but for the rows of database 1 (the bytes of the file store's replicated chunks), which the C++ program does not write yet; `-s` (a private key in a file) is refused. `SNAPSHOT-AND-BLOCKLOG.md` | `programs/snapshot/create-snapshot.cpp` |
| `src/truncate_block_log.rs`, `src/bin/psinode-rs-truncate-block-log.rs` | removes old blocks from the block log of a stopped node, leaving what a start from a snapshot leaves | none (the C++ truncates only by starting from a snapshot) |
| `src/storage_full.rs`, `tests/storage_full.rs` | the node stops when its store is full | `main.cpp` `storage_full_stop`, `onStorageFull` |
| `src/verify_store.rs`, `src/bin/psinode-rs-verify-store.rs` | the engine's full verification of a stopped node's store, then every row read once | none in psibase (`psitri-tool --verify`) |
| `src/snapshot.rs`, `src/load_snapshot.rs`, `src/bin/psinode-rs-load-snapshot.rs`, `../psinode-native/src/fork_db_snapshot.rs`, `tests/snapshot.rs` | snapshots: the fast-forward and snapshot connection states, `light_verify`, a snapshot file into a database, the tool (`psibase load-snapshot`'s native equivalent). "Snapshots (plan T26)" | `blocknet.hpp` (the four snapshot states), `programs/snapshot/load-snapshot.cpp`, `LightValidator.hpp` |
| `src/cft.rs` | the whole of CFT: `set_producers`, `update_term`, `on_accept_block_header`, `on_accept_block`, the election timer and the adaptive timeout, `request_vote`, votes, `match_index`, the follower's confirm, the three message handlers | `cft.hpp`, `random_timer.hpp`, `auto_timeout.hpp` |
| `src/bft.rs` | the whole of BFT: `set_producers`, the leader rule, irreversibility proofs, prepare / commit bookkeeping and signing, `is_forbidden_fork`, views and this node's view change, becoming and ceasing to be leader, the timers, `set_root`, `makeBlockData`, `post_send_block`, the four message handlers | `bft.hpp` |
| `../psinode-native/src/fork_db.rs` (production) | `start_block`, `abort_block`, `finish_block`, `push_transaction`, `fits_in_block`, `next_transaction`, `sign`, the pending block in `async_switch_fork`, `on_state_checksum` signing as `me`; `block_context.rs`: `call_next_transaction`, `verify_proofs` | `ForkDb.hpp:1051-1099`, `:1733-1747`, `:1774-1840`, `:1968-2110`; `BlockContext.cpp:323-401`, `:898-945` |
| `tests/bft_producer.rs` | a BFT producer driven by scripted peers: what it signs | plan T25 acceptance |
| `../psinode-native/src/fork_db.rs` | `ForkDb`: blocks and header states by id, head, irreversible block, fork choice, `insert`, `erase`, `set_subtree`, `blacklist_subtree`, `async_switch_fork`, `trySetHead`, `execute_fork`, `execute_block`, `commit` with the commit callback, `gc`, `get_common_ancestor`, `is_ancestor`, `in_best_chain`, block data rows, `getProducers`, the three `verify` overloads, `on_state_checksum`, `on_state_signature`, `should_make_snapshot`, `verify_state_checksum`, reload of `[irreversible, head]` from the store | `ForkDb.hpp:824-1305`, `:1502-1731`, `:1749-1967`, `:2163-2374` |
| `../psinode-options/src/program_options.rs` | the command line reader, the variables map, the help formatter, the error texts | `boost::program_options` (`cmdline.cpp`, `options_description.cpp`, `value_semantic.cpp`, `variables_map.cpp`) |
| `../psinode-options/src/options.rs` | the options of psinode with their defaults and checks; `byte_size`, `Timeout`, `MountArg`; `parse` (C++ `parse_args` and the code around it); the options of `psinode-rs` only; `AdminOptions` (x-admin's reading of `host`, `peer`, `p2p`) | `main.cpp:54-300`, `:2401-2700`; `packages/local/XAdmin/src/XAdmin.cpp:230-310`, `:636-700` |
| `../psinode-options/src/listen.rs`, `ip.rs` | `ListenSpec`: `--listen` values, their config file text, their JSON; `usage-trusted-proxy` prefixes | `libraries/psibase_http/http.cpp:260-423`; `common/src/SocketInfo.cpp:123-460` |
| `../psinode-options/src/config.rs` | `PsinodeConfig`, the configuration document, `to_config`, rewriting the config file for a new host configuration and for new keys | `main.cpp:1308-1540`, `:2013-2028`, `:2222-2240` |
| `../psinode-options/src/startup.rs` | `prepare` (engine, the document), the effective configuration as JSON | `main.cpp:1588` up to the database |
| `../psinode-options/src/bin/config_tool.rs` | `psinode-config-tool`, for the check | (new) |
| `tests/cli.rs` | the binary against the C++ record: help bytes, the 301-entry corpus, a start on the stock config | plan T22 acceptance |
| `tests/replay_capture.rs` | recordings of C++ peer traffic fed to the node (needs a capture) | plan T14 / T16 acceptance |
| `tests/routing.rs`, unit tests in `shortest_path_routing.rs` | `test_shortest_path_routing.cpp`, ported | plan T16 acceptance |
| `../psinode-native/tests/fork_db.rs` | fork choice, commit, pruning | plan T14 acceptance |
| `../psinode-options/tests/cpp_corpus.rs`, `cpp_help.rs` | the corpus and the help through the library | plan T22 acceptance |
| `live/sync_live.py` | the M1 gate against live C++ nodes, and SIGKILL recovery; the peers phase `peers`; the production phases `produce`, `produce-dev`, `produce-cft`, `produce-bft`; the phases of a producer with peers through services `produce-peers`, `produce-cft-mesh`, `produce-bft-mesh` | plan T17, T20, T23, T24, T25 acceptance |
| `../psinode-options/capture/config_check.py`, `config_corpus.py`, `../psinode-options/fixtures/` | the differential check of the options against a running C++ node, its corpus, what one run recorded | plan T22 acceptance |
| `../psinode-difftest/src/bin/ws_relay.rs` (extended) | mutate mode: `--corrupt KIND@N` | plan T17 acceptance 6 |

## How to run

`external/psio` must exist (see `../psinode-difftest/NOTES.md`). Every
command under a time limit.

```sh
# ---- offline, from rust/node (the node workspace; every command below
# that names no directory runs there) ----
# the crates without the engine: about a minute after the first build
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-options -p psinode-config \
    -p psinode-prover -p psinode-net -p psinode-storage -p psinode-difftest -p psizam
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets \
    -p psinode-options -p psinode-config -p psinode-storage -- -D warnings
# the crates on the engine (-p psizam alone builds admission only: the
# engine's tests need the feature)
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode -p psinode-native -p psinode-replay -p psizam --features psizam/engine
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-http
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode -- -D warnings
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode-http -- -D warnings
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode-native -- -D warnings

# With a full capture of the C++ nodes' peer traffic (about 4 minutes; the
# capture is made as ../psinode-difftest/NOTES.md says). The second variable
# keeps compiled services between runs.
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
PSINODE_RS_TEST_ARTIFACTS=/tmp/psinode-rs-integ-build/artifacts \
  perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode --test replay_capture -- --nocapture --test-threads 1

# ---- the binary and the relay ----
cargo build --offline -p psinode
cargo build --offline -p psinode-difftest --bins

# ---- live, against C++ nodes booted from an existing build. From the
# repository root; each phase is one chain in a new /tmp/psinode-rs-integ-*
# directory. state-dump.wasm is built as ../psinode-difftest/NOTES.md says
# (I used the copy another worktree of this commit had built). ----
SD=<...>/psinode-difftest/state-dump/target/wasm32-wasip1/release/state-dump.wasm
B=$PSINODE_CPP_BUILD        # the C++ build directory; no script has a default for it
L="python3 rust/node/psinode/live/sync_live.py --build $B --state-dump $SD --time-limit 1450"
perl -e 'alarm 1500; exec @ARGV' $L --phase single  --no-through
perl -e 'alarm 1500; exec @ARGV' $L --phase bad
perl -e 'alarm 1500; exec @ARGV' $L --phase cluster
perl -e 'alarm 1500; exec @ARGV' $L --phase through --through-blocks 120 --rs-trace
perl -e 'alarm 1500; exec @ARGV' $L --phase kill    --before-seconds 90 --seed 20261202
perl -e 'alarm 1300; exec @ARGV' $L --phase http    --time-limit 1200
# Production (T23 to T25): the Rust node boots and produces; C++ nodes
# follow it; Rust and C++ producers in one CFT / BFT set. produce needs
# psinode-replay beside psinode-rs (`cargo build --offline -p psinode-replay`).
perl -e 'alarm 1500; exec @ARGV' $L --phase produce --follow-seconds 60
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-dev
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-cft
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-bft
# The scripted-peer test of a BFT producer (offline, a second):
(cd rust/node && cargo test --offline -p psinode --test bft_producer)
perl -e 'alarm 1500; exec @ARGV' $L --phase peers          # T20: about 16 minutes, 20 nodes
# The merge of the two (`rust-node-merge2`): a Rust producer with incoming
# peers, non-producing nodes that push, a snapshot from a Rust producer;
# the mixed clusters as a full mesh without the C++ hub.
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-peers
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-cft-mesh
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-bft-mesh
# The Rust nodes of these phases serve HTTP with the node-local services
# of $B (the script sets PSINODE_RS_PREFIX=$B for them).

# ---- the HTTP differential with the node's binary as the Rust side: a
# capture whose C++ follower stays up, then 449 requests to both (about 9
# minutes; ../psinode-http/NOTES.md has the script's own description) ----
S=$(mktemp -d /tmp/psinode-rs-integ-XXXXXX)
PSINODE_HTTP_RS=$PWD/rust/node/target/debug/psinode-rs \
perl -e 'alarm 1750; exec @ARGV' python3 rust/node/psinode-difftest/capture/capture_chain.py \
    --build $B --out $S/cap/out --work $S/cap/work --keep --scenario single --time-limit 1650 \
    --follow-seconds 5 --transfers 4 --no-conformance --loop-service \
    --follower-hook rust/node/psinode-http/live/http_diff.py \
    --tools rust/node/target/debug --state-dump $SD
# -> $S/cap/out/single/http-diff.txt

# ---- the differential check of the options against the C++ binary (about
# 20 minutes: it starts the C++ node some 400 times). From rust/node. ----
cargo build --offline -p psinode-options -p psinode-prover        # psinode-config-tool
cargo build --offline -p psinode                                   # psinode-rs
perl -e 'alarm 1700; exec @ARGV' python3 psinode-options/capture/config_check.py \
    --build $B --out /tmp/psinode-rs-integ-cfgout --time-limit 1680
# One entry, with everything it did:
python3 psinode-options/capture/config_check.py --build $B --out /tmp/x --only 'syntax: escapes' --verbose
```

The live script kills every child by PID however it ends, lists any process
whose command line still names its scratch directory (and fails if there is
one), and on success deletes the node databases and keeps `out/` (logs,
`report.json`). `--keep` keeps everything.

## CI

`ctest -L rust-node`, from the CMake build directory, runs the Rust node's
tests against the C++ build of the same commit (the entries are at the end
of `rust/CMakeLists.txt`; tracking issue gofractally/psibase#2389). Nothing
in it reads a build from a fixed path.

**The variables.**

| Variable | What it names | Who makes it |
|---|---|---|
| `PSINODE_REQUIRE=1` | strict mode: a test that would print SKIPPED and pass because an input is missing panics instead, naming the input and its variable. Unset: as before. | set by the ctest entries |
| `PSINODE_NO_CPP_PROGRAMS=1` | the build holds no program written in C++ (CMake: `PSIBASE_BUILD_CPP_NODE` is OFF). The parts of `psinode-native/tests/cpp_database.rs` and `psinode/tests/create_snapshot.rs` that run the C++ `psitest` are not run, under `PSINODE_REQUIRE=1` too; each writes one line `NOT RUN in <test>: ...` to standard error, which is seen also when the test passes. | set by the ctest entries of a build without that option |
| `PSINODE_CPP_BUILD` | the C++ build directory: `psinode`, `psitest`, `*.wasm`, `share/psibase/packages`, `test-packages/`, `rust/release/psibase`. The one name for it: `PSINODE_HTTP_PREFIX` defaults to it, the scripts' `--build` defaults to it, `cpp-reference/build.sh` reads `CMakeCache.txt`, simdjson and the shim library from it. No script or test has another default; without it a script says what to pass and exits non-zero. | `${CMAKE_BINARY_DIR}` |
| `PSINODE_DIFFTEST_CORPUS` | the full capture of `capture_chain.py`, scenarios `single` and `cluster` | `rust_node_ci.py corpus` |
| `PSINODE_STORAGE_CPP_CAPTURE` | a `single` capture that kept its two C++ node directories, with every database dumped by the build's tester (`--tester`: `state-dump.wasm` under `PSIBASE_TESTER_EXECUTABLE`) | `rust_node_ci.py kept` |
| `PSINODE_REPLAY_CAPTURE` | `out/single` of the same capture (its `traces.jsonl` and dumps) | the same |
| `PSINODE_LOG_CAPTURE` | the output of `psinode-config/capture/log_capture.py` | `rust_node_ci.py logs` |
| `PSINODE_STATE_DUMP_WASM` | `state-dump.wasm` | `cargo build`, entry `rust-node-build-state-dump` |
| `PSINODE_VM_MODULES` | directories whose `*.wasm` are service modules (not recursive) | `${CMAKE_BINARY_DIR}` |
| `PSINODE_ADMISSION_MODULES` | the same for admission, which walks recursively: copies of the build's top-level `*.wasm` | `rust_node_ci.py modules` |
| `PSINODE_ADMISSION_REFERENCE`, `PSINODE_VM_REFERENCE` | the C++ reference tools, for the ignored `live_*` tests | `cpp-reference/build.sh` with `OUT=` |
| `PSINODE_PROVER_SOFTHSM_MODULE` | SoftHSM's library. Optional also in strict mode: set, and the feature `pkcs11` built, only when CMake found SoftHSM. | `find_library` |

**The entries.** Fixtures first; ctest runs them when a test that needs them
is selected, and `rust-node-fixtures-clean` afterwards.

| Entry | What it runs |
|---|---|
| `rust-node-build-node`, `rust-node-build-difftest-tools` | `psinode-rs`, `psinode-rs-load-snapshot`, `psinode-rs-create-snapshot`, `psinode-rs-truncate-block-log`, `psinode-rs-verify-store`, `psinode-replay`, `psitest-rs`, `p2p-tap`, `ws-relay`, `snapshot-file`, `p2p-dump`, release, in `<build>/rust/rust-node-target` |
| `rust-node-build-state-dump` | `state-dump.wasm` |
| `rust-node-capture-corpus`, `-kept`, `-logs`, `-modules` | `ci/rust_node_ci.py <step>`: the generated inputs, under `<build>/rust-node-fixtures` (about 2 GB, about 20 minutes) |
| `rust-node-build-admission-reference`, `rust-node-build-vm-reference` | `psizam/cpp-reference/admission/build.sh` and `psizam/cpp-reference/engine/build.sh` (clang; the pinned checkouts in `external/` that the configure step made) |
| `rust-node-fixtures-clean` | removes `<build>/rust-node-fixtures`: every directory a step made, by name, then the directory. A run leaves no generated input behind. |
| `rust-node-crates` | `cargo test --workspace` of the node workspace (`rust/node`): every node crate. (Until 2026-12-03 there were two entries, `rust-node-crates` and `rust-node-vm-crates`, one per workspace.) |
| `rust-node-psizam-no-dependencies` | `cargo test -p psizam --test no_dependencies`: psizam without features has no dependency, and no file of `src/admission` names a crate but the standard library's |
| `rust-node-cpp-verify-k1` | the ignored test `the_verify_k1_that_is_named_is_admitted_and_answers` of `psinode-native` (`--test claim_gas_checkers`), with `CLAIM_GAS_VERIFY_K1` naming the build's own `VerifyK1.wasm` (the C++ verify-k1 of the wasm project): the node admits it as a claim's code, an accepted check answers 01, every refusal is the stored Rust build's. Nothing is pinned for it. The default build does not make that file where it packs the Rust form of verify-k1 (`cmake/ServiceForms.cmake`): the entry then requires the fixture `wasm-tests`, whose target makes it. It fails where the file is not there. |
| `rust-node-admission-live`, `rust-node-vm-live` | the ignored `live_*` tests of `psizam` against the reference tools (`--test admission_differential`; `--features engine --test engine_differential`) |
| `rust-node-psitest-compare` | `psitest/compare.py`; reports in `<build>/rust-node-psitest-compare` |
| `rust-node-live-<phase>` | `live/sync_live.py`, phases `single`, `produce`, `produce-cft`, `produce-bft`, `snapshot`, `run-pool`, `call-limits`, `service-count`, `snapshot-make`, `storage-full`, one at a time; databases in a `/tmp` directory removed at the end; reports in `<build>/rust-node-live/<phase>`, removed when the phase passes (about 260 MB of state dumps for `single`), kept when it fails |
| `rust-node-live-p2p` | `psinode-net/live/p2p_live.py`: the ignored tests of `psinode-net/tests/live.rs` |
| `rust-node-ui-events`, `rust-node-ui-events-<case>` | `rust_node_ci.py node-test`: `programs/psinode/tests/test_ui_events.py` with `psinode-rs` as the node. The first entry is the cases the node passes, with `test_block_without_room` (a transaction the block has no room for the events of is deferred, gofractally/psibase#2423). The two others are one case each that the node is known to fail (`test_first_subscriber_reads_again_once`, `test_slowest_is_shed`): `WILL_FAIL`, with what each needs beside the entry in `rust/CMakeLists.txt`. |

**Without `-DPSIBASE_BUILD_CPP_NODE=ON`** (the default: the build holds no
program written in C++) these entries are not registered:
`rust-node-build-cpp-tester`; `rust-node-build-admission-reference` and
`rust-node-admission-live`; `rust-node-build-vm-reference` and
`rust-node-vm-live`; `rust-node-psitest-compare` (its `-selftest` stays);
and the eleven `rust-node-live-<phase>` of `sync_live.py`, every one of
which starts the node program written in C++. Every other entry stays and
needs no C++ program. `rust-node-crates` then runs with
`PSINODE_NO_CPP_PROGRAMS=1` (the table above).

Cargo runs with `--locked`, release profile, and one target directory below
the build directory (`<build>/rust/rust-node-target`), so the source tree
stays as it was.

**By hand**, the same commands (from the repository root; `B` is any C++
build directory of this commit):

```sh
B=<the C++ build directory>; F=$B/rust-node-fixtures; T=$B/rust/rust-node-target
CI="python3 rust/node/psinode/ci/rust_node_ci.py"
# the tools and the generated inputs
cargo build -r --locked --manifest-path rust/node/Cargo.toml --target-dir $T -p psinode -p psinode-replay -p psitest
cargo build -r --locked --manifest-path rust/node/Cargo.toml --target-dir $T -p psinode-difftest --bins
cargo build --release --locked --manifest-path rust/node/psinode-difftest/state-dump/Cargo.toml \
    --target wasm32-wasip1 --target-dir $F/state-dump-target
W=$F/state-dump-target/wasm32-wasip1/release/state-dump.wasm
X=$T/release/psitest-rs    # the build's tester (CMake: PSIBASE_TESTER_EXECUTABLE)
for step in corpus kept; do $CI $step --build $B --fixtures $F --tools $T/release --state-dump $W --tester $X; done
for step in logs modules; do $CI $step --build $B --fixtures $F; done
# the tests, strict
export PSINODE_REQUIRE=1 PSINODE_CPP_BUILD=$B PSINODE_DIFFTEST_CORPUS=$F/corpus \
    PSINODE_STORAGE_CPP_CAPTURE=$F/kept PSINODE_REPLAY_CAPTURE=$F/kept/out/single \
    PSINODE_LOG_CAPTURE=$F/logs PSINODE_STATE_DUMP_WASM=$W PSINODE_VM_MODULES=$B \
    PSINODE_ADMISSION_MODULES=$F/modules
cargo test -r --locked --manifest-path rust/node/Cargo.toml --target-dir $T --workspace
# one live phase
$CI live --build $B --fixtures $F --tools $T/release --state-dump $W --tester $X \
    --psinode-rs $T/release/psinode-rs --phase single --out $B/rust-node-live/single --time-limit 1450
# and remove the generated inputs
$CI clean --fixtures $F
```

Not required in strict mode, and why: the SoftHSM test (optional
equipment); the tests marked `#[ignore]` (each needs a live C++ node or a
reference tool, and is run by its own entry above: `live_*` of
`psizam/tests/admission_differential.rs`, `live_reference` of
`psizam/tests/engine_differential.rs`, the three tests of
`psinode-net/tests/live.rs`). `recorded_services` (`psizam::engine`) and
`recorded_machine_modules` (`psizam::admission`) compare a module only when
the recorded files hold a result for exactly its bytes; for the modules of a
new build they hold none, so in CI it is the `live_*` entries that compare
the build's own modules with the C++.

## The binary

```
psinode-rs <database> [options]
```

**It takes the command line and the config file of the C++ `psinode`.**
Every option is read as the C++ reads it (the next section); the node acts
on those it has a subsystem for, and names every other one that was given
in its log, at `warning`, once, when it starts:

```
[2026-12-02T12:30:35.268Z] [warning]: not implemented in psinode-rs yet: mount
```

Nothing is ignored silently, and nothing the C++ takes is refused. An
option that only has its default is not reported.

### The options, and what `psinode-rs` does with each

| Option | `psinode-rs` |
|---|---|
| `<database>` | the database directory, created if missing. The store is `<database>/state`, the config file `<database>/config`; if there is no config file it is made as a copy of `<prefix>/share/psibase/config.in` when the node starts, as in the C++ |
| `database-sync` | `none`, `flush`, `full` with the C++ meaning: "Crash recovery and durability" below |
| `database-cache-policy` | `disabled` or an error, as in the C++ |
| `database-max-size`, `database-min-free-space` | given to the store with the C++ value forms (`1 GiB`, `500MB`, ...). A node whose store is full stops as the C++ node does (`src/storage_full.rs`, `SNAPSHOT-AND-BLOCKLOG.md`): the same two critical lines, status 1 |
| `database-cache-size` | refused with the C++ text (a removed control) |
| `logger.<name>.*` (config file) | the node's log: `psinode-config`'s loggers (console, file, local socket, pipe; filters; formats). What those do not do that the C++ sinks do (file name patterns, rotation) is in `../psinode-config/NOTES.md` |
| `-l`, `--listen` | TCP endpoints and unix socket paths: the HTTP server listens there, as in the C++ ("The HTTP server in the node"). TLS endpoints (`https://`) too, with `tls-cert` and `tls-key` ("TLS" below). In a node without the local services (no `share/psibase/packages` in the installation) there is no HTTP server: TCP endpoints are reported and a unix socket serves the Rust node's status report only |
| `--host` / `-o`, `host =` | the virtual hosts the HTTP server answers for (x-admin reads them from the configuration document, as in the C++). Reported in a node without the local services |
| `http-timeout` | the idle timeout of HTTP connections |
| `database-template` | the template of node-local services a new database is initialized from (default `XDefault`). Reported, if given and not empty, in a node without the local services |
| `service-threads` | the number of threads that hold HTTP connections and run queries (`http-N`), and, up to 2, the number of workers of the run queue (`run-N`: they execute posted speculative and verify runs; the run queue has `min(service-threads, 2)` workers, where the C++ `WasmThreadPool` has `service-threads`; "Threads", "The run queue's workers"). Default 1, as in the C++. **0 is taken as 1**, and the node says so when it starts ("service-threads = 0: one run thread is used"): the C++ node with 0 makes no thread for the run queue and never runs a posted run, so no pushed transaction is ever tried there. Too many is refused at start, not cut down: every HTTP thread, every run thread and every query thread holds a session of the store, which has 64 (4 are kept for the node), so `1 + service-threads + min(service-threads, 2) + query-threads` may be at most 60 (55 service threads with the default two query threads; 56 is refused); the message gives the arithmetic |
| `--peer URL`, `--peer=URL`; `peer = URL` in the file | the peers the node stays connected to. These are service options, as in the C++: they are in the configuration document, x-admin gives them to x-peers, and x-peers dials them through `socketOpen` and dials again on its own schedule ("Peers through services (T20)"). A unix socket path, `host:port`, `http://host:port` (C++ `XPeers::connect`: a TCP peer is reached at `x-peers.<host>`, so the host must be a name whose subdomains resolve); `https` fails to connect (no outgoing TLS). In a node without the local services the same options feed `psinode-net`'s connector (`psinode_net::PeerUrl`) |
| `--vm-engine`, `PSIBASE_VM_ENGINE` | `wasmtime` or an error, as in a C++ build with that one engine |
| `-h`, `--help`; `-V`, `--version` | the C++ text, on standard error, exit status 1 |
| `-k`, `--key` | read by `psinode-prover` (a `ClaimKey` JSON object or a WIF string; a bad one is the C++ error). Each key is checked when the node starts: it must prove its own claim (`run::check_keys`: the prover signs, the native verifier of `psinode-prover` checks). The node signs with them: blocks, state checkpoints, consensus messages ("Production"). `POST /native/admin/keys` adds one and rewrites the `key` lines of the config file. Block and state signatures of *other* nodes are verified by the chain's verify services, as in the C++ (a consensus rule), not by `psinode-prover` |
| `-p`, `--producer` | the producer name (a text that is not an account name is no producer, silently, as in the C++). With it the node boots a chain (`push_boot`), produces when it is the leader, and votes under CFT and BFT ("Production") |
| `proof-timeout-ms` | how long the proof of a transaction taken from the queue may run (`ForkDb::set_proof_watchdog_limit`) |
| `--p2p`, `p2p = on` | x-peers' option, in the configuration document as in the C++: with it any node may connect on `/p2p`, without it only a named peer user (a peer that is refused gets `401`). **Reported** when on in a node without the local services (nobody listens there) |
| `tls-cert`, `tls-key` | the certificate chain and the key of the TLS listeners, PEM, loaded when the node starts whether or not a TLS endpoint is listed (as the C++ loads them): a file that cannot be read or used, or a key that is not the certificate's, is an error (`use_certificate_chain_file: ...`, `use_private_key_file: ...`) and the node does not start. A TLS endpoint without `tls-cert` is an error too (the C++ node listens and fails every handshake). **Reported** in a node without the local services |
| `ui-events`, `max-websockets`, `socket-lag-budget` | UI events (`psinode_native::ui_events`, made in `run.rs`): `ui-events` (default on) makes the hub that delivers the events of each block to the WebSockets subscribed through `x-events`; off, nobody can subscribe (`socketSubscribe` answers `-ENOSYS`, as in the C++). `max-websockets`: the most sockets subscribed at once; one more only answers queries and is closed with `1013 "too many subscribers"`. `socket-lag-budget` (ms): how late the dispatch thread may come to a block before it closes the hundredth of the subscribers with the most waiting (`1008 "too slow"`). The C++ chain thread also waits for its dispatch thread up to this budget; this node's never waits (`../psinode-native/NOTES.md`, "Events"). History events are indexed with or without `ui-events`. **Reported** in a node without the local services |
| `usage-metering`, `usage-trusted-proxy`, `usage-max-records`, `usage-retention-base`, `usage-retention-per-unit`, `usage-retention-max`, `usage-window`, `usage-flush-interval` | the usage meter (`psinode_native::usage_meter`, made in `run.rs`): who used how much of this node. Acted on with or without an HTTP server. See "Usage metering" |
| `mount` | the host files the node-local services may read with `readFile` (`src/mounts.rs`, `psinode_native::mount`): the config file's `mount = $PSIBASE_DATADIR/packages` is what x-admin serves the packages from. A mount that cannot be made (no such host path, a mount path that is not rooted) is an error and the node does not start, as in the C++. What is read and what is refused, and where this node is stricter than the C++: `MOUNTS.md`. **Reported** in a node without the local services (nothing there can read a file, and the mounts are not made) |
| `passphrase-file`, `pkcs11-module`, `tls-trustfile`, `transaction-traces`, `--debug-services` / `PSIBASE_DEBUG_SERVICES` | **reported** (`passphrase-file` only when not empty). Their values are still checked as the C++ checks them: a bad one is the C++ error and the node does not start |
| any other `--option`, positional argument or config file key | a service option. x-admin stops the C++ node on one it does not know ("Unknown option: ..."), and so does `psinode-rs`, with the same line at `error` and exit status 1 |

So **accepted and not implemented**, complete list for a node with its
local services: `passphrase-file`, `tls-trustfile` (outgoing
TLS), `pkcs11-module` (the node signs with software keys
only), `transaction-traces`, `debug-services`. (A node without
the local services adds TCP `listen`, `tls-cert`, `tls-key`, `host`,
`mount`, `http-timeout`, `database-template`, and the service option `p2p`.) The rule is in `src/settings.rs`
(`IMPLEMENTED` lists what is acted on; everything else that is given is
reported), so an option cannot be forgotten: it is reported until someone
adds it to that list.

Also not done, though no option asks for it: the secrets file
(`<database>/secrets`); what the C++ does when a service *changes* the host
configuration (rewriting the config file, the loggers and the listeners:
`psinode-options` has the rewriting, `on_host_config` is not wired; only
the HTTP idle timeout follows such a change); the restart logic
(`main.cpp:2760-2810`): `POST /shutdown` on x-admin stops the node, a
restart request stops it too. (The environment rows and the host
configuration row are written when the node has its local services.)

### Options of `psinode-rs` only

Not in `--help` (so that it stays the C++ text, byte for byte; they are
printed after it for `PSINODE_RS_HELP=1`), not in the config file, and found
only by their **whole** name: they take no part in the prefix matching of
the C++ options, so `--s` is still ambiguous between exactly
`--service-threads` and `--socket-lag-budget`, and `--stat` is still an
unknown option that goes to the services. The C++ `psinode` would keep each
of these names as a service option, where x-admin refuses it and the node
does not come up; so no command line that a C++ node runs with changes its
meaning.

| Option | Meaning |
|---|---|
| `--status-interval <seconds>` | a status line on stdout when it changed, at most this often. Default 0: none (a C++ node prints nothing on stdout) |
| `--dump-state <file>`, `--dump-dbs <n,n,...>` | writes the databases (default `0,2`: `service`, `native`) at the stored head and exits |
| `--artifacts <dir>` | compiled services; default `<database>/native-aot-rs`; `none`: not kept. (The C++ keeps them under a root of the database, and reads `PSIBASE_NATIVE_AOT_CACHE`) |
| `--reconnect-seconds <n>` | base and step of the reconnect delay (default 30, as `x-peers`) |
| `--stop-at-block <n>` | for tests: stop cleanly when the head reaches the block |
| `--delta-sync-from <address>`, `--trusted-head <block id>` | before the node starts, its database is brought to the block before the trusted one by state deltas from the node at the address (`host:port` of its HTTP listener or the path of its unix socket; that node must allow this one its admin targets). `src/delta_join.rs`; `doc/consensus/state-deltas.md`, section 12, "In the node" |
| `--trusted-genesis <block id>` | with `--delta-sync-from`: the id of the chain's first block; an empty database takes only a delta set the producers attested, proven from that block (`doc/consensus/delta-set-attestation.md`, section 10) |
| `--delta-sync-threshold <blocks>` | a database that has a state takes deltas only if it is more than this many blocks behind (default 256); otherwise it catches up by blocks |
| `--delta-sync-host <name>` | x-admin's host name on that node (default `x-admin.<address>`, or `x-admin.psibase.localhost` for a unix socket) |

And four environment variables: `PSINODE_RS_PREFIX` names the installation
(the directory that has `share/psibase`) when the binary is not in one, as
in a build directory; `PSINODE_RS_PRINT_CONFIG=1` prints the
effective configuration as one JSON object (`database`, `hostVersion`,
`config`: the document, `options`: every option by name with the value the
node runs with; never a private key or the passphrase) and exits 0 without
opening anything, which is what the differential check compares;
`PSINODE_RS_HELP=1`; `PSINODE_RS_TRACE=1` lets `trace` records (the link's
write timing) through as `debug`.

Gone with the integration: `--log-level` (the log is the config file's
loggers), the refusal of a non-empty `--producer` and of TCP `--listen`
(now read and reported), "unknown option is exit status 2" (now the C++
rules), plain byte counts only for the database sizes.

### Status, stopping, logs

**Logs (gofractally/psibase#2389).** As in the C++, a node logs through
the `[logger.*]` sections of its config file and through nothing else; a
database without a config file gets a copy of the installation's template
(`<prefix>/share/psibase/config.in`, which has `[logger.stderr]`). A build
directory that has only `share/psibase/packages` therefore gives a node
that logs nothing, C++ or Rust: that was the "silent node" of 2026-12-03.
`psinode-rs` now says so once on standard error (not in the C++). The
console logger writes each record to standard error and flushes it
(`psinode-config/src/log/core.rs`); standard error is never block-buffered,
also when it is a file. Every answered request is logged as the C++ does:
`Handled HTTP request` at `debug` (at `info` when the reply is a 5xx;
gofractally/psibase#2401), channel `http`, with `RemoteEndpoint`,
`RequestMethod`, `RequestHost`, `RequestTarget` (query values replaced by
`*`), `ResponseStatus`, `ResponseBytes` (not for a `101`) and
`ResponseTime` (not for `/native/` targets, as in the C++); the record is
made on the service thread that answered (`psinode-http/src/server.rs`,
`psinode_http::set_request_logger`).

**Status interface.** Three, because each costs a few lines and tests want
different ones:

* `GET /native/admin/rs/status` (host `x-admin.<host>`): JSON with head,
  irreversible block, term, producers, peers, counters, the last rejected
  block and its reason (`src/status.rs`). `GET
  /native/admin/rs/state-checksum`: the `KvMerkle` roots of `service` and
  `native` at the head, computed on request. `GET
  /native/admin/rs/sockets`: how many sockets, WebSockets and outgoing
  requests the node has (T20). They are served by the HTTP
  server as native targets the C++ does not have: they are looked at after
  every C++ target, and `/native/` is not a service's to route. The C++
  `/native/admin/status` (a list of flags: `startup`, `needgenesis`, ...)
  is the C++ one. In a node without the local services the two reports are
  `/native/admin/status` and `/native/admin/state-checksum` on the unix
  socket, as before the HTTP merge;
* with `--status-interval`, a line on stdout, `status head=<num> <id>
  irreversible=<num> <id> term=.. peers=<ready>/<all> received=..
  executed=.. checksums=<verified>/<computed> signatures=.. rejected=<id or
  ->`, and once more when the node stops;
* `--dump-state <file>`: the state at the stored head in the file format of
  `psinode-difftest`'s `state-dump` tool, so that a dump of a C++ node's
  directory (made by the C++ `psitest`) and a dump by this binary are equal
  byte for byte exactly when the states are equal row for row.

**Stopping.** SIGINT and SIGTERM end the loop after the message being
handled (so after the block being executed): the HTTP listeners close,
requests that are being answered get a moment (jobs are run until none
comes for 100 ms and no connection is open, at most 1 s), the subsystems
are stopped and the peer connections are closed (through the services: a
close frame with code 1000 like the C++, and no new outgoing connection
from that moment on, "Peers through services (T20)", "Stopping"; the
native link of a node without services: code 1001; the node waits at most
2 s, `run::SHUTDOWN_LIMIT`), the store is closed, "Shutdown" is logged,
exit status 0. A consensus failure ends it with "Exiting because of
consensus failure" at `critical` and status 1, as the C++. An error before
the loop (the database does not open, a key does not check, an unknown
service option) is logged at `error`, status 1. The next start reads the
stored head and goes on from there.

**Logs.** The node logs through the loggers of its config file, in the
format each logger names: with the stock `config.in` a line is

```
[2026-12-02T12:30:35.313Z] [info]: Accepted block 000000628D7F289CD72490019AE15749559FCCE249B7134911DF899FE67AF047
```

which is the C++ node's line for the same event. No `[logger.*]` section, no
log (as in the C++; and a `psinode-rs` that is run from a cargo target
directory has no `share/psibase/config.in` beside it, so give its database
a config file). The node crates log through the `log` crate with the C++
channels as targets (`chain`, `block`, `consensus`, `p2p`) and the C++
phrases ("Accepted block", "New head block", "Committing block N",
"Validated block: ...", "Calculating state checksum", "Verified state
checksum", "Active producers: ...", "Switching consensus: BFT", "view
change: term=...", "Consensus failure: ...", "Sending message: ...",
"Received message: ..."); `src/logging.rs` turns each record into a record
of the C++ kind: `Channel`, `Severity`, `TimeStamp`, `Host`, `Process`,
`ProcessId`, and `BlockId` and `PeerId` where the text names a block or a
peer (the code writes `block <num> <id>: text` and `[peer <n>] text`; the
bridge takes the prefix off and sets the attribute, so `{BlockId}` in a
format and `BlockId` in a filter work as for the C++ node). Storage, start
and stop are logged without a channel, like the C++ `loggers::generic`.
What the Rust node does not attach: `BlockHeader` (so the JSON format has no
block header), `Service`, `TransactionId`, `Trace`, `RemoteEndpoint`. The
`Process` attribute is the executable's name (`psinode-rs`).

A logger configuration that is refused is reported on standard error as the
bare message (the C++: through Boost.Log's default sink, on standard
output); both exit with status 1.

## How the options are read: the interface, as the C++ has it

All of this is `psinode-options`, and is what `psinode-rs` does.

### Command line

`psinode <database> [options]`. The first argument is the database if it
does not start with `-`; without one, "database is required". The options
are those of `psinode --help`; the help text of `psinode-rs` is the same
8,587 bytes.

How a command line is read is Boost's default style and is ported, not
approximated (`program_options.rs`):

* `--name value`, `--name=value` (an empty value after `=` is an error),
  `-n value`, `-nvalue`, switches grouped (`-hV`).
* **A long option may be shortened to any prefix that only one option
  has**: `--prod` is `--producer`; `--pro` is an error naming `--producer`
  and `--proof-timeout-ms`.
* A value that follows an option is taken even if it starts with `-`,
  unless it is exactly a short option the program has (`-p -l` is "the
  required argument for option '--producer' is missing"; `-p --listen`
  makes the producer `--listen`).
* **Options the program does not know are kept**, with the positional
  arguments, in order, as the command line of the services (`service.argv`
  of the configuration document): `--host psibase.localhost --p2p`. An
  unknown option does not take the next argument as its value; that
  argument is positional. (x-admin then reads them. It refuses what it does
  not know and the node does not come up: "Unknown option: ...". That is
  the service's rule, not the node's.)
* A prefix of a known option is tried before "unknown": `--p` is ambiguous,
  not a service option.
* Values are checked when they are stored, the command line first and then
  the config file; the program's own checks (ranges, known values, files
  that must be readable) run afterwards **in order of the option's name**.
  So of two bad options the one whose name sorts first is reported, and a
  bad value in the config file is not an error if the command line gives
  the option.
* The command line wins over the config file, except for the options that
  add up: `mount`, `pkcs11-module`, `usage-trusted-proxy` (command line
  first, then the file). `listen`, `key` and `tls-trustfile` do **not** add
  up: any on the command line hide all of the file's.
* `--help` and `--version` print to standard error and exit with status 1.
  They win over any error that comes after they were read.

Numbers are read by `boost::lexical_cast`: a leading `+` is accepted, and
for unsigned options so is `-`, which wraps (`--max-websockets -1` is
4294967295; `--service-threads -1` is 2^64 − 1, with which the C++ node
dies making threads). Kept: it is what is accepted.

### Options

The table is `psinode-options/src/options.rs`, `common_options()`; names,
value names, defaults and descriptions are the C++ ones (the help text is
the test). What each means is in the help. Four are not in the config file
(`--help`, `--version`, and the two of one node only, `--vm-engine`,
`--debug-services`); `logger.*` is only in the config file;
`database-cache-size` is read to say that it was removed.

| Value type | Form |
|---|---|
| size (`database-max-size`, `database-min-free-space`) | digits and an optional unit: `B`, `KiB` `MiB` `GiB` `TiB` or `K` `M` `G` `T` (powers of 1024), `KB` `MB` `GB` `TB` (powers of 1000) |
| `http-timeout` | digits with an optional fraction and unit `s` `ms` `us` `µs` `ns` (seconds without one); `inf`, `off`, `no`, `false` or nothing: none. Written back as `N s`, `N ms` or `N us` |
| boolean (`ui-events`, `transaction-traces`, `usage-metering`) | `on yes 1 true` / `off no 0 false`, any case; empty is on |
| `listen` | `port`; `address[:port]`; `[v6][:port]`; `http://...[/]`; `https://...[/]`; anything with a `/` is a unix socket path |
| `mount` | `hostpath[:mountpath]` |
| `key` | a `ClaimKey` JSON object or a WIF string (`rust/node/psinode-prover`) |
| `usage-trusted-proxy` | an address or `address/length` |
| `producer` | any text; a text that is not an account name is no producer |

### Environment

| Variable | Read by | Meaning |
|---|---|---|
| `PSIBASE_PASSPHRASE` | `options.rs` (the `passphrase-file` check); read, not used: no secrets file yet | the passphrase of the secrets file when `--passphrase-file` is not given |
| `PSIBASE_VM_ENGINE` | `startup.rs`, `prepare` | the engine, unless `--vm-engine`; one that is not built is an error when the node starts |
| `PSIBASE_DEBUG_SERVICES` | `startup.rs`, `prepare`; reported as not implemented | service debugging, unless `0` or empty |
| `PREFIX`, `PSIBASE_DATADIR` | set by `main` before the config file is read | the installation and its `share/psibase`, for `$PSIBASE_DATADIR` in the file |
| any | the config file | `$NAME` in a value |

Not here because what reads them is not ported yet: `PSIBASE_WASMTIME_POOL`,
`PSIBASE_NATIVE_AOT_CACHE*`, `PSIBASE_SPECULATIVE_COMPILE_*`,
`PSIBASE_CALL_PROFILE` (the VM, plan T04/T10), and the copy of the whole
environment into `EnvRow`s (`load_environment`, the node's start).

### Files

`<database>/config` is the config file. If it does not exist, the options
are read from `<prefix>/share/psibase/config.in` (and the node copies that
file there when it starts; so does `psinode-rs`). The
prefix is the directory of the executable, or its parent if that is `bin`
(`psinode-config::prefix`). `<database>/secrets` and `<database>/state` are
the node's (`rust/node/psinode-prover`, the storage task).

### The configuration document

`CombinedConfig::to_json_text()` is the `config` of the `HostConfigRow` the
node publishes: `{"host": {producer, pkcs11_modules, listen, tls,
http_timeout, service_threads, loggers}, "service": {argv, config}}`.
`service.config` has every config file key the node does not know, without
a leading `service.`, each as a list of its values.

Reading a document (`CombinedConfig::parse`, C++ `parseCombinedConfig`) is
PSIO's typed reader over structs named as in the C++, so the same members
are required (all but `http_timeout`, `argv` and the optional members of a
listen entry), unknown members are skipped, and the errors are PSIO's:
`host config: json: missing required member "listen" of PsinodeConfigJson`.

### Rewriting the config file

When a service writes the host configuration the node rewrites its file
(`CombinedConfig::rewrite_config_file`): `producer` (if any),
`pkcs11-module`, `listen`, `tls-*`, `http-timeout` (if any),
`service-threads` and every logger are set; `key`, `mount`,
`passphrase-file` and the `database-*` options keep their lines; service
options are set, in a `[service]` section if their name is one of the
node's; **every other key that was enabled is commented out** (the
`usage-*` options, `proof-timeout-ms`, `max-websockets`, `ui-events`, ...:
after the first change through x-admin they are back to their defaults at
the next start). A new key gets a comment line; an edit keeps the spelling
of a line whose value did not change.

When a key is added through the admin API the node writes all its keys as
`key = <ClaimKey JSON>` lines and leaves everything else as it is
(`rewrite_keys`).

## The HTTP server in the node

(Merge of branch `rust-node-http`, `4452df94e`. What the server is and how
it was compared with the C++ on its own: `../psinode-http/NOTES.md`. This
section is what the node does with it.)

**When.** If the installation has `share/psibase/packages` (the node-local
services), the node serves HTTP; if not (a binary run from a build
directory without `PSINODE_RS_PREFIX`), it logs "No share/psibase/packages
beside this binary: no local services, no HTTP server" and runs as it did
before the merge.

**Start** (`run::run`, `http::Http`; C++ `main.cpp:1716-1749`,
`:2356-2393`), in this order:

1. the database is opened (and recovered); the fork database reads its
   head;
2. `psinode_http::prepare` with the fork database's `SystemContext` and
   writer: the socket set (with the log socket) and the watchdog manager
   are put **into that `SystemContext`**, so they are the ones blocks
   execute with; the database callbacks are set; the environment rows and
   the host configuration row are written; and, **if the database has no
   node-local service, the packages of `database-template` are installed**
   (`psinode_http::init::initialize_database`, the port of
   `programs/psinode/init.cpp`). This is before any block is applied, as
   the services' callbacks need the local services;
3. the node (`Node::new`) and the peer link;
4. `x-http::startSession` and the listeners (`psinode_http::start_on`).

**Running.** The HTTP crate's I/O thread reads requests and posts a job for
each to an `Executor`; in the node that is a queue the run loop reads (one
arm of its `select!`), so a request executes on the node thread between
two events of the chain. After every event (a block, a peer message, a
request, a timer) the loop gives the HTTP node a turn
(`psinode_http::node::Node::turn`): what sockets posted, the rows services
wrote for the node (host configuration, shutdown), and at most one posted
run of the run queue; a run that is ready, or the run queue's timer, wakes
the loop (its last arm, so that everything else that is ready goes first).
`POST /shutdown` on x-admin ends the loop like a signal.

**What the services are told.** The configuration document
(`HostConfigRow`) is the C++ one for the same command line and config
file, peers included: x-admin gives the peers it finds there to x-peers,
which opens the connections with `socketOpen` and hands them to the node
("Peers through services (T20)"). `GET /peers`, `POST /connect` and
`/disconnect` on x-peers and x-admin's `/config` answer as on a C++ node.
(Before T20 the document was written without the peers, the node dialled
them itself, and x-peers knew no peer.)

**Watchdog and sockets in the syncing node.** Because of step 2 the
syncing node has a watchdog manager and a socket set (on the sync branch
`setMaxCpuTime` set nothing and the socket functions answered that the node
has no sockets). What they do is `psinode-native`'s (its notes, "The
watchdog and CPU limits"): a posted run and a transaction pushed over HTTP
are limited (the endless loop of `http_diff.py` is interrupted after 1.0 s,
as on the C++ node); `setMaxCpuTime` arms the watchdog in a *producing*
context, of which this node has none; a block that is being validated is
not limited, as in the C++. Services see their sockets. Nothing in the live
gate differs for it: the same block ids and the same state as the C++ nodes
in every phase ("Results of the HTTP merge").

**TLS** (gofractally/psibase#2389, gap e; branch `claude/rust-node-tls`).
`--listen https://host:port` (and `listen = https://...` in the config
file) is a listener of the HTTP server like the plain ones, answered with
the certificate chain of `tls-cert` and the key of `tls-key`
(`Settings::tls`, loaded in `Http::prepare` by
`psinode_http::tls::Acceptor`: rustls 0.23.46 with the `ring` provider, no
OpenSSL). It is what the C++ context is: TLS 1.3 only, no ALPN (HTTP/1.1),
no client certificate asked for. Requests and WebSockets over it are
marked as the C++ marks them (`HttpSocketInfo::tls`, `WebSocketInfo::tls`,
`Strict-Transport-Security` for a host that is no localhost name), so
x-http builds `https://` URLs for them. A client whose handshake fails is
dropped without a reply. Tests: `psinode-http/tests/tls.rs` (the server),
`tests/tls.rs` (the binary: it serves over TLS; it does not start with a
key that is missing or not the certificate's, or with a TLS listener and
no certificate), `tests/settings.rs`. Not there: `tls-trustfile` and TLS
for outgoing connections (`socketOpen` with `tls`, `https://` peers);
loading new files or opening a new listener when the configuration changes
through x-admin (as for every listener: item 7 of "What differs" below).

**Not wired** (each is listed as not ported in `psinode-http`'s notes, or
is the node's to do):
file replies (`sendFile`); TLS for `socketOpen`; the log stream
`/native/admin/log`; the PKCS #11 key endpoints
(`keys/devices`, `keys/unlock`, `keys/lock` answer as a node without a
module; `GET` and `POST /native/admin/keys` and `push_boot` are wired
since T23: "Production");
`on_host_config` (a configuration change through x-admin changes the idle
timeout and nothing else: the config file is not rewritten, loggers and
listeners are not reloaded); restart.

**Objective state is untouched by all of it**: the node-local services are
in the subjective databases, and every state comparison of the live gate
(`service` and `native` rows against a C++ node, `psibase create-snapshot`
files) is still byte-identical with them installed ("Results of the HTTP
merge").

## Crash recovery and durability

**What the C++ does** (`psitriStorage.cpp:1136-1215`, `:880-930`;
`main.cpp:2506-2512`, `:1260-1270`). `database-sync` is "what a block's
state publication waits for". The unit is one **publication of the store's
top root** (`write_session::set_top_root`): the node makes one when it
stores a block's state under its id (`writeRevision`), when it moves the
head (`setHead`), and when it prunes (`removeRevisions`). The head pointer
is a key of that root, so head and state change together or not at all.

| `database-sync` | Engine | A publication returns | Survives SIGKILL / a process crash | Survives power loss / a kernel crash |
|---|---|---|---|---|
| `none` (default) | `sync_mode::none`, no commit checksums | at once; nothing is ever flushed | everything published: the pages are the kernel's | not promised ("recovered from peers") |
| `flush` | `sync_mode::fsync`, `checksum_on_commit` | after `fsync` | everything published | everything published: the engine rebuilds from the last flushed commit whose checksum holds |
| `full` | `sync_mode::full`, `checksum_on_commit` | after the drive cache is flushed too (`F_FULLFSYNC`) | the same | the same, also against a drive that lies about `fsync` |

A store whose last writer did not close it is recovered by the engine on
the next read-write open (`open_mode::resize` is one); a read-only open
refuses it ("database was not shut down cleanly; open it read-write once to
recover it"). The C++ node says nothing when it recovers. Subjective (node
local) state is "published, never flushed": it becomes durable with the next
flushed publication of the top root.

So **the durable head after a process is killed is, in every mode, the head
of the last top-root publication that returned**: the last block whose
`setHead` completed. A block that was being executed is gone and is fetched
again from a peer; blocks that were received and not yet executed were only
in memory (the fork database's; the same in the C++, from reading it). The modes differ only in what a power loss can take,
which a test on one machine cannot show.

**What the Rust node does.** The same calls on the same engine
(`psinode-storage`, psitri `e52df935`): `settings::parse_sync` maps the
three names to `Durability::{None, Flush, Full}`, which the adapter maps to
the engine's sync mode with `checksum_on_commit` for the two flushed modes,
as the C++; the database is opened with `OpenMode::Resize` and the C++
sizing hints; the fork database reads the head back as the C++ constructor
does (`ForkDb::new`). Two lines in the log are the Rust node's own: "The
database was not shut down cleanly; recovering it" before the open and "The
database is recovered" after it (`psinode_storage::needs_recovery`).

Compiled services are files under `<database>/native-aot-rs` (or
`--artifacts`), written beside the store, not in it; a file that a kill cut
short is discarded by its integrity check when it is next read
(`psizam::engine`), and the service is compiled again.

**Tested** (`live/sync_live.py --phase kill`, results below): SIGKILL at
random moments, mid-sync and mid-follow, `database-sync` none and flush.
After every kill the restarted node must say that it recovers, must read a
head **not behind any head it had reported on its status endpoint** (that
is the claim of the table's fourth column, for both modes), and must go on;
at the end it must equal the C++ chain. **Not tested**: `full` (it is
`flush` with one more system call); a power loss or kernel crash in any
mode; a kill of the C++ node side by side (the C++ recovery is the same
engine's C++ implementation; that the two recover to the same state from
the same torn file was not compared); a store that is full.

## Threads

**One thread decides and executes; the others move bytes.** `psinode-rs`
runs a tokio runtime with two worker threads (`run::LINK_THREADS`). The
loop runs on the main thread inside `block_on`, and the node (every block's
execution, signature check and state checksum, every decision about a peer)
runs inside that loop between two awaits; so does every HTTP request's
execution that needs the node, every WebSocket message a service gets, and
of the run queue every `rpc` run, the timer and every run's continuation
(the action of a posted speculative or verify run executes on a worker:
"The run queue's workers" below). Everything spawned runs on the workers: the connections of
`psinode-net` (reads, writes, reconnects), the completions of writes. The
HTTP server's connections are on one more thread, the HTTP crate's I/O
thread (a current-thread runtime of its own). The
two sides meet in queues: the link's event queue (8 messages for all peers
together; full, it stops the reads), each peer's outbox (4,096 messages),
`Node::actions`, and the queue of calls for the node thread (64,
`run::NODE_CALLS`).

Consequences:

* while a block executes the node handles no message, no HTTP request is
  answered, and a signal waits; and while a request executes no block is
  applied (**a service that never returns from a query stops the node**:
  there is no time limit on `serve`, in either node; the C++ loses one of
  its HTTP threads to it); reads and writes in progress go on.
  A block of the captured chains takes 2 to 40 ms; the genesis block and
  package installs take seconds (they compile services);
* a state checksum is computed on the main thread when the commit index
  passes its block (the C++ does the same in `onCommit`);
* there is no watchdog and no time limit on a block (as in
  `psinode-native`).

Why the link is not on the main thread too (it was, at first): a
current-thread runtime looks at its sockets only when it has no task ready,
or every 61 task polls. A node that is syncing always has a task ready, so
a peer it was serving got one socket buffer of a block per pass (8 KB on a
macOS unix socket). Traced: 81 s to write a 2.3 MB block, 45 s for 4.1 MB;
in one live run a C++ node behind the Rust node got 6 blocks in 5 minutes.
The blocks were right (`blocks_served_from_the_block_log_are_the_blocks_received`);
the bytes just did not move.

### The store's handles after psitri `e52df935`

psitri's handles can cross threads now (its `engines/big.rs`: `Database`
and `SharedTree` are `Send + Sync + Clone`; `WriteSession` and
`ReadSession` are `Send`, one per thread that uses it; `Tree` and `Cursor`
are `Send + Sync`; a `Transaction` is **not** `Send`: the thread that
started it commits it, and a thread that asks for a root it is itself
writing gets an error at once).

(a) *Nothing in the node holds a store handle in a way that breaks with the
new types.* Every handle is owned, through `Node` → `ForkDb` →
`SystemContext` → `SharedDatabase`, by the main thread, and those types are
`Rc`, so the compiler refuses to let one reach a worker: the link's tasks
and the subsystems' tasks get `Send` things only (frames, the closures of
`NodeHandle::call`, which run back on the main thread). No transaction is
held across an await: the node is synchronous between two awaits of the
loop. That it also *runs* with the new engine: every offline test, the
capture replays and the live phases below are on `e52df935`.

(b) *What crosses threads, and what stays on one* (after plan T32, phase 1;
the node itself still serves on the node thread).

* `psinode-storage`: `Database`, `SharedRoot` and `CacheRoot` are
  `Send + Sync` (`Arc`); a `ReadSession` / `WriteSession` is `Send` and
  meant for one thread. **One writer**: the thread that opened the store.
  The C++ gate around the writer is not ported, because no second thread is
  given the writer: `Database::start_thread_session()` is the session of
  any other thread, with an engine read session of its own, and it refuses
  every write. No lock of the adapter is on a read; the published roots of
  a view are behind a mutex only the writer takes when it publishes. Not
  ported: the pool of readers (a thread keeps its session), the cache
  root's writer thread.
* `psinode-native` `db.rs`: a `Revision` is immutable and `Send + Sync`
  (`ConstRevisionPtr` is an `Arc`). What every thread shares of a store
  (`SharedDatabaseImpl`) is `Send + Sync`. **The head and the published
  node-local databases are each a `published::Published` value**: the node
  thread publishes; a thread reads with one load of a version counter in a
  cache line that nobody writes between two publications, and takes the
  new value only when the counter changed. A value that was replaced is
  released by the node thread when no reader's slot (a 128-byte line of the
  reader's own) protects it any longer. The C++ `headMutex` and
  `subjectiveSnapshotMutex` are not ported; `topMutex` is a mutex that only
  the writer takes. `published.rs` has the memory-ordering and the
  reclamation argument at the code; `tests/published.rs` and
  `tests/threads.rs` test them.
* A `SharedDatabase` is **one thread's handle** (not `Send`): the thread's
  storage session, its readers of the two published values with the
  thread's own copies of them (so that copying a revision and reading
  through it write no reference count another thread writes:
  `SharedRoot::unshared`), and the callbacks, which are closures of the
  node thread. Another thread gets its handle from a `SharedDatabaseRef`
  (`Send + Sync + Clone`): `shared.share()`, then `.attach()` on the new
  thread.
* Thread-confined, as before and on purpose: `Database`, `SystemContext`,
  `BlockContext`, `TransactionContext`, `ExecutionContext`, `Sockets`,
  `VerifyProver`, `ForkDb`, and `psinode`'s `Node`. One `SystemContext` per
  thread.
* Process-wide and thread-safe already: the engines
  (`vm_engine::runtimes`), the artifact store. A `WasmCache` is `Rc`: one
  per thread, over the same artifact store.

(c) *What serving HTTP queries on other threads needs*, in the order of
plan T32:

1. **Done (phase 1)**: (b) above.
2. Each service thread builds its own `SystemContext` (its attached
   `SharedDatabase`, a `WasmCache` of its own) and its own contexts per
   request. Nothing in `block_context.rs`, `transaction_context.rs`,
   `execution_context.rs` or `native_functions.rs` changes for a query that
   only reads the chain's state.
3. **The node-local databases** are what a query does write, on every
   request, in the C++ and here (`../psinode-http/NOTES.md`, "Threads,
   sockets and what a service can observe"). How a thread that is not the
   writer runs a section, and what it does when the section has something
   to publish, is in `../psinode-native/NOTES.md`, "The node-local databases
   on a thread that is not the writer".
4. Anything that concerns the chain or other threads (a pushed transaction,
   `socketOpen`, a WebSocket, a deferred reply, a native endpoint) goes to
   the node thread as today.

`psinode-http`'s notes ("Where a query runs") list what changes on its side.

**Done (phase 2, 2026-12-03): 2, 3 and 4.** `service-threads` service
threads hold the HTTP connections and run queries; `query-threads` query
workers run the long ones; the node thread runs what needs it, as before
(`../psinode-http/NOTES.md`, "Phase 2 as built"). In this binary:
`http.rs` builds the `ThreadsConfig` from the options (`settings.rs`:
`service_threads`, `threads`) with a `SharedDatabaseRef` of the node's
store and the artifact directory, logs one line with every value at
start, and adds every thread's counters to `/native/admin/rs/threads`
(member `server`: per thread requests, runs and their time histogram, the
longest run, restarts, timeouts, `503`s, what went to a worker or to the
node thread, and what the thread did to the node-local databases). The
status report is written once before the listeners start (a request no
longer waits for the loop's first turn). Threads of a node with HTTP now:
the node thread, two link workers, `http-0..n`, `query-0..m`, `run-0..n`
(the run queue's workers, below), `http-accept` (not on Linux with only TCP
listeners), `budget-clock`, the watchdog's, the storage engine's compactor.

### The run queue's workers (2026-12-05; gofractally/psibase#2277, first step)

The C++ node runs what services post to the run queue on a pool of
`service-threads` threads (`WasmThreadPool`, `RunQueue.cpp`); the node
thread of `psinode-rs` ran it between blocks, which is the first execution
of every pushed transaction (`r-transact` posts `transact::execTrx` as a
speculative run, and a verify run for each claim). Now:

* **Workers** (`run-0..n`: as many as `service-threads`, **at most 2**;
  `../psinode-http/src/run_pool.rs`, `MAX_RUN_WORKERS`) execute the **action** of a
  `speculative` or `verify` row, each on the head its own reader has when
  the run starts, with a database handle attached to the store, a system
  context, a module cache and a time budget of its own (the equipment of a
  query worker). A run that started on a head that has since been replaced
  finishes on it; its result is delivered all the same, as in the C++.
* **Why at most two** (2026-12-05, the owner): one thread produces blocks,
  and everything the workers pre-run still has to be executed by that
  thread to reach a block; a supply of transactions that keeps two threads
  busy pre-running is already more than the chain can take in, so more
  workers would only let a flood use more of the machine. `service-threads`
  keeps its other meaning (the HTTP threads) unchanged; the node says at
  start how many workers it has ("Run queue: 2 worker thread(s)
  (service-threads = 4, at most 2) ..."). **Rust only for now**: the C++
  node still makes `service-threads` pool threads
  (`tpool.setNumThreads(service_threads)`) and should get the same cap.
* **The node thread** still owns the queue: it takes the rows
  (`psinode_native::run_queue::RunQueue::take`), gives a row to a free
  worker through that worker's ring, and when the result returns (a job of
  its queue) runs the row's **continuation** on the head it has then
  (`RunQueue::finish`). The continuation is what writes node-local rows
  (it removes the run's row; `r-transact` records the result, queues the
  transaction for `nextTransaction`, answers the client's socket), so it
  stays with the one writer of the node-local databases. `rpc` rows and the
  timer run on the node thread whole. With every worker busy the next row
  for a worker waits in the queue (C++: every thread of the pool is busy).
* **What a run on a worker can touch**: nothing outside its thread. A
  speculative run is on empty node-local databases that are thrown away, a
  proof reads no database, changes of the chain's state are kept aside in
  the worker's `Database` and dropped, sockets are the worker's own log
  socket. So no lock was added: the workers read published values without
  one (as queries do), and no worker takes the write lock of the node-local
  databases, publishes them or writes a row (`lockedSections`,
  `publishedSections`, `directWrites` of every `run` thread stay 0, and
  after an idle second or two every `run-N` thread is parked and the budget
  clock does not tick;
  `/native/admin/rs/threads`, member `runPool`). The C++ pool instead runs
  the continuation on the pool thread too and serializes its section with
  the node-local databases' mutex (and, before gofractally/psibase#2276,
  range tracking and a merge at commit); with one writer thread here there
  is nothing for #2276's write lock to guard yet. When continuations (and
  with them `r-transact`'s tables) move off the node thread, #2276's lock,
  or #2277's store of pending transactions on a root of its own, is what
  they need.
* **No run starts on a worker and finishes on the node thread.** Which
  thread runs a row's action is decided by the row's mode before it
  starts. What a thread that is not the node thread cannot do is a short
  list (`kvPut` / `kvRemove` to a node-local database, a direct write of a
  native node-local row, `socketSend` / `socketSetFlags` on a socket that
  is not the thread's, `socketOpen`, `socketEnableP2P`, writing a
  revision), and every entry needs a node-local service: only one may open
  a node-local database or use a socket function. A verify action runs
  chain services only, and a speculative action runs on empty node-local
  databases, in which there is no node-local service to find
  (`../psinode-native/src/run_queue.rs`, "What a run on a worker cannot
  do"). So nothing such a row can legitimately do is on the list; `rpc`
  rows, which do run node-local services, are the node thread's by their
  mode. A run that tries one of them all the same fails at that call with
  a text that names it ("socketSend to a socket that is not this
  thread's: not possible in a run that executes on a worker of the run
  queue (a speculative or verify run)"), and its continuation gets that
  failure like any other (`refused` in `runPool` counts them). (As first
  committed, such a run was run again by the node thread: removed.
  Changes of the chain's state are no longer folded into trees early on
  such a thread either, so a run cannot fail there for having written
  much.) A worker that cannot make a run's context at all (the store
  failed it) says so; the row stays in the queue.
* **Order.** Rows are taken in id order and continuations run in the order
  results arrive, so two runs that overlap can finish in either order, as
  on the C++ pool; `r-transact` is written for that (`onVerify` and
  `onSpecTrx` each handle the other having finished or not, and a
  transaction's place in the queue is the sequence number its last
  continuation gives it). With `service-threads = 1` there is one run at a
  time and the order is the order of the rows, as before.
* **The time limit** of a row (`maxTime`; the proof timeout for a verify
  row) is the worker's budget (`psinode_native::budget`), per thread and
  without a lock; the run fails with "transaction timed out" as under the
  watchdog. The workers share the HTTP server's budget clock, which no
  longer ticks while no thread runs anything with a limit.
* **Verify results are computed once.** The continuation of a verify run
  gets the run's token, `r-transact` keeps it, and the block's
  `preverifyTransaction` callback gives it back: a proof whose token
  matches is not verified again in the block (`block_context.rs`,
  `verify_proofs`). That was so before the workers and is unchanged.
* **Start and stop.** The workers are started with the HTTP server and the
  start waits for each to have its equipment; if one cannot start, the node
  says so and does not start. At the stop a run in progress is cut off, its
  result dropped (the row stays in the queue), and the threads are joined;
  one that has not ended after 5 s (a host function that does not return)
  is reported and left. An idle worker is parked and looks at its ring by
  itself once a second.
* **Waking a worker** is Dekker's pattern with a sequentially consistent
  fence on both sides (`run_pool.rs`, `Parking`: the argument is at the
  type). As first committed the node's side had none (the ring's `tail` is
  a `Release` store), so on x86-64 a push could miss a worker that was
  just going to sleep, and an idle worker parked without a timeout: the
  row would have stayed with it for good. A worker now also never parks
  for more than a second.
* **A panic in a run on a worker stops the node.** The worker reports it
  (critical: the thread, the run, the panic), runs nothing more, and gives
  the panic to the node thread, which panics with it as it would have had
  the run been its own (exit status 101). A worker that ended quietly would
  leave its row running and the node a worker short.
* **A worker that cannot start a run** (no context: the store refused)
  reports it; the row stays, and the queue is looked at again a second
  later, so neither it nor the rows held behind it wait for an unrelated
  notification.
* **A held row holds the rows behind it**, `rpc` rows included, although
  the node thread could run those: the order is the C++ pool's, where
  nothing is popped while every thread is busy, and rows are run in id
  order.
* **Memory.** What a speculative run changes is held in memory and never
  written. It is bounded: a write that leaves one chain database with more
  than 256 MiB of changes fails the run ("the run changed more of the
  chain's state than a speculative run may hold"), on the node thread and
  on a worker alike (`db.rs`, `set_change_limit`). A row's `maxTime` has no
  upper bound of the node's, as in the C++.
* **Counters.** The workers' blocks are in the node's thread status and in
  its sums (`ThreadsStatus::sum`, `/native/admin/rs/threads`). Usage
  counters are atomics of the identity's record, shared by every thread
  that works for that identity (so also by the workers, as by the query
  workers before): this is what parity item 10 (the usage meter per
  thread) is about, and is not changed here.
* **Not moved** (stage 2): a pushed transaction's request (`x-http::serve`
  for `POST /push_transaction` and `r-transact`'s part in it), the
  continuations, `nextTransaction` / `onTransaction` around the block's
  execution, WebSocket messages: all still the node thread's.

Tests: `../psinode-native/tests/sockets_watchdog.rs`
(`a_rows_action_runs_on_another_thread_and_its_continuation_here`), and the
live phase `run-pool` of `live/sync_live.py` (ctest `rust-node-live-run-pool`):
48 transfers pushed at once to a node with `service-threads = 4` (so 2 workers, the cap) against the same 48
one at a time on a node with 1 (the same answers, each in exactly one
block); rounds of transfers while blocks are produced; an endless loop cut
off on a worker while other pushes are answered and blocks produced;
SIGTERM with a run in flight, and the restart; and, with the test faults of
a node built with `crash-points` (`PSINODE_RS_RUN_FAULT`): the only worker
cannot start a run while five rows wait behind it (all run), and a run
panics on the worker (exit 101, the critical line). `run_pool.rs` has the
stress test of the wake-up (300,000 pushes at a sleeper that parks for a
minute), `budget.rs` the test of a run that resumes after the clock
parked, `../psinode-native/tests/threads.rs` the change limit on both
threads, `tests/settings.rs` the thread arithmetic.

Not done: a test with a chain service that opens sections
(`PSIBASE_SUBJECTIVE_TX`) inside a transaction. No service of the tree
does (the two that use sections, `HttpServer` and `RTransact`, do it in
`rpc` runs); what transactions do have, subjective calls
(`cpu-limit::getCpuTime` in every transfer), is in every comparison above
and in `produce` against the C++ node.

### HTTP off the node thread, stage 2 (2026-12-05; gofractally/psibase#2277, #2276)

The owner's instruction: "all http needs to be off the main thread". The
inventory, and how far this stage went (the order asked for was push first;
the push needs the two foundations below, of which the first is built):

| Path | Ran on | Runs now |
|---|---|---|
| a query answered inside its `serve` that writes nothing node-local | HTTP thread (phase 2) | unchanged |
| a request answered inside its `serve` that **writes node-local rows** (x-admin `PUT /config`, sessions, sign-in rows, one-use rows, a service's cache) | tried on an HTTP thread, abandoned at the first write, run again whole on the node thread | **the HTTP thread or query worker that has it**; the node thread runs nothing of it |
| the node being told that a row it acts on was written (run queue notification, host configuration, shutdown, `nextTransaction`) | inline, the writer was the node thread | a job of four flag bits posted by the thread that published; no service code |
| `POST /push_transaction` (x-http, r-transact: stores the transaction, posts the run rows, keeps the socket) | node thread | **node thread still** |
| taking run rows and giving them to workers | node thread | node thread still |
| the continuation of a speculative or verify run (r-transact: records, removes the row, answers or queues) | node thread | **node thread still** |
| `rpc` rows and the timer of the run queue | node thread | node thread still |
| a request whose socket outlives its `serve` (deferred replies: x-signup `/finalise`, x-proxy, events), `socketOpen`, replies of outgoing requests | node thread | node thread still |
| WebSocket upgrade, messages (`x-http::recv`), close | node thread | node thread still |
| `/native/admin/*`, health routes | node thread | node thread still |
| `nextTransaction`, `onTransaction`/`onBlock` callbacks into r-transact during block production, which answer `wait_for=block/final` (`applied` then: gofractally/psibase#2419) | node thread, inside block execution | node thread still (the service side is step 1 of #2277: `onResults`/`onFinal`) |
| accept, TLS, parsing, building and writing the reply, the request log | HTTP threads (phase 2) | unchanged |

**Built: the node-local databases are written from any thread, and the
only lock is the engine's.** Every thread that executes services has an
engine write session of its own (`psinode-storage`,
`Database::start_thread_session`; it reads through the same session, so the
slot arithmetic of the store's 64 sessions is unchanged). The node-local
databases are under one top root (`LOCAL_ROOT_INDEX`; the choice is the
function `local_root_of`, nothing else names the root). **A section
(`PSIBASE_SUBJECTIVE_TX`) is one engine transaction on that root, opened
when the section opens** (`WriteSession::begin_local`) and ended by its
commit or abort: the engine's root writer is the lock, a second writer
waits, and nothing is run again because of another writer (the owner's
model, 2026-12-05). Check-then-consume of a one-use row therefore happens
exactly once (`psinode-native/tests/threads.rs`,
`sections_on_several_threads_lose_no_update_and_consume_a_one_use_row_once`:
four threads and the node thread, 300 rounds, a persistent and a session
database, no section run again). A section that only reads waits for
writers too: `sections` against `publishedSections` of every thread
(`/native/admin/rs/threads`) says how many sections took the root and
wrote nothing. (As first committed, `ccc11204d`, a section took the root at
its first write and was run again by the service's loop when somebody had
published since its start. On that commit the live phase `run-pool` lost
transfers in 2 of 9 runs, against 0 of 5 on head 9e2fdfe8f and 0 of 5 with
sections as transactions from their start. Suspected, not shown: a section
body of a service that is not written to be run twice. The first-write path is still there for a
section that does not hold the root, which is what a declared read section
would be.)
Native code that writes one row takes the same transaction for
that row. There is no mutex, flag or lock of the node's own around these
databases any more (`WriteLock` is gone). The persistent pair is committed
in the transaction; a section that changed only `session` /
`nativeSession` gives the root up untouched (nothing is written to the
store's root, nothing is flushed).

**What the node thread can wait on.** Its own sections (r-transact's
`next`, `onTrx`, `onBlock` in block production; continuations; its direct
socket rows) wait at their first write while another thread is the root's
writer. How long a thread holds the root:

* a section on a run worker or in a continuation: from its first write to
  its commit: service code only, including calls into other services
  inside the section (about a fifth of the tree's 158 sections make one:
  x-http `sendReply` / `setAutoClose`, x-run `post`, x-timer);
* **a request on an HTTP thread: from its first node-local write to the end
  of its run**, not to the end of the section. This is the price of
  keeping "a run that cannot finish on its thread is run again whole on
  the node thread" correct now that threads write: what the run writes is
  kept in the thread (`SharedDatabase::begin_deferred`) and published in
  one step when the run is the one whose reply is used, and dropped
  otherwise. Bounded by the run's limit: the inline budget (4 ms) on a
  service thread, `http-timeout` (or the client's hint) on a query worker,
  and a module load or compile inside it counts. It goes away when sockets
  can be used from any thread (no run is abandoned then, and each section
  can publish for itself);
* the engine's wait is a condition variable with a 50 ms bound per round
  (`wait_for_root`), all roots share one "a writer ended" signal;
* with a durable `database-sync`, the engine's transaction commit flushes
  as the mode says; the node-local root was published without a flush
  before (`set_root`). Default (`none`) is unaffected. Open question.

**Read-your-write.** A thread publishes before its reply leaves, and every
thread looks at the publication's version before each read: a request that
follows the reply reads the row on whatever thread it lands.

**Not built, in the order they should be:** (1) the socket set shared by
threads (`Sockets` behind one lock, `Socket: Send + Sync`), which is what
the push request, deferred replies, WebSockets and continuations on
workers all need; (2) the run queue taken by the workers themselves;
(3) `session` / `nativeSession` in process memory behind psitri's `adb`
traits (the pin has the crate) instead of trees of the store; (4) native
endpoints. **Every reader of the node-local databases reads a published
snapshot without a lock** (a read outside a section, a section before its
first write, the node thread's reads of socket and run rows): an in-memory
store without snapshots would have such readers see uncommitted rows, or
would put a lock on every request's read path.

The node thread counts what it executes for HTTP, by kind
(`/native/admin/rs/threads`, member `nodeThread`); the live phase
`run-pool` reads it around a load of queries, writing requests and pushes
while blocks are produced and fails if a query or a writing request ran on
the node thread; what is still there (pushes, continuations) is counted
and compared with what was sent.

### HTTP off the node thread, stage 2b: the HTTP thread (2026-12-06; gofractally/psibase#2277)

**The thread that applies and produces blocks executes nothing for an HTTP
request or its reply.** It has no `psinode_http::node::Node` any more. That
state (the socket set of the requests, the run queue, WebSockets, outgoing
requests, deferred replies, the native endpoints) lives on a thread of its
own, `psinode-rs-http` (`psinode/src/http.rs`, `hub_main`), with a database
handle, an engine write session and a module cache of its own; it runs
`Node::run`, and what used to be a job of the loop is a job of its queue.

| Path | Ran on (d5ceb992f) | Runs now |
|---|---|---|
| `POST /push_transaction` | node thread | HTTP thread |
| taking run rows and giving them to the run workers | node thread | HTTP thread |
| continuations of speculative and verify runs | node thread | HTTP thread |
| `rpc` rows and the timer of the run queue | node thread | HTTP thread |
| a request whose socket outlives its `serve` (deferred replies), `socketOpen`, replies of outgoing requests | node thread | HTTP thread |
| WebSocket upgrade, messages (`x-http::recv`), close | node thread | HTTP thread |
| `/native/admin/*`, health routes, the status targets | node thread | HTTP thread |
| a request an HTTP thread or query worker began and could not finish (its socket outlives its run, it names a socket that is not its own, it opens a connection) | abandoned, run again whole on the node thread | abandoned, run again whole on the HTTP thread |
| making the HTTP reply of `wait_for=block` (`applied` then) / `final` | node thread, inside block execution | HTTP thread: `socketSend` and `socketSetFlags` of a service in block execution on a socket that is not the block thread's are messages (`psinode_native::socket::Foreign`) |

What crosses between the two threads is plain data (`HubEvent` one way,
jobs the other): the table at the head of `psinode/src/http.rs`.

**What the block thread still does because of HTTP, and why.**

* *r-transact's callbacks in block execution* (`onTrx`, `onBlock`) run
  there: they are called by `transact` inside the block, read the block's
  own state (`currentBlock`, `IncludedTrxTable`) and write its write-only
  tables, so they cannot run anywhere else without a change to the service,
  which both nodes run (step 1 of #2277, the admission session's). What
  they do for a waiting client is look the client up, build the trace and
  call `x-http::sendReply`; the `socketSend` in it leaves the thread as a
  message with the head block of the sending run (so `Psibase-Block`,
  `Psibase-Block-Id` and `Psibase-In-Block` are what they were: the waiter
  is still answered while its block is open; when is not changed. Since
  gofractally/psibase#2419 that is changed: there is no `Psibase-In-Block`,
  what `onBlock` sends is held until its block is the head
  (`Sockets::hold_for_block`) and is stamped with that block), and the
  reply is parsed, stamped, built and written on the HTTP thread and the
  connection's own. Counted: `nodeThread.forwardedSends`, `forwardedFlags`.
* *The close lock of a context on such a socket* (`x-http::autoClose`
  sets `autoClose | lockClose`, `sendReply` sends and clears `lockClose`)
  is kept on the block thread (`Sockets::foreign_flags_applied`): the
  owning thread is told the flags when the lock goes (the flag is cleared
  or the context ends, with the failure's text if it failed), which is when
  they could first take effect there. Sent first and released after, as in
  one thread. What differs: `socketSend` and `socketSetFlags` on a socket
  of the other thread answer 0 whether or not the socket still exists
  (`EBADF` and `EACCES` cannot be known without waiting for the other
  thread; r-transact ignores both), and a section whose socket change
  cannot be applied any more is not run again.
* *Flag bits*: a run row, the host configuration or a shutdown request
  written in block execution is told to the HTTP thread as a job that
  carries the bits (`flagPosts`); `nextTransaction` written on the HTTP
  thread is told to the loop as an event. No service code either way.
* *`push_boot`*: the chain's own operation. The request is checked and
  answered on the HTTP thread, which waits for the loop to boot the chain
  (`chainCalls`).
* *Peer connections*: the peer manager is the loop's. For a service's
  WebSocket on the HTTP thread, the loop holds a `RemoteConnection`
  whose reads, writes and close are jobs for that thread. A peer's message
  therefore passes through the HTTP thread's queue before the loop sees it
  (it passed through the loop's HTTP jobs before). This is why that thread
  runs no posted run's action: the run workers do, as before.

**Handing a peer to the node.** A `run::Subsystem` can supply an already
admitted connection alongside `x-peers` or the standalone `--peer` dialer.
All connections share one peer ID allocator, handshake and dispatch path.
The adapter handles listening, dialing, admission,
duplicates and reconnects. Only pass native peer messages, in order, one
complete binary message per read.

Implement `Subsystem::start` for synchronous setup or `start_async` returning
`run::StartupFuture` for operations such as binding a listener. The node
awaits startup hooks in order. Spawn workers for ongoing work: waiting for
`NodeHandle::call` or an active network inside a startup hook would deadlock.

Give workers `let peers = handle.peers()` rather than the full node handle.
`peers.state()` returns a watch receiver. The network starts `Paused`, becomes
`Active` when ready and unlocked, returns to `Paused` on lock and enters
`Stopping` before the final sends. Cancel pending dials on pause. Stop accepting
connections on `Stopping` or channel closure, but let active writers drain.
The node rechecks admission on its own thread.

For message transports, implement `psinode::transport::ConnectionBase` and
use `peers.add_connection(move || Connection::new(io)).await`. Only the
factory crosses threads; it builds the connection on the node thread.
`Handoff::Queued` precedes the handshake. `Paused` and `Stopping` reject the
handoff without invoking the factory. Invoke read callbacks
asynchronously on the node thread, even for buffered messages. Complete each
requested write once, including on failure. Bound the write queue and enforce
`psinode::transport::MAX_MESSAGE_SIZE` before buffering a frame.

For ordered byte streams, a worker can instead await
`peers.serve_stream(endpoint, reader, writer)` for the life of the connection.
Both ends must use a four-byte big-endian length followed by that many bytes
of one native message, including its type byte. The helper reads on request,
rejects empty, oversized and service frames, and closes on write queue overflow.
The queue uses the same `run::OUTBOX_CAPACITY` as the standalone connector.
It flushes before reporting a successful write. On shutdown or restart it
drains queued writes within the shutdown limit. The adapter owns the underlying
transport and applies the returned close code. Existing WebSockets retain their
own message boundaries.

**One thread more.** The socket set is one thread's (`Rc`, `Cell`), peer
connections are sockets of it, and its thread must execute neither blocks
nor a run's action. `threads::executing_threads` counts it (`2 + service +
run + query`), so the most `service-threads` is 54 with two query threads
(it was 55). It goes when a socket can be used from any thread.

**Not done (the rest of step A of the task).** The socket set is still one
thread's. So: a request on an HTTP thread or query worker that writes
node-local rows still keeps the node-local root from its first write to the
end of its run (`begin_deferred`), because the run may still be abandoned
and run again on the HTTP thread; `NEEDS_NODE_THREAD` still exists and now
means that thread; every push and every continuation goes through one
thread. (`WriteSession::set_local_root`, the one bare `set_root` of the
node-local root, is gone: the root is published in its transaction only.)

**Locks, all of them** (none is new on a request's path):

| Lock | Who takes it | Held for |
|---|---|---|
| the engine's writer of the node-local root | every thread, for a section or a direct write of a native row (the HTTP thread: twice per request it serves itself, for the socket's row) | a section's length; one row; on an HTTP thread from a run's first write to its end (interim) |
| `Http::status` (`Mutex<String>`) | the loop, to replace the status text when it changed; the HTTP thread, to copy it for `GET /native/admin/rs/status` | one assignment or one copy of a few hundred bytes |
| `Http::thread_status` (`Mutex<Option<Arc<..>>>`) | set once at the start; the HTTP thread and the activity log clone the `Arc` | one pointer copy |
| the queues: `std::sync::mpsc` (jobs for the HTTP thread), `tokio::sync::mpsc` (events for the loop) | every sender | one push |

**Counters.** `NodeWork` is the HTTP thread's own (plain cells).
`BlockThreadWork` is one 128-byte block that only the block thread writes
(load and store) and anybody reads: every kind of `Node` work that ran on a
thread marked `mark_block_thread` (all must be 0), and the four counts
above. `/native/admin/rs/threads` gives both (`nodeThread`, `httpThread`)
and the system thread ids of the block thread, the HTTP thread and the
thread that answers (`threadIds`).

**A panic** on the HTTP thread is reported at `critical` and given to the
loop, which panics with it: the node stops (exit status 101), as when a run
worker panics (whose panic is a job of the HTTP thread, and takes the same
way).

### HTTP off the node thread, stage 2c: `session` and `nativeSession` in memory, and who takes the root (2026-12-06; gofractally/psibase#2277)

**`session` and `nativeSession` are in process memory**, behind the `adb`
traits of the pinned psitri (`psinode-storage/src/memory.rs`): roots 0 and 1
of an engine whose map is `std::collections::BTreeMap<Vec<u8>, Vec<u8>>`,
written against std map calls only (two type aliases; the crate `artr`
replaces them). They are no longer trees of the store, and
`IndependentRevision` is the two persistent trees. Delta tracking and undo,
no copy-on-write: a root is its published map behind a read/write lock; a
transaction is the root's one writer, keeps upserts and tombstones aside
with an undo log, reads through them, and takes the write guard only to
apply them; a nested section is a mark, an abort drops.

**One use, without running anything again.** A section that can publish
becomes the writer of both memory databases at its *first access* of either,
read or write, and stays it to its commit or abort (both roots, always in
the order `session`, `nativeSession`). Two requests that look a one-use row
up and consume it are serialized there; the second finds the row gone. This
was chosen over validation at the commit, which would fail a request that
did nothing wrong (and whose earlier form, a section body run again, lost
transactions). Tested on the node: 80 rounds of two connections asking for
the same row at the same moment (`run-pool`).

**The rule by which a section takes no writer of the store's node-local
root: it never touches a persistent node-local database.** Opening a section
takes nothing. It becomes the root's writer (the engine's transaction on
root 1, from the thread's own session) at its first access, read or write,
of `subjective` or `nativeSubjective` (`db.rs`, `persistent_begin`), and
reads from then on what was published at that moment and its own writes.
A section that touches only `session`, `nativeSession`, `temporary` and
sockets never takes it. The order of the locks is the memory databases,
then the root: a section may touch a memory database first, so a section
that takes the root is the writer of the memory databases first. A section
that touches no node-local database at all takes nothing and runs beside
any other.

*What the node cannot know.* Whether a section that touches a persistent
database will only read it. Not by run mode: `rpc` and `callback` may both
write the node-local databases (`check_open`, `get_db_write`). Not by the
handle: a service's own tables are opened for reading and writing whatever
it does with them (`DbTables()`: `KvMode::readWrite`; `Native::session()`
defaults to the same), and the handle is usually opened inside the section.
Not by service: x-admin and x-peers wrote no persistent row in the run
below, and both can. Read-only sections that run in parallel need the
service to say so before the section opens (a read mode on the handles it
opens and an intent on `checkoutSubjective`): a change to code both nodes
run, not made here.

Sections of the live phase `run-pool`, by service (one run each; the
counters are those of `/native/admin/rs/sections`):

| service | opened | took the root, before | took the root, now | of those wrote nothing to it | wrote the root | wrote session rows |
|---|---|---|---|---|---|---|
| x-http | 112,731 | all | 56,497 | 56,337 | 160 | 0 |
| r-transact | 10,403 | all | 10,403 | 3,904 | 6,499 | 3,808 |
| x-admin | 9,131 | all | 1 | 1 | 0 | 4,565 |
| x-peers | 4,565 | all | 0 | 0 | 0 | 4,565 |

All threads together: 66,902 of 136,832 sections took the root (before: all
of them), 6,660 wrote it. What x-http's remaining ones read
(`packages/local/XHttp/src/XHttp.cpp`): `IdentityGateTable` (twice a
request: `serveSys` and the gate), `TransportPolicyTable` and
`RegServTable`, all three rows of x-http's own persistent database that
only `PUT /identity_gate`, `PUT /transport_policy`, `/register_server` and
`/unregister_server` write.

**The 410 ms hold of the root on the HTTP thread** was the node's own
section that installs the node-local services in a new database
(`psinode-http/src/init.rs`, C++ `initialize_database`): it read the
packages from the disk and loaded the seven services' modules while it was
the writer (measured again: 490 ms, 370 ms of it module loads). The packages
are now read and the modules compiled before the section opens
(`TransactionContext::precompile_for_serve`). What is left is 84 to 104 ms
of the services' own installation in that one section (no module load, 7
instances made), once, at the first start of a new database, before the
node listens and while the loop waits for it: nobody can be waiting for the
root then. Elsewhere no hold loads a module, and the longest are 3.3 ms
(the block thread) and 0.2 ms (HTTP service threads).

**Locks, and how long they were held** (`run-pool`, one run):

| Lock | Taken | Held | Waited for |
|---|---|---|---|
| the engine's writer of the node-local root | 63,619 times | median < 16 us on every thread, p99 < 512 us (HTTP thread), < 256 us (block thread), < 16 us (service threads); longest 104 ms (the installation), then 3.3 ms | p99 < 4 us, longest 0.07 ms |
| the writer of the memory databases (`memory.rs`, `WriterLock`: a mutex and a condition variable per root, held across the section) | 106,968 times | median < 2 us (< 32 us on the block thread), p99 < 512 us; longest 104 ms (the installation), then 12.8 ms (a query worker's run that keeps its writes to its end) | p99 < 128 us, longest 5.4 ms |
| a root's published map (`RwLock`), for writing | once per commit that changed something | p99 < 8 us, longest 0.1 ms | (readers: one operation each) |

A run on an HTTP thread or query worker still keeps what it takes to the
end of the run (`begin_deferred`), now the memory databases as well as the
root: that is the 12.8 ms above, and it goes with the rest of step A.

**Flood** (`live/tps_bench.py run --impl rust --connections 64 --seconds 20`,
a single Rust producer of a dev chain, one run each, another session's
suite running on the machine): 24ffa3b6c 1,110 pushes answered per second
(load average 7.5 at the start; latency p50 47 ms, p99 242 ms), block
interval min 0.884 s, median 1.002 s, max 1.088 s; 817984973 1,052 per
second (load 8.9; p50 50 ms, p99 234 ms), block interval 0.839 / 1.001 /
1.133 s. Within what one run each can tell apart.

**What the persistent node-local databases hold** (written for the owner's
decision which node-local commits may skip the flush at `database-sync =
flush / full`. Decided 2026-12-06: only the commit of a block takes the
configured level; every other commit is `none`, `commit_local` included,
and so are the cache root's and an owned writer's, which are now published
in the engine's transaction on each root (`publish_unflushed`; nothing
writes a root outside a transaction). The engine's rule stands: a commit
has the durability of the level it was made with; a later flushing commit
does not make an earlier `none` commit durable. What that leaves open
after a power loss at `flush` / `full`, and what of the rows below no peer
can give back, is gofractally/psibase#2432, deferred).

| Database | Rows | Written by |
|---|---|---|
| `nativeSubjective` | consensus and block-log state: `BlockDataRow` (auxiliary consensus data of a block: the signatures and proofs kept beside it), `ConsensusChangeRow`, `SnapshotRow` (which blocks are snapshot points and their state checksums and signatures), `LogTruncateRow` | native code, on the block thread, per block or per change |
| `nativeSubjective` | the code of the node-local services (`CodeRow`, `CodeByHashRow` of x-http, x-admin, ...) | the installation; x-admin, x-packages |
| `nativeSubjective` | the run queue (`RunRow`: speculative and verify runs that were posted and not finished) and `NotifyRow` (which service is called for `nextTransaction` and the other notifications) | services through `Native::subjective()`; r-transact |
| `nativeSubjective` | usage metering: `UsageRow` per identity and `UsageConfigRow` | native code, in batches from the meter |
| `subjective`, r-transact | pending transactions and their data (`PendingTransactionTable`, `TransactionDataTable`, `UnverifiedTransactionTable`, `PendingVerifyTable`, `ReverifySignaturesTable`, `SpeculativeTransactionTable`, `AvailableSequenceTable`), results kept for clients (`TxFailedTable`, `TxStatsTable`), the key that signs login tokens (`JWTKeyTable`), retired tokens and spent logins (`RetiredTokenTable`, `SpentLoginTable`: one-use state of sign-in) | r-transact, for every pushed transaction and in block callbacks |
| `subjective`, x-admin | admin accounts, admin passkeys, admin sessions and tokens, spent enrolment codes (`AdminAccountTable`, `AdminPasskeyTable`, `AdminSessionTable`, `AdminTokenTable`, `AdminChainTokenTable`, `AdminEnrollSpentTable`), `CodeRefCountTable` | x-admin |
| `subjective`, x-signup | sign-up configuration, the sponsor's key, links, tickets, auth requests, recovery grants, account lists | x-signup |
| `subjective`, x-keys | the node's software private keys (`KeyTable`) | x-keys |
| `subjective`, x-http | registered servers, the identity gate, the transport policy | x-http, on admin requests |
| `subjective`, x-peers | peer user names and URL credentials | x-peers |
| `subjective`, others | x-packages (installed and pending local packages), x-sites (the content of the node-local sites), x-proxy (origin servers), x-usage (quotas) | on admin requests |

(The host configuration, the environment, sockets, timers, pending HTTP
requests, admin challenges and x-peers' connections are session rows: in
memory, gone with the process by design.)

### HTTP off the node thread, stage 2d: sections publish for themselves, sockets on the threads that serve them (2026-12-06; gofractally/psibase#2277)

**No request is given up on one thread and run again on another because of
what it did.** `begin_deferred` / `end_deferred` and `NEEDS_NODE_THREAD` are
gone. A section holds what it took (the writer of the memory databases, the
store's node-local root) from its first access to its commit or abort and
no longer: a writing request on an HTTP thread or query worker publishes
each section at that section's commit, like a section on any other thread.

*What can still start again, and until when.* A service thread runs a
request under the inline budget (4 ms) and leaves loading a module no
thread has loaded to the query workers; a run that meets either is started
again on a worker (`restarts`, `moduleMisses`). That is only so while
**nothing of the run has left its thread**. The first thing that does
(`SharedDatabase::commit_run`: the commit of a section that wrote a
node-local row or changed a socket of another thread, a direct write of a
native row, `socketSend` / `socketSetFlags` on a socket of another thread,
`socketOpen`, keeping the request's own socket past the run) makes the run
one that is finished where it is: its limit becomes the request's own
(`http-timeout`, or the client's hint; `ThreadBudget::extend`), the thread
loads what modules it needs, and a timeout from then on is the request's
answer. If the budget had already passed when the run gets there, the thing
is not done (`RUN_STOPPED`), and the run, of which nothing is visible, is
started again. Counted per thread: `effects`. A query that writes nothing
(the usual one) is as it was.

**A socket belongs to the thread that serves its connection.** Every
thread that executes services has a socket set with a block of numbers of
its own (`thread_socket_base`: `fd >> 20` is the thread; the low block is
the `psinode-rs-http` thread's). The socket of a request lives in the set of
the service thread or query worker that ran the request, also when the
service keeps it to answer later (a pushed transaction that waits for its
block, x-signup's `/finalise`, a request x-peers or x-proxy holds while an
outgoing one is answered): the run ends `Pending`, the socket's row, which
was the thread's own, is published in `nativeSession`, and the connection
waits. A service on another thread that names the socket (r-transact's
callbacks in block execution, a continuation on a run worker, the reply of
an outgoing request on the `psinode-rs-http` thread) does not touch it:
`socketSend` and `socketSetFlags` are plain data (`Foreign`) posted to the
owner (`SocketRouter`), which does them as if they had been made there
(`Node::foreign`) and gives the reply to the connection.

*What the caller is told.* Whether a socket of another thread exists, can
close itself and is closing is read from a table the owner writes: one
atomic word a socket (serial, two bits), no lock. So `socketSend` to a
number that is no socket answers `EBADF`, `socketSetFlags` `EBADF`,
`ENOTSUP` or `EACCES`, as when every socket was one thread's (on
96a267353 both answered 0 from block execution). A message names the socket
by number and serial: one that arrives after the socket has gone, or after
its number was given to another, is dropped (`foreignStale`): the service
saw the socket, and it closed afterwards. The close lock of a context on a
socket of another thread is kept where the context runs, and the owner sees
the flags when it is released (as stage 2b did for the block thread; now
for every thread).

*`socketOpen`* on a thread that is not `psinode-rs-http` is a message to
that thread, which has the outgoing connections; the caller waits for the
socket's number (`Node::open_for`). The owner keeps the close lock the
caller's context has on the new socket until the context lets go. The
caller holds nothing while it waits (inside a section it is refused, as on
the node thread, where the socket's row could not be written); the run is
one that is finished where it is from that moment.

*Socket 0* (the producers) is in every thread's set as a socket that gives
the message to `psinode-rs-http`, which has the one that reaches the loop's
outbox: a pushed transaction on a node that is not the leader is forwarded
from the thread that served the push or ran its continuation. (Found by the
phases `produce-cft` and `produce-bft`: without it the push was never
forwarded and its request timed out.)

**Continuations run on the run queue's workers**, on the thread that ran
the action, as in the C++ pool (`run_queue::run_row`); the worker tells the
queue's thread that the row has ended, with the flag bits of the rows the
continuation wrote.

**What still runs on one thread (`psinode-rs-http`), and why.**

| What | Why one owner |
|---|---|
| the run queue's cursor and its set of running rows; giving rows to the workers; `rpc` rows; the timer | one reader of the queue decides which row is next and which are running: the C++ has a mutex and a condition variable there, and the dispatch takes microseconds. (Their *work* is on the workers; `rpc` rows and timers are x-peers', x-timer's and x-run's housekeeping.) |
| WebSockets: the upgrade request, messages (`x-http::recv`), close; the peers among them | a peer's frames must not wait behind a request or a run, so the thread that has them executes neither; the peer manager on the block thread reaches them by job |
| the outgoing requests of services (`socketOpen`) and their replies | they belong to no connection of a service thread, and an outgoing WebSocket (x-peers dialling) is a peer connection |
| `/native/*` | the node's own state is behind them (status, keys, health recorder, `push_boot`) |

It is one thread more than the configured ones; it cannot be folded into a
service thread without putting peer traffic behind requests.

**The slot arithmetic** (`threads.rs`, `check_slots`): a thread that
executes holds one session of the store and one reader slot of each
published value.

    threads = 1 (blocks) + 1 (psinode-rs-http) + service-threads
              + min(max(service-threads, 1), 2) (run workers) + query-threads
    threads <= 64 - 3 (the engine's own at the next pin: compactor, release
               thread, auxiliary session) - 4 (the node's own) = 57

so the most `service-threads` is 51 with two query threads (it was 54), 53
with none.

**Locks, and how long they were held** (`run-pool`, one run on this
commit, 52 checks; `/native/admin/rs/sections`). No lock is new: the socket
router is atomic words and one-time cells, a thread's inbox is a
`std::sync::mpsc` queue.

| Lock | Taken by | Held | Waited for |
|---|---|---|---|
| the engine's writer of the node-local root | service threads 55,265 times; block thread 6,203; run workers 1,716; query workers 126; `psinode-rs-http` 44 | service threads: median < 1 us, p99 < 128 us, longest 7.9 ms (7.7 ms of it the store's commit); block thread < 32 us / < 128 us / 0.74 ms; run workers < 128 us / < 256 us / 0.32 ms; query workers < 2 us, longest 15.4 ms (a section of r-transact); `psinode-rs-http` < 8 us, longest 83 ms (the installation of the node-local services, once, before the node serves) | p99 < 16 us on every thread, longest 0.07 ms |
| the writer of the memory databases (`memory.rs`, `WriterLock`) | service threads 102,633 times; block thread 6,119; run workers 1,716; query workers 243; `psinode-rs-http` 124 | as the root's where a section holds both; otherwise median < 4 us, p99 < 256 us | p99 < 256 us (service threads), < 4.1 ms (run workers), longest 20 ms (a query worker, behind the 15.4 ms section above) |
| a root's published map (`RwLock`), for writing | once per commit that changed a memory database: 12,157 times | p99 < 8 us, longest 0.034 ms | (readers: one operation each) |
| `Http::status`, `Http::thread_status` (mutexes) | as in stage 2b | one assignment or copy | |

No run holds either writer past a section any more (on 24ffa3b6c a query
worker's kept run held the memory databases for 12.8 ms; the 15.4 ms above
is one section).

**Flood** (`live/tps_bench.py run --impl rust --connections 64 --seconds
20`, a single Rust producer, one run each, load average under 11 at the
start of both): 78686b8ef 1,104 pushes answered per second (latency p50 47
ms, p99 248 ms; block interval 0.949 / 1.002 / 1.043 s; 2.04 cores);
96a267353 1,100 per second (p50 44 ms, p99 240 ms; 0.972 / 1.001 / 1.015 s;
2.07 cores). The same: this load is bounded by the one thread that
produces blocks, not by where a push is served.

**The live phase `run-pool`** now also checks: a TLS listener and the unix
socket in one start both serve (a query on each, and a transfer pushed over
TLS with `wait_for=block`, `applied` when this was written); push requests are served by more than one
thread (562 in 6 s: 148, 123, 156, 133 on the four service threads, 1 and 1
on the query workers) and none by `psinode-rs-http` or the block thread;
continuations run on both run workers; every push that waits keeps its
socket on its thread and is answered there by message (1,124 operations of
other threads, none stale); with the identity gate on, a public app's page
(`http::setPublic`) is served to a visitor with no session and the same
page of an app that is not public is not; x-signup's `/finalise` (a request
held until its account exists, answered `application/x-ndjson`) arrives
whole with its lines in order, alone and six at once for one ticket;
`/common/enter` as the first request a started node gets is the entering
page, and the same on eight more connections.

### Adding a subsystem to the loop

`run.rs` has the loop once; what runs beside it is a list.

```rust
pub trait Subsystem {
    fn name(&self) -> &'static str;
    fn start(self: Box<Self>, node: NodeHandle) -> Result<Box<dyn Running>, String>;
}
pub trait Running {
    fn stop(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}
```

`main` builds the list (today: `status::StatusEndpoint`) and passes it to
`run::run`. `start` is called on the node thread inside the runtime, after
the database is open and the node exists, before the first event; it spawns
what it needs (tasks on the runtime's workers with `tokio::spawn`, or
threads of its own) and returns. A `NodeHandle` is `Send + Clone`;
`handle.call(|node| ...)` (or `blocking_call` from a plain thread) runs the
closure on the node thread between two events and gives back its result;
that is the only way into the node. When the loop ends, every `stop` future
is awaited while the peer connections close, and during that time calls are
still answered, so a subsystem can finish requests in flight; all of it is
cut off after `SHUTDOWN_LIMIT`.

**The HTTP server is not one of these.** A `Subsystem` lives off the node
thread and has only a `NodeHandle`; the HTTP crate's `Node` executes
services, so its state (`Rc`) lives *on* the node thread. The loop knows it
by name: "The HTTP server in the node". A subsystem that only moves bytes
and asks the node now and then (a metrics exporter, the status endpoint of
a node without HTTP) is a `Subsystem`; one that executes services is a part
of the loop until "Threads" (c) is done.

## Results of the integration (2026-12-02, branch `rust-node-integrate`)

All with the integrated binary (the C++ command line and config file, the
configured loggers, psitri `e52df935`), a debug build, on a machine that
other sessions were loading heavily (load average 30 to 50 during the live
runs). Logs: `/tmp/psinode-rs-integ-build/live-*.log`; each run's `out/`
directory is named at the end of its log. `PROGRESS.md` has every run,
including the ones before the last change to the binary.

**1. Offline tests: all pass.**

| Workspace | Crate | Tests |
|---|---|---|
| `rust/` | `psinode-options` | 17: 13 unit (2 new: the options of `psinode-rs` only leave the C++ command line as it is; x-admin's reading of host / peer / p2p), the corpus (301 entries: 179 taken by both with 160 host configurations equal, 122 refused by both, 120 with the same message; 83 rewritten config files identical, 40 documents refused by both), the help text |
| | `psinode-config` | 28 (26 unit, 2 of recorded C++ log lines) |
| | `psinode-prover` | 30 (18 + 5 + 2 + 5; the SoftHSM cases need the `pkcs11` feature) |
| | `psinode-net` | 25, 3 ignored (live) |
| | `psinode-storage` | 21 (1 + 3 + 1 + 16) |
| | `psinode-difftest` | 18 (2 + 6 + 10) |
| | `psizam::admission` | 20, 9 ignored (9 + 9 + 1 + 1 doc test) |
| node | `psinode` | 21: 5 unit (routing arithmetic, deferred messages, the log bridge), 3 of the binary against the C++ record (`tests/cli.rs`), 2 of the settings, 4 multi-node routing tests, 7 capture replays (which print SKIPPED without a capture; with it: item 2) |
| | `psinode-native` | 33 (9 of fork choice) |
| | `psinode-replay` | 5 |
| | `psizam::engine` | 37, 1 ignored |

`cargo clippy --no-deps --all-targets -- -D warnings`: clean for `psinode`,
`psinode-native` (node workspace) and `psinode-options`, `psinode-config`,
`psinode-storage` (`rust/`), the crates this work touched.
(`rust/psibase` has 18 warnings of its own under plain `cargo build`; not
touched.)

**2. The capture replays** (`tests/replay_capture.rs` with
`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`): 7 of 7 in 224 s, with the same content as before the integration (the table in "Results of the M1 gate before the integration", item 8: 207 heads and 204 commits equal to C++ node `b`; the restart at three points; the cluster links through CFT, BFT, CFT and the election; 21 rewritten proofs; 207 blocks served, 203 from the block log; the changed transaction ending in a consensus failure).

**3. The M1 gate with the integrated binary, started the C++ way.** Every
Rust node of every phase has the C++ harness's config file in its database
directory (`mount`, `http-timeout`, `usage-flush-interval`, a
`[logger.stderr]` section with the format the script's C++ nodes use and
`filter = Severity >= debug`) and the harness's command line (`-l
<dir>/socket --host psibase.localhost --p2p`) with `--peer <socket>` for
each peer, and logs the five options it does not implement; the script
reads Rust and C++ logs with the same regular expressions.

| Phase | Checks | What |
|---|---|---|
| `single --no-through` | 32 of 32 | catch-up: 188 blocks from an empty database in 24.0 s, the head has the C++ id; live follow: 130 samples in 130 s, at most 0 blocks behind (the C++ follower `b`: 0), irreversible within 2 of the head; SIGTERM mid-sync (block 65 of 187) and mid-follow (block 289), each resumed from the stored head with no block executed twice; at the end, for `rs1` and for `rs2`: 380 block ids equal to the producer's (blocks 2..381), 1,485 rows (1,005 `service` + 480 `native`) byte-identical to the producer's, the same when the Rust node's directory is read by the C++ `psitest`, and `psibase create-snapshot` of the directory byte-identical to the producer's (39,433,682 bytes, sha256 `c073593f...`); state checksums over the run: `rs1` 364 computed, 190 verified against the signed ones, `rs2` 690 and 211, no mismatch; no C++ node logged anything above info about a peer or consensus; 4 stops on a signal, the longest 0.13 s |
| `bad` | 34 of 34 | five kinds of corrupted block behind a relay, a Rust node and a C++ node each: the same reason text and the same action (signature, header time, producer: the peer is disconnected and the genuine block comes on the next connection; a changed transaction and a changed `startblock`: both nodes stop with "Consensus failure: failed to switch forks, because there is no viable head block", exit status 1, and recover after a restart); 5 stops, the longest 0.07 s |
| `cluster` | 17 of 17 (second run; the first had 16 of 17, see below) | four C++ producers, a C++ follower `f` and the Rust node `rs` on the same two of them: CFT with three, BFT with four, the BFT leader stopped (view change, term 1 to 2) and restarted, CFT again, the CFT leader stopped (election, term 2 to 3). `rs` against `f`: 88 block ids equal (blocks 2..89), both end on block 89; the same 55 "Committing block N" numbers in the same order after the first producer change, each reached by `rs` within 0.04 s of `f` (mean +0.001 s); last irreversible block 85 on both; 1,040 rows (908 + 132) byte-identical; `rs` received 534 messages and sent 378, rejected no block, disconnected no peer, logged no consensus failure. The pair of followers behind relays that rewrite every `BlockConfirm` to one producer's commit repeated: both committed on all 8 rewritten proofs (blocks 41..48) ("In the C++", 1). First run of this phase with the final binary: everything above passed with that run's numbers (110 ids, 58 commits, 1,014 rows), and one check failed: the script compared the pair behind the relays 24 s after starting them, when the Rust one, which needs about 22 s for the nine package-installing blocks in a debug build on the loaded machine, was 0.3 s short of the first rewritten proof; its log shows it then committed on each of them (62, 63, 65 ... 73). The script now waits until the Rust node has the block the C++ one has before it compares |
| `through --through-blocks 120 --rs-trace` | 7 of 7 | a C++ node with an empty database whose only peer is the Rust node: 328 blocks, all with the producer's ids, 1,375 rows byte-identical to the producer's, nothing above info in its log; the slowest of 735 writes 0.40 s (11 MB); SIGTERM to exit 0.04 s with both peers gone |

SIGTERM: every stop in every phase is timed and must be under 5 s; the
longest of all was 0.13 s (14 timed stops in the five phases).

**4. SIGKILL** (`--phase kill`, new; "Crash recovery and durability" says
what is asserted). One C++ producer with signed state checkpoints every
second and the capture's workload; one Rust node per `database-sync` mode.

| | run 1 (`--seed 20261202`, kill within 1 ms of a status answer) | run 2, final binary (`--seed 20261203`, kill 0 to 80 ms after a status answer) |
|---|---|---|
| checks | 22 of 22 | 22 of 22 |
| SIGKILLs mid-sync, `none` / `flush` | 5 / 5, at heads 2, 5, 7, 17, 38 / 9, 55, 59, 63, 67 of a chain 114 to 147 blocks long | 5 / 5, at heads 3, 41, 113, 117, 120 / 6, 10, 96, 100, 104 of a chain 115 to 190 blocks long |
| SIGKILLs mid-follow, `none` / `flush` | 5 / 5 (heads 161 to 235) | 5 / 5 (heads 207 to 330) |
| restarts that said "The database was not shut down cleanly; recovering it" and read a head | 20 of 20 | 20 of 20 (the recovery itself: 7 to 14 ms in the log) |
| head read after the restart, against the last head the node had reported | equal, 20 of 20 | equal 19 times; once 4 ahead (reported 10, killed 68 ms later, read 14); never behind |
| at the end, each node against the C++ producer | last block 269 on all; 268 block ids equal (blocks 2..269), none missing over 11 starts; 1,336 rows (983 + 353) byte-identical | last block 363 on all; 362 block ids equal (blocks 2..363), none missing over 11 starts; 1,419 rows (983 + 436) byte-identical |
| the Rust node's store read by the C++ `psitest` (`state-dump`), against the C++ producer's | byte-identical, both modes | byte-identical, both modes |
| signed state checksums verified over the run, `none` / `flush`; consensus failures; blocks rejected | 471 / 368; 0; 0 | 694 / 520; 0; 0 |
| the C++ producer about its killed peers | 10 lines above info, all `Broken pipe` on the killed connection | 6 lines, the same |

Each node was killed 10 times and started 11 times on one directory; no
directory had to be replaced (the script starts a new one when a node has
caught up before its five kills mid-sync). "None missing" means every block
from 2 to the last has an "Accepted block" line with the C++ id in one of
the node's lives: nothing was skipped across a kill. What a kill costs is
the block that was being executed: it is fetched and executed again
(blocks a node had *reported* as its head were never executed twice: that
is the "never behind" row).

What this does not show is in "Crash recovery and durability" (power loss,
`full`, the C++ recovering the same file) and "Not verified".

**5. The configuration checks for the integrated binary.**

* `--help`, `-h`: the bytes of the C++ `psinode --help` (8,587, recorded
  in `psinode-options/fixtures/psinode-help.txt`), on standard error, exit
  status 1; `-V`: `psinode 0.29.0`. No option of `psinode-rs` only is in
  it: nothing to exclude from the comparison. They are printed after the
  C++ text for `PSINODE_RS_HELP=1` (6 lines of options: `--status-interval`,
  `--dump-state`, `--dump-dbs`, `--artifacts`, `--reconnect-seconds`,
  `--stop-at-block`). `tests/cli.rs`, `help_and_version_are_the_cpp_nodes`.
* The 301 command lines and config files of the corpus through the binary
  (`PSINODE_RS_PRINT_CONFIG=1`, in an installation with the recorded
  template): 179 taken as by the C++ node, 160 host configurations equal
  as JSON values; 122 refused as by it with exit status 1, 120 with the
  same message, 1 with OpenSSL's text, 1 help. `tests/cli.rs`,
  `the_corpus_through_the_binary`. The same counts as the library's test.
* A start on the stock `config.in` (`a_node_started_on_the_stock_config`):
  the config file is created as a copy of the template; console and file
  logger write the same lines in the C++ form; `listen = 0.0.0.0:8080`,
  `mount`, `http-timeout`, `service-threads` and `host` are each reported
  once; the C++ storage lines are there; SIGTERM gives "Shutdown" and
  status 0; an unknown service option stops the node with "Unknown option:
  ..." and status 1.
* Against the live C++ node (`psinode-options/capture/config_check.py`
  with the node's binary): run again in full after the
  integration (25 minutes, the C++ node started some 400 times). No
  difference between the two programs. Of 301 entries 297 agreed at once
  and 4 consecutive ones failed because the **C++** node did not start:
  "share/psibase/packages/index.json: json: expected '{'", at the minute
  another session rewrote that file of the build tree (its modification
  time is inside the run); the 28 entries of that group (`--only 'style:'`)
  were run again and all agree. In all: accepted or refused alike 301;
  host configuration equal 156 of 156 and x-admin's `p2p` / `hosts` /
  `peers` 156 of 156 (160 in the first record: the 4 others are the entries above,
  equal in their rerun); mounts 156 of 156; `database-sync` 144 of 144;
  `database-max-size` 5 of 5; message equal 120, with the same 2 notes;
  config files rewritten by the C++ node byte-identical to
  `psinode-config-tool`'s 83 of 83; 40 documents refused by both, 35 with
  the same text and the same 5 PSIO wordings; `--help`, `-h`, `--version`,
  `-V` equal. The record of this run is not committed (it differs from the
  committed one where an entry listens on a free port the script picks);
  `/tmp/psinode-rs-integ-build/config-check.log`, `cfgout/`.

**6. What regressed or changed for a user of the sync side's binary.**
Nothing in what the node does with blocks. The command line changed, on
purpose: `--log-level` is gone (loggers come from the config file; without
one the node is silent); `--status-interval` defaults to 0; a non-empty
`--producer` and a TCP `--listen` are accepted and reported instead of
refused; an unknown option is no longer "exit status 2" at once but a
service option that stops the node with "Unknown option" (status 1) after
the loggers are up; the "Read head block" line no longer carries the
irreversible block (a line of its own does); block ids in the log are upper
case and follow the text, as in the C++. One timing-dependent check of the
`cluster` phase failed once and was a race in the script, not in the node:
item 3 and `PROGRESS.md`.

## Results of the HTTP merge (2026-12-02, `rust-node-http` `4452df94e` merged)

The unified `psinode-rs` (it syncs and serves), a debug build, the same
machine and load. Logs: `/tmp/psinode-rs-integ-build/live2-*.log`,
`http-diff-*.log`. `PROGRESS.md` has every run.

**1. Offline tests and clippy.** All pass, in both workspaces.
`rust/`: 159 tests, 12 ignored (`psinode-options` 17, `psinode-config` 28,
`psinode-prover` 30, `psinode-net` 25, `psinode-storage` 21,
`psinode-difftest` 18, `psizam::admission` 20). Node workspace: `psinode`
22 (3 of the settings now, one for a node with its local services);
`psinode-http` 21 (9 of the parser, 9 of robustness, 2 of WebSockets, and
the 413 recorded exchanges of a C++ node without a chain);
`psinode-native` 53 (8 of the watchdog, 12 of sockets and the watchdog with
services, new with the merge); `psinode-replay` 5; `psizam::engine` 37, 1
ignored. The capture replays: 7 of 7 in 228 s. Clippy `-D warnings`: clean
for `psinode`, `psinode-http`, `psinode-native`, `psinode-options`,
`psinode-config`, `psinode-storage`.

One of these needed a new record: `psinode-http`'s recorded test installs
the node-local services **from the build tree** and compares with what a
C++ node of that tree answered when the record was made. It passed after
the merge (07:28) and failed an hour later on one exchange of 413, `GET
/common/common-lib.js` on x-admin, after another session had rebuilt
`XAdmin.psi` and `XCommonApi.psi` there (07:47). The record was made again
with the script's own command (`http_diff.py --record-unbooted`): one
entry of 413 changed, that one. The test is offline only as long as nobody
rebuilds the tree it reads its packages from; it should carry its packages
or name the tree's commit.

**2. `psinode-http/live/http_diff.py` with the unified binary as the Rust
side, on a stopped state**: a capture's C++ follower at block 44 with its
producer stopped; the Rust node gets the chain from that follower as a peer
(`--peer`), is then started again without the peer, and both are sent the
449 requests.

| Run | Equal | The others |
|---|---|---|
| fresh capture, no peer on either side while comparing (`http-diff-4.log`) | **446 of 449** | the 3 known PSSZ wordings (`POST /native/admin/push_boot` with garbage: "pssz: invalid first list offset" in the C++, the Rust PSIO's text here), as before the merge |
| the Rust node still connected to the C++ follower (`http-diff-2.log`) | 444 | those 3, and `GET /peers` on x-peers in two forms: the C++ node lists its peer (the Rust node), the Rust node lists none ("The HTTP server in the node") |
| the first capture again, 27 minutes later (`http-diff-3.log`) | 445 | those 3, and `GET /common/common-lib.js` on x-admin: another session had rebuilt `XAdmin.psi` and `XCommonApi.psi` in the build tree between the two nodes' installations of their local services (the file times are in `PROGRESS.md`); the node-local services are whatever the installation has when a database is created, in both nodes |

Also equal in these runs, as before the merge: the endless loop pushed as a
transaction is interrupted after 1.0 s on both nodes (1.006 s and 1.014 s)
with the same trace; the idle timeout (4.0 s in four situations) and the
limits.

**3. The same requests while both nodes follow a live producer**
(`live/sync_live.py --phase http`, new). A C++ producer with the capture's
workload and a transfer a second; a C++ follower and the Rust node, both
connected to it. The 363 requests of the corpus (`http_diff.corpus()`:
native endpoints, routing by host, GraphQL and `pack_action`, static
content, CORS; not the sections that push transactions or measure
timeouts) were sent twice, to both nodes, a tenth of a second apart. An
answer that depends on the chain names its block (`Psibase-Block`); a pair
is compared when both name the same block and the request is sent again
when they do not.

| | |
|---|---|
| the producer during the requests | from block 21 to 135 |
| answers that name a block; different blocks named | 614 of 726; 92 |
| requests sent again because the heads differed | 31 |
| **answered alike** | **716 of 726** |
| differ in a PSSZ error text | 6 (the 3 above, twice) |
| x-peers' list of peers (the C++ node lists the producer, the Rust node nothing) | 4 (2 requests, twice) |
| differ otherwise | 0 |
| SIGTERM to the Rust node with 5 open HTTP connections (one holding half a request) and 3 requests in flight | exit status 0 in 0.14 s |

So the one difference between the two nodes' HTTP answers at equal heads,
apart from PSIO's wording, is `GET /peers`, and it is a difference in what
the node *is* (its peer connections are not x-peers' sockets), not in when
it answers.

**4. The gate with HTTP listening and the local services installed.**
Every Rust node of every phase now runs with the installation's packages
(`PSINODE_RS_PREFIX=<build>`), installs the node-local services in its new
database, serves HTTP on its unix socket, and is asked for its status
through that server (x-http, x-admin, then the native target).

| Phase | Checks | State against the C++ |
|---|---|---|
| `single --no-through` | 32 of 32 | 395 block ids; 1,500 rows (1,005 `service` + 495 `native`) **byte-identical**, for both Rust nodes, also read by the C++ `psitest`; `psibase create-snapshot` byte-identical (39,454,555 bytes); catch-up 189 blocks in 28.9 s; follow: lag 0 |
| `bad` | 34 of 34 | the same reasons and actions as the C++ node for the five corruptions |
| `cluster` | 17 of 17 | 89 ids; the same 56 commits in the same order; 1,041 rows byte-identical; both followers behind the proof-rewriting relays committed on the rewritten proofs |
| `through` | 7 of 7 | the C++ node behind the Rust node: 220 blocks, 1,267 rows byte-identical; slowest of 407 writes 0.13 s |
| `kill` (seed 20261204) | 22 of 22 | 20 SIGKILLs (one during the installation of the local services, before the node had answered at all: the restart recovered and went on), 20 recoveries, the head never behind; 278 ids, none missing; 1,345 rows byte-identical for `none` and for `flush`, also read by the C++ `psitest` |
| `http` | 4 of 4 | item 3 |

**Installing the local services changes no objective state**: every row
comparison above is of `service` and `native` (databases 0 and 2) and is
byte-identical, and so are the snapshot files. **Subjective state** (the
node-local databases: `subjective`, `nativeSubjective`, `nativeSession`,
and `writeOnly`) was not compared in these runs; it differs between any two
nodes by construction (sockets, session rows, the host configuration, the
environment rows, and, on the Rust node, no peers in the document). The
HTTP crate's own comparison of those databases with a C++ node's
(`psinode-http/live/compare_subjective.py`, "the same rows wherever a row
is deterministic") was made with `psinode-http-serve` and was not repeated
with the unified binary: the dump it needs (`PSINODE_HTTP_DUMP`) is that
test binary's.

SIGTERM: 14 timed stops in the five older phases with HTTP listening, the
longest 0.26 s; and the stop with open connections of item 3.

**5. What changed for a user of the binary of "Results of the
integration".** The status report moved from `/native/admin/status` and
`/native/admin/state-checksum` to `/native/admin/rs/status` and
`/native/admin/rs/state-checksum`, host `x-admin.<host>`, when the node
has its local services (the first of the old names is the C++ flag list
now); `host`, `http-timeout`, `database-template` and TCP `listen` are
acted on; a database gets the node-local services when it is created (some
seconds on a first start: nine modules compiled) and a `--peer` is no
longer in the document the services read. Nothing in what the node does
with blocks.

## Results of the snapshot merge (2026-12-02, `rust-node-snapshot` `6782456b2` merged)

With the unified binary (HTTP on, the node-local services installed) and
the frozen C++ reference. Logs: `/tmp/psinode-rs-integ-build/live3-*.log`.

| | Result |
|---|---|
| offline, `--no-fail-fast`: node workspace (`--workspace`) | 152 passed, 0 failed, 1 ignored |
| offline, `--no-fail-fast`: `rust/` (the seven node crates) | 159 passed, 0 failed, 12 ignored |
| `tests/snapshot.rs` with the capture (`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`) | 8 of 8, 11 s |
| clippy `-D warnings`, `psinode`, `psinode-native` | clean |
| `live/sync_live.py --phase snapshot` | 64 of 64 checks: `psinode-rs-load-snapshot` loads the C++ snapshot file and writes the C++ tool's lines; 15 corrupted files refused by both tools with the same words, the Rust database empty afterwards; snapshots received from and served to C++ nodes over p2p; changed transfers refused; every follower's state byte-identical to the C++ producer's at the end |
| `--phase snapshot-cluster` | 34 of 34: the same on a chain that went CFT, BFT, CFT (7 headers in the block log): two empty Rust nodes loaded a snapshot from a C++ node, two empty C++ nodes loaded one from a Rust node; 1,150 rows byte-identical everywhere |
| `--phase single --no-through` | 32 of 32: 385 ids, 1,508 rows byte-identical, `create-snapshot` identical (39,529,541 bytes) |

What the merge changed outside the new modules: nothing in behaviour. The
tool `psinode-rs-load-snapshot` had its own two-argument reader (it never
used the option parser that was removed), so it needed no port; its
database is now opened with the node's arguments (`resize`, the C++ sizing
hints). In `live/sync_live.py` the snapshot phases lost `--log-level` and
read the Rust node's warnings in the C++ line format. A directory the tool
loaded gets its node-local services when the node first starts on it.

## Fork choice and irreversibility, with their C++ sources

All in `ForkDb` (`../psinode-native/src/fork_db.rs`); the consensus modules
only decide the *term*, the *subtree root* and *when to commit*.

1. **Order** (`ForkDb.hpp:530-533`, `BlockHeaderState::order`): `(term,
   blockNum, blockId)`, lexicographic.
2. **The head** (`async_switch_fork`, `:1051-1099`): the greatest block of
   `byOrderIndex` with `term <= currentTerm` whose execution succeeds.
   `byOrderIndex` holds the descendants of the current subtree root that are
   not invalid (`insert`, `:857-872`; `set_subtree`, `:986-1025`). No viable
   block: consensus failure.
3. **Switching** (`trySetHead`, `:1100-1153`; `execute_fork`, `:1254-1277`):
   the block-number index is rewritten down to the fork point, the blocks
   from there up are executed in order (each on the revision of the one
   before; a block executed before is not executed again), each becomes the
   store's head as it succeeds. A switch that would cross the commit index
   is a consensus failure ("multiple conflicting forks confirmed").
4. **A block that fails** (`execute_block`, `:1191-1252`;
   `blacklist_subtree`, `:1028-1049`): it and its descendants are invalid
   and leave `byOrderIndex`; the head becomes the block before it on that
   fork and the choice is made again. The reason is logged as a warning and
   kept in `ForkDb::last_rejected`. Making an invalid block the subtree
   root is a consensus failure.
5. **Insertion** (`insert`, `:831-881`): ignored at or below the commit
   index; ignored if known; dropped if the parent has no state; the block
   signature is verified against the parent's next-producer claim and auth
   state (an error here disconnects the peer); the header state is made
   (producer schedule, auth state from `authCode`).
6. **Commit** (`commit`, `:1526-1561`): `max(min(num, head), commitIndex)`.
   For each block passed, the commit callback runs (below); fork choice is
   confined to descendants of the committed block. Never back, never past
   the head. Because `on_accept_block` runs while a fork is being executed,
   when the head is still the old one, a block that commits itself is
   committed when the *next* block is accepted: a follower's irreversible
   block is one behind its head on a single-producer chain, in both nodes.
7. **When to commit**:
   * CFT (`cft.hpp:259-305`): the header's `commitNum`, when the block is
     accepted. If the block named by `commitNum` is not in the best chain it
     becomes the subtree root when the header is accepted.
   * BFT (`bft.hpp:1468-1514`, `:1349-1373`, `:1420-1446`): the
     `BlockConfirm` a block carries for the block named by its `commitNum`
     (`validate_aux_consensus_data`: `verifyIrreversibleSignature`, then
     `commit`), or the threshold-th `CommitMessage` this node has seen for a
     block (`on_commit`). During joint consensus a threshold of each producer
     set (`block_info::confirm`, `:267-300`). A committed block outside the
     best chain becomes the subtree root or is marked to be committed when
     it is applied. A single producer's block commits itself.
   * The BFT leader rule (`:1516-1541`): the producer of a block is the
     producer at index `term % n` in account order ("Wrong producer"); a
     block that ends joint consensus carries a proof ("Missing
     irreversibility proof").
8. **Terms**: CFT adopts the term of any header it accepts (`update_term`,
   `:344-368`). BFT moves to the term of a block that got a threshold of
   prepares or commits, and to the term more than a third of the producers
   are at or beyond (`set_view`, `check_view_change_threshold`,
   `:1004-1018`, `:1168-1196`); the subtree root follows the leader's view
   change if the term is ready, else the best prepared block (`set_root`,
   `:804-859`).
9. **Joint consensus** (`ForkDb.hpp:348-381`, `:441-472`): `newConsensus` in
   a header starts it; it ends at the first block whose `commitNum` reaches
   the block that started it; the signer of a block may be from the current
   set or, once the change is pending, from the next. `get_producers` is the
   pair the consensus modules run on.
10. **Pruning** (`gc`, `:1583-1628`): blocks before the irreversible block,
    blocks at its height that are not it, blocks whose parent is gone; then
    the store's revisions before the irreversible one, except those that
    have a snapshot row.
11. **State checksums** (`blocknet.hpp:603-617`, `ForkDb.hpp:1755-1967`): a
    block with a `ScheduledSnapshotRow` gets its `KvMerkle` roots computed
    when the commit index passes it. Every `StateChecksumMessage` is
    verified (the producer must be one of the block's, the signature is
    checked by the verify service) and recorded in the block's
    `SnapshotRow`; a weak threshold of producers on a checksum other than
    this node's is a consensus failure ("state does not match producers").
    This is the cross-check the plan calls the strongest differential test:
    it ran for every checkpoint of every live run.
12. **Restart** (`ForkDb::ForkDb`, `:2192-2288`): from the stored head back
    through every stored revision. See "In the C++", 6: the irreversible
    block after a restart is the oldest block of that run of revisions, not
    the block that was irreversible when the node stopped.

## The sync state machine, as implemented

Per connection (`blocknet.rs`, `ConnectionState`):

* **Start** `{hello, hello_sent, common}`. On connect the node queues a
  hello for its head; each time a hello has been written the next one names
  the block before, until one is at or below the commit index (`committed`),
  which ends the stream. A hello from the peer: a zero id is "sync from
  genesis"; a block this node has a state for gives its ancestor in the best
  chain as the common block; a block of the block log gives itself; a
  committed block that conflicts is "No common block found" (disconnect); a
  committed block ahead of this node is remembered and the peer is waited
  for; anything else is skipped. Own hellos the peer cannot have are
  skipped. With a common block and the committed hello sent, the connection
  is ready.
* **Ready** `{last_sent, last_received}`. While `last_sent` is below the
  head, the next block of the best chain is sent, one at a time (the next
  when the write completed), followed by the prepares and commits held for
  it and whatever was deferred until the peer had it. A block received sets
  `last_received` (and `last_sent` if it is in the best chain), so nothing is
  echoed. A first block received in *start* makes the connection ready.
* A fork switch re-bases `hello`, `common`, `last_sent` on the new best
  chain.
* **Receiving a block**: `ForkDb::insert`; `on_accept_block_header` (BFT
  then CFT; an error erases the block and disconnects);
  `update_last_received`; `switch_fork`: `async_switch_fork` with
  `on_accept_block` for each block executed, then, if the head changed,
  `reset_producers` (the consensus modules get the new producer pair and
  the routing layer purges and asks for routes), the peers are re-based,
  `gc`.

* **A block dated ahead of the node's clock waits at the door**
  (gofractally/psibase#2591; `blocknet.rs`, `recv_packed_block`). A node
  does not build on, confirm or vote for a block whose time is more than
  30 s (`FUTURE_BLOCK_BOUND`, a constant of the node) ahead of its own
  clock; it waits until that time comes. "Ahead" is `header.time` (whole
  seconds) greater than the system clock in whole seconds plus 30; exactly
  30 is not ahead. A block is never invalid for its date, and a block of
  the past (a node that syncs an old chain) is not looked at.

  The time is read from the header's bytes as they lie in the packed
  block; nothing is decoded. A block that is ahead is not given to
  `ForkDb::insert`: its bytes and the parts it came in are kept in the
  queue of the connection it came on (`Node::held`). So it is not the
  head, nothing is built on it, no CFT confirm and no BFT prepare or
  commit is signed for it, and the irreversible mark does not move by it
  (its `commitNum`, a proof that came with it). Its peer is not at fault
  and stays connected.

  The hold is the connection's. A block a peer sends after one that is
  held waits behind it, ahead or not (it may build on it). A prepare, a
  commit or a state checksum from that peer that names a block held on
  that connection waits behind it too: handled at once it would be
  dropped, as a message about a block the node does not have is
  (`recv_prepare`, `recv_commit`: the node keeps no votes for blocks it
  does not have), and a peer sends it once. View changes, CFT messages
  and whatever names no held block are never held. A block of a peer
  that has nothing held, and that is not ahead, is taken at once whatever
  waits on other connections: a fork that is not ahead is followed
  meanwhile, and one block dated in 2106 stops nobody but the connection
  that sent it. The same block from two peers waits on each connection
  (the bytes are kept once); the second copy is then a block the node
  has. At most 256 entries and 32 MiB wait on a connection (`HELD_MAX`,
  `HELD_BYTES_MAX`); past either that connection is refused ("a block
  dated too far ahead of this node's clock is not held") and dropped, as
  for any refusal. A connection that closes takes its queue with it.

  `Node::next_deadline` includes the moment the earliest block that is
  waited for is 30 s ahead; `Node::on_deadline`, and `Node::recv` before
  it handles a message, take what waits no longer (`take_held`): on each
  connection the first block once it is not ahead, then what waited
  behind it up to the next block that is ahead, in the order of arrival
  over all connections, each through the path of a block or message
  received now. One that is refused then is refused as on arrival: its
  connection is dropped, no other.

  A snapshot from a peer moves the head and the irreversible mark
  without its block coming through this door. It is not held: while the
  block it lands on is dated ahead, `recv_snapshot_verify` refuses the
  snapshot before it is applied, and `recv_block_header` refuses a header
  of the fast-forward that is dated ahead ("the block is dated too far
  ahead of this node's clock"); the connection is dropped and the
  transfer is offered again when the peer connects again. Unchanged: the
  blocks a node has in its database when it starts, a delta join, a
  snapshot file an operator loads, replay and `psitest`.

*SendFastForward*, *SendSnapshot*, *ReceiveFastForward* and
*ReceiveSnapshot* are in `snapshot.rs` since T26: see "Snapshots" below.

## Snapshots (plan T26)

(Branch `rust-node-snapshot`, merged at `6782456b2`; this section is that branch's, as its worker wrote it. Its runs were made before the merge, with the binary of the sync branch and the live build tree; what was run again after the merge is in "Results of the snapshot merge".)

Added after the first milestone, on branch `rust-node-snapshot`. Everything
below was compared with the C++ `psinode` and `psibase` 0.29.0 of
`<home>/psibase-cpp-reference`, live or through the capture of
`../psinode-difftest` (`/tmp/psinode-rs-fixtures-full`), unless it says
"from reading".

### What a snapshot is, and the two ways one arrives

A snapshot is the `service` and `native` databases at a block whose state
checksum (`StateChecksum`: the two `KvMerkle` roots) the producers signed,
with the signatures, and with enough block headers to get from a producer
set the receiver trusts to the producer set that signed.

* **As a file** (`psibase create-snapshot`, a wasm program the C++ `psitest`
  runs on a stopped node's directory): all rows, then block log rows that
  are header-only blocks (the start, the committed block and the end of
  every consensus change; or the whole log with `--blocks`), their block
  proofs, the block data rows (BFT irreversibility proofs), and a footer
  with the checksum and the signatures. Loaded by `psibase load-snapshot`,
  another wasm program. **`psitest` is not ported, so the Rust node has a
  native loader**: `psinode-rs-load-snapshot DATABASE SNAPSHOT-FILE` (a
  second binary of this crate, `src/bin/`; judgment call 1 below), which
  is `load-snapshot.cpp` and `LightValidator.hpp` function for function
  (`src/load_snapshot.rs`). Creating a file stays with the C++ tool, which
  reads a Rust node's directory.
* **Between peers.** A node whose block log does not reach back to what a
  peer has (it started from a snapshot itself) sends the peer the headers,
  the rows in parts and the signatures. The states are in `src/snapshot.rs`,
  the objects in `../psinode-native/src/fork_db_snapshot.rs`.

### The connection states (`src/snapshot.rs`)

`ConnectionState` has the C++'s six alternatives. What the four new ones
own in the C++ (`unique_ptr`s) is in `Node::snapshot`, by peer.

| State | Entered | Does | Left |
|---|---|---|---|
| *SendFastForward* `{block_num}` | a hello that is committed and below this node's block log start, while in *Start* (`blocknet.hpp:467-479`); or this node loads a snapshot while the peer is *Ready* and has not been sent that block, is receiving headers that end before it, or is receiving an older snapshot (`adjust_peer_for_snapshot`, `:1246-1315`) | one `BlockHeaderMessage` per write: the next block after `block_num` that starts, commits or ends a consensus change (`get_next_light_header_num`), up to the last snapshot this node can send (`get_last_snapshot_id`: its own checksum with a weak threshold of signatures). The header is the block without its transactions, with its signature and `auxConsensusData` | no header left: *SendSnapshot* |
| *SendSnapshot* `{block_id}` | from *SendFastForward* | one `SnapshotPartMessage` per write (`SnapshotSender::next`: about a mebibyte of rows, `service` then `native`, key ranges `[low, high)`, an empty `high` ends a database) | the last part written: `SnapshotVerifyMessage` (the `SnapshotRow`'s checksum and signatures), and the connection is *Ready* at the snapshot block |
| *ReceiveFastForward* | a `BlockHeaderMessage` above the commit index, in any state but the two receive states (`start_receive_fast_forward`, `:1193-1212`); a `LightHeaderState` is made at the committed block | each header: `LightHeaderState::push` (the checks below); stored in the block log of a revision that is not the head | a `SnapshotPartMessage`: *ReceiveSnapshot* |
| *ReceiveSnapshot* `{block_id}` | a `SnapshotPartMessage` (there may have been no header) | each part: "Unexpected snapshot blockId", then `SnapshotLoader::add` | `SnapshotVerifyMessage`: verified and applied (*Ready* at the snapshot block; every other peer adjusted; `do_gc`; `switch_fork`), or ignored ("in the past", "its state is already known"); a header above the snapshot block: back to *ReceiveFastForward* with the same validator |

Any error in a handler disconnects the peer (the rule of `routing_base`),
and the validator, the loader and everything they wrote go with the
connection: the rows of a snapshot are written to a revision of their own
and become the node's head only in `apply_snapshot`, after every check.
(Two kinds of node-local rows are written before that, as in the C++:
`ConsensusChangeRow`s and `BlockDataRow`s of the headers. They stay after
a refused transfer.)

### What is checked, and where (in the order of the C++)

**Light headers** (`LightHeaderState::push`, `ForkDb.hpp:567-620`):

1. a header at or below the validator's block is skipped;
2. `newConsensus` while a change is pending: "a change of consensus is
   pending" (the C++: "Already in joint consensus"), and one that changes
   both sides or has a claim under no verify service of it
   (`doc/consensus/header-v2.md`, L5 and L6);
   a change of verify services must come with their code
   (`BlockAuthState::next`: "code must be provided when changing auth
   services");
3. `sha256(JointConsensus)`, as the headers so far imply it, must be the
   header's `consensusState`: "consensus state does not match". This is
   what ties what one header announces to what the next one's producers
   signed;
4. a header whose `commitNum` reaches the start of the pending change ends
   it and is verified by `light_verify`: under CFT the block signature, by
   the producer's key in the current set, in the current auth state
   ("X is not a producer at block ..."; no check at all while the set is
   empty); under BFT the `BlockConfirm` in `auxConsensusData` must name a
   block that was seen since the change started ("Missing committed
   block") and hold a threshold of commits of the current set and of the
   next set (`verifyMsig`, with its flaw: "In the C++", 1).

**The snapshot** (`apply_snapshot`, `ForkDb.hpp:1369-1447`): "Incomplete
snapshot" (both key ranges whole); for every signature "Not a producer X"
(account and key of the validated set), "Producers must be in order", the
verify service; "Not enough signatures on snapshot" (weak threshold: 1
under CFT, `ceil(n/3)` under BFT); "State checksum does not match" (the
`KvMerkle` roots of the rows received against the signed checksum);
"Snapshot holds limits no block could have written: " and the words of
the check (not of the native node program written in C++: the two rows
of limits of the state, those for services and those for proofs, by the
check of a service's write of such a row, and the limits for proofs the
consensus of its status row announces, in office and pending, by the
rule of a header; `fork_db::verify_state_limits`); "Invalid status row in
snapshot"; "Wrong id in snapshot" (the head of the loaded state must be
the block the parts named).

**A file** (`load_snapshot`, in the order of `load-snapshot.cpp`): the
header ("Not a snapshot file", "Unexpected snapshot version"); the row
loop ("Unexpected database id: N", "Databases are in the wrong order",
"wrong key size in blockLog", "read" for a file that ends inside a row);
"Snapshot checksum failed" (the roots of the rows read against the
footer's checksum); "Missing status row"; the chain ("Snapshot is for a
different chain" for an existing database; for a new one the block log
must start at the chain id's block: "Snapshot cannot be loaded in a new
database", "Snapshot chainId is inconsistent with block log"); the state
against its own head (`verifyState`: "Head block id does not match
header", "Consensus state does not match block header", "Auth services in
chain state do not match block header"); "Snapshot holds limits no block
could have written: " and the words of the check (the same function as
for a peer's snapshot, above); the producer chain
(`verifyHeaders`, `LightValidator::push`: every block of the block log
below the head, in order: "Blocks must be added in order", "Already in
joint consensus", "consensus state does not match", and at the end of a
change the proof under the *old* producers: CFT the block signature, BFT
"BFT requires auxConsensusData to prove irreversibility", "Not enough
confirmations", "Confirmations must be ordered by producer", "Missing
commits", "Block N not known"; a signature that fails is "Signature
verification failed: <the verify service's words>"); "Verification of
current producers failed" (the set the headers arrive at must be the
state's); the footer's signatures ("Snapshot is not signed", "Snapshot is
not signed by the block producers", "Not enough block producer signatures
on snapshot"). Nothing is written to the store before the last check: the
rows go to a session that is dropped on a refusal, the node-local rows are
collected and written in one batch at the end.

The file loader is stricter than the node in two places, as in the C++:
BFT commits must be in strictly ascending producer order (the tool
advances `prevAccount`; the node's `verifyMsig` does not), and a weak
threshold under BFT is `n/3 + 1` in the tool and `ceil(n/3)` in the node.

### What a loaded node is

After either way of loading: the head, the irreversible block and the
only block of the best chain are the snapshot block; its revision is
stored under its id and is the store's head; the block log holds the
consensus-change headers (and, from a `--blocks` file, the blocks);
`LogTruncateRow.start` is the snapshot block (from a file: the start of
the run of blocks that ends at the head); the `SnapshotRow` of the block
holds the checksum and the signatures, so `get_last_snapshot_id` names it
and the node can serve it at once. The node then says hello with that
block as committed; a peer that has it sends the next block. Restarting
reads the same (`ForkDb::new`): tested offline and live.

`LogTruncateRow` has exactly three uses, all ported: read when the fork
database is made, written by `apply_snapshot` and by the file loader, and
compared with a peer's committed hello to decide that the peer needs a
snapshot.

### Results, by acceptance item

Live runs of 2026-12-02 (`live/sync_live.py`), each one chain in a new
`/tmp/psinode-rs-snap-*` directory, every node on a unix socket; logs and
reports of the runs are in `/tmp/psinode-rs-snap-build/keep/` on the
machine that ran them. `snapshot`: two runs, 64 checks each, 0 failed (the
first had a script mistake in the `--blocks` part, so the second is the
record). `snapshot-cluster`: 34 checks, 0 failed, in the run with the final
script (before it: one run stopped by a script mistake, one whose create
comparison was wrong about what C++ nodes hold, see (create), and one in
which a C++ producer did not start: "Invalid zip" reading the build tree's
packages, nothing of ours). Offline: `tests/snapshot.rs`, 8 tests, with the
full capture.

**(file) passed.** A C++ producer with a key, a signed checkpoint every
second, accounts created about every second and a key rotation at block
110 (so the file's block log has five headers: two consensus changes);
stopped at block 220; `psibase create-snapshot` of its directory: the
snapshot is of block 219 (1,198 `service` rows, 319 `native` rows, 5 block
log rows, 3 proofs, checksum and one signature; 38,167,911 bytes).

| Compared | Result |
|---|---|
| what `psinode-rs-load-snapshot` and the C++ `psibase load-snapshot` write when they load it into new directories | the same four lines ("Verified signature", "Snapshot successfully loaded", chain id, head id), exit 0 |
| the loaded state: `service`, `native`, block log and block proofs of the Rust directory (`--dump-state`) against the C++ directory (`state-dump` under the C++ `psitest`) | 1,525 rows equal, files byte-identical (38,167,652 bytes) |
| the same for the file made with `--blocks` | 1,953 rows equal (218 blocks, 218 proofs), byte-identical (75,667,157 bytes) |
| the Rust node started on that directory (`rsf`), peer the C++ producer | synced from block 220 on and followed: 70 s of samples, at most 1 block behind; ended on the producer's last block (315); 96 block ids equal to the ids the producer logged; state at the end 1,687 rows byte-identical to the producer's; 79 signed state checksums verified, no consensus failure (run 1: block 312, 93 ids, 78) |
| 14 damaged files, each given to both programs, each into a new directory | every one refused by both, with the same lines on stderr and the same exit status; the Rust directory is empty afterwards (head 1, no rows) |
| a refused file over a database that holds the good snapshot | refused; the database is byte for byte what it was |

The damaged files and what both programs say:

| File | Both say |
|---|---|
| one bit of the state signature | "Signature verification failed: service 'verify-k1' aborted with message: signature invalid", "Snapshot is not signed by the block producers" |
| one bit of a `service` row; of a `native` row | "Snapshot checksum failed" |
| the tail cut inside the last row; inside a `service` row | "read" (the C++ tester: "tester wasm asserted: read") |
| the signatures cut off | "Snapshot is not signed" |
| the whole footer cut off | "Warning: snapshot does not include a checksum", "Snapshot is not signed" |
| a producer set that does not chain: each of the five headers removed in turn (blocks 2, 12, 14, 111, 113) | "Snapshot cannot be loaded in a new database"; "consensus state does not match"; "Already in joint consensus"; "consensus state does not match"; "Verification of current producers failed" |
| every header removed | "Snapshot cannot be loaded in a new database" |
| one bit of the signature of the header that ends the key rotation (block 113) | "Signature verification failed: service 'verify-k1' aborted with message: signature invalid" |
| (`snapshot-cluster`) one bit of the BFT irreversibility proof | the same "Signature verification failed: ..." |

In `snapshot-cluster` the chain went CFT `[a,b,c]`, BFT `[a,b,c,d]`, CFT
`[a,b,c]`: the file (snapshot of block 40; 7 headers, 4 proofs, one block
data row with the `BlockConfirm`, three signatures) is loaded by both
programs with the same lines and the same 1,052 rows.

Offline (`snapshot_files_with_their_replicated_chunks_load_into_an_empty_database`,
`corrupted_snapshot_files_...`; the first was named
`cpp_snapshot_files_load_into_an_empty_database` when these numbers were
taken, and read `g`'s files too): the capture's five snapshot files; four
load with the file's rows as the state (951 + 306 and 854 + 124 rows), the
fork database starts at the file's head, and for the file the capture's
C++ node `e` was loaded from, the node-local rows (snapshot row, three
consensus changes, block data, log start: 7 rows) are those in `e`'s dump;
the fifth (`cluster/c.snapshot`, `--blocks`, BFT history) was refused then
by the C++ program and by the port with the same words; since the C++
`create-snapshot` writes its block data row it loads as the others
("In the C++", 11). 14
corruptions of a capture file, into a new database and over a good one.

**(replay) passed.** `the_recorded_transfer_replays_into_the_receiver`: the
frames C++ node `e` sent C++ node `g` in the capture
(`cluster/relay-g-e.p2pcap`: 7 headers, 22 parts, 1 verify message), fed
to a Rust node with an empty database: it applies the snapshot of block
55; head, irreversible block and log start are `g`'s; 854 `service` and
124 `native` rows equal to `g`'s dump and to the snapshot the C++ made of
`g`'s directory; the 7 node-local rows, the 7 block log rows and the 2
proofs equal `g`'s; it sends back what `g` sent, by type; reopened, the
fork database is at the snapshot.
`the_sender_sends_the_frames_the_cpp_sender_sent`: a Rust node loaded from
the file `e` was loaded from, given what `g` sent, sends 30 snapshot frames
(35,066,785 bytes) that are **byte for byte** the frames `e` sent.
`a_node_that_received_a_snapshot_serves_it`: Rust to Rust, 987 rows and
the node-local rows equal. `a_changed_transfer_is_refused`: 15 changes
(a bit of a row, a row removed, a part withheld, sent twice, of another
database, of another snapshot; a bit of a signature, no signatures, a
signer that is not a producer, another checksum; headers withheld; a bit
of a commit in the BFT proof): each disconnects the peer with the C++
text, the head stays at block 1, nothing of the snapshot is in the head
state, also after a restart.

**(receive) passed.** `rsp`, a Rust node with an empty database whose
peers are C++ node `e` (loaded from the file by the C++ tool, following
the producer) and an empty C++ node: 0.3 s after it started it had loaded
the snapshot of block 219 from `e` (5 headers, 25 parts, 1,517 rows;
"Verifying snapshot with producers: CFT:[a]"), then followed through `e`
(lag at most 1 block), ended on the producer's last block with 96 ids and
1,687 rows equal, 78 signed checksums verified. In `snapshot-cluster`: the
snapshot of block 48, 7 headers (through BFT), 23 parts, 1,039 rows,
producers `CFT:[a,b,c]`.
A Rust node and a C++ node each behind a relay that changes one bit of one
row of the fourth part: both log "State checksum does not match" on the
peer and disconnect it; behind a relay that changes one bit of the
signature: both log "service 'verify-k1' aborted with message: signature
invalid". The Rust nodes reconnected by themselves (2 s), loaded a clean
snapshot (blocks 234 / 235: `e` had newer signed checkpoints by then),
followed, and ended with the producer's state and ids.

**(create) passed, with one thing learned about the C++.** At the end
(checkpoints switched off, six more blocks, everything stopped on one
block) `psibase create-snapshot`, the C++ tool, of every directory:

| Directory | File |
|---|---|
| C++ producer `a`; C++ `e` (loaded from the file) | 38,174,855 bytes, identical |
| Rust `rsg` (followed from genesis), `rsf` and `rss` (started from the snapshot file) | **byte-identical to the producer's** |
| C++ `g` (got its state over p2p from C++ `e`), C++ `h` and `h2` (got it from Rust nodes), the two C++ nodes behind the corrupting relays | 38,174,823 bytes, identical to each other: the producer's file less two block proof rows with an empty value ("In the C++", 12) |
| Rust `rsp` and the two Rust nodes behind the corrupting relays (got their state over p2p) | **byte-identical to C++ `g`'s**; equal to the producer's but for those two rows |

So "byte-identical to the producer's" holds for a Rust node that followed
from genesis and for one that started from a snapshot *file*; a node that
started from a snapshot *over p2p* gives the file a C++ node in that
position gives, which is not the producer's, in C++ as in Rust.
With three producers (`snapshot-cluster`) the signatures a node holds for
a checkpoint also depend on where it sits, between C++ nodes too: the
producer and nodes with two producers as peers hold all three (in the
order they arrived: C++ `e`'s file and producer `b`'s differ only in that
order), nodes with one way to the producers hold one (C++ `g`, `h`, `h2`).
There: `rsg` and `rsf` (peers `b`, `c`) byte-identical to C++ `e`'s
(36,053,018 bytes); `rsp` byte-identical to C++ `g`, `h`, `h2`
(36,052,628); `rss` (from the file, one producer peer) has every row of
the producer's file and one of its three signatures (36,052,660; no C++
node sat in that position). Why a C++ node passes on only one producer's
signature to a peer behind it was not analysed (seen in `e`'s log: the
other two are sent to the peers that are producers, not to `g`).

**(serve) passed, by dialling.** The protocol does not care who dialled:
the node that finds the peer's committed hello below its block log start
sends. Two C++ nodes with empty databases, each with a Rust node as its
only peer (the Rust node dials it):

| C++ node | Served by | Result |
|---|---|---|
| `h` | `rss`: loaded from the snapshot file (so its block log starts there), following the producer | `h` logs "Receiving snapshot from peer", "Verifying snapshot with producers: CFT:[a]"; `rss` sent 5 headers, 25 parts, 1,517 rows; `h` then got every block through `rss`, ended on the producer's last block, state 1,687 rows byte-identical to the producer's, nothing above info in its log, and `create-snapshot` of its directory is the file of the C++ node served by a C++ node |
| `h2` | `rsp`: itself just loaded over p2p; `h2` was connected before that (the `h` of `test_snapshot.py`) | the same |

In `snapshot-cluster` (7 headers with the BFT proof, 23 parts) the
same two, with the same results (1,109 rows). Not done on that branch: a
C++ node that connects *to* the Rust node, and a Rust producer; neither is
needed for serving. Both were run later: a C++ node that dials in is
served a snapshot ("Peers through services (T20)"), and by a Rust producer
that signed the checkpoint itself ("Production with peers through
services").

**State signatures as a follower.** Unchanged code (`on_state_checksum`,
`on_state_signature` are from T14); what T26 adds is the evidence above
that the rows they keep are the C++'s (create), for nodes that started
from a snapshot too, and that every signed checkpoint after a snapshot is
verified (75 to 79 per node in the `snapshot` run, no mismatch).

**`cargo test`, `cargo clippy`** (offline, from `rust/node/psizam`):
`psinode` 9 unit tests (3 new, of the file loader), `tests/snapshot.rs` 8
(7 print SKIPPED without the capture; with it 12 s), the older 7 + 4;
`psinode-native` 36 (3 new, of `KeyRanges`). `cargo clippy --no-deps
--all-targets -- -D warnings` clean for `psinode`, `psinode-native`,
`psinode-difftest`.

**The existing phases still pass** (rerun after all of the above, with the
final binary): `through` 6 checks (a C++ node synced 70 blocks through the
Rust node, 1,183 rows identical), `bad` 34, `cluster` 17, `single` 37; 0
failed in each.

### Existing files changed for T26

Counted with `git diff --numstat 4319b6a73` at the end (added / removed):

| File | + / - | What |
|---|---|---|
| `src/blocknet.rs` | 32 / 32 | four `ConnectionState` variants; the arms for them in `async_send_next`, `blocknet_on_fork_switch`, `update_last_received` (each marked `T26`); the hello branch that used to say "cannot send" calls `start_send_fast_forward`; the three stub handlers removed (they are in `snapshot.rs`); `peer_index`, `async_send_next`, `reset_producers` are `pub(crate)`; `consensus_disconnect` forgets the peer's snapshot state |
| `src/bft.rs` | 18 / 2 | `verify_msig` is also a free function over a `ForkDb` (the method calls it): `light_verify` runs while the node is borrowed |
| `src/node.rs` | 4 / 0 | the field `Node::snapshot` |
| `src/status.rs` | 9 / 1 | `logStart` and `snapshot` in the status JSON |
| `src/lib.rs` | 5 / 1 | the two modules |
| `Cargo.toml` | 3 / 0 | `flate2` |
| `live/sync_live.py` | 887 / 3 | the phases `snapshot` and `snapshot-cluster` and their options; nothing of the other phases changed |
| `../psinode-native/src/fork_db.rs` | 10 / 0 | the `mod` declaration and re-exports |
| `../psinode-difftest/src/bin/ws_relay.rs` | 44 / 3 | `--corrupt part@N`, `snapsig@0` |
| `../psinode-vm/Cargo.lock` | 1 / 0 | `flate2` under `psinode` |
| `NOTES.md`, `PROGRESS.md`, `../psinode-native/NOTES.md` | | notes |

New files: `src/snapshot.rs`, `src/load_snapshot.rs`,
`src/bin/psinode-rs-load-snapshot.rs`, `tests/snapshot.rs`,
`../psinode-native/src/fork_db_snapshot.rs`. `main.rs`, `options.rs`,
`run.rs` and `logger.rs` are untouched. No defect was found in an
existing crate; nothing in one was "fixed".

### Judgment calls

1. **The file loader is a tool binary, not a mode of `psinode-rs`**:
   `psinode-rs-load-snapshot`, in this crate's `src/bin/`. The C++ offers
   it as a separate program too; and it keeps `main.rs` / `options.rs`,
   which another branch is restructuring, untouched. It opens the database
   itself (1 GiB cache sizes, as `run::open_database`), keeps compiled
   verify services in `<database>/native-aot-rs` (`--artifacts DIR|none`).
   It writes the C++ program's lines to stderr and exits 0, 1 (refused) or
   2 (usage). `-` reads standard input; gzip is recognised by the first
   byte, as the C++ does.
2. **`flate2` is a new dependency of `psinode`** (a snapshot file may be
   gzip). It was in the node workspace's lock file already
   (`psinode-difftest`); the lock file gained one line.
3. **The snapshot states keep their objects in `Node::snapshot`**, by peer,
   instead of inside the enum, so `ConnectionState` stays `Clone` and the
   existing code that copies it out did not have to change.
4. **`fork_db_snapshot.rs` is a child module of `fork_db`** (`#[path]`), so
   the snapshot members of `ForkDb` are in a file of their own without
   opening the class's private fields to the crate.
5. **Uninitialized values of the C++ loader are zero / the right value
   here**: `LightValidator::stateHash` (the hash of the empty consensus;
   the C++ reads it uninitialized if the first block of the file does not
   announce a consensus, which a boot block always does), and the
   `StateChecksum` a file's rows are hashed into (zero for a database the
   file never leaves; the C++ compares whatever was on the stack). "In the
   C++", 16.
6. **Two log lines and two status members are Rust only**: "Loaded
   snapshot from peer N: ...", "Sent snapshot to peer N" (info, channel
   `consensus`); `logStart` and `snapshot{...}` in the status JSON.
7. **`ws-relay` gained `--corrupt part@N` and `snapsig@0`** (test tooling).
8. **A second live phase, `snapshot-cluster`**, was added beside `snapshot`
   because `test_snapshot.py`'s chain (CFT, BFT, CFT) and a chain of a few
   hundred blocks with one producer do not fit one time limit.
9. **A signature whose claim names no service** in a file's footer: the
   C++ runs the null service and fails; here it is refused with a text of
   its own ("unknown service account: "). Not compared.
10. **`keyId`** ("Good signature from unverified key ...") prints the
    SHA-256 of the claim's key; the C++ prints the fingerprint of the
    SubjectPublicKeyInfo, or the claim as JSON for a key type it does not
    know. Not compared (no file in any run had such a signature).

### Not verified

* **Serving to a C++ node that connects *to* the Rust node** (on this
  branch; verified since T20, "Peers through services (T20)"). The Rust
  node had no listener; in every test it dialled the C++ node it served.
  The protocol is symmetric after the WebSocket upgrade, and the sender
  never depends on who dialled, so nothing is expected to change; but it
  was not run.
* (Done since, with T23: a Rust producer signs state checksums; C++ nodes
  verified every one of them and `create-snapshot` of a Rust producer's
  directory is byte-identical to that of its C++ followers'.
  "Production".)
* **A snapshot taken while the chain is in joint consensus** (the sender
  then sends every header after the change started;
  `prevAuthServices` of the loaded node): from reading; no run produced
  one. The file loader's `writePrevAuthServices` is ported as
  `set_prev_auth_services` (the whole tree is replaced, where the C++
  writes rows over what is there).
* **A node that is behind a truncated log but not empty** (`../psinode-native/NOTES.md`,
  "In the C++", 10): from reading.
* **Snapshots larger than memory.** The file loader reads the file whole;
  a part is a message in memory, as in the C++. The largest in any run was
  38 MB.
* **`adjust_peer_for_snapshot` for peers in the send or receive states**
  (a node that loads a snapshot while it is sending an older one, or
  receiving one from a second peer): from reading. The *Start* and *Ready*
  cases ran live.
* **BFT with a weak threshold above 1 at the snapshot block**: every
  snapshot in a run was signed under CFT (the chains that went through BFT
  were back in CFT at the snapshot); BFT irreversibility proofs on the way
  were verified, live and offline.
* x86-64, Linux, TCP, TLS: as for the rest of the node.

## What a node that does not produce sends

Observed equal, by message type and count, to what C++ node `b` (not a
producer) sent in the recording of the same traffic
(`follower_of_a_single_producer`):

| Message | When |
|---|---|
| `InitMessage` | on connect (`peer_manager.rs`) |
| the two `x-peers` service messages | on connect (the link) |
| `HelloRequest` | the stream described above; one message when the head is committed |
| `RequestRoutesMessage` | to every peer whenever the producer pair changes (`on_producer_change`) |
| `RouteUpdateMessage` | to a new peer for every selected route; to every peer when a route is selected, changes or is lost (a retraction has an infinite metric). Never for itself |
| `RouteSeqnoRequest` | to every peer when the last feasible route to a producer is lost; forwarded toward the producer otherwise |
| `StateChecksumMessage` | every one received whose signature is new: to **every** peer, the sender included, after the block |
| `RoutingEnvelope` | forwarded along the selected route if its content is a confirm, a vote request or response, a prepare, a commit (signature verified first; prepare and commit after the block), or a state checksum; and a `WasmProducerMessage` (a service's message for the producers: signature verified first, forwarded at once, never back to the peer it came from; the C++ node's twin forwards it the same way). Anything else in an envelope is not forwarded ("Wrong message type") |
| `BlockMessage` | to a ready peer that is behind |
| `BlockHeaderMessage`, `SnapshotPartMessage`, `SnapshotVerifyMessage` (T26) | to a peer whose committed hello is below this node's block log start (only a node that itself started from a snapshot has one), and to every ready peer when this node loads a snapshot: the consensus-change headers up to the last signed snapshot, its rows, its signatures |
| `PrepareMessage`, `CommitMessage` | those held for a block, to a peer when it gets or sends that block (`post_send_block`) |
| `ViewChangeMessage` | each one received that is new or better: to every peer; all stored ones to a peer on connect (under BFT) and on `RequestViewMessage` |
| `RequestViewMessage` | to every peer when BFT starts or the producer sets change |

It never sends a confirm, a vote, a prepare, a commit or a view change of
its own, a state checksum of its own, or a route to itself.

## How the C++ configuration is observed

(`psinode-options/capture/config_check.py`. "`psinode-rs` prints" is the
binary with `PSINODE_RS_PRINT_CONFIG=1`.)

There is no option of `psinode` that checks a configuration and exits. So:

* **Refused**: the C++ prints a message and exits with status 1 before it
  opens a database. A logger configuration that is refused is reported by
  Boost.Log's default sink on standard output; the check takes the message
  from there.
* **Accepted**: the node starts. The check asks x-admin for `GET /config`
  over the unix socket: the `host` object of the configuration document
  with x-admin's own three members (`p2p`, `hosts`, `peers`) beside it,
  which are compared with what x-admin's rules make of the `service`
  object `psinode-rs` prints (the rules are in the check,
  `xadmin_view`, from `packages/local/XAdmin/src/XAdmin.cpp:636-700`); the
  same rules are `options::AdminOptions` now, which is what gives the node
  its peers).
  The options that are not in the document are compared where the node's
  log shows them: `Mounting <host> at <mount>`, `Storage engine=psitri.big
  sync=<database-sync>`, `may grow to <N> MiB (database-max-size)`.
* **The node answers only for the host names it was given.** An entry that
  gives none gets `--host psibase.localhost` (both programs do); `-l
  db/sock` is added unless the entry lists the socket itself.
* **Accepted, and then the node fails** (a mount path that is not rooted, a
  TLS file that is not there, 2^64 − 1 service threads, `--debug-services`
  in this build): the options were read; what fails is a later subsystem.
  The entry names the text the C++ logs; `psinode-rs` reads the
  options, has none of those subsystems, and reports the options as not
  implemented.
* **Rewrites**: `PUT /config` on x-admin (which turns its body into the
  document and writes the `HostConfigRow`), or `POST /native/admin/keys`;
  then the file the node wrote is read. `psinode-config-tool` is given the
  same document (the check does x-admin's transformation,
  `xadmin_document`) or the same keys, in the same directory, on the file
  the node started with.

Not observable this way, and so compared only by reading the code:
`proof-timeout-ms`, `max-websockets`, `socket-lag-budget`, `ui-events`,
`transaction-traces`, the `usage-*` options, `database-min-free-space`,
`database-template`, `passphrase-file`, `key` (the keys are compared in
`rust/node/psinode-prover`'s check through `/native/admin/keys`). For these the
check shows that both programs accept and refuse the same values with the
same messages; that the accepted value means the same is from the code.

## Results of the option check against the C++ node (run of 2026-12-02, `../psinode-options/fixtures/config-check.json`)

This run was made on branch `rust-node`, when `psinode-rs` was the program
that printed its configuration. The code it ran is the library the node's
binary now calls, and the binary prints the same object for
`PSINODE_RS_PRINT_CONFIG=1`; what was run again after the integration is in
"Results of the integration", item 5. "`psinode-rs` accepts" below means
"reads the options without an error"; whether the node then acts on an
option is "The binary", above.

No check failed. The corpus (`capture/config_corpus.py`) has 301 command
lines and config files and 125 changes of a running node's configuration.

**`--help`, `-h`, `--version`, `-V`**: the same text, on the same stream
(standard error), with the same exit status (1). 33 options, the same
names, value names, defaults and descriptions; no difference.

**Accepting and refusing**, 301 entries, the two programs agree on all:

| Entries | | Outcome |
|---|---|---|
| 59 | every option on the command line with a value that is not its default, in the forms it takes | 160 accepted by both in all |
| 28 | how a command line is read: prefixes, grouping, `=`, missing values, repeated options, unknown and positional arguments, `--` | |
| 35 + 28 + 10 | every option in the config file; the file's syntax (comments, quotes, escapes, `$VAR`, sections, CRLF, no final newline, an empty file, bytes that are not UTF-8, a config path that is a directory); command line and file together | |
| 61 | loggers: the documented examples, every sink type, every attribute, filters, formats, and 39 that are refused | |
| 53 + 14 | values that are refused, on the command line and in the file | 122 refused by both in all |
| 6 + 2 + 4 + 1 | the config files the repository uses (`config.in`, the Python harness's with its variations, the capture script's arguments); no config file (the template); environment variables; `--help` with an error | |

Of the 179 that the C++ option reader takes, 160 start a node; 15 are then
refused by x-admin because they carry a service option it does not know
(an unknown `--option`, a positional argument, an unknown config key);
4 fail in a subsystem when the node starts: a mount path that is not
rooted (2), a TLS file that is not there (1), `--service-threads -1` (1,
"vector": the node cannot make 2^64 − 1 threads). `psinode-rs` accepts
those 19: it reads options and starts nothing.

**The message**, when both refuse (122): the same text for 120. One is
OpenSSL's text for a key that does not parse (`openssl error:
error:1E08010C:DECODER routines::unsupported` against `invalid key:
malformed DER`); one is `--help` together with an error, where both print
the help.

**The effective configuration**, when both run (160):

| Compared | Equal |
|---|---|
| the `host` object of the configuration document (producer, PKCS #11 modules, every listen entry, TLS files, HTTP timeout, service threads, every logger with its type, filter, format and options) | 160 of 160 |
| `p2p`, `hosts`, `peers` as x-admin derives them from `service.argv` and `service.config` | 160 of 160 |
| mounts, from the node's log | 160 of 160 |
| `database-sync`, from the node's log | 148 of 148 (the entries whose logger shows the line) |
| `database-max-size`, from the node's log | 5 of 5 (the entries that set it) |

**Config files rewritten by the C++ node**, compared byte for byte with
`psinode-config-tool` on the same file and change: **83 of 83 identical**.

| Started from | Changes | Identical |
|---|---|---|
| `share/psibase/config.in` | written back unchanged; producer set and removed; service threads; HTTP timeout set (seconds, milliseconds) and removed; a listener added; hosts, peers, p2p; a logger's filter and format; a file logger added; the console logger removed and another added; TLS files; several at once | 15 |
| the Python harness's config | the same | 15 |
| a file with comments, disabled keys, trailing comments, odd spacing, repeated keys and two loggers | the same, and: a listener removed, the file logger changed, the file logger removed | 18 |
| the harness's config | 29 documents with unusual members: numbers as strings, an unknown member, IPv6 and HTTPS and several unix listeners, a negative and a zero timeout, logger names with dots, spaces and brackets, formats and filters with quotes, `#`, `$`, backslashes and a line break, hosts with such characters | 29 |
| each of the three | one key added, three keys added (`POST /native/admin/keys`) | 6 |

**Documents the C++ node refuses** (40: a member missing, a wrong type, a
number out of range, a bad listen entry, a bad logger): refused by both;
the text is the same for 35. The 5 others are refused by PSIO itself, whose
C++ and Rust implementations word them differently (`integer is not a
canonical in-range decimal` / `integer has a fraction or exponent`;
`expected a number` / `expected an integer`, `expected a number, found a
string`; `AccountNumber: not an account name` / `text form rejected the
value`).

Two changes are recorded as notes, not comparisons: `service_threads =
2^60` is accepted by the C++ node, which then dies applying it and does
not rewrite its file; a `hosts` list with a number is refused by x-admin
before the node sees a document.

**Offline**: the 301 entries and the 123 recorded changes are replayed
through the library against what the C++ did, with the same counts
(`cargo test -p psinode-options`, from `rust/`), and the 301 entries through
the node's binary (`cargo test -p psinode --test cli`, from
`rust/node/psizam`).

## What differs from the C++ in reading the configuration

1. **`psinode-rs` has no subsystem for most options yet** ("The binary"),
   so what a C++ node does with them after reading them is not there:
   mounting, loading the trust files and PKCS #11 modules, the
   secrets file. (Written before the HTTP server and TLS: a node with its
   local services now listens, and fails as the C++ does on a `tls-cert`
   or `tls-key` it cannot use.) The 4 "accepted, then the node fails"
   entries are this: `psinode-rs` reads those options, reports them as not
   implemented, and runs.
2. **Error texts that are not the node's own**: OpenSSL's (keys); PSIO's
   for a document, where its two implementations differ (5 cases above).
   The node's own texts and Boost's are the same.
3. **A logger configuration that is refused** is reported on standard error
   as the bare message. The C++ reports it through Boost.Log's default
   sink, on standard output, as `[time] [thread] [info]    message`. Both
   exit with status 1.
4. **Arguments that are not UTF-8** are read lossily (`U+FFFD`). The C++
   passes bytes through and fails when it writes the configuration document
   if one ends up there. For the config file this is reproduced (a value
   that is not UTF-8 in a service option, a logger, `listen`,
   `pkcs11-module` or a TLS option is "json: string is not valid UTF-8");
   for the command line it is not.
5. **Addresses** in `--listen` are read and written with the system's
   `inet_pton` / `inet_ntop`, as Boost.Asio does on this platform.
   Unverified on another platform, and for scoped IPv6 addresses.
6. **`http-timeout` and sizes with values that wrap 64 bits** follow the
   C++ arithmetic where it is defined (from reading the code; the corpus
   has no such value). A timeout with so many fraction digits that the
   divisor wraps to zero is refused here; the C++ would divide by zero.

## Results of the M1 gate before the integration (branch `rust-node-sync`)

Kept as they were written, for the detail of each item. The binary of
these runs had its own small option parser and logger and was built on the
psitri that could not recover; everything else is the code of today. The
same phases with the integrated binary are in "Results of the
integration". Where this text says `--log-level`, "No configuration file
is read", "the configuration crate of branch `rust-node-cli`" or "SIGKILL
does not recover", that was the state then; items 4 (SIGKILL) and 7.1 are
overtaken.

Live runs of 2026-12-02 (`live/sync_live.py`, psinode 0.29.0), each phase
one chain in a new scratch directory; the outputs are in
`/tmp/psinode-rs-sync-build/keep/` on the machine that ran them. The work
was interrupted once; `PROGRESS.md` says which run was before and which
after. The final binary differs from the one of the first runs in three
places, all found by the runs after the interruption: the link runs on
worker threads ("Threads"), the node drains the event queue while it shuts
down (item 4), and `get_block_id` caches ("In the C++", 10). The numbers
below are of the runs with the final binary unless they say otherwise:
single 35 of 37 checks (the two that failed are in the part that is not
required, item 6), bad 34 of 34, cluster 17 of 17, through 7 of 7. With
the first binary: single 29 of 29 (446 ids, 1,519 rows), bad 33 of 33,
cluster 16 of 16 (99 ids, 56 commits, 1,000 rows). Earlier runs failed on
mistakes in the script (a regular expression for lower-case ids, account
names that do not pack, a check that compared the reconnect behaviour of
the test set-up rather than of the nodes) and showed three real things:
item 5, and the two fixes of items 4 and 6.

**1. Catch-up: passed.** A C++ producer with a signing key and a signed
state checkpoint every second ran the capture's `single` workload (442
steps, 0 failed: accounts, signed transactions, a package install, tokens, a
producer key rotation, the failing transactions and the 114 conformance
cases, then a transfer a second). `rs1` started with an empty database at
C++ head 237 and synced 239 blocks in 28 s (a debug build; 45 s and
74 s in the two earlier runs, on a busier machine); its head had the id the C++ node
logged. At the end (item 2) the state was compared.

**2. Live follow: passed.** 129 samples over 130 s with a transfer
a second: `rs1` was at most 0 blocks behind the C++ head at any sample
(a C++ node that does not produce, `b`, attached the same way: see the
run's output), its irreversible block within 2 of its head. At the end,
with the producer stopped and every node on the producer's last block
(657):

| Compared | `rs1` | `rs2` (stopped and restarted twice) |
|---|---|---|
| block ids equal to the ids the C++ producer logged at the same heights | 656 of 656 | 656 of 656 |
| rows of `service` and `native` equal to the C++ producer's (`state-dump` of its directory by the C++ `psitest` against `--dump-state`) | 1,665 (958 + 707) of 1,665 (958 + 707), files byte-identical | 1,665 (958 + 707) of 1,665 (958 + 707), byte-identical |
| the same rows read from the Rust node's directory by the C++ `psitest` | byte-identical | byte-identical |
| state checksums computed over the whole run / of those, the ones for which a signed checksum of the producer was verified and equal / mismatches | 591 / 367 / 0 | 994 / 388 / 0 |
| blocks rejected, peers disconnected for an error | 0, 0 | 0, 0 |

Every `StateChecksumMessage` is verified against the producer's key by the
chain's verify service and compared with the node's own `KvMerkle` roots
(a mismatch at the weak threshold is a consensus failure and would have
stopped the node): none in any run. The counts differ between "computed"
and "verified" because a restarted node recomputes old checkpoints ("In the
C++", 6) and a node that is catching up receives no signature for blocks
that were checkpointed before it connected.

**3. Cluster: passed.** Four C++ producers `a b c d` (links `a-b`, `b-c`,
`c-d`, `a-c`, `b-d`), a C++ node `f` that does not produce and the Rust node
`rs`, both connected to `a` and `c`. 32 steps, 0 failed. The phases, with
the heads of the first cluster run (the second went the same way, 20 blocks
shorter because the producers changed faster):

| Phase | `rs` head at its start | What happened |
|---|---|---|
| CFT with `a b c` | 35 | joint consensus `CFT:[a]` → `CFT:[a,b,c]` |
| BFT with `a b c d` | 46 | joint consensus, "Switching consensus: BFT", prepares, commits, proofs in blocks |
| BFT, leader `b` stopped | 61 | the others time out; "view change: term=2 leader=c"; blocks of term 2 |
| `b` restarted | 67 | |
| CFT with `a b c` again | 74 | joint consensus `BFT` → `CFT`, "Switching consensus: CFT" |
| CFT, leader `c` stopped (one of the Rust node's two peers) | 83 | an election: term 3; the Rust node keeps trying to reconnect to `c` |
| end | 95 | |

| Compared | Result |
|---|---|
| block ids of `rs` equal to the ids `f` logged at the same heights | 79 of 79 (blocks 2 to 80); first run 99 of 99 |
| last block | 80 on both; first run 100 |
| "Committing block N" lines after the first producer change: `f` against `rs` | the same 53 numbers in the same order; first run 56 |
| when `rs` reached each commit of `f` | worst +0.03 s, mean +0.001 s; first run worst +0.16 s |
| last irreversible block | 78 on both; first run 95 |
| head of `rs` behind the front producer, sampled twice a second | at most 1 block |
| rows of `service` and `native` at the end, `rs` against `f` | 1,000 of 1,000 (868 + 132), files byte-identical |
| messages | 521 received, 389 sent, 0 envelopes (the producers are directly connected); first run 567 received, 375 sent (56 blocks, 162 state checksums, 40 view changes, 27 prepares, 64 route updates, 6 seqno requests, route and view requests) |
| consensus failures, rejected blocks, peers disconnected for an error | 0, 0, 0 |

Envelope forwarding, which the live topology did not need, is covered by
the recorded line `a-b-c-d` (offline, below: 284 envelopes verified and
forwarded).

**4. Kill and restart: SIGTERM passed (after a fix); SIGKILL does not
recover.** *The fix:* a node told to stop while its event queue was full
(mid-sync) or whose peers had just died took 6 s to exit, and in one case
(the stalled connection of item 6, with trace logging on) more than 60 s:
the link's tasks report their end through the event queue, and during
shutdown nobody read it, so `PeerManager::shutdown` ran to its own limit.
The loop now drains the queue while the connections close and gives up on
peers after 2 s. The live script times every stop and fails above 5 s:
5 stops in the single run, the longest 0.14 s; 0.02 s with both peers gone (`--phase through`).


`rs2` got SIGTERM mid-sync (at block 82 of 237), exited with status 0, was
started again, read its stored head ("Read head block" 82), executed
no block at or below it again, and caught up; again mid-follow (at block
349), same. It ends equal to the producer (table above). In the `bad`
phase a node that had stopped on a consensus failure was restarted the same
way. Offline: `restart_resumes_from_the_stored_head` reopens the store at
three points of a sync.

SIGKILL (tried once per single run, four runs): the next start fails, exit
status 1, with

> sal: the store at .../state was not shut down cleanly (or was never
> completely created); recovery requires a read-write open

That is the storage engine (`psitri`'s Rust port has no recovery; the
storage adapter says so at `psinode-storage/src/psitri_storage.rs:1226-1231`).
Nothing was done about it, as instructed. A node killed this way has to be
synced again from an empty directory until the engine can recover.

**5. Bad blocks: the Rust node does what the C++ node does, which for a
changed transaction is to stop.** A relay between the C++ producer and the
node under test changes one block; a Rust node and a C++ node are each put
behind such a relay.

| Change | Both nodes say | Both nodes do | Recovery |
|---|---|---|---|
| one bit of the block signature (same id) | warning on the peer: `service 'verify-k1' aborted with message: signature invalid` | disconnect the peer; the block is not kept | the genuine block on the next connection (the Rust node reconnects by itself; the C++ test node is told to) |
| the header's time (another id) | the same text | the same | the same |
| the header's producer (another id) | warning on the peer: `Invalid producer for block` | the same | the same |
| the last action of a user's transaction (same id, same signature) | warning on the block: `service 'accounts' aborted with message: invalid argument encoding for newaccount: mode out of range`, then `Consensus failure: failed to switch forks, because there is no viable head block`, `Exiting because of consensus failure` | exit with status 1 | started again, both read the block before as their head, take the genuine block and reach the producer's head |
| the block's first transaction (`transact`'s) | `service 'transact' aborted with message: invalid argument encoding for startblock: pssz: record fixed region truncated`, then the same consensus failure | exit with status 1 | the same |

In every case the reason text of the two nodes is the same, the Rust node
accepted no block that is not a block of the producer, and it ended on the
producer's head. "Does not crash" holds for the first three; for the last
two the Rust node exits deliberately, with the C++ node's messages and exit
status. Why that happens, and why it is a defect of the protocol
implementation rather than something to work around here, is "In the C++",
2: the brief says to match the C++, and a Rust node that survived would
have to decide by itself that a block with a valid id is not the block.

**5b. Irreversibility proofs (not asked for; found while porting).** In the
cluster run a second pair of followers sat behind relays that rewrote every
`BlockConfirm` to hold one producer's commit repeated and withheld the bare
prepares and commits. The C++ node advanced its irreversible block on all 8
rewritten proofs, with no complaint in its log, in both cluster runs
(blocks 50 to 57, and 36 to 43); so did the Rust node. "In the C++", 1.

**6. The C++ peers are content: yes.** No C++ node logged anything above
info about the Rust peer in any phase. What the C++ logs do hold above
info, all of it: `shutdown: Socket is not connected` on the `http` channel
(the harness closing HTTP connections); `Broken pipe` on connections that
the *relays* closed (bad phase and the aux relays, the C++ node's relay as
much as the Rust node's); and in the cluster 8 `Wrong message type`, which
is "In the C++", 3, between C++ producers (the Rust node sent no envelope
in that run, and only an envelope can cause it). No C++ node dropped the
Rust peer.

*A C++ node syncing through the Rust node* (not required): it works when
the Rust node makes both connections (`--peer` to the producer and to the
empty C++ node). `--phase through`: the C++ node got 216 blocks from the
Rust node and nothing from anyone else, ended on the producer's last block
with 1,221 rows of `service` and `native` byte-identical to the
producer's, and logged nothing above info. In the single run the same thing was started 435 blocks behind: the C++ node behind `rs3` got 651 blocks, all with the producer's ids, but the script stopped the producer while `rs3` was still 5 blocks from the head, so that run's end-state comparison of the node behind it failed (its two failed checks; the script now waits). It does not work
the other way round on that branch: the Rust node had no listener, so a
C++ node could not connect *to* it (it can since T20). Getting here took two fixes, both found by
this test: the starved writes ("Threads") and "In the C++", 10.

**7. `programs/psinode/tests/cross_engine.py`: cannot drive `psinode-rs`
yet; its checks were run by other means.** The script starts the validator
through the Python harness and then needs from it, in order:

1. the C++ command line and config file: `<binary> <dir> -l <dir>/socket
   --host <name> --host psibase.localhost --p2p`, a `<dir>/config` with
   `mount`, `http-timeout`, `usage-flush-interval` and a `[logger.stderr]`
   section. `psinode-rs` refuses `--host` and `--p2p` and reads no config
   (the configuration crate of branch `rust-node-cli` is where this lands);
2. `GET /native/admin/status` on host `x-admin.<name>` without `startup` in
   the answer: `psinode-rs` answers (any host);
3. `POST /connect` on host `x-peers.<name>` with `{"url": <socket>}`: the
   `x-peers` service, so local services and the HTTP server (plan T18 to
   T20). `--peer` does the same thing from the command line;
4. `get_block_header`: a GraphQL query to the chain's `explorer` service
   over HTTP, to compare headers at equal heights: needs RPC service
   execution over HTTP (T19);
5. `POST /shutdown` on `x-admin`: the same;
6. `psibase create-snapshot <dir> <file>` on the stopped validator's
   directory, compared byte for byte with the producer's: **this works on a
   Rust node's directory today** (the C++ tool reads the Rust store).
   In the single run `psibase create-snapshot` of `rs1`'s and of `rs2`'s directory gave the file it gave for the C++ producer's and for C++ node `b`'s: 38,454,043 bytes, sha256 `c53d5927...`, all four identical. That is the script's final "IDENTICAL".

So the script needs milestone M2 (or a 60-line shim that answers 3 to 5
natively, which would be throwaway). `live/sync_live.py --phase single` is
the same experiment with the calls replaced: connect by option, heads from
the status endpoint, ids from both logs, and both of the script's final
checks (item 6 above, and the row-for-row state dump).

**8. `cargo test`, `cargo clippy`.** Offline, from `rust/node/psizam`:
`psinode` 17 tests (6 unit: routing arithmetic, deferred messages, options;
4 multi-node routing tests ported from `test_shortest_path_routing.cpp`; 7
capture replays that print SKIPPED without a capture), `psinode-native` 33
(9 new, of fork choice). With the capture
(`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`), the 7 replays:

| Test | What it shows |
|---|---|
| `follower_of_a_single_producer` | the frames C++ producer `a` sent C++ node `b`, fed to the Rust node: 207 "New head block" ids equal to `b`'s log, in order; the 204 "Committing block N" equal to `b`'s, in order; the frames sent back equal to `b`'s by type and count (1 hello, 5 route requests, 5 route updates, 192 state checksums; the init is the link's); 192 state checksums computed and 192 verified, as `b`; `native` (306 rows) and `prevAuthServices` equal to `b`'s dump |
| `restart_resumes_from_the_stored_head` | the store reopened after 82, 206 and 329 of 412 frames: the head is the stored one each time, the hello names it, the final head is the C++ chain's (208) |
| `follower_of_a_cluster_on_links_c_b_and_c_a` | both directions of the recorded links `b-c` and `c-a` of the four-producer line: CFT, BFT, CFT, the election (terms 0, 1, 2); head 61, the chain's; irreversible 59; 284 envelopes verified and forwarded, 339 signed messages verified, none dropped; nobody disconnected |
| `follower_of_a_cluster_on_link_b_a` | the same on link `a-b` (head 50, the last block that link carried) |
| `a_proof_of_one_producer_repeated_advances_irreversibility_as_in_the_cpp` | "In the C++", 1: 21 proofs rewritten, 22 prepares and commits withheld, irreversibility advances through the BFT phase |
| `blocks_served_from_the_block_log_are_the_blocks_received` | a second peer with an empty chain is served while the node syncs, its writes completing late: 207 blocks served, 203 of them from the block log, every one byte-identical to the block as it was received |
| `a_block_with_a_changed_transaction_is_refused_when_it_arrives` | With header v2 the header's `trxHash` covers the body: the changed block is refused when it arrives ("block body does not match trxHash"), its peer is dropped, nothing is held under its id, and the genuine block is taken afterwards; the node follows the chain to its end. (Before `trxHash`, "In the C++", 2: the block was kept, rejected at execution, and the chain ended in "invalid block made irreversible by a subsequent block"; the test was `..._ends_in_a_consensus_failure` and asserted that) |

`cargo clippy --no-deps --all-targets -- -D warnings` is clean for
`psinode`, `psinode-native` and `psinode-difftest`.

What the plan's acceptance for T14 and T16 asks and was not done as
written: T14 (a) wants a capture of a *forked* cluster (workload W4 with a
partition); no capture has a fork, so fork switching is tested on synthetic
blocks only. T16 wants the frames the node emits compared with the C++
node's per quiescent interval; they are compared by type and count over the
whole recording, for the one recording of a C++ node that does not produce.
`test_consensus.cpp`'s non-producing cases were not ported as such (they
need the C++ test's mock chain); the capture replays cover the same paths
with real signatures.

## Deviations from the plan, and judgment calls

### Made by the integration (2026-12-02, nobody to ask)

1. **`rust/node/psinode-options` is a crate**, not modules of `rust/node/psinode`:
   see "The crates". The files moved with `git mv`, so their history
   follows them.
2. **The options of `psinode-rs` only are exact-only entries of the ported
   option table** (`OptionDescription::exact_only`, which Boost does not
   have): whole name, no prefix, not in the help, not in the config file.
   The alternatives were a prefix of their own (`--rs-...`), which would
   have renamed what the scripts use, or environment variables, which are
   awkward for `--dump-state`. With this the C++ help is byte-identical and
   the corpus reads the same (tested).
3. **`--status-interval` defaults to 0** (it was 1): a C++ node prints
   nothing on standard output.
4. **`--log-level` is removed**; the log is the config file's loggers. A
   node without a `[logger.*]` section logs nothing, as the C++.
5. **`--peer` goes through a port of x-admin's option reading**
   (`AdminOptions`) instead of being an option of the table, because that
   is where the C++ reads it; so `peer =` in the config file works too, and
   a service option x-admin does not know **stops the node**, as it stops
   the C++ node. (A typo in an option of `psinode-rs` only therefore stops
   the node with "Unknown option: ...", which is what one wants.)
6. **"Not implemented" is a `warning`, one line per option, at start**, for
   options that were given; defaults are not reported. `producer`,
   `passphrase-file` and `database-template` are reported only when not
   empty, `p2p` only when on: with their empty or off value the C++ node
   does what the Rust node does.
7. **The log bridge reads the block and the peer out of the text**
   (`block <num> <id>: ` and `[peer <n>] ` at the start of a record's text
   become the `BlockId` and `PeerId` attributes) instead of the ninety
   logging calls of `psinode`, `psinode-native` and `psinode-net` being
   rewritten to carry attributes. It is one function with a test; the
   replay tests read the raw texts and did not change. If the `log` crate's
   key-value feature is wanted later, the bridge is the only place that
   reads them.
8. **Keys**: checked natively at start (prove, then verify the own claim),
   then unused. I read "keys through `psinode-prover` where the node needs
   to verify" as this; the node's verification of *other* nodes' signatures
   stays with the chain's verify services, which is the consensus rule.
9. **Two log lines of its own about recovery** ("The database was not shut
   down cleanly; recovering it", "The database is recovered"). The C++ says
   nothing. `psinode-storage` got `needs_recovery(path)` for it.
10. **The database is opened with the C++ arguments** (`resize`, 32 MiB
    hints) instead of the sync side's (`Create`, 1 GiB hints).
11. **`psinode-config`'s file logger creates the directories of its file**
    (Boost does): the loggers are configured before the database directory
    exists on a first start.
12. **The live gate's Rust nodes are started as the C++ harness starts a
    C++ node** (its config file with the script's logger section, `-l
    <dir>/socket --host psibase.localhost --p2p`, `--peer`), so every run
    also exercises the config file, the loggers and the "not implemented"
    report (`mount`, `http-timeout`, `usage-flush-interval`, `host`, `p2p`
    in every Rust node's log). The script's regular expressions read one
    line format for both kinds of node.
13. **SIGKILL test**: a new phase `kill` of `live/sync_live.py` instead of
    the old one-kill trial; 5 kills mid-sync and 5 mid-follow per mode, at
    seeded random moments (the seed is in the report), a random 0 to 80 ms
    after a status answer. "Durable head" is asserted as "not behind any
    head the node had reported", for both modes.
14. **`single` is run with `--no-through`** and `through` as its own phase,
    as the sync side's notes recommend (the combined run does not fit one
    time limit on a busy machine).
15. **No new third-party dependency.** `psinode` gained path dependencies on
    `psinode-options`, `psinode-config`, `psinode-prover` (and `serde_json`
    for a test); the node workspace's lock file gained the crates those
    need (`k256`, `p256`, `aes-gcm`, `scrypt` and their dependencies, at the
    versions `rust/Cargo.lock` has, resolved offline).

### Made by the HTTP merge (2026-12-02)

1. **The HTTP server is a part of the loop, not a `Subsystem`**: its state
   executes services and lives on the node thread ("Adding a subsystem to
   the loop").
2. **Its jobs have a queue of their own** (unbounded, as the C++ posts),
   not `NodeHandle::call`: a job takes the HTTP node, not the chain's.
3. **No packages directory, no HTTP server**, with a warning, instead of
   an error: a binary in a build directory still runs (and the offline
   tests of the binary need no installation). `PSINODE_RS_PREFIX` names
   one.
4. **The services' configuration document has no peers**
   (`AdminOptions::without_peers`): otherwise x-peers tries to open the
   connections itself and `x-http::startSession` fails. The price is
   `GET /peers` (empty) until T20.
5. **The Rust node's status targets are `/native/admin/rs/...`**: under
   `/native/` (no service route can collide), a name the C++ does not use,
   and looked at only after every C++ target.
6. **`service-threads` is reported** with its reason; `host`,
   `http-timeout`, `database-template` and plain `listen` are acted on.
   (TLS listeners were reported then; they are opened since
   `claude/rust-node-tls`.)
7. **A configuration change through x-admin is not applied** beyond the
   idle timeout: wiring `on_host_config` to the config file rewriting,
   the loggers and the listeners is its own piece of work with its own
   checks (the rewriting is ready in `psinode-options`).
8. **Shutdown gives requests in flight at most 1 s** (jobs are run until
   none comes for 100 ms), inside the 2 s limit of the whole stop.
9. **The stopped-state HTTP differential compares without a peer on either
   side** (the Rust node is restarted without `--peer` once it has the
   chain): with the peer the C++ node lists the Rust node in `/peers`,
   which is the test's doing. `PSINODE_HTTP_RS_KEEP_PEER=1` keeps it.
10. **The live HTTP comparison uses the corpus section only** (363
    requests, twice): pushing the differential's transactions into a
    running chain through a follower changes the chain, and the limit and
    timeout sections measure the server, not the node; both are in the
    stopped-state run.

### Made for the node (branch `rust-node-sync`)

1. **The consensus and routing modules are in a new crate `rust/node/psinode`,
   not in `psinode-net`, and are not generic over a `Chain` trait.**
   `psinode-net` is a member of `rust/`, whose lock file cannot hold the
   node's wasmtime, so it cannot depend on `psinode-native`; a trait wide
   enough for `ForkDb` (states, producer sets with auth revisions,
   re-entrant commit from inside a fork switch) would have been a second
   interface to keep in step for no user yet. The modules are `impl Node`
   blocks named after the C++ headers, in the plan's `rust/node/psinode` crate
   (5.1). When producers arrive (T24, T25) and the C++ mock-timer tests are
   ported, the trait can be cut along `Node`'s use of `self.chain`.
2. **The node is a synchronous state machine with an action queue**
   (`Node::actions`), driven by `run.rs` or by a test. This is what makes
   the capture replays and the multi-node routing tests possible without
   sockets.
3. **`ForkDb`'s callbacks**: `on_accept_block` is a closure that gets the
   `ForkDb` back (`OnAcceptBlock`), because it commits from inside the fork
   switch; the commit callback of `load_producers` is inside `ForkDb`
   (`on_commit`), because for a node that does not sign it touches only the
   chain; `gc` returns the ids it removed instead of calling back.
4. **Blocks are named by id** between the modules (a `BlockHeaderState` is
   cloned out of the fork database where the C++ holds a pointer).
5. **`--peer`** is the C++ option after all (x-admin's): see "The binary".
6. **Three status interfaces** instead of one: see "The binary".
7. **A bounded outbox** (4,096 messages per peer; the C++ queue has no
   bound): a peer that falls that far behind is disconnected.
8. **Snapshots**: plan T16 says headers and parts are logged and ignored;
   they were until T26 ("Snapshots" below).
9. **The live gate is smaller than the plan's**: a chain of a few hundred
   blocks and two minutes of following (the brief's figures), not 2,000
   blocks and 30 minutes; SIGTERM, not ten SIGKILLs (the store has no
   recovery yet, see results); the load is the capture's workload and a
   transfer a second, not `psibase-load`.
10. **Errors in a completion handler.** The C++ `send_handler` runs
    `async_send_next` with no `try`; an exception there would leave the
    chain thread. Here the peer is disconnected.
11. **`get_connection` for a peer that is gone** is undefined behaviour in
    the C++ (plan R10); here the handler does nothing.
12. **`log` is a new dependency of `psinode-native`** (the fork database
    logs); `tokio`'s `signal` feature is on in `psinode`. Both are in the
    node workspace's lock file already; no package was added to it besides
    the new crate.
13. **`ws-relay` gained a mutate mode** (`--corrupt`), in
    `psinode-difftest`: test tooling.
14. **`psinode-net/src/connection.rs` gained three `log::trace!` lines**
    (target `p2p-link`: each write's start and end with its size, each
    native message read). No behaviour changed; they are what located the
    starved writes ("Threads"). `--log-level trace` shows them; other
    crates' trace output is not shown (the compiler logs every function).
15. **`ForkDb::get_block_id` caches** ids below the commit index ("In the
    C++", 10).


### Made for the configuration (branch `rust-node`)


* **Two crates** for the configuration: `psinode-options` (the options;
  it was the program) and `psinode-config` (config file, loggers, prefix),
  in the `rust/` workspace; no dependency on the VM.
* **`boost::program_options` is ported**, about 700 lines, instead of using
  `clap`: prefixes of option names, the handling of unknown options, the
  order of checks and the texts are the interface, and `clap` has none of
  them the same. No new dependency: `libc` (already in the lock file) for
  `inet_pton` and friends.
* **`psinode-rs` printed the effective configuration as JSON on standard
  output and exited 0.** Nothing in the C++ corresponds to it; now that
  `run` runs a node it is behind `PSINODE_RS_PRINT_CONFIG=1`.
* **`psinode-config-tool`** is a binary of `psinode-options` for the check
  (apply a document, add keys). It is not for installation.
* **The crates' `rust-version` is 1.80**, above the workspace's 1.64.
* **The mount path rule** ("Mounted paths must be rooted") and the other
  start-up failures are left to the tasks that port those subsystems
  instead of being copied into the option reader.

## In the C++ (reproduced as it is, not fixed)

### The node

Most serious first.

1. **An irreversibility proof does not have to hold distinct producers.**
   `verifyMsig` (`bft.hpp:153-174`) means to require ascending producer
   order ("mostly to guarantee that the producers are unique") but compares
   each producer with `prevAccount`, which is never advanced. A
   `BlockConfirm` (or the `prepares` of a view change) that holds one valid
   signature of one producer `threshold` times passes; and
   `validate_aux_consensus_data` (`:1468-1514`) then calls
   `chain().commit(data.blockNum)` without counting. `auxConsensusData` is
   not covered by the block signature. So whoever relays a BFT block (not
   only its producer) can make a receiving node treat the block named by
   `commitNum` as irreversible on the signature of a single producer: a
   safety failure of BFT for every node that takes its commits from blocks.
   Reproduced here as it is (`bft.rs` `verify_msig`), so that the two nodes
   accept the same blocks. Offline: the test
   `a_proof_of_one_producer_repeated_advances_irreversibility_as_in_the_cpp`
   shows the ported rule accepting such proofs on the captured chain. Live
   against a C++ node: see "Results", 5b. The fix is one line
   (`prevAccount = prod;`) and is a consensus rule change only in the sense
   that blocks no honest producer makes become invalid.
2. **A block with a valid header and signature and a changed transaction
   poisons the receiver until it restarts.** `insert` stores the block under
   its id (which covers the header only, with `trxMerkleRoot`); execution
   then fails ("blockId does not match"), the state is marked invalid, and
   the real block, which has the same id, is "already known" from then on;
   every later block is a child of an invalid block. The node stays at the
   block before for as long as it runs; a restart forgets the bad copy.
   Verified live on both nodes ("Results", 5). The C++ has a TODO about the
   signature variant of this (`ForkDb.hpp:1154`).
   **Closed by header v2** for a changed body: `trxHash` covers it and
   the block is refused when it arrives, before it is stored
   (`replay_capture.rs`,
   `a_block_with_a_changed_transaction_is_refused_when_it_arrives`).
3. **Envelopes that carry a `WasmProducerMessage` or a `ViewChangeMessage`
   are not forwarded** (`shortest_path_routing.hpp:597-642`: no
   `validate_message` overload, so "Wrong message type", a warning). View
   changes are flooded and do not need it; `WasmProducerMessage` is how
   `r-transact` forwards pending transactions between producers
   (`blocknet.hpp:256-280`), and it only ever travels in an envelope, so it
   reaches producers that are direct neighbours and no others. The capture
   of the four-producer line has 32 such warnings on the two middle nodes.
   THE RUST NODE NOW DIFFERS: a relay forwards an envelope with a
   `WasmProducerMessage` toward its destination as it forwards a
   consensus message, after checking its signature, so the message
   reaches every producer there is a route to
   (`recv_routing_envelope`; `tests/consensus_sim/routing.rs`). An
   envelope has no hop limit: the selected routes have no loop (the
   feasibility condition), and such an envelope is besides never sent
   back to the peer it came from. The sender counts the producers of the
   schedule it has no route to (`Stats::producer_messages_unrouted`) and
   says so at most once in ten seconds. A C++ relay in the path
   forwards it too (its twin: `validate_message` in `blocknet.hpp`).
   The plan's 4.8 lists types 35 to 40 and 42 as forwarded; 40 is not.
4. **`ForkDb::insert` leaves a block in `blocks` when making its header
   state throws** (`:840-858`: only the signature check is in the `try`):
   the block is then "already known" with no state. Reproduced.
5. **`bft::set_producers` resets the second view vector when the pending
   producer set equals the old one** (`bft.hpp:481-482`), known to the plan
   (R10). Reproduced. Also: `ProducerSet::operator==` is defaulted and so
   compares the `authState` pointer, which makes two sets with the same
   producers "different" when their auth state objects differ.
6. **After a restart the irreversible block is the oldest block of the
   stored run of revisions**, not the block that was irreversible. The
   constructor walks back from the head while a revision is stored;
   `removeRevisions` keeps every revision that has a snapshot row; with
   state checkpoints on, that is nearly every block since checkpoints began.
   Seen live on both nodes: a C++ node restarted at head 153 logged "Read
   last committed block" for block 13, the Rust node restarted at that head
   reports `irreversible=13`. Both then recompute the state checksum of
   every block in between when the next block commits (the C++ node: 141
   "Calculating state checksum" lines in the second after it started), and
   send their hello stream from the head down to that block. Nothing
   incorrect follows from it, but the node forgets what it had made final,
   and the store keeps a revision per checkpoint forever (nothing in native
   code removes a snapshot row).
7. **The default-constructed `ProducerSet` has no initializer for
   `algorithm`.** It is only safe because every one is made by
   `std::make_shared<ProducerSet>()` or as a member that is
   value-initialized, which zeroes it to `cft`; the consensus code reads it
   for the producer set of a chain that has not booted. Here the default is
   `Cft`.
8. **`shortest_path_routing::sendto(producer, id, msg)`** logs
   `msg.destination` of a message that has none (`:260`); it is never
   instantiated. `isSelected` compares unlike types (plan R10).
9. **A peer that the node has disconnected can still get an exception
   charged to another peer**: `peer_manager::async_send` throws "unknown
   peer" inside whatever handler was running. Not reproduced: a frame for a
   peer that is gone is dropped.

10. **`ForkDb::get_block_id(num)` for a block below the commit index reads
    and unpacks the whole block `num + 1`** to take its `previous`
    (`ForkDb.hpp:925-949`), and `blocknet::on_fork_switch` asks for the
    common ancestor of every ready peer's `last_received` on every new
    head. For a peer that synced from genesis and never sent a block, that
    is block 2, the genesis block (11 MB here): once per peer per block. In
    the Rust debug build it cost 0.3 s a block. **Not reproduced**: the Rust
    `ForkDb` remembers the ids it read below the commit index (they cannot
    change). The answers are the same.

Found by the snapshot work (T26). Those in `ForkDb` itself (the key ranges
of the loader, the order check of `apply_snapshot`, a use after erase, a
snapshot loaded on top of old state) are in `../psinode-native/NOTES.md`,
"In the C++", 7 to 10.

11. **Fixed in the C++ (gofractally/psibase#2505, d8462fb1a9): a snapshot
    file with the whole block log (`create-snapshot --blocks`) of a chain
    that ever left BFT could not be loaded into a new database.**
    `create-snapshot.cpp` wrote block data rows (the `BlockConfirm` that
    proves a change out of BFT) only for the headers it selected itself,
    which it did only without `--blocks`; `load-snapshot` then reached
    the header that ends the change and stopped with "BFT requires
    auxConsensusData to prove irreversibility". Both programs now make
    the walk over the changes either way and write the same rows with
    `--blocks` as without. The capture's `cluster/c.snapshot` has the row
    and loads (`tests/snapshot.rs`,
    `snapshot_files_with_their_replicated_chunks_load_into_an_empty_database`);
    a file without the row is still refused with those words.
12. **A node that got its state over p2p makes a different snapshot file
    than the node it got it from.** `LightHeaderState::push` stores a block
    proof only for a header with a signature (`ForkDb.hpp:606-610`); a node
    that executed the block, and `load-snapshot`, store the proof row also
    when it is empty (a block made while the producer had no key). So
    `create-snapshot` of a p2p-loaded node lacks those rows: 32 bytes for
    two of them in the capture (`c.light.snapshot` 35,060,255 bytes,
    `g.light.snapshot` 35,060,223) and in every live run. Everything else
    is equal, and both files load. Reproduced: a Rust node loaded over p2p
    gives the file a C++ node loaded over p2p gives. SINCE
    gofractally/psibase#3522 THE RUST PROGRAM MAKES NO FILE OF SUCH A NODE
    on a chain whose state names chunks in the file store's replicated
    tier (every chain with pages): a snapshot from a peer carries none of
    their bytes, a snapshot file must hold them all, and the writer
    refuses and names the first chunk the node lacks. A capture made of
    the Rust node keeps that refusal (`cluster/g.create-snapshot.refused.txt`)
    in place of `g`'s two files, and
    `a_node_that_joined_by_a_peers_snapshot_makes_no_file_and_names_the_chunk_it_lacks`
    (`tests/snapshot.rs`) holds it; the two sizes above are of a capture
    from before that.
13. **Of the light headers only the one that ends a consensus change is
    authenticated, and under CFT only by its block signature.** The others
    (the header that announces the change, the one it commits at) are
    stored in the block log as they arrive; what they announce is covered
    by the `consensusState` of the ending header, but their other fields
    and their signatures are not checked by anything. In the capture a
    changed signature of block 43 (of the headers 2..43 a C++ node sent) is
    not noticed and ends up in the receiver's block log; one of block 20 is
    refused (`which_header_signatures_the_light_validator_checks`). Nor is
    the chain of `previous` ids checked. While the producer set is empty
    (the first change of a chain) nothing is verified at all, by design.
14. **One `BlockHeaderMessage` above the commit index puts a connection
    into *ReceiveFastForward* from any state** (`start_receive_fast_forward`,
    `blocknet.hpp:1193-1212`), also from *Ready*; from then on this node
    sends that peer nothing (`async_send_next` has no case for the state)
    until a `SnapshotVerifyMessage` arrives. A peer can stop being served
    blocks this way, and the validator it makes this node build stays for
    the life of the connection. From reading; reproduced as it is.
15. **"Snapshot ignored"** (`blocknet.hpp:1360-1363`): `apply_snapshot`
    returned null after the loader was moved into it; the connection stays
    in *ReceiveSnapshot* with a moved-from loader, and the next part
    dereferences it. Here the loader is gone and a further part
    disconnects the peer. From reading.
16. **`load-snapshot.cpp` and `LightValidator.hpp` read values they never
    set**: `LightValidator::stateHash` for a new database (until a header
    announces a consensus), and the `StateChecksum` the rows are hashed
    into (`serviceRoot` is assigned when the rows leave `service`,
    `nativeRoot` when they leave `native`: a file that ends inside `native`
    compares an unset root with the footer). In the tester's wasm memory
    these are whatever was there. Here: the hash of the empty consensus,
    and zero.
17. **`load-snapshot` and the node disagree about a weak threshold under
    BFT**: `producers.size() / 3 + 1` in the tool (`load-snapshot.cpp:98`),
    `(n + 2) / 3` in `create-snapshot.cpp:293`, in `ProducerSet` and so in
    `apply_snapshot` and `get_last_snapshot_id`. With 3 or 6 BFT producers
    the node serves, and `create-snapshot` writes, a snapshot with one
    signature fewer than `load-snapshot` accepts. From reading.
18. **`load-snapshot` exits with status 1 after printing "Verified
    signature"** when the footer holds enough good producer signatures and
    one that does not verify (`verifySignatures` returns `result`): the
    last line says the opposite of the exit status. Reproduced (the port
    exits 1 after the same lines).


### The configuration

1. **A change through x-admin drops settings from the config file.**
   `to_config` sets the options of the host configuration and keeps seven
   others (`key`, `mount`, `passphrase-file`, `database-cache-policy`,
   `database-sync`, `database-max-size`, `database-min-free-space`). Every
   other enabled key is commented out: `usage-*`, `proof-timeout-ms`,
   `max-websockets`, `socket-lag-budget`, `ui-events`,
   `transaction-traces`, `database-template`. After any `PUT /config` the
   node runs with them until it restarts and with their defaults from then
   on. (Visible in the harness's file: `usage-flush-interval = 1` becomes
   `# usage-flush-interval = 1`.) `main.cpp:1486-1494`.
2. **`PUT /config` with `http_timeout: -1`** (any negative number other
   than −1000000) is accepted and written as `http-timeout = -1 us`, which
   `psinode` then refuses to read ("the argument ('-1 us') for option
   'http-timeout' is invalid", checked): the node does not start again
   until the line is fixed by hand. `timeoutFromJson`, `main.cpp:253-258`.
3. **`PUT /config` with a huge `service_threads`** (2^60, as a string) is
   answered with 200; the node then logs `[error]: vector` and exits,
   without rewriting its file. One request by an administrator stops the
   node.
4. **Numbers wrap**: `--service-threads -1`, `--max-websockets -1`,
   `--usage-max-records -1` are accepted (`boost::lexical_cast` to an
   unsigned type); the first kills the node ("vector").
5. **`listen`, `key` and `tls-trustfile` on the command line hide the
   config file's** (they are not `composing()`), while `mount`,
   `pkcs11-module` and `usage-trusted-proxy` add up. A node started with
   `-l` for one more socket loses the listeners of its config file. This
   may be intended for `listen`; it is not said anywhere.
6. **A producer name that is not an account name is no producer**, silently
   (`AccountNumber{producer}`); `-p Alice` runs a node that produces
   nothing.
7. **x-admin stops the node for any option it does not know**, including a
   stray positional argument and a misspelt config key (`Producer = x`),
   with "Unknown option: ..." in the log. So unknown keys in a config file
   are never preserved by a rewrite: a node with one does not run.
8. Quotes in config file values are dropped wherever they are (`a"b"c` is
   `abc`), and a key in quotes (`"producer" = x`) is a service option named
   `"producer"`.
9. `--debug-services` on a new database failed once with "Invalid zip"
   while the node installed its local packages, and did not in two later
   runs of the same entry. Not investigated.

## Not verified

### The integration

* **x86-64, Linux.** Everything ran on arm64 macOS.
* **A power loss or a kernel crash**, in any `database-sync` mode; `full`
  at all; a full store (`database-max-size`, `database-min-free-space`).
* **That the C++ node recovers the same torn store to the same state.** The
  Rust node's store after 10 kills was read by the C++ `psitest` only after
  the Rust node had recovered and closed it. A C++ node was not killed in
  these runs.
* **Kills at every point.** 20 kills per run land where chance puts them;
  nothing steers one into a particular instruction of a publication. (psitri
  has its own recovery tests, `rust/psitri/tests/recovery.rs` at the pinned
  revision; they were not run here.)
* **The logger sinks other than the console** in a running node: the file
  logger is used by `tests/cli.rs`; the local socket and pipe loggers only
  by `psinode-config`'s own tests.
* **The differential check of the options against the live C++ node with
  the integrated binary**: see "Results of the integration", item 5, for
  how much of it was run again.
* **TCP peers, TLS, more than two peers, long runs**: as before.
* **HTTP over TCP in the node.** Every run used unix sockets; the TCP
  listener is `psinode-http`'s and is tested there, the node only passes
  the address on (`tests/settings.rs`).
* **Subjective state of the unified node against a C++ node's**: not
  compared ("Results of the HTTP merge", 4).
* **A query that never returns**, a WebSocket session, and a transaction
  pushed over HTTP **while the node applies blocks**: the stopped-state
  differential has all three; the live comparison is queries only.
* **A configuration change through x-admin of the Rust node**
  (`PUT /config`), `POST /shutdown` with a restart, and `POST /connect`
  (fails: no `socketOpen`).

### The node (branch `rust-node-sync`)

* **TLS and TCP peers of the binary.** The link's TCP path is tested in
  `psinode-net`; the binary was only run over unix sockets, and has no TLS
  connector (outgoing; incoming TLS came later, see "TLS").
* **A fork on a live network.** No live run produced two blocks at one
  height; fork switching is covered by the unit tests (synthetic blocks)
  and by the code path every block takes.
* **Joint consensus with two different BFT sets**, a consensus failure of
  any kind, and a state checksum mismatch: none occurred, none was
  provoked.
* **A node that serves blocks to a C++ node.** The send path is ported and
  exercised by the replays (the node sends blocks back over the mock link)
  but no C++ node synced from the Rust node: it only connects out. See
  "Results", 6.
* **Snapshot transfer**: see "Snapshots", "Not verified".
* **Reconnect timing against the C++**, more than two peers, long runs
  (the longest live run is about ten minutes).
* **Exactly which frames the C++ sends in response to each frame**: the
  comparison with C++ node `b` is by type and count over the whole
  recording, not per interval.
* That the reference build is the commit the plan names (as in
  `../psinode-difftest/NOTES.md`).

### The configuration (branch `rust-node`)

* **The options whose value the C++ does not show** (list under "How the
  C++ configuration is observed"): same acceptance and messages, meaning
  from the code.
* **The plan's acceptance through a Rust node**: `test_config.py`,
  `test_shutdown.py`, and a change made through x-admin *of the Rust node*.
  The Rust node has no HTTP server and runs no local service; the same
  things were checked through the C++ node and the library.
* **The raw `HostConfigRow`**: compared as x-admin shows it (the `host`
  object, and x-admin's reading of `service`), not as the stored row. The
  `service` object itself (`argv`, `config`) is therefore verified only
  through what x-admin derives from it.
* **Restart handling** (`main.cpp:2760-2810`: which command line arguments
  are kept when the node restarts itself after a change): `Options::
  command_line` keeps what is needed; the logic is not ported.
* **A config file changed by hand between two rewrites**, and files larger
  or stranger than the corpus's.
* **`--listen` with a scoped IPv6 address**, a path longer than the
  platform allows on Linux (the limit differs), and `https://` with a
  certificate a public CA signed (the tests use a CA of their own).

## Production (plan T23, T24, T25)

`psinode-rs --producer <name> --key <key>` boots a chain, produces blocks,
takes transactions over HTTP, signs blocks and state checkpoints, and is
a voting producer under CFT and under BFT. The code is the C++ code with
the C++ names; this section says where each part is, how it is driven, and
what is different.

### Where things are

| What | Here | C++ |
|---|---|---|
| a block being built: `start_block`, `abort_block`, `finish_block`, `push_transaction`, `fits_in_block`, `next_transaction`, `sign`; the pending block in fork choice; the state checksum signed as `me` | `../psinode-native/src/fork_db.rs` ("T23" section, `async_switch_fork`, `on_state_checksum`) | `ForkDb.hpp:1051-1099`, `:1733-1747`, `:1774-1840`, `:1968-2110`, `:2300-2307` |
| `callNextTransaction`, `verifyProof` with a time limit (`proof-timeout-ms`) | `../psinode-native/src/block_context.rs` (`call_next_transaction`, `verify_proofs`); `callStartBlock`, `pushTransaction`, `fits`, `fitsAlone`, `callPreverify` were there already | `BlockContext.cpp:171-194`, `:323-401`, `:898-982` |
| `CheckedProver` ("No key found for ...") | `../psinode-native/src/prover.rs` | `Prover.cpp:67-75` |
| the block timer and the loop that fills a block, `push_boot`, `set_producer_id`, `for_each_key`, `async_shutdown`; signing a message; `multicast_producers`; the producer socket (socket 0) and `WasmProducerMessage`; the node's keys as the execution layer's prover; `push_boot` and the key endpoints | `src/producer.rs` | `blocknet.hpp:256-280`, `:603-702`, `:739-999`, `:1388-1399`; `message_serializer.hpp:27-34`; `shortest_path_routing.hpp:232-262`; `ForkDb::recvMessage`; `main.cpp:1949-1959`, `:2101-2123`, `:2145-2254` |
| CFT: the election timer (`RandomTimer`, `AutoTimeout`), `request_vote`, votes, `match_index`, the follower's `ConfirmMessage` | `src/cft.rs` (the whole of `cft.hpp`) | `cft.hpp`, `random_timer.hpp`, `auto_timeout.hpp` |
| BFT: prepare, commit, `is_forbidden_fork`, the view change of this node (`sync_current_term`, `make_view_change`), becoming and ceasing to be leader, the view-change timer, `makeBlockData` | `src/bft.rs` ("T25" section and the marked places) | `bft.hpp:545-568`, `:861-1018`, `:1088-1143`, `:1198-1446` |
| the `consensus()` calls of blocknet in mixin order; a leader whose head changed | `src/blocknet.rs` (`reset_producers`, `consensus_on_fork_switch`, `on_produce_block`, `consensus_on_accept_block`) | `blocknet.hpp:1118-1149` |
| the loop: deadlines, one transaction per pass, what callbacks post | `src/run.rs` (marked `T23`) | the io context of `main.cpp` |

### The production loop and its timing

A node is leader exactly when it has a block being built
(`ProducerState::Leader`, `ForkDb::is_producing`), but for a leader that
could not start a block, or that waits for the time after its head's
(below): it has none, and the block timer brings it back to `start_leader`.

* **`start_leader`** (`blocknet.hpp:739-804`): the block's time is the
  later of the head block's time (truncated to the second) plus one second
  and the current wall time floored to the second; the block timer is set
  to that time plus one second; `ForkDb::start_block(time, self, term,
  commit_index)` makes the block context on the head's state, `start`s it
  and runs `callStartBlock` (the synthesized `transact::startBlock`
  transaction); then the transaction loop is scheduled.
* **A producer never dates its own block ahead of its own clock**
  (gofractally/psibase#2591). If the head's time plus one second is later
  than the wall time floored to the second (the head was made by a
  producer whose clock is ahead of this one's), `start_leader` starts no
  block: it sets the block timer to the head's time plus one second, and
  `on_block_timer`, finding no block open, calls `start_leader` then. The
  block made then is dated the head's time plus one second, which is the
  clock's second. This is a wait (`ProductionState::waits_for_head_time`),
  not a failure to start: nothing is logged as one, and the status has no
  `block_start_failure` for it. With a head whose time the clock has
  passed, the times and the timers are what they were.
* **The block timer** (`Node::on_block_timer`): `finish_block`
  (`writeRevision` with the node's prover and the claim the head names for
  this producer, the new `BlockHeaderState` and the read of the block's
  proof, then `setHead`, the block with its proof into the fork database,
  "Produced block"; the C++ moves the head before the state and the proof,
  "Different from the C++" below); then, in the C++ order,
  `start_leader` for the next block first, `set_producers` if the block
  carries a new consensus, `on_produce_block` (CFT: the leader's own match
  index, which commits at once for a sole producer; BFT: prepare),
  `on_fork_switch` (the block goes to every ready peer), `set_producers`
  again if the block ends joint consensus, `on_producer_change`, gc.
* **The transaction loop** (`Node::process_transactions`,
  `blocknet.hpp:933-988`): one transaction per pass of the run loop, after
  everything else that is ready (the C++ posts itself to the io context
  after each transaction). The transaction is the one held because it did
  not fit the last block, or the next one `r-transact` hands out through
  the `nextTransaction` callback (`callNextTransaction`, in a write session
  on the block's database, so that the queue position is part of the
  block's state). `fitsInBlock`; then `ForkDb::pushTransaction`: proofs
  and claims must match in number, a transaction no block can hold is
  failed with a trace, the proofs are verified against the state at the
  start of the block (with the `preverify` tokens and `proof-timeout-ms`),
  and the transaction runs in the block with undo. What became of it
  reaches the waiting HTTP request through the transaction callbacks.
* **Timers** are deadlines in the node's state (`Node::next_deadline`,
  `Node::on_deadline`): the block timer on the system clock; the election
  timer and the two BFT timers on the monotonic clock. The run loop sleeps
  until the earliest.
* **What callbacks post** in the C++ is done once per pass of the loop
  (`Node::flush_production`): "transactions available" (the database's
  `nextTransaction` callback sets a flag), a key update, the messages
  services sent on socket 0, and the state signatures made by `commit`
  (also sent right before every gc, see "Different from the C++").

### From HTTP to a block

`POST /push_transaction?wait_for=...` on `transact.<host>` is served by
`r-transact` like any query: it checks the transaction, posts a
speculative run (the run queue), stores the transaction as pending in the
node-local database and, as a producer, hands it out when the node calls
`next` (`RTransact.cpp`); nothing of this is native. Natively the node
gives it (1) the `nextTransaction` callback flag and `callNextTransaction`,
(2) `callPreverify` and the proof verification, (3) the execution in the
pending block, (4) `callOnTransaction` for the applied or failed
transaction, which is where `r-transact` answers a transaction that failed
in the block, and `callOnBlock` for `wait_for=block` and `final` (held by
the node until that block is the head; `wait_for=applied`, answered from
`callOnTransaction`, is gone: `packages/system/Transact/PUSH-LEVELS.md`), (5) socket 0: a pending
transaction is forwarded to the other producers as a signed
`WasmProducerMessage` (one per key of this producer), and a received one
is given to `x-http::recv` (`Node::recv_wasm_producer`).

`POST /native/admin/push_boot` (what `psibase boot` sends) is
`Node::push_boot`: a block at the current second with the boot
transactions (none may have a proof), which becomes block 2; the answers
"no producer name set", "chain is already booted", "Transactions in boot
block may not have proofs", "Failed to produce boot block" are the C++
texts. After it the node is the sole producer, elects itself (term 1) and
produces block 3.

### Signing

The keys are `psinode-prover`'s `CompoundProver` of `--key` (and of keys
made through `POST /native/admin/keys`, which also rewrites the `key`
lines of the config file as the C++ does). The fork database has them as
its `CheckedProver`; it signs

* a block: `BlockSignatureInfo` of the block id, by the claim the head
  block's producer schedule has for this producer
  (`getNextProducerClaim`);
* a state checkpoint: `StateSignatureInfo` of the checksum, when a block
  with a scheduled snapshot becomes irreversible and this node is a
  producer of that block (`on_state_checksum`); the signature goes into
  the `SnapshotRow` and to every neighbour as a `StateChecksumMessage`;
* consensus messages (`sign_message`): `[type] ‖ pssz(message)`, one
  message per key this producer has in the current and the pending
  producer set (`for_each_key`).

The Rust signatures are deterministic (RFC 6979); every one of them in the
live runs was verified by C++ nodes through the chain's verify services.

### What a producer persists, and why

Nothing beyond what a follower persists. In particular:

* **CFT**: the term and `voted_for` are in memory; after a restart the
  term is the head block's term and the vote is empty (`cft.hpp:100`,
  `blocknet.hpp:618`). A restarted node can therefore vote twice in a term
  it had voted in before it stopped. The C++ is the same.
* **BFT**: `best_confirm` (the best block this node prepared or committed,
  which `is_forbidden_fork` consults before every prepare and commit) and
  `best_prepared` are members of the consensus object (`bft.hpp:318-319`)
  and start empty in a new process; nothing in `libraries/net` writes to
  the database except `setBlockData` (the commits of a block, for
  `auxConsensusData`). So what keeps a restarted BFT producer from
  signing a prepare that conflicts with one it signed before the restart
  is only that it prepares blocks of the *current* term's leader in its
  best chain: a conflict needs a leader that produced two chains in one
  term. The Rust node does exactly this and no more.
* A block is in the store (`setHead`) before it is sent to any peer, so a
  producer that is killed never comes back without a block it had sent.

### Different from the C++

1. **A transaction that needs code this node has not compiled is not
   deferred** (`deferUncompiledCode`, `TransactionDeferred`,
   `WasmCache::onCompilesFinished`): the Rust node compiles where it runs,
   on the execution thread. The deferral lists of `blocknet` exist and stay
   empty. This costs time in the block that first runs a new service, not
   a different result. The speculative-compile policy of `WasmCache` is
   not ported.
2. **The state signature of a checkpoint is sent after `commit` returns**
   (before the next gc, and at the end of the pass of the loop), not from
   inside `commit`. Sending it later than gc is wrong: the block is then
   no longer in the best-chain index, `peer_has_block` says no, and the
   message waits for a block that was sent long ago (found in the first
   live run: followers verified 2 of 84 checkpoints).
3. **A BFT producer prepares the blocks of a fork after the fork switch**,
   not between the execution of two blocks (`bft.rs`, module text).
4. **`start_leader` that fails** (the block cannot be started) leaves the
   node leader without a block and tries again when the block timer
   expires; in the C++ the exception leaves the handler.
5. **`finish_block` does not take `makeData`**: the node computes the
   `auxConsensusData` right after and puts it into the stored block
   (`set_produced_block_data`) before anything reads it.
6. **`push_boot` reaches the node through a loan** (`producer::NodeLoan`):
   the HTTP server's callbacks are made before the node exists, so the
   loop lends the node to each HTTP job.
7. A `WasmProducerMessage` is charged to the owner of the connection it
   arrived on when that connection is a service's (x-peers'): "Usage
   metering". (UI events
   of produced and received blocks are delivered since #2389:
   `../psinode-native/NOTES.md`, "Events".)
8. `pkcs11-module` and `passphrase-file` are still read and reported: the
   node signs with software keys only.
9. **The id of block 1 is cached** (`ForkDb::get_block_id`,
   `../psinode-native/src/fork_db.rs`). A peer that synced from genesis
   and never sent a block is at `last_received = (zero id, 1)`; at every
   new head `on_fork_switch` asks for the common ancestor of that, which
   reads block 2 from the block log and unpacks it to learn that block 1
   is the zero id. Block 2 is the boot block: megabytes. Measured on a
   Rust producer with one C++ follower (debug build): 0.27 s per block
   between the commit and the block leaving, every block. The cache of
   irreversible ids that the follower work added skipped exactly this id
   (it took "zero" for "unknown"). With it cached the block leaves in the
   millisecond of the commit. The C++ unpacks it each time
   (`ForkDb.hpp`, `get_block_id`); a release build takes less, the cost
   is there. Found because the delay made the window of "In the C++", 2,
   wide enough to be hit by 2 of 16 SIGKILLs.
10. **`finish_block` makes the state of the block's header and reads the
    block's proof before the store's head moves**
    (gofractally/psibase#3434; `../psinode-native/INDEX-THREADS.md`, "A
    node's own failure"). The C++ moves the head first (`ForkDb.hpp`:
    `setHead` `:3939`, the state `:3953-3954`, the proof `:3959`), so a
    throw from either (caught at `:3980`) leaves a block that was not
    produced as the store's head. No block differs: it is what the node
    starts again on after such a failure.

### Judgment calls (2026-12-02, nobody to ask)

1. **The Rust producers dialled** on the production branch, which had no
   listener: in the phases `produce`, `produce-dev`, `produce-cft` and
   `produce-bft` a Rust node is given `--peer <socket of each C++ node>`,
   and in the mixed clusters a C++ node that does not produce (the hub)
   connects everybody; two Rust producers talk through it (routing
   envelopes). Those phases are kept as they were. Since the merge with
   T20 a Rust producer's `--peer`s are x-peers' and peers dial it; the
   phases `produce-peers`, `produce-cft-mesh` and `produce-bft-mesh` run
   that ("Production with peers through services", the last section).
2. **How the HTTP side reaches the node.** `push_boot` reaches the node
   through a loan (`producer::NodeLoan`: a pointer that is valid while
   the loop runs one HTTP job; the one `unsafe` block of the crate's
   production code), because the HTTP server's callbacks are made before
   the node exists. What the native endpoints and the database's
   `nextTransaction` callback need is one value, `producer::HttpHooks`,
   which `run.rs` makes and `Http::prepare` puts into the `HttpConfig`.
   (On the production branch, which was not to touch `psinode-http`, the
   callback was added by wrapping the installed callbacks from outside
   and the hooks travelled in a thread-local; the merge removed both:
   "Production with peers through services".)
3. **Nothing is persisted that the C++ does not persist** (votes,
   `best_confirm`), and a stored state signature is not sent again after
   a restart: the brief says to find what the C++ persists and do exactly
   that. It persists nothing.
4. **`verifyMsig` stays as the C++ has it** (one producer repeated is
   accepted in a received proof). What a Rust producer makes
   (`save_commit_data`, `make_view_change`) has each producer once.
5. **Software keys only**: `pkcs11-module` and `passphrase-file` stay on
   the reported list; `keys/devices`, `keys/unlock`, `keys/lock` answer as
   a node without a module.
6. **No deferral of uncompiled code** (the C++ producer defers a
   transaction rather than wait for a compile): the Rust node has one
   execution thread and compiles on it; the result of the transaction is
   the same, the block that first runs a new service is slower.
7. **Acceptance 2 is two chains**, one produced by each kind of node from
   the same boot and the same script, compared answer by answer with five
   named chain-specific values masked; not one chain with two producers
   (a transaction cannot be applied twice).
8. **Two lines of the log are the Rust node's own**: `Signed prepare:
   term=N id=...` and `Signed commit: ...` at debug on the consensus
   channel, which the live phase reads to check what a producer signed.
9. **The live phases end the mixed clusters by restarting every producer
   without a producer name**, so that all nodes converge on one block
   before states are compared (producers that are stopped one after
   another end on different blocks).
10. **The C++ tests the plan names for M3 / M4 were not run** against the
    Rust producer (they connect nodes with `POST /connect`, T20); the
    live phases cover boot, block signing, consensus changes and shutdown
    with the same harness class (`programs/psinode/tests/psinode.py`
    `Node` with `psinode-rs` as its executable).

### The producer roles, as implemented

**Sole producer** (`is_sole_producer`): the election timer is skipped
(`randomize_timer` calls `request_vote` at once), the node wins its own
election (term + 1 at every start), and every block commits when it is
produced (`on_produce_block` -> `update_match_index(self)`; the header
carries `commitNum = blockNum`). The election timer of a sole leader that
expires because the thread was busy re-arms and nothing else.

**CFT** (`cft.rs`). Follower: on every accepted header of the current or a
higher term the election timer restarts (a random time in `[T, 2T]`, `T`
adaptive from 3 s, times 1.5 when it expires while a quorum is reachable,
at most 5 min); a new head in the current term above the commit index is
confirmed to its producer (`ConfirmMessage`, one per key); a
`RequestVoteRequest` is granted if the node has not voted for another
candidate in the term and the candidate's `(last_log_term,
last_log_index)` is not behind the node's head, and always answered.
Candidate: `request_vote` (term + 1, vote for itself, multicast to the
producers), leader with more than half of the current set and a threshold
of the pending set. Leader: `match_index` per producer and group; the
commit index is the threshold-th highest, the minimum over both groups in
joint consensus; it travels in the next block's header. A higher term in
any message or header: adopt it, forget the vote, a leader stops producing
and switches fork.

**BFT** (`bft.rs`). The leader of term `t` is the producer at index `t % n`
in account order. A producer that executes a block of the current term
whose term is ready (the leader's view change is known, a quorum of each
group is in the term with a best-prepared block not better than the
leader's) and that does not conflict with what it confirmed in this or a
later term (`is_forbidden_fork`) signs a `PrepareMessage` (one per key);
on a quorum of prepares it signs a `CommitMessage`; on a quorum of commits
the block is irreversible and the commits are stored as its block data,
which the next produced block carries as `auxConsensusData`
(`makeBlockData`). The view-change timer (10 s, times 1.5 each time it
expires without a block committed in the term) runs once a quorum is in
the current term; when it expires and a quorum is at the term the node
moves to the next term whose leader has not moved on, signs its view
change (term, best prepared block with its prepares) and multicasts it;
a view change that could not be signed is retried every 30 s
(`_sync_term_timer`) and when a key is added. A follower that is the
leader of a ready term starts producing; a leader that is not, stops.

**Joint consensus** is in the two producer groups everywhere
(`active_producers[0]`, `[1]`): votes, match indexes, prepares and commits
are counted per group; a producer in both groups with two keys signs with
each (`for_each_key`). Run live: 1 -> 3 CFT producers, CFT -> BFT, three
BFT sets, BFT -> CFT, each with Rust producers in the old and the new set.

### Results (2026-12-02, final binary; logs `/tmp/psinode-rs-prod-build/live-fin-*.log`)

All with `live/sync_live.py` against the frozen C++ reference, every node
on a unix socket, the Rust node a debug build. On that branch a Rust node
had no listener: **it dials the C++ nodes** (`--peer`); two Rust producers
reach each other through a C++ node that does not produce (the hub). The
numbers are those of the last run of each phase on the production branch,
all with the same binary (the earlier runs, and what each found, are in
`PROGRESS.md`). The same phases with the merged binary, and the phases
without the hub: "Production with peers through services".

**`--phase produce --follow-seconds 60 --seed 20261211`: 39 checks, 0
failed.** By acceptance item:

1. *A C++ node validates every block of a chain booted and produced by the
   Rust node.* `psibase boot` (Minimal, Explorer, AuthSig, TokenUsers)
   against the Rust node's `push_boot`; then the `single` activity through
   its HTTP: 171 steps, 0 failed (accounts, a transaction signed by an
   account key, a package install, token actions, 20 transfers, 8
   transactions that must fail, the native conformance cases, an endless
   loop, **a producer key rotation**: two changes of consensus, blocks
   signed from the first on). C++ node 1, dialled before the boot,
   followed from genesis: 141 blocks accepted with the ids the Rust
   producer logged, none rejected, nothing above info in its log, **110
   of 110 state checksums verified against the Rust producer's
   signature**. States byte-identical: the Rust producer's own dump, its
   database read by the C++ `psitest`, C++ node 1 and C++ node 2 (1,257
   rows, 38,769,108 bytes); `psibase create-snapshot` of the three
   directories byte-identical (39,524,074 bytes; the file has the signed
   checkpoint).
2. *The same transactions to a C++ producer.* The same activity on a C++
   producer of a second chain booted the same way: the same 163 steps
   pushed transactions in the same order; **the last answer of each of the
   163 is the same** (HTTP status and trace), 92 of them refused or failed
   transactions. Five kinds of value in a trace are of the chain and not
   of the node and are masked (how many, both sides together): the
   transaction itself as the data of the root action and of `exectrx`
   (320), what `transact::currentblock` returns (462), the measured CPU
   time in `getcputime` / `usecpu...` (142), the transaction id in
   `verifysys` (2), the size of the status row in `kvNotify` (146; "In
   the C++", 6). Packing: on each chain every applied transaction (71) is
   in exactly one block, none of the 93 refused or failed is in any; they
   are in the chain in push order; and each is in the block that was open
   while the node answered the push (block N is open between the
   "Produced block" lines of N-1 and N). So which block holds a
   transaction follows from when it was pushed: Rust 71 transactions in
   14 blocks (at most 12 in one), C++ 71 in 12 (at most 17): the Rust
   node, a debug build that executes on one thread, takes longer per
   push, so the same pushes spread over more blocks.
3. *The psibase command line* (frozen reference) against the Rust
   producer: `boot`, `create` (an account, an account with a key, a
   transaction signed with that key), `install` (twice), `push` (a token
   transfer from an action file), `list`: all exit 0. **`--phase
   produce-dev`: 13 checks, 0 failed**: `psibase boot` with no package
   named (the 70 dev packages) and `--block-key` against a Rust producer
   started with `--key` and against a C++ producer; the Rust producer's
   dev chain is byte-identical on its C++ follower (4,511 rows,
   61,844,758 bytes); every psibase command has the same exit status and
   last line on both (the dev chain refuses what needs `root`'s
   authorization: on both). `psibase boot` took 54 s against the Rust
   node and 15 s against the C++ node.
4. *The chain replays.* C++ node 2 started empty when the chain was 72
   blocks long, its only peer the Rust producer: synced from genesis in
   4 s, then followed; same ids, same state, same snapshot file as above;
   it verified the 66 checkpoints of the blocks produced from its start
   on (a signed checksum is broadcast once). `psinode-replay` on
   `create-snapshot --blocks` of the Rust producer's directory: 137
   blocks, 329 transactions, 108 block signatures verified, block ids,
   signed checksum and state equal.
5. *kill -9 mid-production*, twice, at a random moment of a block: the
   restart recovered the store, read a head not behind the last block it
   had logged as produced, elected itself (term + 1) and produced on;
   over 141 blocks and 3 starts never two blocks at one height; both C++
   nodes ended on its last block. SIGTERM mid-production: exit status 0
   in 0.15 s. Over all runs of the phase: 18 SIGKILLs of a producer, 18
   recoveries.

Seen in two of the earlier runs and understood, not a failure of the
node: a producer that is killed after it has stored its signature of a
state checkpoint and before the message has left never sends that
signature ("In the C++", 2); the follower then has one checkpoint
computed and not verified, and the script says which.

**`--phase produce-cft`: 45 checks, 0 failed.** CFT sets [ra,ca,cb] ->
[ra,rb,ca] -> [ra,rb,rc] (r: Rust, c: C++), each change pushed to a
producer and made by joint consensus. Five leaders stopped, each time
the others elected one and 4 more blocks were there after 7 to 15 s:
Rust -> C++ (term 1 -> 2), C++ -> C++ (2 -> 3), Rust -> C++ (4 -> 5),
C++ -> Rust (5 -> 7: one election failed first), Rust -> Rust (7 -> 8);
in the other runs also C++ -> Rust at once. A transaction pushed to a
producer that is not the leader reached the leader where the two are
neighbours (C++ -> Rust leader, Rust -> C++ leader). After every stop
the others' irreversible block passed the head of that moment. At the
end the 3 Rust producers, the 2 C++ producers and the hub were on block
113 with the same 110 committed blocks, their state byte-identical (1,054
rows, 35,358,705 bytes), each had verified 42 to 44 state checksums
signed by the three producers, and no C++ node had logged anything above
info about a peer, a block or consensus except "Wrong message type" ("In
the C++", 5). Blocks of the final chain by producer: ra 36, rb 26, ca 20,
rc 16, cb 14.

**`--phase produce-bft --seed 20261212`: 72 checks, 0 failed.** CFT
[ra,ca,cb] -> BFT [ra,ca,cb,cc] -> BFT [ra,rb,ca,cb] -> BFT
[ra,rb,rc,ca] -> CFT [ra,rb,ca]: four changes of consensus after the
first, each a joint consensus with Rust producers in the old and the new
set. View changes: four BFT leaders stopped (two Rust, two C++), each
time term + 1, the next producer in account order led (Rust or C++) and
4 more blocks were there after 14 s (the 10 s timer); then a CFT
election. SIGKILL of a Rust producer that did not lead, mid-round, in
each of the three BFT sets: it came back, caught up, the chain went on.
Irreversibility passed the head on the hub and on every running producer
after every step. At the end all 7 nodes on block 151 with the same 148
committed blocks, state byte-identical (1,081 rows, 35,359,577 bytes),
59 to 63 state checksums verified on each. Blocks of the final chain by
producer: ra 71, ca 26, cb 14, rb 14, rc 13, cc 12. **What the Rust
producers signed**, from their logs over all starts: ra 88 prepares and
83 commits, rb 64 and 63, rc 38 and 34; never two different blocks at one
height in one term. (Four runs of the phase in all; in the other three:
106/97, 74/73, 38/33 and similar; six leaders stopped in one of them.)

**`tests/bft_producer.rs`** (offline, scripted peers): the node is
producer `b` of a BFT set of four, the test is the three others. It
prepares the leader's block and commits it on a quorum of prepares; when
the leader sends a second block at the same height and term (which becomes
the head: it is the greater block) the node does not prepare it, and does
not prepare or commit it when the three others have prepared and committed
it (the block still becomes irreversible for it: three commits are a
quorum); when the others move to the next term with that block as their
best prepared, the node follows and prepares the new leader's block on
that fork.

**The earlier phases** with the same binary, all checks passed: `single`
32, `bad` 34, `cluster` 17, `through` 7, `kill` 22, `http` 4, `snapshot`
64, `snapshot-cluster` 34 (numbers in `PROGRESS.md`, "Production"). The
capture replays (7) and the snapshot tests (8) pass with it; clippy
`-D warnings` is clean for `psinode` and `psinode-native`.

### In the C++ (reproduced as it is; found while porting production)

1. **A producer keeps nothing on disk about what it voted for or signed**
   ("What a producer persists"). A CFT producer that restarts within a
   term can vote again in that term; a BFT producer that restarts has no
   `best_confirm`.
2. **A state signature that was stored and not sent is never sent.**
   `on_state_checksum` returns the signature (which `load_producers`'
   commit callback then broadcasts) only when it adds it to the
   `SnapshotRow` (`ForkDb.hpp:1818-1839`). A producer that stops between
   the write and the send finds its signature in the row after the
   restart and broadcasts nothing; with one producer the checkpoint then
   stays unverified on every other node. Seen in 2 of 16 SIGKILLs of the
   Rust producer while that window was 0.27 s wide ("Different from the
   C++", 9); it is the rest of the handler now, as in the C++, which has
   the same order of operations.
3. **After a restart a producer computes again the checksum of every
   block it still has a revision for** (its irreversible block is then
   the oldest of them; "In the C++", the node, above): a Rust producer
   logged 193 "Calculating state checksum" for 112 checkpoints over three
   starts. Nothing is signed twice.
4. **A node that syncs later never verifies the checkpoints of the blocks
   it missed**: a signed checksum is multicast once, when its block
   becomes irreversible.
5. **An envelope with a `WasmProducerMessage` for another producer WAS
   dropped by a C++ router** with a warning, "Wrong message type" (review
   notes, 6a). In the mixed clusters every C++ node logged it, for
   envelopes from C++ producers (`to cb: wasm prod: producer=ca`, at the
   hub) as for envelopes from Rust producers. So a pending transaction
   was forwarded between producers that are neighbours only, and the Rust
   router did the same. NO LONGER SO: both routers pass such an envelope
   on toward its producer, once and never back to the peer it came from
   (`src/shortest_path_routing.rs`, `recv_routing_envelope`;
   `validate_message` for `WasmProducerMessage` in `blocknet.hpp`).
6. **The status row is bigger for one block more than the pending
   consensus explains**: during block N+1 `head` is the header of block
   N with its `newConsensus`. Visible to services as the row's size
   (`transact::kvNotify`), which is how it was found (run 5 of `produce`).
7. `start_leader` lets an exception of `start_block` leave the timer
   handler; `ForkDb::pushTransaction` lets "proofs and claims must have
   same size" leave `process_transactions`. (Here: logged, and the loop
   goes on.)
8. `verifyMsig` accepts one producer's signature repeated (review notes,
   0): kept. A Rust producer's own proofs (`save_commit_data`) hold each
   producer once, in account order, so nothing it produces depends on it.

### Not verified

* (Verified since the merge with T20, "Production with peers through
  services": C++ nodes that connect *to* a Rust producer, Rust producers
  as direct neighbours, and a pending transaction forwarded between two
  Rust producers.)
* Production under load: the plan's workloads W1 to W3 "under load",
  `test_txqueue.py`, `block_size_limit.py`, `test_usage.py`,
  `cross_engine.py` were not run. The pushes of the phases are serial; a
  block held at most 15 pushed transactions. `maxBlockSize` (a held
  transaction, `fitsAlone`) and the event limit were not reached in a
  produced block (the event limit case of the conformance set fails the
  transaction in its trial run).
* The C++ unit tests of consensus (`test_cft_consensus.cpp`,
  `test_bft_consensus.cpp`, the fuzz harnesses) are not ported (the frozen
  reference has no `libraries/net/test`); `tests/bft_producer.rs` is three
  cases of that kind.
* A fork: no live run produced two chains (a partition, two leaders).
  `async_switch_fork` with a pending block and `reset_producers`' "Pending
  block aborted because the head block changed" ran only as far as the
  elections and view changes of the phases exercised them.
* A BFT producer that is byzantine (a leader that signs two blocks) only
  in `tests/bft_producer.rs`, not live.
* PKCS #11 keys and the secrets file in the node; a key added over HTTP
  was used by the phases (`POST /native/admin/keys`), the rewritten config
  file was not compared with the C++ node's.
* Release builds, Linux, x86-64; a power loss (SIGKILL only).
* More than one key per producer (`for_each_key` with two claims).

## What the next tasks need

In the owner's order. Item 1 is done ("Production"); what it left is
listed there under "Not verified" and here.

### 1. Block production (T23), voting (T24, T25): done

What is left of the three tasks:

1. The C++ tests the plan names and that were not run against the Rust
   producer: `test_psibase.py`, `test_txqueue.py`, `block_size_limit.py`,
   `cross_engine.py` with the Rust node as an engine
   (they start nodes with `connect`, which needs T20, and several need
   `service-threads`; `test_usage.py` has been run since, its six
   one-node tests: "Usage metering"); the consensus unit tests and
   fuzz harnesses (`libraries/net/test`, on mock timers: they need the
   `Chain` trait cut along `Node`'s use of `self.chain`).
2. The deferral of a transaction whose code is not compiled
   (`deferUncompiledCode`) and the speculative-compile policy of
   `WasmCache`: the Rust producer compiles on the execution thread, inside
   the block.
3. PKCS #11 and the secrets file in the node (`pkcs11-module`,
   `passphrase-file`, `keys/unlock`, `keys/lock`, `keys/devices`): the
   library is `psinode-prover`; the node signs with software keys.
4. (Done by the merge with T20: Rust producers are neighbours of each
   other and of C++ nodes that connect to them; `sync_live.py` has the
   mixed clusters with and without the hub.)
5. A decision for the owner, not a task: whether a producer should persist
   its vote (CFT) and `best_confirm` (BFT), and send a stored state
   signature again after a restart. The C++ does neither ("Production",
   "In the C++").

### 2. Incoming peers through x-peers and a listener (T20): done

"Peers through services (T20)" below: what was built, what was run, what a
C++ node does that this one still does not.

### 3. Snapshots (T26): merged

Branch `rust-node-snapshot` is merged ("Snapshots (plan T26)", "Results of
the snapshot merge"). What is left of T26 is in that section's "Not
verified" and in the plan: the node *making* a snapshot file (the C++
`psibase create-snapshot` reads a Rust producer's directory and writes the
file its C++ followers' directories give: "Production") and truncating
its block log. Signing a state checkpoint is done (T23). What the two other tasks should
know about it: `initialize_database` (the node-local services) runs at the
first start of a database that `psinode-rs-load-snapshot` made, which the
live phases exercise (a loaded directory is then started with HTTP on);
and a producing node (T23) is what turns `should_make_snapshot` into a
signed `StateChecksumMessage` of its own.

## Peers through services (T20)

(Branch `rust-node-peers`, from `01d7d7f2e`. What was read before it was
built is the plan's 4.2-4.4 and the C++ named below; this section is what
exists and what was run on that branch, where the node did not produce.
With production merged in: the next section.)

**A peer connection of the Rust node is a WebSocket that `x-peers` owns, as
in the C++ node.** The node itself has no connector and no listener for
peers any more when it has its node-local services: `--peer` / `peer =`
are in the configuration document again, x-admin gives them to x-peers,
x-peers dials them with `socketOpen` and takes the peers that dial in on
`/p2p`, and hands every connection to the node's peer manager. `x-peers`,
`x-http`, `x-admin` and `x-timer` are the C++ build's wasm, unchanged: only
their native side is new.

### The hand-over

| Step | C++ | Rust |
|---|---|---|
| a peer dials in: `GET /p2p`, host `x-peers.<host>`, upgrade | `XPeers::serveSys`: `checkP2PAuth` (`p2p` on, or a named peer user), `101`, the request's socket becomes a `WebSocket` | the same service; `HttpSocket::accept_web_socket` (`psinode-http/src/handle_request.rs`, as before T20) |
| x-peers dials: `POST /connect`, or the `peer` options | `connect` → `XHttp::websocket` → native `socketOpen` → `send_request.cpp`; the reply comes to `x-http::recv`, which calls `onP2P`, or the socket closes and `errP2P` runs | `psinode-native` `socket_open` → the `socket_open` callback → `psinode-http/src/send_request.rs` (`HttpClientSocket`): connect, write the request as Beast writes it, read one reply, replace the socket by a `WebSocket` (client role) if the reply answers the handshake, then `x-http::recv` |
| the socket becomes a peer connection | x-peers rewrites the socket's row from `WebSocketInfo` to `P2PSocketInfo` (`XPeers.cpp:596-599`, `:863-864`); `verifyWriteSession` sees the rewrite and calls `socketEnableP2P`; at the section's publication `Sockets::applyChanges` calls `WebSocket::enableP2P(socketP2P)` | `native_functions.rs` `verify_write_session` → `Database::socket_enable_p2p` → `Sockets::enable_p2p` (a `SocketChange` with `SET_P2P_FLAG`, applied by `apply_changes` at publication) → `Socket::enable_p2p` of `psinode-http`'s `WebSocket` |
| the node is given the connection | the `socketP2P` callback posts `node.add_connection(conn)` to the chain's context (`main.cpp:2358`); `conn` is the `WebSocket` as a `net::connection_base` | the callback (`HttpConfig::socket_p2p`, set in `src/http.rs`) queues the `WebSocket` as a `psinode_native::socket::ConnectionBase`; the loop's `peer_manager::PeerManager::turn` adds it: a peer id (counting from 0, as the C++), "Connected", `InitMessage`, `Node::connect`, the first read |

### Two kinds of frame on one socket

After the hand-over the one WebSocket carries the peer protocol and
x-peers' own messages (`websocket.cpp:95-121`, `WebSocket::handleP2P`):

* **first byte below 64**: the peer manager's. It is given to the read the
  manager asked for (`ConnectionBase::async_read`), and the connection is
  not read further until the manager asks again: one message at a time per
  peer, which is the C++ back-pressure (`peer_manager::async_recv` asks for
  the next message when `network().recv` has returned). The states are the
  C++ ones (`P2PState`: `off`, `reading`, `messageReady`, `running`);
* **anything else** (an empty message too): the service's, as before
  (`x-http::recv` → `XPeers::recvP2P`: `IdMessage` 64,
  `DuplicateConnectionMessage` 65, `HostnamesMessage` 66,
  `CheckDuplicatesMessage` 67; any other type makes the service abort,
  which is logged and leaves the socket open, in both nodes).

Both sides write to the same connection: the manager with `async_write`
(binary, with a completion that the node's `on_sent` gets: a block's write
ends before the next block is sent to that peer), the service with
`socketSend`. Writes are done by the HTTP crate's I/O thread, so they go on
while a block executes. When the socket closes, x-peers is told first
(`x-http::close` → `closeP2P`: it forgets the peer and may dial again) and
then the manager's read ends (`None`), which is its disconnect.

A message that was waiting for the service when the socket was handed over
is looked at again when the service takes it (`on_lock`, as the C++
`onLock`).

### `socketOpen`

`psinode-http/src/send_request.rs` is `send_request.cpp`: any outgoing
request of a node-local service, with or without an upgrade. Where it
connects: the endpoint if the service gave one (an address, or the path of
a unix socket: that is what a `--peer /path/socket` is), otherwise the
request's `Host`, resolved by name, port 80 unless the host names one
(x-peers asks for `x-peers.<host>:<port>`, so **a TCP peer must be given by
a name whose `x-peers.` subdomain resolves**, e.g. `psibase.localhost:8080`;
`127.0.0.1:8080` does not work, in the C++ either). The reply's head is
read with `httparse`, the body by `Content-Length`, chunks, or to the end
of the stream, up to the server's `max_request_size`. Tested offline
(`send_request::tests`, `tests/p2p.rs`).

`x-proxy`'s outgoing HTTP is the same native function without the upgrade
and came with it; **it was not run** (no test here uses x-proxy).

**Not there: outgoing TLS.** A request that asks for it (`https://` peer) gets a
socket that fails like a refused connection, with a warning ("TLS
connections are not available in this node"); x-peers then retries on its
schedule. A request to a unix socket with TLS aborts the service's call,
as in the C++.

### What x-peers owns, and what the node does

x-peers (the service, unchanged): which URLs to connect to and when (the
URL table; a connection that ends is dialled again at once if its URL has
been up for 30 s, otherwise at the URL's retry time; a dial that fails
waits 30 s, then 60 s, ... up to 300 s, through x-timer and the run queue's
timer, which the loop wakes for), `GET /peers`, `/urls`, `POST /connect`,
`/disconnect`, `/users`, `/authorization`, GraphQL, who may connect (`p2p`,
peer users), node ids and host names (`IdMessage`, `HostnamesMessage`), and
duplicates (`CheckDuplicatesMessage`, `DuplicateConnectionMessage`: which
of two connections between the same two nodes is closed).

The node (`src/peer_manager.rs`, `peer_manager.hpp`): numbers the
connections, sends `InitMessage`, reads and writes, and closes a
connection whose peer sent something invalid (`Node::disconnect_peer` →
`Sockets::async_close`, which x-peers hears of like any close). Nothing
native reconnects.

**`psinode-net`'s connector is the fallback of a node without node-local
services** (a binary with no `share/psibase/packages` beside it): there is
no x-peers then, and `dialer.rs` maintains one connection per normalised
`--peer` URL. `--reconnect-seconds` only applies there. The WebSocket worker
handles the service handshake and passes native frames through a bounded
channel. Its socket number identifies the WebSocket in the service handshake;
the node assigns the peer ID when it accepts the connection.

### Stopping

A node that stops refuses `socketOpen` first (`psinode_http::node::Node::closing`,
set before the peers are disconnected): x-peers dials a peer again in its
close handler, and without this a stopping node opened a new connection to
every peer and dropped it (the C++ peer logged "Broken pipe"; found by the
`single` phase). Then every peer connection is closed (`disconnect_all`,
as the C++), each WebSocket sends a close frame, waits up to a second for
the peer's, shuts its side of the connection down and waits for the
peer's end of stream (Beast's teardown; without it a C++ peer logged
"Socket is not connected" at warning for an orderly close), and the HTTP
side stops when no connection is open or after 1 s. Measured: 0.13 to
1.09 s from SIGTERM to exit (33 stops in the final runs).

### Results (2026-12-02; `live/sync_live.py`, C++ reference `<home>/psibase-cpp-reference`)

Commands (from the repository root; each run in a new scratch directory;
the binaries of a run are a copy in `/tmp/psinode-rs-peers-build/bin`, so
that a rebuild cannot change them under a run):

```sh
B=<home>/psibase-cpp-reference
SD=/tmp/psinode-rs-peers-build/state-dump.wasm     # as in "How to run"
BIN=/tmp/psinode-rs-peers-build/bin                # psinode-rs, psinode-rs-load-snapshot, ws-relay
L="python3 rust/node/psinode/live/sync_live.py --build $B --state-dump $SD --psinode-rs $BIN/psinode-rs --tools $BIN"
perl -e 'alarm 1500; exec @ARGV' $L --phase peers --time-limit 1450 --work /tmp/psinode-rs-peers-run9 --keep
# parts: --peers-parts serve,connect,reconnect,duplicates,snapshot,robust
# the old phases, one after another: /tmp/psinode-rs-peers-build/old-phases.sh
# (the commands of "How to run" with --psinode-rs and --tools as above)
```

**`--phase peers`, run 9 (final binary): 102 checks, 0 failed**
(`/tmp/psinode-rs-peers-build/live-peers-9.log`). One chain of 573 blocks,
one C++ producer `a` (unix socket and a loopback TCP port), 7 Rust nodes
and 12 C++ followers (and one more of each without `--p2p`, for a moment).
At the end the 7 Rust nodes and 11 of the C++ followers are on block 573
with the producer's block ids and a state byte-identical to the
producer's (1,916 rows); the twelfth C++ follower, `ce`, could not be
compared (below).

| Acceptance item | What was run | Result |
|---|---|---|
| 1. a C++ node dials the Rust node | `rs1` follows `a` (`--peer <a's socket>`, through x-peers); `c1` started with `--peer <rs1's unix socket>`, `c2` with `--peer psibase.localhost:<rs1's TCP port>` (the Rust node listens on `127.0.0.1:<free port>`) | both dialled, got blocks 1..93 from the Rust node in 15 s, followed, ended on block 573; state byte-identical to the producer's; nothing above info in their logs about a peer. `GET /peers` on both ends of each of the 4 connections that have a Rust end (`c1`→`rs1` unix, `c2`→`rs1` TCP, `rs1`→`a` unix, `rs4`→`a` TCP) has the fields and values of the C++ pair of the same kind (`b`→`a`, `bt`→`a`): `urls`, `hosts`, `secure`, `local`, `outgoing`, and `socket` / `peerSocket` / `nodeId` consistent across the two ends |
| 2. the Rust node the C++ way | every Rust node of every phase is started with `--peer`; `rs4` dials the C++ producer over TCP by name | synced and followed; the old phases: table below |
| 3. `/connect`, `/disconnect` | the same 15 requests to x-peers of a Rust node and of a C++ node (good and bad: wrong content type, wrong method, a socket nobody listens on, broken JSON, a unix socket, an unknown id, a disconnect, the same again, a TCP URL, `/peers` between them, `/urls`) | 15 of 15 alike in status, content type and body (ids and the retry clock taken out); both then follow the producer through the connection made. `--p2p` off: `/p2p` answers 401 on both, a `/connect` to such a node 400 "Could not open p2p connection" on both |
| 3. reconnect | the only peer of a Rust node and of a C++ node is stopped 19 s after they start and started again 31 s later | both: one failed dial 30.0 s after their first connection, connected again at 90.0 s (x-peers' schedule: the URL's retry time, then 30 s + 30 s more) |
| 3. duplicates | two Rust nodes and a C++ node started with each other as peers (the first also with the producer), 75 s; three C++ nodes the same way as the reference | connections made and ended per node: (4, 2), (4, 2), (5, 2) in the mixed trio and in the C++ trio; none made or ended after the first 45 s; each pair is left with one connection; all six follow |
| 4. snapshot to a C++ node that dials in | `rss`: a Rust database loaded from the producer's snapshot file (block 59), follows `a`; `far`: an empty C++ node started with `--peer <rss>` at block ~370 | `far` logged "Receiving snapshot from peer", got 3 headers, 23 parts, 1,668 rows from the Rust node, head 380, then followed to 573; state byte-identical to the producer's |
| 5. robustness | 11 kinds of client that upgrade on `/p2p` (28 connections: unix and TCP to the Rust node, unix to a C++ node): a block message that does not decode, an `InitMessage` of version 7, an empty message, a type x-peers does not know, a text message, bytes that are no frame, nothing, 20,000 messages of a peer type nobody handles, 20,000 of an x-peers type nobody handles, 48 messages of 1 MiB, a message of 17 MiB | 10 of 11: the Rust node does what the C++ node does (closes with a close frame; or leaves the connection open until the client goes: an unknown or empty or text message, silence, the floods it only reads). The eleventh is judgment call 2 (the C++ keeps the socket for good; `GET /peers` on it still listed the client at the end). Afterwards the Rust node's socket set is at its baseline (4 sockets, 3 WebSockets, 0 outgoing), its 3 peer connections are the ones it had, and the C++ node behind it still follows (block 560 of 561) |

Also seen in that run: C++ node `ce` (one of the three C++ nodes that peer
with each other) did not exit within 10 s of `POST /shutdown` and was
killed by the harness, so its database could not be dumped ("In the C++").

**The old phases, peers through the services** (final binary,
`/tmp/psinode-rs-peers-build/live-old-b-*.log`):

| Phase | Checks | Numbers |
|---|---|---|
| `through` | 6 of 6 | a C++ node whose only peer is the Rust node synced 130 blocks in 59 s, ended on block 220, 219 ids equal |
| `single --no-through` | 32 of 32 | catch-up 187 blocks in 27.5 s; live follow 130 s, at most 1 block behind; two SIGTERM restarts; 388 block ids and 1,511 rows byte-identical to the producer's, also read by the C++ psitest; `create-snapshot` identical |
| `bad` | 34 of 34 | the five corruptions behind relays: the same reasons and actions as the C++ node (the Rust node now dials the relay through x-peers and comes back on x-peers' schedule) |
| `cluster` | 17 of 17 | CFT, BFT, view change, CFT, election: 86 ids, 56 commits each reached within 3 s of the C++ follower (worst +0.04 s) |
| `kill` | 22 of 22 | 20 SIGKILLs (none / flush, mid-sync and mid-follow), each start recovered and went on |
| `http` | 4 of 4 | **720 of 726** requests answered alike while both followers follow the producer (it was 716: the 4 `/peers` answers are equal now, and `/config` with its `peers`); the 6 others are the one PSSZ error text; SIGTERM with open connections: 1.09 s |
| `snapshot` | 64 of 64 | as before, with the C++ nodes that are served a snapshot dialled by x-peers |
| `snapshot-cluster` | 34 of 34 | as before |

A first pass of the eight (`live-old-a-*.log`, with the binary of that
moment) had found two things, both fixed before the runs above: `single`
31 of 32 (the C++ producer logged "Broken pipe" when a Rust node was
stopped: "Stopping") and `http` 714 of 726 (the script started the two
followers differently: judgment call 8).

**Offline**: `cargo test --offline --workspace --no-fail-fast` in `rust/node/psizam`:
158 passed, 0 failed, 1 ignored (152 before: 4 in
`psinode-http/src/send_request.rs`, 2 in `psinode-http/tests/p2p.rs`; one
expectation of `psinode/tests/settings.rs` changed: `p2p` is reported only
without local services). In `rust/`, the node crates (`-p psinode-options
-p psinode-config -p psinode-prover -p psinode-net -p psinode-storage -p
psinode-difftest -p psizam`): 159 passed, 0 failed, 12 ignored.
`cargo clippy --offline --no-deps --all-targets -- -D warnings` is clean
for `psinode`, `psinode-http`, `psinode-native`.


### Judgment calls

1. **The native connector stays as a fallback** for a node without
   node-local services, behind no option: there is no x-peers there. With
   services it is not used at all (not even constructed with peers), so the
   peer path is not half moved: one link or the other.
2. **A dead socket is closed.** A WebSocket whose service failed on a
   message (x-peers aborts on a message type it does not know) is not
   asked for the next one; the C++ node then never reads that socket
   again, so it does not even see the client go away, and keeps the socket
   and its `PeerConnection` row until the node stops ("In the C++" below).
   The Rust node does the same up to the next message: when one arrives
   for a socket in that state it closes the socket (warning "the service
   failed on the last message and takes no more: closing"), and x-peers is
   told (`closeP2P`). A client that sends one bad message and nothing more
   is treated exactly as by the C++ (left open until it goes away, then
   removed).
3. **A bound on the peer manager's unwritten messages** (4,096 per peer,
   then the peer is closed), as the node's own link had; the C++ queue has
   none. Not reached in any run.
4. **`peer_id`s count from 0** in the order x-peers hands connections over
   (C++ `next_peer_id`), not socket numbers; the log line is "[peer N]
   Connected: socket S <endpoint>".
5. **Close frames**: code 1000 always (the C++ `close(code)` has "TODO:
   propagate code" and sends `normal`); after a close frame of its own the
   node waits 1 s for the peer's and then drops the connection, where the
   C++ waits without a limit (a peer connection has no close deadline
   there). On a WebSocket protocol error, an oversized message or invalid
   UTF-8 it sends the close frame Beast sends (1002, 1009, 1007).
6. **A connect timeout of 30 s** for `socketOpen` (the C++ leaves it to
   the system).
7. **`/native/admin/rs/sockets`**: a third Rust-only status target (how
   many sockets, WebSockets and outgoing requests the node has), for the
   live check that nothing leaks.
8. **The `http` phase starts its C++ follower with `--peer`** like the Rust
   node (it used `POST /connect`), so that `/config` and `/peers` are
   comparable; `/peers` is compared without `peerSocket` (the producer's
   own socket number for the connection, which is not the same for two
   nodes).

### What a C++ node does that this one still does not

* **Outgoing TLS**: `https://` peers, `tls-trustfile`. (TLS listeners exist: "TLS".)
* **Logging**: no `RemoteEndpoint` attribute on a peer's log lines (the
  endpoint is in the "Connected" line); a write to a peer that has gone is
  the connection's end at info, where the C++ logs "Broken pipe" at
  warning; a failed dial is logged as `GET x-peers.<host>/p2p: <error>`
  without a channel.
* **Persisting a peer list changed at run time**: a `PUT /config` on
  x-admin with other peers reaches x-peers (`onConfig`, all in the
  services) but the config file is not rewritten (`on_host_config` is not
  wired; "The HTTP server in the node"). Not run.
* **Reading ahead of a block being applied**: the node applies a block
  inside the handler of its message, so a peer's close frame (or anything
  else) behind unread blocks is seen only when those are done. A C++
  producer that is stopped while a Rust node is still syncing from it
  waits for the Rust node's answer to its close frame (the test harness
  kills it after 10 s). The C++ node hands a block to the fork database
  and reads on.
* `x-proxy` (outgoing HTTP of a service through the same `socketOpen`) is
  there and was not run.

### In the C++ (found by the `peers` phase; reproduced unless said)

* **A socket whose service failed is never read again.** `XPeers::recvP2P`
  aborts on an unknown message type ("Unknown message type: -16": the type
  byte printed as a signed char) or an empty message; `x-http::recv` fails
  before it sets the socket's `recv` flag again; the next message waits
  for a lock that nobody will take, the read loop is not restarted, and
  the connection's end is never seen. Live: a client that sent 20,000 such
  messages and hung up was still in the C++ node's `GET /peers` at the end
  of the run. (Not reproduced: judgment call 2.)
* **A C++ node with live `--peer`s may not shut down.** `POST /shutdown`
  closes its connections; x-peers' close handler dials each peer of the
  `peer` list again at once; the connections that this makes keep the
  server waiting. In run 8 and run 9 of the `peers` phase one of three
  C++ nodes that peer with each other (`ce`) logged the new connections
  and nothing more, and was killed by the harness after 10 s. (The Rust
  node refuses `socketOpen` from the moment it stops: "Stopping".)
* **A peer connection the node closes has no deadline**: after its close
  frame the C++ waits for the peer's as long as it takes (a client that
  does not answer keeps the socket; only UI sockets have
  `startCloseDeadline`).
* **`127.0.0.1:8080` is not a peer**: x-peers asks for `x-peers.<host>`,
  which does not resolve for an address literal (`psinode-net`'s connector
  tried the address as a fallback; x-peers does not).
* The duplicate rule, the reconnect schedule and `/connect` were compared
  and are equal by construction (the same wasm); what the comparison
  checks is that the native side gives the service the same events in the
  same order.

### Not verified

* Outgoing TLS (TLS listeners exist: "TLS"); `x-proxy`; peers changed through x-admin at run time;
  a peer user (`/users`, login tokens) instead of `--p2p`.
* The hand-over when x-peers rewrites the row outside a section
  (`Sockets::enable_p2p` with no `diff`): x-peers always does it inside
  one.
* More than a few peers per node, and a peer that reads slowly enough to
  reach the 4,096-message bound.
* Two Rust nodes far apart in height where the one behind dials (snapshot
  serving Rust to Rust through x-peers): only Rust to C++ was run.
* (Block production on this path is verified since the merge: the next
  section.)

### Existing files changed for T20

`git diff --numstat 01d7d7f2e` (added, removed):

| File (under `rust/`) | + | - |
|---|---|---|
| `psinode-http/src/handle_request.rs` | 12 | 1 |
| `psinode-http/src/lib.rs` | 5 | 1 |
| `psinode-http/src/node.rs` | 84 | 16 |
| `psinode-http/src/server.rs` | 124 | 22 |
| `psinode-http/src/websocket.rs` | 270 | 13 |
| `psinode-http/tests/support/mod.rs` | 61 | 1 |
| `psinode-native/src/db.rs` | 40 | 5 |
| `psinode-native/src/native_functions.rs` | 36 | 8 |
| `psinode-native/src/socket.rs` | 98 | 9 |
| `psinode/live/sync_live.py` | 813 | 15 |
| `psinode/src/http.rs` | 47 | 13 |
| `psinode/src/lib.rs` | 2 | 0 |
| `psinode/src/run.rs` | 65 | 7 |
| `psinode/src/settings.rs` | 4 | 2 |
| `psinode/tests/settings.rs` | 6 | 1 |

New files: `psinode/src/peer_manager.rs`, `psinode-http/src/send_request.rs`,
`psinode-http/tests/p2p.rs`. Not touched: `block_context.rs`, `fork_db.rs`,
`cft.rs`, `bft.rs`, `blocknet.rs`, `node.rs`, `psinode-net/src/*`,
`psinode-options`, every `Cargo.toml` and lock file (no new dependency:
`tokio-tungstenite`, `httparse` and `tokio` were `psinode-http`'s already).

### Seen on the way, not T20's

A Rust node that has peers to serve spends about 0.3 s per block between
"New head block" and its next log line (`reset_producers`,
`blocknet_on_fork_switch`, `gc` in `blocknet.rs`; median 0.27 s in the
pre-T20 `through` logs too, 0.00 s on a node with nobody to serve). With
the state checksum of every block that is 0.6 s a block in a debug build:
such a node gains about half a block a second on the chain while it
syncs, and the `peers` phase waits for it (up to 600 s) before it stops
the producer.


## Usage metering (gofractally/psibase#2389, gap c)

The port of the C++ usage meter (`UsageMeter.{hpp,cpp}`, `usage.{hpp,cpp}`,
gofractally/psibase#2270): who used how much of this node. Node-local, not
consensus; phase 1 measures and reports and refuses nothing. Code:
`../psinode-native/src/usage.rs` (identities, counters, retention, the
forwarding headers), `usage_meter.rs` (records, the meter, a connection's
identity, the two message rows), and the measuring points named below.
Tests: `../psinode-native/tests/usage.rs`, `tests/usage_meter.rs`.

**What is counted** (14 counters per identity, `UsageCounters`): HTTP
requests; bytes in and out (request and reply, WebSocket payloads);
WebSocket messages in and out; and elapsed time in nanoseconds of handling
requests and inbound messages (`requestNs`), of trial runs of pushed
transactions (`trialNs`, with `trxPushed`, `trialOk`, `trialFailed`), of the
service loads and compiles those runs waited for (`compileNs`), of signature
checks (`verifyRuns`, `verifyNs`) and of run continuations and other posted
runs (`callbackNs`). **Time is elapsed time, not thread CPU time**, so a
stall on cold data is charged (gofractally/psibase#2253).

**To whom**: `local:unix|loopback|node|unknown`, `ip:<v4>` or
`ip:<v6 /64>`, `account:<name>`, `peer:<address>`, `host:<app>`,
`visitor:<id>`, and per kind `expired:<kind>` and `overflow:<kind>`, which
keep the totals exact when records are dropped or the table (4,096 per
kind) is full.

* A connection is its address (`UsageConnection`, kept with the
  connection in `server.rs::session`); `Forwarded` / `X-Forwarded-For` are
  believed only from a unix socket, loopback or a `usage-trusted-proxy`.
* x-http says whose a request is by writing a `SocketIdentityRow`
  (`apply_socket_identity`): an account (then the request, its reply, a
  WebSocket it becomes and the runs it posts are the account's), or, with
  no session, the app host and the visitor id, which are counted in
  addition to the address (`UsageMeter::together`).
* A run is charged to whoever posted it (`note_run_posted` at the write of
  the run's row, `run_queue::call_run`), and what it posts inherits that.
  **A held push is charged to the account that pushed it**
  (gofractally/psibase#2368): x-run's `RunOriginRow` (`apply_run_origin`).
* A peer connection is `peer:<address>` from `enable_p2p` on, whoever the
  peer logged in as; a `WasmProducerMessage` is charged to the connection
  it arrived on (`peer_manager.rs` to `recv_wasm_producer`).

**Where it is stored**: in memory (atomics; a relaxed add per count), and
in `UsageRow`s of `nativeSubjective` (table 20), absolute values, written
every `usage-flush-interval` seconds (default 10) and once more when the
node stops; loaded at start. The settings are published as `UsageConfigRow`
in `nativeSession` for x-usage, which reads both and works unchanged. The
rows are gathered on a thread of the runtime and written by the node
thread, 128 per turn of its loop (`run.rs`); metering has no storage
session of its own (gofractally/psibase#2273).
`GET /native/admin/metrics` has the totals per kind (`write_om_usage`).

**Threads.** A request may run up to three times (inline, a query worker,
the node thread: `../psinode-http/NOTES.md`, "Phase 2 as built"). The
elapsed time of every run is charged where it ran, to whoever the request
belonged to at the end of that run; the request and its bytes are counted
once, by the run whose result is used (`LocalExec::run`,
`Node::request_usage`).

**Cost on the request path** (measured, `../psinode-http/tests/alloc.rs`,
which runs with a meter as a node does: 20,000 keep-alive GETs with no
session on one connection): **0 lookups under the meter's mutex and 452.00
allocations per request, the number without a meter**; every request
counted against `local:unix` and `host:x-admin`. What makes it so:

* the connection's record is resolved when the connection's identity
  changes, not per request (`UsageConnection`, as in the C++);
* the identity x-http names for a request (`SocketIdentityRow`) is looked
  up in the thread's own `UsageCache` (in its `SystemContext`): the record
  of an account, host or visitor the thread has seen, and the combined
  record of (connection, host, visitor). **Not in the C++**, which takes
  the meter's mutex for it on every request, from every HTTP thread
  (`applySocketIdentity`: `meter->find`), and allocates the combined
  record (first built here that way: 461 allocations and one acquisition
  of a mutex all service threads share, per request). A cached record that
  was dropped or evicted is looked up again; an overflow record is never
  cached;
* a count is a relaxed atomic add (four per request: requests, bytes in,
  time, bytes out; twice that with a host). The atomics of a record are
  shared by every thread that serves the same identity, as in the C++;
  they are not per-thread counters, so two threads serving one identity
  write the same lines. Not measured under contention.

The meter's mutex is taken for a new identity, by a posted run with no
origin, and by the flush; run origins have a mutex of their own, taken
where a run's row is written or removed and where a run starts (the node
thread).

**Differences from the C++**, all node-local:

* WebSocket messages are counted where the node thread hands them over
  (arrival from the connection's task, queueing for it), not where the
  bytes are read and written: a message queued for a connection that
  closes first is counted. An event stream's subscriber is charged the
  events queued for it, to the record its socket had when it subscribed.
* Reply bytes are counted when the whole reply was written; a reply that
  fails part way counts nothing (C++: the bytes transferred).
* `compileNs` is the time a pushed transaction's run spent loading or
  compiling services (`TransactionContext::unbilled_time`); the C++ counts
  the compiles the run started. This node compiles where a service first
  runs and has no bounded wait.
* The node's own `503` (a full queue, Rust only) counts reply bytes and no
  request.
* `/native/admin/metrics` has the usage lines only (the C++ memory, task
  and event metrics are not ported).
* Not ported: the C++ test "a flush racing subjective commits" (here every
  node-local write is the node thread's).

**Live check** (2026-12-03, macOS, release): `programs/psinode/tests/test_usage.py`
runs against `psinode-rs` through the C++ harness unchanged. The harness
is given a directory that holds a `psinode` wrapper (it sets
`PSINODE_RS_PREFIX` and execs `psinode-rs`, as `tools/rust-node/single-node.sh`
makes one), `share` and `rust/release/psibase` of a C++ build:

```sh
cd programs/psinode/tests
PYTHONPATH=../../../external/psio/python/src <python with requests and websockets> \
  test_usage.py --psinode=<prefix>/psinode --test-packages=<C++ build>/test-packages -v TestUsage.<test>
```

| test | `psinode-rs` | C++ `psinode` (same packages) |
|---|---|---|
| `test_identities` (address, account, host, visitor, CORS, the operator's report, quotas, metrics, restart) | OK | OK |
| `test_failed_trial` | OK | OK |
| `test_held_push` (gofractally/psibase#2368) | OK | OK |
| `test_run_origin_writer` | OK | OK |
| `test_signature_and_compile` | OK: compile charged to the first caller, 19 to 24 ms | OK: charged to `local:unix`, 13 ms |
| `test_websocket` | OK | OK |
| `test_logged_in_peer` (two nodes), `test_forward` (three) | not run | not run |

The harness's default config needs nothing the Rust node lacks for these
tests (`mount` is reported and not acted on; the node serves the packages
of its prefix). The compile of new code is charged to whoever's trial run
first runs it here; in the C++ node the install's own run had started it.
The two tests not run need more than one node at a time, which the machine
this was done on did not allow; they use plain `connect` between unix
sockets, no TLS.

## Production with peers through services (the merge of T20 and T23 to T25)

(Branch `rust-node-merge2`: `rust-node` at `32fdaa90b`, which had
production, merged with `rust-node-peers` at `00367a7c3`, 2026-12-02. The
sections "Production" and "Peers through services (T20)" describe each
side as it was built and tested alone; this one says what had to change
for them to be one node, and what was run that neither side could run.)

**A Rust producer's peers are x-peers', in both directions.** It is
started like a C++ producer (`-p name --p2p --peer ...`); x-peers dials
its `--peer`s and takes the nodes that dial it; every connection is handed
to the node's peer manager, and block production, CFT and BFT run over
those connections. Nothing in `producer.rs`, `cft.rs`, `bft.rs`,
`blocknet.rs` or `shortest_path_routing.rs` knows which link a peer is on.

### Who owns the database callbacks

`psinode_native::db::DatabaseCallbacks` has seven members. In the C++
`main.cpp` sets each once on the chain (`onChangeNextTransaction`,
`onChangeRunQueue`, `onSocketOpen`, `onSocketP2P`, ...). Here:

* **`psinode_http::node::Node::new` builds the whole set and calls
  `SharedDatabase::set_callbacks` once.** It is the only place that
  installs callbacks on a database that has an HTTP side (and
  `Node::shutdown_sockets` the only place that takes them away).
* Four are the HTTP crate's own: `run_queue`, `host_config`, `shutdown`
  (flags its `turn` reads) and `socket_open` (`send_request.rs`).
  `validate_host_config` is not set.
* Two belong to the node and are given in the `HttpConfig`, where `Node::new`
  finds them: `HttpConfig::socket_p2p` (the peer manager's queue,
  `peer_manager::Events::socket_p2p`) and `HttpConfig::next_transaction`
  (a flag the loop reads: "transactions available",
  `producer::HttpHooks::transactions_available`). `src/http.rs`,
  `Http::prepare`, sets both.
* A node without node-local services has no HTTP side; `run.rs` installs
  a set with `next_transaction` alone there (the other callbacks have
  nothing to call).

Before the merge each side had its own idea: the peers side added
`socket_open` and `socket_p2p` to what `Node::new` installs; the
production side, which was not to touch `psinode-http`, read the installed
set back, wrapped five of its members in a new set with `next_transaction`
and installed that (`producer::watch_next_transaction`). Merged as they
were, the second would have replaced the first and dropped `socket_open`
and `socket_p2p`: no outgoing connection and no hand-over, on a node that
compiles (after the two missing fields are added with `..Default`) and
starts. `watch_next_transaction` is removed.

### How a producer's messages reach its peers

One path, for every message and both kinds of peer:

1. The node queues `node::Action::Send { peer, frame, notify }` (and
   `Action::Disconnect`). Everything a producer sends ends there: a block
   to every ready peer (`blocknet_on_fork_switch`), `sendto` /
   `multicast_producers` / `multicast_producers_after_block` (routing
   envelopes to the next hop of each producer's route), `multicast`
   (state signatures), the CFT and BFT messages.
2. `run::drain_actions` gives the queue to the link that is active: with
   node-local services `peer_manager::PeerManager::async_send`, which
   writes to the connection's WebSocket
   (`ConnectionBase::async_write`); without them `psinode-net`'s link.
   The two are never active together, so a `PeerId` names one connection.
3. A connection of the peer manager is the same object whether x-peers
   accepted it on `/p2p` (an incoming peer) or opened it with `socketOpen`
   (a `--peer`, a `POST /connect`): the manager numbers them in the order
   they are handed over and does not know the direction. So routes
   (`routing.selected_routes`), `peer_has_block`, the write completions
   that pace blocks (`Node::on_sent`) and `disconnect_peer` work on
   incoming peers as on outgoing ones.

**Socket 0** (`SocketRow::producer_multicast`): a service's `socketSend`
on it (`x-http::sendProds`, which is how `r-transact` forwards a pending
transaction) lands in `ProducerMulticastSocket`'s outbox;
`Node::flush_production` signs one `WasmProducerMessage` per key and gives
it to `multicast_producers`, that is to step 1. A received one
(`Node::recv_wasm_producer`) goes to `x-http::recv` on socket 0. The
socket is installed by `Node::new_producer` in the socket set that
`Http::prepare` made just before (`run.rs` keeps that order), beside the
peers' WebSockets, which get numbers from 2 on.

**When the flush runs.** One pass of the loop is: an event (a deadline, an
HTTP job, one transaction of the queue, ...); the services' turn
(`Http::turn`: what sockets posted, one posted run of the run queue); the
peers' turn (`PeerManager::turn`, until nothing is queued: new
connections, one message per connection, ends); `flush_production`; the
actions. The flush moved behind the two turns in the merge: a posted run
of `r-transact` and a block from a peer are where "transactions
available", socket-0 messages and state signatures come from, and before
the move they waited for the next event (up to a block interval).

A peer's message reaches the node as an HTTP job (the WebSocket's read
ends on the node thread, inside a job) and is handled in the peers' turn
of the same pass; the connection is asked for its next message only then.
So between two messages of any peer the loop passes through its `select`,
whose first branches are the node's deadlines: a peer that sends a long
chain cannot keep a leader from its block timer for longer than one
block's execution.

### What changed in either side to fit the other

| Where | Change | Why |
|---|---|---|
| `psinode-http/src/handle_request.rs`, `src/node.rs` | `HttpConfig::next_transaction`; `Node::new` forwards it as `DatabaseCallbacks::next_transaction` | one owner of the callbacks |
| `psinode/src/producer.rs` | `watch_next_transaction`, `set_http_hooks`, `http_loan` and the thread-local `HTTP_HOOKS` removed; `HttpHooks` carries `transactions_available`; `install_native_endpoints(http, hooks)` | the production side reached `http.rs` around its signature because it was not to change it |
| `psinode/src/http.rs` | `Http::prepare(.., hooks)` sets `push_boot`, the key endpoints, `next_transaction` and `socket_p2p` in one `HttpConfig`; `Http::run(chain, job)` lends the chain's node to the job (`NodeLoan`); `Http::stop(chain, ..)` lends it too | the jobs that `stop` runs while the node shuts down were run without the loan (a `push_boot` in that second would have been answered "the node is not available"; not provoked) |
| `psinode/src/run.rs` | the callbacks comment and the no-services set; `flush_production` after the two turns; the loan is the `Http`'s | above |
| `psinode-http/src/server.rs` | `websocket_session` reads while it writes (an outbox, one message in flight) | found by the mesh phases: "What the merge found" |
| `psinode-http/tests/p2p.rs`, `tests/support/mod.rs` | the test of two large writes at once | |
| `psinode/src/lib.rs` | both modules | |
| `live/sync_live.py` | `rs_producer(listen=, producer=)`; `mixed_cluster(mesh=)`; the phases `produce-peers`, `produce-cft-mesh`, `produce-bft-mesh` | acceptance 3 and 4 |

Not changed: `peer_manager.rs`, `websocket.rs`, `send_request.rs`,
`psinode-native`, `cft.rs`, `bft.rs`, `blocknet.rs`, `node.rs`,
`shortest_path_routing.rs`, `settings.rs` (its two sides merged without a
conflict: `--p2p` is reported only without local services, `-p` and
`--key` are acted on). No new dependency.

What the two sides had assumed differently, and what became of it:

* *"The Rust producers dial; a C++ hub connects two of them."* With
  services the `--peer`s of a producer are dialled by x-peers (first
  failure retried after 30 s, then 60 s, ... as a C++ node), not by
  `psinode-net`'s connector every `--reconnect-seconds`. The four
  production phases pass unchanged with that (a Rust producer that is
  restarted dials at once; a C++ node that is restarted is connected to
  the hub by the script, as before). The hub is no longer needed: the
  mesh phases.
* *"`push_boot` and the keys reach the node through a pointer the loop
  lends to each HTTP job."* Still so; the loan now belongs to the `Http`
  and covers every place a job is run (read from the code: no request was
  sent to a stopping node). The peers' turn does not need it (it is given
  the node).
* *"The run loop drains the peer manager after every HTTP job."* Still
  so, and the producer's flush follows it.
* *"The native connector is a fallback only without local services."*
  Still so; a producer without local services (`tests/cli.rs`) dials
  natively and has no socket 0, as on the production branch.

### What the merge found: a connection that reads only between two writes

`psinode-http`'s `websocket_session` (T20) wrote a message to its end
(`ws.send(..).await`) inside its loop, and did not read the connection
meanwhile. Against a C++ node that is harmless (Beast reads and writes one
stream independently, so the C++ end always reads). Between two Rust nodes
it is a deadlock as soon as each has a message larger than the
connection's buffers for the other at the same moment: both write, neither
reads, for good. The connection stays open, x-peers lists it, nothing is
logged.

Two Rust producers that are neighbours do exactly that with the boot
block: both get it from the booting node and both forward it to every peer
that is not known to have it. First run of `produce-bft-mesh` (binary 1):
at 00:09:27 rb and rc each queued block 2 (11 MB) for the other; from then
until rc was restarted four minutes later rb received 2 messages from rc
and rc 3 from rb. The run passed all 126 checks: consensus and blocks went
over the other connections of the mesh, and the only trace was 8 "Wrong
message type" warnings on C++ node cc, through which the two nodes'
forwarded transactions were routed (a C++ node does not relay those:
"Production", "In the C++"). The same had happened in the first
`produce-cft-mesh` run (66 of 66).

Neither branch could have seen it: it needs two Rust nodes that are
neighbours and both have the block. T20 had no Rust producer and its two
Rust nodes that dial each other synced a chain whose blocks the other
already had from the C++ producer; production had no Rust neighbours.

Fixed in `psinode-http/src/server.rs`: the session keeps an outbox (C++
`WebSocket::outbox`), gives the stream one message at a time
(`start_send`), and polls the flush, the commands and, when the node has
asked for the next message, the read in the same wait; a close from the
node goes out when the outbox has (C++ `draining`). The write's completion
(`Written`) is reported when the message is flushed, as before. Offline:
`tests/p2p.rs`,
`two_nodes_that_write_a_large_message_to_each_other_at_once_both_get_it`
(two 12 MiB messages and a small one each way at once; without the fix it
fails after 20 s, with it it takes 5 s). Live: the mixed-cluster phases
and `produce-peers` now check every peer connection of every Rust node
that was open for 20 s or more for silence (fewer than one message
received per 10 s); on the logs of the two runs with binary 1 the check
names rb's and rc's connection and no other.

### The live phases of the merge

All in `live/sync_live.py`, C++ reference
`<home>/psibase-cpp-reference`, Rust nodes debug builds with the
node-local services of the reference, started through the C++ test
harness's `Node` class like the C++ nodes.

**`produce-peers`** (acceptance 3a, 3c, 3d, 4). Two chains.

* Chain 2 first, the reference: a C++ producer `ca` (unix socket and a
  loopback TCP port), and four nodes that do not produce and dial it: a
  C++ node and a Rust node over the unix socket, a C++ node and a Rust
  node over TCP (`--peer psibase.localhost:<port>`). A transaction is
  pushed to the C++ and to the Rust node. Then `ca` is killed with SIGKILL
  when every connection has been up for 40 s, and started again: who
  dials again by itself within 75 s is recorded.
* Chain 1: the Rust producer `ra` (unix socket and TCP) boots the chain,
  gets a key and signs a state checkpoint every second (`setSnapTime 1`).
  C++ node `1` was started with `--peer <ra's socket>` before the boot;
  C++ node `2` (`--peer psibase.localhost:<port>`) and the Rust nodes
  `rn` (unix) and `rt` (TCP), which do not produce, start at block ~30
  and sync from genesis. `GET /peers` on both ends of the four
  connections. A transaction pushed to node `1` and to `rn`. `ra` is
  killed with SIGKILL with its four incoming peers, restarted; then
  SIGTERM (must exit within 5 s), restarted: after each, who comes back
  by itself is compared with chain 2, and a peer that does not (there
  either) is told to connect (`POST /connect`) and must follow.
* The snapshot: C++ node `1` is stopped, `psibase create-snapshot` of its
  directory (the checkpoint in it carries `ra`'s signature), started
  again. `psinode-rs-load-snapshot` loads the file into a new directory,
  on which `rb` starts as a producer (`-p rb`, `--peer <ra>`): its block
  log starts at the snapshot. It gets a key and the producers become
  `[rb]`. An empty C++ node `3` then starts with `--peer <rb>`: it is
  behind the start of `rb`'s block log, so `rb` sends headers and its
  last snapshot, whose checkpoint `rb` signed itself; node `3` verifies
  it and follows.
* The end: checkpoints off, `rb` gets SIGTERM, everything stops at one
  block; block ids, verified checksums, the C++ nodes' logs, and the
  state of all seven nodes row for row against C++ node `1`.

**`produce-cft-mesh`, `produce-bft-mesh`** (acceptance 3b, and 3d between
producers): `produce-cft` and `produce-bft` (`mixed_cluster`, the same
producer sets, leader stops, SIGKILLs and checks) with `mesh=True`: no
hub. Every two producers have one direct connection whose direction is
fixed by the order of the names (the lower dials when the sum of the two
positions is odd): with `[ra, ca, cb, rb, rc]` that is C++ dials C++ x1,
C++ dials Rust x3, Rust dials C++ x3, Rust dials Rust x3; with the six
names of the BFT phase 3, 4, 5, 3. A Rust dialler has the other as
`--peer`; a C++ dialler is told `POST /connect`, as the C++ tests connect
nodes (judgment call 3). When a node is started again, the nodes that
dial it are told to connect at once (x-peers' own retry is 30 s and more
away). What the hub was looked at for is looked at on the running node
with the highest head, and at the end on the first C++ producer. In a
mesh:

* a leader of each kind the set has is stopped (the hub phases stop
  after two rounds; here up to two rounds more if the new leader is of
  the kind that was just stopped);
* a transaction is pushed to *every* running producer that is not the
  leader, after the set forms, after each leader stop and after each
  restart, and the pairings (pushed to -> leader, by kind) are counted;
  the run must have seen all four;
* the C++ nodes' logs: nothing above info about a peer, a block or
  consensus except "Wrong message type" for a relayed
  forwarded-transaction envelope (as in the hub phases) and what the
  transport says about a connection to a node that was stopped or killed
  at that moment (from its stop to 5 s after it was back);
* no peer connection of a Rust node went silent.

### Results (2026-12-02, binary 2; logs `/tmp/psinode-rs-merge2-build/live-*.log`)

Commands (from the repository root; a copy of the binaries in
`/tmp/psinode-rs-merge2-build/bin`, each phase in a new
`/tmp/psinode-rs-merge2-<stream>-<phase>` directory, two phases at a
time; the wrapper is `/tmp/psinode-rs-merge2-build/live.sh`):

```sh
B=<home>/psibase-cpp-reference
D=/tmp/psinode-rs-merge2-build     # bin/{psinode-rs,psinode-rs-load-snapshot,psinode-replay,ws-relay}, state-dump.wasm
L="python3 rust/node/psinode/live/sync_live.py --build $B --state-dump $D/state-dump.wasm --psinode-rs $D/bin/psinode-rs --tools $D/bin --keep --time-limit 1450"
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-peers    --work /tmp/psinode-rs-merge2-A-produce-peers
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-cft-mesh --work /tmp/psinode-rs-merge2-A-produce-cft-mesh
perl -e 'alarm 1500; exec @ARGV' $L --phase produce-bft-mesh --work /tmp/psinode-rs-merge2-A-produce-bft-mesh
# the thirteen older phases: the commands of "How to run" with these --psinode-rs, --tools
```

"Binary 1" is the merge commit (`8112277e4`); "binary 2" has the
`websocket_session` change and is the final code (`cmp` of the binary
that ran against a build of the final tree: equal). Every number below is
of binary 2 unless it says otherwise.

**Offline** (final tree): `cargo test --offline --workspace --no-fail-fast`
in `rust/node/psizam`: 162 passed, 0 failed, 1 ignored (161 before the
merge's new test); in `rust/`, `-p psinode-options -p psinode-config -p
psinode-prover -p psinode-net -p psinode-storage -p psinode-difftest -p
psizam::admission`: 159 passed, 0 failed, 12 ignored. `cargo clippy
--offline --no-deps --all-targets -- -D warnings` clean for `psinode`,
`psinode-native`, `psinode-http`.

**The thirteen phases that existed** (acceptance 2):

| Phase | Checks | Numbers |
|---|---|---|
| `single --no-through` | 32 of 32 | catch-up 188 blocks in 41.6 s (a second stream was running); follow 130 s, at most 1 block behind; 429 block ids and 1,552 rows byte-identical for both Rust nodes; `create-snapshot` of all four directories identical (39,530,597 bytes) |
| `bad` | 34 of 34 | the five corruptions: the same reasons and actions as the C++ node |
| `cluster` | 17 of 17 | 90 ids, 55 commits compared (worst +0.04 s), 1,058 rows |
| `through --through-blocks 120` | 6 of 6 | a C++ node behind the Rust node: 172 blocks, 1,247 rows byte-identical |
| `kill` | 22 of 22 | 20 SIGKILLs (none / flush, mid-sync and mid-follow), each start recovered; 329 ids and 1,400 rows for both nodes |
| `http` | 4 of 4 | 720 of 726 requests alike while both follow (the 6: one PSSZ error text); SIGTERM with open connections 1.10 s |
| `snapshot` | 64 of 64 | as before the merge |
| `snapshot-cluster` | 34 of 34 | as before the merge |
| `peers` | 102 of 102 | as on the T20 branch: C++ nodes dial the Rust node over a unix socket and TCP (block 94 in 10 s); reconnect at 30.0 s and 90.0 s on both kinds; duplicates (4, 2), (4, 2), (5, 2) in both trios; the snapshot to a C++ node that dials in; the 11 misbehaving clients; 18 nodes byte-identical to the producer (1,828 rows) |
| `produce --follow-seconds 60` | 39 of 39 | (script: judgment call 5; 38 of 39 without it) two SIGKILLs mid-production (stored head 62 and 65, nothing produced is missing); the late C++ node synced 67 blocks from genesis in 4 s and verified its first checkpoint at the block it started at; both C++ nodes and the producer 1,254 rows byte-identical; `psinode-replay` of the produced chain equal; SIGTERM 0.15 s |
| `produce-dev` | 13 of 13 | the dev packages (70) on a Rust and on a C++ producer, the same psibase commands and answers |
| `produce-cft` (hub) | 49 of 49 | (48 of 48 before the script's change) five leaders stopped (Rust -> C++ elected, C++ -> C++, C++ -> Rust, Rust -> C++, Rust -> Rust); 6 nodes on block 114, 1,056 rows byte-identical to the hub's |
| `produce-bft` (hub) | 75 of 75 | (script: judgment call 5; 73 of 75 without it) three SIGKILLs of a Rust producer mid-round, five leaders stopped (view changes to C++ and to Rust leaders); 7 nodes on block 155, 1,082 rows byte-identical; the three Rust producers signed 90 / 65 / 39 prepares and 86 / 65 / 35 commits, never two blocks at one height in one term |

Every stop of a Rust node on a signal in these runs took 0.12 to 0.28 s
(1.10 s in `http`, which waits for open connections).

**The combinations neither side could test** (acceptance 3 and 4):

| Item | Phase, what was run | Result |
|---|---|---|
| 3a. a C++ node dials a Rust producer and follows from genesis | `produce-peers` (52 checks, 0 failed): C++ node `1` with `--peer <ra's unix socket>`, started before the boot; C++ node `2` with `--peer psibase.localhost:<port>`, started at block 30 | `1` accepted every block from block 2; `2` synced from genesis in 10 s; `GET /peers` on both ends of each connection (and of the two Rust nodes' that dial `ra`) as a dialler and an acceptor; at the end both C++ nodes accepted 344 blocks with the ids the Rust producers logged, verified 506 and 104 state checksums against the Rust producers' signatures, logged nothing above info about a peer, a block or consensus, and are byte-identical to each other and to the four Rust nodes (1,650 rows) |
| 3b. mixed CFT cluster without the hub | `produce-cft-mesh` (64 checks, 0 failed): 5 producers, 10 direct connections (C++ dials C++ 1, C++ dials Rust 3, Rust dials C++ 3, Rust dials Rust 3); sets [ra,ca,cb] -> [ra,rb,ca] -> [ra,rb,rc] | five leaders stopped and restarted (Rust -> C++ elected, C++ -> C++, Rust -> C++, C++ -> Rust, Rust -> Rust); every node committed the reference's chain; after the end all 5 on block 132, 1,084 rows byte-identical; blocks of the final chain by ra 36, ca 26, cb 17, rb 33, rc 19; the C++ nodes logged nothing above info about a peer, a block or consensus (no "Wrong message type" either); no connection of a Rust node silent |
| 3b. mixed BFT cluster without the hub | `produce-bft-mesh` (129 checks, 0 failed): 6 producers, 15 direct connections (3, 4, 5, 3); CFT [ra,ca,cb] -> BFT [ra,ca,cb,cc] -> [ra,rb,ca,cb] -> [ra,rb,rc,ca] -> CFT [ra,rb,ca] | three SIGKILLs of a Rust producer mid-round, each caught up; nine leaders stopped (view changes: 14 s each; C++ -> C++, C++ -> Rust, Rust -> C++, C++ -> C++, C++ -> Rust, Rust -> Rust, Rust -> C++, C++ -> Rust; then the CFT election Rust -> C++); all 6 on block 241, 1,179 rows byte-identical; by producer ra 92, ca 71, cb 29, cc 14, rb 19, rc 15; the Rust producers signed 172 / 113 / 51 prepares and 160 / 111 / 45 commits, never two blocks at one height in one term; the C++ nodes: nothing above info about a peer, a block or consensus; no connection of a Rust node silent (73 looked at) |
| 3c. a C++ node far behind gets a snapshot from a Rust producer | `produce-peers`: `rb` on a database loaded from a snapshot file (checkpoint signed by the Rust producer `ra`), made the producer at block 316; C++ node `3`, empty, `--peer <rb>` at block 328 | `3` logged "Receiving snapshot from peer"; `rb` sent 5 headers, 23 parts, 1,626 rows; the snapshot is of block 327, which `rb` produced and whose checkpoint `rb` signed; `3` then accepted blocks 328..345 from it, verified 15 checkpoints, and is byte-identical to the others |
| 3d. transactions pushed to a node that is not the leader | between producers, direct neighbours, the mesh phases: pushed to -> leader, counted when applied | CFT mesh: C++ -> C++ 3, C++ -> Rust 4, Rust -> C++ 6, Rust -> Rust 8; BFT mesh: 11, 17, 18, 10. **To a node that does not produce: not forwarded, by either kind, to either kind**, as between two C++ nodes (judgment call 2): the four pushes of `produce-peers` were each answered with HTTP 200 and "Transaction expired" after 10.5 to 10.9 s and none was included |
| 4. SIGTERM of a Rust producer with incoming peers | `produce-peers`: `ra` with 4 incoming peers; `rb` mid-production with 1 incoming and 1 outgoing | exit status 0 in 0.13 s, both |
| 4. SIGKILL of a Rust producer with incoming peers | `produce-peers`: `ra` with 4 incoming peers (2 C++, 2 Rust; 2 unix, 2 TCP), at block 68 | the restart recovered its store and read head 68 (the last it had reported and produced), and it produced again. The two peers on the unix socket dialled again by themselves and followed 32.2 s (C++) and 34.0 s (Rust) after the restart; the two on TCP did not, which is what the same four kinds of peer did to the C++ producer of chain 2 (30.9 s, 30.9 s, not back, not back: "In the C++", 1); told to connect, they followed after 3.8 s and 11.2 s. The same after the SIGTERM and a restart (30.8 s, 32.6 s; then 3.6 s, 10.8 s); the restart produced again after 14 s ("In the C++", 3) |

**Runs with binary 1** (before the `websocket_session` change; logs in
`/tmp/psinode-rs-merge2-build/binary1/`): `through` 6 of 6, `single` 32 of
32, `bad` 34 of 34, `cluster` 17 of 17, `produce-peers` 48 of 48 (and a
first run of 33 of 38 that found "In the C++" 1 and 3 and judgment call
4), `produce-cft-mesh` 66 of 66, `produce-bft-mesh` 126 of 126: the two
mesh runs with the silent connection in them ("What the merge found").

**Verified and assumed.** Verified by a run: everything in the two tables,
and the three C++-only observations of "In the C++". Read from the code
and not provoked: that the jobs `Http::stop` runs had no loan before the
merge (no `push_boot` was sent to a stopping node); the bound on the time
between a peer's message and the next deadline ("When the flush runs").
Each mesh phase was run twice with binary 2 (the second runs, with the
final script: `live-C-produce-bft-mesh.log` 129 of 129, 6 nodes on block
244, pairings 11 / 17 / 18 / 10; `live-C-produce-cft-mesh.log` 74 of 74,
5 nodes on block 149, pairings C++ -> C++ 2, C++ -> Rust 14, Rust -> C++
1, Rust -> Rust 10; no "Wrong message type" on any C++ node in either)
and once with binary 1; `produce-peers` once with binary 2 and twice with
binary 1.

### Judgment calls (2026-12-02, nobody to ask)

1. **The owner of the database callbacks is `psinode_http::node::Node::new`**,
   with the node's two given in the `HttpConfig` (above). The alternative,
   building the set in `run.rs`, would have had `psinode-http` export its
   five closures and its own test binary install them a second way.
2. **Acceptance 3d as worded ("transactions pushed to a non-producing
   node are forwarded to the producer and included") is not what a C++
   node does, and the Rust node does what the C++ node does.** A node
   that is not in the producer set does not forward: C++
   `ProducerMulticastSocket::send` (`blocknet.hpp:260-277`) sends only as
   leader, follower or candidate, and so does `Node::send_producer_messages`.
   With two C++ nodes the push is answered after 10 s with HTTP 200 and
   `"error":"Transaction expired"`; `produce-peers` pushes to a C++ and to
   a Rust node that do not produce, on a chain with a Rust producer and
   on one with a C++ producer, and checks that all four answer as the
   C++ pair does (they do: nothing is forwarded, nothing is included).
   What *is* forwarded, a transaction pushed to a producer that is not
   the leader, is checked in all four pairings between direct neighbours
   by the mesh phases. No check was written that expects the C++ pair to
   do what it does not.
3. **In the mesh phases a C++ dialler is connected with `POST /connect`**
   (as `programs/psinode/tests` connect nodes), a Rust dialler has
   `--peer`. A C++ node with `--peer`s that are up may not shut down
   ("Peers through services", "In the C++"), and these phases stop and
   restart leaders. A C++ node that dials a Rust producer because of its
   own `--peer` is `produce-peers`.
4. **A peer that does not dial again by itself is told to connect.**
   Which peers come back after their peer was killed is x-peers'
   schedule, the same wasm in both kinds of node; `produce-peers` measures
   it on a C++ producer first and requires the same of the Rust producer's
   peers (below, "In the C++", 1). The peers that do not come back there
   either get a `POST /connect`.
5. **The phases of the production branch were changed in two places, not
   the node**, where they had relied on the Rust node's own connector
   trying its `--peer`s every second: `produce` (the Rust producer is told
   to connect to the C++ node that starts late) and the hub phases (the
   Rust producers are told to connect to a C++ producer that was
   restarted). x-peers tries a `--peer` that went away at once, then after
   30 s, 60 s, ..., on a Rust node as on a C++ node. With the binary of
   the merge and the unchanged script `produce` failed 1 of 39 (the late
   node verified its first checkpoint 25 blocks after its start: the
   producer dialled it 25 s after it was up) and `produce-bft` 2 of 75 (a
   transaction pushed to a C++ producer 12 s after its restart was not
   forwarded to the Rust leader, which dialled it again 18 s after its
   restart); both pass with the two connects.
6. **`websocket_session` drains its outbox before it closes** a
   connection the node closed, as before the change (then because the
   commands were handled one after another) and as the C++ (`draining`).

### In the C++ (found by the merge's phases; shown with C++ nodes only)

The three scripts are `/tmp/psinode-rs-merge2-build/scripts/` (`fwd_ref.py`,
`tcp_reconnect_ref.py`, `restart_ref.py`: C++ nodes of the frozen
reference and nothing else).

1. **A node that dialled its peer over TCP does not dial again** when the
   peer is killed and started again; one that dialled a unix socket does
   (at once, which fails, and 30 s later). C++ node to C++ producer: the
   unix dialler is back after 30 s, the TCP dialler logs "End of file"
   and nothing more (140 s watched; in `produce-peers` 75 s, on the Rust
   producer's chain 100 s). A Rust node that dialled over TCP does the
   same, to either kind of producer: it is x-peers' decision. Why it
   decides so was not looked into.
2. **A transaction pushed to a node that is not a producer is never
   applied** (judgment call 2): accepted with 200, answered "Transaction
   expired" when its expiration passes.
3. **A producer that is started again computes the state checksum of
   every checkpoint whose revision is still in its store.** The
   constructor of `ForkDb` reads blocks back from the head for as long as
   the previous block's revision exists (`ForkDb.hpp:2217-2257`), and with
   a checkpoint in every block (`setSnapTime 1`) that is every block since
   the first checkpoint; the first commit after the start then walks all
   of them. C++ producer at block ~150: "Read last committed block" names
   block 13, and its next block is produced 0.7 s after the start. The
   Rust node does the same thing and computes each checksum on the chain
   thread: 0.07 to 0.3 s each in a debug build, so a Rust producer that is
   restarted with 290 such checkpoints produced one block and then nothing
   for 80 s (first run of `produce-peers`, where the restart came late;
   the phase now restarts it at about 110 blocks: 14 to 16 s). Not
   changed (it is what the C++ does); the cost is the open issue below.

### Not verified, and open

* **Restart time of a Rust producer with many checkpoints** (above, 3):
  linear in the number of checkpoints since the store last dropped a
  revision, on the chain thread. A release build was not measured. Open.
* **Two Rust nodes far apart where the one behind dials a Rust producer**
  and is sent a snapshot: only a C++ node was served by a Rust producer.
* **A mesh with more connections than one per pair**, peers that
  reconnect by x-peers' own schedule in the middle of a round (the mesh
  phases tell diallers to connect at once), duplicate connections between
  producers.
* **`produce-peers` and the mesh phases were each run a few times** (the
  runs are listed above); no run produced a fork. Which pairings a mesh
  run sees depends on who is elected: the CFT mesh has few C++ leaders
  with a Rust non-leader (1 such push in its second run), so its "all
  four pairings" check can fail on a run where none occurs; the BFT mesh
  saw each pairing 10 times or more in all three runs.
* **TCP between producers**: the mesh phases use unix sockets;
  `produce-peers` has a C++ node and a Rust node that follow a Rust
  producer over loopback TCP, by name.
* Outgoing TLS, peer users instead of `--p2p`, `x-proxy`: as in the two sections
  before.
* The session change (`websocket_session`) on UI WebSockets and other
  services' sockets: they go through the same loop; only the peers'
  traffic and `psinode-http`'s tests exercised it.

## Catch-up (Rust only)

A node that is sent a chain's past executes it in runs (`psinode_native::fork_db`,
"Catch-up"; `blocknet::recv_block`): below the irreversible point of a run no
state is stored per block and the head is published at the end of a slice of
at most half a second; the commits of a run are paid a block at a time with a
budget of their own and can be owed across calls.

What a node that is stopped in the middle does not do:

* Killed, it starts again from the head it last published and executes again
  what it had executed past it.
* Stopped in good order (or killed) with commits owed, it does not make them:
  after the restart the commit point is the stored head it starts from, and
  the blocks between the old commit point and that head never have
  `on_commit` run. A block among them that has a scheduled snapshot does not
  get its state checksum computed, compared with the producers' signed one, or
  signed by this node. The node says how many when it stops ("Stopping with
  the commits of N block(s) that have a scheduled snapshot not made"). Every
  checksum the node does compute is compared as always. Paying the owed
  commits at a stop was not chosen: a checksum costs about 70 times what
  executing a light block does, and a stop is to take under five seconds.
* A relayed signature of the state of such a block is not taken (the state
  was not kept) and the peer is not disconnected for it.


## Gap 12: a snapshot file, the block log, a full store (2026-12-06)

The contract (what the C++ does, file and line, and what the Rust node
does) is `SNAPSHOT-AND-BLOCKLOG.md`. This section is what was added and
how it is tested.

### What was added

| Program / module | What |
|---|---|
| `psinode-rs-create-snapshot [-b] [-z] DATABASE FILE` (`src/create_snapshot.rs`) | the port of `psibase create-snapshot`. The same bytes from the same directory, but for the rows of database 1, which the C++ program does not write yet (`SNAPSHOT-AND-BLOCKLOG.md`, "Rows of 1"). `-s KEY-FILE` is refused (a private key in a file) |
| `psinode-rs-truncate-block-log [--start N] [--dry-run] DATABASE` (`src/truncate_block_log.rs`) | **not in the C++**: removes the blocks below `N` from a stopped node's log, leaving what a start from a snapshot leaves. Refuses above the newest snapshot the node can send |
| `src/storage_full.rs`, `run.rs`, `node.rs` | the storage-full stop: the C++ node's two critical lines, status 1; from the refusal on the node takes no more peer messages |
| `psinode-rs-verify-store DATABASE` (`src/verify_store.rs`, `psinode-storage` `verify_store`) | the engine's `FullVerify`, then every row of every stored state read once |
| `psinode-storage` `full_info` | a refused write is reported with the engine's numbers (was: the configuration's) |
| `psinode-native` `SharedDatabase::stored_revision_ids` | the one addition to `db.rs`: the ids that have a stored state |

### Tests

| Where | What it shows |
|---|---|
| `src/create_snapshot.rs` (6 unit tests) | the bytes of a row and of the gzip header; the blocks a snapshot needs for each shape of consensus change (`consensus_change_steps`, a pure function of the `ConsensusChangeRow`s); the two C++ thresholds and where they differ |
| `src/truncate_block_log.rs` (3), `src/storage_full.rs` (2) | what is kept; the C++ lines, digit for digit; a refusal on another thread ends the loop's wait |
| `tests/create_snapshot.rs` (7 tests; needs the kept capture, the corpus and the C++ build) | the Rust program's file against the capture's `a.snapshot`, `a.light.snapshot`, `b.snapshot` and against the C++ program run again on the same copy, with and without `--blocks`, for both nodes of the capture: **byte-identical** (against a file of the C++ program: without the Rust file's rows of database 1, which are held to the file's own state instead); the Rust-made file loaded by the Rust loader and by the C++ `load-snapshot`, and made again by both from what each loaded: the same file; capture files loaded and made again; truncation: the log before and after, `create-snapshot` before and after by both programs, the C++ `create-snapshot --blocks` and `load-snapshot` on the truncated directory, `ForkDb` on it, the store verified; no signed snapshot: no file, nothing truncated, in both programs; the command lines; `--gzip` and standard output |
| `tests/storage_full.rs` (1 test, a store of its own bounded at 256 MiB) | the write that has no room is refused, the node is told the engine's numbers, the store closes cleanly and verifies, holds every block stored before, stops again with the same limit, goes on with the limit raised |
| `live/sync_live.py` `create_snapshot` (every phase that makes a snapshot file: `single`, `produce`, `snapshot`, `snapshot-cluster`, `peers`, `produce-peers`, ...) | each time the C++ program makes a file, the Rust program makes one from the same directory, and the two are compared whole. Not changed and not run since the Rust program writes the rows of database 1 (gofractally/psibase#3522): on a chain with pages the two files differ by those rows, so the check fails there until the C++ program writes them too |
| `live/sync_live.py --phase snapshot-make` | three directories (C++ producer, C++ follower, Rust follower), with and without `--blocks`; `--gzip`; the Rust-made file loaded by both load programs (same words, same rows); truncation of a Rust node's and of a C++ node's directory, read back by the C++ `psitest` and by `psinode-rs`; both truncated nodes restarted, an empty C++ node and an empty Rust node behind each are sent a snapshot; a Rust node on the database loaded from the Rust-made file becomes the producer and produces; every node's state at the end against the C++ node's |
| `live/sync_live.py --phase storage-full` | a Rust and a C++ follower with `database-max-size` 192 MiB on a chain that needs about 254 MiB: the Rust node exits with status 1 and exactly the two critical lines, its store verifies and holds the chain up to a block of the producer's, it stops again with the same limit, catches up without it, state byte-identical at the end; what the C++ node says last is recorded (a consensus failure: see the contract) |

`rust/CMakeLists.txt` runs the two phases as `rust-node-live-snapshot-make`
and `rust-node-live-storage-full` (`ctest -L rust-node`: 28 entries).

### Results

Against the C++ build of `~/psibase-ea-build/head` (797cca2ef with that
session's uncommitted changes; my own C++ build had not been made yet), on
the Mac, 2026-12-06:

| Run | Result |
|---|---|
| `tests/create_snapshot.rs` with the kept capture | node `a`: 79,381,041 bytes (`--blocks`) and 40,048,032 bytes, node `1`: the same sizes: identical to the capture's files and to the C++ program run again; the Rust-made file loads in both, and both make it again; truncation 2 -> 62 of a log 2..72 (head 76): 53 blocks and 53 proofs removed, 7 headers kept, in 55 stored states; the C++ programs write the same files from the truncated directory |
| `--phase snapshot-make` | 70 of 70 checks: six files identical (38,755,736 / 76,800,429 bytes for the producer); gzip headers equal (`1f8b08000000000000ff`), compressed 19,583,599 bytes by the Rust program and 19,409,834 by the C++, both inflate to the file; truncation 2 -> 108 of both directories (99 blocks and 99 proofs removed, 7 headers kept, 96 stored states); four empty nodes were sent a snapshot by the truncated nodes; the Rust producer's first block 137; nine nodes ended on block 158 with 1,382 rows byte-identical |
| `--phase storage-full` | 16 of 16 checks; the Rust node stopped at block 3 of 29 ("64 MiB of 192 MiB"), the C++ node with "192 MiB of 192 MiB" and then "Exiting because of consensus failure" |

Against the C++ build of this checkout (`~/psibase-rs-snap-build/cmake`),
`ctest -L rust-node`, 28 entries:

| Run | Result |
|---|---|
| first, at `bffde5369` | 27 of 28: `rust-node-live-storage-full` failed. The node logged that its store was full and executed the block that had no room 3,921 times in five minutes. Fixed in `5121b037f` (`fork_db.rs` `execute_block`: such a block is not marked invalid and no other fork is tried) |
| `rust-node-live-storage-full` alone, three times, at `5121b037f` | 3 of 3, 48 to 51 s each |
| second, at `5121b037f` | **28 of 28**, 3,568 s; `rust-node-crates` (with `PSINODE_REQUIRE=1`, so `tests/create_snapshot.rs` and `tests/storage_full.rs` ran against this build's captures and C++ programs) 368 s, `rust-node-live-snapshot-make` 182 s, `rust-node-live-storage-full` 48 s |

### After the review (2026-12-06, branch `claude/rs-gap-snapshot-finish`)

| Item | Change | Test |
|---|---|---|
| a full store and a failing block | the arm "not invalid, stop" is taken by the block's own typed error, not by a flag of the store (removed) | `psinode-native/tests/fork_db_full_store.rs` (3): a good block refused for space, a bad block while the store is full, a bad block below an irreversible block; `storage_full.rs` unit test of `Watch::block_refused` |
| truncation: the bound | the lower of the snapshot block and the last irreversible block | `truncate_block_log::tests::the_start_is_bounded_...`; `tests/create_snapshot.rs` `truncating_the_block_log` against `ForkDb`'s start |
| truncation: memory | the log is walked a row at a time | the same tests |
| truncation: a stop in the middle | every commit flushed in order (`sync_local`); the program killed at three points | `tests/create_snapshot.rs` `a_truncation_killed_in_the_middle_is_finished_by_the_next_run` |
| the snapshot file | `fsync` of the file, rename, `fsync` of the directory | `the_program_writes_the_file_and_gzip_inflates_to_it` (the path; a power loss is not tried) |
| gofractally/psibase#2424 | both loaders ask for `(n + 2) / 3` | `doc/consensus/vectors/snapshot-signature-threshold.json`, read by `libraries/net/test/test_vectors.cpp` and `tests/snapshot_threshold_vector.rs` |

### Not verified

* (Traced since: `ForkDb::async_switch_fork`'s own loop, see
  `psinode-native/tests/fork_db_full_store.rs`.) Which loop executed the refused block again and again before
  `5121b037f`: not traced at the time. The cut is where the block fails; the phase
  passed 4 of 4 times since, and had passed once before the fix too.
* Linux. Everything was run on macOS (arm64) only.
* `psinode-rs-create-snapshot` on a directory a node is running on (the
  engine refuses a read-only open of a store its writer holds; not tried
  against a running C++ node, whose own tool behaves as the engine decides).
* A BFT chain whose producer count is a multiple of 3 (the threshold
  difference): shown by arithmetic only, no such chain was made.
* A peer behind a node that has a short log and no sendable snapshot: read
  from the source, not tried (the truncation program refuses to make one).
* The disk-bound stop ("The database cannot grow: the disk has ..."): the
  line is unit-tested; no filesystem was filled.
* Truncation of a store with forks above the last irreversible block, and
  of a chain in the middle of a producer change: the rule is tested as a
  pure function (`consensus_change_steps`), the live runs truncated chains
  whose changes had ended.
