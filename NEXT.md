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

**Where this tip stands.** The branch was built as a whole for the first time on 25 December
on the Linux build machine (both nodes, every package, warnings denied), four merges before
this tip; what those four merges add has not been built there yet (see "What was run").

- The Supervisor and the browser library now pack and sign the new bytes too (unit tests
  only). NO browser has run against a chain of this branch: which browser flows work end to
  end is not shown.
- No chain of this branch has been booted yet at this tip; one chain of each kind of node with
  one signed transaction is the next thing run.
- One recorded file is stale and its reader red in both languages: the `BlockMessage` frame of
  `doc/consensus/vectors/peer-messages.json`, until it is captured again from a chain of the
  new form.
- A transaction that names a slot of the record never written is refused in two wordings: by
  the node's check of proofs with "the transaction names a block this chain does not hold",
  and when pushed over HTTP by Transact with "transaction references non-existing block". Both
  nodes agree; one wording is to come.
- Written down and NOT acted on by any node or service (step 3): what an upload of code
  states (`doc/consensus/claims.md`, section 5; `vectors/stored-code.json`). A node of this
  branch stores code as it is given, not compressed.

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
| The same: the Supervisor's own packer and its readers of the head | to come | #3275 | whole |
| The upload rule (compressed code, stated size): rules and vectors | to come | #2480 | rules only |
| Claims by code id; code stored compressed | to come | #3275, #2480 | not yet |
| The budget metered and billed | to come | #3275 | not yet |
| The browser's signers, refusals and edge cases, the whole test set | to come | #3275 | not yet |

## What was run

| State | Built | Tests |
|---|---|---|
| the six members, merged | not yet | workspace-hack check: current; compare self-test: passed |
| + the rules in the Rust library | `psibase` crate, macOS | `claims_vectors`: 8 of 8 passed |
| + step 2, Rust half | Rust library, Rust node, macOS | see below |
| + step 2, C++ half | whole, Linux, warnings denied | see below |
| + step 2, terminal and pages | their crates and pages, macOS | their own unit tests (see below) |
| + the browser core, the library's reader, the upload rule | not yet as a whole | see below |

Step 2, Rust half, on macOS at the tip that was merged: library `claims_vectors` 14,
`sign_for_block` 5, unit tests 223; node `system_services` 17, `state_deltas` 14,
`index_threads` 36, `index_vectors` 2, `ui_event_publish` 4, psinode-net `block_sections` 1,
psitest `index` 3, the consensus simulation 127 and `delta_join` 8, all passed.

The whole branch on the Linux build machine, 25 December (tip `692452e4db`, then with the
C++ half's test mends `4d7f768259`): built, no compile error in either language. Its first
pass failed in 6 package steps on files they had just made and passed when run again; the
cause was not found (the machine was short of memory and a job had been stopped in the same
tree). Of the 25 test entries of the new features 20 passed at once; three were tests that
had to follow the tree (mended, then passed: the consensus simulation's BFT set, the storage
layout, Transact's own tests); one is the stale frame; one was two stale headers in the Db
test's copy of the recorded rows (mended in this tip, NOT run yet). The C++ two-fork test of
the named block ran for the first time: 29 assertions passed. Rust there: `claims_vectors` 14,
`psio_twins` 4, `sign_for_block` 5, `state_deltas` 14, `system_services` 17, `block_sections`
1, the simulation's named-block test 1; `golden` 11 of 12 (the stale frame). NOT built there:
the C++ tests of psitest (that tree is set up for the Rust tester).

Step 2, terminal and pages, their builders' figures at their own tips: terminal client 299
passed and 1 more with a vault peer; common-lib 395 of 401 (6 to do); the Supervisor 2,678
passed, 16 skipped; Vault's pages 421; Invite's pages 100; the admin page 293 and its wasm
crate 8; Transact's plugins 32 and 9, the plugins' GET 6. No node and no browser was run.

This tip on macOS: the library's `claims_vectors` 18 and `psio_twins` 4 passed. Nothing else
of it was built here.

Each member was built and tested at its own tip before it was merged here; the merged state is
built on the Linux build machine and this table says what that showed.
