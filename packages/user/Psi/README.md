# Psi

The network's token as its issuer runs it: bond pools at each full moon, a
daily pool for btc, and a budget. Everything psi pays comes out of its
reserves first and is newly issued after.

A first build of the service, its query service, its client plugin and
its terminal view. The page is still the mock (`mock/`, sample figures,
and it says so on its face): the terminal view is the one view of the
plugin so far.

| Part | Crate | Where it runs |
|---|---|---|
| `service/` | `psi` | account `psi` |
| `query-service/` | `r-psi` | account `psi+1`; also serves the terms pages of psi's tokens and the app's site |
| `core/` | `psi-core` | the calendar, the shares and the UI events, shared by the three |
| `client-plugin/` | `psi-client-plugin`, interface `client-plugin/api` | `psi`'s `/client/client-plugin.wasm` |
| `cli-view/` | `psi-cli-view` | `psi`'s `/cli/cli.wasm`: the terminal view (`clpsi open psi`) |
| `mock/` | the page: A MOCK on sample data | `psi`'s site, until a page on the plugin replaces it |
| `listing/` | `profile.json` and `appstore/` | `psi`'s site: what the store shows |
| `terms/` | `psi.txt`, `bond.txt` | the issuer's own text on the terms page of psi and of each bond (`/token/<name>/terms`), given by the query service |

The package carries its site (kept in Files, served by the query service):
the page, the built plugin and terminal view from `client-plugin/dist`,
and the listing. It lists itself in the store when it is installed.

## What the service does

**Custody.** An account pays in and is paid out through one row of the
token service: what it holds at psi, `{psi, account, kind 16}`. The account
puts funds there and takes them out with its own transfers; nobody else can
pay into it. psi moves only what is there.

| Action | Who | What |
|---|---|---|
| `start(token, anchor, period, day, forSale, btcRate)` | psi, once | The token, the calendar (closing 0 at `anchor`, one every `period` seconds; a day is `day` seconds), the bonds each pool sells, the psi a day sells for btc |
| `setBtc(token)` | psi, once | Which token is btc |
| `count()` | anybody | What was paid into psi's own balance is added to the reserves |
| `bid(term, amount)` | anybody | Pays psi into the pool of `term` (1, 3, 6, 12, 24, 60 or 120 moons) at the coming closing. Not taken back. A pool takes one psi a bond at most |
| `claim(closing, term)` | the payer, once the pool closed | Its share of the pool's bonds as tokens of the bond `bYYMMDD` (the day it matures), made the first time |
| `redeem(closing, term)` | the payer, from maturity | Bonds never taken as tokens: one psi each |
| `redeemBonds(maturity, amount)` | a holder, from maturity | Bond tokens retired: one psi each |
| `bidBtc(amount)` | anybody | Pays btc into today's pool |
| `claimDay(day)` | the payer, once the day is over | Its share of the psi that day sold |
| `setLine(id, to, rate)` | psi | A budget line: `to` is due `rate` psi a day. Moves nothing: what the line was due stays due |
| `payLine(id)` | anybody | Pays a line what it is due for the time passed |

