# Exchange on tokens2's one transfer rule

How the exchange holds funds in `tokens2` (gofractally/psibase#2404, the model of
`packages/user/Tokens2/ONE-TRANSFER-DESIGN.md`): which address holds what, who may take
from it, which tokens the exchange holds, and THE RECOURSE RULE: what everybody in a market gets when a
token's issuer acts on funds the exchange holds. "Row", "terms", "offer", "trustee", "beneficiary", "kind" and "tag" are
tokens2's words. The code is `service/src/custody.rs` (addresses, token rules) and
`service/src/ledger.rs` (every transfer). The choices the owner must look at are in
`DECISIONS-FOR-REVIEW.md`; what tokens2 made hard is section 9.

tokens2 was not changed.

## 1. The addresses

Two, both with the exchange as trustee. Every movement of funds the exchange makes is ONE
`tokens2.transfer` between them; every movement in or out of the exchange is ONE
`tokens2.transfer` of the user's own.

| address | what it holds | terms | how it opens | who takes from it | who pays into it |
|---|---|---|---|---|---|
| **trading balance** `{exchange, user, 16}`, one per user and token | what the user has at the exchange that is committed to nothing: deposits, and everything the exchange pays the user (proceeds, refunds, collateral returned, loans advanced) | `0x23`: the trustee withdraws, the beneficiary withdraws, kept when empty | under the exchange's standing offer for kind 16: by the user's own first deposit, or by the exchange's first payment of that token to the user | the user, any part, at any time, by its own transfer (a withdrawal); the exchange, only as the net of an action THAT USER sent | the user (a deposit) and the exchange; nobody else: no third-party bit |
| **book** `{exchange, exchange, 17, tag}`, tag = the market's number, one per market and token | everything that market has committed in that token (below) | `0x21`: the trustee withdraws, kept when empty | by the exchange's own first transfer into it, which states the terms (nothing is offered for kind 17, so nobody else can open one) | the exchange only | the exchange only (it is both parties, and there is no third-party bit) |

The exchange's own balance `{exchange, exchange}` of a token exists (it is the record that
the exchange accepted the token) and always holds nothing; the chain tests' `audit` holds
it at zero.

**What a book address holds.** One amount per market and token, which is the sum of: the
relay's reserve; what resting limit orders still offer and the unclaimed proceeds of their
fills; the collateral of open loans and the surplus of liquidated ones; the lending
vault's cash; the principal of armed stops and the unclaimed refunds and outputs of
triggered ones; payouts kept or written down for their owners (section 5). Liquidity shares, lenders'
shares, loans, orders and stops are rows of the exchange's own tables and are not tokens:
no address holds them.

**Why one address per book and not one per order, per user or per part of the book.**

- A fill moves nothing in the ledger. Orders at one price are a pool (shares and an
  index); a taker's order across a hundred levels is one transfer in and one out, netted
  per token at the end of the action (`ledger::settle`). An address per maker would be a
  transfer per maker per fill, and what a maker owns at a level is not known per maker
  until it settles.
