# `ex-model`: what the contract did not decide, and what the model does

2026-12-18. Package A. The contract is `mocks/trade/build/` (`actions.md` with its change lists
(2), (3) and (8), `live.md`, `STAGES.md`, `service.schema`, `tokens-contract.md`, `vectors/README.md`). Each entry
below is a place where the text was silent or two readings were possible; the model takes the
reading written here, the vectors hold it, and a build that reads otherwise differs at the vector
named. Nothing here overrides the contract: if the contract is amended, the model and the vectors
follow and the entry goes.

## Agreed with the service builder (through the coordinator)

1. **Memo per kind of transfer** (`data.w`): place "Order placed", fill "Order filled", pay
   "Payment for a trade", claim "Proceeds of an order", cancel "Order cancelled", enter "Pool
   entry", exit "Pool exit", dust "Rounding to the pool". The memo is compared. `memo-format.md`
   is a proposal (STAGES B27): when it is agreed, `Data::memo` and `vector::data` are the model's
   one seam.
2. **`data` of each transfer.** Integers are compared by value (a number or a decimal string).
   `createMarket`: `w: enter` with `b`, `q` (the amounts) and no `f`. `enterPool`: `b`, `q` =
   `paidIn`, and `f` always. Every leg of one take carries the take's TOTALS in `b`, `q`; the
   payment to the pool carries `f` (all fees). In a `placeLimit`, `o` of every leg is the id of the
   order that rests, `0` when none rests. `dust` has only `v`, `w`, `mk`. A claim's `b`, `q` are
   what that claim paid (the proceeds, and the offered token returned when the order leaves).
3. **`insufficient funds`** is decided by ONE read of SPOT(sender) before any transfer. A
   standard `placeLimit` whose take part is funded but whose remainder cannot be funded is refused
   whole (`place-refusals`).
4. **`levels`** counts the level legs that traded, not pool legs. A level passed over (TS G1,
   X2) counts toward `max_levels` and not in `levels` (`take-level-passed-over`,
   `take-limit-passed-over`). `sold` / `bought` of `enterPool` are without the fee.
5. **Closed generation.** `final_r`, `final_s` are frozen at the close; the figure that I2 sums is
   the falling "left" figure (what the remaining orders can still take back).
6. **UI events**, numbered 0 to 6 (list 8). Within one action the model writes: `marketCreated`,
   `poolChanged`, every `levelChanged` (in the order the action first touched the generations),
   every `orderChanged` (orders that remain by id, then orders that went), `traded`, then E8's
   `balanceChanged` (base, quote, share token) and `configChanged`. Section 5 says only "the
   order the builds already emit (TS)" for events 0 to 4: if the service emits them otherwise, a
   driver compares the events of a step as a SET of events 0 to 4 followed by event 5 in order;
   nothing in `live.md` depends on their order within an action (R-A).

## The text did not decide

7. **Order of the transfers of `claim` and `cancel`.** Claim: PAID to SPOT (proceeds), then LEVEL
   to SPOT (what is left, only when the order leaves), then E5's dust. Cancel: LEVEL to SPOT, then
   PAID to SPOT, then dust. `cancelAll`: the orders by ascending id, each as a cancel.
   (`claim-bid-pinned`, `cancel-plain`, `cancel-all`.)
8. **`fault: due` in `cancel` and `cancelAll`.** Rule 8 states the test for `claim`; a cancel pays
   the same `claimable`, so the model tests it there too. Unreachable by actions; held by
   `tests/hand.rs::a_claim_cannot_exceed_its_generations_due`.
9. **`fault: spot`** is the refusal when a transfer would leave a spot row whose beneficiary is
   not the sender (S1). ACCEPTED into the contract's reading (coordinator, list 8). Unreachable
   by actions.
10. **E5 only for a CLOSED generation** (ACCEPTED, list 8). When the last order leaves a closed generation, its `R`
    and `due` left over go to the pot. An OPEN generation that becomes empty keeps the atoms of
    `due` that rounding left (they are counted in `unclaimed` and in the PAID row) until that
    generation closes and its last order leaves; a later joiner starts from the current `acc`, so
    cannot claim them. They are never lost and never payable; I3 holds throughout. If the owner
    wants them swept at once, E5 gains a case. (E5 itself: `paid-dust`, `claim-partial`.)
