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
   row is removed (list 12; before it, only a closed one). The emptied open generation's level
   is marked closed, so the next order there starts generation g + 1; its one event says
   R 0, S 0, closed, with the generation's `acc`.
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
  `psibase::index_event` (index thread 2; `service/src/index.rs` has the record, 79 bytes):
  the trade (event 3's figures and `seq`), the pool as the action left it (X + FX, Y + FY, T),
  the block's time as events 1 and 3 say it (list 11), and whether the trade says a price
  (list 12). `ex+2` reads no clock and no other service.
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
  | `trades`, `tradesAfter` | trades (market, seq) | newest 500 | 1 new row, 77 bytes; the oldest removed when full |
  | `candles`, `Market.day` | candles (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 120 bytes rewritten: 720 |
  | `poolPoints` | points (market, interval, start) | newest 1,440 of each of 6 intervals | 6 rows of 76 bytes rewritten: 456 |
  | `Market.last`, `prevClose` | markets (market) | 1 row | 119 bytes rewritten |
  | `indexBlock` | head | 1 row for the service | 16 bytes rewritten |

  A trade: 15 rows written, 1,388 bytes, of which at most 77 + 6 x 196 are new rows (a new
  candle and point only when an interval starts) and none once the lists are full. A pool
  change without a trade: 8 rows, 591 bytes. A market at its bounds holds 1.73 MB whatever is
  traded. The service's own cost per trade besides: the 79 bytes of the record in the block and
  one row (the seq counter, list 8).
- GAS. `ex` states 1,500,000 gas a record (`index::GAS`; the sender is billed the stated figure).
  The first figure, 400,000, was too little for the worst record (a trade that starts all six
  intervals with every list full): from the 1,441st trade on, records failed and trades were
  missing from the tape. The test `only_the_newest_trades_candles_and_points_are_kept` runs that
  worst record 5 times. NOT MEASURED: how much of 1,500,000 it uses; the figure can come down
  once measured. A record that fails leaves no row and nothing tells `ex`.
- `tradesAfter.more` can never be true while the tape keeps 500 and a call gives 500; it is
  answered as the schema asks.
- `prevClose`: the last priced trade before the day of the newest one, or, when nothing has
  traded today, the newest one. `day`: the D1 candle of today, null without one.
- List 12, the trade that says no price: the rule is `math::prints(base, quote, bp)`: the trade's
  own price `quote / base` taken down to the grid (N3, as a buy's limit), and the trade is too
  small when N5 says an order of `base` at that price is. MY READING of "under the N5 minimum of
  its market" (N5's minimum depends on a price; the trade's own is the only one a trade has).
  Such a trade is on the tape, counts in a candle's `base`, `quote` and `trades`, and sets no
  `last`, `prevClose`, open, high, low or close. When it is the first trade of an interval the
  candle is opened flat at the last price there is; with no priced trade yet, no candle is made
  (its volume is then only on the tape).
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