- Value moves between the parts of a book all the time (a borrow moves vault cash to the
  relay, a liquidation moves collateral, a fill moves an order's funds to its proceeds).
  Each would be a transfer between two addresses of the same trustee, bought with no
  safety: the issuer's rights reach every address alike, and nobody else reaches any.
- Books are apart from each other: a market's funds are never another market's, so what
  happens to one book's row touches that market only.

**Every transfer the exchange makes states the terms of the address it pays into**
(`transfer(.., terms)`): `0x21` into a book, `0x23` into a trading balance. tokens2 then
refuses the transfer unless the row has exactly those terms or opens with them. It costs
nothing (the row is read anyway) and holds, at every payment, that the two kinds of row
are what this table says.

## 2. Deposits and withdrawals

**A deposit is the user's one transfer** from its own balance to `{exchange, user, 16}`.
The row opens under the exchange's standing offer for kind 16; the offer has no
third-party bit, so only the beneficiary's own deposit (and the exchange) lands there. **A
withdrawal is the user's one transfer** back, by the row's beneficiary bit. Neither is an
action of the exchange, and neither needs the exchange's code to run: what is not
committed to a book is the user's to take whatever state the exchange is in.

`offer(token)` (anybody may send it; `create` does the same for its two tokens) is how the
exchange comes to hold a token: it refuses a cancelled one (section 4), accepts it as the
exchange (a trustee holds only a token whose issuer's terms it accepted; where the issuer
chooses its holders this fails until it approved the exchange) and publishes the offer.
It is done once per token; a second call reads one row of the exchange's own and asks the
ledger nothing.

**Chosen over the Escrow demo's pattern** (the user sets funds aside at `{user, exchange,
16}`, calls an action of the exchange, the exchange pulls them): see
`DECISIONS-FOR-REVIEW.md` 2. In short: a trading balance is one long-lived row per user and
token, not a row per deal, which is the case tokens2's design names for a standing offer
("the long-lived escrow"; a beneficiary's deposit under the trustee's offer); it is one
transfer instead of two and an action; it is the transfer the wallet already builds for
any custodian (its plugin's `deposit_into` / `withdraw_from`, its `/deposit` and
`/withdraw` pages), so the user is asked in the wallet's own words; and a withdrawal can
only be the user's own transfer anyway (the exchange cannot make funds land in a user's
balance: that is the user's accept / ask / reject), so a pull on the way in would not make
the exchange a party to both directions.

The principle "only the trustee creates escrows in its namespace" holds: the standing
offer is the trustee's prior act, and kind 17 is not offered at all.

## 3. Acceptance

**owner:** "Someone else can hold something for you as beneficiary without you accepting
it yourself; only the trustee has to accept it." And: "it is fair for an exchange to
require the user accept the token's terms before offering to buy the tokens on the user's
behalf... it is practical enough for the UI to do the enforcement."

- **The exchange** accepts every token it holds, in `offer` / `create`.
- **The service checks nothing about a user's acceptance**, by design. A user is the
  beneficiary of the exchange's row; tokens2 asks for the user's acceptance at one point
  only, when the user takes the token into its own balance (a withdrawal of a token never
  accepted is refused: "the account has not accepted this token"). A deposit is itself
  evidence of acceptance: it leaves the user's own balance, and kind 16 takes no
  third-party deposits.
- **The exchange's VIEWS trade a token only for a user who accepted its terms**, on the
  client. The client plugin asks the wallet's client plugin, through the user's grant
  (section 8), whether the signed-in user accepted each token of a ticket; where they have
  not, the ticket is not laid out: its form is the reason ("Accept BTC's terms to trade
  it.") and one link, to the token's terms on its issuer's site. A token the user rejected
  is said so, with the same link. Held back: every ticket that puts the user into a
  market's tokens or a token into the exchange (market, limit, stop, borrow, lend, add
  liquidity, create market, deposit). Not held back: what takes a position out (cancel,
  settle, repay, unlend, remove liquidity, withdraw, collect). Without the grant nothing is
  held back; the ticket says "The exchange cannot see whether you accepted BTC's terms.",
  with the terms' link and a button to give the grant. A user with a client of their own
  can hold a token as beneficiary without having accepted it: their risk, and they cannot
  withdraw it until they accept.
- **A withdrawal the ledger refuses for want of acceptance** is answered by the plugin in
  words, with the terms' address.
- **The terms' address** is made in one function, `logic::terms_url`:
  `https://<issuer>.<network>/token/<symbol|number>/terms` (every issuer serves its
  token's terms there; that page is not the exchange's). The network is taken from the
  address a view gives the plugin (`at(origin)`: the page gives `location.origin`); a view
  that knows none (the terminal: section 9, finding 4) is answered the site and the path.

## 4. Which tokens the exchange holds

**owner:** "The exchange can accept proxied tokens; those who trade that proxied token
take the risk. Why should the exchange care if the participants know the issuer has some
say." And: "Margin need not be so strict; those trading that token on margin know the
risk; the exchange should function assuming the issuer is in good faith."

- **Every token that is not cancelled is held** (`custody::not_held`), and **every market
  has margin and lending**. `offer` and `create` refuse a cancelled token only.
- **What an issuer has a say over is stated, not judged.** The query service answers a
  token's settings and proxy bits from `tokens2.getToken`; the client plugin says them in
  words of every market, for each token, with its terms' link (`Token.say`,
  `logic::issuer_say`): "BTC: its issuer btc-issuer can take it from any address, freeze
  addresses, cancel the token and read every balance; its contract answers for transfers".
- **What a book keeps of each token** (`Escrow::state`, written at `create`, read again by
  `assess(market)`, which anybody may send): FIRM (the issuer gave up taking, freezing and
  cancelling and the token may proxy nothing: nothing can happen to the row), PROXIED (its
  transfers are or may come to be answered by its issuer's service), CANCELLED. It is what
  lets the ledger settle an action without asking the token service what the token is.

## 5. The recourse rule (PROPOSED: `DECISIONS-FOR-REVIEW.md` 1)

What the exchange guarantees whatever an issuer does: **what happens to one token of a
market never takes or locks the other.** `service/src/ledger.rs`; the arithmetic is
`exchange_core::claims::part`.

For each token of a book the exchange keeps its own total of what the book owes
(`EscrowTable.balance`) and, once per token and action, reads the ledger's row (one
`getEscrow`: amount and frozen bit). The token is WHOLE when it is not cancelled, the row
is not frozen and it holds at least what the book owes.

