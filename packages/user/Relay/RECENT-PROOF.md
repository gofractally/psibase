# A message proven by its own block

gofractally/psibase#2448; the design book's relay.md, RL-O47. Branch
`claude/relay-recent-proof`.

The owner: "doesn't each block have N/M sigs within ~2 seconds... we only
need to store historical proofs every 128 blocks w/ merkel.. a 2 minute
delay would hurt user flow", and "you do need to get the block proofs asap
so the sender doesn't have to wait and get distracted and forget to post
the proof".

**A recent message is proven by its own block**: the block's header, the
producers' commits of that block (or of a later one, with the headers
between), and the leaf's path to the header's event root. **The
checkpoint of a range** is how an older message stays provable, and the
cheap way for a carrier in no hurry.

## The numbers (2026-12-08, one machine, load average about 6)

A pair of one-producer BFT chains, one block a second, range length 8,
`live/recent.sh`: a message is sent on A (`psibase push`), then the
carrier is run again and again until `rly-echo` on B has received it.
Wall-clock, from just before the send is pushed / from when that push
returned, to the receive applied on B.

| Proven by | Carrier asks | From the push | From the push's return | Messages |
|---|---|---|---|---|
| Its own block | The producer | 3.85 to 3.97 s | 2.00 to 2.04 s | 6 |
| Its own block | A node of A that does not produce | 3.57 to 3.96 s | 2.00 to 2.02 s | 5 |
| Its checkpoint (range 8) | The producer | 4.90 to 7.97 s | 2.98 to 6.02 s | 6 |
| Its checkpoint (range 8) | The node that does not produce | 4.94 to 7.96 s | 3.03 to 6.01 s | 5 |

- About 1.9 s of every row is the send's own push returning. What is left
  for the proof by block, 2.0 s, is the block becoming final on A, the
  carrier's questions, and its transaction being applied on B.
- By checkpoint the wait depends on where in the range the message fell;
  with the default range of 128 blocks it is up to 128 s more. By block it
  does not depend on the range at all.
- **A carrier that asks a node that does not produce is served as soon**
  on a one-producer chain: the follower had the commits in the same
  second. No node change is needed for that case.
- **NOT RUN: a chain of several producers.** So it is not shown here how
  soon a node that only receives blocks holds a commit record on such a
  chain (the node's own notes: only for a block whose confirm a later
  block carried), nor what the proof costs to verify for more than one
  producer.

**Sizes**, on that pair, one producer:

| | Bytes |
|---|---|
| The record | 129 |
| Claim of the message's leaf / its proof (by block) | 105 / 68 |
| Claim of the block's root / its proof, for a channel that has followed the chain's changes | 138 / 713 |
| The same, for a channel that has followed none of this chain's 2 changes | 138 / 3,065 |
| By checkpoint: leaf proof / checkpoint proof (2 changes carried) | 164 / 3,116 |

A whole message with its proof by block is about 1.2 kB for a channel that
is current. Each further producer adds one commit (a signature and a name)
to the root's proof; the largest set run here is one.

## What is built

| Part | |
|---|---|
| `relay-core`, `verify-rly` | Two claim kinds. `RelayClaim::Block(CheckpointClaim)`: the block's number as `checkpoint`, its own event root as `rangeRoot`; proven by a `BlockProof` (a `CheckpointProof` less the range-root leaf's place); checked by `check_block`, which shares the producers and finality steps with a checkpoint (`check_final`). `RelayClaim::BlockEvents(EventsClaim)`: proven by an `EventsProof` with no path in a range (`check_block_events`) |
| `relay` | `BlockRootTable` (channel, block) → event root, beside the checkpoints, kept ONE DAY (`BLOCK_ROOT_LIFE`). `accept`, `void`, `setName`, `checkpoint` and every receiving service's action are UNCHANGED in signature: which root a claim is of is read from the kind the transaction carries it as |
| `relay+1` | `hasBlockRoot(chain, number, channel)`; `exportProof(toChain, seq, changesKnown) { proof by number }` and `ownClaim`, which ask this chain's `merkle+1` on chain |
| `merkle+1` | `blockProofs(relay, keys, changesKnown, blocksHeld)`: the shape of `proofs`, with a block where that has a checkpoint |
| The carrier | By the checkpoint once it is final on the sending chain, by the message's own block until then. `--wait-checkpoint`: by the checkpoint only. It says which ("proven by its own block N") |
| relay's client plugin | `prove_into`, `void`: the same rule, with no change in what they answer. So a caller of `prove_into` (the bridge's plugin) gets the block proof with no change on its side: the four arguments are the same, `checkpoint` holding the block's claim. New: `export_proof(to_chain, seq, changes_known)` on the sending chain and `prove_from(tx, proof, channel)` on the receiving chain, for a proof handed from one page to the other (below) |

