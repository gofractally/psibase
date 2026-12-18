# Escrow: a demo application over tokens

The purpose, in the owner's words: "a test case for the tokens contract to see if it
composes well". So this document is two things: an exact mapping of an escrow onto
tokens' primitives, with nothing added to tokens, and (section 8) the list of every
place where tokens made that easy, awkward or impossible. Section 9 is updated as the
application is built.

Names: **EC** the escrow contract (account `escrow`), **EA** an escrow agent, **M** the
buyer, **N** the seller. tokens' rule is `packages/user/Tokens/ONE-TRANSFER-DESIGN.md`;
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

**owner, replacing the first mapping (anyone-deposits HELD, beneficiary-only PAYOUT):**
"Sender creates escrow where Sender is trustee, EC is beneficiary: this is
reversible/cancelable. Sender asks EC to create an arbitrated escrow account for
beneficiary Receiver for token K and amount A from the token escrow created in prior
step. EC transfers token escrow to new escrow where EC = Trustee, Receiver is
beneficiary, but only trustee can transfer from it. Sender releases some or all of it, EC
transfers to a different escrow where either bene Receiver or Trustee EC can withdraw.
Receiver claims the payment and transaction is complete; if Receiver doesn't claim the
payment by deadline, Sender can ask Trustee to refund the transfer."

And the ticket's id: "ticket id should be blocktime + creator + unique u32 provided by
creator of ticket, 128 bit no collisions unless creator attempts to create 2 seeds..."

And the transaction: "the UI builds one atomic transaction (client plugin prompts user to
auth EC to pull the payment): transfer from {S,S} to {S, EC, UUID}; escrow.open(S, Recv,
Agent, amount, UUID), which transfers from {S, EC, UUID} to {EC, Recv, UUID}."

## 2. The addresses

**The ticket's id is a NUMBER the escrow counts (owner, superseding the 128-bit id
quoted in section 1).** A tag of the token service is one 64-bit number, so an id of
"blocktime + creator + seed" does not fit one, and the buyer is no party of `{EC, N, 16,
tag}`: time and seed alone would let two buyers of one seller, in one block, under one
seed, share a row. So:

- The escrow keeps a count of the tickets it ever opened (one row of its own, `Count`,
  read and written by `open` only). A new ticket's number is the count after its
  opening: 1, 2, 3, ... **Never 0** (0 is "no tag") and **never given twice**: a number
  is not free again when its ticket is removed, because what was released under it may
  still wait in a RELEASED row. Unique by construction: nothing is hashed, and no
  opening is refused for its number.
