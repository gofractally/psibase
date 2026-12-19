# Ex: the exchange

One pool and one pooled limit book a market; custody in the token service's
rows. Stage 1: spot, the pool and its shares. The rules are
`mocks/trade/build` (actions.md, service.schema, plugin.schema, live.md,
tokens-contract.md); what was read where they are short is in
`client-plugin/CONTRACT-NOTES.md`.

## What is in the package

`Ex.psi` (`Cargo.toml`, package `Ex`; needs Accounts, HttpServer, Ipfs,
Tokens, Transact). The token service is step 3's (the merged
`claude/tokens-wallet-live`): its range read of transfers, its wallet's
live queries.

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
| ex join | `bash tests/run.sh join::` | the same chain, with the client plugin and the terminal view's model linked in (`tests/src/join`); the played wallet's rows are read from the real token service |
| ex plugin | `cargo test --target <host> -p ex-client-plugin -p ex-mock-backends` (in `packages/user`) | the mock, a played host and a played wallet that answer as the real ones do |
| ex cli | `cargo test --target <host> -p ex-cli-view` | the plugin over the mock, key by key |
| ex ui | in `ui`: `yarn tsc -b --noEmit && yarn lint && yarn vitest run` (Node 22) | the dummy hooks, and the plugin's recorded answers |
| ex model | in `model`: `cargo test --target <host>`, then `ex-vec check`, `faults`, `coverage` | the rules alone; the vectors are its output |

The page with the dummy hooks, in one file: `yarn mock` in `ui`
(`mock-dist/index.html`); its headless walk is `node e2e/ex-mock.mjs`.

THE WALK ON A NODE (`ui/e2e`; H3, 2026-12-18). One scratch chain on
psinode-rs, https only, its own certificate authority and data under one
run folder (`/tmp/ex-walk-h3`), which the keeper removes when it stops.
The tools are a built node and its packages, copied (`EX_TOOLS`); the
walks load the Playwright that is cached on the machine (`PLAYWRIGHT`).

| Walk | Command (in `ui/e2e`, Node 22) | What it does |
|---|---|---|
| the chain | `node chain.mjs` (stays up); `node chain-ask.mjs install <Ex.psi> [--reinstall]`, `... stop` | boots the node with its gate on, hands the producer over by passkey (no test flag), installs the package |
| ex walk production | `node production-people.mjs` | two people sign up and in with passkeys (Chromium's own authenticator) and each sends one transaction |
| ex walk chromium, ex walk webkit | `EX_VEC=<ex-vec> [ENGINE=webkit] node ex-walk.mjs` | two people (1280 light under Home's dock; 390 dark at the app's own address): add from Home's store, wallet read and deposits both ways, a market, a limit order and a take, collect, cancel by press and at its time, the pool, history, withdraw, sign out, another person in the same browser, and in again. Every figure is compared with the model's (`ex-vec`), to the atom |

A walk presses what is drawn where it is drawn: it says so where a
control was outside the window or under something else, and never
presses twice for one answer. What is another package's, or is not
mended, is said in red and the walk goes on: after the sign-out steps a
run ends "failed" for those lines with every step taken. In Playwright's
WebKit the wallet at its own address does not know what was asked at the
exchange's (CONTRACT-NOTES 9): the second person deposits under Home's
dock there and goes on under it. The walk's last step loads the exchange
alone in the browser and places an order. Each run makes three accounts:
a chain walked some thirty times in a day has given out the 100
invitations its sign-up service gives in a day, and its operator raises
that in the sign-up service's settings (`max_per_day`; the keeper asks
as the admin: `chain-lib.mjs`, `keeper`, `cmd: "node"`).

