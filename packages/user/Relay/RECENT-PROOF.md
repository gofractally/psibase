# A message proven by its own block: what is established

gofractally/psibase#2448; the design book's relay.md, RL-O47. Branch
`claude/relay-recent-proof`, from head `807b2ca139`.

The owner: "doesn't each block have N/M sigs within ~2 seconds... we only
need to store historical proofs every 128 blocks w/ merkel.. a 2 minute
delay would hurt user flow". So a recent message is to be provable as soon
as its block has its producers' commits, and the checkpoint of a range is
how an old message stays provable.

**STOPPED on the owner's word ("don't build any more till we figure this
out").** What is on this branch is WORK IN PROGRESS and must not be
landed as it is. This note says what was established from the code and
from the runs made before the stop, and what was not.

| Mark | Means |
|---|---|
| ESTABLISHED (code) | Read in the code on head, with the place named |
| ESTABLISHED (run) | Shown by a test that ran and passed |
| WRITTEN, NOT RUN | Code or a test exists on this branch and compiles; it has never run |
| NOT ESTABLISHED | Not looked at, or not measured |

## What ran and what did not

| | |
|---|---|
| Host tests after the last change | relay-core 15 of 15; relay's client plugin 13 of 13 (one new: the plugin proves by the message's block until the checkpoint is final) |
| Type-checked for wasm | `relay`, `r-relay`, `verify-relay`, `r-merkle`, `relay-testing`; the carrier for this machine |
| The five chain tests of the proof by block (`test-service/echo/src/tests.rs`, the last section) | WRITTEN, NOT RUN: the tree build they needed was stopped |
| Any `t-*` or `rs-test-*` entry | NOT RUN on this branch |
| A live pair, any timing | NOT RUN. No chain of mine was started for this |

## 1. Form: a checkpoint of one block

**ESTABLISHED (code).** What `verify-rly` checks for a `CheckpointClaim`
today (`core/src/lib.rs`, `check_checkpoint`):