11. **Unreachable branches kept.** "A remainder never crosses" (rule 6): after the take loop a
    remainder at `back(limit)` cannot cross unless the level limit stopped the loop, and then
    nothing rests (TS K1): `would cross` is reachable only for post only. TS 7's "open generation
    with `S = 0` and `R > 0`": not reachable (the last order takes all of `R`). Both are coded,
    neither has a vector.
12. **A remainder that cannot join.** If joining would give 0 shares or overflow (TS A4, W6), the
    open generation is closed and a new one opened (`place-nearly-empty`). If a NEW generation
    cannot take it (amount under the minimum after the take): returned, not rested, `order = 0`
    (`rest-under-minimum`).
13. **Order of `take`'s end checks.** `filled too little` before `nothing done`: a take that did
    nothing with `atLeast > 0` answers `filled too little` (`take-refusals` steps 10, 11).
14. **`overflow` in post only** (the quote a bid must hold does not fit u64) is answered before
    `insufficient funds` (`rounding-grid-top` step 4).
15. **`enterPool` and `traded`** (list 8 overrides the earlier reading): an entry whose
    conversion traded emits `traded` with `side` 0 when it bought base and 1 when it sold,
    `base` = sold.base + bought.base, `quote` = sold.quote + bought.quote (without the fee),
    `fee` the result's, `poolBase` the pool legs' base, `levels` the result's. An entry in the
    pool's proportion emits none. (`events-enter-conversion`.)
16. **`orderChanged`** is sent for the sender's order on place, claim, cancel; NOT for the makers
    of a level that was traded with (their figures follow from `levelChanged`: T0, no work for
    orders an action does not name).
17. **Share token ids** are the next free token id of Tokens at `createMarket`; vectors with
    several markets depend on it (`shares-market-on-share-token`).
18. **`HolderRejected`.** Rule 3 says `createMarket` fails with Tokens' text when the issuer
    denied `ex`. In the model that is met at `open` (rule 0), which is where `ex` first accepts
    the token: a sender cannot hold a spot row of a token `ex` could not accept, so `createMarket`
    never reaches the accept with funds behind it. The vector shows the refusal at `open`
    (`rejected-listing` step 7). For a step whose refusal is Tokens' own
    (`tokens.transfer`, and that one) a driver compares only THAT it was refused: the model's
    Tokens texts (`NoDeposits`, `MayNotWithdraw`, `NotOpen`, `HolderRejected`) are placeholders.
19. **A pool at the floor cannot trade.** With `X = MINX` exactly, every buy is `nothing done` and
    the pool can only grow by a sell or an entry (`adv-first-inflation` starts at twice the floor
    for that reason; `take-pool-minimum` holds the edge).
20. **Share value.** `actions.md` states no case in which a share's value may fall, and the
    model found none. What is checked after every action: `X * Y / T^2` on the RESERVES does not
    fall, `FX / T` and `FY / T` do not fall, and `X * Y` does not fall while `T` is unchanged.
    For the service's audit: the same product on the ROWS, `(X + FX) * (Y + FY) / T^2`, is not an
    invariant (an entry mints on reserves and pot together and each is rounded apart); reserves
    and pot are to be measured apart, as here.
21. **`sidePoolOf`** (service.schema) is a query field; the model answers the queries the vectors
    carry (`market.pool`, `book`, `audit`, `me.orders`) and has `Model::share_of` for it. No rule
    of actions depends on it.
