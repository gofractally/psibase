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