- **A later step replaces the count by the chain's transfer sequence number**
  (gofractally/psibase#2580): the number of the transfer that opens HELD. Its high half
  is the block's time, which is what the first 32 bits of the 128-bit id were.
- `open` ANSWERS the number as the action's result: a service that opens a deal has the
  ticket's addresses in the same transaction. The token service's events carry it as
  the tag of EC's rows.
- The old id's two other parts are ordinary members of the ticket's row, not parts of
  its address: **who created it** is `buyer` (only a buyer opens), and **the creator's
  seed** is `seed`. A page, which cannot read the action's result, finds the ticket it
  just opened by its account and the seed: the display index `BySeed` (creator, seed,
  id) and the query `opened(user, seed)`. A seed need not be unique: a buyer that opens
  two deals under one seed is given both, newest first. (The block's time the old id
  carried is kept nowhere: nothing read it.)
- In text (a query, a link `/ticket/<number>`, a page: "#12") a number is its decimal
  digits, never hex. In the escrow's stored `stepped` event it is the number's 64 bits
  as a signed number, as the token service stores a tag (SQLite has no unsigned 64-bit
  number).

The client cannot know the number when it builds the transaction, so the buyer's
FUNDING row is tagged with the **seed** (the tag is the seed; seed 0 is the address with
no tag). It is in the buyer's own namespace, so creator and seed already identify it.
HELD and RELEASED are tagged with the ticket's number.

| address | whose namespace | terms | who can withdraw | how it opens |
|---|---|---|---|---|
| FUNDING `{M, EC, 16, seed}` | M's | both withdraw bits | M at any time (reversible); EC, its beneficiary, which does so once, inside `open` | M's own transfer; a row its trustee opens with no offer gets both bits |
| HELD `{EC, N, 16, id}` | EC's | `TRUSTEE_WITHDRAWS` (0x01) | EC only | EC's own transfer, stating the terms 0x01 |
| RELEASED `{EC, P, 17, id}`, P = N or M | EC's | both withdraw bits | P at any time. EC by the row's bits, but EC's code does so in exactly one action (`reclaim`) | EC's own transfer |

- FUNDING cannot be kind 0: a tag needs a kind. It is kind 16 of M's own range. M cannot
  state terms for it (the `terms` byte is not looked at in the sender's own namespace);
  if M itself offers kind 16 on terms without the beneficiary bit, EC's pull fails and
  the funds stay M's.
- EC has **no standing offer**: nobody but EC opens a row in EC's namespace, and a
  stranger cannot deposit into one (no third-party bit anywhere). The seller, as
  beneficiary, can add to its own HELD or RELEASED row once it exists; that is its own
  money given to the deal and is treated like the rest.
- **How HELD gets "only the trustee withdraws"**: EC's opening transfer states the terms
  (`terms` = 0x01; a trustee's transfer into an absent row of a kind it does not offer
  opens the row with the terms it states). This was the first tokens change the escrow
  asked for: before it a trustee's own transfer could only open a row with both bits,
  and EC needed `setOrder` on, the transfer, `setOrder` off.
- **EC verifies what it holds.** After the pull `open` reads HELD (`getEscrow` answers
  amount, terms, orders and whether the row exists: the second change) and aborts unless
  there is a row on exactly 0x01 holding something. No token is refused in advance. What
  EC cannot defend against: a token that proxies READ answers that question through its
  issuer's contract, so for such a token the check is only as good as the issuer. A
  proxied token promises only its interface; the site labels a ticket in a token with
  any bit in `may_proxy` ("run by its issuer's contract").
- **A number is never given twice**, so nothing of an earlier deal is ever at a new
  ticket's addresses. (While ids were the client's own 16 bytes, a new ticket naming an
  earlier deal's buyer as its seller, with a short term, could `reclaim` that buyer's
  uncollected refund: found by reading the code. The count closes it by construction;
  `open` makes no check of the addresses for it.)
- **RELEASED lets EC withdraw; that EC does not is a property of EC's code.** No action
  but `reclaim` names a RELEASED row as a source, `reclaim` is the buyer's, only after
  the seller's deadline, and it moves only the SELLER's row, to the buyer's. Nothing
  ever leaves the buyer's RELEASED row but by the buyer. The tests hold this over random
  sequences.
- **Why RELEASED and not a plain transfer to the party's balance.** A row both parties
  can withdraw is what tokens' own waiting transfer is. But a transfer to a balance
  that lets deposits land arrives at once, with no claim step and no deadline; to one
  that asks it waits under EC all-or-nothing under a tag made from the transaction,
  which the ticket cannot name; and to one that rejects it fails, which would let a
  party block a refund or the agent's resolution. EC's own row has the ticket's tag,
  takes several partial releases, and never fails. The same holds for refunds to M.
- **Collecting.** P accepts the token if it has not, then makes one transfer from its
  RELEASED row to its balance. The wallet lists the row under what is held for P.

## 3. Opening a deal: one transaction, one prompt

Built by the site's plugin, sent as ONE transaction:

1. `tokens.transfer(K, M's balance → {M, EC, 16, seed}, A)` by M.
2. `escrow.open(seed, agent, seller, K, A, term, memo, data)` by M, which answers the
   ticket's number. EC: takes the next number of its count; accepts the token (nothing if it has: EC
   holds it as a trustee); transfers exactly A from FUNDING to HELD by its beneficiary
   right, stating HELD's terms, with the envelope; reads HELD back and checks its terms;
   writes the ticket.

The user is prompted once, in the words of what is authorised: "let escrow take A K from
you for a deal with N, agent EA". If `open` fails the transaction fails and nothing
moved. A ticket exists only funded. What M put into FUNDING beyond A, or under a seed
it never opened, stays M's to take back; the site lists such rows ("set aside for escrow,
not opened") with a "take back" action. Before the block the page knows the creator and
the seed; it learns the number by asking for the tickets it opened under that seed
(`opened`; a node need not send traces), and a service from the action's result. Two
openings by one buyer may use one seed: they are two tickets. Nobody opens a deal out of another account's funding: EC pulls from the SENDER's
own row.