A calendar shorter than a day (a test chain's) names bonds `bYYMMDDHHMM`.

**UI events** (`core/src/lib.rs`, `PsiUi`): `Config`, `Totals`, `Pool`,
`Day`, `Line`, `Bond` are public; `Bid` and `BtcBid` go to the payer alone.
Each says whole values, so one heard twice changes nothing.

**Queries** (`psi+1`): `config`, `totals`, `pools(from, to)` (at most 12
closings), `days(from, to)` (31), `lines`, `bonds(maturities)` (64),
`allBonds(after)` (every bond that has a token, 64 a page), and, for the
account itself, signed in, `bids(account, …)` and `btcBids(account, …)`
(64 rows a page).

## The client plugin

Its schema is `client-plugin/api/schema.graphql` (written by the schema
test). Beside what the service says it derives: when a pool closes and
matures, a bond's name, what is owed, a payer's bonds in a pool, the psi of
a day's payment. `me` is the person's own: their payments, and what they
hold at psi, which it asks of the wallet's plugin, live. `me.bonds` is the
bond tokens they hold there, each with its maturity and name: the plugin
lists the bonds psi has made tokens for and asks the wallet about each, so
no view has to know a maturity to show a bond.

The plugin reads no clock for a query and reads nothing because time
passed. Where an answer is of a time, the asker says the time it means:
`open(at)` is the closing a payment made at `at` is for, with its seven
pools (a pool nobody paid into among them), and that day's btc pool;
`Line.due(at)` is what a budget line is due then. A view asks again with a
later time when its own clock has passed the `closesAt` or `endsAt` it was
told, so no view does the calendar's arithmetic.

Intents, each one transaction: `bid`, `bid_btc` (the person's own transfer
into what they hold at psi, asked of the wallet, then the service's action),
`claim`, `redeem`, `redeem_bonds`, `claim_day`, `pay_line`, `take_out`.

Every method is for psi's own view.

A pool and a day say their price as they stand (`Pool.price`, psi a bond;
`Day.price`, btc a psi), so no view divides.

## The terminal view

`clpsi open psi`: one screen. The bond pools of the closing that is open
and the day's btc pool, each with what was paid in, its price and the
person's own part; what is the person's own (psi and btc held at psi, bond
tokens, payments not yet taken); the budget's lines with what each is due;
psi's totals. Keys act on the line pointed at: an amount typed and Enter
pays into a pool (said back first: it is not taken back), `c` takes bonds
or a day's psi, `r` redeems, `t` takes out to the person's own balance, `p`
pays a budget line.

It opens two prepared queries on the plugin (`cli-view/src/queries.rs`) and
keeps no figure of its own. It has the clock: it counts down to the times
the plugin told it, and asks `open(at)` again when one has passed. What the
lines are due is asked about again every 15 seconds, and only while the
plugin is sent the chain's events (asking then reads nothing of the node).
Where the wallet has to ask the person first, the wallet's own view comes
to the front, and the payment is sent when it is approved.

## Not here yet

- A page on the plugin's live queries (the page is the mock).
- The day's btc going into a psi/btc market on Ex with matching psi (waits
  for Ex's `inProportion`).
- The miners' contracts (`minebtc`, `minewasm`) and the producers' own.
- A live query for another app's plugin; the `Mutation` and `Subscription`
  roots (intents are methods); prepared reads of the node (the plugin asks
  the query service in GraphQL text).
- `bid` always moves the whole amount in from the person's balance: psi
  already held there is not used first.
- `me.bonds` looks at the first 64 bonds by maturity that have a token
  (`me.moreBonds` says when psi has made more); the wallet is asked about
  at most 100 tokens at once.
- In no default set of packages: a chain has psi when somebody installs
  `Psi`.
- A scenario for the client-state audit's dynamic checks (D1 to D10). The
  harness asks a plugin through a method that takes a compiled query and
  returns the answer's bytes; this plugin answers by `live` only, as the
  other live-query plugins do, and none of them has a scenario. The static
  checks pass (S1, S3, S4, S5; the largest UI event is 72 bytes).

## Known

- `me.held` goes stale in the terminal host (seen 2026-12-19 on the tree
  of PR 2669): after a change of what is held, the wallet's plugin reads
  the node again and is answered as of before the change, so its live
  `heldBy` says the old amount until the next change. The fault is on the
  wallet's or the host's side of the read, not here; nothing here works
  around it.

## Build, test, install

```sh
# Chain tests of the service, with the real token service (the Tokens
# package is taken from the installed packages, PSIBASE_DATADIR):
cargo psibase test --manifest-path packages/user/Psi/service/Cargo.toml

# The plugin's tests with a played host. From the TOP of the tree: under
# packages/ cargo builds for wasm.
cargo test -r --manifest-path packages/user/Cargo.toml \
    -p psi-client-plugin -p psi-client-api -p psi-core -p psi-cli-view
# (PSIO_WRITE_FIXTURES=1 with `--test schema` writes api/schema.bin and schema.graphql again.)

# The package: the two services and the site (page, plugin, listing),
# installed in place. The cmake build does both steps (`ninja Psi`); by
# hand, the plugin and the terminal view are built first and put where the
# package takes them from:
(cd packages/user && cargo build -r --target wasm32-wasip1 -p psi-client-plugin)
(cd packages/user && cargo build -r --target wasm32-unknown-unknown -p psi-cli-view)
mkdir -p packages/user/Psi/client-plugin/dist/client packages/user/Psi/client-plugin/dist/cli
cp <target>/wasm32-wasip1/release/psi_client_plugin.wasm packages/user/Psi/client-plugin/dist/client/client-plugin.wasm
cp <target>/wasm32-unknown-unknown/release/psi_cli_view.wasm packages/user/Psi/client-plugin/dist/cli/cli.wasm
cargo psibase package --manifest-path packages/user/Psi/Cargo.toml
psibase install --reinstall <target>/wasm32-wasip1/release/packages/Psi.psi
```

The chain tests pack the package too, so they need
`client-plugin/dist` as well. In the cmake build they are `rs-test-Psi`,
and the plugin's and the terminal view's are `Psi-client-tests`.

Once installed, psi itself starts it (`start`, then `setBtc`); nothing runs
before. Where the token's whole supply is issued already (Genesis does so
today), psi can issue none: what it pays then comes out of the reserves or
fails, so the reserves are given psi first (a transfer to `psi`, then
`count`).

**Installing where Genesis made psi.** On a chain that the Genesis package
booted, the account `psi` has one file in `sites`, `/token/terms.txt`: the
issuer's text Genesis stored for the terms page, which says psi has no
contract. `psibase install Psi` refuses while it is there (a site in Files
is not installed over rows of `sites`), so psi removes it first:

```sh
echo '[{"sender":"psi","service":"sites","method":"remove","data":{"path":"/token/terms.txt"}}]' | psibase push -
```

The terms pages do not need it: the query service gives the page psi's own
text from `terms/` (`query-service/src/terms.rs`). Of that text, the four
paragraphs of About PSI are the issuer's own summary; the two before them,
and the bond's text, were written with this package from what the service
does, and the issuer has not read them yet.

A stored table takes a new field only at its end, and only optional
(`LineTable.carried`): the chain refuses any other change of a row.

**A walk in the terminal host.** `clpsi call psi live` takes a query as its
prepared bytes; `client-plugin/examples/pql.rs` makes them and reads an
answer:

```sh
pql request '{ totals { reserves } }'              # hex, for: clpsi call psi live '{"query":"<hex>"}'
pql read    '{ totals { reserves } }' <answer hex>  # JSON
```

`clpsi session psi --yes` keeps one plugin open across calls. A payment the
wallet has no permission for is answered `needs-user` with the request's
id; the person allows it in the wallet (`clpsi call tokens decide`), and the
intent is sent again.