**An action that commits anything** (an order, a trade, a stop, a loan, lending, liquidity,
a liquidation, the processing of stops) needs both tokens of its book whole, or it is
refused. Nothing new enters an impaired market, and nothing in it is liquidated: positions
stand as they were at the last price before it. **A repayment is the one commitment still
taken**: it closes a position.

**A payout** is settled by its token's state; the other token's payout is made in every
case:

| the token | a payout of it |
|---|---|
| **TAKEN**: the row holds less than the book owes | every claim is paid THE SAME PART of itself: what the row holds over what is still to be paid its part. The rest is written down for the claim's owner (`Owed.short`): a claim against the token's issuer, shown to the user, paid in full by `collect` when the row holds everything the book owes again (the issuer may pay into any address of its token). The part does not depend on who comes first: after a claim of n is paid n·a/u, a − n·a/u is held for u − n still to be paid, the same ratio (tests in `core/src/claims.rs`). |
| **CANCELLED** | as taken with nothing left: all of it is written down. Nothing of a cancelled token is ever paid. A cancellation is seen once somebody sends `assess(market)` (the client does when the ledger refuses with "this token is cancelled"); until then an action that would move the token is refused by the ledger |
| **FROZEN**: the book's row, or the user's trading balance | nothing is lost, so nothing is written down: the payout is kept for the user (`Owed.amount`) and `collect` pays it when it is unfrozen |
| **PROXIED** (its issuer's service answers for its transfers, or may come to) | the service could refuse the payment, and a refused call fails the whole action. So the payment is never made in an action that moves anything else: it is kept (`Owed.amount`) and paid by `collect`, a transaction of its own, which the client sends right after. A refusal fails that `collect` alone; the row stays. Where the payout is the action's only movement it is made in the action |
| otherwise | paid |

**What each participant of an impaired market has:**

- **A trading balance** is not in the book: its owner withdraws it (unless the issuer
  froze that row itself).
- **A maker**: cancels; the unfilled remainder and the proceeds are each paid as their
  token is (whole, in part, or kept).
- **A stop's owner**: cancels or claims, likewise.
- **A liquidity provider**: removes liquidity; each token of its share likewise. (v5's
  "spot exit", which left the short token's share behind, is gone: the share is paid its
  part and the rest written down like any claim.)
- **A lender**: takes back from the vault what the vault has in cash, likewise.
- **A borrower**: repays (the debt, in full, to the vault) and is returned its collateral
  as its token is: whole, or its part with the rest written down. Nothing is liquidated
  while the market is impaired, so a borrower is not sold out at a price the taking made.
- **A taker** has nothing in the book.
- **The loss stays in its token.** A claim in the token that was taken is short; no claim
  in the other token is. The one place the two meet is a loan: who lent token B against
  collateral in token A is exposed to A by having lent against it (if A is cancelled, the
  borrower will not repay B to get nothing back). That is the lender's risk in that
  market, not the exchange's to move elsewhere.
- **Coming back**: when the row holds everything again (paid back, unfrozen) the market
  takes commitments again by itself; nothing is to be reset.

**What it costs per action.** A healthy market: exactly what it cost before the rule: one
`getEscrow` per token the action touches and one `transfer` per token with a net
movement. What a token is (firm, proxied, cancelled) is read from the exchange's own row,
which the action reads anyway; no `getToken` is made by any action but `offer`, `create`
and `assess`. One call more only for an action that commits nothing and pays a token that
is not firm: `getEscrow` of the user's trading balance, for the frozen bit. A proxied
token's payout costs a second transaction (`collect`: one `getEscrow`, the trading
balance's, one `transfer`).

What the check cannot see is said in `ledger.rs` and the README: an error of the
exchange's own accounts. The chain tests' `audit` adds them up, with what is kept and
written down.

## 6. Nesting

The user's action of the exchange (1) calls `tokens2.transfer` (2), whose writes are
billed (3 more): five levels. For a proxied token `tokens2` calls the issuer's
`onTransfer` (3), which may call back into `tokens2` (4) with its billed writes: that is
the issuer's depth to keep, and it runs in the user's `collect` or deposit, never in an
action that settles the other token. `offer` / `create` call `tokens2.accept` (2), which
for a token whose issuer chooses its holders calls the issuer's `onAccept` (3). Nothing
calls back into the exchange: the service is not recursive.

The query service (`exchange+1`) reads rows with `tokens2.getEscrow` itself: tokens2
answers a trustee's own sub-account as the trustee.

## 7. `offer(token)` costs the exchange nothing

Anybody may send it, and it makes the exchange accept an issuer's terms on a stranger's
word. Since the exchange holds any token and guarantees only section 5, that binds it to
nothing it would not take on anyway. It writes three rows, once (the exchange's empty
balance and its offer in the token ledger, one row of its own), in the caller's
transaction; an empty balance gives an issuer nothing to take or freeze; and no later
action reads or pays anything for a token nobody trades. Who is billed for those rows'
storage is the chain's billing rule for the transaction (being changed on another branch;
not measured here).

