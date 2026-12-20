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
- UNDER STAGE 2 (`actions-2.md`, the note of 19 Dec at rule 4; `tests/src/proportion2.rs`). The
  rule is not changed, and the service's read was already what the note asks: it answers from
  `ex`'s own figures and makes no `Act`, so it steps no clock and is stopped by nothing. What
  stage 2 adds is two ways to get it wrong that no test of stage 1 could see. (1) THE POOL'S ROW
  OF THE TOKEN SERVICE IS NO LONGER THE MEASURE: it also holds what the exit queue has put aside
  (I1'; with debt, more). The test puts dues aside, moves the price so that the row is in another
  proportion than the pool, and holds the read to the figures; then ONE TRANSACTION of `poke`,
  the read and `enterPool` with its answer converts nothing. (2) THE READ IS NO CLOCK STEP: with
  shares waiting and the price off its average, a read in a later block leaves every row of `ex`
  as it was (`Bench::picture` now holds stage 2's rows too) and says nothing, and the `poke`
  after it finds the whole step still to be made. The same is held on a market from before the
  upgrade (`tests/src/upgrade.rs`: the read gives it no row of stage 2), by the four
  `proportion-` vectors through the picture, and by the world that writes down what it is asked
  (it has stage 2's rows now, each saying its name).
  NOT HELD HERE: when an answer is exact for a later entry once covers exist. In this build the
  only thing a clock step moves in a pool is the exit queue's slice, and after a `poke` in the
  same transaction nothing is left of it; what a cover made before the entry's legs does to the
  answer is 2d's, and the model's text on it was still moving on 19 Dec. The stage 2 driver
  knows the action; no vector this build plays has it (`hold-read-answers` needs covers).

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
  pool is not read a second time between the figure and the entry. **Stage 2:** the action's
  own clock step and its covers go before that line, on the same rows ("Rule 4c under stage 2"
  below).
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

## Stage 2 (package B2), sub-stages 2a and 2b: what `actions-2.md` did not decide, and what the service does

Built: the margin account (rules 12, 22, 23, M1), the wall (S2, I10), the clock and the average (C1,
C2), the band (9b's price bound), a margin take that borrows nothing (9m), 6m, rule 19 (`poke`), rule
20 (`setOpen`), rule 21 (`setParams`), events 8, 10, 16, 17. With these two sub-stages alone `BUILT`
was MARGIN | BAND = 3; with 2f (below) it is 35, with 2c and 2d (further below) 47, with 2e (the
last section) 63 (`service/src/params.rs`).

- STATE. Everything stage 2 stores is in NEW tables (9 `Config2Table`, 10 `ParamsTable`, 11
  `ClockTable`, 12 `PositionTable`); no table, row or index of stage 1 is changed. The chain's upgrade
  check (`Packages::setSchema`) refuses a removed table, a row that does not evolve and any change of
  an index; it does not look at actions or UI events, which `tests/src/upgrade.rs` covers by sending
  stage 1's actions packed by stage 1's schema.
- A MARKET MADE BEFORE STAGE 2 has no parameters and no clock. At its FIRST clock step it gets the
  defaults AS THEY STAND THEN (written; event 16) and its clock starts at the pool's price with
  `time = now` (event 8), as a new market's does at `createMarket`. A market nobody names is not
  touched.
- C1 IS ONE FUNCTION (`Act::clock_step`), called by `Act::new` right after `no market`, so before the
  action's other checks. A refusal undoes it, so the order cannot be observed. `cancel`, `claim` and
  `cancelAll` make their `Act` with `Act::quiet` (no clock step, nothing of stage 2 read); `open`,
  `openMargin` and `setMaxLevels` make no `Act`.
- S2 IS ONE FUNCTION (`rules::debit_margin`): the only code that names a margin row as `from`. Its
  callers at 2a: rule 12's two moves out, and the sender's own payments in a margin take. (The
  cover step came into it with 2d: see there.)
- `MarginParams` is ONE STRUCT, read once per action by the clock step (`Act::params`); no constant of
  stage 2 is in the rules. The P table's defaults are `MarginParams::DEFAULTS`, which the service's
  `Config2Row.defaults` starts as and `setParams(0, ..)` replaces.
- `MarginParams` HAS 37 FIELDS (2026-12-19, with the model at 76226001a9), and they are NOT the 37
  that were first pushed: `minPosition` (atoms, default 10,000) came in after `protectWeakest`, in
  the middle of the struct, as `service-2.schema` has it (with the model at 6b68675be9: 38 fields,
  also pushed), and `coverStepPpm` is STRUCK (the coordinator's 22:30 decision, D: no rule reads it
  since K3 takes the least that leaves the position inside); the order of the others is unchanged
  (`coverRewardPpm`, then `coversPerAction`). The struct is the two stored rows
  (`Config2Row.defaults`, `ParamsRow`), `setParams`' argument and event 16, so a row or an event
  of either earlier shape does not read as one of this. NO CHAIN RUNS STAGE 2; an upgrade from a
  stage 1 package finds no such row (`tests/src/upgrade.rs`).
- `coversPerAction` IS FROM 1 TO 8 (22:30, G): 0 is `bad params` also where nothing can be
  borrowed. Vector `tie-covers-per-action`.
- RULE 21's TIE (`MarginParams::tied`, asked with the bounds by `valid`; `actions-2.md` rule 21,
  the lines (1) to (4)) is whole in this build although nothing can be borrowed in it: the
  parameters a market keeps are the ones the later parts will find. `setParams` is the only
  way in, so `createMarket` refuses nothing of it. Vectors `tie-band-off`, `tie-cushion`,
  `tie-interest`, `least-floor`, `params-bad-each`. The four vectors whose parameters are past
  the tie (`config.byHand`) are the model's alone: no chain can be put in their state.
- THE KERNEL (`log2_q32`, `exp2_int`, `decay`, `pow_q64`, `ema`) is the model crate's
  (`ex_model::clock`), one copy for the model, the service and the plugin, like `px_of_pool`. What C2
  and 9b make of it (`math::slow_after`, `math::ref_reserves`, `math::Band`) is written in the service
  from the text, not taken from the model.
- `built` IS THE VECTOR'S (since the model's 4e1d285ec9 says 63, what this build has). Event 17 and
  the final `config { open built }` are compared with the vector as it is written: a build that falls
  behind the model's figure is red there (planted fault SO5b: `BUILT` without LEND, red under a
  vector that opens no lend order). Until then the vectors were written by a model whose `built`
  was larger, and the driver held the figure to this build's own.
- RULE 20's ORDER (`not owner`; `not built`; `missing part`) makes a part this build lacks answer `not
  built`, also where the same bits would miss a needed part.
- DECLARED NOW, BUILT LATER: `payBack` and `cover` are actions of this build so that their shapes are
  fixed, and answer what the rules give while their part is closed or nothing is owed (`margin not
  open`, `bad price`, `nothing owed`). `TakeResult` has its four new fields (`borrowed`, `repaid`,
  `covers`, `stopped`); the first three are 0 in this build. (`claimExit` and `cancelExit` were of
  this kind until 2f built them.)
- A margin take that needs more than the account holds answers `borrowing not open` (9m step 3): BORROW
  is not a part of this build, so it cannot be opened.
- THE QUERY SERVICE is package C2's. Changed here: `config.marginOpen` reads bit 1 of `open` (it was
  the constant `false`), and the dry runs (`quote`, `entry`) read the stored parameters and clock and
  step nothing (their `now` is 0): with BAND open they bound a pool leg by the average as it was
  stored, which an action of a later block first moves.
- STAGE 1's JOIN (`tests/src/join/rig.rs`) compares the chain's events with stage 1's mock byte for
  byte: the events stage 2 adds (16 and 8 at `createMarket`, 8 whenever a clock advances, whatever is
  open) are left out of that comparison and still sent to the plugin, which passes over a number it
  does not know (`client-plugin/src/wire.rs`, `event`).
- A STAGE 1 PAGE ON A STAGE 2 CHAIN is sent events 8, 16 and 17 (10 for its own account), and with the
  exit queue open 12 (14 for its own account), and passes over them: its picture is what it would be
  without them. Held by `tests/src/join/fold.rs`,
  `a_stage_1_picture_passes_over_the_events_stage_2_adds`, which first shows that all six numbers
  reached the plugin and then compares the picture kept with a fresh read. Its planted fault: the
  plugin's `event` reading an unknown number as `configChanged` instead of nothing.

### The stage 2 vector driver (`tests/src/driver2.rs`)

- One block per distinct `time` of a vector, at exactly that time (C1 reads it); steps of one time are
  transactions of one block, with a marker (`setOpen` of the value that stands) between them so that
  the block's events can be cut per step and compared IN ORDER.
- A vector is NOT PLAYED, and says so, when it is `modelOnly` or needs a part this build lacks: the
  test then passes having compared nothing. The line "played, N steps" is the only evidence of a run.
- The final queries only stage 2's query service answers are not asked; those that are a stored
  figure (`config { open built borrowSince defaults }`, a market's `clock`, `params`, `queue` and,
  since 2c, `debt`, `me.position`, `me.margin`, `me.exit`) are compared with the service's own rows.
- Not checked: that a refused step changed nothing (a refused action cannot keep a change, so no
  fault in the service could make that check fail). (At 2a also S2 on the transfers, when no action
  took from another account's margin row at all; since 2d the audit holds it: see "The driver, for
  2c and 2d".)
- THE PLANTED FAULTS of stage 2 are `service/tests/faults/` (`faults.py`, its list `fault_list.py`): one
  fault a build, each with the test that must go red from it and no change of the interface.
  Every plant is whole lines of the source as rustfmt leaves it and is in its file EXACTLY ONCE:
  `faults.py` looks at the whole list before it plants anything, and a text that is not there or is
  there twice fails the run (`faults.py --check` is that look alone). A table moved to an
  index no table has cannot be planted: the table macro refuses a gap, so the upgrade's fault of that
  kind is two tables changing places, which the chain's check refuses. A change that no input can tell
  from the code as it is is no fault: the list keeps it, with the reason, under EQUIVALENT.
- THE MODEL'S PEOPLE ON A CHAIN (`tests/src/people.rs`, 2026-12-19). Where a tie is broken the model
  orders people by name; a chain's table lists accounts by account number, and the numbers need not
  stand in the order of the names. Decided: the model and the vectors do not change, a name of theirs
  stands for a person, and the people stand in the order of their account numbers. So BOTH vector
  drivers play a vector under other names: a pool of names no vector uses is put in the order of its
  ACCOUNT NUMBERS and handed to the vector's people in the order of the model's names, and the
  vector is rewritten in every place it names a person before it is played (`people::on_chain`; a
  failure's words end with who is who). The look is made again before each vector, from the numbers:
  an order that disagrees plays nothing. THE JOIN RIG cannot rename: it gives the chain and the mock
  the same names and compares their events byte for byte. `Rig::person` refuses a person whose
  name and number disagree with the people it has; its three (`alice1`, `bob2`, `karol3`) agree
  under the numbers of this tree, and under other numbers the join tests stop there with the words
  for naming them anew.
  SINCE THE MERGE OF 29c75c5890 (head's long account names) THE NUMBERS OF THIS TREE DO NOT FOLLOW
  THE TEXT: by their first letter names run e a o r i n t s l d h m c u y g b p k w f v j z x q,
  digits 1 2 0 3 9 4 7 8 5 6, and a hashed name is above every coded one. `bob2` is above `carol3`,
  so the rig stopped every join test at its people with those words (seen at the merge), and its
  third person is now spelled `karol3`. THE RIG JUDGES A PERSON BY THE SPELLING IT GAVE the model
  and the chain (`Rig::people`), not by the text of the account's number: for a hashed name that
  text is `#` and the number, which stands elsewhere among the names than the spelling the model
  orders the person by (stage 1's test of a hashed person, `tkbznonku` beside `karol3`, is refused
  under the number's text; fault RG4).
  UNTIL THEN the numbers followed the text (a name's rank in the dictionary), and nothing could
  show a rig that sorts the pool by NAME to be wrong on a chain. The rule is
  therefore also held under numbers that do not follow the text (a name read from its end), which
  both a pool handed out as it comes and a pool sorted by name fail. Nothing in 2a, 2b or 2f reads
  a table of accounts in its own order but the audits, which sum; the first rule that does is the
  weakest position's tie (2d).

## Stage 2, sub-stage 2f: the exit queue (rules 18, 18s, 18b, 18c, 4n; events 12, 14)

Built: `exitPool` behind QUEUE (rule 18), the slice at every clock step (18s) and the net entry (4n),
`claimExit` (18b), `cancelExit` (18c), the QUEUE custody row, events 12 and 14, I1', I5', I12, I13's
three bounds. `BUILT` = MARGIN | BAND | QUEUE = 35. The code is `service/src/rules/queue.rs`.

- STATE. Three NEW tables: 13 `QueueTable` (one row a market: `qg`, `retired`, `paid_at`, `qcarry`,
  the count of exit rows, EXITDUE, and the list of live generations), 14 `QGenTable` (key `(market,
  g)`), 15 `ExitTable` (key `(account, market)`). These are the keys `service-2.schema` gives and no
  other index is made. No table of past exits: a row is erased when its last atom is claimed.
- A MARKET NOBODY ASKED TO LEAVE has no queue row; its clock step then costs one read (the missing
  row) for the whole queue.
- THE LIVE GENERATIONS are a list in the market's queue row (4 bytes each; never more than
  `exit_generations_max`, 8 at the defaults, and by rule 18 (g)'s argument never more than 6).
  A slice reads exactly those generations by key, so it never walks the table. The list is the
  generations with `QR > 0`; a generation with `QR = 0` whose leavers have not all claimed keeps its
  row and is not in the list.
- EXITDUE (per token) is kept in the queue row and, per generation, in its row. The text counts it
  with the pool's debt figures; 2c's table does not exist yet and the queue row is read by the same
  code that changes it.
- u256 is `psio::pssz::Uint256`. `accBase`, `accQuote`, `acc0Base`, `acc0Quote` are that (A2 of
  2026-12-18, run 2). The widths 2^160 (`qacc`), 2^112 (`QS`) and 2^32 (units a share at a new
  generation) are constants of `queue.rs`: the text fixes them and P does not hold them.
- THE WIDE ARITHMETIC is the model crate's (`ex_model::wide`), one copy, like the clock's kernel.
- `exitPool` BEHIND QUEUE does not read `atLeast` (nothing is paid by the action) and answers `(0, 0)`.
  Its signature is stage 1's.
- THE ORDER OF C1 AND `insufficient shares`: the clock step runs in `Act::new`, so before the check;
  the model checks first. A refusal undoes the step, so the order cannot be observed.
- `setParams` that changes `exitDay` drops the market's carry (`qcarry`), as the model does
  (`exit-queue-carry-after-params`).
- EVENT 12 is one per generation the action changed, in the generation's order. When only `retired` or
  `paidAt` changed it is carried by the newest generation that has a row.
- THE QUERY SERVICE's dry runs make no slice (`query-service/src/reader.rs` answers no queue): a
  quoted entry does not net against the queue. `rules::queue::exit_figures` gives a leaver's waiting
  shares and claimable amounts from the two rows, for the queries when they are built.
- GUARDS THAT NO ACTION OF THIS BUILD REACHES, and so no test shows: `pool is lent out` (needs LEND),
  `fault: exit`, `overflow`. 18s's cut of a slice to `R[t] >= SD[t]` is 2c's: nothing is lent here.
- WHAT NO VECTOR THIS BUILD PLAYS REACHES, and the direct tests that do (`tests/src/direct2f.rs`; each
  goes red from the planted fault named, and the vectors passed with it):
  the market's last exit row burning ALL of RETIRED when the leavers before it left it a share (18b (2);
  Q27: two cancels round down, the third leaver's generation holds a share more than he put in, and
  after his claim QUEUE(M) is empty and the share token's supply is T);
  a further request staying in the generation that takes joiners (18 (e); Q32: events 12 and 14 name
  generation 1 again);
  a slice over two live generations paid at the figures before the slice (18s; Q33: it differs from
  paying the second at what the first left only by an atom, and only when the slice is a large part of
  the pool, so the test trades until the two differ and says so);
  `exit_figures` counting what a row was owed when it asked again (Q46: the figure against what
  `claimExit` pays);
  the carry kept when an entry nets (4n; Q21b: with under half a share a second and an entry every
  second the rate still pays its part).
- 4n's "THE ENTRY'S SLICE DOES NOT CHANGE `paid_at`" cannot be seen from outside, so no test holds it:
  wherever that slice runs with a generation live, `paid_at` is the block's time already (the entry's
  own clock step wrote it, or an earlier action of the block did; `fault_list.py`, EQUIVALENT, has the
  cases). The half that can be seen is `qcarry`.
- I12 IS CHECKED EXACTLY, and it walks a market's exit rows. The service never does (every action
  reads the sender's own row by key); the test bench reads the whole table. If a query ever needs a
  market's leavers it needs an index `(market, account)`, which the chain's upgrade check may refuse to
  add to a table that exists: decide it before a chain is meant to live.

### The driver, for 2f

- I13: `exitPool` with QUEUE open makes 1 transfer, `claimExit` at most 3, `cancelExit` at most 4.
- `audit2` after every step: I1' and I5' on the Tokens rows; the stored list of live generations
  against the rows; the count of exit rows; EXITDUE against the generations' sum; each generation's
  `n`, `QS` and `QS < 2^112` against its leavers; I12 with no rounding allowed.

### Measured at 2a, 2b and 2f (`tests/src/measure2.rs`; `tests/run.sh measure_` prints the lines)

How: a psitest chain that bills as a network does (`VirtualServer` enabled, a billing token of the
test's), every measured action one transaction of its own block, paid by its sender. TIME is
`total_time` of the `ex` action in the trace (the action with all it calls), the least of the runs
(15 where the action repeats, else 3; the median is up to twice that on a machine that is building
besides); BYTES are the billed bytes the transaction's actions stored, as `transact` settled them;
FUEL is the billing event's cost in the billing token's smallest unit at a NEW chain's prices (about
26.3 a billed byte, 1 for the time, the transaction's own bytes for the network). Taken on 2026-12-18
on an Apple-silicon workstation, release build.

| action | time | billed bytes stored | fuel | asks of `tokens` |
|---|---|---|---|---|
| `poke`: C1, 0 lend levels, no queue | 53 us | 0 | 69 | none |
| `poke`: C1 and a slice over 1 live generation | 92 us | 0 | 69 | none |
| the same over 2, 3, 4, 6, 8 generations (rows set by hand) | 110, 128, 147, 173, 202 us | 0 | 69 | none |
| the same over 16, 32 | 304, 568 us | 0 | 69 to 70 | none |
| the same over 3 generations MADE BY ACTIONS (`exit-queue-three-generations`' set-up) | 130 us | 0 | 69 | none |
| `take` from the spot row, the pool alone (stage 1, for comparison) | 223 us | 948 | 25,042 | 2 transfers, 1 read |
| `take` in margin mode, the pool alone | 234 us | 948 | 25,042 | 2 transfers, 2 reads |
| the same, the first (it makes the margin row of what it buys) | 221 us | 1,065 | 28,119 | 2 transfers, 2 reads |
| `take` in margin mode, the pool and one level leg | 540 us | +2,041 -213 | 48,189 | 4 transfers, 4 reads |
| `toMargin` (the first makes the row and the position) | 153 us (130) | 390 (633) | 10,340 (16,732) | 1 transfer, 3 reads |
| `toSpot` | 170 us | 390 | 10,340 | 1 transfer, 2 reads |
| `credit` | 112 us | 0 | 69 | 2 reads |
| `exitPool` behind QUEUE, the market's first | 164 us | 1,229 | 32,423 | 1 transfer, 1 read |
| `exitPool` behind QUEUE, a further request | 191 us | 378 | 10,038 | 1 transfer, 1 read |
| `claimExit`, a part (the row stays) | 257 us | 1,385 | 36,500 | 3 transfers, 1 burn, 2 reads |
| `cancelExit` (the row and its generation go) | 289 us | +1,813 -632 | 31,134 | 4 transfers, 1 burn, 2 reads |
| `enterPool` with 4n's net | 334 us | 1,715 | 45,205 | 3 transfers, 1 mint, 2 reads |

- A SLICE costs about 78 us and 16 us a live generation (the two divisions of 256 bits and the row),
  and stores nothing: every row is rewritten at its size. Each generation paid adds one event 12 of
  169 bytes. Rule 18 (g)'s figure, a slice over 8 generations: 202 us, 0 billed bytes, 10 events
  (1,536 bytes). EIGHT LIVE GENERATIONS CANNOT BE MADE BY ACTIONS (18 (g): never more than 6, 3 in a
  pool under 2^48 shares), so the rows of 2 to 32 were written by the tester between blocks (one
  generation's waiting shares spread over `k`); three made by actions cost the same as three set by
  hand (130 and 128 us).
- WHAT AN ACTION STORES IS THE TOKEN SERVICE'S LOG: one row a transfer, with the memo and the `data`
  `ex` gives it (about 390 billed bytes for a move, 474 for a leg of a take), kept by the token
  service for its retention. `ex`'s own rows are rewritten in place: C1, `credit` and a slice store
  nothing. A margin take costs what a spot take costs (one more read).
- NOT MEASURED HERE: a cover step, `cover`, C1 with rate steps, a take with cover steps in front,
  5,000 positions in the weakest index (built with 2c and 2d, and not measured yet); C1 with lend
  levels, W and C6 (built with 2e, and not measured yet).

## Stage 2, sub-stages 2c and 2d: what is owed and the covers (C3, C4, C4b, M1 to M4, K1, K3 to K5, rules 9m, 14, 15; events 7, 13, 18, 19)

Built, with the model at 76226001a9 and K1's turn with the model at 459d3260b9: the debt of a
market's two tokens and its shares, the rate and
its gate (C3), interest in the clock step with its bound (C4, C4b), borrowing in a margin take (9m,
M2 to M4 with the least position), the moves of rule 12 under the line, `payBack` (rule 15), the
weakest index, the cover step (K3 to K5), K1 with K1a, K1b and K1c, `cover` (rule 14), what is taken
out waiting for the covers (event 18), events 7, 13 and 19, and the exit slice within the debt
limit. `BUILT` = MARGIN | BAND | BORROW | COVER | QUEUE = 47. The figures are
`service/src/debt.rs` (pure), the steps `service/src/rules/debt.rs`, a trial
`service/src/rules/trial.rs`, the actions of rules 12, 14 and 15 `service/src/rules/two.rs`.
NOT BUILT WITH THESE TWO: lend orders (2e: M3's depth `B`, K2 and K2a, C4's lenders' part, events 9
and 11), which the last section of this file builds; 2g; the stage 2 query service. Without a lend
order a market has no lendable level: `B` is 0, K2 never ends a leg, the pool keeps all the interest.

- STATE. One NEW table, 16 `DebtTable`, key `(market, t)`: two rows a market (`t`: 0 base, 1
  quote), with the figures of event 7 that are 2e's kept at 0 so that the row and the event have
  one shape. And ONE NEW INDEX on table 12 (`PositionTable`, a table of stage 2: no chain has
  it): THE WEAKEST INDEX, secondary key 1, `(market, t, rkey, account)`: the place of the token a
  position owes (2: it owes nothing), then `rkey = floor(collateral * 2^96 / debt shares)`
  (`debt::rkey`, the model's), then the account number. `weakest(t)` is the first entry of
  `(market, t)`: ONE READ, no scan; the first that is not the sender's is a second read at most. A
  TIE between positions equally weak is broken by the ACCOUNT NUMBER, the order of the key. WHAT
  THE INDEX COSTS: one more row a position (its key is 4 + 1 + 16 + 8 bytes under the table's
  prefix), rewritten whenever the position's collateral or debt shares change; nothing else is
  kept for it. The key is worked out from the row (`#[computed_key]`: the schema says nothing of
  what it is made of).
- A MARKET MADE BEFORE THIS BUILD has no debt rows. Its first clock step writes them as
  `createMarket` does (nothing owed; the rate at `rate_initial_ppm`, `stepped` at that time) and
  says no event 7 for it (nothing changed that a picture shows).
- A POSITION IS WRITTEN AT ONCE (`Act::put_pos`), not at the end of the action as in 2a: the
  weakest index is read from the rows in the middle of an action (K1 after another cover, M4 (g),
  event 7's weakest). The two debt rows are in hand like the pool's row and written when the
  action is done. Event 10 is still said once at the end, in the order of 2a with the covered
  positions first.
- A TRIAL IS THE ACTION'S OWN CODE ON A COPY. K1b ("the action's legs as a trial"), K3's search (a
  cover step of a tried amount, and ahead of an action the action after it) and the service's rule
  at K5 and K6 (below) all run the same functions over `trial::Trial`: a `World` over the world
  beneath, in which every read falls through unless the trial wrote the row, every write stays in
  memory, a transfer only moves counted balances and no event or record leaves. There is no second
  arithmetic to keep equal to the first. The entry functions `take_as`, `place_limit_as` and
  `enter_pool_as` carry `trial: bool`: a trial makes no K1 of its own and reaches K5's cap and K6
  as the model counts them, so that K3's search is the model's.
- K1 TAKES TURNS BETWEEN THE TWO TOKENS (the coordinator's decision of 19 Dec; the model at
  a172658cdf), AND THE ORDER IS ONE FUNCTION, `Act::cover_order` (`rules/debt.rs`): the token whose
  turn it is, then the other. THE TURN IS ONE STORED FIGURE, `cover_turn` in the market's clock row
  (table 11; 1 quote at `createMarket` and at the first clock step of a market made before stage
  2; 0 base): the row a cover step already writes for the average, so no row and no index more.
  A step that covered a position owing `t` leaves the turn with the other token (`Act::step`); a
  look that covers nobody leaves it. Every look for "the weakest that is outside" goes through
  `cover_order`: K1 (the trade's, the clock's, `payBack`'s, the one before a taking out), rule 14,
  K1b's reading of a trial, K1a. EVENT 8 has a fourth field, `coverTurn`, and is said when the
  clock stepped, when a cover carried the average, and when a cover moved the turn. (Built first
  with the fixed order, quote before base, at 5e0dd1d253: the change was that function, the
  figure and the event's field.)
- THE SERVICE BOOKS NO LOSS AND CAPS NO PENALTY (the 22:30 decision, H; the model's text at K5 and
  K6). `Act::cover_of` finds K3's amount, then TRIES THE VERY STEP it is about to make; if that
  step would leave debt with no collateral to pay for another atom (K6's condition) or pay less
  than the whole penalty (K5's cap), NO STEP IS MADE: the position is left outside, nothing of it
  is sold, and event 19 `coverShort(market, token, short, time)` says once per action and token
  what the sale would leave unpaid. K1a then holds: the action's legs end before their first, and
  `cover` that finds only such positions answers `nothing to cover`. `Act::step` itself answers
  `fault: cover` outside a trial if it meets either condition: no input reaches it, because the
  step was tried first. Event 15 (`lossBooked`) is never sent and `LOST` is not kept (the query's
  `lost` is 0).
  A FINDING FOR THE MODEL, not acted on here: the model's own switch for this rule
  (`left_outside`, behind `no_booking`) tries a step whose amount K3 searched WITHOUT the action
  that follows (`x2.ahead` is not carried into its trial), while the step K1b then makes searches
  WITH it and may be larger. Where the two amounts differ the model can say "can be covered in
  full" and then book. The service tries the amount of the step it makes.
- A DRY RUN (the query service's "what would this do") makes no cover step and no K1b: it answers
  the action's legs on the state as it stands. The reader has no weakest index (`reader.rs`
  answers none): the stage 2 query service is not built.
- `payBack` IS A SALE OF THE SENDER'S OWN COLLATERAL, never a trade's leg: K2a (2e) is its rule
  alone. It is bounded by the band and by what is lent (`band().lent`), ends at the sender's own
  break-even (`stopped` 4; 3 where the band also bound), accepts a sale that sold nothing (the
  result all zero but `covers` and `stopped`), and its `data` carries no `t` (it is no trade on
  the tape).
- A COVER IS A TRADE ON THE TAPE with no account: event 13 and its `traded` (side 1 where quote is
  owed, 0 where base), one record handed to the index service a cover trade, its own `seq`.
  Its transfers carry no `s`, `o` or `t`.
- S2 IS STILL ONE FUNCTION (`rules::debit_margin`), now with the text's other case in it and
  nowhere else: `covered`, the account whose cover step (or the M1 and M2 before it) the action is
  making. Its refusal (`fault: margin`) is reached by no chain test (no action names another
  account's row but through `covered`): `rules::tests::a_margin_row_is_debited_only_in_its_owners_
  action_or_its_own_cover` holds the function, and the driver's audit below holds what the
  transfers of every step say.
- C4b IS A SEARCH BY HALVING over `Act::payable_with` (at most 64 trials of one inequality after
  the two ends; one row read, the weakest of the token), with the exact margin
  `FF0 + ceil(FF0 / (max(min_position, 2) - 1))`. What C4's division leaves is carried whatever
  the bound charges.

### The driver, for 2c and 2d (`tests/src/driver2.rs`, `tests/src/bench.rs`)

- 58 more vectors play (105 of the 126 at the model's 459d3260b9; 21 are the model's alone: 17
  place a lend order, one needs every part, four are by hand). ONE OF THE MODEL'S OWN PLAYS BY
  HAND: `hold-cannot-cover` (`config.byHand` with `config.noBooking`), the vector of the service's
  rule above. Its parameters are past rule 21's tie, so no action can make them the defaults: the
  tester writes the row of the defaults between blocks with the tree's coders
  (`defaults_by_hand`, as `measure2` writes the exit queue's rows). The other four by-hand vectors
  run the model's K6 or K5's cap, which the service does not have, and are not played.
- EVERY FINAL QUERY IS ANSWERED: `debt { .. }` from the two rows and the first entry of the weakest
  index (`lost` 0, `earning` none).
- THE AUDIT after every accepted step, before its outcome is compared, written from the rows and
  the transfers with the model's pure figures (`ex_model::debt`: `debt_of`, `rkey`, `interest`,
  `Line`) and apart from the service's own:
  - I1' with what is lent: the pool's row is `R + F - SD + EXITDUE`.
  - I7: `DS` is the positions' debt shares; debt exactly where there are shares; a position owes
    one token at most and holds none of it (M2). `SD` rises by no more than C4's interest and what
    was borrowed, and falls by no more than was repaid (a look's and the sender's own M2, what a
    `payBack` says, and for a covered position no more than it owed). NOT AS TIGHT AS THE MODEL'S:
    the model knows what each cover raised, the rig only whom it covered.
  - THE WEAKEST INDEX against a walk over every position (the model's `rkey`, then the account
    number): its first entry of each token; EVERY position owing the token found in the index at
    exactly the model's key (the index is asked for that one key); and no entry more than there
    are positions owing it. (The first entry alone was not enough: a planted key of the wrong
    holding made every key 0 in `line-weakest-order`, and the tie by account number named the same
    position.)
  - I8: the reserve is under what is lent by no more than it was, with the clock step's interest
    and for each cover step what it raised over the debt and two atoms.
  - S2 and I10 by the transfers: another account's margin row is debited only by a look's
    repayment to the pool or by its own cover, of a position that owed in the market named; a
    reward is a covered position's to the sender's spot row; nothing else is paid into another's
    row but what its cover raised over its debt. And by the rows: a margin row falls only in its
    owner's action, changes only in the market named, but a position looked at.
  - I13: another's position changes only if it owed in the market named; then its debt shares do
    not rise and its rows hold exactly what is counted (I9). The transfers: the action's own within
    section 6's bound, a cover step's counted apart (at most `Lc + 4` a step, as many steps as
    `covers_per_action`, or as `cover` was asked for).
  - C3: the rate and `stepped` move only in a clock step that advanced with BORROW open.
  - K1's TURN: after an action the turn is the token its last cover step did NOT cover (read from
    the step's transfers: the collateral it sold), and unchanged where it made none.
  - I16, no default, at the average AND at the pool as it stands, for every position by its
    margin rows as they stand (not in a state made by hand: nobody promises it there).
  - I17 with rule 15: a sender's position is weaker after its own action only if it took more debt
    and meets M4 (a) to (f), or is inside its line; never after `payBack`.
- NOT CHECKED, and why: I14 for a step that made a cover (a cover's legs are not bounded by the
  band, and the rig sees the pool only before and after the whole step); how many repayments the
  looks of one action made (each is of a position that owed, which S2's audit holds).
- NOT MEASURED: a cover step, `cover`, a take with cover steps in front, the weakest index with
  many positions (`measure2` still says so).

## Stage 2, sub-stage 2e: lend orders (C4's lenders' part, C6, W and M3's depth, L1, L2, 6L, 7L, rules 16 and 16b, K2 and K2a, rule C, I11, I15; events 9 and 11)

Built, with the model at 4fc45d2d87 (the model at 4e1d285ec9, merged since, changed no rule of 2e
and no step, event or figure of a lend vector), exactly what that model plays: an order of kind
LEND (6L), the
lenders' part of the interest (C4), who earns (C6), the walk W and the depth `B` behind a position
(M3), L1, when a lend order may leave (L2) and what `cancel`, `claim` and `cancelAll` do with one
(7L), `giveNotice` and `endNotice` (rules 16 and 16b: an order under notice counts whole until it
has left, earns nothing from the notice on, its end is fixed when notice is given), the covers a
leaving causes made first (rule C; where they do not fit the action it is accepted with nothing of
the order moved, event 18), K2 and K2a, I11 and I15, events 9 and 11. `BUILT` = MARGIN | BAND |
BORROW | COVER | LEND | QUEUE = 63. The rules are `service/src/rules/lend.rs`, their figures
`service/src/debt.rs` (pure).
NOT BUILT: RULE 17 (`moveLendOrder`): the model has none. And nothing here assumes an answer to the
two questions that are open: whether a due leaving is moved along by every action of the market
(here it leaves only by a press: `cancel`, `cancelAll`, `endNotice`), and the pool leaver's wait.
2g and the stage 2 query service are not built either.

- STATE. TWO NEW TABLES, and no row of stage 1 or of 2a to 2f gains a field: 17 `LendGenTable`, key
  `(market, side, rank, g)`: a generation's `sl`, `sn`, `gacc`, `snap_a` and `n`, the number of
  orders of kind LEND it still has (the row goes with the last); 18 `LendOrderTable`, key the order's
  id: `sl`, `gacc0`, `ifix`, `itaken`, `notice_ends`. An order of kind LEND is `OrderRow.kind` 2, a
  new value of stage 1's field. The figures of the debt row that 2c kept at 0 are live (`a`, `lin`,
  `owed`, `earn_edge`, `notice_until`), and a position's `lend_orders`. TWO EVENTS: 9 `lendChanged`
  (public), 11 `lendOrderChanged` (to the account alone). TWO ACTIONS: `giveNotice(order)`,
  `endNotice(order)`.
- THE LEND INDEX is the second key of table 17, worked out from the row: `(market, side, SL > 0,
  rank, g)`. W, C6 and L2 read the entries with `SL > 0` of one side by a bounded range; nothing
  walks a table. ITS COST: one index entry a lend row, written with the row and written again only
  when a generation gains its first or loses its last lendable share. THE READS: W(t) is one range
  read of at most `edge_walk_max` entries and one read of each entry's generation, kept for the
  action until a level or a lend row changes (each action of a trial reads it again); C6 is, for a
  token whose edge moves, one range read of at most `earn_step + 1` entries and one read of each
  generation passed; L2 is W and one read of the weakest index.
- WHERE NOBODY LENDS an action pays ONE read for each generation it changes (that it has no lend
  row) and nothing when it is done; M3 pays one range read that finds nothing for each token asked.
- THE ROWS ARE WRITTEN AT ONCE, like the positions (W is read from them in the middle of an
  action, and a trial reads what the action has made of them). What the action FOUND of a
  generation is kept in hand: L1 settles a generation at the size the action found, before its first
  change; `LIN` follows when the action is done by what each generation in hand earned on before
  and earns on now; events 9 and 11 say what is not as it was found, 9 after the levels, 11 after
  the orders.
- A GENERATION THAT CLOSES IN THE MIDDLE OF AN ACTION keeps its `SL`, and its place in the lend
  index, until the action is done, as the model's does: for the rest of that action it takes one of
  W's `edge_walk_max` places and counts for nothing.
- A TRIAL's cover step is no action: it leaves the lend rows as it made them, and the action that
  follows it in the trial ends the generations the step closed (`lend::end_closed`). The query
  service's dry runs read NO lend row (`query-service/src/reader.rs` answers none, as it answers no
  queue): a quoted take counts no depth and is not ended by K2. The stage 2 query service is to
  read them.
- A QUIET ACTION (`cancel`, `claim`, `cancelAll` of orders that are not of kind LEND) that meets a
  generation with lend figures reads what is owed and the market's clock, and settles the generation
  (L1 and `LIN`); it makes no clock step, and the event 7 it may say carries the clock's time, not
  the block's.
- 7L's CLOCK STEP: `cancel` and `claim` make one for an order of kind LEND, lendable or not;
  `cancelAll` where an order of kind LEND is among the 64 orders it examines (until the model's
  d54388dc04: where the sender had any in the market), as the model.
- K1a FOR A LEND ORDER IS RULE C's FOR A LENDABLE ONE. Where somebody is outside after K1 the action
  has no cover step left, or the weakest cannot be covered in full, and the covers the leaving
  causes fail for the same reason. K1a's hold shows by itself only for an order of kind LEND that
  is NO LONGER LENDABLE (after `endNotice`) resting in an open generation: it is held too, as the
  model holds it (`held2` asks for the order's lend figures, not for `sl > 0`). The package's own
  vector `lend-kind-held-after-leaving` is that case.

### Where the model and the text differ, and what the service does (2e)

- K2a. DECIDED AND BUILT (the model's d54388dc04, see "Rule 7b's bound" below): the text's words
  are the rule, a level "whose open generation has `SL > 0`". Until then the model and the service
  ended the legs before a generation that HAD LEND FIGURES, which includes one whose lend orders
  are no longer lendable.
- `cancelAll` WAS AN UNBOUNDED READ; ITS BOUND IS BUILT (the model's d54388dc04, see "Rule 7b's
  bound" below). ONE refusal's path still reads all the sender's orders of the market: 9m's `lender
  cannot borrow` or `claim filled lend orders first` is chosen by looking at them (the action is
  refused either way; `lend::lender_text`). The model states no bound for it; a finding, not
  changed here.
- `A` and `OWED` saturate at the type's end where the model would stop; no figure of a market
  reaches it.
- `pool is lent out` (7L, 18b) is kept, and since the model's d54388dc04 two vectors reach it
  (see "Rule 7b's bound" below).

### What 2e did not play as written, and plays as written since the merge of the model at 4e1d285ec9

The model's commit 4e1d285ec9 mends the three faults in the vectors that 2e met; with its merge the
three stop-gaps of 2e are gone and every vector is played as it is written.

1. THE KIND OF A LEND ORDER IN THE FINAL QUERY. The vectors wrote `"kind": "POST_ONLY"` for an
   order of kind 2 and the driver read that as `LEND` for an order whose row is of kind 2. The
   vectors say `LEND` now. With the merge made and the stop-gap still in the driver, the first lend
   vector played (`lend-leave-after-covers`) failed with the stop-gap's own words ("the vector says
   LEND for the lend order "2": the model writes it now; REMOVE THE STOP-GAP ..."): it was removed
   after that was seen. A query service that answers `POST_ONLY` for a lend order is red by the
   vectors themselves (planted fault LE54).
2. `open-bits-each`, STEPS 1 AND 7 (`setOpen(16)`, `setOpen(17)`): the vector expects `missing part`
   now (it expected `not built`) and has two more steps (`setOpen(63)`, `setOpen(47)`). All of it
   is played; the driver no longer passes over any step.
3. Stage 1's `place-refusals`, STEPS 4 AND 5, send kind 3 in the vector itself (they sent 2). The
   driver no longer changes a step's kind.

`built` TOO, from the commit after the merge (the coordinator's answer of 19 Dec): event 17 and the
final `config { open built }` are compared with the vector as written (63). At the merge's own
commit the driver still held the figure to this build's constant.

### The driver and the package's own vectors, for 2e

- All 17 vectors that place a lend order play whole, as any other vector (they carry no
  `modelOnly` and no `config.built` since the model's 4e1d285ec9). AT THE MERGE of that model: 133
  shared stage 2 vectors, 123 played; four are by hand and one needs every part (`modelOnly`); the
  five of rule 4c under stage 2 (`proportion-enter-crowd`, `-clock-long`, `-clock-short`, `-netted`,
  `-band-edge`) are NOT PLAYED at the merge's own commit, because that rule is the next piece of
  work (the line of the run says so). `open-bits-each` plays its 28 steps.
- THE AUDIT after every accepted step gains, from the rows and apart from the service's own
  figures: an order is of kind 2 exactly when it has lend figures; a lend row counts the orders of
  kind LEND that rest in its generation and goes with the last; an open generation's `SL` and `SN`
  are its orders' and no more than its shares, a closed one has neither; THE LEND INDEX against a
  walk over every row; `LIN` (I11); a snapshot is not ahead of `A`, no `gacc0` ahead of its
  generation's, nothing taken that was not earned, and what is unclaimed is within `OWED`; I15 (a
  position's count is its lendable orders, nobody both owes and lends); I1' with `OWED`; I13's
  bound for a lend order (`cancel` and `claim` 4 own transfers, 5 for the last order of a closed
  generation); 16b's exception to "another's position changes only if it owed" (the owner's count
  falls by one in anybody's `endNotice`); I18 (after a lend order's leaving the weakest is inside);
  the clock step of 7L. M3 in I16, I17 and the creation check counts `B` from the rows.
- THE FINAL QUERIES `lendBook` and a person's `orders { .. lendShares interest earning free
  noticeEnds }` are answered from the rows with the model's pure figures (`free` is L2).
- THIS PACKAGE'S OWN STAGE 2 VECTORS (`tests/vectors-b/stage2/`, tests `stage2_b_<name>`), for what
  no shared vector reaches. THEIR EXPECTATIONS ARE THE MODEL'S, never written by hand: a shared
  vector is copied, its steps changed, and `ex-vec write <file>` (the model's tool, built from this
  tree's `model/`) writes every `expect` and the final queries; `ex-vec check` holds them. An amount
  that must sit at a line (the most a position can move out) is found by asking the model. Eight
  of 2e (a ninth, `proportion-enter-outside-left`, is rule 4c's: its section below):
  - `cancel-all-lend-stays`: 7b with 7L where a lend order stays (K1a's hold and rule C's, event 18
    with `action` 4, accepted with 0 where nothing left, then the leaving as by `cancel`).
  - `cancel-all-lend-one-by-one`: `cancelAll`'s orders one by one, each judged with those before it
    out of the count (two lend orders on a level, the position inside without either and not
    without both: one leaves, the answer is 1).
  - `lend-level-ordinary-orders`: an ordinary order's quiet `cancel` and `claim` in a generation
    with lend orders (L1 and `LIN` without a clock step; event 7 with the clock's time); a lend
    order that leaves an open generation another stays in.
  - `lend-kind-held-after-leaving`: K1a for an order of kind LEND that is no longer lendable.
  - `lend-closed-generation-leaves`: a lendable order of a CLOSED generation is free and is not
    held while somebody is outside.
  - `notice-earns-nothing-beside-earning`: an order under notice beside one that earns on (in
    the shared vectors a level's orders are all under notice at once, and its `gacc` stands still).
  - `trial-lend-level-settled`: K1b's trial of legs that take PART of a lend level that earns. The
    trial settles the level (it writes the level's lend row in the trial), and the position that
    stands on the level is judged after the trial's legs with the level as the trial left it:
    inside, so no cover is made ahead and the sale is whole. A trial that does not see the lend rows
    it wrote itself finds nothing behind the position and covers it ahead.
  - `cover-twice-into-lend-level`: two cover steps of ONE action into the same lend level. Two
    positions stand a hair outside their line, on the level; the first step sells into the level and
    repays with it (`B` and `SD` fall together), the second position is still outside and is covered
    too: `cover(market, 2)` answers 2. A walk W kept from before the first step answers 1.
  THE LAST TWO came of two planted faults that no vector caught (the sample of 16 of 2e's list at
  84436ccb71: LE9, "W is read once in an action", and LW3, "a trial's walk does not see the lend
  rows the trial wrote"). Neither was a fault of the service; each was a hole in what is played:
  (LW3) no vector had a trial that both wrote a lend row and then asked W: planted over the whole
  stage 2 set it stayed green, 139 tests, and is red under `trial-lend-level-settled`; (LE9) W is
  made stale in two places, where a level's generation is noted and where a lend row is written, and
  the fault as it stood took out one. Taken out TOGETHER the fault is red under
  `cancel-all-lend-one-by-one` (LE9); the level's alone was green over the whole stage 2 set and is
  red under `cover-twice-into-lend-level` (LE9n); THE LEND ROW'S ALONE CANNOT BE SEEN: every write of
  a lend row's `SL` comes after a note of the same generation with no read of W between, or after the
  action's last read of W (kept with its reason in the fault list's `EQUIVALENT`, LE9a). The line
  stays in: it costs nothing, and a fifth place that writes a lend row need not think of it.
  WRITTEN AGAIN at the merge of the model at 4e1d285ec9 (`ex-vec write` of each file, with the tool
  built from the merged model, after `modelOnly` and `config.built` were taken out of them as the
  model took them out of its own): nothing moved but a lend order's kind in the final query,
  `POST_ONLY` to `LEND`; `ex-vec check` holds them (the six of then; the two since were written by
  that tool). When the model changes they are written
  again the same way (`ex-vec write` keeps the steps and writes what the model answers; a step that
  is then refused where the note says it is taken means the scenario has to be made again).
- NOT MEASURED: any action in a market with lend levels (W, C6, L1, a leaving with its covers).

## Rule 4c under stage 2: `enterInProportion` makes its clock step and its covers first (2026-12-19)

The text: `actions-2.md` at rule 4, the line "RULE 4c UNDER STAGE 2"; the model's list for the
service, item 6 (`model/CONTRACT-NOTES.md`). No declared shape changes: the action, its result and
its events are stage 1's.

- THE ORDER (`rules::enter_in_proportion`). (i) `Act::quiet` (`no market`: the market's row, its
  pool's row and what every action reads of stage 1) and rule 4b's refusals that read no figure
  (`not this market's token`, `zero amount`): NOTHING OF STAGE 2 IS READ before them. (ii) The
  market's clock step (C1, with K1c when interest was due), then K1 (`k1_steps(false)`: the sender's
  own position covered like any other; the clock's steps and these together at most
  `coversPerAction`), as before a taking out of a margin row. (iii) The figure, by rule 4b's own
  function on the rows (ii) left: `overflow`, `too much`. (iv) Rule 4's entry of exactly the two
  amounts. (v) 4n, which is rule 4's own last line: nothing of it is rule 4c's.
- THE ENTRY MAKES NO COVER OF ITS OWN (`Act::alone`, set by `Act::enter_with_no_leg` around rule
  4's `Act::enter`). The figure is a ceiling, so the two amounts are in general NOT exactly in
  proportion (the other token is over by less than an atom), and rule 4's entry takes them for a
  conversion. AT RULE 4c's COMMIT a conversion made K1, K1b, K2's reading and K1a's hold before its
  legs, and the flag kept all four from an entry that has no leg: a second K1 would cover again and
  move the rows the figure was read from (planted then, EP7: `fault: leg`). SINCE `enterPool` MAKES
  ITS K1 FIRST (the next section) a conversion makes no K1 of its own, and the flag keeps the other
  three from the entry: K1b (nothing to cover ahead of), K2's reading and K1a's test. That spares
  their reads and CHANGES NOTHING ONE CAN SEE (no leg follows either way): the fault list keeps it
  as EQUIVALENT, EP7a, and EP7 is restated as the fault that can be seen, the covers of rule 9's
  legs (with their K1) before the entry. Either way an entry in proportion is made while somebody
  is still outside, where `coversPerAction` did not reach him.
- THE GUARD `fault: leg` READS THE ENTRY ALONE, and did before: `out` holds rule 4's legs and the
  action's tape is the action's own trade. A cover step's trade goes to the cover's events (13 with
  its own 3) and never to the tape, so the guard needed no change; the fault that makes it read
  the covers is planted (EP3).
- THE FIGURE IS OF THE MARKET'S OWN ROW (`X + FX`, `Y + FY`, the pool row `ex` keeps), as the
  read's is: under stage 2 the pool's balance at the token service is that less what is lent, plus
  what the lenders are owed and the exit queue's dues.
- THE RESULT is rule 4's for the two amounts: `sold`, `bought`, `fee`, `levels` 0 whatever the
  covers traded, `returned` `{0, 0}`. THE TRANSFERS: the covers' first (and a looked-at position's
  repayment, M2), then the entry's three. An entry whose shares all net sends event 12 and no
  `poolChanged`, by `Act::done` as for `enterPool`.
- `enterPool` WAS AS IT HAD BEEN at rule 4c's commit (f29e872555): with two amounts exactly in
  proportion it made no K1. The model's c1e73b6d7c changed that; it is merged and built since
  (the next section).
- THE DRIVER (`tests/src/driver2.rs`) plays `enterInProportion` and counts it among the actions
  that run C1. The five shared vectors `proportion-enter-{crowd,clock-long,clock-short,netted,
  band-edge}` play whole. ONE OWN VECTOR, `proportion-enter-outside-left` (its expectations the
  model's): the state of `proportion-enter-crowd` after its poke with `coversPerAction` 1, two
  positions outside; a deposit nobody has counted is paid into the weakest's margin row; the
  entry's K1 looks at him (M1 counts the deposit, M2 repays, he is inside: no cover step) and ends,
  with the other still outside. THE ENTRY IS MADE ALL THE SAME, with no cover; a `cover` after it
  covers the other. No shared vector has somebody outside when the entry itself is made (in
  `proportion-enter-crowd` the entry's K1 covers the last one).
- A UNIT TEST with the world that writes down what it is asked
  (`the_entry_asks_for_its_clock_and_covers_before_its_figure`): the three first refusals ask for
  the market's row, the pool's row and stage 1's configuration and for nothing else; where the
  figure refuses, the clock was asked for and after it the weakest of each token.
- Stage 1's property test in memory (`the_service_enters_in_proportion_what_the_model_enters`) runs
  as before: its world has every part closed and a clock at the block's time, and the model's twin
  has the market's stage 2 figures since the merge at 4e1d285ec9.
- PLANTED, each seen red on f29e872555 and put back (the list's `FAULTS_4C`, 11): the figure read
  before the clock step and the covers (EP1 by `proportion-enter-clock-long`, EP1u by the unit
  test); the clock step alone, no K1 (EP2 by `proportion-enter-crowd`, EP2u by the unit test); the
  guard reading the whole action (EP3); the result counting the covers (EP4); no 4n for an entry
  in proportion (EP5 by `proportion-enter-netted`); the first refusals after the clock step (EP6,
  the unit test alone: on a chain a refusal leaves nothing); the entry making a conversion's
  covers of its own (EP7, by the own vector alone: every shared vector is green with it, by
  reading: none has somebody outside when the entry itself is made); the figure from the pool's
  row at the token service (EP8); `too much` never said (EP9 by `proportion-enter-band-edge`).
  NOT ASSERTED, because no plausible fault shows it: a bound of three on the entry's own transfers
  in the audit (the vectors compare every transfer of the action as written).

## Rule 4 under stage 2: `enterPool` makes its clock step and K1 first, always (2026-12-19)

The text: `actions-2.md` at rule 4, the lines `COORDINATOR 2026-12-19, THE ENTRIES` and "ONE RULE
FOR BOTH ENTRIES, BUILT", and at K1's list; the model's list for the service, item 12. Merged by
its hash (c1e73b6d7c, the model's commit whole, 10 files of the package; the psio pin untouched)
as a commit of its own, and built in the next. No declared shape changes.

- `rules::enter_pool_as`: after `Act::new` (`no market`, the clock step) and after `act.trial` is
  set, `act.k1_steps(false)`: K1 WHATEVER THE AMOUNTS, before `zero amount` (a refusal undoes it,
  as every refusal does). It is the line `enter_in_proportion` has. In a trial of the entry's own
  legs it makes nothing, nor while COVER is closed, nor in a dry run (the query service's preview
  of an entry is of the rows as they are: it makes no cover).
- `Act::enter` makes NO K1. Whether it converts is read from the rows in hand, which the clock
  step and K1 have moved by then. A conversion makes `Act::ahead_of_legs`: K1b with the steps the
  action has left (one count an action), then K1a's test; K2 reads the side the conversion was to
  take from as read before K1b's steps, and the direction is read again after them. While somebody
  is still outside the conversion's loop is passed over and the entry goes in with the shares its
  two amounts pay for, the rest `returned`; no event 18, no `stopped`. Rule 9's legs keep
  `Act::before_legs`, which is K1 and then the same.
- WHY NO SECOND K1 IS NOT "THE SAME AGAIN": K1 ends at the first look that covers nothing, also
  with a step left and somebody else outside (the weakest is inside by a deposit M1 counts). Made
  again before the legs it covers the next one AS K1 DOES, with the reward to the sender; the rule
  gives that step to K1b, which covers ahead of the legs and pays no reward.
- THE VECTORS of the model's commit, `cover-before-enter-exact` and `cover-before-enter-exact-crowd`,
  play whole. ON THE SERVICE AS IT WAS (the merge made, the rule not built) they were red at
  exactly the steps the model's notes name and nowhere else in the family: step 19 (1,000,000,000
  shares, nothing converted, no cover) and step 29 (the same, nothing returned). At the merge's own
  commit they were NOT PLAYED, by a line of the driver that went with the build.
- ONE OWN VECTOR, `enter-pool-outside-left` (its expectations the model's): the twin of
  `proportion-enter-outside-left` with `enterPool` and twice the quote. One cover step an action;
  the entry's K1 looks at the weakest, who is inside by an uncounted deposit, and ends with the step
  unused and another outside; the conversion's K1b uses the step AHEAD (no reward); somebody is
  still outside after it, so K1a ends the legs and the entry goes in with no leg, 101,066,896
  quote returned. No shared vector has K1 end with a step left before a conversion.
- NO UNIT TEST of the order of the reads: none would carry a fault of its own. What the rule adds
  is seen on a chain (the covers, the conversion after them); that `zero amount` comes after the
  clock step and K1 is the model's order and shows nowhere, a refusal leaving nothing.
- THE DRIVER needed nothing: `enterPool` is among the actions that run C1, and the audit counts a
  cover's transfers apart.
- PLANTED, each seen red on a72374ca49 and put back (the list's `FAULTS_4`, 5): K1 only before a
  conversion's legs, the rule before (EN1) and no K1 at all in `enterPool` (EN2), both by
  `cover-before-enter-exact` step 19 (under EN2 the older `cover-before-enter` stays green: its
  cover is the clock step's, K1c); a second K1 before the conversion's legs (EN3, by the own
  vector alone: the conversion runs); K1a's test lost for the conversion (EN4, by
  `cover-before-enter-exact-crowd` step 29); a trial of the entry's legs that makes K1 too (EN5,
  by the own vector: the trial covers in its copy, K1b makes no step, other shares).
- MOVED WITH `ahead_of_legs`, and seen again there: K1 and K2 of 2c and 2d (the same plants on
  the lines as they are now, both red); rule 4c's EP7, restated as the covers of rule 9's legs
  before the entry (red, `fault: leg`); and EP7a, the flag `Act::alone` alone, green over the
  proportion set and kept in EQUIVALENT with its reason.

## Rule 7b's bound and answer, K2a by lendable shares, `pool is lent out` reached (the model's d54388dc04, its notes 13 to 16)

The merge of the model at d54388dc04 is a93b897b5a: a pure merge (27 files of the package, model
and shared vectors), RED by itself for the vectors that print `cancelAll`'s new answer and for
`payback-lend-level-ended`. The build that follows it makes them green.

- A DECLARED SHAPE OF A STAGE 1 ACTION CHANGED, accepted by the coordinator (no chain runs `ex`):
  `cancelAll(market)` answers `CancelAllResult { cancelled: u32, more: bool }` where it answered
  the count. The stage 1 branch's own service gets the same change from its own builder; the
  client plugin, the terminal view and the page here submit the action and read no answer of it,
  and are unchanged. WHAT A PAGE DOES WITH `more` is the model's note 13 and is NOT BUILT HERE:
  `more` with `cancelled > 0`, send it again; `more` with `cancelled = 0`, the first 64 cannot
  leave now, offer `cancel` of single orders.
- THE BOUND ON WHAT IT READS (`Act::mine`): one range read of the index by owner, market and order
  id, 64 rows and one more (`math::CANCEL_ALL_EXAMINED + 1`), whatever the sender has. The first
  64 are judged in order, at most 32 leave; the 65th only says that one is there. The clock step
  and K1 are made when an order of kind LEND is AMONG THE 64, never by a search of all. `more` is
  true when an order lies beyond the last one judged: a 65th, or an examined one that the limit of
  32 left unjudged; an order that was judged and stays (passed over as not free, or held with
  event 18) is not "more". `nothing done` only when nothing left, nothing stayed with event 18 and
  `more` is false: `{0, true}` is an accepted action that changes nothing. With stage 2 closed the
  same code answers the count and whether a 33rd order is there.
- THE DRIVER's audit of C1 follows: a `cancelAll` is held to a clock step when an order of kind
  LEND is among the first 64 of the sender's in the market as the action found them (it said: any).
  It is the audit that shows a build which decides the clock step by a search of all the orders
  (CB7, `lend-leave-bound` step 145).
- ONE UNIT TEST, because no vector can see it: `cancel_all_asks_for_sixty_four_orders_and_one`
  (the recording world of `tests/src/proportion.rs`): beside stage 1's six reads the action asks
  for one range of at most 65 orders and nothing else. A build that asks the index for all and
  keeps 65 answers every vector the same and is red there (CB2).
- K2a (`lend::k2_ends`): the legs end before a level whose generation's lend row has `SL > 0`,
  not before any that has a lend row. K2 itself already went by lendable shares here (the levels a
  position counts in `B` come from W, which reads only `SL > 0`). Vector
  `payback-lend-level-ended` step 26: `stopped` 0, 432,394,171 repaid; the service as it was
  answered `stopped` 2, 408,077,866 (seen before the build).
- `pool is lent out` STAYS IN BOTH PLACES and needed no change: before a lend order's interest is
  paid (`lend::interest_due`: `claim`, `cancel`, `cancelAll`, the POOL row's balance of the token
  against the interest, refusing the whole action) and in `claimExit` (`queue.rs`, the row's
  balance against each token's payment). `lend-earn-pool-lent-out` (steps 15, 16, 17, 19 refused;
  14 and 21 paid) and `exit-claim-pool-lent-out` (steps 15, 17 refused; 19 paid) were green on the
  service as it was. EXPECTED TO CHANGE by a later merge (the coordinator, 19 Dec): `cancel`,
  `cancelAll` and `claim` no longer refused by it when they have something else to do, with a
  "due from the pool" figure and `claimDue`. Built as d54388dc04 has it and no further.
- OWN VECTORS: `cancel-all-lend-one-by-one` and `cancel-all-lend-stays` reprinted by the model's
  tool (the answers alone moved).
- PLANTED, each seen red on 5e91b49f0d and put back (the list's `FAULTS_7B`, 13, and three plants
  restated on the lines as they are now: CK6, LE45c, LE40; 16 of 16 red). By `lend-leave-bound`:
  reads on past the 64 (CB1, step 141 takes the order beyond them), 65 or 63 examined (CB3, CB3b),
  `more` without the order beyond (CB4), `nothing done` where `more` is true (CB6), the clock step
  by a search of all (CB7). By stage 1's `cancel-all` step 38: `more` without the order the limit
  left (CB5), 33 cancelled (CB9). By `lend-leave-free`: an order passed over counted as "more"
  (CB8). By the unit test alone: the index asked for every order (CB2). K2a by the row (KA1):
  `payback-lend-level-ended` step 26.
- WHAT THE TWO `pool is lent out` VECTORS HOLD IS THE TEXT. With either test taken out (PO1, PO2)
  the action is still refused whole, by Tokens' own `insufficient balance` when the transfer from
  the POOL row is tried; nothing is paid that the row does not hold. The service's test gives the
  refusal its name before any transfer is sent.

## The merge of stage 1's ae4dfb06ca (the model's tip 29c75c5890): head's long account names, the psio pin 5961571cc5

The merge is cf221a4562: the model's merge of stage 1's tip, whole, by its hash (1,256 files, 31 of
this package; the model and the shared vectors as at d54388dc04; head ca04d5ff9a comes with it; the
old Exchange package leaves the tree). No conflict and no file changed by hand in it: the six files
changed on both sides were merged by git. What this tree needed around it, none of it tracked:

- TOOLS: `build/tools-h5`, a copy of `wt-ex/build/tools-h5` (130 files, each byte-equal to its
  source): head's six programs and packages, with stage 1's Tokens.psi and Escrow.psi. It is laid out
  as an install is (`bin/`, `share/psibase`); `build/env.sh` names it.
- THE psio PIN is 5961571cc57b35801c3a8acaffcd970d173bc80b (`cmake/PsibaseDependencies.cmake`); the
  checkout under `external/psio` was moved to it from a local clone, nothing fetched from origin.
- THE PAGE IS NOT BUILT IN THIS TREE (it has no packages for a page build): `ui/dist` is a copy of
  stage 1's built page, now the one of stage 1's 5c7c2ddbbf, later than this tree's page sources. The
  package test of the join asks only that the page's files are served; no test of the service reads
  what the page does.

What the two sides did not do together, and what was done (each a commit after the pure merge):

- THE JOIN's PEOPLE (e28f5bcf84): see "THE JOIN RIG" above. At the merge 264 tests passed and the
  suite stopped at the first test of the join (the merge's message says 280: wrong).
- THE UPGRADE TEST's STARTING PACKAGE. The package of stage 1 held until now was built before the pin
  moved; on a chain of the new tools its service refuses the test's first action `unknown service
  action: #eeeeeeeeeeutmlsa` (the old package and this tree's psio do not number method names alike).
  THE RULE (the coordinator, 19 Dec; written in `tests/upgrade.sh`): the test starts from THE STAGE 1
  THIS TREE HOLDS, built at this tree's pin with this tree's tools, and is built again at every merge
  that brings a new stage 1 commit. Built here from ae4dfb06ca (whose own pin is 5961571cc5) in a
  detached checkout under `build/`, one package build, the checkout removed after:
  `build/stage1-handoff/ae4dfb06ca-psio-5961571c/Ex.psi`, sha256
  9936c8eb5bf8af14088541b590c659b9657b291f1b27a17ce82939b6412a7233, with its `index.json`. Its
  services, client plugin and terminal view are that commit's; ITS PAGE IS NOT (the copy above; no
  part of the upgrade reads it). `tests/run.sh` still takes `build/stage1-fixture` when
  `EX_STAGE1_PACKAGES` is not set, and that folder holds a package of the pin before: every whole run
  and every fault run here names the new folder.
- `cancelAll`'s RECORD WHERE STAGE 1 HAS IT. Stage 1's own port of the answer (7b0c2ffb70, not in
  this merge; it comes with a later one) has the same record in everything a caller sees
  (`CancelAllResult { cancelled: u32, more: bool }`, the same derives), the same constant and the
  same lines in `tests/src/bench.rs`. It put the record between `PlaceResult` and `EnterResult` and
  gave the rules an answer of their own (`rules::CancelAllOut`); this tree had the record after
  `EnterResult` and a pair. So that the later merge meets the same lines on both sides (and not two
  copies of the record), the record, the rules' answer and the constant's comment are now where
  stage 1 has them, in stage 1's words. What will still conflict there: stage 1 changed
  `Act::cancel_all` in `rules.rs`, which stage 2 moved to `rules/lend.rs`; this tree's is kept.

## The due figure: rule 24 and I19, the borrow's row test, C4c and K4 (the model's c17d453704, its notes 18 to 22)

The merge of the model at c17d453704 is d500401c4a: a pure merge (119 files of the package: the
model and 105 shared vectors of stage 2, four of them new), RED by itself for the four `due-*`
vectors and for every vector that prints event 7, event 10 or the answers `Position` and `DebtPool`.
The build that follows it makes them green. The text read for it: `actions-2.md` at K4, C4c, 9m step
3, 7L, rule 24, section 6's row of `claimDue`, I1' and I19, and `service-2.schema`; the coordinator's
summary and those lines agree.

- DECLARED SHAPES CHANGED. The position row gains `due_base`, `due_quote` and the debt row `due`
  (u64, each LAST in its row, as the model's note 5 has them); event 7 gains `due`, event 10
  `dueBase` and `dueQuote`, last; a new action `claimDue(market: u32)`; the transfer data word
  `due` (the memo reads "Owed by the pool"). Nothing of the client plugin, the terminal view or the
  page is changed here: whoever decodes events 7 and 10 meets the longer records.
- AN EXISTING STAGE 2 ROW WITHOUT THE FIELDS DOES NOT READ. The fields are plain u64, not optional.
  Measured once in a test that is not kept: a position row packed in the shape before (63 bytes)
  read as the row of this build answers `pssz: required record field missing`; the row of this
  build (79 bytes) read in the shape before, `pssz: invalid record payload offset`. So this build
  ASSUMES THAT NO CHAIN HOLDS STAGE 2 ROWS (the coordinator, 19 Dec: none is meant to live yet). A
  chain of STAGE 1 has no position and no debt row: its upgrade writes the debt rows new, with `due`
  0, and the upgrade test asks it (below). Should a stage 2 chain ever have to live through this
  change, the three fields become optional or the rows are written again by an action; neither is
  built.
- WHAT THE POOL ROW CANNOT PAY IS OWED, NEVER REFUSED (`lend.rs`: `interest_now`, `row_pays`,
  `leave_interest`, `owe_interest`; `debt.rs`: `step`, `claim_due`):
  - a lend order that LEAVES (`cancel`, `cancelAll`): stage 1's part is made; its interest is paid
    whole where the row holds it AS STAGE 1's PART LEFT THE ROW, else none of it is paid and all of
    it moves from `OWED[t]` to `DUE[t]` and the owner's `due[t]`, counted in the order's `itaken`.
    Never `pool is lent out`.
  - `claim` of a lend order: the row is asked BEFORE stage 1's part; stage 1's part is made
    whatever the row holds; the interest is paid whole where the row held it, is owed to the owner
    where this claim REMOVED the order, and STAYS ON THE ORDER where the order stays (a later
    `claim` or the leaving settles it). `pool is lent out` only for a claim that would do nothing
    else.
  - a cover's EXCESS (K4): where the row, with what the levels' payments of this step bring it, does
    not hold the excess, none of it is sent: it is owed to the covered account and is NOT in
    `held[t]`. An excess that fits neither `DUE[t]` nor the account's figure is added to the reserve
    `R[t]` (K4's line; the step is made, nothing is owed for it).
  - `claimDue`: after `no market` and the clock step with its covers, of the sender's position as
    that step left it: per token, a figure the row holds WHOLE is paid POOL -> SPOT (`due`), `DUE[t]`
    falls by it and the figure is 0; a figure the row does not hold waits whole. Nothing due:
    `nothing to claim`. Something due and neither token paid: `pool is lent out`.
  - a position row is removed only when ALL its figures are zero, the two due figures among them.
- THE BORROW ASKS THE ROW FIRST (9m step 3, `Act::take`): a margin take that borrows reads the POOL
  row's balance of the token it pays with, before the borrow and before any transfer of the take;
  less than the borrow: `pool is lent out`. (M4 (d) is read after the legs and is not this test.)
- C4c (`Act::charge`): the four adds of a token's interest (`SD`, the pot, `OWED`, `A`) are asked
  before any is made; if one would pass its type, nothing of that token's interest is charged,
  booked or carried in this clock step, and the step and its K1 go on. `charge` no longer answers a
  refusal: the clock step never refuses for a figure.
- A TRIAL THAT FAILS IS NOT "NOT INSIDE" (the model's note 6): `try_step` answers the step's
  refusal, K3's search (`least_cover`) hands it up, and the action is refused in the step's words.
  An ACTION refused on the copy after the step is, as before, not inside. No state is known in which
  a trial's step fails.
- ITEM 20, THE ROW ALARM. The service has no alarm of its own and needs none: on a chain, a transfer
  the row cannot pay ABORTS THE ACTION IN THE TOKEN SERVICE's WORDS, and the driver is red wherever a
  vector expects success or a text of `ex`. No test of this sitting met such an abort on the build
  as it is; the plants that take a row test out (DU6, DU8, DU11, PO1) meet it at once.

### What each action reads more for it (no read grows with what anybody holds)

- `claimDue`, beside its clock step and that step's K1: the sender's ONE position row and, per token
  of which something is due, ONE balance of the POOL row (at most two); the two debt rows are the
  clock step's. At most two transfers. No order, no lend figure, no index.
- a cover step that raised an excess: one balance of the POOL row. A margin take that borrows: one.
  A lend order's leaving or claim with interest: one, as before (it was `interest_due`'s).

### The tests

- THE MODEL's VECTORS at c17d453704: 229 by its own tool; the four new ones (`due-lender-leaves`,
  `due-lender-leaves-all`, `due-claim-filled`, `due-cover-excess`) and the two older `pool is lent
  out` vectors passed on the first build: no answer of the service differed from the model's.
- THE DRIVER (`tests/src/driver2.rs`, `tests/src/bench.rs`): `claimDue` is played and is held to a
  clock step; the final answers `Position.due { base quote }` and `DebtPool.due` are read from the
  rows; I1' counts `DUE[t]` (the POOL row = `R + F + EXITDUE + OWED + DUE`); I19 after every step:
  `DUE[t]` is the sum of the market's positions' figures; I19's STEP: a transfer `due` is made only
  in `claimDue`, POOL -> SPOT(sender); a figure falls only in its owner's `claimDue`, to zero, paid
  to the atom; it rises only for an account covered in that action owing that token, or for the
  sender of `cancel`, `cancelAll` or `claim` whose lend order offering that token left. I8 counts a
  covered position's rise of `due[t]` as what the cover raised over the debt.
- `tests/src/emptied.rs`, `an_emptied_pool_row_does_not_stop_the_market`: the model's typed play of
  that name on a chain. The state is `due-cover-excess` to its step 22 (the POOL row of the quote
  token at 12 atoms), thirty days on. The model plays each of its 27 actions on a copy; a chain has
  no copies, so each goes in a transaction of TWO actions: the action, then `open` of a token that
  does not exist. The transaction is undone either way; `no token` says the first was accepted, any
  other text is the first action's own refusal. 22 accepted, 5 refused in a rule's own words (bob's
  margin take `pool is lent out`, carol's `payBack` `nothing owed`, dave's `claim` `pool is lent
  out`, dave's `giveNotice` `not needed`, alice's `claimExit` `nothing to claim`), the owner's
  `setParams` accepted. Then for good: a poke (the cover; 51 owed to carol), her `claimDue` `pool is
  lent out` (the row holds 12), a repayment of bob's, her `claimDue` paid 51, `nothing to claim`.
- TWO UNIT TESTS on the recording world (`tests/src/proportion.rs`), for what no vector can see:
  `claim_due_asks_for_one_position_and_the_rows_that_are_due` (the reads above, and `no market`
  asking for the market alone) and `claim_due_pays_the_token_the_row_holds_and_lets_the_other_wait`
  (the model's note 3: each token on its own). THE SECOND IS A STATE WRITTEN BY HAND: an account
  owed in both tokens with one row short. A person reaches it by lending both tokens out; no vector
  of the model does, and none is written here (the shared vectors are the model's).
- THE UPGRADE TEST asks of the market that came from stage 1: both debt rows' `due` 0, the position
  made after the upgrade due (0, 0), and `claimDue` there `nothing to claim`.
- OWN VECTORS: the ten of `tests/vectors-b/stage2` reprinted by the model's tool (the new fields of
  events 7 and 10 and of the two answers, nothing else).
- THE WHOLE SUITES on the tree of this build (the first machine, 19 Dec, the upgrade from stage 1's
  ae4dfb06ca package): `ex service` 317 passed in 347.3 s (147 of the 153 stage 2 vectors played,
  the six not played are the model-only ones as before: four `config.byHand`, `open-bits-missing-part`,
  `rejected-proxy-rule`; no final query left unasked; no step answered in the token service's words
  where its vector expects success or a text of `ex`), `ex upgrade` 1 passed in 62.8 s. Both rows of the test log name d500401c4a, the pure
  merge, because the suites ran on the working tree before it was committed.

### Planted, each seen red on a0b18e4144 and put back (37 of 37)

The list's `FAULTS_DUE` (24) and the thirteen plants restated on the lines as they are now (IN2, CV2,
CV3, CV8, K9, LE1, LE2, LE2b, LE27, LE28, LE29, LE47, PO1). The model's eleven plants of the family
`due` and their twins here:

| the model's plant | here | red by |
|---|---|---|
| DueCancelRefused | DU1 | `due-lender-leaves` step 15: the cancel is refused `pool is lent out` |
| ClaimRefusedWhole | DU2 | `due-claim-filled` step 15: the claim is refused whole |
| DueInterestDropped | DU3 | `due-lender-leaves` step 15: the audit's I1' |
| DueOwedKept | DU4 | the same step: I1' (the interest counted in `OWED` and in `DUE`) |
| DuePaidInPart | DU5 | its step 16: `claimDue` succeeds where the row holds a part |
| DueClaimUnasked | DU6 | its step 16: refused `insufficient balance`, the token service's words |
| DueRowRemoved | DU7 | `due-cover-excess` step 25: I19 (`DUE` 99 and no position row) |
| ExcessUntested | DU8, DU8v | THE STOP RETURNS: the emptied-row play's first poke, and `due-cover-excess` step 23, refused `insufficient balance` |
| ExcessDropped | DU9 | `due-cover-excess` step 23: I1' |
| ExcessOwedHeld | DU10 | the same step: I9 (99 counted as collateral and not in the margin row) |
| BorrowRowUnasked | DU11 | its step 24: the margin take refused `insufficient balance` for `pool is lent out` |
| RowAlarmOff | none | the service has no alarm of its own (item 20, above) |

The service's own: the interest of an order that stays moved to the figure (DU2b, I19's step); I19's
two halves (DU3b, DU9b); `claimDue` leaving `DUE` or the account's figure (DU14, DU14b); `nothing to
claim` lost (DU13, and DU13u under the upgrade test); a read more (DU12) and a token left unpaid
(DU12b), each by its unit test alone; events 7 and 10 (DU15, DU16); `DUE` not zero at a market's
start (DU18, the upgrade test's audit). DU7 was green under its first filter and is red under the
right one: the lender of `due-lender-leaves` keeps a lend order, so his row stays whatever is planted.

### NO REACHABLE STATE (not planted, not counted)

Each is held in the model by a test on a typed state and has no play: C4c's whole-or-nothing (a
figure within one interest of its type: the model's ClockFigureUnchecked, InterestHalfCharged), K4's
kept excess (`DUE[t]` within one excess of 2^64: ExcessFitUnasked, ExcessKeptDropped), a trial of
K3's search whose step fails. The service's lines for them are the model's lines, read side by side;
no test of the service runs them.

## A cover and the book's levels: rulings A, B and D of 19 Dec (the model's c75c421046, its note 25)

The merge of the model at c75c421046 is d0649d46db: a pure merge, six files of the model, NO VECTOR
MOVED (229 by the model's tool before and after). The text: `actions-2.md` at K4, the dated line "A
COVER TAKES A LEVEL ONLY WHEN THE POOL'S LEG HAS REACHED ITS PRICE", and at K6; the coordinator's
summary and that line agree. No declared shape changes: no action, result, event or row.

WHAT IS BUILT (`rules/debt.rs`, `Act::sale`, under `SaleOpts::cover`; `math::sell_within`), in the
sale of a COVER step only (K1, K1b, K1c, `cover`, rule 16b's covers). `payBack`'s own sale and rule
9's takes keep their limits and are untouched.

- B, THE POOL'S OWN REACH. In a round whose pool leg traded nothing, the best level at price `P` is
  taken only if the pool leg that `P` ALONE allows trades nothing more (the floor and the collateral
  set aside): a buy: `quote_floor(X - 1, P) < Y + dy(1)`; a sell: with `dx` the largest for which
  `quote_ceil(X + dx, P) <= Y - dy(dx)`, `dy(dx) = 0`. Else the sale ENDS there, as on an empty book.
  So an order of a third party at a price worse than the pool's never changes a cover step.
- A, NO LEVEL. At a level so reached of which not one atom can be traded (what is left does not pay
  one atom with its fee, or all that can be sold raises under one quote atom), the book is EMPTY for
  the rest of this sale: the next round is the pool alone. The sale is out of collateral only where
  a pool leg could be made and what is left pays for none of it.
- D, A LEVEL WHOSE FIGURES WOULD NOT TAKE THE FILL. Before a cover's fill the four adds it makes are
  asked (the generation's accumulator, its `due`, the market's `unclaimed`, the fee pot); if one
  would pass its type the level is no level, as A. A sale that is no cover's, and a take, are the
  sender's own action: their fill answers `overflow` as before.
- UNDER THE SERVICE'S RULE AT K5 AND K6 (H) THIS ENDS A FALSE EVENT 19. Before, a third party's ask
  far above the pool's price, met by a cover whose pool leg could not sell, made the trial read "the
  sale of all its collateral would not pay its debt": no step, `cover` answered `nothing to cover`,
  and event 19 said the position's WHOLE debt as the shortfall for a position worth more than it
  owed. With B that level is not looked at: the steps are made (they sell nothing), no event.
- NO READ MORE: B is worked out on the pool row in hand, D on the generation's row the leg already
  holds and the pool row in hand.
- THE ALARM IS THE MODEL's (`More::dry`, its step check), not a text or an event of the service.

19 Dec 2026, ONE DATED LINE ABOUT THE TESTS: THE FAR-LEVEL PLAYS STAND ON A STATE THE MODEL'S OWN
CHECKER FAILS TODAY, AND ARE TESTED ANYWAY. A cover reaches a level beyond the pool's price only
where the pool can sell none of the token, and the one door to that is the pool's floor, which a
provider's whole exit beside standing debt still reaches: I16 does not hold from the clock step that
pays the exit, and the cover that is due there sells nothing. The exit slice's rule (ruling C) is to
make the state unreachable and is not built. Until it is, the three rulings can be seen nowhere else,
and a service without them says the false event 19 exactly there; so the plays run now. What keeps
the exception from outliving its reason: each play first asserts that the model's own CHECKED run of
it fails by I16 at exactly the clock step that pays the exit (`far::modelled`), and only then is the
stage 2 driver's I16 audit off from that step on, by the named switch `driver2::I16Off`. The day
ruling C is in the model that assertion is red, the switch goes, and the plays are turned as the
model's are. Every other audit and every comparison of the driver stays on in them.

### The tests (`tests/src/far.rs`)

Each play is written as a vector WITHOUT answers; the model of this tree writes the answers when
the test runs (`ex_model::vector::write_unchecked`, the service's rule set in the model by
`config.noBooking`), and the stage 2 driver plays the result: every step's refusal, answer,
transfers and events compared. NOTHING IS PINNED TO A FILE. The market is the model's: base
precision 6 (the base floor is 1,000,000 atoms), quote precision 4, pool 5,000,000 and 500,000,000,
fee 1000, the fast exit queue. Ann sells 100,000 base on margin (63,760 borrowed) and takes out to
the margin limit; the provider leaves; one clock step leaves the pool at its base floor.

- `an_order_worse_than_the_pool_never_changes_a_cover` (the model's test of that name and its
  `under_the_service_rule_a_far_ask_says_no_shortfall`): five plays, with no ask, an ask of 3,000
  at the grid's top, at 10,000,000, at 600,000, and 100,000 at 105. In each `cover` answers 2 with
  two steps that sell nothing, a spot sale's K1 makes the same two and K1a ends the sale, and no
  event 19 is said; the model's answers of the cover and of the sale are THE SAME in all five.
- `a_far_ask_says_no_shortfall` (the same model test, the sale alone): with nothing on the book and
  with the ask at the grid's top, a spot sale of 1,000 base is sent BY HAND on the state the driver
  played, so that the first thing asked is the event: no event 19; then K1's two steps that sell
  nothing, the model's answer (`covers` 2, `stopped` 2), nothing moved.
- `a_level_the_pools_price_has_reached_is_taken`: an ask at 99.5 that a take has brought the
  pool's price to; at the floor `cover` buys 24,919 atoms of it for 2,479,441.
- `a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`: that state with ONE THING SET BY
  HAND, the level's accumulator one under the top of a u128 (the tester writes the row between
  blocks; NO PLAY IS KNOWN TO BRING ONE THERE: this is not a state reached by actions, and it is
  the model's own way of holding ruling D). `cover` answers 2 and sells nothing, three hourly pokes
  and a bystander's deposit are taken. The answers after the hand's write are those of the model's
  typed test, written out.
- `a_takers_own_take_at_a_level_that_would_not_fit_is_overflow`: a market with nothing owed, an ask
  at 101, its accumulator set by hand: a take up to 101 is refused `overflow`, nothing moved.

THE WHOLE SUITES at debdba3dd8 (the first machine, 19 Dec): `ex service` 321 passed in 343.0 s (four
of `far.rs` among them; its fifth test came after and ran with the others of `far.rs`, 5 passed; 147 of 153 stage 2 vectors played, the same six model-only ones not),
`ex upgrade` 1 passed in 55.1 s. The model's tool: 229 shared and 11 own vectors, 0 failed.

PLANTED, each seen red on debdba3dd8 and put back (the list's `FAULTS_FAR`: 7 of 7 there, and an eighth, LV2e, on
1aba86b1ec):

| the plant | the model's | red by |
|---|---|---|
| LV2: rulings A and B out, the whole reading before 19 Dec | LevelEndsCover | the play with the ask at the grid's top: `cover` is `nothing to cover` where the model makes two steps that sell nothing (the false shortfall's branch); the play with no ask passes |
| LV2e: the same, under the sale sent by hand (on 1aba86b1ec) | LevelEndsCover | THE FALSE EVENT 19 ITSELF: with the ask at the top the sale's K1 says `coverShort` with 63,760, her whole debt; with no ask nothing is said |
| LV1: ruling B out alone | CoverPaysAnyLevel | the play with the ask at 600,000: 11 atoms paid 6,600,704 where the model sends nothing; the plays with the ask at the top and at 10,000,000 PASS under it: ruling A's line alone holds them |
| LV3: an unreached level ends the sale as out of collateral | none | the ask at the top: `nothing to cover` |
| LV5, LV5s: ruling B too far (no ask, no bid is ever reached) | none | the reached level's play (`cover` answers 2 for 1); `cover-step-levels` step 11 |
| LV4: ruling D out (by hand) | LevelFigureUnasked | `cover` is `overflow` |
| LV6: a fill never refuses (by hand) | none | the taker's take at the level is accepted |

RULING A HAS NO PLANT OF ITS OWN: taken out alone, with B in force, nothing here or in the model
reaches its line (LV2 takes both out; LV1 shows A standing when B is gone). `DryCoverUnsaid` has no
twin: the alarm is the model's.

NOT HELD BY ANY PLAY, read beside the model's lines: ruling A's line with ruling B in force (a level
the pool's price HAS reached of which nothing can be paid, at a pool that sells nothing; the model
has no play of it either); the three other adds ruling D asks; ruling B for a cover that SELLS at
the quote floor (the mirrored side, which the model's play did not reach).

### NEXT, from the coordinator's messages (19 Dec), each a sitting of its own, nothing of it built

1. BY LATER MERGES OF THE MODEL's BRANCH, each when the coordinator gives its hash (the service
   follows the model; `claude/exchange` is never merged here directly):
   - ruling C and a new ruling (6): the exit slice cut by I16, K1c after a clock step whose slice
     paid, one reading of the debt limit `R[t] - floor[t]`; a take's pool leg that sells token `t`
     ends where `R[t] - floor[t] = SD[t]` (partly filled, 9b's stop code), a cover never stopped by
     it. WITH IT THE FAR-LEVEL PLAYS TURN: `far::modelled` goes red and `driver2::I16Off` goes.
   - stage 1's ccabd24c1e: the order row loses `taken`, `orderChanged` has eleven fields, an
     order's earned figure is `floor(s x (acc - acc0) / 2^64)`; the model's fault numbers after
     `ClaimKeepsAcc0` move by one; head 47f386a4ab comes with it (a tester's tools:
     `/Users/dlarimer/agents/app/head-tools/47f386a4ab`, a source to copy from). The upgrade test's
     starting package is built again from that stage 1 then, and stage 1's `cancelAll` port and its
     page's `more` come with it.
   - stage 2's `claimExit` in the same shape (pays what is unclaimed, `acc0 := acc`; the lifetime
     `taken` leaves the exit row, its event and its answer).
   - a vector, played by actions, of `claimDue` with both tokens due and one row short: the unit
     test on a state written by hand and its plant DU12b give way to it.
2. NOT BUILT, the model has not decided them: a stop code 5 for a pool leg that ends because the
   token is all lent; a bound for the read of the sender's orders on borrow's refusal path
   (`lend::lender_text`, left as it is).
