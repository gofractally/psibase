# Problems in `trade-spec-stage1.md`, found while building the shared page and client plugin

Written by the builder of `packages/user/Trade/client-plugin` and `packages/user/Trade/ui`
(branch `claude/trade-ui`). Each entry: what the text says, why two builders can differ or why
it cannot work, and THE READING THE SHARED PLUGIN IS BUILT TO. Newest entries at the end.
A service that differs from a "built to" line will not work with the shared page.

STATE after Amendment 8. RESOLVED: P1 (E1, E2, I1), P2 (A4, E4), P3 (W4, G2), P4 (W2, V1, V2,
V5), P5 (W1), P6 (T1 to T4), P7 (G3: `open` is asked for and used), P11 (V7), P13 (Amendment 5),
P14 (G7: joined by matching fields, no key), P15 (G5), P16 (G6). STAND AS BUILT: P8, P9, P10,
P12. Walked against the Rust build at 3a93d5d03: every event read, 12 of 12 steps (PROGRESS.md).
ONE NEW NOTE, P17, at the end.

## P1. (RESOLVED by Amendment 3, E1 and E2, and Amendment 6, I1) The events' bytes

All eight events are UI events, numbers 0 to 7 as in E1, and the data of each is the PSSZ
packing of the record of W3's fields with E2's types, no audience in the data. ONE decoder reads
them (`packages/user/Trade/client-plugin/src/wire.rs`: Rust structs with `PsszPack` and
`PsszUnpack`, which a builder may copy; a test holds that a struct packs to the same bytes as the
argument list as a tuple). It rests on the record layout alone: no schema of the service is
asked for. An event of another number, or data that is not such a record, is ignored.

## P2. (RESOLVED by Amendment 1, A4) The types of `S`, `s`

`s` and `S` are below `2^127`. The plugin computes `floor(s * R / S)` and
`floor(s * (acc - acc0) / 2^64)` in 256-bit integers.

## P3. How query results write 64-bit integers is not stated

Section 4 says only "acc as a decimal string". A GraphQL `Int` is 32 bits; this platform's query
services differ (some write a `u64` as a JSON number, some as a string). Above `2^53` a JSON
number is not exact in a browser.

BUILT TO: the plugin accepts either a JSON number or a decimal string for every integer field
(`X`, `Y`, `T`, `R`, `S`, `s`, `taken`, `remaining`, `claimable`, `amount`, `shares`, `base`,
`quote`, `fee`, `id`) and `acc`, `acc0` as decimal strings. Both builders should write every
`u64` as a decimal string so answers compare byte for byte.

## P4. (names SETTLED by Amendment 2, W2) The query texts the shared plugin sends

These are the ONLY texts the plugin sends (numbers and names vary). No alias, no variable, no
fragment. Still not said by the text, so BUILT TO: a list is the GraphQL connection
(`edges { node }`, `pageInfo { hasNextPage endCursor }`); `after` is a string, the `endCursor`
of the page before; `first` is a number; `side` and `market` and `id` are numbers; `user` is the
account's name in quotes; `market(id)` of a market that does not exist answers `null`.

```graphql
query { public { markets(first: 50) { edges { node { id base quote poolBase poolQuote shares feeBase feeQuote } } pageInfo { hasNextPage endCursor } } } }
query { public { market(id: 1) { id base quote poolBase poolQuote shares feeBase feeQuote } levels(market: 1, side: 0, first: 50) { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } trades(market: 1, first: 30) { edges { node { market side base quote fee poolBase legs } } pageInfo { hasNextPage endCursor } } } }
query { public { levels(market: 1, side: 1, first: 50) { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } } }
query { public { levels(market: 1, side: 0, first: 50, after: "CURSOR") { edges { node { m x generation remaining shares acc } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { balances(first: 100) { edges { node { token amount } } pageInfo { hasNextPage endCursor } } poolShares(first: 100) { edges { node { market shares } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { orders(market: 1, first: 100) { edges { node { id market side m x generation shares acc0 taken remaining claimable } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { orders(market: 1, first: 100, after: "CURSOR") { edges { node { id market side m x generation shares acc0 taken remaining claimable } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { history(market: 1, first: 20) { edges { node { market kind token amount base quote fee order } } pageInfo { hasNextPage endCursor } } } }
query { me(user: "alice") { history(market: 1, first: 20, after: "CURSOR") { edges { node { market kind token amount base quote fee order } } pageInfo { hasNextPage endCursor } } } }
```

