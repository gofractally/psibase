# Relay as channels, updateAuth and post: design note (revision 2)

gofractally/psibase#2448. A NOTE ONLY: nothing here is built. Branch
`claude/relay-channel-design`, from head `5c351c479a`. Written against the
code on head (`packages/user/Relay`, `packages/user/Merkle`).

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

PROPOSED marks a line that is mine and not the owner's word or a ruling.

## Revision 2: the design book's review of `421076ea8a`

Ten faults were raised (A to J). Each is answered here in short and in the
section it changes; **[R2]** marks every changed place below.

| | Fault | Answer | What changed |
|---|---|---|---|
| A | One message taken on channel X and voided on channel Y of the same true line | ACCEPTED. `listen` was what stopped it on head and the first note put nothing in its place | The envelope names the ONE channel it counts on, `toChannel`: the receiving chain's channel of the sender. `post`, `take` and `void` are refused on any other. The sending relay checks the id against its own history |
| B | A notice that skips the view check can be posted on a third chain and refund what was accepted | ACCEPTED, and the fix as proposed is NOT ENOUGH: a void of the original that skips the view check lets a third chain C void a message meant for B and send a true notice home. So nothing skips the IDENTITY check; only the staleness bound is skipped, and only by the void of the original | The notice has the full view check. The void of an original requires its view to be in this chain's own table at ANY age. The sending service counts a notice only on the channel it sent to |
| C | A change of producers strands every message in flight | ACCEPTED. ESTABLISHED FROM THE CODE: an old leaf is NOT reachable from a block the current set committed (below). So retired sets' hashes must be kept for a time, which reopens retired keys for that time | A channel keeps the sets it has held, each with the time it was replaced, for a window that is the owner's number; `post` and `void` take a claim under any of them |
| D | The same producers on two chains give the same channel; nothing in a proof says which chain | ACCEPTED | The sending relay stamps its own chain id in the envelope, and the channel id is `hash(chain id, starting set)`: head's own formula (`relay_core::channel_id`) |
| E | Voided entries dropped at the end of the void window, yet the notice must be re-emittable | ACCEPTED | A voided entry is kept for good, as head keeps `VoidedTable`. What bounds it otherwise is the owner's |
| F | Sequence counted for each destination label but received by channel; a second post of another leaf | ACCEPTED | One counter for each sending relay. A second post is a no-op only for the SAME leaf; another leaf under the same number fails |
| G | The view's change count cannot agree between a late-start channel and a late-installed relay | ACCEPTED | The view is the consensus hash alone. The receiver's table is keyed by hash with the time it was replaced, settled states only. How relay sees every change: from the code, below |
| H | Refusing a change out of a crash-tolerant set kills a channel when a chain goes BFT, crash-tolerant, BFT | ACCEPTED: my proposal was wrong for that case | Put to the owner as two options, with what each costs |
| I | `setName` cannot work on a late-start channel; a caller-given label | ACCEPTED | No caller-given label is stored. A name needs a Branding event emitted after the channel's start |
| J | The order, who pays, the browser's two-app rule, the bytes of a post, a lookup | PARTLY DISPUTED: with [post, receive] as two actions of two apps the host's rule as landed does NOT admit it without a false word. The note gives the form that needs no host change | Below, "In a browser" |

## The shape in one table

| | On head | In this design |
|---|---|---|
| What a channel is | `hash(chain id, the consensus it was registered with)`, with a proof that those producers descend from the chain's first block | A LINE OF PRODUCERS of a chain that calls itself by an id: a starting set and every change since. **[R2]** the id is head's `hash(chain id, starting set)`; the descent proof is optional |
| Who says a channel is the chain | The receiving chain's producers may endorse one; a service declares one (`listen`) | Nobody. **[R2]** but a MESSAGE names the one channel it counts on |
| Bringing producers current | Inside a checkpoint claim, taken by `accept` or `checkpoint` | Its own call: `updateAuth` |
| Proving a message | `accept` in the receiving service's action | `post` puts it on record; the receiving service takes it |
| What is proven against | A checkpoint's or a block's root, cached | A set the channel holds or has lately held **[R2]** |

## The calls

### `createChannel(chainId, initialProducers)`

