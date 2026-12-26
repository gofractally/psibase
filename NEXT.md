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

**Build against the Rust node program.** From this tip on, the branch moves when a piece is
built and tested on the Rust side: the Rust node program, the Rust builds of the services,
the Rust tools. The node program written in C++ follows. What it lacks on this branch is
listed below ("What the node program written in C++ lacks"). A chain for work on this
branch is run on the Rust node program.

**What the code on this branch does today (step 2 of five, and the first part of step 3):**
the libraries, both nodes, Transact and the terminal client pack the NEW header (13 bytes:
expiration, flags, the index of the block it names, the budget). A key signs `signedHash`,
the hash over the named block's whole id and the transaction's id, and the node keeps the
record of recent blocks that the index is read from. A signer reads the head as 67 packed
bytes from `GET /common/tapos/head`.

New in this tip: CODE IS STORED COMPRESSED. Code is one Brotli stream, and whoever gives it
to the chain states what it inflates to. `setcode`'s `setCode` and `stageCode` take one more
argument, `inflatedSize`; a code row and a service of the first block have the member too
(`doc/consensus/claims.md`, section 5; `vectors/stored-code.json`). The node holds a row to
its stream and its stated size when the row is written, and counts it once, as the larger
of its bytes and 4 times the stated size. The Rust tools compress (the first block, an
install). The C++ package library, the C++ tester and the node's own install store a
module in a stream that holds it not compressed (`codeNotCompressed`; in Rust
`code_not_compressed`), which any caller may do. The node's own page for a service's code
answers the stored stream with `Content-Encoding: br`. Use a new chain and a new node
directory: nothing made before this tip is carried over.

**Not yet true of the code:** a claim still names an account (the second part of step 3
makes it the hash of the verify code; that part is built and tested in the Rust node
program and the Rust builds of the key services on its own branch, and is not here yet),
and the budget is stated but not metered or billed (step 4).
`doc/consensus/claims-build.md` has the steps.

**What the node program written in C++ lacks on this branch.** Stored code is built in it,
and its test against the vector file passes. No chain has been run on it, and none of its
tests puts a code row through a transaction. One fault is known, found by reading: where a
code row is written over a row that is there, outside the first block, the count reads the
old row after its memory was used again, so the count can differ from the Rust node
program's. Do not run a chain on it until that is mended. Its captures of a running chain
are of the old form of a code row, so four tests of the Rust node that read them were red
on the Rust half's own branch and are expected red here
(`the_fallback_case_both_nodes_run`, `native_rows_decode_as_their_tables`,
`captured_state_reads_back_and_hashes_to_the_signed_checksum`,
`blocks_signed_with_every_kind_of_key`); the Rust test `psio_twins` is red until the C++
list of twins is written again with the new member. Tracked in #3275.

**Where this tip stands.** This tip (`01e6cd7189`) was built as a whole on the Linux build
machine on 25 December (both node programs, every package, warnings denied), and one chain
was run on the Rust node program from its packages (see "What was run"). No browser has run
against a chain of this tip, and no chain has run on the node program written in C++.

- A transaction that names a slot of the record never written is refused in ONE wording, by
  both nodes and both Transacts: "the transaction names a block this chain does not hold".
- The head a signer reads is never cached (`Cache-Control: no-store`), on both nodes.
- The recorded `BlockMessage` frame and the stored captures of a running chain are of the new
  form (taken again from a chain of this branch).