The join holds the mock to the real services: every query text the plugin
sends, the one subscription's text and every event's bytes are equal on
both along a seeded stream, with no exception listed (`EXPECTED` in
`tests/src/join/wire.rs` is empty: `me.transfers` is refused by both in
the token service's words).

## How the parts meet

- BALANCES. The exchange balance is the wallet plugin's live `heldBy`
  (the row the token service holds: trustee `ex`, the person, kind 16).
  In orders and to collect are the person's orders on `r-ex`. The wallet
  balance is the wallet's `sources_of_user` under the read grant. `ex` has
  no action and no event for a balance (CONTRACT-NOTES 5).
- A DEPOSIT is `ex.open` and the wallet's transfer, which the wallet adds
  by `request_payment` when the person allowed it there; a WITHDRAWAL is
  the wallet's transfer alone. Neither is `ex`'s to sign for. Where the
  person has not allowed it yet: in Home's frame the wallet's page is
  shown over the exchange's and the intent waits; at the exchange's own
  address the page shows the wallet's sentence and one button to it
  (CONTRACT-NOTES 8, point 3).
- HISTORY. One line a trade: every transfer of a trade names the trade
  (`t`, its `seq`), and the person's transfers of one `(market, t)` are one
  line at its average. Any other transfer is a line alone.
- LIVE. ONE subscription on `r-ex` names every part in use (the list, each
  open market, the person); the views say "Not live" from the answers'
  `followed`.

## Not built

- STAGE 2: margin and lending. The service refuses them (`margin not
  open`, `bad kind`); the page keeps them, and stops, behind its `stage2`
  switch, which is off.
- THE PERSON'S HISTORY ON A CHAIN FAILS TODAY, and not in this package:
  `r-ex` asks the token service for the pair's transfers
  (`transfersIn(ex, token?, the person, before, limit)`) and step 3's
  token service refuses every read that names a counterparty ("ex has not
  turned on its counterparty index"; nothing turns one on). The page and
  the terminal view say "Not available" with Refresh for a list that
  could not be read, whatever failed it, and "No history" only for one
  that was read and is empty; the node's words are behind Details (H3,
  2026-12-18). What `ex` owes when Tokens can link a pair:
  `service/CONTRACT-NOTES.md`, LINKS. The lines themselves are tested on
  the mock's token log.
- A COUNTERPARTY TERMS BIT on the rows `ex` opens: step 3 has none
  (`service/CONTRACT-NOTES.md`).
- THE C++ TWIN of the services.
- A RUN IN clpsi, IN REAL SAFARI OR ON A PHONE. The page was walked on a
  scratch node in headless Chromium and Playwright's WebKit, with
  passkeys, under Home's dock and at its own address (`ui/e2e`, above;
  what was met: `client-plugin/CONTRACT-NOTES.md` 9). In WebKit only the
  first steps were at its own address: no deposit can be made from there.
  The terminal view's furthest walk is still its model, key by key, on a
  psitest chain (`tests/src/join/walk.rs`), where nothing is signed.
- AT ITS OWN ADDRESS WITH NO PAGE OF HOME'S OPEN, Available does not
  follow the person's own action until the page is loaded again; and in
  Playwright's WebKit neither the wallet's figures nor a deposit can be
  had there (both in CONTRACT-NOTES 9; neither is mended).
- A FIRST MARKET FROM THE PAGE on a network that has none: a token no
  market lists cannot be deposited from the page (CONTRACT-NOTES 9).
- The terminal view has no typed date for an order's time (five choices),
  no stops and no screen to create a market.
- The device-shared bucket: an order's time and a stop are known on the
  device that made them.

## Open

- NO TIMER ASKS AGAIN. A subscription that ended is asked for again only
  by the person's press, action or navigation; the view says "Not live".
  This departs from live.md 2.2 (CONTRACT-NOTES 2).
- THE ONE SUBSCRIPTION IS OPENED ANEW WHEN A PART COMES INTO USE, and each
  opening reads every part again. A part let go of opens nothing
  (CONTRACT-NOTES 2).
- AN ORDER'S TIME. The hosts' longest sleep is a minute and there is no
  wake-up at a time: the plugin waits a minute at a time, reading nothing.
  The browser's host signs nothing a plugin starts by itself, so there the
  cancel leaves in the page's own call and a stop's take needs a press;
  clpsi signs it under the permission (CONTRACT-NOTES 3).
- STRESS F3 (`stress/FINDINGS.md`): at a pool that stands at its base
  floor, one's own far level prints a last price far from the pool's for a
  few atoms. Open; the rules were not changed.