| Step | |
|---|---|
| The producers | From the consensus the claim names as `fromConsensus` (relay requires it to be the one the CHANNEL holds, `service/src/lib.rs` `take_checkpoint`), each change of producers since, each made final by the set before it (`check_change`), to `toConsensus` |
| Finality | A list of headers, the first being block `checkpoint`, each naming the one before; and the `BlockConfirm` of the LAST header: the commits of a deciding share of the consensus that header names, and of the incoming set too while a change is pending (`check_confirm`) |
| The root | The leaf (emitter `merkle`, key the checkpoint's number, value `rangeRoot`) is under the event root of the FIRST header |

So everything but the last row is already a proof that an arbitrary block
is final. **The same check does NOT work for an arbitrary block with no
service change**: the last row demands the range-root leaf, which only a
checkpoint block has; and `check_events` demands a path in a range of at
least two blocks that ends before the checkpoint.

**Is a new claim kind needed only to say which root it is?** Yes, and for
one more reason:

- `verify-rly` must know which of the two last steps to apply: "the header's
  event root IS the claim's root" in place of the range-root leaf.
- **A block can be both.** A checkpoint block N has a range root (of the
  range before it) and an event root of its own. Under one key (channel, N)
  relay would hold one and refuse the other ("another range root is held
  for that checkpoint"). So the root of one block is kept apart from the
  checkpoints.

**WRITTEN, NOT RUN** on this branch, as that form:

| | |
|---|---|
| `RelayClaim::Block(CheckpointClaim)` | The same struct: `checkpoint` is the block, `rangeRoot` its event root. Proven by a `BlockProof`: a `CheckpointProof` less the leaf's place. `check_block` shares the consensus and finality steps with `check_checkpoint` (`check_final`) |
| `RelayClaim::BlockEvents(EventsClaim)` | The same struct. Proven by an `EventsProof` with no path in a range (`check_block_events`) |
| relay | A table `BlockRootTable` (channel, block) beside the checkpoints, kept one day. `accept`, `void`, `setName`, `checkpoint` and every receiving service's action are UNCHANGED in signature: which root a claim is of is read from the kind the transaction carries it as |
| `merkle+1` | `blockProofs(relay, keys, changesKnown, blocksHeld)`, the shape of `proofs` |
| relay+1 | `hasBlockRoot(chain, number, channel)` |

## 2. The producers at that block

**ESTABLISHED (code).** The claim starts from the consensus the channel
holds and carries every change since, exactly as a checkpoint claim does;
relay then takes `toConsensus` as held. During a pending change the
consensus stays the one before the change, the confirm must carry both
sets' commits (`nextCommits`), and the channel's held consensus does not
move (`check_checkpoint`'s own comment, and `check_confirm`).

**A change pending at a recent block: WRITTEN, NOT RUN.** The test
`a_block_is_proven_while_a_change_of_producers_is_pending` sends a message
in the block of a change, proves it with both sets' commits, requires a
proof with one set's commits to be refused, and proves the next message
with the change followed. It needed a way to leave a change pending in the
test harness (`relay-testing`, `begin_change`), also written and not run.
The questions of RL-O34 on a change that is replaced are not touched.

## 3. A block with no commits of its own

**ESTABLISHED (code).** The proof form already allows it: headers N..M and
the commits of M (`CheckpointProof::headers`, at most 255). `merkle+1`
already builds it for a checkpoint: it takes the first confirm row at or
after the block and the headers between, and gives up when that is 255 or
more blocks on (`Merkle/query-service/src/lib.rs`, `checkpoint_proven`).
So the bound on M - N is 254, set by the proof's list, not by the node.

**Which blocks have a confirm row on a node** (the node's own notes,
`rust/node/psinode-native/LIGHT-RECORDS.md`, "Which blocks have a row",
and `fork_db_light_records.rs`):

| Node | Has a row for |
|---|---|
| A producer, or a node that is sent the commit messages | Each block a deciding share committed directly |
| A node that only receives blocks | Each block whose confirm a later block carried |
| Any node | NOT a block that became irreversible because a later block was committed |
| A crash-tolerant chain | None |

**NOT ESTABLISHED:** how far apart confirm rows are in practice on a node
that only receives blocks, and so whether such a node can always reach one
within 254 blocks. Not measured.

**WRITTEN, NOT RUN:** the test `a_block_is_proven_by_the_commits_of_a_later_block`
(three headers, a header left out refused, the wrong block's commits
refused).

## 4. Cost, and the time from a send to a postable proof

**NOT ESTABLISHED. Nothing was measured.** No pair was run, with one
producer or more. There is no number here.

What the code says of the cost, unmeasured: a proof by block has the
signatures of a producer set checked once for each BLOCK proven (the
block's root is then held a day, so other messages of that block are
accepted on hashes); a checkpoint has them checked once for a RANGE. The
checkpoint stays the cheap path, and the carrier as written uses it
whenever it is final (`--wait-checkpoint` to use nothing else).

## 5. The hand-over

**ESTABLISHED (code), the node's side.** Native database 96 does NOT hold
a `BlockConfirm` for every final block: only for the blocks of point 3's
table. A row is kept `confirm-retention`, 30 days by default, by the time
of the newest irreversible block; kept for good when a producer change
record names it, and while a change is pending from its start
(`fork_db_light_records.rs`, `prune_confirms`; `DEFAULT_CONFIRM_RETENTION_SECS`).
`merkle+1` reads it only in a query, as it does for checkpoints today.

**ESTABLISHED (code), what a proof by block needs from one node:** the
message's event and its block's leaf hashes (the merkle service, 30 days),
the headers N..M (the block log), a confirm at some M within 254 blocks,
and the node's record of producer changes. All four are read by
`merkle+1` today for a checkpoint. **Nothing was found missing in the
Rust node for the form above**; that is from reading, not from a run.

**WRITTEN, NOT RUN, the rule in the carrier and the plugin:** by the
checkpoint as soon as it is final on the sending chain; until then by the
message's own block as soon as the node can prove it final. Both prove the
same leaf; the record of a message processed lets it be accepted once,
whichever came first (the test `a_message_is_accepted_on_the_proof_of_its_own_block`
checks both orders, not run).

## 6. What is signed

**ESTABLISHED (code).** Finality rests on the `BlockConfirm`'s commits, not
on the header's block signature. A commit is a signature over
`sha256(byte 39 ‖ pssz(CommitMessage{block_id, producer, signer}))` with
the producer's key (`core/src/lib.rs`, `commit_signing_hash`,
`check_confirm`). The header's own signature (database `blockProof`) is
used in one place only: a change of producers out of a crash-tolerant set,
where one producer's word is all there is (`check_change`; INTERFACE.md,
"A change of producers").

| Chain | Has |
|---|---|
| BFT, several producers | Commits of a deciding share for the blocks of point 3's table |
| BFT, one producer | The node's notes say a single producer commits its own block and stores the confirm just after (`record_late_confirm`): a row for every block. NOT CHECKED on a live chain here |
| Crash-tolerant | No commits. No block and no checkpoint of it can be proven; relay proves only a BFT chain, as today |

## Whether every header carries the event root

**ESTABLISHED (code, and a test that passes on head).** Yes: `transact`
writes the block's event root into every header
(`Transact.cpp`, `saveEventMerkleRoot`), zero for a block with no merkle
event; an existing test on head reads a non-checkpoint block's non-zero
root from its header. With the merkle service as an index service
(`claude/merkle-index`) the header's root is the last value the service
reports in the block, still one root a block. The range-root leaf moves
from first to last in a checkpoint block, which touches the checkpoint
proof's place and nothing here.

## What is not decided, for whoever takes this up

- Whether the block's root is kept a day, or not kept at all (then every
  message proven by block carries the block claim).
- The plugin's words when a block cannot be proven final yet.
- RL-O34 (a pending change that is replaced) applies to a block as to a
  checkpoint and is more likely to be met.
- Nothing here was run on a chain: the first step for anybody continuing
  is the five chain tests, then a live pair with a clock.
