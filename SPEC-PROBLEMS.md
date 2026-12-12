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

## Amendment 12 (time on trades and history)

Nothing found against the text. Choices where it did not decide (the Rust build's):
- `time` = floor(the request's `blockTime` in microseconds / 1,000,000), as a `u32`; a JSON
  number in GraphQL JSON, a fixed-width integer in a pql answer (as `Candle.start`).
- Storage (not compared): the last four bytes of the row the index service already writes for
  the history entry (value 45 -> 49 bytes) and for the trade (37 -> 41). The keys do not
  change (29 and 21 bytes with the account the database is opened under). These rows were and
  are written as they are (no trailing-zero trimming: that is the action service's rows only).
  No row and no database call is added.
- A take's two rows (its history entry and its trade) carry the same time; so do all the
  actions of one block.
- My tests take the expected time from the block being built when the action is pushed (the
  events carry none), never from the service.

## Amendment 13 (candles of 5 and 15 seconds)

Nothing found against the text. Choices (the Rust build's):
- Storage (not compared): the interval's byte in a candle row's key is its place in
  5, 15, 60, 300, 3600, 86400 (so the numbering of the four older series moved by two: no chain
  has rows). The helper row per market (a copy of its newest candles) grows from four to six
  candles: 352 -> 528 bytes. A trade costs the index thread ONE READ AND NINE WRITES (the
  history entry, the trade, six candles, the helper row); it was one read and seven writes.
  Looked at and not taken: no helper row (six reads and six writes for the candles: four
  database calls more); writing a candle's row only when a later candle replaces it (fewer
  writes for most trades, but the dearest trade, which decides the stated gas, costs the same,
  the newest candle would not be a row "updated in place" as C2 has it, and `candles` would
  have to join two sources).
- The stated gas: PROGRESS.md.

## Amendment 14 (collect before every action): HELD, not built

Nothing of Amendment 14 was built here (the hold came before any code of it): there is no
side branch. What I noted from the text and Note 1 before the hold, for whoever reshapes it
(not tested):
- `cancel`/`claim` of an order "the collect of this very action removed" must still tell
  `no order` (never existed) from `not owner` AFTER the row is gone: the action has to look
  the order up before its collect, or the collect has to keep what it removed.
- The collect pays into the balance row once per token per order (S3, Note 1 (64)): with k
  paying orders that is k balance writes and k `balanceChanged` for a token, where one write
  would do; the events' count per action is 2k to 3k.
- A visit that pays nothing costs here two database reads (the order's row and its level's or
  generation's row) plus the step along the `mine` index: three host calls an order, about
  1 to 1.5 us each by my earlier measurements (removing two or three host calls from an action saved 2.3 to 3.2 us), so
  about 3 to 5 us an order (an estimate, not measured), well above "about a microsecond". One read cannot tell (the
  order's row has `acc0`, the level's `acc` is in the level's row); what would: the account's
  orders in ONE row (a page), and then one level read per DISTINCT level, or a per-account
  list of the levels it has orders on.

## Pages of orders (the owner's question; ESTIMATES from the row layouts, nothing built)

(1) ONE OPEN ORDER TODAY is two rows (keys counted whole, with the 8 bytes of the account the
database is opened under; counted storage n + 12 + floor(n^2/256) for n = key + value):
- ORDER by id: key 17 (8 + table 1 + id 8); value up to 60 (owner 8, market 4, side 1, x 1,
  m 2, generation 4, taken 8, shares 16, acc0 16), stored without trailing zeros: 30 to 36
  for an order that joined a level nothing had filled yet (acc0 = 0, shares = the amount), 53
  to 60 otherwise. n = 47 to 77: counted 67 to 112.
- MINE (account, market, id), empty: key 29 (8 + 1 + 8 + 4 + 8), value 0. n = 29: counted 44.
- Nothing else per order (its level's row is shared; the order counts 1 in the level's `n`).
- TOGETHER: 76 to 106 bytes, counted 111 to 156.

(2) A PAGE (assumed: key 18 = 8 + table 1 + account 8 + page 1; value = one count byte and 60
bytes an order: the order's row with its id in the place of its owner; only the used entries
stored) against today's rows. Database calls and bytes of the ORDER PART of each action only
(the level, balance and market rows are as today):

| | today | page of 16 | page of 32 |
|---|---|---|---|
| place one | 2 writes (ORDER, MINE): 76-106 bytes written | 1 read + 1 write: up to 919 read, 979 written | 1 read + 1 write: up to 1,879 read, 1,939 written |
| cancel one | 1 read + 2 removes: 47-77 read | 1 read + 1 write: up to 979 read, 919 written | 1 read + 1 write: up to 1,939 read, 1,879 written |
| collect settling k of n (k = 1, 4, 16) | n + 1 steps along MINE, n ORDER reads, k ORDER writes: for n = 16, 34, 37, 49 calls; about 1,000 bytes read, 77 k written | 1 read + 1 write whatever k: 979 + 979 bytes | 1 read + 1 write: 1,939 + 1,939 |
| `orders` query of n | n + 1 steps, n ORDER reads (and n level reads) | 1 read (and n level reads) | 1 read (and n level reads) |

(In every column a collect or a listing also reads the level or generation row of each order,
n reads today; with a page they could be one per DISTINCT level. That part is not the page's.)

Counted storage: a page of 16 FULL: n = 979, counted 1,115, against 16 rows today 1,776 to
2,496 (661 to 1,381 less: 37% to 55%). A page of 32 FULL: n = 1,939, counted 2,075, against
3,552 to 4,992 (1,477 to 2,917 less: 42% to 58%). ONE-THIRD FULL: 5 orders of 16: n = 319,
counted 455 against 555 to 780; 11 of 32: n = 679, counted 815 against 1,221 to 1,716. With
1, 2, 3 orders: counted 115, 226, 335 against 111-156, 222-312, 333-468: never materially
dearer, cheaper from the fourth order on (the row is then above 178 bytes).

The take path on the chain thread: NONE. A fill rewrites the level's row only; no maker's row
is read or written by a take (an order's proceeds are shares x (acc - acc0)). A take that
RESTS its remainder is a place by the taker: its own page, as "place one" above.

What a page changes that the text would have to say: `cancel(order)` and `claim(order)` find
the order in the SENDER's page, so an id that is not there cannot be told `no order` from
`not owner` without a row by id (which gives the saving back): one refusal for both, or the
id carries the account. And an action's time is host calls, not bytes (measured earlier:
arithmetic and copying are negligible beside a call), so a page of 1 to 2 KB read and written
once should cost the chain thread no more than today's two small writes; not measured.

## Amendment 15 (pages of 32, the turn, need-driven collect, cancelAll) with Notes 1 to 3

Built to P1-P11, M1-M6, Note 2 (1)-(4), Note 3 (65)-(69). Points where two builds could still
differ under the text, each with the Rust build's reading (the oracle in `tests/model.rs`
has the same reading, written apart from the service):

1. AN ORDER THE COLLECT LEAVES UNCHANGED SENDS NO `orderChanged` (P2 "is unchanged", P8 "as a
   claim of it does": a claim that pays nothing sends nothing). Only an order paid (`open`
   true, the new `taken`) or removed (`open` false) sends one.
2. `create` AND `join` TEST BASE FIRST, THEN QUOTE (A7): pages are collected until the base
   suffices, and only then is the quote tested and collected for. So an action short of both
   that the pages cannot make whole in base has collected every page before it refuses (all
   undone), and one that succeeds may have collected fewer pages than "until both suffice in
   any order" would.
3. A TAKE'S REST COLLECTS IN THE ORDER OF PLACE'S CHECKS: for funds only once `order too small`
   has passed; for room (P4) only once EVERY other check of place has passed (`would cross`,
   `order too small` of the shares, `overflow`). So a rest that would cross collects nothing
   for room. These collects stay (66); a `place` that is refused shows none of this.
4. EACH PAGE AT MOST ONCE PER ACTION, OVER ALL THREE REASONS (M2, P3, P4): a place that has
   collected every page for funds and then finds no room is `too many orders` with no further
   collect; one that collected some pages for funds goes on, for room, with the next page not
   yet collected. Room is looked for again after each collect: in ANY page (the order then goes
   into the LOWEST page with room, which need not be the page just collected: a page the
   collect emptied does not exist and so has room under its number).
5. `claim(order)`'S OWN COLLECT OF THE ORDER'S PAGE IS A COLLECT LIKE ANY OTHER: the turn
   becomes that page's number plus one and the page counts as collected in this action.
6. `cancel(order)` IS NOT A COLLECT: it settles and removes the one order; the other orders of
   its page are not settled, the turn does not move by it, and the page does not count as
   collected. (The action's minimum collect before it is M2's.)
7. `cancel` OF AN ORDER THE MINIMUM COLLECT PAID AND KEPT sends two `orderChanged` for it: the
   collect's (`open` true, the new `taken`) and then the cancel's (`open` false). M4's "no
   `orderChanged` of its own" is of an order the collect REMOVED; for `claim` of an order the
   minimum collect already paid there is nothing more to send. The cancel's `activity` carries
   everything this action paid for the order, the collect's part included (67).
8. `cancelAll`: (a) the turn is neither read nor moved; (b) per order, in page order then id
   order: its `orderChanged` (`open` false) and its `activity` (kind 6, the order's market,
   what was paid, the id), and one index request per entry; (c) `levelChanged` ONCE PER LEVEL
   for the whole action with the level's final figures (A10), although several of its orders
   went; (d) `balanceChanged` once per token; (e) a page its cancels empty is deleted; a page
   with orders left is written once; (f) an order on a closed generation is cancelled as
   `cancel` does (A5); (g) `no market` is tested before `nothing done`.
9. METHOD NUMBER: this platform's actions are called by NAME; there are no method numbers. The
   action is `cancelAll(market: u32)` with no result.
10. A COLLECT INSIDE A TAKE SEES THE LEGS ALREADY MADE: a taker that has its own order on a
    level this take filled (or closed) is paid for those legs by a collect later in the same
    take (the state changes in the order the legs are made). The `orderChanged` of such a
    collect is still sent before the take's own events (`levelChanged`, `poolChanged`,
    `traded`, the rest's `orderChanged`): the Rust build holds the take's own events back to
    the end.
11. AN `overflow` INSIDE A COLLECT REFUSES THE WHOLE ACTION, also a collect made for a take's
    rest (a page is collected whole or the action fails; the rest is "simply not placed" only
    for place's own refusals).
12. THE CAP IS TESTED AFTER THE COLLECTS: an order the minimum collect (or a collect for funds)
    removed has freed its place, so a `place` by an account that had 256 orders when the action
    began can succeed without any collect for room.
13. `deposit`'S MINIMUM COLLECT COMES BEFORE THE TOKEN SERVICE IS CALLED (M2 "before anything
    else"); a deposit the token service then refuses undoes it.
14. A need-driven collect takes THE NEXT PAGE WHATEVER IT PAYS: a `withdraw` of token A short
    by 1 collects the next page also when its orders can only pay token B, and goes on until A
    suffices or no page is left.
15. (65) CHANGES A7 FOR ACTIONS WRONG IN TWO WAYS, without a collect being involved: `place` in
    a market that does not exist with a bad side is now `bad side` (was `no market`); likewise
    `bad price`, `order too small` (amount under MIN_ORDER), take's `bad side`, `zero amount`,
    `bad price`, join's `zero amount` now come before `no market`. Built so.
16. STORAGE ONLY (not behaviour): the turn is in the account's row, beside its balances and
    its pages' counts, and is kept for as long as the account has a balance or an order. An
    account left with neither has no row and begins again at turn 0. No sequence of actions
    tells this from a turn kept for ever: such an account's next order is alone in its one
    page, which is its next page whatever the turn, and the collect of that page (the
    minimum of the account's next action) sets the turn to that page plus one, as it would
    have from any turn. The oracle keeps the turn for ever and is compared after every action.

## Amendment 16 (queries)

17. R3, SAID BEFORE BUILDING: THE STATED GAS OF AN INDEX REQUEST MUST RISE. `activity(first,
    after)` over every market needs the entry under a second key (account, newest first):
    one more database write per request on the index thread. A write costs 5,000 gas and one
    a byte of key and value, about 5,100 here. Today an activity uses 14,000 to 15,500 of the
    20,000 stated and a take that traded 70,250 of the 80,000: the first does not fit any
    more (about 20,600 against 20,000), the second would be left a margin of 5%. ESTIMATE,
    before measuring: 20,000 -> 26,000 for a request without a trade, 80,000 -> 86,000 with
    one. MEASURED after building (`bench_index_gas`, `bench_candle_gas` with
    `TRADE_INDEX_GAS=<n>`): an activity fails with 20,500 and fits with 20,750; a take that
    traded fails with 75,000 and fits with 75,500 (it was 70,250). STATED NOW: 26,000 and
    86,000, as estimated (margins 5,250 and 10,500). (R2's `block` adds 4
    bytes to two rows: 8 gas, within the margin.) The alternative that keeps the figure (the
    query filtering one key order for the other) does not page in bounded work and was not
    taken.
18. R1: `orders(market: 0)` IS BY PAGE THEN ID; `orders(market: n)` STAYS BY ID alone ("as
    before", A11), so one market's orders of a later page with lower ids come before those of
    an earlier page with higher ids. The two lists therefore have cursors of their own (both
    opaque): a cursor of one is `not a cursor` of the other only by its length, and a page
    builder must not carry a cursor from one to the other.
19. R4: THE RUST BUILD ANSWERS `bestBid` / `bestAsk` FROM THE MARKET'S ROW, which names each
    side's first level in the book (the take relies on it): no lookup. It is the same level
    as `levels(first: 1)` gives, including a bid level that can no longer buy and has not
    been passed over yet (H1): such a level is still the best bid by the rule R4 names.

## Amendment 17 (a take's kind)

20. U1: A TAKE THAT ONLY RESTS AN ORDER (no leg) carries the kind of its side too: 8 for a buy
    whose remainder rests as a bid, 9 for a sell whose remainder rests as an ask. The Rust
    build's index service and query service keep and answer the kind as the action wrote it;
    nothing filters by kind. U2: nothing is refused (A9).

## What Amendment 15 costs, and what a cheaper test of an order would need (M6)

Measured (PROGRESS.md has the table): testing an order that has nothing to pay costs the
chain's thread about 0.3 us when its level's row has to be read for it (a page of 32 orders
on 32 levels adds about 10 us to an action) and about 0.07 us when another order of the page
is on the same level (a page of 32 on one level adds about 2.5 us: the page's row and one
level's). That is below the "about a microsecond" M6 names, so nothing more was built. What a
cheaper test would need, for the record: the level's `acc` cannot be known without the
level's row (a fill writes no maker's row: that is the design), so the saving is in not
reading levels at all when nothing happened: a count of fills and closings kept in the
MARKET's row (which takes write anyway), and beside each page the count its last collect saw
for each market it has orders in; a page whose markets' counts have not moved is done after
reading one market row a market instead of one level row a level.

THE ROWS (not compared; for whoever weighs storage): a PAGE is one row, key 18 bytes (the 8 of
the service, 1, the account 8, the page 1), value 1 byte and then each order in 8 to 61
bytes (only the bytes its numbers need; about 10 for an order just placed on a level nothing
filled, about 22 for one that was filled and paid). The ACCOUNT's row (key 17): its turn, up
to eight balances (12 bytes each; a ninth token's is a row of its own), the count of each
page (8 bytes, trailing zeros not stored), and, with two or more pages, the highest order id
of each page (8 bytes each), by which `cancel` and `claim` read only the page that can hold
the order. An order has no row of its own and no index row.