**What N checks before shipping:** the ticket on the escrow site (agent, term) and the
HELD row, which the wallet lists under "held for you".

## 4. The ticket and its steps

The ticket row: `id` (its number), `token`, `buyer`, `seed`, `seller`, `agent`, `expires`, `window`,
`released_at`, `disputed`, and the pending proposal (`proposer`, `to_seller`,
`to_buyer`). **No amount**: EC moved A at opening, but the seller can add to HELD, the
issuer can take from it, and a stored amount would cost a write at every partial
release; so "held" is what the HELD row holds when an action runs (`getEscrow`). No
memo, no data, no history.

Every step takes an optional memo (at most 80 bytes, tokens' limit) and optional data
(at most 200 bytes: tokens' 256 less the envelope). They are in events only.

| step | who | when | what moves | 
|---|---|---|---|
| `open` | M | | A: FUNDING → HELD |
| `release(amount)` | M | any time, disputed or not | `amount` (0 = all held): HELD → N's RELEASED |
| `refund(amount)` | N | any time, disputed or not | `amount` (0 = all held): HELD → M's RELEASED |
| `dispute` | M before the expiry; N at any time | not yet disputed | nothing |
| `resolve(to_seller, to_buyer)` | EA | only while disputed | both parts, which sum to held, each to its side's RELEASED |
| `propose(to_seller, to_buyer)` | M or N | any time | nothing; replaces a pending proposal |
| `withdraw` | the proposer | a proposal is pending | nothing |
| `accept(to_seller, to_buyer)` | the party that did not propose | the pending proposal is exactly these parts, and they sum to held | both parts |
| `claim` | N | at or after the expiry, not disputed | all held → N's RELEASED |
| `reclaim` | M | `window` after the last payment into N's RELEASED row | all of N's RELEASED → M's RELEASED |
| `finish` | anyone | nothing is held and nothing waits in N's RELEASED | nothing; removes the ticket |
| `abandon` | M, N or EA | the token is cancelled or gone | nothing; removes the ticket |

- **Part or whole (owner)**: release, and refund likewise (to confirm). Everything else
  acts on what is STILL held. Splits are exact amounts, so nothing is rounded; a
  proposal made before a partial release no longer adds up and cannot be accepted;
  `accept` repeats the parts so a party accepts what it was shown.
- **A split pays the seller's part, reads the row again and pays the buyer what is
  left**, so a token that delivers otherwise than asked cannot make the second payment
  fail.
- **Dispute and proposal are independent**; the parties may settle, release or refund
  while disputed. The agent acts only by `resolve`, only on a disputed ticket, and takes
  no fee (question).
- **One `term` per ticket** (to confirm), chosen by M at opening: 1 second to 365 days, 0
  for the default of 14 days. It is the time until N may claim what is held (`expires` =
  opening + term), and the time N has to collect (`window`), counted from the LAST
  payment into N's RELEASED row: every release, the seller's part of a split and the
  claim start it again, so N always has a full term after any payment.
- **owner:** "unless M files a dispute before hand": after the expiry M can no longer
  dispute; N claims unless the ticket is disputed (by either).
- **When the ticket's row goes.** **owner:** "Receiver claims the payment and
  transaction is complete." EC is not told when N collects (it is N's own transfer in
  tokens). So the row is removed: by a payment to M that empties HELD while N has
  nothing to collect; by a `reclaim` that leaves nothing held; and otherwise by
  `finish`, which anyone may send once both are empty (the site sends it in the
  transaction of N's collecting transfer). Until then the ticket shows "paid, waiting to
  be collected". What is in M's RELEASED row does not keep a ticket: nothing of EC's
  depends on it.
- **A frozen HELD row**: every step that moves funds fails with tokens' "this address
  is frozen"; `dispute`, `propose`, `withdraw` still work. **A cancelled token**:
  `abandon`. **The issuer took the funds**: nothing is held; `finish`.

## 5. Agents

`register(description)` by anyone: a row holding only the account. The description (at
most 80 bytes) is free text no action reads, so it is in the `agentSet` event and in a
display row of the write-only database. `unregister()` removes both. Registration is
read once, by `open`; a ticket keeps its agent, so an agent that unregisters still
resolves its open tickets (to confirm).

## 6. Storage, reads and writes

| table | key | value | database |
|---|---|---|---|
| Ticket | id (the number) | token, buyer, seed, seller, agent, expires, window, released_at, disputed, proposer, to_seller, to_buyer | objective |
| Count | none (one row) | count: the tickets ever opened; a new ticket's number is the count after its opening (to be replaced by the transfer sequence number, gofractally/psibase#2580) | objective |
| Agent | account | nothing | objective |
| AgentInfo | account | description | write-only (display) |
| ByParty | (account, id) | nothing: three entries per ticket, written at `open`, removed with the ticket | write-only (display) |
| BySeed | (creator, seed, id) | nothing: one entry per ticket, written at `open`, removed with the ticket; how a buyer's page finds the ticket it just opened | write-only (display) |

Per step, EC's own rows: 1 get (the ticket; `open` gets the agent and the count instead, and puts the count); a put when the
ticket changes or the seller is paid (`released_at`), a remove when it goes. Calls into
tokens: `open` 3 (`accept`, `transfer`, `getEscrow` of HELD); a release or refund 2 or 3 (`getEscrow`, `transfer`, and
`getEscrow` of N's RELEASED when HELD is emptied toward M); a split up to 5; `dispute`,
`propose`, `withdraw` none.

## 7. Events, the envelope, and queries

**owner:** "the escrow can embed its events inside the data memo of transfer if the event
is tied to the transfer." So a step that moves funds emits NO escrow event of its own:
the escrow's record of the step rides inside the `data` of the tokens transfer, whose
history and UI events tokens emits anyway, and the human memo is the transfer's memo.
One event per movement. Steps that move nothing keep the escrow's own events.

### The envelope

tokens takes at most 256 bytes of `data` (`MAX_DATA`) and requires them to be well-formed
pjson. The envelope is therefore one pjson value, a byte array, whose bytes are:

| bytes | field |
|---|---|
| 2 | marker `E`, `C` |
| 1 | version, 1 |
| 1 | step: open 1, release 2, refund 3, resolve 5, accept 8, claim 9, reclaim 11 |
| 1 | flags: 1 the ticket's row is removed by this step; 2 the ticket is disputed |
| 8 | the acting account |
| 8 | what the HELD row holds after this transfer, as EC computed it |
| 8, 8, 4 | the ticket's buyer, agent and expiry: what a reader needs to decide who may read the step once the ticket's row is gone (the seller is the beneficiary in the address) |
| the rest | the user's own digital data, at most **200 bytes** (more is refused: "data is too long") |

The ticket's id is not repeated: it is the tag of the transfer's addresses. The header
is 41 bytes and pjson's framing of a byte array a few more; a test holds the largest
envelope under 256.

**How a reader knows the data is the escrow's: by the transfer, never by the marker.**
Anyone can put any bytes in a transfer of their own. A transfer is a step of a ticket
only if its `by` (the sender tokens records in the event) is EC, which sends no other
transfers, and one of its addresses is a HELD or RELEASED row of EC's with a tag. The
seller's own deposit into its row, or anybody's transfer between look-alike addresses of
their own, is not a step whatever its data says. A reader that is not the escrow sees
opaque bytes.

Opening is a funded step: its one event is EC's pull out of FUNDING. A split is two
transfers and so two events, each with the envelope.

**Proxied tokens.** A token whose issuer handles the transfer itself may emit its own
event (`issuerEvent` has no `by` of EC and may drop `data`), or none. The ticket page
then shows the non-transfer steps and the ticket's current state, which are EC's own,
and no line for the movement; the amounts are read from the rows as always.

### The escrow's own events

- **History** `stepped(ticket, token, buyer, seller, agent, by, step, expires, disputed,
  proposer, prop_seller, prop_buyer, closed, memo, data)`: for `open`, `dispute`,
  `propose`, `withdraw`, `finish` and `abandon`. The ticket's state
  fields are the ticket AFTER the step, so a page applies the event without asking.
  The same content goes out as a **UI** event to the ticket's readers (below).
- **UI** `changed(ticket)` after a step that moved funds: no memo, no amounts, 16 bytes.
  tokens' UI event for a transfer goes to the accounts of the two addresses only: a
  release `{EC, N}` → `{EC, N}` reaches N but not M or EA; a refund reaches N and M but
  not EA. The notice goes to all of the ticket's readers (a page of the escrow site
  listens to the escrow's events; narrowing it to those tokens missed is the
  alternative, at the price of the site also listening to tokens). A page that gets it
  asks again. Cost: one small event per funded step, stored nowhere.
- `agentSet(agent, registered, description)`: history and UI, public.

### Who reads what (owner)

"on the escrow the EA gets all events related to a dispute, M and N get read on all
events with their escrowed funds, and I suppose the EC's query engine needs the ability
to read all events where EC is trustee and thus can interpret the transfer memos for it."

- **M and N** read every event of their ticket from its opening: the tokens transfers
  of its rows, with memos and envelopes, and the escrow's own steps.
- **The agent** (to confirm) is answered for a ticket only once a dispute has been
  filed on it; from then on it reads the ticket's whole history (it needs the earlier
  steps to judge) and everything until the ticket goes. Before a dispute, and for
  tickets never disputed, it is told only that it is the named agent: the ticket's id,
  parties, token and expiry; no amounts, no memos. Live events follow the same rule
  (`Ticket::readers`: the agent from the dispute on).

### Queries (the escrow's query service, `escrow+1`), default deny

- `ticket(id)`, `tickets(account)`, `history(ticket)` under the rule above; `agents` is
  public.
- **`history(ticket)` merges** the escrow's own `stepped` events with tokens' stored
  `transferred` events of the ticket's tag where EC is the trustee, decoding the
  envelope under the rule above. tokens' own `history` query answers only a party of
  the address asked about (N for its rows; M only for its own RELEASED row; the agent
  for nothing), so the escrow's query service reads them through the read rule tokens
  added for a trustee's own query service (`eventsOf`, `heldBy`, and `getEscrow` asked
  by a sub-account of the trustee) and serves them under ITS check. Memos are not
  copied into the escrow's storage.
