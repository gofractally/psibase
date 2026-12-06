# Exchange

A Psibase service using native objective `Table` records and the token ledger
`tokens2` (packages/user/Tokens2). Anyone can create a book for a
token pair by funding both sides of its relay. Multiple independently funded
books can use the same pair, with distinct market IDs and isolated collateral,
relay reserves and lending vaults. A creator chooses base/quote orientation and
the integer execution lot without capturing an exclusive token-pair namespace.

`service/` contains the consensus accounting and matcher. `query-service/`
answers GraphQL (`/graphql`) and pql (`/pql`) and nothing else: every list a
connection, an account's own lists to that account only. `ui/` is the web
page, a view of the client plugin ([ui/README.md](ui/README.md)); `e2e/` is
its browser test. The repository's `demo/` scripts boot and seed a local
development chain (they are of the service before its move to tokens2: see
the hand-off).

`client-plugin/` and `cli-view/` are the exchange for a client that runs
client plugins (`clpsi`, and a page through `clientPlugin()`): an opened
market followed live by the service's events, every action as a command, and
deposits and withdrawals through the wallet's plugin. The terminal view has
a ticket or a key for every one of them (each also a region to point at),
shows the plugin's estimate before a ticket is sent, and keeps the user's
positions current from the service's events. See
[client-plugin/README.md](client-plugin/README.md). `core/` is the arithmetic
and the events' records the service and the plugin share. The legacy browser
plugin is gone, and so are the REST paths the page read before (`/markets`,
`/market`, `/book`, `/snapshot`, `/positions`, `/position`, `/asset`,
`/funding`, `/stops`, `/stop`, `/trades`, `/candles`, `/tokens` and their
`/api/` spellings) and the `snapshot` action: the page asks its client
plugin, the plugin asks GraphQL.

## An account's history

Every action that is an account's own doing stores one `activity` event
for it (sent to that account alone), with the account as a column: the
query service's `history(user, market, first, after)` reads an account's
rows by that column's index, the newest first, at most 100 a page, for that
account only. The kinds and what is not recorded (a maker's fill at the
moment it happens, deposits and withdrawals) are in
[client-plugin/README.md](client-plugin/README.md). A service that was
installed before the event existed asks for its indexes by running `init`
once more (`init` asks every time; asking twice changes nothing); rows from
before the upgrade do not exist.

## A book's funds, and what the check of them does not see

A user's trading balance is the escrow `exchange.<user>.16` of the token
ledger; what a book has committed is `exchange.exchange.17.<market>`, one
per token (`service/src/custody.rs`). The exchange keeps its own running
total of each book escrow (EscrowTable) and, at the end of every action that
pays a token out of a book or commits anything to it, compares that total
with what the ledger says the escrow holds (`service/src/ledger.rs`); where
they differ the action is refused.

That check sees ONE thing: a change of the escrow made by somebody else,
which can only be the token's issuer recalling from it (a token that is not
unrecallable). It does NOT see an error in the exchange's own accounts: the
running total is moved by the same amounts the exchange transfers, and
nothing in the service adds up the relay's reserves, the vaults, the
levels' offers and proceeds, the stops' principal and unclaimed batches and
the loans' collateral and surplus to hold the sum to it. That sum is made by
the chain tests (`audit` in `service/src/tests.rs`), after every action of
a seeded random sequence of all the actions among others
(`service/src/review1_tests.rs`).

Known and pinned by tests in `review1_tests.rs`, each as it is today:
- a recall of even one unit from a book's escrow is never made good: every
  action that would pay or commit that token in that market is refused from
  then on, and an order or stop that is owed both tokens cannot leave with
  either (what is owed in the other token alone still can). How to end that
  state is not decided;
- the first lender of a vault can make its one share worth much and take up
  to a quarter of the next lender's deposit by rounding;
- the limits on a market's price levels, stop prices and loan prices are
  shared by all accounts and cheap for one to fill.

`demo/prepare_packages.py`. The demo is not a production deployment or a
completed external audit. See `docs/exchange/SECURITY.md` for the independent
implementation review, assumptions and remaining deployment work.

## Native execution candles

Candles support 5 seconds, 15 seconds, 1 minute, 1 hour and 1 UTC day. The service
keeps one current nonempty candle for each market and interval; completed candles
are public native history events and may be pruned. It never stores historical
candles in objective tables or synthesizes bars for empty intervals. Coverage
starts when this version is deployed; old execution events are not presented as
a completed historical candle backfill.

Prices are stored as exact base/quote atom ratios. The public chart DTO uses
`quoteAtoms * 10^18 / baseAtoms` integer prices with page-level `price_precision =
quotePrecision + 18 - basePrecision`, preserving positive prices even for native
assets whose whole-token price is below one quote atom. Display conversion floors
only this high-precision DTO; stored OHLC ratios remain exact. Volume uses real
base-token atoms. See [candle storage and API](../../../docs/exchange/CANDLES.md).
