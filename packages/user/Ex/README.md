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
| `ex-index` (ex+2) | `index-service` | the tape (a ring of the newest 240 trades a market), candles, pool points; each person's own lines (their newest 148) |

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
  and runs the chain tests in psitest. `site.sh` finds the tree from where
  it lies and names no folder of a machine: where the `node` found first is
  not the tree's (`.nvmrc`), `EX_NODE_BIN` in `build/env.sh` names the
  folder of the right one.
- With cmake: the targets `Ex_js` (the page) and `ExClientPlugin` (the two
  modules) are dependencies of the package `Ex` (the block of `Ex` in the
  root `CMakeLists.txt`). These lines were written and never run here.

| Suite | Command | What it runs on |
|---|---|---|
| ex service | `bash tests/run.sh` | psitest: the real `ex`, `r-ex`, `ex-index`, the real token service |
| ex join | `bash tests/run.sh join::` | the same chain, with the client plugin and the terminal view's model linked in (`tests/src/join`); the played wallet's rows are read from the real token service |
| ex plugin | `cargo test --target <host> -p ex-client-plugin -p ex-mock-backends` (in `packages/user`) | the mock, a played host and a played wallet that answer as the real ones do |
| ex cli | `cargo test --target <host> -p ex-cli-view` | the plugin over the mock, key by key |
| ex ui | in `ui`: `yarn tsc -b --noEmit && yarn lint && yarn vitest run` (Node 22; the type check and the tests were also seen to pass on Node 25.9.0; the lint step runs on 22 and 24, and on 25.9.0 it breaks in ESLint's config loader) | the dummy hooks, and the plugin's recorded answers |
| ex model | in `model`: `cargo test --target <host>`, then `ex-vec check`, `faults`, `coverage` | the rules alone; the vectors are its output |

The page with the dummy hooks, in one file: `yarn mock` in `ui`
(`mock-dist/index.html`); its headless walk is `node e2e/ex-mock.mjs`,
which is told two places of the machine and guesses neither:
`EX_PLAYWRIGHT` (the `node_modules` folder that holds `playwright-core`)
and `EX_SERVE` (a script that serves one file over https on loopback).
The mock has an entry of its own (`src/main-mock.tsx`): it is on no
network, has no Home, and is handed nowhere. `?markets=none` is a network
with no market yet, `?show=nowallet` a wallet that has not been shown.

THE WALK ON A NODE (`ui/e2e`; H4 and H5, 2026-12-18). One scratch chain on
psinode-rs, https only, its own certificate authority and data under one
run folder (`/tmp/ex-walk-h5`), which the keeper removes when it stops.
The tools are a built node and its packages, copied (`EX_TOOLS`); the
walks load the Playwright that is cached on the machine (`PLAYWRIGHT`).

| Walk | Command (in `ui/e2e`, Node 22; the walks were not yet run on a newer Node) | What it does |
|---|---|---|
| the chain | `node chain.mjs` (stays up); `node chain-ask.mjs install <Ex.psi> [--reinstall]`, `... stop` | boots the node with its gate on, hands the producer over by passkey (no test flag), installs the package |
| ex walk production | `node production-people.mjs` | two people sign up and in with passkeys (Chromium's own authenticator) and each sends one transaction |
| ex walk press rules chromium, ... webkit | `EX_PLAYWRIGHT=<folder> EX_ENGINES=chromium\|webkit node press-check.mjs` | no chain, no server: the rules of a press the node walk makes (`press.mjs`: in the window, on top, in the app's own frame, not cut off, not off; typed and chosen only after the press was taken), what Home has drawn and where a tab in it comes to rest, each on a small page of the check's own. What the walk decides with no browser (`walk-rules.mjs`) is tested in the page's unit gate |
| ex walk chromium, ex walk webkit | `EX_VEC=<ex-vec> ENGINE=chromium\|webkit node ex-walk.mjs` (the engine is named: no other name, and none, is walked) | two people under Home's dock (1280 light; 390 dark), two tokens of different places (4 and 8): added in the store's list behind the App Store's icon and opened by its icon on Home's home screen, the network's first market made from the page and paid in from the wallet (on a chain that has none), wallet read and deposits, a deposit that is not approved (the wallet's question closed by Home's own ×, then answered Decline: the sheet says each in the page's own words, the text as it came is behind Details, and it asks again with what was typed; `STOP=said` ends the run there), a market of their own (the sheet's two tokens still stand once its fields are typed) and what the page then says is in the wallet (looked at, nothing pressed; `STOP=figure` ends the run there), a limit order and a take, collect, cancel by press and at its time (typed in the device's time, which is not UTC), the pool, an order typed and pressed as soon as the button is on (it is off, saying the page is checking the order, until the form says where the order rests), history (the pool entered and left and the market made are lines, with what was pooled of both tokens), withdraw; the exchange's own address in a tab (signed in: handed to Home at the same place; signed out: the network's sign-in page, which names that place to come back to; another person signed in); sign out, another person in the same browser, and in again. Every figure is compared with the model's (`ex-vec`), to the atom. A run that `STOP` ended is not the whole walk: its last line says so and it exits 3 |
| ex margin node walk chromium, ex margin node walk webkit | `EX_VEC=<ex-vec> ENGINE=chromium\|webkit [EX_WHO=one\|two] node ex-walk-margin.mjs` | margin, as a person: three people under Home's dock (a lender and a borrower at 1280 light, a borrower at 390 dark). It opens margin on the chain if it is closed (as `ex`; "Opening margin on a network", below), makes a market from the page, the lender enters its pool; each borrower moves funds from the wallet to Margin with the Transfer dialog, buys on margin, is refused an order the 1.25x rule does not allow (the button is off before the press and says why), pays back part and all from the wallet, and moves everything out of Margin to the wallet (a No to the wallet's question first: nothing moves). Every figure the page shows is held against the model's for the same actions (`ex-vec owes`), the wallet's questions are counted (one an action), the wallet's own balance is read at the end, and a reload in the middle shows the same view at the same address. Lend orders are not in the service and not walked (the walk's header); nothing here brings the price to a loan's forced-cover price: a forced cover has a walk of its own (next row). A chain on which margin was opened stays so: `ex-walk.mjs` wants a chain where it is closed, so it is run first. `STOP=<place>` ends the run at one of this walk's own places (`walk-rules.mjs`); such a run is not the whole walk: its last line says so and it exits 3 |
| ex cover node walk chromium, ex cover node walk webkit | `EX_VEC=<ex-vec> ENGINE=chromium\|webkit node ex-walk-cover.mjs` | a forced cover, as the people it touches see it: three people under Home's dock (a lender and a borrower at 1280 light, a trader at 390 dark). The lender makes the run's market from the page; the exchange's own account gives THAT market alone an averaging window of one second (`ex.setParams`, said as set-up in a step of its own: with the ten minutes a market is made with, a cover takes most of an hour of selling at the speed limit); the borrower moves 100 argent to Margin and buys the most the form offers; the trader sells at the market, each go what the model says the speed limit lets through, until the model says the next action in the market makes a cover, and then places an order that rests and trades nothing: the cover is made in that action, and the borrower's margin account hands over in it. Held, nothing reloaded: the borrower's head and position (Borrowed, Collateral, Margin level, Liq. price) against the exchange's own answers, asked as the borrower at that moment (`me.margin`, `me.coverLine`; the level, which the exchange has no read of, against the model's); History's one line "Forced cover" (what was sold, what it repaid, the charge, its time, its price) against the model's event of the hand-over; the trade list of all three against `public.trades`, with "Forced cover" on the covers' rows and on no other; the last price and the day's high, low and volume not moved by the cover; the lender's shares and what is lent. The exchange answers `me` to the person alone: the walk asks with a header the borrower's own browser signs its reads with, kept in memory and never written or said. ONE OPEN LINE (`open-lines.mjs`: said as open with its issue, counted apart, failing nothing, and turning the walk red the day it holds): loaded again, History has no line of the cover (issue 3267). Not walked: covers that wait for a hand-over (many borrowers in one action), a loan of the base token, the chart's candles, the terminal's view |
| ex margin moving walk chromium, ex margin moving walk webkit; ex spot moving walk chromium, ex spot moving walk webkit (`EX_FORM=spot`) | `ENGINE=chromium\|webkit [EX_FORM=spot] [EX_LATE=<ms>] [EX_BEFORE=1] node ex-walk-moving.mjs` | the margin form while the market moves: an order of the producer's account is taken away and placed again once a second at one of two prices, so the best asking price moves once a second, and every answer of the client plugin reaches the page 300 ms late (the walk's doing, in the page's window). One person at 1280 light buys at the market on margin five times, each press at the place where the button stood, at a chosen instant after a move the page shows (four inside the 600 ms in which the page has asked and is not answered, one outside). Read at every frame the browser draws and held: the list of what the order does is as it stood, the button stands at one place and is on, every press sends one transaction and the page says "Bought", and the worst price sent is the one the form showed. `EX_BEFORE=1` looks at a page from before that mend with the same walk and says what it saw, holding nothing. `EX_FORM=spot`: the same walk at the spot form, which is built the same way: the person pays 100 argent in from the wallet (Balances, Deposit) and buys at the market from that balance, nothing borrowed; the list read is the spot form's |

ON THE SHARED WALK CHAIN (the keeper of `packages/system/MultiAuth/ui/e2e`,
https on port 8631; 2026-12-20, head 9a13cbc66c) the three walks were run
as they are, through that chain's loader, which changes text in memory
for one run: the four constants of `chain-lib.mjs` (run folder, name,
port, proxy), and the places of the walk's own files and pictures and of
the copy of Home's walk library (`production-people.mjs`), which were kept
in a folder of the walker's. No tracked file differs for it. The names
the walks draw are of the readable kind (about one name in eight of
their shape is stored hashed; what the pages do for such a name is not
walked). NOT DONE: the walks stand on their own copy of the walk library
and of the keeper's scripts, written before head had its own
(`MultiAuth/ui/e2e/walk-lib.mjs`, which UnionVote's node walk uses);
moving onto head's needs two things of it first: a time zone for a
person, and a press on a long page that a person scrolls to.

ON ANOTHER'S CHAIN WITHOUT THE LOADER (since those runs): a walk takes a
chain that is not this keeper's from the environment, all six or none:
`EX_WALK_HOST`, `EX_WALK_PORT`, `EX_WALK_RUN` (the folder of the chain's
`handoff.json`), `EX_WALK_CA` (the folder of its `ca.pem`), `EX_WALK_OUT`
(a folder of the walker's own for what the walk writes) and
`EX_WALK_PROXY_PORT` (0: none; then Chromium only). The top of
`ui/e2e/chain-lib.mjs` says what each is and what is read of the
hand-off. With a keeper of this shape the admin's token is asked of it;
with none, the hand-off's own `token` is given to the command line, or no
token. The producer's account is `prod` in every case (the tokens the
walk makes are named after it). The keeper and its asker refuse to run
with these variables. RUN THIS WAY on the shared walk chain (2026-12-21,
head bb810134d4): `ex-walk.mjs` whole, in Chromium and in Playwright
WebKit (which is not Safari), the proxy taken from `EX_WALK_PROXY_PORT`.
One of the two people had a name of the hashed kind, given from outside
by that chain's loader (the walk draws readable names only): under it
the exchange was added, opened and used as under a readable one.
`production-people.mjs` was NOT run this way: it also needs, in
`EX_WALK_OUT/walk`, the copy of Home's walk library the keeper makes for
its own chain, and a chain with no test flag.

A walk presses what is drawn where it is drawn: it says so where a
control was outside the window or under something else, and never
presses twice for one answer. What is not mended is said in red and the
walk goes on; a red that is not the exchange's to mend is marked OUTSIDE
EX and counted apart, and a run with a red ends "failed" all the same. The
set-up by command line is the two tokens and what is sent of them; no
market is made there. Each run makes three accounts:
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
  balance ("In wallet") is the wallet plugin's live `userBalances` under
  the read grant: a second live query beside `heldBy`, kept in the
  plugin's picture and drawn from there; nothing reads it once and no
  timer asks again (CONTRACT-NOTES 11). `ex` has no action and no event
  for a balance (CONTRACT-NOTES 5).
- A DEPOSIT is `ex.open` and the wallet's transfer, which the wallet adds
  by `request_payment` when the person allowed it there; a WITHDRAWAL is
  the wallet's transfer alone. Neither is `ex`'s to sign for. Where the
  person has not allowed it yet the wallet's page is shown over the
  exchange's, in Home's frame, and the intent waits (CONTRACT-NOTES 8,
  point 3).
- USED IN HOME ONLY. The page calls the shared library's `onlyInHome()`
  before anything else: at the top of a tab at the exchange's own address
  it hands the tab to Home with the exchange open at the same place
  (`https://home.<network>/@ex/...`, the query and what follows `#`
  kept), draws nothing, frames no supervisor and uses no account there.
  The page has no "Sign in" of its own address, no "Open wallet", and
  keeps no draft across a visit to the wallet: those states are gone.
- A NEW MARKET, THE FIRST ONE TOO, is made from the page: the tokens are
  what the exchange holds for the person and what the wallet lists for
  them (`walletTokens`: the wallet's own list, one call, under the read
  grant), what there is of a token is both together, and what the
  exchange balance lacks is paid in from the wallet in the SAME
  transaction as the market (`create_market`: `ex.open` and the wallet's
  transfer for each token that lacks, then `createMarket`). The wallet
  approves one payment a call, so a market that needs both tokens from
  the wallet is two of its pages (CONTRACT-NOTES 10).
- PLACES. An amount is written with its own token's places, to the last;
  a price with as many as leave four digits that say something (a market
  of a token with 4 places priced in one with 8 that is worth 100,000 of
  it has prices near 0.00001); a worked-out figure (a pool's size, what
  shares are worth) the same, within its token's places (`ui/src/lib/num.ts`,
  `ui/src/view.ts` `prices`; `cli-view/src/model.rs` `Px`).
- TIMES on the page are the device's own, written the device's way; a
  time that is typed is the device's time; no zone is named outside
  Details. The terminal view writes UTC digits and names no zone (below).
- HISTORY. A trade the person made as the taker (one line, at its
  average), a payout of their orders' proceeds, and a pool they entered
  or left are the exchange's OWN LINES of the person (`me.history` on
  `r-ex`, kept by `ex-index`: a line an action of the person's own, their
  newest 148, answered to them alone). Their deposits and withdrawals are
  read from the token service's transfers of the pair (on a chain: "Not
  built" below). No line is put together from the legs of a transfer.
