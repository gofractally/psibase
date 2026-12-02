# The exchange's web page

A VIEW of the exchange's client plugin (`../client-plugin`, served as
`/client-plugin.wasm`), through `clientPlugin()` of `/common/common-lib.js`.
Plain JavaScript modules, no dependencies, no build step but a copy
(`node build.mjs` -> `dist/`, which the package serves).

- **Host-only.** `index.html` says `<meta name="psibase-plugins"
  content="host-only" />`. The page makes no request of its own: no `fetch`,
  no GraphQL, no REST, no legacy supervisor, no legacy plugin. In a browser
  it has ONE frame, the supervisor's `/host.html`.
- **Nothing polls.** No timer asks for anything. What is shown changes when
  the plugin says so: `market_changed`, `book_changed`, `executed`,
  `positions_changed`, `funds_changed`. (Two user acts read again: the
  refresh buttons, and coming back to the tab, which asks who is signed in
  and the trading balances, since a transfer made elsewhere is told to
  nobody.)
- **Every figure of a transaction is the plugin's.** A ticket is a `Draft` of
  what was typed; `estimate(draft)` answers the lines shown, the problem in
  words, what is available and the button's label; `place(draft)` sends it. A
  percent button sends `50%` as the amount and the plugin answers the amount.
  The page parses no amount and no price.
- **Nothing is shown as done from a reply.** A command's reply is a receipt:
  "applied in block N". Rows, balances, the book and the price change by the
  plugin's events.
- **Who is signed in** is the supervisor's frame's answer
  (`clientPlugin().session()`); signing in, switching account, connecting
  another and logging out are visits to the network's sign-in page
  (`signInUrls`), and a ticket's draft is kept across the visit
  (`sessionStorage`, shown only to the account that wrote it).
