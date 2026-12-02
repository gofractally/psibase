# Rust node port: notes for review

Kept while the port is worked on unattended (from 2026-12-02). The plan is
`rust-node-port-plan.md`. Each crate has its own `NOTES.md` with the detail;
this file is the short list of what needs a person.

## Found in the C++ node (reproduced in Rust as it is, nothing changed)

Listed most serious first. None was changed in the C++: each is either a
consensus rule as the network runs it, or needs your decision.

1. **Stack cost undercount (psizam parser), and the native stack running out
   before the budget.** After two instructions that end reachable code in one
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
7. Small: `create-snapshot` leaves a partial file when it fails;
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
- **Config and logging are in a new crate, `psinode-config`.**
- **The first milestone uses a native outgoing-only peer connector.** In C++
  the `/p2p` handshake is done by the `x-peers` wasm service.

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
| T15 peer link | in progress | |
| T09 native functions, T10 contexts, T11 block context, T12 auth and verify, T13 replay (milestone M0) | done | four C++ chains (383 blocks) replay to the C++ state: 291 signed state checksums, 8,200 rows, 173 transaction traces, 114 native-function cases equal; `rust/psinode-native/NOTES.md` |
| T14 onward | not started | |
