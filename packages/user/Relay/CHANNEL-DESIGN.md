# Relay as channels, updateAuth and post: design note

gofractally/psibase#2448. A NOTE ONLY: nothing here is built. Branch
`claude/relay-channel-design`, from head `5c351c479a`. Written against the
code on head (`packages/user/Relay`, `packages/user/Merkle`) so that the
owner can review the shape before any of it is built.

The owner's words this is built on:

- "a channel = initial multisig (producers) + every change in that set to
  the present"
- "relay.updateAuth( channel, new producer set ) [claim and proof attached
  to transaction]; relay.post( channel, message ) [merkle proof connected
  to known producer set]; relay.createChannel( channel,
  initial_producer_set (need not be genesis) ) - if not genesis this
  channel cannot prove old message"
- "post asserts the claim made that this merkle is tied to this producer
  set"
- "post must carry the sending service... not only that sending service
  and whom it is on behalf of. and message contains the receiving service
  and who it is on behalf of"
- The submitter's action is first and pays; the post needs only its claim.
  A sending-side proxy that would emit arbitrary transactions is rejected:
  it emits exactly one message type.

Where a line below is my proposal and not the owner's word or a ruling
passed to me, it says PROPOSED.

## The shape in one table

| | On head | In this design |
|---|---|---|
| What a channel is | `hash(chain id, the consensus it was registered with)`, with a proof that those producers descend from the chain's first block | A LINE OF PRODUCERS: a starting set and every change since. No chain id in what it is |
| Who says a channel is the chain | The producers of the receiving chain may endorse one (`endorse`); a service declares one (`listen`) | Nobody. A service, an app and a user deal with a CHANNEL. A chain id is a label |
| Bringing producers current | Inside a checkpoint claim (`changes`), taken by `accept` or `checkpoint` | Its own call: `updateAuth` |
| Proving a message | `accept` in the receiving service's action: proof and consumption are one step | `post` (anyone, with the proof) puts the message on record; the receiving service takes it in its own action, then or later |
| What is proven against | A checkpoint's range root, or one block's root (`RECENT-PROOF.md`), cached | The producer set the channel now holds |

## The calls

### `createChannel(channel, initialProducers)`

| | |
|---|---|
| Arguments | The starting producer set: the sending chain's `Consensus` (its producers, their keys, its algorithm), as bytes. PROPOSED: `channel` is not chosen by the caller but IS `hash(initialProducers)`, so two people who start from the same set get the same channel and a name cannot be squatted. A label (a chain id, a name) may be given and is stored as a label only |
| Checks | The set is well formed; its keys name verify services this chain has (`require_verifiers` on head); PROPOSED: it is not crash-tolerant (point 7). NO PROOF: nothing can be checked about a set one is simply told. That is the meaning of "need not be genesis" |
| Stores | The channel: its starting set's hash, the set now held (the same, to begin), a count of changes followed (0), the label. For good |
| What it cannot do | "If not genesis this channel cannot prove old message": a message in a block before the starting set took office is under producers the channel never held |
| Replaces | `register(chainId, DescentClaim)`. The descent proof (first block, every change since) is no longer required. It can remain as an OPTION for whoever wants a channel that provably starts at a chain's first block; then the label "chain id X" is proven and not merely stated. PROPOSED: keep `DescentClaim` in `verify-rly` for that and mark the channel `descentProven`, as head does |
| What is lost without descent | On head a false set cannot register under the real chain's id: the descent ties producers to the id. Here it can call itself anything. Only keying by channel contains that: nothing of value may be found by chain id or by label (ruling 1) |

### `updateAuth(channel, newProducers)` [claim and proof with the transaction]

