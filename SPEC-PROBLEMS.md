# trade (Rust build): where the standard cannot be built as written, or does not decide

Written by the Rust builder while working. Each item: the problem, the smallest
correction proposed, and what the Rust build does meanwhile. Items marked INTEROP must be
the same in both builds or the one driver / the one client plugin cannot serve both.

Base of the Rust build: `c6b235727` (the standard's section 6 names `47addc6847`; the
builder's order named `c6b235727` or later).

## A. Cannot be built as written

A1. RESOLVED by Amendment 3, T1-T9 (the Rust build's calls are exactly T2-T4; it remembers accepted tokens). **"The sender has first credited `amount` to the service in the token service;
this action debits it"** (3.1). The token service on head has no credit/debit: it has one
`transfer` between addresses `{trustee, beneficiary, kind, tag}`.
- Correction: deposit = the sender first transfers `amount` from its own balance to the
  address `{trustee: sender, beneficiary: trade, kind: 16, tag: ""}` (the form Escrow's
  funding uses); `deposit(token, amount)` then has `trade` transfer exactly `amount` from
  that address to `trade`'s own balance `{trade, trade, 0}`. A shortfall there is the token
  service's refusal (its text), not one of the standard's.
- withdraw = `trade` transfers `amount` from `{trade, trade, 0}` to the sender's own
  balance `{sender, sender, 0}` with flags 0 (it lands if the sender accepts the token,
  otherwise it waits under `{trade, sender, 1, tag}` as every first payment does).
- `trade` calls the token service's `accept(token)` itself the first time a token is
  deposited (it must have accepted a token to hold it).
- Memo of both transfers: empty. Data: empty.

A2. RESOLVED by Amendment 3, E1, E2, E4 (the numbers are these; `shares`, `acc`, `acc0` of a level or an order are now `u128` in the records below, not strings). **UI events have no wire form on the platform.**
`emitEvent(kind 0, packed)` takes an event NUMBER (a bit, 0..55) and opaque DATA "whatever
the service and its readers agree on"; names and fields exist only for history events
(the service macro's `#[event(history)]`). W3 gives names and field order, W4 says shares /
acc / acc0 are decimal strings in packed data; neither gives the event numbers nor the
field widths of the packed record, and one page must decode both builds.
- What the Rust build emits: data = the PSSZ packing of these records (field order of W3):
  - number 2 `MarketCreated { market u32, base u32, quote u32 }`
  - number 3 `PoolChanged { market u32, poolBase u64, poolQuote u64, shares u64, feeBase u64, feeQuote u64 }`
  - number 4 `LevelChanged { market u32, side u8, m u16, x i8, generation u32, remaining u64, shares string, acc string, open bool }`
  - number 5 `BalanceChanged { account u64 (account number), token u32, amount u64 }`
  - number 6 `OrderChanged { account u64, order u64, market u32, side u8, m u16, x i8, generation u32, shares string, acc0 string, taken u64, open bool }`
  - number 7 `PoolShareChanged { account u64, market u32, shares u64 }`
  - numbers 0 and 1 are the two history events `traded`, `activity` (the macro numbers
    history events in declaration order; the node's limit of 56 types is across kinds).
  - audience: Public for the first three; the one account for the three personal.
- Cost of the strings (against the app guide's "typed fields, not text"): two
  integer-to-decimal conversions on the chain thread per level and per order event.
  `u128` in the record would be smaller and faster; the Rust build follows W4 until told.

A3. RESOLVED by Amendment 3, E3. **A history event that is also streamed needs an audience argument.** Rule 12
makes `trades` and `history` results that later events must keep current, so `traded` must
be streamed to everybody and `activity` to its account. On head a history event is streamed
only when its FIRST argument is `psibase::Audience { readers: Vec<AccountNumber>,
everyone: bool }`, which is then stored with the event as a column.
- Correction: `traded(audience, market, side, base, quote, fee, poolBase, legs)` with
  `audience = everyone`; `activity(audience, account, market, kind, token, amount,
  base, quote, fee, order)` with `audience = [account]`. The fields the standard lists follow unchanged.
  Names as W3 (`poolBase`). Types: `market u32`, `side u8`, `base quote fee poolBase amount u64`, `legs u32`, `kind u8`, `token u32`, `order u64`, `account` AccountNumber.

A4. **`public { }` and `me(user) { }`** are buildable on psio's GraphQL engine (a root
field returning an object type whose methods are fields). `me(user)` is an ERROR of the
field `me` (null data) with the text `permission denied` unless the request's user is
`user`. The roots' type names are `Public` and `Me`. (RESOLVED by Amendment 4, V5 and V7:
no block field.)

A5. RESOLVED by Amendment 5, X1. **The history
event `activity` cannot have an argument named `order`.** The platform's events service
(`packages/user/Events/src/REvents.cpp`, `getColumns`) declares the SQL table of a stored
event with the argument names UNQUOTED (`CREATE TABLE e(audience,account,...,fee,order,...)`),
and `order` is a reserved word of SQL: the declaration fails, the failure is ignored, and
every query of the stored event answers `no such table: history.trade.activity`. (`traded`
has no such name and reads fine.)
- Nearest form, in the Rust build: the history event is declared
  `activity(audience, account, market, kind, token, amount, base, quote, fee, orderId)`.
  ONLY the argument's name in the service's schema (and the SQL column) changes: the packed
  data is positional and unchanged (E2), the UI event `orderChanged` keeps `order` (no SQL
  there), and the query's History entry still has the field `order` (W2).
- The other correction would be in the platform (quote the column names in `getColumns`),
  which is not this package's to change.

A6. NOTED by Amendment 5, not changed. **psio's Rust GraphQL
engine has no leaf for `u128`** (its C++ engine has the scalar `UInt128`). The Rust query
service declares that scalar itself: a transparent record over `u128` named `UInt128`, packed
as 16 bytes in a pql answer. The SDK's client writes it into GraphQL JSON as a BARE NUMBER of
up to 39 digits (`"acc":1847768488620605669376`): exact, but a JSON reader that turns numbers
into doubles loses it. The page and the driver must read these three fields (`shares`,
`acc`, `acc0` of a level or an order) with a reader that keeps big integers, or take them
from the pql answer.

A7. ANSWERED by Notes 2 and 3 to Amendment 6 (L1-L3, M1-M2): one wasm that asks `db` first and opens the database itself only when privileged; built so. My own tests run it privileged (L2). **An ordinary
query service cannot read an index thread's database.** The index service's tables are in
`events<thread>` (database 16 + thread). From outside an index thread that database is
opened by number, and the platform's `db` service (`packages/system/Db/src/Db.cpp`,
`Db::open`) answers `service`, `writeOnly`, `native`, the block log and the proof records
only: for 17, 18, 19 it refuses every caller (`dbError(sender, db, "open")`).
`rust/node/psinode-native/INDEX-THREADS.md` says the same ("An ordinary service cannot open
17 to 19 today. The real `db` service refuses them... The node lets a privileged service
open it read only (`kvOpen`)"). So `trade+1` as an ordinary service cannot answer `trades`
and `history` from `trade+2`'s tables (I4).
- Nearest form, in the Rust build: the QUERY SERVICE `trade+1` is installed with the code
  flag `isPrivileged` (`flags = ["isPrivileged"]` in its package metadata, as `Genesis` and
  `SingleProd` have) and opens the index thread's database read only with the native
  `kvOpen(16 + thread, prefix of trade+2)`. It uses the flag for nothing else; everything
  else it reads goes through `db` as before. A privileged query service is NOT what an app
  should need: the correction is in the platform (`Db::open` giving 17 to 19 read only under
  the read rule of `service`, which the design text says is asked for). When that lands the
  flag is dropped and one line changes.
- Also: `apps/btc-bridge/service/src/lib.rs` at this base makes no index request (the
  pointer of Amendment 6 does not hold at `c6b235727`); the wiring was taken from
  `rust/psibase/src/index_event.rs`, `rust/test_indexer` and INDEX-THREADS.md. To learn how
  a query service reads an index I opened 20 lines of `packages/user/Merkle/query-service`
  (its table opener), which is outside the builder's reading list: it reads the `service`
  database and was no help.

A8. RESOLVED by Amendment 7, G5 (the default, extensible record: the header is there). **"The PSSZ packing of a record" (E2) has a one-byte header.** A record
that may gain fields (the default of `PSIO_REFLECT` and of the Rust derive) is packed with
the size of its fixed part first, in the narrowest width that fits: here ONE BYTE (12, 44,
53, 20, 69, 20, and 41 for `traded`, 57 for `activity`), then the fields little-endian.
The Rust build emits exactly `psio::to_pssz(record)` for a default record (header
included); a build that declares its records `definition_will_not_change` would emit the
same bytes without the first one. One page must know which.

A9. RESOLVED by Amendment 7, G1 (narrowed by Amendment 8, H1) and Amendment 8, H2. A FAULT OF THE TEXT found by the seeded test (seed 0x9E3779B97F4A7C15,
step 364; both the service and the second implementation follow the text and agree).
**A bid level can take base for nothing, leg after leg.** Rule 9, sell, level leg:
`d = min(left, floor(R / price))`, `q = quote_floor(d, price)`, `R -= q`, closed when
`floor(R / price) = 0`. With a price below 1 and a small `R` the two floors do not meet:
market at about 0.0326 quote per base, a bid level at `(534, -14)` left with `R = 1`:
`floor(1 / 0.03259) = 30` so the level "can buy" 30 atoms, but `quote_floor(30, P) = 0`.
The leg takes 30 base from the seller (plus the fee), pays 0, leaves `R = 1`, and the level
is still the best bid: the next leg is the same. One `take` did this 29 times running to
its 32nd leg; the seller gave 870 base for nothing (the level's makers earn it).
- Correction proposed: a level leg whose `q` is 0 is not made: the level is closed as it is
  and passed over (it counts toward MAX_LEGS as X2 has it). Equivalently: a bid level "can
  buy one atom" only if `quote_floor(floor(R / price), price) >= 1`.
- The Rust build follows the TEXT (it is what the other two implementations of the text do)
  until an amendment says otherwise; the change is one condition.

A10. RESOLVED by Amendment 9, N1 (the correction proposed here). A FAULT OF AMENDMENT 8, H2, found by its own pinned test (the Rust
build followed H2 as written until N1; the second implementation agrees; the test
`a_sell_leg_that_would_pay_nothing_is_not_made` shows it). **After a sell has moved the pool
down to a bid level, every later sell is refused `nothing done` and the level is never
reached.** Numbers: pool `X = 2,000,000,000`, `Y = 1,000,000,000`; a bid of 1,000,000 quote
at `(1000, -11)` = 0.48828125. `take(sell, 30,000,000, limit (1000, -11))` makes one pool leg
and leaves `X = 2,023,857,702`, `Y = 988,211,770`, the level untouched (as rule 9 has it: the
pool leg is the largest that leaves the pool not cheaper than the bid). Now ANY sell:
the pool is still "better" than the bid by the text's test (`quote_ceil(X, P) = 988,211,769
< Y`), so a pool leg is tried; the largest `dx` that fits is 1 (`quote_ceil(X + 1, P) =
988,211,770 <= Y - dy` with `dy = floor(Y * 1 / (X + 1)) = 0`); by H2 a pool leg with
`dy = 0` is not made AND THE TAKE ENDS. The level, which holds 1,000,000 quote and would pay
0.488 a base atom, is not reached; `sell(1)` and `sell(3,000,000)` alike are refused
`nothing done`, until a buy moves the pool or the maker cancels. Before H2 the same state
cost each sell one atom for nothing and then went on to the level.
- Correction proposed (one condition): a POOL leg of a sell whose `dy` would be 0 is treated
  as the text treats `dx = 0`: "the pool is treated as not better: go to the level leg; if
  there is none (or it is beyond the limit), stop". Only a LEVEL leg with `q = 0` ends the
  take (there is nothing after it).

## B. Readings (all confirmed by Amendments 5 and 7; kept for the record) (the Rust build's choice; INTEROP where marked)

(Amendments 1, 2 and 3 are read and built to.
What it leaves open:)

(B1..B3 of an earlier state of this file were settled by Amendment 2: W1, W3, and A2 above.)

B4. RESOLVED by Amendment 5, X2 (the Rust build's reading of it: the count of legs PLUS
pass-overs ends the loop at 32, and "a take stopped by its 32nd leg places nothing" is of
that same count; `traded.legs` and `nothing done` look at the legs that traded). Bid levels that cannot buy one atom, met from the top by a sell, are closed
without being legs: no bound is given, so one `take` can do unbounded work. The Rust build
follows the text. Correction: count each pass-over as a leg.

B5. A4: "`s` and `S` below 2^127". With the 65536 rule, `S <= 65536 * R < 2^80` always
holds after any join, so the bound is never met; the Rust build refuses `overflow` at
2^127 all the same.

B6. `history(user, market)`: A11 puts deposits and withdrawals under market 0, so a page
of one market's history does not show them; the Rust build answers exactly the events
whose `market` column equals the argument.

B7. `orderChanged` after `take` rests an order: sent (the account's action created its
order). `orderChanged` on `claim` that pays and keeps the order: sent with the new `taken`.

## TOOLS

- Nothing was missing to build and test: cargo and `cargo-psibase` of the tools copy, its
  C++ `psitest`, and `psitest-rs` copied from `~/agents/app/integrate/build/rust/rust-node-target/release`.
  `external/psio` is not in a fresh worktree (cmake fetches it): cloned at the pinned
  revision `fe1b43a` from the copy in `~/agents/app/storage-curve/external/psio`.
- I6/J3, NOT MEASURABLE HERE: the index service's time per event. In both testers a block's
  end (`finishBlock`, timed from the test) takes the same with 1,000 index requests in the
  block as with none (about 0.7 ms either way), so the index work is not inside the call a
  test can time; and a transaction's trace does not hold it. Reported instead: the gas an
  event uses (found by stating less until its rows are missing): 14,000 to 15,500 for an
  activity, 20,000 to 22,500 for a take that traded.
- The Db of `108f622d11` (L1) was not built here (C++); my own runs install the query
  service privileged (L2). The one wasm asks `db` first when it is not privileged.

## Amendment 11 (candles)

C5, RESOLVED by Note 2 to Amendment 11 (the same answer: the last argument of `index`; nothing is carried in the request; `Candle.start` is `u32`). What was found: THE INDEX SERVICE IS GIVEN THE BLOCK'S TIME WITH EVERY REQUEST.
The action `index` has it as its last argument: `index(emitter, key, value, eventNum, gas,
blockNum, blockTime: BlockTime)` (`rust/psibase/src/index_event.rs:54-79`, "The block the
request was made in. / That block's time"; `rust/node/psinode-native/INDEX-THREADS.md:232`
and `:946`). Both nodes fill it from the block's header: Rust
`rust/node/psinode-native/src/index_threads.rs:1039` (`blockTime: shared.time`), C++
`libraries/psibase/native/src/IndexThreads.cpp:339` (`.blockTime = shared.time`). `BlockTime`
is microseconds since 1970 (`TimePointUSec`). So nothing is added to the request: its value
stays 57 / 70 bytes, the action service is not touched, and `start` =
`floor(blockTime / 1,000,000)` rounded down to the interval. No clock is invented and no
time field of a record is used.

Choices where Amendment 11 and its notes did not decide (the Rust build's):
- `candles` cursor: opaque, the hex of the four bytes of `!start` (as the other lists: the row's
  key within its list).
- `first: 0` answers an empty page; `first` above 100 answers 100 (as the other lists).
- Integers of a candle are written as the other answers write them: `u64` and `u32` as JSON
  numbers in GraphQL JSON, fixed-width integers in a pql answer.
- "Trades of one block are in emission order": the order of the index requests of the block
  (their `eventNum`), which is the order the takes ran.
- A block time before 1970 cannot occur; the seconds are the floor of microseconds / 1,000,000.
- Storage (not compared): one row per (market, interval, start) as C2 has it, plus ONE helper
  row per market holding a copy of its four newest candles, so a trade costs the index thread
  one read and five writes instead of four reads and four writes.
- The gas a take that traded states for its index request rises (Note 2 (c)); the figure and
  how it was measured are in PROGRESS.md.


---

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

**P16, the visitor's fault (found on the demo chain, mended 2026-12-12).** With G6 in the package a visitor
does reach the page, and saw token names as "#2 / #1", "Not live" and "signed-out: the network no longer
takes this sign-in; sign in again". CAUSE: the plugin asked the WALLET's plugin how the market's tokens are
written (`learn`, `client-plugin/src/lib.rs`, called from `enter`); the wallet reads `tokens.<root>/graphql`,
which is not a public host; the node answers a request with no session `401 {"error":"sign-in required"}`
(`packages/system/HttpServer/src/HttpServer.cpp:1138`); the client host takes any 401 for "the network no
longer takes this sign-in" (`packages/user/Supervisor/ui/src/host/deps.ts:89-92`), waits three seconds for a
token no visitor has and ENDS THE SESSION for every page (`host/remote.ts:110`, `:227`): every later call of
the page fails. FIX (page and plugin only): for a visitor the wallet is not asked and the service's events are
not subscribed to (the node gives a guest no service's events, and the host refuses that subscription each
time it is asked); a token is shown by its number with a line that says why, or as THIS DEVICE last learned
it in an account's view (`ui/src/lib/token-cache.ts`); the view says "The market as of block N. Sign in to
trade and to see it change as it happens." with "Read again".
WHAT IS MISSING, AS PLATFORM NOTES (not `trade`'s to mend):
1. No PUBLIC source says how a token is written. The standard's public queries give a market's token ids
   only; the Tokens app's host is not public. Until one exists a first-time visitor sees "Token 2 / Token 1"
   and amounts in smallest units. Asked as S6 in `F2-PROPOSALS.md` (a public read of a token's precision,
   symbol and issuer's name in the Tokens app; S6b is the fallback inside `trade`).
2. The host ends a VISITOR's session on a 401, though a visitor has no sign-in to lose: one plugin's read of
   a host that is not public takes every page of that visitor down. A host started for nobody should fail
   that one read (`not-signed-in`) and go on. With that, a plugin could ask and fall back; today it must not
   ask. (The host's own read of the network's name, `branding.<root>/graphql`, is answered 401 for a visitor
   too: a console error on every visitor's page, harmless.)
3. Consequence for a network WITHOUT the gate: a visitor there was told the tokens' names by the wallet and
   is not any more (the plugin cannot tell the two kinds of network apart without making the read that ends
   the session). Note 2 would give that back.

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

### P18, ANSWERED (Amendment 12, D3): can the host give a page the block's time with its events?

**Answer: (c). The block's time IS on the socket and reaches the host, but in ANOTHER message than the
events, and LATER: it cannot ride "with the event" by a host change alone. It can be handed to the
plugin a moment after, and that is built.** (Line numbers: branch `claude/host-block-time` at 1f8791db3,
cut from head 974e8aa15.)

What a subscriber receives, per block, on the event socket (all packed PSSZ):
- `QueryResult { sub, block, status, body }` (`libraries/psibase/common/include/psibase/UiEvent.hpp:289-296`):
  the answer and the NUMBER of the block it was read at. No id, no time. (This is V5's "carries the block".)
- `EventsOfBlock { block, sub, events }` (`UiEvent.hpp:265-271`): the block's NUMBER and the bodies. No time.
  The node sends it WHEN THE TRANSACTION IS APPLIED, before the block is the head (C++:
  `libraries/psibase/native/src/BlockContext.cpp:1612` -> `publishEvents` `:1676-1686` -> `UiEventHub::stream`,
  `UiEvents.cpp:1093-1104`; Rust: `rust/node/psinode-native/src/block_context.rs:1882` ->
  `publish_transaction_events` `:2139-2157`). The owner's decision of 2026-12-06 (events at once, no
  "provisional") is why.
- the node's own `BlockEvent { blockNum, time, producer, commitNum, blockId, previous }`
  (`UiEvent.hpp:172-188`; `time` in MICROSECONDS since 1970): a public event of `transact`, the LAST of its
  block, sent when the block is the head (C++ `ForkDb.hpp:1961-1968`; Rust `ui_events.rs:316-324`). The host
  subscribes to it for itself (subscription 0, `packages/user/Supervisor/ui/src/host/events.ts:187-192`).
  THIS IS THE ONLY MESSAGE THAT SAYS A BLOCK'S TIME, and it follows the block's events by up to a block.

One `traded` event, hop by hop, and what each hop carries:
1. node -> socket: `EventsOfBlock { block, sub, events }`: number, bodies.
2. `host/codec.ts:117-131` `unpack` -> `{ type: "events", block, sub, bodies }`.
3. `host/events.ts:139-149` `received` -> `on.events(sub, block, bodies)`.
4. `host/host.ts:1592-1604` the events handler -> `reply(call, "next", { block, answer: null, events: hex[] })`
   (`host.ts:752`, `:742` `broker.hostReply`).
5. `rust/psibase_broker/src/wasm.rs:509-552` `host_reply` -> `reflect.rs:169` `result_body` (the JSON packed
   by the host interface's schema) -> `broker.rs:852`, `:869` `reply`.
6. the plugin: `rust/psibase_client_plugin/src/rt.rs:482` -> `call.rs:121,136` `Stream<Update>::next` ->
   `host::Update { block: u32, answer, events }` (`host.rs:100`) -> this plugin's `follow()`
   (`packages/user/Trade/client-plugin/src/lib.rs`), `wire::of_body`, `State::apply_message(block, ..)`,
   `emit().block(delta)` -> the page's `store.applyDelta`.
The block's notice takes the same hops from `events.ts:140-144` (`codec.blockEvent`, which read `blockNum`
and DROPPED `time`: `codec.ts:142` at head) to `on.head(block)` and `host.ts:1542-1549`, which tells each
subscriber `{ block, answer: null, events: [] }`: but NOT a subscriber that was already told of that block
(`tellsOf`, `host.ts:366`), which is every block the service had an event in.

So: (a) is half true (the host has the time and dropped it at `codec.ts:142`), but the host does not have it
WHEN it dispatches the events; holding a block's events back until the block's notice would delay every
event of every app by up to a block, against the owner's decision. NOT done.

BUILT, on `claude/host-block-time` (platform code, lands by its own path; 3 commits, 794 Supervisor unit
tests pass, 5 new; the broker and plugin crates' tests pass, 4 new):
- `codec.blockEvent` gives `{ block, time }`; `events.ts` `head(block, time)`; the head handler's notice
  carries `time`; every other update carries `time: null`; `host::Update` gains a trailing
  `time: Option<i64>` (microseconds). WHO IS TOLD WHAT, AND WHEN, IS UNCHANGED (`tellsOf` is untouched):
  nothing changes for any other app. A plugin built before reads the longer update as it read the shorter
  (PSSZ: a trailing optional), and a new plugin reads an old host's update with `time: None`; both tested.
- a plugin that wants the time of the block an event was in keeps the HEAD subscription
  (`host::subscribe_head()`: it is told every block) beside its own and joins by the block's number.

THIS PLUGIN AND PAGE USE IT WHEN PRESENT (and are as before when absent):
- the plugin keeps a head subscription for an account's session and passes each block's time to the page as
  a `block` with no rows (`Delta.time`, whole seconds rounded down); under a host that says no time it stops
  listening after three notices;
- the page puts a `traded` event in the trades list at once and HOLDS IT OUT OF THE CANDLES until its block's
  notice (under a block later), then folds it at the block's time and shows that time in the list. Until then
  the list shows when it arrived, by this device's clock set right by what the last notice showed the clock to
  be off. With block times the fold equals the query's, candle for candle, over a stream that crosses every
  boundary and a two-hour gap with the device's clock an hour wrong (`ui/src/lib/time.test.ts`), and NOTHING
  IS ASKED AGAIN AFTER A BOUNDARY (the check stays for a trade that was folded by the clock: a host that says
  no time, a trade in the page's first second, or a block whose notice never came).

THE EXACT REQUEST TO THE NODE'S OWNER, if the time is to come WITH the event (it then needs no join and no
held trade; not mine to change): `psibase::EventsOfBlock` (`UiEvent.hpp:265`) gains a trailing
`std::optional<std::int64_t> time`, the block's time in microseconds. The node has it where it publishes a
transaction's events (C++ `current.header` at `BlockContext.cpp:1682`; Rust `self.current.borrow().header` at
`block_context.rs:2154`) but not where it writes the message's header: it would ride the `transactionEnd`
record to `eventsOfBlockHeader` (`UiEvents.cpp:676`, called at `libraries/psibase_http/websocket.hpp:349`) and,
in Rust, `TransactionEvents` (`ui_event_stream.rs:90`) to `events_of_block_message` (`ui_events.rs:287`); both
hand-written headers grow from 12 to 16 bytes of fixed part. The browser reads it with `time: optional(i64)`
in the record at `codec.ts:55-60`; the host passes it as `Update.time` on the events message; this page
already takes a `Delta.time` that comes with the trades. A `QueryResult.time` (same type) would likewise give
"read at block N, so long ago" without a second message.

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

## P20. Amendment 15: how the plugin knows a build collects by itself, and what the page shows meanwhile

P9 says "the plugin's claims-in-front go the day a build has P3 (it asks the build once)"; the text names no
question to ask. CHOSEN (the C++ side should answer alike): **the field `page` of an `Order` (P9)**. The
account's first read is `me(user) { ... orders(market, first) { ... open page } }`. A build that ANSWERS it has
Amendment 15 as a whole (P3's collect and `cancelAll` came with `page`); a build that refuses the field ("Cannot
query field page ...") has not, and is asked once more without it, exactly as for `open` (Amendment 7) and `time`
(Amendment 12). It costs no request of its own and no action of the user's, and it is asked before the first
action can be sent. So: A BUILD MUST NOT ANSWER `page` BEFORE IT HAS P3 AND `cancelAll`, and must answer it from
the day it has them. (If the author would rather have an explicit word, `public { rules { maxOrders pageOrders } }`
would do, and would also give the page the 256 and 32 it now has as constants.)

What the plugin does by that answer (`client-plugin/src/fold.rs`, `State::collects`):
- `page` answered: NOTHING is put in front of any action; "Cancel all orders" is the one action
  `cancelAll(market)` with the open market's id (P6). The plugin never sends `claim`.
- `page` refused (a build from before): the stopgap, out of sight: `claim` actions of the account's own orders in
  front of `place`, `take`, `withdraw`, `join`, in the same transaction, only where the stored balance does not
  cover the action: the orders that pay the token needed (proceeds, or what comes back from a closed generation),
  the one that pays most first, until covered, AT MOST 16; a refusal `nothing done` or `no order` (the same account
  settled the order from another device a moment before) makes the plugin read the orders again and send ONCE
  more. "Cancel all orders" is then the `cancel`s themselves, 16 to a transaction, repeated by the page until none
  is left. This path is deleted when both builds have Amendment 15.

Points the text leaves open for the page (the nearest reading is built):
1. THE ONE BALANCE COUNTS THE OPEN MARKET'S ORDERS ONLY. `orders` is asked per market (W2); P1 puts an account's
   orders of ALL markets in its pages and P3 collects them all. So an account with filled orders in another market
   can spend more than the page shows (never less: the figure is a floor). To show the true figure the page needs
   the account's orders of every market in one read: `F2-PROPOSALS.md` S1 (`orders(market: 0)`). Likewise "Cancel
   all orders" is offered for the open market (`cancelAll(market)`), and `cancelAll(0)` waits for a view that
   lists the orders of all markets (group J).
2. "Near the cap": the count shown ("n of 256 orders", from 240) is of the orders the page holds, the open
   market's. With orders in several markets the page cannot know the account's total: same remedy (S1).
3. A take whose rest was not placed (note 2, point 66): the page is not told (P17: an action's return value does
   not reach the page). It says "Bought/Sold. What was filled is in your balance; anything left over was not
   charged", which is true of that case too; the exact figures are in the `activity` entry.
4. An order's status word: `open` (nothing filled), `partly filled`, `filled` (nothing left), and `ended` for an
   order whose generation is closed with something left (the row then says "returned" for what is left, since the
   one balance already counts it). "Cancelled" is never shown on a row: a cancelled order is not listed; the
   history has the entry.


## P21. A take's history entry does not say whether it was a buy or a sell

W1 says "for `take`, `traded` and the `take` activity `0` = buy, `1` = sell", but the `activity` record (W3, A10)
has no `side`: `activity(account, market, kind, token, amount, base, quote, fee, order)`, and for a take "the result's
four figures". So a history table cannot say Bought or Sold from the entry, nor which amount was paid.
BUILT TO (`ui/src/lib/history.ts`, `takeSide`): the fee is in the asset PAID (R7), a thousandth of it rounded up leg by
leg, so `fee` fits `quote` for a buy and `base` for a sell. Where it fits exactly one, the line says Bought or Sold with
the fee beside what was paid; where it fits both (the two amounts are alike, or a take of a few atoms) the line says
"Traded" and names both amounts with no direction. PROPOSED (one of): the entry gains `side`; or kind 8 is a buy and a
new kind 9 a sell. Until then the table is right except for takes at a price near one atom for one atom.

## P22. A second market of the same pair is allowed (A9); the page steers to the first and does not refuse

The owner asked that the New market form show a market of the pair that exists already (either orientation) with its
price and offer "Add to this market" in its place. BUILT: the form shows every such market (`lib/pool.ts`,
`marketsOfPair`), offers the addition first, and says "You can still open a second market of the same pair": the
button stays live, because A9 allows it. FOR THE STANDARD'S OWNER: is a second market of a pair (and one in the other
orientation) wanted? If not, `create` needs a refusal (`market exists`) and the page will say it; nothing in the page
has to change otherwise.

## P23. How the plugin knows a build has Amendment 16, R1 (the orders of every market)

`orders(market: 0)` on a build from before R1 is an EMPTY LIST, the same as "this account has no order": it cannot be
told by asking it. CHOSEN: the account's first read also asks one entry of R3's `activity`
(`me(user) { balances poolShares orders(market: 0, …) activity(first: 1) { edges { node { kind } } } }`). A build that
refuses the field `activity` has no R1 either and is asked the open market's orders; a build that refuses `page` has
neither (R8: 16 is built in the same change as 15). SO: A BUILD MUST ANSWER `activity` IN THE SAME CHANGE AS
`orders(market: 0)`. A build with 15 and without 16 costs one refused request at the page's first load, as a build
from before 15 does.

What the page does for a build WITHOUT R1 (the demo's is one): after the page is shown it asks the orders of each OTHER
market in turn (`other_orders`: one personal request a market, at most 8 markets), and from then on holds and follows
them all; with more markets than that it asks nothing more and says, where a figure would otherwise be wrong, that the
orders counted and listed are the open market's ("with orders in another market you have more than is shown").

## P24. R4: what "kept current where `levelChanged` suffices" is built to

The best prices are asked in a text of their own when the Markets view is opened (the subscription's text stays the
first standard's, which every build answers; a build that refuses `bestBid` is told from one that is not there by a
second, smallest question, and the view then says once that this exchange does not say them). After the read, for a
market that is not open: a `levelChanged` of a better level is the new best; one that empties the best level leaves the
side NOT KNOWN (a dash, and no spread) until the view is opened again; a level that comes while a side is not known does
not make it known; a market created after the read has both sides known to be empty. For the open market the page uses
its own book, which is exact.

## P25. A market, or an addition to a pool, funded from the wallet in ONE transaction: what the text leaves to the page

1. WHAT IS MOVED FROM THE WALLET is what the person's balance at the exchange does not cover of each token. Under a
   build with Amendment 15 that balance is the one balance (stored, plus what the orders earned: `create` and `join` are
   among the actions P3 settles for). Under a build from before it only the STORED balance is counted for these two
   steps (nothing is put in front of them): the wallet then covers a little more than strictly needed, never less.
2. THE WALLET ASKS ONCE FOR EACH TRANSFER (`request_payment` is one token, one amount). FOUND IN THE WALK:
   - IN THE DOCK (the demo): the two questions come up over the page one after the other, the person allows each, and
     the ONE press ends with the market open. Two approvals, one press.
   - AT THE APP'S OWN ADDRESS the wallet asks on its own page and the person comes back and presses again; and it took
     THREE visits for two transfers, each time: the approval of the first transfer is used up by the attempt that then
     stops at the second transfer's question, so the first is asked once more ("move 300 A", "move 600 PSI", "move 300
     A" again), and only the fourth press sends. Nothing is moved meanwhile and the form is kept, but it is two visits
     too many. What would mend it is the wallet's (a note for the Tokens app, not for `trade`): a request for SEVERAL
     payments in one question, or an approval that is not used up by a transaction that was dropped unsent. (One visit
     more, before, lets Trade see the wallet's tokens: once for an account.)
3. THE NEW MARKET'S NUMBER is not returned to the page (P17: an action's return value does not come back through the
   host). The page opens the market of that pair whose `marketCreated` came after the press.
4. ROUNDING: adding by an amount of one token takes the most shares whose cost of that token is not more than the amount
   typed (so never more of it than typed; of the other token what the same shares cost, rounded up as rule 4 has it,
   the fees earned by the pool included as A1 has them). Taking out by an amount gives the most shares that give no more
   of that token than typed.

## P26. What a token needs before it can be put in a market: found in the walk

The token service lets nothing land in a balance without its account's act: a payment of a token the receiver has not
accepted WAITS in the wallet ("held for you"), and is not a balance. So:
- the New market form lists a token only once the person has ACCEPTED it in the wallet (the wallet's
  `balances_of_user` gives accepted balances). The form says so where fewer than two tokens are listed, and under "A
  token that is not in the list";
- Trade must be allowed to see the wallet's balances once (the wallet's own question, on its own page) before the
  form can list them or say what is in the wallet; until then the form offers it, and a token can still be named by
  its number;
- nothing else was needed of a FRESH token (made by an account a minute before, no symbol, no setting changed): the
  transfer into the set-aside {user, trade, 16}, the deposit, `create`, `join`, `leave` and the withdrawal all went
  through for it in the walk. A withdrawal of a token to an account that has not accepted it waits in the wallet, as
  P12 has it.

## P27. (RESOLVES P17 and P20, point 3) What a take did, and a rest that was not placed

The page now says what a take did in the service's own figures: it reads the account's `activity` entry of kind take
that came in the block the command was applied in (base, quote, fee, order), waiting up to a second for the event if
the command's answer came first. A take whose rest was asked for and not placed (note 3 to Amendment 15, point 66) is
said as done, "The rest, X, was not placed as an order and was not charged"; one whose rest waits says at which price.
Where the entry does not come in that second the general sentence stays.

## P28. Passing lines (toasts) are made from the events the page already has

"Your order was filled" is worked out from the order's own figures moving (its `claimable + taken` grew by a
`levelChanged` of somebody's trade): the standard sends a maker no personal event on a fill, and none is asked. A
settling by the exchange (the same sum, moved from one to the other) is no news. A cancel, a deposit and a withdrawal
are the account's own `activity` entries.

## P29. The history over every market from a build WITHOUT R3 has no sure order within a second

Such a build is asked `history` of market 0 and of each market in turn (at most 8 markets: the newest 20 entries of
each); the lists are put together by `time`. Entries of one second of two markets may stand either way (they have no
block and no key: G7). With R3 and R2 the list is the service's own, newest first, with each entry's block.
