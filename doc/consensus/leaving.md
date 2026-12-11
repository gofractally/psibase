# Leaving: how a producer stops

A node that is stopped cleanly (a signal, the admin `shutdown` call, a stop
at a block) ends between blocks and tells the other producers it is going.
A node that stops because it cannot go on (no room, a consensus failure) or
is killed does neither; the ordinary timeouts cover it. This file is the
definition both nodes implement. The message's vectors are in
`vectors/leaving.json`.

## 1. The last block

A node that is the leader when it is told to stop:

1. If the block it has open contains at least one transaction, it finishes
   that block now, by the same code as its block timer. A transaction the
   node has answered "applied" is therefore in a block. An open block with
   no transaction is abandoned.
2. It hands the leave message (below) to its routing, if it has one to
   send.
3. It starts no other block. The finished block goes to its peers the
   ordinary way. The node keeps its links until, for every ready peer, the
   peer has been sent its head, nothing is being written to it, and no
   message waits for it to have the head; or for 2 seconds, whichever is
   first.
4. It closes its links with the close code `shutdown`.

A second SIGTERM or SIGINT while the node is stopping does nothing: it
does not cut the stop short and does not kill the node. The stop is
bounded without it: step 3 by 2 seconds (`LAST_BLOCK_LIMIT`), and closing
the links and stopping the node's subsystems by 2 seconds more
(`SHUTDOWN_LIMIT`; both in `psinode/src/run.rs`).

Without the leave message this changes nothing on the wire.

## 2. The leave message

```
LeaveMessage {
    term:     TermNum
    producer: AccountNumber
    head:     Checksum256
    signer:   Claim
}
```

Native type **46**, sent inside a `SignedMessage` like the other messages of
a producer: the signature is over the type byte and the message's bytes. Its
log text is `leave: term=T producer=P head=H`, `H` in upper-case hex. It is
used the same way under CFT and BFT.

A node that does not know type 46 ignores the frame and keeps the
connection, and does not forward an envelope that holds one (the C++ node
before it knew the type logs `Wrong message type` for it). So there is no
activation: a network of old and new nodes works, and a node the message
does not reach waits out its timeout as before.

### Sending

A node that stops cleanly sends it when and only when it is the leader and
its head is a block it produced itself in its current term (the block it
just finished, or an earlier one when its open block was empty):

- `term`: its current term;
- `producer`: its name;
- `head`: the id of its head.

One message for each of its keys, as for its other signed messages. A leader
that has produced no block in its term sends none.

**BFT: only while a quorum stays connected.** A BFT leader sends the leave
only if the producers that stay and that it is connected to are enough for
a view change (section 3). Otherwise it sends nothing and just stops; it
says so in its log.

It travels as a prepare or a commit does: one `RoutingEnvelope` for each
producer the node has a route to, and each node on the way passes it to the
next only when that next node has been sent the block `head`. A node
forwards an envelope with a leave message if the signature verifies against
the block `head` (below) and otherwise drops it.

### Receiving

The signature is verified against the block `msg.head`, with the producer
`msg.producer`, as a prepare's is against its block. A message for a block
the receiver does not have is dropped: nothing is kept for later, the
routing has already put the message behind the block.

The receiver then acts if and only if all of these hold:

- `msg.term` equals its current term;
- the header of `msg.head` has `producer == msg.producer` and
  `term == msg.term`;
- `msg.producer` is not the receiver;
- the receiver is a producer and a follower.

Anything else is dropped silently, and the peer is not disconnected.

**CFT.** If the election timer is running, its expiry in progress is brought
forward to a time uniformly distributed in [now, now + 250 ms], unless it
would expire sooner anyway. The timer's own duration is not changed:
whatever restarts the timer afterwards (a block header of the term, a vote
granted) restarts it with the time it had, and the leave is forgotten. When
the expiry that was brought forward comes, the handler does what it does
for any expiry, except that it does not increase the adaptive timeout:
nothing was slow.

**BFT.** If the producers that stay and that the receiver is connected to
are enough for a view change (section 3), the receiver does
`set_view(skip_advanced_leaders(current_term + 1))` at once, announcing its
view and with its timers as `set_view` always leaves them. `set_view` does
nothing if the view has already moved. If they are not enough, the receiver
does nothing but say so in its log: its view timer covers a leader that is
gone, as it does when no leave comes.

A second copy of a leave does nothing more: the term has moved, or the
expiry is already as early.

### What it cannot do

The message is acted on only in the term its signer produced a block in,
and only by a node that has that block: only the leader of the current term
can cause it. The worst a leader can do with it is give up a term it holds,
which it can do anyway by going silent.

A copy can be sent again by anyone who has it, while the term lasts. Under
CFT a leader that comes back does so as a follower, and the term is over
with the next election. Under BFT a leader that comes back in the same view
can lead it again, and a copy sent then moves the view once more: one view
change, the cost of a leader that did leave.

## 3. BFT: a leave moves a view only while a quorum is connected