- **For a signed-in user.** The exchange's host is not public: the node sends
  a signed-out visitor to the sign-in page before the page loads (where the
  node's identity gate is on). Where the page does load with nobody signed
  in, it shows what the node answers a guest (on the test chain, with the
  gate off: the market, its book and chart) with "Sign in" in the top bar and
  the ticket and nothing of any account; where the node refuses a guest's
  read, the page goes to the sign-in page once, and if it comes back signed
  out it says "Sign in to use the exchange" with a Sign in button.

| File | What |
|---|---|
| `src/app.js` | the page: reads, events, tickets, dialogs, the two charts' drawing |
| `src/wallet-link.js` | THE ONE PLACE that decides how funds move between wallet and exchange (below) |
| `src/amounts.js` | writing integers the plugin gave as decimals (axes, tooltips, a ticket's defaults) |
| `src/candle-history.js`, `src/market-chart.js` | the charts' window and bars: geometry |
| `src/page-view.js` | the deep link `?market=<number>` |

## What the page computes

The SVG charts (price candles with volume, and the depth curve from the
levels' `price_ticks` and `size` and the relay's `x`, `y`, `k`), the book's
depth bars and change flashes, and the DEFAULTS a ticket opens with: a limit
or stop price 5% from the relay's (`price_ticks` times the plugin's text of
one step), a margin price at 80% / 120% and the collateral of one unit. A
default is text in a field; the plugin reads it like anything typed.

## Deposits and withdrawals

They are the WALLET's transfers. In a browser a transaction that crosses
apps cannot be approved yet, and the wallet's plugin is not loaded for
another app's page, so the page LINKS to the wallet's own page with the
token and amount, and says so:

    https://tokens2.<root>/deposit?custodian=exchange&kind=16&token=<id>&amount=<decimal>&return=<this page, at the open market>
    https://tokens2.<root>/withdraw?...

Before sending a user to deposit a token the exchange has not offered, the
page has the exchange make its offer (`offered` / `offer` of the plugin: the
wallet's page refuses otherwise). Back from the wallet, its `status` is not
shown as a result: the trading balances are read again. **The wallet's web
page does not have these two routes yet** (a candidate of the wallet's
session): until it lands, the link leads to a wallet page that does not know
them, and the page says that the terminal client deposits and withdraws
(`clpsi`, Funds, `d` / `w`). The choice is one function,
`moveFunds(kind, token, amount, back)`: when the browser can ask the user
about a transaction of two apps it becomes `place({kind: "deposit", ...})`.

What the page lost with this, meanwhile: "deposit and place" in one step, and
the percent-of-wallet buttons of the Deposit ticket (Withdraw keeps its
percent buttons: of the trading balance, resolved by the plugin). The wallet
BALANCE is the wallet's to tell: the page asks the plugin's
`wallet_balance(token)` in one function and shows a link "in your wallet"
where it cannot answer (in a browser today it cannot).

What the exchange pays (proceeds, refunds, claims) is in the trading balance:
held for the user by the exchange, to trade with or withdraw. Nothing lands
in the wallet's balance by itself.

## What is not the exchange's to show

- **Transaction history** (the account dialog): transfers between wallet and
  exchange are the wallet's record; the tab links to the wallet's history and
  lists what this browser sent to the exchange, each with the block it was
  applied in.
- **Permissions**: the exchange holds no standing permission over the wallet
  (the legacy plugin's "trust" is gone with it); the tab says so and links to
  the wallet's settings.
- **Assets** lists the tokens of the markets the page has read and those
  looked up by number: there is no enumeration of an account's tokens.
  "Reserved" is the plugin's `reserved(market)` for the open market.
- **Collect proceeds** is explicit (`settle_all`, 16 rows a step, Continue
  while there are more): nothing is claimed before another action by itself.

## Gaps of the browser host today, as they show on this page

(Head since 85b1026f0 has the first two: a receipt names its block when the
node does, `Psibase-In-Block`, and a read after an event is of that block or
later. They remain here for a chain whose Supervisor or node is older.)

- **An action sent right after the receipt of the one it depends on can be
  refused.** Since the browser host answers when a transaction is applied
  (not when it is final), a row can be on screen, by its event, while the
  node's trial run of the next transaction is still of the block before:
  cancelling a limit order within about a second of placing it is refused
  with the service's "no order at this price" (measured: a cancel 86 ms
  after the receipt). The same click a second later succeeds. `clpsi`'s
  host asks a refusal again, twice, a block apart, before it believes it
  (`rust/clpsi/src/driver.rs`, `push`); the browser host does not yet.
  The page does not hide this: it shows the refusal. `e2e/page.mjs`'s
  limit step fails on it.
- **No block in a receipt or a read**, with a Supervisor before 85b1026f0
  or a node that does not name the block: a receipt then reads "applied
  (the host did not say in which block)" and the status line "read at block
  0". The page never invents a block. (`clpsi` says both.)
- **No `read_at`**, with a Supervisor before 85b1026f0: the plugin falls
  back to a plain query (`read_at` -> `read` -> `query`). A list read from
  the node on an event (the tape, the bars, a user's lists of more than what
  the plugin holds) can then be of the block before, and catches up at
  the next event. The price, the book and the trading balances are folded
  from the events themselves and do not trail. With block 0 everywhere the
  plugin also does not keep the user's five lists from events: each
  `positions_changed` is a read.
- **A plugin no page has opened is not loaded** when another plugin
  addresses it: `wallet_balance` and the one-transaction deposit cannot work
  from this page in a browser. Hence the wallet link.
- **WebKit**: `session()` is always `unavailable` there; the page then shows
  who the host runs as and one account in the account list (it never asks
  the legacy supervisor).

## Test

    node --test test/*.test.mjs                      # the drawing helpers and the wallet link's shape
    node ../e2e/page.mjs <port> <psibase tool> <chain dir> <market>   # Chromium against a node: see its header

`../e2e/page.mjs` asserts the fast path (one frame `/host.html`, no legacy
bundle or plugin, no request of the page to its own service but its files,
no repeating timer), sign-in through the sign-in page with a virtual passkey,
each ticket family (the estimate shown, placed, the row appearing by its
event), live updates when another account trades, the wallet links' exact
shape, and a signed-in flow without a 401.