| | |
|---|---|
| Arguments | The chain id the line calls itself by, and the starting set (the sending chain's `Consensus`, as bytes). **[R2]** the channel is `hash(chainId, hash(initialProducers))`: head's `channel_id`. No name or label is given or stored |
| Checks | The set is well formed; its keys name verify services this chain has (`require_verifiers` on head). NO PROOF: nothing can be checked about a set, or an id, that one is simply told |
| Stores | The channel: its chain id, its starting set's hash, the set now held, the sets lately held (below). For good |
| The chain id | **[R2]** A label that is also part of the id. A false set may claim any chain id: it then has a channel of its own that touches no other (as on head, where two sets under one id are two channels). What the id buys: two TRUE chains with the same producers (a test network and the main one; a chain started again) get different channels, and a message of one cannot be posted as the other's, because the sending relay stamps its own chain id in the envelope and `post` requires it to be the channel's |
| With a descent proof | PROPOSED, optional: `DescentClaim` as on head; the channel is marked `descentProven` and its chain id is then proven, not stated |
| Finding one | **[R2]** A query "the channel of chain id X that holds the set H now, or has lately" (on `claude/relay-recent-proof`: `channel_with`), so that a page ADVANCES an existing channel with `updateAuth` instead of creating a second one from a later set |

### `updateAuth(channel, newProducers)` [claim and proof with the transaction]

| | |
|---|---|
| Arguments | The channel; the claim: from the set the channel holds, by N changes, to a new set |
| Checks | In `verify-rly`: each change is made final by the set before it (`check_change` on head, unchanged). In `relay`: the claim starts from exactly the set NOW held (never from a retired one) |
| Stores | The new set as held. **[R2]** the set it replaces goes to the channel's list of sets lately held, with this chain's time of replacement |
| Who | Anyone |
| Claim kind | A new `RelayClaim::Auth`: the change part of today's checkpoint check |

**Retired keys.** `updateAuth` starts only from the set now held, so a
retired set can never move a channel that has passed it. **[R2]** but a
retired set can still have MESSAGES posted for as long as its hash stays
on the channel's list (fault C): that is the window in which leaked keys
of a retired set can forge a message on that channel. It is bounded to
that channel and to that window. The duty to advance a channel after a
change, and what a channel that was never advanced can lose (everything
keyed by that channel), are as in revision 1.

### Fault C, established from the code: an old leaf and the current set

A leaf is under its block's event root. That root is a leaf of the range
tree whose root is written as a leaf in the checkpoint block that ends the
range (`merkle.blockStart` on head; `merkle_core::handler::end_block` on
`claude/merkle-index`). A proof of the leaf therefore ends in ONE block:
the leaf's own, or its range's checkpoint block (at most one range length
later: 128 blocks by default), plus at most 254 headers to a block that
has commits (`CheckpointProof::headers`).

- Those commits are of the set in office AT THAT BLOCK. Nothing later
  commits to it in a way a short proof can use: a later range does not
  hold an earlier range's root unless every range between had an event of
  its own (a range-root leaf alone does not make the next range's leaf:
  tested on head), and even then the path grows by one range tree for
  every range, about 20,000 of them in 30 days.
- So a message sent under set k is provable only by set k's commits, or
  by set k+1's if its block or checkpoint fell within the last few hundred
  blocks before the change. **After a change of producers a message in
  flight cannot be posted on a channel that keeps only the current set.**

**[R2]** Therefore a channel keeps the hashes of the sets it has held,
each with the time it was replaced, and `post` and `void` accept a claim
under the set now held OR under one replaced less than W ago. To carry
every message through its life and its void, W is message life plus void
window plus clock margin: 22 + 7 + 1 = 30 days on head's numbers. That is
also how long a retired set's leaked keys can forge on the channel. The
owner's number (decision 4). The alternative is W = 0 and the stated loss:
every message in flight at a change must be sent again and the first one
voided... which cannot be done either, since its void needs its proof. So
W cannot be 0; it can only be shorter than a message's life, at the price
of messages that neither arrive nor return.

### `post(channel, message)` [merkle proof with the transaction]

| | |
|---|---|
| Arguments | The channel; the envelope. The body is not an argument |
| The claim | One kind, `RelayClaim::Posted { producers, leaf }`: "this leaf is in a final block of the set `producers`". Proven by the block or by its checkpoint, as in revision 1 |
| Checks, in `relay` | `producers` is the set the channel holds, **[R2]** or one it replaced less than W ago; the leaf is the envelope's; **[R2]** the envelope's `fromChain` is the channel's chain id (D) and its `toChannel` is this channel (A); its view is in this chain's own table and not staler than the bound (G); it has not expired |
| One proof, one post | The claim names the leaf. Nothing is cached from it |
| A second post | **[R2]** Of the SAME leaf: succeeds and does nothing. Of ANOTHER leaf under the same sequence: fails ("another message is posted under that number"). With one counter for each sending relay (F) an honest line never makes two; a second one is a false line, and the first posted stands |
| Stores | Under (channel, sequence): the envelope and whether it was taken. Dropped when the void window after its expiry has ended, **[R2]** unless it was voided: then it is kept for good (E) |
| Who | Anyone; no sender check |

**Taking.** `take(channel, sequence)` (PROPOSED name), called by the
envelope's receiving service in its own action, once, until expiry.

### The message

| Member | Who sets it | |
|---|---|---|
| `fromChain` **[R2]** | The sending relay: its own chain id | Stamped. Must be the channel's (D) |
| `toChannel` **[R2]** | The sending service names it; the sending relay CHECKS it | The receiving chain's channel of this chain: `hash(this chain's id, a starting set)`. The relay requires that starting set to be one of this chain's own settled consensus hashes (its table, G). The one channel the message can be posted, taken or voided on (A) |
| The view of the receiving chain **[R2]** | The sending relay, from the channel it holds of the receiver | The receiver's consensus hash as the sender holds it. NO COUNT (G) |
| Sending service | The sending relay, from its caller | Stamped |
| On behalf of whom there | The sending service | |
| Receiving service; on behalf of whom here | The sending service | |
| Sequence **[R2]** | The sending relay | ONE COUNTER for the relay, whatever the destination (F) |
| Expiry | The sending relay | As on head |
| Body hash | The sending service | The body travels beside |

**Why both `toChannel` and the view.** `toChannel` is made of the
SENDER's id and set: it says which of the receiver's channels the message
counts on, and a third chain may have a channel with the same id. The
view is the RECEIVER's own consensus hash: only the chain it was sent to
has it in its table. Together: one chain, one channel.

**The receiver's table (G).** [R2] Keyed by consensus hash; each row has
the time the state was replaced (none for the current one). Only settled
states (no change pending in them). `post` requires the view to be the
current state, or one replaced less than the staleness bound ago
(decision 5).

**How relay sees every change, from the code.** A state that begins and
ends between two calls of relay must not be missed, or a message carrying
it can never be posted nor voided.

- On head the one block-start hook is `events.callAtBlockStart`, which
  only the `merkle` account may ask for (`Events::callAtBlockStart`
  checks the sender), and it goes away with `claude/merkle-index`.
- What head has for any service: `transact.addCallback(onBlock,
  objective, action)` (`Transact.hpp`: "onBlock runs at the end of every
  block"; an objective callback is run by `transact` and aborts the block
  if it fails). PROPOSED: relay registers one, reads the status row and
  writes a row only when the settled consensus changed. Cost: one call a
  block on every chain; a row of about 40 bytes a change of producers,
  for good. NOT RUN: read in the header only.
- A chain that installs relay late starts its table at the state then in
  force. Messages carrying an earlier view cannot be posted there; that
  is the same as "this channel cannot prove old message", on the other
  side.

### Void and the notice (faults B and E)

| | |
|---|---|
| `void(channel, sequence)` | After expiry, inside the void window, on the message's `toChannel` only. If the message was never posted it takes the original's envelope and proof as `post` does |
| What the void of an original checks **[R2]** | Everything `post` checks EXCEPT the staleness bound: the view must be in this chain's own table at any age. (An original may have gone unposted exactly because its view was stale. But a view that this chain never had is another chain's message, and voiding it would send a true notice home for a message that the right chain may have accepted.) |
| The notice **[R2]** | An envelope from `relay`, with `toChannel` and the view as any message, and the FULL check when it is posted at home. If the home chain has changed producers since: `updateAuth` the voiding chain's channel of home and `notify` again, which emits the notice anew with the current view |
| The notice counts on one channel **[R2]** | The sending service matches a notice to what it sent by (the channel it arrived on, sequence, body hash), and that channel must be the one it sent to. A notice from any other chain, however true, matches nothing |
| Not voidable; re-emittable | As before |
| Kept **[R2]** | A voided entry is kept FOR GOOD (head's `VoidedTable`: sequence and body hash, about 50 bytes), so that the notice can always be emitted again. A bound on that is the owner's (decision 8) |
| Who | Anyone, as on head |

### The first change out of a crash-tolerant set (fault H)

Head's fact (`core/src/change.rs`): out of a crash-tolerant set there are
no commits; the proof of the change is ONE producer's block signature.

- `createChannel` from a BFT set avoids the link that every chain has at
  its start.
- **[R2]** Refusing every change out of a crash-tolerant set, as revision
  1 proposed, ENDS a channel whose chain goes BFT, crash-tolerant, BFT.
  The choice is the owner's (decision 6):

| Option | What it does | What it costs |
|---|---|---|
| 1. Allow the one-signature link, marked | `updateAuth` follows BFT → crash-tolerant → BFT; the channel is marked (head's `anyOneProducer`) from then on, and apps may refuse marked channels | While a chain is crash-tolerant nothing of it can be posted anyway. When it returns to BFT, one producer of the crash-tolerant set could have signed a false change: the mark says so |
| 2. Refuse the change INTO a crash-tolerant set | The channel ENDS there: it can still post what the BFT sets it held signed, for W; nothing after | A chain that returns to BFT needs a NEW channel from its new set, and everything keyed by the old one (wrapped tokens) stays on a channel that can no longer receive. Nothing rests on one signature |

### `setName` (fault I)

**[R2]** No label is given by a caller and none is stored at creation. A
name is proven from the Branding service's merkle event as on head, under
a `Posted` claim. On a channel that starts late the event must be emitted
AFTER the channel's start: Branding's `publishName` (on head) emits again
when seven days have passed or the producers have changed since its last
emission, so a late-start channel may wait up to seven days for a name.
PROPOSED: accept that; a channel with no name shows its chain id and the
provider's address.

## In a browser (fault J)

**The order and who pays.** The transaction is `[post, receive]`. A
transaction is billed to the sender of its first action, and `post` has no
sender check, so the submitter sends it and pays; there is no separate
paying action.

**The host's rule as landed** (`packages/user/Supervisor/SHARED-TRANSACTION.md`
at `dbdd8d895f`): a shared transaction is signed with no question when
every action that is not the opener's own was added with
`add_allowed(method, data, how)`, and `how` is `Once` (a one-time approval
the user gave in the owning app's view) or `Standing` (a standing
permission). A third way, "the owning app's stated rule allows it without
asking", "is not decided and not built"; a browser REFUSES an action added
without the word.

- **So `[relay.post, bridge.receive]` as two actions is NOT admitted
  today** unless relay's plugin says `Once` or `Standing`, which would be
  false: nobody was asked, and nobody should be, since `post` spends
  nothing of the user's and is checked on chain. It needs the third way
  (a host change, the host builder's): `Allowed::Rule` for an action the
  owning app's source names as needing no approval.
- **The form that needs no host change. PROPOSED.** The receiving
  service's own action calls `relay.post` and `relay.take` INSIDE itself:
  the bridge's `receive(channel, envelope, body)` is the ONE action of
  the transaction, and relay's plugin attaches the proof as evidence
  exactly as `prove_into` and `prove_from` do today ("attached evidence
  adds no action, so it needs no question"). `post` is still a public
  action for a carrier or anyone to call by itself; a posted message is
  then taken by a `receive` with no proof. The submitter pays either way.
  This keeps today's browser path and today's one-app transaction.

**The bytes of a post, paid by each submitter.** Measured on a live
one-producer pair (`RECENT-PROOF.md`): the finality part (header, the
consensus, one commit) 713 bytes; the leaf's claim and path 105 + 68; the
envelope 129 on head (more with the new members: about 129 + 32 + 32 + 8
+ 8).

- Formula, ESTIMATED from the encodings with that one measured point:
  finality ≈ 570 + 145 n bytes for n producers (each producer is in the
  consensus given, about 70 bytes, and has one commit, about 75 with its
  signature); during a pending change both sets' commits; plus one header
  (about 190 bytes) for each block between the message's block and the
  one committed; plus 32 bytes for each level of the leaf's path.
- 13 producers: about 2.5 kB a post. NOT MEASURED for more than one.
- `updateAuth` carries the same for each change followed.

## What goes, and the claim kinds

As revision 1: `register` (as required), `checkpoint`, `accept`, `listen`,
`endorse` and the checkpoint, block-root and listen tables go;
`Checkpoint`, `Events`, `Block`, `BlockEvents` become one `Posted`;
changes become `Auth`; `Descent` optional. **[R2]** new state: the
channel's list of sets lately held (C); this chain's table of its own
settled consensus hashes (G); voided entries for good (E); one send
counter (F).

## What the bridge must change

| | |
|---|---|
| Keying | By channel (the coordinator states it is). **[R2]** a notice is matched by the channel it arrived on, which must be the channel sent to |
| Sending | `send` names the receiver's channel here (for the view) and the `toChannel` there; the bridge states the two on-behalf-of accounts |
| Receiving | **[R2]** `receive(channel, envelope, body)` calls `relay.post` and `relay.take` itself when the proof is with the transaction, or `take` alone when somebody posted already. One action; the plugin path of today |
| The plugin | `prove_into` / `prove_from` unchanged in kind: they attach evidence. **[R2]** revision 1's "relay's plugin authors a `post` action" is withdrawn for the browser |

## Decisions still the owner's

| # | | On head today |
|---|---|---|
| 1 | The void window | 7 days |
| 2 | The clock margin | 1 day |
| 3 | The life of a message | 1 to 22 days |
| 4 | **[R2]** W: how long a channel accepts posts under a set it has replaced (30 days carries every message; it is also how long a retired set's leaked keys can forge on that channel) | None (new) |
| 5 | How stale the sender's view of the receiver may be at `post` (time since that state was replaced) | None (new) |
| 6 | **[R2]** Crash-tolerant sets: allow the one-signature link marked, or end the channel at the change into one | Head follows it and marks `anyOneProducer` |
| 7 | Whether the descent proof stays as an option | Head requires it |
| 8 | **[R2]** Whether voided entries are kept for good (proposed) or bounded | For good |
| 9 | How long a channel may rest before it is shown as resting | None (new) |
| 10 | Who may void (proposed: anyone) | Anyone |
| 11 | **[R2]** How relay sees every change of this chain's producers: an objective `onBlock` callback (one call a block), or something of the node's | The merkle-only block-start hook |
| 12 | **[R2]** In a browser: the receiving service calls `post` inside its own action (no host change), or the host gains a third `Allowed` | Evidence only |
| 13 | A late-start channel waits up to seven days for a name | - |

## Order of building

| Step | What | Lands alone? |
|---|---|---|
| 1 | `verify-rly`: `Auth` and `Posted` | Yes |
| 2 | This chain's table of its own settled consensus hashes, and the callback that keeps it | Yes |
| 3 | The envelope (`fromChain`, `toChannel`, the view, the on-behalf-of pair, one counter) | No: the leaf changes |
| 4 | `createChannel`, `updateAuth`, the list of sets lately held | With 3 |
| 5 | `post`, `take`, the posted table; `void`, the notice, voided for good | With 3 |
| 6 | `merkle+1`, the carrier, relay's plugin | With 3 |
| 7 | The bridge | With 3; the bridge builder's |
| 8 | Removal of what goes | With 3 |
| 9 | The design book | After the owner's review |

## What this note did not establish

- The bridge's internals (its interface only).
- The cost of a post for more than one producer (estimated above).
- `transact`'s objective `onBlock` callback in use: read in the header,
  not run; what it costs a block is not measured.
- Whether W shorter than a message's life is acceptable to anybody: it
  leaves messages that neither arrive nor return.
