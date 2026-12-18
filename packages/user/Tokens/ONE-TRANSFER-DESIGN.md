# tokens: one transfer rule over addresses

The design of gofractally/psibase#2404, written before the code. Lines marked **owner** are
decisions of the owner and are not this document's to change. Lines marked **chosen, to
confirm** are this document's choices where the owner has not decided; each has its reason
in section (g). Related: #2402 (few reads, gets not range calls), #2405 (indexers), #2333
(draws), #2341, #2325 (the design this replaces in part), #2332.

Project rules that bind it: there are no existing chains (no migration, no compatibility
code); a row nobody reads again is not kept; the action service's memory is limited and its
footprint test must pass unchanged.

**What step 3 changed** (gofractally/psibase#2582, built after this design; the reference
of what the code does is `docs/tokens.md`). Where this document says otherwise, this note
holds:

- Every transfer takes one number of the chain's sequence (`Seq`) and the transfer actions
  return it. A waiting transfer's tag is that number, not a hash; two transfers alike in
  everything wait as two rows.
- There is no history event. Every event is a UI event, and `Transferred` carries the
  transfer's number. What is kept of a transfer, with its memo and data, is its entry in
  the service's history log (main state, kept 18 months, billed to the transfer's payer).
  So "memo and data are in no row" now reads: in no address row; they are in the
  transfer's log entry.
- The two entries of a waiting transfer are linked by that number: it is the tag of the
  temporary escrow, the key of the sending entry, and `waited` of the entry that ends it.
- The query service's `eventsOf` is replaced by `transfersOf` and `transfersIn`; `history`
  pages by number.
- The memory test no longer limits the service's data bytes (pages and grow sites stay).
- A trustee also opens a row empty with no standing order: `setOrder(.., false, terms)`
  with the keep-zero term.

## (a) The address

`{trustee, beneficiary, kind, tag}` in one token: the trustee holds the funds for the
beneficiary. `kind` is one byte, `tag` one 64-bit number (0 for none; a tag needs a kind;
never text: as built the address is 25 fixed bytes, and it replaced a tag of 16 bytes
written as 32 hex digits). Every
amount of a token is at exactly one address. **owner:** every movement is a transfer from
an address to an address, without exception.

| kind | address | what it is |
|---|---|---|
| 0 none | `{a, a, 0}` | **a's own balance**. For the token's issuer this is its **treasury** (**owner**) |
| 0 none | `{t, b, 0}`, t ≠ b | an escrow with no type |
| 1 waiting | `{sender, receiver, 1, tag}` | **the temporary escrow of a transfer that waits**. Made only by a transfer that waits; never named as a destination |
| 2 unissued | `{issuer, issuer, 2}` | **unissued** = authorized − issued (**owner**). Mint takes from it |
| 3 retired | `{issuer, issuer, 3}` | **retired** (**owner**): both withdraw bits 0, nothing leaves it. Burn deposits into it |
| 4 to 15 | | reserved: refused in an address and in an offer |
| 16 up | `{t, b, kind[, tag]}` | whatever its trustee means by it, on the terms of the trustee's offer. **owner:** "tokens doesn't know about fuel when designing it": the kinds below 16 are only what the token rule itself needs, and no caller (an exchange, a billing service, a symbol service) has a kind, a rule or a name here. A **long-lived escrow** (both may withdraw, kept at zero) and a **one-way escrow** (one withdraw bit only; with the third-party bit, anyone pays in and only the trustee takes out, which is the form a billing service uses for prepaid resources) are terms a trustee offers |

**owner (6 December):** the issuer of a token is the ACCOUNT THAT CREATED IT, for good
(section "The issuer is an account"). The token row names it, written once at creation;
there is no NFT and no action changes it. **Draw permissions (#2333) are not addresses** (chosen, to confirm): a draw holds
no funds. It is a right of a named drawer to make a transfer out of the owner's address
"as if the owner had made it now", within limits; in the rule table it would be one more
line under "who may take". Not built here.

### What a row of an address holds

`amount` (u64), `terms` (u8) and `orders` (u8). Nothing else: **owner:** memo and data are
in no row. (Since step 3 they are in the transfer's log entry, which is no address row.)

`terms`, fixed when an escrow opens (from its trustee's offer), except the two arrival bits
of an account's own balance, which the account sets (`setState`):

| bit | name | set means |
|---|---|---|
| 0x01 | `TRUSTEE_WITHDRAWS` | the trustee may take funds out (**owner:** two withdraw bits) |
| 0x02 | `BENEFICIARY_WITHDRAWS` | the beneficiary may take funds out |
| 0x04 | `ANYONE_DEPOSITS` | **owner:** the third-party bit: somebody other than the trustee and the beneficiary may deposit. On an own balance this is **accept** |
| 0x10 | `REFUSES` | own balance only: a deposit by anyone else is refused, even one that would wait. This is **reject** |
| 0x20 | `KEEP_ZERO` | the row stays when it is empty |
| 0x40 | `ALL_OR_NOTHING` | **owner:** "all or nothing": funds leave this address only as the whole amount. Clear (the default, and what an own balance has), any part may be withdrawn. **Confirmed:** it constrains withdrawals only; a deposit of any amount arrives as the arrival rule says |

**owner:** "there is also the 3rd party bit, whether an escrow allows anyone other than
trustee or bene to deposit / withdraw", and then: "I mean stranger deposit, they cannot
withdraw." So it is one bit, for deposits. With it off only the trustee and the beneficiary
(and the issuer, below) put funds in, so the beneficiary's own deposit always lands. A
stranger never takes funds out: only the trustee and the beneficiary by their withdraw
bits, and the issuer by its right.

Nine settings do not fit one byte, so a row has two: `terms` (six bits, what the escrow
is, fixed when it opens) and `orders` (three bits that change during its life, each by one
named party).

An own balance with neither arrival bit is **ask** (the default; an absent row is amount 0
and ask). So accept / ask / reject are settings of the receiving address, and they are the
same two questions an escrow answers (does a third party's deposit land; is it refused),
with one difference: an own balance has somebody to ask, so "does not land" there means
"waits"; an escrow has nobody to ask, so there it means "refused".

`orders`, changed after the row exists:

| bit | name | who sets and clears it |
|---|---|---|
| 0x01 | `TRUSTEE_PROVES` | the trustee: its standing order for merkle events (**owner**) |
| 0x02 | `BENEFICIARY_PROVES` | the beneficiary: likewise (**owner**) |
| 0x04 | `FROZEN` | the token's issuer only (**owner:** "issuer control bit", "can be unfrozen") |

A row is removed when it is empty: amount 0, no `KEEP_ZERO`, not `FROZEN`, no standing
order, and (own balance) ask. The temporary escrow of a transfer that waits is removed when
it is taken, whatever its orders.

Unissued and retired have fixed terms and no orders: unissued is `TRUSTEE_WITHDRAWS`;
retired is `ANYONE_DEPOSITS` with both withdraw bits 0. The temporary escrow of a transfer
that waits is `TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | ALL_OR_NOTHING` (**owner,
confirmed**): accepting, refusing and cancelling each take the whole of it.

## (b) The rule table

One rule, in two halves that do not know of each other: may the funds LEAVE `from`, and what
happens when they ARRIVE at `to`. `S` is the sender of the action.

**owner (6 December): every transfer reads the token's record first** (issuer, settings,
and the override masks to come). Where the text below says the token row is read "only
when" something, that was the earlier shape: it is now always in hand, read once, and a
transfer of a token that does not exist says "token not found".

### Who creates a row

**owner:** "the principle, in general, only the trustee can create new escrows in their
namespace", and of an account's own balance: "no, the first payment to you is as a
beneficiary under someone else's trustee." So a row comes into existence only by an act of
its trustee, with no exception for own balances:

- **By the trustee's own transfer** into it, on the terms that transfer states (or, with
  none stated, both withdraw bits), or by **its `setOrder`** (section (c)).
- **Under the trustee's standing offer** for the kind: the offer is the trustee's prior act
  ("rows of this kind may be opened in my namespace on these terms"), so a beneficiary's
  deposit, or a stranger's where the offer takes strangers' deposits, opens the row with the
  offer's terms. With no offer, nobody but the trustee opens it.
- **An account's own balance `{a, a}` is made by a's own act**: accepting the token
  (`setState`, which opens the balance to deposits before anyone pays), claiming funds held
  for it (a transfer out of `{sender, a, ...}` into `{a, a}`), `setOrder` on it, or a mint
  for the issuer. A deposit never makes it. **The first payment of a token to an account is
  therefore an ordinary transfer that waits:** the funds are held at `{sender, receiver,
  waiting, tag}`, in the sender's namespace, made by the sender's act, on the waiting terms
  (the sender may take it back until it is claimed; all or nothing), and the receiver takes
  them by its own transfer, which makes its balance. It is not a special case: "accept"
  only ever meant that the receiver had already opened its balance to strangers' deposits.
- **Where an account's accept / ask / reject lives when it has no row** (to confirm):
  nowhere. No row is ask. There is no per-account default across tokens: accepting a token
  is the act that opens the balance for it.
- **(Replaced by "Accepting a token": an own balance is opened only by its account's
  `accept`, or by creating the token. The two cases below no longer make a row: a
  sender's balance is never removed, and an account that has not accepted cannot be
  frozen.)** Two acts of somebody else that did make an own-balance row: funds
  that leave an address whose trustee is X and go back to X's own balance (a receiver
  refusing a transfer returns it to its sender, whose balance may have been emptied by
  that very transfer) make X's balance if it is not there; and the issuer freezing an
  account's balance that has no row makes the row, frozen and empty. The alternative for
  the first is that a refusal fails and only the sender can cancel; for the second, that
  an unopened balance cannot be frozen (nothing can arrive at it but by its account's own
  claim, which the issuer could not then stop).

What follows for callers: every first payment of a token costs the receiver one claiming
transfer (two transfers, two memos, decision 9); a wallet shows held payments prominently
and claims on the user's press; a service that pays many new accounts (an airdrop, a
sponsor funding a sign-up, a refund) leaves rows in ITS namespace until each is claimed,
pays their storage as the writer of the rows, and can take any of them back (it is their
trustee) for as long as they are unclaimed. A service that wants its payments to land has
the receiver accept the token first, or pays into an escrow under its own offer.

### Leaving `from`

Checked in this order; the first that fails names the error.

1. `from` is `FROZEN` and S is not the token's issuer: refused (**owner:** "a freeze bit
   blocks incoming and outgoing tokens to that escrow"; "issuer not bound by freeze bit,
   freeze bit only binds the other parties"). The issuer's transfer goes through and the
   bit stays set. (Whether S is the issuer is asked only when a frozen row is met.)
2. S may take if any of:
   - S is the trustee and `TRUSTEE_WITHDRAWS` is set;
   - S is the beneficiary and `BENEFICIARY_WITHDRAWS` is set;
   - S is the token's issuer and the token has not denied it the right (**owner:** "recall
     is just the issuer using a right to transfer from any escrow"; "issuer has implied
     rights unless the token settings have denied the issuer the right"). This reads the
     token row, which names the issuer, and only when the first two do not allow it.
3. The amount is there; and it is the whole amount if `ALL_OR_NOTHING` is set, unless S takes by
   the issuer's right (**owner, confirmed:** the issuer, by its own right, may take part of
   an all-or-nothing escrow).

### Arriving at `to`

