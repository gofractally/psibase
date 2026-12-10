# Relay as channels, updateAuth and post: design note (revision 12)

gofractally/psibase#2448. A NOTE ONLY: nothing here is built. Branch
`claude/relay-channel-design`, from head `5c351c479a`, written against
the code on head (`packages/user/Relay`, `packages/user/Merkle`).

This is the current rules only, as one read. How they came
about is a short table at the end. PROPOSED marks a line that is mine and
not the owner's word or a decision of his.

## The owner's words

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
- "channel keeps all producer sets that are valid within the window of
  considering messages... not just the head."
- "allow the one-signature link and mark the channel as resting on one
  producer's word... yes"
- "if we keep the hash of every producer set change; then any attempt to
  create a new channel with a producer set will see that it already
  exists"
- "if the producer set change has a timestamp in it somewhere, we only
  allow people to register valid current sets"
- "not worried about false chain, that is BFT failure. the real issue is
  registering a newer set without linking it to the older existing set...
  there is a race every time the producer set changes for someone to
  create a new channel or extend an existing. now if the new producer set
  proofs include some pointer to the last ones that enable us to look to
  see if we already know the prior ones, then that partially closes the
  issue... but if update auth is lazy and there are 2 producer set
  changes, then the issue remains... The rule has to be that a producer
  set change that can link to an existing one nullifies the newer one,
  and clients need to check all producer sets in the active window before
  creating a new channel"

- "there is no chain id... only producer sets that link to each other
  indexed by their hash which is mingled with the chain id... all info
  that must be available and inseparable from the light proofs... such
  that two chains with the same producers generate different proofs."
  And a minute later: "I suppose in practice each chain's producers would
  pick different private keys and not share...so chain id need not be
  woven in".

## Scope

**A false chain is out of scope: "that is BFT failure".** So is a
deciding share of a retired set's keys in the wrong hands. The design
must be right with HONEST producers who keep to the one requirement on
them (a producer never uses the same key on two chains): several
channels of one chain, lazy updates, producer changes while messages are
in flight, anybody posting anything true anywhere. A section near the end
lists which rules exist only against a false chain or leaked keys, so
that the owner can drop them; none is dropped here.

## There is no chain id

"there is no chain id... only producer sets that link to each other
indexed by their hash"; and "each chain's producers would pick different
private keys and not share...so chain id need not be woven in".

- A channel is a line of producer-set hashes. It is indexed by the hash
  of the set alone.
- **The exact bytes:** `H(C) = sha256(pssz(C))` for the `Consensus` C in
  office: its `data` (the producers, their keys, the algorithm), its
  `services`, its `wasmConfig`, and what else `Consensus` holds
  (`rust/psibase/src/block.rs`). THE PENDING HALF IS EXCLUDED: not the
  `JointConsensus`, and so not a header's `consensusState` (which hashes
  {current, next}). A proof carries the `JointConsensus` bytes;
  `verify-rly` checks that they hash to the header's `consensusState` and
  names `H(current)`.
