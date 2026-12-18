# Ex: the exchange

One pool and one pooled limit book a market; custody in the token service's
rows. Stage 1: spot, the pool and its shares. The rules are
`mocks/trade/build` (actions.md, service.schema, plugin.schema, live.md,
tokens-contract.md); what was read where they are short is in
`client-plugin/CONTRACT-NOTES.md`.

## What is in the package

`Ex.psi` (`Cargo.toml`, package `Ex`; needs Accounts, HttpServer, Ipfs,
Tokens, Transact):

| Account | Crate | What |
|---|---|---|
| `ex` | `service` | the actions and the events (rules: `model`, the same code) |
| `r-ex` (ex+1) | `query-service` | the queries of `ex`, and the app's site served from Files |
| `ex-index` (ex+2) | `index-service` | the tape (a ring of the newest 194 trades a market), candles, pool points |

The site is the folder `site` of the `ex` account's files (`site-store =
"files"`):

| Path | From | What |
|---|---|---|
| `/` | `ui/dist` | the page (React) |
| `/client/client-plugin.wasm` | `client-plugin` (wasm32-wasip1) | the client plugin: the picture, the live queries, the intents |
| `/cli/cli.wasm` | `cli-view` (wasm32-unknown-unknown) | the terminal view (clpsi) |
| `_csp` | `site-settings` | the page's content policy |

Not in the package: `mock-backends` (the mock of `ex`, its queries and
Tokens that the plugin's and the views' tests run on), `stress`, `vectors`.

## Build and run

The three site parts are built BEFORE the package is packed; a folder that
is not there stops the packing.

- With the tools of `build/env.sh` only (no cmake build): `bash site.sh`
  builds the site, `bash tests/run.sh [filter]` calls it, packs `Ex.psi`
  and runs the chain tests in psitest.
- With cmake: the targets `Ex_js` (the page) and `ExClientPlugin` (the two
  modules) are dependencies of the package `Ex` (the block of `Ex` in the
  root `CMakeLists.txt`). These lines were written and never run here.

| Suite | Command | What it runs on |
|---|---|---|
| ex service | `bash tests/run.sh` | psitest: the real `ex`, `r-ex`, `ex-index`, the real token service |
| ex join | `bash tests/run.sh join::` | the same chain, with the client plugin and the terminal view's model linked in (`tests/src/join`) |
| ex plugin | `cargo test --target <host> -p ex-client-plugin -p ex-mock-backends` (in `packages/user`) | the mock, a played host |
| ex cli | `cargo test --target <host> -p ex-cli-view` | the plugin over the mock, key by key |
| ex ui | in `ui`: `yarn tsc -b --noEmit && yarn lint && yarn vitest run` (Node 22) | the dummy hooks, and the plugin's recorded answers |

The page with the dummy hooks, in one file: `yarn mock` in `ui`
(`mock-dist/index.html`); its headless walk is `node e2e/ex-mock.mjs`.

The page's STAGE 2 views (`mocks/trade/build2`) are drawn from PART 3 of
`ui/src/hooks.ts` (the shapes of `plugin-2.schema`), each only where its
part is open in the market shown (`market_margin(id).open`); a closed part
draws nothing. The live adapter (`hooks-live.ts`) answers every part closed
until the plugin has stage 2. The dummy builds the parts in the landing
order, and one it has not built cannot be opened (`BUILT` in
`hooks-dummy.ts`: margin, the exit queue, borrowing and lending). The mock
page takes `?open=margin,exit_queue,borrow,lend` (every market) and
`?open.<market id>=...` (one market), and `exMock.set_open(market, parts)`
while it runs; with `?clock=still` time passes only when a walk says so
(`exMock.elapse(seconds)`: a busy market, a clock step every ten minutes).
Where borrowing is open `?show=position` and `?show=risk` give the sample
person a position in BTC/USD (inside its limit; at risk), and
`exMock.others_borrow(market, token, amount)` moves what the pool has lent.
The dummy's borrowing is the rules in outline (the pool's own price as the
reference price, one clock for every market, simple interest, the person's
own position covered at a clock step): figures a view can be built on, not
the service's arithmetic to the atom. So is its lending: where lending is
open the sample person's two BTC/USD buys are lend orders (one earning, one
beyond the earning threshold); an order is free to leave when it does not
earn or its notice is over (the service's test is the weakest position's
line with the order taken out); a notice does not thin what the order
backs; lenders are paid by size at clock steps; and the nearest 32 lend
levels count toward the threshold. `exMock.advance(seconds)` moves the
clock alone and `exMock.tick()` is the page's wake-up, for a notice's end.
In `lend_preview`, `move_lending_order` and a plan to move the amount is in
the base token, as in `place_limit` (the schema does not say); the Edit
sheet shows the token the order offers and converts at the new price.

The join holds the mock to the real services: every query text the plugin
sends and every event's bytes are equal on both along a seeded stream. The
one place they part is listed in `tests/src/join/wire.rs` (`EXPECTED`):
`me.transfers`, below.

## Not built

- STAGE 2: margin and lending. The service refuses them (`margin not
  open`, `bad kind`); the page draws a part's views only where the market
  says the part is open, which nothing but the dummy hooks says yet; stops
  stay behind its `stage2` switch, which is off.
- THE PERSON'S HISTORY ON A CHAIN (`me.transfers`). It waits for Tokens'
  range read (step 3): `transfersIn(party, token_id?, counterparty?,
  before, limit)`, without `kind` and `tag_prefix`; `counterparty:
  Some(..)` is refused today and `setCounterpartyIndex` is not built. Until
  then `r-ex` answers "not built" and the plugin's `history` fails in those
  words. The history (one line an action, at its average) is tested on the
  mock's token log only.
- THE `heldBy` SEAM. Balances come from `ex`'s own `balanceChanged` and
  `ex.report` today. The wallet's live `heldBy` is draft PR 2658; what is
  deleted and added at the switch is CONTRACT-NOTES 5.
- THE C++ TWIN of the services.
- A BROWSER WALK, and any run on a node, in clpsi or with a key. The
  furthest walk is the terminal view's model, key by key, on a psitest
  chain (`tests/src/join/walk.rs`), where nothing is signed.
- The terminal view has no typed date for an order's time (five choices),
  no stops and no screen to create a market.
- The device-shared bucket: an order's time and a stop are known on the
  device that made them.

## Open

- ONE SUBSCRIPTION A SERVICE. Both real hosts keep one subscription per
  service and end the older one; the plugin opens up to three on `r-ex`.
  Not met: on a node only the newest part would stay live. First thing
  before a walk on a node (CONTRACT-NOTES 2 and 8).
- NO TIMER ASKS AGAIN. A subscription that ended is asked for again only
  by the person's press, action or navigation; the view says "Not live".
  This departs from live.md 2.2 (CONTRACT-NOTES 2).
- AN ORDER'S TIME. The hosts' longest sleep is a minute and there is no
  wake-up at a time: the plugin waits a minute at a time, reading nothing.
  The browser's host signs nothing a plugin starts by itself, so there the
  cancel leaves in the page's own call and a stop's take needs a press;
  clpsi signs it under the permission (CONTRACT-NOTES 3).
- HISTORY, a market with no fee: two takes equal in every figure in one
  second, the first wholly from levels and the second wholly from the
  pool, read as one line (CONTRACT-NOTES 4).
- STRESS F3 (`stress/FINDINGS.md`): at a pool that stands at its base
  floor, one's own far level prints a last price far from the pool's for a
  few atoms. Open; the rules were not changed.