- The amounts a ticket shows (held, released to each side) are read the same way.

## 8. What tokens made easy, awkward or impossible

**Easy**

1. **A reversible set-aside that a contract can pull**: a row in the payer's own
   namespace with the contract as beneficiary needs no offer, no approval record and no
   allowance: the address IS the allowance, the payer cancels it by taking it back, and
   it shows in the payer's wallet as what it holds for `escrow`. Funding and opening
   are atomic in one transaction with no hook.
2. **"Only EC withdraws"** and **"N or EC withdraws"** are terms of rows; EC wrote no
   rule for who may take.
3. **Paying a party that has not accepted the token, or rejects it**: a row in EC's
   namespace opens by EC's own transfer, whatever the party's balance says.
4. **Partial releases**: a row's amount is the only state; EC stores no number.
5. **A fee-taking or own-books token** needs no special case: EC reads the row and never
   does arithmetic on an amount it was told. (One consequence, tested: with a token
   whose issuer takes a fee out of the address funds leave, "release all" fails, since
   all is no longer there when the transfer runs; a part that leaves room works.)
6. **The tag** gives one set of rows per ticket, so the token's own history of a ticket
   is the activity of its tag.
7. **No namespace pollution**: with no offer, nobody opens rows under EC, and a stranger
   deposits nowhere. (The first mapping needed an anyone-deposits offer, a sweep for
   stray funds and two half-done states; all gone.)

