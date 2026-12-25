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

`doc/consensus/claims.md` (with the first member of the verify-code set): what a transaction
and a claim look like, how verify code is named by the hash of its code and uploaded, how the
budget for a transaction's proofs is stated, what a key signs, and which of it is fixed and
which may still move. The vector files it names are under `doc/consensus/vectors/`.

## What is on it

| Member | Pull request | Design | On this branch |
|---|---|---|---|
| The integration head | | | `adacb95564` |
| The transaction tree in the block header | #3280 | #3278 | whole |
| The proof of inclusion for the sender | #3289 | #3278 | whole |
| The browser checks the proof and keeps it | #3285 | #3278 | whole |
| Home's settings | #3294 | #3293 | whole |
| The compare tool: lines made anew in every run | #3295 | #3077 | whole |
| Verify code named by its hash, the budget, the whole block id | to come | #3275, #3274 | not yet |

## What was run

| State | Built | Tests |
|---|---|---|
| the six members, merged | not yet | workspace-hack check: current; compare self-test: passed |

Each member was built and tested at its own tip before it was merged here; the merged state is
built on the Linux build machine and this table says what that showed.
