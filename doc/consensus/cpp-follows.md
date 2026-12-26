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

One piece is listed: a rule for a node that applies a block. The Rust node program has
it. For the node program written in C++ the rule is written on this branch and is NOT yet
compiled or run: no build has compiled the change, and its test has never run. Until a
build has compiled it and its test has passed, read the piece as lacking. Every other rule
of consensus on this branch is in both node programs.

| Piece | Rust side landed | What the C++ side lacks | Tests that fail there meanwhile | Issue | Twin landed |
|---|---|---|---|---|---|
| On a node applying a block, a callback's dropped failure leaves no abort marks | pull request 3335 (commit cede04f7ac) | Written on this branch, NOT yet compiled or run. In `libraries/psibase/native/src/TransactionContext.cpp` the four marks (`serviceAbort`, `abortError`, `aborting`, `firstAbort`) are set aside before the dropped run and put back on every way out by a guard, `AbortMarksAside`, declared before the `try` (`clearAltExecutionContexts` throws the timeout from inside the `catch`); `failIfAborting()` is called after `execCalledAction` inside the `try`; `atrace.error` is set for a callee that was told of an abort and returned. What it lacks: a build that compiles the change, and a run in which its test passes. Until then take the fault as still there: after the dropped failure `NativeFunctions.cpp:1688` fails the caller and the node refuses a block its producer made | none is marked. `CallbackAbortMarksTests` (`libraries/psibase/native/tests/`: the four cases of the Rust node's tests) is written with the change and has NOT been compiled or run. It is written to fail without the change and to pass with it (neither has been seen), so it carries no `[!shouldfail]` mark | gofractally/psibase#3326 | |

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