| `to` is | from S | result |
|---|---|---|
| any address that is `FROZEN` | anyone but the token's issuer | **refused** ("this address is frozen"), never left waiting (**owner**). The issuer's deposit is treated as if the row were not frozen, and the row stays frozen |
| own balance of X | X itself, or funds leaving an address whose trustee is X | **lands** (accepting, taking back, a release: nobody to ask) |
| own balance of X, `REFUSES` | anyone else | **refused** |
| own balance of X, `ANYONE_DEPOSITS`, transfer flag `WAIT` clear | anyone else | **lands** |
| own balance of X otherwise (ask, which is also what X has while it has no row; or `WAIT` set) | anyone else | **waits**: the funds go to `{S, X, waiting, tag}`, which S's act makes; X's row is not made |
| waiting (kind 1) | anyone | **refused**: made only by a transfer that waits |
| unissued (kind 2) | anyone | **refused**: nothing is un-issued (chosen, to confirm) |
| retired `{issuer, issuer, 3}` | anyone who may take from `from` | **lands**; `issuer` must be the token's issuer |
| an escrow that exists | its trustee or its beneficiary | **lands** |
| an escrow that exists | the token's issuer, by its right | **lands**, whatever the third-party bit says |
| an escrow that exists | anyone else | **lands** if `ANYONE_DEPOSITS`, else refused; refused also if the beneficiary could withdraw it and its own balance `REFUSES` the token |
| an escrow that does not exist, of a kind its trustee offers | as the three rows above, by the offer's terms | **opens under the trustee's offer**, with the trustee's terms, never the depositor's, and lands |
| an escrow that does not exist and is not offered | its trustee | **opens** with the terms the transfer states (`terms` ≠ 0), else with `TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS` (any part may leave), and lands |
| an escrow, with `WAIT` | anyone | **refused**: an escrow cannot acknowledge |
| anything else | | **refused** |

**The terms the sender expects (owner, 6 December).** `transfer` has one more plain byte,
`terms`: the terms the sender expects of the address the funds arrive at. **owner:** "yes,
fold it into transfer, delete deposit, and if it is a single byte, don't make it optional
just make the default value (0) the expected behavior." So there is ONE `transfer` and no
`deposit` action (it existed for a day; `DECISIONS-RECORD.md` 46).