**Awkward**

8. **A trustee's own transfer could not choose the terms of the row it opens** (both
   bits, or an offer's, which also lets the beneficiary open rows; else `setOrder` used
   for its side effect, three calls). **Closed by a tokens change**: the opening
   transfer states the terms.
9. **No action answered a row's terms**, so a trustee could not verify in a transaction
   what it holds on. **Closed by a tokens change**: `getEscrow` answers the row.
10. **A trustee is not told when its beneficiary withdraws.** "Complete when the
    receiver claims" cannot be noticed by EC: the ticket's row lingers until somebody
    sends `finish`.
11. **EC reads its own holding by an action** (`getEscrow`) at every step: an ordinary
    service cannot read its row as the billing service does by privilege.
12. **After opening, the buyer is no party of `{EC, N}`**: its wallet shows nothing of
    the deal and tokens answers it nothing about the row; the seller, who cannot
    withdraw, is shown it as "held for you". Only the escrow site tells the buyer.
13. **Who hears of a movement.** tokens' event for a transfer goes to the parties of
    its two addresses, and its history query answers only a party of the address. The
    buyer is told nothing of its own release, the agent nothing ever. Before tokens'
    read rule for a trustee's query service (added for this), the escrow's query service
    could read neither the rows nor the stored events of addresses EC is trustee of.
