# The bridge's page: the flow being built

gofractally/psibase#2449. The owner's approved flow (2026-12-08), which
supersedes the earlier drafts of this note (no frame of the other
chain, no `/embed`, no relay post page). It is flow E of the design
book (`doc/src/psibase/app-flows.md`), built from flow A (asking the
wallet), flow D (a page of one network works with a window of another)
and flow C (a proof attached by relay's plugin). The skill's "Asking
another app for something" and "Who navigates" govern each step.

## The owner's words

> sender@bridge.fromchain
> - has permission to see tokens/balances
> - fills out how much he wants to send to receiver@provider.otherchain
> - redirect new window to sender@bridge.otherchain#can sender@otherchain
>   send PSI.fromchain to receiver? logs sender in if needed, makes sure
>   the bridge takes PSI from fromchain and that receiver is a valid
>   account authorized to take proxyPSI
> - passes message to creator window or back to
>   bridge.fromchain#confirmation message
> - authenticates confirmation message and then does first transaction
>   sending PSI to local bridge, and generating merkle event
> - waits for viable cross-chain proof of merkle..
> - opens tab to post proof to otherchain... Button: "Post Receipt?" ->
>   sign transaction to prove and notify bridge and receiver.

> receiving chain may have various custom policies, the token may black
> list the receiver... point is the receiver chain can do any prechecks
> it wants

Also his: "sender must select a 'from: ' [drop down with their sub
accounts / beneficiary accounts they can claim from]".

## The two pages

**The sending page**, `bridge.<network A>/` (the page that exists):
balances by the wallet's grant; the form (from, token, amount,
`receiver@provider`, days); the confirmation of where it goes; the
payment through the wallet; the list of what was sent and not yet
carried, and of what expired.

**The check window**, `bridge.<network B>/check.html`: a small document
of its own, made only for this exchange, that keeps its tie to the
window that opened it. It shows what is asked and by which site, signs
the person in on B if need be, answers yes or no, and later shows one
button, "Post receipt?".

## Steps

| # | What happens | Built on |
|---|---|---|
| 1 | The sending page has the wallet's grant to read balances and lists the tokens | Built (flow A) |
| 2 | The person fills in the amount and `receiver@provider` and presses Send | Form built; `receiver@provider` new |
| 3 | The page shows WHERE THIS GOES: the provider's host, large; the name proven for that chain's channel if this chain holds one; a plain warning if this device has not sent to that provider before; providers used before are offered instead of typing. One button: "Check with <provider>" | New |
| 4 | The press opens `https://bridge.<provider>/check.html` in a window. The page sends it the question by window message, to that origin only: this body (token, amount, receiver, sender), from this chain | New |
| 5 | The window shows which site asks and what; signs the person in on B if need be; asks B's own bridge what `receive` would do with exactly that body (`judged`: whatever B checks); if not, says why in B's words, in the window. A site not used before is answered only on a press. It answers its opener yes or no, to the origin that asked, and names its chain | New page; `judged` exists |
| 6 | The sending page takes an answer only from the origin it opened. Yes is advice. It sends: one transaction, the wallet's transfer asked through `request_payment` and added with the wallet's approval, and `bridge.send` | Built to the wallet's question; the signed shared transaction is on head |
| 7 | The page waits until relay says the transfer can be proven | Relay's plugin as it is |
| 8 | The page hands the window the transfer (chain, number, body) by message. If the window was closed, "Post receipt" on the transfer's row opens it again, on a press | New |
| 9 | The window shows "Post receipt?". On the press it submits one transaction on B: `bridge.receive`, relay's plugin attaching the proof | `receive` built; the button new |
| 10 | The window tells its opener it was posted (advice). The receiver's wallet on B shows the bridge holds funds for them; the receiver claims there | Wallet |

## Window messages

All are objects `{ bridge: 1, type, id, … }`. Each side accepts a
message only from the other's exact origin, and posts only to it.

| From | Type | Carries |
|---|---|---|
| Sending page | `ask` | `fromChain`, `body` (hex): the transfer as it would be sent. Repeated until heard |
| Window | `heard` | nothing: the question arrived |
| Window | `answer` | `ok`: yes or no; `chain`: the window's own chain id. No reason: the reason is shown in the window |
| Sending page | `post` | `fromChain`, `seq`, `body` |
| Window | `posted` | `ok` |

What the sending page believes: nothing that matters. The chain named
in an answer is used only if this chain's producers have endorsed a
channel for it (the bridge sends to no other).

## What stays as a stated limit

- In a browser, relay's plugin on B fetches the proof from chain A's
  provider through the outside call, and a page cannot yet ask the
  person to allow those two hosts. The window sets the provider from
  the origin that opened it and says what to allow.
- The wait of step 7 is the range checkpoint's until relay's proof by
  the message's own block lands.
