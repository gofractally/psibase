# `ex` (Rust service, package B): what the contract did not decide, and what the service does

The contract is `mocks/trade/build/` (`actions.md`, `service.schema`, `live.md`,
`tokens-contract.md`, `vectors/README.md`). This build follows change lists (1) to (10) for the
service `ex` and for the queries that `ex+1` can answer from `ex`'s own tables. NOT BUILT: the
index service `ex+2` (trades, candles, pool points, a market's `last`, `prevClose`, `day`,
`indexBlock`) and `me.transfers`; see "The queries".

The model's notes are `../model/CONTRACT-NOTES.md`; its numbers are cited as "model N". Where
both builds had to choose, they chose the same, and the shared vectors hold the choice.

## Readings shared with the model

1. **Memos** are constant plain words per kind of transfer (`data.w`): what a person reads in a
   wallet (model 1). `data` is one keyed pjson object, packed by the tree's coder (model 2).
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
    touched), 4, 3, 5 (base, quote, share token), 6. `orderChanged` only for the sender's own
    order (model 16). `levelChanged` of a CLOSED generation carries its frozen `R` and `S`, is
    repeated when an order leaves it, and is not sent when the last order leaves and it is swept.
    `enterPool` emits `traded` when its conversion traded: `base` and `quote` are the
    conversion's, `poolBase` the base its pool legs moved.
11. **The most events of one action.** Every action but `cancelAll`: at most `max_levels + 6`.
    `cancelAll`: at most `2 * CANCEL_ALL_MAX + 3` = 67 (32 generations, 32 orders, the pool, two
    balances).
12. **A cost beyond a u64** (quote plus fee of a take or of a standard order) is `insufficient
    funds`: the sum is only compared with a balance, never paid as one amount (TS A3; vector
    `rounding-grid-top`). The service answered `overflow` before the vector showed the model's
    reading; the model's is the contract's.

## Choices of this build for list (8)

- **`traded.seq`**: block number << 32 | the trade's number in its block, counted over the whole
  service in one row (`SeqTable`: the block and the next number), rewritten by each trade.
- **E8** reads SPOT(sender) once per token moved, at the very end of the action, after the PAID
  check. `open` emits the balance always (0 for a row it has just opened); `report` only for an
  open row.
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
- **Reads.** `getEscrow` answers the trustee and its sub-accounts, so `ex+1` reads the PAID,
  LEVEL and SPOT rows itself. (`heldBy` of `tokens+1` lists only rows held for somebody else:
  not PAID or LEVEL.)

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
- NOT BUILT, and answering an explicit error rather than something made up: `me.transfers`
  ("not built: the token service's range read of transfers"). It is ONE `transfersIn` call of
  Tokens (tokens-contract.md R3), and this tree's Tokens (c24a882165) has no `transfersIn` and no
  pair chain: section S of that file lists it under "what cannot be done until the tree is on
  the step 3 branch". Nothing of `ex` or `ex+2` stands in for it. `ratePoints` is always empty
  (stage 2).

## The index service (`ex+2`, crate `ex-index`)

- `ex` hands ONE record per action that traded or changed a pool to `ex+2` with
  `psibase::index_event` (index thread 2; `service/src/index.rs` has the record, 86 bytes):
  the trade (event 3's figures, `px` and `seq`), the pool as the action left it (X + FX, Y + FY,
  T), and the block's time as events 1 and 3 say it (list 11). `ex+2` reads no clock and no
  other service.
- Its tables are in the index thread's own database. `ex+1` reads them through the `db`
  service, which opens that database read only for the accounts of the same app
  (`packages/system/Db/src/Db.cpp`, "AN INDEX THREAD'S DATABASE, FROM OUTSIDE THE THREAD").
  FINDING, outside this package: `psibase::KvHandle::new` (rust/psibase_service) sends only the
  chain's databases to `db` and asks the node itself for an index thread's, which the node
  refuses an unprivileged service ("service may not open databases"); `ex+1` therefore calls
  `db.open` by name and imports the handle.