- ANOTHER SERVICE THAT ENTERS A POOL "AT THE MARKET'S OWN RATIO" asks `ex`
  first: `inProportion(market, token, amount)` (rule 4b, a read: no row,
  no transfer, no event) answers the least amount of the market's other
  token with which `amount` is not in excess, `ceil(amount * other row /
  token row)` on the pool's rows, pot included. `enterPool` with the two
  then converts nothing (`sold`, `bought`, `fee` 0). What the rule is and
  is not, and what comes back: `model/CONTRACT-NOTES.md`, "Rule 4b". No
  page and no terminal view calls it.
- ANOTHER SERVICE THAT PUTS AN AMOUNT OF ONE TOKEN INTO A POOL WITHOUT
  ASKING FIRST calls `enterInProportion(market, token, amount, atMost)`
  (rule 4c). The action takes rule 4b's figure itself, on the pool's rows
  as they stand, refuses `too much` where it is over `atMost`, and makes
  rule 4's entry of the two amounts from the sender's spot rows. It never
  sells: `sold`, `bought`, `fee` and `levels` are 0, and an entry that
  would trade is refused (`fault: leg`). `paidIn` is what left the
  sender's rows: at most the two amounts, and a little under them in
  general, shares being whole. `returned` is `{0, 0}`: nothing but
  `paidIn` was taken, and the rest never left the sender's row. The rule:
  `model/CONTRACT-NOTES.md`, "Rule 4c". No page, no client plugin and no
  terminal view calls it.
