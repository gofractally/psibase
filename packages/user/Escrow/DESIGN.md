# Escrow: a demo application over tokens2

The purpose, in the owner's words: "a test case for the tokens2 contract to see if it
composes well". So this document is two things: an exact mapping of an escrow onto
tokens2's primitives, with nothing added to tokens2, and (section 9) the list of every
place where tokens2 made that easy, awkward or impossible. Section 9 is updated as the
application is built.

Names: **EC** the escrow contract (account `escrow`), **EA** an escrow agent, **M** the
buyer, **N** the seller. tokens2's rule is `packages/user/Tokens2/ONE-TRANSFER-DESIGN.md`;
"row", "terms", "offer", "trustee", "beneficiary", "kind" and "tag" are its words.

Lines marked **owner** are the owner's specification. Everything else is this document's
choice; the ones he needs to answer are in `DECISIONS-FOR-REVIEW.md`.

## 1. The owner's specification

"In the Escrow Contract EC anyone may register to be an Escrow Agent EA, when party M is
buying something from party N the funds first go to trustee EC, beneficiary N but only EC
can withdraw on an escrow account for this particular transaction that integrate EA, M, N
and transfer id into the EC's escrow id. At any time M can [ask] EC to transfer to a
custody escrow that reverse so that N can withdraw and EC can no longer do so. This is how
the sender (M) indicates the transaction closed out as expected. Likewise, at any time N
(the receiver) can ask EC to refund M. In the event of a dispute either N or M can ask EA
to resolve the issue and EA is authorized to tell the EC to divide the money among N and M
how [EA] sees fit. A default expiration time allows N to claim even if M never released
unless M files a dispute to EA before hand. At any time N and M can agree to settle by
specifying an alternate dispersion dividing between the two of them. One proposes the
settlement, the other accepts, and EC then sends the funds and closes the ticket."

And: "also the escrow release can be in part or whole, and should have a human memo and
digital memo option with relevant history and UI events".

## 2. The addresses

