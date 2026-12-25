# bytemaster/next: the happy path, basic tests only

This branch is NOT the integration head. It exists so that work which needs the coming changes
of consensus can be built against them now, while the long test runs for landing on
`bytemaster/head` go on beside it.

- It moves forward only, by merges. Nothing on it is rewritten.
- Before a push only the new features' own tests are run. The whole test set, the mixed network
  of both nodes and the browser walks are run for `bytemaster/head`, not here.
- Nothing lands on `bytemaster/head` from here. Every member lands there by its own pull
  request, with the whole test set.
- A chain booted from this branch is thrown away at the next change of bytes. Nothing migrates.

## What a builder assumes

`doc/consensus/claims.md`: what a transaction and a claim look like, how verify code is named
by the hash of its code and uploaded, how the budget for a transaction's proofs is stated, what
a key signs, and which of it is fixed and which may still move. The vector files it names are
under `doc/consensus/vectors/`.
`doc/consensus/claims-build.md` is for builders of the nodes and services: the steps, and
where each rule is enforced.

**What the code on this branch does today (step 2 of five):** the libraries, both nodes,
Transact and the terminal client pack the NEW header (13 bytes: expiration, flags, the index of
the block it names, the budget). A key signs `signedHash`, the hash over the named block's
whole id and the transaction's id, and the node keeps the record of recent blocks that the
index is read from. A signer reads the head as 67 packed bytes from `GET /common/tapos/head`.

**Not yet true of the code:** a claim still names an account (step 3 makes it the hash of the
verify code and stores code compressed), and the budget is stated but not metered or billed
(step 4). `doc/consensus/claims-build.md` has the steps.

**What does not work at this tip.** The package set has not been built as a whole yet: its
last two crates (Transact's `query-auth` and `admin` plugins) were switched and
compile-checked alone. The Supervisor's own packer still writes the old bytes, so on a chain of
this branch a transaction the Supervisor packs itself is refused; sign-in and what Transact's
plugins pack, sign-up by passkey, invitations, the node's admin page and the terminal client
use the new bytes. Which browser flows work end to end is not shown until a chain of this
branch has been booted. Two recorded files are stale and their readers red:
the `BlockMessage` frame of `doc/consensus/vectors/peer-messages.json` (until it is captured
again from a chain of the new form), and the list of action names in
`libraries/psibase/common/tests/rust-twins.json` (until the C++ build writes it again: it
still names Transact's `headTapos`).

## What is on it

| Member | Pull request | Design | On this branch |
|---|---|---|---|
| The integration head | | | `adacb95564` |
| The transaction tree in the block header | #3280 | #3278 | whole |
| The proof of inclusion for the sender | #3289 | #3278 | whole |
| The browser checks the proof and keeps it | #3285 | #3278 | whole |
| Home's settings | #3294 | #3293 | whole |
| The compare tool: lines made anew in every run | #3295 | #3077 | whole |
| The new bytes: document and vector files | to come | #3275, #3274 | whole |
| The new rules as functions of the Rust library (`claims.rs`) | to come | #3275 | whole |
| The new header and `signedHash`: libraries, both nodes, Transact | to come | #3275 | whole |
| The same: terminal client, Vault's and Invite's pages, the admin page | to come | #3275 | whole |
| The same: Transact's plugins that sign; a plugin's GET as bytes | to come | #3275 | whole |
| The same: the Supervisor's own packer and its readers of the head | to come | #3275 | not yet |
| Claims by code id; code stored compressed | to come | #3275, #2480 | not yet |
| The budget metered and billed; the size claim of a `setCode` | to come | #3275, #2480 | not yet |
| The browser's signers, refusals and edge cases, the whole test set | to come | #3275 | not yet |

## What was run

| State | Built | Tests |
|---|---|---|
| the six members, merged | not yet | workspace-hack check: current; compare self-test: passed |
| + the rules in the Rust library | `psibase` crate, macOS | `claims_vectors`: 8 of 8 passed |
| + step 2, Rust half | Rust library, Rust node, macOS | see below |
| + step 2, C++ half | not yet | vector reader alone: 20,801 assertions in 14 cases |
| + step 2, terminal and pages | their crates and pages, macOS | their own unit tests (see below) |

Step 2, Rust half, on macOS at the tip that was merged: library `claims_vectors` 14,
`sign_for_block` 5, unit tests 223; node `system_services` 17, `state_deltas` 14,
`index_threads` 36, `index_vectors` 2, `ui_event_publish` 4, psinode-net `block_sections` 1,
psitest `index` 3, the consensus simulation 127 and `delta_join` 8, all passed. psinode-net
`golden` 11 of 12 and the library's `psio_twins` 3 of 4 (the two stale files above). The
signers outside the library and the service tests were compiled, not run. The files of recorded
blocks were written again by the Rust node; the C++ readers of them have not run.

Step 2, C++ half: written on the Linux build machine and never compiled as a whole (its vector
reader was built alone). Its first build is of this branch.

Step 2, terminal and pages, their builders' figures at their own tips: terminal client 299
passed and 1 more with a vault peer; common-lib 378; Vault's pages 421; Invite's pages 100; the
admin page 293 and its wasm crate 8; Transact's plugins 34 and 11, the plugins' GET 6. No node
and no browser was run.

Each member was built and tested at its own tip before it was merged here; the merged state is
built on the Linux build machine and this table says what that showed.
