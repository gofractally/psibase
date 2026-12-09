# Relay as channels, updateAuth and post: design note (revision 4)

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
| H | Refusing a change out of a crash-tolerant set kills a channel when a chain goes BFT, crash-tolerant, BFT | ACCEPTED: my proposal was wrong for that case | DECIDED by the owner [R3]: allowed, and the channel marked |
| I | `setName` cannot work on a late-start channel; a caller-given label | ACCEPTED | No caller-given label is stored. A name needs a Branding event emitted after the channel's start |
| J | The order, who pays, the browser's two-app rule, the bytes of a post, a lookup | PARTLY DISPUTED: with [post, receive] as two actions of two apps the host's rule as landed does NOT admit it without a false word. The note gives the form that needs no host change | Below, "In a browser" |

## Revision 4: a channel starts from a CURRENT set, and the index

Two rules of the owner's since revision 3. **[R4]** marks what they
change; where a later line of this note disagrees with this section,
this section is right.

1. "if we keep the hash of every producer set change; then any attempt to
   create a new channel with a producer set will see that it already
   exists" (the index: written out under Revision 3, point 9).
2. "if the producer set change has a timestamp in it somewhere, we only
   allow people to register valid current sets".

### `createChannel(chain id, starting set, proof)` [R4]

This replaces "createChannel needs no proof".

| | |
|---|---|
| The proof | ONE RECENT BLOCK of the other chain committed by the starting set: its header and the commits of that set for it (or for a later block, with the headers between): the block proof built on `claude/relay-recent-proof` (`check_final`), with no event root asked of it |
| The time | The header's time must be within R of this chain's block time: not older than R, and not ahead by more than the clock margin for blocks (PROPOSED: R = 10 minutes back, 1 minute ahead) |
| What is stored besides | The channel's EXACT STARTING BLOCK (its number, id and time). The channel proves nothing before it |
| With the index | If (chain id, this set) is on record, the existing channel is answered and nothing is created, as before |

**From the code.**

| Question | Answer |
|---|---|
| Is the header's time covered by what the commits sign? | YES. A commit signs `sha256(39 ‖ CommitMessage{block_id, producer, signer})` (`commit_signing_hash`), and the block id is the SHA-256 of the header's bytes as carried, with the block number over the first four (`read_header`: "whatever else the bytes hold is hashed with the rest"). `time` is a fixed member of those bytes, between the block number and the producer. `read_header` does not read it today (it reads `previous`, the number, `producer`, `commitNum`, `consensusState`, the event root); reading it is one more fixed offset. The same field gives the window its clock (Revision 3, point 3: the time of the block that ended a change) |
| A crash-tolerant set's proof | There are no commits. The proof is the block's own signature by its producer, over `block_signing_hash(id)`, as head checks for a change out of such a set (`check_change`). ALLOWED AND MARKED, by the owner's decision: the channel carries the one-producer mark from creation. Its time is covered the same way: the signature is over the id |
| A set with a change PENDING | The block's `consensusState` is then the hash of {current: C0, next: {C1, the block the change began}}, and its confirm carries the commits of BOTH sets (`check_confirm`). It may be registered, AS C0: the set in office. C1 is not in office until the change ends, and a pending change can still be replaced (RL-O34). The channel then follows the change with `updateAuth` like any other. PROPOSED |
| The hash | Revision 3 pinned ONE hash, of the `Consensus` bytes. A header names `consensusState`, the hash of the `JointConsensus` (with its pending half). So the proof carries the `JointConsensus` bytes, `verify-rly` checks they hash to the header's `consensusState`, and the claim names the hash of `current` alone. That is what `check_final` does today with `settled()`, with the hash form changed |

**The recency number, PROPOSED: 10 minutes.** What it has to cover is a
person's whole press: the proof is fetched on the other chain's page,
handed over, perhaps approved, and included in a block here, with the two
chains' clocks a little apart. Measured on a one-producer pair, a block's
proof is to be had about two seconds after the block and a transaction is
applied a second or two after it is pushed (`RECENT-PROOF.md`); a person
adds tens of seconds. Ten minutes leaves room for a slow hand and a slow
node and is 1/144 of the day-long margin that message expiry uses. It
must NOT be that day: the point of the rule is that a set which left
office cannot be registered, and a set that left office up to R ago
still can. Shorter is safer and fails more first tries; the number is the
owner's (decision 17).