- LIVE. ONE subscription on `r-ex` names every part in use (the list, each
  open market, the person); the views say "Not live" from the answers'
  `followed`.

## Opening margin on a network

Margin is closed on a new network: the page shows Spot alone and the
service refuses every margin action (`margin not open`). Only the account
`ex` opens it, by its own action `setOpen(bits)` with bits 3 (1: margin;
2: the price clock and the trade protections margin stands on, without
which the answer is `missing part`). Whoever holds the authority of `ex`
(on a network: its producers) does two things, in this order. FIRST `ex`
is given fuel, as any account's fuel is bought: `ex` pays for its own
action and holds none when the package is installed, and until it does
`setOpen` is refused with `ex has insufficient resource balance`. THEN
`setOpen` is sent with `ex` as its sender. A part that was opened is
never closed again (`missing part`). Nothing is opened market by market:
a market made after that has margin (`ui/e2e/ex-walk-margin.mjs` does
exactly this on its own chain, and says which of the two it had to do).

## Not built

- OF STAGE 2 (margin and lending): AN ORDER TO LEND. The service refuses
  it (`bad kind`): the pool lends, and whoever holds a market's shares is
  the lender. Nor the gradual pool exit (`setOpen` with its bit: `not
  built`), a stop on a margin position. The page keeps these for its
  mock-up alone, behind switches that are off on a network (`Features`,
  `ui/src/hooks.ts`: `stage2`, `lending`, `margin_stops`). WHAT A LOAN
  HAS WON OR LOST the client plugin says (`Owes.profit`: of what was
  borrowed and has traded, at the pool's price, the interest so far
  counted in, the fee of closing not; `client-plugin/CONTRACT-NOTES.md`
  26), and the terminal view and the page show it (on the page a
  position's "Profit / loss" is a button: resting on it says what the
  figure counts, pressed it opens its guide). BUILT of the stage, and
  closed on a network until `ex` opens it ("Opening margin on a network", above; with the
  bits closed every action answers as before, and a margin action
  `margin not open`): a market's price clock and the
  trade protections that stand on it (the speed limit, the surcharge and
  its pot, the hand-over that knows the fee, the grid by distance from
  the average), behind bit 2 of `open`; and behind bit 1 MARGIN: a
  margin account a market, an order that borrows from the market's pool,
  interest, paying a loan back, and FORCED COVERS: once a market's
  average price has passed a loan's forced-cover price the exchange
  sells collateral of it, a charge in what is sold, and pays the loan
  down with what that brings. A cover is written on the loan's group,
  and the margin account hands over what was sold at its own next action
  in the market or in anybody's that collects it. The page (the margin
  form, the Positions tab and their sheets) and the terminal view say a
  loan where a market's margin is open. `enterInProportion` (rule 4c)
  makes the action's clock step before its figure.
