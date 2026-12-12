# F2: what the returned features need from a service (Amendment 13, F2)

Written by the page builder for the standard's author to rule. For each returned feature: whether
today's queries and events carry it, and where they do not, the SMALLEST addition, as a proposal.
No build adds any of this on its own. "Today" is the standard through Amendment 13 (F1 counted in).
I have read no service source: where a proposal says which service would keep a thing, it is from
the standard's own words about who keeps what (the action service the state, the index service
`trades` / `history` / `candles`, the query service the answers).

Nothing below changes an event, except where it says so (none does).

## Summary: the proposals

| # | addition | kind | who answers / keeps | needed by |
|---|---|---|---|---|
| S1 | `me(user) { orders(market: 0, ...) }` = the account's orders of EVERY market (the entry already has `market`) | query, a reading of an existing argument | query service, from the account's order rows | C (one balance over all markets), I (Reserved), J (positions) |
| S2 | history entry gains `block: u32`, `m: u16`, `x: i8` (the order's price for place, cancel, claim and a take that rested; 0, 0 otherwise) | fields | index service, in the row it already writes (`block` it is given with the request; `m`, `x` only if the request carries them: see I) | I (history table: block, price) |
| S3 | `Trade` gains `block: u32` | field | index service, in the row it already writes | G7's key in part, trades list |
| S4 | `me(user) { history(market: 0, ...) }` stays "deposits and withdrawals"; new `me(user) { activity(first, after) }`: the same entries over all markets, newest first | query | index service (one more key order of the rows it has), query service | I (all-markets filter) |
| S5 | `Market` gains `bestBid: Price` and `bestAsk: Price` (optional; null where the side is empty) | fields, worked out when asked | query service: the first level of each side with an open generation and `R > 0`, the rule `levels` already has | H (spread in the markets table), D |
| S6 | a PUBLIC read of a token's name, symbol and precision (no session) | platform / Tokens, not `trade` | the Tokens app (its host is not public today); the fallback inside `trade` is S6b | D, H, the visitor's view |
| S7 | the block an answer was read at | NOTHING to add: the platform gives it | host (`read` stamps number and id; the socket's QueryResult has `block`) | G |
| S8 | (alternative to the page's own collecting, NOT ordered) one bounded action `collect(market: u32)` | action | action service | C |

Not asked: 24 h figures, a market "mode", stop orders, margin, vaults.

## By feature

### A. The book as one ladder
CARRIED. `levels` (both sides), `market` (the pool) and the events `levelChanged`, `poolChanged`
give every row, the mid price (between best bid and best ask as held, with the pool's price), the
spread, the cumulative totals and the flash on a change. The totals are of the levels HELD (the
first 50 of a side, more on request): the ladder says so on its last row when a side has more.
No addition.

### B. The ticket
CARRIED. The percentage shortcuts and "Available" are from `balances` and the orders' claimable
(see C). The estimate (pay, get, average price, fee, how much from the pool and from orders) is
worked out from the pool's reserves and the held levels; it is an ESTIMATE and says "about": the
fee's rate and rounding are the service's, and the page uses A8's figures as the standard states
them. No addition. (If the author wants the ticket to state the exact result after a take, the
`activity` of kind take already carries base, quote, fee: P17.)

### C. One balance, collecting by itself, order status
PARTLY. Claimable is derived per order from `levelChanged` (exact), but `orders` is asked PER
MARKET: the page holds the open market's orders only. The one balance of a token must count the
claimable of the account's orders in every market that pays that token.
- **S1 (proposed)**: `orders(market: 0)` lists the account's orders of every market, oldest first,
  paged as V1. Market ids start at 1, so 0 is free; the entry already carries `market`. Query
  service only; no state, no event. Without it the page would ask `orders` once per market that
  exists (unbounded with the number of markets), which I will not build.
- Until S1 is ruled: the one balance counts the claimable of the OPEN market's orders and the
  detail line says "from filled orders in this market".
- Status: `open` / `partly filled` / `filled` come from `remaining`, `claimable`, `taken` and
  `open` (G3). `cancelled` is known only for orders this page saw go (`orderChanged` open false
  after the account's `cancel`) and from `history` (kind 6 names the order): a cancelled order is
  not in `orders` any more, which is right; no addition.
- **S8 (alternative, not ordered)**: see the end.

### D. The market strip
- Order spread: CARRIED for the open market (held levels).
- Mode badge: the data has no mode. Nothing is shown. Not asked.
- Token names, the issuer's name of the token, coin marks (icon), the issuer's say and terms: the
  wallet's plugin answers `token(id)` (`label`, `issuer_name`, `issuer`, `icon_hash`, `precision`)
  for a SIGNED-IN user. It asks the Tokens app's own host, which is not public: for a visitor on a
  network with the sign-in gate the read is refused ("sign-in required"). That is **S6**.
- **S6 (platform, proposed to the Tokens app's owner, not to the two builds)**: a public read of
  `token(id) { id precision symbol name issuerName issuer iconHash }` that needs no session (the
  Tokens host public for that one query, or a public path). These are public facts of a token.
- **S6b (fallback inside `trade`, only if S6 is refused)**: `public { token(id: u32) { id precision
  symbol issuerName } }`, answered by `trade`'s query service by reading the token service's row
  when asked (nothing kept, no event). It makes `trade` depend on the token service's tables, which
  is why S6 is better.
- The issuer's "say" and "terms" links: I found no read of them in the wallet plugin's interface
  that another app's plugin may call. Shown only where `TokenInfo` gives them (it does not today):
  nothing is shown. A note for the Tokens app, not for `trade`.

### E. Charts
CARRIED with F1 (5 and 15 second candles). Wheel zoom, the typed depth range and the price heading
are the page's own. A build that answers `bad interval` for 5 or 15 has the two hidden.

### F. Toasts, drafts
CARRIED (a command's answer is the block it was applied in). The page's own.

### G. The footer: liveness, "read at block N"
- **S7: nothing to add.** The block of an answer: the socket's QueryResult carries it (V5) and the
  host's `read` stamps number and id; the plugin already hands every answer's block to the page.
- The AGE of what is shown needs the block's TIME. The node says it once a block (the block notice
  on the event socket); the host drops it today. That is the platform question of P18, answered in
  SPEC-PROBLEMS.md; until the host passes it, the age is counted from when the last block notice
  ARRIVED on this device (a duration, so the device's clock being wrong does not matter).

### H. The Markets view
- Every market with price and reserves: CARRIED (`markets`, kept current by `poolChanged` and
  `marketCreated`). Price here is the pool's (`poolQuote / poolBase`).
- Spread per market: NOT CARRIED. The page holds the levels of the open market only.
  **S5 (proposed)**: `Market` gains `bestBid` and `bestAsk` (`Price { m, x }`, null for an empty
  side), worked out by the query service when asked, by `levels`' own rule. KEPT CURRENT BY EVENTS
  ONLY IN PART, and the author should rule which of these he wants: every market's `levelChanged`
  already reaches the page (P9), so a NEW better level updates a market's best exactly; when the
  best level itself goes (`open` false or `R = 0`) the next one is not known to the page. Then
  either (i) the table shows "—" for that market's spread until the view is opened again (no
  request on an event: what I will build), or (ii) the page asks `market(id)` once for that row.
- Open by id: CARRIED (`market(id)`). Create market: CARRIED (`create`).
- Markets named by their tokens: S6.

### I. The account view
- Balances: CARRIED. Wallet links: the page's own.
- **Reserved** (what rests in orders, per token): with **S1** the page sums `remaining` of the
  account's orders by the token each offers; exact while every order is held (the plugin holds up
  to 5,000; past that the column says "at least"). No new field. (A `reserved` field on `Balance`
  would make the query service walk the account's orders for every balance read; not proposed.)
- History as a table: time (D1), market, kind, amounts are CARRIED. Paid and received are CARRIED
  for every kind by reading the entry (`token`/`amount` for deposit, withdraw, place, cancel, claim;
  `base`/`quote`/`fee` for take, join, leave, create) once the author confirms ONE reading:
  **which token `fee` is in for a buy and for a sell** (I read A8 as: the fee is in quote, added to
  what a buyer pays and taken from what a seller gets; `traded.quote` is without it). Say if wrong.
- NOT CARRIED: the entry's **block**, and the **price** of an entry that concerns an order (place,
  cancel, claim, a take that rested): the entry names the order's id only, and the order may be
  gone. **S2 (proposed)**: `block: u32` (the index service is given the block with the request, as
  it is the time), and `m: u16, x: i8` of the order. Whether the index service can write `m`, `x`
  without the `activity` record carrying them I cannot know from here: if it cannot, then `block`
  alone, and the price column shows a price only for takes (`quote / base`, the average) and for
  orders still held. An event would have to change for `m`, `x` only in that case; I do not ask it.
- All-markets filter: NOT CARRIED (`history` is per market). **S4 (proposed)**: `me(user) {
  activity(first, after) }`, the account's entries of every market, newest first.

### J. The account dialog
- Find an asset by token id: the wallet plugin's `token(id)` (signed in): CARRIED.
- Positions across all markets: pool shares CARRIED (`poolShares` is over all markets); orders: S1.
- "Sent from this device": the page's own record (kept on the device by the plugin); no service.
- Permissions (the wallet's standing permission for this app): the wallet plugin's `permissions`
  is for the wallet's own view only. Shown: a link to the wallet's permissions page. A read "what
  did the user allow THIS app" for the calling app is a request to the Tokens app, not to `trade`.

## S8, the alternative to the page collecting by itself (not ordered)

`collect(market: u32)`: pays every claimable amount of the caller's own orders in that market into
its balance, walking the account's order index, at most N orders (N stated), and is NOT refused
when there is nothing to pay. From the page's side only:
- the plugin sends ONE action in front of a place / take / withdraw / join instead of up to
  sixteen `claim`s: about 12 bytes of arguments once, against sixteen actions of about 16 bytes of
  arguments each plus each action's envelope (sender, service, method): several hundred bytes less
  in the largest case, and one action's fixed charge instead of sixteen;
- the stale-view failure does not exist (a `claim` that pays nothing is refused `nothing done` and
  fails the whole transaction when another device claimed a moment before; `collect` is not
  refused), so the read-again-and-send-once-more path and its test go: about 80 lines of the plugin;
- the plugin no longer chooses which orders to claim, and "more than 16 orders with proceeds" stops
  being a case the person can meet for one market (it becomes "more than N").
What it does not save: the page still derives claimable per order to SHOW the one balance.
