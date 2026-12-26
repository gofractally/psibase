# `ex` (Rust service, package B): what the contract did not decide, and what the service does

The contract is `mocks/trade/build/` (`actions.md`, `service.schema`, `live.md`,
`tokens-contract.md`, `vectors/README.md`). This build follows change lists (1) to (10) for the
service `ex` and for the queries that `ex+1` can answer from `ex`'s own tables, and the index
service `ex+2` (trades, candles, pool points, a market's `last`, `prevClose`, `day`; its
tape by list (16): see "The index service"), and list (17)(i): a trade named
in every transfer of it. Since H2 (2026-12-18) it stands on step 3's token service: see "On the
real tokens of step 3".

The model's notes are `../model/CONTRACT-NOTES.md`; its numbers are cited as "model N". Where
both builds had to choose, they chose the same, and the shared vectors hold the choice.

## Readings shared with the model

1. **Memos** are constant plain words per kind of transfer (`data.w`): what a person reads in a
   wallet (model 1). `data` is one keyed pjson object, packed by the tree's coder (model 2).
   **`t`** (list (17)(i)): every transfer of an action that trades carries `t`, the `seq` its
   `traded` says, as a u64 member of `data` (`rules::Leg::t`). The number is taken ONCE, when
   the action is known to trade and before its first transfer (`rules::Run::trade`), so the
   legs made before the trade is summed already have it: a take's fills and payments; a
   crossing `placeLimit`'s fills, payments AND the placing of what rests; `enterPool`'s
   conversion and, with it, the entry's own transfers. A transfer of an action that does not
   trade has no `t` member (not `t: 0`).
2. **`insufficient funds`** is one read of SPOT(sender) per token before any transfer (model 3).
3. **`levels`** counts level legs that traded; a passed-over level (TS G1) counts toward the
   limit N7 but not in `levels` (model 4).
4. **A closed generation** keeps its `R` and `S` as they were at the close (`r0`, `s`); an order
   of a closed generation has left `min(floor(s * r0 / S), R)` (model 5).
5. **Order of transfers.** `claim`: PAID to SPOT, then (closed generation) LEVEL to SPOT, then
   the dust. `cancel`: LEVEL to SPOT first, then PAID to SPOT (model 7).
6. **`fault: due`** is tested in `cancel` and `cancelAll` too, since they pay what is claimable
   (model 8).
7. **`fault: spot`** is the refusal of S1's guard (model 9). No action asks for another
   account's spot row, so no chain test reaches it: `rules::tests` does, on the one function.
8. **E5** (dust to the pool) when the last order leaves ANY generation, open or closed, and the
   row is removed (list 12). A swept generation always sends one `levelChanged` with R 0, S 0,
   closed and its `acc` (list 13 iii). Generation numbers come from one counter a market
   (list 13 ii), kept in the market's POOL row (`next_g`): that row is the one an action already
   writes, where the market's own row has three secondary keys and is never written after
   `createMarket`. A level's head row exists only while the level has an open generation.
   `cancelAll`'s event bound is unchanged, 67: a generation sends one event an action whether
   it stays or is swept.
8a. **`px`** (lists 13, 14): the final fill's level (`math::px_of_grid`), or the pool after the
   trade, taken down by the model's own function (`ex_model::math::Px`, through
   `math::px_of_pool`; `ex` depends on `ex-model` without its default features, which has no
   dependency). For `enterPool`: the pool after the conversion and before the entry's amounts.
   Exponent range: a pool's `x` is from -84 to 21 and a grid price's from -86 to 42; i8 holds
   both. Hand figures: `math::tests::a_price_reached_in_its_one_form`.
9. **Check order**: `filled too little` before `nothing done` (model 13); `overflow` of a post
   only bid's quote before `insufficient funds` (model 14).
10. **Events** (lists 8 and 10). Within an action: 0, 1, 2 (generations in the order first
    touched), 4, 3, 6. (5, `balanceChanged`, is gone since H2: "On the real tokens of step 3".) `orderChanged` only for the sender's own
    order (model 16). `levelChanged` of a CLOSED generation carries its frozen `R` and `S`, is
    repeated when an order leaves it, and is not sent when the last order leaves and it is swept.
    `enterPool` emits `traded` when its conversion traded: `base` and `quote` are the
    conversion's, `poolBase` the base its pool legs moved.
11. **The most events of one action.** Every action but `cancelAll`: at most `max_levels + 6`.
    `cancelAll`: at most `2 * CANCEL_ALL_MAX + 3` = 67 (32 generations, 32 orders, the pool, two
    balances). Both stand as upper bounds and are no longer reached: without event 5 an action
    sends up to three fewer, `cancelAll` at most 65. The texts and the model's check
    (`model/tests/common/picture.rs`) were left at the larger figures.
12. **A cost beyond a u64** (quote plus fee of a take or of a standard order) is `insufficient
    funds`: the sum is only compared with a balance, never paid as one amount (TS A3; vector
    `rounding-grid-top`). The service answered `overflow` before the vector showed the model's
    reading; the model's is the contract's.
13. **`cancelAll` answers `CancelAllResult { cancelled: u32, more: bool }` and reads at most 65
    entries of one index (2026-12-19; the model's change, its commit d54388dc04, accepted by the
    coordinator: a DECLARED SHAPE of a stage 1 action changed, it answered the count).** It
    examines the first 64 (`math::CANCEL_ALL_EXAMINED`, twice the cancel limit) of the sender's
    orders of the market in the order of their ids: one seek of the index (owner, market, order
    id) and 64 entries and one more (`rules::Act::cancel_all` asks the world for 65;
    `chain.rs` `orders_of` takes that many of the range), however many orders the sender has.
    Of the 64 it cancels what may leave, lowest id first, until 32 are cancelled. `more`: an
    order of the sender's in the market lies beyond the last one it judged (past the 64, or past
    the one at which the 32 were reached). `nothing done` only when nothing was cancelled and
    `more` is false. IN STAGE 1 EVERY ORDER MAY LEAVE: it judges 32 and no further, `cancelled`
    is the count it answered before, and `more` says a 33rd was there. Two parts of the rule
    therefore have no state in stage 1 and are written as the model has them for stage 2, which
    reaches both (its vector `lend-leave-bound`): `{ 0, true }` (the `&& !more` of `nothing
    done`), and a difference between reading 65 entries and reading on (no answer shows a read
    where 32 leave wherever it stops). The bound is held where the rule asks the world
    (`rules::tests::cancel_all_asks_the_index_for_sixty_four_of_the_senders_orders_and_one`);
    the answer by `tests/src/direct.rs`, `cancel_all_answers_how_many_and_whether_more_remain`
    (exactly 32, and 33), and by the five vectors the model reprinted (`cancel-all`,
    `adv-time-crowd`, `paid-long-mixed`, `timeless-a-second-apart`, `timeless-ten-years-apart`),
    taken byte for byte from that commit. No transfer, event or row of any vector moved.

## Choices of this build for list (8)

- **`traded.seq`**: block number << 32 | the trade's number in its block, counted over the whole
  service in one row (`SeqTable`: the block and the next number), rewritten by each trade.
- **`traded.seq`** is taken before the action's first transfer since list (17)(i) (reading 1),
  and only by an action that trades: the numbers a block's trades get are unchanged.
- **E8 is removed** (H2 2026-12-18; it read SPOT(sender) once per token moved at the end of the
  action and sent `balanceChanged`). With it went the action `report` and `open`'s event:
  `open` sends no event now.