**What the rule buys.**

- No channel can be started from an OLD true set unless its retired
  producers sign a fresh block. An honest retired set does not.
- With the index, duplicates of a true line come down to the
  one-step-ahead race (Revision 3, point 9): a set that left office more
  than R ago cannot be used to make a second channel of the line.
- **It removes the one way the index led to a loss** (Revision 3, the
  channel W created at an old set and left resting): W can no longer be
  created without that old set signing now.
- The channel has an exact starting block.

**What it does not buy.**

- A false chain stamps any time with its own keys. Such a channel is its
  own line under whatever id it claims, as before.
- LEAKED retired keys forge a current timestamp as easily as anything
  else. The rule turns "a set that has retired" into "a set whose keys
  are still safe"; it does nothing once they are not.
- It leans on the two chains' clocks being within R of each other. A
  chain whose clock is far off cannot be registered until it is not.

**The mark for a channel that has rested (Revision 3) stays**, for a
channel that was created in time and then left: created at set k while k
was current, never advanced, k's keys leaked a year later. The recency
rule does not see that; the mark at its next `updateAuth` does.

### Review point 10, revised [R4]

Revision 3 said a missing `toChannel` "can be created later by anybody".
With the recency rule that is true ONLY WHILE ITS STARTING SET IS STILL
CURRENT on the sending chain (or left office less than R ago).

- **A message addressed to a channel id that can no longer be created**
  (its starting set k has been replaced and no channel was made at k)
  can be neither posted nor voided, and what was locked for it is locked
  for good. Creating a channel at the current set does not help: that is
  another id.
- What bounds it: channels are kept for good, so a `toChannel` that
  EXISTED when the page read it from the receiving chain always exists.
  Only a `toChannel` that was invented, or read from a liar, is at risk.
  The sending relay already refuses one whose starting set is not in
  this chain's own table; it cannot know whether the other chain made
  the channel.
- **PROPOSED escape, which costs the rule nothing:** `createChannel` may
  be given an OLDER starting set k together with the changes from k to
  a set that signed a recent block (the `Auth` proof and the recent
  block proof in one). The retired set signs nothing new: each change
  was signed by the set before it when it happened, and the recency is
  shown by the set now in office. The channel is `hash(chain id, k)`,
  is created already advanced to the current set, and never rests on k.
  Leaked keys of k gain nothing they did not have: they could already
  forge a recent block. With this a missing `toChannel` can be created
  for as long as the sending chain's nodes serve its producer changes
  (kept for good), and the stranded message is postable or voidable
  inside its own window.
- The stronger bound (decision 15) gains weight: the sending service
  shown, by a proof, that the channel exists on the receiving chain
  before the first send on a lane.

### The third review, of `27f41b9b7f` [R4]

It concedes point 10 and accepts the answer on point 6. Four faults, all
ACCEPTED, and six additions to the model.

| | Fault | What changed |
|---|---|---|
| 1 | `toChain` named by the service: a wrong id makes a message neither postable nor voidable | `toChain` is STAMPED by the sending relay: the chain id of the channel whose view it uses. No service names it |
| 2 | The page's rule can pick a channel that once rested long, whose lanes hold forged mints that new senders' locks then pay out | relay keeps each channel's WORST LATENESS for good: at every `updateAuth`, this chain's time less the time the change ended there (both known: the block's time here, the header's time in the proof), the largest ever seen. It is in every answer that names the channel, beside the one-producer mark. A page prefers channels whose worst lateness is inside the window, and says the number otherwise. This replaces revision 3's yes-or-no mark for a channel that rested |
| 3 | The index matched on a set ONCE held cannot tell a channel that went on along the true line from one that left it by a forged change | The index is matched on the set a channel holds NOW, for each chain id. Reconciled with the owner's two rules below |
| 4 | The pair rule rested on the service | `send` takes THE LANE as one argument (this chain's channel of the other, and the starting set of the other's channel of this chain), and relay stamps the view, `fromStart`, `toChannel` and `toChain` from it. A service cannot mix them |