22. **Twin markets.** Two vectors (`adv-sandwich-entry`, `adv-fee-enter-exit`) set "the same
    pool, untouched" beside the attacked one. Rule 3 allows a second market on a pair with another
    fee, so the twin has 1,001 ppm instead of 1,000; the tests compare only figures that the one
    ppm cannot turn (and say so where it shows: the twin's fee on 4,985,069 is 4,991, not 4,986).

## List (8), `live.md`: what the text did not decide

23. **A closed generation's `R` and `S` in `levelChanged`.** `live.md` G8 says "a cancel changes
    `R` and `S` of a closed generation and the other makers' remainders by rounding". In the
    model (and in the Rust service: `order_figures` reads `r0`, `s`) the figures of a closed
    generation are FROZEN at the close (TS A5): an order that leaves takes `floor(s * R / S)` of
    the frozen figures and nobody else's remainder moves. So the event for a closed generation
    carries the frozen `R`, `S`, the `acc`, and `open = false`; section 3's derivation holds with
    exactly those (held for every maker after every step of the random stream: 50,562 figures,
    13,769 of them in closed generations). The model still SENDS the event when an order leaves
    a closed generation that remains (cancel, cancelAll, or a claim that removes the order), as
    list (8) asks; it repeats the same values, which R-A allows. When the LAST order leaves, the
    generation is swept (E5) and no `levelChanged` is sent: there is no generation to report, and
    a pictured closed generation with no order of the person is not shown anywhere. If the owner
    wants a closing "gone" event, it needs a value to carry (`R = 0, S = 0`?): not decided.
24. **R-D's bound does not hold for `cancelAll`.** "One action emits at most `max_levels + 6`
    events": `cancelAll` removes up to 32 orders, each with its `orderChanged` and its
    generation's `levelChanged`, plus `poolChanged` and two `balanceChanged`: up to 67, whatever
    `max_levels` is. Every other action is within the bound (checked on every step of the stream
    and of every vector). The text wants "or `2 * CANCEL_ALL_MAX + 3` for `cancelAll`".
25. **E8, "moved".** A token is reported when a transfer of the action went into or out of
    SPOT(sender), even if the row ends where it began. Order: base, quote, share token of the
    market the action names. A refused action emits nothing.
26. **Rule 0 and E8 together.** `open` emits exactly one `balanceChanged` (rule 0), not a second
    by E8 (it moves nothing). `report` for a row that is not open emits nothing and succeeds.
27. **`seq` in the vectors.** The block is not in a vector. The model plays one block a step,
    numbered from 1 (`Model::at_block`); the number within the block counts accepted actions that
    emitted `traded`, over all markets. What a driver compares is in `vectors/README.md`.
    Several trades in one block: `tests/live.rs::the_sequence_of_trades`.
28. **`sidePoolOf`** in event 0: the market whose share token is this market's base, else the one
    whose share token is its quote, else 0 (`events-report-config`).
29. **Events 1 and 3 and list (9)'s aggregates.** `poolChanged` carries all of `X, Y, T, FX, FY`
    after every action that changed any (pool size, share value and the pot follow from it);
    `traded` carries `fee` in the asset paid (quote for side 0, base for side 1) with `side`, so
    fees per interval can be summed per asset. Fees that do not come with a `traded` do not
    exist: every fee is a take's, a placing's take part or an entry's conversion, and each emits
    event 3 since list (8).

## Tokens as it is on chain (from the service builder's run against the real Tokens)

- A precision is at most 8; a token's whole supply fits a u64; a token that may be proxied keeps
  take, freeze and cancel (none of the three settings). The model's ledger enforces all three
  when a vector is set up (`Ledger::create`, `Ledger::issue`), so the writer cannot produce a
  vector a chain cannot play. Restated for it: `create-precisions` (0, 6, 8),
  `rounding-precision-8` (was `-18`), `rounding-grid-top` and `rounding-wide-product` (quote
  precision 8; their edge is the size of the price and the width of N2's product, not the
  precision), `rounding-wide-shares` (halved: supply 2^63 + 2^44), `rejected-listing` (the
  proxied tokens have no settings).
- Rule 3's proxy clause (`may_proxy & (TRANSFER | ACCEPT) = 0`) cannot be reached on chain by
  itself. It is held in the model only: `rejected-proxy-rule` (marked `modelOnly`) and
  `tests/live.rs::what_tokens_would_not_create`. N5 and N6 for precisions over 8 are dead text.

## The vector format: additions to `vectors/README.md`

- `note` (text, not compared): what the vector shows.
- `modelOnly: "<why>"`: no chain driver plays the vector; see `vectors/README.md`.
- `report` is a step like any action of `ex`.
- Transfer: `memo` (compared), beside `data`.
- `final.rows[]`: `terms` (the row's terms byte) beside `amount`.
- Tokens of the setup: `flags` (1 unrecallable, 2 unfreezable, 4 uncancellable; `listable: true`
  = 7, `false` = 0), `mayProxy` (1 transfer, 2 accept), `deniesEx` (the issuer denied `ex`).
- Funds: `frozen: true` on a spot row.
- Steps that are not actions of `ex`: `tokens.transfer` (`token`, `from`, `to`, `amount`; sent by
  the step's sender) and `tokens.setReject` (`token`, `on`).
- `final.queries` are written by the model for every market, level and account the vector
  touched: a driver that has no query service skips them and compares `final.rows`.
- A vector's family is the file name's prefix up to the first name part (`take-level-three` is of
  `take-level`). The one file given by the contract, `pool-leg-pinned`, is of `take-pool`'s rule
  and its own prefix.

## Not modelled

- Order expiry in any form (owner, list (3)): no `expires`, no time-driven work. `timeless` and
  `adv-time` hold that no result depends on the block time.
- Margin (mode 1): the three margin actions and `mode = 1` answer `margin not open`.
- The query service beyond the four queries above; candles; transfer history.
- `adv-rows` (a measurement of time against the number of rows) and `adv-paid` as a stream: they
  are the stress driver's (package G). The model's part of `adv-paid` is `check_step`'s "an action
  changes the rows of the one market it names".

## Building

The crate has no chain crate and no workspace of its own: it is excluded from `packages/user`,
and cargo resolves it with that workspace's lock and target folder (member crates depend on it by
path; the versions are those its own lock had; `model/Cargo.lock` is no longer read). The tree's `packages/.cargo/config.toml` builds for
`wasm32-wasip1`, so host runs name the target:

    cd packages/user/Ex/model
    cargo test --offline --locked -p ex-model --target aarch64-apple-darwin
    cargo run  --offline --locked -p ex-model --target aarch64-apple-darwin --bin ex-vec -- check ../vectors

`ex-vec gen ../vectors` rewrites every file from `src/scenarios.rs`; `faults` and `coverage` are
the two reports `vectors/README.md` asks of a driver. Without the default feature `vectors` the
library has no dependency (the arithmetic of `math.rs` and `wide.rs` for a plugin's previews).

## Contract list (11): `poolChanged.time`

Event 1 is `poolChanged(market, X, Y, T, FX, FY, time)`; `time` is the block's time, the same
value as `traded.time` of that block. In the model it is the step's `time`; a driver compares it
as it compares `traded.time` (the time of the block the step was in). Planted fault
`PoolEventNoTime` (family `events`): 71 of the 73 vectors fail with it. The contract's own example
in `vectors/README.md` ("Format") still shows six fields.

## Contract list (12): E5 for any generation, dust trades and `last`

**(a) E5.** When the last order leaves a generation, OPEN or CLOSED, what is left of `R` and of
`due` is swept to the fee pot and the generation is removed. Readings the text did not decide:

- The generation NUMBER is not used again: the level keeps its counter, and the next order at
  that level starts generation n + 1 (`claim-open-generation-swept`: 0, then 1). A build that
  keeps the counter in a row it removes with the generation would start again at 0, and an event
  of the old generation 0 applied late (R-A, "apply blind") would then overwrite the new one. The
  contract should say where the counter lives; it is one small row a price level ever used.
- The event of an emptied OPEN generation is `levelChanged(..., R = 0, S = 0, acc, open = false)`
  with the generation's `acc` as it was. It takes the place of the generation's event in the
  order first touched; no second event is sent for it. A CLOSED generation swept still sends none
  (list 10), so a picture learns that an open generation is gone and does not learn it of a
  closed one.
- TS 7's "an open generation left with no share and something in R is closed" can no longer
  happen: such a generation has no order and is swept.
- A cancel that empties a generation now makes up to four transfers (the order's funds, its
  proceeds, and the two sweeps), a `cancelAll` up to 128; its events are unchanged.
- A claim cannot race the sweep: a generation is swept only when it has NO order, a claim of an
  open generation never removes the order, and `claimable <= due` is tested before anything is
  paid. Planted fault `OpenDustKept` (the rule before list 12; family `claim`).

**(b) Dust trades.** `Market.last` is in the model (it is the index service's on a chain) and in
`final.queries`. Reading of "under the N5 minimum": with `P` the grid price at or under
`quote / base` of the trade, the trade is too small an order at `P` (`base < MINB(P)` or
`quote_floor(base, P) = 0`); `math::trade_counts`. The candles are not in the model. Planted
fault `DustSetsLast` (family `events`). What this does NOT close is in `stress/FINDINGS.md`: N5
is a minimum in BASE units, so a trade of exactly the minimum still counts where the minimum is
worth few quote atoms (20 base atoms at 1.0000 with base precision 4; ONE atom with base
precision 0), and its rounding of up to 2 quote atoms still prints.

**List (10) faults planted:** `ClosedEventNotFrozen` (a closed generation's event carrying what is
left; `events-closed-generation` fails with it) and `EventsOutOfOrder` (`traded` before the
levels and orders; 37 vectors fail with it).

## Contract lists (13) and (14): `px`, the market's generation counter, the swept closed generation

Parts of the list (12) section above are SUPERSEDED: (b) whole (`trade_counts` and the fault
`DustSetsLast` are gone), "the level keeps its counter", and "a CLOSED generation swept still
sends none".

**(i) `px`.** `traded(market, side, base, quote, fee, poolBase, levels, px, time, seq)`;
`Px { m: u32, x: i8 }`, `m * 2^x`, `2^31 <= m < 2^32`; `math::Px` with `floor(quote, base)`,
`of_pool(X, Y)`, `of_grid(price)`, ordered by `x` then `m`. `Market.last: Option<Px>`.
Planted fault `LastFromAmounts` (family `events`): `px` from the trade's quote / base.

- **The exponent fits an i8.** A grid price has `x - 22`: -86 to 42. A pool of u64 reserves is
  from just over 2^-64 to just under 2^64: -95 to 32. Typed in `tests/math.rs`
  (`the_printed_price_by_hand`: 1/(2^64-1) is (2^31, -95); (2^64-1)/1 is (2^32-1, 32); the base
  floor of precision 0 against all the quote is (2^32-1, 21)).
- **The floor and the grid.** A grid price is exact, and a pool standing exactly on a grid price
  prints that grid price's bytes (`a_grid_price_prints_exactly`). The floor alone therefore
  never puts `last` a step from a grid price it equals. But a pool almost never stands ON a grid
  price: a pool leg toward a limit stops at the last whole atom before it, so `px` after such a
  leg is one or more steps of 2^-31 UNDER the grid price for a buy (and at or over it for a
  sell, where the floor may then land exactly on it or a step under the true ratio). Seen in
  `events-px-level-fill`: 100.2499999702 for a buy "to 100.25". A view must ROUND to its digits
  (9 significant digits are safe: one step is 4.7e-10 of the price), never cut.
- A decimal price that is no binary fraction is under itself by up to 2^-31: a pool of
  105 : 100 prints m 2254857830 (1.05 * 2^31 = ...830.4). Same remedy.
- Precision does not enter: `px` is in atoms per atom; a view scales by 10^(base precision -
  quote precision).
- **The text did not decide:** `market.poolPrice`, named by list 13, is not in `service.schema`;
  the form is list 14's. For `enterPool` the pool's price is taken after the conversion, before
  the entry's amounts are added. A take whose last filling leg is the pool prints the pool even
  if it filled levels before.

**(ii)** `Market.next_g`: one counter per market. Planted fault `GenerationPerLevel` (family
`place`). No row is kept for an emptied level.

**(iii)** A swept CLOSED generation sends one `levelChanged` R 0, S 0, open false. Planted fault
`SweptClosedSilent` (family `events`).

**The event bound of `cancelAll`, from the rules: 67.** It cancels at most 32 orders of one
market (`CANCEL_ALL_MAX`). Each order: one `orderChanged` (32). Each generation an order was in:
one `levelChanged`, whether it lives on or is swept, open or closed; at most one generation an
order (32). One `poolChanged` if any sweep reached the fee pot (1). `balanceChanged` for the
market's base and quote (2). 32 + 32 + 1 + 2 = 67, in the fixed order of list 10. List 13 (iii)
does not raise it: a swept closed generation now sends the one event an open one already sent.
Transfers: up to 4 an order (funds, proceeds, two sweeps), 128.

## Stage 2, run 1 (package A2, 2026-12-18): 2a, 2b, 2f and rules 20, 21

The contract is `mocks/trade/build2/` (`actions-2.md`, `vectors-2.md`, `live-2.md`), written and
never run before this. Every reading below is also a dated line `A2 2026-12-18:` at its rule in
the contract file, the old words left as they were.

**What is built.** Rule 20 (`setOpen`, every bit; `built` = MARGIN | BAND | QUEUE = 35), rule 21
(`setParams`, all 36 fields of `MarginParams`, every condition of `bad params`), C1, C2, the
reference reserves, 9b, M1, 9m without a borrow, 6m, rule 12's three moves, 22, 23, S2 and I10,
18, 18s (C5), 18b, 18c, 4n, 19. NOT built: C3, C4, C6, W, M2, M3, M4, K1 to K6, L1, L2, 6L, 7L,
14 to 17 and the 2g rules. No rule of this build can make a debt.

**Where it is.** New modules only: `params.rs` (the bits, `MarginParams`), `clock.rs` (the port of
the paper model's `dirfee.rs`, then C2 and the band), `stage2.rs` (state, actions, events, the
rules), `check2.rs` (invariants), `vector2.rs` and `scenarios2.rs` (the files and their scripts).
All of stage 2's state is `Model.s2`. Stage 1's `Event`, `Answer` and `TakeResult` did not change
(crates that match them still build): the new actions are `Action::Two(Action2)`, the new events
and the four new fields of a take's result ride in `Outcome.more`.

**The seams in stage 1's files** (each one call, nothing rewritten): `model.rs` `act` asks
`before2` first and `after2` last; `send` asks the S2 guard and `to2`; `legs` and `enter` ask
`band2` for each pool leg and tell `leg2`; `pay_legs` and `funds2` ask which pocket pays
(`pocket2`); `step` collects `more2`. `ledger.rs`: kind 21 (QUEUE), terms 0x25 and 0x21, bit 0x04
(anyone may deposit). `check.rs`: I1 and I5 call `check2` for I1' and I5'; `check_state` and
`check_step` end in `check2`'s. `vector.rs`: `setup`, `action`, `expect`, `write_as` and
`uncovered` each fall through to `vector2`. `fault.rs`: 37 faults appended (103 of 128 used).

**Where the files are.** `vectors/stage2/`, not `vectors/` itself: the stage 1 service's tests
(`service/build.rs`, one test per file of the folder) and the chain driver (`tests/src/driver.rs`,
which stops at an action it does not know) play every file of `vectors/`; those crates are not
this package's to change. `ex-vec` and `tests/common` read both folders.

**A stage 1 vector and a stage 2 vector.** A file without `config.open` is played with every part
closed and is written without what stage 2 adds: the 76 stage 1 files are byte for byte what
they were. A file with `config.open` (0 counts) gets events 8, 10, 12, 14, 16, 17 merged in the
fixed order, the longer take result, one block per `time`, and the new final queries.

**The text did not decide** (each amended at its rule): `exp2_int`'s `max` (u64); the reference
reserves are read per pool leg from the pool as it stands; "RR = (X, Y) while BAND is closed"
taken as "no price bound"; C1 and C2 run whatever is open, and event 8 is sent whenever the
clock's time advanced; `setOpen`'s `bits` is the whole new value, the order of its refusals, the
same value accepted again; 6L and `lending not open` are 2e's; `claimExit`/`cancelExit` with
QUEUE closed: `not open`; the burn of 18b and its last row; 18c's order of transfers and the
removal of the row; the per-generation `n` and `due` and the per-market `rows`; a claim in a
closed generation removes the row; event 12 once per generation touched, oldest first, and at
every clock step that ran the slice; I9's "names M" means "runs M1"; `stopped = 3`; `crosses`
does not look at the band; `credit` always sends event 10; the memo "Margin transfer"; a
Tokens refusal compared as a refusal; `config.built`; `qcarry` after a cut; `overflow` for units
that do not fit; `mode != 0` is margin mode; `config.params` are the defaults.

**Found by the streams and repaired:** `qcarry` kept across a `setParams` that shortens
`exit_day` (I12; `exit-queue-carry-after-params`, fault `CarryKeptAcrossParams`).

**Found and NOT decided:** a leaver who joins a generation netted down to a few shares is paid
in steps of `qacc` too coarse to pay him (`exit-queue-late-joiner`, hand test
`a_late_joiner_is_paid_in_steps_of_the_accumulator`). The model follows the text. C3 has no bit
gate in the text: when 2c runs it from `createMarket`, vectors of this run with gaps of
`rate_period` or more change.

**The port.** `clock.rs` is `dirfee.rs` function for function. `vectors/clock-functions.txt` was
written by `tools/paper_outputs.rs`, a program that includes the paper model's own source by path (20,000 rounds of its
test's stream under three digests, its whole powers, its windows; then our own inputs: 20,000
rounds past 2^62 and of `ema`, and the edges). `tests/clock.rs` recomputes all 732 lines. Eight
bends of the port were tried against it: seven turn it red; `m > 2^64` for `m >= 2^64` in
`log2_q32` cannot be told apart by any input (no 64-bit mantissa squares into
[2^127, 2^127 + 2^63)).

**Checked after every step** (`check2.rs`, from `check::check_invariants`): I1', I5', I7 (nothing
owed), I8 (`R >= SD`; the walk over positions is TRIVIAL here, it fails if anything is owed and
judges nothing else: no debt can exist), I9, I10 with S2 by transfers and by rows, I12 (EXITDUE
against the generations and their rows; the per-step rate bound), I13 for the new actions, I14
per pool leg, I15; and re-derived from the state before: C2's average, 18s's carry, rule 18's pro
rata (nobody's waiting shares rise but by their own request), rules 20 and 21 (who, what, the
parts never cleared), the terms of MARGIN and QUEUE rows.

**For 2c, 2d, 2e.** `Debt` already has `sd`, `ds`, `icarry`, `rate`, `stepped`, `notice_until`,
`owed`, `a`, `lin`, `earn_edge`, `lost`; `Position` has `ds` and `lend_orders`; `rate` and
`stepped` are set at `createMarket` (no event 7 yet). M2 goes into `count` (after M1), M3 into
`moves` and `take_margin` where the comment stands, the borrow into `take_margin` step 3 (now
`not built` behind BORROW), K1 and K2 into `legs` beside `band2`, C3/C4/C6 into `clock_step`
after C2. `Event2` lacks 7, 9, 11, 13, 15. `check2::walk` becomes the real I8; the lines of
`check_state` that say "nothing is owed in this build" go; C2's re-derivation must allow K4's
carried average. `vector2::LATER2` and `UNREACHABLE2` list what the coverage report does not
look for yet.

**Building in a worktree without `external/psio`.** `packages/user` does not load there (a member
needs it), so this run built the crate through a manifest of its own under the ignored
`target/` (same sources by path, same versions, the lock copied, `--offline --locked`). The
commands above are the ones to run where the workspace loads.

## Stage 2, run 2 (package A2, 2026-12-18)

Dated lines of this run in the contract read `A2 2026-12-18 (run 2)`.

**A count in history.** The message of run 1's first commit says "37 planted faults, each caught
by its family". The right figure: 37 faults were added, 35 are caught by vectors of their
families and 2 (`GuardS2Removed`, `LegIgnoresLent`) have no family and are held by tests of the
crate (`hand2.rs`, `fuzz2.rs`). History is left as it is.

### Rule 18 repaired

What run 1 reported as "found and NOT decided" (a joiner of a generation netted down to a few
shares was paid in steps of `qacc` too coarse to pay him) is repaired; the coordinator took the
decision (the owner's rule is the exit itself, the bookkeeping is ours). The rule's words, the
bound and the proof of the dust figure are in `actions-2.md` at rule 18, (a) to (h). In short:

- `qacc` counts 2^-160 of an atom per stake unit, in 256 bits (`stage2::QACC_BITS`, `wide::W`).
- A generation takes a request only while its stake units stay under 2^112
  (`stage2::QS_LIMIT`): what a division by `QS` leaves is then under 2^-48 of an atom to any row.
- What a slice's division leaves is carried per generation (`QGen::rem`), with the part of an
  atom each row's floor leaves when its earnings are written down. The identity
  `due * 2^160 = sum over rows (stake * (qacc - acc0) + (owed - taken) * 2^160) + qrem` holds
  after every action (`check2::check_state`), so what a generation leaves to the fee pot when
  its last row goes is `qrem / 2^160`, whole.
- Generations with shares waiting are LIVE; the newest takes joiners while the request fits;
  else the next generation opens, or `exit queue busy` when `exit_generations_max` (new field of
  `MarginParams`, the 37th, default 8, 1 to 32) are live. A slice is split over the live
  generations pro rata to their waiting shares, what cannot be split one share each to the
  oldest first, and every part is paid at the pool's figures before the slice.
- A row that asks again from a generation that does not take the request leaves it with the
  shares of it that still wait and its `owed`.

**The dust bound** (per token, per leaver, per generation): short of the pro-rata part by under
one atom for each time the leaver's own earnings are written down (once when its row leaves the
generation, once per further request of its own while it stays), and by under 2^-48 of an atom
once and for each join by another row. Under 2 atoms for a leaver who asks once. A generation
leaves a pot at most one atom for each row written down in it since its last slice.

**`exit_generations_max` = 8**: by the widths at most 6 generations can hold waiting shares at
once (rule 18 (g): a closing needs a 2^14-fold drain since the generation opened, the older ones
drain at least as fast together, and no generation has more than 2^64 shares). The default is
above that, so `exit queue busy` cannot be reached at the default; it is reached when the
operator lowers the figure. The argument is on paper: the streams never held more than 2 at
once, the vector `exit-queue-three-generations` holds 3. Cost of a slice over 8: not measured
(the model has no rows to count; package B2).

**Checked** (`check2.rs`). State: the identity above; `QS` = the sum of the rows' stakes, under
2^112; `open` = `QR > 0`; EXITDUE = the sum of `due`. Step (`queue_step`), worked again from the
state before and the slices the action reports (`Outcome.more.slices`): the split; `pay` from
the pool's figures before the slice; `qacc` moved by exactly the slices; `qrem` by the slices
and by under one atom of the sender's own row; a generation goes only with the sender's last
row, in a leaver's action; the fee pots move by exactly the slices' parts and the whole atoms a
generation left; at most `exit_generations_max` live after a generation opens; nobody else's
waiting shares fall without a slice of their generation.

**The streams** (`tests/fuzz2.rs`). Flavour 4 does the set-up at random: by what the queue holds
it sends the next of a big request, an entry of what waits less a share or three, a joiner, with
the operator moving `exit_generations_max` (1 to 32, and bad values) and `exit_rate_ppm`. Every
flavour keeps a SHADOW of each EXIT row from the outcomes alone (slices and transfers) and holds
the three promises on it after every step (`Shadow::promises`); with the model's own check
switched off the shadow still sees the reported fault (`the_shadow_alone_sees_a_leaver_paid_short`).

**The text did not decide** (amended at rule 18, 18s, 18b, 18c, 4n, 21, I5', I12, sections 5 and
6, `service-2.schema`, `live-2.md` 7 and G18): everything above; the move of a row between
generations; that a lower `exit_generations_max` than there are live generations is accepted;
`market.queue`'s shape (`live { ... }`); the widths of `acc` in events 12 and 14; `overflow`
kept as a guard no input reaches (the vector `exit-queue-overflow` is gone).

**Faults added** (9; 112 of 128 bits used): `ExitAccNarrow`, `ExitRemainderDropped`,
`ExitCapIgnored`, `ExitBusyIgnored`, `SliceOldestOnly`, `SliceLeftoverNewest`,
`SliceLeftoverToOne`, `ExitMoveDoubles` (family `exit-queue`), `ExitDustToReserve`
(`exit-claim`). `SliceLeftoverToOne` is not found by a stream (it needs three live generations).
`CancelKeepsStake` had stopped failing its family (a cancel by a generation's only row removes
the generation with it): `exit-claim-cancel` gained a cancel beside a row that stays.


### C3's gate: the rate does not step before borrowing is open

The coordinator's ruling on run 1's open point (C1, "NOT DECIDED, for 2c"). As landed
(`actions-2.md` C1, C3, rules 3, 20, 21; `service-2.schema` `Config.borrowSince`; `live-2.md`):

- C3 runs only while the bit BORROW is open. `Config.borrow_since` is the time of the `setOpen`
  that last turned BORROW on. In C1, first, while BORROW is open, for each token with
  `stepped < borrow_since`: `rate = rate_initial_ppm`, `stepped = borrow_since`; then C4, then C3.
  That is "the rate is `rate_initial_ppm` and `stepped` the opening's time when BORROW opens" for
  every market, without `setOpen` touching any market (I13): each learns it at its next clock
  step, which sends event 7. Until then a read answers the stored figures.
- Event 17 carries `borrowSince` (a picture needs it for "next step"); the six run 1 vectors
  with a `setOpen` step changed by that one field. No rate moves in any 2a, 2b or 2f vector.
- No event 7 at `createMarket`: a picture starts a new market's debt from its event 16
  (`rateInitialPpm`) and event 8 (`time`). `tests/common/picture2.rs` does exactly that.
- The text did not decide, and what the model does: a step's time is the end of its period;
  `SD` and `R[t]` are the same for all the steps one clock step catches up; "at the debt limit"
  needs `SD > 0`; `util_target_ppm >= 1` is now a condition of rule 21 (C3 divides by it); a step
  of 5% from under 20 ppm is 0.
- C4 is in the clock step too (it charges nothing while nothing is owed; its vectors come with
  borrowing). `src/debt.rs` holds C3 and C4 as pure functions.
- Vectors `rate-gate`, `rate-idle`, `rate-catch-up`, `modelOnly` with `config.built` 47 until
  BORROW and COVER are in `built`. Faults `RateBeforeBorrow`, `RateOneStepPerBlock` (family
  `rate`), both seen red; `tests/hand2.rs` `the_rate_starts_when_borrowing_opens` types the
  figures (47,500 is section 7's first C3 pin, from the model).
- `Faults` is 256 bits wide (the enum passed 128 names).