**Why two new claim kinds** (RL-O47, "what is claimed"): `verify-rly` must
know which rule ties the root to the header (the range-root leaf, or the
header's own event root); and a checkpoint block has BOTH a range root and
an event root of its own, which cannot be held under one key.

## The review's six points

| # | | |
|---|---|---|
| 1 | Form | A checkpoint of one block, as above. Tested: accepted before its checkpoint exists; the root held so the next message of the block carries no root claim; accepted once whichever proof comes first, in both orders; a block root and a range root not taken for each other, in the proof or in what relay holds; a block with no merkle event not provable |
| 2 | The producers at that block | As a checkpoint: from the consensus the channel holds, every change since. TESTED WITH A CHANGE PENDING at the message's block: the proof carries both sets' commits, one set's alone is refused, the channel's held consensus does not move; and after the change the next block is proven with the change followed. RL-O34 (a pending change that is replaced) applies as it does to a checkpoint and is not touched |
| 3 | A block with no commits of its own | Headers N..M and the commits of M. `merkle+1` takes the first commit record at or after N; the bound on M - N is 254 (the proof's list holds 255 headers). Tested with M = N + 2: a header left out and the wrong block's commits are refused |
| 4 | Cost | Signatures are checked once for each block proven; a checkpoint has them checked once for a range. The verify cost for more than one producer is NOT MEASURED. The checkpoint stays the cheap path and the carrier takes it whenever it is final |
| 5 | Hand-over | The carrier and the plugin: the checkpoint once final, the block until then. On the node, native database 96 does NOT hold a commit record for every final block (a producer: each block committed directly; a node that only receives blocks: where a later block carried it; never for a block made final by a later commit), kept 30 days by default. On a one-producer chain both nodes had it within the second (the table above) |
| 6 | What is signed | The `BlockConfirm`'s commits, by a deciding share, and by the incoming set too during a change. Not the header's block signature. A crash-tolerant chain has no commits and nothing provable |

## A proof handed from the sending chain's page to the receiving chain's

The bridge's flow: the signed-in sender fetches the proof on chain A and
the page hands it to a page of chain B, which attaches it without reaching
out to A.

| Call | On | |
|---|---|---|
| `export_proof(to_chain, seq, changes_known) -> bytes` | A | The pssz of `relay_core::MessageProof`: the record, the claim of its leaf with its proof, the claim of the root with its proof (by block while recent, by checkpoint after). `changes_known`: what B's channel has followed (`chains { changes }` on B); the proof starts there |
| `prove_from(tx, proof, channel) -> Proven` | B | As `prove_into`, from the bytes. Asks nobody outside. At most 32 KiB (`MAX_MESSAGE_PROOF`). Reads the claims first: about the message's chain, of that message's leaf, the root the events are under, the message for the calling app's service and for this chain. Leaves the root's claim out when B holds the root. `not-ready` when the proof starts from another consensus than B's channel holds, with the count to ask again with |

Two more calls for the same pages:

| Call | |
|---|---|
| `own_claim() -> bytes` | This chain's claim of descent with its proof (the pssz of `relay_core::ClaimProof`): what registering this chain on another carries. Read only; this chain's own word, as `export_proof` |
| `channel_with(chain, consensus) -> channel?` | The channel here for `chain` whose producers now held are `consensus` (the consensus a descent claim names). This chain's own word; nobody outside is asked. Tested in the played host |

- Nothing in the bytes is trusted: B's `verify-rly` checks every proof and
  `relay` every claim against what it holds.
- **`export_proof` and `own_claim` are the chain's own word.** The
  plugin asks relay's OWN query service (`exportProof`, `ownClaim` on
  `relay+1`), which asks this chain's `merkle+1` on chain. No provider is
  read and no outside host is needed, so a page in a browser can call
  them on the first press. (As first built they went through a provider
  entered for the chain itself and two entries of the outside-host list,
  which a page cannot add; that is gone.)
- `prove_from`, `export_proof`, `own_claim` and `channel_with` are tested
  in the played host (16 plugin tests pass). relay+1's `exportProof` is
  tested on a tester chain as far as such a chain goes: the question
  reaches the merkle service and the answer comes back (found, its
  block named, not proven final: a tester keeps no commits).
- **Live, from the terminal client on chain A with NO provider entered
  and an EMPTY outside-host list:** `export_proof` for a message just
  sent answered 96 ms after the send's push returned, 1,193 bytes, by
  block; twelve seconds later relay+1 answered the same message by its
  checkpoint; `own_claim` answered 2,645 bytes; a message not sent
  answered `not-ready`.

## Whether every header carries the event root

Yes: `transact` writes the block's event root into every header, zero for
a block with no merkle event. With the merkle service as an index service
(`claude/merkle-index`) the header's root is the last value the service
reports in the block: still one root a block, and nothing here changes.

## What is not done

- A chain of several producers: not run, live or for cost.
- `prove_from` has not run against a chain from here (the bridge's
  builder ran it in a browser).
- The block's root is kept a day; whether to keep it at all is a choice
  (without it every message proven by block carries the block claim).
- RL-O34 on a block.