**The index and the current-set rule together (fault 3).**

- Each channel keeps its own line: every set it has held, with the time
  each change ended (it needs that for the window). That is "the hash of
  every producer set change", kept.
- `createChannel` proves a CURRENT set S (a recent block). So the only
  question at creation is: does a channel of this chain id hold S NOW?
  If yes it is returned and nothing is created ("will see that it
  already exists").
- If a channel of that chain id holds an EARLIER set, the right act is
  to advance it to S and use it. relay cannot tell "earlier on the same
  line" from "on another line" without the proof of the changes between,
  and it must not refuse creation on the strength of a channel that may
  be a false line (anybody could then block a chain's registration with
  a false channel under its id). So: `createChannel` takes, optionally,
  the changes from an existing channel's held set to S; with them the
  existing channel is ADVANCED and returned and nothing is created.
  Without them a new channel is created. The page's rule is to give
  them whenever the lookup shows a channel of that chain id whose worst
  lateness is inside the window.
- A lookup by a set ONCE held is not offered: it is the question fault 3
  shows cannot be answered safely.
- **The case that stays** (the one-step-ahead race): Y is created at S
  while X still holds the set before. When X is advanced to S, two
  channels hold S now. The lookup then answers both, the one with its
  worst lateness inside the window first, then the older. Funds are safe
  by the lane, not by the lookup.

**`send`, after fault 4.** `send(lane, receiving service, on behalf of
whom here, on behalf of whom there, body hash, days)`, where `lane` is
(this chain's channel of the other chain, the starting set of the other
chain's channel of this chain). relay requires that starting set in this
chain's own table and stamps: `fromChain` (its own id), `toChain` (the
channel's chain id), the view (the set the channel holds now),
`fromStart` (the channel's starting set), `toChannel` (`hash(its own
chain id, the starting set given)`), the sending service, the sequence
and the expiry.

## Revision 3: the design book's second review, of `22e0434296`

Eleven points and a request. **[R3]** marks what they changed; where a
later line of this note disagrees with this section, this section is
right.

| | Point | Answer | What changed |
|---|---|---|---|
| 1 | A notice or reply cannot name its `toChannel`: the voiding chain does not know the home chain's channel of it | ACCEPTED. A view is a HELD hash and a channel id is made from a STARTING set; neither gives the other | The envelope also carries the sender's own channel of the receiver, as its starting set (`fromStart`), stamped by the sending relay: the channel whose view it used. The receiver recomputes `hash(its own chain id, fromStart)` and requires `fromStart` in its own table. A reply's `toChannel` is that id |
| 2 | The lane is the PAIR | ACCEPTED | REQUIRED of any service holding value: key by (this chain's channel of the other, the other's channel of this), and send a return only with the view of the lane's own channel. Below |
| 3 | W must run from the change's own end, not from when `updateAuth` was called here | ACCEPTED | A replaced set is taken until the TIME OF THE BLOCK THAT ENDED ITS CHANGE (in the header `updateAuth` proves: `ProducerChange::ended`) plus W plus the clock margin. A channel advanced a year late takes nothing under the year-old set |
| 4 | The view's staleness bound cannot be shorter than message life plus margin | ACCEPTED | The bound is at least 22 + 1 = 23 days on head's numbers: a message in flight when the RECEIVER changes producers carries the replaced view for its whole life. That is also how long a mint forged on a resting channel can be sent home. Said beside decision 5 |
| 5 | "Settled states only" misses a state; pin one hash | ACCEPTED | The table records the current `Consensus` whenever it differs from the last row, whatever is pending. ONE hash everywhere: `sha256(pssz(Consensus))`, for the held set, the starting set in a channel id, the view and the table. (Head uses `settled()`: the hash of a `JointConsensus` with nothing pending. That form goes) |
| 6 | An objective `onBlock` callback holds every chain's liveness; the alternative of the service that makes the change | ACCEPTED that the callback is wrong. The alternative as put does NOT work, from the code; a third is proposed | Below |
| 7 | `setName` has fault D | ACCEPTED | Branding's `NameEvent` gains the chain id; `setName` requires the channel's |
| 8 | The same message can be posted and taken on a SIBLING receiving chain | ACCEPTED | The envelope carries the receiving chain's id (`toChain`), and `post` requires this chain's |
| 9 | Several true channels holding the same set: which does a page choose | THE OWNER'S RULE: an index of every set any channel has held; creating from a set on record answers the existing channel | Below: the index, the one case it cannot close, and a channel marked as having rested |
| 10 | A `toChannel` that does not exist on the receiving chain | REVISED [R4]: with the recency rule it can be created later only while its starting set is current; else the message is locked for good unless the escape of Revision 4 is taken | Revision 4, "Review point 10, revised" |
| 11 | Within W, leaked retired keys can post a false leaf under a sequence before the true one | ACCEPTED | Named in the stated bound: on that channel a true message in flight can be made unreceivable AND unrefundable |

**DECIDED BY THE OWNER since revision 2 [R3]:**

- **Fault C.** "channel keeps all producer sets that are valid within the
  window of considering messages... not just the head." So a channel
  keeps every set it has held that is still inside the window, and `post`
  and `void` take a claim under any of them. THE WINDOW is the time in
  which a message may still be posted or voided: message life plus void
  window plus clock margin, COUNTED FROM THE END OF THE CHANGE ON THE
  OTHER CHAIN (the time of the block that ended it, which `updateAuth`
  proves; point 3). **That is also how long a retired set's leaked keys
  remain usable on that channel.** The three numbers stay the owner's;
  W is no longer a number of its own.
- **Fault H.** "allow the one-signature link and mark the channel as
  resting on one producer's word... yes". `updateAuth` accepts a change
  out of a crash-tolerant set on that set's one block signature and MARKS
  the channel (head's `anyOneProducer`), for good. `createChannel` may
  start from a crash-tolerant set and carries the mark from creation.
  THE MARK IS IN EVERY ANSWER THAT NAMES THE CHANNEL, so that a page can
  say it before a send. The refusal option is removed.

**Point 2: the lane.** If A holds two channels of B (started at B's sets
j and j+1, both now holding B's current set), a lock on A through either
arrives on B's ONE channel of A. If B's service keys by its own channel
alone, both mint one wrapped token, and a return released through one of
A's channels takes from a pool the other filled. So:

- **REQUIRED of any service that holds value across relay:** its records
  are keyed by the lane, the pair (the channel a message arrived on or
  is sent to on this chain, the other chain's channel of this chain: the
  envelope's `toChannel` and `fromStart`). A wrapped token is "token T of
  lane L".
- **A return goes out on the lane's own channel only**, with that
  channel's view: never through another channel of the same chain that
  happens to hold the same set.
- relay cannot enforce this for a service; it gives the pair to the
  receiving service with every message taken, and the model (last
  section) checks the bridge's use of it.

**Point 6: who writes this chain's table of its own consensus, from the
code.**

- The callback is withdrawn: an objective callback that fails aborts the
  block (`Transact.hpp`), so relay would hold every chain's liveness, and
  nobody pays for a call in every block.
- "The service that makes the producer change writes the row" does not
  work as put. A `Consensus` is `{data, services, wasmConfig, ...}`
  (`rust/psibase/src/block.rs`). On head it changes through at least
  three services: `producers` (`setConsensus`, `setProducers`:
  `Producers.cpp`), `setcode` when a verify service's code changes
  (`SetCode.cpp`, the verify sequence), and whatever sets the wasm
  configuration. And none of them holds the bytes that will be hashed:
  the NODE builds the next `Consensus` at the end of the block
  (`BlockContext.cpp`, where `status.consensus.next` is made from the
  services then in force). A service would have to compute what the node
  will compute, in three places.
- PROPOSED: `transact`'s own start-of-block step writes it. `startBlock`
  already runs in every block on every chain and already holds liveness;
  it reads the status row there today. It keeps the last hash it
  recorded; when the status row's `consensusState` differs from the one
  it last saw it hashes the current `Consensus` and, if that differs from
  its last row, writes a row (the hash, the block's time). No call out,
  nothing that can fail on any state, no cost in a block where nothing
  changed but one comparison of 32 bytes. relay reads the table. Because
  it looks in every block and a change takes office at a block boundary,
  no `Consensus` that was ever in office is missed (point 5's case: it
  records whatever is current, pending or not). NOT RUN; `transact` is a
  C++ system service and the change is a few lines there, which is the
  coordinator's to assign.
- The other way is the node keeping the table natively (both nodes, the
  twin). Not needed if `transact` does it.

**Point 9: several true channels. THE OWNER'S RULE [R3]:** "if we keep
the hash of every producer set change; then any attempt to create a new
channel with a producer set will see that it already exists".

| | |
|---|---|
| The index | relay keeps, FOR GOOD, `(chain id, hash of a producer set) -> channel` for every set any channel has held: one row at `createChannel` (the starting set) and one for each change `updateAuth` follows. So the `Auth` claim names every set it passes through, not only the first and the last (32 bytes a change; `verify-rly` has them from the proof) |
| `createChannel` from a set on record | Answers the EXISTING channel and creates nothing |
| The lookup | The same index is `channel_with(chain id, set)`: what a page asks before it creates or sends |
| The page's rule | Ask the other chain for the set it holds now; look it up; use the channel found. If none is found, look up the other chain's earlier sets, newest first (its own table of its consensus), and ADVANCE the channel found with `updateAuth` in the same transaction as the send. Create only if no set of its line is on record |

**The case the index cannot close.** The old channel X holds set k.
Somebody creates Y from set k+1 before X is updated: k+1 is not on
record, so Y is made. When X's `updateAuth` reaches k+1 the collision
shows.

- **The update MUST be accepted.** Refusing it would let anybody strand a
  channel, and everything keyed by it, by creating one step ahead of it.
- So two channels then hold one set. **The index row points at the OLDER
  channel** (X: created first on this chain), PROPOSED with one
  exception stated below (a channel marked as having rested).
- **What keeps funds safe then is the pair-keying of value (point 2)**,
  not the index: a transfer made through Y in the gap is a wrapped token
  of Y's lane, returns through Y's lane, and never meets X's pool. Y
  stays a working channel for as long as anybody advances it.

**Attacking the rule.**

| Attempt | What happens |
|---|---|
| A creator one step ahead, with TRUE sets, to capture the index or a page | In the gap the row for k+1 points at Y, and a page that looks up only the current set finds Y. Y's sets are the true chain's, so its maker can forge nothing on it and gains nothing of value; the harm is a second wrapped token for whoever sends in the gap. THE PAGE'S RULE CLOSES IT: it looks up the other chain's earlier sets too and advances X in its own transaction, so it never needs Y while X exists; and once X is advanced the row points at X again. Repeating the trick at every change buys nothing more |
| A creator with a FALSE set under the true chain id | Gets a channel and a row keyed by a false hash. No page asks for that hash: a page takes the hash from the chain it means to reach. Rows of this kind are bounded by what their maker pays to make them |
| A forger with a RETIRED set's keys, on a channel that has moved on | Nothing: `updateAuth` starts from the set held, and the rows of true sets already point at that channel |
| The same forger, creating a channel W at an old true set j that NO channel has on record, and leaving it there | W holds j, whose keys he has. W takes posts under its held set, so he can mint on W's lanes from nothing. If a page later picked W because it is "old" and advanced it, honest locks on W's lanes would sit beside his forged supply, AND HE COULD RETURN THE FORGED TOKENS AND TAKE THE HONEST LOCKS. This is the one way the index can lead to a loss, and "the older channel" alone does not stop it |
| What stops it. PROPOSED | A channel is MARKED, for good, when it has RESTED: when an `updateAuth` shows that the set it held had been replaced on the other chain longer ago than the window (the end of the change is in the proof; the time here is the block's). A channel created at an old set gets the mark at its first update. A page never picks a marked channel, the index prefers an unmarked channel over a marked one whatever their ages, and the mark is in every answer that names the channel, beside the one-signature mark. A channel that was always advanced inside the window was never open to retired keys beyond the stated bound |
| The same forger moving W from j to a false line | W is then a false line under the true chain's id whose start row is a true hash. Nobody can make another channel that starts at j (it would be the same channel). That was so before the index: whoever first carries a resting channel forward decides its line. Honest users start from a later set. If a true channel had ever passed through j, the index would have answered it and W would never have been made |

What the index costs: one row of about 72 bytes for each change of
producers of each chain id any channel follows, for good, and 32 bytes a
change in the `Auth` claim.

**Point 10: a `toChannel` that does not exist there.** From the code and
the node's notes:

- `createChannel` needs no proof, so the channel `hash(sender's id, set
  k)` can be created on the receiving chain by anybody at any time, and
  advanced with `updateAuth` as long as some node of the sending chain
  serves its producer changes: the node keeps those records FOR GOOD
  (`rust/node/psinode-native/LIGHT-RECORDS.md`, `producerChange`).
- So such a message is in the position of any message nobody has posted
  yet: it can be posted or voided for as long as the set that signed its
  block is within W by point 3's clock, which the message's own life and
  void window are inside. After that it is lost, as an unposted,
  unvoided message is lost on head (`state::LOST` in relay's plugin).
- What bounds it in practice: the page takes `toChannel` from the other
  chain's own answer (the bridge's flow: the other chain's page in a
  frame), and the sending relay already refuses a `toChannel` whose
  starting set is not in this chain's own table.
- Can `send` refuse more? Only by being shown that the channel exists
  there, which is a proof of the receiver's state: the receiving relay
  would emit a merkle event at `createChannel` and the sender would post
  it before the first send on a lane. PROPOSED: not in the first build;
  it is one more message type and it closes exactly this case.

**Point 11, in the stated bound.** While a retired set's hash is taken
(W, by point 3's clock), whoever holds a deciding share of its keys can,
ON THAT CHANNEL: post messages that were never sent (a mint); and post a
FALSE leaf under a sequence the true line has used but nobody has posted
yet. The first posted stands, so the true message can then be neither
taken nor voided for its sender (a void of the posted entry sends home
the false body hash, which matches nothing). So the bound of a leaked
retired set is: everything keyed by that channel's lanes, plus every
true message of that channel still unposted at the time. Nothing outside
the channel.

## The shape in one table

| | On head | In this design |
|---|---|---|
| What a channel is | `hash(chain id, the consensus it was registered with)`, with a proof that those producers descend from the chain's first block | A LINE OF PRODUCERS of a chain that calls itself by an id: a starting set and every change since. **[R2]** the id is head's `hash(chain id, starting set)`; the descent proof is optional |
| Who says a channel is the chain | The receiving chain's producers may endorse one; a service declares one (`listen`) | Nobody. **[R2]** but a MESSAGE names the one channel it counts on |
| Bringing producers current | Inside a checkpoint claim, taken by `accept` or `checkpoint` | Its own call: `updateAuth` |
| Proving a message | `accept` in the receiving service's action | `post` puts it on record; the receiving service takes it |
| What is proven against | A checkpoint's or a block's root, cached | A set the channel holds or has lately held **[R2]** |

## The calls

### `createChannel(chainId, initialProducers, proof)` [R4]

| | |
|---|---|
| Arguments | The chain id the line calls itself by, and the starting set (the sending chain's `Consensus`, as bytes). **[R2]** the channel is `hash(chainId, hash(initialProducers))`: head's `channel_id`. No name or label is given or stored |
| Checks | The set is well formed; its keys name verify services this chain has (`require_verifiers` on head). **[R4]** AND A PROOF: one recent block committed by that set, its time within R of this chain's clock (Revision 4). The chain id is still only stated |
| Stores | The channel: its chain id, its starting set's hash, the set now held, the sets lately held (below). For good. **[R4]** and its starting block |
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

**DECIDED [R3]** (the owner: "channel keeps all producer sets that are
valid within the window of considering messages... not just the head";
the window and its clock are as stated under Revision 3; what follows is
revision 2's reasoning, kept for the record, with W now that window.)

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
| `toChain` **[R3]** **[R4]** | The sending relay, from the channel whose view it uses | The receiving chain's id. Stamped, never named by a service (third review, fault 1). `post` requires this chain's own |
| `fromStart` **[R3]** | The sending relay | The starting set of the sender's own channel of the receiver, the one whose view it used. With `toChannel` it is the LANE (points 1 and 2) |
| `toChannel` **[R2]** | The sending service names it; the sending relay CHECKS it | The receiving chain's channel of this chain: `hash(this chain's id, a starting set)`. The relay requires that starting set to be one of this chain's own settled consensus hashes (its table, G). The one channel the message can be posted, taken or voided on (A). **[R4]** made by the relay from the lane `send` is given: no service states it |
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

### A crash-tolerant set (fault H): DECIDED [R3]

Head's fact (`core/src/change.rs`): out of a crash-tolerant set there are
no commits; the proof of the change is ONE producer's block signature.

- **Decided:** the link is allowed and marked. `updateAuth` follows a
  change out of a crash-tolerant set on that one signature and marks the
  channel as resting on one producer's word (head's `anyOneProducer`),
  permanently. `createChannel` may start from a crash-tolerant set, and
  such a channel carries the mark from creation.
- The mark is in every answer that names the channel (relay's queries,
  the plugin's `described`, what a message taken hands the receiving
  service), so a page says it before a send and a service may refuse
  marked channels.
- While a chain is crash-tolerant nothing of it can be posted (there are
  no commits to prove a block final). A channel therefore follows BFT,
  crash-tolerant, BFT and receives again, marked.
- `createChannel` from a BFT set still avoids the link every chain has at
  its start: such a channel is unmarked until its chain passes through a
  crash-tolerant set.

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
| 4 | DECIDED [R3]: a channel keeps every set still inside the window in which a message may be posted or voided (life + void window + margin, from the end of the change on the other chain). That is how long a retired set's leaked keys remain usable on that channel. The three numbers are decisions 1 to 3 | None (new) |
| 5 | How stale the sender's view of the receiver may be at `post`. **[R3]** not shorter than message life plus margin (23 days on head's numbers), or a message in flight when the receiver changes producers is lost. It is also how long a mint forged on a resting channel can be sent home | None (new) |
| 6 | DECIDED [R3]: the one-signature link is allowed and the channel marked for good; `createChannel` may start from a crash-tolerant set, marked; the mark is in every answer that names the channel | Head follows it and marks `anyOneProducer` |
| 7 | Whether the descent proof stays as an option | Head requires it |
| 8 | **[R2]** Whether voided entries are kept for good (proposed) or bounded | For good |
| 9 | How long a channel may rest before it is shown as resting | None (new) |
| 10 | Who may void (proposed: anyone) | Anyone |
| 11 | **[R3]** Who writes this chain's table of its own consensus: `transact`'s start-of-block step (proposed), or the node | The merkle-only block-start hook |
| 14 | **[R3]** DECIDED: the index of every set held, and `createChannel` answering the existing channel. Still the owner's: on a collision the row points at the older channel (proposed); a channel that rested past the window is marked for good and never picked (proposed) | Head: the declared channel, else the endorsed one |
| 15 | **[R3]** Whether `send` may require a proof that the receiving channel exists (proposed: not in the first build) | - |
| 16 | **[R3]** Whether a model is built before the services (last section) | - |
| 17 | **[R4]** R: how recent the block that starts a channel must be (proposed: 10 minutes back, 1 minute ahead) | None (new) |
| 18 | **[R4]** Whether a set with a change pending may start a channel, as the set in office (proposed: yes) | - |
| 19 | **[R4]** Whether a channel may be created at an older set when the changes from it to a set that signed a recent block are given (proposed: yes; it rescues a message addressed to a channel nobody made in time) | - |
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

## How this is proven before services are written [R3]

Three reviews each found a way to lose funds with honest producers. A
fourth reading will not settle it. PROPOSED: the rules are written ONCE
as pure code and run against adversaries before any service exists.

| | |
|---|---|
| What | A crate `relay-model` (PROPOSED name) with no chain in it. (1) relay's rules as functions over plain state: `create_channel`, `update_auth`, `post`, `take`, `void`, `notify`, `send`, the two tables. (2) A value-holding service over it: lock on send, mint on receive, burn on return, release on receive or on a notice, keyed by lane. (3) Several chains, each with a line of producer sets with keys |
| The same code the service runs | As `merkle_core::handler` is the merkle service's logic behind a small trait, relay's service would call these functions over its tables. The model is then not a description of the service but its core; the service adds storage and the claim check |
| Adversaries, chosen at random each step | False channels (any set, any claimed id); sibling chains (the same producers and ids, two histories); retired keys used inside W and after it; `updateAuth` posted late, or never; two channels of one chain on one or both sides; posts reordered, replayed, and posted on every chain and channel that will take the bytes; voids posted anywhere, before and after expiry; notices replayed and re-emitted; clocks apart by up to the margin; a chain going BFT, crash-tolerant, BFT |
| The invariant | For each asset and lane with no leaked set inside its window: what is locked at the origin equals what is wrapped on the lane plus what is in flight; no message is both taken and refunded; no message is taken on two channels or two chains; every unit is in exactly one of: held, in flight, wrapped. And for a lane WITH a leaked set: the loss is within that lane and its channel's unposted messages, and no other lane's numbers move |
| How it is run | Seeded random walks, thousands of steps, the seed printed on a failure so that it replays; and each of the faults A to J and 1 to 11 written first as a fixed scenario that must FAIL on the rule as it was and pass on the rule as it is. As the bridge's core model is run today |
| What it does not prove | The proofs themselves (`verify-rly`: signatures, headers, paths): in the model a claim is true or false by the adversary's power (which keys it holds), not by bytes. That part is head's code, unchanged and tested. Nor the host and the browser |
| What it costs to build first | The rules are about ten functions and five tables; the value service a hundred lines; the adversary and the invariant are the larger half. My estimate: on the order of 1,500 lines of Rust and its scenarios, built before steps 3 to 8 of the order above and replacing none of them: step 5's service code becomes a thin layer over it. Steps 1 and 2 do not wait for it. Every later change to a rule is then made in the model first |

### The model, after the third review [R4]

As first described it would have missed about half of the faults found:
those were STUCK funds, which "every unit is accounted for" does not see,
and faults of the proof layer, which it abstracted away. Added:

| | Added | Why |
|---|---|---|
| a | A LIVENESS invariant beside safety: at the end of any run, an honest carrier that holds every proof and has enough time brings every unit in flight to wrapped or refunded | C, E, the swallowed message of F, G, H, review-2 point 4 and point 10 were all funds that could go nowhere |
| b | The proof layer is modelled, not assumed: for each block, which set's keys prove it and at what time by the sender's clock; a proof is what an adversary can build from the keys it holds and the blocks that exist | C and review-2 point 3 came from exactly that |
| c | The leaked-key condition in ABSOLUTE terms, not by the rule's own window: keys that leak later than life + void window + margin after their set was replaced, by the sending chain's clock, change nothing on a channel that has been advanced | Stated by the rule's own window, the invariant would pass whatever the window was |
| d | EXHAUSTIVE search of a small world beside the random walks: three chains, two producer sets each, two messages, sequences and body hashes from a set of two | Most faults are six to eight exact steps; B and F need a sequence and a body that match across chains, which random draws do not produce |
| e | The writer of a chain's own table of its consensus modelled block by block, with changes pending and a change beginning in the first block of a new consensus | G and review-2 point 5 |
| f | The BRIDGE's own core run over the model, not a stand-in for it | Review-2 point 2 was a fault in how the bridge keys, not in relay |

**The cost, estimated again.** Relay's rules as pure functions (about 600
lines); the proof layer (400); the table writer (150); the adversary and
the random walks (600); the exhaustive explorer with its state hashing
and bounds (500); the two invariants (400); a fixed scenario for each of
the roughly 25 faults of three reviews (1,000); the adapter that runs the
bridge's core over it (300, and it needs the bridge's core to be callable
with no chain, which is its builder's to confirm). ABOUT 4,000 LINES,
against the 1,500 first said. Two things are not known until it is tried
and are not estimated: how deep the exhaustive search can go in a
tolerable time in that small world, and how much of the bridge's core
runs unchanged over it. The order is unchanged: before steps 3 to 8,
replacing none of them; steps 1 and 2 do not wait.

## What this note did not establish

- The bridge's internals (its interface only).
- The cost of a post for more than one producer (estimated above).
- `transact`'s objective `onBlock` callback in use: read in the header,
  not run; what it costs a block is not measured.
- Whether W shorter than a message's life is acceptable to anybody: it
  leaves messages that neither arrive nor return.