- `terms` = 0 states nothing: the ordinary behaviour of the table above (the funds land
  on whatever terms the row has, or the offer's for a row the transfer opens).
- `terms` ≠ 0 has ONE READING, for everybody (**owner, 6 December, from #2410**): "the
  terms this transfer expects the destination to have, creating it so if the sender is
  the one who creates it". Where `to` is an escrow:
  - a row that exists must have exactly these terms, else the transfer is refused ("the
    address's terms are not the terms the depositor expects"), for a depositor and for
    the row's own trustee alike;
  - a row a deposit opens under its trustee's offer must open with exactly these. What
    the depositor was shown is what is enforced: a trustee cannot withdraw its offer,
    set the row up on other terms, publish the offer again and take a deposit that
    stated the published terms. The trustee's own opening transfer is held to its
    public offer the same way;
  - **a row its TRUSTEE opens where it offers nothing for the kind OPENS WITH THESE
    TERMS**, checked as `setOrder`'s are (only bits an escrow can have, at least one
    withdraw bit: "no such escrow terms"). So one transfer sets an escrow up on chosen
    terms; before, that took `setOrder` on, the transfer, `setOrder` off.
- It is not looked at for an own balance or for retired.
- **0 is unambiguous: no row has the terms 0.** An offer and a set-up need at least one
  withdraw bit (open question 9), an own balance has both, a waiting transfer's escrow
  has both; only retired has neither, it is not a row, and nothing is stated for it. A
  test holds this (no stored row and no offer has terms 0, over the random sequences).
- **Still the owner's to decide:** whether a transfer into ANOTHER trustee's escrow MUST
  state terms (0 refused there), or may leave them unstated as now.

### By kind

| kind | who may take | who may deposit | arrival | the issuer, beyond that |
|---|---|---|---|---|
| own balance `{a,a,0}` | a | anyone | lands / waits / refused by a's accept, ask, reject; lands from a itself or from what a held | transfer from it; freeze and unfreeze it |
| treasury (the issuer's own balance) | the issuer | anyone | as any own balance | (it is the issuer's) |
| unissued | the issuer (its trustee) | nobody | refused | none: not frozen, nothing else to take |
| retired | nobody, the issuer included | anyone who may take from the source | lands | none: not frozen, nothing leaves |
| waiting | the sender (trustee) and the receiver (beneficiary), whole only | nobody; it is made by the transfer that waits | n/a | transfer from it; freeze and unfreeze it. Frozen, it can be neither accepted nor refused nor taken back by its parties until unfrozen (the issuer could move it) |
| one-way escrow | the one party whose withdraw bit is set | by its terms | lands or refused | transfer from it; freeze and unfreeze |
| long-lived escrow (both withdraw, kept at zero) | both parties, any part | trustee; beneficiary | lands or refused | transfer from it; freeze and unfreeze |
| one-way escrow with the third-party bit (only the trustee withdraws) | the trustee, any part | anyone | lands, without the beneficiary having accepted the token: it cannot withdraw it, so it is given nothing it could refuse | transfer from it; freeze and unfreeze: **no exemption** (chosen, to confirm) |

The issuer's rights are implied on every address of its token unless the token has denied
them (**owner**): to transfer from any address whatever its withdraw bits and its freeze
bit, to deposit into any escrow whatever its third-party bit and its freeze bit, and to set
and clear the freeze bit. One thing they do not override (chosen, to confirm): an account's
accept, ask or reject of the token on its own balance, which is the account's consent to
holding the token and not a term of an escrow; the issuer's transfer to a balance lands,
waits or is refused like anybody's.

**No kind is exempt from the issuer's rights.** A kind above 15 means
what its trustee says, and kind 2 can be offered by any trustee, so an exemption by kind
would be a place to put funds out of the issuer's reach. The token a network bills in must
therefore be one whose issuer has given both rights up, and the billing service takes no
other (`init_billing` refuses it; the network's own token is created with both given up): a
frozen prepaid escrow fails that account's every transaction at settlement, and a frozen
balance of the billing service fails everybody's. That is the billing service's choice of
token to make, not a rule of this one.

**A token gives the issuer's rights up with two settings, each of which cannot be turned
off again** (chosen, to confirm: two, since freezing and taking are different powers and a
holder may rely on one without the other):

| `setTokenConf` bit | name | once set |
|---|---|---|
| 1 | `unrecallable` (as today) | the issuer moves funds only as any other party does: no transfer by the issuer's right, in or out, and a freeze binds it like anyone |
| 2 | `unfreezable` | the issuer no longer sets `FROZEN`. It may still clear it, so nothing stays frozen for ever |

(As built: `setTokenConf(token, setting)` takes the bits to turn on, the values `createWith`
takes; it took an index, 0 and 1, and an `enabled` flag before.)

### Every action, as a transfer or not

| today | after |
|---|---|
| `transfer(token, from, to, amount, memo, data, requireAck)` | `transfer(token, from, to, amount, memo, data, flags, terms)`: THE rule. `requireAck` is the flag `WAIT` (chosen, to confirm); `terms` is what the sender expects of the destination, 0 for nothing stated (**owner**) |
| `mint(token, amount, memo)` | alias: transfer from `{S, S, unissued}` to S's own balance. Only the issuer is that address's trustee |
| `burn(token, amount, memo)` | alias: transfer from S's own balance to `{issuer, issuer, retired}` |
| `deposit(.., flags, terms)` (built for a day) | **gone** (**owner**): it is `transfer` with `terms` ≠ 0 |
| `recall(token, from, amount, memo)` | **gone** (**owner**). The issuer makes an ordinary `transfer` from the address, to where it likes (to retired, to destroy as recall did) |
| accept a waiting transfer | transfer from the waiting escrow to the receiver's balance, by the receiver, with the receiver's memo |
| refuse / send back | transfer from the waiting escrow to the sender's balance, by the receiver, with the refuser's memo |
| cancel | the same transfer, by the sender |
| deposit, withdraw, release, a fill between two holdings | transfer |
| a caller's prepayment, settlement and refund (billing does these) | transfer |
| `getBalance(token, account)` | alias: `getEscrow(token, own balance of account)` |
| `setState(token, state)` | **not a transfer**: sets the arrival bits of S's own balance |
| `setOffer(token, kind, terms)` | **not a transfer**: the terms S offers as a trustee |
| (new) `setOrder(token, address, on, terms?)` | **not a transfer**: sets or clears S's own standing order on the row, and is how its trustee sets an escrow up before it is funded (**owner**) |
| (new) `freeze(token, address, frozen)` | **not a transfer**: the issuer sets or clears `FROZEN` |
| `create`, `setTokenConf`, `setIcon`, `removeIcon`, `setName`, `init`, `getToken`, `getOffer` | not transfers. (`setSymbol` is gone with the symbol service; `nftMoved` is gone: "The issuer is an account". `getToken` answers the record and the totals row together) |
| (new) `createWith`, `createNamed`, `accept`, `allowHolder`, `denyHolder`, `forgetHolder` (one action, `setHolder`, before), `setProxies`, `giveUpProxy`, the base actions, `issuerEvent`, `cancel`, `sweep` | not transfers (the base transfer is THE rule run as the issuer): sections "Accepting a token", "Issuer overrides", "Cancelling an issuance" |

### Errors that change

| case | today | after |
|---|---|---|
| transfer of a token that does not exist | "token not found" | "token not found" (every transfer reads the token's record; for a while this said "insufficient balance" or "not authorized") |
| transfer from an address the sender is no party of | "insufficient balance" (escrow absent), else "not authorized" | "not authorized", unless the sender is the issuer acting by its right |
| a claim, a payment, `setState`, `setOffer`, opening a row, a freeze, for an account that has not accepted the token | n/a | "the account has not accepted this token" |
| `accept` by an account the issuer rejected, or did not approve | n/a | "the issuer has rejected this account"; "the issuer has not approved this account" (or the issuer's own message) |
| a transfer that states `terms` the destination escrow does not have | n/a | "the address's terms are not the terms the depositor expects" |
| any action of a cancelled token | n/a | "this token is cancelled" |
| a base action or `issuerEvent` on a token that does not proxy its group | n/a | "this action of the token is not proxied" |
| a party without its withdraw bit | "only the trustee may move these funds" | "the sender may not take from this address" |
| flags with an unknown bit | n/a | "no such transfer flags" |
| either address frozen, sender not the issuer | n/a | "this address is frozen" |
| retired or unissued named with an account that is not the issuer | n/a | "not an address" |
| `mint`, `burn`, `accept`, `setOffer`, `setState`, `freeze`, `setTokenConf`, icons, `setName` on a missing token | "token not found" | the same. (`setState` did not read the record for a while and said "the account has not accepted this token"; it reads it again, for the cancelled mark) |
| `recall` | its own errors | no such action |

## (c) The flags byte of a transfer, the row's orders, and setting an escrow up

| flag | name | meaning |
|---|---|---|
| 0x01 | `PROVE` | **owner:** a merkle event for this transfer only |
| 0x02 | `WAIT` | the transfer waits for acknowledgement even where it would land (today's `requireAck`; chosen, to confirm that it lives here) |

Other bits are refused.

- **owner:** the row keeps the trustee's standing order and the beneficiary's; the standing
  order covers transfers FROM the escrow, whoever makes them.
- **A transfer emits a merkle event when any of three bits is set** (**owner:** "OR all the
  bits"): its own `PROVE`; `TRUSTEE_PROVES` on the row it leaves; `BENEFICIARY_PROVES` on
  the row it leaves.
- **owner:** "lets have a dedicated action for setting standing order bits."
  `setOrder(token, address, on, terms?)`: a party of an address sets or clears ITS OWN bit
  on that row (the trustee the trustee's, the beneficiary the beneficiary's; an account
  that is both, both), without moving funds. It never changes an amount or the freeze bit.
  2 gets (the token's record, which every action reads, and the row), 1 put.
- **A transfer's flags change no row** (to confirm: the reading under which the dedicated
  action replaces the two flags that set and cleared an order; so there is no question of
  which row a flag acts on, nor whether a setting or clearing transfer is itself proven).
- **owner:** "a row that doesn't exist is created and sets the bits. This is how you would
  setup a new escrow account before funding it." Where the address has no row,
  `setOrder(.., true, ..)` OPENS it, at amount zero, with the caller's bit. By the creation
  principle of section (b) the caller must be the address's trustee (an account, for its
  own balance); a beneficiary is refused there, and on a row that exists sets or clears
  only its own bit.
- **The terms such a row opens with**: where the trustee offers that kind, the offer's, and
  terms given in the action must equal them (a depositor relies on the public offer; a
  trustee that wants other terms uses another kind or changes its offer first). With no
  offer for the kind: the `terms` the trustee gives; with none given, both withdraw bits. So the action is the general "set an escrow up" action, and an
  escrow set up this way and one opened by a first deposit under the same offer are the
  same row. On a row that exists `terms` is left out (or equal): terms are fixed at
  opening. An own balance takes none: it opens as ask. The offer table is still needed: it
  is the trustee's standing terms for rows that OTHERS' deposits open.
- **A row with a standing order is kept at zero** (to confirm): that is what keeps an
  escrow that was set up and not yet funded, and what lets an order on a balance or an
  escrow survive the balance touching zero. Withdrawing the order removes an empty row
  again (unless its terms keep it at zero): that is how an unfunded escrow is taken down.
  One exception: the temporary escrow of a transfer that waits goes when it is taken,
  whatever order it had; it is taken whole, once, and never read again.
- **The sender of a transfer that waits who wants its acceptance proven** sends two actions
  in one transaction: the transfer, then `setOrder` for the temporary escrow's address, of
  which it is the trustee. The acceptance, a refusal and a cancellation are then all
  proven, without the receiver asking. (Recommended over setting the escrow up first: the
  temporary escrow's tag is made from the transaction and the transfer's particulars, so
  its address is known only once the transfer has run, and `setOrder` does not open an
  address of the waiting kind. Either order would give the same events.)
- **The issuer has no standing-order bit.** It is not a party; it uses `PROVE` on its own
  transfers. Unissued and retired carry no orders.

## (d) Events

(Step 3 replaced the history event by the history log and the hash tag by the transfer's
number: see the note at the top. The section is kept as it was designed.)

- **owner:** every transfer emits one history event and one UI event; both carry the memo
  and the data; no row does.
- The history event `transferred`: token, the two addresses whole (trustee, beneficiary,
  kind, tag of each), amount, flags, memo, data. `to` is where the funds are after the
  transfer: for one that waits, the temporary escrow, not the receiver's balance.
- The UI event `Transferred` is the same plus the terms and orders of both rows as they
  are after the transfer, so that a page holding part of an account's lists applies it
  without asking.
- The merkle event `transferred` (when (c) says so): token, both addresses, amount, memo,
  data.
- Mint, burn and what was recall are transfers and emit exactly these; the separate
  `Minted`, `Burned` and `Recalled` events are gone. A transfer that touches unissued or
  retired also emits the public UI event `Supply` (issued, retired).
- **owner:** a waiting transfer is two transfers, each with its own memo and its own
  history event: the send (sender's memo) and the acceptance (receiver's memo). A refusal
  is a transfer back with the refuser's memo. A transfer that lands at once is one event.
- **What links the two events of one waiting transfer: the temporary escrow's address**
  (chosen, to confirm): token, sender, receiver, tag. It is `to` of the sending event and
  `from` of the event that ends it (accepted, refused, cancelled, or passed on), and no
  other transfer has it. The tag is the first 8 bytes of sha256(transaction id ‖ from ‖ to
  ‖ token ‖ amount ‖ memo ‖ data), read as a number, 0 made 1 (it was the first 16 bytes;
  it is to become the transfer's sequence number once the chain gives one). The stored
  `transferred` event keeps both tags as signed 64-bit numbers with the tag's bits, which
  the history store reads back and seeks exactly. The history index gets an index over the
  destination tag, so a page finds the sending event of a waiting row, and with it the
  sender's memo, by one indexed read. (Two transfers alike in every one of those within one
  transaction share the escrow, as today: two sending events, one row of the sum.)
- Settings changes keep their UI events (`StateSet`, `OfferSet`, and a new `OrdersSet`, with
  the row's terms, to the row's parties when `freeze` or `setOrder` changes or opens a row).

## (e) Totals

**owner:** totals are kept; **owner (5 December):** those no action reads back are kept out
of the block thread, by the indexer of #2405, which is not built.

| total | where | why | cost per transfer |
|---|---|---|---|
| authorized (`max_issued`), per token | the token's record, objective | the rule reads it: unissued = authorized − issued bounds a mint | none: the record is read by every transfer anyway, and never written by one |
| issued, per token | the token's totals row, objective | the rule reads and writes it on a mint | none, unless the transfer leaves unissued: the totals row, 1 get and 1 put |
| retired, per token | the token's totals row, objective | it is the amount at the retired address, which is an address like any other and must add up (the record names the issuer whose retired address it is; an earlier text said "the NFT": replaced by "The issuer is an account") | none, unless the transfer arrives at retired: the totals row, 1 get and 1 put |
| per account and token: what it holds as trustee, what is held for it | **not in objective state** | no action reads them | none |

Until the indexer exists the per-account figures are derived where they are shown: the
query service returns an account's rows (its own key range, and the by-trustee list below),
a page at a time, and the view sums what it holds and keeps the sum current from the UI
events, which carry each row's terms. For an account whose lists fit a page (a hundred
rows) the totals are exact; for a longer list the wallet says "and more", as it already
does for the lists themselves. An exact total for a trustee of thousands (an exchange)
waits for the indexer. This is workable without touching the transfer path; it is the one
place where the interim answer is weaker than a stored total.

Invariants, held by the tests after every action: the sum of every address of a token other
than unissued and retired = issued − retired; unissued = authorized − issued ≥ 0; retired
only grows. (Sweeping a cancelled token lowers `issued` by what each removed row held, so
the first holds there too.)

## (f) Storage, and the reads and writes

| table | key | value | database |
|---|---|---|---|
| Settings | | last token number | objective |
| Token | id | precision, flags (settings), `proxies`, `may_proxy`, issuer, max_issued, cancelled (0, or the time from which anyone may sweep), and the token's public totals (transfers, custody moves, their volumes as one 128-bit number each, holders, day). Read by every action; written when a setting changes and by a movement that changes the totals. (It had a `symbol` member and a second index by symbol before.) | objective |
| Totals | token | issued, retired. Written by a mint, a burn and a sweep; removed with the record | objective |
| Icon | token | handle: the 36 bytes of the content id of an image in the content store (a sha-256 of a file in `sites` before) | objective |
| Name | token (also by issuer, name) | issuer, name: one 64-bit number | objective |
| **Address** | (beneficiary, token, trustee, kind, tag) | amount, terms, orders | objective |
| Offer | (trustee, token, kind) | terms | objective |
| Holder | (token, account) | approved or rejected: what the issuer recorded in advance | objective |
| Issued | (issuer, token) | nothing | **write-only database**: the tokens an account issues, written once at creation |
| Accepted | (token, account) | nothing | **write-only database**: who accepted a token whose issuer sees all, written at acceptance |
| ByTrustee | (trustee, token, beneficiary, kind, tag) | nothing | **write-only database**: a display index, written when a row with trustee ≠ beneficiary is made or removed, read by queries only, never by an action |

One form for every address: an own balance is the Address row `(a, token, a, 0, 0)`. There
is no balance record, no escrows packed into a record, no pending table, no second index in
objective state. Unissued and retired are not rows: they are the token's own numbers (its
record's `max_issued` and its totals row), named as addresses (see (g)). The key starts with the beneficiary and then the token, so
"everything of mine" and "everything of mine in this token" are each one range for a query;
an action only ever gets by the whole key.

Reads and writes of the service's own rows (g = get, p = put or remove; no range call on
any of these paths, today or after). "Today" is `bytemaster/head` a382f3f87, counted from
the code with the read-once change in; phase 2 measures both on a node.

| case | today | after |
|---|---|---|
| a transfer that lands, balance to balance | 3 g (token, 2 records), 2 p | **3 g** (the token's record, the two rows; it was 2 until the owner decided every transfer reads the record), **2 p** |
| a transfer that waits: the send | 4 g (token, 2 records, pending row), 4 p (2 records, the row under 2 keys) + the transaction's id | **4 g** (the record, from, to, the waiting row), **2 p** + 1 display-index put + the transaction's id |
| its acceptance | 4 g, 4 p | **3 g** (the record, the two rows), **2 writes** (1 put, 1 remove) + 1 display-index remove |
| its refusal or cancellation | 4 g, 4 p | **3 g, 2 writes** + 1 display-index remove |
| mint | 2 g (token, record) + a call to `nft`, 2 p | **3 g** (the record, the totals row, the treasury), **no call**, **2 p** (totals, treasury); it was counted 2 g while the totals were in the record |
| burn | 2 g, 2 p | 3 g, 2 p (as mint) |
| deposit into an escrow that exists (a `transfer`, with or without `terms` stated) | 3 g, 2 p | **3 g, 2 p** |
| billing, before the run: can the payer pay | an action into tokens (`getEscrow`): 2 g | **1 g by billing itself**, of the row it is trustee of; tokens is not entered |
| billing, settlement | an action into tokens: 4 g, 2 p | an action into tokens: **3 g** (the billing token's record, the payer's fuel row, billing's balance), **2 p** |
| billing in one transaction | tokens entered **2** times by billing (3 with the user's own transfer), 6 g | entered **1** time by billing (2 with the user's), 4 g (billing's own 1 and the settlement's 3) |

(Until 6 December no transfer read the token row unless it left unissued, arrived at
retired, or was made by the issuer's right. Every transfer now reads it, once, first; the
"after" column counts it, and is what a node measures: section "As built: reads and
writes, measured".)

## (g) Open questions, each with a recommendation

All **chosen, to confirm**.

1. **Which totals.** Objective: authorized, issued, retired, per token, in the token row.
   Per account: none objective; derived (section (e)). *Why:* only those three are read by
   the rule; #2405 keeps the rest off the block thread.
2. **(Its NFT wording is REPLACED by "The issuer is an account": the issuer never changes,
   there is no `nftMoved`, and the numbers are the record's `max_issued` and the totals
   row.)** **Do unissued and retired belong to the token or to the issuer account.** To the token:
   they are numbers of the token row, named `{issuer, issuer, kind}` with the issuer being
   the account the token row holds, which follows the NFT. Nothing but that one field moves
   at `nftMoved`; the new owner is the trustee of both from then on and the old one of
   neither. *Why:* no rows to move and no call to `nft` on mint, burn or an issuer's
   transfer. A token whose NFT was burned has no issuer: nothing minted (as today), nothing
   retired (new), no freeze, no issuer's transfer.
3. **What "irreversibly" means where the issuer may take.** The owner decided freeze, and
   the issuer's transfer from any address as an ordinary transfer. So: funds are
   irreversibly with the receiver when they are at an address the sender has no withdraw
   right over (the receiver's balance, or an escrow whose trustee bit is clear when the
   sender is its trustee), on a token that is `unrecallable`. On a token that is not, a
   proof says where the funds went, and the issuer's later transfer is itself a transfer
   with its own events (and a merkle event where a standing order asks). A reader of a
   proof checks the token's setting. *Why:* the proof is of a movement, not of a balance.
4. **A transfer's flags change no row's orders**; only `setOrder` does (section (c)). *Why:*
   one way to change a bit, and no question of which row.
5. **`setOrder` opens an absent row with the terms given, else the trustee's offer, else
   both withdraw bits**, and is refused for the waiting kind. *Why:* one action sets an
   escrow up whole; the same row results as from a first deposit under the offer.
6. **A standing order keeps its row at zero, except on a waiting transfer's temporary
   escrow.** *Why:* an escrow set up before funding must stay, an order should outlive an
   empty balance, and a taken transfer should leave nothing. **No row is ask**; there is no
   per-account default. **A refusal makes the sender's balance row if it is gone; the
   issuer's freeze makes an unopened balance's row** (section (b), "Who creates a row").
7. **What links the two events of a waiting transfer:** the temporary escrow's address.
   *Why:* it is already in both events and unique; an id would be a second name for it.
8. **Accept is `ANYONE_DEPOSITS` on an own balance; reject is `REFUSES`**, which needs a bit
   of its own because "not accept" on a balance is ask. **The issuer's rights do not
   override an account's accept, ask or reject on its own balance.** *Why:* that setting is
   the account's consent to holding the token.
9. **An offer with both withdraw bits clear is refused.** Only retired has neither. *Why:*
   funds nobody can take are retired funds that the totals would not count as retired.
10. **Nothing is deposited into unissued.** *Why:* a burn is then permanent, as today.
11. **`requireAck` becomes the flag `WAIT`.** *Why:* one byte of the sender's wishes.
12. **The issuer's rights:** no kind exempt; two token settings (`unrecallable`,
    `unfreezable`), neither reversible (a third, `uncancellable`, came with "Cancelling
    an issuance"; a token that may be proxied keeps all three rights); the
    freeze does not bind the issuer in either direction (**owner**), on its own addresses
    as on others'; `unfreezable` still lets it unfreeze; an `unrecallable` token's issuer
    is bound by a freeze like anyone, on its own addresses too (it can still clear the bit
    where the token lets it). A freeze binds nobody once the token has no issuer. *Why:* section (b).
13. **A frozen address that is empty keeps its row** while frozen. Freezing an own balance
    that has no row makes one; an escrow that is not open has no terms to keep and cannot
    be frozen until it is opened. *Why:* otherwise a freeze would not hold against the next
    deposit.
14. **Draws (#2333) are not addresses.** Section (a).
15. **The by-trustee list is in the write-only database**, not objective state, until the
    indexer takes it. *Why:* it is a display index; an action never reads it.
16. **A third party's deposit into an escrow its beneficiary could withdraw is refused when
    the beneficiary rejects the token** (kept from today; costs a third get on that path).

## (h) What changes for callers

- **Declarations** (`rust/psibase/src/services/tokens.rs`, `include/services/user/Tokens.hpp`):
  `transfer` takes `flags` for `requireAck` and the byte `terms` (0: nothing stated);
  there is no `deposit`; `recall` goes; `setOrder` and `freeze` come; `createWith` takes
  `may_proxy`; `setProxies`, `giveUpProxy`, the base actions, `issuerEvent`, `readAs`,
  `cancel` and `sweep` come; the issuer's handlers (`onTransfer`, `onAccept`,
  `onSetOrder`, `onSetOffer`, `onRead`) are declared for issuers to implement;
  the settings constants become the terms bits; `TokenRow.burned` is `retired`; a reader of
  one address row by key, for a trustee that needs its own holding without entering the
  service.
- **Query service and views:** one list of an account's rows by key range (own balance,
  what is held for it, what waits for it: told apart by the key) and one by-trustee list
  (what it holds for others, what it sent that waits); no totals in any row, the view sums;
  a waiting row has no memo, the query attaches the sending event's from history by the
  tag. History is one event, `transferred`; a mint is a row whose `from` is unissued, a burn
  one whose `to` is retired.
- **Plugin and pages:** `transfer.*` build the same transfers with `flags`; the issuer's
  recall becomes a transfer from the address to retired, and freeze / unfreeze is new; the
  receiver's memo on accept and the refuser's on decline are new inputs; the two memos of a
  completed waiting transfer are shown from its two events.
- **VirtualServer (billing):** one caller among others. **owner:** "fuel is a 3rd party
  deposit with vserver on behalf of the recipient based on standing offer", and "fuel can
  just be measured in PSI". So:
  - Fuel is the network's token held at `{vserver, account, kind}`, a kind of vserver's own
    range (16 up). There is no second unit and no conversion: the row's amount is the token's
    (nothing in VirtualServer or in this service kept one before either; its balance cache
    counts the same units).
  - vserver publishes a standing offer for that kind: the trustee withdraws, anyone
    deposits, kept at zero; the beneficiary does not withdraw (prepaid resources are not
    taken back out, and so a stranger's deposit cannot be refused by an account that
    rejects the token: the account is given nothing it could withdraw).
  - Buying fuel for an account is anyone's deposit into that address: the account itself, a
    sponsor at sign-up, another app. The row opens under vserver's offer; the account need
    not hold or accept the token, so a new account's first transaction is payable with no
    claim. (Sign-up today: the sponsor calls `genesis.welcome`, which deposits the new
    account's fuel into exactly this address; that path needs no change. The welcome
    balance it also pays is a transfer that WAITS, held by genesis for the account:
    `welcome` accepts nothing as the account, which accepts the token and claims the
    payment itself. **owner**, 6 December 2026; before that `welcome` accepted the token
    as the account, which no service may do for a user.)
  - Consumption is vserver's own withdrawal at settlement: one transfer per payer, its only
    entry into this service in a transaction. The check before the run reads that one row
    itself: one get, no action. It does so with its privilege (the platform lets no
    ordinary service open another's tables), and only for rows it is the trustee of.
  - `init_billing` takes only a token with `may_proxy` 0 that is `unrecallable`,
    `unfreezable` and `uncancellable` ("Issuer overrides" j).
  - Its differential test's baseline is replaced on purpose in the commit after the change
    (a commit cannot name its own hash).
- **Possible later, not proposed for now:** fuel as a number in vserver's own table, credited
  when the token is transferred to vserver and decremented per transaction, so that a
  transaction never enters this service (0 entries, 0 gets and 0 writes here, against 1
  entry, 3 gets and 2 writes in the shape above, and 2 entries, 6 gets and 2 writes
  today). The owner chose fuel in the network's token under the standing offer; this note only records
  what the other shape would save: the settlement transfer's two gets and two writes of
  this service's rows and the cost of entering it, per payer per transaction, at the price
  of fuel no longer being an address of the token (no refund path, no history entry, no
  proof, unless vserver builds them).
- **Since built, as the owner then decided (gofractally/psibase#2408):** vserver keeps a
  credit per payer in its own table and charges it per transaction with no entry into this
  service; fuel that is bought still arrives in the escrow above, under the same offer, and
  vserver takes it WHOLE into the credit, in one transfer, only when the credit runs low.
  So the lines above about consumption ("one transfer per payer" at settlement, the read
  before every run) describe what billing did before that: see
  `packages/system/VirtualServer/DECISIONS-FOR-REVIEW.md` and its tests
  (`service/src/tests/credit.rs`). Nothing of this service changed for it.
- **Symbol:** removed since, with its package: a token is called by its issuer's name of it.
- **Genesis, Invite, Credentials' test:** the same mechanical changes. Every typed caller
  of `transfer` passes `terms`: billing passes 0; the wallet's deposit into somebody
  else's escrow passes the terms it showed the user.
- **Exchange:** it calls the old `tokens` service, not this one; nothing changes for it
  here. Its balances are the model for the long-lived escrow in the table.

## Accepting a token (owner, 5 December; built; C is the `ACCEPT` proxy of "Issuer overrides")

**owner:** holding a token as TRUSTEE means being bound by its issuer's terms, an own
balance being the case where trustee and beneficiary are one account. So an account may
offer to hold a token for others only if it has agreed to the issuer's terms; and a
beneficiary withdraws into its own balance only by accepting them. "Acceptance should be a
separate act with its own event, and a call back to issuer who can accept or reject a
specific account in advance."

### A. The act

`accept(token)`: the sender accepts token K, which is agreeing to its issuer's terms. It is
what lets the account HOLD K as a trustee at all: its own balance `{a, a}` and any row
`{a, B, ...}`.

- **Where the fact lives: the own-balance row's existence IS the record.** `accept` opens
  `{a, a}` at zero, and an own-balance row is never removed again (it was removed when
  empty and "ask"). So no transfer pays for the fact: a transfer that lands reads the two
  rows it read before, and "the receiver has a row" is "the receiver has accepted".
- It emits its own event, `Accepted(token, account)`: streamed to the account (it was
  also stored as the history event `accepted`, removed since: who accepted is the balance
  row, and the display index `Accepted` for an issuer that sees all), and to the issuer only where the token was
  created letting its issuer see all. (This said "public": changed, since the chain's
  content is private by default; chosen, to confirm.)
- **A claim no longer accepts by itself.** A transfer that would land funds in `{a, a}`
  where there is no row is refused ("the account has not accepted this token"), whoever
  sends it: the account's own claim, funds coming back to it, the issuer's move. The
  wallet sends `accept`, then the claim, in one transaction.
- Accepting twice is nothing (no event). There is no "un-accept": an account that wants no
  more of a token empties its balance and sets its deposits to refuse.

### B. Trustees must have accepted

Every act that puts funds, or the possibility of funds, in a's namespace needs `{a, a}` to
exist: `setOffer`; `setOrder` opening a row; a transfer that opens `{a, B, ...}` (by a's own
act: the offer path cannot be reached without `setOffer`); and a transfer that waits, whose
temporary escrow is `{sender, receiver, waiting}`. The last is always so already: the
sender moves funds out of a row it can take from, and to hold them it had accepted. Checked
by one get of `{a, a}` on the paths that open a row (which already read it or the offer),
never on a transfer between rows that exist.

- Billing: `init_billing` accepts the billing token as vserver (it did, as `setState`; it is
  now `accept`). A fuel escrow's BENEFICIARY has accepted nothing and need not: it is not a
  trustee, and cannot withdraw.
- The issuer has accepted its own token by being its issuer: `create` opens the creator's
  balance row. (There is no NFT and no change of issuer any more.)

### C. The issuer's say: the `ACCEPT` proxy

Reading of "a call back to issuer who can accept or reject a specific account in advance".
It was first built as two token settings (`approves-holders`, `open-to-all`) and a call
`holderAsks`; it is now the `ACCEPT` group of "Issuer overrides", with the same meaning:

1. **In advance.** A table `Holder`, keyed (token, account), value: approved or rejected. Set
   and cleared by the token's issuer (`allowHolder(token, account)` approved,
   `denyHolder(token, account)` rejected, `forgetHolder(token, account)` none; one action
   `setHolder(token, account, 0 | 1 | 2)` before). Read only by `accept`. UI event `HolderSet` to the account and the issuer.
   A record is taken only while `ACCEPT` is in the token's `may_proxy` (else "the token is
   open to all"); taking one away is never refused.
2. **The callback.** When an account that has no balance row accepts K, the issuer has
   recorded nothing for it, and `ACCEPT` is in the token's `proxies`, the service calls
   `onAccept(token, account)` on the issuer's account, with the three outcomes of every
   proxied call: it aborts (the `accept` fails with the issuer's message); it returns
   "continue" (the built-in runs from its first read and opens the balance: approval,
   unless the issuer recorded a rejection while it was asked); it returns "handled" (no
   balance row is opened: the issuer keeps its own record of who holds). The balance row
   is written AFTER the call returns. The call carries the token's number: one account
   may issue several tokens. **An issuer's author must check that the caller is the
   token service**: anybody can call that action.
3. **Whether holders need the issuer at all is the `ACCEPT` bit of `proxies`** (what
   `approves-holders` was). Clear: anyone accepts, unless rejected in advance; no call is
   made. Set: an account accepts only if approved in advance, or, where the issuer is a
   service, if the callback lets it. An issuer that is a plain account has no callback:
   with the bit set it runs an allow-list by (1) alone (the call to an account with no
   service cannot be made, which is the refusal).
4. **The right is `ACCEPT` in `may_proxy`, and giving it up is `giveUpProxy`** (what
   `open-to-all` was): after it the bit is off for good, recorded rejections stop
   binding, and only `forgetHolder` is taken: records are only taken away (that is how they are removed: one
   action cannot sweep a table). (To confirm: or a rejection binds for ever.) A token
   made by plain `create` has `may_proxy` 0 and is open to all from the start; and a
   token with `ACCEPT` in `may_proxy` is a token that may be proxied, with what that
   requires ("Issuer overrides" g).
5. **Cost:** `accept` reads the token's record, the balance row and (unless the token is
   open to all) the `Holder` record: 3 gets, 1 put (2 gets where the token is open to
   all), and the one call where the bit is set and nothing is recorded; after a
   "continue" the three are read again. Once per account and token.

### D. A rejection in advance does nothing to what an account already holds

It stops an account that has not accepted from accepting. An account that holds K keeps
it and goes on using it; the issuer's tool for that is the freeze, where it kept it.

### E. Two ideas, two names

- **Accepting the token** (`accept`): once, about the issuer's terms; makes the balance.
- **What happens to strangers' deposits into the balance** (`setState`, unchanged in name
  and values: 0 they are held under the sender, 1 they land, 2 they are refused). It needs
  the balance: `setState` by an account that has not accepted is refused.
- How they combine: an account that has NOT accepted K: everything sent to its balance is
  held under the sender, whatever it would have set (it has no setting), and it can take
  none of it in until it accepts. One that has: by its `setState`.

### F. Funding a new account

`genesis.welcome` accepts nothing for the new account and sets nothing for it (**owner**,
6 December 2026: "how did I get any PSI *before* I agreed to its terms?"). It sends the
welcome balance as a transfer with `WAIT`: the funds sit at `{genesis, account, waiting}`
and the account's own balance is 0, with no row, until the account accepts the token (its
issuer's terms page, or the wallet) and claims the payment by its own transfer. Genesis,
as the sender, could take an unclaimed one back; nothing it has does (to decide). Fuel
needs no acceptance by the account: it is the beneficiary of billing's escrow, not a
trustee, so a new account transacts at once.
Invite's deposits and holdings are in the invite service's namespace (it accepts the
billing token when it opens its offers); an invited account holds nothing until it claims.

### G. The wallet

"Accept this token" before Claim, with what the issuer may still do (take, freeze, cancel:
given up or not; whether it chooses its holders, which is `ACCEPT` in `proxies`; what else
it proxies or may come to); a token the issuer has rejected the account for says so. Of a
token with any bit in `may_proxy` it says: "this token is run by its issuer's contract;
the network guarantees only its interface".

## The issuer is an account (owner, 5 and 6 December; built in the core and the service)

**owner:** "an issuer must be an account and not an NFT; the reason falls out when you
look where the mint and retired tokens are stored and how overrides of tokens flows." And
(6 December): "The reason changing issuer account is a problem because the terms of the
token are baked into that account's smart contract; and the human readable explanation is
hosted on tokenissuer.psibase.localhost." And: "Ownership of the issuer account is governed
by its own auth service; a concern outside of the token contract."

- **A token's issuer is the account that created it, FOR GOOD.** The token row's `issuer`
  is written once, at `create`, and no action changes it. The issuer account's service is
  the token's terms (it answers when an account asks to hold the token) and its site,
  `https://<issuer>.<root>/`, hosts the readable explanation. There is no `offerIssuer`,
  no `takeIssuer`, no `IssuerSet` event (an earlier version of this section designed
  them; removed).
- **Control of a token changes hands without the token service knowing:** by whoever
  controls the issuer ACCOUNT, which is that account's auth service's business. Nothing
  in this service is about it.
- **No NFT.** `create` makes none; the token row has no `nft` and no index by NFT;
  `nftMoved`, the notify mask set at `init`, the `Owned` table and the `OwnedSet` event
  are gone. This service calls the `nft` service nowhere.
- **"Tokens I issue"** is a list by issuer in the write-only database, keyed (issuer,
  token), written once at `create`, read by queries only (`issuedTokens`).
- **No renouncing, and no "no issuer" state** (chosen, to confirm). An issuer gives its
  rights up one by one with the irreversible settings (`unrecallable`, `unfreezable`,
  `uncancellable`) and `giveUpProxy`, and stops minting by not minting. **What does not exist: a way to lower
  what is authorized** (`max_issued` is fixed at creation), so an issuer that walks away
  cannot prove that it will never mint the rest; the alternative is a setting
  "mints no more" (irreversible), or `renounce`. With no "no issuer" state the earlier
  rules "a freeze binds nobody once the token has no issuer" and "burn with no issuer goes
  to `{tokens, tokens, retired}`" are moot and are removed (decisions 8 and 49).
- **Creation is an acceptance**: the creator's balance row is opened, and the `Accepted`
  event is emitted for it like any other.
- **The issuer's right to READ is fixed at registration** (**owner**: "does the token
  issuer have the right to read all events and all balances? that would have to be a
  setting on the token registration, and it would have to be a non-revokable setting").
  `createWith(precision, max_issued, settings, may_proxy)` with `issuer-sees-all` (16); no action
  sets it or clears it afterwards (to confirm: not even giving it up; his word was
  non-revokable). SET: `getBalance` / `getEscrow` / the query `address` answer the issuer
  for any address of the token; the queries `holders` and `tokenHistory` list its holders
  (from a display index written at acceptance) and its whole history; the issuer is in
  the audience of the token's `Accepted` and `Transferred` events. CLEAR: the issuer is
  answered only as a party, is not in the audience of others' events, and those queries
  refuse it though the rows and stored events exist. The token's supply numbers are public
  in both cases. **What an issuer with the setting clear still learns from its own acts:**
  a take (while it kept that right) succeeds or fails with "insufficient balance", so it
  can find out any balance by trying; and it sees the addresses it is a party of. The
  setting restricts the query and event interface, not what an issuer with the right to
  take can probe.
- **Mint and burn** read the token's record and do not write it: the totals are a row
  of their own ("Issuer overrides" h). Expected 3 gets, 2 puts (to measure).
- **The network's token** is issued by the account `psi` and named `psi`, so it is
  called `psi`; `genesis` creates it as `psi`, and holds and releases what is issued. Its
  registration: `unrecallable`,
  `unfreezable` (review B1), `uncancellable`, `may_proxy` 0 (so it is open to all and never
  proxied), `issuer-sees-all` off (chosen: the
  network's own service has no reason to read everybody's balances, and default deny).
  (It was issued by `genesis` itself. The question that stood here, whether the network
  token should be issued by an account whose site is meant for its terms page and a
  sale, is answered: that account is `psi`, a plain account whose host the `terms`
  service serves.)
- **Replaces** decisions 7, 8, 29 and 49 of `DECISIONS-RECORD.md` and every "NFT
  burned" clause in this document.

## Who may read an address and its transfers

**owner (6 December, of an escrow service built on this one, #2410):** "I suppose the
EC's query engine needs the ability to read all events where EC is trustee and thus can
interpret the transfer memos for it."

| who asks | what it is answered |
|---|---|
| the address's trustee, its beneficiary | the row (`getEscrow`: amount, terms, orders, and whether a row is stored at all; `getBalance`: the amount of an own balance; the queries `address`, `mine`, `heldByMe`) and the stored transfers in and out of it (the query `history`) |
| the issuer of a token created "issuer sees all" | any address of the token, its holders, its whole history |
| **a sub-account of the address's TRUSTEE** (`T+1`: a service's query service) | as the trustee: `getEscrow` / `getBalance` (the one read rule: `addr.trustee == parent(sender)`), and two read-only actions of this service's QUERY service: `heldBy(trustee, after, limit)` (the rows `trustee` holds for others, by the by-trustee list, 100 a page) and `eventsOf(trustee, token_id?, kind?, tag?, after, limit)` (the stored `transferred` events, memo and data included, in which `trustee` is the trustee of the from- or the to-address; oldest first, paged by row number; since step 3 `transfersOf(party, seqs)` and `transfersIn(party, ...)`, read from the history log, for a party and its sub-accounts). Nothing new is stored |
| anybody else | refused: another account's sub-account, a beneficiary's sub-account (**to confirm**: his sentence names the trustee), a plain account |

**owner (6 December, from #2410): the read action answers the ROW.** `getEscrow`,
`baseGetEscrow` and `readAs` return `{amount, terms, orders, exists}`, so that a
contract verifies in its transaction what it set up (a row kept at zero exists; an
address nobody opened does not). No read more: it is the row the action read anyway.
`getBalance` still answers the amount alone (chosen, to keep its many callers; the row
of an own balance is `getEscrow` of the own address). Where a token proxies reads, the
issuer's `onRead` answers in the same shape, the row as ITS books have it, or nothing
for "continue".

What it rests on: only an account creates its own sub-accounts (`Accounts::newAccount`
and `preapproveAcc` refuse a sub-account name unless the sender is its base;
`Transact` lets the base account act as its sub-accounts). The events service already
relies on the same rule to let a service's own sub-accounts read its private events.
The two query-service actions read the display index and the stored events, which only
a query may: they are called while a query is served (a trustee's query service
answering a request), not from a transaction. A token whose reads are proxied keeps its
balances with its issuer: it has no rows in `heldBy`; `getEscrow` answers through the
issuer as for anybody.

## Issuer overrides (owner, 6 December; being built)

This was missing from the first version of this document and is restored on the owner's
instruction (from #2325 section 11). Its purpose, in the owner's words: "to allow custom
tokens to interact with the standard wallet and exchange apps and other systems."
**owner:** "every transfer action can proxy to the issuer for validation *if*
the issuer sets a bit indicating they want to override it. A proxied method can abort,
return w/ continue to built in code, or return directly back to the caller (completely
overriding the built in token impl). Thus even queries for getting an escrow balance of
token may have to get routed to the issuer. And in this way tokens becomes a virtual
interface that any issuer can override and yet all apps can utilize. There was also
something about the issuer being able to call back into tokens and emit events (with an
indication that they are issuer override events, not native events)." And: "they can only
freeze it if the overload proxy call flags are set or they reserve the right to set them, a
token that has no overloaded callbacks and burns the right to add them in the future
cannot be frozen by an issuer update."

Lines marked **owner** are his. Every other point that differs from #2325 section 11, or
that neither says, is **to confirm**, and has an entry in `DECISIONS-RECORD.md` (69 on).

### a. Who is called

**owner:** the token's ISSUER ACCOUNT: the account that created the token, for good, whose
service is the token's terms. There is no policy name in the token's record: the override
target is `token.issuer`. One account may issue several tokens: every call carries the
token's number.

### b. Which actions can be proxied

The token's record has two bytes: `proxies` (the groups of actions asked now) and
`may_proxy` (the groups the issuer may still come to proxy; section g). One bit per group
(**owner:** four groups as designed; to confirm that it is not a bit per action):

| bit | name | actions and queries it covers | the issuer's handler, and what it returns |
|---|---|---|---|
| 0x01 | `TRANSFER` | `transfer` and `burn` (a transfer to retired), by anybody, the issuer included | `onTransfer(token, sender, from, to, amount, memo, data, flags, terms)` → bool |
| 0x02 | `ACCEPT` | `accept` by an account that has no balance row and for which the issuer has recorded nothing | `onAccept(token, account)` → bool |
| 0x04 | `SET_UP` | `setOrder` and `setOffer` | `onSetOrder(token, sender, address, on, terms)` → bool; `onSetOffer(token, sender, kind, terms)` → bool |
| 0x08 | `READ` | `getBalance`, `getEscrow`, and the query service's answer about one address | `onRead(token, asker, address)` → an optional quantity |

**Not proxied, ever** (**owner**; the token service always answers these itself):

| action | why |
|---|---|
| `getToken`: the token's record, with `proxies`, `may_proxy`, its settings and its issuer | a wallet or an exchange must be able to see that a token overrides `transfer` or the balance query, and whether it may come to, before touching it |
| `setProxies`, `giveUpProxy`, `setTokenConf` (setting the masks and the settings) | the issuer's own acts; a handler could otherwise make itself permanent |
| `create`, `createWith` | the token service's own |
| `setState` (what happens to strangers' deposits into an account's balance) | it protects the account from the token (#2325). The issuer's say over WHO HOLDS the token is the proxy of `accept`; what an account that holds it does with deposits stays the account's alone |
| `mint`, `freeze`, `allowHolder`, `denyHolder`, `forgetHolder`, `setIcon`, `removeIcon`, `setName`, `cancel`, `sweep` | the issuer-only acts over the built-in ledger |
| the base actions and `issuerEvent` (sections d and f) | they are how the issuer reaches the built-in |
| `getOffer`, `getName`, `getNamed`, `canReceive` | public |

(To confirm: that `setOffer` rides with `setOrder` under one bit, with a handler each,
since the two have different arguments.)

### c. The outcome of a proxied call

**owner:** three outcomes, chosen by the handler on each call. This replaces #2325's
Skip / Extend / Override fixed by the mask:

- the handler **aborts**: the action is refused, with the issuer's message;
- it returns **continue**: the built-in code then runs for the ORIGINAL sender, as if
  nothing had been asked (the issuer validated, logged, charged a fee by a base transfer
  of its own);
- it returns **handled**, with the action's result where it has one: the built-in code
  does not run and the caller gets the issuer's answer.

As built (to confirm): the handlers of `TRANSFER`, `ACCEPT` and `SET_UP` return a bool,
false for "continue" and true for "handled"; `onRead` returns nothing for "continue" and
the quantity for "handled". An issuer account that has no service cannot be called: that
is a refusal (the node's message, not this service's). The mask bit only says "ask the
issuer". A caller knows in advance that an action of a token is proxied by reading the
token's record, which is never proxied. What it cannot know in advance is which of the
three the handler will choose (section i).

**The token service checks the shape of a transfer before it asks** (to confirm): amount
more than zero, the memo's length, the data's length and form, known flags, well-formed
addresses. These read nothing and are the same for every token, so even a transfer the
issuer handles whole has passed them: that is part of the uniform interface. A "handled"
`accept` opens no balance row (the issuer keeps its own record of who holds).

### d. Re-entry, and the base actions

**owner (6 December, settling it):** "I think a separate 'basetransfer' action callable only
by the issuer is a transfer without proxy overloads running. Thus the issuer knows what it
wants, and it is a flag via a separate dispatch authenticated as sender() == token.issuer;
otherwise the issuer contract may call someone else which may do a transfer or may want to
do other transfers as a result of an initial transfer..." And: "a baseTransfer does not
check auth other than sender == issuer... baseTransfer can only be called when the proxy
bits are set." (Three earlier forms of this section are replaced: "the proxy is skipped
whenever the sender is the issuer"; a wrapper `native(token, action)`; and "only the
handler's re-entrant calls skip the proxy", with an in-memory mark. There is no such mark.)

- **owner: every call to a proxied action is proxied when its bit is set:** the issuer's
  own top-level calls (which a token whose whole state is in its issuer's contract needs;
  its own `burn` too), calls made from inside a handler, and calls by third parties a
  handler invoked. Nothing is skipped implicitly.
- **owner: the built-in is reached by SEPARATE ACTIONS that only the token's issuer may
  call** and that never proxy:

  | group | base action | what it is |
  |---|---|---|
  | `TRANSFER` | `baseTransfer(token, from, to, amount, memo, data, flags, terms)` | the built-in transfer, made by the issuer |
  | `SET_UP` | `baseSetOrder(..)`, `baseSetOffer(..)` | the issuer's own set-up in the built-in ledger |
  | `READ` | `baseGetEscrow(token, address)` | what the built-in ledger holds at any address of the token |

  There is no `baseDeposit` (the owner folded `deposit` into `transfer`'s `terms` byte,
  section (b)) and no `baseAccept` (an issuer accepted by creating its token).
  Alternative not chosen: one generic `base(token, action)` wrapper; he asked for a
  separate dispatch.
- **Whose authority a base action has.** **owner:** it is authenticated ONLY as
  `sender == token.issuer` (else "only the token's owner may do this"), and it has the
  issuer's full authority over its own token's rows: it moves any holder's funds of that
  token, whatever the row's withdraw bits, its freeze bit or all-or-nothing say. (This
  needs no rule of its own: a token that may be proxied always keeps the issuer's right
  to take and to freeze, section g, so the built-in run as the issuer already allows it.)
  **It is refused on a token that does not proxy the action's group**: "this action of
  the token is not proxied". To confirm: "when the proxy bits are set" is read as the
  group's bit in `proxies` (asked now), not in `may_proxy` (may still be asked).
  To confirm: what ARRIVES at an account's own balance by a base transfer still follows
  that account's accept, ask or reject (it lands, waits under the issuer, or is refused),
  and an account that has not accepted the token has no balance to pay into; the
  issuer's authority is over taking, not over an account's consent to hold.
- **How a handler lets the user's original transfer through: it returns "continue"**
  (the built-in then runs for the ORIGINAL sender with the original arguments). So the
  two ways to the built-in differ: "continue" does what the user asked, as the user; a
  base action does what the issuer says, as the issuer. An override that redirects or
  splits the user's funds (a fee) does it by a base transfer, which the issuer of a
  proxied token always may make.
- **Recursion.** A handler that calls the PROXIED action of its token again is asked
  again, and so on: bounded by the node's call depth, where the transaction aborts and
  nothing is kept. Likewise a third party the handler calls that transfers the token, and
  two tokens whose handlers transfer each other.
- **How a psibase service is re-entered.** The node does not forbid it; the service
  library aborts a second entry unless the service opts in (`recursive = true` in Rust,
  `recurse()` in C++). **The token service opts in**: a handler calls base actions while
  the token service is in the middle of the proxied action.
- **THE INVARIANT.** At the moment the token service calls an issuer: (1) it has written
  nothing in this action; (2) nothing it read before the call is used after it: when the
  handler returns "continue" the action starts again from its first read (the token's
  record included), carrying over only "the issuer has been asked, do not ask again";
  (3) the call is made right after the token's record is read (for `accept`, after the
  balance row and the issuer's record for the account, which decide whether to ask; they
  are read again afterwards). Whatever the issuer does while it is asked, the built-in
  then judges the state as it is after the call. The model asserts (1) at every call.
- **A handler that calls `baseTransfer` for the same movement and then returns
  "continue" moves funds twice** (once as the issuer; once as the original sender, if it
  still has them). Not prevented: a fee is exactly a second movement. The issuer's own
  bug, bounded to its token; each movement is judged by the built-in rule on the state
  it finds; the totals add up.
- **Tests:** a hostile issuer (a mock in the core, a service on the chain) whose handler:
  (i) calls `baseTransfer` to take the funds, then returns "continue" (the built-in then
  fails with "insufficient balance" or moves what is left, never from a stale read);
  (ii) freezes the source, then "continue" (refused: frozen); (iii) calls the proxied
  `transfer` again (recursion; the transaction aborts at the call depth, nothing kept);
  (iv) clears its proxy bit inside the handler, then "continue" (the built-in runs once;
  not asked again); (v) tries to touch another token (section i). And: a stranger calling
  a base action is refused; an issuer calling one for a token that is not its own is
  refused; a base action on a token without the group's bit is refused. After each: the
  token's invariants hold.

### e. Queries

A service reads only its own tables, so a token whose balances live in its issuer's
tables is asked about through the token service: `getBalance` / `getEscrow` proxy to the
issuer's `onRead` when `READ` is set. The query service answers "what is at this address"
the same way, through the action `readAs(token, asker, address)`, which only the token
service's own query service (`r-tokens`) may call: an issuer's handler checks that its
caller is the token service, and the query service is another account (to confirm).
What cannot be proxied is a LIST: the token service's lists (an account's rows, what a
trustee holds) are of its own rows. For a token with `READ` proxied the wallet shows the
token under a heading of its own ("balances kept by its issuer"), asks for the reader's
own balance by address, and shows no grouped rows for it; the token's own pages are on
its issuer's site.

### f. Events from an override

The node stamps an event with the service that emitted it and pages subscribe to the
token service, so an issuer does not emit a token's events itself. `issuerEvent(token,
from, to, amount, memo, data)`: callable only by that token's issuer, and only while the
token proxies `TRANSFER` (to confirm: so the issuer of a token whose transfers the token
service makes cannot add movements of its own telling to that token's history). The
token service emits it as its own `Transferred` (history and UI) for that token and no
other, with flags 0x80 ("by the issuer's override"), a bit no caller can pass to
`transfer` and no native event has; `by` is the issuer; its readers are the parties of
the two addresses and the issuer. It reads and writes no row, and a view does not apply
it to its rows (it is an entry of history only). It is never a merkle event (to
confirm): a proof is of what the token service itself accounted for, so a token that
keeps its own books produces no proofs here. When the issuer uses a base action, the
native event is emitted as usual.

### g. The right to override, and what a proxied token gives up

- `may_proxy` is given when the token is created (`createWith(precision, max_issued,
  settings, may_proxy)`) and afterwards only loses bits: `giveUpProxy(token, bits)`,
  irreversible. `proxies` is set and cleared by the issuer (`setProxies(token,
  proxies)`) within `may_proxy`. Both emit `ProxiesSet(token, proxies, may_proxy)`
  (history, public).
- **A token whose `may_proxy` is 0 is never proxied and cannot come to be**: its issuer
  can change its own service as it likes and no action of the token calls it. This is
  the owner's "burns the right to add them in the future cannot be frozen by an issuer
  update". `create` gives `may_proxy` = 0.
- **A PROXIED TOKEN PROMISES ONLY ITS INTERFACE.** **owner:** "so what happens if an
  issuer overrides everything and their token accounting goes bonkers... it should only
  impact that one token's balances and of course this is why everyone receiving a token
  opts in to the contract in the first place. I don't know that we can promise anything
  particular with proxies other than that a token has a uniform interface... rules about
  freezing, recall, etc cannot be enforced by the base and thus; we would say any proxy
  contract must have full freeze and recall bits set or they cannot proxy." So the right
  to proxy and "the issuer gave up taking or freezing" exclude each other:
  - `createWith` refuses `may_proxy` ≠ 0 together with `unrecallable` or `unfreezable`
    ("a proxied token keeps take, freeze, cancel and issuer-sees-all");
  - `setTokenConf` refuses to turn `unrecallable` or `unfreezable` on while `may_proxy`
    ≠ 0 ("give up every proxy right first"): the issuer first gives up every proxy
    right, and only then the rights of the built-in rule.
  - **To confirm, two more of the same kind:** a token with `may_proxy` ≠ 0 must be
    registered `issuer-sees-all` (its issuer can read everything through the base read
    anyway) and must keep the right to cancel (not `uncancellable`; and that setting is
    refused while `may_proxy` ≠ 0, like the other two).
- **Damage stays inside the one token** (**owner**). A handler and a base action act on
  the token whose issuer the caller is, and on no other: a base action names its token
  and is refused unless the sender is THAT token's issuer; an issuer has no right in
  another token but what any account has. Held by tests with a hostile issuer that,
  from inside its handler and at the top level, tries on another token: a base transfer,
  a base set-up, a freeze, `setProxies`, `issuerEvent`, taking a holder's funds by an
  ordinary transfer, and changing another account's `setState`: each is refused, and
  after each the other token's rows, its totals and every account's settings for it are
  what they were.
- **Fewer, more regular settings (built).** `approves-holders` IS `ACCEPT` in `proxies`;
  `open-to-all` IS `ACCEPT` absent from `may_proxy`. Both have left the settings byte,
  which is now: `unrecallable` 1, `unfreezable` 2, `uncancellable` 4,
  each given up for good (`setTokenConf` takes these bit values), and `issuer-sees-all` 16 (fixed at
  creation); 8 is unused and refused. The record of approvals and rejections in advance
  (`allowHolder`, `denyHolder`) binds while `ACCEPT` is in `may_proxy` and is taken only then; once the
  issuer gives `ACCEPT` up, records stop binding and can only be taken away (to
  confirm: or a rejection binds for ever).
- **What follows for a plain token** (to confirm): `create` gives `may_proxy` 0, so a
  plain token is open to all for good: anyone accepts it, and `allowHolder` and `denyHolder` refuse to
  record anything for it ("the token is open to all"). An issuer that wants a say over
  its holders, even only rejections in advance, registers the token with `ACCEPT` in
  `may_proxy`, and with that keeps take, freeze, cancel and sees all.

### h. Cost: every action reads the token's record

**owner (6 December):** "every transfer must read the token's meta data records (where
issuer, proxy settings, and other settings are kept)". This replaces the earlier rule that
a transfer does not read the token row, and with it the idea of a per-row "may proxy" bit.

- Every action of the token interface reads the token's record once, first: the issuer,
  the settings, `proxies`, `may_proxy` and the cancelled mark. No proxy bit set for the
  action: no call, the built-in runs with the record in hand. `setState` reads it too
  now (for the cancelled mark): 2 gets, 1 put. `getBalance` / `getEscrow` read it too
  (for `READ`): 2 gets.
- A transfer of a token that does not exist says "token not found"; the issuer of a
  token that sees all IS in the audience of that token's transfer events.

Counted from the code, and measured the same on a node (section "As built: reads and
writes, measured"):

| case | gets, puts, calls |
|---|---|
| a transfer that lands, no proxy bit | 3 (the record, the two rows), 2, 0 |
| a transfer that waits: the send | 4, 2, 0 and the transaction's id |
| its acceptance, refusal, cancellation | 3, 2, 0 |
| billing's settlement | 3, 2, 0 |
| `TRANSFER` proxied, handler returns "continue" | 1 before the call (the record), 1 call, then the built-in from its first read: 3 gets, 2 puts |
| `TRANSFER` proxied, handler returns "handled" | 1, 0, 1 call |
| mint, burn | 3 (the record, the totals, the balance), 2 (the totals, the balance), 0 |

**The token's totals are a row of their own (built).** The record every transfer reads
holds: number, precision, settings, `proxies`, `may_proxy`, issuer, authorized
(`max_issued`) and the cancelled mark (and, since, the public totals). `issued` and `retired` are in a second
row, keyed by the token alone. So the record is written only when a setting changes,
never by a mint or a burn (nothing on the hot path rewrote it, nor the by-symbol index it had then:
a mint measured 5 gets, 4 puts, 2 removes before, entry 41);
a mint or a burn is expected at 3 gets and 2 puts. Its price: a second row per token,
and `getToken` assembling both for its callers.

### i. What stops applying

The token service's guarantees (the sum of all addresses = issued − retired; an
escrow's terms; what a freeze means; who may take) hold only for what the token service
itself accounts for. Whoever holds a token that proxies `transfer` or `READ`, or whose
issuer kept the right to, trusts that issuer completely for that token, and for that
token only (section g). So the wallet's "Accept this token" step says of a token with
`may_proxy` ≠ 0: **"this token is run by its issuer's contract; the network guarantees
only its interface"**, and lists what the issuer overrides now and what it may come to
override, beside its other rights and the link to its site.

### j. The billing token

`init_billing` takes only a token with `may_proxy` = 0 that is `unrecallable`,
`unfreezable` and `uncancellable`: four checks. A billing token whose transfers could be
routed to an issuer's service, frozen, taken or cancelled could fail every settlement.

### What the issuer's service can stop

For a token created with `create`, or whose `may_proxy` has come to 0: nothing. No action
of the token calls anybody, whatever the issuer does to its own service. For a token
with bits in `may_proxy`: every action of those groups, now or later, by making its
handler abort; with `TRANSFER` that is every transfer of the token (the "global
freeze"). A holder sees which before accepting: `getToken` is never proxied.

## Cancelling an issuance (owner, 6 December; being built)

**owner:** "An issuer can set a bit to cancel the issuance (if they haven't revoked their
right to do so)... and cancelling the token issuance is effectively a permanent freeze of
all tokens and the issuer can then close all escrows in their token type, and reclaim the
storage. An issuer cannot reissue that token type, and if the issuer doesn't clean up all
tokens within a set time, anyone may clean up the issuer's tokens in exchange for the fuel
returned to their account by freeing space.. on cancelling of the token the issuer can set
a deadline of 0 to 30 days before it is handed over to the community to recover."

Where this section chooses, it is **to confirm** (`DECISIONS-RECORD.md`, 67 and 81 to 89).

- **The right.** The issuer has it unless it gave it up: one more irreversible setting,
  `uncancellable` (`setTokenConf` bit 4), beside `unrecallable` and `unfreezable`. The
  acceptance step shows it: "the issuer can cancel this token; balances are then gone" /
  "gave that up". A token that may be proxied keeps the right (section g of "Issuer
  overrides").
- **`cancel(token, days)`**, by the issuer, `days` 0 to 30 ("at most 30 days"): writes
  into the token's record the cancelled mark, which is the deadline (the block's time +
  `days`, in seconds; 0 means the token is live). It cannot be undone. Event:
  `Cancelled(token, deadline)`, history, public.
- **It binds everybody, the issuer included.** From that block on every action of that
  token is refused ("this token is cancelled"): transfer, mint, burn, accept, set-up,
  offer, freeze, the holder records, `setState`, settings, proxies, icons, the name, the base actions and
  `issuerEvent`. Only `sweep` works. Every action reads the token's record, so this
  costs no read, with one exception: `setState` did not read it and now does (2 gets).
  What still answers: `getToken` (with the mark), `getBalance` and `getEscrow` (the
  wallet shows what is to be removed). (Alternative
  for the issuer: it may still move funds until the deadline.)
- **The number is never used again.** Token numbers are allotted from one counter (the
  settings row's `last_token`), which only grows: no number is ever given twice, with or
  without the token's record. No tombstone is kept: after the record is gone `getToken`
  says there is no such token.
- **Clean-up.** `sweep(token, items)`: removes what is stored of a cancelled token, at
  most 32 items per call; the caller NAMES them, since an action never ranges over a
  table (the query service lists what is left: the issuer's by-trustee and holder lists,
  each account's own rows, and for the rest the history). An item is one of:
  - the row of an address, whatever it holds. Removing it lowers the token's `issued` by
    its amount, so the sum of the rows stays issued − retired. Its display-index entries
    go with it. Event `Swept(token, address)` to the row's parties, and `Supply`;
  - an offer, by trustee and kind (event `OfferSet`, none);
  - a holder record, by account (event `HolderSet`, nothing);
  - the record: accepted when no FUNDS of the token are left (`issued` = `retired`;
    else "funds of this token are left"). It removes the record, the totals row, the
    icon, the name and the issuer's list entry. Event `TokenRemoved(token)`, public.

  An item that is not there is skipped without error: two sweepers may race.
- **Nothing is stranded when the record goes** (the simpler sound rule, chosen instead
  of counting rows). A token number at or below `last_token` that has NO record is a
  finished cancelled token, and anything still stored under it (rows that hold nothing,
  offers, holder records) is swept by ANYONE at any time. So the record need not go
  last, and no count of rows, offers and holder records is kept. *Why not the counters
  this section first proposed:* "nothing is left" would have to be exact, which means
  writing the token's totals row on every transfer that opens or removes a row (the send
  of a transfer that waits, its claim): a get and a put on the hot path for a rare act.
- **Who may sweep:** the issuer from the moment it cancels; ANYONE once the deadline
  has passed ("only the issuer sweeps before the deadline" until then); anyone, at once,
  what is left under a number whose record is gone.
- **Who gets the storage back.** As billing works today (read from the code; pinned by a
  chain test with this build): the node reports each removal to the billing service as
  freed bytes for the account the running transaction is billed to, whoever first paid
  for the row, and billing credits that account's fuel with the refund for those bytes,
  less the share it keeps as a fee (half, as configured at boot). So the existing rule
  already pays whoever sends the sweep: the refund less billing's fee share. The owner
  has been asked whether that is the incentive he intends, or the full refund. What does
  NOT pay: the display-index entries (the write-only database is neither billed nor
  refunded).
- **Holders lose what they held.** There is no payout: a cancelled token's balances are
  removed. A holder knew when it accepted (the acceptance step says whether the issuer
  kept the right).
- **The billing token must be uncancellable**: `init_billing` requires `uncancellable`
  with `unrecallable`, `unfreezable` and `may_proxy` = 0.
- **The name.** The token's name is a row of its own and goes with the record. (A symbol
  stood here, with an open point about the symbol service's own row; there is no symbol.)
- **The wallet** shows a cancelled token's rows under "cancelled, to be removed", with
  no action but (after the deadline, or for the issuer) "remove".
- **Tests:** cancel refused where the right was given up, for anybody but the issuer,
  and for more than 30 days; after cancel nothing moves, for the issuer and its base
  actions too; the issuer sweeps before the deadline and a stranger is refused; after
  the deadline a stranger sweeps and its fuel grows by the refund less the fee share
  (chain); the record is refused while funds are left; what is left under a swept
  record's number is swept by anyone; the next token created gets a new number; the
  token's sum holds after every sweep; the wallet's view.

## As built: sizes

The action service's wasm, built on this Mac (arm64, rustc 1.100.0), before at
`bytemaster/head` a382f3f87 and after on this branch:

| | before | after | |
|---|---|---|---|
| module | 242,990 | 225,177 | −17,813 |
| code | 219,370 | 201,934 | −17,436 |
| data (copied into memory at every start) | 22,568 | 22,192 | −376 |
| pages declared, places that can grow memory | 17, 1 | 17, 1 | unchanged |

The footprint test passed with those numbers (limits then: 220,000 code, 23,000 data,
244,000 module).

**With issuer overrides and cancelling built** (6 December): code 248,774, module
272,721, data 22,867. The owner removed the limits on the wasm's size ("size guard can be
removed for .wasm size": code may grow, memory may not); the test, now
`the_action_service_uses_no_more_memory_than_it_did`, keeps the memory limits unchanged
(17 pages, 1 place that can grow memory, 23,000 bytes of data) and prints the code and
module bytes.

What a transfer writes to disk, from the chain test `the_disk_a_transfer_uses_is_what_it_was`
(bytes, key and value), as first built: a row was 96 (48 + 48), the display index's entry
86. With the 64-bit tag a row is 80 (a stored key of 40 and a value of 40), billed 117 by
the node's curve, which the test asserts; the display index's entry is 70 by the test's
comment (not asserted). The figures of the rest of this paragraph are of the first
building: a transfer that waits:
182 where it was 263 (and the receiver's row is not written). Its acceptance frees 96 and
writes 96. A deposit that opens an escrow: 182 where it was 110 (the entry in the trustee's
list is new: before, only waiting transfers were listed by trustee). The node does not show
the display index's entry as freed when its row goes (it counts frees in the objective
database only), so that entry's bytes are charged and not refunded: to look at with #2405.

## As built: reads and writes, measured

Measured on a node of this branch at 2fc4697dd (C++ node, wasmtime, this Mac) with the
instrumentation of `READ-PROFILE.md` (every store operation logged with the service and
the action that made it; temporary, not committed), on a scratch chain with billing on and
the example issuer services installed (`TestIssuers`): each case pushed as its own
transaction, the run in the block counted. "Own gets" are the service's `kvGet` calls; the
old row the node itself reads inside each put and remove is not counted (it is the node's,
one per write, as before). "Counted" is the core's counting ledger
(`each_case_reads_and_writes_what_the_design_says`). **Every measured figure equals the
counted one.**

| case | counted: gets, writes, calls | measured: own gets, puts, removes | display index | calls to the issuer |
|---|---|---|---|---|
| a transfer that lands, balance to balance | 3, 2, 0 | 3, 2, 0 (the record, the two rows) | none | 0 |
| a transfer that waits: the send | 4, 2 | 4, 2, 0 | 1 put | 0 |
| its claim (acceptance) | 3, 2 | 3, 1, 1 | 1 remove | 0 |
| `accept`, a token open to all | 2, 1 | 2, 1, 0 | none (the token does not let its issuer see all) | 0 |
| `accept`, `ACCEPT` proxied, the issuer (`ti-approve`) answers "continue" | 6, 1, 1 | 3 before the call, 3 after it; 1 put | 1 put (the holders list of a token whose issuer sees all) | 1 (the issuer itself made 2 gets) |
| mint | 3, 2 | 3, 2, 0 (the record, the totals, the balance; THE RECORD IS NOT WRITTEN and no index is rewritten) | none | 0 |
| burn | 3, 2 | 3, 2, 0 | none | 0 |
| `setState` | 2, 1 | 2, 1, 0 | none | 0 |
| `setOrder` on a row that exists | 2, 1 | 2, 1, 0 | none | 0 |
| `TRANSFER` proxied, the issuer answers "continue" and does nothing else (`ti-hostile`, mode 0) | 4, 2, 1 | 1 before the call, then 3; 2 puts | none | 1 |
| the same with a fee (`fee-issuer`: its handler takes the fee by `baseTransfer`, then "continue") | | 1 before the call; the `baseTransfer` 3 gets, 2 puts; then 3 gets, 2 puts: 7 gets, 4 puts in all | none | 1, and the issuer's 1 call back in |
| `TRANSFER` proxied and handled (`bk-issuer`, its own books) | 1, 0, 1 | 1, 0, 0; and the issuer's `issuerEvent`: 1 get, no write | none | 1, and the issuer's 1 call back in (the issuer itself: 3 gets, 2 puts in its own tables) |
| billing, before the run | 1 g by billing | 1 get by `vserver` (in `preStartTx`) of the token service's row; the token service is not entered | | |
| billing, settlement (in every transaction above) | 3, 2 | 3, 2, 0 (the record of the billing token, the payer's fuel row, billing's balance) | none | 0 |

One pushed transfer that lands, per run, the token service's own operations:

| | entered | own gets | writes |
|---|---|---|---|
| before, measured at 950038802 | 3 times (billing's `getEscrow`, the transfer, the settlement) | 10 | 4 |
| before, counted at a382f3f87 (each row read once) | 3 times | 9 | 4 |
| at 68eda6d64 (before every transfer read the record) | 2 times (the transfer, the settlement) | 4, and 1 by billing itself | 4 |
| now, measured | 2 times | 6 (3 and 3), and 1 by billing itself | 4 |

**Mint and burn.** With the totals in a row of their own a mint or a burn reads three rows
(the record, the totals, the balance) and writes two (the totals, the balance): measured
3 gets, 2 puts, 0 removes, where it was 5 gets, 4 puts and 2 removes while the totals were
in the token row (whose table then had a second index, by symbol, that the table library
rewrote on every put of the row). The record every transfer reads is written only when a
setting changes.

**What a put costs beyond the service's own calls** (the node's, unchanged): the node reads
the old row inside each put and each remove (one read per write), and with billing on a
put that makes a row or changes its size is reported to the billing service
(`useDiskSys`), which reads and writes its own rows.

## Withdraw delay (design only; not built)

**owner:** "an extra feature on an escrow is a withdraw timelock; any funds moving out must
go into a new escrow that is recallable by the sender for a configured length of time; then
after that time the receiver can claim it. An optional field on the escrow balance sets the
'delay on withdraw' and 'delay until accept'.. so if I configure my savings account to have
a 1 day delay on withdraw, any money I send out gets put into a new escrow that is 1 way
back to me until the delay, then 1 way to the receiver after the delay... goal is to
protect an account against sudden withdraws by hackers, gives me time to recover and
reclaim any initiated transfers."

Everything below is a proposal, **to confirm**. Nothing of it is in the code; the row
layout leaves room for it.

### Fields

Two more bits of `orders` say that a row carries optional fields after `orders`. A row with
neither bit is the ten bytes it is today (amount 8, terms 1, orders 1): the fields cost
nothing where they are not used, and no second row is read for them.

| `orders` bit | the row then also holds | bytes |
|---|---|---|
| 0x08 `DELAYS` | `delay` (seconds, u32): the delay on withdraw. `next_delay` and `next_at` (u32 each): a shorter delay that has been asked for, and the time it takes effect; both 0 for none | 12 |
| 0x10 `TIMED` | `release_at` (seconds, u32): "delay until accept". `origin_kind` (u8) and `origin_tag` (16 bytes): the row the funds came from | 21 |

Time is the block's, in seconds. Nothing happens at the release moment: no timer, no write.

### The rule, in four lines

1. **Setting a delay** (`setDelay(token, address, seconds)`, not a transfer): by the account
   of an address `{a, a, kind[, tag]}`, its own balance or a pocket of its own ("my savings
   account"). A longer delay takes effect at once. A shorter one, or none, is written as
   `next_delay` with `next_at` = now + the delay in force, and takes effect then: a thief
   with the key cannot remove the delay faster than the delay itself.
2. **A transfer out of a row that `DELAYS`**, whatever its destination, does not arrive (the
   escrow it goes to is made by its trustee's own transfer, as the creation principle asks). The
   funds go to a temporary escrow `{sender, receiver, waiting, tag}` that is `TIMED`:
   `release_at` = now + the delay in force, origin = the row they left. The receiver is the
   account that would have controlled the funds at the destination: the account of an own
   balance, the trustee of an escrow, the issuer for the retired address. The destination's
   arrival rule (accept, ask, reject, frozen, the third-party bit) is not consulted at the
   send, and the receiver's row is not read: arrival is decided when the receiver claims.
3. **owner:** "the time delay makes the escrow 2 way... trustee can still recall if bene
   never claims." The escrow opens with both withdraw bits, and the one rule line is:
   **`BENEFICIARY_WITHDRAWS` is effective only when `release_at` is absent or has passed.**
   The trustee's right does not change with time. Before release: one way, back to the
   sender. After release: two way; the receiver may claim, and the sender may still recall
   for as long as the receiver has not. The trustee's recall lands only at the origin row,
   before and after release (a thief cannot "reclaim" to somewhere else). Whole only, as
   every transfer that waits.
4. **Reclaim and claim are ordinary transfers** out of that escrow (decision 9: two
   transfers, two memos, two history events, linked by the escrow's address).

### What a thief with the key could try

| attempt | answer |
|---|---|
| shorten or remove the delay, then withdraw | line 1: the change waits out the old delay; the owner sees `next_delay` and cancels it by setting the delay again |
| leave by another door: a deposit into an escrow, a burn, an offer of its own | line 2 covers every transfer whose `from` is the row, whatever `to` is. An offer moves no funds |
| reclaim a delayed transfer to an address of its own | line 3: a reclaim lands only at the origin row |
| move the funds before the owner notices by sending to itself | the send is delayed like any other; the owner reclaims with the same key, or a recovered one |

**No exemptions.** A row that delays delays every transfer out of it, whatever the
destination and whoever the trustee there is. An account that needs to pay something
without delay keeps a balance that has none: the delay goes on a savings pocket
`{a, a, savings}`, the own balance stays for spending.

**The issuer** is not bound by the delay or by `release_at`, as with the freeze bit, unless
the token has denied it the right. **A freeze** binds a `TIMED` row like any other: frozen,
it is neither reclaimed nor claimed.

**Two sends to one receiver while one waits** are two escrows: the tag is made from the
transaction's id. Two sends alike in everything within one transaction share a row, as
today, and its `release_at` is the later of the two (they are equal).

### After release

- The funds are the receiver's only once claimed: until then the sender can recall them,
  however long ago the release time passed. A receiver who wants them claims.
- Only the receiver claims (recommended, to confirm). The alternative, anyone landing the
  funds in the receiver's own balance after release where that balance accepts deposits,
  would make a delayed transfer complete without the receiver acting, at the price of one
  more line in the rule.
- **Proof of irreversibility** for a delayed transfer is the merkle event of the CLAIMING
  transfer, never the passing of the time (the sender's `setOrder` on the temporary escrow, in
  the transaction of the send, has the claim proven without the receiver asking).

### Cost

| case | gets | writes |
|---|---|---|
| a send from a row that delays | 2 (the row; the temporary escrow) and the transaction's id | 2, and 1 display-index write |
| a reclaim | 2 (the escrow; the origin row) | 2, and 1 display-index remove |
| a claim | 2 (the escrow; the receiver's balance) | 2, and 1 display-index remove |
| any transfer between rows that use neither bit | as section (f): no field, no read, no byte more |

### To confirm

1. A delay is set only on an address whose trustee and beneficiary are one account (own
   balance, own pocket). That is what lets the origin be 17 bytes and the reclaim rule be
   "back to the sender's own row". A delay on what a trustee holds for somebody else (an
   exchange balance that only pays out after a day) would need the whole origin address and
   a decision on which party the delay protects.
2. The temporary escrow is of the waiting kind with `TIMED`, not a new kind.
3. Who the receiver is where the destination is an escrow or retired (line 2).
4. Arrival is decided at the claim, not at the send; so a send from a delayed row to an
   account that rejects the token succeeds and can never be claimed into that balance (the
   receiver can pass it on, or the sender reclaims in time).
5. No exemption of any kind; no permissionless landing after release.
6. Times in seconds as u32; the delay capped (a year?) so that a mistyped delay cannot lock
   funds for ever.
7. Lengthening is immediate and also cancels a pending shortening.
