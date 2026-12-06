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
its browser test. The repository's `packages/deprecated/ExchangeDemo/` scripts (the legacy demo harness, no longer maintained) boot and seed a local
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

## Funds in the token ledger

How the exchange holds funds in `tokens2`, which tokens it holds, what margin
requires of a token and what happens when a token's issuer acts on funds the
exchange holds are in [DESIGN-TOKENS2.md](DESIGN-TOKENS2.md); the choices
that are the owner's to look at in
[DECISIONS-FOR-REVIEW.md](DECISIONS-FOR-REVIEW.md); what was not walked on a
live chain in [LIVE-CHECKLIST.md](LIVE-CHECKLIST.md). In short:

- A user's trading balance is the address `{exchange, user, 16}`; what a book
  has committed is `{exchange, exchange, 17, market}`, one per token
  (`service/src/custody.rs`). A deposit and a withdrawal are each ONE
  transfer of the user's own; every movement the exchange makes is one
  transfer between a trading balance and a book, netted per token at the end
  of the action (`service/src/ledger.rs`).
- The exchange holds any token that is not cancelled, and every market has
  margin and lending: what a token's issuer may do to it is the risk of those
  who trade it, which the client says of every market. What the exchange
  guarantees is THE RECOURSE RULE (`service/src/ledger.rs`): what happens to
  one token of a market never takes or locks the other. A book whose row was
  taken from, frozen or cancelled takes nothing new; every claim in a taken
  token is paid the same part of itself and the rest written down for its
  owner; a frozen or proxied token's payout is kept and paid by `collect`;
  the other token is paid whole.
- The exchange's views trade a token only for a user who accepted its terms,
  on the client; the service checks nothing of it. What the user lets the
  exchange read of their wallet (balances, acceptances) is used on the device
  and never sent anywhere (`client-plugin/src/grant.rs`).

## What the check of a book's funds does not see

That check sees ONE thing: a change of the row made by somebody else, which
can only be the token's issuer (of a token that is not firm): what then
happens is the recourse rule. It does NOT
see an error in the exchange's own accounts: the running total is moved by
the same amounts the exchange transfers, and nothing in the service adds up
the relay's reserves, the vaults, the levels' offers and proceeds, the
stops' principal and unclaimed batches, the loans' collateral and surplus
and what is owed to hold the sum to it. That sum is made by the chain tests
(`audit` in `service/src/tests.rs`), after every action of a seeded random
sequence of all the actions among others (`service/src/review1_tests.rs`).

Known and pinned by tests in `review1_tests.rs`, each as it is today:
- the first lender of a vault can make its one share worth much and take up
  to a quarter of the next lender's deposit by rounding;
- the limits on a market's price levels, stop prices and loan prices are
  shared by all accounts and cheap for one to fill.

`packages/deprecated/ExchangeDemo/prepare_packages.py`. The demo is not a production deployment or a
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
