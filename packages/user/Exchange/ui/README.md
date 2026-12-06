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
- **Every figure and every word of what is the exchange's is the plugin's.**
  The page and the terminal view (`../cli-view`) draw the SAME answers of the
  one plugin, so anything both would otherwise work out is worked out there,
  once, and comes display-ready. A ticket is the plugin's `form(draft)`: its
  title, sides, kinds, fields with their labels, units and defaults (a limit
  price 5% from the market, a margin loan at 80% / 120% with one unit of
  collateral), its percent buttons, or why it cannot be filled in at all
  (nobody signed in, a market that takes no credit). `src/draw.js` draws
  that; what is in the fields goes back as typed (`formDraft`), and
  `estimate(draft)` answers the lines shown, the problem in words, what is
  available and the button's label; `place(draft)` sends it. A percent button
  sends `50%` as the amount, the plugin answers the amount and it is written
  in the field. A row of the user's own comes with its words (`shown`: what,
  detail, amount, status) and with what can be done to it now (`actions`,
  each with the draft that does it): the page decides neither a status word
  nor which button a row has. A receipt (`Receipt.text`), a collecting
  (`Settled.text`), the spread, a market's rules, a bar's label and its four
  prices, and the line of news (`Liveness.text`) are texts to show. The page
  parses no amount, no price and no typed number (`market_typed`,
  `token_typed`), formats no figure and computes no default.
  What both views must show for the same state is ONE file,
  `../client-plugin/tests/view-cases.json`, made by the plugin's own tests
  from its own functions; `test/draw.test.mjs` holds the page to it and
  `../cli-view/tests/screen.rs` the terminal.
- **What the page still computes:** the two SVG charts' geometry (and the
  depth chart's curve, from the levels' and the relay's numbers, for plotting
  only), the book's depth bars and change flashes, how long ago the news was
  heard (its one display clock), and which of the user's stops are of the
  open market.
- **Nothing is shown as done from a reply.** A command's reply is a receipt:
  "applied in block N". Rows, balances, the book and the price change by the
  plugin's events.
- **Who is signed in** is the supervisor's frame's answer
  (`clientPlugin().session()`); signing in, switching account, connecting
  another and logging out are visits to the network's sign-in page
  (`signInUrls`), and a ticket's draft is kept across the visit
  (`sessionStorage`, shown only to the account that wrote it).
  The account menu is the page's own, from those same two sources. It is
  NOT shared-ui's host-only account menu (`packages/shared-ui`,
  `hooks/use-switch-account.ts`, `lib/host-session.ts`): that one is a set of
  React hooks and components (react-query, shadcn) for pages built with
  Vite, and this page has no framework and no build; taking it would add a
  bundler and React to a page of 96 KB of plain modules for a menu whose every
  answer the page already takes from the same calls (`session()`,
  `onSession`, `onSessionChanged`, `onState`, `networkName()`,
  `signInUrls`). The one difference in behaviour: where the host cannot say
  who is signed in (WebKit), shared-ui's menu asks the legacy supervisor
  for the list of accounts; this page never does and shows the one account
  the host runs as.
- **The document names its modules.** `index.html` has a `modulepreload`
  for common-lib and for each module under `src/`, so all of them are asked
  for with the stylesheet, in the one wave after the document, and not a
  wave later when `app.js` has been read. They are six requests with the
  stylesheet: as many as a browser makes to one host at a time over
  HTTP/1.1 (a seventh waits for a wave of its own: measured, with eight the
  last two came 155 ms later). So the page's helpers are three modules
  (`draw.js`, `charts.js`, `links.js`); a fourth costs every visitor a
  round trip (`test/links.test.mjs` holds the list to the files and to six).

- **One read before the first price.** The page starts with the plugin's
  `enter(market, page)`: the list of markets and the market to show (the one
  the address or a kept draft names, else the first there is) in one query
  at one block, where it used to ask `markets` and then `open`, one answer
  after the other. Measured with `tools/page-load` (150 ms a request): the
  first price at 1.77 s cold / 1.46 s warm in 11 / 9 waves, from 1.91 /
  1.60 in 12 / 10 (`tools/page-load/results`, 16947f3e3).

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

