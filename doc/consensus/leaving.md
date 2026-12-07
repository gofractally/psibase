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

**BFT.** The receiver does `set_view(skip_advanced_leaders(current_term + 1))`
at once, announcing its view and with its timers as `set_view` always
leaves them. `set_view` does nothing if the view has already moved.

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

## Tests

- C++: `libraries/net/test/test_vectors.cpp` (`leaving vectors: the leave
  message`), `test_cft_consensus.cpp` and `test_bft_consensus.cpp` (`a leader
  that leaves is replaced at once`), and against a running node
  `psinode_test_clean_stop`.
- Rust: `rust/node/psinode/tests/leaving.rs` (the receiver),
  `rust/node/psinode-net/tests/golden.rs`
  (`the_leave_message_is_as_the_vectors_say`), and against a running node
  `rust-node-clean-stop` (`programs/psinode/tests/test_clean_stop.py`).

## Vectors

`vectors/leaving.json`: one leave message made with a fixed key: the frame,
its fields, the bytes that are signed and their SHA-256, the signer and the
signature (`verify-k1`: ECDSA over secp256k1 of the SHA-256, `r || s`), and
the frame inside a routing envelope to the producer `envelopeTo`.