| | |
|---|---|
| Arguments | The channel; the claim: from the set the channel holds, by N changes, to a new set (the first three members of today's `CheckpointClaim`: `fromConsensus`, `toConsensus`, `changes`) |
| Checks, in `verify-rly` | Each change is made final by the set before it: `check_change` on head, unchanged (a BFT set: the commits of a deciding share of the old set and of the new, on a block of the change). In `relay`: the claim starts from exactly the set held |
| Stores | The set now held and the count; PROPOSED: nothing of the old set but its hash is needed, and that only if old messages are to stay provable (below) |
| Who | Anyone: it is checked |
| Replaces | The producer-change half of `checkpoint(channel, claim)` and of every `accept` |
| Claim kind | A new `RelayClaim::Auth` (PROPOSED name): the change part of `check_checkpoint` (`check_final`'s first half on `claude/relay-recent-proof`) with no block and no root |

**Retired keys (ruling 6).** A set that has left office can still sign.
What `updateAuth` must refuse, and what head's `check_change` already
refuses: a change not signed by the set HELD (so a retired set cannot move
a channel that has passed it); a change that does not start from the held
set's exact hash. What it cannot refuse: a channel that was NEVER advanced
past a set still holds that set, and whoever holds a deciding share of
that set's keys, however old, can prove a change to producers of their
own choosing, and then post anything. So:

- **The duty to advance.** After a change of producers on the sending
  chain, a channel is safe again only once somebody has posted that
  change. A carrier, a wallet or the receiving service should do it with
  the first transaction after the change; `post` of a message under the
  new set forces it anyway (the proof cannot be checked otherwise).
- **What a channel resting on a leaked set can lose:** everything keyed by
  THAT channel on this chain, and nothing else. A false line is another
  line; it cannot touch a channel that has moved on, because it does not
  start from that channel's held set.
- PROPOSED: a channel shows when its set was last confirmed (the time of
  the last `updateAuth` or `post`), so that an app can refuse to act on a
  channel that has rested too long. The number is the owner's.

### `post(channel, message)` [merkle proof with the transaction]

| | |
|---|---|
| Arguments | The channel; the message (the envelope below); the body is NOT an argument of post: post puts the envelope on record, with the body's hash in it |
| The claim | "This envelope's leaf is in a final block of the line of producers the channel holds." One claim kind, PROPOSED `RelayClaim::Posted { producers: hash of the set, leaf }`: its proof is the block's header, the commits of that set for it (or for a later block with the headers between), and the leaf's path to the header's event root. This is `check_block` plus `check_block_events` of `claude/relay-recent-proof` folded into one claim whose subject is the leaf, not a root. FOR AN OLD MESSAGE the proof is instead the checkpoint's: the range root's leaf and the block's place in the range (`check_checkpoint` plus `check_events` on head) under the same claim |
| Checks, in `relay` | The claim's producer set is the set the channel holds ("post asserts the claim made that this merkle is tied to this producer set"); the leaf is the envelope's; the envelope's view of THIS chain is this chain's own history (below); it has not expired |
| A proof authorises exactly one post (ruling 5) | The claim names the leaf. It fixes the envelope's bytes. Nothing else consults the proof and nothing is cached from it: there is no table of checkpoints or block roots any more, so nothing a later call could lean on |
| A second post of the same sequence (ruling 3) | Succeeds and does nothing. Whoever posts first, the result is the same record; a front-runner gains nothing and costs the honest poster nothing but the fee of a transaction that did nothing |
| Stores | The posted entry under (channel, sequence): the envelope, and whether it has been taken. Kept until the void window after its expiry ends (ruling 3), then dropped, two for each one written as head does (`DROPPED_FOR_ONE`) |
| Who pays | "The submitter's action is first and pays." A transaction is billed to the sender of its first action. So the submitter's own action comes first (its receiving service's take, or any action of its own) and `post` follows it; `post` needs nothing of its caller but the claim. PROPOSED: `post` therefore has no sender check at all |
| Replaces | The proving half of `accept`, `void` and `setName`; `checkpoint`; the checkpoint and block-root tables |

**Taking a posted message.** The receiving service, in its own action,
asks `relay.take(channel, sequence)` (PROPOSED name) and is given the
envelope, once. In the same transaction as the post or in a later one,
until the message expires. Relay checks that the caller is the envelope's
receiving service. The body comes to the service as an argument of its
own action and it checks the body against the envelope's hash, as
receiving services do on head (`rly-echo.receive`, the bridge's
`receive`). This replaces `accept`'s consuming half and `listen`: a
service no longer declares one channel for a chain; it decides, message
by message or by its own table, which channels it deals with.

### The message (ruling 2)

On head `Record` is `{fromChain, toChain, seq, fromService, toService,
expires, bodyHash}` (129 bytes packed). The envelope becomes:

| Member | Who sets it | |
|---|---|---|
| Sending service | The sending chain's `relay`, from its caller | Stamped, never stated: as `fromService` on head |
| On behalf of whom there | The sending service states it | "post must carry the sending service... and whom it is on behalf of" |
| Receiving service | The sending service | As `toService` |
| On behalf of whom here | The sending service | "message contains the receiving service and who it is on behalf of" |
| Sequence | The sending `relay` | PROPOSED: counted for each destination label as on head (`SentTable`, by `toChain`), since the sending chain has no channel for the receiver's view of it |
| Expiry | The sending `relay`, from its own block time and the days asked | As on head |
| Body hash | The sending service | The body travels beside the message, as on head |
| The sender's view of the RECEIVING chain: its producer-change count, and the full hash of its consensus at that count | The sending `relay`, from the channel the sending chain holds for the receiving chain | NEW. See below |

`fromChain` and `toChain` go: a chain id is a label. What ties a message
to its destination is the view.

**The view, and why.** With no chain id, a message proven on a channel
says only "this line of producers emitted it". It must also say WHOM IT
WAS FOR, or a message meant for one chain could be posted on another that
holds a channel of the same sender. The sender names the receiver the only
way it can: by the receiver's own line as the sender holds it (count of
changes and the hash of the consensus at that count).