- AFTER A RELOAD HISTORY HAS NO LINE OF A FORCED COVER (issue 3267). The
  exchange keeps no line of one in anybody's history: the line is the
  client plugin's, from the exchange's word to the covered person at the
  hand-over, said once and held in memory. The loan as it stands after
  the cover, and the cover's row among the market's trades, are read
  again as before.
- NO UPGRADE IN PLACE FROM AN `ex` WITHOUT FORCED COVERS: rows of orders,
  positions and steps gained members and there are new tables. A chain
  that ran one is made anew.
- MARGIN TO THE WALLET IS TWO STEPS (2026-12-25): `ex` has no single
  action from a margin account to the person's own balance
  (`withdrawMargin` left the service and the model). The way is `toSpot`
  and then the person's own transfer out of the exchange balance; the
  page and the client plugin send the two in one transaction, as before.
  A removed action is a changed shape: a chain that ran an `ex` that had
  it is made anew. WITH IT LEFT THE HISTORY LINE "to the wallet": a move's
  line says MARGIN or SPOT (the index's numbers 1 and 2, unchanged);
  nothing writes the number 3, it is given to no other destination, and
  every reader (the query service, the played exchange, the terminal,
  the page) takes a line that carries it, or the name WALLET, as one that
  names a place nobody knows. What a person sees of a transfer out to the
  wallet is the two lines it always was: "Moved to spot", then
  "Withdraw".
- THE PERSON'S DEPOSITS AND WITHDRAWALS ON A CHAIN READ EMPTY TODAY (OPEN,
  with the owner; 2026-12-19): `r-ex` asks the token service for the
  pair's transfers
  (`transfersIn(ex, token?, the person, before, limit)`), which it
  answers from the pair's chain. Only the transfers of rows opened with
  `Terms::LINKS` (bit 8) are on a chain; a pair with no chain reads empty
  and nothing is refused. `ex` opens its rows without the bit, so over a
  chain the history has the person's trades, payouts and pool entries and
  exits (the exchange's own lines of them, `me.history`) and no deposit
  and no withdrawal. THAT COVERS A TRANSFER OUT OF MARGIN TO THE WALLET
  TOO: it is a move to the exchange balance and the person's own
  withdrawal in one transaction, and over a chain its history is the one
  line "Moved to spot", with no line of the withdrawal.
  (For a list that could NOT be read, whatever failed it, the page and
  the terminal view say "Not available" with Refresh; the node's words are behind Details: H3,
  2026-12-18.) What linking costs and touches:
  `service/CONTRACT-NOTES.md`, LINKS. The lines themselves are tested on
  the mock's token log.
- THE COUNTERPARTY TERMS BIT on the rows `ex` opens: the token service has
  it now (`Terms::LINKS`); `ex` does not set it
  (`service/CONTRACT-NOTES.md`).
- THE C++ TWIN of the services.
- A RUN IN clpsi, IN REAL SAFARI OR ON A PHONE. The page is walked on a
  scratch node in headless Chromium and Playwright's WebKit (which is not
  Safari), with passkeys, under Home's dock (`ui/e2e`, above; what was
  met: `client-plugin/CONTRACT-NOTES.md` 9 and 10). The terminal view's
  furthest walk is still its model, key by key, on a psitest chain
  (`tests/src/join/walk.rs`), where nothing is signed.
