# The exchange's client plugin (`/client-plugin.wasm`)

The exchange's client side for any client that runs client plugins (`clpsi`
today; see `doc/src/specifications/app-architecture/client-plugins.md`): the
reads a view shows, as methods; a view (`../cli-view` for a terminal) draws
and asks, and holds no arithmetic. Every amount and price a view shows is
this plugin's text.

**What is here is the READS.** Placing and cancelling orders, stops, loans,
lending, liquidity, deposits and withdrawals are not built: the service is
being moved from the `tokens` ledger to `tokens2` first, and what a deposit
and a withdrawal are changes with that (see "Not built").

| Where | What |
|---|---|
| `api/` (`exchange-client-api`) | the interface: methods, events, their records. What a view links |
| `src/query.rs` | the one module that knows the query text and the shape of an answer |
| `src/logic.rs` | amounts and prices as text, a book's running totals, a bar's label: the web page's rules (`ui/src/amounts.js`, `order-book.js`, `market-policy.js`), integers end to end |
| `src/lib.rs` | the tables (`Held`: the markets read; `BookLevel`, `BookSide`: the book of the ONE market a view opened), the stamp rule, the methods |

It is a plain wasm module for `wasm32-unknown-unknown` (imports only
`psi.*`), with no dependency on the chain's crates, and a cargo workspace of
its own (with `api/`): it is not one of the packages `packages/user`'s
workspace builds.

## It needs the query service's GraphQL

A client's host asks a service one way: `/graphql` (or `/pql`). The exchange's
query service answered REST paths only; its GraphQL (every list a
connection) is the branch `claude/exchange-query-entry`
(`query-service/src/gql.rs`), **not on head when this was written**. Against
a node whose `r-exchange` has no `/graphql`, every read here fails with the
node's word. `rust/clpsi/tests/exchange_test.py` runs against a package built
from that branch.

## Nothing is live, and why (gaps in the service)

A client plugin is meant to hold tables kept current by its service's
events. The exchange streams none: its nine events (`traded`, `liquidated`,
`stoptraded`, `auctionwork`, `candle5s` … `candle1d`) are stored history
with no audience, so the node sends them to nobody; and there is no event at
all for a market being created, the relay's reserves moving, a book level
changing, a position, a loan, a stop or the open bar. So:

- a market, its book, executions, bars and positions are read when a view
  asks (`open`, a list's page) and when the user says so (`refresh`);
- every answer says the block it was read at, what is held is tagged with it,
  and an answer of an earlier block never replaces what is held;
- **nothing polls**; `summary().live` is `false`.

The events the service needs are asked of its owner and belong to its port
to `tokens2`: one `marketChanged` per action and level changes coalesced
per action, to everybody; position changes to their owner; `traded` with
its block's time so that the open bar is folded here. `market_changed` and
`book_changed` (this plugin's events to its views) are raised today when a
read comes back; they will be raised by those events, and no view changes.

## The whole of it

| What a view shows | Method | From | Terminal screen / key | Tested in `exchange_test.py` |
|---|---|---|---|---|
| the markets | `markets(page)` | a page read now (forward) | Markets; `m` more | X1, X4 |
| one market: relay, lot, step, mode, spread | `open(market)`, `market(id)`, `refresh()` | market + both sides' first rows in ONE query, one block; then what is held | Markets `Enter` / a row; `/` by number; `r` | X1, X2, X4 |
| a book's side, with running totals | `book(market, bid, page)` | what is held; past it, one query a call (forward) | Book; `m` more depth | X1, X4 |
| executions | `trades(market, page)` | the node's history, newest first (forward: older) | Book, beside the book | X1, X4 |
| bars | `candles(market, interval, page)` | the node's history + the open bar, in the order of time (`last`, `before`) | Chart; `[` `]` bar length, `-` `+` zoom, `<` older, `>` latest | X1, X4 |
| a token | `token(id)` | a point read | (the pair's names) | X1 |
| the user's orders, stops, loans, lending, liquidity | `orders`, `stops`, `loans`, `lending`, `liquidity` | a page read now, each row with its market | Mine; `←` `→` or the kind's name; `m` more | X3, X4 |
| who, which market, as of which block | `summary()`, `card()` | what is held | the tabs' line; the landing page's card | X1 |

Events: `market_changed(market)`, `book_changed(market)`.

The user's own lists are answered to the signed-in user in the exchange's
own view; the query service itself answers them to that account only, on
the exchange's own host.

## Not built

Every command (the service's `create`, `trade`, `limit`, `cancel`,
`settle`, `stop`, `cancelstop`, `claimstop`, `borrow`, `repay`, `claim`,
`lend`, `unlend`, `addliq`, `remliq`, `liquidate`, `renew`, `process`),
deposits and withdrawals, the user's balances at the exchange, the bounded
"settle what is mine" scan (`settle_all` with a cursor), a transfer history,
and the estimates a ticket shows (a market order's output, a stop's
minimum, a loan's terms, a liquidity preview). They follow the port: a
deposit becomes the user's own `tokens2` transfer into `exchange.<user>.16`,
added to one transaction by the wallet's plugin (`deposit_into`), and a
withdrawal the transfer back (`withdraw_from`).

Known limits of what is built: the plugin holds one market's book (the
last one opened); a book's later pages are of a later block than its first
(the side is as of its first page until read again); `clpsi`'s frame says
"connecting" for this app, because the plugin has no subscription.

## Build and test

```sh
cd packages/user/Exchange/client-plugin
cargo build --release --target wasm32-unknown-unknown          # -> exchange_client_plugin.wasm, served as /client-plugin.wasm
cargo test --workspace --target "$(rustc -vV | sed -n 's/host: //p')"   # native: the arithmetic, the queries, the plugin against a scripted host
cd ../cli-view
cargo build --release --target wasm32-unknown-unknown          # -> exchange_cli_view.wasm, served as /cli.view.wasm
cargo test --target "$(rustc -vV | sed -n 's/host: //p')"      # native: the chart, the screens
rust/clpsi/tests/exchange_test.py                               # against a real node: see its header
clpsi --dev exchange=<dir with the two modules> exchange
clpsi --dev exchange=<dir> call exchange open '{"market":1}'
```

(`packages/.cargo/config.toml` builds for wasm by default: a native test
needs `--target`.)