- The history entry has no `account` field asked (it is the user's own).
- Every integer in an answer is read as a number or a decimal string (W4).
- The block of an answer is the node's reply header (`Psibase-Block`), which the host gives the
  plugin with the answer; no field is asked for it.
- The first text is also the plugin's SUBSCRIPTION (sent over the event socket, answered, then
  followed by events).

## P5. (SETTLED by Amendment 2, W1) The actions' arguments

The plugin packs each action's arguments as the PSSZ record W1 names: `take`'s `limit` as an
optional `Price { m: u16, x: i8 }`.

## P6. (RESOLVED by Amendment 3, T1 to T4) Deposits and withdrawals in the token ledger

BUILT TO: a deposit is one transaction of two plugins. The trade plugin opens it and asks the
wallet's plugin `request_payment(tx, token, amount, from: the user's own balance,
to: {trustee: user, beneficiary: trade, kind 16, tag ""}, memo "", no standing permission)`;
the wallet's plugin adds its own `transfer` once the user allowed it; then the trade plugin adds
`trade.deposit(token, amount)` and submits. A withdrawal is `trade.withdraw` alone.

## P7. `orders` does not say whether an order's generation is closed, and A6 needs it

A6: a claim that pays nothing and removes nothing is refused; one on a CLOSED generation with
nothing left succeeds (it removes the order). The page must not offer Claim where it would be
refused. An order's answer has `generation` but not whether that generation is closed, and
`levels` lists only open generations with `R > 0`, of the pages read. So for an order with
`claimable = 0` the page cannot tell "open, nothing earned yet" from "closed, press Claim to
clear it" until a `levelChanged` for that generation arrives (and none ever does for a closed
one, A10).

BUILT TO: Claim is offered when `claimable > 0`, or when the plugin KNOWS the generation is
closed (a `levelChanged` said `open = false` for it in this session, or the book holds the
same level under a higher generation). Cancel is always offered and always clears the order.
PROPOSED: `orders` returns `open: Boolean` (its generation is open). The plugin asks for it once
both services have it (W2's Order has no such field).

## P8. No ticket for `create`

The order to the page builder lists take, place, cancel, claim, deposit, withdraw, join, leave.
`create` is an action of the text too. BUILT TO: the plugin has `create`; the page shows a small
"New market" ticket only when the list of markets is empty or on the "Pool" tab under "More".

## P9. Events are not keyed by market on the socket, and the book's later pages

A subscription selects a service and event types, not a market (app guide). Every page receives
every market's `levelChanged`. The plugin drops those of other markets after reading 5 bytes.
With many busy markets that is traffic the page pays for; the platform has no remedy today.
The plugin holds the first 50 levels of each side (more on request, by `after`); a
`levelChanged` for a level worse than the last one held, while the side has more pages, is
dropped (it is on a page not read).

## P10. A2's pinned sentence and "the page should not offer" need the pool's price on the page

Not a fault, a note for both builders: the page estimates a take and whether an order would
cross from `poolBase`, `poolQuote` and the held levels only. It says "about" for every such
figure and takes the service's refusal as the answer. Nothing in the text has to change.

## P11. (RESOLVED by Amendment 4, V7) The query service's account

`trade+1`, registered as `trade`'s server. Nothing is configured in the page or plugin: the
host posts a plugin's query to the plugin's own app's host and the node routes it
(`packages/user/Trade/UI-WIRING.md`). The browser host's pql path has a handler for an
`AccountNumber` argument (`packages/user/Supervisor/ui/src/host/pql.ts`), so `me(user: "alice")`
compiles there; not yet run against a node.

## P12. The wallet figures the page is asked to show need the user's grant in the wallet

Amendment 3 asks the page to show the account's token-service balance beside its balance in
trade, and a withdrawal that waits at `{trade, a, 1, tag}`. Both are read through the wallet's
plugin (`balance_of_user`, `sources_of_user`), which answers another app only after the user
allowed that app to read their wallet, in the wallet's own view (`request_read`; until then the
answer is `not-granted`). BUILT TO: the Funds tab shows "Wallet: —" with a button "Show my
wallet balance" that asks for the grant (a visit to the wallet's approval page); after it the
balance and any waiting withdrawal are shown, and "Collect" asks the wallet's plugin for the
transfer from `{trade, user, 1, tag}` to the user's balance (`request_payment`, the wallet's own
action, one transaction with no action of trade's). Not confirmed against a node: whether
`sources_of_user` lists a type-1 waiting row held by `trade`, and whether the host submits a
shared transaction that holds only the wallet's action. If either fails the page says the
withdrawal waits and links to the wallet, where the user collects it.

## P13. (RESOLVED as Amendment 5 asks) A u128 in a GraphQL answer as a bare number

No page code parses a query answer: the plugin does. Before its JSON reader sees an answer, the
plugin puts every bare integer of more than 15 digits in quotes (`query::keep_big`, a tokenizer
that skips strings), so a bare 39-digit number (Rust) and a decimal string (C++) are both read
as digits into a u128. Tested with `shares` and `acc0` near 2^127 and 2^128 in both forms. Where
the host answers by pql it writes the JSON itself; the same reading applies to what it writes.

## P14. A trade and a history entry have no key, and the lists trail the events by a block

Amendment 6 (I4 and the note): `trades` and `history` are answered about one block behind the
`traded` and `activity` events. A page that reads the list and also holds events must join them
with none lost and none twice, and the text gives neither row a key (two trades in one block can
be alike in every field).

BUILT TO: the plugin keeps the events of the last blocks. When a list's newest page is read at
block B it takes the events of blocks B - 2 and later, newest first, finds the LONGEST run of the
oldest of them that equals the answer's first rows (field by field, in order), takes that run as
already in the answer and puts the rest before it. After that, new rows come only by events and
are put first; the page asks nothing again. Wrong only when the index is more than two blocks
behind (rows of the gap are missing until the list is read again), or when rows alike in every
field straddle the cut (one too few or one too many of identical rows).
PROPOSED: `traded` and `activity`, and the Trade and History entry, carry the block and a
sequence number within it (or one running number per market / per account); then the join is by
key and exact.

## P15. "The PSSZ packing of a record" (E2): with the record's header

A record that may gain members (the default of the Rust derive and of `PSIO_REFLECT`) is packed
with the size of its fixed part first; one declared as never changing is packed without. The two
are different bytes. BUILT TO: the DEFAULT, extensible record, exactly `psio::to_pssz(record)` of
a struct with the default derive, which is also what an argument list (a tuple of the same
members) packs to (held by a test). Both builds must emit that form. (The Rust builder's file
raises the same point as its A8.)

## P16. A visitor on a network with the sign-in gate sees nothing unless `trade`'s host is public

The page shows a visitor the public market and asks nothing personal. On a network whose
identity gate is on (the test chains are), a request to `trade.<root>` without a session is
answered "sign-in required" and the visitor is sent to sign in before the page loads at all. For
the public view to be public, the package must make `trade`'s host public
(`http.setPublic(true)` from the account `trade`, as Mining and Relay do), AND the query service
must then refuse `me(user)` to a request with no session or another user's (A11) by itself.
Neither build's text says so. BUILT TO: the page works either way; with the gate on, "a visitor"
is whoever has not chosen an account for this app yet and is led to sign in.

## P17. The page is not told what a take did (H2: a take may trade nothing, or part)

A command's answer to the plugin is the block it was applied in; an action's return value
(`TakeResult`) does not come back through the host. BUILT TO: after a take the ticket says
"Bought/Sold. What was filled is in your balance; anything left over was not charged", and the
figures are what the events show (the trade in the list, the balances, a rested order). A take
the service refuses `nothing done` is said as "Nothing to do: nothing would be traded, paid or
placed", not as an error of the page. If the standard wants the ticket to say the exact filled
amount, the `activity` event of kind take already carries it (base, quote, fee, order) and the
page can show that line under the ticket: say so and it is a small change.

## P18. A trade has no time, and the page is not told a block's time (Amendment 11, C3 and C4c)

C4(c) asks the trades list for "side, price, amount, time"; C3 asks the page to fold each `traded`
event into the newest candle "by the same rule", and C1's rule is `start` = the trade's BLOCK TIME
rounded down. Neither is given to the page:
- the `traded` record and the query's Trade have no time and no block (W3, V2, G7);
- what a client plugin gets with an event is the block's NUMBER only (the host's `Update { block:
  u32, answer, events }`, `rust/psibase_client_plugin/src/host.rs`; a read's stamp is number and id).
  No block time reaches the plugin or the page by any path.
So a page cannot place a trade in the right candle at an interval boundary, and cannot say when a
listed trade happened.

BUILT TO, meanwhile:
- the trades list shows, for a trade that came by its event, the time it ARRIVED by this device's
  clock (HH:MM:SS, local); for a trade read from `trades` it says "earlier";
- the candle fold uses this device's clock in whole seconds as the block time. It is right except
  for a trade whose block and whose arrival fall on two sides of an interval boundary (a second or
  so around each boundary), or with a device clock that is off. To mend that, the page asks the
  newest TWO candles of the shown interval again once shortly after each boundary of that interval
  passes (one small public request per interval, never per event; none while the chart is not on
  screen) and puts the answer over what it folded.

PROPOSED (one of): (a) the Trade of `trades` gains `time` (u32 seconds, the block's; the index
service has it for the candles already) and the platform's event message carries its block's time
(a host change, not a service change: `Update.time`); or (b) nothing changes in the services and the
host alone adds the block time to an update. Either way the action service's events stay as they are
(C2).

## P19. Amendment 11: points the text leaves open (the nearest reading is built; say if wrong)

1. `after` for candles: taken as V1 has it for every list: the opaque cursor the last page handed
   out (`pageInfo.endCursor`), giving the candles OLDER than that page (the list is newest first).
   The page never makes a cursor.
2. A trade at exactly an interval boundary (block time `t` with `t mod interval = 0`) belongs to the
   candle that STARTS at `t` (rounded down is `t` itself): the new candle, not the one that ends.
3. The `(quote, base)` pair of a trade with many legs: the whole record's totals (`traded.quote`,
   `traded.base`), one price for the take; no leg has a price of its own in a candle. `quote` is
   WITHOUT the fee (A8), so a candle's prices and `volumeQuote` are without fees.
4. Zero base: a `traded` record always has `base > 0` (a take that traded), so the price is defined.
   The page skips a record with `base = 0` rather than divide.
5. Day candles: `start` is a multiple of 86400 seconds since 1970, so a day is a UTC day. The page
   labels the time axis in the device's local time and a day candle by its UTC date.
6. The index's candles trail the `traded` events by a block (C3), and an answer and the events
   overlap: a trade's event may have been folded by the page before an answer that does not have it
   yet, or may be in both. A trade has no key (G7). BUILT TO: the plugin asks the newest candles
   TOGETHER WITH the newest trades in one request (`public { candles(...) trades(market, first: 30) }`:
   one index, one moment) and tells, as it does for the trades list (P14), how many of the `traded`
   events of the last blocks (the answer's block minus 2 and later) are not in that list: `pending`.
   The page then takes the answer as the truth from its oldest candle on (what it held from there
   on is dropped) and folds its `pending` newest trades onto it. Exact unless the index is more than
   two blocks behind, or trades alike in every field straddle the cut, or an event of a block the
   answer is already past arrives after the answer (it is then folded a second time; the check
   after the next boundary of the interval puts the candle right). A key on a trade (block and
   sequence) and the same key as "last trade folded" on a candle's answer would make this exact:
   PROPOSED for stage 2, with P14.
7. `trades` (the count) and the volumes hold at their maximum (note 1): the page's fold saturates
   the same way.
8. Which candle is "the newest" when the chart shows an older page: the fold always goes to the
   candle of the trade's own interval start, whether or not it is on screen.
9. The texts the plugin sends (beside those of P4): the newest page
   `query { public { candles(market: M, interval: I, first: N) { edges { node { start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades } } pageInfo { hasNextPage endCursor } } trades(market: M, first: 30) { edges { node { market side base quote fee poolBase legs } } pageInfo { hasNextPage endCursor } } } }`
   and an older page the same without `trades` and with `after: "<cursor>"`. `N` is 100 for a page
   and 2 for the check after a boundary. Every integer of a candle is read as a number or as a
   decimal string (W4). `start` is taken as seconds (note 2).
10. A build with no `candles` (before Amendment 11): the question fails as a whole. The plugin then
   asks `query { public { market(id: M) { id } } }`; if that is answered, the chart says "No price
   history from this service yet." and the page shows the depth chart first; `bad interval` is
   passed on as the service said it.
11. Note 3 (c) asks that the page take a trade's time "from the block the event arrived in". It
   cannot today: that is P18 (the block's NUMBER reaches the plugin; its time does not). What is
   held meanwhile: given the block's time, the page's fold EQUALS the query's, candle for candle
   and field for field, for all four intervals over a stream that crosses every kind of boundary
   and a two-hour gap (`ui/src/lib/candles.test.ts`, against the mock's `candles` and against a
   reference worked out another way); and against the Rust build on a node, the newest candle the
   page folded from an event was the same, figure for figure, as the service's answer after it (the
   walk's "charts" step). The moment `Update` carries the block's time, the store's `clock()` for a
   trade becomes that time and the check after a boundary goes away.
