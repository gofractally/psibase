# `ex` (Rust service, package B): what the contract did not decide, and what the service does

The contract is `mocks/trade/build/` (`actions.md`, `service.schema`, `live.md`,
`tokens-contract.md`, `vectors/README.md`). This build follows change lists (1) to (10) for the
service `ex` and for the queries that `ex+1` can answer from `ex`'s own tables, and the index
service `ex+2` (trades, candles, pool points, a market's `last`, `prevClose`, `day`,
`indexBlock`; its tape by list (16): see "The index service"), and list (17)(i): a trade named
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
- The index is read ONE BLOCK LATE (`indexBlock` says which block it holds).
- NO QUERY SCANS. The tape is ONE row a market, read by its key (the next section). Every
  other list is one seek and a run of rows in key order, and everything is bounded per market.
  Bytes are key plus packed value, measured (the lines `MEASURE` of `tests/src/indexed.rs`):

  | Query | Index (key) | Kept per market | Cost of a trade |
  |---|---|---|---|
  | `trades`, `tradesAfter` | tape (market) | 1 row: a ring of the newest 194 trades | the row put back, 8,177 bytes (key 15 + value 8,162), one record of it changed |
  | `candles`, `Market.day` | candles (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 84 bytes rewritten: 504 |
  | `poolPoints` | points (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 76 bytes rewritten: 456 |
  | `Market.last`, `prevClose`, `indexed` | markets (market) | 1 row | 111 bytes rewritten |
  | `indexBlock` | head | 1 row for the service | 16 bytes rewritten |

  A trade: 15 rows written, 9,264 bytes; none of them is a new row but the ring at a market's
  first trade, and a candle and a point when an interval starts (160 bytes an interval, until
  its 1,440 are there). A pool change without a trade: 8 rows, 583 bytes. A market at its
  bounds holds 17,282 rows, 1,390,688 bytes (1.39 MB), whatever is traded. The service's own
  cost per trade besides: the 74 bytes of the record in the block and one row (the seq counter,
  list 8).
- `Px` packs to 6 bytes in pssz as a member struct (list 14 says 5: `m` 4 and `x` 1; the sixth
  is the packing's, for a struct inside a struct). The ring's own price (`TapePx`) is a
  fixed-layout record and packs to the 5.

### The tape is one row (list (16) iii)

The owner: "we only need to keep the matched trade history for however many records we can pack
in 8kb circular buffer in a single row in the DB".

- THE ROW (`index-service/src/lib.rs` `TapeRow`, `index-service/src/tape.rs`), all of it pssz by
  psio's derives, nothing packed by hand:

  ```
  TapeRow   { market: u32, written: u64, ring: [TapeTrade; 194] }                           8,162 bytes
  TapeTrade { seq: u64, time: u32, side: u8, base: u64, quote: u64, fee: u64, px: TapePx }     42 bytes
  TapePx    { m: u32, x: i8 }                                                                    5 bytes
  ```

  `TapeTrade` and `TapePx` are fixed-layout records (`definition_will_not_change`: a record's
  bytes are its fields' and nothing else, 8 + 4 + 1 + 8 + 8 + 8 + 5 = 42), and an array of them
  is its records one after another. The row is an ordinary table row (an extensible record: a
  2-byte header, then 4 + 8 + 194 x 42). So the value is 8,162 bytes WHATEVER it holds: the
  size is exact, not a bound, and no test has to search for a worst content. Under its key
  (15 bytes) the row is 8,177.
- N = 194 (`tape::TAPE`), the most records for which the packed value is at most 8,192 bytes
  (`tape::ROW_BOUND`): a 195th would make it 8,204. The seven fields cannot be under 42 bytes
  as fixed-size fields, and 195 x 42 = 8,190 leaves 2 bytes: 195 would fit only in a row that
  holds nothing but a 2-byte cursor, with no market (a table's key is taken from its row), no
  count of trades (which `known` needs) and no header. The plain table row was taken, at the
  price of that one record.
- THE RING: `written` counts the market's trades ever written, and trade k (from 0) lies in slot
  `k mod 194`. The row has all its slots from the market's first trade (the unused ones are
  zero records), so it never changes size, and a trade's work is the same at the first wrap
  and the thousandth.
- A TRADE WRITES IN PLACE: `ex+2` reads the row's bytes, overwrites one 42-byte record and the
  count through psio's mutable view (`PsszMutView`; pssz-spec section 17: a fixed-size value
  overwritten in place leaves the bytes canonical), and puts the bytes back. No other record is
  unpacked or packed. The row is still put back WHOLE: the service's `kv_put` takes a value, not
  a part of one. That is the ring's cost (the table under "Before and after").
- THE ROW IS MADE BY A MARKET'S FIRST TRADE, whole (`TapeRow::empty`, packed once by the
  coder). The other choice, with the market (its first record is the pool `createMarket`
  makes), would put 8 KB under every market made, traded or not, and `createMarket` has no fee
  of its own in stage 1. A market that never trades holds no ring; `trades` of it is empty and
  `tradesAfter` says `known: true` with no rows.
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
- THE QUERIES READ ONE ROW EACH: the market's ring by its key, 8,162 bytes of value under 15 of
  key: no seek and no run (and `indexBlock`, where asked, the head row as before).
  `trades(market, last, before)`: the ring's records under `before`, newest first, at most
  `last` and at most 100; a page older than the ring's oldest record is empty.
  `tradesAfter(market, after)`: the records after `after`, oldest first. The ring holds 194,
  under the 500 a call may give, so `more` is never true (it is answered as the schema asks).
- `known`, THE READING TAKEN: `known` is false when the ring HAS DROPPED a trade and `after` is
  older than its oldest record's seq; true otherwise, and for a market with no ring. So `known:
  true` says exactly "`rows` are every trade after `after`". List (16) says "`known: false`
  when `after` is older than the ring's oldest"; to the letter that is also false for `after:
  0`, or any seq before the market's first trade, on a ring that has lost nothing, where the
  answer IS everything. `after` need not be a trade's seq (the plugin asks from 0 and from its
  own mark, a block's last seq). This is the rule `MockEx` already had, and it CHANGES what
  the service said before the ring: `known` was then "`after` is a record of the tape", false
  for 0 and for a block's last seq.
- WHAT FOLLOWED outside the two services: `MockEx` (`mock-backends/src/ex.rs`, the stand-in of
  the plugin's and the terminal view's tests) keeps 194 (`TAPE_KEPT`, a copy by hand of
  `tape::TAPE`: no test of this package holds the two equal), a trade row without `poolBase`
  and `levels`, and the `known` rule it had. The plugin's wire type for a trade never read the
  two fields. The picture's own 500 (`client-plugin/src/picture.rs`) stays: it is the device's
  bound on what it has heard, which live.md 5 calls its own; only its comment said the node
  keeps as many. The shared vectors and the model hold events, not index rows: unchanged.
- BEFORE AND AFTER, the tape of 500 rows as built (1def3618d1) and the ring:

  | | One row a trade, 500 kept | The ring |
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
  - `the_ring_row_is_the_most_records_that_fit_in_8192_bytes`: N one too many (195, "the row is
    8204 bytes"); N one too few (193, "has room for one more record").
  - `the_ring_holds_exactly_the_newest_trades_in_order` (N - 1, N, N + 1 and 3N + 5 trades): a
    trade written one slot on; the wrap overwriting the newest; the count not raised.
  - `a_page_of_trades_goes_back_across_the_wrap`: the order reversed; `before` taken as "up to
    and with".
  - `trades_after_knows_the_rings_oldest_and_not_what_has_left`: `known` for a seq that has
    left; the ring's oldest not known; not known while nothing has left.
  - `the_tape_the_candles_and_the_points_are_what_was_traded` (a chain; every row against event
    3's own fields): a record's `quote` and `fee` swapped; the block's time left out; the ring
    put under another market's key; the ring started again by every trade; `trades` without
    its `before`; `tradesAfter` with the rows of another seq.
  - `only_the_newest_trades_candles_and_points_are_kept` (a chain; the stored row's bytes after
    1, N - 1, N and N + 1 trades, and the ring after 1,445): a page of more than 100; `known`
    true whatever the seq; the gas limit under the worst record (a).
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
- The tape names nobody either: neither the hand-over record nor the ring's record holds an
  account.

### Can a record be lost? (the hand-over to `ex+2`)

- WHAT HAPPENS WHEN AN INDEX CALL FAILS, as the node is built (INDEX-THREADS.md, "How an event
  fails"): the event's writes are undone, the node keeps a row in its table of failed events
  for an hour (read by privileged services only), and THE BLOCK GOES ON: the trade stays done.
  An index service on thread 2 cannot refuse the action that made the record; only the
  hand-over call itself can (`indexEvent` is refused inside the transaction when the node will
  not take the request, and then the whole action is refused).
- So it is made impossible by construction, not caught afterwards:
  1. The work of one record is FIXED: one market row read and, for a trade, the market's ring
     row (8,162 bytes from its first trade on); at most 15 rows written and 12 removed, every
     key and value of a fixed size. Nothing a trader chooses adds work: not the levels crossed,
     not amounts, not the market, not the time, not how many trades the ring holds (one record
     is overwritten where it lies). A record only selects among the branches (trade or pool
     change; the market's first trade or a later one; candle and point of each interval new or
     there; each list full or not).
  2. The WORST record takes the dearest branch of each, and there are two to measure, because
     a market's first trade cannot have a list of candles to trim:
     (a) a trade that starts a new candle and a new point in all six intervals with all twelve
     lists full: 15 rows written, 12 removed, the ring written in place;
     (b) a market's FIRST trade, which packs the ring row whole, with its six lists of points
     full (pool changes only, before): 15 rows written, 6 removed.
     MEASURED by bisection on the stated gas (`build/runs/gas.py`), with the ring and the
     74-byte record: (a) recorded at 678,750 gas, lost at 677,500; (b) recorded at 615,078,
     lost at 611,406. With one row a trade (500 kept) the worst was (a) at 691,250. (A pool
     change is cheaper than either: no candle, no ring.)
  3. `ex` states 1,000,000 gas a record (`index::GAS`), as before the ring: the measured worst
     and 47%. The margin is for the compiled code, the only thing the count depends on:
     another compiler or library version moves it; no data does.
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
  does control is how many records there are (one per action that trades or changes a pool,
  each billed its stated gas to the sender) and how many markets exist (1.39 MB each at most,
  made by `createMarket`, which has no fee of its own in stage 1; the ring's 8 KB of it only
  once the market has traded).
- THE CHECK THAT SHOWS A LOSS (built): `ex` counts the records it hands over, per market
  (`PoolRow.handed`; not the seq counter, which is one number for the service and counts
  trades only), and `ex+2` counts the records it indexed (`MarketRow.records`). The query
  `public { indexed(market: N) { handed done } }` gives both: two row reads. `done` is read one
  block late, so right after an action of the market it is behind by that block's records;
  a block later the two are equal unless a record was lost, and they then stay apart for good.
  COST: 8 bytes in the market's pool row, which every action that hands a record over already
  writes, and 8 bytes in `ex+2`'s market row, which every record already rewrites: no new row
  and no new write. Tests: the worst-record test asks it first (1,446 handed, 1,446 done), and
  with the gas limit planted too low it is that line that fails ("records were lost").
- `tradesAfter.more` can never be true while the ring holds 194 and a call gives 500; it is
  answered as the schema asks.
- `prevClose`: the `px` of the last trade before the day of the newest one, or, when nothing
  has traded today, of the newest one. `day`: the D1 candle of today, null without one.
- Lists 13 and 14: `last`, `prevClose` and a candle's open, high, low, close are the trade's
  `px` (`Px { m, x }`, compared by `x` then `m`); every trade sets them. List 12's rule for
  small trades is withdrawn and nothing of it is left.
- An `index` call that is not from the node for `ex` (anybody may push the action in a
  transaction) writes to the service's chain rows, which no query reads; a request to the index
  thread by another service is refused ("not ex"). The second is not tested: it needs another
  service that emits.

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

## Building and testing

- The tests are compiled into the service crate (`#[path]` module in `service/src/lib.rs`): the
  tester's host functions are made by the `psibase::service` macro for the crate that holds the
  service only. `service/build.rs` lists the vector files (the tester has no folder listing).
- `tests/run.sh [filter]` after `build/env.sh`. There is one generated test per vector file:
  `vector_<name>` (dashes as underscores), so a vector runs alone.