EC uses two kinds of its own (kinds from 16 up are the trustee's), and one tag per ticket.

| address | kind | terms (fixed when the row opens) | who withdraws | who deposits |
|---|---|---|---|---|
| `{EC, N, HELD, tag}` | 16 | `TRUSTEE_WITHDRAWS \| ANYONE_DEPOSITS` (0x05) | EC only | anyone (M is neither party of this address, so the third-party bit is what lets M pay in) |
| `{EC, P, PAYOUT, tag}`, P = N or M | 17 | `BENEFICIARY_WITHDRAWS` (0x02) | P only; **EC cannot** | EC (its trustee) and P |

- **owner:** "the funds first go to trustee EC, beneficiary N but only EC can withdraw":
  the HELD row.
- **owner:** "transfer to a custody escrow that reverse so that N can withdraw and EC can
  no longer do so": terms are fixed when a row opens, so the reversal is a transfer from
  the HELD row to the PAYOUT row of the same tag, not a change of bits.
- Neither row is all-or-nothing (a release may be for a part) and neither is kept at
  zero: an emptied row is removed by tokens2.
- **Every payout goes to a PAYOUT row, never to a party's own balance.** A party that
  has not accepted the token, or whose balance asks, would leave a transfer to its
  balance waiting at `{EC, P, waiting, tag}`, which EC, as its trustee, could take back;
  one whose balance rejects would make the payout fail and block the ticket. The PAYOUT
  row opens under EC's own offer by EC's own transfer, whatever P's balance says, and
  from then on EC has no withdraw bit on it. The same holds for a refund to M and both
  sides of a split.
- **Collecting.** P accepts the token if it has not (`accept`), then makes one transfer
  from `{EC, P, PAYOUT, tag}` to its own balance. The wallet lists the row under what is
  held for P; the escrow site links to that row's page in the wallet
  (`https://tokens2.<root>/token/<id>/escrow/17/<tag>`).

### The tag is the ticket's id

**owner:** the id "integrate[s] EA, M, N and transfer id". A tag is 16 bytes, three
accounts and an id are 32, so the tag is a hash:

    tag = the first 16 bytes of sha256(EA ‖ M ‖ N ‖ token ‖ nonce)      (never 0)

with the accounts and the nonce as 8 bytes each, the token as 4, little-endian. M chooses
the nonce (the site draws it at random), so M knows the address before the ticket exists
and both actions of an opening fit in one transaction. The ticket's key in EC's table is
the tag; EC keeps no counter. `open` computes the tag from its arguments and the sender,
so nobody opens a ticket in another buyer's name, and a party can check that a row's tag
commits to the agent it was told.

## 3. A token becomes usable: `enable(token)`

EC must have accepted a token to be a trustee of it, and must offer both kinds.
`enable(token)`, callable by anyone, makes EC call `accept(token)` and `setOffer` for
HELD and PAYOUT with the terms above. It is idempotent; whoever sends it pays for EC's
balance row and the two offers. EC stores nothing about tokens: `open` does not check
that a token is enabled, because M's deposit states the terms it expects and fails
without the offer. No action of EC withdraws or changes an offer.

**Proxied tokens are not refused.** EC never trusts an amount it was told: at every step
it READS what the HELD row holds (`getEscrow`) and moves that. A token whose issuer takes
a fee, or keeps its own books, therefore delivers whatever its issuer's contract
delivers; EC's own accounting cannot be put wrong by it because EC has none. A token
whose `accept` the issuer refuses for EC cannot be enabled. A token that proxies reads
answers `getEscrow` through its issuer, and EC believes it: the holders of such a token
already trust its issuer completely.

## 4. Opening a deal

One transaction, two actions, built by the site's plugin:

1. `escrow.open(agent, seller, token, nonce, expires_in, memo, data)` by M: checks the
   agent is registered and that M, N and EA are three different accounts, computes the
   tag, and writes the ticket. It moves nothing.
2. `tokens2.transfer(token, M's balance, {EC, N, HELD, tag}, amount, memo, data, 0,
   terms = 0x05)` by M: the row opens under EC's offer. The stated terms make tokens2
   refuse the deposit if the row would not be exactly "only the trustee withdraws".

EC cannot pull M's funds and tokens2 does not tell a trustee of a deposit, so the ticket
records NO amount: "the amount of the deal" is what the HELD row holds, read when needed.

- **Half done, ticket without funds** (the transfer failed in a later transaction, or
  was never sent): an open ticket whose row is empty. M closes it with a whole release,
  N with a whole refund; nothing moves. N is not at risk: there is nothing to ship for.
- **Half done, funds without a ticket** (a deposit to a tag nobody opened, or after the
  ticket closed, or under another beneficiary than the ticket's seller): EC has no
  ticket to act under. `sweepStray(token, beneficiary, tag)`, by anyone, moves such a row
  whole to `{EC, beneficiary, PAYOUT, tag}`: the address said "held for this
  beneficiary", so that is who gets it. It is refused while a ticket with that tag,
  token and seller exists. The site never sends a deposit apart from its `open`.
- **A third party's deposit into a HELD row** just adds to what is held and is split
  like the rest. It cannot be prevented: the third-party bit does not say who.
- **What N checks before shipping:** the ticket (agent, expiry) on the escrow site and
  the amount of the HELD row, which the wallet also lists under "held for you" as soon
  as M has paid.

## 5. The ticket and its steps

The ticket row: `id` (the tag), `token`, `buyer`, `seller`, `agent`, `expires` (seconds),
`disputed`, and the pending proposal (`proposer`, `to_seller`, `to_buyer`; none when
`proposer` is 0). No amount, no memo, no data, no history.

"Held" below is what the HELD row holds when the action runs. Every step takes an
optional memo (at most 80 bytes, tokens2's limit) and optional data (at most 200 bytes:
tokens2's 256 less the escrow's envelope, section 8). They are in events only, never in
a row: in the tokens2 transfer the step makes, or, for a step that moves nothing, in the
escrow's own event.

| step | who | when | what moves | after |
|---|---|---|---|---|
| `open` | M | | nothing (M's own transfer follows) | open |
| `release(amount)` | M | any time, disputed or not | `amount` (0 = all held) HELD → N's PAYOUT | closed when nothing is held, else unchanged |
| `refund(amount)` | N | any time, disputed or not | `amount` (0 = all held) HELD → M's PAYOUT | closed when nothing is held, else unchanged |
| `dispute` | M before the expiry; N at any time | not yet disputed | nothing | disputed |
| `resolve(to_seller, to_buyer)` | EA | only while disputed | both parts, which must sum to held | closed |
| `propose(to_seller, to_buyer)` | M or N | any time | nothing; replaces any pending proposal | unchanged |
| `withdraw` | the proposer | a proposal is pending | nothing | no proposal |
| `accept(to_seller, to_buyer)` | the party that did not propose | the pending proposal is exactly these parts, and they sum to held | both parts | closed |
| `claim` | N | at or after the expiry, not disputed | all held → N's PAYOUT | closed |
| `abandon` | M, N or EA | the token is cancelled or gone | nothing (nothing can) | closed |

- **Part or whole (owner).** A release moves the amount asked from the HELD row to N's
  PAYOUT row; the ticket stays open while anything is held. A refund is the same toward
  M (to confirm: the owner said it of the release). Several partial payouts of one
  ticket to one party add up in that party's one PAYOUT row.
- **Everything else acts on what is STILL held**: a dispute, a proposal, a split, the
  claim.
- **Splits are exact amounts, not shares**, so nothing is rounded. A split is refused
  unless its parts sum to what is held ("the parts must add up to what is held"). A
  proposal made before a partial release or a third party's deposit therefore no longer
  adds up and cannot be accepted; it is replaced or withdrawn. `accept` repeats the
  parts so that a party accepts what it was shown and not a proposal replaced meanwhile.
- **A split pays the seller's part, then reads the row again and pays the buyer what is
  left**, so a token that delivers less than was asked cannot make the second payment
  fail. A step closes the ticket when it moves all that was held, as EC read it before
  moving; if a token's issuer leaves something behind, that is stray (section 4).
- **Dispute and proposal are independent.** A dispute does not remove a pending
  proposal and a proposal may be made and accepted while disputed: the two parties
  settling is always better than the agent deciding. Closing removes both.
- **The expiry.** M chooses `expires_in` at opening, 1 second to 365 days; 0 means the
  default, 14 days. **owner:** "allows N to claim even if M never released unless M
  files a dispute to EA before hand": after the expiry M can no longer dispute; N
  claims unless the ticket is disputed (by either). M may still release and N refund.
- **The agent** must be registered when the ticket opens and is not asked to consent;
  neither is N (N can refund at once). The agent acts only on a disputed ticket and only
  by `resolve`; it takes no fee (question for the owner).
- **A closed ticket leaves nothing in objective state**: the row is removed in the
  action that closes it, with the last event; history is the events.
- **A frozen HELD row**: every step that moves funds fails with tokens2's "this address
  is frozen" and the ticket stays as it is until the issuer unfreezes; `dispute`,
  `propose` and `withdraw` still work. **A cancelled token**: nothing moves ever again,
  so `abandon` closes the ticket; the site shows "this token was cancelled".
- **A ticket whose row is empty** (never funded, or the issuer took the funds): a whole
  release, a whole refund, the claim, a 0/0 split close it without a transfer; a partial
  release fails with tokens2's "insufficient balance".

## 6. Agents

`register(description)` by anyone: a row holding only the account. The description (at
most 80 bytes) is free text and no action reads it, so it is not in objective state: it
is in the `agentSet` event and in a display row of the write-only database, read by the
query only. `unregister()` removes both. Registration is read once, by `open`; a ticket
keeps the agent it opened with, so an agent that unregisters still resolves its open
tickets (to confirm: the alternative is a count of open tickets per agent, read and
written at every open and close, so that registration can be refused withdrawal).

## 7. Storage, reads and writes

| table | key | value | database |
|---|---|---|---|
| Ticket | id (the tag) | token, buyer, seller, agent, expires, disputed, proposer, to_seller, to_buyer | objective |
| Agent | account | nothing | objective |
| AgentInfo | account | description | write-only (display) |
| ByParty | (account, id) | nothing: three entries per ticket (buyer, seller, agent), written at `open`, removed at closing | write-only (display) |

Per step, EC's own rows: 1 get (the ticket; `open` also gets the agent), 1 put or
remove. Calls into tokens2: `getEscrow` once (twice for a split), `transfer` once (twice
for a split); `open`, `dispute`, `propose`, `withdraw` call nothing. EC is an ordinary
service, so it cannot read its own row in tokens2's table as billing does: it asks.

## 8. Events, the envelope, and queries

**owner:** "the escrow can embed its events inside the data memo of transfer if the event
is tied to the transfer." So a step that moves funds emits NO escrow event of its own:
the escrow's record of the step rides inside the `data` of the tokens2 transfer, whose
history and UI events tokens2 emits anyway, and the human memo is the transfer's memo.
One event per movement. Steps that move nothing keep the escrow's own events.

### The envelope

tokens2 takes at most 256 bytes of `data` (`MAX_DATA`) and requires them to be well-formed
pjson. The envelope is therefore one pjson value, a byte array, whose bytes are:

| bytes | field |
|---|---|
| 2 | marker `E`, `C` |
| 1 | version, 1 |
| 1 | step (the codes of section 5: release 2, refund 3, resolve 5, accept 8, claim 9, stray 11) |
| 1 | flags: 1 the ticket is closed by this step; 2 the ticket is disputed after it |
| 8 | the acting account |
| 8 | what the HELD row holds after this transfer, as EC computed it (held before − amount) |
| the rest | the user's own digital data, at most **200 bytes** (more is refused: "data is too long") |

The ticket's id is not repeated: it is the tag of the transfer's addresses. The header
is 21 bytes and pjson's framing of a byte array a few more; a test holds the largest
envelope under 256.

**How a reader knows the data is the escrow's: by the transfer, never by the marker.**
Anyone can put any bytes in a transfer of their own. A transfer is a step of a ticket
only if its `by` (the sender tokens2 records in the event) is EC and its `from` is
`{EC, ·, HELD, tag}`. The buyer's funding deposit is recognised the other way round: `to`
is the HELD row and `by` is not EC; its data is the depositor's own and is shown as
such, never decoded as a step. A reader that is not the escrow sees opaque bytes.

A split is two transfers and so two events, each with the envelope; the closing flag is
on the last. A step that finds nothing held and closes moves nothing and so has no
transfer: it emits the escrow's own `stepped` event instead.

**Proxied tokens.** A token whose issuer handles the transfer itself may emit its own
event (`issuerEvent` has no `by` of EC and may drop `data`), or none. The ticket page
then shows the non-transfer steps and the ticket's current state, which are EC's own,
and no line for the movement; the amounts are read from the rows as always.

### The escrow's own events

- **History** `stepped(ticket, token, buyer, seller, agent, by, step, expires, disputed,
  proposer, prop_seller, prop_buyer, closed, memo, data)`: for `open`, `dispute`,
  `propose`, `withdraw`, `abandon`, and a closing that moved nothing. The ticket's state
  fields are the ticket AFTER the step, so a page applies the event without asking.
  The same content goes out as a **UI** event to M, N and EA.
- **UI** `changed(ticket)` after a step that moved funds: no memo, no amounts, 16 bytes.
  tokens2's UI event for a transfer goes to the accounts of the two addresses only: a
  release `{EC, N}` → `{EC, N}` reaches N but not M or EA; a refund reaches N and M but
  not EA. The notice goes to M, N and EA (all three, because a page of the escrow site
  listens to the escrow's events; narrowing it to those tokens2 missed is the
  alternative, at the price of the site also listening to tokens2). A page that gets it
  asks again. Cost: one small event per funded step, stored nowhere.
- `agentSet(agent, registered, description)`: history and UI, public.

### Queries (`r-escrow`), default deny

- `ticket(id)`, `tickets(account, role)`, `history(ticket)`: answered only to the
  ticket's buyer, seller and agent. `agents` is public.
- **`history(ticket)` merges** the escrow's own `stepped` events with tokens2's stored
  `transferred` events whose address has trustee EC and the ticket's tag, decoding the
  envelope under the rule above. tokens2's own `history` query answers only a party of
  the address asked about: N for the HELD row; M only for its own PAYOUT row; the agent
  for nothing. So the escrow's query service reads the stored events itself and serves
  them under ITS check (party or agent of the ticket).
- The amount held is not EC's to store: see section 10.

## 9. What tokens2 made easy, awkward or impossible

**Easy**

1. **"Only EC withdraws, then only N withdraws and EC no longer"** is two offers and one
   transfer between two rows of one tag. No rule had to be written in EC for who may
   take: tokens2's withdraw bits are the rule, and EC provably cannot touch a payout.
2. **Paying a party that has not accepted the token.** A payout row opens under EC's
   offer by EC's own transfer; the party's acceptance and its ask or reject setting do
   not enter. Without offers this would be a waiting transfer EC could recall.
3. **The buyer's deposit is safe to make**: the `terms` byte states "only the trustee
   withdraws" and tokens2 refuses anything else.
4. **Partial releases**: a row's amount is the only state; EC keeps no number.
5. **A fee-taking or own-books token** needs no special case, since EC reads the row
   and never does arithmetic on amounts it was told.
6. **The tag** gives one row per ticket and per party, so the token's own history of a
   ticket is the activity of two or three addresses.

**Awkward**

7. **A trustee is not told of a deposit and cannot pull.** Opening is two actions by
   the buyer in one transaction; the ticket cannot record an amount; and two half-done
   states exist (section 4).
8. **An offer cannot say WHO may deposit or under WHICH tag.** `ANYONE_DEPOSITS` is the
   only way to let the buyer in, and it lets everybody in, for any beneficiary and any
   tag: third parties can top a deal up, and funds can arrive at addresses EC has no
   ticket for. EC needs `sweepStray` only because of this.
9. **EC reads its own holding by an action** (`getEscrow`), once per step: an ordinary
   service cannot read the row as the billing service does by privilege.
10. **The tag is 16 bytes**: the owner's "integrate EA, M, N and transfer id" fits only
    as a hash, so the address proves the parties to somebody who knows them and tells
    a stranger (or the wallet) nothing.
11. **The buyer's stake is invisible in the wallet.** The HELD row is `{EC, N}`: M is
    neither party, so no list of tokens2 shows M that it has funds in escrow, and M may
    not read the row's amount through tokens2 (`getEscrow` answers the parties). The
    seller, who cannot withdraw, is shown it as "held for you". Only the escrow site
    tells the buyer, and it must get the amount from somewhere (see section 10).
12. **The wallet cannot name kinds 16 and 17**: it shows `escrow` holding something for
    the user under a number; what "payout" means is the escrow site's to say.
13. **A cancelled token strands the ticket rows**: EC needs `abandon` for a state that
    is none of its making, and must ask `getToken` to learn of it.
14. **Terms are per offer, per kind, per token**: `enable` is needed once for each
    token, by somebody, before the first deal in it.

15. **Who hears of a movement.** tokens2's event for a transfer goes to the parties of
    its two addresses. The buyer is told nothing of a release it made itself, the agent
    nothing ever, and neither may ask tokens2 for the history of the ticket's rows. The
    escrow adds a notice of its own and serves the token's history through its own
    query service.
16. **`data` must be pjson and is 256 bytes**: an application that embeds its own event
    in a transfer wraps it as a pjson value and leaves its users 200 bytes.
17. **Only the sender recorded in the event tells an application's transfers from
    anybody's**: the envelope's marker proves nothing.

**Impossible** (nothing so far): every step of the owner's specification maps.

## 10. Open while building

- How the site shows the BUYER the amount held (finding 11): the events of the ticket
  give it after each step, but a third party's deposit, a freeze or an issuer's take are
  not EC's events.