- A plugin is handed the answers of its own actions when its transaction is applied (#3303).
  New in this tip: the two hosts fill them, the browser's (the Supervisor) and the terminal
  client's. Each reads them from the node's reply to the push, only where the transaction
  is in a block, and hands a plugin the answers of the actions that plugin itself added
  (the broker says which) and no other's. Where a host cannot tell, a plugin reads "none
  given", as before.
- What an upload of code states (`doc/consensus/claims.md`, section 5;
  `vectors/stored-code.json`) is acted on from this tip: "New in this tip", above.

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
| Code stored compressed (one Brotli stream, a stated size): rules, vectors, both node programs, `setcode`, the tools | to come | #2480, #3275, #3296 | whole on the Rust node program; in the node program written in C++ built, one fault known, no chain run |
| A plugin is handed the answers of its own actions | #3298, #3304 | #3303 | whole: the browser host and the terminal client fill them |
| One wording for a block not held: the browser library, pages, terminal client | #3298, #3302, #3304 | #3275 | whole |
| Tests that sign by hand sign what a key signs; the tester prints byte lists | to come | #3275, #3301 | whole |
| The recorded frame and captures, taken again | to come | #3275 | whole |
| Claims by code id | to come | #3275 | not yet (built in Rust on its own branch) |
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
| + the browser core, the library's reader, the upload rule | whole, Linux, warnings denied (`1097d357ed`) | see below |
| + one wording, `no-store` on the head, the follow-ups, two doc pages | whole, Linux, warnings denied (`b3a4ab6d71`) | see below |
| + answers of a plugin's own actions, the browser side's follow-ups, the mended tests, the new captures | whole, Linux, warnings denied (`b4fc945357`) | see below |
| + the two hosts fill the answers | whole, Linux, warnings denied (inside `01e6cd7189`) | see below |
| + code stored compressed | whole, Linux, warnings denied (`01e6cd7189`) | see below |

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

The whole branch at `1097d357ed` on the Linux build machine, 25 December: built in one pass
(both nodes, every package, warnings denied, no failed step). One chain was booted on each
kind of node from the built packages; each accepted a transaction signed with a key (an
account made with the terminal tool) and refused the same one unsigned. The head a signer
reads answered 67 bytes, `application/octet-stream`, on both. Entries run again because
their inputs had changed: the Db test (the mended headers are right), the common tests, the
psio tests and the storage layout test passed; Rust `claims_vectors` 18, `psio_twins` 4,
`sign_for_block` 5, the library's header tests 7. One entry is red in about one run of four:
the C++ Transact test stops with a length error. The cause is the test runner, which throws
while it prints a passing check of two byte lists (#3301); no code of a node, a service or a
library is in it, and the same stop is in that machine's logs from before this work. It does
not hold this branch. The stale frame is as before.

This tip (the round after `1097d357ed`) adds: one wording for a transaction that names a
block the chain does not hold, in both Transacts; `Cache-Control: no-store` on both answers
of the head a signer reads; the shortest transaction a block can hold counted as 61 bytes;
the browser side's follow-ups (a test script reads the packed head, the browser library no
longer writes keys to the console, one admin-page test); the documentation pages of the
head and of the named block. Its C++ part was built on the Linux build machine on its own
line: the C++ Transact test passed with the new assertion on the head's header, which was
shown red first, and the test of the proof's memory passed. Its Rust part passed the node's
`system_services` 17 on macOS at its own tip. The merged tip had not been built as a whole
when this was written.

The whole branch at `b3a4ab6d71` on the Linux build machine, 25 December: built in one
pass, warnings denied. The C++ Transact test passed; six entries of the new features passed
(the proof's memory, the browser library, the Supervisor's two, the admin page's two); Rust
`system_services` 17, `claims_vectors` 18, the library's unit tests 267. One chain of each
kind of node: a transaction signed with a key accepted, the same one unsigned refused, a
push that names an empty slot refused with the one wording (the same bytes from both), the
head answered 67 bytes with `no-store` on both. NOT run there: the whole test set, the pages'
browser scripts, the documentation build.

One entry outside that short list was RED on that tip: the C++ tests of the tester
(`t-psibase-tests`), 64 failed checks, all in the test of verifier keys. The fault was the
test's own helper, which still signed the transaction's id; no node or service code was
wrong. It is mended in this tip (the helper signs what a key signs; a second test that had
passed for the wrong reason now signs the right hash with the wrong key): 0 failed checks,
on the Linux build machine, at the mend's own tip. The same line mends the test runner's
stop while printing byte lists (#3301): the C++ Transact test then ran 10 times in a row.
With the frame and captures taken again: the peer vectors pass in both languages and the
Rust node's `golden` is 12 of 12.

Browsers, on macOS, from the Linux machine's package sets (the browser session's figures):
at `1097d357ed`, Chromium, production mode: the admin page booted the chain and its checks
passed (26 of 26); a passkey sign-up and a transfer built and signed in the browser were
taken by the node, kept in the signed log, and the transfer's proof read by the client to
its block (13 of 13); the producer's hand-over (33 of 33); and a sign-up and two sends in
Playwright's WebKit (9 of 9, one step not run). The Chromium run was repeated on the
package set of `b3a4ab6d71` (26 of 26, 13 of 13). The terminal client signed in and made one
call against a node in test mode. NOT shown: a real passkey, Safari itself, a phone, the
terminal client in production mode, the hand-over and WebKit on `b3a4ab6d71`.

The whole branch at `b4fc945357` on the Linux build machine, 25 December: built in one
pass, warnings denied. The test hosts that gained the new member of `Applied` all compile
(19 crates). The short list of the new features passed, 9 entries of 9, among them the C++
Transact test and the C++ tests of the tester; Rust: the library's unit tests 267,
`claims_vectors` 18, the plugin library 28, the node's `system_services` 17, `golden` 12
of 12, the compare set. One chain of each kind of node: a transaction signed with a key
accepted, the same one unsigned refused, the head answered 67 bytes with `no-store`, a
push that names an empty slot refused with the one wording. The terminal client's unit
tests: 299 passed, and ONE RED that is not of this branch: its test with a vault peer has
failed on Linux since 20 December (#2716) and passes on macOS. NOT run there: the whole
test set, the tests of the swept hosts, the pages' browser scripts.

A browser on macOS against that package set (the browser session's figures), Chromium,
production mode, the Rust node: the admin page booted the chain and its checks passed (26
of 26); a passkey sign-up and a transfer signed in the browser were taken, kept in the
signed log, and the transfer's proof read to its block (13 of 13). NOT shown on that tip:
WebKit, a phone, the walk's later steps.

This tip (the round after `b4fc945357`) has not been built as a whole. What its builders
ran at their own tips: the Supervisor's tests of the answers (the reader of a push reply,
41, two of them on replies a node sent; the host, 11); the terminal client's walk on a node
holds one answer for each action a plugin added. On the merged tip, on macOS: the broker's
tests 147 passed; the terminal client's unit tests 316 passed (1 ignored) and its test with
a vault peer passed. The Supervisor's own tests were NOT run on the merged tip: the whole
build runs them.

The whole branch at `01e6cd7189` on the Linux build machine, 25 December: built in one
pass, warnings denied (both node programs, every package, the tester). The stored-code
vector test of the node program written in C++ passed, in its first run. One chain on the
Rust node program from the built packages: booted; an account made; a transfer signed with
a key taken, and an unsigned one refused; a `setCode` of a small service through the
chain's own `setcode` taken and its action run; the same `setCode` stating one byte more
refused (`the code is stored with another size than was stated`); a package installed with
the terminal tool and its service run. NOT run on this tip when this was written: the Rust
node program's tests and the C++ tests of stored code in their last state (an earlier
state had four red checks in the new C++ test, since mended and not run again), the whole
test set, a chain on the node program written in C++, any browser.

Each member was built and tested at its own tip before it was merged here; the merged state is
built on the Linux build machine and this table says what that showed.