- **Indexes for the queries**: the pair index (lower token, higher token, fee) for `marketsOf`;
  (base, market) and (quote, market) for `sidePoolsOf`, merged by id (two seeks, not one index
  (token, market): the row is the market's own, so nothing extra is written at `createMarket`);
  the accepted-token row of a share token names its market for `sidePoolOf`; the book index
  holds only levels whose open generation has shares.

## Internal refusals the contract does not name

`fault: spot` (S1), `fault: book` (the book index names a level with no head or no generation),
`fault: generation` (an order's generation is missing). None is reachable on honest state.

## The token service as it is (facts the model's ledger did not have)

- **Precision is at most 8** (`Precision::new`). A share token of a base with more would be
  `overflow`; no such base can exist.
- **A token's total supply fits a u64** (`max issued supply exceeded`).
- **A token that may proxy anything cannot have given up recall, freeze and cancel**
  (`createWith` answers "a proxied token keeps take, freeze, cancel and issuer-sees-all"). So on
  this Tokens the `may_proxy` half of the listing rule (C3) is never the deciding test. It is
  kept (a later Tokens might allow it) and is tested by `chain::tests::the_listing_rule`, a unit
  test: no chain vector can reach it.
- **A frozen spot row of an unfreezable token** (A12) is made by freezing while the token is
  freezable and then giving freezing up (`setTokenConf`).
- **Denying a holder** needs a token that may proxy `accept`; such a token is refused at
  `open` by Tokens' own text and is `token not listable` at `createMarket`.
- **A wallet receives a stranger's transfer at once** only after `accept` AND `setState(token,
  1)`; otherwise it waits under its sender. `ex` pays only into SPOT rows (E6), which this does
  not touch.
- **Reads.** `getEscrow` answers the trustee and its sub-accounts, so `ex+1` reads the PAID
  and LEVEL rows itself. (`heldBy` of `tokens+1` lists only rows held for somebody else:
  not PAID or LEVEL.) `ex+1` no longer reads a SPOT row for anybody: a person's exchange
  balance is asked of the wallet (below).

## On the real tokens of step 3 (H2, 2026-12-18)

The tree is merged with `claude/tokens-wallet-live` and head. What the token service is there,
and what `ex` does with it:

- **`me.transfers` IS the token service's range read of the pair**, one call a request:
  `r_tokens::transfersIn(party = ex, token_id, counterparty = Some(the person), before, limit)`
  (`query-service/src/lib.rs`, `transfers`), its `last` and `more` handed on as `upTo` and
  `more`. Nothing of `ex` or `ex+2` stands in for it and no row is filtered here: finding one
  pair's transfers is the token service's index to keep. THE TOKEN SERVICE ANSWERS IT FROM THE
  PAIR'S CHAIN (since its step 3, merged here 2026-12-19): only the transfers of rows opened
  with `Terms::LINKS` are on a chain, a pair with no chain is answered an EMPTY page, and
  nothing is refused (`Tokens/query-service/src/lib.rs`, `transfersIn`; the refusal "<party>
  has not turned on its counterparty index" is gone). `ex` opens its rows without the bit, so
  on a chain `me.transfers` answers no row for a person who has transfers with the exchange
  (tested: `tests/src/join`, `fold`, `wire` and `walk`; OPEN, see LINKS below). The mock's
  token service does the same (`mock-backends`, `MockTokens::links`: a trustee named there is
  answered as if its rows were linked).
  A `limit` above 100 is 100 (Tokens' own clamp; `ex+1` passes the caller's).
- **WHAT THE HISTORY READ COSTS, with and without a pair index.** Without one, the only read
  of Tokens that answers is the party's own (`transfersIn(ex, token?, None, ..)`, by Tokens'
  index of an account's entries): every transfer of EVERY person with `ex`, newest first. One
  person's page would be a filter over everybody's legs, unbounded in what it walks for a page:
  a scan, and it is not done (the owner's rule). With a pair index a page is one walk of that
  pair's records, at most 100 a call, whoever else trades; its price is Tokens' to state (the
  contract's estimate was 8 more billed bytes a leg and a head row a pair, never measured).
- **THE COUNTERPARTY TERMS BIT EXISTS NOW AND IS NOT SET (3b is NOT DONE; OPEN, see LINKS
  below).** Tokens' terms have `LINKS` (0x08, `Tokens/core/src/lib.rs`, `terms`) beside 0x01,
  0x02, 0x04, 0x10, 0x20 and 0x40. `ex` opens SPOT 0x23, POOL and PAID 0x21, LEVEL 0x01 as
  before (and MARGIN, stage 2, is not opened by this build at all): none has the bit. It is
  stated when a row OPENS, and the rows opened before it cannot get it: terms are fixed at the
  opening. The places a row is opened, for whoever adds it: `rules::open` through `chain.rs`
  `open_row` (SPOT, by `setOrder`), and the first transfer into POOL, PAID and a LEVEL
  (`rules.rs`: `TERMS_POOL`, `TERMS_PAID`, `TERMS_LEVEL`, the terms each transfer states). The
  vectors state the rows' terms too (`"terms": 35`).
- **`open` still makes two calls** (`setOrder` on, then off: tokens-contract B3). Step 3 has
  the one-call form (B4: `setOrder(.., on = false, terms)` opens a row empty); the switch was
  not in this round and the two calls are accepted by the real service.
- **A PERSON'S BALANCE IS NOT `ex`'S TO SAY.** Removed, with no second path left: the action
  `report` (rule 13), event 5 `balanceChanged`, step E8, and `ex+1`'s `me.spot` and
  `me.opened` (asking for either answers "Unknown field"; `tests/src/direct.rs`). The plugin
  reads the row the token service holds through the wallet plugin's live `heldBy`
  (`client-plugin/CONTRACT-NOTES.md` 5). These are declared shapes (an action, an event, two
  query fields) and went because NO CHAIN RUNS `ex` YET; once one is meant to live, an action
  or event is no longer removed like this.
- WHAT THE MODEL'S EVENTS NO LONGER HOLD: the vectors compared a balance after each step
  through event 5. The balances are now held by each vector's `final.rows` (every row of the
  token service at the end), by the model's `sound()` after every step of the random stream,
  and in the join by the plugin's `balances` against the model's ledger at every step.
- A deposit and a withdrawal are the wallet's transfers, signed by the person: no action of
  `ex` but `open` is in them, and a withdrawal has none.

### LINKS: step 3 is merged, the bit is NOT set, and whether it is set is OPEN, with the owner (H6, 2026-12-19)

- Until Tokens' step 3 the token service refused the read of one pair's transfers ("<party> has not
  turned on its counterparty index"), and the history said so ("Not available", never "none": ui
  `components/account.tsx`, cli-view `model.rs`).
- With step 3 (merged here 2026-12-19) that refusal is gone: a pair that is not linked answers an EMPTY
  page. The pair read is switched on by a terms bit `LINKS` (8), which the trustee (`ex`) puts in the
  terms it already sets when a row opens (`setOrder` terms, the opening transfer's `terms`).
- `ex` DOES NOT SET IT. So today a person's history answers empty on a chain and the views say a false
  "none": an empty answer is, and stays, "none" (the views tell the two apart by whether the read
  failed, never by its words). The tests hold exactly this to the chain (`tests/src/join`: `fold`,
  `wire`, `walk`) and are red the day the rows are linked.
- What deciding it touches: the terms in `rules.rs` (and the model's), which every vector that names a
  row states; a row opened without the bit keeps a history that answers empty, so the bit is wanted from
  the first installed version of `ex` on a chain that is to live.
- Which transfers a chain would hold (read from `rules.rs` and Tokens' `link`, `core/src/actions.rs`):
  every transfer `ex` makes has the exchange and at most ONE person among its accounts, and whatever
  it pays to or takes from a person goes through that person's SPOT row (E6, S1). With the SPOT rows
  linked every such transfer is on the chain of (ex, that person), with ONE link; linking the rows `ex`
  holds for itself (POOL, LEVEL, PAID) adds no link and no line. The transfers between two rows of the
  exchange's own (a level's dust and the paid row's to the pool, a level's delivery to the pool in an
  entry) name no person and are on no chain either way.
- Its cost, as Tokens' owner told it on 2026-12-18 (billed bytes per transfer leg; `ex` pays): 316
  unlinked, 339 with one link on an existing pair, 443 with two, +51 for a new pair. (Being measured
  again, 2026-12-19.)

## The vector driver (`tests/src/driver.rs`)

- Tokens' own refusals have the model's names in the vectors (`NoDeposits`, `MayNotWithdraw`,
  `NotOpen`, `HolderRejected`, and `insufficient funds` of a `tokens.transfer`): for any expected
  text that is not one of `actions.md`'s, and for every `tokens.*` step, only "refused" is
  compared.
- Token numbers are mapped by name: the chain numbers tokens as they are made. A market's share
  token takes the vector's number from its `marketCreated`.
- The tester starts a new block, a second on, after every push (reads too). A step's block is at
  the vector's time (plus a fixed shift) or a few seconds later; `traded.time` must be that
  block's time. Nothing else reads time (T0).
- A vector marked `modelOnly` holds something the real Tokens does not make and is not played
  (the run names it). `seq` is compared as the README says: the trade's number in its block, and
  the block being the step's own.
- A vector token with `mayProxy != 0` is made with none of the three settings and with issuer-sees-all (see above).

## The queries (`ex+1`)

- GraphQL as Escrow's query service serves it (`serve_graphql`). `quote` and `entry` run
  `ex::rules` dry over a world that reads the chain and writes to memory.
- `quote` with `atLeast` is a market order (`take`); without, `placeLimit`. No funds are read:
  the public root reads no caller, so `refused` is never `insufficient funds`.
- `me.orders` lists every order the account still has, resting or closed and not yet claimed
  away (the vectors expect closed ones, `open: false`).
- `audit` pages by level: `first` is the most generations walked before the page ends at the end
  of a level; `summed` is the page's own; the cursor is `side.rank`.
- `marketsOf` (cursor: the fee) and `sidePoolsOf` (cursor: the market's id) are connections;
  `reach` is gone from the public root (`Quote.reach` stays).
- `me.transfers` is ONE `transfersIn` call of the token service ("On the real tokens of step
  3": refused by it today). `me.spot` and `me.opened` are gone. `ratePoints` is always empty
  (stage 2).

## The index service (`ex+2`, crate `ex-index`)

- `ex` hands ONE record per action that traded or changed a pool to `ex+2` with
  `psibase::index_event` (index thread 2; `service/src/index.rs` has the record, 74 bytes; it
  was 86 with event 3's `poolBase` and `levels`, which the index no longer keeps):
  the trade (event 3's `side`, `base`, `quote`, `fee`, `px` and `seq`), the pool as the action
  left it (X + FX, Y + FY, T), and the block's time as events 1 and 3 say it (list 11). `ex+2`
  reads no clock and no other service. The record names no account.
- Its tables are in the index thread's own database. `ex+1` reads them through the `db`
  service, which opens that database read only for the accounts of the same app
  (`packages/system/Db/src/Db.cpp`, "AN INDEX THREAD'S DATABASE, FROM OUTSIDE THE THREAD").
  FINDING, outside this package: `psibase::KvHandle::new` (rust/psibase_service) sends only the
  chain's databases to `db` and asks the node itself for an index thread's, which the node
  refuses an unprivileged service ("service may not open databases"); `ex+1` therefore calls
  `db.open` by name and imports the handle.
- A TRANSACTION reads the index ONE BLOCK LATE. A QUERY reads it as of the block it is
  answered at, like the service's own rows: the index of a block is part of that block's state
  (found 2026-12-19; held by the join, `tests/src/join/fold.rs`,
  `her_own_trade_is_in_her_history_as_of_its_own_block...`; the node's notes say the same,
  `rust/node/psinode-native/INDEX-THREADS.md`, "The block before, case by case"). These notes
  said "read one block late" of both.
- GONE FROM THE QUERIES (2026-12-19): `tradesAfter` and `indexBlock`. Both served the plugin's
  once-more ask after a load (live.md 2.4 as it was), which guarded against an index a block
  behind its query: a state a query is never in. With that ask gone nothing called either
  (not the plugin, the page or the terminal view), so both left `ex+1`, with `TradeTail`, the
  ring's `after` and `oldest` (`ex_index::tape`), and their tests.
- GONE WITH THEM, WHAT NOBODY READ (2026-12-19, its own commit):
  (1) `ex+2`'s HEAD ROW (the block of the last record taken, 16 bytes rewritten a record) and
  its table: no query read it once `indexBlock` was gone. The people's two tables took the
  numbers 4 and 5 (the table macro allows no gap).
  (2) `fee` in the ring's record, and `Trade.fee` in the queries. Searched, in all of this
  package and outside it: the plugin asked `trades` for `fee` and used it in one place only,
  the fee sums of the OPEN pool point, which it makes from trades it HEARS (event 3's own
  `fee`), never from a row of the tape; the shape the plugin gives its views for a trade
  (`client-plugin/api/src/live.rs`) never had a fee, so the page, its dummy and the terminal
  view could not show one; the tests that read it held it equal to event 3's.
  STAYS: event 3's `fee`; the hand-over record's `fee`, from which `ex+2` makes the pool
  points' fee sums and the taker's own line; `fee` of a person's line (`me.history`).
  The ring's record went from 42 bytes to 34 and N from 194 to 240 (the next section).
- NO QUERY SCANS. The tape is ONE row a market, read by its key (the next section). Every
  other list is one seek and a run of rows in key order, and everything is bounded per market.
  Bytes are key plus packed value, measured (the lines `MEASURE` of `tests/src/indexed.rs`):

  | Query | Index (key) | Kept per market | Cost of a trade |
  |---|---|---|---|
  | `trades` | tape (market) | 1 row: a ring of the newest 240 trades | the row put back, 8,189 bytes (key 15 + value 8,174), one record of it changed |
  | `candles`, `Market.day` | candles (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 84 bytes rewritten: 504 |
  | `poolPoints` | points (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 76 bytes rewritten: 456 |
  | `Market.last`, `prevClose`, `indexed` | markets (market) | 1 row | 111 bytes rewritten |

  A trade: 14 rows written, 9,260 bytes (16 rows and 9,383 bytes with the taker's own head
  and line row, "A person's own lines"); none of them is a new row but the ring at a market's
  first trade, and a candle and a point when an interval starts (160 bytes an interval, until
  its 1,440 are there). A pool change without a trade: 7 rows, 567 bytes. A market at its
  bounds holds 17,282 rows, 1,390,700 bytes (1.39 MB), whatever is traded. The service's own
  cost per trade besides: the 91 bytes of the record in the block (74 before it named its
  sender, their line and the order) and one row (the seq counter, list 8).
- `Px` packs to 6 bytes in pssz as a member struct (list 14 says 5: `m` 4 and `x` 1; the sixth
  is the packing's, for a struct inside a struct). The ring's own price (`TapePx`) is a
  fixed-layout record and packs to the 5.

### The tape is one row (list (16) iii)

The owner: "we only need to keep the matched trade history for however many records we can pack
in 8kb circular buffer in a single row in the DB".

- THE ROW (`index-service/src/lib.rs` `TapeRow`, `index-service/src/tape.rs`), all of it pssz by
  psio's derives, nothing packed by hand:

  ```
  TapeRow   { market: u32, written: u64, ring: [TapeTrade; 240] }                 8,174 bytes
  TapeTrade { seq: u64, time: u32, side: u8, base: u64, quote: u64, px: TapePx }     34 bytes
  TapePx    { m: u32, x: i8 }                                                          5 bytes
  ```

  `TapeTrade` and `TapePx` are fixed-layout records (`definition_will_not_change`: a record's
  bytes are its fields' and nothing else, 8 + 4 + 1 + 8 + 8 + 5 = 34), and an array of them
  is its records one after another. The row is an ordinary table row (an extensible record: a
  2-byte header, then 4 + 8 + 240 x 34). So the value is 8,174 bytes WHATEVER it holds: the
  size is exact, not a bound, and no test has to search for a worst content. Under its key
  (15 bytes) the row is 8,189.
- N = 240 (`tape::TAPE`), the most records for which the packed value is at most 8,192 bytes
  (`tape::ROW_BOUND`): a 241st would make it 8,208. The six fields cannot be under 34 bytes
  as fixed-size fields, and 241 x 34 = 8,194 is over the bound by itself: no row of any shape
  holds a 241st. (While a record held the trade's `fee` it was 42 bytes and N was 194, the row
  8,162: "GONE WITH THEM" above.)
- THE RING: `written` counts the market's trades ever written, and trade k (from 0) lies in slot
  `k mod 240`. The row has all its slots from the market's first trade (the unused ones are
  zero records), so it never changes size, and a trade's work is the same at the first wrap
  and the thousandth.
- A TRADE WRITES IN PLACE: `ex+2` reads the row's bytes, overwrites one 34-byte record and the
  count through psio's mutable view (`PsszMutView`; pssz-spec section 17: a fixed-size value
  overwritten in place leaves the bytes canonical), and puts the bytes back. No other record is
  unpacked or packed. The row is still put back WHOLE: the service's `kv_put` takes a value, not
  a part of one. That is the ring's cost (the table under "Before and after").
- THE ROW IS MADE BY A MARKET'S FIRST TRADE, whole (`TapeRow::empty`, packed once by the
  coder). The other choice, with the market (its first record is the pool `createMarket`
  makes), would put 8 KB under every market made, traded or not, and `createMarket` has no fee
  of its own in stage 1. A market that never trades holds no ring; `trades` of it is empty.
- TABLE 0: the ring took the number of the table it replaces (`TradeTable`, one row a trade,
  key (market, seq)): the table macro allows no gap in the numbers. On a chain that ran the old
  index, the old rows would lie on under table 0 as dead rows (the ring's key, a market alone,
  is the key of none of them, and nothing walks the table); whoever upgrades such a chain
  removes them. No chain is meant to live with Ex yet.
- REMOVED: `TradeTable` and `TradeRow` (one row a trade) with the removal of the oldest;
  `TRADES_KEPT` (500); `MarketRow.trades` (the count of the rows); `Trade.poolBase` and
  `Trade.levels` in the queries, and the same two fields of the hand-over record (event 3
  keeps both). Nothing else is kept per trade anywhere: candles, points, `last`, `prevClose`,
  `day`, `handed` and `done` are as they were.
- THE QUERY READS ONE ROW: the market's ring by its key, 8,174 bytes of value under 15 of
  key: no seek and no run.
  `trades(market, last, before)`: the ring's records under `before`, newest first, at most
  `last` and at most 100; a page older than the ring's oldest record is empty.
  (`tradesAfter(market, after)`, with its `known` and `more`, is gone: see "GONE FROM THE
  QUERIES" above.)
- WHAT FOLLOWED outside the two services: `MockEx` (`mock-backends/src/ex.rs`, the stand-in of
  the plugin's and the terminal view's tests) keeps 240 (`TAPE_KEPT`, a copy by hand of
  `tape::TAPE`, held equal by the join, `tests/src/join/wire.rs`; the page's dummy has the
  same copy, held by `ui/src/hooks-dummy.test.ts`), and a trade row without `fee`, `poolBase`
  and `levels`. The plugin's wire type for a trade never read the
  two fields. The picture's own 500 (`client-plugin/src/picture.rs`) stays: it is the device's
  bound on what it has heard, which live.md 5 calls its own; only its comment said the node
  keeps as many. The shared vectors and the model hold events, not index rows: unchanged.
- BEFORE AND AFTER, the tape of 500 rows as built (1def3618d1) and the ring AS IT WAS FIRST
  BUILT (194 records of 42 bytes, `ex+2`'s head row written, the record without its sender).
  Now (the table above): 14 rows and 9,260 bytes a trade, the ring's row 8,189, a market at
  its bounds 1,390,700 bytes, the record 91 bytes.

  | | One row a trade, 500 kept | The ring, as first built |
  |---|---|---|
  | Rows written by a trade | 15 | 15 |
  | Rows removed by a trade, at most | 13 | 12 |
  | Bytes written by a trade | 1,175 (the trade's row: 84) | 9,264 (the ring's row: 8,177) |
  | Rows a trade adds once a market's lists are full | 1, and 1 removed | 0 |
  | A market's rows at its bounds | 17,781 | 17,282 |
  | A market's largest size | 1,424,515 bytes (1.42 MB) | 1,390,688 bytes (1.39 MB) |
  | The record handed over, in the block | 86 bytes | 74 bytes |
  | The worst record, gas (limit 1,000,000) | 691,250 | 678,750 |

  The ring writes 8 KB a trade where the row wrote 84 bytes: 7.9 times the bytes of a trade's
  indexing. What it buys is one row a market for the tape, read and written by its key: no
  seek, no run, no removal, and 499 rows fewer a market. (The left column is the old tape's
  measured rows with the market row as it was built, 115 bytes: the 111 measured now and the 4
  of the count of trades. These notes said 1,167 bytes a trade and a market row of 107 before:
  figures from before the count of records went into that row.)

- THE TESTS (`tests/src/indexed.rs`), each with the planted faults that turn it red
  (`build/runs/faults.py` plants one at a time in `ex+2` or `ex+1` and runs that one test;
  the first four need no chain and run on the service's own functions):
  - `the_ring_row_is_the_most_records_that_fit_in_8192_bytes`: N one too many (241, "the row is
    8208 bytes"); N one too few (239, "has room for one more record").
  - `the_ring_holds_exactly_the_newest_trades_in_order` (N - 1, N, N + 1 and 3N + 5 trades): a
    trade written one slot on; the wrap overwriting the newest; the count not raised.
  - `a_page_of_trades_goes_back_across_the_wrap`: the order reversed; `before` taken as "up to
    and with".
  - `the_tape_the_candles_and_the_points_are_what_was_traded` (a chain; every row against event
    3's own fields): a record's `base` and `quote` swapped; a buy's fee left out of its
    point's sum (the fee is in no record of the ring now); the block's time left out; the ring
    put under another market's key; the ring started again by every trade; `trades` without
    its `before`.
  - `only_the_newest_trades_candles_and_points_are_kept` (a chain; the stored row's bytes after
    1, N - 1, N and N + 1 trades, and the ring after 1,445): a page of more than 100; the gas
    limit under the worst record (a).
  - `a_markets_first_trade_makes_its_ring_when_its_points_are_full` (a chain): the gas limit
    under record (b).

### Public events name nobody (list (16) iv)

- Held by construction, not by a test. The types of events 0, 1, 2, 3 and 6
  (`service/src/lib.rs`, `mod ui`: `MarketCreated`, `PoolChanged`, `LevelChanged`, `Traded`,
  `ConfigChanged`) have no field of an account, and `emit` (`service/src/chain.rs`) sends
  those five to `Audience::Public` and the one that carries `account` (4 `OrderChanged`; 5
  `BalanceChanged` was the other and is gone) to `Audience::of(&[that account])` and nobody
  else. Read as built for
  list (16); nothing had to change.
- The rule from here on: no change may add an account to one of the five. No test stands for
  it: a test that the types lack a field could go red only from a change of the interface,
  which is the very thing the rule is about. It is a rule for whoever changes `mod ui`.
- The tape names nobody either: the ring's record holds no account. THE HAND-OVER RECORD DOES
  SINCE 2026-12-19: it names its sender (the sender of the transaction it is in, and nobody
  else), for the sender's own line, and only `ex+2`'s writer reads it ("A person's own
  lines", below).

### Can a record be lost? (the hand-over to `ex+2`)

- WHAT HAPPENS WHEN AN INDEX CALL FAILS, as the node is built (INDEX-THREADS.md, "How an event
  fails"): the event's writes are undone, the node keeps a row in its table of failed events
  for an hour (read by privileged services only), and THE BLOCK GOES ON: the trade stays done.
  An index service on thread 2 cannot refuse the action that made the record; only the
  hand-over call itself can (`indexEvent` is refused inside the transaction when the node will
  not take the request, and then the whole action is refused).
- So it is made impossible by construction, not caught afterwards:
  1. The work of one record is FIXED: one market row read and, for a trade, the market's ring
     row (8,174 bytes from its first trade on); where the record carries the sender's line,
     their head read; at most 16 rows written and 12 removed, every key and value of a fixed
     size. Nothing a trader chooses adds work: not the levels crossed, not amounts, not the
     market, not the time, not how many trades the ring holds (one record is overwritten where
     it lies), not how many lines the sender has (one row is put where it lies). A record only
     selects among the branches (trade, pool change or a line alone; the market's first trade
     or a later one; candle and point of each interval new or there; each list full or not;
     the sender's first line or a later one).
  2. The WORST record takes the dearest branch of each, and there are two to measure, because
     a market's first trade cannot have a list of candles to trim:
     (a) a trade that starts a new candle and a new point in all six intervals with all twelve
     lists full: 14 rows written (16 with the taker's head and line row), 12 removed, the ring
     written in place;
     (b) a market's FIRST trade, which packs the ring row whole, with its six lists of points
     full (pool changes only, before): 14 rows written (16 likewise), 6 removed.
     MEASURED by bisection on the stated gas (`build/runs/gas2.txt`), with the ring, the
     91-byte record and the taker's own line (bob takes every trade of the test, so in (a) his
     line goes over his oldest, and (b) is also his first line). LAST ON 2026-12-20, at the
     merge with head 9a13cbc66c, with the writer as it is (no head row of `ex+2`'s own, the
     ring's record without its fee, the pool's lines): (a) recorded at 707,031 gas, lost at
     706,250; (b) recorded at 655,781, lost at 654,765. On 2026-12-19, when a record still
     wrote `ex+2`'s own head row (one row more, 16 bytes) and the ring's row was 12 bytes
     shorter, they were 722,500 (lost at 721,250) and 662,890 (lost at 662,031); before the
     line (the 74-byte record) 678,750 and 615,078; with one row a trade (500 kept) the
     worst was (a) at 691,250. (A pool change is cheaper than either: no candle, no ring. A
     record handed for a line alone is measured below, "A person's own lines".)
  3. `ex` states 1,000,000 gas a record (`index::GAS`), as before the ring. THE RULE FOR A
     LIMIT: the measured worst leaves at least a quarter of the limit unused. Here it leaves
     29.3% (the limit is the measured worst and 41%). The margin is for the compiled code,
     the only thing the count depends on: another compiler or library version moves it; no
     data does.
  4. The test `only_the_newest_trades_candles_and_points_are_kept` runs (a) five times (1,445
     trades a day apart) and fails if one is missing from the ring, the candles or the points;
     `a_markets_first_trade_makes_its_ring_when_its_points_are_full` runs (b). Each is red
     with the limit at the figure where its record is lost (the bisection's own runs,
     `build/runs/gas.txt`). A rebuild that passes the limit therefore fails the suite before
     it ships.
  5. The other ways an event fails (no code, a trap, an abort, a refused host call) are in
     `ex+2`'s own code and not reachable by a record `ex` makes: it aborts only for a record
     that is not `ex`'s or does not unpack, sums saturate, and it calls nothing but its tables.
- What grows with something an attacker controls: NOTHING in a record's work. What an attacker
  does control is how many records there are (one per action that trades, changes a pool or
  pays its sender proceeds, each stating its gas), how many markets exist (1.39 MB each at
  most, made by `createMarket`, which has no fee of its own in stage 1; the ring's 8 KB of it
  only once the market has traded), and how many accounts take or are paid (12,912 bytes each
  at most: "A person's own lines"). WHO IS BILLED for the gas a record states and for the
  rows it leaves is said there too: on this head, nobody. (These notes said "billed its
  stated gas to the sender": that is the design, not what the node and the services do yet.)
- THE CHECK THAT SHOWS A LOSS (built): `ex` counts the records it hands over, per market
  (`PoolRow.handed`; not the seq counter, which is one number for the service and counts
  trades only), and `ex+2` counts the records it indexed (`MarketRow.records`). The query
  `public { indexed(market: N) { handed done } }` gives both: two row reads, as of the block
  the query is answered at. The two are equal unless a record was lost, and they then stay
  apart for good. (These notes said `done` is a block behind right after an action: it is not,
  for a query; see "A TRANSACTION reads the index ONE BLOCK LATE" above.)
  COST: 8 bytes in the market's pool row, which every action that hands a record over already
  writes, and 8 bytes in `ex+2`'s market row, which every record already rewrites: no new row
  and no new write. Tests: the worst-record test asks it first (1,446 handed, 1,446 done), and
  with the gas limit planted too low it is that line that fails ("records were lost").
- `prevClose`: the `px` of the last trade before the day of the newest one, or, when nothing
  has traded today, of the newest one. `day`: the D1 candle of today, null without one.
- Lists 13 and 14: `last`, `prevClose` and a candle's open, high, low, close are the trade's
  `px` (`Px { m, x }`, compared by `x` then `m`); every trade sets them. List 12's rule for
  small trades is withdrawn and nothing of it is left.
- An `index` call that is not from the node for `ex` (anybody may push the action in a
  transaction) writes to the service's chain rows, which no query reads; a request to the index
  thread by another service is refused ("not ex"). The second is not tested: it needs another
  service that emits.

### A person's own lines: the history (`ex+2` tables 5 and 6; 2026-12-19)

- WHAT IS KEPT. For each account that ever took or was paid: ONE HEAD ROW (`PersonTable`, key the
  account: how many lines it ever wrote) and ONE ROW A LINE (`LineTable`, key (account, slot),
  slot = the line's number mod 148): the account's newest 148 lines (`ex_index::person::LINES`,
  the one place that says how many). A line is one of two things (four since 2026-12-20: "A
  pool entered or left is a line", below) the account itself did that no
  row of `ex` keeps: it traded as the TAKER (a take; a placing that traded: the trade's own
  figures as on the tape, and the order the placing left resting), or proceeds of its orders
  were PAID to it (a claim, a cancel, a `cancelAll`: what was paid of each token; the one order,
  or none for the sums of a `cancelAll`). NO LINE for a placing that only rests, for a cancel or
  a `cancelAll` that pays no proceeds (what a cancel gives back unfilled is no proceeds), and
  NONE FOR A MAKER'S FILL: what an order was filled for is its own row (`remaining`,
  `claimable`), and the single fills of a resting order are kept by nobody.
- WHAT WRITES IT: the record the account's OWN action hands over, and nothing else. The record
  gained `sender`, `line` (0 none, 1 took, 2 paid) and `order`: 91 bytes in the block, was 74.
  An action that paid proceeds and changed nothing the index keeps of the market hands a record
  of a kind of its own (`PAID`); before, it handed none. So a claim, and a cancel or a
  `cancelAll` that pays proceeds, now put 91 bytes in the block and state `index::GAS_PAID`,
  where they put 0 and stated nothing. A cancel that pays nothing still hands nothing.
  `PoolRow.handed` counts these records as it counts the others, so `indexed { handed done }`
  shows a lost one.
- WHO IS NAMED WHERE. The five public events and the tape row name nobody. The record that
  names an account is read only by `ex+2`'s own writer (`index`): no query, event or table of
  `ex` or `ex+1` gives a record, and it names nobody but the sender of the transaction it is in.
  The person's rows are answered only under `me` to that person: `me(user)` refuses unless the
  request's user is `user`, `history` takes no account, and nothing under `public` reads tables
  5 and 6. Test: `me(user: "alice") { history }` asked by bob, and with no session, is
  "permission denied" (`a_persons_lines_are_their_own_takes_and_their_orders_payouts`).
- THE READ: `me(user) { history(last, before) }`, newest first, at most `last` and at most 100;
  `before`: a line's `n` (its number among the account's lines, from 0), for the page of older
  ones; empty under the oldest line held. It reads the head by its key, then the page's line
  rows by a range of their keys (two ranges where the page lies across the wrap), each cut to
  the rows asked for: for `last: 20`, 1 head row and 20 line rows, and one row of `ex` for each
  market the lines name (its tokens). No scan, and no row that is not answered. The answer does
  not show the layout: keeping another number of lines is an upgrade of `ex+2` with its rows.
- THE BYTES, measured in the index thread's database, keys and values
  (`a_persons_first_line_adds_their_head_and_one_row`,
  `a_persons_newest_lines_are_held_and_read_across_the_wrap`): the head 36 (key 19 + value 17);
  a line row 87 (key 21 + value 66: the row holds its key, as every table row does; the line
  itself is 55). A person holds 123 bytes at one line and 12,912 at 148, AND NEVER MORE (held at
  149, 153, 178 and 1,445 lines). WHAT A RECORD ADDS FOLLOWS USE: at most 123 bytes (a person's
  first line, with their head), then 87 a line up to their 148th, then 0 (a row is replaced).
  123 bytes is the disk reserve `ex` will state for a record when index billing exists.
- WHO PAYS FOR THESE ROWS. TODAY NOBODY: a write to an index thread's database is not charged
  to anyone (`rust/node/psinode-native/src/db_mode.rs`, `get_db_write`: `Events1..3` are
  `chargeable: false`), and the gas `ex` states for a record is summed by the node
  (`indexGasStated`) and read by no service (`INDEX-THREADS.md` rule 5 and point 17: the node's
  open item). THE DESIGN (`psibase/index-billing.md` PB-I4, PB-I12) charges the transaction of
  the SENDER for the gas stated and for the bytes the index in fact added, against a reserve
  stated with the event. Neither today nor then does `ex` or `ex+2` pay for a person's rows.
  THESE ARE THE FIRST ROWS OF `ex+2` THAT GROW WITH THE NUMBER OF ACCOUNTS and not with the
  number of markets (the tape, the candles and the points are bounded per market): until index
  billing is built, each account that takes or is paid once leaves 123 bytes on every node, and
  up to 12,912 if it goes on, paid by nobody. A record adds at most one line and, once, the
  head.
- THE GAS, measured by bisection on the stated figure (`build/runs/gas2.txt`; last on
  2026-12-20, at the merge with head 9a13cbc66c, with the writer as it is), the record of 91
  bytes and the sender's line with it:
  (a) the worst record (a trade that starts a new candle and a new point in all six intervals
  with all twelve lists full, the tape's ring and the taker's lines wrapping): recorded at
  707,031, lost at 706,250 (722,500 on 2026-12-19, when a record still wrote `ex+2`'s own
  head row; 678,750 before the line);
  (b) a market's first trade with its six lists of points full, which is also the taker's first
  line: recorded at 655,781, lost at 654,765 (662,890 on 2026-12-19; 615,078 before the line);
  (c) a record of kind `PAID` (the market's row, the head, one line row): a person's first
  line recorded at 85,156, lost at 85,000; every line of a person up to one that takes the
  place of their oldest (149 payouts) recorded at 85,625, lost at 85,468 (100,156 and 100,625
  on 2026-12-19, with `ex+2`'s own head row).
  (a) and both of (c) are each about 15,000 under their figure of the day before, which is
  what one row put less a record would save; between the two measures lie that change, the
  ring's record without its fee, the pool's lines and the trains head took since, and they
  were not measured apart.
  The work of a line is the same for a person's first and for every later one (the head read,
  one row put, the head put): it does not depend on 148 or on what the person holds.
  THE RULE FOR A LIMIT: the measured worst leaves at least a quarter of the limit unused.
  `index::GAS` stays 1,000,000: (a) leaves 29.3% of it unused. `index::GAS_PAID` stays 140,000
  (set when (c) was 100,625): (c) leaves 38.8% of it unused. A claim's sender states 140,000
  gas where it stated none (a record of this kind would otherwise state 1,000,000).
- THE TESTS (`tests/src/lines.rs`; the bounds test in `tests/src/indexed.rs`, where bob takes
  all 1,445 trades), each with the planted faults that turn it red:
  - `a_persons_lines_are_their_own_takes_and_their_orders_payouts` (a chain; every figure
    against the action's own answer and the order's own row): the line written under the
    MAKER's account; a payout line for a cancel that paid nothing ("a cancel that paid nothing
    handed a record"); the order a placing left resting not named; a `cancelAll`'s proceeds
    not summed; a record of kind `PAID` not counted in `handed`; a line's base and quote
    swapped; `me` answered to anybody (the read of alice's lines by bob is then answered).
  - `a_persons_first_line_adds_their_head_and_one_row` (a chain; the rows and bytes of the
    index thread's database): more rows than the line's own made at a person's first line.
  - `a_persons_newest_lines_are_held_and_read_across_the_wrap` (a chain; 1, 2, 147, 148, 149,
    153 and 178 lines: the rows held, the whole answer page after page, a page of 20 from the
    top and under a cursor, across the wrap): the slot not wrapped (149 rows after 149
    lines); the read begun at slot 0; the second run answered before the first; `before`
    taken as "up to and with"; a run's rows not all read; the page answered oldest first.
  - `a_page_reads_the_slots_of_its_lines_and_no_other` (no chain; `person::page` over 9 counts
    of lines, 7 cursors and 6 page sizes): the first four of those, and a run that reads a row
    more than was asked.
  - `a_payout_alone_writes_a_persons_first_line`,
    `a_payout_alone_writes_a_line_over_a_persons_oldest` (a chain; 1 and 149 payouts, each a
    record of its own): `GAS_PAID` under the measured cost ("records were lost": at 100,000
    when it was planted on 2026-12-19; since the measure of 2026-12-20 the two lose their
    records at 85,000 and at 85,468, and 100,000 would pass).
  - `only_the_newest_trades_candles_and_points_are_kept` and
    `a_markets_first_trade_makes_its_ring_when_its_points_are_full`: `GAS` under (a) and
    under (b) ("records were lost").
- NOT TESTED, and why: that no timer reads the history (nothing can show the absence of one;
  where the reads are made is in the plugin's notes); that the five public events carry no
  account (a rule for whoever changes `mod ui`, as above).

### A pool entered or left is a line (2026-12-20)

Ordered by the coordinator (list of 20 Dec): `LINE_ENTERED = 3`, `LINE_EXITED = 4`, a trailing
`pooled` on the record, `ex+2`'s writer, `ex+1`'s kinds. A third and a fourth thing the account
itself did that no row of `ex` keeps: it ENTERED a market's pool, it LEFT one.

- WHAT THE LINE SAYS: what was POOLED, of each token, and nothing else (`time`, `market`,
  `base`, `quote`; `seq`, `side`, `px`, `fee` and `order` are 0). ENTERED: what went into the
  pool's rows for the shares (the action's own answer, `paidIn`). EXITED: what the shares were
  paid out of the pool (what arrives in the leaver's balance). The line's own 55 bytes are as
  they were: `kind` took two more values, no field was added, so no row of `ex+2` changes shape.
- TWO CHOICES OF OURS, to be confirmed or turned:
  1. AN ENTRY'S FIGURE IS WHAT WAS PAID IN FOR THE SHARES, not what the person's balance moved
     by. An entry with one token sells about half of it to the pool first: the balance of the
     token given falls by all of it, and the line says about half of it and the other token
     beside it (2,000,000 of base given: the line says about 1,000,000 base and the quote the
     other half bought). The two differ by the conversion, which is a trade on the tape; its
     fee is in the entry's answer and in no line. The other choice (the net movement of each
     token) would say a figure the pool never got and would hide the half that was converted.
  2. `createMarket` LEAVES AN ENTERED LINE of the maker, with the two amounts it put in: the
     creation is the pool's first entry (the dummy has always shown it so). Taking it out is
     one expression in `rules::create_market`.
- WHAT WRITES IT: the record the action hands anyway (`createMarket`, `enterPool`,
  `enterInProportion`, `exitPool` each change the pool and so always handed one). The record
  gained ONE field, its last: `pooled: Option<Pooled { base, quote }>`, present with
  `LINE_ENTERED` and `LINE_EXITED` and with no other line. A record without it is the 91 bytes
  it always was (pssz leaves a trailing absent optional out); with it the record is 109 bytes
  and names its sender, as a take's does. No new record, no new kind of record, no new gas figure stated.
  AN ENTRY THAT CONVERTED hands ONE record of kind `TRADED`: the trade's own figures for the
  tape and the candles, as before, and `line = LINE_ENTERED` with `pooled` for the line. `ex+2`
  writes the line from `pooled` alone.
- THE WRITER (`ex+2`, `index`) refuses ("not a record") a pool line without `pooled`, `pooled`
  with any other line, and a line over 4.
- THE READ: `ex+1`'s `LineKind` has `ENTERED` and `EXITED`; nothing else of `me.history`
  changed (same rows, same range reads, answered to the person alone).
- WHO IS NAMED WHERE is unchanged: the five public events and the tape name nobody; the records
  of a creation, an entry and an exit now name their sender, whom the block already names as
  the action's sender, and only `ex+2`'s writer reads a record.
- THE COST. Each creation, entry and exit now also writes the sender's line: the head read, one
  line row put, the head put (87 bytes a line up to the person's 148th, 36 once for the head,
  then 0), as a take's record does. These records state `index::GAS` (1,000,000) as before.
  A pool change without a trade wrote 7 rows, 567 bytes; an entry or an exit now writes 9, 690.
  MEASURED AGAIN WITH THE POOL'S LINES (2026-12-20, `build/runs/gas2.txt`; the figures are
  under "A person's own lines", THE GAS): the two dearest records are still trades with the
  sender's line, recorded at 707,031 and at 655,781 of the 1,000,000 stated. The second is the
  test of 1,445 exits (`a_markets_first_trade_makes_its_ring_when_its_points_are_full`), each
  of which now writes a line and is recorded. NOT MEASURED BY ITSELF: an entry's or an exit's
  own record. An entry's conversion at full lists does a trade's work and reads 18 bytes more
  (`pooled`); no test bisects the gas on such a record.
- THE TESTS (`tests/src/lines.rs`), each red under the planted faults named:
  - `a_pool_entered_or_left_is_a_line_of_what_was_pooled` (a chain: a creation; an entry in
    proportion; an entry with base alone, whose conversion is on the tape by the one record;
    `enterInProportion`; an exit; the rows as `ex+2` holds them): the entry leaving no line;
    the exit leaving none; the creation leaving none; the entry's line saying what was given;
    an entry that converted leaving no line; the exit's tokens swapped; the pool line written
    from the trade's figures; the pool line keeping the trade's seq and fee; an exit answered
    as an entry; an entry answered as a payout.
  - `the_writer_takes_what_was_pooled_with_a_pool_line_and_with_no_other` (a chain; the action
    pushed in a transaction with twelve records): a pool line without `pooled` taken;
    `pooled` taken with another line; a line of 5 taken; `pooled` not the record's last
    field (the record without it is then 92 bytes, not 91).
  - `a_persons_lines_are_their_own_takes_and_their_orders_payouts` now begins with the maker's
    creation line; `join::walk` holds the service and the mock to the same lines, kinds
    included (the mock's creation leaving no line turns it red).

## Rule 8's last line: an order that is paid stands at its level's figure (2026-12-19)

- THE FAULT (found 2026-12-19 by the stage 2 model's play; stage 1 actions only). `claim` and
  `cancel` worked out what an order had earned SINCE IT JOINED, `floor(s * (acc - acc0) / 2^64)`,
  and took off `taken`, what it had been paid so far. That first figure passes a u64 honestly. A
  take was ACCEPTED after which it did not fit; from then on `claim` and `cancel` of that order
  were `overflow` for good, and its proceeds and what it still offered could not leave.
- THE PLAY (vector `claim-past-u64-ask`; base precision 0, quote precision 8; P = the grid's top,
  (1023, 54) = 18,428,729,675,200,069,632 quote atoms a base atom; fee 100 ppm; the pool 1,000,000
  and 1,000,000):
  1. mallory rests an ask of 3 atoms at P: R 3, S 3.
  2. bob buys 1,000,000: 999,999 from the pool (all but its last atom: N6 as of 2026-12-19) and
     ONE atom at the level for P. `acc` = floor(P * 2^64 / 3) = 113,316,686,640,664,078,165,049,551,888,899,375,104.
  3. mallory claims: P.
  4. The quote goes back to bob: three transfers of Tokens of 18,428,730,774,711,697,408 (2^40 + P),
     her spot row to her wallet, her wallet to bob's, bob's wallet to his spot row.
  5. mallory rests a second ask of 1 atom at P: it joins with floor(1 * 3 / 2) = 1 share: R 3, S 4.
  6. bob buys 1: ACCEPTED, P more. `acc` = 198,304,201,621,162,136,788,836,715,805,573,906,432.
     Order 1 (3 shares) has earned P + 3 P / 4 = 1.75 P since it joined: about 3.2 * 10^19, over
     u64::MAX. Before: `claim(1)` and `cancel(1)` `overflow`; order 2 paid P / 4; 3 P / 4 held for
     good with order 1's part of the two atoms still resting.
  NOW: `claim(1)` pays 3 * (P / 4) = 13,821,547,256,400,052,224; `claim(2)` pays P / 4 =
  4,607,182,418,800,017,408; `cancel(1)` gives back 1 atom (floor(3 * 2 / 4)) and `cancel(2)` the
  other; nothing stays unclaimed.
- THE RULE NOW. An order that is PAID (a claim or a cancel) stands at its level's `acc` from then
  on: its `acc0` is rewritten. What `order_figures` works out is `floor(s * (acc - acc0) / 2^64)`
  and nothing is taken off: only what the order earned since it joined or was last paid. That is
  its part of fills still held in the generation's `due`, which Tokens' supply bounds, so it fits
  a u64: no fill, no claim and no cancel is refused for it. (`order_figures` still answers
  `overflow` where the figure would not fit; no play reaches it.) A claim that would pay nothing
  is `nothing done` as before and writes nothing, so the part of an atom an order has earned goes
  on adding up. An order that LEAVES says the level's `acc` in its last event, paid or not.
- NOT the two other shapes. Refusing the ASK at placing where the quote of its amount does not
  fit (as a bid is checked) does not bound the figure: shares are rounded down at a join, so in
  the play order 1 holds 3 of 4 shares over 3 atoms (2.25 atoms where it had 2). Refusing the
  FILL where `floor(S * acc / 2^64)` would not fit makes a wall at an ordinary price: that figure
  is what the generation would have been paid had today's shares stood through every fill, and
  each join multiplies it (A4 lets a generation be joined while S <= 65,536 * R).
- `taken` IS GONE from the order row (table 7), from `orderChanged`, from `me.orders` and from the
  plugin's picture: nothing subtracts it and it would be 0 in every row. Stage 1 has not landed
  and no chain that is meant to live holds `ex`, so the shape was still free (asked and answered,
  2026-12-19). BYTES, measured (`MEASURE` lines of `only_an_orders_owner_cancels_or_claims_it`):
  an order's row is 82 bytes, key 19 + value 63, where the value was 71 (90); `orderChanged` is
  63 bytes where it was 71. (The old shapes were packed beside the new ones once, for the figure.)
  `acc0` keeps its name: the level's figure when the order joined or was last paid.
- WHAT A PERSON SEES is unchanged: `remaining` and `claimable` mean what they meant. No answer
  says "paid so far" or "sold so far": the row holds no size and no sum. A payout's sum is in its
  transfer's data and in the person's history line (the record of the action that paid).
- THE COST. Each payment is rounded down once, so n payments of one order can come to less than
  one payment would, by under one atom a payment. That dust stays in the generation's `due` and
  goes to the pot with its last order (E5), as the rounding dust did before. Three vectors moved,
  by an atom a payment (before -> now):
  - `claim-partial`: bob's last claim 820 -> 819; the dust to the pot 1 -> 2.
  - `claim-two-generations`: dave's last claim 250,313 -> 250,312; the dust 1 -> 2.
  - `adv-claim-races`: carol's claim of step 12: 16,755 -> 16,754; bob's of steps 14, 24 and 28:
    8,390 -> 8,389, 12,635 -> 12,634, 12,660 -> 12,659; the dust to the pot 2 -> 6.
  In every other vector only the pins of `acc0` and the missing `taken` changed (49 files).
- A BID has the mirrored figure in BASE and is mended by the same lines (`order_figures` and the
  claim are one piece of code for both sides). It passes with ONE order: vector
  `claim-past-u64-bid`. A bid for 2^64 - 1 base atoms at the grid's bottom, (512, -64), one quote
  atom for 2^55 base atoms, rests 512 quote atoms. bob sells 2^55 - 1,000,000 through the pool (down to
  the bid's own price: one quote atom is left in it) and 2^63 + 2^55 - 1 =
  9,259,400,833,873,739,775 into the level for 256 of them; mallory claims that base and passes it back by three transfers of Tokens; bob sells
  2^63 - 1 = 9,223,372,036,854,775,807 more for 255. Since it joined the order has earned
  2^64 + 2^55 - 2 base. Before: `claim` and `cancel` `overflow`. Now: the claim pays 2^63 - 1 and
  the cancel gives back the quote atom still resting.
- TESTS, each with the fault that turns it red:
  - the model, typed (`model/tests/hand.rs`): `an_ask_that_earned_more_than_a_u64_since_it_joined_is_paid`,
    `a_bid_that_earned_more_than_a_u64_since_it_joined_is_paid`,
    `an_order_is_paid_what_it_earned_since_it_was_last_paid`. The planted fault is the model's
    `ClaimKeepsAcc0` (the order stays where it stood): in the plays the take is accepted all the
    same, the checker says "claimable does not fit" and `claim` and `cancel` are `overflow`; in
    `claim-partial` the checker says I3 after the first claim and the second claim is paid the
    same 482 again. The random stream finds it too (I3). Faults table: 30 vectors fail under it.
  - the service on the tester, with the real Tokens (the three transfers are real transfers of
    Tokens): the two plays typed, `tests/src/direct.rs`
    `an_ask_that_earned_more_than_a_u64_since_it_joined_is_paid` and
    `a_bid_that_earned_more_than_a_u64_since_it_joined_is_paid`, and as vectors, every transfer
    and event of them (`vector_claim_past_u64_ask`, `vector_claim_past_u64_bid`), with the 86
    other vectors. Planted: `acc0` not rewritten -> in each typed play the take is accepted and
    the claim after it is refused `overflow`; the vectors are red at the first paid claim (the
    event's `acc0` is 0 where the level's figure is expected: `claim-past-u64-ask` step 3,
    `claim-partial` step 5).
  - the plugin (`client-plugin/tests/intents.rs`):
    `a_paid_order_keeps_what_rests_and_can_claim_only_what_it_earns_after`: a claim of an open
    generation sends the person's `orderChanged` and no `levelChanged` (as of "Shown = paid"
    below it sends the generation's `levelChanged` too); the plugin takes it as the same order
    with nothing earned since. Planted: the figure it held kept -> claimable is not 0
    after the claim; the paid order taken as a new one -> what rests reads 0.
- FOR STAGE 2, which is stacked on this: its code meets the change where it builds or matches an
  order row (`OrderRow { .., acc0, taken }` in the service, `Order { .., acc0, taken }` in the
  model), where it matches or sends `orderChanged` (`Event::OrderChanged`, eleven fields now), and
  where it calls `order_figures` (same answer, nothing subtracted). Its own exit rows have the
  same form (the whole since the exit began, less `taken`): not looked at here.

## Rule 4b: the read `inProportion` (2026-12-19)

The rule, why its number and its one new text (`not this market's token`) are this tree's, and
why "the least amount that makes no leg" is not the rule: `model/CONTRACT-NOTES.md`, "Rule 4b".
What the service adds to that:

- `rules::in_proportion` asks its world for the market's row and for its pool's row, each by
  its primary key, in that order, and for nothing else: not the sender, not the time, not the
  token service, not the book. `rules::proportion` is the arithmetic on the two rows:
  `math::mul_div_ceil` (the product in 256 bits, the quotient rounded up, none when it passes a
  u128) and `math::narrow`. The refusals in their order: `no market`, `not this market's
  token`, `zero amount`, `overflow`.
- ONE MEASURE: `rules::pool_totals` (reserve plus fee pot of each token) is what rule 4's
  conversion tests the entrant's proportion against and what the read divides by. A read that
  measured anything else would answer an amount that rule 4 converts.
- The answer is from `ex`'s OWN figures, which I1 holds equal to the token service's pool row.
  The chain tests take "least" from the token service's rows by their own arithmetic.
- No dry run of it in the query service, and neither the client plugin, the page nor the
  terminal view names it: they name what a person does, and a person types both amounts.
- Tests (`tests/src/proportion.rs`): a world that writes down what it is asked (the two reads,
  no write, no transfer, no event, for every answer and refusal); the service against the model
  over 1,500 pools of any size; the real `enterPool` on a chain over three markets of very
  different atoms; and an account WITH A SERVICE'S CODE that opens, pays in, asks and enters in
  one transaction. The four `proportion-` vectors are played by the driver, which also holds
  that the chain's picture after an accepted read is the one before it.
- WHAT THAT LAST TEST IS NOT: the account is the sender of a pushed transaction, not code that
  calls `ex` from an action of its own. A pushed transaction's arguments are fixed before it
  runs, so the second amount is the answer of a read made just before, and the read inside the
  transaction is held to answer the same. Code calling from inside its own action needs a test
  service: a crate, a lock file entry and a build step outside what this package has.

## Rule 4c: the entry `enterInProportion` (2026-12-19)

The rule in its numbered steps, what the answer holds, why `paidIn` is in general a little
under the two amounts, and why its two texts (`too much`, `fault: leg`) are this tree's:
`model/CONTRACT-NOTES.md`, "Rule 4c". What the service adds to that:

- `enterInProportion(market: u32, token: u32, amount: u64, atMost: u64) -> EnterResult`, by
  anybody who holds the funds. `rules::enter_in_proportion` has no arithmetic of its own:
  `Act::new` (`no market`); `rules::proportion` on the market's and the pool's rows (rule 4b's
  own function: `not this market's token`, `zero amount`, `overflow`); the bound (`too much`);
  `Act::enter_with_no_leg`, which is rule 4's `Act::enter` of the two amounts with `atLeast` 0
  (`insufficient funds`, `too few shares`), then the test that it made no leg (`fault: leg`),
  then `returned` set to nothing; and `Act::done`, as every action ends.
- THE FIGURE IS TAKEN ON THE ROWS THE ACTION HAS IN HAND, the ones its entry then changes: the
  pool is not read a second time between the figure and the entry. **Stage 2 (NOT BUILT):**
  the action's own clock step and its covers go before that line, on the same rows.
- `fault: leg` is tested after rule 4's entry has sent its transfers. A refusal aborts the
  action and nothing of them stays, so rule 4's code is left as it is. The test names five
  things: something sold, something bought, a fee, a level traded with, a trade for the tape.
  A leg that rule 4 can make today sets the first two and the last together: a test sees the
  whole test removed (`an_entry_in_proportion_that_would_trade_is_refused`), not one of the
  five alone.
- `returned` is `{0, 0}`. Rule 4's `returned` is what the entrant offered less `paidIn`; here
  the second amount is the action's own figure, nothing but `paidIn` leaves SPOT(sender), and
  the rest of the two amounts never moved. By `enterPool(amount, figure)` the same atoms would
  be named `returned`: `amount - paidIn` of the given token, `figure - paidIn` of the other.
- What the sender must HOLD in his spot rows is the two amounts, `amount` and the figure
  (rule 4's read of each row), never `atMost`.
- No new event, table, row or field: the action sends rule 4's transfers and says rule 4's
  events, and `EnterResult` is `enterPool`'s. No dry run of it in the query service; the
  client plugin, the page and the terminal view do not name it.
- Tests (`tests/src/proportion.rs`): the service's rule against the model's over 500 pools of
  any size in a world kept in memory, from either token, under a bound one atom short, exact,
  generous and absent (the refusal's words, the result, the pool's row, every transfer with
  its `data`, the events); rule 4c's entry of two amounts that are not in proportion, refused
  where rule 4's own entry of them converts; the real action on a chain over the three markets
  of very different atoms, from either token (one atom under the figure is `too much`; the
  sender's rows fall by `paidIn` and by nothing else; no leg; the pool's figures scaled to the
  atom; the shares the most the two amounts pay for); and an account WITH A SERVICE'S CODE that
  pays in its amount and its bound, enters and finds the rest in its rows, in one transaction,
  the typed `EnterResult` read back from it, first from the base and then from the quote. The
  five `proportion-enter-` vectors are played by the driver. Each assertion was seen red from
  a fault planted in the service and put back; the two counts that end the property tests
  (that a run was not a run of refusals) from the test itself narrowed, no fault of the
  service reaching them before another assertion.
- WHAT THE LAST TEST IS NOT: as rule 4b's, the account is the sender of a pushed transaction,
  not code that calls `ex` from an action of its own. Here nothing depends on it: the
  transaction's arguments are the amount and the bound, and the figure is the action's.

## N6: the least pool is one atom of each token (2026-12-19)

The owner's ruling (first hand): no minimum reserve beyond what the arithmetic itself needs.
`MINX = max(2^11, 10^bp)` and `MINY = 2^11` are gone; the model's notes (the last section of
`model/CONTRACT-NOTES.md`) say what the evidence was and what follows from it.

- WHAT CHANGED IN `service/`, all of it:
  - `math.rs`: `MINY` and `minx(bp)` are gone; `MIN_RESERVE = 1`. `buy_pool_leg` and
    `bid_crosses_pool` lost their `minx` argument and hold `x - 1` (the pool's last atom is not
    for sale: `buy_cost` divides by `x - dx`). `sell_fits` lost its test of the quote that is
    left: `floor(y * dx / (x + dx))` is under `y` whatever `dx` is, so the test could not fail.
  - `rules.rs`: `createMarket` refuses `pool too small` for an amount of 0 and nothing else; the
    take and the entry's conversion pass no floor; `exitPool` refuses `pool too small` where a
    reserve would be left with nothing, which is leaving with every share there is.
  - `lib.rs`: one comment (the base's precision is read for N5 alone now).
  No table, action, argument, event or refusal text changed. `MarketRow.bp` stays (N5).
- WHAT IS NO LONGER REFUSED: pools under a whole base unit or under 2,048 atoms a side, at
  creation and when leaving; a buy below the old base floor; a sell below the old quote floor.
- VECTORS: `create-refusals`, `create-precisions`, `take-pool-minimum`, `exit-with-pot` (two
  steps more), `adv-first-inflation`, `rounding-grid-top`, `claim-past-u64-ask`,
  `claim-past-u64-bid` re-scripted (the last three reached their far level through a pool that
  stopped at its floor; it now sells all but its last atom, or down to the bid's own price);
  `place-least-pool` is new; `found/found-tape-1` is the stress driver's finding F3 as it is
  now (a pool of one base atom). No other vector's figures moved.
- TESTS: `math::tests::the_least_pool` (the legs and the crossing test by hand), the vectors
  above through the driver, and `direct::` (the two plays past a u64 with their new figures).
- PLANTED in `service/src`, each run alone and put back, each red:
  - a buy may take the pool's last atom (`x - 0`): `take-pool-minimum` step 2, refused
    `attempt to divide by zero` where it succeeds;
  - the old floor on a buy's pool leg: `take-pool-minimum` step 2 buys 2,952 where 4,999 are
    stated;
  - the old quote floor on a sell: `take-pool-minimum` step 4 sells 39,080 where 1,000,000 are
    stated;
  - `bid_crosses_pool` without its guard for a pool of one base atom: `place-least-pool` step
    1, `attempt to divide by zero`; with the old floor in its place: step 3 rests where
    `would cross` is stated;
  - `createMarket` without its test of the base amount: `create-precisions` step 0 answers
    Tokens' `amount must be more than zero` where `pool too small` is stated; without its test
    of the quote amount: step 2 succeeds; with the old floors: step 1 is refused;
  - `exitPool` may empty the pool: `exit-with-pot` step 11 succeeds where `pool too small` is
    stated; with the old floors: step 13 is refused where it succeeds;
  - the entry's conversion may buy the last atom: `adv-first-inflation` step 42,
    `attempt to divide by zero`; with the old floor: step 43 gives 27 shares where 36 are
    stated.
## Point 6: the spot arithmetic follows the tested model, to the atom (2026-12-20)

The coordinator's decision (a detail, changeable): the tested model of the exchange's arithmetic
is the reference, and ours follows it to the atom. The reasons, the formulas and what each means
are in the model's notes (`model/CONTRACT-NOTES.md`, the section of the same name). This section
is items 1, 2 and 4 of that point as the service has them (one commit: each alone leaves the
pinned figures of the others wrong).

- THE DECLARED SHAPE THAT CHANGED: `PoolRow` has `k: u128` (after `t`), the product the pool
  keeps. The query service's `Pool` answers it as `product` (text: it is up to 128 bits). No
  action, argument, event or refusal text changed, and no event carries `k`: a reader of the
  events keeps it himself (it is `base * quote` of the `poolChanged` whose `shares` differ from
  the one before, and the `product` of the query when he starts).
- WHAT CHANGED IN `service/`, all of it:
  - `lib.rs`: the field, with its comment.
  - `math.rs`:
    - `fee(a, fee_ppm) = ceil(a * fee_ppm / (10^6 - fee_ppm))` (it was `/ 10^6`). `MAX_FEE_PPM`
      is 100,000 as it was, so the divisor is 900,000 at least.
    - `buy_cost(x, y, k, dx) = max(ceil(k / (x - dx)) - y, 1)` for `dx >= 1` and
      `sell_proceeds(x, y, k, dx) = y - min(ceil(k / (x + dx)), y)` (they were
      `ceil(y * dx / (x - dx))` and `floor(y * dx / (x + dx))`). The floor of one atom on a buy
      is ours (the model's notes say where it is needed).
    - `base_limit(k, p) = isqrt(floor(k / p)) + 1`, `quote_limit(k, p) = isqrt(floor(k * p)) + 1`
      (128 bits wide by `mul_wide` and `div_wide`; a limit over 128 bits means no room),
      `buy_room(x, k, p) = x - base_limit`, `sell_room(x, y, k, p) = ceil(k / quote_limit) - x`
      where `y > quote_limit`, else 0, and `sell_last_room(x, y, k) = k - x` where `y > 1`,
      else 0 (a sell's pool leg ends where the pool is down to its last quote atom). `isqrt`
      and `ceil_div` are new.
    - `buy_pool_leg(x, y, k, left, level, l)` and `sell_pool_leg(..)`: the largest leg within
      `left`, within the room before the level ahead (if one is), within the pool's last atom
      (a buy: `x - 1`; a sell: `sell_last_room`), and within the taker's worst price `l` on the
      reserves as they stand after the leg. `buy_within` and `sell_within` are that last test.
    - `bid_crosses_pool(x, k, p)` and `ask_crosses_pool(x, y, k, p)`: room for one atom.
    - GONE: `Bound`, `buy_fits`, `sell_fits`, `pool_cheaper_than`, `pool_better_than` (the
      hand-over by the reserves as they stood). `pool_cheaper_than_limit` and
      `pool_better_than_limit` (the worst price before any leg) stay.
  - `rules.rs`: `createMarket` sets `k`; a take's legs and the entry's conversion read `k` and
    ask the room before the level ahead in place of the comparison of prices; the entry's
    conversion, when it sells, also holds `sell_last_room`; `enterPool`, `enterInProportion`
    and `exitPool` set `k = x * y` once the shares have changed; a post-only order's test of the
    pool takes `k`.
- THE QUERY SERVICE: `Pool.product`. Nothing else: `inProportion` reads the reserves and the
  pot, not `k`, and its figures did not move.
- WHAT IS NOW DIFFERENT FOR A PERSON:
  - the fee of every take and of an entry's conversion is a little more: 62,543 where it was
    62,481 on the pinned leg of 62,480,414 (`pool-leg-pinned`), one part in a thousand of what
    is handed over, not of what arrives;
  - the atom a pool leg rounds is given back by the next leg (a walk there and back ends where
    it began), where it stayed in the pool before;
  - a sell is filled only as far as the pool pays for it: the rest of the amount comes back in
    the answer (a part fill, as at a worst price), where the pool took all of it before;
  - an order rests, and a take hands over to it, at a point that is at most a few atoms from
    where it was.
- VECTORS: every file was written again (the final pool query asks `product`). The model's notes
  list what was re-scripted and what is new (`take-pool-product`, `take-worst-before-ask`); the
  package's own `tests/vectors-b/pool-leg-pinned` has the model's new figures on its 8 lines of
  figures.
- TESTS: `math::tests`: `the_fee_is_inside_what_is_handed_over`,
  `the_pool_is_priced_from_its_kept_product`, `the_least_pool`, `the_hand_over` (the tested
  model's own figures: before an ask at 150.25 the pool sells 832,293 base for 124,947,944;
  before a bid at 149.75 it takes 834,377 for 125,052,209). `direct::` and `proportion::` with
  their figures moved to the model's. THE AUDIT every vector and stream is checked by
  (`tests/src/driver.rs`, `bench.rs`) no longer says "X * Y fell in a take" (it may, by what a
  leg rounds): it says "the kept product moved with the shares unchanged" and "X * Y is under
  the kept product".
- PLANTED in `service/src` (and one in the query service), each run alone and put back, each
  red:
  - the fee on top again (`PPM` for `PPM - fee_ppm`): `pool-leg-pinned` step 1, fee 62,481
    where 62,543 is stated;
  - a buy priced from the reserves as they stand: `take-pool-product` step 2 costs 2 where 1
    is stated; a sell so: `adv-rounding-small-trades` step 2 is paid 100 where 101 is stated;
  - `k` not set at creation: `create-first-shares`, the final query (and every leg after it);
    not set after an entry: `enter-worked-example`, the final query; not set after an exit:
    `exit-with-pot`;
  - a buy's hand-over one atom later, and one atom sooner: `adv-dust-minimum-orders` step 42
    (19,419,741 and 19,419,739 base where 19,419,740 is stated);
  - a sell's hand-over one atom later: `enter-level-part` step 2; one atom sooner:
    `claim-past-u64-bid` step 2;
  - a buy with no floor of one atom: `take-pool-product` step 2 costs 0 where 1 is stated;
  - the entry's conversion without the hand-over to the order ahead, selling:
    `enter-level-part` step 2 (4,985,066 sold and no level crossed where 4,997,289 are
    stated); buying: `enter-through-asks` step 2;
  - a sell past the pool's last quote atom: `take-pool-minimum` step 5 sells all
    1,000,000,000,000 for 79 (and a fee of 1,001,001,002) where 78,999,999 is stated; the
    entry's conversion so: `adv-first-inflation` step 43;
  - the worst price not held where an order is ahead, buying: `take-worst-before-ask` step 2
    (the ask sells 112,275 where 112,284 is stated; no other vector noticed, which is why
    that vector was added); selling: `claim-bid-pinned` step 2;
  - the query's `product` answered from the reserves: `pool-leg-pinned`, the final query
    (100,000,000,000,354,772,604 where 100,000,000,000,000,000,000 is stated).

### 3. An order alone in its generation is paid all the generation is due (2026-12-20)

The rule, why it holds at every claim and not only at the last, what it means where several
orders share a generation, and where that differs from the tested model: the model's notes, the
section of the same number. What the service has of it:

- NO DECLARED SHAPE CHANGED: no row, query type, event, action, argument or refusal text
  (`fault: due` was there). What no longer happens: a transfer PAID -> POOL (`data.w = "dust"`).
  A transfer with that word is now always LEVEL -> POOL, what is left of a closed level's `R`.
- WHAT CHANGED IN `service/`, all of it, in `rules.rs`:
  - `Act::figures` (what `claim`, `cancel` and `cancelAll` PAY an order): `order_figures` first,
    so `overflow` and `fault: due` refuse as before; then all of `g.due` where `g.n == 1`, the
    figure by shares otherwise. Both callers ask it before they lower `n`.
  - `Act::sweep` (E5): refuses `fault: due` where anything is left of the generation's `due`,
    before it sends or removes anything; sends what is left of `R` (LEVEL -> POOL) and adds it
    to the pot. Gone from it: the transfer PAID -> POOL, the pot's gain of `due`, the lowering
    of `unclaimed` and the mark that PAID was touched (E4 is still run by the claim or cancel
    that paid).
  - `order_figures` (public: what the query service answers as `remaining` and `claimable`) is
    NOT changed: the figure by shares.
- SO WHAT AN ORDER IS SHOWN TO HAVE EARNED CAN BE UNDER WHAT IT IS PAID, by the rounding (an
  atom after nearly every fill of an order alone). The walk over the chain through the terminal
  view holds the figures as they are (`tests/src/join/walk.rs`: the row says 316.12, the claim
  pays 316.13 and the history line says 316.13). The coordinator's ruling (2026-12-20): shown
  must equal paid; that is the commit after this one, not this one. NOW SO: "Shown = paid"
  below; `order_figures` is as it was, the queries answer by `order_pays`, and the walk's row
  says 316.13.
- READINGS 5 AND 8 ABOVE: "then the dust" and "E5 (dust to the pool)" are the LEVEL's `R` alone
  now. THE COST STATED UNDER "Rule 8's last line" ("that dust stays in the generation's `due`
  and goes to the pot with its last order") is no longer so: it goes to the generation's last
  order.
- TESTS:
  - `rules::tests::a_generation_emptied_with_proceeds_unpaid_is_refused` (new): the sweep of a
    generation with `due` 5 and `R` 3 is refused `fault: due` and sends nothing.
  - `direct::an_emptied_open_generation_is_swept_and_removed`, with typed figures: a level
    paid 1,001 base; bob, a third of the shares, 333; alice, then alone, 668 (667 by her
    shares); nothing from PAID to the pool, the pot unchanged, PAID at 0.
  - `lines::a_persons_lines_are_their_own_takes_and_their_orders_payouts`: a payout's line says
    what was paid, read from the generation's own row where the order is alone.
  - `join::walk::a_person_trades_on_the_chain_through_the_terminal_view`: as said above.
  - the vectors through the driver: 23 files moved (the model's notes).
- PLANTED in `service/src/rules.rs`, each run alone and put back, each red:
  - the order alone paid by its shares (the last order's claim leaving `due` to the sweep):
    `adv-claim-races` step 34, bob's last claim, is refused `fault: due` where 38,410 is
    stated; `direct::an_emptied_open_generation_is_swept_and_removed`, the `lines` test and
    the walk over the chain are refused the same way at the cancel of the order alone;
  - the rule before, whole (by shares, and the sweep sends what is left of `due` to the pot):
    `adv-claim-races` step 34 pays 38,404 and sends 6 PAID -> POOL where one transfer of
    38,410 is stated; the `direct` test sees 667 and one atom to the pool where 668 is stated;
  - the sweep's test of `due` removed: `rules::tests::a_generation_emptied_with_proceeds_unpaid_is_refused`
    (the sweep goes on to remove the row);
  - "alone" taken for "with one other" (`n <= 2`): `adv-claim-races` step 20, bob is paid
    125,873, all the generation is due, where 12,609 is stated.

### (a) A bid taken whole is paid the base its whole locked quote buys (2026-12-20)

The rule, what it means for a seller, and the one place where ours still parts from the tested
model (a bid left unable to buy one base atom is closed; there it rests on): the model's notes,
the section of the same name. What the service has of it:

- NO DECLARED SHAPE CHANGED: no row, action, argument, event, query or refusal text.
- `service/src/math.rs`: `all_base(r, p)`, `ceil(r / price)` held to a u64 (nothing when it does
  not fit), and `bid_leg(r, p, left)`, a sell's leg at a bid: `(all, r)` for a seller with
  `left >= all`, else `(left, floor(left * p))`. `max_base` is now read by `can_buy` alone.
- `service/src/rules.rs`: the sell's level leg of `legs` (a `take`, and the taking part of a
  `placeLimit`) and of `enter` (the conversion of an entry with too much base) take their two
  figures from `bid_leg`; the entry's search runs up to `all` and stops, as before, when it took
  less than that. Nothing else: the fill, `due`, the closing of a level that cannot buy and the
  transfers are as they were (the level's row now simply holds nothing after it was taken whole,
  so its sweep moves nothing).
- THE TESTED FILES THROUGH THE SERVICE (`tests/src/tested.rs`, new): each of the nine
  `vectors/tested/*.tvec.json` is played on a test chain with the real token service (the
  vector driver's own setup and actions: `driver::setup`, `Run::play`), every open order is
  claimed after a take, and EVERY figure the form has is read from the chain: the step's
  answer from the action's own result, its `traded` event and the transfers `ex` sent (a fill's
  parts through the pool and through the orders: what went into PAID, and what the pool's row
  paid the seller); the balances and the shares from the token service's rows; the pool from
  its row (`product` is `k`); the orders from `ex`'s tables. What was read and what the file
  states are compared both ways: a figure that differs, one the file states and nobody read,
  and one that was read and the file leaves out each fail the file. No step may be refused, a
  claim may be refused only with `nothing done`, and the audit (I1 to I6, S1) runs after every
  step. All nine agree. A file of another form, with `extended` keys or with a configuration
  figure stage 1 does not have is refused whole before anything is played; a file of the folder
  that is not one of the nine by name must be such a file, and is not played.
  `service/build.rs` lists the folder (one generated test a file: `tests::tested::tested_<name>`).
- The vector driver (`tests/src/driver.rs`) lost nothing: its head (tokens, accounts,
  configuration, funds) is now `setup`, which the tested driver shares.
- Tests: the nine files; `every_figure_a_file_states_is_compared` (two files that between them
  have every member of the form: each leaf of each step's `tested` made another value, each
  member and list entry left out, and a figure nobody reads put in, are each seen);
  `a_file_this_driver_cannot_read_is_refused_not_run`; `the_nine_files_are_there_and_readable`;
  `math::tests::a_bid_is_taken_whole_or_in_part` (by hand, as the model's); the four new
  vectors and the two that moved (the model's notes).
- PLANTED, each run alone and put back, each red:
  - in `service/src/math.rs`, the rule before (`floor(R / price)` base at most):
    `tested-bid-filled-whole` step 2, `fill.quote` 172,316,716 where 172,316,568 is tested;
    `take-level-bid-whole` (299,168,189 where 299,168,091); `take-level-bid-rest-whole` (the
    sell of 100,004 is `filled too little`); `enter-through-bid-whole`; `rest-back`; the test
    by hand;
  - the bid taken whole only by a seller with MORE than `all`: `take-level-bid-rest-whole` (the
    level's row is asked for more than it holds: the token service refuses) and the test by hand;
  - the bid taken whole one atom early: `take-level-bid-one-under` (9,975,300 where 9,975,299)
    and the test by hand;
  - `all` rounded down: `tested-bid-filled-whole` (172,316,717), `take-level-bid-whole`, the
    test by hand;
  - in `service/src/rules.rs`, the entry's leg alone left on the rule before:
    `enter-through-bid-whole` (19,828,689 shares where 19,828,688); the take's leg alone:
    `tested-bid-filled-whole`, `take-level-bid-whole`, `rest-back`;
  - POINT 6's OTHER RULES, planted again in the service against the tested files (they were
    shown red against our own vectors with their commits): the fee on top, `tested-first-buy`
    `fill.fee` 150,151 where 150,301; a buy priced from the reserves, `tested-pool-legs` step 3
    39,364,283 where 39,364,282; a sell priced from the reserves, the same file step 2,
    74,364,264 where 74,364,265; the product not set at an entry, `tested-entry-first`
    `pool.product`; the hand-over one atom late, buying and selling, `tested-hand-over`
    (`fill.pool.base` 832,294 where 832,293; step 5 `fill.quote`); the order alone paid by its
    shares, `tested-orders-in-part` (step 3, the maker's balance: 274,828,229,770 where
    274,828,229,771) and `tested-ask-filled-whole` ("the claim of order 1 is refused
    `fault: due`");
  - in the driver itself: no claim after a take (`tested-orders-in-part`: the maker's balance);
    the pool's product not read (`tested-first-buy`: "pool.product: tested ..., not read from
    the chain"); a stated figure nobody read let pass (`every_figure_a_file_states_is_compared`);
    any configuration taken (`a_file_this_driver_cannot_read_is_refused_not_run`).
  The driver's refusal of a claim that is refused (other than `nothing done`) has no plant of
  its own: no service without a fault refuses such a claim. With the order alone paid by its
  shares it is what names the trouble (above). The driver compares a step before it plays the
  next, so the first figure that differs is the one reported (the plants of the driver and of
  the order alone were run again after that was made so).

### (b) The least take: a market order hands over at least the configuration's figure (2026-12-20)

The second addition; the model's notes say where it comes from (the tested model's `min_trade`,
whose amount its own comment says is not set) and why it is a figure of the configuration.

- **The rule** (`rules.rs`, `Act::take`; `math::least_take`). After the legs, after `filled too
  little` and `nothing done`: what the take hands over, the amount traded of the token it pays
  with and the fee (`Act::cost`: for a buy quote and fee, for a sell base and fee), is at least
  `min(max(1, figure), 10^precision)` atoms of that token; under it, `order too small` (the
  existing text). In a dry run too: the query's `quote` says the refusal the action would give.
  `take` ONLY: a `placeLimit` is held by N5 on its whole amount, the part that trades at once
  with it, and the least take is not asked of it; nor of an entry's conversion or an exit.
- **THE CHANGES TO `service/`**, all of D:
  - `lib.rs`: `ConfigRow.min_take: u64` (last field); `MarketRow.qp: u8` (last field: the quote
    token's precision, read once at creation as `bp` is); the action `setMinTake(n: u64)`; the
    event records `ConfigChanged.minTake: u64` and `MarketCreated.quotePrecision: u8` (each the
    record's last field).
  - `math.rs`: `DEFAULT_MIN_TAKE = 10_000`, `least_take(figure, precision)` and its test.
  - `rules.rs`: `set_min_take` (rule 11b: only `ex`, `not owner`; any number; it emits
    `configChanged`); `Event::ConfigChanged(max_levels, min_take)`, which `set_max_levels` emits
    with the least take as it stands; `create_market` keeps `qp`; `Act` reads the figure with
    the level limit, from the one read of the configuration it already made; the check in
    `Act::take`.
  - `chain.rs`: a fresh configuration has `min_take: DEFAULT_MIN_TAKE`; `emit` writes the two
    new fields.
- **DECLARED SHAPES** (a chain that has `ex` installed needs a fresh one; one install with
  commit A's `PoolRow.k`): `ConfigRow.min_take`, `MarketRow.qp`, the action `setMinTake`,
  `configChanged.minTake`, `marketCreated.quotePrecision`; and of the queries (`ex+1`)
  `config.minTake` (a number) and `market.quotePrecision`.
- **The queries** (`query-service`): `config { minTake }` and `market { quotePrecision }`; a
  chain with no configuration row yet answers the default, as it does for `maxLevels`.
- **The plugin** (`client-plugin`). The OPEN market's picture keeps the two figures a take is
  previewed by: the least take (`Open.min_take`: read with the market, then kept by
  `configChanged`) and the quote token's precision (`Open.qp`: read with the market; it never
  changes). The open market's query asks both (`config { maxLevels minTake }`,
  `market { ... quotePrecision }`) and an answer without either is refused ("the exchange's
  answer has no config.minTake"), not played at a default. The preview's model is given both,
  so a `quote` for a take under the least says `order too small` by the chain's own figure.
  The LIST's picture has no use for either and does not ask or keep them: of `marketCreated`
  it takes what it took, and of `configChanged` the level limit.
- **The page.** While a market amount under the least is typed, the line under the button says
  "Amount too small" (the words `order too small` already had); a press sends nothing and says
  the same. The dummy hooks refuse such a take by the same rule (`lib/price.ts` `leastTake`;
  the figure is the dummy's option `minTake`, 10,000 unless a test sets it). The terminal says
  "Amount too small" where it says a refusal. (BUILT IN THE NEXT COMMIT, by the coordinator's
  answer: the figure is said, "Minimum 0.0001 BTC", by one more field of the plugin's `Quote`,
  and a market order is held by this least alone on the page and the terminal. See
  `client-plugin/CONTRACT-NOTES.md`, section 14. Nothing of `service/` changed for it.)
- **Tests.** `math::tests::the_least_take_is_the_figure_held_to_one_whole_token`;
  `direct::the_least_take_is_the_configurations_held_to_one_whole_token` (on a chain: 8 and 2
  decimals; the query's `minTake` and both precisions; a buy one atom under one whole quote
  token and at it; a sell one atom under 10,000 and at it, with the read's `quote` saying the
  same of each; `not owner`; the figure set to 50 and used); the four vectors of `take-least`
  and the thirteen that play at 1, through the driver (it sets `config.min_take` as `ex` before
  step 0); the nine tested files at the default. The plugin:
  `intents::a_take_under_the_chains_least_is_refused_as_it_is_typed_and_the_figure_follows_its_event`
  (the figure read; `ex` sets 10,000 and the open quote is answered again by the event alone,
  with no read; one atom more passes; a buy's least is one whole quote token; sent all the
  same, the receipt has the service's words). The page: `lib/price.test.ts`,
  `hooks-dummy.test.ts` (every sale from 9,950 to 10,000 atoms is refused exactly where amount
  and fee are under 10,000; a purchase under one dollar), `app.test.tsx` (3 PSI for 0.0000225
  BTC: said while typed, nothing sent; 30 PSI: bought).
- **Planted, each run alone and put back, each red** (`least`: the eight tests whose names
  hold the word, in the service's test module; the plugin's test above; the page's unit tests):
  - in `rules.rs` and `math.rs`: the check left out (`direct`: a buy of 97 is not refused); a
    take handing over exactly the least refused; what is RECEIVED measured, at that token's
    precision; the other token's precision alone; the fee left out of the measure (each: the
    buy of 98, which hands over one whole quote token, is refused); the whole-token bound left
    out (`math::tests`: 10,000 where 100); the configured figure ignored; `setMinTake` by
    anybody (`not owner` not said); the figure set not kept (the query still says 10,000);
    `setMaxLevels`' event saying the default least (`take-least-set`, step 9: `[8, "10000"]`
    where `[8, "1"]`); the market's `qp` taken from the base (`(8, 8)` where `(8, 2)`); the
    check skipped in a dry run (the read's `quote` of the sell of 9,989 says nothing);
  - in the queries: `config.minTake` answering the default (10,000 where 50 was set);
    `market.quotePrecision` answering the base's (8 where 2);
  - in the plugin: the preview on the model's default; `configChanged`'s least take not kept;
    the figure read not kept; the preview's market given the base's precision for the quote;
    the quote precision read as 0; the open market's query not asking `minTake`, and not
    asking `quotePrecision` (each: the plugin's test);
  - in the page: the dummy's check left out; its fee left out of the measure; a take handing
    over exactly the least refused; what is received measured; the dummy's option ignored (the
    dummy's tests, and the page's where the words are concerned); the whole-token bound left
    out (`lib/price.test.ts`); the words not shown while the amount is typed (`app.test.tsx`).
  One planted change passed every test and was TAKEN OUT rather than kept: the preview's
  ledger was to give the quote token its precision (it says 0, as before; nothing reads it).
- **Tests that trade small amounts** set the figure to one atom, as the small-amount vectors
  do: two of `direct::` (`an_emptied_open_generation_is_swept_and_removed`,
  `what_nobody_has_a_share_of_in_a_closed_level_goes_to_the_pot`), `indexed::` before its take
  of one atom, the plugin's test host (`tests/common/mod.rs` `Host::on`) and one dummy test.
  Two had an amount raised instead (`direct::a_trade_says_the_price_its_final_fill_reached`: a
  sell of 100,000; `join::fold::her_own_trade_...`: a sell of 30,000), and the page's test of
  two tokens buys 30 PSI where it bought 3. `tests/vectors-b/pool-leg-pinned` has the event's
  eighth field. The join's random walk plays at the default: its market sells of under some
  9,970 base atoms (it sells 500 to 120,500 a take) are now refused, by the chain and by the
  mock alike, and the walk compares that as it compares every answer.

### Shown = paid: "to collect" is what a claim pays (2026-12-20)

The coordinator's ruling: a person is not shown 316.12 where 316.13 arrives. What an order can
collect is, wherever it is said, what a claim or a cancel pays it now: all its generation is due
while it is alone in it, the figure by its shares while it shares it. The model's notes of the
same name have the rule's reasons and how its one corner was found.

- DECLARED SHAPE, one: `levelChanged` (event 2) has two fields more, at its END: `due: u64`,
  what the generation is still due (paid in for its fills, not yet claimed; quote for an ask,
  base for a bid), and `n: u32`, how many orders it has, both as the action left them. They are
  the row's own figures and are never frozen (a closed generation's `R` and `S` are). A swept
  generation says 0 and 0. Nothing else declared moved: no row, action, argument, refusal text
  or query type.
- WHEN THE EVENT IS SENT: once per generation whose `R`, `S`, `acc`, `open`, `due` or `n` the
  action changed. New of that: A CLAIM IN AN OPEN GENERATION sends its generation's event (it
  moves `due` alone; it sent the claimant's `orderChanged` only). Every other action that moves
  `due` or `n` sent the event already. THE COST: one public event more for such a claim, which
  names nobody, and 12 bytes more in every `levelChanged`. The bound on an action's events is
  not touched (a claim sends two at most).
- ONE EVENT PER CHANGED THING: a claim that leaves the ORDER as it was writes no order row and
  sends no `orderChanged`. One case: an order alone in an open generation that stands at its
  level's `acc` already (it was paid by its shares while it shared the level) and collects what
  the others' rounding left of `due`. The service sent the order's event there with nothing
  changed, the model none, and no vector reached it; `events-alone-leftover` does now. What
  tells the claimant's view that the claim went through: the generation's `levelChanged`
  (`due` 0, `n` 1: nothing more to collect) and the person's balance, which the token service
  says (the plugin's notes, section 15, have the test of the picture).
- A VIEW'S RULE, with no guessing: `claimable = due` when `n == 1`, else
  `floor(s * (acc - acc0) / 2^64)`.
- WHAT CHANGED IN `service/`, all of it:
  - `lib.rs`, `mod ui`: `LevelChanged` has `due` and `n` (the module is 164 lines; the docs
    tool's bound on it is raised from 160 to 170 in `tools/schema-docs/source-sites.json`, the
    one line of this commit outside the package).
  - `chain.rs`, `emit`: the two fields, from the generation's row.
  - `rules.rs`: `order_pays` (public, a free function) is what `Act::figures` was, which is
    gone: `claim`, `cancel` and `cancelAll` pay by it and the query service answers by it, so
    the figure shown and the figure paid are ONE function. In `cancel_or_claim`, the open
    branch: the generation is noted for its event; the order's row is written and its event
    sent only where its `acc0` moved.
- THE QUERY SERVICE (`ex+1`), `order_of`: `claimable` is `rules::order_pays`. No shape changed;
  the figure is one atom higher where an order alone was shown the figure by its shares.
  (`order_figures` stays public: the tested files' test reads what rests by it.)
- TESTS:
  - `direct::an_order_alone_in_its_generation_is_shown_what_its_claim_pays` (new): an ask of
    300,001 alone at 100.125, 200,001 of it bought: the row says `due` 20,025,101 where the
    shares give 20,025,100; the read says 20,025,101, the claim pays it, then 0 and 0; after a
    second fill 5,006,351 where the shares give 5,006,350, and the cancel pays that.
  - `lines::` `to_be_paid`: what the read shows IS what the payout's line says.
  - `join::walk`, the chain through the terminal view: the row says 316.13, the claim pays
    316.13 and the history line says 316.13 (RED FIRST: 31612 shown, 31613 paid).
  - the vectors through the driver: 100 files, every `levelChanged` with its two fields, the
    22 claims with their generation's event, `events-alone-leftover`, and the `me` answers
    with what a claim pays (49 one atom higher).
- PLANTED, each run alone through the whole chain suite and put back, each red:
  - a claim not noting its generation (`rules.rs`): `adv-claim-races` step 6, bob's claim, has
    the order's event alone where the level's, with due 41,807 and n 3, is stated first;
  - the unchanged order written and said again (`rules.rs`): `events-alone-leftover` step 8,
    dave's claim, sends two events where one is stated;
  - the event saying nothing due (`chain.rs`): `adv-claim-races` step 5, the take;
  - the event saying one order always (`chain.rs`): `adv-claim-races` step 3, the second
    order of the level;
  - the query answering the figure by shares (`query-service`): the new `direct` test,
    20,025,100 where 20,025,101 is paid.
- NOT RUN for this: the stress driver's long run (its crate builds and its own four tests are
  in the suites); any walk in a browser; gas (a claim in an open generation now sends one
  event more: measured with the rest at the final tip).

## Margin, part 2: what is read back (2026-12-21)

What the margin plugin's list (client-plugin CONTRACT-NOTES 18.4) asks of the query service
and of the index, as built. Part 3's (`ratio`, `chase`, COVERED, the 25 figures) is not here.

- `market.debts { token sd shares rate rateTime time earned residual steps }`: the market's
  debt rows, the base token's first, one for each token that has one. Two rows of `ex` read by
  their keys (market, token), and only where the field is asked (a list of markets reads
  none). The five 128-bit figures are decimal text.
- `me.margin(first, after)`: a connection, one row for each market in which the person owes,
  by market: `market token units step principal cost`. A range of the positions' OWN key
  (account, market), the account that asks: no index was added and nothing is scanned. A
  position row is there only while something is owed, so an account that only holds funds has
  no row. The cursor is the market's id. (It replaces the list `margin(market)` that was
  always empty.)
- An order's `mode`: MARGIN where its row's kind is 2 or 3; `kind` stays the kind as placed.
- `me.history` gains `mode borrowed repaid interest loanToken to` on every line and the kinds
  BORROWED and MOVED. They ride the ONE record `ex` hands the index for an action: the record
  gains a last optional part `loan { borrowed, repaid, interest, token, to }`, there when the
  action was the sender's own margin action (then the line's mode is MARGIN). `borrowed` and
  `repaid` are the sums of the action's transfers marked `borrow` and `repay`; `interest` is
  `repaid` less what the position's principal fell by (the principal before, plus `borrowed`,
  less the principal after; never under 0); `token` is the token of the first of those
  transfers. A margin placing that traded nothing and borrowed leaves a BORROWED line (the
  resting order and its side); a cancel or a claim that paid no proceeds out and paid a loan
  back leaves a PAID line all the same; `toMargin` and `toSpot` leave a MOVED
  line (the atoms under the token moved, and `to`). Such a record changes nothing the index
  keeps of the market, so it is of the kind PAID and states `GAS_PAID`.
- WHERE THE MARGIN PART IS KEPT, AND WHY. A line's row in `ex+2` (`LineTable`, its `line` a
  fixed 55 bytes) is BYTE FOR BYTE what the first installed package declared: a chain that
  holds such rows takes no other size of them (`Packages::setSchema`: "another fixed size").
  The first build of these reads widened the line to 85 bytes and could not be installed over
  a chain that had the stage 1 package; that was mended before it landed. The margin part is a
  row of its own, `LoanTable` (table 6 of `ex+2`), under the line's own key (account, slot):
  `{ account, slot, n, borrowed, repaid, interest, token, to }`, written only with a line that
  has a margin part (one more row put by that record). `n` is the line's number: a slot is
  used again every 148 lines and a line without a margin part leaves the slot's old row as it
  lies, so the row counts for a line only where `n` is that line's number. Nothing is ever
  removed; an account holds at most 148 such rows. `me.history` reads them only where one of
  the six margin fields is asked, by the same key ranges as the lines (no scan, no index
  added). A line's `mode` is MARGIN where its row is there. Bytes of a `LoanTable` row: not
  measured.
- PART 3's SHAPES, ANSWERED WITH WHAT IS TRUE WHILE NO COVER IS MADE (forced covers are not
  built): a position's `ratio` is "0" (event 10 carries it last, the 32 bytes of psio's
  `Uint256`, all 0); a market's `chase` is an empty list; every row of `trades` says `cover`
  false; `params` answers `coverMin` and `chaseWindow`, which a market's row holds as any
  other figure (the model's defaults 10,000 and 600 unless `setParams` gave others) and which
  nothing reads yet. Where the model makes a cover the service refuses in its own words, `a
  cover is due and part 3 is not built`; the vectors that state a cover are not played.
- A QUOTE WITH MODE 1 is not answered by the service: the dry run refuses `margin not open`.
  The plugin quotes from its own picture with the model; 18.4 does not ask the service.
- THE LOOK AT THE POOL'S ROW BEFORE IT LENDS comes where the loan is handed over, before the
  opening test: a loan the row does not hold is refused `pool is lent out`
  (`the_pool_does_not_lend_what_its_row_does_not_hold`).
- THE MARGIN ARITHMETIC IS THE MODEL'S, CALLED (2026-12-21): a loan's units (`loan_units`), the
  part of `principal` and `cost` a payment takes (`paid_part`), what a loan fetched (`fetched`,
  and `fetched_at` for the part that rests), how an order's loan is split between what trades
  and what rests (`loan_split`), the rate's whole periods (`rate_periods`), what the pool has
  lent (`lent`) and an order row's kind read back (`placed_kind`). The service writes none of
  them again. Eleven margin files are played whole, `margin-pool-before-trade`,
  `margin-order-fetches` and `margin-lent-out` among them.
- `config.marginOpen` says whether margin is open (it answered false whatever was open).
- `public.quote` SAYS THE SURCHARGE: the part of `fee` that is the pool's protection, in the
  token the fee is paid in (a take's result has it; a limit order's result has not, its shape is
  declared, so the dry run's outcome carries it for the quote alone). Held to the vectors: every
  spot take a played stage 2 vector says is done, where it is the first step of its block, is
  quoted just before it and the quote's base, quote, fee and surcharge are the vector's own (a
  query answers from what the last block left, so later steps of a block are not asked).
- A history line's margin part is taken only where it was written for that very line: a slot
  used again by a later line does not show the earlier line's loan
  (`a_slot_used_again_does_not_show_the_old_lines_margin_part`). `me.margin(first, after)`
  begins after the cursor's market (`a_persons_positions_are_read_a_page_at_a_time`).

## Margin's forced covers: what is read back (2026-12-23)

The model's four reads, as built. The arithmetic of each is `ex::cover`'s, which is the
action's; nothing is worked out in `ex+1`. `me` is the account the session acts as: nobody
reads another's position.

- `me.margin(first, after)`: THE POSITION BROUGHT TO DATE (the model's read `position`;
  `ex::cover::now_of`, the hand-over's own arithmetic, nothing written). The row gains
  `keeps owes answers covers seq time repaid charge` beside `market token units step principal
  cost ratio`: `keeps`, what of the person's margin row of the market stays the position's;
  `owes`, what that row has yet to hand the pool's row; `answers` (decimal text), the units of
  its group it answers for; `covers`, the forced covers of its group since the row was last
  written (0: none, and the four after it are 0), `seq` and `time` of the last of them,
  `repaid` and `charge` the person's part of what they bought back and of their charge.
  `units` "0": its group was covered whole and nothing is owed; the row stays until the margin
  row has handed over what `owes` says. COST: the range of the positions' own key as before,
  and for each row one read more by its key, the record of its group (two after a whole
  cover).
- `me.coverLine(market)`: `token at { base quote } inADay { base quote } dueAt`, or none where
  nothing is owed (no position, or its group was covered whole). The model's read `coverLine`
  by the model's own function (`ex_model::cover::forced_cover`), asked with the rows as they
  are written, at the time of the block the query answers at: no clock step. `at` is a price
  of the SLOW AVERAGE (event 8), as the two reserves of a pool of the market's kept product
  standing at it; `inADay` the same a day on; `dueAt` the chain time at which interest alone
  makes the cover due (0: not within a year). COST: seven rows, each by its key (the position,
  its group's record, the token's debt row, the market, its pool, its clock, its parameters).
- `public.payable(market, token)`: `holds now onceAll`, or none where the market is not there.
  The model's read `payable` (`ex::cover::payable`): what the pool's row holds; the most one
  action can have it pay right now (what it holds after the hand-overs one action may make);
  and what it holds once every covered borrower has handed over and the orders are paid.
  COST: `holds` one look at the row; `onceAll` that and one row by its key; `now` the
  collection of one action on a copy that is dropped: at most `collectMost` positions, each
  found as the collection finds it (a read at or after a key, and the walk over a token's
  steps, at most `stepsMax` rows) with its group's record and its margin row. Nothing is
  scanned.
- `public.quote`: THE FORCED COVERS THE ORDER'S ACTION WOULD MAKE FIRST ARE IN IT. The run is
  the action's own (`ex::cover::covered`: the market's clock step with the covers time has
  made due, then the covers the trade itself would make due, then the trade) on a copy over
  the chain that is never written out (`ex::trial::Trial` over the query's reader). The
  sender's own payment is not made, as before: it is quoted for somebody who has the funds.
  NO ROW'S FUNDS ARE READ for it: no price and no amount of a trade or of a forced cover
  depends on what a row holds (a planted fault that took the funds away changed no quote of
  any play, and the read of them was taken out). COST: what the action costs, its covers
  among it, less its transfers.
- `me.coverLineAfter(market, action)`: `refused collects line { token at { base quote }
  inADay { base quote } dueAt }`. The model's read `coverLineAfter`: the line the person
  would have after an action of their own in the market, sent now; or the action's refusal,
  in the action's own words (and then no line); or, since 25 Dec, `collects`: THE ACTION
  WOULD COLLECT ONLY, for so many covered borrowers (at least 1, at most `collectMost`), and
  then NO LINE and no refusal: none is the line after what was asked, which would not be
  done (the section of 25 Dec below). `action` is EXACTLY ONE of:
  `take { mode side amount worstPrice { quote base } atLeast }`,
  `place { mode side amount limit { quote base } kind }`,
  `move { kind token amount }` with `kind` one of `TO_MARGIN`, `FROM_MARGIN`,
  `cancel { order }`; `mode` (`SPOT`, `MARGIN`) and a limit order's `kind` (`STANDARD`,
  `POST_ONLY`) may be left out, as in `quote`. A MOVE HAS TWO KINDS, AS THE ACTIONS HAVE:
  `TO_MARGIN` is `toMargin`; `FROM_MARGIN` is `toSpot`, the move out of the margin row to
  the spot row. (25 Dec: the single action from a margin row to the wallet,
  `withdrawMargin`, is gone. The way to the wallet is `toSpot` and then the person's own
  transfer out of the spot row, which is no action of `ex` and moves no line; a page that
  sends the two in one transaction names `FROM_MARGIN` for the first.) ONE CODE PATH: the action is run by the function
  the service's own action runs (`ex::cover::take`, `place_limit`, `moved`, `settled`), as the
  account that asks, at the time of the block the query answers at, on a copy that is never
  written out; then `coverLine` is read off that copy. The person's funds are read (an action
  they could not pay for is refused as it would be). COST: that action's own, its covers
  among it. HELD BY: before the first step of a block that is such an action, the read is
  asked of its sender and held to the model's `cover_line_after` (the same refusal, or the
  same line); and where the step is the only one of its block and is done, the line that was
  said is the line of the state the action left, at the action's own second, and `coverLine`
  read when the block is over is that state's line one second on, both by the model's read of
  the state the step left (`tests/src/reads.rs`). NOT DIRECTLY in those plays, figure against
  figure: a node answers a read one second after its newest block, so no read of the chain can
  be had at the action's own second once the action is in a block, and a second's interest
  moves a line by some atoms. WHAT A PAGE MUST KNOW is the same thing: the line shown after
  the action can differ from the one this read gave by the interest of the seconds between.
  DIRECTLY in the play `line-after-each-action`, where the rate stands at one part in a
  million a year and a second moves no line: for a take, a resting order, a move into the
  margin row, a withdrawal to the wallet, a move back to the spot row and a cancel the
  chain's two answers (this read before the action, `coverLine` after its block) are the
  same figures, with no model between. The read is asked `FROM_MARGIN` before the withdrawal
  and before the move back alike: the one kind is right for both.
- PLANTED for `coverLineAfter` (in `service/src/cover.rs` and the query service), each run
  alone and put back, each red unless said:
  - the read says the line as it stands and does not run the action: one fault for a take,
    one for a resting order, one for a move, one for a cancel. Each is red AT THE DIRECT LINE
    of `line-after-each-action`: what the chain said before the action is not what it has
    after it (for the take, "told null before the action and has" a line).
  - a take is always tried as a spot trade; a take's side is turned; a resting order is
    always tried as a spot one: red at the same direct line.
  - a take is tried without the forced covers its action makes first
    (`cover-filing-written-ratio`: another line than the model's).
  - a refusal is not said (`margin-lent-out`: no refusal and no line where the model says
    `pool is lent out`).
  - the action is tried as nobody and not as the account that asks; the trial reads no
    funds; the trial is made at time 0 (`gap-cancel-own-margin-order`, the cancel of the
    lender's own margin order: `not owner`; `under the maintenance margin`; another line).
  - the cancel of the sender's own margin order is tried as any other cancel (the same step:
    `under the maintenance margin`).
  - the plain read `coverLine` answers for another market (the same play: no line where the
    model has one).
  - a take's least amount is not passed on; a resting order is always tried as a standard
    one. NO PLAY CAUGHT THESE TWO at first. `line-refused-as-the-action` (`tests/vectors-2`,
    written by the model) does: a margin sale that names a least amount it cannot get is
    refused `filled too little`, a margin ask under the market placed to rest only is
    refused `would cross`, and the read must say the refusal where a read that dropped the
    word says a line (the same sale and the same ask without the word are done a second
    later).
  - each of the four actions, which the service now runs by the function the read runs,
    without its covers (`cover-collect-for-payment`, `cover-payment-after-covers`: events
    of the covers missing).
  - THE TWO KINDS OF MOVE (`FROM_MARGIN` asked for a move back to the spot row and for a
    withdrawal to the wallet alike), three faults: the read tries a move out of the margin
    row as a move into it: red at the direct line of `line-after-each-action`, and in
    `margin-sell-borrows` (a line where the model says the refusal `collateral in use`). A
    move back to the spot row leaves half the amount in the margin row (the action the read
    tries; a withdrawal is as it was): red AT THE DIRECT LINE at the withdrawal, since what
    the read said for `FROM_MARGIN` is not what the chain has after the real withdrawal. A
    withdrawal leaves half the amount behind (the move back is as it was): red at the
    withdrawal's own transfer.
- NOT CHANGED: `public.entry` runs `enterPool`'s rules with no cover made first. No vector
  has an entry that makes a cover first.

HELD BY: every margin vector the chain test plays is played through the model in the test's
own process beside the chain (`tests/src/reads.rs`), and the three reads are held to the
model's own (`Model::position`, `Model::cover_line`, `Model::payable`) where a block begins
and when the play is over. The quote of a spot take that makes a cover first is held to the
take's own figures in the vector, as every other take's is (`tests/src/stage2.rs`).

## The tape: a forced cover's row (2026-12-23)

A forced cover that bought something has a row of its own on the tape, beside the trades'
(the model's `tape::Row::of_cover`, by the model's own function).

- WHAT THE ROW SAYS. One who owed the base was made to buy it: `side` BUY, `base` what was
  bought, `quote` what it cost. One who owed the quote had base sold: `side` SELL, `base` what
  was sold, `quote` what was bought with it. `px` is the cover's own average of those two
  amounts (the fee is in it, the charge is not); `time` is the cover's own second, which lies
  inside a quiet time where interest made the cover due; `seq` is event 13's. `cover` is true.
  NO ROW where either amount is 0: the cover has its number, and the tape no row of it.
- NOTHING ELSE IS FED BY A COVER: no candle, no last price, nobody's history. (A cover that
  moved the pool hands the pool's record as before, which feeds the pool's points.)
- HOW. `ex` hands the index service one record more for such a cover (kind `COVER`), counted
  with the market's records (`indexed { handed done }`), with a limit of gas of its own
  (`index::GAS_COVER`). Handing is queueing: the node runs the index service after the
  transaction, so a cover's record adds to its action only the queueing of one small record.
  The index service writes the ring's one slot in place and counts the record; it reads and
  writes no candle, no point and no line for it.
- THE RECORD'S SHAPE. What a row of the ring is of is its one member `side`, DECLARED with
  four values (`TapeSide`: Buy, Sell, CoverBuy, CoverSell), which pssz writes as one byte and
  reads back as one of the four. A record is 34 bytes as before, the ring 240 records, the row
  8,174 bytes. The read `trades { side cover }` answers the two apart.
- A CHAIN IS MADE ANEW FOR IT: a node refuses to install this over a chain whose ring was
  declared with a plain number in that place (`Incompatible update for table TapeTable`).
- HELD BY: every margin play of the chain test is played through the model beside the chain,
  and the tape the query service answers (`public.trades`, the newest 100) is held row for row
  to the model's own (`Model::trades`) wherever its newest row changed, and at the end; there
  `indexed` must say every record handed was indexed (`tests/src/reads.rs`). That nothing
  else is fed is asked at the end of each such play, of each market: the last price is the
  newest TRADE's of the model's tape (none where nobody traded); where the model's ring still
  has every row the market ever had, the candles of a minute are its trades put together by
  the minute, a cover's rows left out; and every pool point of a minute stands at a minute in
  which the play made a block (a cover's own second lies in the quiet time before). Two plays
  of `tests/vectors-2`, written by the model: `tape-first-row-a-cover` (the cover's row is the
  tape's first: no last price, no candle) and `tape-a-cover-after-a-trade` (the last price
  and the one candle are the trade's alone).
- THE LIMIT OF GAS of a cover's record is 300,000. Found by halving the limit under the two
  plays: the worst is the record that MAKES the market's ring (the first row of a tape),
  recorded at 210,937 and lost at 208,984; a record into a ring that is there is recorded at
  125,000. The worst leaves 29.7% of the limit unused (the rule of `index::GAS`: a quarter).
- PLANTED, 22 faults, each run alone and put back, each red:
  - in `ex`: a cover of a part of a group hands no record; what it bought and what it sold
    are handed in each other's place (`cover-stream-loan`: the tape is not the model's). A
    group covered whole hands no record; what the two covers of one action paid each other
    is left out of what was bought (`whole-cover-both-tokens-after`: bought 251 where the
    model says 500,501, and the other cover's row gone; `gap-every-group-both-tokens` does
    NOT see this one, no two covers pay each other there).
  - in `ex`, the record itself (`tape-a-cover-after-a-trade`, the tape row for row): handed
    as a trade's (`cover` false); the two amounts in each other's place; the other side; a
    number that is not the cover's; a price that is not the row's own. Handed and not
    counted: `indexed` says handed 5, done 6. The row's time is the block's, not the
    cover's own second (`cover-stream-falling`).
  - the limit of gas set to the figure at which the record was seen lost (208,984):
    `tape-first-row-a-cover`, "the tape of market 1 is answered []".
  - in the index service: a cover's record feeds the candles and the last price (the last
    price is answered the cover's, the newest trade of the model's tape is another); it
    feeds the pool's points (`cover-stream-interest`: a pool point in a minute in which the
    play made no block); the row is written as a trade's; the record is counted and no row
    written; the two cover sides are written as each other; they are read as each other; a
    cover that bought the base is read as a trade (`tape-a-cover-after-a-trade`); a cover
    that sold the base is read as a trade (`gap-every-group-both-tokens`).
  - in the query: the read says no row is a cover's; the read says the other side.
- NOT TESTED: that the index service turns away a cover's record that names a line of
  somebody's history, or a kind it does not know (`ex` hands no such record and nothing else
  may call it). The candles of a market whose ring is full (240 rows and more) are not put
  together again from the tape: there only the last price and the pool points' minutes are
  held. A pool point made by a cover's record in the very minute of a block would not be seen
  by the check of the minutes (the cover plays have their covers' seconds in quiet times,
  minutes from any block).

## The rate and a bound moved past it: the model's four plays, replayed (2026-12-23)

No rule changed here. The model's family `rate` (`vectors/stage2/rate-*`: `ex` lowers the
ceiling under a standing rate, with little lent and with the debt at its limit; raises the floor
over it; lowers the ceiling as the first action after a period's end) is replayed by the chain
test (`stage2_rate_*`) and agrees to the atom: the service's rate is the model's `catch_up`
itself, and the action `setParams` makes the market's clock step, with the old settings, before
the new ones are written.

- WHERE THAT STEP IS MADE. With margin open, the clock step of `setParams` is made by the
  wrapper of every action that names a market (`cover::covered`, the model's `Run::act`), before
  `two::set_params` runs; the step `two::set_params` itself makes first is the one that counts
  only where margin is not open.
- PLANTED in the service, each run alone under the replay named and put back, each red unless
  said:
  - the action `setParams` writes the new settings before the wrapper's clock step
    (`rate-step-in-the-action-that-moves-the-bound`, step 7: the rate stands at 23821962742
    where the file says it goes up to 25013060879);
  - `two::set_params` writes the new settings before its own clock step: NOT red under
    `rate-step-in-the-action-that-moves-the-bound` (the wrapper has made the step by then);
    red under the model's `params-set`, where margin is not open (step 7, the clock's average);
  - the rate's step is not told that the debt is at its limit
    (`rate-at-the-debt-limit-over-the-ceiling`, step 7: the rate comes down where the file says
    it stands);
  - the rate's step is given twice the ceiling that is set (`rate-over-a-lowered-ceiling`,
    step 21: the rate climbs past the ceiling);
  - the rate's step is given half the floor that is set (`rate-under-a-raised-floor`, step 8:
    the rate falls where the file says it is lifted to the floor).

## At the most an action is a collection only: collected, not done (2026-12-25)

The rule of 22 Dec ("at the most an action may collect, its payment still short, it is
refused whole") is turned round, as in the model (its notes, the section of 25 Dec). ONE
PLACE in the service, `cover::at_the_limit`, for every action that names a market but
`claim` and the two moves: `enterPool`, `enterInProportion`, `exitPool`, `placeLimit`,
`cancel`, `cancelAll`, `take`, `poke`, `setParams`.

- THE RULE. An action whose payment the pool's row cannot make, after it has handed over for
  as many covered borrowers as one action may (`collectMost`, 64 at the most), is ACCEPTED AS
  A COLLECTION ONLY. KEPT: the market's clock step, and the collection's hand-overs in its
  own order as far as `collectMost`. NOT KEPT: anything of what was asked, nor a cover that
  only the asked effect would have made due. Sent again, it finds that many fewer behind.
- THE CORNER. Nobody to hand over for as the books stood (or `collectMost` 0): refused whole
  with the text it had (`pool is still collecting from covered borrowers: try again
  shortly`, or `order too large to fill in one go right now: a smaller one will go`). So an
  accepted collection has always handed over for at least one.
- NOT TOUCHED: `claim` (paid as far as its row reaches), and the refusal `pool is lent out`
  (the pool's row is short for another reason than borrowers not yet handed over for).
- A MOVE IS NEVER A COLLECTION ONLY, BY CONSTRUCTION (settled 25 Dec). `toMargin` and
  `toSpot` are DONE, OR REFUSED: they go the way a claim goes (`cover::done_or_refused`,
  where `at_the_limit` is not asked, so the type of what they answer has no second shape),
  and each answers nothing, as before this series. WHY: a move pays between its sender's own
  rows and never from the pool's, so nothing of it comes to the most; and a move may stand
  in ONE transaction beside the sender's own transfer (the client's deposit and then
  `toMargin`; `toSpot` and then the transfer out). Were a move ever accepted as a collection
  only, the transfer beside it would still go, alone. A transaction of several steps is all
  or nothing. `poke` and `setParams` stay served: each stands alone in its transaction. NO
  TEST HOLDS that a move is not served at the limit: no play brings a move to the most, so
  such a test would have no fault to catch.
- THE ANSWER. Each of those actions answers `Outcome<T>`, pssz, one type of two shapes:
  `Done(T)` with what the action answered before (`()` where it answered nothing), or
  `Collected(u32)` with the number handed over for. No caller can take the second for the
  first. A TRANSACTION THAT IS IN A BLOCK IS THEREFORE NOT PROOF THAT ITS ACTION WAS DONE:
  the action's own answer is. No row and no event of its own says it: the hand-overs write
  the rows and events they always wrote.
- COST. One more collection of at most `collectMost` hand-overs, on the copy taken before
  the first: nothing linear in the borrowers of a market.
- THE READ `me.coverLineAfter` answers a third thing beside the line and the refusal:
  `collects`, the number the action would hand over for now, with `line` and `refused` both
  null. In the corner it answers the refusal, as the action would.
- `public.quote` DOES NOT SEE THE LIMIT. A quote is the trade with no payment made, so it
  never comes to the most one action may collect: it says the trade's figures where the
  action, sent at that moment, would collect only. The chain test therefore asks no quote
  before a step its vector says is a collection only (`tests/src/stage2.rs`); what is asked
  before such a step is the line after it.
- HELD BY: the model's vector `cover-collect-for-payment` (`stage2_cover_collect_for_payment`:
  the corner refused with each of its two texts, a sale that collects for 1, then for 12,
  and is done when sent again), and the
  package's own `collect-for-a-cancel`, `collect-lent-out-at-once`,
  `collect-lent-out-orders-first` (`own2_collect_*`). In `collect-lent-out-at-once` the
  collected sale is THE FIRST STEP OF ITS BLOCK, which is the only place the replay asks the
  read `coverLineAfter` (`tests/src/reads.rs`). Every answer of a served action, of every
  test of the bench, is also read from its bytes by the client plugin's own types and passed
  through the plugin's one function (`tests/src/bench.rs`, `plugin_reads`): the plugin must
  say done where the service said done, and collected with the same count where it said
  collected.
- PLANTED, each run alone and put back, each red (the tester stops at the first red test, so
  one fault a run):
  - `at_the_limit` refuses whole at the most, the rule as it was (`cover-collect-for-payment`,
    step 67, dave's sale: refused `pool is still collecting from covered borrowers: try again
    shortly`, expected to succeed);
  - a collection of nothing is accepted (the same play, step 65, the corner: succeeded where
    the file has the refusal);
  - the hand-overs up to the most are not made: only the one every action makes is kept (the
    same play, step 70: answered `{"collected":1}` where the file says 12);
  - the read `coverLineAfter` goes on to a line where the action would collect only
    (`collect-lent-out-at-once`, dave's sale: answered no refusal, no `collects` and no line,
    where the model's read says it would collect only, for 1);
  - the plugin's type of the answer has its two shapes in the other order (`plugin_reads`,
    at the first served action of the play: the plugin says the result could not be read
    where the service said done).
- A CHAIN IS MADE ANEW for this series: the actions' answers changed shape.

## A forced cover and the level limit: as many levels as a take, the rest from the pool (2026-12-25)

Settled on 25 Dec, as in the model (its notes, the section of that day). ONE PLACE in the
service, `cover::buy_exact`, the purchase of every forced cover.

- THE RULE. One purchase buys from at most `max_levels` levels of resting orders: the
  configuration's figure (`setMaxLevels`, 32 on a fresh service), the most an ordinary order's
  take may fill. A leg from the pool is not counted. What is then still to buy comes from the
  pool alone, at the pool's price, as far as the pool goes: the orders further on are not
  read, and stay resting.
- BEFORE, a purchase read and filled every level on its way, however many: the one loop of
  an action whose length the book set, and anybody can fill a book with small orders.
- COST. At most `max_levels` fills a purchase, and two reads of the best level for each (one
  for the pool's leg up to it, one for the fill), each a seek in the book's own index:
  nothing linear in the orders of a book. A purchase is one call: a cover in part makes one
  for all its steps of a token, a whole cover one for each token; an action that covers in
  several rounds makes several, each with the limit of its own.
- WHAT FOLLOWS (said, not built around). The covered pay the pool's price where a deeper
  book would have been cheaper, and never more than the pool alone would have cost them. The
  orders passed stay resting on the near side of the pool's price; the next taker of that
  side meets them first. Where the pool alone cannot supply the rest the purchase is short as
  it is with an empty book: a cover in part is made whole instead, a whole cover that is
  short is `fault: cover unsupplied`, both as before. No loss is booked by it.
- THE TESTED DESIGN HAS NO LIMIT: the model's judge pins where the two part
  (`a_covers_level_limit_is_this_models_alone`).
- HELD BY the model's vector `cover-limit-rest-from-pool`, new
  (`stage2_cover_limit_rest_from_pool`; the configuration at ONE level): a whole cover of
  1,001,036 base buys the 80,732 left of an ask at 152 and the other 920,304 from the pool,
  past a second ask at 152.25, whose maker's claim is then refused `nothing done`. No other
  vector moved, and every other chain test that makes a cover is as it was: none has a cover
  past its limit.
- PLANTED, run alone and put back, red: the purchase has no limit, as before (that play, step
  46, the `setParams` that raises the line: `4 transfers, expected 3`; the cover bought the
  second ask's 50,000 too, and the pool's row paid the orders' row 19,883,764 where the file
  has 12,271,264).
- THE DUST FRONT (a reading; nothing is built; worked in the model's notes, the section
  after that day's). Somebody can stand 32 very small orders at the best prices so that a
  large purchase spends its limit on them. From the rules here: a resting order is at
  least N5 (`math::minb`: 1/1023 to 1/512 of one whole base token, by its price's
  mantissa), which is not the least take's figure (`math::least_take`, asked in `take`
  alone), and a maker pays no fee: the front costs the placing, and is paid back at its
  own prices. It must stand at 32 DIFFERENT prices, and the grid (`clock::grid_bits`, asked
  in `place` when an order is placed) lets 32 prices lie no nearer than 3.1% of price in
  all: a purchase of under about 1.5% of the pool's reserve never reaches its limit by
  them, and an order within the 32 best prices is always bought from. A larger purchase
  can be made to pay the pool's price for the rest where deep orders rest behind the
  front: at most what the pool alone costs, and no loss is booked. Not settled here.

## Groups of borrowers a token: 16 as a market is made, 16 at the most (2026-12-25)

Settled on 25 Dec, as in the model (its notes, the section of that day). NO CODE OF THE
SERVICE CHANGES: it takes the model's default (`two.rs`, `MarginParams::defaults`) and the
model's `valid` (`two.rs`, `setParams`: `bad params`), and both moved there.

- THE RULE. A market is made with `stepsMax` 16 (it was 32), and `setParams` refuses
  `bad params` over 16 as it does 0. A token never has more than 16 groups of borrowers in
  use. While a group is free nothing changes; with all in use a filing joins the nearest
  group that counts less collateral than the borrower has (`margin.rs`, the filing), as
  before, now from the 17th on. A joiner is covered no later than on a step of his own.
- COST. The walks over a token's groups read at most 16 rows where they read 32, and a
  cover's bounded rounds, which count from the same figure (`cover.rs`: `2 * stepsMax + 8`
  before an action, `4 * stepsMax + 8` in a gap), are 40 and 72 at the most where they were
  72 and 136.
- A CHAIN IS MADE ANEW: a market made before keeps the 32 its row was written with, which
  `setParams` would now refuse to write again.
- HELD BY the model's vectors, all written again once with the figure (129 files carry the
  parameters): `stage2_margin_loan_refusals` gained a step (`stepsMax` 17 refused
  `bad params`, then 16 taken), and the package's own `own2_part_cover_many_steps`, whose
  twenty-four borrowers stood on more steps than a token may now have: the first twenty-two
  stand on sixteen, the last two join the group at step 504, one borrower stays with her
  group at her settling where a step of her own was free before, and the second cover takes
  two borrowers together. No action of it is refused. Every other file moved in the
  `stepsMax` lines only.
- PLANTED, run alone and put back, red: `setParams` takes `stepsMax` over the most (the
  figure held to 16 before the model's `valid` is asked): `stage2_margin_loan_refusals`,
  "step 15 (setParams by ex): succeeded, expected the refusal `bad params`".

## Building and testing

- The tests are compiled into the service crate (`#[path]` module in `service/src/lib.rs`): the
  tester's host functions are made by the `psibase::service` macro for the crate that holds the
  service only. `service/build.rs` lists the vector files (the tester has no folder listing).
- `tests/run.sh [filter]` after `build/env.sh`. There is one generated test per vector file:
  `vector_<name>` (dashes as underscores), so a vector runs alone; and one per file of the
  tested model's own answers, `tested::tested_<name>`.
