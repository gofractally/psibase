# What the node program written in C++ lacks

There are two node programs, one written in Rust and one written in C++, and many services
have a Rust build and a C++ build. Until batch 33 (25 December 2026) a change of consensus
landed on `bytemaster/head` only with both. From batch 33 on a change lands when it is
built and tested on the Rust side (the Rust node program, the Rust builds of the services,
the Rust tools), and the C++ side follows, piece by piece.

This page is the one place that says, for this branch as it stands, what the node program
written in C++ and the C++ builds of the services do not have yet. It is changed in the
pull request that lands a piece on the Rust side first, and again in the one that lands
its twin. If this page and the code differ, the page is wrong: open an issue.

## On this branch now

ON THE BRANCH `bytemaster/next` THIS PAGE IS NOT THE LIST. It came here with the main
branch, where nothing is listed. On this branch the node program written in C++ lacks whole
pieces (claims by code id in its native rows, tail calls, the deployment root with native
table 34 and `setcode`'s entries, the snapshot tools' validator that still names a claim's
checker by account), and the list is in `NEXT.md` at the top of the tree, under "What the
node program written in C++ lacks on this branch". The whole list moves into this page
before the main branch takes this one. The table keeps each piece that was listed on the
main branch, with where its twin landed.

| Piece | Rust side landed | What the C++ side lacks | Tests that fail there meanwhile | Issue | Twin landed |
|---|---|---|---|---|---|
| On a node applying a block, a callback's dropped failure leaves no abort marks | pull request 3335 (commit cede04f7ac) | nothing since its twin. In `libraries/psibase/native/src/TransactionContext.cpp` the four marks (`serviceAbort`, `abortError`, `aborting`, `firstAbort`) are set aside before the dropped run and put back on every way out by a guard, `AbortMarksAside`, declared before the `try` (`clearAltExecutionContexts` throws the timeout from inside the `catch`); `failIfAborting()` is called after `execCalledAction` inside the `try`; `atrace.error` is set for a callee that was told of an abort and returned | none. `CallbackAbortMarksTests` (`libraries/psibase/native/tests/`: the four cases of the Rust node's tests) was seen red, four cases of four, on the commit that adds it alone, and green with the change; a fifth case in `PsizamTests` tells "put back" from "cleared". Built with warnings denied and run on x86_64 Linux with the wasmtime backend only; not seen on another engine | gofractally/psibase#3326 | the pull request that adds this line (commit a715c4727b) |
| The producers decide a change of their own set by the votes of their accounts (`producers`: `propose`, `vote`, `withdraw`, `takeKey`), an account says who runs its node (`setCard`), and a producer names a release to be decided (`nameRelease`) | the branch `claude/producers-app`, not landed yet | THE C++ DECLARATION OF `Producers` STILL HAS THE OLD DOORS. `packages/system/Producers/include/services/system/Producers.hpp` and its C++ build (`src/Producers.cpp`) keep `setConsensus`, `addProducer`, `removeProducer`, `setFinality`, `setMaxProds`, `setProducers` at any block and the account `producers+2`, which the packaged service (Rust, `packages/system/Producers/service-rs`) no longer has, and have none of `propose`, `vote`, `withdraw`, `takeKey`, `setCard`, `nameRelease`, the tables 3 to 11 or the UI events. What must follow: the same tables, actions, counting, texts and events in the C++ build, the header's list of methods made the Rust service's, and a C++ declaration of `Change` (until then the C++ tester packs a set by a declaration of its own, `DefaultTestChain::setProducers`, and sends `propose` and `takeKey` by name). The query service `producers+1` is Rust in both package builds until C++ has PQL. Meanwhile no C++ caller may send one of the old doors to the packaged service: `DefaultTestChain.cpp` sends `setProducers` in a chain's first block only, which stays, and `libraries/net/test/test_util.cpp` runs the C++ build | none: the cases of `Producers-test.cpp` that sent the old doors are removed, not failing; `psio_twins.rs` lists the six actions as "in the view, not in C++" | 2484 | |

What is being built ahead of this branch, with what the C++ side lacks there, is in
`NEXT.md` on the branch `bytemaster/next`.

## What a listed piece means for whoever runs a node

- Build against the Rust node program. A chain that uses a listed piece runs on it alone.
- The node program written in C++ cannot follow a chain from the first block that uses a
  listed piece: it refuses the block or computes another state. The two kinds of node are
  not run in one network on such a chain until the piece's twin has landed.
- A chain that uses none of the listed pieces is followed by both, as before.

## Tests on the C++ side that must fail meanwhile

A test of the C++ side that cannot pass until a twin lands is not deleted and not skipped.
It stays in the build and in every run, marked as expected to fail, with the issue's
number beside the mark:

- a case of a Catch2 test program: the tag `[!shouldfail]`;
- a whole entry of the test set: the property `WILL_FAIL TRUE` where the entry is
  registered.

Both marks turn a pass into a failure. So when the twin lands, the test goes red until
its mark is taken out, and no mark outlives its reason. Each marked test is named in the
table above.

A Rust test has neither of those marks. One that waits has the attribute
`#[should_panic(expected = "...")]`, with the issue's number in the comment above it. It
means: the test waits for the C++ side (a declaration, or a file that side writes) or for
a stored capture to be taken again. `expected` is a part of the failure's own words that
names that cause, so a failure in other words is red, and a pass is red: the mark is
taken out then. Marked so:

- `rust/node/psinode/tests/delta_join.rs`: `the_fallback_case_both_nodes_run`;
- `rust/node/psinode-difftest/tests/chain.rs`: `native_rows_decode_as_their_tables`;
- `rust/node/psinode-native/tests/fixture_state.rs`:
  `captured_state_reads_back_and_hashes_to_the_signed_checksum`;
- `rust/node/psinode-prover/tests/node_signatures.rs`: `blocks_signed_with_every_kind_of_key`;
- `rust/psibase/tests/psio_twins.rs`: `rust_and_cpp_declare_the_same_services` and
  `rust_views_name_parameters_as_the_implementation_does`.

A commit that changes a consensus path on one side only says so on a line of its message,
`Consensus-twin: none, <why>`, as `tools/check-consensus-twins.py` asks; "the twin
follows" with the issue's number is a reason.

## A network of both kinds of node

A run of one network with both kinds of node is part of a landing only while nothing is
listed above. It was last owed for batches 30 to 33 and is tracked in
gofractally/psibase#2599; when it has been run on this branch, its date and the commit it
ran on are written here.

| Run on | Commit | What ran | Result |
|---|---|---|---|
| (owed) | | | |