- "From": the main balance only, until the wallet answers where a
  token can be paid from (`../Tokens/APP-REQUESTS.md`).
- Under the home dock, home opens the windows. Not designed here.

## Channels: which one a transfer uses (DESIGN ONLY, nothing built)

Waits for the owner's word. No producers' endorsement anywhere: the
people at the two ends choose who they trust to sign.

Today (to be removed): the bridge sends, receives and gives back only
on the one channel this chain's producers endorsed for the other chain
(`core/src/lib.rs`, `send`, `listen`, `receive`, `refund`). It is there
because the vault and the wrapped token are keyed by chain id, so a
second channel of the same chain id could mint or release the same
thing.

### The pair

Write A and B for the two chains. Two channel ids matter to one
transfer, whichever way it goes:

- `near`: the SENDING chain's channel for the other chain (who the
  sending chain believes can sign for the other).
- `far`: the RECEIVING chain's channel for the sending chain (who the
  receiving chain believes can sign for the sender's).

For a token of A sent to B: near = A's channel for B, far = B's channel
for A. For its way home the two swap. Both ids come out of the validate
step: each window names its chain's channel for the other.

EVERY BODY NAMES BOTH (a Lock, a Return), and beside `near` what the
sending relay holds of that channel now: its producers (consensus) and
how many changes it has followed. A void notice names the channel it
was voided on (relay's notice: a change for relay's builder).

### What the receiving bridge requires

1. The record is proven on the channel the body names as `far`. No
   other channel of that chain id counts for this body. (Without it:
   two true channels of one chain each accept the same record, and it
   is minted or released twice.)
2. `near` IS REALLY THIS CHAIN: its id is (this chain's id, producers
   this chain really had), and the producers the body says that channel
   follows now are this chain's own, now or until not long ago. Relay
   here answers that of itself. (Without it, the attack the design book
   found: anyone registers on B a channel naming false producers under
   A's true id, proves locks that never happened, is minted tokens on
   B and sends them back; B's real producers sign that Return; A cannot
   tell where the burned tokens came from unless the Return says so.)
   The same check on a Lock protects the receiver: a Lock sent over a
   false channel for B would give its receiver a token the false
   producers can empty the vault of.
3. A wrapped token goes home only over its own pair: the page offers no
   choice.

### What is keyed by the pair

- The vault on a token's home chain: (near, far, token).
- A wrapped token: (far it arrived on, near the Lock named, home
  token). The same token reached over two pairs is two wrapped tokens.
- What is on its way, the void record, the refund: by pair.

INVARIANT, after every step, for each pair and token:

    vault on A for (A's channel for B, B's channel for A, token)
      = wrapped supply on B of (B's channel for A, A's channel for B, token)
      + on its way to B on the pair + on its way from B on the pair

A false channel can make only its own pair's token and reach only its
own pair's vault, which holds only what people sent over that false
channel themselves.

### Void and refund

A transfer from A not received in time is voided on B, and A gives it
back. Relay's notice today is (number, body hash) and says nothing of
where it was voided. With more than one channel heard that is a hole:
the same record could be received on one channel of A on B and voided
on another (a false one can show a record with the true body's hash),
so the receiver is minted and the sender is given back. So:

- the notice names the channel on B it was voided on;
- A gives back only if that channel is the body's `far`, the notice was
  proven on the body's `near`, and the body hashes to what was sent;
- received and voided exclude each other per channel (relay's mark), so
  on the one channel that counts for a body it is one or the other.

### Nothing else in the body changes

The token is still named by its home chain's id and its number there;
the sender still travels for the refund. Only the pair (and near's
present producers) is added.

### The page

It REUSES a channel that exists for that chain whose present producers
match what the other window answered, and registers a new one only
when none matches: an honest chain then has one channel on each side
and one wrapped token. The first-time press shows the chain's proven
name, the provider's host, and "this is who can sign to send your
tokens back".

### Asked of relay (its builder's; the bridge edits none of it)

- A service hears more than one channel of a chain id (`listen` allows
  one today).
- "Was this (producers, after this many changes) really this chain,
  and until when": relay answers of its own chain. Does it record each
  claim it gives out, or recompute from its own history? And how long
  after a change the old producers still count is a number someone
  must choose (old keys can sign a false line): the owner's.
- The void notice names the channel it was voided on.
- The plugin: this chain's own claim for a page to hand over; register
  a claim it was given (answering the channel that exists already);
  attach a proof it was given; whether a channel exists for a chain
  with given producers.
- A registration from the present producers alone, with no history
  (the owner's "only future changes"): `register` today requires the
  proof from the first block.

## Order of building

1. The check window, the window messages, the confirmation step, the
   resumable list; unit tests; an e2e between two chains that asserts
   on what the two pages show.
2. The wallet's read of where a token can be paid from, and the "From"
   choice.
