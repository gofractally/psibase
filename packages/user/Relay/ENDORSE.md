# The endorsement step: what it is for, and what removing it takes

A write-up for a decision (gofractally/psibase#2448).

**THE ANSWER (2026-12-10): the step has no place in the design.** A channel
is not "the" channel of a network. It is the set of producers proven in
office on the day it was registered, followed forward; a line signed with
an old key is simply another channel, which can take only what was sent
through it; and the address a sender types picks the channel. That is way
C below, in the form of `CHANNEL-DESIGN.md` revision 9 (branch
`claude/relay-channel-design`), and it is a rebuild of relay's channels
and of the bridge's books that is not started.

**UNTIL THEN, INTERIM (way B below, built on this branch):** the first
channel of a chain id whose producers are not crash-tolerant is the one
used, from the block of its registration, with no producers' action.
`endorse` stays only for a chain whose first channel did not qualify. The
words for a page: "The first connection to a network is the one used."
This is a rule for test networks, taken knowing what it gives up (the
section "What a hostile person can do"), and it goes when the channels are
rebuilt.

The rest of this file is the write-up as it was given for the decision.

## What happens today

| Step | Who | When it counts |
|---|---|---|
| `relay.register(chainId, claim)` | Anyone | At once, in the block of its transaction. The proof is checked; nobody approves anything. The chain now has a channel for that chain |
| `relay.setName` | Anyone, on a proof | At once |
| `relay.endorse(channel)` | This chain's producers only (the account `producers+3`, which acts on more than two thirds of them) | Once for a chain id, never withdrawn, never for a channel whose producers are crash-tolerant |
| A service uses a channel | The service declares it (`relay.listen`), one channel for a chain | The bridge declares THE ENDORSED ONE and refuses a chain that has none: "this chain's producers have endorsed no channel to that chain, and bridge uses no other" |

So connecting a network is already automatic. What is not automatic is the
bridge USING the connection: that waits for the producers' `endorse`.

The words "the producers accept the connection" are wrong for the first
step and should not be on a page. Nothing waits on the producers but the
bridge.

## Where it came from

`endorse` is in relay's first commit (40653e9ec8, 2026-12-08, "Relay: the
interface, and the service's first shape"), written from the design book's
relay chapter: "anyone may register" (RL-O1), "a channel that trusts any
one producer is never endorsed" (RL-O14), and the limit of a descent proof
(RL-R17). The bridge's rule "only the endorsed channel" is in its first
commit of rules (66972a0e6a, same day). I find no ruling of the owner's
that asks for a producers' step; it was the design book's answer to the
question in the next section, taken as it stood.

## The one thing it protects against

A REGISTRATION PROVES A LINE OF PRODUCERS FROM A CHAIN'S FIRST BLOCK. It
does not prove that the line is the one the real network followed. Whoever
holds the keys of ANY EARLIER SET of that network's producers can sign a
different continuation from that point: a second line, for the same chain
id, with producers of their own at the end. Every network begins with one
producer under crash-tolerant consensus, so for every network at least one
such key exists: its founder's first key. It needs no fault of the
network's present producers.

That second line registers like any other (it is a valid proof), as a
second channel of the same chain id. Everything "proven" on it is whatever
its holder signs.

Endorsement is this chain's producers saying which channel of a chain id is
the real network. The bridge then takes messages for that chain id from
that channel and no other.

What it does NOT do:

| Concern | What holds it | Does endorsement matter |
|---|---|---|
| A different network using a well-known name | Names are per channel and marked when shared (`sameName`); a page shows the address and a short id beside a shared name | No. An endorsed channel can prove any name it likes |
| A network on crash-tolerant consensus (any one producer can lie) | The channel's `anyOneProducer` mark, from the proof | Only because such a channel is never endorsed. The bridge could read the mark itself |
| Two channels for one chain id | This is the case above | Yes: it is the whole of it |
| A registration by someone unknown | The proof. Who registered is recorded (`chainRegistered`) and changes nothing | No |

## What a hostile person can do if the step is simply removed

"Simply removed" must still say WHICH channel of a chain id the bridge
uses. Take the plainest rule: the first one registered.

Needed: an old producer key of network B (its founder's first key is
enough), and being first.

1. Before anyone connects B on network A, sign a false line for B's chain
   id from that old key, ending in producers of your own.
2. Register it on A. It is the first channel for B's chain id, so A's
   bridge uses it.
3. Someone on A sends tokens to an account on B. A locks them. The message
   goes to the real B, which is unaffected; the receiver gets wrapped
   tokens there.
4. Sign, on your false line, a notice that the transfer was voided on B,
   or a return of wrapped tokens to an account of yours on A. A's bridge
   accepts it: it is proven on the channel it uses.
5. A pays out of what is locked toward B. The bound is everything A holds
   locked for B's chain id (the bridge keeps that vault per chain), and
   the real B's wrapped tokens are then unbacked.

Also, with no theft: the real B can never be used from A, because A's
bridge listens to one channel for a chain id for good.

If the honest connection is first, a later false line is ignored for good,
exactly as today after an endorsement. Today the same person can do step 1
and 2 and nothing follows from it, unless A's producers endorse the false
channel.

## Three ways to go

**A. Keep it.** A connection is usable when the producers have endorsed
it. The page says: "Connected. Token Bridge uses a network once this
network's producers have chosen it." Cost: none.

**B. The first channel of a chain id is used automatically.** `register`
marks the channel as the one this chain uses when it is the first for its
chain id and its producers are not crash-tolerant. `endorse` stays, for
the producers to choose where the first did not qualify. Usable in the
block of the registration, with no producers' action, which is what was
asked for. What is given up: the attack above, for a network connected
first by someone holding one of its old keys; and there is no way back
without a new producers' action (a withdrawal, which relay refuses today
because moving an endorsement lets every delivered message be delivered
again).

- relay: about 10 lines in `register`; the member `endorsed` keeps its
  meaning ("the channel this chain uses for that chain") and should be
  renamed for it; `endorse` unchanged.
- bridge core: nothing (it asks relay for that channel); its words change.
- tests: relay's endorsement tests (first is used; a second is not; a
  crash-tolerant first is not and the producers choose); the bridge's
  chain tests drop their endorse step.
- A day's work with the pages' words.

**C. No single channel: the address decides, and the books are kept per
channel.** The person sending names the network by its address. The page
asks that address for the producers it has now and uses the channel that
holds them. The bridge records what it locks UNDER THAT CHANNEL, and a
notice or a return releases only what was locked under the channel it is
proven on; a wrapped token is of a channel, not of a chain id. A false line
can then take only what was sent through it, by people who typed its
holder's address. No producers' action at all, and it is the model of
CHANNEL-DESIGN.md (channels as lines of producers, no chain id; registered
sets only; a newer channel that links into an older one is the same
channel).

- relay: a service may hear several channels of a chain (today one, for
  good); nothing else. The channel rules of CHANNEL-DESIGN.md are not
  built and are a separate, larger piece.
- bridge core: the vault and the wrapped-token identity keyed by channel
  instead of chain id; send takes the channel; the model and its
  invariant tests again.
- tokens: wrapped names that tell two channels of one chain id apart.
- Weeks, not days.

## What I would do

B now, said plainly on the page ("the first connection to a network is the
one used"), with C as the place it is going. B's exposure needs an old key
of the other network AND being first, and it is the same exposure a
producers' endorsement has when the producers endorse without checking,
which is what they would do for a test network.