- ONE APPROVAL FOR THE TWO PAYMENTS OF A NEW MARKET: the wallet has none
  (CONTRACT-NOTES 10). The two approvals follow each other at once, and
  Home then offers to block the app ("Block @ex from making requests?"):
  a press of Not now more.
- WHICH TOKENS THE WALLET LISTS (`walletTokens`, the New market sheet) is
  still a call, not a live answer: the wallet has no live list. It is
  read when a view opens it, when the wallet's live answer says a figure
  moved while such a view is open, and when the read grant is given. A
  token that comes into an EMPTY wallet row the plugin never asked about
  is in the list at the next of those (CONTRACT-NOTES 11).
- NOT THE EXCHANGE'S, MET BY ITS WALK: at an app's own address the node
  first sends a tab with no session of that host to its entering page
  (`/common/enter`, which frames the vault) and the network's sign-in page
  ("Continue as ...": one press; in WebKit a passkey as well) before the
  exchange's page is served and hands the tab to Home. After Home's
  sign-out the supervisor still names the account to an app's plugin: the
  exchange under a signed-out Home is drawn for the person who left.
- The terminal view has no typed date for an order's time (five choices),
  no stops and no screen to create a market. ITS TIMES ARE UTC, as digits
  (`HH:MM:SS`, `MM-DD HH:MM`), and it names no zone: the terminal's host
  gives a view the clock and not the device's zone, so the device's own
  time needs an addition to that host, outside this package.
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