- `post` refuses a view that is not this chain's own history: this chain
  keeps ONE HASH FOR EACH CHANGE OF PRODUCERS IT HAS MADE, by count, and
  the view must equal the hash at its count. NEW STATE on every chain: 32
  bytes a change of producers, for good. Who writes it: PROPOSED the
  `relay` service at each change it sees in the status row (it reads the
  status row on head already); a chain that installs relay late starts its
  list where it is.
- A block reference was considered and set aside: the sender's view of the
  receiver can be older than the receiver keeps block ids.
- How stale a view may be (the sender has not followed the receiver's last
  K changes) is the owner's number (the list at the end).
- The sending chain therefore needs a channel OF the receiving chain to
  send to it at all. Sending is to a channel, not to a chain id.

### Void (ruling 4)

A message that expired without being taken is voided on the receiving
chain, and the sender is told, by the same mechanism: a notice is a
message.

| | |
|---|---|
| The call | `void(channel, sequence)` on the receiving chain, after expiry and inside the void window. It needs the ORIGINAL record's proof if the message was never posted: so `void` takes what `post` takes when there is no posted entry, and nothing when there is one |
| What it does | Marks the entry voided (it can no longer be taken) and emits a notice home: an envelope whose sending service is `relay`, whose body names the sequence and the body hash voided (`Voided` on head, 40 bytes) |
| The notice | Posted on the sending chain like any message. It is RE-EMITTABLE (`notify` on head: the same notice again, a new sequence) because it can itself expire in transit. It is NOT itself voidable: a notice of a notice would never end. It SKIPS THE VIEW CHECK: it must get home even if the home chain has changed producers more often than the voiding chain has followed |
| Who may void | On head: anyone, once the message has expired. PROPOSED: unchanged. It is checked, it can only happen after expiry, and it only returns to the sender what the sender is owed |
| Replaces | `void` and `notify` on head, with the same windows (`VOID_WINDOW` 7 days, `CLOCK_MARGIN` 1 day, `MAX_DAYS` 22) until the owner changes them |

### What goes

| On head | Becomes |
|---|---|
| `register(chainId, DescentClaim)` | `createChannel` (descent optional) |
| `checkpoint(channel, claim)` | `updateAuth` for the producers; nothing for roots (none are cached) |
| `accept(channel, checkpoint?, events, record)` | `post` (anyone) and `take` (the receiving service) |
| `listen(fromChain, channel)`, `listening` | Gone. A service keeps its own channels |
| `endorse(channel)`, `endorsed` | Gone: no producer endorsement anywhere (ruling 1) |
| `void`, `notify` | Kept, as above |
| `setName(channel, ...)` | PROPOSED: stays, as a call that takes a `Posted` claim of the Branding service's merkle leaf. (A name is not a relay message: a message has a receiver, and a name is for anyone.) It is a label and shown as one |
| `CheckpointTable`, `BlockRootTable` | Gone |
| `ListenTable` | Gone |
| `ProcessedTable`, `VoidedTable` | The posted entries (one table: posted, taken, voided) |

### `verify-rly` claim kinds

| On head (and `claude/relay-recent-proof`) | Here |
|---|---|
| `Checkpoint`, `Events`, `Block`, `BlockEvents` | ONE: `Posted` (a leaf, under the producers named, by a block or by a checkpoint) |
| `Descent` | Kept, optional (a channel that starts at the first block) |
| The changes inside `Checkpoint` / `Block` | Their own: `Auth` |

The checks themselves are head's: `check_change`, `check_confirm`, the
header walk, the two paths. What changes is what a claim SAYS, so that one
claim is one post and nothing is cached. The cost: signatures are checked
for every post, where a cached checkpoint let a whole range ride on one
check. With messages proven by their own block (the default since
`claude/relay-recent-proof`) that is already the common case. PROPOSED:
accept that cost; a batch `post` of several leaves of one block under one
claim can come later.

## The first change out of a crash-tolerant set (ruling 7)

From `core/src/change.rs` on head: while the outgoing set is
crash-tolerant there are no commits; the proof of the change is the block
signature of its last block by one producer of that set. "Every chain
begins crash-tolerant, so every chain's first change rests on one
signature of a producer of its first set."

- A channel that starts at the first block (descent) carries that link for
  good: head marks it `anyOneProducer`.
- `createChannel` from a later BFT set never contains the link: the
  channel begins where every change is committed by a deciding share.
  That is a real gain of "need not be genesis".