14. **The wallet cannot name kinds 16 and 17** of another trustee: what "held" and
    "released" mean is the escrow site's to say (`account_kinds`).
15. **A cancelled token strands the ticket rows**: EC needs `abandon`, and asks
    `getToken` to learn of it.
16. **`data` must be pjson and is 256 bytes**: an application that embeds its own event
    in a transfer wraps it as a pjson value and leaves its users 200 bytes.
17. **Only the sender recorded in the event tells an application's transfers from
    anybody's**: the envelope's marker proves nothing.
18. **A beneficiary's deposit into a row that exists cannot be refused**: the seller can
    add to its HELD row while it holds something; harmless here, but the trustee has no
    say. (An emptied row is removed, and only the trustee opens it again.)
19. **RELEASED's "EC withdraws only on the buyer's request after the deadline" is not
    expressible in terms**: the row's bits let EC withdraw at any time, and only EC's
    code holds the rule. (tokens' designed-but-unbuilt `TIMED` rows are the same
    shape with the time in the row.)
20. **EC must accept every token it is given**, and cannot cheaply know whether it has:
    `open` calls `accept` each time.

21. **Rows outlive the trustee's record and carry no link to it.** A trustee that
    removes its record must itself guard the address space against reuse (the number of
    section 2, never given twice; found as a theft of an uncollected refund while ids
    were the client's).
23. **A tag chosen inside the transaction cannot be known to the client that funds
    it**: a number the escrow makes when the transaction runs forces a second tag (the
    seed) for the buyer's set-aside row, and the page learns the number only after the
    block, by the seed.
22. **The client side: a plugin authors only its own service's actions**, and the
    wallet's plugin has no function for "set aside from my balance into `{me, B, kind,
    tag}`". The owner's one-transaction opening needs one added to the wallet's plugin
    (`set-aside`); until then the site cannot open a deal.

24. **Found building the site** (platform and wallet, not the token rule): the
    platform's permission prompt for the wallet's `set-aside` names the asking app and
    the user but not what the transaction moves, so the New deal page states the deal
    itself before the one press; a legacy plugin call is run again after the vault is
    asked, so it must be deterministic and the page, not the plugin, draws the seed;
    a UI event arrives before its block can be read, so the page waits for the head
    block before asking again; `account.callAs` reaches client plugins only, so a page
    of a legacy plugin checks who it is entered as before each step (a small race
    remains); the wallet has no page for one address by trustee, kind and tag, so a
    ticket links to the token's Addresses page; the events reader answers the escrow's
    own `stepped.data` as null, so the digital memo of a step that moved nothing is not
    shown; the trustee's `heldBy` list is ordered by token first, so "what waits for
    me" walks one seek per token.

**Impossible**: nothing in the rule. Every step of the owner's specification maps.

## 9. As built, and not done

Built and run: the core over tokens' real rule (23 native tests), the service on a
simulated chain with the real token service (5 chain tests), the query service
(`escrow+1`; 11 native tests), the plugin (6), the site, and a browser walk of 34 steps
on a scratch chain with billing on (`ui/e2e/escrow.mjs`): a partial release with a memo,
collecting, finishing; a refund; a dispute resolved by the agent; a settlement; a claim
after a short term; a reclaim of an uncollected release. A whole walk of five deals cost
the buyer about 91,000 units of fuel of the 1,224,000 a new account is given.

The package is not in a boot's default set: `psibase install ... Escrow` after boot. No
token needs creating: a new account holds the network's token.

Not done: "take back" of a set-aside row is built but was never exercised in a browser
(the site cannot leave such a row behind); the "history is being indexed" notice is
untested (it does not arise on a fresh chain); no pass in real Safari; history shows the
first 50 lines; the action service's one-page memory report was not produced; two
openings in one block (two buyers, one seller, one seed) are tested natively only.