- The index is read ONE BLOCK LATE (`indexBlock` says which block it holds).
- NO QUERY SCANS. Every list is one seek and a run of rows in key order, and everything is
  bounded per market. Bytes are key plus packed value, measured:

  | Query | Index (key) | Kept per market | Cost of a trade |
  |---|---|---|---|
  | `trades`, `tradesAfter` | trades (market, seq) | newest 500 | 1 new row, 84 bytes; the oldest removed when full |
  | `candles`, `Market.day` | candles (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 84 bytes rewritten: 504 |
  | `poolPoints` | points (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 76 bytes rewritten: 456 |
  | `Market.last`, `prevClose` | markets (market) | 1 row | 107 bytes rewritten |
  | `indexBlock` | head | 1 row for the service | 16 bytes rewritten |

  A trade: 15 rows written, 1,167 bytes, of which at most 84 + 6 x 160 are new rows (a new
  candle and point only when an interval starts) and none once the lists are full. A pool
  change without a trade: 8 rows, 579 bytes. A market at its bounds holds 1.42 MB whatever is
  traded. The service's own cost per trade besides: the 86 bytes of the record in the block and
  one row (the seq counter, list 8).
- `Px` packs to 6 bytes in pssz as a member struct (list 14 says 5: `m` 4 and `x` 1; the sixth
  is the packing's, for a struct inside a struct).

### Can a record be lost? (the hand-over to `ex+2`)

- WHAT HAPPENS WHEN AN INDEX CALL FAILS, as the node is built (INDEX-THREADS.md, "How an event
  fails"): the event's writes are undone, the node keeps a row in its table of failed events
  for an hour (read by privileged services only), and THE BLOCK GOES ON: the trade stays done.
  An index service on thread 2 cannot refuse the action that made the record; only the
  hand-over call itself can (`indexEvent` is refused inside the transaction when the node will
  not take the request, and then the whole action is refused).
- So it is made impossible by construction, not caught afterwards:
  1. The work of one record is FIXED: one market row read, at most 15 rows written and 13
     removed, every key and value of a fixed size. Nothing a trader chooses adds work: not the
     levels crossed (a number in the record), not amounts, not the market, not the time. A
     record only selects among the branches (trade or pool change; candle and point of each
     interval new or there; each list full or not).
  2. The WORST record takes the dearest branch of each: a trade that starts a new candle and
     a new point in all six intervals with all twelve lists and the tape full. MEASURED by
     bisection on the stated gas (`build/runs/gas.py`, lists 13 and 14 and the record count in): recorded at 691,250
     gas, lost at 690,000. (The first trade of a market and a pool change are cheaper: nothing
     is removed.)
  3. `ex` states 1,000,000 gas a record (`index::GAS`): the measured worst and 45%. The margin
     is for the compiled code, the only thing the count depends on: another compiler or
     library version moves it; no data does.
  4. The test `only_the_newest_trades_candles_and_points_are_kept` runs that worst record five
     times (1,445 trades a day apart) and fails if one is missing from the tape, the candles or
     the points. Planted: the limit at 685,000 (0.7% under where a record is lost): red. A rebuild
     that passes the limit therefore fails the suite before it ships.
  5. The other ways an event fails (no code, a trap, an abort, a refused host call) are in
     `ex+2`'s own code and not reachable by a record `ex` makes: it aborts only for a record
     that is not `ex`'s or does not unpack, sums saturate, and it calls nothing but its tables.
- What grows with something an attacker controls: NOTHING in a record's work. What an attacker
  does control is how many records there are (one per action that trades or changes a pool,
  each billed its stated gas to the sender) and how many markets exist (1.42 MB each at most,
  made by `createMarket`, which has no fee of its own in stage 1).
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
- `tradesAfter.more` can never be true while the tape keeps 500 and a call gives 500; it is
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

## Building and testing

- The tests are compiled into the service crate (`#[path]` module in `service/src/lib.rs`): the
  tester's host functions are made by the `psibase::service` macro for the crate that holds the
  service only. `service/build.rs` lists the vector files (the tester has no folder listing).
- `tests/run.sh [filter]` after `build/env.sh`. There is one generated test per vector file:
  `vector_<name>` (dashes as underscores), so a vector runs alone.