Decided 2026-12-10 for
[issue 2479](https://github.com/gofractally/psibase/issues/2479).

**A view is never lowered.** Nothing here lowers one, and nothing may: a
producer that went back to a view could sign in it twice. The rule only
keeps a producer from going *forward* alone.

**Why.** A producer saves its view before it announces it, and prepares and
commits only blocks of its own view. A leave moves every producer it
reaches. If it reaches fewer than a third of them, the rest never follow
(a producer adopts a higher view only when more than a third announce it),
and those it reached sign nothing until the others' next view change. That
is what an orderly stop of a whole network did: the leader stopped while
one other producer was up, that producer alone moved and saved the view,
and after the start the network ran with one signer fewer. Not moving is
always safe.

**The rule.** For a leave of the producer L, a node (the sender L itself,
or a receiver) counts, in each BFT producer set it has (the current one,
and the next one during a change of the producers):

- the producers of the set other than L
- that are the node itself or that the node has a route to.

The leave is sent, or acted on, only if in every such set the count is at
least the set's quorum, `n * 2 / 3 + 1`: the producers that stay must be
able to make the view change without L. So with seven producers a leave
moves the view while five that stay are connected; with four, while all
three others are.

**The measure is the routes**, not the links and not the table of views. A
leave goes out as one envelope for each producer the sender has a route
to, so the producers with a route are the ones a leave reaches, through
relays too; a route goes when the link it used goes. (The view timer's own
condition, `increase_view`, counts producers last known at a view not below
the node's. That table keeps what a producer said before it went down, so
it does not say who is there now.)

What the count cannot know is whether the others received the leave. Two
nodes that count differently for a moment (a route not withdrawn yet) at
worst leave fewer than a third in the higher view; they are then in the
case below, as after a partition.

**A producer ahead of the network.** The same end state still comes from a
producer that was cut off until its own timer moved its view: it comes back
above the view the network commits in. It cannot go back. It rejoins when
the others come to its view or pass it, at their next view change. Until
then it says so:

- one warning when it begins: `This producer is in term T and the network
  commits blocks of term C (from block N on): it can prepare and commit
  nothing until the other producers come to its term, at their next view
  change. A term is never lowered`; one line when it ends;
- the node's status (`/native/admin/rs/status` on the Rust node) has
  `"termAhead": {"term": T, "committedTerm": C, "since": N}`, and
  `"termAhead": null` otherwise.

It is said when two blocks above the head the producer had when it took
its view are irreversible with a lower term (`since` is the first of
them). One block is not enough: a block the old leader made as the view
changed can still become irreversible.

**CFT has no such state.** A follower that a leave moved to an election
alone raises its term too, but any message of a higher term brings the
others to it: the cost is one election after the start, and nobody is left
out. CFT is unchanged.

**For the C++ node** (`libraries/net/include/psibase/bft.hpp`): `on_leave`
calls `set_view` only under the count above (`is_reachable(producer)` of
the routing for each producer of `active_producers[0]` and, if BFT,
`active_producers[1]`, leaving out `msg.producer`, counting `self`); the
stop path sends the leave under the same count with L = `self`. The C++
node has the status member and both log lines too. No message and no rule of
a block changes, and nodes with and without the rule work together: a node
without it moves as before.

## Tests

- C++: `libraries/net/test/test_vectors.cpp` (`leaving vectors: the leave
  message`), `test_cft_consensus.cpp` and `test_bft_consensus.cpp` (`a leader
  that leaves is replaced at once`), and against a running node
  `psinode_test_clean_stop`.
- C++, section 3: `libraries/net/test/test_bft_consensus.cpp`, the cases
  tagged `[leave]`: `a leave moves a producer only while it is connected to
  a quorum` (four producers; ignored with 1 and 2 of 3 connected, acted on
  with 3), `a leader that stops when one producer is left does not move it`
  (seven that keep their records, stopped one by one, started again: one
  term, nobody ahead), `a leader that leaves a quorum behind is replaced at
  once` (six of seven up), and `a producer ahead of the network says so and
  rejoins at the next view change` (the status member and the log lines).
- Rust, section 3: `rust/node/psinode/tests/leaving.rs`
  (`bft_a_leave_moves_the_view`: ignored with 1 and 2 of 3 connected, acted
  on with 3) and `consensus_sim`:
  `bft_a_leader_that_stops_when_one_producer_is_left_does_not_move_it`
  (seven, stopped one by one, started again: one term, all sign),
  `bft_a_leader_that_leaves_a_quorum_behind_is_replaced_at_once` (six of
  seven up), and
  `bft_a_producer_ahead_of_the_network_says_so_and_rejoins_at_the_next_view_change`;
  on real nodes, the phase `stopall` of
  `rust/node/psinode/live/delta_attest_live.py` (ctest
  `rust-node-live-delta-attest`).
- Rust: `rust/node/psinode/tests/leaving.rs` (the receiver),
  `rust/node/psinode-net/tests/golden.rs`
  (`the_leave_message_is_as_the_vectors_say`), and against a running node
  `rust-node-clean-stop` (`programs/psinode/tests/test_clean_stop.py`).

## Vectors

`vectors/leaving.json`: one leave message made with a fixed key: the frame,
its fields, the bytes that are signed and their SHA-256, the signer and the
signature (`verify-k1`: ECDSA over secp256k1 of the SHA-256, `r || s`), and
the frame inside a routing envelope to the producer `envelopeTo`.