- PROPOSED: `createChannel` REFUSES a crash-tolerant starting set, and
  `updateAuth` refuses a change out of a crash-tolerant set. A
  crash-tolerant set has no commits, so no message under it can be posted
  anyway (head proves only BFT blocks); a channel that starts there can do
  nothing until it has followed a change that rests on one signature. The
  only thing refused is that one weak link. If the owner wants channels
  from the first block, the refusal is lifted for a channel made with a
  `DescentClaim`, and the mark stays.

## What the bridge must change

Stated from the bridge's interface on head
(`Bridge/service/src/lib.rs`: `send(token, amount, toChain, receiver,
days)`, `receive(channel, checkpoint?, events, record, body)`); its
internals are the bridge builder's and were not read for this note.

| | |
|---|---|
| Keying | Everything it holds for another chain is keyed by CHANNEL (the coordinator states it already is). Nothing may be found by chain id or label: a wrapped token is "token T of channel C" |
| Sending | `send` names a channel, not a chain id. The bridge is the sending service; "on behalf of whom" is the user who sends; the receiving service is the bridge there and "on behalf of whom here" is the receiver. The trustee and beneficiary of the owner's earlier ruling are these two pairs |
| Receiving | `receive` no longer carries a proof. It takes a posted message (`relay.take(channel, sequence)`) and the body, checks the body's hash, and acts. The submitter's transaction is: its own first action (which pays), `post`, then the bridge's `receive`; or `receive` alone if somebody posted already |
| The plugin | `prove_into` / `prove_from` attach the proof for `post` instead of for the bridge's action, and add the `post` action: relay's plugin now authors a relay action in the shared transaction, which the bridge's plugin does not do today. This is the one place the app-to-app pattern is touched: a relay action in a transaction the bridge's page started |
| Voids | Unchanged in meaning: a notice arrives as a posted message for the bridge, which returns the funds |

## Decisions still the owner's

| # | | On head today |
|---|---|---|
| 1 | The void window | 7 days (`VOID_WINDOW`) |
| 2 | The clock margin between two chains | 1 day (`CLOCK_MARGIN`) |
| 3 | The life of a message | 1 to 22 days (`MAX_DAYS`), set by the sender |
| 4 | How stale the sender's view of the receiver may be: how many of the receiver's producer changes behind, or how long after a change an old view is still taken | None (new) |
| 5 | Whether `channel` is the hash of the starting set (proposed) or a name the creator chooses | Head: a hash of chain id and consensus |
| 6 | Whether `createChannel` refuses a crash-tolerant starting set (proposed: yes) | Head registers from the first block and marks `anyOneProducer` |
| 7 | Whether the descent proof stays as an option, to make a label "chain id" a proven one | Head requires it |
| 8 | Whether an old message (its block's commits no longer kept) must stay provable on a channel, which needs the range checkpoint path under `Posted`; or only recent ones | Head: 30 days, by checkpoint |
| 9 | How long after its last `updateAuth` or `post` a channel is to be shown as resting, and whether anything refuses on it | None (new) |
| 10 | Who may void (proposed: anyone, as on head) | Anyone |
| 11 | Where the list of this chain's own consensus hashes is kept and who writes it (proposed: relay, from the status row) | None (new) |
| 12 | Whether `setName` stays (a label proven from Branding's event) | Built on head |

## Order of building, and what can land separately

| Step | What | Lands alone? |
|---|---|---|
| 1 | `verify-rly`: `Auth` and `Posted` beside the kinds on head; nothing uses them yet | Yes |
| 2 | This chain's own list of consensus hashes by change count (relay, read-only query) | Yes |
| 3 | The envelope: the new members, emitted by the sending relay; `send` to a channel | No: it changes the leaf, so it lands with 4 to 6 and the bridge |
| 4 | `createChannel`, `updateAuth` | With 3 |
| 5 | `post`, `take`, the posted table; `void` and the notice on it | With 3 |
| 6 | `merkle+1`'s answer for `post` (one claim for one leaf); the carrier; relay's plugin (`prove_into`, `prove_from`, `export_proof` author the `post`) | With 3 |
| 7 | The bridge: keying, `send` to a channel, `receive` taking a posted message | With 3; the bridge builder's |
| 8 | Removal: `register` as required, `checkpoint`, `accept`, `listen`, `endorse`, the two root tables | With 3: no old path is kept (no existing chains) |
| 9 | The design book (relay.md): channels, the view, post and take | After the owner's review |

Steps 1 and 2 can be built and tested before the rest is decided. Steps 3
to 8 are one landing, on both sides of the bridge, because the leaf
changes.

## What this note did not establish

- The bridge's internals (read only at its interface).
- What `post` costs in signatures checked for a real producer count: not
  measured for more than one producer (`RECENT-PROOF.md`).
- Whether the status row gives relay everything it needs to keep the list
  of this chain's own consensus hashes at every change (it reads
  `consensus` there today; a change that begins and ends between two calls
  of relay would be missed unless something calls relay each block).
