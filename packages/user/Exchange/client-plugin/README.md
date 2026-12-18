# The exchange's client plugin (`/client/client-plugin.wasm`)

The exchange's client side for any client that runs client plugins (`clpsi`
today; see `doc/src/specifications/app-architecture/client-plugins.md`): the
reads a view shows, as methods; a view (`../cli-view` for a terminal) draws
and asks, and holds no arithmetic. Every amount and price a view shows is
this plugin's text.

**Everything the exchange does is here**: the reads, every action as a
command, and TICKETS: a command as a person fills it in (amounts and prices
as text), with what it would do said before it is sent. The terminal view
has a ticket or a key for each (`../cli-view`, the table below).

**A typed figure is read in ONE place** (`src/ticket.rs` `atoms`), for the
web page, the terminal and `clpsi call` alike; the views send the text as
typed. Read: digits with at most one point, digits before it, after it or
both (`.1` is 0.1, `1.` is 1), spaces around, and commas that group the
whole part in threes (`1,000.5`). Refused, in words, and never rounded:
nothing, a lone point, a sign, an exponent, any other character ("X must be
a positive decimal number."); a comma that is not such a separator, so that
`1,5` is not read as 15 ("X has a comma that is not a thousands separator:
write 1,000.5 or 1000.5."); more decimals than the token has ("X supports at
most N decimal places."); more than 2^64 - 1 units, or zero where zero means
nothing ("X is outside the allowed range."). The cases are
`tests/amount-cases.json`, held by this crate's tests and by the page's
(`ui/test/amounts.test.mjs`).

| Where | What |
|---|---|
| `api/` (`exchange-client-api`) | the interface: methods, events, their records. What a view links |
| `src/query.rs` | the one module that knows the query text and the shape of an answer |
| `src/logic.rs` | everything a view shows, as text, integers end to end: amounts and prices, a book's running totals, a bar's label and prices, a market's spread and rules, a row of the user's own with its words and its actions (`Shown`), a receipt, a collecting, the line of news, a number as typed |
| `src/ticket.rs` | tickets: how each is laid out (`form`: title, sides, fields, labels, defaults, percent parts, or why it cannot be filled in), text to the service's units and one command, with the estimate (a market order's output and minimum, a stop's trigger and minimum, a loan's terms, a liquidity preview), and the tickets with nothing to fill in (a row's cancel, settle or claim; a market's liquidate, process, renew) |
| `tests/view-cases.json` | what the plugin answers for a set of states and the texts every view must show of each: made by `tests/view_cases.rs` from the plugin's own functions (never by hand; `EXCHANGE_WRITE_VIEW_CASES=1` writes it again), and what the page's and the terminal view's tests draw |
| `src/own.rs` | the user's own positions, read once and then kept from events |
| `src/act.rs`, `src/live.rs` | the commands; the subscription and its fold |
| `src/lib.rs` | the tables (`Held`: the markets read; `BookLevel`, `BookSide`: the book of the ONE market a view opened), the stamp rule, the methods |

ONE plugin, any view. The page and the terminal link the same module and
neither knows the other; the plugin does not know which host or view it runs
under. So whatever both views would work out (how an amount reads, a
ticket's defaults, which actions a row has, a status word, the wording of a
receipt or of a refusal) is worked out here and answered display-ready, and
a view only draws it and says what the user did. A third, shared "ui"
module is not needed for that and does not exist.

It is a plain wasm module for `wasm32-unknown-unknown` (imports only
`psi.*`), with no dependency on the chain's crates, and a cargo workspace of
its own (with `api/`): it is not one of the packages `packages/user`'s
workspace builds.

## What is live

Opening a market subscribes to the service (`summary().live` says whether the
subscription is answered). Nothing polls.

- **The market and its book**: the relay and both sides of the book the
  plugin holds are changed by `marketChanged` and `levelsChanged`.
- **The trading balances** that were read (`funds`): by `fundsMoved`. A
  deposit or a withdrawal is the user's own transfer in the token service,
  for which the exchange emits nothing: the plugin that made it reads the
  balance again at the transfer's block (never from the reply) and says
  `funds_changed`. One made from ANOTHER client is seen when `funds` is
  asked again: that is the one thing here that is not live.
- **The user's own positions** (`src/own.rs`): while a market is followed
  the first hundred rows of each of the five lists are read ONCE, in one
  query at one block, and then kept from events:
  - an ORDER is folded entirely, with `exchange_core::owner::Orders` (the
    crate the service's own tests hold to its rows): its row from the
    owner's `positionChanged`, and what it still offers and has earned from
    its level's figures in everybody's `levelsChanged`. A fill by somebody
    else, of which the owner is sent nothing of their own, changes the row
    with no read. (For this the `orders` query answers each order's `debt`
    and its level's `levelOutgoing`, `levelShares`, `levelIndex`.)
  - LENDING and LIQUIDITY shares are the event's own figure; what they are
    worth follows the market.
  - a STOP that is cancelled or claimed leaves by its event; one that
    triggers takes its part of its batch (`stopBatch`, `claims::stop_claim`).
  - a LOAN that is repaid or claimed changes or leaves by its event.
  - **Read again, and why** (one query, at the event's block): a NEW stop
    (its trigger is its pool's; `positionChanged` does not carry it), a NEW
    loan (its cohort's units of collateral and debt are the cohort's row),
    and a loan whose cohort was LIQUIDATED (its part of the surplus is of
    the cohort's row; `liquidated` says the cohort's totals at that moment,
    not what the shared crate's `loan_claim` takes). Each would be folded
    too if `positionChanged` carried the trigger and the two units, and a
    liquidation the cohort's original units: three more integers in events
    that are bounded records, so a NEW event by the pssz rule. Not done here.
  - A list of more than a hundred rows is not kept: its pages are read from
    the node, and read again when `positions_changed` says so. With no
    market open nothing is followed, and every list is a read.
- **Executions and bars** are pages of the node's history, asked again when
  the plugin says `executed`. (Folding `traded` into the open bar and the
  tape is not built: the event carries the block's time for it.)

### The history, and its event

The service stores one event for each thing an account does at the exchange
and sends it to that account alone: `activity(who, owner, market, kind, side,
price, amount, other, item, time)` (kinds: `exchange-core`'s
`events::activity`). `owner` is a column of its own, which is what the
history is read by (the events service's index over it, and over (owner,
market)); the older owner-only events name their account only inside the
audience record, which cannot be indexed.

| Row (`kind`) | Recorded by | `amount` / `other` |
|---|---|---|
| execution as a taker (1) | `trade`; what a `limit` crossed on its way in | given / got |
| order placed (2), cancelled (3) | `limit`; `cancel` (and a retired level's remainder taken back by a new `limit` at its price) | offered; returned / proceeds paid with it |
| a resting order's fills, as a maker (4) | `settle` (and the proceeds part of 3) | — / proceeds, at the order's price |
| stop armed (5), cancelled (6), executed (7) | `stop`, `cancelstop`, `claimstop` | input; returned; spent / bought |
| lent (8), taken back (9) | `lend`, `unlend` | lent; — / paid |
| borrowed (10), repaid (11), a liquidated loan claimed (12) | `borrow`, `repay`, `claim` | collateral / advance; debt / collateral; — / surplus |
| liquidity added (13), removed (14), market made (15) | `addliq`, `remliq`, `create` | base / quote |

What it does NOT have, and why:
- a maker's fill at the moment it happens: a fill moves a level as a whole
  and writes no maker's row (that is what keeps a market order's cost
  independent of how many makers rest at a price). A maker's fills are
  recorded when their proceeds are collected (`settle`, `cancel`, "Collect
  proceeds"), at the order's price; until then the open order's row shows
  them as its proceeds;
- whose loan a liquidation closed: told when the borrower claims;
- deposits and withdrawals: they are the user's own transfers in the token
  ledger (`tokens`), of which the exchange is not told. They are in the
  wallet's history of that account ("this account in your wallet").

A row that arrives by its event has no cursor (the stream does not carry a
stored event's number); it is newer than every row read, so paging to older
rows never needs one.

### The news of the chain

`liveness()` answers from what the host delivered: every block is told on
the subscription of the open market, with or without events (`block`: what
is held is as of it), and every answer and receipt says its block (`head`
is the highest heard of). Nothing is asked of the node for it. A silence is
waited for by one sleeping task (`host.sleep`, a local clock) that tells
the views once (`head_changed(head, true)`) and ends; news starts it again.
`heard` is when THIS DEVICE was told, not the block's own time: no notice a
plugin receives carries a block's timestamp (`host::Update` has the number
only; the node's block notice has the time and both hosts drop it).
A stall with `live` true is an open and silent stream: the chain stopped or
the connection hangs, and nothing here can tell which. With `live` false
the stream ended and is being asked for again.

## Commands and tickets

- Every action is a method in the service's own units (a token's smallest
  unit, prices in ticks): `trade`, `limit`, `cancel`, `settle`, `stop`,
  `cancel_stop`, `claim_stop`, `borrow`, `repay`, `claim`, `lend`, `unlend`,
  `add_liquidity`, `remove_liquidity`, `liquidate`, `renew`, `process`,
  `create_market`, `settle_all`, `deposit`, `withdraw`.
- A **ticket** is the same in a person's terms: `estimate(draft)` answers
  the lines to show (or the problem, in words) from what the plugin holds,
  and `place(draft)` sends the command those figures come to. A `Draft` has
  a kind (`market`, `limit`, `stop`, `borrow`, `repay`, `lend`, `unlend`,
  `add_liquidity`, `remove_liquidity`, `create_market`, `deposit`,
  `withdraw`), a side, and text: a price, an amount (`0.0005`, or `50%` of
  what is available), a slippage. See `api/src/lib.rs`.
  `clpsi call exchange place '{"draft":{"kind":"limit","market":1,"side":true,"price":"64000","ticks":0,"amount":"0.0005","second":"","owned":0,"token":0,"other":0,"lot":""}}'`
- **An estimate is not a result.** It is computed from the market as held
  (a market order's from the relay alone, as the page did). A command
  resolves when its transaction was applied, with the block it is in; what
  it changed arrives by events. Nothing the plugin holds is changed from a
  reply.
- **Funds.** `deposit` and `withdraw` are one transaction each, whose
  transfer is ASKED of the WALLET's plugin (`request_payment`): the wallet
  decides whether the user must be asked, asks in its own view, and adds
  its own transfer; until the user decided the call fails `needs-user`, as
  the wallet said it, and is asked again afterwards. A first deposit of a
  token also carries the exchange's `offer` (the exchange accepts the token
  and offers trading balances in it); a cancelled token is refused before
  the wallet is asked. A withdrawal the ledger refuses because the user has
  not accepted the token is answered in words, with its terms' address.
  A token whose issuer's contract answers for its transfers is paid by the
  exchange in a transaction of its own (`collect`), which the plugin sends
  right after the action: the receipt's `note` says whether it was applied
  or refused and kept. What the exchange pays
  (proceeds, refunds, claims) is in the trading balance, `funds(tokens)`,
  not in the wallet's balance: the wallet shows it as held by the exchange,
  to withdraw. `wallet_balance` asks the wallet's plugin, which asks the
  user once; no ticket needs it (a deposit of more than the wallet has is
  refused in the token service's words).
- `settle_all(cursor)` claims a bounded stretch (16 rows) of what the user's
  orders, liquidated loans and triggered stops would pay; the view's
  "collect everything" calls it until `next` is empty. Nothing is claimed
  implicitly before another action.

## The whole of it

| What | Method | Terminal screen: key (each also a region to point at) | Tested |
|---|---|---|---|
| the markets | `markets(page)` | Markets; `m` more | X1, X4 |
| the list and the market to show, in one read (what the web page asks first) | `enter(market, page)` | — (the page) | native test, page.mjs |
| one market: relay, lot, step, mode, spread | `open`, `market`, `refresh` | Markets `Enter` / a row; `/` by number; `r` | X1, X2, X4 |
| a book's side, with running totals | `book(market, bid, page)` | Book; `m` more depth | X1, X4 |
| executions; bars | `trades`, `candles` | Book, beside the book; Chart `[` `]` `-` `+` `<` `>` | X1, X4 |
| the user's orders, stops, loans, lending, liquidity | `orders`, `stops`, `loans`, `lending`, `liquidity` | Mine; `←` `→` the kind, `↑` `↓` a row | X3, X4, X8 |
| the trading balances | `funds(tokens)` | Funds (`5`) | X2, X6, X8 |
| spot: market (slippage, minimum received), limit, stop (trigger validated) | `estimate`, `place` (`trade`, `limit`, `stop`) | Book or Chart: `b` buy, `s` sell; in the ticket `t` the kind, `←` `→` the side | X6, X8, view tests |
| a limit at a level's price | the same | Book: a level's row | X8 |
| settle, cancel an order | `settle`, `cancel` | Mine, Orders: `s`, `c` on the chosen row | X6, X8 |
| cancel, claim a stop | `cancel_stop`, `claim_stop` | Mine, Stops: `c` (armed), `s` (triggered) | X6, X8, X9 |
| margin: open, repay, claim a liquidated loan's surplus | `place` (`borrow`, `repay`), `claim` | Book/Chart/Funds: `x`; Mine, Loans: `p`, `s` | X6, X8, X9 |
| lend, take back | `place` (`lend`, `unlend`) | Funds: `l`; Mine, Lending: `u` | X6, X8 |
| add, remove liquidity | `place` (`addliq`, `remliq`) | Funds: `a`; Mine, Liquidity: `u` | X6, X8 |
| process liquidations, process stops, renew the lending term | `liquidate`, `process`, `renew` | Funds: `L`, `P`, `R` | X6, X9 |
| a new market | `place` (`create`) | Markets: `n` | X6, X8 |
| deposit, withdraw | `place` (`deposit`, `withdraw`) | Funds: `d`, `w` | X7, X8 |
| collect everything | `settle_all(cursor)` until `next` is empty | Mine or Funds: `e` | X6, X9 |
| the user's history at the exchange, the newest first (`market` 0: every market) | `history(market, page)`; a new row comes whole by the event `history_added(row)` | Funds: `h`; in it `o` older, `h` back | native tests, X10, page.mjs |
| the kinds of address the exchange holds funds at, named (16 "Trading balance"; 17 "A book's funds", never a user's): for ANY caller | `account_kinds()` | — (the wallet asks) | native test, X10 |
| whether news of the chain is arriving: the head block heard of, the block what is held is as of, how long ago the node was heard from, `fresh` / `behind` / `stalled` / `off` | `liveness()`; the event `head_changed(head, stalled)` | the footer's line, on every screen | native tests, X10, page.mjs |
| who, which market, as of which block | `summary()`, `card()` | the tabs' line; the landing page's card | X1 |
| what the user's orders, stops and loans of a market keep committed, per token | `reserved(market)` (the first hundred rows of each list; `more` where a list has more) | (the web page's Assets) | `logic.rs`, the page's browser test |
| a token: what its issuer has a say over, in words; where its terms are | `token(id)` (`say`, `terms_url`, `issuer`, `firm`, `proxied`, `refused`); `at(origin)` gives the plugin the network for the address | the open market's header, the Create market ticket | native tests; `token_safety_tests.rs` |
| what the user lets the exchange read of their wallet, on the device: the line that asks, the grant; then the user's markets first and marked, the acceptance gate, the wallet's balance in a deposit | `access()`, `grant()`, event `access_changed`; `Market.yours` / `mark`; `Form.problem` + `link`, `Form.notice` + `ask`; all of `src/grant.rs` | Markets: the line and `g`; a ticket's link and button | native tests (the rule: nothing of it is sent anywhere) |
| a trading balance: whether there is one, whether its token's issuer froze it | `funds(tokens)` (`opened`, `frozen`; a frozen one says so in `held_text`) | Funds | native tests; `token_safety_tests.rs` |
| a payout a book kept or wrote down (the recourse rule) | `funds(tokens)` says it beside the figure (`owed`, `short`); `settle_all` collects what can be paid, each in a transaction of its own; the history rows "Payout kept", "Payout written down", "Kept payout collected" | Funds; Mine or Funds: `e` | native tests; `token_safety_tests.rs` |
| whether the exchange takes deposits of a token; having it take them | `offered(token)`, `offer(token)` | (a deposit made by this plugin offers by itself; the web page asks before it links to the wallet) | the page's browser test; the service's `offer` tests |

Events to views: `market_changed(market)`, `book_changed(market)`,
`executed(market)`, `positions_changed()`, `funds_changed(token)`.

The user's own lists and every command are answered to the signed-in user in
the exchange's own view (`clpsi call` counts as one); the query service
itself answers an account's lists to that account only, on the exchange's
own host.

## Known limits

The plugin holds one market's book (the last one opened); a book's later
pages are of a later block than its first (the side is as of its first page
until read again); the estimate of a market order is of the relay alone;
tokens' details read once are kept for the session (a name its issuer
gives a token later is seen by the next session); the plugin's native tests cover the
arithmetic, the queries, the fold of the user's positions (`own.rs`) and the
reads against a scripted host, and the subscription's wiring and the
commands are covered against a node (`exchange_test.py`), not natively.

## Build and test

```sh
cd packages/user/Exchange/client-plugin
cargo build --release --target wasm32-unknown-unknown          # -> exchange_client_plugin.wasm, served as /client/client-plugin.wasm
cargo test --workspace --target "$(rustc -vV | sed -n 's/host: //p')"   # native: the arithmetic, the queries, the plugin against a scripted host
cd ../cli-view
cargo build --release --target wasm32-unknown-unknown          # -> exchange_cli_view.wasm, served as /cli/cli.wasm
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"      # native: the chart, the screens
rust/clpsi/tests/exchange_test.py                               # against a real node: see its header
clpsi --dev exchange=<dir with the two modules> exchange
clpsi --dev exchange=<dir> call exchange open '{"market":1}'
```

(`packages/.cargo/config.toml` builds for wasm by default: a native test
needs `--target`.)