- `createChannel`, `updateAuth` and `post` take no chain id. The envelope
  carries none. What names the two chains in a message is three H's:
  THE VIEW (the receiver's set as the sender holds it now) and
  `fromStart` (the set of the receiver at which the sender's channel of
  it began) name the RECEIVER and the sender's channel of it; `toChannel`
  (the set of the sender at which the receiver's channel of it began)
  names the SENDER's line and the receiver's channel of it.
- A label for display is the PROVEN NAME only (`setName`). Nothing a
  caller states names a chain.
- No native change is asked for.

**What makes this sound is a requirement on producers, stated in the
limits: a producer never uses the same key on two chains.** From the
code: on head nothing in a proof names its chain. A commit signs {block
id, producer, signer}; a block id is the hash of a header whose members
are `previous`, the number, the time, the producer, the term,
`commitNum`, `consensusState` and the roots; a merkle leaf is (emitter,
key, value); the range-root leaf is (`merkle`, the checkpoint's number,
the root). So two chains with the same producers and keys have the same
H, and a proof of one verifies on a channel of the other. By the owner's
word that case is out of scope, like a false chain; no machinery is
added against it.

**The message's key on head names a chain** (`message_key(toChain, seq)`:
the pssz of the receiving chain's id and the sequence). PROPOSED: the key
is the SEQUENCE alone (8 bytes): with one counter for each sending relay
it names one message, and a carrier finds a message by its number.

## What a channel is, restated (revision 9)

Stated again by the owner on 2026-12-10, on the question of whether this
chain's producers must choose "the real" channel of a network (the
endorsement step on head; `ENDORSE.md` on `claude/relay-portal`):

1. **A channel is not defined from the origin.** It is the set of
   producers proven in office on the day it was registered, and every
   change of that set from then on. Proofs older than that day say nothing
   about its state and are not asked for. Only new changes are tracked.
2. **Tracing back has ONE purpose:** to find that a registration is a
   later state of a channel this chain already holds. That nobody brought
   an update here does not make a new channel: it is the old one, further
   along. In principle the trace goes back only as far as the heads of the
   channels held, never to the origin for its own sake.

What follows from it, with the rest of this note:

| | |
|---|---|
| There is no "real" channel of a network, and nobody chooses one | No endorsement, by producers or anyone. Head's `endorse` and the bridge's "only the endorsed channel" have no place in this design: they are interim (see "What goes") |
| A line signed with a retired set's keys | Is simply another channel. It passed the one test there is (a set in office, by a recent block it committed). What it can take is what was sent through it: the bridge's pools and wrapped forms are per lane ("What the bridge must change") |
| Which channel a sender uses | The one that holds the set the address the sender typed says is in office now: that domain's own word, read at the time of sending ("The client's rule"). A false line does not hold that set |
| The chain id | Still absent. Nothing here needs it |

**What this settles among the decisions below.**

- Decision 2: a registration that links to a channel held "is that
  channel". So the younger is never dead and never a second channel: the
  merge. The mechanics of the merge (the alias, nothing moved) stay as
  proposed.
- The scope line "a false chain is out of scope" stands, and is now said
  from the other side as well: no rule exists to tell a false line from a
  true one, because a channel never claimed to be the chain.
- A channel is never created at an older set (decided, revision 10
  below).

## A registration: in office now, and no change skipped (revision 10)

The ruling: a channel cannot be created with a set that is not in office
when the channel is created, AND a change of producers cannot be skipped
to present a later state of a channel as a new one.

**1. No channel at an older set (decided).** The row of `createChannel`
that created a channel at an older set with the changes to the present
(the "rescue", proposed in revision 6) is removed. What the users of a
stale channel do instead: the channel is FOLLOWED FORWARD by its changes.
A change was signed when it happened and does not expire, so anyone can
bring a channel from the set it holds to the present with `updateAuth`,
whenever. A message addressed to a set that no channel here ever held has
no channel to arrive on: it expires and is voided at its origin when a
channel reaches it, or is lost with the channel that never came. A channel
nobody follows forward does nothing meanwhile: it can post nothing new.
It is never dead: whenever its changes are brought, it goes on, and if
that carries it into a newer channel it is merged with it (point 7).

**2. Showing that nothing was skipped: the walk back (THE RULE, the
owner's).** "Consider you have 10 channels with different head dates...
you only walk back to the first producer set before the oldest head date,
by which time you rule out that any existing channels can be connected...
no need to go to genesis ever."

A HEAD DATE is when the set a channel holds as its head took office, by
the other chain's clock: the time of the block that ended the change into
it (a channel stores it already: "when its held term is known to have
begun"). D is the OLDEST head date among the channels held here.

A registration carries:

- a recent block committed by the set S it registers (S is in office now:
  as before);
- the other chain's changes of producers BACKWARD from S, contiguous and
  hash-linked: each change's starting header commits to {the set before,
  the set after} (`consensusState`, "Does a change's proof point at the
  set before it?"), and is verified forward from the set before, as
  `check_change` does today. Relay computes the hash of every set on the
  path.

The walk ends, and relay decides, at the first of:

| Where the walk arrives | What it is |
|---|---|
| The set a channel here holds as its head (S itself, or a set on the path) | THAT CHANNEL'S UPDATE. The changes from there to S are applied to it (`updateAuth`) and its id is answered. It is never a new channel |
| The first set that took office BEFORE D (the change into it ended before D) | NEW. Every head held here took office at D or later; a head on this line would be a set on the path, and none was. So no channel held can be connected to this line. A channel is created at S |

A path that stops anywhere else is refused: "the changes do not reach far
enough back".

**3. What it costs, and what follows.**

- The cost is set by how often the REGISTERING network changed producers
  since D. Nobody's first block sets it.
- A network whose current set took office before D carries one change:
  the one that brought that set in, which is what shows when it took
  office. Its history before that is not asked for.
- With no channel held at all there is no D, and a registration carries
  nothing but its recent block.
- The first block is reached only by a network YOUNGER than D: it has no
  set that took office before D, so the walk is its whole history, which
  is short by the same fact. That is a consequence of the rule, not a
  third case of it: the first block is simply where such a path has no
  change before it.
- D compares times of different networks, each by its own clock (point 5).

**4. No bound by the window: every channel held counts (decided,
revision 12).** Revisions 10 and 11 carried a refinement: count only
channels that are live (head in office, or out of office less than the
window W), and let the walk stop at the first set that took office before
now − W. It was sound only if a channel stale beyond W could never be
followed forward again. THE RULING IS THE OPPOSITE: a stale channel can
be merged later. A stale channel is never dead; anyone may follow it
forward at any time. So ignoring its head would let its own network be
registered a second time while the first can still be revived, which the
rule forbids. The refinement is out. D is the oldest head date among ALL
channels held, as the rule says.

What that costs, plainly: one channel whose head is very old sets D for
every registration. A network whose producers have not changed for years
(its head date is years ago, rightly), or a channel nobody has followed
for years, makes every other network's registration walk back through its
own changes since that date. The cost is each registering network's own
rate of change over that span, never anyone's first block unless the
network is younger than D. Nothing in the design removes a channel, so D
only moves forward when the oldest channel is followed forward. OPEN
whether that needs anything (for example: anyone may follow any channel
forward, so whoever is burdened by an old head can advance it, when the
old head's network has in fact changed since).

**5. The times, and who could lie about them.**

| | |
|---|---|
| Where a time comes from | The header of the block that ENDS a change. `time` is a fixed member of the header's bytes, the block id is the hash of those bytes, and the commits (or, out of a crash-tolerant set, the producer's block signature) sign the id. So the time of a change is signed by the sets that made it. A registrant cannot alter it |
| Whose clock | The other chain's, for every change. "now" in (ii) is THIS chain's block time. The two are tied only at the present, by the recent block (within R). A past time is the other chain's word |
| A registrant lying | Cannot: it has no signature to give for another time |
| A network's producers backdating the end of a change, to have a later state of a live channel taken as new | They would have to do it when the change happens, before anybody is deceived, and it is a fault of a deciding share of that network's producers: out of scope, as a false chain is. What it gets them is a second channel of their own network |
| A network whose clock ran wrong in the past | Its changes may look older or newer than they were. Older: a channel held is missed and a second channel is made (point 7). Newer: the walk is longer than needed. OPEN whether anything more is wanted |
| D is of ANOTHER network's clock | D is the least of the head dates held, each by its own network's clock, and is compared with the registering network's times. The link that must not be missed is with a head on the registering network's OWN line, and that head's date is by the same clock as the path. D is never later than that head's date (it is the least of all), so the path always covers it, whatever any other network's clock says. A wrong or hostile clock elsewhere can only make D EARLIER: more work for everybody, never a missed link. |

**6. Cases.**

| Case | What happens |
|---|---|
| Two channels here hold the SAME set as head | Cannot be created so: a registration of a set that a channel holds is that channel (the first row of the rule, and `createChannel`'s own first rule). It can only arise when a stale channel is followed forward into a set where a newer channel started: point 7 |
| The same set on two different networks | Excluded by the one requirement on producers (a key is never used on two chains): the hash of a set covers its keys |
| A network whose current set took office before D | The path is one change: the one INTO its set (kept by its nodes for good), whose end is older than D. A constant cost |
| A network whose set never changed for years, HELD here | Its head date is years old and is D for everyone. Under the rule as it stands every other registration walks back to before that date: point 4 |
| A network younger than D | The path runs to its first block: a consequence, point 3 |
| The path passes a set that is on a channel's LIST but not its head, and never reaches that head | The line parted from that channel's line after that set: two different sets followed one set. That is a line signed with a retired set's keys. It is another channel (the restatement above): created. PROPOSED; refusing it is the alternative |
| A change is pending on the other chain (two sets in office) | S is registered as the set in office (decision 5); the walk is the same |
| A set that recurs | The path may meet a head's hash at an earlier term of the same set. It is still that channel's line: row (i), by the rules of "A set that recurs" |
| Many changes inside W | The path is long. A network that changes producers very often may not fit one transaction's proofs. OPEN: a registration built up over several transactions, or a cap on how often a set may change that the design states |

**7. The merge stays (decided, revision 12): a stale channel can be
merged later.** No channel is ever dead. A channel that went stale, for
however long, is followed forward by its changes whenever somebody brings
them, and if that carries it into the starting set of a newer channel of
the same line, the two are one: the merge of "Linking" below, with the
newer as an alias of the older. The alias machinery is part of the design.

When can a newer channel of the same line exist at all, given that a
registration walks back before D and would have found the older one?

- The older channel's network kept a wrong clock for a time (point 5):
  its changes looked older than D, the walk stopped short of the older
  channel's head, and a second channel was made.
- Two registrations of one network were made before any channel existed
  that either could find: not possible in one chain's order of
  transactions (the second finds the first), noted so the model shows it.
- Nothing else is known. So under the full rule a merge is rare, and it is
  what makes the first case harmless instead of a second channel for good.

**What a merge does to the books of a service that keeps them per
channel (the bridge).** As "Linking" below has it, and unchanged by this
revision: the merge moves nothing. Posted and voided entries stay under
the channel a message was addressed to; the alias goes on being a lane
(`send` on the alias stamps the alias's starting set); each wrapped form
returns to the pool of its own lane on the other chain. So a service that
keys its books by lane has two sets of books for one network after a
merge, both good, and needs to do nothing for funds to be safe. STILL
OPEN (decision 9): whether and how the bridge folds the two wrapped forms
and the two pools into one, which takes a message between the two
bridges and is not relay's to do.

**8. The client's rule after this.** "The client's rule" below asked a
client to read the other chain's sets for the window and extend rather
than create. That is now what a registration MUST carry, and relay
checks it: the client reads the oldest head date among this chain's
channels (D), fetches the other chain's changes since then (and the one
before) from that chain's own table and its node's records, and sends them with the recent
block. A client that sends too few is refused in words that say how far
back to go.

## Words

| | |
|---|---|
| Set | A chain's `Consensus` (its producers, their keys, its algorithm, its verify services). ONE hash of it is used everywhere: H = `sha256(pssz(Consensus))`, the pending half excluded. (Head's `settled()`, the hash of a `JointConsensus` with nothing pending, goes) |
| Channel | On this chain, a line of sets of another chain: a starting set and every change since. Its id is its starting H. (Head's `channel_id` hashes a chain id with it; that goes) |
| The window | The time in which a message may still be posted or voided: message life + void window + clock margin (22 + 7 + 1 days on head's numbers, which are the owner's), counted from the END of a change on the other chain (the time of the block that ended it) |
| Lane | The pair (this chain's channel of the other chain, the other chain's channel of this chain). Value is keyed by lane, on both chains |
| This chain's own table | Every `Consensus` this chain itself has had, by hash, with the time it was replaced |

## The calls

### `createChannel(starting set, proof [, changes])`

| | |
|---|---|
| The proof | ONE RECENT BLOCK of the other chain committed by the starting set: its header and that set's commits for it (or for a later block, with the headers between): the block proof of `claude/relay-recent-proof` (`check_final`), with no event root asked. "we only allow people to register valid current sets" |
| Recent | The header's time within R of this chain's block time. PROPOSED R: 10 minutes back, 1 minute ahead (it must cover a person's whole press across two pages; it must not be the day-long expiry margin, since a set that left office up to R ago can still be registered) |
| From the code | The time IS covered by the commits: a commit signs a hash over the block id (`commit_signing_hash`), and the id is the SHA-256 of the header's bytes as carried, of which `time` is a fixed member. `read_header` does not read it today; it is one more fixed offset |
| A set with a change pending | May be registered, AS THE SET IN OFFICE (the header's `consensusState` then hashes {current, next}; the confirm carries both sets' commits, `check_confirm`). The incoming set is not in office and a pending change can still be replaced. PROPOSED |
| A crash-tolerant set | DECIDED: allowed. There are no commits; the proof is the block's own signature by its producer over the id, as head checks for a change out of such a set (`check_change`). The channel is MARKED as resting on one producer's word, from creation, for good |
| If a channel holds this set now | It is returned. Nothing is created |
| `changes` given, from an EXISTING channel | The changes of producers from that channel's held set to the starting set. That channel is then ADVANCED and returned, and nothing is created (the same as `updateAuth`) |
| A set that is not in office now | REFUSED, with or without changes (decided, revision 10): a channel is created at the set in office and at no other |
| What every creation carries | The other chain's changes BACKWARD from the starting set until a channel's head, a change older than W, or the first block: "A registration: in office now, and no change skipped" |
| Otherwise | A channel is created. It stores its starting set, the time of its starting block (when its held term is known to have begun), and the set as held. For good |
| What a channel can post | Whatever is proven under a set on its list, inside that set's window. NOT "nothing before its starting block": that guards no honest case (a message of the same term from before the starting block is a true message of the same producers), and it would block a filled-in term's messages on a channel first created after it. The owner's "if not genesis this channel cannot prove old message" is then a consequence, not a check: a channel cannot post under sets it has never been given. The starting block's TIME is kept only as when the held term is known to have begun |
| The chain | Not named. The line of sets is the chain, as far as relay knows |

### `updateAuth(channel, changes)` [claim and proof with the transaction]

| | |
|---|---|
| The claim | A new kind, `RelayClaim::Auth`: a chain of changes of producers, naming each set in order with the time each change ended. `verify-rly` checks each change as head does (`check_change`: made final by the set before it; out of a crash-tolerant set, one block signature) |
| relay checks | The chain BEGINS AT A SET ON THE CHANNEL'S LIST (the set held, or any set it keeps), and it ENDS AT A SET ON THE LIST OR PASSES THE SET HELD; otherwise it is refused (a chain that stops at a set the channel does not know cannot say when that set was replaced). It need not begin at the set held: after a change of producers many clients send the same update at once, and all but the first would otherwise fail whole |
| Stores | Every set of the chain that is not on the list is added, with the time its change ended. AN ADVANCE: a change out of the set held that ended AFTER the channel's held term began (below) moves the channel on, and the last set of the chain becomes the set held. A FILL-IN: everything else adds sets and moves nothing. A set stays on the list while the end of its term is inside the window, then is dropped. DECIDED: "channel keeps all producer sets that are valid within the window of considering messages... not just the head" |
| When the held term began | Kept with the channel: the end time of the change that brought it to the set it holds, or the time of its starting block if it has not moved since it was created |
| The time kept for a set | The end of its term: when it was replaced. For a set that has been in office more than once, the LATEST end ever proven for that H. A fill-in never lowers it |
| A change out of a crash-tolerant set | DECIDED: followed, and the channel marked for good |
| **Linking** | If a set the update adds or reaches is the STARTING set of a younger channel, the younger is nullified in favour of this one: see [Linking](#linking-a-change-that-reaches-a-younger-channel) |
| Who | Anyone |

**Why a channel keeps sets it has replaced** (from the code). A leaf's
proof ends in ONE block: its own, or its range's checkpoint block (at
most one range later, plus at most 254 headers to a block with commits),
and those commits are of the set in office THERE. A later block cannot
stand in for it: a range holds an earlier range's root only if every
range between had an event of its own, and then the path grows by a range
tree for every range. So a message sent under set k can be posted only
against set k (or k+1, if it fell just before the change), and after a
change every message in flight would be lost if only the current set
were taken. The window is exactly as long as such a message can still be
posted or voided.

### A set that recurs

A chain may make a change and undo it: sets k1, k2, k3 with H(k1) =
H(k3) (a producer added and removed again). Nothing in a header or a
change tells the first term of that set from the second: a `Consensus`
has no counter in it, and a change's proof names the set it leaves by
content only. So a channel resting at k1 "holds the current set", and
anybody may truthfully prove the change k3 → k4 from it. The channel
then never held k2, and every message emitted under k2 could be neither
posted nor voided.

**What closes it, PROPOSED: the rules of `updateAuth` above.** A chain
of changes that begins and ends at sets already on the list (k1 → k2 →
k3, which begins and ends at the same H) is accepted as a FILL-IN and
adds k2, with the time its term ended. An honest carrier that holds a
message emitted under k2 gives that chain with it, and the message is
postable or voidable inside its window, also after the channel has gone
on to k4. Nothing is stranded, and no native change is needed.

Three rules keep it right; each is a way to strand funds or to turn a
channel back if left out:

| Rule | Without it |
|---|---|
| One list entry for an H, whose time is the LATEST end ever proven for it | The set recurs with two end times (t1 when k1 was replaced, t3 when k3 was). Kept at t1, k3's messages fall out of the window as soon as the channel is at k4: neither postable nor voidable. The same rule holds for a chain's own table when a set is replaced a second time |
| A change out of the set held that ENDED before the channel's held term began is a fill-in, never an advance | With the channel holding H as k3, the true change k1 → k2 "begins at the set held and passes it": the channel would go BACKWARDS to k2 and send with a stale view, and anyone could repeat it |
| A chain ends at a set on the list, or passes the set held | k1 → k2 alone, offered to a channel at k5, would add k2 with no time for when k2 was replaced |

- **Channel ids and "holds this set now"** stay by H. A channel created
  in the first term and a creation in the third are the same channel: it
  is returned, and what it missed is filled in on demand.
- **Linking** is by the starting H as before: a channel started at k2 is
  met when the loop is added, and merged then.
- **A chain's own table** is keyed by H. A set in office again is the
  current set again: a view of it is current. A view of k2 is judged by
  when k2 was replaced.

**The two other ways, and why not.**

| | |
|---|---|
| A term named by (H, when it took office), with linking decided only inside a term | From the code, a term's name would be the block that ENDED the change into it (`ProducerChange::ended`: the first block whose `commitNum` is at or past the change's start; the set is in office from the next block), by number or time. A change's proof carries that block for the term it BEGINS. But it does not carry the start of the term it LEAVES; and `createChannel`'s recent block, for a channel started in the middle of a term, carries no term start at all. So two channels of one term cannot be shown to be of one term, and a change out of "the set H" cannot be shown to be out of this term and not a later one with the same H. It does not close the fault alone |
| A chain never installs a `Consensus` whose hash is already in its own table | Closes it at the root and makes every rule here simpler. It is a native rule in both nodes, and it forbids a chain to return to an exact earlier set, which honest producers may want. Not proposed; the owner's to weigh (decision 12) |

### `send(lane, receiving service, on behalf of whom here, on behalf of whom there, body hash, days)`

`lane` is ONE argument: (this chain's channel of the other chain, the
starting set of the other chain's channel of this chain). From it the
sending relay stamps everything that names a chain or a channel, so no
service can mix them:

| Envelope member | Stamped from |
|---|---|
| The view | The set the channel holds now (the receiver's `Consensus` hash as this chain holds it) |
| `fromStart` | The channel's starting set |
| `toChannel` | The starting set given (an H of this chain); relay requires it in this chain's own table |
| Sending service | The caller |
| Sequence | ONE counter for the relay, whatever the destination |
| Expiry | This chain's block time plus the days |

The service states only: the receiving service, the two "on behalf of"
accounts, and the body's hash. The body travels beside the message.

**`send` by a service is refused while this chain cannot prove its own
blocks** (and so is `notify`; the marking of a void never is, see
`void`). A
message sent while the SENDING chain is crash-tolerant has no commits: it
could never be posted and never voided (a void needs the original's
proof), and what was locked for it would be locked for good, with honest
producers. Head's `send` does NOT refuse today (`service/src/lib.rs`: it
checks the destination, the days and the caller, nothing of its own
consensus). PROPOSED: the sending relay reads its own status row, which
it reads already for the time, and refuses `send` while its chain is
crash-tolerant or a change out of a crash-tolerant set is pending. Cost:
one read it already makes; a crash-tolerant chain sends nothing, which is
only saying aloud what was already so. THE OTHER WAY, a marked channel
taking a post on a block's own signature: a crash-tolerant block is not
final when it is signed, so the proof would have to be a LATER block's
signature whose `commitNum` is at or past the message's block, with the
headers between (the form head uses for a change out of such a set);
every message would then rest on one producer's word, and `verify-rly`
gains a second proof path. Not proposed.

### `post(channel, envelope)` [merkle proof with the transaction]

| | |
|---|---|
| The claim | One kind, `RelayClaim::Posted { producers, leaf }`: "this leaf is in a final block of the set `producers`". Proven by the leaf's own block (header, commits, path) or, for an older message, by its range's checkpoint (head's two paths under the same claim) |
| relay checks | `producers` is a set on the channel's list (held now, or replaced inside the window); the leaf is the envelope's; `toChannel` is this channel or an alias of it; the view is in this chain's own table and inside the staleness bound; `fromStart` is in this chain's own table; not expired. |
| One proof, one post | The claim names the leaf. Nothing is cached from a proof and nothing else consults it |
| A second post | Of the same leaf: succeeds and does nothing. Of another leaf under the same sequence: fails (with one counter an honest line never makes two) |
| Stores | Under (channel, sequence): the envelope and whether it was taken. Dropped once the void window after its expiry has ended, unless voided |
| Who | Anyone; no sender check. A transaction is billed to the sender of its first action, so whoever submits pays |

### `take(channel, sequence)` (PROPOSED name)

Called by the envelope's receiving service in its own action, once, until
expiry. relay hands over the envelope AND THE LANE it arrived on
(`toChannel` as addressed, `fromStart`), with the channel's marks. The
service checks the body against the envelope's hash.

### `void(channel, sequence)` and the notice

| | |
|---|---|
| When | After expiry, inside the void window, on the message's `toChannel` |
| `void` ALWAYS SUCCEEDS at marking | It marks the entry voided, kept for good. The notice is a message, and `send` is refused while this chain is crash-tolerant or leaving it; if the void failed with it, a message that expired while THIS chain was crash-tolerant for a whole void window would be neither taken nor voided, and lost. So on a chain that cannot prove its blocks `void` marks and emits NO notice, and `notify` emits it once the chain can prove its blocks again. The refusal applies to `send` by a service and to `notify`, never to the marking |
| A message never posted | `void` takes its envelope and proof as `post` does, with every check of `post` EXCEPT the staleness bound: the view must be in this chain's own table at any age. (A view this chain never had is another chain's message; voiding it would send home a true notice for a message the right chain may have accepted) |
| The notice | An envelope from `relay` back along the same lane: its `toChannel` is the original's `fromStart`, and its `fromStart` is the original's `toChannel` AS ADDRESSED (after a merge: the alias, not the channel it now belongs to), or home matches nothing and never refunds. Posted at home with the FULL check. If home has changed producers meanwhile: `updateAuth` this chain's channel of home, then `notify`, which emits the notice again with the current view and the same two members |
| At home | The sending service matches a notice by (the lane it sent on, sequence, body hash) |
| Not voidable; re-emittable | A notice of a notice would never end; a notice can expire in transit |
| Kept | A voided entry is kept FOR GOOD (as head's `VoidedTable`), with the original's `toChannel` as addressed and its `fromStart`, so that the notice can always be emitted again exactly, also for an entry voided before a merge |
| Who | Anyone |

### `setName(channel, ...)`

A name is proven from the Branding service's merkle event under a
`Posted` claim, as a label: the only label there is. No caller-given
label is stored. On a channel that starts late the event must be emitted after
the start; Branding's `publishName` on head emits again after seven days
or after a change of producers.

### The lookup

`channels()`: every channel here, each with its
starting set and block, the set it holds now, every set on its list with
the time that set's change ended, its aliases, and its marks. It is what
a client reads before it creates ([the client's rule](#the-clients-rule)).

## Linking: a change that reaches a younger channel

"The rule has to be that a producer set change that can link to an
existing one nullifies the newer one."

**When.** `updateAuth` (or `createChannel` given changes) carries channel
X forward, and a set it passes through or arrives at is the
STARTING set of another channel Y. The proven changes
show that Y's line is X's line from that set on. X started earlier: Y is
the newer one.

**"Nullified" must be a merge, or value is stranded.** PROPOSED, for the
owner to confirm:

| | |
|---|---|
| Y's id | Stays for good, as an ALIAS of X. It is never a channel of its own again and can never be created again |
| The line | One line. Where Y is ahead of X (it was advanced further along the same line), X takes over Y's held set and Y's list: otherwise X would send with an older view than this chain already holds, and returns would bounce until somebody repeated the updates. With them it takes Y's "when the held term began": keeping its own older time would let a true earlier change out of a set that recurs count as an advance again |
| The posted and voided entries | THE MERGE MOVES NOTHING: it writes one alias row. Entries stay where they are, under the channel a message was addressed to; a lookup for X reads X's entries and those of its aliases. (A merge that had to move entries could be too large for a transaction, and would then stop X for good.) They cannot meet: sequences are one counter for each sending relay, so a message addressed to X and one addressed to Y have different numbers; and a leaf names one `toChannel`. Two DIFFERENT leaves under one number, one under each, cannot come from one honest line; if ever found, each stays as it is |
| Messages in flight that name Y | Accepted on X: `post`, `take` and `void` take `toChannel` = X or any alias of X |
| Sending on Y's lanes | STILL POSSIBLE: `send` given the alias stamps `fromStart` = Y's starting set (the lane as it was) with X's view. This is what lets value that came in on Y's lanes go home |
| Aliases chain | Y into X, later X into W: resolution is transitive. `take`, the lookup and the event give the channel an alias resolves to in the end |
| How a service is told | Three ways, all three PROPOSED: `take` hands over the lane as addressed and the channel it now belongs to; the lookup lists aliases; and relay emits an event at the merge (alias, channel) |

**What the bridge does, on both chains.** Chain B holds channels X and Y
of chain A; the bridge on B has two wrapped forms of one asset, one for
each lane; the bridge on A has two pools, keyed by `toChannel` = X and
`toChannel` = Y. A learns nothing of the merge: it is B's state.

- **Nothing has to move for funds to be safe.** After the merge each
  wrapped form still returns to its own pool: a return of the Y form is
  sent on Y's lane (the alias), carries `fromStart` = Y's starting set,
  and A releases from the pool of that lane. A's side does not change.
- New sends go to X: the lookup answers X, so A's pages name X. The Y
  form's supply only shrinks.
- **Making the two forms one** is a step of the bridge's own, not of
  relay: B's bridge would tell A's bridge, by a relay message, to fold
  the Y pool into the X pool, and exchange the Y form for the X form one
  for one on B once that message is taken. Until the bridge builds that,
  a user holds two forms of one asset, both good. Not relay's to do, and
  not needed for safety.

**The alternative: the younger simply dead.** Y takes nothing after the
link. What it strands: every message in flight that names Y (neither
posted nor voided: locked at its origin for good); every wrapped unit on
Y's lanes on this chain (no way home); the whole pool of Y's lanes on the
other chain. Everything keyed by Y on both chains, lost to a race anybody
can win at every change of producers.

**(Before revision 10; the older-set creation it speaks of is gone.)** It
was: the younger cannot be "dead" while an older-set channel may be
created. A channel
created at an old set with the changes given (the rescue of
`createChannel`) passes through the starting set of every channel in use
that began after it, and so nullifies them all. Under the merge that is
harmless: they become its aliases and go on working. Under "dead" one
such creation would kill every channel of that chain at once. So the
decision is the merge, or the merge with no rescue.

## The client's rule

"clients need to check all producer sets in the active window before
creating a new channel."

1. Read `channels()` here.
2. Read, from the other chain, its own table for the window: every set it
   has had whose change ended inside the window, in order, to the current
   one.
3. If a channel here holds the current set: use it.
4. Else, if a channel here holds a set that is on that list: EXTEND it,
   with the changes from its held set to the current one, in the same
   transaction as whatever comes next. (If two do, the one that started
   first: extending it merges the other.)
5. Else create, at the current set.

**What relay can and cannot check of this.** It cannot make a creator
show the changes: a recent block names only the set in office (below), so
a bare creation says nothing of what came before, and relay cannot refuse
a creation because some other channel exists. So the client's rule prevents the duplicate when clients
follow it, and the link rule repairs it when one does not, or when two
race.

**R against a first sign-in (for the bridge's builder).** The proof of a
recent block is fetched on the sending chain's page before the other
chain's window opens; then the user may sign in there, perhaps make a
passkey, then approve. Ten minutes can pass. So the flow must let the
window ASK ITS OPENER FOR A FRESH PROOF by message and try again: a
refusal for staleness is an ordinary outcome of the first try, not an
error to show. The same holds for a message's own proof if a change of
producers lands between fetching and posting.

## Does a change's proof point at the set before it?

**Yes, by content.** A change starts at a block whose header carries the
new set and whose `consensusState` is the hash of {current: the old set,
next: {the new set, that block}} (`core/src/change.rs`, from the node).
`check_change` is given the old set and verifies the header against it.
So a proof of the change k → k+1 contains the set k itself.

**Is that enough to "look to see if we already know the prior ones" in
one read?** For ONE change back, yes, IF the creation carries that
change: relay reads the old set's hash from it and looks up whether a
channel holds it. That is exactly the `changes` argument
of `createChannel`, and it then extends instead of creating.

- But a bare creation need not carry it, and relay cannot require it: a
  block of a settled set names only that set (its `consensusState` hashes
  {current} alone), and a chain's first set has no change before it.
- **Two changes behind** (the old channel holds k−1, the chain is at
  k+1): the last change names k, which no channel holds; nothing is
  found. Closing it at creation needs the changes back to k−1, which is
  the client's rule over the whole window. If the client does not, the
  duplicate is made, and it is repaired when the old channel is at last
  carried through k to k+1: the link rule.
- An old channel that rested longer than the window is not on any
  client's list; it is still merged if it is ever advanced.

## This chain's own table

A message names the chain it is for by that chain's own set (the view),
and names channels by starting sets; both are checked against a table of
every `Consensus` this chain has had: by hash, with the time it was
replaced (for a set in office more than once: the latest time, and none
while it is in office again). It records the CURRENT set whenever that
differs from the last row, whatever is pending.

**Who writes it, from the code.** Not an objective end-of-block callback
(one that fails aborts the block, so relay would hold every chain's
liveness, and nobody pays for a call in every block). Not "the service
that makes the change": a `Consensus` changes through at least three
services on head (`producers`; `setcode` when a verify service's code
changes; the wasm configuration), and none of them holds the bytes that
are hashed, which the NODE builds at the end of the block
(`BlockContext.cpp`). PROPOSED: `transact`'s own start-of-block step,
which already runs every block and already holds liveness: when the
status row's `consensusState` differs from the one it last saw, it hashes
the current `Consensus` and writes a row if that changed. Nothing in it
can fail; a quiet block costs one comparison of 32 bytes. Not run.

A chain that installs this late starts its table where it is.

## The staleness bound of a view

`post` takes a view that is the current set of this chain, or one
replaced not longer ago than a bound. The bound cannot be shorter than
message life plus margin (23 days on head's numbers): a message in flight
when THIS chain changes producers carries the replaced view for its whole
life. The void of an original ignores the bound.

## A crash-tolerant set (decided)

Out of a crash-tolerant set there are no commits; the proof is one
producer's block signature (`core/src/change.rs`). Allowed, in
`createChannel` and in `updateAuth`, and the channel is marked as resting
on one producer's word, for good. The mark is in every answer that names
the channel, so that a page says it before a send. While a chain is
crash-tolerant nothing of it can be posted; when it is BFT again the
channel receives again, marked.

## In a browser

The host's rule as landed (`Supervisor/SHARED-TRANSACTION.md`): an action
another app's plugin adds to a shared transaction is signed without a
question only with `add_allowed(.., Once | Standing)`, both of which mean
the user approved in that app's view. `post` needs nobody's approval, so
relay's plugin could say neither truthfully, and a browser refuses an
action added without the word.

So, with no host change: **the receiving service's own action calls
`relay.post` and `relay.take` inside itself.** The transaction is one
action of one app, and relay's plugin attaches the proof as evidence
exactly as `prove_into` and `prove_from` do today. `post` stays a public
action for a carrier. (The other way is a third `Allowed` in the host.)

**Bytes of a post**, paid by whoever submits. Measured on a one-producer
pair: the finality part 713 bytes, the leaf's claim and path 105 + 68,
the envelope 129 on head (about 100 more with the new members).
ESTIMATED from the encodings with that one point: the finality part is
about 570 + 145 n bytes for n producers, both sets during a pending
change, about 190 for each extra header, 32 for each level of the path:
about 2.5 kB at 13 producers. Not measured beyond one.

## What goes, and the claim kinds

| On head | Here |
|---|---|
| `register(chainId, DescentClaim)` | `createChannel` with a recent block |
| `checkpoint`, `accept` | `updateAuth`; `post` and `take` |
| `listen`, `endorse` | Gone: the message names its lane, and no channel is "the" channel of a network (revision 9). Until this design is built, head keeps both, and the token bridge uses one channel of a chain id: an interim rule, not part of this design |
| `void`, `notify`, `setName` | Kept, as above |
| Checkpoint, block-root and listen tables | Gone |
| Claim kinds `Checkpoint`, `Events`, `Block`, `BlockEvents` | One: `Posted` |
| The changes inside a checkpoint claim | `Auth` |
| `Descent` | Gone: there is no chain id for a descent to prove |

## What the bridge must change

| | |
|---|---|
| Keying | By LANE, on both chains. A wrapped token is "token T of lane L"; a pool is of a lane |
| Sending | `send(lane, ...)`; the bridge states the two on-behalf-of accounts (the trustee and beneficiary of the owner's earlier ruling) |
| Receiving | `receive(channel, envelope, body)`: it calls `relay.post` when the proof is with the transaction, then `relay.take`; one action. It keys what it mints by the lane `take` hands over |
| A return | On the lane the asset is on, which may be an alias after a merge |
| A notice | Matched by lane, sequence and body hash |
| After a merge | Nothing required. Folding two wrapped forms into one is a message of its own between the two bridges, if wanted |

## Which rules guard what

False chains and leaked retired keys are out of scope by the owner's
word. Marked here, none dropped.

| Rule | Guards an honest-producer case | Exists only against a false chain or leaked keys |
|---|---|---|
| `send` refused on a crash-tolerant chain | A message that could never be posted or voided | |
| `void` marks even when no notice can be sent | A message expiring while the receiving chain is crash-tolerant | |
| The view, checked against this chain's own table | A third chain that holds a channel of the same sender: it is the one thing that says which chain a message is for | |
| `toChannel`; the lane; `fromStart` | Several channels of one chain, on either side: one message counts once, value returns to the pool it left | |
| The notice has the full check; the void of an original still requires the view in this chain's table | A third chain voiding a message that was for another | |
| One counter for a sending relay | Two destinations sharing numbers | |
| Voided entries kept for good | A notice that expired in transit | |
| A channel keeps replaced sets for the window | Messages in flight at a change | |
| ...and DROPS them when the window ends | | Only this: an honest retired set signs nothing |
| A recent block to create a channel | Channels started from old sets by mistake; duplicates | Also this, partly |
| Linking and merging | The race at every change of producers | |
| The client's rule | The same | |
| The table written every block | A set in office for a few blocks | |
| The staleness bound on a view (that there is an upper bound at all) | | Only this: it limits how long a forged mint on a resting channel can go home |
| A second post of ANOTHER leaf under a sequence fails; an entry "in conflict" at a merge | | Only this |
| The one-producer mark | It says an honest thing: this line once rested on one signature. Decided | |
| A channel's worst lateness, kept and shown (revision 4) | | Only this |
| `updateAuth` begins at a set on the channel's list | Many clients updating at once; a set that recurs | |

## What this revision replaces of revision 4

- **The choice between two channels holding one set** (in-window lateness
  first, then the older): gone. A link merges them, so after it there is
  one; before it, the client extends the older, which makes the link.
- **Worst lateness** as what a page chooses by: no longer part of any
  rule. (If the owner keeps it: it is known only after an update, and
  the page advances the channel itself, so the page must compute the
  lateness its update WILL show, from the change proof in its hand,
  before it chooses.) It is listed above among the rules that exist only against leaked
  keys; whether relay keeps and shows it is the owner's.
- **A lookup by the set a channel holds now only**: replaced by
  `channels()` with every set of the window, which the client's
  rule needs.

## Decided, and still the owner's

| | |
|---|---|
| DECIDED | A channel keeps every set inside the window, from the end of each change on the other chain. A crash-tolerant set is allowed and marked. A producer set change that links to an existing channel nullifies the newer one. Only a current set may be registered. False chains are out of scope. There is no chain id: a channel is a line of producer-set hashes, and producers do not share keys between chains |
| 0b | `send` refused while the sending chain is crash-tolerant (proposed), or a post on a later block's signature |
| 1 | The numbers: message life (1 to 22 days on head), void window (7 days), clock margin (1 day) |
| 2 | SETTLED in substance (revision 9): a registration that links to a channel held is that channel, so "nullified" is the merge and the younger is never dead. The alias mechanics stay proposed |
| 2b | DECIDED (revision 11): a registration walks its changes back to the head of a channel held (then it is that channel's update) or to the first set that took office before the oldest head date among the channels held (then it is new). Open inside it: a clock that ran wrong, a path that parts from a channel's list, a path too long for one transaction |
| 2c | SETTLED (revision 10): no channel is created at an older set. A stale channel is followed forward by its changes |
| 2d | SETTLED (revision 12): a stale channel can be merged later. No channel is ever dead; one followed forward into a newer channel's starting set merges with it, and the alias machinery is part of the design. The window bound on the walk back is therefore out: D is over every channel held |
| 3 | R, how recent the block that starts a channel must be (proposed: 10 minutes back, 1 ahead) |
| 4 | The staleness bound of a view (at least life + margin), or none at all |
| 5 | Whether a set with a change pending may start a channel, as the set in office (proposed: yes) |
| 6 | Who writes a chain's own table (proposed: `transact`'s start-of-block step) |
| 7 | In a browser: the receiving service calls `post` inside its own action (proposed), or a third `Allowed` in the host |
| 8 | Which of the rules marked "only against a false chain or leaked keys" are dropped |
| 9 | Whether the bridge folds two wrapped forms into one after a merge |
| 10 | Whether `setName` stays |
| 11 | Whether the model below is built before the services |
| 12 | A set that recurs: filled in by a chain of changes between sets on the list (proposed), or a native rule that a chain never installs a `Consensus` it has had |

**Decision 12, weighed.** FIVE rules in this note exist only because a
set can recur: the fill-in (a chain accepted between two sets already on
the list); one list entry for an H with the latest end time; the same in
a chain's own table; the moment a channel's held term began, by which an
advance is told from a fill-in; and that a chain must end at a set on the
list. Each was found by a review as a way to strand funds or turn a
channel back, and the model needs a world of its own for them (a chain
with three terms, the first and third the same set and of different
lengths, a message in each). The native alternative is ONE rule in both
nodes: a chain never installs a `Consensus` whose hash is in its own
table. With it every H names one term, all five go, and a term is its H.
Its cost is that producers cannot return to an exact earlier set (the
same producers with the same keys and the same services): they would
have to differ in something, and a `Consensus` has no spare member to
differ by today.

## Order of building

| Step | What | Lands alone? |
|---|---|---|
| 0 | The model (below) | Yes, first |
| 1 | `verify-rly`: `Auth` and `Posted` | Yes |
| 2 | A chain's own table, in `transact` | Yes |
| 3 | The envelope and `send(lane, ...)` | No: the leaf changes |
| 4 | `createChannel`, `updateAuth`, the list of sets, linking and aliases | With 3 |
| 5 | `post`, `take`, the posted table; `void`, the notice | With 3 |
| 6 | `merkle+1`'s answer for one leaf, the carrier, relay's plugin, the lookup | With 3 |
| 7 | The bridge | With 3; its builder's |
| 8 | Removal of what goes | With 3 |

## How this is proven before services are written

Three reviews each found ways to lose funds with honest producers.
PROPOSED: the rules are written once as pure code and run against
adversaries before any service exists; the service then runs the same
functions, as the merkle service runs `merkle_core::handler`.

| | |
|---|---|
| What | relay's rules as functions over plain state, several chains with lines of producer sets, and the BRIDGE'S OWN CORE over it (not a stand-in: one fault was in how the bridge keys) |
| The proof layer | Modelled, not assumed: for each block, which set's keys prove it and at what time by the sender's clock |
| Adversaries | Several channels on either side, merged in both directions and on both chains at once; a rescue channel created under channels in use; many clients sending the same update; creation one step ahead and two steps ahead; lazy and missing `updateAuth`; merges in every order; posts reordered, replayed and tried on every chain and channel; voids anywhere; notices replayed; clocks apart by the margin; changes pending; BFT, crash-tolerant, BFT, on the receiving side for longer than a void window with a message expiring inside it. And, if those rules are kept: false channels and retired keys, with the leaked-key condition in ABSOLUTE terms (keys that leak later than life + void window + margin after their set was replaced change nothing on a channel that has been advanced) |
| Safety | For each asset and lane: locked at the origin = wrapped on the lane + in flight; no message taken twice, on two channels or two chains; none both taken and refunded |
| Liveness | At the end of any run, an honest carrier with every proof and enough time brings every unit in flight to wrapped or refunded. (Most faults found were stuck funds, which safety alone does not see) |
| How | Exhaustive search of a small world (three chains, two sets each and one chain with three terms of which the first and third are the same set and of different lengths, with a message in each of the three, two messages, sequences and bodies from a set of two), since most faults are six to eight exact steps; and seeded random walks. Each fault of the reviews as a fixed scenario that fails on the rule as it was |
| The table writer | Modelled block by block, with changes pending |
| Does not prove | `verify-rly`'s byte checks, the host, the browser |
| Cost | ESTIMATED: about 4,000 lines (rules 600, proof layer 400, table writer 150, adversaries and walks 600, exhaustive explorer 500, invariants 400, scenarios 1,000, bridge adapter 300), plus the merge. Not known until tried: how deep the exhaustive search goes in a tolerable time, and how much of the bridge's core runs with no chain |

## Limits that stand, by design

- **REQUIRED OF PRODUCERS: a producer never uses the same key on two
  chains.** Where a set does (a test chain and a main chain with the
  same keys; a chain started again with the same producers), a message
  of one chain is a message of the other. Exactly what can then happen,
  with honest producers and nobody forging anything:
  - a lock on one chain is posted on a third chain's channel as if it
    were from the other, and mints there (revision 2, fault D);
  - a message for one receiving chain is posted and taken on its sibling
    too, when the two have had the same sets (second review, point 8);
  - a name proven from one chain's Branding event is set on the channel
    that stands for the other (second review, point 7);
  - a change of producers on one is posted to the channel of the other,
    which then follows the wrong chain (found in `check_change` on head,
    which is given headers and a set and nothing of a chain).
  No rule here guards against any of these, by the owner's word.

- **A change of a verify service the receiving chain does not have stops
  the channel.** `updateAuth` is refused (the keys of the new set name a
  service, or a version of one, this chain cannot run: head's
  `require_verifiers`). Once the staleness bound has passed, wrapped
  tokens on that channel's lanes cannot go home.
- **A message neither taken nor voided before the void window ends is
  lost.** As on head.
- A channel posts only under sets it has been given: created late and
  never filled in, it cannot post an old message.
- A crash-tolerant chain sends nothing and nothing of it can be posted.
  A void there is marked and its notice waits for `notify`.

## What this note did not establish

- The bridge's internals (its interface only).
- The cost of a post for more than one producer (estimated above).
- `transact`'s start-of-block step doing this: read, not run.
- That a merge needs no step on the other chain for value: traced by the
  design book's fifth review in both directions and with both sides
  merging; still to be shown by the model.

## History of revisions

| Revision | Tip | What it was |
|---|---|---|
| 1 | `421076ea8a` | The first shape: channels with no proof at creation, `updateAuth`, `post` and `take`, the view as a count and a hash |
| 2 | `22e0434296` | The design book's ten faults (A to J): the message names its channel and its chain; no count in the view; replaced sets kept, because an old leaf is not reachable from a current block; voided kept; one counter; the browser form |
| 3 | `27f41b9b7f`, `bbd929c103` | Its second review (eleven points): the lane as a pair; the window's clock; one hash; `transact` as the table's writer; the owner's decisions on the window and on crash-tolerant sets; the index of sets; the model proposed |
| 4 | `723e661e3a`, `52e55bcc45` | Only a current set may be registered (a recent block); its third review: `send` takes the lane and relay stamps the rest; worst lateness; creation matched on the set held now; a fuller model |
| 5 | `817a8d33c0` | False chains out of scope; a change that links to an existing channel nullifies the newer one, as a merge; the client's rule; the rules marked by what they guard; no chain id anywhere, on the stated requirement that producers do not share keys between chains; the fourth review (`send` on a crash-tolerant chain, the older-set channel and its starting block, a fresh proof on a first sign-in); rewritten as one read |
| 6 | `79dc9b969e` | The fifth review, worked in: a set that recurs (a chain of changes between sets on the list fills in what a channel missed); `updateAuth` from any set on the list; a merge that moves nothing and is transitive, with the older taking the younger's sets where the younger is ahead; the notice's `fromStart` as addressed; the younger cannot be simply dead while a channel may be created at an older set |
| 7 | `d0519228c0` | The sixth review: for a set that recurs, the latest end time kept, a change that ended before the held term began is a fill-in and never an advance, and a chain must end on the list or pass the set held; "nothing before its starting block" dropped as a rule; the count of rules a recurring set costs, against the native alternative |
| 12 | this | 2d settled as the merge: a stale channel can be merged later and is never dead; the window bound on the walk back is removed as unsound; what a merge does to a per-channel service's books is restated, with the folding of two wrapped forms still open |
| 11 | `8e1badf66b` | The walk back by the owner's rule: to a channel's head, or to the first set that took office before the oldest head date held; never to the first block for its own sake. The window bound becomes an optional refinement that is sound only if a stale channel is dead (2d) |
| 10 | `2636c72724` | A registration is of the set in office now and skips no change: no channel at an older set (the rescue removed); the walk back to a channel's head, a change older than W, or the first block, with its attacks; what is left of the link rule |
| 9 | `22a72997e4` | The channel restated: defined by the set in office on the day it was registered, not from the origin; tracing back only to find a channel already held; so no endorsement and no "real" channel. Decision 2 settled as the merge; two new open points (how a registration shows it does not link; whether the older-set rescue stays) |
| 8 | `11482dac18` | The seventh review: `void` always marks, and on a chain that cannot prove its blocks the notice waits for `notify`; at a merge the older channel takes the younger's held-term time with its sets |