Before sending a user to deposit a token the exchange does not hold yet,
the page has the exchange take it (`offered` / `offer` of the plugin: the
exchange accepts the token and offers trading balances in it; the wallet's
page refuses otherwise). A cancelled token is refused there in words and the
user is not sent to the wallet.

The page says of the open market, for each token, what its issuer has a say
over, with a link to the token's terms on its issuer's site (the plugin's
words and address: the page gives the plugin its own origin once, `at`). A
ticket of a token whose terms the signed-in user has not accepted is the
plugin's reason and that link, and nothing to fill in. Under the open
market's name one line asks to let the exchange read the user's balances
(`access` / `grant` of the plugin); with it the list leads with the user's
markets. What that gives is used by the plugin on the device: the page
never sees a balance it sends anywhere, and keeps none. The wallet's page (`/deposit`, `/withdraw`:
Tokens2 `ui/src/pages/custody.tsx`) reads those five parts and nothing else,
says from the chain who will hold the funds and on what terms, and moves
nothing until the user presses its own button; what was sent to the user and
still waits to be accepted is not in their balance, and the wallet's page
says so and links to the token's screen to accept it. Afterwards the wallet
offers the way back (`return` with `status=deposited`, `withdrawn` or
`cancelled`). Back from the wallet, its `status` is not shown as a result
and is taken out of the address: the trading balances are read again. The
choice is one function, `moveFunds(kind, token, amount, back)`: when the
browser can ask the user about a transaction of two apps it becomes
`place({kind: "deposit", ...})`.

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

(Head has the first three since 85b1026f0 and dc943f605. They remain here
for a chain whose Supervisor or node is older.)

- **Back-to-back actions are a block apart.** Head's browser host does not
  send a transaction while the node's head is below the block of the
  session's last applied one (a56680876, dc943f605), so an action never
  meets a trial run of a state older than the receipt it follows. What it
  costs, measured by `e2e/page.mjs` (it prints every command's time): a
  command clicked within a quarter of a second of the receipt before it
  takes 0.66 to 1.0 s to its own receipt; one clicked a second later takes
  0.05 to 0.25 s; either way consecutive receipts name consecutive blocks,
  about a block apart (0.8 to 1.2 s from one receipt to the next). The page does nothing about it (no queue, no
  optimistic row): it shows "sending…" until the receipt.
  With a Supervisor BEFORE that (85b1026f0 itself), an action sent right
  after the receipt of the one it depends on can be refused: the host
  answered at application while the node's trial run of the next
  transaction was still of the block before (a cancel 86 ms after its limit
  order's receipt: "no order at this price"; `e2e/page.mjs`'s limit step
  fails there). `clpsi`'s host asks a refusal again, twice, a block apart
  (`rust/clpsi/src/driver.rs`, `push`).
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
event), live updates when another account trades, a deposit of each token
and a withdrawal made THROUGH THE WALLET'S OWN PAGES (the ticket's link, the
wallet's `/deposit` page saying what waits to be accepted, the token's screen
to accept it, the wallet's button, the wallet's way back), and a signed-in
flow without a 401. What a visitor with no session gets is asserted as two
separate facts: the app's own choice on chain (`http.isPublic(exchange)` is
false: the exchange does not make itself public), and the node's identity
gate, whose 401 is asserted only where the node has the gate on. Each
command's time from the click to its receipt is printed at the end.

## The account view, account names, the liveness line

- `/account[?token=<id>]` is "your account at this app": the route the wallet
  links to from an account it shows that the exchange holds. It lists the
  trading balances (with what is reserved in the open market, Deposit /
  Withdraw, and "this account in your wallet":
  `https://tokens2.<root>/token/<id>/exchange/16`) and, below, the history
  (the plugin's `history`; "Load older"; a new row by `history_added`, with
  no read). The build puts the page at `/account/index.html` too (its files
  named from the root), which the site serves for `/account`; no other path
  that is not a file answers.
- An account's name is drawn by ONE function, `account(name)` in
  `src/links.js`: `@name`, whole, class `account`; an app's is a link to its
  site (`https://<account>.<root>`), a person's is not a link. It is never
  applied to text somebody else wrote (`foreignText`). A unit test holds the
  page's templates to it.
- The footer's liveness line is the plugin's `liveness()` (asked when
  `head_changed` arrives) and an age that counts up by the page's ONE
  repeating timer, a display clock: it asks nothing of anybody.
