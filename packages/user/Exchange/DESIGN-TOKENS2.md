# Exchange on tokens2's one transfer rule

How the exchange holds funds in `tokens2` (gofractally/psibase#2404, the model of
`packages/user/Tokens2/ONE-TRANSFER-DESIGN.md`): which address holds what, who may take
from it, which tokens the exchange holds, and what it does when a token's issuer acts on
funds it holds. "Row", "terms", "offer", "trustee", "beneficiary", "kind" and "tag" are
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
triggered ones; payouts written down as owed (section 6). Liquidity shares, lenders'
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
exchange comes to hold a token: it checks the token (section 4), accepts it as the
exchange (a trustee holds only a token whose issuer's terms it accepted; where the issuer
chooses its holders this fails until it approved the exchange) and publishes the offer.
It is done once per token; a second call reads one row of the exchange's own and asks the
ledger nothing.

**Chosen over the Escrow demo's pattern** (the user sets funds aside at `{user, exchange,
16}`, calls an action of the exchange, the exchange pulls them): see
`DECISIONS-FOR-REVIEW.md` 1. In short: a trading balance is one long-lived row per user and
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

- **The exchange** accepts every token it holds, in `offer` / `create`.
- **A user who deposits a token has accepted it**: the deposit leaves the user's own
  balance, which only an account that accepted the token has. Nothing is asked again.
- **A user who is PAID a token it never held** (it bought it, or was advanced it) holds it
  as the beneficiary of the exchange's row, which tokens2 allows without the user's
  acceptance: the exchange, which accepted the token, is the holder bound by the issuer's
  terms. tokens2 refuses the withdrawal into the user's balance until the user accepts
  the token ("the account has not accepted this token"); nothing is lost meanwhile.
- **Where it is asked: in the wallet**, on the token's screen ("Accept this token", with
  what its issuer may still do). **Where it is said: in the ticket.** The client plugin's
  estimate of any order that would pay the user a token it has no trading balance of adds
  the line "New token": that the exchange holds it for the user and that it must be
  accepted in the wallet before it can be withdrawn (`ticket::receives`,
  `logic::new_token_text`). The Withdraw ticket says the same, and a withdrawal the ledger
  refuses for that reason is answered in those words (`logic::ACCEPT_FIRST`).
- **Not enforced by the service, because it cannot be**: section 9, finding 1.

## 4. Which tokens the exchange holds

Read from `tokens2.getToken` (never proxied) when the exchange first meets a token
(`offer`, `create`); `custody::not_held` and `custody::is_firm`.

| the token | the exchange | why |
|---|---|---|
| **cancelled** | does not hold it: `offer` and `create` refuse | every action of it is refused by the ledger, for good |
| **may route its transfers, its set-up or its reads to its issuer's service** (`may_proxy` has TRANSFER, SET_UP or READ; whether it does so yet or not) | does not hold it: `offer` and `create` refuse | such a token promises only its interface. The exchange could not know what a book holds (the issuer answers the read), could not rely on a movement between two of its own addresses, and the issuer's code would run inside every action. A refusal by the issuer's service cannot be seen before the call and cannot be caught, so section 6's remedy does not reach it. Once the issuer gives those rights up (`giveUpProxy`) the token is held |
| keeps only its issuer's say over WHO HOLDS it (`may_proxy` = ACCEPT) | holds it, once the issuer lets the exchange accept it; never firm | its ledger is the built-in one. The issuer's service is called once, when the exchange accepts the token in `offer` / `create`, and never while trading |
| **firm**: `may_proxy` 0 and unrecallable, unfreezable and uncancellable | holds it; its markets have **margin and lending** | nobody but the parties of an address can ever change what is at it. All four are for good in tokens2, so a token found firm stays firm |
| anything else (its issuer can still take from any address, freeze, or cancel) | holds it; **spot only**, for good for that market | section 5 and 6 |

**Margin requires firm tokens.** This restates v5's "margin requires unrecallable tokens
and a burned administration NFT (no future control)". An issuer is an account for good
now, so "nobody controls the token" is restated as the issuer having given up every right
over funds others hold: taking, freezing, cancelling, and the right to proxy. A market's
`margin_enabled` is decided when it is made (both tokens firm) and never changes: making
the tokens firm later does not certify an old book (it may already be short); a new
market of the same pair has margin. What is NOT required: that the token is fully issued
(`DECISIONS-FOR-REVIEW.md` 3).

## 5. What an issuer can do to funds the exchange holds, and what then happens

Only to a token that is not firm, and only its issuer.

| the issuer | the ledger then | the exchange |
|---|---|---|
| takes from a book's row (v5's "recall") | the row holds less than the book's accounts say | `token_intact` fails for that market and token: nothing new is committed to that book (every trade, order, loan is refused: "market escrow changed externally; deposits and withdrawals paused"); what pays the OTHER token still pays; section 6. If the issuer pays it back (it may pay into any address of its token by its right) the book is whole again |
| freezes a book's row | nothing enters or leaves it | the same, until it is unfrozen (the issuer can always unfreeze) |
| takes from a user's trading balance | that user has less | nobody else is touched; the exchange keeps no number for a trading balance, so nothing of its own is wrong |
| freezes a user's trading balance | nothing enters or leaves that row | nobody else is touched. The user's own actions that would commit that token fail in the ledger's words ("this address is frozen"); what an exit would pay the user in that token is written down as owed (section 6) and the other token is paid |
| cancels the token | every action of it is refused, for good; its rows are swept | its markets stop. Trading balances and book funds of the OTHER token still leave: withdrawals, unfilled orders, liquidity (the spot exit), the other half of an exit that pays both. What was held in the cancelled token is gone, as for every holder of it |

The check (`ledger::token_intact`, once per token and action) reads the book's row with
`getEscrow` (amount and the frozen bit) and compares the amount with the exchange's own
running total (EscrowTable); in a market that is not of firm tokens it also reads the
token's record for the cancelled mark. In a market of firm tokens none of the above can
happen; the amount check is kept there as the one cheap call it is.

What the check cannot see is said in `ledger.rs` and the README: an error of the
exchange's own accounts. The chain tests' `audit` adds them up.

## 6. A payout the ledger cannot make is kept, not lost with the other one

v5's first review, item 1: an exit that pays BOTH tokens (cancelling a partly filled
order, claiming or cancelling a stop) was refused whole when ONE token of the book was
short, so one unit recalled of token A locked every such user's token B for good.

Now (`ledger::settle`): an action that commits nothing and only pays out is settled
payout by payout. A payout is made if `payable`: the book's funds of the token are whole
and, where the token is not firm, the user's trading balance of it is not frozen. One
that is not payable, **while another payout of the same action is**, is written down in
`OwedTable (owner, market, token) -> amount` and the action succeeds: the other token is
paid. An action none of whose payouts can be made fails as before.

- What is owed stays in the book's row and in the book's total (the audit counts it).
- `collect(market, token)` pays it, to its owner only, once the token is payable again,
  and removes the row. The query `claims` lists it (action `collect`) with what it would
  pay NOW, which is nothing while the token is short, frozen or cancelled, so the client's
  "Collect proceeds" takes it by itself when it can and leaves it otherwise.
- The history says both: "Payout held back", "Held payout collected" (activity kinds 16
  and 17).
- A cancelled token's owed amount is never paid; the row stays as the record.
- Not covered: an action that also COMMITS funds (a trade, a repayment) still needs the
  whole book and fails whole. That is not an exit, and nothing is locked by its failing.

## 7. Calls, reads and nesting

Per action of the exchange, into tokens2: one `getEscrow` per token the action touches
(two for a trade), one `transfer` per token with a net movement (at most two); in a
market that is not of firm tokens one `getToken` per token more, and for an action that
only pays out one `getEscrow` of the user's trading balance per token paid. `offer`:
`getToken`, `accept`, `setOffer`, once per token.

Nesting: the user's action of the exchange (1) calls `tokens2.transfer` (2), whose writes
are billed (3 more): five levels. `offer` / `create` call `tokens2.accept` (2), which for a
token whose issuer chooses its holders calls the issuer's `onAccept` (3). The exchange
calls nothing else, and nothing calls back into it (the service is not recursive: a
re-entry is refused by the chain).

The query service (`exchange+1`) reads rows with `tokens2.getEscrow` itself: tokens2
answers a trustee's own sub-account as the trustee. v5's two read actions of the service
(`heldFor`, `bookFunds`), which existed only because the trustee alone was answered, are
gone.

## 8. What changed from v5, in one place

| v5 (earlier tokens2) | now |
|---|---|
| `exchange.<user>.16` under offer 26 (auto-deposit, keep at zero, partial) | `{exchange, user, 16}` under offer `0x23` |
| `exchange.exchange.17.<market>` under offer 25 (one-way, keep at zero, partial) | `{exchange, exchange, 17, market}` opened by the exchange's own transfer stating `0x21`; no offer for kind 17 |
| `offer(token)`: two offers | `offer(token)`: the token's check, `accept`, one offer |
| margin: unrecallable and the control NFT burned | margin: firm (section 4) |
| any token could be listed | cancelled and issuer-run tokens are refused |
| `getEscrow(..).value` against the running total | `.amount`, the frozen bit, and the cancelled mark where it can be set |
| an exit paying both tokens refused when one was short | the other token is paid, the short one owed; `collect` |
| a recalled unit could never be put back | the issuer can pay it back (tokens2: the issuer deposits into any address by its right) |
| `heldFor`, `bookFunds` actions for the query service | the query service calls `getEscrow` as the trustee's sub-account |
| `recall` in tests | the issuer's transfer from the address to its retired address |

## 9. Findings: tokens2 as the ledger of an exchange

What worked without friction: one transfer opening a row on stated terms; `getEscrow`
answering the row with its orders (the frozen bit is what makes section 6 possible); the
trustee's sub-account read; the issuer being able to pay back into a row; a trustee that
is also the beneficiary (`{exchange, exchange, 17, tag}`); the wallet's custodian
surfaces fitting the trading balance as they are.

1. **A trustee cannot learn whether an account has accepted a token, and cannot ask for it
   in its own transaction.** The exchange needs: "before I credit token K to user U, U has
   accepted K" (the owner's rule that holding a token means having accepted its issuer).
   In the way: `getEscrow` / `getBalance` answer an own balance to its account only, so
   the exchange cannot read whether `{U, U}` exists; and the wallet's client plugin offers
   other apps `deposit_into`, `withdraw_from` and `request_payment` but nothing that puts
   `accept(token)` into a transaction another app opened. The only proof available is a
   deposit of that token, which a first-time BUYER of a token cannot make. What would do:
   a public `hasAccepted(token, account)` (the fact is not private: the issuer of a
   sees-all token and every payer learn it), or `accept_in(tx, token)` in the wallet's
   plugin for other apps. Until then: section 3.
2. **A token that proxies transfers cannot be held by a service that pays two tokens in
   one action.** The exchange needs either a transfer whose refusal comes back as an
   answer and not as the failure of the whole action, or a promise that a movement
   between two addresses of one trustee is the built-in rule. In the way: "a proxied
   token promises only its interface", and a failed call cannot be caught. The owner's
   purpose for proxies names the exchange ("custom tokens to interact with the standard
   wallet and exchange apps"); as built, the exchange refuses exactly those tokens.
3. **Detecting a cancelled token costs a second call.** `getEscrow` still answers for a
   cancelled token (by design), without the mark; the exchange calls `getToken` as well,
   per token per action, in markets that are not firm. The cancelled mark (or the token's
   settings byte) in `getEscrow`'s answer would make it one call.
4. **No "mints no more".** `max_issued` is fixed at creation and an issuer cannot lower
   it or give minting up, so "nobody can change this token's supply" cannot be required
   of a margin token unless it is already fully issued (tokens2's own design notes this).
5. **The exchange is not told of deposits and withdrawals** (they are the user's
   transfers; there is no notice to a trustee). The trading balance is therefore read
   again by the client after its own deposit, and the exchange's history has no rows for
   them. tokens2's query service now answers a trustee's own query service the stored
   transfers of its addresses (`eventsOf`), which is how the exchange's `history` could
   list them; that is not built here.
6. **The wallet's `deposit_into` states no terms** (`terms` 0). Should the owner decide
   that a transfer into another trustee's escrow MUST state terms (tokens2's open
   question), every app's deposit through the wallet fails until the wallet states the
   terms it showed. The exchange's own tests deposit both ways.