## 8. What the user lets the exchange read, on the device

**owner:** "The sharing is safe because it is entirely client side and is never given to
the server." `client-plugin/src/grant.rs`, whose head states the rule.

The exchange's client plugin asks the wallet's client plugin for the user's own balances
and which tokens' terms they accepted; the user consents once, in the wallet's view
(`request_read`). The exchange never blocks on it: with no grant one line asks ("Let the
exchange read your balances to show your markets"); a refusal is remembered for the visit
and everything works without it.

With the grant, all worked out in the plugin from what the client already has:
- the list of markets leads with the user's (they own or accepted one of its tokens, or
  have a trading balance of one), each marked "Your market"; a market of a token whose
  terms they rejected is marked so;
- the acceptance gate of section 3;
- a deposit's amount takes the wallet's balance as its maximum (the percent buttons are of
  it) and says it;
- an order that asks for more than the trading balance has says what the wallet holds
  besides.

**Nothing learned through the grant leaves the device.** No query and no action is made
from it or carries it (the market list is the same query as for anybody, ordered here;
never "the markets of these tokens"); it is in no address; it is kept in the plugin's
memory for the session and in no table. A native test records every request the plugin
makes in a session with the grant and finds no balance, no token known only through the
grant and no acceptance in any of them.

The wallet's side of it is the tokens2 client plugin's read grant
(Tokens2/APP-READ-GRANT.md: `request_read`, `balances_of_user(page)`,
`acceptances(page)`, `acceptance(token)`; a read without the grant fails `not-granted`;
`request_read` fails `needs-user` until the user decided). `grant.rs` is the one place
its names are written, and a wallet that does not know them changes nothing (nothing
asked, nothing held back). Where the wallet's view cannot be shown over the exchange's
page (a browser) the plugin's `grant` passes the `needs-user` on, and the page opens the
wallet's approval page for the request.

## 9. Findings: tokens2 as the ledger of an exchange

What worked without friction: one transfer opening a row on stated terms; `getEscrow`
answering the row with its orders (the frozen bit is what the recourse rule reads); the
trustee's sub-account read; the issuer being able to pay back into a row; a trustee that
is also the beneficiary; the wallet's custodian surfaces fitting the trading balance as
they are; a beneficiary holding without having accepted.

1. **A refused call cannot be caught.** It is why a proxied token's payout has to be a
   transaction of its own and costs its buyer a second one. A transfer whose refusal
   comes back as an answer would let it be paid in the action where it can be.
2. **A cancellation is not in `getEscrow`'s answer.** The row of a cancelled token still
   answers as before, so an action cannot see the cancellation without a second call
   (`getToken`); the exchange does not make it on every action and relies on `assess`
   being sent. The cancelled mark in `getEscrow`'s answer would make `assess` unnecessary
   for it.
3. **The exchange is not told of deposits and withdrawals** (they are the user's
   transfers). The trading balance is read again by the client after its own deposit, and
   the exchange's history has no rows for them. tokens2's query service now answers a
   trustee's own query service the stored transfers of its addresses (`eventsOf`), which
   is how `history` could list them; not built here.
4. **A client plugin is not told its network's address.** A link to another app's site
   (a token's terms on its issuer's) can be made whole only where a view says where it
   is; the terminal view has no such word from its host, so there the plugin answers the
   site and the path.
5. **The wallet's `deposit_into` states no terms** (`terms` 0). Should a transfer into
   another trustee's escrow come to have to state them (tokens2's open question), every
   app's deposit through the wallet fails until the wallet states the terms it showed.
6. **No "mints no more"**: an issuer cannot give up minting what is authorized and not
   issued. Stated to participants like the rest would be, if tokens2 recorded it.
