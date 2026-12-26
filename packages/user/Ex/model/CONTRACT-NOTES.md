# `ex-model`: what the contract did not decide, and what the model does

2026-12-18. Package A. The contract is `mocks/trade/build/` (`actions.md` with its change lists
(2), (3) and (8), `live.md`, `STAGES.md`, `service.schema`, `tokens-contract.md`, `vectors/README.md`). Each entry
below is a place where the text was silent or two readings were possible; the model takes the
reading written here, the vectors hold it, and a build that reads otherwise differs at the vector
named. Nothing here overrides the contract: if the contract is amended, the model and the vectors
follow and the entry goes.

## H2 2026-12-18: what below is no longer so (the old words are left where they stand)

- **No `report`, no E8, no event 5.** Rule 13 (`report`), step E8 and `balanceChanged` are
  removed from the model, the service and the vectors: a person's balance is the token
  service's to say, read through the wallet's plugin. So in entries 6, 24, 25, 26 and in "The
  event bound of `cancelAll`" every `balanceChanged`, E8 and `report` is gone: within an action
  the model writes events 0, 1, 2, 4, 3, 6; `open` writes none; an action sends up to three
  events fewer than the bounds say and `cancelAll` at most 65 (the bounds are left as upper
  bounds, also in `tests/common/picture.rs`). The vector `events-report-config` of entry 28 is
  `events-open-config`. "`report` is a step like any action of `ex`" in the vector format no
  longer applies: there is no such step.
- **`t` in `data`** (actions.md list (17)(i), added to entry 2): every transfer of an action
  that trades carries `t`, the `seq` of its `traded`, numbered as entry 27 says; a transfer of
  an action that does not trade has no `t`. The seq is taken before the action's first
  transfer. Readings: a crossing `placeLimit` names the trade also in the placing of what
  rests; an `enterPool` that converted names it in all its transfers. Planted fault
  `TradeNotNamed` (family `history`); vector `history-two-takes-one-second` (a market with no
  fee: a take wholly from a level, then in the same second an equal take wholly from the pool;
  the two differ in nothing but `t`).
- What event 5 held about balances is held by each vector's `final.rows` and by `sound()`
  after every step of the stream.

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
19. **A pool of one base atom sells nothing.** N6 is one atom a reserve since 2026-12-19 (the
    section at the end of this file); with `X = 1` every buy is `nothing done` and the pool can
    only grow by a sell or an entry (`take-pool-minimum` holds both edges; `adv-first-inflation`
    starts from one base atom).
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
    (21 Dec: and the forced covers made, each with a number of its own before the trade of
    its action: "A FORCED COVER IS A ROW OF THE TAPE" at the end of these notes.)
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
  `tests/live.rs::what_tokens_would_not_create`. N5 for precisions over 8 is dead text (N6 names no precision since 2026-12-19).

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
  (`the_printed_price_by_hand`: 1/(2^64-1) is (2^31, -95); (2^64-1)/1 is (2^32-1, 32); both are
  pools there may be, N6 being one atom a reserve).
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

## Rule 4b: the read `inProportion` (2026-12-19; numbered and worded in this tree)

`actions.md` has no such rule. Another service enters a pool with both tokens "at the market's
own ratio" in one transaction and must know the second amount before it pays in; rule 4 takes
any proportion and SELLS an excess. The number 4b is this tree's (14 to 23 are stage 2's; 7b is
the precedent), and so is the one new text, `not this market's token`, which is the text stage
2's margin actions already refuse a token with.

**`inProportion(market, token, amount) -> u64`**, by anybody, holding nothing:

1. `no market`.
2. `token` is neither the market's base nor its quote: `not this market's token`.
3. `amount = 0`: `zero amount`.
4. `G` and `O`: what the pool's ROWS hold of `token` and of the other token, reserve plus fee
   pot (`Market::totals`, the one measure rule 4's conversion uses). The answer is
   `ceil(amount * O / G)`, in 512 bits; `overflow` when it does not fit a u64.

Nothing is written, sent or said (`check_step`: the state after it is the state before it).

**What the answer is.** The least `other` with `amount * O <= other * G`: rule 4's first test
read from the other side, "the GIVEN token is not in excess". The two are in proportion
exactly, or the other token is over by less than one of its atoms.

**No leg, whatever the book holds.** Rule 4 converts whole atoms of the token in excess and
never past the proportion (`more` in `Run::enter`). With `E = other * G - amount * O < G`, a
leg that gives up `s >= 1` atoms of the other token needs `E >= s * G` and more: none fits. So
`enterPool(amount, answer)` (in the market's order) has `sold`, `bought`, `fee` and `levels`
0, sends no `traded`, and its three transfers name no trade.

**"The least amount that makes no leg" is NOT the rule, and would be no rule.** With one atom
less the given token is in excess by at most what one atom of the other is worth; a leg must
take in at least one whole atom of the other (a leg that is paid nothing is not made: the
pool's `dy > 0`, a level's H2), which needs more than that excess. So one atom less makes no leg either, and
"no leg" holds over a range of amounts whose lower end follows no formula. "Not in excess" is
the statement rule 4 itself tests, and it has one answer.

**What rule 4 does with the answer besides.** When `token` is the QUOTE and the answer is not
exact, BASE is over by under an atom: rule 4 then looks at the bids, and a best bid that cannot
buy an atom is closed and passed over (TS G1; one `levelChanged` each, `open = false`; they
count toward `max_levels` and not in `levels`). From the base side the asks are looked at and
nothing is touched. `proportion-at-a-level` holds both; `which_side_rule_4_finds_in_excess`
(`tests/hand.rs`) uses such a bid to SEE on the real entry which side rule 4 found in excess,
with the answer and with one atom less.

**What comes back** (`returned`), with `T` shares before the entry and unless the shares reach
the u64's end: of the given token less than `G / T + max(2, 2 * G / O)`, of the other less than
`O / T + max(2, 1 + 2 * O / G)`. Under one share's price in that token, plus two atoms or what
two atoms of the other token are worth in it. Each of the pool's four figures grows to exactly
`ceil(old * (T + shares) / T)`: the price moves by that rounding and no more. An amount that
does not pay for one share is rule 4's `too few shares` (`proportion-far-apart`: one atom of
each while a pot holds something).

**Held by:** `tests/proportion.rs` (the property against the model's own `enterPool` over
states written down, with levels better than the pool on either side, and states reached by
actions; the eight planted faults of family `proportion`, each found), `tests/hand.rs` (typed
figures), the four `proportion-` vectors.

## Rule 4c: the entry `enterInProportion` (2026-12-19; numbered and worded in this tree)

`actions.md` has no such rule. Another service must put a whole amount of one token into a pool
with exactly enough of the other beside it, selling nothing either way, in one transaction. Read
(rule 4b) and then enter (rule 4) is exact while nothing runs between the two; an action that
does work of its own before it enters can move the proportion after the read. So ONE action
takes the proportion itself, after everything it does first. The number, and the two texts `too
much` and `fault: leg`, are this tree's.

**`enterInProportion(market, token, amount, atMost) -> EnterResult`**, by anybody who holds the
funds, paid from SPOT(sender) as rule 4 is:

1. `no market`.
2. `token` is neither the market's base nor its quote: `not this market's token`.
3. `amount = 0`: `zero amount`.
4. `other = ceil(amount * O / G)`: EXACTLY rule 4b's figure, by rule 4b's own function
   (`Model::proportion`, one function for the read and for this), on the pool's rows as they
   stand when the action takes it. `overflow` when it does not fit a u64.
5. `other > atMost`: `too much`. `atMost = other` is accepted. No fund has been looked at yet:
   an account that holds nothing is told `too much`, not `insufficient funds`.
6. Rule 4's entry of exactly `amount` of `token` and `other` of the other token, each on its own
   side in the market's order, with `atLeast` 0: rule 4's own code (`Run::enter`), so its
   refusals (`insufficient funds` where SPOT(sender) holds less than either of the two amounts;
   `too few shares` where they do not pay for one share; Tokens' own where a row is frozen), its
   shares, its transfers and its events.
7. If that entry made a leg (anything sold or bought, a fee, a level traded with, a `traded`):
   `fault: leg`, and the whole action is refused. It never sells silently.

**What the answer is.** `shares`: what was minted. `paidIn`: the two amounts that left
SPOT(sender) for the pool, of the given token at most `amount`, of the other at most `other`
(so at most `atMost`). `sold` and `bought` are `{0, 0}`, `fee` and `levels` are 0, and `returned`
is `{0, 0}`. Rule 4 calls "returned" what the sender offered and the shares did not cost; here
the sender offers no second amount (he states a bound) and the action takes nothing it does not
pay in, so nothing is returned: what a caller needs is `paidIn`.

**`paidIn` is NOT `(amount, other)` in general.** Shares are whole, and rule 4 mints the most
shares the two amounts pay for, each of the pool's four figures paid rounded up. What the shares
do not cost stays in the sender's row: of the given token under `G / T + max(2, 2 * G / O)`
atoms, of the other under `O / T + max(2, 1 + 2 * O / G)` (rule 4b's "What comes back", the same
entry). So "the whole of `amount`" goes in only where the shares happen to cost it: 1,000,000
base in `proportion-enter-both-tokens` (all of it, with 99,874,783 of the 99,874,938 quote);
250,000,000 quote there (249,999,961: 39 atoms stay); 123,456,789,012 base in
`proportion-enter-far-apart` (123,456,750,285: 38,727 atoms stay). A caller that must account
for every atom reads `paidIn`.

**What stays in the sender's row:** everything but `paidIn`. What he held above `other`, the
room between `other` and `atMost`, and the atoms of the two amounts that whole shares do not
cost never leave it (rule 4: only the net of each token is sent). What he must HOLD is the two
amounts, `amount` and `other` (rule 4's one read of SPOT(sender) a token), never `atMost`: a
bound of 2^64 - 1 is "no bound" and nobody holds it (`proportion-enter-refusals`, frank).

**Why no leg.** Rule 4b's proof ("No leg, whatever the book holds"): with `other` the given
token is not in excess and the other is over by less than one of its atoms, and rule 4 converts
whole atoms and never past the proportion. Step 7 is the rule's own promise all the same, so
that no later change of rule 4's conversion can turn this action into a sale. No action reaches
it: the tests reach it with a planted fault that enters with `atMost` instead of `other`.

**What rule 4 does besides, and what is sent and said.** As rule 4b's section says of
`enterPool` with the answer: when `token` is the QUOTE and the figure is not exact, base is over
by under an atom, rule 4 looks at the bids, and a best bid that cannot buy an atom is closed and
passed over (TS G1; one `levelChanged` each, `open = false`). That is no leg and `levels` stays
0 (`proportion-enter-at-a-level`). Otherwise the action says `poolChanged` and nothing else, and
sends rule 4's three transfers with no trade named: SPOT -> POOL of each token, ISSUER -> SPOT
of the shares (`data`: `w: enter`, `b` and `q` = `paidIn`, `f` 0, no `t`). No new event, no new
table, and no declared action, event or field changes.

**Stage 2 adds (NOT BUILT):** the action's own clock step and its covers run first, and step 4
takes the figure on the rows they leave.

**`check_step`** holds an accepted `enterInProportion` to rule 4 itself: the other token's
amount worked out there from the token service's rows by its own arithmetic is not over
`atMost`; nothing of the action is a trade (the result, the tape, the transfers' `t`, the
block's count of trades, the market's last price); and the state, the transfers and the events
are exactly those of `enterPool(amount, other)` in the market's order as the rules with NO
fault planted make it, the result being that entry's `shares` and `paidIn` and nothing
returned.

**Held by:** `tests/proportion.rs` (over the states and the amounts of rule 4b's property: one
atom under the figure is `too much` for anybody; the figure, one atom over it, all the entrant
holds and no bound at all give the model's own `enterPool` of the two amounts or its refusal;
no leg; the sender's rows fall by `paidIn` and nothing else; the seven planted faults of family
`proportion-enter`, each found; `a_leg_is_refused_never_sold` for step 7 and
`EnterProportionLegNotRefused`), `tests/hand.rs` (typed figures; the step check line by line),
the five `proportion-enter-` vectors. In a vector the action is `enterInProportion` with
`market`, `token`, `amount`, `atMost`; its result is rule 4's.

## Rule 8's last line: a paid order stands at its level's figure (2026-12-19)

The rule, the play that found the fault, the two shapes not taken and the costs are written once,
in `service/CONTRACT-NOTES.md` under the same heading. What is the model's own:

- `Order` has no `taken`; `order_figures` answers `floor(s * (acc - acc0) / 2^64)` and nothing is
  subtracted; `settle` (rules 7 and 8) rewrites `acc0` to the level's `acc` for an order that is
  paid or that leaves (`paid_up`).
- THE VECTOR FORMAT: `orderChanged` has eleven fields (`account, order, market, side, m, x,
  generation, s, acc0, kind, open`), and the `me.orders` query of `final` asks and answers no
  `taken`. Every vector with an order event is rewritten (52 files and `found/found-tape-1`); in
  three of them amounts moved by an atom a payment (listed in the service's notes).
- TWO VECTORS: `claim-past-u64-ask` (the play) and `claim-past-u64-bid` (its mirror for a bid, whose
  proceeds are base). Both hold three `tokens.transfer` steps: a spot row to its owner's wallet,
  that wallet to another person's, and that one to its owner's spot row. In the bid's play mallory
  comes with 2^40 of the base, which the play does not need: the real Tokens refuses a transfer
  to an account that has not accepted the token (`the account has not accepted this token`), and
  the driver has an account accept the tokens it is funded with. The model's ledger does not
  know that refusal.
- THE PLANTED FAULT: `ClaimKeepsAcc0` (family `claim`): the order stays where it stood. Held by
  `tests/hand.rs` (three typed tests), by the faults table (30 vectors fail, 6 of its family) and
  by the random stream (`tests/fuzz.rs`: I3). `adv-claim-races`' bound on the dust is now an atom
  a payment (11), where it was an atom an order (3).

## N6: the least pool is one atom of each token (2026-12-19; the owner's ruling, first hand)

"There is no need for a minimum reserve because the math should always balance out". Before:
`MINX = max(2^11, 10^bp)` base atoms and `MINY = 2^11` quote atoms, the first a builder default
for a policy nobody had set, the second an arithmetic floor. Now `math::MIN_RESERVE = 1` and
nothing else:

- **A buy** takes at most `X - 1` from the pool: its last atom has no price (`buy_cost` divides by
  `X - dx`). `buy_pool_leg` and `bid_crosses_pool` no longer take the base's precision.
- **A sell** has NO bound of N6. It is paid `floor(Y * dx / (X + dx))`, under `Y` whatever `dx`
  is: one quote atom at least stays by the formula. The test `y - dy >= MINY` of `sell_pool_leg`
  and `ask_crosses_pool` could no longer fail and is gone.
- **Leaving** is refused (`pool too small`) where it would take a reserve's last atom. That is
  leaving with EVERY share there is and nothing else: with fewer, `X - floor(X * sh / T) >= 1`.
  So the last share of a pool never leaves (`exit-with-pot`: all but one leave, and 2 base atoms
  and 100 quote atoms stay under the one share).
- **Creating** is refused (`pool too small`) for an amount of 0 and for nothing else. The first
  shares are still the base amount: a pool of ONE base atom is one share that is the whole pool.
- **I6**: `X >= 1`, `Y >= 1` (`check.rs`: "a reserve is empty").

What the evidence was (the stream of `tests/fuzz.rs` over pools of a few atoms, 12,000 actions,
every invariant after each; the stress driver's strategies on pools of 1 to 1,000 atoms):

- `X * Y` never falls in a take at any size: a buy pays `ceil`, a sell is paid `floor`.
- A pool always has a price that can be told (`Px`, down to 2^-64 and up to 2^64). It need not
  be ON THE GRID: with under 512 quote atoms against over 2^55 times as many of the base it
  stands under the lowest grid price (the old 2^11 kept it inside). No rule turns the pool's
  price into a grid price: crossing, the legs and the walk only compare. 248 of the 12,000 steps
  left a pool there, and nothing broke. Two helpers of the stress driver did assume it.
- The first entrant chooses no price a later entrant pays. Rule 4 mints whole shares and takes
  what THOSE cost, rounded up, and no more: leaving at once gives back what was paid in less at
  most 2 atoms a token, however coarse the shares are (measured: 2). `adv-first-inflation` is
  that play from one base atom: one share swollen to 100,001 base atoms and 30,000 of the pot;
  the second entrant is minted 36 whole shares and gets back every atom paid in for them.
  So stage 1 needs no locked first shares (the tested model's 1,000): there an entrant pays
  his whole amounts and is minted rounded-down shares; here he pays for the shares minted.
- What stays in a pool for good is ONE share's worth (it was `MINX` and `MINY` and their
  counterparts): the creator of a pool of one base atom cannot take that share out.

What follows from it and is not a break:

- **A buy with no worst price of all a pool sells** costs `Y * (X - 1)`. Where that does not fit
  a u64 the take is `overflow`; where the sender cannot pay it, `insufficient funds`; nothing is
  taken either way. Before, a whole unit stayed and a buy of one unit could not meet this. (The
  stress driver's "small honest take" is therefore one unit or half the pool, whichever is less.)
- **A pool of a few atoms moves by much for one atom**, so an order can rest far from where the
  pool stands and a print can stand far from it: FINDINGS F3, which was "a pool at its base
  floor" and is now "a pool of one base atom, or a few".

Planted faults: `MinPoolIgnored` is now "a buy may take the pool's last atom of the base"
(caught by `take-pool-minimum`, and by the stream over the least pools as `share value` or
`I6`); `ExitMinIgnored` "leaving may empty the pool" (`exit-with-pot`; the stream: `I6`). The
usual stream does not reach either (nobody there holds every share); the stream over the least
pools does, and also values every entry (`rule 4`: fault `PotLeftOut`).

Planted in the sources themselves, each run alone and put back, each red (the service's are in
`service/CONTRACT-NOTES.md`):

- `check.rs` without the test of I6: `hand::the_invariants_report_a_bent_state`, and
  `fuzz::the_stream_finds_each_planted_fault` (with `ExitMinIgnored` the emptied pool is no
  longer reported and the next action divides by zero);
- `createMarket` with the old floors: `vectors::every_vector_passes` (`adv-first-inflation`
  step 0 is refused) and `files_are_what_the_model_writes`;
- `bid_crosses_pool` without its guard for a pool of one base atom: `math::the_least_pool` and
  the vectors (a division by zero at `place-least-pool`);
- the old floor on a buy's pool leg: `math::the_least_pool` ("a buy of all of 2 : 1": 0 where 1
  is right), the vectors (`adv-first-inflation` step 43: 34 shares where 36 are stated) and the
  stream (`MinPoolIgnored` is no longer reached in 6,000 actions);
- the page's dummy with the old floor, and with no test at all: `hooks-dummy.test.ts` (a market
  of one atom of each is refused; a market with none of the base is made);
- the terminal's words for `pool too small` other than the page's:
  `screen::the_words_are_the_pages`.

`place-least-pool` (new) pins what a bid meets at the least pools: at a pool of 1 : 1 a
post-only bid at 4 rests (the pool sells nothing); at 2 : 1 with a fee of 0.2% a post-only bid
at 2 is refused `would cross`, one at 1023/512 rests, and a plain limit at 2 takes the one atom
the pool sells for 1 and a fee of 1 and rests the other 99.

The stress driver's long run on this model (15,000,935 actions, 15 strategies): no invariant
broke and no guard fired; `tape` alone breaks its own bound, F3 as said above (`stress/FINDINGS.md`
has the figures of the run).

## Point 6: the spot arithmetic follows the tested model, to the atom (2026-12-20)

The coordinator's decision (a detail, changeable): the tested model (the reference of the
exchange's arithmetic; its judge's notes call it T) is followed to the atom, so that a stage 2
model can be judged by it on the same streams. Four places, and two additions. THIS SECTION IS
1, 2 AND 4 (one commit: each alone leaves the pinned figures of the others wrong); 3 and the two
additions say their own below as they land.

**1. The fee is INSIDE what is handed over.** `math::fee(a, ppm) = ceil(a * ppm / (10^6 - ppm))`
of the `a` atoms that reach the pool or the makers, for every part of a take and of an entry's
conversion on its own (it was `ceil(a * ppm / 10^6)`, the part of the net amount, on top). What
the taker hands over for the part is `a + fee`, and the fee is `ppm` of THAT. `bad fee` holds
`fee_ppm` to 100,000, so the divisor is 900,000 at least. Nothing else of the fee changed: it is
still in the token handed over, still beside the reserves (the pot), still named in the answer.

**2. The pool is priced from a product it KEEPS.** `Market.k`: `X * Y` when the market is made
and after each entry and each exit; a trade does not change it.

- a buy of `dx` costs `ceil(k / (X - dx)) - Y`; a sell of `dx` is paid `Y - min(ceil(k / (X + dx)), Y)`.
  (They were `ceil(Y * dx / (X - dx))` and `floor(Y * dx / (X + dx))`, from the reserves as they
  stood, so every leg's rounding stayed in the pool and the next leg was priced from the larger
  product. Now the atom one leg rounds is given back by the next: a walk of legs there and back
  ends where it started, to the atom, as the tested model's does.)
- `X * Y >= k` always, and after any leg `Y = ceil(k / X)` unless the pool held more.
- THE ONE-ATOM FLOOR OF A BUY IS THIS MODEL'S, not the tested model's: `buy_cost` is at least 1
  for `dx >= 1`. Where a pool holds more than `k` asks (a sell that was paid nothing leaves it
  so: 1,000 : 1 after one atom sold stands at 1,001 : 1), the formula alone prices a small buy at
  0. The tested model never meets this (its trade names what is HANDED IN, 10,000 atoms at
  least); ours names the base bought. Found by `tests/proportion.rs` before the floor was there:
  an entry's conversion bought 35,926,985 base atoms for nothing (`fault: leg`). The vector
  `take-pool-product` plays it: 1,000 : 1, buys of 1, 499 and 250 cost one atom each, and the
  pool is back at 1,000 : 1 after the two sells.
- A sell that would be paid nothing is still not made (H2): unchanged.

**4. The hand-over to an order is on the kept product** (the tested model's `v_lim`).
`base_limit(k, p) = isqrt(floor(k / p)) + 1` is the base reserve at and under which the pool is
dearer than an ask at `p`; `quote_limit(k, p) = isqrt(floor(k * p)) + 1` the quote reserve at and
under which it is dearer than a bid at `p`. A buy's pool leg before an ask takes at most
`X - base_limit` (`buy_room`); a sell's before a bid hands in at most `ceil(k / quote_limit) - X`,
and nothing unless `Y > quote_limit` (`sell_room`). (It was the largest leg after which the
pool's price, by its reserves, had not passed the level's.) `bid_crosses_pool` and
`ask_crosses_pool` are the same test with room for one atom, so an order rests exactly where a
take would not touch the pool before it.

WITH NO ORDER AHEAD the tested model's limit is 1: the pool's last atom. For a buy that is N6 as
it stood (the last base atom is not for sale). FOR A SELL IT IS NEW HERE: the pool leg hands in
base up to a base reserve of `k`, where the pool is down to its last quote atom, and no further
(`sell_last_room`). Base past that point would be paid nothing more, and before this the pool
took all of it: a sell of 1,000,000,000,000 into 1,000,001 : 80 was paid 79 for the whole
amount; now the pool takes the 78,999,999 it pays for and the rest of the order comes back
(`take-pool-minimum`). The tested model refuses such a take whole (`no liquidity`: it fills in
part in one case only); ours fills what there is, as at a worst price. Why it had to follow: with
a kept product the base handed in for nothing did not stay with the pool's holders, it went to
whoever bought next (the play of `adv-first-inflation` as first written: 20,000 sold for 4,095
and 10,000 bought back for ONE atom).

THE TAKER'S OWN WORST PRICE (rule 9, a `Ratio`) is not the tested model's (it has none: its
trade is routed whole and judged by what came out). It stays as it was: after the leg the pool,
BY ITS RESERVES AS THEY THEN STAND, is within the worst price; with an order ahead both hold.

**The invariants** (`check.rs`): share value is `k` per share squared and never falls; I6 is
now "the kept product moved in a trade" (`k` changes only where the shares do) and "X*Y is
under the kept product"; no reserve is empty (N6).

**The vectors.** The finals' pool query asks `product` too
(`pool { base quote feeBase feeQuote shares product }`), so every file was written again; the
figures that moved are fees (every take and conversion), the pool legs after a first leg, and
the legs before an order. Re-scripted: `claim-past-u64-bid` (the pool leg now ends at 10^12 base
atoms, where the pool is down to its last quote atom; it went on to 2^55, handing the pool base
for nothing); `adv-first-inflation` (the first entrant can no longer swell her share by handing
the pool base: of each sell the pool takes the 4,095 it pays for, so the share grows by the fee
she pays into her own pot and by nothing else, to 9,101 base and 13,196 quote; the second
entrant is minted 22 whole shares and still gets back what he paid in, less at most 2 atoms a
token); `adv-fee-enter-exit` (the take's amount); `take-pool-minimum` (its sells, as said
above). New: `take-pool-product`, and `take-worst-before-ask`: a buy up to the price of the ask
ahead, in a market whose base is the cheap token (100,000,000,000 base to 1,000,000,000 quote),
where the worst price by the reserves ends the pool leg 9 base atoms before the hand-over on the
kept product would (124,887,716, not 124,887,725). No vector held that for a buy before (with
the worst price left out before an ask every other vector still passed); for a sell
`claim-bid-pinned` holds it.

**What the section on N6 above says and is no longer so:** "a sell has NO bound of N6" (it ends
at the pool's last quote atom, as said); "`X * Y` never falls in a take" (it never falls UNDER
THE KEPT PRODUCT; over it, it moves by what the legs round); "a pool need not be on the grid ...
248 of the 12,000 steps left a pool there" (those were pools handed base for nothing: the base
reserve is now never over the kept product, so a pool's price is never under `1 / k`, and in
that stream no pool leaves the grid: `tests/fuzz.rs` holds it to 0); the figures of
`adv-first-inflation` (36 shares, 100,001 base atoms).

**The tested model's own answers** (`vectors/tested/*.tvec.json`, nine files of the form
"tested 1", copied byte for byte from the stage 2 model's tree and never edited here) are run
by `src/tested.rs` (`tests/tested.rs`): each step is applied, after a take every open order is
claimed (the tested model pays a maker when he is filled), and every figure of the step's
`tested` is compared: each account's balances and shares, the pool with its product, the orders
still resting, and the step's own answer with what went through the pool and through the
orders. A file with `extended` keys (stage 2) or of another form is REFUSED, not run in part.
With 1, 2 and 4: `tested-first-buy`, `tested-first-sell`, `tested-pool-legs` and
`tested-entry-first` agree in every figure. The other five differed in ONE place each, pinned in
`tests/tested.rs` (`NOT_YET`) so that a second difference fails: four at a maker who was one atom
short after his claim (3: built since, below, and those four agree now), one at a bid taken
whole (the first addition: still pinned).

**Planted faults** (`fault.rs`), each caught by its family's vectors and by the tested files:
`FeeOnTop` (`tested-first-buy`: the fee), `LegFromReserves` (`tested-pool-legs`),
`ProductNotSetAtEntry` (`tested-entry-first`: the product), `ProductNotSetAtExit` (the vectors;
no tested file leaves a pool), `HandOverOff` (one atom, either side: `tested-hand-over`,
`tested-orders-as-found`), `FreeLeg` (`take-pool-product`), `SellPastLastAtom`
(`take-pool-minimum`; and the stream over the least pools, which with it planted leaves pools
under the grid again and breaks no invariant: `tests/fuzz.rs` counts them).

**Figures of the tests.** `tests/math.rs` pins the tested model's own figures (the first buy
150,150,151 with its fee 150,301; the first sell 149,850,149; the hand-over to an ask at 150.25:
832,293 base for 124,947,944, and to a bid at 149.75: 834,377 base for 125,052,209) and small
cases by hand. `tests/hand.rs` and `tests/adversarial.rs` hold the figures the model now gives,
moved after the tested files agreed; the three-level take there was worked again independently.
The stream's coverage floor in `tests/fuzz.rs` is 35,000 derived checks (38,915 now; it was
40,000: the stream takes another path).

### 3. An order alone in its generation is paid ALL the generation is due (2026-12-20)

The tested model pays a maker when he is filled, and a maker alone at his price gets all the
taker paid for the fill. Ours pays at the claim, by shares, rounded down, so a maker alone was
one atom short wherever a fill's payment had been rounded up (the taker pays `ceil`, the figure
by shares gives the atom away again), and that atom went to the pool's pot with the
generation's last order (E5). Now:

- **The rule** (`settle`, rules 7 and 8). The figure by shares is worked out and tested as
  before (`overflow`; `fault: due` when it is more than the generation's `due`). Then: an order
  that is ALONE in its generation (`n == 1`) is paid ALL of `due`, by every claim and by its
  cancel; an order that shares its generation is paid the figure by shares.
- **Every claim, not only the one that removes the order.** The tested files need it: in
  `tested-orders-as-found` and `tested-orders-in-part` the maker is filled in part, rests on, and
  has the whole payment.
- **Several orders in a generation** are paid as before while they share it. The one that is
  left alone in the end is paid what is left of `due`: its own share and what the earlier
  payments out of that generation rounded away (each payment rounds down once, so under an atom a
  payment: `adv-claim-races` 38,410 where the shares give 38,404, after ten payments;
  `paid-dust` 1,403 for 1,402; `claim-partial` 821 for 819). Before, those atoms went to the pot.
  The coordinator's ruling (2026-12-20): so it stays; the makers of a generation together get all
  the takers paid, and nothing of it goes to the pot. IT IS A DIFFERENCE FROM THE TESTED MODEL
  where a level has several makers: its `fill_level` pays each maker `floor(in * shares / level
  shares)` at the fill and adds what is left over to `fill_dust`, a named account of the contract
  that nobody is paid from ("what a fill's proceeds leave over when shared among makers"). In
  `paid-dust`' case (13 and 14 atoms, one fill paid 2,704) the tested model pays 1,301 and 1,402
  and keeps 1; ours pays 1,301 and 1,403. None of the nine tested files has two makers at a
  price, so no file shows it.
- **`Model::order_pays`** answers what a claim or a cancel of an order pays now (the rule above,
  nothing where the action would be refused): what a test compares a payout's line to.
- **E5 sweeps `R` alone.** Nothing of `due` is left when the last order has gone, so the
  transfer PAID -> POOL (`data.w = "dust"`) no longer exists and `unclaimed` falls only by claims
  and cancels. A generation emptied with `due` not 0 is a fault: the action is refused
  `fault: due` (no action reaches it). An OPEN generation's last order takes all of its `R` too,
  so its sweep is the removal of its row and its one event; a CLOSED generation can still leave
  atoms of `R` (LEVEL -> POOL, as before). A cancel that empties a generation makes at most three
  transfers now (it was four), a `cancelAll` at most 96.
- **What an order is SHOWN to have earned** (`order_figures`: the `me.orders` query, a picture)
  is still the figure by shares. The events carry `acc`, not `due`, so a picture cannot know the
  rest; the figure shown is never more than what is paid, and it is under it by the rounding only
  (`tests/live.rs`: dave derives 400,495,995 and is paid 400,495,996). NO LONGER SO: "Shown =
  paid" below (the events carry `due` and `n`; dave derives 400,495,996).
- **The planted fault** is `LastClaimLeavesDue` (family `paid`): the order alone is paid by its
  shares. Held by the vectors of its family, by the stream (`tests/fuzz.rs`: `fault: due`, the
  last claim of a closed generation is refused), by the four tested files
  (`tests/tested.rs`) and by the stress driver's `dust` strategy (orders that cannot be
  cancelled). `UnclaimedNotLoweredAtE5` is gone: nothing of `due` reaches E5, so there is nothing
  to plant. `DueCheckRemoved` (`tests/hand.rs`) is now shown on a generation that two orders
  share: an order alone is paid its `due` and no more, test or no test.
- **Planted in the model's own code** (not the fault flags), each run alone and put back, each
  red: the sweep's test of `due` removed (`tests/fuzz.rs`: the stream then finds `I3` where
  `fault: due` is stated; `tests/tested.rs`: the pinned figure of `tested-ask-filled-whole`
  moves); "alone" taken for "with one other" (`tests/hand.rs`, `tests/adversarial.rs`, the vector
  files); the order alone let past the test of `due` (`tests/hand.rs`:
  `a_claim_cannot_exceed_its_generations_due`); `order_pays` answering the figure by shares
  (the plugin's and the terminal view's history tests: 316.12 where 316.13 was paid).
- **The vectors.** 23 files moved: the claim or cancel of an order alone is higher by the
  rounding (one atom in most), and the `dust` transfer out of PAID with its `poolChanged` is
  gone, so the pot is lower by the same atoms. `claim-open-generation-swept`: the last order of
  the open generation is paid the atom; no transfer reaches the pot and the generation's event
  is unchanged.
- **The tested files.** `tested-orders-as-found`, `tested-orders-in-part`, `tested-hand-over`
  and `tested-ask-filled-whole` now agree in every figure: eight of the nine. Left:
  `tested-bid-filled-whole` (the first addition).

### (a) A bid taken whole is paid the base its whole locked quote buys (2026-12-20)

The first addition. A bid locks its base's price rounded UP: 300,011 base at 149.75 are
44,926,647.25, so 44,926,648 quote atoms. In the tested model the seller who takes that level
whole hands over the base that buys ALL of that quote, 44,926,648 / 149.75 rounded UP, 300,012,
and gets all of it. Ours sold a bid `floor(R / price)` base at most, 300,011 for 44,926,647: one
quote atom stayed in the level's row, the level was closed (it could buy nothing more), the atom
went back to the maker with his claim, and the seller's next atom went through the pool
(`tested-bid-filled-whole`: 849,989 through the pool where the tested model has 849,988, and
148 quote atoms more for the seller). Now:

- **The rule** (`math::bid_leg`, with `math::all_base`). A seller with `left` base at a bid
  generation holding `R` quote at price `p`, with `all = ceil(R / p)`: if `left >= all` he hands
  over `all` and gets `R`; otherwise he hands over `left` and gets `floor(left * p)`, as before.
  An `all` beyond a u64 is never reached (nobody has that much base): such a bid is only ever
  taken in part. The generation's `due` grows by what the seller hands over, as before, so a
  maker alone is paid the base his whole locked quote buys (item 3).
- **Where.** Every sell's leg at a bid: a `take`, the taking part of a `placeLimit` (both go
  through `legs`), and the conversion of an entry that brings too much base (`enter`). One rule,
  one function.
- **What it means for the seller.** At a bid he takes whole he hands over up to one base atom
  more than the quote he gets is worth at the level's price (300,012 for what 300,011.005 buy).
  That is the tested model's rounding: what a taker hands over is rounded up. Before, a leg's
  quote was rounded down for him; either way the atom of rounding is the taker's.
- **How much that is.** Under one BASE atom a level taken whole, whatever the bid's size;
  before, it was under one QUOTE atom a leg. The atom goes to the level's makers. On the least
  bid it is a large part: a bid for 13 atoms at 99.875 (the least there at a precision of 4)
  locks 1,299 quote atoms and takes 14; on a base token with NO decimals a bid for 1 at 99.75
  locks 100 quote atoms and takes 2 whole tokens from a seller who has them (`tests/hand.rs`
  pins that case). A seller's preview shows what he will get; nothing he sends holds it:
  `atLeast` is the least BASE filled, and his worst price (a limit sell's limit) is compared
  with the level's price, not with what the leg pays, so at a bid at his own limit he is
  filled up to one base atom under it. The stress driver's `capping`
  shows it (least bids on every level before a market sell: the seller gave up to one base
  atom a level over the pool alone) and its bound now allows exactly that
  (`stress/FINDINGS.md`). Said to the coordinator with this commit.
- **NOT CHANGED: a bid that cannot buy one base atom is closed (TS G1, Q1).** A fill in part can
  leave a level fewer quote atoms than a base atom costs (a sell of exactly 300,011 above leaves
  one). Ours closes the level there and the atoms go back to its makers with their claims, as
  before. THE TESTED MODEL DIFFERS HERE: its level stays in the book with those atoms, and the
  next seller hands over one base atom for them (its `route`: `cap = lvl_in(avail)`, which is 1
  for anything under one atom's price). None of the nine files reaches it (in each, a bid is
  taken whole by one take or is left able to buy), so no file shows it;
  `take-level-bid-one-under` pins ours. Said to the coordinator with this commit.
- **The planted fault** is `BidWholeByFloor` (family `take-level`): the rule before. Held by
  `take-level-bid-whole` and `take-level-bid-rest-whole` (and by `rest-back` and
  `paid-long-mixed`), by `tested-bid-filled-whole` (`tests/tested.rs`: 172,316,716 where
  172,316,568 is tested) and by the stress driver's `stacked` strategy (its twin on the correct
  model sees the figure). A second, `BidWholeOneMore` (a bid taken whole takes one base atom
  MORE than its whole quote buys), is there for the bound of `capping`, which finds it; eight
  vectors fail with it, three of them of its family.
- **Planted in the model's own code** (not the fault flag), each run alone and put back, each
  red: the entry's leg at a bid left on the rule before (`enter-through-bid-whole`: 19,828,689
  shares where 19,828,688 are stated); the bid taken whole only by a seller with MORE than
  `all` (`tests/hand.rs` `a_bid_is_taken_whole_or_in_part`: a seller with exactly 300,012 gets
  44,926,797, more than the bid holds; the vector files fail in the model's own arithmetic);
  `all` rounded down (`tests/hand.rs`; `tests/tested.rs`; `claim-bid-pinned` 500,574 where
  500,573); the bid taken whole one atom early (`tests/hand.rs`: 300,011 base get all
  44,926,648; `claim-bid-pinned`).
- **The vectors.** Two moved: `rest-back` (carol's ask takes bob's bid whole: 254,582 base for
  its 25,521,746 quote, where it sold 254,581 for 25,521,745 and one atom stayed) and
  `paid-long-mixed`. Four are new, 95 files in all: `take-level-bid-whole` (a bid for 200,003
  at 99.75 inside a sell of 3,000,000: 200,004 base for its 19,950,300 quote, and the claim
  pays 200,004 with no quote back), `take-level-bid-rest-whole` (the bound: after a fill in
  part, a seller with EXACTLY the base that buys the rest, 100,004, gets all 9,975,300),
  `take-level-bid-one-under` (one atom less, 100,003: 9,975,299, the level is closed with one
  atom and the claim gives it back) and `enter-through-bid-whole` (an entry's conversion takes
  a bid for 2,000,003 whole: 2,000,004 base for its 199,500,300 quote).
- **By hand**: `tests/hand.rs` `a_bid_is_taken_whole_or_in_part` (the tested model's own case
  at its bound and one atom under it, a quote that divides, a price of whole quote atoms, and
  the grid's bottom, where `all` is beyond a u64); `a_remainder_rests_back` (the moved figures
  of `rest-back`).
- **The tested files.** All nine agree in every figure, through this model (`tests/tested.rs`:
  the list of the files that still part is gone) and through the service on a test chain
  (`tests/src/tested.rs`, the service's notes).
- **The driver** (`src/tested.rs`) now refuses a file that sets a configuration figure stage 1
  does not have (the stage 2 files that are plain but for `config.open`), and a claim it makes
  after a take that is refused with anything but `nothing done` fails the file with that
  refusal's words (it was passed over, and showed only as a balance that differs). Each planted
  away and put back, each red in `tests/tested.rs`.

### (b) The least take: a market order hands over at least the configuration's figure (2026-12-20)

The second addition. The tested model has a least trade (`min_trade`, "in atoms of the token
sold"); its own comment says the owner asked for a minimum order amount and that the amount is
not set: its default is 0 and its sweeps run at 10,000. So here it is a FIGURE OF THE
CONFIGURATION, beside the level limit and set the same way, not a constant of the rules.

- **The rule** (`Model::least_take`, `math::least_take`). After the legs of a `take`, what the
  taker HANDS OVER, the amount traded of the token he pays with and the fee with it (a buy:
  quote and fee; a sell: base and fee), is at least `min(max(1, figure), 10^precision)` atoms,
  the precision being that token's. Under it the take is refused with `order too small`, and
  nothing moves. The figure is the configuration's `min_take`, 10,000 on a fresh model
  (`math::MIN_TAKE_DEFAULT`).
- **Never more than one whole token.** A figure in atoms would hold a token with 2 decimals to
  100 whole tokens and a token with none to 10,000 of them; so the least is held to one whole
  token of the token paid with: 100 atoms at 2 decimals, one atom at none (which every take
  that trades hands over). The least is `max(1, figure)` atoms held to that: a figure of 0 and
  a figure of 1 are both one atom.
- **Where it stands among the refusals.** After the legs, after `filled too little` and
  `nothing done`: a take that trades nothing says `nothing done` as before, a take whose
  `atLeast` is not met says `filled too little` as before (`take-least-default` holds both
  orders).
- **By the fill, not by the request.** A take may fill in part (its worst price, the level
  limit, a pool that pays no more); it is measured by what it would hand over, so a large
  amount that fills a little is refused too (`take-least-default`: 1,000,000 asked, 9,989
  filled inside the worst price). THE TESTED MODEL measures the amount ASKED (its trades fill
  whole or are refused). The nine tested files have no trade under 10,000 atoms and agree at
  the default, through this model and through the service.
- **`take` only.** A `placeLimit` is held by N5 on its whole amount, the part that trades at
  once with it: the least take is not asked of it (`take-least-default`'s last step: a limit
  sell of 5,000 trades whole, handing over 5,006). An entry's conversion and an exit are not
  takes.
- **The market keeps the quote token's precision** (`Market.qp`, read once at creation as `bp`
  is), for the buy's bound; `marketCreated` says it as its eighth field, `quotePrecision`.
- **Rule 11b, `setMinTake(n)`** (numbered in this tree; the vectors' rule tag is `11b`). Only
  `ex`: `not owner`. Any `n` (there is no `bad number`: the least is held between one atom and
  one whole token whatever it is). `configChanged` now says the whole configuration,
  `[maxLevels, minTake]`, whichever of the two was set.
- **The planted faults**, family `take-least`, six: `LeastTakeNotChecked`, `LeastTakeOffByOne`
  (a take handing over exactly the least is refused), `LeastTakeWrongSide` (what the taker
  RECEIVES is measured, at that token's precision), `LeastTakeNoTokenBound`,
  `LeastTakeDefaultUsed` (the configured figure ignored), `SetMinTakeAnySender`. Each fails a
  vector of its family (`tests/hand.rs` `every_planted_fault_fails_its_family`, `ex-vec
  faults`).
- **The vectors**, four new, 99 files in all. `take-least-default` (6 and 6 decimals, 0.1%, a
  pool of 10^9 : 10^9): a buy of 9,988 costs 9,989 and a fee of 10, 9,999 atoms, refused; of
  9,989, 9,990 and 10, exactly 10,000, done; a sell of 9,989 and its fee of 10 refused, of
  9,990 done; the part fill; `filled too little` before it; the limit order that is not held
  to it. `take-least-side` (a pool of 10^9 : 10^11, so one base atom is 100 quote atoms): a
  sell of 9,989 is refused though it is paid 998,880 quote atoms, and a buy of 100 base atoms
  is done because it hands over 10,012: the side handed over is the one measured.
  `take-least-coarse` (the base has 2 decimals, the quote none): a sell of 98 and its fee are
  99, refused, of 99 done; a buy of ONE base atom, one quote atom and one of fee, is done.
  `take-least-set` (rule 11b): `not owner`; 250; 0 and then 1, each letting a take of one atom
  through; `setMaxLevels` saying the least take with it; 20,000,000, held to one whole token.
- **Thirteen files set the figure to 1 in their own `config`** (`"min_take": "1"`), because
  they show small amounts on purpose: `claim-partial`, `claim-bid-pinned`,
  `take-level-passed-over`, `take-limit-passed-over`, `proportion-at-a-level`,
  `proportion-enter-at-a-level`, `rounding-one-atom`, `rejected-still-paid`,
  `events-px-small-take`, `history-two-takes-one-second`, `paid-dust`, `adv-first-inflation`,
  `adv-rounding-small-trades`. Their steps and figures are as they were. Every file was written
  again (`marketCreated` has its eighth field and `config` says `min_take`).
- **By hand**: `tests/hand.rs` `the_least_take` (the least for ten figure and precision pairs,
  to a whole token past a u64; the figures of the four files typed).
- **Tests that trade small amounts play at 1**: the fuzz stream (`tests/fuzz.rs`) and the
  sequence of `tests/live.rs` set `min_take = 1` on their model; their streams are otherwise as
  they were. The stress driver's worlds do the same (`stress/FINDINGS.md`).
- **What a person is told**: the refusal is the existing `order too small` (no new text). The
  page says "Amount too small" under the form while such an amount is typed and a press sends
  nothing; the terminal says the same words.

### Shown = paid: `levelChanged` says `due` and `n` (2026-12-20)

The coordinator's ruling: a person is not shown 316.12 where 316.13 arrives. What an order can
collect is, wherever it is said, what a claim or a cancel PAYS it now (`Model::order_pays`): all
its generation is due while it is alone in it, the figure by its shares while it shares it.

- **The event.** `levelChanged` has two fields more, at its end: `due` (what the generation is
  still due: paid in for its fills and not yet claimed) and `n` (how many orders it has), as the
  action left them. They are the generation's own figures and are never frozen (a closed
  generation's `R` and `S` are; `due` and `n` go on moving as its orders are paid and leave). A
  swept generation says 0 and 0. In a vector: fields 9 and 10, `due` as text.
- **When it is sent.** One per generation whose `R`, `S`, `acc`, `open`, `due` or `n` changed.
  What is new of that: A CLAIM IN AN OPEN GENERATION sends its generation's event (it moves `due`
  and nothing else). Every other action that moves `due` or `n` sent the event already: a fill, a
  placing, a cancel, a claim in a closed generation. The cost: one public event more for such a
  claim, which names nobody; the bound on an action's events (R-D) is not touched (a claim sends
  two at most).
- **A view's rule**, with no guessing: `claimable = due` when `n == 1`, else
  `floor(s * (acc - acc0) / 2^64)`. `tests/common/picture.rs` keeps `(due, n)` of every
  generation from its events alone and compares them with a fresh read after every step, like
  every other figure; `derive` is that rule, and what it says is compared with `order_pays`.
- **One event per changed thing.** A claim that leaves the ORDER as it was sends no
  `orderChanged`. That is one case: an order alone in an open generation that stands at its
  level's `acc` already (it was paid by its shares while it shared the generation) and collects
  what the others' rounding left of `due`. The model always sent none there; the service sent the
  order's event with nothing changed (since "Rule 8's last line"), and no vector reached it. Now
  the vector `events-alone-leftover` does: bob and dave share an open ask, carol buys 9,999,900
  of it for 1,001,239,988, bob claims 600,743,992 and dave 400,495,995 (due 400,495,996, then 1),
  bob cancels (due 1, n 1), and dave's claim of that atom sends ONE event, the generation's, with
  due 0. His next claim is `nothing done`.
- **How the corner was found.** The first design added the fields and kept the old rule of
  sending (a view would have taken a lone order's claim for "all of `due` paid": its own
  `orderChanged` with `acc0` moved). The stream refused it: `tests/fuzz.rs`, seed 2, step 1157,
  an order paid up by its shares collecting the atom, with no event at all to say so. Hence the
  rule above, which needs no inference.
- **The vectors' `me` answers** say `claimable` as `order_pays` (49 answers one atom higher, 35
  of them in `adv-dust-minimum-orders`). 60 files and `found/found-tape-1` were written again
  (every `levelChanged` has its two fields; 22 claims gained their generation's event), one is
  new: 100 files.
- **The planted fault** is `LevelDueQuiet` (family `events`): no event when a claim moved what an
  open generation is due. 12 vector files fail under it (`events-alone-leftover` of its family),
  and the stream finds it (`tests/fuzz.rs`: `live: generation ... pictured (due, n)`).
- **By hand**: `tests/live.rs` `a_maker_follows_a_fill_from_level_changed_alone`: the take says
  due 1,001,239,988 and n 2; bob's leaving says 400,495,996 and 1, and dave derives 400,495,996,
  what his claim pays. `tests/hand.rs`: the closed bid of `proportion-enter-at-a-level` says due
  13, n 1.
- **Planted in the model's own code**, each run alone and put back: `order_pays` answering the
  figure by shares (red: the stream, `live: order ... derived ... 17 ... pays Some(16)`;
  `tests/live.rs` over the vectors; the plugin's stream test and the terminal view's row against
  the claim, 31,613 and 31,612); the swept event saying one order (red: the vector files). ONE
  PLANT WAS NOT RED and its code was TAKEN OUT: the event took `due` and `n` from the generation
  as it stands at the action's end where it had the figures of the generation as it was closed;
  nothing moves either after a generation is closed within one action, so the event says the
  figures it has (the files written with and without it are the same, byte for byte).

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

### The K2 question (WORK-PACKAGES-2.md, A2 "First")

**The answer: K2 as written does not close the shortfall. The run stopped here; 2c "whole", 2d
and 2e are not built.** `tests/k2.rs` holds every figure below (they are the model's, at the
defaults of actions-2.md P, a pool of 100,000,000 base and 100,000,000 quote at 0.1%; gains are
valued at the price outside, 1).

What was built for it, and no more (`src/debt.rs`, with the seams in `model.rs` and `stage2.rs`):
debt shares, `debt(t)`, M2's repayment, the borrow of 9m, M3 (reach, `B`, the line), M4, the
weakest index, K1 to K6, rules 14 and 15, lend orders as far as a trade needs them (6L's checks,
`SL` and the lend index, L2 and 7L's `notice needed`), I8's liquidate-all as a report
(`Model::liquidate_all`). NOT built: C6 and L1 (no lender is paid: all interest goes to the
pot), notices, the earning threshold, events' vectors. `bit::BUILT` is still 35: no vector and
no action of a build reaches any of it; the tests switch the parts on through `s2.built`.

1. **[model rep:L131]'s form** (`the_taker_eats_the_committed_depth`, and its mirror with
   three shorts on lendable asks and a taker who buys, `the_taker_eats_the_committed_asks`). Three longs of
   14,600,000 quote each, made against the pool alone; 44,000,000 quote of lendable bids at
   0.990, 0.980, 0.970; the longs take collateral back until they stand on the bids with 2% to
   spare. A taker then sells 94,800,000 base in 10 actions (3 s or 600 s apart), or 47,000,000
   in one.
   - K2 as written: the first sale goes 491,887 base into the pool and ENDS at the first bid
     (`stopped = 2`); the nine others are refused (`nothing done`). Unpaid after any step: 0.
     K6 booked: 0. Covers: 0.
   - K2 planted off: the bids are eaten; covering everything after the sales would leave
     8,490,358 (10 x 3 s), 11,894,430 (10 x 600 s), 12,947,037 (one sale) unpaid of 43,843,800
     lent; K6 then books 8,504,786 / 11,905,835 / 13,037,853. The pool's holders lose 11.7M to
     19.2M, the three borrowers 4,901,646, the taker 0.9M to 3.7M; whoever buys the pool back
     to the price outside gains 16.6M to 25.6M. (Longs of 10,000,000: 4,291,399 unpaid.)
   - The paper model's 1,617,563 is its report's sentence; the run is recorded nowhere, so the
     figure cannot come out to the atom. What reappears is its kind and its size.
2. **[model rep:L24]'s form** (`the_lender_sells_into_its_own_bid`; `r4_attacks.rs` a02): Alice
   owes 20,020,000 with 34,000,000 of collateral; Mallory's second account lends a bid of
   30,000,000 quote 2% to 20% under the price; Mallory borrows 15,015,000 far above Alice, who
   is then inside only by that bid; Mallory sells into the book. Best sale for her of 13 tried:

   | bid under | who else trades | K2 as written: attacker (of 20,000,000) / Alice | K2 off: attacker / Alice |
   |---|---|---|---|
   | 2% | an arbitrageur every block | -10,734 (-0.054%) / -19 | +46,029 (+0.230%) / -83,552 |
   | 5% | an arbitrageur | -41,231 (-0.206%) / -19 | +114,792 (+0.574%) / -538,590 |
   | 8% | an arbitrageur | -41,231 (-0.206%) / -19 | +128,917 (+0.645%) / -522,536 |
   | 12%, 20% | an arbitrageur | -41,231 (-0.206%) / -19 | -41,231: the band (5% a block) keeps her from the bid |
   | 2%, 5% | nobody | -2,004, -3,991 / -38 | +3,054,304 (+15.3%), +3,447,600 (+17.2%) / -3.1M, -3.5M |
   | 8% | nobody | +153,121 (+0.766%) / -178,817 | +6,163,784 (+30.8%) / -6,273,789 |
   | 12% | nobody | +491,642 (+2.458%) / -524,435 | +6,398,254 (+32.0%) / -6,510,410 |
   | 20% | nobody | +1,198,190 (+5.991%) / -1,242,467 | +8,039,089 (+40.2%) / -8,161,568 |

   Nothing is left unpaid and K6 books nothing in any of these, K2 on or off (Alice's collateral
   is ample; she is the one who pays). With one arbitrageur trading, the attack costs the
   attacker under K2. With NOBODY else trading for the 100 minutes she needs, what is left under
   K2 is the walk ([model rep:L25]'s row, `adv-walk`): she holds the pool's price down at her
   bid, takes of her own bid what K2 lets her (the weakest's slack), and one to three cover
   steps of Alice (10% of the debt each) are then sold at that price. Avoidable by Alice: yes,
   by holding collateral for the pool-alone line instead of the bid (she was put on the bid by
   Mallory's borrow, which `protect_weakest` does not refuse because she IS inside, by the bid).
3. **Where K2 is blind** (`the_weakest_is_the_takers_own_and_out_of_reach`). K2 reads
   `weakest(t)`. "If the weakest is inside, every position is" says nothing when the weakest is
   NOT inside, and K2 only speaks of levels the weakest REACHES. Ann and Bea (6,006,000 each)
   stand on one lendable bid of 20,000,000 quote at 0.990 with 1% to spare. Mallory
   (3,003,000) takes her collateral back to the atom at which she still reaches that bid
   (`toSpot`, tested by M3). An hour's interest later she does not reach it: she is the
   weakest, outside her line, and W holds nothing for her. She sells 21,000,000 base: K1
   passes over the sender's own position and finds Ann inside; K2 finds no level its `w`
   reaches. The whole sale goes through and eats the bid.
   - K2 as written: 1,384,106 unpaid right after the sale; K6 books 1,364,259 when the covers
     come. Ann and Bea lose 938,116, the pool's holders 1,504,693; the lender gains 197,238.
     Mallory: +2,245,570 (+10.7% of the 21,000,000 she sold) when nobody else trades;
     -427,109 when an arbitrageur buys the pool back (he gains 2,672,679).
   - K2 planted off: the same run TO THE ATOM. On this route the rule does nothing.
   - Avoidable by the victims: no (short of not counting on the bid). By the pool's holders: no.
   - The same sale by an account that has no position: K1 covers Mallory one step first, she
     reaches the bid again, K2 ends the trade at it: 0 unpaid.
   - Other ways to the same state: the level the weakest stands on leaves after its notice
     (2e, not built here); a backlog deeper than `covers_per_action` steps; and it comes by
     itself in the streams below (seed 6 of the first flavour: a borrower's own sale of
     29,880,412 base, 2,016,244 unpaid after it).
4. **Two candidates, measured, NOT rules** (in run 2 behind a switch `s2.candidate`; run 3
   took the switch out: (A) is K2a, a rule of the engine, and (B) is the planted fault
   `K1CoversOwn`; see "Stage 2, run 3" below):
   - (A) while `weakest(t)` is not inside after K1, the action's legs take from no level of
     that side with `SL > 0` (`stopped = 2`). One more test on what K2 already read.
   - (B) K1 does not pass over the sender's own position.
   Either closes route 3 (0 unpaid; Mallory -4,419 under A, -1,154 under B). B alone does not
   help where two cover steps do not bring the weakest back.
5. **Streams** (`streams_of_takers`; 300 seeds x 40 steps a rule set, run once with
   `K2_SEEDS=300`; the test's default is 60): one to four longs back at their line on one to
   four lendable bids; takers either way (the borrowers among them), waits up to a day, covers,
   lenders trying to leave, collateral taken back.

   | rules | streams with something unpaid | worst | K6 booked, all streams | takes of a lendable level that left the weakest outside | sells K2 ended | base left unfilled |
   |---|---|---|---|---|---|---|
   | K2 as written | 22 of 300 | 2,835,503 | 1,055,682 | 38 | 886 of 5,264 | 94.2% |
   | K2 planted off | 260 | 7,853,479 | 58,484,631 | 479 | 0 | 85.6% |
   | candidate A | 8 | 68,935 | 10,764 | 0 | 924 | 94.6% |
   | candidates A and B | 9 | 68,935 | 10,764 | 0 | 914 | 94.6% |

   With new borrows above the weakest and `payBack`s among the actions (the second flavour,
   3,994 sells): as written 2 streams with something unpaid, worst 2,082,161, K6 booked 0, 6
   such takes, 785 sells ended; planted off 173 streams, worst 6,585,890, booked 15,504,251,
   451 takes; candidate A 1 stream, 8,875, booked 0, 0 takes; A and B 1 stream, 8,873. In NO stream, K2 on or off, was
   anything unpaid after a step that left the weakest inside its line: the line (M3) keeps its
   promise; what fails is keeping a trade from putting positions outside it. What is left
   under candidate A (at most 68,935, one position each time, no lend level in reach, the
   pool 5% under its average after a sale to the band's edge) is the walk with K1's two steps
   behind: `adv-walk` and `adv-backlog`'s question, not this one.
   The sells are of random size up to 60% of the pool, so "94% unfilled" says how the streams
   were made, not what a market would see; that K2 ENDS a sell at the first lend level any
   weakest needs is the cost D29 names.

**Not decided here.** Which amendment, if any, is the owner's (run 3: (A) adopted provisionally
as K2a by the coordinator, actions-2.md K2, the line of 2026-12-18). Until then nothing of 2d is built
on K2: the engine is in the crate, behind `built`, held by `tests/k2.rs` and by the checks
that run after every step of it; its 13 other planted faults WAIT for their families
(`Fault::family()` says `later:<family>`; `ex-vec faults` prints them as held by nothing yet).

**I8's first half is true up to an atom** (actions-2.md M3, the dated line): `check2::walk`
reads a position that is not the weakest with its debt one atom less
(`Model::inside_but_an_atom`). Found by the streams, with the figures in the contract's line.

### What the engine decides where the text did not (to be written at the rules when 2c and 2d land)

Not in actions-2.md yet, because no vector pins them: each is the model's reading in
`src/debt.rs`, and each needs a dated line and a vector when its family is written.

- M1 and M2 of a position K1 or rule 14 LOOKS AT may debit that position's margin row (I10 and
  S2 read: an action of `a`, or a look or cover step of (a, M)).
- K6 also when the sale ended because what is left of the collateral cannot pay for one more
  atom with its fee: the dust goes to `F[c]` with the pool's collateral transfer, and the loss
  is booked. (As written, `held[c] = 0` exactly: a position with dust would stay first in the
  weakest index for ever and K1 would look at nothing else.)
- K1 runs right before the first leg of the action's own legs (so "`placeLimit` that takes" is
  exact: an order that only rests covers nobody); for `enterPool`, before the conversion when
  the amounts are not in the proportion of the pool's rows.
- K2: read once after K1; `B` lowered by each leg (actions-2.md, the dated line). The weakest
  itself cannot `payBack` into a lend level it needs.
- 9m's step 5 is tested on the figures after the transfers (a refusal changes nothing anyway).
- `data.w`: K4's legs LEVEL -> POOL `"repay"`, MARGIN -> PAID and MARGIN -> POOL `"cover"`, the
  excess POOL -> MARGIN `"cover"`, the reward `"reward"`; `payBack`: `"repay"`, `"pay"`, `"pay"`,
  `"repay"`; the borrow `"borrow"`; M2 `"repay"`.
- Section 6: K1 is `covers_per_action * (cover_levels_max + 4)` transfers plus an M2 repayment
  for each position a round looks at (the check allows `k * (Lc + 6) + 2`).
- Lend orders (the part of 2e built): an order's `lend_orders` count falls when the order goes
  (cancel, claim), not when its generation closes; a closed generation leaves the lend index.
- A cover step is a trade (event 3 right after its 13, on the tape with no account); events 13
  and 15 as section 5 has them. `LOST[t]` is in no event and no query: a picture cannot hold it.
- Faults for 2c that are not written yet: "interest counted after the rate's step",
  "`toSpot` tested by the creation test", the "after the legs" half of `CoversAfterLegs`.

## Stage 2, run 3 (package A2, 2026-12-18)

### K2a is a rule of the engine

actions-2.md K2, the coordinator's line of 2026-12-18: **K2a. While `weakest(t)` is not inside
after K1, the action's own legs take from no level of that side whose open generation has
`SL > 0`; the legs END before such a leg, what is left is returned as at the level limit,
`stopped = 2`. Not applied inside a cover step.** Provisional: the owner has it as an ask and
may overrule.

In the engine (`src/debt.rs`, `k2_start` and `k2_ends2`): K2's one reading of the weakest after
K1 also says whether it is inside its line; if not, a level leg into a generation of the lend
index ends the legs, before K2's first sentence is asked. The switch `s2.candidate` and
`params::candidate` are gone. Planted faults: `K2Off` takes K2's first sentence out, `K2aOff`
takes K2a out, `K1CoversOwn` is candidate (B) (K1 does not pass over the sender's own
position; NOT adopted, it exists so that the two can be told apart). `tests/k2.rs` runs every
scenario under the adopted rules and under the faults.

1. **The blind route** (`the_weakest_is_the_takers_own_and_out_of_reach`; Ann and Bea 6,006,000
   each on one lendable bid of 20,000,000 at 0.990, Mallory 3,003,000 the weakest, outside her
   line, reaching no level; she sells 21,000,000 base).

   | rules | sold | K1 covers first | `stopped` | unpaid after the sale | K6 booked | Mallory, nobody else trading | Mallory, an arbitrageur |
   |---|---|---|---|---|---|---|---|
   | K2 and K2a (adopted) | 491,887 | 0 | 2 | **0** | **0** | -4,419 | -6,487 |
   | K2a planted off | 21,000,000 | 0 | 0 | **1,384,106** | 1,364,259 | +2,245,570 | -427,109 |
   | K2 and K2a planted off | 21,000,000 | 0 | 0 | 1,384,106 | 1,364,259 | the same to the atom | |
   | K1 covers own (B, with K2 and K2a) | 190,680 | 1 | 2 | 0 | 0 | -1,154 | |

   Under the adopted rules Ann and Bea lose 70, the lender gains 2,961, the pool's holders 1,525.
2. **The 300 streams** (`streams_of_takers`, `K2_SEEDS=300`, 40 steps each; the test's default
   is 60 seeds). First flavour (5,264 sells):

   | rules | streams with something unpaid | worst | K6 booked, all streams | covers | takes of a lendable level that left the weakest outside | sells ended (`stopped = 2`) | base left unfilled |
   |---|---|---|---|---|---|---|---|
   | K2 and K2a (adopted) | 8 of 300 | 68,935 | 10,764 | 1,315 | 0 | 924 | 94.6% |
   | K2a planted off | 22 | 2,835,503 | 1,055,682 | 1,598 | 38 | 886 | 94.2% |
   | K2 and K2a planted off | 260 | 7,853,479 | 58,484,631 | 11,502 | 479 | 0 | 85.6% |
   | K1 covers own (B) | 9 | 68,935 | 10,764 | 1,359 | 0 | 914 | 94.6% |

   Second flavour (new borrows above the weakest and `payBack`s among the actions; 3,994 sells):

   | rules | streams with something unpaid | worst | K6 booked | covers | such takes | sells ended | unfilled |
   |---|---|---|---|---|---|---|---|
   | K2 and K2a (adopted) | 1 of 300 | 8,875 | 0 | 1,097 | 0 | 794 | 89.2% |
   | K2a planted off | 2 | 2,082,161 | 0 | 1,139 | 6 | 785 | 89.1% |
   | K2 and K2a planted off | 173 | 6,585,890 | 15,504,251 | 6,470 | 451 | 0 | 80.7% |
   | K1 covers own (B) | 1 | 8,873 | 0 | 1,118 | 0 | 783 | 89.2% |

   In no stream under any rule set was anything unpaid after a step that left the weakest
   inside its line. (These sells are up to 60% of the pool: the unfilled part says how the
   streams were made. What a market of ordinary trades sees is the next section.)
3. **Does any scenario separate A from A + B? Yes: the walker's own position**
   (`the_walkers_own_position`). Mallory is the ONLY borrower: 10,000,000 base bought with
   borrowed quote, her collateral taken back to her line; no lend level anywhere. She sells base to the band's edge every 600 s, and
   nobody else sends anything for as long as she does. K1 passes over the sender's own
   position, so her sales never cover her; with (B) they do, a step or two before each sale.
   When she stops, everything is covered (rule 14) and the pool is bought back to the price
   outside, by her (nobody else trades) or by an arbitrageur.

   | blocks she walks | rules | covers of her own position on the way | the pool's price when she stops | the most unpaid after any step | K6 booked | Mallory, nobody else | Mallory, an arbitrageur at the end | the pool's holders |
   |---|---|---|---|---|---|---|---|---|
   | 3 (30 min) | adopted | 0 | 89.0% | 0 | 0 | -27,466 | -1,207,973 | |
   | 3 | B | 4 | 82.9% | 0 | 0 | -20,773 | -896,833 | |
   | 6 (60 min) | adopted | 0 | 80.8% | **582,122** | 582,276 | **+665,484** | -4,207,136 | -671,939 |
   | 6 | B | 10 | 70.1% | 0 | 0 | -43,345 | | +42,665 |
   | 10 (100 min) | adopted | 0 | 70.9% | **1,674,537** | 1,674,538 | **+2,146,052** | -6,026,767 | -2,152,409 |
   | 10 | B | 18 | 58.6% | 179,653 | 179,755 | +170,178 | -8,005,017 | -171,312 |

   So (B) is not a no-op beside (A): where the only position outside its line is the
   walker's own, (A) has nothing to say (no lend level is involved) and K1 as written never
   covers it. What it needs: nobody else trading in that market and nobody sending `cover`
   (rule 14 pays a reward for it) for an hour or more while the pool stands 20% to 30% under
   the price outside; one arbitrageur at the end turns her gain into a loss of 4 to 6 million.
   It is `adv-walk`'s class, and the pool's holders are the ones who pay. In the 300 streams
   the two rule sets differ by one stream (8 against 9 of 300, the same worst case).

### What K2 and K2a cost a taker (D29's measure)

`what_k2a_costs_a_taker` (`tests/k2.rs`; the tables are one run with `K2_SEEDS=30`, the test's
default is 3). A pool of 100,000,000 base and 100,000,000 quote at 0.1%. Two to four longs owing
2% to 8% of the pool each, their collateral taken back to their line (0% to 5% over it), on two
to four lendable bids of 3% to 15% of the pool each. The price OUTSIDE then falls by 0%, 2%, 5%,
10% or 20%, at once. 250 actions follow, 3 to 60 s apart (about 75 minutes): half of them an
arbitrageur trading toward the price outside with at most 2% of the pool and never past that
price; half people with no view, selling or buying 0.001% to 2% of the pool at any price (14 in
20 under 0.1%, 5 in 20 between 0.1% and 0.5%, 1 in 20 over 0.5%). 30 markets a line; the people
send 1,901 sells a line. `covers_per_action` is 2, the default of actions-2.md P (not 1).

**K2a costs an ordinary taker nothing beyond K2.** In all 300 markets (two places of the bids,
five falls, 30 seeds) K2 + K2a came to K2 alone TO THE ATOM: every count, every amount. In 261
of them nobody was outside its line after any action under K2 alone (there the test asserts the
equality); in the other 39 somebody was, for up to 24 actions, and K2a still changed nothing.
Where K2a acts is where the weakest is outside after K1's two steps AND a lendable level it does
not count stands at the pool's price: the blind route, and the streams made to attack (924
sells ended against 886 of 5,264; 794 against 785 of 3,994).

**The cost D29 names is K2's first sentence, and in a falling market it is large.** Lendable
bids 0.5% to 12% under the price:

| the price outside falls | rules | of the base people offered to sell: filled | their sells ended in part / refused, of 1,901 | the arbitrageur's sells ended / refused, of | markets of 30 whose pool came within 0.5% of the price outside; mean actions | covers | K6 booked |
|---|---|---|---|---|---|---|---|
| 0% | neither rule | 100.0% | 0 / 0 | 0 / 0 of 288 | | 17 | 0 |
| 0% | K2 + K2a | 99.2% | 3 / 1 | 0 / 0 of 289 | | 5 | 0 |
| 2% | neither | 100.0% | 0 / 0 | 0 / 0 of 344 | 30; 4.1 | 99 | 0 |
| 2% | K2 + K2a | 83.5% | 46 / 82 | 130 / 301 of 734 | 28; 13.8 | 43 | 0 |
| 5% | neither | 100.0% | 0 / 0 | 0 / 16 of 446 | 30; 10.7 | 404 | 0 |
| 5% | K2 + K2a | 66.5% | 76 / 274 | 445 / 1,171 of 1,882 | 21; 55.2 | 160 | 0 |
| 10% | neither | 99.9% | 0 / 0 | 0 / 4 of 601 | 30; 24.2 | 1,288 | 0 |
| 10% | K2 + K2a | 42.4% | 116 / 503 | 767 / 1,938 of 2,971 | 11; 87.7 | 362 | 0 |
| 20% | neither | 95.8% | 0 / 0 | 0 / 8 of 830 | 30; 41.4 | 3,241 | 1,842,743 |
| 20% | K2 + K2a | 35.9% | 110 / 602 | 936 / 2,462 of 3,648 | 3; 158.3 | 488 | 0 |

Lendable bids 6% to 17% under the price:

| falls | rules | filled | ended / refused | the arbitrageur's | reached the price; mean actions | covers | K6 booked |
|---|---|---|---|---|---|---|---|
| 0%, 2% | any | 100.0% | 0 / 0 | 0 / 0 | 30; 2.1 (at 2%) | 0, 5 | 0 |
| 5% | neither | 100.0% | 0 / 0 | 0 / 0 of 337 | 30; 3.7 | 33 | 0 |
| 5% | K2 + K2a | 98.6% | 9 / 1 | 0 / 0 of 337 | 30; 3.7 | 20 | 0 |
| 10% | neither | 100.0% | 0 / 0 | 0 / 7 of 644 | 30; 27.2 | 588 | 0 |
| 10% | K2 + K2a | 63.0% | 85 / 315 | 462 / 1,095 of 2,043 | 22; 81.6 | 321 | 0 |
| 20% | neither | 97.4% | 0 / 0 | 0 / 6 of 766 | 30; 37.3 | 2,233 | 359,012 |
| 20% | K2 + K2a | 36.0% | 114 / 620 | 1,016 / 2,268 of 3,591 | 4; 150.2 | 708 | 0 |

(With neither rule the part not filled at 20% is the band's, `stopped = 3`. Nothing was unpaid
at the end of any market under any rule set.)

What happens: the pool's price comes down to the first lendable bid the weakest needs and
STAYS there. The bid may not be taken (K2); the pool cannot trade under a bid that stands;
and nobody is covered, because everybody is inside its line BY that bid. Every sell is then
ended or refused, the arbitrageur's too, so the pool's price hangs above the price outside:
after a fall of 10% the pool came within 0.5% of the price outside in 11 of 30 markets in 75
minutes (in 30 of 30 with no rule, after 24 actions), after 20% in 3 of 30. What moves it is
interest (an atom puts the weakest outside, one cover step of 10% frees a part of the level),
and buys. What the rules buy: K6 booked 0 at every fall, against 1,842,743 and 359,012 at 20%
with neither rule (30 markets each). Who is turned away: a seller at the pool's price while
the price outside is lower, so against the market outside he loses nothing but the place to
sell; the pool's holders are not traded against meanwhile; the pool's price is no price.
C6's form (every cover a trade causes is made first: the trade that reaches the level covers
the weakest out of it and goes on) is the thing that would let the price through; it is 2e,
not built, not measured here.

**How long a side takes to clear** (runs of actions after which the weakest was outside its
line; K1 makes two cover steps before a trade):

| bids | falls | rules | actions with the weakest outside | runs | mean run | longest |
|---|---|---|---|---|---|---|
| near | 10% | neither | 790 | 94 | 8.4 | 55 |
| near | 10% | K2 + K2a | 48 | 7 | 6.9 | 24 |
| near | 10% | K2 + K2a, K1's covers standing (see below) | 7 | 6 | 1.2 | 2 |
| near | 20% | neither | 1,833 | 76 | 24.1 | 112 |
| near | 20% | K2 + K2a | 62 | 11 | 5.6 | 24 |
| near | 20% | covers standing | 6 | 6 | 1.0 | 1 |
| deep | 10% | K2 + K2a | 44 | 14 | 3.1 | 22 |
| deep | 10% | covers standing | 5 | 5 | 1.0 | 1 |
| deep | 20% | K2 + K2a | 108 | 33 | 3.3 | 22 |
| deep | 20% | covers standing | 17 | 17 | 1.0 | 1 |

**The text did not decide: a take K1 covered for, ended before its first leg.** K2 and K2a say
the legs END and what is left is returned, `stopped = 2`. When that is before the FIRST leg
nothing was done, and rule 9 refuses `nothing done`: the model refuses, and K1's cover steps of
that action go with the refusal. So a position outside its line stays there while only sells
come: 368 and 536 such refusals at 10% and 20% (near), 349 and 759 (deep), and runs of up to 24
actions. Candidate, measured BY THE TEST and not built: K1's covers stand (the take is accepted
with nothing traded; emulated by the same sender sending rule 14's `cover` after such a
refusal). Runs fall to at most 2 actions; what sellers get filled does not change (42.7% for
42.4%, 36.1% for 35.9%, 63.9% for 63.0%, 37.1% for 36.0%).

Seen red: K2a made to act while the weakest is inside (the equality with K2 alone fails);
K2's first sentence taken out of the implementation (the test's "K2's price" lines fail).

### 2c whole: borrowing, the creation test, repayment, interest, the line, `payBack`

`bit::BUILT` is 47: MARGIN, BAND, BORROW, COVER, QUEUE. Rule 20 opens BORROW only with COVER, so
no vector reaches 2c in a build without 2d: the two come to a build together. Every stage 2
file's `config { built }` answer changed (35 to 47); stage 1's files did not change.

Families (vectors-2.md, the run 3 line), each a script of `src/scenarios2.rs`:

| family | vectors | planted fault, seen red by `ex-vec faults` |
|---|---|---|
| `borrow` | `borrow-shares`, `borrow-short`, `borrow-flip` | shares worked out after `SD` was raised: 2 of its family |
| `creation` | `creation-margin`, `creation-margin-short` (a), `creation-pool-alone` (b), `creation-limits` (e, f, d), `creation-protect-weakest` (g) | (b) at the reference reserves: `creation-pool-alone`; (d), (e), (f) not tested, a fault each: `creation-limits`; (g) not tested: `creation-protect-weakest` |
| `repay` | `repay-part-and-whole` | `SD` lowered by `r` instead of `drop`: 1 of its family (and `m-credit-repays`) |
| `interest` | `interest-pin` | interest at the rate after the step: `interest-pin` |
| `rate` | `rate-gate`, `rate-idle`, `rate-catch-up` (no longer `modelOnly`), `rate-used` | one step per block; the rate stepping before BORROW opens |
| `line` | `line-levels` (`modelOnly`, `config.built` 63: a lend order needs LEND) | depth from a level not reached: `line-levels` |
| `payback` | `payback-part-and-all`, `payback-short`, `payback-outside-and-band` | a penalty on `payBack`: all 3 |
| `m-move` | `m-move-line`, `m-move-line-short` | `toSpot` tested by the creation test: 2 of its family |
| `m-credit` | `m-credit-repays` | (the family's fault is run 1's) |
| `cover-before` | `cover-before-enter` (K1 on an entry that converts) | cover steps made after the action's own legs (in `legs` and after an entry's conversion): `cover-before-enter`; the family's other two faults are 2d's |

Coverage (`ex-vec coverage`): 0 not covered. Rules added to what is looked for: C3, C4, M2, M3,
M4, 15, I7, I8; refusals: `over the margin limit` (take, `toSpot`, `withdrawMargin`), `over the
debt limit`, `debt too small`, and `payBack`'s five. `pool is lent out` stays a text no vector
reaches (most of the pool lent AND most of its shares paid out by the queue).

**Boundaries are found by asking the model.** `V::most` and `V::least` search the largest (least)
amount the model accepts as the next step; the script then takes the steps with that amount and
the one beside it, all in ONE block (`V::then`): a second later the average has moved and the
line with it (the first form of `m-move-line` had a `withdrawMargin` accepted one second after
the same `toSpot` was refused, for that reason). The file holds both sides of the line, so a
build or a fault that puts it elsewhere fails; the figure itself is the model's, not typed.
Typed by hand (`tests/hand2.rs`): C4's pin (5,707 and 24,048,000,000,000, from the function
and from `interest-pin`'s poke), M4 (a)'s pin (1,250 holds, 1,249 fails, on a pool of X = Y),
M3's `z <= 0`, the hour of seconds, rule 12's test being M3's and not M4's. Each was seen red
from a fault planted in the implementation (the carry dropped; (a)'s comparison; `inside` at
`z <= 0`) or from the family's fault.

**What the text did not decide, found while writing 2c:**

- Section 6: `toMargin`, `toSpot`, `withdrawMargin` send up to 3, 2, 2 transfers once a position
  can owe (a counted deposit's repayment comes before the move). Dated line at section 6.
- C4: 3,600 clock steps of 1 s charge the atoms of one step of 3,600 s (5,707), but carry 0.016
  of an atom more: each second is charged on the debt as it stands. vectors-2.md's "equal to
  the atom (the carry)" is true of the atoms charged, not of `icarry`. (Run 1 found the like
  for rule 18s.) Dated line in vectors-2.md.
- C1's order as the checks now read it: C4 before C5. A clock step's slice finds the fee pots
  with that step's interest already in them (`check2::queue_step` and the fuzz's own shadow
  both assumed "the pool as the block found it"; with nothing owed the two are the same).
- M4 (b) binds only when much is owed already (over about 8% of the reserve): under that the
  creation margin (a) asks more.
- A `payBack` whose target is met raises a little more than the target (the sale stops at the
  least base that reaches it): all that was raised repays, up to the debt; only what is over
  the DEBT stays in the margin row.

**The streams** (`tests/fuzz2.rs`): a sixth flavour with BORROW and COVER open, over the old
actions and `cover`, `payBack`, and a borrower taking back all the collateral its line lets go.
4,500 actions: 86 takes that borrowed, 310 cover steps, 13 K6 losses, 33 `payBack`s that
repaid, every invariant of `check`, `check2` and the shadow held. It found the three things
above that are about transfers, the slice and the pots.

With a fault planted the same streams report (`the_streams_find_each_planted_fault`): `SD`
lowered by `r` (I1), a cover step from a SPOT row (the model's own `fault: spot`), the reward
from the pool's row (I10), a cover that does not count the rows first (I9), cover steps after
the legs (I14), the average not moved by a cover (C2). They report NOTHING for nine faults
that put one allowed-looking figure in the place of another, 27,000 actions each: shares after
`SD` was raised, interest at the rate after the step, a penalty on `payBack`, (b) at the
reference, `toSpot` by the creation test, the loss from OWED, the oldest covered first, K1
without its limit, K1 covering the sender's own. The vector families (and `tests/k2.rs` for
the last) hold those; the streams' invariants do not, and the report says so.

### 2d whole: covers, K1 before a trade, the loss

Families (each a script of `src/scenarios2.rs`; 150 vectors in all, `ex-vec coverage`: 0 not
covered; K1 to K6, rule 14 and `cover`'s four refusals are now looked for):

| family | vectors | planted fault, seen red by `ex-vec faults` |
|---|---|---|
| `cover-step` | `cover-step-tenth` (10 steps: 1, 8, 1, then `nothing to cover`), `cover-step-minimum`, `cover-step-whole` (the excess of 60 quote goes back to the margin row) | the average not moved by the cover: 3 of its family |
| `cover-penalty` | `cover-penalty-own` (a person covering their own position) | the reward paid out of the pool's row |
| `cover-order` | `cover-order-weakest` (quote before base, not the oldest; `max`; `bad number`, `no market`; M1 first: a stranger's deposit makes it `nothing to cover`) | the oldest covered first; a cover that does not count the rows first |
| `cover-before` | `cover-before-enter`, `cover-before-take` (two steps before the legs; the sender's own passed over; a resting order covers nobody; a refused take undoes K1's covers), `cover-before-k2` (`modelOnly`, built 63: K2 and K2a both end a sale at the lend bid, `stopped = 2`) | cover steps after the legs (3 of 3); K1 without its limit; K1 covering the sender's own |
| `loss` | `loss-pot-then-reserve` (six blocks of the borrower's own selling, then 19 cover steps; the last books 72,604,858) | the loss taken from the reserve before the pot |
| `wall` | `wall-cover-step` | a cover step taking from a SPOT row |

`LOST` (K6's third stage) and "the loss taken from `OWED`" are held by a hand test on a state set
by hand (`a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost`): no script brings a
reserve to its floor with debt still owed, and nothing is owed to lenders before 2e. That fault
stays `later:loss` for a vector. New planted faults: `LossReserveFirst`, `InterestWholeGap`
(family `interest`), `LineAtPool` (held by `tests/adv.rs`).

What the vectors showed that the text does not say:

- A long that the pool's fall put 4% outside its line needs TEN cover steps to be inside again
  and has two thirds of its debt covered (`cover-step-tenth`): a step of a tenth sells the
  collateral at the fallen price with fee and penalty, so the margin grows by about 0.6% a step.
- A cover's own sale moves the price for the next look: covering a long (base sold) carried the
  average down far enough to put a short at its line back inside (`cover-order-weakest` is
  written so that it does not).
- A refused action undoes the cover steps K1 made before it (`cover-before-take`'s last step;
  NOT DECIDED whether they should stand: actions-2.md K2, the run 3 line).
- A refused action also undoes its clock step: interest is booked only by an accepted action
  (found by `adv-weakest`: hourly refused borrows left a parked position inside for ever).

### The adversarial reports of 2c and 2d (`tests/adv.rs`, on K2 + K2a)

Pool 100,000,000 a side, fee 1,000 ppm, defaults of actions-2.md P. Worth is at the price
outside (1). Each promise is asserted, and `each_promise_fails_with_its_fault` sees each fail
with a fault planted (ten faults; listed in the test).

**adv-drain.** The debt limit holds: with one long owing 10% the most another can borrow brings
`SD` to exactly half of `R`. The founder then asks for all his shares: `R >= SD` after every
slice (least room 34.1% of `R`; 25.9% with an arbitrageur), K6 booked 0, nothing unpaid. But the
shrinking pool puts the borrowers outside and they are covered into it. Nobody else trading for
20 days: 63 cover steps, the founder and the large borrower together +15,734,721, the honest
long (collateral five times her debt) -15,841,096, the keeper +106,374. With an arbitrageur
after every cover: 22 steps, founder and borrower -642,366, the long -1,022,254, the arbitrageur
+1,647,733. Avoidable by her: yes, by `payBack` while the queue pays out (5% a day, in event 12).

**adv-weakest** (D25). `protect_weakest` OFF (the default): a borrow of 25% of the reserve above
a long at her line is accepted and puts her far outside (`z` falls from 80 to 55 millions: her
line asked collateral 1.65 times the debt before it and asks 3.5 times after). 16 cover steps: she loses 3,217,726
of a position owing 20,000,000. The attacker's second account covers her and he buys the pool
back in the same block: he +3,131,849 (pool members +85,876). If an arbitrageur gets the buy
instead: attacker -15,530, arbitrageur +3,147,379; she loses the same. If the attacker holds the
pool's shares: +3,217,725. I8 holds throughout (nothing unpaid). `protect_weakest` ON: that
borrow is `over the margin limit`. But then a position of the least debt (12,012 quote) parked
at its line makes EVERY borrow of that token `over the margin limit`, the least debt included,
until interest puts it outside: 26 hours with a poke an hour (for ever with no accepted action),
at a cost to the parker of 28 atoms. The owner's choice (D25) is between these two.

**adv-cover-grief.** A push inside one block covers nothing (the trigger is the average) and
costs the pusher 5,133. A self-cover costs exactly `sold + fee + pen - reward` of collateral
(1,021 more than `payBack` of the same amount: `pen - reward`). Seven dust positions at their
line: a taker's 4 trades carried them, at most 2 cover steps and 6 transfers an action, 14
forced transfers in all; the griefers paid 247 (17.6 a forced transfer), the taker gained 40.
A push HELD across blocks (the pusher sells to the band's edge in every 6 s block): with nobody
else trading the average reaches a long with 0.1%, 1%, 3% spare collateral after 3, 17, 48
blocks; one cover step of her; he then buys the pool back: he +343,927 / +373,747 / +440,584,
she -374,424 / -405,027 / -473,595. With an arbitrageur first in every block she is covered all the same
(the average takes the pool as the block LEFT it, and his sale is the last action): she
-3,003,188 to -3,460,697 over 300 blocks, but he pays 256 to 299 millions for it.

**adv-clock.** The band ended every push (I14). Dragging the average 5% down in 100 blocks of
6 s costs the pusher 765,789 with nobody else trading (153,782 a percent, all fees to the pool)
and 15,596,520 with an arbitrageur first in each block (3,132,020 a percent). Long gaps are
cheap: 3 blocks 600 s apart drag it 9.27% for 23,529 (2,537 a percent) alone, 584,153 against
an arbitrageur who trades only once a block; 3 blocks an hour apart: 14.23% for 25,174.

**adv-gap.** One hour of interest is the most a step charges. A month with one poke at its end
charged 28 where hourly pokes charged 2,443 (5% of the reserve owed, the rate at its floor), and
114 where they charged 8,913,770 (20% owed: over the target the rate climbs to its ceiling,
500% a year, in four days). Gains: whoever owes; loses: the pool's members; avoidable by one
poke an hour by anybody.

**adv-deposit.** A stranger's 2,000,000 of the owed token into a margin row just before a cover:
the cover's look counts it, it repays (her debt -1,999,999), the cover is `nothing to cover`.
The stranger loses all of it; the keeper is not paid a reward of 1,021 he had not earned. One
atom into each of 12 margin rows: the owners' next `toMargin` sends at most 2 transfers (bound
3) and they are 12 atoms richer. (12 rows, not 10,000: no action reads another account's row.)

**adv-backlog.** 60 longs owing 40% of the reserve between them, 0% to 15% over their lines;
the price outside falls 30% in 33 minutes; an arbitrageur trades in every block. Blocks of 6 s,
covers by K1 alone: 204 cover steps, never more than 1 position outside, none longer than 6 s,
K6 booked 0. With a keeper: 166 steps. Blocks of 60 s: all 60 outside at once, the longest
3,060 s, 297,688 would have been unpaid at the worst moment, K6 booked 0 in the end. Blocks of
600 s: 390,515 at the worst moment, K6 booked 0.

### The walk: K1 as written does not keep up with a walked pool (STOP, measured, not decided)

The residual of the K2a tables, measured (`adv_walk_residual`): longs at their line, no lend
level, and one seller who sells to the band's edge in each of 12 blocks, then buys the pool
back. Figures: K6 booked / what the borrowers lost / what the walker gained (the table is the test's
own output, run of 2026-12-18).

| setting | as written | covers 8 an action | steps of 25% | whole steps | band 2.5% | margin 1.10 | one keeper | an arbitrageur first in every block |
|---|---|---|---|---|---|---|---|---|
| 1 long owing 10M, blocks 6 s | 0 / 241,092 / +227,224 | 0 / 241,092 / +227,224 | 0 / 206,556 / +193,273 | 0 / 1,756,322 / +1,721,974 | 0 / 38,275 / +31,879 | 0 / 149,588 / +137,890 | 0 / 241,092 / +227,224 | 0 / 241,092 / -1,658,378 |
| 1 long owing 10M, blocks 60 s | 0 / 675,435 / +651,128 | 0 / 675,435 / +651,128 | 0 / 564,680 / +541,320 | 0 / 1,756,323 / +1,717,110 | 0 / 196,340 / +183,010 | 0 / 557,985 / +535,331 | 0 / 675,435 / +651,128 | 0 / 675,435 / -4,153,019 |
| 1 long owing 10M, blocks 600 s | 237,186 / 3,055,336 / +3,304,531 | 8,236 / 3,055,336 / +2,991,192 | 20,941 / 3,055,336 / +3,007,939 | 0 / 1,135,717 / +1,066,205 | 0 / 1,484,143 / +1,441,840 | 28,178 / 3,611,571 / +3,572,503 | 25,998 / 3,055,336 / +3,012,576 | 0 / 3,017,869 / -19,630,740 |
| 1 long owing 40M, blocks 6 s | 0 / 400,229 / +382,780 | 0 / 400,229 / +382,780 | 0 / 1,756,557 / +1,721,974 | 0 / 31,636,489 / +31,482,311 | 0 / 285,001 / +270,536 | 0 / 400,229 / +382,780 | 0 / 400,229 / +382,780 | 0 / 400,229 / -4,983,716 |
| 1 long owing 40M, blocks 60 s | 0 / 2,200,229 / +2,157,949 | 0 / 2,200,229 / +2,157,949 | 0 / 1,136,035 / +1,097,388 | 0 / 26,871,416 / +26,718,085 | 0 / 175,672 / +158,875 | 0 / 2,200,229 / +2,157,949 | 0 / 2,200,229 / +2,157,949 | 0 / 2,200,229 / -7,727,837 |
| 1 long owing 40M, blocks 600 s | 0 / 21,181,304 / +21,036,137 | 0 / 21,181,304 / +21,036,137 | 0 / 19,292,427 / +19,150,256 | 0 / 26,871,513 / +26,681,379 | 0 / 5,366,573 / +5,294,708 | 0 / 18,651,814 / +18,513,988 | 0 / 21,181,304 / +21,036,137 | 0 / 21,181,304 / -33,389,925 |
| 20 longs owing 40M, blocks 6 s | 0 / 54,220 / +45,330 | 0 / 143,988 / +132,460 | 0 / 162,395 / +150,307 | 0 / 1,229,583 / +1,200,801 | 0 / 21,663 / +16,212 | 0 / 54,220 / +45,330 | 0 / 54,220 / +45,330 | 0 / 54,220 / -1,081,375 |
| 20 longs owing 40M, blocks 60 s | 0 / 477,897 / +456,040 | 0 / 727,052 / +702,029 | 0 / 1,293,487 / +1,260,929 | 0 / 19,929,271 / +19,807,454 | 0 / 108,806 / +97,685 | 0 / 441,571 / +420,324 | 0 / 477,897 / +456,040 | 0 / 457,342 / -3,697,580 |
| 20 longs owing 40M, blocks 600 s | 0 / 40,875,828 / +40,662,137 | 0 / 27,600,096 / +27,430,802 | 0 / 33,244,639 / +33,056,174 | 774,879 / 43,903,644 / +45,236,713 | 0 / 5,845,050 / +5,770,639 | 0 / 37,452,614 / +37,249,552 | 0 / 25,839,096 / +25,666,580 | 0 / 33,312,112 / -16,817,613 |

Two things, and they are not the same size:

1. **The pool's loss (K6).** As written it appears in one setting of nine: one long owing 10% of
   the reserve, the walker's blocks 600 s apart, nobody else trading for two hours: 237,186, or
   2.37% of what was owed. K1 covers two steps of a tenth an action while the walker takes the
   pool 5% down an action; the position stood outside for 4,200 s. No count of K1 closes it
   (8 an action: 8,236; a keeper: 25,998; steps of 25%: 20,941); whole steps close it here and
   open it with twenty positions (774,879). A band of 2.5% (`speed_ppm` 25,000) leaves 0 in all
   nine. An arbitrageur in every block leaves 0 in all nine.
2. **The borrowers' loss.** In every setting the covers sell the borrowers' collateral into the
   walked pool and the walker buys it back: he takes between 45,330 (72 s of walking) and
   40,662,137 (two hours: all the equity the twenty longs had). No candidate closes this; the
   band of 2.5% cuts it by 1.4 to 12.5 times. What stands against it is not a rule: with an arbitrageur first in every block
   the walker loses in all nine settings, 1,081,375 to 33,389,925, between half of and twenty
   times what the borrowers lose. The borrowers lose the same either way, because the average
   takes the pool as the block left it and the walker's sale is its last action.

Not decided here: whether K1's purpose includes a market nobody arbitrages for minutes; whether
the band should be narrower; whether a cover step should have a worst price (it has none: K4).

### Contract upkeep (run 3)

The readings of "What the engine decides where the text did not" (run 2, above) are now dated
"A2 2026-12-18 (run 3)" lines at the rules, each with the vector or test that holds it:

| reading | where it is written now | held by |
|---|---|---|
| K6 with dust collateral; the order pot, reserve, `LOST` | actions-2.md K6 | `loss-pot-then-reserve`; the hand test of `LOST` |
| K1 right before the first leg; before an entry's conversion; a refused action undoes its covers and its clock step | actions-2.md K1 | `cover-before-take`, `cover-before-enter` |
| a look may debit the looked-at margin row | actions-2.md I10 and M1 | `cover-order-weakest`, `wall-cover-step`, `adv-deposit` |
| the `data.w` words (`payBack` uses stage 1's `"pay"`; no new value) | actions-2.md K4; service-2.schema | every cover and `payBack` vector (transfers are compared) |
| `LOST[t]` in no event and no query | actions-2.md K6; service-2.schema at `DebtPool` (proposed `lost`, not in the model's answer) | nothing: a proposal |
| M3's "up to one atom" | actions-2.md M3 (run 2) and I8 | `tests/common/world.rs` `short` (what is unpaid is counted less one atom a position) |
| the walk | actions-2.md K1 (3) | `adv_walk_residual` |

**A query should carry `LOST`.** I1' subtracts it, event 15 gives only `L`, and what of `L` the
pot and the reserve paid can be worked out only by a picture that held both before the step.
A picture that loads after a loss cannot check the pool's row at all. The model does not answer
it yet (the answer's shape is the schema's to decide).

Still only here, not in the contract: 9m's step 5 is tested on the figures after the transfers;
an order's `lend_orders` count falls when the order goes, not when its generation closes; a
cover step is on the tape as a trade with no account (event 3 right after its 13).

## Stage 2, run 4 (package A2b, 2026-12-18)

### The merge with the exchange (claude/exchange at 957be8f0c2), before anything of run 4

Stage 1 changed under stage 2 (H2 at the top of this file; exchange commit 434d989069): no
`report`, no E8, no event 5, and `t` in the `data` of a trade's transfers. The merge keeps the
exchange's stage 1 as it is and stage 2 as run 3 left it.

- **The clash was formatting.** Git reported 27 conflicts in 5 files (`src/model.rs`,
  `src/vector.rs`, `tests/common/picture.rs`, `tests/fuzz.rs`, `tests/live.rs`): run 3 had put
  the crate in rustfmt's default style and the exchange edits the old long lines. With the
  common ancestor and the exchange's side formatted the same way, a three-way merge of each
  file leaves TWO real conflicts, both in `src/model.rs`, both "each side added a line": the
  taker's pocket of a margin take (`pocket2`) beside the trade's `t` in `pay_legs`; and
  `Data::trade` beside the `pub(crate)` run 2 gave `Data::order`. The crate is in rustfmt's
  default style after the merge; the exchange's copies of these files are not, so the next
  merge either way meets the same clash unless the exchange formats them or takes this branch.
- **What stage 2 lost:** `vector2.rs` gave event 5 its place in the fixed order; that arm is
  gone (no event has the number; the order's other places stand).
- **Stage 1's vector files** (77 `.vec.json`) come out of `ex-vec gen` BYTE-EQUAL to the
  exchange's at 957be8f0c2 (`git diff origin/claude/exchange -- vectors` shows only stage 2's
  own `README.md` lines and `clock-functions.txt`).
- **Stage 2's vector files:** 71 of 74 changed, in two ways only and in one note: 775
  `balanceChanged` events are gone, and the `fill`, `pay` and `enter` transfers of an action
  that traded through stage 1's legs carry `t` (163 `fill`, 163 `pay`, 12 `enter`). The three
  that did not change move no token (`open-bits-each`, `open-bits-missing-part`,
  `params-bad-each`). `m-take-from-margin`'s note lost its "(no event 5)".
- **Not decided, not built: `t` on stage 2's own sales.** Stage 1 says every transfer of a
  trade names it. A cover step's legs (`w = cover`, 45 transfers in the vectors) and the
  collateral `payBack` sells (`w = pay`, 6 transfers) carry no `t`, though each has a `traded`
  with its own seq (the model numbers a cover's trade before the take it precedes). Shapes:
  (1) each sale's transfers name its own `traded` (the legs, and for a cover also the penalty,
  the reward and the repayment, or only the legs: the text would have to say which transfers
  are "of the trade"); costs one field on up to `covers_per_action * (Lc + 6)` transfers an
  action, and changes every cover and `payBack` vector; (2) only the legs that move the two
  traded tokens name it, the penalty, reward and repayment do not (the history shows a cover
  as a sale and three separate lines); (3) nothing, as now: the history cannot tell two cover
  steps of one action apart except by order. The model stays at (3) until the text says.
- **live-2.md** has two rows that leaned on event 5 (`me.spot` after a cover; "every transfer
  is in an action that sends the person 4, 5, 10, 11 or 14"). The second is now false for the
  reward of a cover of a stranger's position: no personal event of `ex` reaches the sender.
  Written there as a dated line; nothing in the model depends on it.


### (i) K1 does not pass over the sender's own position (candidate B is a rule)

`src/debt.rs` `k1(mk, taking)`. Before an action's own TAKING legs (a take, a margin take, a
`placeLimit` that takes, an `enterPool` that converts) K1 covers the weakest position that is
outside its line whoever owns it. The reward of a cover of one's own position comes back to
one's SPOT row; the pot's half of the penalty does not (K5 as it was: `cover-penalty-own`).

**A reading.** The coordinator's line says "K1 runs only before an action's own TAKING legs,
so paying back or adding collateral is never preceded by a cover of one's own position".
Rule 15 (`payBack`) lists K1. The model keeps K1 in rule 15 and there, and only there, still
skips the sender's own position: a person paying back covers strangers as before and is
never covered themselves first. The other reading is "rule 15 runs no K1": then `payBack`
stops covering strangers too. Not taken: it removes covers nobody asked to remove. Adding
collateral (`toMargin`, `credit`) never ran K1.

**Planted faults.** `K1PassesOwn` (family `cover-before`): the rule before run 4.
`PayBackCoversOwn` (family `payback`): `payBack` covers the sender's own position too.
`K1CoversOwn` is gone (it was candidate B as a fault; B is the rule).

**The walker again** (`tests/k2.rs`, `the_walkers_own_position`; the band is still 5% here):
Mallory is the only borrower, a long of 10,000,000 quote at her line, no lend level anywhere.
She sells to the band's edge in each block, blocks 600 s apart, nobody else trades. Then a
keeper covers what is left and the pool is traded back to the price outside (by her when
nobody else trades). All figures in quote atoms.

| rules | blocks | her own covers | keeper's covers after | pool's price when she stopped | worst unpaid | K6 booked | walker, nobody else trades | walker, with an arbitrageur | pool |
|---|---|---|---|---|---|---|---|---|---|
| B planted off (run 3's rules) | 3 | 0 | 6 | 89.0% | 0 | 0 | -27,466 | -1,207,973 | +24,697 |
| the rules (A and B) | 3 | 4 | 0 | 82.9% | 0 | 0 | -20,773 | -896,833 | +20,773 |
| B planted off | 6 | 0 | 27 | 80.8% | 582,122 | 582,276 | +665,484 | -4,207,136 | -671,939 |
| the rules | 6 | 10 | 3 | 70.1% | 0 | 0 | -43,345 | -3,606,927 | +42,665 |
| B planted off | 10 | 0 | 17 | 70.9% | 1,674,537 | 1,674,538 | +2,146,052 | -6,026,767 | -2,152,409 |
| the rules | 10 | 18 | 21 | 58.6% | 179,653 | 179,755 | +170,178 | -8,005,017 | -171,312 |

Read: B closes the walk of 3 and of 6 blocks and cuts the 10-block one to a ninth; it does
not close it. With B the pool's price ends LOWER (58.6% against 70.9% after 10 blocks): her
own covers sell her collateral into the pool with no band. What is left after 10 blocks is
the walk of K1 (3), which the band's width decides (piece (ii)).

**The blind route again** (`the_weakest_is_the_takers_own_and_out_of_reach`: Mallory, the
weakest, outside her line and reaching no lend level, sells 21,000,000 base).

| rules | K1 covers first | sold | stopped | unpaid after the sale | K6 booked | Mallory, nobody else trades | with an arbitrageur |
|---|---|---|---|---|---|---|---|
| K2 alone (K2a and B planted off) | 0 | 21,000,000 | 0 | 1,384,106 | 1,364,259 | +2,245,570 | -427,109 |
| A alone (B planted off) | 0 | 491,887 | 2 | 0 | 0 | -4,419 | -6,487 |
| B alone (K2a planted off) | 1 | 190,680 | 2 | 0 | 0 | -1,154 | -3,071 |
| the rules (A and B) | 1 | 190,680 | 2 | 0 | 0 | -1,154 | -3,071 |

On this route A adds nothing to B (the same run to the atom, asserted): her own sale covers
her one step, she is inside and reaches the bid again, and K2's first sentence ends the sale
there. A still closes what B does not: a weakest that is still outside after K1's two steps.

**Vectors that changed, and why** (4 of 151; the rest are byte-equal):

| vector | what changed | why |
|---|---|---|
| `cover-before-take` | bob's own take of 1,000 base now has `covers` 2 (was 0), with its events 13, 3, 10 and transfers; the steps after it follow | the rule itself |
| `cover-before-k2` | bob's own sale from SPOT now has `covers` 1 and K2 ends it at the bid (was: no cover, K2a ended it); alice's buy after it covers nobody (was 1) | the rule; K2a is no longer shown by this vector (one step puts bob inside); K2a stays held by `tests/k2.rs` |
| `loss-pot-then-reserve` | the script: carol (not bob) sells to the band's edge for six blocks, on a market whose band is set to 5% in the vector's config; K6 books 32,616,859 | the old script built its loss on "bob's own sales never cover him", which is no longer so; the new one builds it on the walk K1 (3) describes, and names the band so that the default's change (ii) does not move it |
| `payback-outside-and-band` | the note only | it gave "K1 passes over the sender's own position" as the reason; the reason is now rule 15's own |

**The streams** (`streams_of_takers`, 60 seeds of 40 steps here; the 300-seed run is for
another machine: `K2_SEEDS=300`). They do not separate A alone from A and B, as in run 3.

| rules | borrows and payBacks in the stream | streams with something unpaid | worst | K6 booked | takes of a lendable level that left the weakest outside |
|---|---|---|---|---|---|
| the rules (A and B) | no | 1 of 60 | 68,935 | 0 | 0 |
| B planted off (A alone) | no | 1 | 68,935 | 0 | 0 |
| K2a and B planted off | no | 4 | 2,079,356 | 0 | 8 |
| K2, K2a and B planted off | no | 48 | 7,853,479 | 15,949,359 | 91 |
| the rules (A and B) | yes | 1 | 8,873 | 0 | 0 |
| B planted off (A alone) | yes | 1 | 8,875 | 0 | 0 |
| K2a and B planted off | yes | 1 | 8,875 | 0 | 1 |
| K2, K2a and B planted off | yes | 37 | 6,265,889 | 5,730,405 | 96 |

**Fault to red, piece (i).**

| planted fault | what goes red |
|---|---|
| `K1PassesOwn` (the rule before run 4) | vectors `cover-before-take`, `cover-before-k2`; `tests/k2.rs` `the_walkers_own_position` (her own covers 4 / 10 / 18 become 0, worst unpaid 0 / 0 / 179,653 becomes 0 / 582,122 / 1,674,537: the test runs the engine both ways and pins both) and `the_weakest_is_the_takers_own_and_out_of_reach` (covers first 1 becomes 0, sold 190,680 becomes 491,887) |
| `PayBackCoversOwn` | vector `payback-outside-and-band` (a cover step of bob comes before his own `payBack`) |

### A defect of (i) as first committed, found by the streams, fixed

Commit f6e65a21d8 made K1 cover the sender's own position, and a margin take (rule 9m) still
wrote back the position it had read BEFORE its legs (K1 runs with the first leg): the cover's
change of the sender's own position was overwritten, and `held` no longer agreed with the
margin rows. The suite passed on that commit; `tests/fuzz2.rs` found it once the band's
default changed the streams (seed 11, flavour 5, step 1317: "I9: after a cover looked at alice
in market 2 its margin row holds 117 of token 3, counted 155"). Fixed in `stage2.rs`
`take_margin`: after the legs the position is read again as K1's covers left it. Planted fault
`OwnCoverOverwritten` (family `cover-before`), vector `cover-before-own-margin` (bob, outside
his line, sells from his margin account: one cover step of his own position first, then his
own legs on the position as the cover left it).

Two things B brings to a margin take, as the text stands (neither is changed here):

- 9m's step 5 says new debt is "`ds[t]` higher than BEFORE THE ACTION". Built to the letter:
  the debt shares before K1. So a position K1 covered a tenth of in this action may borrow
  that tenth back in the same take under the LINE (M3: it must end inside) and not under the
  creation test (M4). It can never end owing more than before the action, nor outside its
  line. The other shape, "higher than after K1's covers", puts every such borrow under M4;
  it is one line in `take_margin` (`had` read after the legs). Not decided by the text,
  because the text was written when K1 passed over the sender.
- A holder outside his line who sells ALL he holds from the margin account: K1 sells a part
  of it first (the cover step), so his own sale of the full amount now pays more than he
  holds, and the rest is a BORROW of the token he sells (step 3): refused unless borrowing is
  open and the creation test holds for it, and a small debt in the other token if it does.
  MEASURED (`tests/k2.rs` `selling_all_she_holds_from_outside_her_line`; a long owing
  1,001,005 quote, a day's interest outside her line, pool of 1,000,000,000 a side; she sells
  all the base her account holds less its fee): before B the sale repaid all she owed and
  left her 56,993 quote. With B: one cover step of her own position, then her sale borrows
  100,313 BASE; she ends owing 100,313 base against 156,881 quote, a short she did not ask
  for (worth about 425 less, the penalty and the fees, and a buy-back to come). Nothing built
  for it; the page would have to size "sell all" after the cover, or the rule would have to
  cut the take to what is held. Said to the owner in the run's report.

### (ii) The band's default is 2.5% a block (`speed_ppm` 25,000)

`src/params.rs`. **A reading:** "a market where borrowing is open has `speed_ppm` 25,000 as
its default" is built as ONE default for every market (the defaults a new market copies), not
a second default that applies when BORROW is open: a market's parameters are fixed at its
creation and BORROW is a switch of the whole service that may open later. The tie of the
margin to the speed limit holds with room: (1,055,000 - 1,000,000) * 10 = 550,000 against
25,000 * 11 = 275,000.

**The nine walk settings again, with the default** (`tests/adv.rs` `adv_walk_residual`; the
rules as they are, A and B; mal sells to the band's edge in each of 12 blocks, nobody else
trades until he buys the pool back). K6 booked: 0 in all nine, ASSERTED (`walk_as_written`;
with the band measured from the pool's own price planted, the first setting books 6,792,475).

| positions | blocks apart | cover steps | K6 booked | worst unpaid on the way | the borrowers | the walker | the pool | the walker against an arbitrageur |
|---|---|---|---|---|---|---|---|---|
| 1 long owing 10,000,000 | 6 s | 1 | 0 | 0 | -38,275 | +31,879 | +6,396 | -656,679 |
| | 60 s | 3 | 0 | 0 | -196,340 | +183,010 | +13,330 | -1,152,850 |
| | 600 s | 13 | 0 | 0 | -1,484,143 | +1,441,840 | +42,303 | -5,297,953 |
| 1 long owing 40,000,000 | 6 s | 1 | 0 | 0 | -285,001 | +270,536 | +14,465 | -2,374,175 |
| | 60 s | 1 | 0 | 0 | -175,672 | +158,875 | +16,797 | -2,803,272 |
| | 600 s | 5 | 0 | 0 | -5,366,573 | +5,294,708 | +71,865 | -8,902,464 |
| 20 longs owing 40,000,000 | 6 s | 3 | 0 | 0 | -21,663 | +16,212 | +5,435 | -297,008 |
| | 60 s | 9 | 0 | 0 | -108,806 | +97,685 | +11,106 | -896,876 |
| | 600 s | 84 | 0 | 145,372 | -5,845,050 | +5,770,639 | +67,238 | -5,409,205 |

Read: no loss is booked in any of the nine. In ONE of them (20 longs, blocks of 600 s)
145,372 was unpaid at the worst moment on the way (0.36% of what was owed) and the later
covers paid it. What the band does not touch is the BORROWERS' loss: with blocks of 600 s the
walker takes 13% to 15% of what they owe (1.48M of 10M, 5.37M and 5.85M of 40M) while nobody
else trades; against an arbitrageur he loses in all nine. That loss is what candidate (ii)
"a cover step has a worst price" is measured against, next.

**The walker's own position at the default band** (`tests/k2.rs`; blocks 600 s apart; 20
blocks at 2.5% is the distance of 10 at 5%). Pinned both ways.

| rules | blocks | her own covers | keeper's covers after | pool's price when she stopped | worst unpaid | K6 booked | walker, nobody else trades | walker, with an arbitrageur | pool |
|---|---|---|---|---|---|---|---|---|---|
| B planted off | 3 | 0 | 2 | 94.4% | 0 | 0 | -11,818 | -241,743 | +10,792 |
| the rules | 3 | 2 | 0 | 90.8% | 0 | 0 | -10,664 | -237,034 | +10,664 |
| B planted off | 6 | 0 | 7 | 90.0% | 0 | 0 | -28,183 | -1,213,862 | +25,114 |
| the rules | 6 | 5 | 0 | 82.6% | 0 | 0 | -21,519 | -926,714 | +21,519 |
| B planted off | 10 | 0 | 39 | 84.4% | 180,460 | 180,630 | +164,910 | -3,782,219 | -171,408 |
| the rules | 10 | 9 | 0 | 74.0% | 0 | 0 | -33,909 | -2,288,632 | +33,909 |
| B planted off | 20 | 0 | 18 | 71.9% | 1,565,227 | 1,565,415 | +1,988,994 | -5,794,326 | -1,995,419 |
| the rules | 20 | 26 | 4 | 58.3% | 0 | 0 | -61,807 | -7,533,290 | +61,617 |

With A, B and the band of 2.5% the walker of her own position leaves nothing unpaid at 3, 6,
10 or 20 blocks. The blind route is unchanged by the band (its sale ends at a level, which
the band does not bound): 190,680 sold, nothing unpaid, she loses 1,154.

**The streams at the default band** (60 seeds of 40 steps): the rules and A alone leave
nothing unpaid in any stream, with or without borrows (at 5% it was 1 stream of 60, worst
68,935 and 8,873); K2 alone 3 streams (worst 1,515,948) and 0; none of the three 42 and 29
streams (worst 7,258,579 and 5,640,217; K6 booked 9,295,399 and 5,228,773).

**Vectors.** The parameter's value is printed in every stage 2 file with a market (71 files
changed for that). Outcomes changed in these, and why:

| vector | what | why |
|---|---|---|
| `band-edge` | the edge is 12,270,403 base bought, 12,739,366 sold (was 24,099,927 and 25,978,351) | 9b at the default; `tests/hand2.rs` works both out again with its own arithmetic |
| `band-level-beyond`, `band-beyond-toward`, `band-follows-average`, `band-enter-and-order`, `clock-gaps`, `payback-outside-and-band` | the pool legs end at 2.5% | the band itself; notes say 2.5% where they named 5% |
| `creation-pool-alone` | dave sells 10,000,000 (2% down), not 20,000,000 (4%); bob's edge is 3,507,351 | the old push is cut by the band; M4 (b) still binds (`CreationAtReference` is caught by it) |
| `params-bad-each` | the refused maintenance margin is 1,027,499 (was 1,054,999) | the defaults no longer stand on the tie |
| `cover-step-tenth`, `cover-step-minimum`, `cover-step-whole`, `cover-penalty-own`, `wall-cover-step`, `cover-before-take`, `borrow-flip` | steps UNCHANGED; `config.params` sets `speedPpm` 50,000 and the note says so | each has one trade larger than a band of 2.5% lets the pool take (a push of 2% or 4% of the pool); the band is not what they pin |
| `cover-before-own-margin` | new | the fix above |

**Tests that changed with the default.** `streams_of_takers`: "with K2 and K2a both planted
off, most streams end with something unpaid" is now "over a third" (42 and 29 of 60 at 2.5%;
the rules: 0 and 0). `the_taker_eats_the_committed_depth`: "millions
unpaid without K2" is over 3.5M (least case 3,776,369) where it was over 4M; the pool's loss
over 4.5M where it was over 5M. `own_cover` (adv-cover-grief): the position owes 10% of the
reserve, not 20%, so that `payBack` of what one cover step raised is not cut by the band; the
test now asserts the two are of the same amount (with the old size the comparison had become
empty: the planted penalty on `payBack` no longer turned it red).

**Fault -> red, for what (ii) and the fix added.**

| planted | turns red |
|---|---|
| `OwnCoverOverwritten` (a margin take writes back the position it read before K1) | vector `cover-before-own-margin`; `tests/fuzz2.rs` `the_streams_keep_every_invariant` (I9, seed 11) |
| `K1PassesOwn` (the rule before run 4) | `tests/k2.rs` `selling_all_she_holds_from_outside_her_line` (the rules' figures become the old ones), `the_walkers_own_position` (her own covers 0; the pinned rows) |
| `RefFromPool` (the band measured from the pool's own price) | `tests/adv.rs` `walk_as_written` ("K6 books 0 in the walk": 6,792,475 booked), through `each_promise_fails_with_its_fault` |
| `PayBackPenalty` | `own_cover` in `each_promise_fails_with_its_fault` (it had stopped turning red at the band of 2.5%: the payBack was cut by the band and the two sides were of unequal amounts; the scenario is resized and the amounts asserted equal) |
| `CreationAtReference` | vector `creation-pool-alone` (still, with the smaller push) |

`ex-vec faults` after (ii): exit 0; 129 caught, 11 with no family (held by the crate's tests),
1 waits for its family, 0 still pass. `ex-vec check`: 152 vectors, 0 failed. Suite (logged):
99 tests pass, 111.8 s.

### (ii) The candidate "a cover step has a worst price": MEASURED, NOT ADOPTED

Behind the model's switch `s2.cover_worst` (`src/stage2.rs` `CoverWorst`; `Off` is the
contract and the default; no vector and no planted fault knows the switch). Three shapes were
measured, because the first numbers showed where the candidate as worded leaks:

| shape | what bounds a cover step's legs | the average |
|---|---|---|
| as written | nothing (K4) | the cover carries it (D28) |
| "edge, carried" (the candidate as worded) | the band's edge from the average as it stands when the step begins; a level beyond the edge is not taken; a step that can sell nothing is not made and waits | carried, so the NEXT step's edge lies lower |
| "edge, opening" (the brief's example) | the band's edge from the average as the block's clock step left it: one floor for all covers of a block | carried |
| "like a trade" (suggested by the numbers) | the same edge as any trade's (9b's price bound) | NOT carried: a cover moves the pool and not the average |

Why the third: with D28 a cover moves the average it is measured from. A bound taken from
that average is a bound on ONE step; and a carried average also makes every other long read
weaker at once (the line, M3, is read at the average), which is what turns a sweep of covers
into a cascade. The opening shape fixes the floor inside a block but keeps both effects
between blocks.

`tests/adv.rs` `adv_cover_worst_price` and `adv_cover_worst_price_in_a_fall` print all of it;
the figures are pinned (`WORST_WALKS`, `WORST_WEAKEST`, `WORST_DRAINS`, `WORST_FALLS`).
Quote atoms; the pool is 100,000,000 a side; band 2.5%.

**The nine walk settings: the borrowers' loss.** (A walker sells to the band's edge in each
of 12 blocks, nobody else trades until he buys back. Under a bounded shape his own sale can
find no room after K1's covers and is refused; he then calls `cover` instead.) K6 booked 0 in
all 36 runs; in the end nothing unpaid and nobody outside.

| positions | blocks apart | as written | edge, carried | edge, opening | like a trade |
|---|---|---|---|---|---|
| 1 long owing 10,000,000 | 6 s | 38,275 | 83,317 | 36,935 | 32,701 |
| | 60 s | 196,340 | 149,375 | 140,788 | 77,544 |
| | 600 s | 1,484,143 | 1,474,300 | 1,473,840 | 499,277 |
| 1 long owing 40,000,000 | 6 s | 285,001 | 91,666 | 37,003 | 33,470 |
| | 60 s | 175,672 | 341,358 | 156,782 | 68,297 |
| | 600 s | 5,366,573 | 5,698,390 | 4,506,017 | 782,993 |
| 20 longs owing 40,000,000 | 6 s | 21,663 | 14,849 | 14,849 | 14,680 |
| | 60 s | 108,806 | 69,955 | 69,955 | 40,439 |
| | 600 s | 5,845,050 | 1,511,788 | 1,511,788 | 660,920 |

Worst unpaid on the way: 145,372 in the last setting as written and under both "edge"
shapes; 0 under "like a trade"; 0 in the other eight under every shape.

**adv-weakest** (`protect_weakest` off; ann is long owing 20,000,000 at her line; mal
borrows 25,000,000, a quarter of the reserve, above her; his second account covers her).
Ann's loss, then the attacker's gain. (Cover steps by his second account: 16; 18; 1 to 16;
1 to 12.)

| when he covers; who trades the pool back | as written | edge, carried | edge, opening | like a trade |
|---|---|---|---|---|
| in the block of the borrow; he trades back | 3,217,774; +3,131,517 | 3,255,539; +3,169,008 | 1,267,051; +1,189,983 | 46,900; +1,676 |
| the same; an arbitrageur trades back | 3,217,774; -15,850 | 3,255,539; -15,789 | 1,267,051; -24,824 | 46,900; -24,389 |
| the same; he holds the pool's shares | 3,217,774; +3,217,773 | 3,255,539; +3,255,538 | 1,267,051; +1,267,050 | 46,900; +46,899 |
| in each of 12 blocks 600 s apart; nobody else trades | 3,217,799; +3,131,344 | 3,255,564; +3,168,836 | 3,094,069; +3,008,072 | 1,919,758; +1,840,847 |
| in each of 12 blocks; an arbitrageur in every block | 3,217,774; -15,850 | 3,255,539; -15,789 | 1,793,470; -22,247 | 512,647; -20,517 |

**adv-drain** (mal borrows the most, the founder asks for all his shares, 20 days of slices,
a keeper's cover every 600 s). K6 booked 0 and nothing unpaid under every shape; `R >= SD`
held at every block (least room 34.1% of R; with an arbitrageur 25.9% as written, 25.4%
bounded).

| | as written | edge, carried | edge, opening | like a trade |
|---|---|---|---|---|
| nobody else trades: cover steps | 63 | 149 | 149 | 149 |
| the founder and mal | +15,737,514 | +15,142,007 | +15,147,673 | +15,132,744 |
| ann | -15,843,889 | -15,251,529 | -15,256,773 | -15,242,008 |
| an arbitrageur after every cover: cover steps | 22 | 52 | 52 | 52 |
| the founder and mal | -641,605 | +674,855 | +674,855 | +674,817 |
| ann | -1,022,254 | -995,036 | -995,036 | -995,036 |
| the arbitrageur | +1,646,972 | +304,189 | +304,189 | +304,227 |

A bound a block does nothing against a walk of 2,880 blocks: the drain's loss to ann when
nobody else trades for 20 days is the same with it. With an arbitrageur it moves 1.3M from
him to the pool's members (the covers move the pool less, so there is less to trade back).

**adv-backlog: a real fall** (60 longs owing 40,000,000 between them, each 0% to 15% over
its line; the price outside falls 30% in 33 minutes; an arbitrageur trades in every block;
covers by K1 alone, 2 an action). "Borrowers": their worth in the end against their worth
before, both at the END price (what the fall itself takes from a holder is in neither).

| blocks | shape | cover steps | most outside their line at once (of 60) | longest outside | worst unpaid on the way | K6 booked | unpaid in the end | borrowers | pool | arbitrageur |
|---|---|---|---|---|---|---|---|---|---|---|
| 6 s | as written | 182 | 0 | 0 | 0 | 0 | 0 | +1,313,310 | -2,645,421 | +1,331,330 |
| | edge, carried | 820 | 12 | 654 s | 0 | 0 | 0 | +1,093,980 | -2,640,208 | +1,544,590 |
| | edge, opening | 677 | 60 | 2,406 s | 54,581 | 0 | 0 | +746,205 | -2,453,997 | +1,704,779 |
| | like a trade | 189 | 0 | 0 | 0 | 0 | 0 | +933,738 | -2,609,979 | +1,673,651 |
| 60 s | as written | 201 | 60 | 1,500 s | 0 | 0 | 0 | +997,907 | -2,640,364 | +1,640,337 |
| | edge, carried | 238 | 60 | 1,500 s | 0 | 0 | 0 | +740,815 | -2,208,163 | +1,464,229 |
| | edge, opening | 241 | 60 | 1,980 s | 4,814 | 0 | 0 | +856,719 | -2,474,865 | +1,615,249 |
| | like a trade | 191 | 9 | 420 s | 0 | 0 | 0 | +851,771 | -2,598,515 | +1,743,910 |
| 600 s | as written | 291 | 58 | 2,400 s | 0 | 0 | 0 | -174,493 | -1,425,801 | +1,592,966 |
| | edge, carried | 519 | 58 | 2,400 s | 0 | 0 | 0 | -7,092,110 | +4,801,836 | +2,275,977 |
| | edge, opening | 319 | 58 | 2,400 s | 0 | 0 | 0 | -1,440,519 | -1,490,125 | +2,923,002 |
| | like a trade | 210 | 47 | 2,400 s | 0 | 0 | 0 | +76,950 | -2,556,830 | +2,475,378 |

(Blocks of 6 s are run when `ADV_WORST_6S=1`: four runs of 660 blocks, about a minute. Once
measured with a keeper covering 8 more in every block, before the last edits and not kept in
the test: the same picture; "edge, opening" still had all 60 outside at once and 54,581
unpaid at the worst moment.)

What the trace of the 600 s rows showed (`ADV_TRACE=1` prints the pool, the average, the
price outside and the covers by phase):

- AS WRITTEN a sweep of covers in one block has no floor. After the fall the pool stood at
  0.700, the price outside; the keeper's last sweep (189 steps in one block, each carrying
  the average) left it at 0.550, 21% under the price outside. That is the contract today.
- "Edge, carried": a cover cannot run in a block once a trade has taken the pool to the
  edge (the pool is AT the edge of the average), so during the fall and the trade back only
  K1's two steps a block ran (37 in all, against 102 as written). The last sweep then had
  all 60 to bring inside and, each step lowering the average the next is measured from, went
  to 0.387: 45% under the price outside. Hence the 7.09M.
- "Like a trade": the same sweep stops at the edge (0.688 against 0.700 outside) and the
  rest is covered in the next 5 blocks.

**Read plainly.**

1. The candidate AS WORDED (the band's edge from the average, D28 untouched) does not do
   what it is for. The borrowers' loss in the nine walks is lower in six and HIGHER in three
   (more steps, a penalty on each); the weakest long loses the same 3.2M; and in a real fall
   with blocks of 600 s the borrowers lose 7.09M of 40M owed where they lose 0.17M today.
2. The opening-average shape cuts the weakest long's loss in ONE block (1.27M against 3.22M)
   but a patient attacker has 3.09M after 12 blocks; in the real fall with fast blocks every
   position stood outside its line at once, for up to 40 minutes, and 54,581 (0.14% of what
   was owed) was unpaid at the worst moment. It was paid later; K6 booked nothing.
3. The shape that holds in these numbers is the third (bounded like a trade, no carry). The
   borrowers' loss falls in all nine walks (5.37M to 0.78M and 5.85M to 0.66M at 600 s;
   1.48M to 0.50M); the weakest long loses 46,900 in the block of the borrow against
   3,217,774, 0.51M over two hours with an arbitrageur present, 1.92M over two hours in
   which nobody else trades at all. In the real fall covers keep up at least as well as
   today, nothing was unpaid at any moment looked at and K6 booked nothing.
4. DOES IT TRADE THE BORROWERS' LOSS FOR LENDERS' UNPAID DEBT? Not in anything measured: no
   shape booked a loss in any run of the four reports, and the third shape left nothing
   unpaid on the way either. What it costs instead, measured: in the real fall the borrowers
   come out 0.38M (6 s blocks) and 0.15M (60 s) worse of 40M owed, and 0.25M better at
   600 s. NOT measured, and where it would show if anywhere: a price that JUMPS (30% in one
   block, not over 33 minutes), positions with less room than these, and long streams. A
   bounded cover follows a real move only as fast as the band lets the pool follow (2.5% a
   block from an average with a window of 600 s); as written a cover always sells at once.
5. Three things the third shape brings that the text would have to settle: (a) "inside" is
   read at the average, and the average no longer follows covers, so positions read
   healthier while the pool lags; "covers keep up" in the table is partly that (the unpaid
   figure does not depend on it: it is read at the pool as it stands). (b) K1's covers and
   the taker's own legs share ONE band: a taker whose covers used the room is refused
   `nothing done` and the covers go with the refusal; the coordinator's (v) would have to
   hold for the band's stop as well as K2's. (c) Whoever takes the pool to the edge first in
   a block makes that block's covers wait (it also stops him pushing further).

**Fault -> red.** The switch is not the contract, so `fault.rs` has nothing for it. What holds
its code: `cover_legs_keep_the_opening_edge` (no pool leg of a cover ends beyond the band's
edge from the block's opening average; green under "edge, opening" and "like a trade") is
RED with the switch off and under "edge, carried", through `each_promise_fails_with_its_fault`;
and the pinned tables (the first fix of this piece, the opening average of a market's first
block, moved `WORST_WEAKEST`; the walker's `cover` moved `WORST_WALKS`).

Two things seen on the way, about the contract as it stands: a position can READ outside
its line by a stale average for as long as nobody's action is accepted (a refused action
undoes its clock step; a `poke` makes it stand); and the walk under the third shape first
measured too well, because the walker's refused sale undid K1's covers and the clock step
with them (so nothing ever happened): the driver now covers when his sale is refused.

After this piece: `ex-vec check` 152 vectors, 0 failed (the switch is off in every vector);
suite (logged) 101 tests pass, 102.2 s.

### (iv) `lost` is answered, event 15 says what went to `LOST`; and I8's first sentence does not hold as written

**Built.** The model's query answers `lost` at `DebtPool` (after `owed`), and event 15 is
`lossBooked(market, token, amount, toLost, lost)`: `toLost` is what of this loss went to
`LOST[t]`, `lost` is `LOST[t]` after it. Two fields ADDED at the end, nothing renamed; one of
the two would do for a picture (`lost`), the coordinator may strike the other before a chain
is meant to live. The live picture (`tests/common/picture2.rs`) keeps `lost` from event 15
alone, since event 7 does not carry it, and equals a fresh read in every vector. The checker
(`check2::check_step`) holds event 15 against the action's own losses in order, and the
running `lost` against the state. Schema text, `actions-2.md` (K6, the event table),
`live-2.md` and `vectors-2.md` have the dated lines.

**`LOST` is now reached by a script**, vector `loss-reaches-lost` (run 3 could only set such a
state by hand):

| step | what | figures |
|---|---|---|
| bob borrows | 40,049,960,963 quote against 1,400,000,000 base, a market WITHOUT a fee | |
| carol sells base | until the quote reserve stands at what is lent | `stopped = 3` |
| a day later dave covers bob whole | all bob's base raises 14,388,414,908 | loss 25,661,774,715 |
| the loss | the pot (the day's interest) | 228,660 |
| | the reserve, down to its floor of 2,048 | 25,661,544,073 |
| | `LOST` | 1,982 |
| after | the POOL row of quote holds 66 = 2,048 - 1,982 | I1' with `LOST` |

Two things the script showed about the rules as written (neither changed):

1. It needs a market without a fee. With a fee the pot of the lent token holds the fee of
   the borrow itself, and `LOST` can never be more than the reserve's floor (2,048 atoms)
   less the pot. So while nobody lends for interest (2a to 2d) a loss lands on the pool's
   reserve, that is on the pool's shareholders, down to the floor; `LOST` is a matter of
   atoms.
2. With 2e the lenders' part of the interest goes to `OWED`, not the pot, and K6 does not
   take from `OWED`: `LOST` is then reached sooner, and still bounded by the floor.

**I8's first sentence, "`R[t] >= SD[t]` after every action", does not hold as written
(MEASURED, NOT DECIDED; `actions-2.md` at I8 has the line).** Two rules take a reserve down
to exactly what is lent and no further: 9b (a pool leg of a trade) and the exit queue's slice.
The next clock step's interest then puts what is lent above the reserve.

| how the reserve got there | reserve | lent then | later | lent later | over the reserve |
|---|---|---|---|---|---|
| a sale, vector `band-reserve-lent` | 40,090,010,991 | 40,090,010,988 | 600 s | 40,090,049,125 | 38,134 |
| a sale, `the_reserve_against_what_is_lent` | 40,040,000 | 40,040,000 | 600 s | 40,040,038 | 38 |
| the same, two hours on | 40,040,000 | | 7,200 s | 40,040,468 | 468 |
| the exit queue, no price move, only pokes (printed by the same test) | 47,148,563 | | 30 days | 57,872,530 | 10,723,967 |

While it is so, measured: no trade's pool leg pays out the token (`nothing done`); a cover's
pool leg still does, and each cover step leaves the gap ONE ATOM wider (the rounding of its
repayment goes to the pot: 468, 469, ... 473 over six steps); once the average has followed
the pool (twelve pokes 600 s apart after the sale) no holding at all is inside its line (a
position holding 2^62 base and owing one quote atom reads outside), which is the end of the
road run 3's adv-drain walks; I1' holds all the while (the interest is in the pot). In the
test the keeper's cover then ends in K6: ann's base raises 17,281,040 of 40,040,468, the
loss of 22,759,434 takes the pot and the quote reserve down to 40,000; `LOST` stays 0.

Nothing was adopted in the rules. The CHECKER's sentence changed, because the old one was
false: it now says "no action leaves the reserve further under what is lent than it was,
but by the interest its own clock step charged and, for each of its cover steps, what the
step raised over the debt and the rounding of its repayment (under three atoms)". The shapes
the owner can choose between (in `actions-2.md`): (B) that sentence becomes I8; (C) interest
is capped at `R - SD` in a clock step (I8 holds as written; a fully lent pool then charges
its borrowers nothing); (E) 9b and the slice keep a margin over what is lent (holds only for
a time: 1% lasts 73 days at 5% a year, under 18 hours at the rate's ceiling of 500%); (F) I8
is read "after every pool leg and every slice", which 9b and the slice's floor already say.

**`band`'s `R[t] >= SD[t]` as a vector** (run 3 left it to a hand test): `band-reserve-lent`,
to the atom: 1,495,011,358 base is the most the pool takes in full, one atom more is
`filled too little`; and the sale ten minutes later is `nothing done`.

**Fault -> red** (what this piece added):

| planted fault | red in |
|---|---|
| `LostUntold` (event 15's last two figures are 0) | vector `loss-reaches-lost`; `live2::the_picture_finds_a_fault_in_the_stage_2_events` (the picture's `lost` 0 against the read's) |
| `LostUnanswered` (the query answers `lost` as 0) | vector `loss-reaches-lost` |
| `LegIgnoresLent` (a pool leg may pay out what the pool has lent; family `band` now, it had none) | vector `band-reserve-lent` and one vector of another family; `adv::each_promise_fails_with_its_fault` (the pinned figures of `lent_whole`); `hand2::a_pool_leg_never_pays_out_what_is_lent` as before |
| `LossReserveFirst` (the loss from the reserve before the pot) | `adv::each_promise_fails_with_its_fault` (`lent_whole`'s last figure: the reserve ends at the floor, not at 40,000), beside run 3's vector |
| `SliceIgnoresFloor` (a slice may take a reserve under what is lent) | `adv::the_reserve_against_what_is_lent`: the checker's new sentence complains "I8: market 1 token 1: the reserve ... is under what is lent"; beside run 3's vector `exit-queue-floors` |

After this piece: `ex-vec check` 154 vectors, 0 failed; `ex-vec faults` 132 caught, 0 still
passing, 10 with no family (was 11), 1 waits; suite (logged) 102 tests pass, 144.8 s.

### (v) A trade K2 ends before its first leg is accepted; (vi) `toMargin` repays once

**(v) built.** When K2 or K2a end an action's own legs before the first (`stopped = 2`,
nothing traded) the action is accepted: its clock step and K1's cover steps stand, its own
part does nothing and sends nothing. One helper says it (`stage2.rs` `ended_first2`), at four
places:

| action | what the person gets back |
|---|---|
| `take`, mode 0 | all 0 but `covers` and `stopped = 2` |
| `take`, margin mode | the same; rule 9m's steps 3 to 5 are not reached (nothing to pay, deliver or test) |
| a `placeLimit` that would take | all of it `returned`, nothing rests, `order` 0 (the result has no `stopped`) |
| `payBack` | all 0, `stopped = 2`: nothing sold |

`enterPool` needed nothing (a conversion K2 ends is not a refusal). The model's readings:
`filled too little` stays a refusal and comes first (the taker's own floor; K1's covers go
with it); the action is accepted whether or not K1 covered anybody, so in a block whose clock
already stepped it may change nothing and send no event. NOT decided and left as written: a
take the BAND stops wholly is still `nothing done` and takes K1's covers with it.

Vector `cover-before-ended`: the sale with `atLeast` 1 is `filled too little`; the same sale
with `atLeast` 0 is accepted with `covers` 1, `stopped` 2, the cover's events 13, 3, 10 and
the hour's clock step; then the three other actions, each accepted with nothing done.

`tests/k2.rs` `what_k2a_costs_a_taker` no longer imitates the rule by sending a `cover` after
a refusal: its third line is the rule, its fourth the rule planted off. At the default
(3 markets a line, 30 in all): sells refused while K1 had covers to make 0 with (v), 95
without; actions that left the weakest outside its line 1 and 2; fill 75.0% and 75.1%.

**(vi) built.** `toMargin` is C1; M1 (count, nothing repays yet); `insufficient funds`; the
move; M2 once, with what was counted and what was moved together: `"move"` then one
`"repay"`. The checker's bound for `toMargin` is 2 transfers (it was 3). Where the rules do
NOT allow one repayment (written at section 6 of `actions-2.md`): a margin `take` (the
counted deposit repays before K1, K2 and the legs read the debt; what the legs deliver repays
after them); `payBack` (the counted deposit repays before `nothing owed` and the target are
worked out; the sale pays a transfer a level); K1 and `cover` (one repayment for each position
looked at, before its line is read). Moves out and `credit` had one at most already.

Vector `repay-once-on-deposit`: a stranger's 1,000,000 quote and bob's own 2,000,000 repay as
ONE transfer of 3,000,000 after the move; a deposit of the token he does not owe is only
counted; `toSpot` repays the counted deposit first, then moves.

**Fault -> red** (what this piece added):

| planted fault | red in |
|---|---|
| `EndedTradeRefused` (a trade K2 ends before its first leg is refused, and K1's covers and the clock step go with it) | vector `cover-before-ended`; `k2::what_k2a_costs_a_taker` (as many sells refused with covers to make as without the rule) |
| `ToMarginRepaysTwice` (the counted deposit repays apart, before the move) | vector `repay-once-on-deposit`; the checker's bound of 2 transfers for `toMargin` in the streams |

After this piece: `ex-vec check` 156 vectors, 0 failed; `ex-vec faults` 134 caught, 0 still
passing, 10 with no family, 1 waits; suite (logged) 102 tests pass, 124.4 s.

### The vector families run 3 left

Eleven vectors, each with a planted fault that turns it red; no vector that existed changed.

| vector | what it holds | how |
|---|---|---|
| `cover-step-levels` | K4's bound on levels: a cover step takes from at most `cover_levels_max` levels and ends there even if its target is not raised | `coverLevelsMax` 1: the step takes ONE resting bid and stops with 65,523,847 raised of a target of about 200,000,000; the next step starts where it ended |
| `cover-penalty-capped` | K5's cap: the penalty is never more than the collateral left | penalty 30%, a step of the whole debt: 5,301,861 base sold, the penalty is the 1,556,167 left (three tenths would be 1,590,558); the debt is paid, nothing is lost, the borrower holds 0 base |
| `line-weakest-order` | the weakest index is by collateral per debt SHARE | rate 100% a year, 30 days charged at once: a later borrower with 4% less collateral per atom BORROWED is not the weakest, because the first one's debt grew 8% |
| `timeless-2-a-second-apart`, `timeless-2-five-years-apart` | nothing but the clock's own events depends on the time | the same 21 steps a second apart and five years apart, on a market with everything of this build open, nothing owed, nobody leaving; `hand2::nothing_but_the_clock_depends_on_the_time` compares the two as the model answers them |
| `timeless-2-untouched` | nothing of a market changes without an action that names it | two markets; two days of actions in market 1 move no figure of market 2, where a position owes and a leaver waits; one `poke` then applies the gap, bounded as C1 says |
| `shares-2-on-share-token`, `shares-2-on-plain-token` | stage 2 has no test of what a token is | ONE script (a long, a fall, a cover step, a leaver paid by the queue, a `payBack`) on a market whose base is market 1's share token and on a twin whose base is a plain token of the same precision; `hand2::a_market_on_a_share_token_is_a_market` compares them step by step |
| `rounding-2-wide-line` | the line needs more than 128 bits | a pool of 50,000,000,000 / 5,000,000,000,000: the line's product is about 2^135; 959,553,420 may be taken back, 959,553,421 is `over the margin limit` |
| `rounding-2-one-atom` | debts and repayments of one atom | see below |
| `rounding-2-precision` | precisions 0 and 8 | one base atom is one whole unit; the boundary is 388 / 389 atoms |

**What the one-atom vector found (M2, not decided).** A repayment burns
`floor(amount * shares / owed)` debt shares and lowers what is lent by what those shares are
worth, rounded down; the atoms of rounding go to the pot. With a debt of an atom or two that
can be ALL of the repayment: carol owes 2 atoms on 1 share-worth each of a little under one
atom, repays 1, and still owes 2; her atom is in the pot. The repayment of 109 before it
lowered what is lent by 108. Nobody but the payer loses, and only an atom a repayment; a
person repaying what `debt(t)` says always clears the debt. The question written at M2 in
`actions-2.md`: is a repayment that would lower the debt by nothing refused (`nothing
repaid`), or left as it is? The model leaves it as the text has it.

**What is not written, and why.**

- `line`'s "nothing is inside when the reserve is gone" (`z <= 0`) has no vector of its own:
  it is held by the crate's `nothing_is_inside_a_line_with_no_reserve_left` and by
  `adv::the_reserve_against_what_is_lent`.
- `timeless-2`'s "a notice's end applied by a sweep" waits for the notices (2e).
- `shares-2` is one script with a twin, not every family replayed on a share token.
- `rounding-2`: the family table says precision 18; Tokens allows at most 8, so 18 cannot be
  played. The largest `u64` amounts of stage 2's own figures (a debt, a reserve near 2^64) are
  not written: stage 1's `rounding-u64-max` holds the trade's. C6's product belongs to 2e.

**Fault -> red** (what this piece added):

| planted fault | red in |
|---|---|
| `CoverLevelsUnbounded` (a cover step takes from more than `cover_levels_max` levels) | vector `cover-step-levels` |
| `PenaltyUncapped` (the penalty not capped by what is left of the collateral) | vector `cover-penalty-capped` and 2 more |
| `WeakestByBorrowed` (the weakest chosen by collateral over the atoms borrowed, so interest before a later borrow is not counted) | vector `line-weakest-order` |
| `ClockSweep` (an action steps the clock of every market) | vector `timeless-2-untouched` and 15 more |
| `TimeMatters` (a fill that depends on the block time; a fault of stage 1) | `hand2::nothing_but_the_clock_depends_on_the_time`: the two files part at step 18 |
| `ShareTokenNotLent` (a market on a share token refuses borrowing) | vector `shares-2-on-share-token`; `hand2::a_market_on_a_share_token_is_a_market`: the twins part at step 6 |
| `LineProduct128` (the line's two sides kept to their low 128 bits) | vector `rounding-2-wide-line` |
| `RepayBurnRoundsUp` (a repayment burns debt shares rounded up) | vector `rounding-2-one-atom` and 20 more |

`rounding-2-precision` has no fault of its own. Replayed alone it is red under 19 of the
planted faults (among them `ToSpotByCreation`, which moves its boundary, and
`PoolBuyRoundsDown`, the pool's price of a buy rounded down), each of which another vector
holds too: it adds a place (precisions 0 and 8), not a promise. No fault of the `line` family
turns it red.

After this piece: `ex-vec check` 167 vectors, 0 failed; `ex-vec faults` 141 caught, 0 still
passing, 10 with no family, 1 waits; suite (logged) 104 tests pass, 111.6 s.

### 2e, lending by people: built in the model, all but rule 17

**What is built** (`src/lend.rs`; the clock's C4 and C6 in `stage2.rs`; 7L's hooks in
`model.rs`): a lend order and its refusals (6L); one role an account and market (I15); the
earning threshold and the edge that follows it (C6, W); settling a level's interest before
any change of it (L1); the split of interest between the pool and the lenders (C4); `claim`
and `cancel` paying interest (7L); when an order may leave (L2); notices and their thinning
(16, 16b, W); events 9 and 11; the lend book and the orders' lend figures in the final
answers; I11 as a check of its own in `check2.rs`. It is behind the bit LEND of `built`: a
vector asks for it (`config.built` 63, `modelOnly`). `bit::BUILT` does NOT hold LEND: rule 17
is not built, and stage 1's vector `place-refusals` changes the day it does (kind 2 there is
`bad kind` today and would be `lending not open`), which would part stage 1's files from the
exchange's. One line (`params.rs`) when the coordinator says so.

**The two open questions, and every place their answer would change the code** (the list is
at the head of `src/lend.rs`):

| question | built on | the places |
|---|---|---|
| Whose money is lent | A: the pool lends; a lend order's funds stay in its own level row; it earns a part of the interest and bears no loss | `lent2` (no transfer but stage 1's); `interest_due2` and `pay_interest2` (interest out of `OWED`, from the POOL row); `debt.rs` `lose` (a loss never touches `OWED` or an order) |
| One margin account per market, or one for all | per market | `lend_checks2`, `lent2`, `lend_follow`: the role and `lend_orders` are read and kept by (account, market); `stage2.rs` `lender cannot borrow` reads the same row |

**The threshold, by the step** (vector `threshold-walk`; six lend bids at 99 down to 94, a
debt of 1.2% of the pool's quote, `earnStep` 1 so that the lag shows):

| when | reference price | levels that should earn | the edge after the clock step | atoms that earn |
|---|---|---|---|---|
| 1 s after the borrower's buy (pool at 102.5) | near 100 | 99, 98 | 99 | 198,000,000 |
| 1 s later | near 100 | 99, 98 | 98 | 394,000,000 |
| 1 s later | near 100 | 99, 98 | 98 (rests) | 394,000,000 |
| an hour later | 102.5 | none | 99 | 198,000,000 |
| 1 s later | 102.5 | none | none | 0 |
| price sold back to 100, an hour later | 100 | 99, 98 | 99, then 98 | 198,000,000, then 394,000,000 |
| the debt repaid, next two clock steps | 100 | none | 99, then none | 198,000,000, then 0 |

The fourth and fifth lines are the rule as written and worth knowing: the same debt and the
same orders, and nobody earns, because the pool's own depth between the reference price and
the first lend level covers the debt once the average has followed the price up.

**Earnings, by the step** (vector `lend-earn-settle`; debt 1,243,5xx,xxx quote at 5% a year
falling by the hour; dave lends 297,000,000 at 99, carol joins with 148,500,000):

| step | what happens | figures |
|---|---|---|
| an hour | 7,098 charged; the lenders' part 1,271 = 75% x 297,000,000 / 1,243,525,906 of it | `OWED` 1,271 |
| carol joins | the level is settled first; her `gacc0` is the level's `gacc` | she earns nothing of that hour |
| an hour, then a sale fills 194,256,315 of the level | settled at 445,500,000 (the size before the fill); 1,811 more | `OWED` 3,082; 251,243,685 earn from here |
| an hour, dave claims | his proceeds and 3,124 interest | `OWED` 928; a second claim: `nothing done` |
| a sale fills the rest | the generation closes, settled; nothing earns | `LIN` 0 |
| an hour later, both claim | carol 926; dave nothing more | over the time both lent: dave 1,853, carol 926; `OWED` keeps 2 atoms of rounding |

**A notice, by the hour** (vector `notice-thins`; a position at its line standing on a lend
bid of 4,950,000,000 quote at 99):

| when | what counts of the order | what happens |
|---|---|---|
| notice given | all | `noticeEnds` a day on; the rate will climb 5% a period until then |
| 12 h | half | of 2,000,000 base the borrower had added he may take 1,694,222 back; one atom more is refused; the rate is 89,788 (it was 50,000) |
| 18 h | a quarter | the position is outside its line; a cover makes a step (500,759 base sold, 50,113,384 paid) into the pool and the order still on the book; rate 120,320 |
| 24 h and 5 s | nothing | a stranger ends the notice: the order is an ordinary order, its interest fixed at 110,304; its owner cancels and is paid the 4,950,000,000 and the 110,304; rate 161,238 |

**What the text did not decide** (each is a dated line in `actions-2.md` at its rule):

1. Rule 17 (`moveLendOrder`) is NOT built. "`amount` is not less than what remains" compares
   base with quote for a bid; and "not further from the pool's price" has no meaning stated
   for a move across the pool's price, which can stand on the far side of a lend order (K2
   and K2a end trades before lend levels). Shapes and costs at rule 17.
2. `pool is lent out` at `cancel`: read to hold as at `claim`, so a lender who is free to
   leave cannot take even his own funds out while the POOL row is short of his interest
   (vector `lend-earn-pool-short`: interest 91,562,459, the row holds about 38,000, refused
   until 200,000,000 is repaid). Three shapes at 7L.
3. Section 6 says a cancel of a lend order sends 3 transfers. It sends up to 4 (what
   remains, the proceeds, stage 1's sweep of the generation's dust, the interest): seen in
   the streams. The checker holds 4; the table's figure is not changed by this run.
4. W as written counts an order whose notice has ended and that nobody has ended yet as
   NEGATIVE against the other noticed orders of its level. Not seen in a vector; read off
   the formula. Safe for covers, and `endNotice` mends it.
5. Lenders' rounding dust stays in `OWED` for ever (1 or 2 atoms a level in the vectors).

**The streams** (`tests/lend.rs`, `LEND_SEEDS`, default 24 streams of 400 actions, 8 s):
lenders place bids and asks, cancel, claim, give notice; a keeper ends notices, covers and
pokes; six accounts borrow, repay and take collateral back to their line; a taker walks the
price through the levels; gaps of a second to a day. Every accepted step is held by the
invariants and by the picture folded from the events. At the default: 356 lend orders
placed, 913 borrows, 116 payments of interest (53,546 atoms), 26 cancels refused `notice
needed`, 15 notices given, 2 ended by the keeper, 315 times a level left the lend index, 230
moves of the edge. The test fails if a stream reaches none of these.

**Fault -> red** (what this piece added):

| planted fault | red in |
|---|---|
| `LendInMargin` (a lend order accepted in margin mode) | vector `lend-place-refusals` |
| `LendTooSmallOff` (the least lend order not tested) | vector `lend-place-refusals` |
| `LendEventsMissing` (events 9 and 11 not sent) | vector `lend-place-refusals` and every vector with a lend order; `live2` (the picture has no level); `lend::the_streams_find_what_is_planted` |
| `LendCountKept` (the count of lend orders not lowered at a cancel) | vector `role-one-at-a-time`; the streams (I15) |
| `LenderBorrows` (a lender may borrow) | vector `role-one-at-a-time`; the streams (I15) |
| `ThresholdAtPool` (the pool's part taken at the pool's price) | vector `threshold-walk` |
| `EarnStepUnbounded` (the edge jumps to the threshold) | vector `threshold-walk` |
| `FillNotSettled` (a fill that does not settle the generation first) | vector `lend-earn-settle` |
| `EquityCutOff` (the pool takes no cut) | vectors `lend-earn-settle`, `lend-earn-pool-short` and 6 more |
| `InterestNotTaken` (a claim does not record what it paid) | vector `lend-earn-settle`; the streams (I11) |
| `OwedKept` (`OWED` not lowered by the interest paid) | vector `lend-earn-settle`; the streams (I1') |
| `LinKeepsClosed` (a closed generation keeps its size in `LIN`) | vector `lend-earn-settle`; the streams (I11) |
| `InterestPoolUnchecked` (interest paid without asking the POOL row) | vector `lend-earn-pool-short` |
| `LeaveNotFree` (a cancel accepted when not free) | vector `lend-leave-free` |
| `CancelKeepsInterest` (a cancel does not pay the interest) | vector `lend-leave-free` and 1 more |
| `CancelAllTakesLocked` (`cancelAll` cancels locked orders) | vector `lend-leave-free` |
| `NoticeNotThinned` (the whole commitment until the end) | vector `notice-thins` |
| `NoticeRateOff` (`notice_until` not kept) | vector `notice-thins` |
| `EndNoticeEarly` (`endNotice` before the end) | vector `notice-thins` |

**Not done, plainly.** Rule 17 and its family `lend-move`. `BUILT` does not hold LEND. The
planted fault "the loss taken from OWED" still waits for a vector (a loss while lenders are
owed interest); the crate's hand test holds it. No vector for the walk's end
(`edge_walk_max`), for C6's product at its largest, or for the clamp after a notice's end as
a figure of its own. The page's derivation of an order's claimable interest from events 4, 9
and 11 is not written. The K2 measures of run 3 and run 4 (`tests/k2.rs`, `tests/adv.rs`)
were made before lenders earned; their streams pass with 2e on, their tables were not
measured again.

After this piece: `ex-vec check` 174 vectors, 0 failed; `ex-vec coverage` 0 not covered
(rule 17 and 2g not looked for); `ex-vec faults` 160 caught, 0 still passing, 10 with
no family, 1 waits; suite (logged) 106 tests pass, 138.8 s.

## Stage 2, run 5 (package A2c, 2026-12-18)

Run 5 builds what the coordinator decided at actions-2.md K2 ((viii), (xi) to (xv)), rule 17,
measures candidate (C) where run 4 did not, and writes the vectors and the derivation run 4
left. Every line of the contract added by this run begins `A2c 2026-12-18 (run 5):`.

### The small rules: (xi) to (xv)

**(xiv) `too little to repay`.** `debt.rs` `repay` refuses a repayment `r < debt(t)` whose
`drop` is 0. The text does not say WHERE; the smallest reading is built: only where the
action itself brings what repays (`toMargin` of the token owed; a margin take's delivery,
9m step 4; `payBack`'s sale). A deposit an action only FOUND in the margin row (M1) and a
cover step repay as before: MARGIN rows take deposits from anybody, and a refused found atom
would let a stranger's atom refuse the owner's `toSpot` and `credit` and every trade of the
market whose K1 looks at the position. The three shapes are at M2. What it is in practice:
`drop = 0` needs `r = 1`; the only borrower of a token is refused one atom from the first
interest on (`floor(floor(DS / SD) * SD / DS) = 0`), among several borrowers one atom
sometimes lowers `SD` by one. The whole debt is never refused.

**(xii) A run-out notice counts as nothing. WITHDRAWN by the coordinator the same day (the
next section); this paragraph is what was built first.** `debt.rs` `walk_w` leaves out of `SN` and `E`
every order of the level whose notice has run out (`notice_ends != 0`, `now >= notice_ends`)
before the level's noticed part is worked out; the stored `SN`, `E` and event 9 are
unchanged. The model reads the level's orders for it. A SERVICE CANNOT (not on the walk, and
no table is ordered by time): what it stores instead is NOT DECIDED and changes a stored row
or adds an index. The shapes are at W: (1) an index of notice ends per level and a bounded
sweep that ends run-out notices at the level's next touch; (2) the level's noticed part in a
fixed number of time buckets, each clamped apart; (3) as before with keepers. A page cannot
work out `Level.lendable` from event 9 once a notice of the level has run out un-ended
(live-2.md, derivation 3).

**(xiii) The words when a lender tries to borrow.** `lend.rs` `lender_text2`: `claim filled
lend orders first` when none of the sender's lend orders of the market is in an open
generation, `lender cannot borrow` otherwise. The text is new in the list of texts in use.
A service reads the sender's orders of the market on the refusal's path only.

**(xi) The bound of a lend order's `claim` and `cancel`.** The checker (`check2.rs`
`most_transfers`) held 4 since run 4. Run 5 looked for the worst case and FOUND 5, in one
corner: the last order of a CLOSED generation that kept something of what it offered. What
remains is then not 0 and stage 1's sweep sends two transfers. Vector `bounds-lend-order`,
step 15: `claim 4,000,006; claim 1; dust 2; dust 1; interest 1,692`. The checker holds 4, and
5 for that order only. A move stays 5 (an order in a closed generation cannot be moved).
The coordinator's figure 4 is therefore not the worst case; shapes at section 6.

**(xv) Event 15 carries `toLost` only.** `Event2::LossBooked { market, token, amount,
to_lost }`. The checker holds `LOST` after = `LOST` before + the sum of the action's
`toLost`. The picture (`tests/common/picture2.rs`) ADDS: it is the one pictured figure that
is not an absolute value.

**Planted faults, each seen red.**

| planted | red in |
|---|---|
| `RepayForNothing` (the repayment that lowers nothing is accepted) | vectors `repay-too-little`, `rounding-2-one-atom` |
| the notice faults | the next section (the rule was withdrawn and the faults follow it) |
| `FilledLenderNotTold` (one text for both cases) | vector `role-filled-lender` |
| `LenderBorrows` (run 4's) | vectors `role-filled-lender`, `role-one-at-a-time` |
| `InterestInTwo` (the interest in two transfers) | vector `bounds-lend-order` and 4 more; `hand2::a_lend_orders_claim_and_cancel_keep_their_bound`: I13 names "at most 5" at the closed generation's last order and "at most 4" at an open generation's |
| `LostUntold` (run 4's; `toLost` 0) | vector `loss-reaches-lost`; `live2` (the picture's `lost` is 0, the read's is not) |

After this piece: `ex-vec check` 178 vectors, 0 failed; `ex-vec coverage` 0 not covered
(rule 17 and 2g not looked for yet); `ex-vec faults` 165 caught, 0 still passing, 10 with no
family, 1 waits (`LossFromOwed`); suite (logged) 107 tests pass, 123.1 s.

### (xii) withdrawn: W as written, and what a notice left un-ended costs

The coordinator withdrew (xii) (actions-2.md K2, the 19:00 line): the exact rule needs a
time-ordered index inside a level or a changed level row, both hard to undo. `walk_w` reads
the level's stored `SN` and `E` again: `(SL - SN) + clamp(floor((E - now * SN) /
notice_secs), 0, SN)`. A notice that ran out counts NEGATIVE against the other noticed
orders of its level, the noticed part is never under 0, and anybody's `endNotice` (16b)
mends it. The exact rule is kept as a planted fault.

Vector `notice-run-out` (rewritten), the figures by hand in
`hand2::a_notice_that_ran_out_counts_negative_until_it_is_ended`:

| at | the level counts | why |
|---|---|---|
| 91,012: the first notice ran out 3,599 s ago, the second order gave none | 2,475,000,000 (the second order whole) | the noticed part is clamped at 0 |
| 91,013: the second order gives notice | 2,371,875,000 = 82,800 / 86,400 of one order | `E - now * SN` = one order * (-3,600 + 86,400) |
| 91,013: anybody ends the first notice | 2,475,000,000 | the level's `SN`, `E` lose it |

For bob, who stood 1,000 atoms inside his line: outside it at the second notice, 13,598 base
atoms more collateral needed, and exactly those free again when the notice is ended.

**The cost, measured** (`adv::adv_notice_left`, pinned in `NOTICE_LEFT`). Two lenders of
10,000,000 quote on one bid level; ann and bea owe 6,000,000 each and stand on it with 1% to
spare. The first lender's notice runs out. It is ended at once, or left. Then the second
lender gives notice and a keeper pokes and covers every hour for that notice's day. Worth is
counted at the price outside.

| the first notice was left | the second notice counts, of 10,000,000 | ann first covered, hours after it | ann worth less at 0 / 6 / 12 / 24 h | the first lender earned meanwhile |
|---|---|---|---|---|
| ended at once (1 h case) | 10,000,000 | 2 | 0 / 11,820 / 23,546 / 38,022 | 0 |
| 1 hour | 9,583,333 | 1 | 0 / 22,732 / 35,987 / 37,478 | 80 |
| ended at once (1 day case) | 10,000,000 | 2 | 0 / 12,154 / 24,242 / 39,586 | 0 |
| 1 day | 0 | 0 | 34,846 / 35,373 / 36,078 / 38,291 | 2,360 |
| ended at once (10 day case) | 10,000,000 | 2 | 0 / 31,979 / 59,941 / 98,928 | 0 |
| 10 days | 0 | 0 | 32,976 / 44,563 / 56,188 / 81,856 | 262,065 |

14 cover steps in every run. Read plainly:

- The position loses its WARNING, not more money in the end: after a day un-ended, the next
  notice of the level counts nothing from its first second, and what a day's thinning would
  have taken step by step is covered in one block. By the end of the day both runs have
  covered about as much.
- A borrower who would have acted within the first hours (added collateral, paid back) loses
  what the early covers cost: 34,846 at once in the 1 day case against 0.
- THE LENDER WHO LEAVES IT LOSES NOTHING AND IS PAID: his order stays in `SL`, earns, and is
  free to `cancel` at any time without `endNotice` (L2's third case). The coordinator's
  reason for the withdrawal says the owner must end it to be paid; the rules as written do
  not make that true. The shapes are at W. Not decided.
- Who mends it: anybody, with one `endNotice`. The borrower on the level has the reason to;
  a keeper who lives on cover rewards has a reason not to.

| planted | red in |
|---|---|
| `RunOutCountsNothing` (the withdrawn rule: the formula not applied) | vector `notice-run-out` (bob's atom is accepted); `hand2` (2,475,000,000 where 2,371,875,000 is typed); `adv` (the pinned row of "1 hour") |
| `NoticeNotClamped` (no clamp at 0) | vector `notice-run-out` (the step before the second notice is refused); `hand2` (103,096,355 less); `adv` ("an order that gave no notice counts whole") |
| `EndNoticeKeepsWeight` (`endNotice` leaves the order in `SN` and `E`) | vectors `notice-run-out`, `notice-thins`; `hand2` (2,371,875,000 after the end); `adv` ("ended, the notice just given counts whole") |

Section 6's row for a lend order's `claim` and `cancel` is decided by the same 19:00 line as
the checker has it: 4, and 5 for the last order of a closed generation that kept something.

After this piece: `ex-vec check` 178 vectors, 0 failed; `ex-vec faults` 166 caught, 0 still
passing, 10 with no family, 1 waits (`LossFromOwed`); suite (logged) 109 tests pass, 120.0 s.

### The 19:40 line: a noticed order earns nothing, and the level's notices re-base

The coordinator's 19:40 line (actions-2.md K2) adopted shape (c) and required that a notice
that has run out, ended or not, never shortens the warning of a notice given after it ran
out, within two more scalars on the level row and no walk over orders. Both are built. The
section above ("W as written") describes the rule this replaces; `RunOutCountsNothing` is gone
from `fault.rs` (the exact count is computed in `tests/adv.rs` from the orders, `exact_size`).

**Shape (c).** The earning size of a generation is that of the shares that gave no notice,
`sf = SL - SN - due` (`lend_size`, `LIN`, L1). `giveNotice` runs L1, fixes the order's accrual
into `ifix` and the order earns nothing from there; `endNotice` adds nothing. Interest is per
token: the noticed size leaves `LIN`, and C4 gives what it would have earned to the token's
earning lend orders, or leaves it with the pool where `LIN < SD` (shapes at L1).

**The re-base.** The level row is `SL, SN, E, due, base, gacc, snapA`. `SN`, `E`: the current
batch of notices. In `giveNotice` only: if the batch's earliest end has passed (`now >= base`)
the whole batch moves to `due` and the notice starts a new batch; else it joins. An order's
own leaving takes from the batch when `notice_ends >= base`, else from `due`. The coordinator's
own candidate (re-base when the formula counts the batch at 0) is the planted fault
`RebaseWhenAllOut`: it is count-neutral, equal in his three cases, and breaks the required
outcome in the chain below.

`adv_notice_left` (two orders of 10,000,000; the first notice left for the time given, then the
second notice; ended at once and left un-ended give THE SAME row: cost 0; the lender earned 0
under his notice):

| left | second notice counts | first cover | ann worth less at 0, 6, 12, 24 h | cover steps |
|---|---|---|---|---|
| 1 hour | 10,000,000 of 10,000,000 | 2 h | 0, 11,820, 23,546, 38,022 | 14 |
| 1 day | 10,000,000 | 2 h | 0, 12,154, 24,242, 39,586 | 14 |
| 10 days | 10,000,000 | 2 h | 0, 31,979, 59,941, 98,928 | 14 |

`adv_notice_overlap` (the second notice given with half the first left; then nobody touches
the level's notices, 10 days for the equal sizes): the level says "all run out" at the batch's
weighted mean end; the last notice ends at 24 h.

| sizes | the first | nothing counted from | most under the exact count | first cover | ann worth less at 12, 18, 24 h |
|---|---|---|---|---|---|
| 10,000,000 and 10,000,000 | ended as it ran out | 24 h | 1 | 5 h | 31,827, 39,418, 42,911 |
| | nobody touches | 18 h (6 h early) | 1,641,195 at 18 h | 5 h | 31,827, 42,460, 42,850 |
| 15,000,000 and 5,000,000 | ended as it ran out | 24 h | 1 | 2 h | 38,916, 39,240, 42,719 |
| | nobody touches | 15 h (9 h early) | 1,230,927 at 15 h | 2 h | 38,916, 42,292, 42,683 |

`adv_notice_chain` (three orders of 4,900,000; A at 0 h, B at 17 h, C at 29 h; measured from
C's notice; the exact count is 7,350,000 before and after it):

| rule | A | counts before / after C's notice | nothing counted from | most under C's own | first cover | ann worth less at 0, 6, 12, 24 h |
|---|---|---|---|---|---|---|
| as built | left | 6,329,166 / 4,900,000 | 24 h | 1 | 0 h | 4,716, 11,976, 13,019, 26,978 |
| as built | ended | 7,350,000 / 4,900,000 | 24 h | 1 | 0 h | 11,143, 11,921, 18,659, 26,596 |
| candidate | left | 6,329,166 / 6,329,166 | 11 h | 2,154,528 at 10 h | 1 h | 0, 11,992, 23,919, 26,568 |
| candidate | ended | 7,350,000 / 7,350,000 | 18 h | 921,354 at 18 h | 2 h | 0, 12,022, 18,811, 26,706 |

Where the rule as built is WORSE than the candidate: at the re-base the old batch's running
notices stop counting at once (1,429,166 of the formula's count, 2,450,000 against the exact
count), the position is covered in that block, and it happens also where A was ended in time
(`base` is the earliest end that ever joined). Where it is better: the new notice counts for
its whole period (the candidate: 11 h of 24 with A left, minutes with a large A).

Not decided by the text, written at the rule with shapes: which price (W); the side rule
where `notice_secs` is lowered while a notice runs (W); the counted size in L2 of an order a
re-base set aside (L2); interest per token and not per level (L1).

Vectors: `notice-run-out` rewritten as the vector of the rule; `notice-rebase` new;
`notice-thins` changed in figures (the order is paid 39 of interest, not 110,304; the pool's
equity keeps 110,265); eleven more changed in fields only (event 9's `due`, `base`; the
`lendBook` node's `dueShares`, `noticeBase`): vectors-2.md has the list.

| planted | red in |
|---|---|
| `NoRebase` (a notice always joins) | vectors `notice-run-out` (bob's 1,000 atoms refused), `notice-rebase`; `hand2` (2,371,875,000 where 2,475,000,000 is typed); `adv` ("a notice given after another ran out counts whole"; the chain's promise) |
| `RebaseWhenAllOut` (the candidate) | vector `notice-rebase` (the atom refused at C's notice is accepted); `hand2` (3,267,000,000 after C's notice; C counts nothing half a period on); `adv` ("a notice counts for its whole time whatever ran out before it: 3,548,526 under 3,735,291 at 4 h") |
| `RebaseEarly` (a re-base at every notice) | vector `notice-rebase` (bob's 1,000 atoms after B's notice refused); `hand2` (3,960,000,000 where 4,257,000,000 is typed); `adv` (the chain's pinned row) |
| `RebaseWrongSide` | vectors `notice-run-out` (the 50,000 refused), `notice-rebase`, `notice-thins`; `hand2` (the level counts 0); `adv` ("ending the old notice changes no count") |
| `NoticedEarns` (the rule before (c)) | vectors `notice-run-out`, `notice-rebase`, `notice-thins`; `hand2` (more than 10,602); `adv` ("an order under notice earns nothing") |
| `NoticeNotSettled` | vectors `notice-run-out` (`ifix` 0, no interest at `cancel`), `notice-rebase`, `notice-thins`; `hand2` (0 where 10,602 is typed) |
| `DueStillCounted` | vector `notice-rebase` (`cancel` of the order set aside: `notice needed`) |
| `NoticeSpillOff` (no family) | `hand2` `a_lowered_notice_period_leaves_no_shares_behind` (`due` keeps 990,000,000 for good; the level counts 1,980,000,000 where its orders hold 2,970,000,000) |
| `NoticeNotClamped` | vector `notice-run-out` (step 17 refused); `hand2` (103,096,355 less); `adv` ("an order that gave no notice counts whole") |
| `EndNoticeKeepsWeight` | vectors `notice-run-out`, `notice-rebase`, `notice-thins`; `hand2` (`due` keeps 2,475,000,000); `adv` ("an order that gave no notice counts whole"; "ended, the level counts what is left of the other notice: 3,095,851 of 3,405,436 at 13 h") |
| `NoticeNotThinned` | `adv` ("the level counts no more than its orders commit: 20,000,000 over 15,000,000 at 0 h"), with its vectors of run 4 |

After this piece: `ex-vec check` 179 vectors, 0 failed; `ex-vec coverage` 33 rules and 25
refusal texts looked for, 0 not covered (rule 17 and 2g not looked for); `ex-vec faults` 172
caught, 0 still passing, 11 with no family, 1 waits (`LossFromOwed`); suite (logged) 113 tests
pass, 157.2 s.

### "No default" (I16): the invariant checked, what breaks it as written, candidate (D)

The owner (2026-12-18, relayed): "There are never any losses by lenders ... the algorithm
insures that no one ever loses because everything is covered first." r4 section 10: "no default
by construction: at every state the committed orders and the relay at the average can buy all
collateral at prices that repay all debt". Both open questions of `src/lend.rs` are answered as
built (the pool lends; one margin account per market).

**A2c 2026-12-18 (run 5), on the words of earlier sections.** Where these notes say the pool's
holders "lose", "pay" or "carry" a loss (the K2 question: "The pool's holders lose 11.7M";
K2a's cost: "the pool's holders are the ones who pay"; the columns "the pool" and "the pool's
holders" of the walk tables where they are negative; `tests/k2.rs` "costs the pool"), read:
that is what K6's BOOKS show when "no default" is broken, by a rule planted off, by parameters
past the tie, or by the backlog below. It is not a cost the rules as written let anybody
carry; no lender takes a loss in any case. The history lines stay as they were written.

**The invariant as the checker states it** (`check2::no_default`, apart from the engine;
actions-2.md I16, the run 5 line after I8). For every position owing `D` of `t` with collateral
`C`: M3's test with the maintenance margin read as 1 (`FF0 = 1,000,000 + fee_ppm + penalty_ppm`)
and every committed level it reaches at its WHOLE size until its notice ends, the reserves at
the average: `z = RR[t] + B16 - SD[t] > 0` and `C * z^2 * PPM >= D * KR * FF0`. Its second
half: K6 books nothing. It differs from M3 by the margin (M3 may fail: that is when a cover is
due; I16 may not) and by notices (counted thinning in M3, whole here); from I8 in that I8 is a
figure of the pool (`R >= SD`) and its measure covers against the pool as it stands, where I16
reads the average and so sees a default earlier (the walker's own position, B planted off:
I16 broken at 6 blocks, the spot measure shows nothing unpaid until 10).

**Where it is asserted.**
- `ex-vec check`: after every step of every vector whose parameters keep the tie
  (`MarginParams::holds`, below): 179 vectors, 0 failed. Red: `NoticeNotThinned` in
  `notice-thins` at step 26 (`the_vector_runner_holds_no_default`).
- The reports (`tests/common/world.rs` counts it after every step of every world): asserted in
  eight of nine walk settings as written and all nine under (D); in the walker's own position
  under the rules at 3, 6, 10 and 20 blocks.
- The streams: measured and pinned (it does not hold as written).

**What rule 21 does today about the tie.** It refuses a cushion under 1.1 times the speed
limit. It accepts the band off where borrowing is possible, a band of 5% beside a cushion of
5.5% and a debt limit of a half, and thirty days of interest in one clock step; K6's vectors
are made with exactly these, and their notes now name the parameter (13 files changed in the
note only: `loss-pot-then-reserve`, `loss-reaches-lost`, `band-reserve-lent`,
`lend-earn-pool-short` and the nine vectors of the 5% band). The tie that keeps I16:
`speed_ppm >= 1`; `(mm - 1,000,000) * (1,000,000 - debt_limit_ppm) * 10 >= speed_ppm * 11 *
1,000,000` (with a part `u` of the reserve lent, the price after every cover moves `1 / (1 - u)`
times as far as the average); `rate_ceiling_ppm * accrue_max * 10 <= (mm - 1,000,000) * YEAR`.
The defaults meet the second with EQUALITY. Not adopted into rule 21 (15 vectors would be `bad
params`); under (D) rule 21 asks it (`the_tie_that_keeps_no_default`, typed figures).

**What failed first, as written, default parameters.** `adv_no_default_walk`: 20 longs owing
40,000,000, a seller at the band's edge in 12 blocks 600 s apart: I16 broken after 12 steps,
first at step 132 (3,601 s in); 145,372 unpaid on the way; K6 0 in the end. Streams (flavour 5,
seeds 11 to 22, 1,500 steps; the band stays at its default there): K6 books 40 times, the most
497,399; six steps leave a position of 10,000 atoms of collateral or more that cannot be
covered in full (first: seed 15, step 957, bob owing 33,484,015 with collateral 409,156) and
897 leave dust that cannot.

**Candidate (D), behind the model's switch `s2.hold`, NOT ADOPTED.** (a) K3 takes the least
amount whose cover leaves the position inside its line (r4 section 5; bisection on the sale's
arithmetic, no closed form derived); (b) after K1, while a weakest position, the sender's own
or not, is not inside, the action's own legs end before their first (`stopped = 2`), a
conversion makes no leg (K2a widened: bounded work stops the action, never the cover); (c) a
clock step charges no interest past what leaves the weakest inside (r4 section 4); and rule 21
asks the tie. None is "one sentence back to r4's words" without changing pinned figures of the
cover vectors, so none is adopted.

The nine walks (`adv_no_default_walk`, pinned): what the borrowers lose.

| positions | blocks | as written: I16 broken after | unpaid on the way | borrowers | (D): I16, unpaid, K6 | longest outside | borrowers | (D) with tenth steps |
|---|---|---|---|---|---|---|---|---|
| 1 long owing 10,000,000 | 6 s | 0 | 0 | -38,275 | 0, 0, 0 | 0 s | -38,160 | -38,275 |
| | 60 s | 0 | 0 | -196,340 | 0, 0, 0 | 0 s | -144,892 | -196,329 |
| | 600 s | 0 | 0 | -1,484,143 | 0, 0, 0 | 0 s | -1,626,813 | -1,505,115 |
| 1 long owing 40,000,000 | 6 s | 0 | 0 | -285,001 | 0, 0, 0 | 0 s | -97,046 | -285,001 |
| | 60 s | 0 | 0 | -175,672 | 0, 0, 0 | 0 s | -392,090 | -978,415 |
| | 600 s | 0 | 0 | -5,366,573 | 0, 0, 0 | 0 s | -5,475,231 | -5,495,986 |
| 20 longs owing 40,000,000 | 6 s | 0 | 0 | -21,663 | 0, 0, 0 | 0 s | -20,400 | -63,145 |
| | 60 s | 0 | 0 | -108,806 | 0, 0, 0 | 300 s | -19,739 | -237,824 |
| | 600 s | 12 steps | 145,372 | -5,845,050 | 0, 0, 0 | 2,400 s | -103,230 | -590,512 |

WHERE (D) IS WORSE: the borrowers lose more in three of nine (one position alone is back
inside after each minimum cover, so the walker walks on and every block sells a little more
into his pool: 1,626,813 against 1,484,143; 392,090 against 175,672; 5,475,231 against
5,366,573); while any position is outside nobody can trade, only cover (up to 2,400 s in the
ninth walk); a position kept at its line stops the token's interest for everybody (c).

The walker's own position (`the_walkers_own_position`): under the rules I16 holds at 3, 6, 10
and 20 blocks; with `K1PassesOwn` it is broken after 3 steps at 6 blocks and 11 at 10.

The streams (`the_streams_hold_no_default_under_the_candidate`, pinned): (takes that borrowed,
cover steps, K6's losses, the largest, steps that broke I16 for a position of 10,000 atoms of
collateral or more, and for dust).

| rules | borrows | covers | K6 books | largest | I16 broken, not dust | dust |
|---|---|---|---|---|---|---|
| as written | 332 | 1,013 | 40 | 497,399 | 6 | 897 |
| candidate (D) | 320 | 403 | 21 | 148 | 0 | 31 |
| (D) with tenth steps | 297 | 1,036 | 37 | 168,041 | 0 | 601 |

**What (D) does not close.** (1) DUST: a position holding a handful of atoms of collateral
(seen: 19 base atoms worth 137 quote each, owing 2,518) loses more to one atom of rounding and
the fee's `ceil` than the whole cushion; every loss left under (D) is of this kind (148 atoms
at most). A rounding reserve in the line was tried and breaks I8's walk (the weakest index is
by `C / D`). Shapes at K3's run 5 line. (2) THE BORROW ABOVE THE WEAKEST (`adv_weakest`): a
large borrow raises `SD`, and with it the price after every cover; ann (owing 20,020,000) is
past I16 in the SAME action, as written and under (D) alike (3 worlds each). r4 section 3 says
such a borrow is never refused and "they are covered as section 5"; the sixth addition's
correction "covers before the action that causes them" is what would close it (the borrow
first covers whom it would put outside), or `protect_weakest` (refuses; off since run 3
because one parked position then blocks every borrow). Not built.

**Every adversarial report, counted** (`EX_I16=1`, worlds with no fault planted that broke I16
after a step or booked K6; `EX_HOLD=1` puts every world under (D); pinned figures of those
reports are the rules' as written, so under (D) this is a count, not a pass):

| report | as written | under (D) |
|---|---|---|
| `adv_gap`, `adv_deposit`, `adv_cover_grief`, `adv_drain`, `adv_clock` | 0 | 0 |
| `adv_notice_left`, `adv_notice_overlap`, `adv_notice_chain` | 0 | 0 |
| `adv_weakest` | 3 | 3 |
| `adv_backlog` (a real fall of 30%) | 2 | 0 |
| `adv_walk_residual` (the tweaks: band 5%, margin 1.10, ...) | 7 | 0 |
| `adv_cover_worst_price` (candidate C's shapes; the weakest long under a large borrow) | 26 | 22 |
| `adv_cover_worst_price_in_a_fall` | 8 | 0 |

**What r4 section 6 would change about the borrowers' loss** (2g, not built; candidate (C)
stays a measurement). I16 is about the debt being repaid; it does not make a cover cheap:
under (D) the walked borrowers still lose 19,739 to 5,475,231, because each cover sells into a
pool the walker moved and he buys it back. Section 6 is aimed at that: the trigger already
reads the average (built); NO CHASE keeps the pool's price on the side a reversal trades at
where it was before the cover, decaying over a window, so he cannot buy the collateral back at
the price his walk made; the SURCHARGE makes each push away from the average cost more than
the base fee. Neither changes who is covered or when; both move the walker's gain to the pool.
"Everything is covered first" then reaches a step further than default: the covered lose the
penalty and the fee, not the walk.

**Fault -> red (run 5, this piece).**

| fault | what goes red |
|---|---|
| `BandTwice` (9b reads the band at 5%) | `each_promise`: "adv-no-default, the band at 5%" (1 long owing 10,000,000, 600 s: I16 broken after 6 steps, K6 237,186) |
| `LegsPastBacklog` ((D) less (b)) | `each_promise`: "the legs go on past a position K1 left outside" (ninth walk: broken after 9 steps) |
| `K1PassesOwn` | `the_walkers_own_position`: I16 broken from 6 blocks on, 0 under the rules |
| `CoverNotToInside` ((D) less (a)) | the streams: K6's largest loss 168,041, asserted not dust |
| `CushionNotTied` | `the_tie_that_keeps_no_default`: a 5% band taken under (D) |
| `NoticeNotThinned` | `the_vector_runner_holds_no_default`: `notice-thins` step 26 |
| `InterestPastWeakest` ((D) less (c)) | `each_promise`: "adv-interest-at-the-line, all the interest charged" (ann at her line, a day of hourly pokes: as written she owes 10,011,274 and is outside her line; under (D) 10,010,000 and inside) |

**Checks (run 5, this piece).** `ex-vec check`: 179 vectors, 0 failed (I16 held in every vector
whose parameters keep the tie). `ex-vec coverage`: 0 not covered (rule 17 and 2g not looked
for). `ex-vec faults`: 172 caught, 0 still passing, 15 with no family (held by the crate's
tests; the five added here among them), 1 waits (`LossFromOwed`, needs a loss while lenders
are owed interest). Suite, logged: `ex model stage2: 228.9 s, pass, 118 tests`
(the two stream runs under (D) and the walks add about 70 s: the model bisects the cover on a
copy of the state).

**Not done in this piece.** The lend streams of `tests/lend.rs` step the model directly and are
not counted for I16; the notice reports are (0 worlds). No vector walks a pool for twelve
blocks at the default band, so the three planted causes are red in the model's reports, not in
`ex-vec faults`. The dust rule and "covers before the borrow that causes them" are written as
shapes, not built. `OWNER-2.md` (the coordinator's file) still says "bears no loss" as one of
two answers; it is not mine to change.

### Two batches of notices side by side (the coordinator's 20:00 line, shape (c))

Built, and it replaces the one-batch rule of the section above (kept as planted fault
`OldBatchDropped`). The level row is `SL`; the current batch `SN, E, base`; the older batch
`SN0, E0, base0`; `due`; `gacc, snapA`. A notice joins the current batch while that batch's
first end has not passed; after it, the notice starts a new batch, the batch that was current
becomes the older one and goes on counting by its own formula, and the batch that was the
older one is folded into `due`. Nothing is dropped: by then every member of the folded batch
has run out. The contract text is at W in actions-2.md (the 20:00 lines); events, schema and
the page's derivation follow (event 9 carries `SN0, E0, base0`; a page needs
`SL, SN, E, SN0, E0, due`).

"A third batch is never needed" is held three ways. (1) The checker's I11 fails on any order on
the `due` side whose notice still runs, after every step of every vector and stream. (2)
`a_third_batch_of_notices_is_never_needed` (tests/hand2.rs): 150 random schedules of 50 steps
on one level (give, end, cancel, new orders, time steps from ten minutes to over a day): 1,312
notices, up to 10 batches in a run, 375 new batches started while two earlier ones still had
members. A reference kept in the test, with as many batches as the schedule makes and no fold,
gives the level's count to the atom at every step. (3) `notice-rebase`, by typed figures.
What remains is the error inside ONE batch: it says "all run out" at its weighted mean end;
in the schedules at most 37,816 s before its last notice ended, and the level at most
954,616,666 quote atoms under the exact count (one order: 990,000,000); never over it.

`adv_notice_left` (three cases): unchanged, cost 0. `adv_notice_overlap`: unchanged (both
notices are one batch). `adv_notice_chain` (three orders of 4,900,000; A at 0 h, B at 17 h,
C at 29 h; exact count 7,350,000 before and after C's notice):

| rule | A | counts before / after C | beyond C's own at 2 h | nothing from | most under C's own | first cover | ann worth less at 0/6/12/24 h |
|---|---|---|---|---|---|---|---|
| built (two batches) | left | 6,329,166 / 6,329,166 | 582,826 | 24 h | 1 | 1 h | 0, 11,991, 13,034, 26,993 |
| built | ended | 7,350,000 / 7,350,000 | 2,041,666 | 24 h | 1 | 2 h | 0, 12,022, 18,811, 26,748 |
| shape (a), one batch | left | 6,329,166 / 4,900,000 | 0 | 24 h | 1 | 0 h | 4,716, 11,976, 13,019, 26,978 |
| shape (a) | ended | 7,350,000 / 4,900,000 | 0 | 24 h | 1 | 0 h | 11,143, 11,921, 18,659, 26,596 |
| the refused candidate | left | 6,329,166 / 6,329,166 | 582,826 | 11 h | 2,154,528 | 1 h | 0, 11,992, 23,919, 26,568 |
| the refused candidate | ended | 7,350,000 / 7,350,000 | 2,041,667 | 18 h | 921,354 | 2 h | 0, 12,022, 18,811, 26,706 |

The built rule has both: C counts for its whole 24 h and nothing leaves the count at C's
notice. (With A left, the older batch counts 7/24 of an order where 12/24 is exact: A's
overrun against B, the stated error of one batch; with A ended it is exact.)

The notice WITHOUT thinning (r4's own; `adv_notice_lump`, planted `NoticeNotThinned` beside
the built rule; one notice of 4,900,000 on a level it is 5%, 20%, 50% of):

| notice is | rule | base sold before the end / in its block | ann worth less at 12/23/24/30 h | the waiting trader |
|---|---|---|---|---|
| 5% | either | `giveNotice` is `not needed`: the order may leave at once | | |
| 20% | thinning | 11,389,026 / 0 | 37,191, 66,504, 66,616, 67,351 | -1,189 |
| 20% | no thinning | 2,428,537 / 10,253,989 | 12,839, 14,413, 74,816, 75,467 | -11,955 |
| 50% | thinning | 4,975,334 / 0 | 22,558, 27,787, 27,849, 28,172 | -1,189 |
| 50% | no thinning | 1,213,058 / 3,762,978 | 5,209, 5,996, 28,193, 28,530 | -1,189 |

The lump costs the covered borrowers 1.3% (50%) to 12% (20%) more by the end and leaves them
their positions 23 hours longer; a trader who waits for it gains nothing under either rule.
The level's notice state (seven scalars, batches, the side rule) buys that 1% to 12% and
nothing else by these figures. Not measured: a lump larger than the lend levels can buy, and
a walker in the hours before the known end. The paragraph is at W in actions-2.md.

Fault to red (family `notice`; the vectors are `notice-rebase`, `notice-run-out`, `notice-thins`):

| fault | vectors | tests/hand2.rs | tests/adv.rs |
|---|---|---|---|
| `OldBatchDropped` (shape (a)) | rebase, run-out | 1,980,000,000 where 2,970,000,000 is typed; the schedules | "a new notice drops nothing from the level's count" |
| `RebaseWhenAllOut` (the candidate) | rebase | 990,045,833 where 1,485,000,000; the schedules | "a notice counts for its whole time" |
| `NoRebase` | rebase, run-out | the same; 2,371,875,000 where 2,475,000,000; the schedules | the chain and `adv_notice_left` |
| `RebaseEarly` | rebase | 3,762,000,000 where 3,861,000,000; the schedules | the chain's pinned row |
| `RebaseWrongSide` | all three | 990,000,000 where 1,683,000,000; the level counts 0; the schedules; the lender streams (I11) | "ending the old notice changes no count" |
| `OlderNotCounted` | rebase | 1,732,500,000 where 1,980,000,000; the schedules | "a new notice drops nothing" |
| `FoldNever` | rebase (I11) | 2,970,000,000 where 990,000,000; the schedules | none |
| `EndNoticeKeepsWeight` | all three | 495,000,000 where 1,683,000,000; the lender streams (I11) | as before |
| `NoticeSpillOff` (no family) | none | `a_lowered_notice_period_leaves_no_shares_behind`: the older batch keeps an order's shares | none |
| `NoticeNotThinned` | rebase, thins | none | "no hour takes more than a 24th of the noticed order from the count" (new), and as before |

`DueStillCounted` is removed: with nothing dropped no running order is on the `due` side.
The lender streams (tests/lend.rs) let a notice run to its end two times in three before
`endNotice`: 13 notices given, 9 ended in the 24 streams (run 4: 15 and 2).

Changed vectors: `notice-rebase` rewritten; `notice-run-out` in event 9's figures and its
note (the run-out batch is the older one, not `due`); twelve in the three new fields only.
`ex-vec check`: 179 vectors, 0 failed. `ex-vec coverage`: 0 not covered (rule 17 and 2g not
looked for). `ex-vec faults`: 174 caught, 0 still passing, 15 held by the crate's tests, 1
waits (`LossFromOwed`).

Suite (logged, "run 5: two notice batches"): pass, 120 tests, 168.2 s.

### The 21:00 decisions, part one: the least cover (K3), legs that end (K1a), the tie in rule 21; interest in full, measured

The coordinator's 21:00 decisions, points 1, 2, 4 and 7, are rules of the model now, with no
switch (`s2.hold` is gone); point 3 is measured; points 5 (dust) and 6 (covers before the
action that causes them) are NOT built and are what still breaks "no default" below. The
dated lines are in actions-2.md at K3, K1 (K1a), rule 21, I16, C4, C5, K6 and the list of
texts, and in vectors-2.md.

**K3, the least cover (point 1).** No closed form: the amount raised enters M3 through the
reserves after the sale, the levels filled (each fill lowers `B`), the fee and the penalty.
The rule is the search, stated at K3 to the atom: `fit(a) = D` when `D - a < least`, else
`a`; `ok(a)`: the step with `T = fit(a)`, as a trial, leaves no debt or the position inside;
`lo = min(least, D)`; if `ok(lo)` then `T = fit(lo)`; else `hi = D`, halve with
`mid = lo + floor((hi - lo) / 2)` (`ok` moves `hi`, else `lo`) while `hi - lo > 1`;
`T = fit(hi)`. At most 65 trials, no row read twice, nothing sent. A step leaves the
position AT its line; the next clock step's interest puts it outside again.

**K1a, legs that end (point 2).** Somebody is outside: a weakest position of either token is
not inside, as the state stands.

| stopped | how |
|---|---|
| `take` (spot), `take` (margin, a borrow), `placeLimit`'s crossing legs, `enterPool`'s conversion | K1 first; if somebody is outside after it the legs end before the first: accepted, `stopped` 2, nothing traded, the covers and the clock step stand |
| `toSpot`, `withdrawMargin`, `cancel` (and `cancelAll`) of a lend order in an open generation whose token's weakest is outside | no K1; refused `covers come first` |

Never stopped: `payBack`, `toMargin`, `cancel` of any other order, `claim`, a `placeLimit`
that rests, an `enterPool` in proportion, `exitPool`, `claimExit`, `cancelExit`,
`giveNotice`, `endNotice`, `cover`, `poke`, `openMargin`, `credit`, `setParams`, `setOpen`,
`open`, `createMarket`, `setMaxLevels`, a deposit.

**The tie (point 4).** Rule 21 refuses parameters outside `MarginParams::holds`; equality is
allowed; the defaults are unchanged. What became `bad params` and where it went:

| vectors | before | now |
|---|---|---|
| `band-speed-zero` | `speedPpm` 0 | and `debtLimitPpm` 0 |
| `borrow-flip`, `cover-before-take`, `cover-penalty-own`, `cover-step-levels`, `cover-step-minimum`, `cover-step-tenth`, `cover-step-whole`, `wall-cover-step` | `speedPpm` 50,000 | and `maintenanceMarginPpm` 1,110,000 |
| `rounding-2-one-atom`, `line-weakest-order` | `accrueMax` 2,592,000 at 100% a year | and both margins 1,830,000 |
| `lend-earn-pool-short` | `accrueMax` 2,592,000 at 500% a year | and both margins 5,110,000; `noDefaultWaits` |
| `params-bad-each` | accepted edges past the tie | set beside `debtLimitPpm` 0 or a margin that holds; one refused step more |
| `band-reserve-lent`, `loss-reaches-lost` | the band off | the same, BY HAND (`config.byHand`) |
| `cover-penalty-capped` | a band of 5% at the default margin | the same, by hand (K5's cap is not reached under the tie) |
| `loss-pot-then-reserve` | a band of 5% at the default margin | REWRITTEN, the band off by hand: K6 books 25,696,649,800 (`toLost` 0) |

Refused, one for each line: `tie-band-off` (`TieBandOff`), `tie-cushion` (`CushionNotTied`),
`tie-interest` (`TieInterest`), each with the edge to the atom.

**Point 3, measured: interest in full.** Candidate (D)'s part (c) is removed. With K3, K1a
and the tie, and the order as it stands (the clock step charges; the cover that follows is
K1 of an action that takes or of `payBack`, or `cover`):

| where | I16 broken | unpaid on the way | K6 |
|---|---|---|---|
| the nine walks (`adv_no_default_walk`) | 0 | 0 | 0 |
| the walker's own position, 3, 6, 10, 20 blocks (`the_walkers_own_position_now`) | 0 | 0 | 0 |
| the gap families (`adv_gap`), the fall, the drain, the clock, cover-grief (worlds held) | 0 | 0 | 0 |
| the streams, 12 seeds of 1,500 steps, positions that are not dust | 0 (before 21:00: 6) | | |
| the streams, dust (waits for point 5) | 30 steps | | 18 times, 148 atoms at most (before 21:00: 40 times, 497,399 at most) |
| ONE long of 20,020,000 at its line, a month of one poke an hour and no action that covers (`adv_interest_in_full`) | from hour 137 | 4,094,744 | 4,113,408 at the first take after it |
| the same with 5,005,000 owed (the rate at its floor) | never (outside all 720 hours) | 0 | 0 |
| either, with K1 following every clock step (`s2.clock_covers`, model only, off) | never; never outside at an hour's end | 0 | 0 (593 cover steps in the month for the larger) |

The poke case is the smallest in which full interest breaks "no default" as the rules
stand. The mend offered at C4 (K1 follows the interest in every clock step) is built behind
the switch and measured there only; it changes section 6's bounds for every action.

**What still breaks I16, pinned.** Dust in the streams (above; point 5). The borrow above
the weakest (`adv_weakest`, `WEAKEST`; point 6): after mal's borrow of 25,000,000 ann
(20,020,000 owed, 33,113,900 of collateral) cannot be covered in full; one cover step takes
her inside and costs her 3,097,743 (before 21:00: 16 steps, 3,217,774). A slice of the exit
queue (`lend-earn-pool-short` step 10, `an_exit_slice_leaves_a_position_short`): bob owes
1,754,731,693 with 312,270,403 of collateral; not in the decision's list, written at C5.
Interest with nobody covering (above). Every other world of tests/adv.rs, tests/k2.rs and
tests/lend.rs that runs the rules as they stand is HELD: a step that breaks I16 or books a
loss panics (`World::held`).

**What it costs (the nine walks; borrowers' worth at the price outside).**

| longs, owed, blocks | before 21:00 | the rules now | longest outside (nobody can take) | walker's sales ended, of 12 |
|---|---|---|---|---|
| 1, 10,000,000, 6 s | -38,275 | -38,177 | 0 s | 0 |
| 1, 10,000,000, 60 s | -196,340 | -144,939 | 60 s | 0 |
| 1, 10,000,000, 600 s | -1,484,143 | **-1,626,680** | 0 s | 0 |
| 1, 40,000,000, 6 s | -285,001 | -97,110 | 0 s | 0 |
| 1, 40,000,000, 60 s | -175,672 | **-391,916** | 0 s | 0 |
| 1, 40,000,000, 600 s | -5,366,573 | **-5,476,005** | 0 s | 0 |
| 20, 40,000,000, 6 s | -21,663 | -20,746 | 0 s | 0 |
| 20, 40,000,000, 60 s | -108,806 | -31,654 | 360 s | 8 |
| 20, 40,000,000, 600 s | -5,845,050 (I16 broken after 12 steps, 145,372 unpaid) | -103,552 | 2,400 s | 10 |

The three in bold are where the borrowers lose more than before the decisions. With the
band read at 5% (`BandTwice`) one of the nine breaks I16 (20 longs, 6 s, one step).

**K2 and K2a under the rules now** (`the_committed_depth_now`): under the rules the six
cases of the committed depth end with nothing unpaid, booked or short. With K2 and K2a
planted off K6 books 72,712, 12,483,468 and 12,463,691 in three of them: K2 still keeps the
levels. K2a planted off ALONE changes none of the six to the atom: K1a ends what K2a ends
(question at K1a). The comparisons of runs 2 to 4 (tests/k2.rs; `adv_walk_residual`; the
cover-worst tables) stand on `run4()`, the rules of their time planted, and pass with their
pins unchanged: the six planted faults reproduce the rules before 21:00 to the atom.

**The notice reports re-pinned** (covers are larger and fewer legs go on): `adv_notice_left`
46 cover steps a day (14), `adv_notice_overlap`, `adv_notice_chain`. `adv_notice_lump`: the
level is read around the taker's sale too (its K1 fills from the level). A trader who waits
for a notice's known end still gains nothing: with thinning -1,069 and -1,148, without
-10,579 and -3,983.

Fault to red:

| fault | vectors (`ex-vec faults`) | crate tests |
|---|---|---|
| `CoverNotToInside` | 16 fail, 9 of family `cover` | the streams: K6 books a loss that is no dust |
| `CoverOneShort` | 15 fail, 8 of family `cover` | |
| `LegsPastBacklog` | `hold-take-ends` | the ninth walk breaks I16; with `K1PassesOwn`, the walker at ten blocks |
| `TakeOutPastBacklog` | `hold-take-ends` and one more | |
| `PayBackHeld` | `hold-take-ends` and three more | |
| `K1Unbounded` (moved to family `hold`) | `hold-take-ends` | "K1 made 7 cover steps in one action" |
| `TieBandOff`, `CushionNotTied`, `TieInterest` | `tie-band-off`, `tie-cushion` and `params-bad-each`, `tie-interest` | `the_tie_that_keeps_no_default` |
| `K1PassesOwn` | two of family `cover-before` (first: `cover-before-k2`) | her own sales no longer cover her (`the_walkers_own_position_now`) |
| `BandTwice` | 13 fail (it names no family) | the seventh walk breaks I16 |
| `K2aOff` | none fails | red only on `run4()`, where the legs go on |
| `OldBatchDropped`, `OlderNotCounted` | as before | now checked by the words of the promise each trips: "a new notice drops nothing from the level's count: 6329166 before it, 4900000 after" |

`InterestPastWeakest` is removed.

**What the text did not decide** (the smallest reading is built; each question is at its
rule in actions-2.md with its shapes):

1. K3: no closed form exists, so the search is the rule (65 trials at most).
   `cover_step_ppm` is no longer read. Shapes: (a) strike it [built: kept in the row, not
   read]; (b) keep it as the floor of the search (a step takes at least that part).
2. K1a, taking out of a margin row and a lend order's withdrawal (`toSpot`,
   `withdrawMargin`, `cancel` of a lend order): (a) refused `covers come first` with no K1
   [built]; (b) K1 first, refused if somebody is still outside; (c) K1 first, accepted with
   nothing moved, as a trade is.
3. K1a does not place `claim`, `exitPool` and its queue's slice, `giveNotice`, `endNotice`,
   `setParams`: never stopped [built]. The slice of the exit queue takes reserves and can
   leave a position short (`lend-earn-pool-short` step 10): a finding at C5, the mend (the
   slice waits while somebody is outside) offered as text, not built.
4. K2a: where COVER is open K1a ends what K2a ends (planted off alone it changes nothing).
   (a) keep both [built]; (b) strike K2a.
5. `covers_per_action` 0 is valid: then only `cover` covers, and every action that takes
   ends while somebody is outside. (a) allowed [built]; (b) rule 21 asks at least 1.
6. Point 3, "the cover step in the same clock step after the interest": (a) the order as it
   stands, the cover is K1 of the action [built, the default]; (b) K1 follows every clock
   step, `poke`'s and `payBack`'s too (`s2.clock_covers`, model only, measured in the poke
   case; it changes section 6's bounds; not run on the streams); (c) an outside position's
   interest waits (not built).
7. Point 4, "creation refuses": `createMarket` carries no parameters, the defaults hold;
   the three refused vectors are `setParams`.
8. Under the tie K5's cap and K6 are not reached (dust apart), so their accounting vectors
   are made by hand (`config.byHand`, model only, named in each note). Whether the service
   needs those paths at all is for points 5 and 6.
9. The count of vectors that became `bad params`: the decision says 15; 16 were found, and
   the accepted edges of `params-bad-each` beside them (the table above).

**Checks.** `ex-vec check`: 183 vectors, 0 failed. `ex-vec coverage`: 33 rules and 25
refusal texts looked for, 0 not covered (`pool is lent out` cannot be reached, as before;
rule 17 and 2g are not looked for). `ex-vec faults` (194 faults): 181 caught by a vector of their family, 0 still passing, 12 that
name no family and are held by the crate's tests, 1 waits (`LossFromOwed`, for the rule of
the loss). The suite through the logger
("run 5: cover to inside, legs end, the tie"): pass, 123 tests, 1 ignored (the long run),
209.8 s.

**The long run, for another machine** (about 1.7 s a seed; 6 seeds here gave non-dust
breaks 0, dust `[171, 249, 11, 148, 0, 7]`), as in "Building" above with the host's target:

    cd packages/user/Ex/model
    EX_SEEDS=1000 cargo test --offline --locked -p ex-model --target aarch64-apple-darwin \
      --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture

**Not built here** (part two): point 5 (dust), point 6 (covers before the action that
causes them), and I16 and "K6 books nothing" asserted in every walk and stream by default.
What stands between the tree and that end is exactly the pinned list above: `noDefaultWaits`
on `lend-earn-pool-short`, `World::held = false` in the worlds of `adv_weakest` and
`adv_interest_in_full`, the dust column of `the_streams_hold_no_default`, and the by-hand
vectors.

### The 21:00 decisions, part two: the least position (point 5), covers before the action (point 6), no default by default

Points 5 and 6 of the coordinator's 21:00 decisions are rules of the model now, with no
switch, and "no default" (I16) and "K6 books nothing" are asserted after every step by
default. The dated lines are in actions-2.md at P, M4 (h), K1 (K1b and what it makes of its
neighbours), K3, K6 (the THEN), rules 9m, 12, 15 and 21 and the list of texts; in
service-2.schema (`minPosition`), live-2.md (R-D) and vectors-2.md. The 21:50 and 22:30 lines
(no thinning; the clock, the slice, and the rest) are NOT built here.

**Point 5, the least position.** A market parameter `min_position` (`minPosition`, u32,
ATOMS of either token; default 10,000; the 38th field, after `protect_weakest`). A position
that owes `t` is OF SIZE when `debt(t) >= min_position` and `held[c] >= min_position`. M4 (h):
the owner's own action may not open a position or leave it under that, unless it closes it
whole: `position too small` (a margin take, `toSpot`, `withdrawMargin`, `toMargin` of the
owed token, `payBack`). K3: a cover step whose least amount would leave the position owing
and not of size takes the whole debt. Rule 21, line (4): the floor,

    min_position >= ceil((4 * cover_levels_max + 5) * 1,000,000 / slack)
    slack = (maintenance_margin_ppm - 1,000,000)
          - ceil(speed_ppm * 1,000,000 / (1,000,000 - debt_limit_ppm))
          - ceil(rate_ceiling_ppm * accrue_max / 31,536,000)

The bound: a cover step makes at most `2 * Lc + 1` legs (`Lc` level legs, a pool leg before
each and after the last); a leg rounds twice against the position by less than an atom each
(a sale: proceeds down, fee up; a purchase: cost up, fee up); the repayment rounds twice and
the debt is counted up: `4 * Lc + 5` atoms a step. Steps: one (the search's test is exact, so
a step never leaves what it found short; between steps the cushion is spent by the price and
the interest, which the tie's lines (2) and (3) bound). Against what those two leave of the
cushion. The defaults: 55,000 - 50,000 - 571 = 4,429 ppm; 37 atoms; floor 8,355. What is
claimed is the bound of one step; that nothing is booked over sequences is measured below.

**Point 6, K1b.** Where K1 runs before the first leg of a `take`, a `placeLimit` that takes
or an `enterPool` that trades, and the market has debt: the action's own legs are run as a
trial on a copy; while the trial leaves a weakest position (quote, then base) not inside,
that position gets one cover step now, at the state before the action, of the least amount
after which the trial leaves it inside (K3's search with the legs added to its test), if a
step of `covers_per_action` is left; if none is left the legs end before their first
(accepted, `stopped` 2). Work: at most `n + 1` trials of the legs and `n` searches of 66
trials (`n = covers_per_action`), reading only the rows the action touches and the two
weakest; no transfer or event more than K1 already allows.

**What it costs: the nine walks** (`adv_no_default_walk`; the borrowers' loss; the longest
time somebody was outside, while which every take ends; the walker's twelve sales ended):

| walk | before 21:00 | part one | the rules | longest outside, part one / now | sales ended |
|---|---|---|---|---|---|
| 1 long owing 10,000,000, 6 s | -38,275 | -38,177 | -38,177 | 0 / 0 s | 0 / 0 |
| 1 long, 60 s | -196,340 | -144,939 | -144,907 | 60 / 0 s | 0 / 0 |
| 1 long, 600 s | -1,484,143 | -1,626,680 | -1,626,436 | 0 / 0 s | 0 / 0 |
| 1 long owing 40,000,000, 6 s | -285,001 | -97,110 | -97,807 | 0 / 0 s | 0 / 0 |
| 1 long, 60 s | -175,672 | -391,916 | -391,858 | 0 / 0 s | 0 / 0 |
| 1 long, 600 s | -5,366,573 | -5,476,005 | -5,476,005 | 0 / 0 s | 0 / 0 |
| 20 longs owing 40,000,000, 6 s | -21,663 | -20,746 | -20,746 | 0 / 0 s | 0 / 0 |
| 20 longs, 60 s | -108,806 | -31,654 | -31,654 | 360 / 360 s | 8 / 8 |
| 20 longs, 600 s | -5,845,050 | -103,552 | -103,552 | 2,400 / 2,400 s | 10 / 10 |

The three walks where the decisions cost the borrowers more than the rules before them are
the third, fifth and sixth (by 142,293, 216,186 and 109,432). Points 5 and 6 move no walk by
more than 697 (the fourth, against the borrower); the 60 s of the second walk are gone (its
cover is made before the sale that would have caused it). The longest time nobody could take
is still 2,400 s, the ninth walk: twenty positions and two steps an action.

**The streams** (flavour 5, seeds 11 to 22, 1,500 steps each; `the_streams_hold_no_default`):

| | before 21:00 | part one | the rules | least position planted off |
|---|---|---|---|---|
| takes that borrowed | 332 | 324 | 182 | 323 |
| cover steps | 1,013 | 411 | 160 | 438 |
| of them, the whole debt | 59 | 65 | 26 | 61 |
| K6's losses (the largest) | 40 (497,399) | 18 (148) | 0 | 20 (148) |
| steps that left a position short | 903 | 30 (dust) | 0 | 30 (dust) |
| takes ended before their first leg | 0 | 12 | 3 | 9 |
| `covers come first` | 0 | 79 | 18 | 72 |
| `position too small` | 0 | 0 | 222 | 0 |

The dust cases are gone. The least position costs these streams 142 of 324 borrows: one
amount in five that they draw is under 41 atoms, and two of their four markets have a
reserve of some 49,000 atoms of one token, where 10,000 atoms a side is a fifth of the
reserve. In a market of coarse atoms the least position all but closes borrowing. (The
streams' "worked enough" floors for flavour 5 are lowered to what three seeds now give: 45
borrows, 50 cover steps, 11 `payBack`s; the generator was not taught to draw amounts of
size.) With K3's tenth steps planted the streams book nothing either, now: 34 takes end
before their first leg where the least cover ends 3.

**The borrow above the weakest** (`adv_weakest`): ann loses 3,051,005 (part one 3,097,743
with I16 broken after the step; before 21:00 3,217,774); the attacker, paid the reward of
the cover his own borrow causes, gains 2,966,052 alone, 399,120 beside an arbitrageur (part
one: -16,024), 3,051,004 holding the pool's shares. `protect_weakest` on refuses the borrow.

**Fault -> red.**

| fault | red in |
|---|---|
| `LeastOff` | `least-position` (2 vectors fail); the streams: 30 steps short and 20 losses come back |
| `CoverLeavesDust` | `least-cover-whole` |
| `LeastUnderFloor` | `least-floor`; `the_tie_that_keeps_no_default` (typed: 8,355 / 8,354) |
| `NoCoverAhead` | `ahead-borrow` (3 vectors fail); "adv-weakest, no cover before the borrow": I16 broken at step 30, ann owes 20,020,000 with 33,113,900 |
| `CoverAfterCause` | `ahead-borrow` (4 vectors fail); "adv-weakest, the cover made after the borrow": ann loses 3,097,743 where 3,051,005 |
| `CausePastBound` | `ahead-borrow` (the take with no step left runs) |
| `LegsPastBacklog` (K1a's; planted in K1b's last sentence too) | `hold-take-ends`; "adv-no-default, the legs go on past a position K1 left outside" |

**Where the two are asserted, and every exception by name.** `ex-vec check` for every vector
but the four `config.byHand` ones (`band-reserve-lent`, `cover-penalty-capped`,
`loss-pot-then-reserve`, `loss-reaches-lost`) and `lend-earn-pool-short`; `World` for every
world under the rules as they stand but `lent_whole` (`by_hand`: the band off past rule 21)
and `pokes_at_the_line`; every stream of tests/fuzz2.rs (all six flavours), tests/lend.rs and
tests/k2.rs (`streams_of_takers` and `what_k2a_costs_a_taker` under the rules; their run 4
comparisons stay as they were), with the seed in the failure. WAITS FOR THE COORDINATOR, the
same two findings as part one: (1) the clock: `pokes_at_the_line` (`adv_interest_in_full`),
and three clock steps of `streams_of_lenders` in 24 seeds (the first: seed 4, step 231, a
keeper's `endNotice`; ann owes 10,757,980 quote with 13,556,755 base; a `poke` alone at that
time leaves her short too, which is the test the stream applies before it excuses a step);
(2) the exit queue's slice: `lend-earn-pool-short` (`noDefaultWaits`). K1b closes neither.

**What the text did not decide** (shapes; the first of each is built).
1. What the least measures: (a) collateral and debt, one parameter; (b) the collateral alone,
   as the decision's words (a debt of 5 coarse atoms then stays possible); (c) one a side.
2. A remainder under the least that the owner did not make (a stranger's deposit; a raised
   parameter): (a) left, and the owner's next move out is refused until he repays or adds;
   (b) the next cover of it takes all (it does already, when it is outside).
3. The tie's lines (2) and (3) at equality together ask 100.9% of the cushion: (a) line (4)
   refuses such parameters (the defaults with `accrue_max` 34,689); (b) (3) is read against
   what (2) leaves.
4. Which actions get K1b: (a) those with legs; (b) every action that moves another's line
   (the 21:50 line, C (i), says so for a notice's end; the 22:30 line, C, says not for the
   exit's slice).
5. How "would cause" is found: (a) the whole action as a trial; (b) the borrow alone; (c)
   the cover after the legs (planted).
6. Who is paid for a K1b step: (a) the sender, as K1 (the borrower above the weakest is paid
   for the cover he causes); (b) nobody (the penalty whole to the pot).
7. K2 and K2a beside K1b: (a) kept; (b) struck: in the six cases of the committed depth
   K1b alone leaves nothing unpaid (2, 7, 1, 2, 5, 1 trades ended against 10, 10, 1, 9, 10, 1).
8. Coarse atoms: (a) the least in atoms, whatever the reserve; (b) a least reserve asked at
   market creation; (c) a least a token.
9. `covers_per_action`: (a) one count for K1 and K1b; (b) a count of its own for K1b.

**Checks.** `ex-vec check`: 188 vectors, 0 failed. `ex-vec coverage`: 33 rules and 25
refusal texts looked for, 0 not covered (`position too small` for each of its five actions).
`ex-vec faults` (200 faults): 187 caught by a vector of their family, 0 still passing, 12
that name no family, 1 waits (`LossFromOwed`). The suite through the logger ("run 5: least
collateral, covers before the action, no default by default"): pass, 123 tests, 1 ignored (the long run), 306.5 s on a loaded machine (270.9 s the run before the last addition to tests/k2.rs).

**The long run, for another machine** (about 2 s a seed, so 30 to 40 minutes; every stream
asserts the two after every step and the first failure carries its seed; 12 seeds here: 182
borrows, 160 cover steps, nothing short, nothing booked):

    cd packages/user/Ex/model
    EX_SEEDS=1000 cargo test --offline --locked -p ex-model --target aarch64-apple-darwin \
      --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture

**Not done.** No typed-figure test of K1b in tests/hand2.rs (its figures are the vector
`ahead-borrow` and the report `adv_weakest`). The corner of point 5 that is reasoned and not
closed: a debt under the least that its owner did not make, and a large move against it. The
measuring aid `EX_DUST` of tests/fuzz2.rs stays (it prints, it asserts nothing).


### The 22:30 decisions A, B, C: the clock covers, the interest bound, the exit slice held

The coordinator's 22:30 decisions A, B and C are rules of the model now, with no switch
(`s2.clock_covers` is gone). D to H of the same text are NOT built here. The dated lines
(`A2c 2026-12-19 (run 5)`) are in actions-2.md at I16, C1 (K1c), C4 (C4b and the crowd's
finding), C5, K1, K6, rules 14, 18s and 19 and section 6, and in vectors-2.md.

**A, the clock (K1c).** After C6, when C4's figure was over 0 for either token and COVER is
open, the clock step does K1, whatever the action: up to `covers_per_action` steps, weakest
first, the sender's own position passed over, the sender paid the rewards, one count with
the action's own K1. Section 6's new rows: C1 may send K1's transfers (`k * (Lc + 4)` and a
look's repayment for each of two positions; the checker: `Lc + 6` a cover step the clock
made, and 2); every action that steps the clock may carry `k * (Lc + 6) + 2` [30] transfers
beyond its own row (`toMargin`, `toSpot`, `withdrawMargin`, `credit`, `poke`, `openMargin`,
`giveNotice`, `endNotice`, `setParams`, `setOpen`, a lend order's `cancel` and `claim`,
`exitPool`, `claimExit`, `cancelExit`, `cover`); a margin `take` and `payBack` keep their
rows (the count is one); events: `k * (2 * Lc + 4)` [40] of cover steps in any such action;
work: one K1 and C4b's search (at most 66 walks W a token). The checker counts the clock's
transfers apart from the action's own row (`Outcome.more.clock`), so `InterestInTwo` is
still seen by the row of a lend order's claim.

**B, the interest bound (C4b).** No closed form (the debt is a ceiling, the levels a step
function, the inequality a cubic): the bounded search is the rule. `can(j)`: I16's test for
`weakest(t)` with `SD + j`. `can(I)`: charge `I`; not `can(0)`: charge 0; else bisect
`lo = 0, hi = I`, `mid = lo + floor((hi - lo) / 2)`, keep `lo` while `can(mid)`, until
`hi - lo <= 1`; charge `lo`. What is not charged is not carried. The checker has its own copy
(`check2::charged`); I7 names a step that charged another figure.

Where it binds and what lenders forgo:

| where | binds | interest not charged |
|---|---|---|
| the nine walks, the rules | never (asserted) | 0 |
| borrow-and-cover streams, 12 seeds x 1,500 steps, the rules | never | 0 |
| the same streams, the rules before 21:00 planted / part one planted | 23 clock steps / 1 | 4,422 / 1 |
| lender streams, 24 seeds | 2 clock steps | 106 (55,571 charged) |
| pokes at the line, 20,020,000 owed, 720 hours, the rules | never | 0 |
| the same, A planted off (B alone) | from hour 137, 584 hours | 6,907,108; nobody short |
| the same, A and B planted off (before 22:30) | - | short from hour 137, K6 books 4,113,408 |
| the crowd, 1 to 100 at the line | never | 0 |
| the crowd, 150 / 200 at the line | from hour 71 (12 hours) / 64 (196 hours) | 67,703 of 15,015,000 / 1,618,073 of 20,020,000 |

The pokes (`adv_interest_in_full`, pinned `POKES`; hours ended outside the line, cover
steps, owed at the end):

| owed | the rules | A off | B off | A and B off |
|---|---|---|---|---|
| 5,005,000 | 0, 2, 4,987,439 | 720, 1, 4,988,740 | 0, 2, 4,987,439 | 720, 1, 4,988,740 |
| 20,020,000 | 0, 593, 7,238,581 | 720, 1, 17,954,589 | 0, 593, 7,238,581 | 720, 1, 0 (K6: 4,113,408) |

**The crowd** (`adv_crowd`, pinned, 1 to 40; `adv_crowd_long`, measured, beyond). N longs of
100,000 quote at their line in one block, the rate at its ceiling, one stranger's poke an
hour, nobody trading:

| N | hours | A alone (B planted off): short | A and B: short | cover steps | most outside at an hour's end | the bound |
|---|---|---|---|---|---|---|
| 1 | 240 | never | never | 10 | 0 | never binds |
| 2 | 240 | never | never | 20 | 0 | never |
| 10 | 240 | never | never | 100 | 8 | never |
| 40 | 240 | never | never | 346 | 38 | never |
| 100 | 300 | never | never | 600 | 99 | never |
| 150 | 450 | from hour 71, 108 hours | from hour 71, 8 hours, BY AN ATOM | 900 | 149 | hour 71, 12 hours |
| 200 | 600 | from hour 64, 526 hours | from hour 64, 188 hours, BY AN ATOM | 1,200 | 199 | hour 64, 196 hours |

A FINDING: "with A and B it must be never" does not hold to the atom beyond 100 at the
line. The first case typed (N = 200, hour 64): crowd34 owes 103,742 with 165,405 base;
`z` = 79,274,930; reference reserves 101,368,854 and 98,649,733; I16's inequality fails by
5.6 millionths, and holds with one atom less of debt. The cause: C4b asks I16's test of
`weakest(t)`, the first of an index kept by shares; I16 rounds each position's debt up by
its own atom; when the bound binds the weakest is left exactly at the edge and a position
within an atom of it fails. Under A alone the shortfall is real and grows; under A and B it
is the atom and does not grow. K6 books nothing in either. Not tuned away; shapes at
actions-2.md C4b ((a) the test asks `ceil(PPM / (min_position - 1))` ppm more; (b) I16
stated up to an atom of a position's own debt, as M3's line is; (c) the first few of the
index). Verified by arithmetic for the first case at 200 only; the 8 and 188 hours are
taken to be of the same kind (no interest is charged while they stand), not each checked.

**C, the exit slice.** A slice leaves `SD[t] * 1,000,000 <= debt_limit_ppm * R[t]` for both
tokens (both kinds of slice; where `SD` is already over, it takes nothing). It CLOSES both
cases: `lend-earn-pool-short` holds "no default" after every step with no mark (the mark
`noDefaultWaits` and its code are gone), and `an_exit_slice_leaves_a_position_short` is now
`an_exit_slice_no_longer_leaves_a_position_short`; with the rule before planted the runner
fails the vector at step 10 (K6 books 27,110,818). The first shape ("no more than leaves
`weakest(t)` inside its line") was not needed and is not built. The wait it adds: no figure
of any other vector or test of the exit families changed. In `exit-queue-debt-limit` half of
what waits is paid at 600 s where all but 0.4% was; the rest waits for as long as the debt
stands (paid at 1,202 s and 2,809 s there, by the borrower's repayments). In
`lend-earn-pool-short` 975,127,108 of 999,000,000 shares are paid by the first slice where
987,563,554 were. THE RULE SETS NO BOUND IN TIME ON THE WAIT: it ends when the debt falls or
the reserve grows. Not measured in the streams (no stream counts a leaver's wait).

A consequence, reported: 7L's `pool is lent out` at a lender's `claim` is reached by no
vector under these rules (the row ran short only when a slice had taken the reserve to what
is lent and interest then carried the debt past it). The refusal stays in the model; the
coverage tool lists it as not reached; `the_pool_row_short_of_interest` (tests/hand2.rs)
reaches it with C, B and A planted off, and `InterestPoolUnchecked` is held by that test.

**The exceptions of the default assertion that remain**, by name: the four vectors written
by hand past rule 21 (`config.byHand`: `band-reserve-lent`, `cover-penalty-capped`,
`loss-pot-then-reserve`, `loss-reaches-lost`) and the by-hand world `lent_whole` of
tests/adv.rs. The clock's are gone (`pokes_at_the_line`, the three steps of
`streams_of_lenders`), and the slice's mark. Worlds run with a rule planted off are not held,
as before. Two test aids hold the clock's K1 back for ONE step so that a state can be read
or set up, in worlds still held to "no default": `tick` (the notice reports read the level
between the hour's thinning and the covers; the grief report sets up seven positions
outside at once); and where a report needs a position outside, its owner pokes
(`until_outside`, `drained_by_pokes`).

**The streams' floors.** The borrowing flavour draws amounts of size (at or over the
market's least position, nine times in ten). In the 12 seeds of `the_streams_keep_every_
invariant`: 113 takes that borrowed, 61 cover steps, 32 `payBack`s. The floors: borrows 50,
cover steps 40, `payBack` 20 (accepted and repaid), `cover` accepted 5. Covers do not go
back to 80: a cover step takes the least that leaves the position inside (one step where a
tenth of the debt took several), and since 22:30 the clock's K1 makes most of them (5 of 202
`cover`s sent find something). In `the_streams_hold_no_default` (seeds 11 to 22) the rows
are re-pinned for the new draws: the rules 429 borrows, 223 cover steps, nothing short,
nothing booked, 252 `position too small`.

**COSTS.**

| walk | borrowers, before 21:00 | borrowers, now | longest time nobody could take | sales ended |
|---|---|---|---|---|
| 1 long owing 10,000,000, 6 s | -38,275 | -38,177 | 0 s | 0 |
| 1 long, 60 s | -196,340 | -144,907 | 0 s | 0 |
| 1 long, 600 s | -1,484,143 | -1,626,436 | 0 s | 0 |
| 1 long owing 40,000,000, 6 s | -285,001 | -97,807 | 0 s | 0 |
| 1 long, 60 s | -175,672 | -391,858 | 0 s | 0 |
| 1 long, 600 s | -5,366,573 | -5,476,005 | 0 s | 0 |
| 20 longs owing 40,000,000, 6 s | -21,663 | -20,746 | 0 s | 0 |
| 20 longs, 60 s | -108,806 | -31,654 | 360 s | 8 of 12 |
| 20 longs, 600 s | -5,845,050 | -103,552 | 2,400 s | 10 of 12 |

(No walk figure moved by an atom in this run: a take's own K1 was there already, and the
bound never binds in them.) Interest lenders forgo under B: the table above (0 wherever K1
comes in time; 6,907,108 of a 20,020,000 debt in a month of pokes with no K1; 1,618,073 of
20,020,000 in 600 hours of the crowd of 200). Longest exit wait under C: none added in the
exit families' existing cases; unbounded in time by the rule (above).

**Vectors.** 191 (three new: `clock-covers`, `interest-bound`, `exit-queue-debt-limit`).
Changed: `lend-earn-pool-short`, `notice-thins`, `least-cover-partial`, `least-cover-whole`,
`cover-step-levels`, `shares-2-on-plain-token`, `shares-2-on-share-token`, and by hand
`band-reserve-lent`, `cover-penalty-capped`, `loss-pot-then-reserve`, `loss-reaches-lost`
(vectors-2.md says what changed in each).

**Fault -> red.**

| fault | red in |
|---|---|
| `ClockNoCover` | `clock-covers` (figures); `a_poke_covers_after_the_interest`; "adv-interest-in-full, no K1 after the clock's interest" (outside at every hour's end) |
| `InterestBoundOff` | `interest-bound` (I7: SD 1,885,356,857 where 1,805,064,216); `interest_stops_at_what_the_weakest_can_pay`; "adv-interest-in-full, the bound off" (short from hour 137) |
| `InterestBoundAtLine` | `interest-bound` (the first poke is cut); "adv-interest-in-full, the bound at the line" (binds in hour 1); "adv-crowd, the bound at the line" (one position forgoes) |
| `InterestBoundOther` | `interest-bound` (in full, read from dave); "adv-interest-in-full, the bound read from another" |
| `SliceIgnoresDebtLimit` | `exit-queue-debt-limit` (K6 books 125,546,338 at step 7); `lend-earn-pool-short` (I16 at step 10, 27,110,818); `a_slice_keeps_what_is_lent_within_the_debt_limit` |
| `InterestPoolUnchecked` (family now none) | `the_pool_row_short_of_interest` (`insufficient funds` from Tokens) |
| `NoticeNotThinned` | `notice-thins` again by I16 at step 26 (bob owes 501,128,495 with 6,122,245) |

**Checks.** `ex-vec check`: 191 vectors, 0 failed. `ex-vec coverage`: 191
vectors, 33 rules and 25 refusal texts looked for, 0 not covered (`pool is lent out` is
listed as reached by no vector, above). `ex-vec faults` (the whole folder, once): 191 caught,
13 with no family (held by the crate's tests), 0 still passing; one waits for its family,
`LossFromOwed` (later:loss). The suite through the logger, note "run 5: the clock covers,
the interest bound, the exit slice held": 278.2 s, pass, 128 tests (adv 19 and 1 ignored,
adversarial 9, clock 3, fuzz 3, fuzz2 5 and 1 ignored, hand 15, hand2 37, k2 10, lend 2,
live 7, live2 3, math 10, vectors 5). After it one leftover print was taken out of
tests/hand2.rs and hand2 run again: 37 passed.

**The long runs, for another machine** (commit 63e5424327):

    cd packages/user/Ex/model
    EX_SEEDS=1000 cargo test --offline --locked -p ex-model --target aarch64-apple-darwin \
      --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture
    EX_CROWD=300,400 cargo test --offline --locked -p ex-model --target aarch64-apple-darwin \
      --test adv adv_crowd_long -- --ignored --nocapture

The first: about 2 s a seed (35 minutes); it asserts "no default" and "K6 books nothing"
after every step and names the seed of a failure. The second: measured, asserts nothing;
about 10 minutes for 300 and 20 for 400 on this machine (150 and 200 took 110 s and 174 s).

**What the text did not decide** (the model's reading first): (1) the clock's K1 passes
over the sender's own position / covers it but in `payBack` and `toMargin`. (2) "a clock
step that charged" is one in which interest was DUE, also where B cut it to nothing / every
clock step. (3) the clock's rewards go to the sender / to the fee pot. (4) B reads the
levels at their counted sizes / whole committed sizes, as I16. (5) the weakest for B is the
index's first, the sender's own included. (6) both kinds of slice keep C / C5's only.
(7) with `SD` already over the limit a slice takes nothing / what it would at the limit.
(8) `cover`'s clock step's covers are steps of the action and count toward `max` (`cover(1)`
may return 2) / come on top / are held to `max`. (9) the crowd's atom: shapes (a) to (c).
(10) no bound in time on a leaver's wait under C.

**Not done.** The checker's bound on the clock's K1 (`Lc + 6` a step and 2) is not seen red
by a planted fault (no fault makes a cover step send that many). I12's fee-pot equation is
not asked in a leaver's step whose clock's K1 sent transfers (a repayment's rounding and a
cover's fee reach the pot). The crowd between 100 and 150 was not searched, nor each short
hour under A and B checked to be the atom. The streams of tests/fuzz2.rs keep the 22:30
rules in force in their "before 21:00" and "part one" rows (the checker holds B's bound in
every stream); the worlds of tests/adv.rs and tests/k2.rs plant them off there.

### 19 Dec: a cover made ahead pays the pool (K1b, the 00:10 decision (b)); C4b's rounding (the 01:20 decision, shape (a)); two checker gaps

(A2c, run 5. This piece was cut short by the coordinator after another machine's long run at
ba0d0c697b booked a loss: D to H of the 22:30 line, the clock covering the sender's own and
the leaver's wait are NOT in it.)

**K1b (b).** A cover step made AHEAD of an action's legs pays no reward: K5's `reward` is 0
for it, the whole penalty goes to the fee pot of the collateral token, no `reward` transfer
is sent. K1, the clock's K1c, `cover` and `payBack`'s K1 pay their sender as before.
`src/debt.rs`: `k1b` and K3's trial set `x2.to_pot`; `cover_step` reads it at K5.

Typed (`a_cover_made_ahead_pays_the_pot`, tests/hand2.rs; vector `ahead-borrow`, step 13,
carol's margin buy of 200,000,000 base): pool 999,375,586 base and 100,062,480,414 quote,
base fee pot 0, bob 5,349,956 base, inside. One step ahead: target 454,373,272 quote,
4,558,762 base sold for 454,373,370, fee 4,559, penalty 4,558, reward 0; the pot ends
9,117; carol's spot row gains nothing; bob keeps 782,077 base and is inside after her legs.
(One atom less of target sells 4,558,761 for 454,373,271 and a second step follows.)

The weakest case (`adv_weakest` re-pinned; `adv_weakest_shares` pinned; quote atoms; ann
ends -3,051,005 in every row):

| the attacker's share of the pool | the attacker | the pool's other members | the arbitrageur | above the arbitrageur |
|---|---|---|---|---|
| nobody else trades, 0% | +2,956,588 (+2,966,052 while he was paid) | | | |
| 0% | +389,656 (+399,120 while he was paid) | +94,416 | +2,566,932 | no |
| 50% | +436,864 | +47,208 | +2,566,932 | no |
| 90% | +474,630 | +9,441 | +2,566,932 | no |

A FINDING, not tuned: beside an arbitrageur the attacker still ends above zero (+389,656
with no shares; -15,850 under the rules before 21:00). The reward was 9,464 of it. The rest
is that ann's forced sale is made ahead of his buy, at the prices before it, and his legs
trade right after it. (b) stays in: he is never above the arbitrageur.

**C4b, shape (a).** The bound's test asks `ceil(PPM / (min_position - 1))` ppm more than
I16's (101 at the defaults); I16's own test is not raised. `src/debt.rs` `payable_with`;
the checker's own copy, `src/check2.rs` `can_pay`.

| N at the line | hours | short | K6 | cover steps | the bound binds | not charged, of what was owed | before (a) |
|---|---|---|---|---|---|---|---|
| 150 | 450 | nobody | 0 | 900 | from hour 71, 12 hours | 70,683 of 15,015,000 | 67,703, short in 8 hours by an atom |
| 200 | 600 | nobody | 0 | 1,200 | from hour 64, 196 hours | 1,625,722 of 20,020,000 | 1,618,073, short in 188 hours by an atom |

1 to 40 at the line: unchanged, the bound never binds. The nine walks: it never binds,
nothing forgone, before and after (asserted). The poke case with A planted off: 6,908,023
not charged where 6,907,108; she owes 17,958,608 in the end where 17,954,589 (`POKES`
re-pinned). Vector `interest-bound`: the eighth poke charges 62,723,538 where 62,899,019.
`adv_crowd_past_100` is in the suite (about 160 s at two threads under load);
`adv_crowd_long` (300, 400) now asserts nobody short and was NOT run here.

Not decided by the text (my arithmetic, nothing built on it): what covers the rounding
exactly is `ceil(FF0 / (min_position - 1))`, not `ceil(PPM / (min_position - 1))`; both are
101 at the defaults and differ where fee and penalty are large (a penalty of 10%: 111
against 101). The crowd was run at the defaults only.

**The checker.** (1) I12's fee-pot equation is held again in a leaver's step where covers
were made (it was skipped there): the pot gains each cover leg's `fee + penalty - reward +
dust` of its collateral token, and a repayment's rounding. (2) The clock's K1 is counted to
the transfer: `Lc + 2 + [raised > debt] + [reward > 0]` a step and at most 2 looks'
repayments (it was `Lc + 6` a step, which let one transfer too many through).

| planted fault | red in |
|---|---|
| `AheadPaysSender` (the sender is paid for the cover his action causes) | `a_cover_made_ahead_pays_the_pot` (reward 2,279, pot 6,838); `each_promise_fails_with_its_fault` (`adv_weakest_shares`) |
| `CoverAfterCause` (the cover made after the legs) | `a_cover_made_ahead_pays_the_pot` |
| `NoCoverAhead` | `a_cover_made_ahead_pays_the_pot` (no cover, bob outside) |
| `InterestBoundExact` (I16's own test, no ppm more) | `interest_stops_at_what_the_weakest_can_pay` (62,899,019; the vector fails at I7); `each_promise_fails_with_its_fault` (150 at the line short) |
| `PenaltyToReserve` (the penalty to the reserve, not the pot) | `the_fee_pot_is_held_where_a_leavers_clock_step_covered` (`I12: market 1 token 0: the fee pot went from ...`) |
| `RewardInTwo` (a cover's reward in two transfers) | `the_clocks_cover_keeps_its_transfers_to_the_bound` (10 transfers where 8: `I13: the clock's K1 sent ...`) |

`ex-vec faults` on the one file each: `AheadPaysSender`, `CoverAfterCause` and
`NoCoverAhead` are caught by `ahead-borrow`; `InterestBoundExact` (and the three older
faults of the bound) by `interest-bound`. `ex-vec faults` over the WHOLE folder and
`ex-vec coverage` were NOT run for this commit.

The streams (`the_streams_hold_no_default`, 12 seeds): under the rules 222 cover steps, 22
of a whole debt, where 223 and 23 while the sender of an action was paid for the cover it
causes (`THE_RULES` re-pinned); nobody short, nothing booked, the bound never binds. The
rule sets of earlier times and the two planted sets are unchanged.

Checks on this commit: `ex-vec check` 191 vectors, 0 failed. Test binaries run one by one
under the load rule (not the logged suite): `adv` 21 passed, 1 ignored (20 in one run; the
re-pinned `adv_interest_in_full` after it); `hand2` 40 passed; `fuzz2` 5 passed, 1 ignored;
`k2` 10; `lend` 2; `live2` 3; `vectors` 5. NOT run on this tree: the stage 1 binaries
(`adversarial`, `clock`, `fuzz`, `hand`, `live`, `math`), whose code is untouched.

Re-pinned vectors: `ahead-borrow`, `cover-order-weakest`, `creation-protect-weakest`,
`interest-bound`. 191 vectors, none new.

For another machine, on this commit (not run here):

- `EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture` (about 35 minutes)
- `EX_CROWD=300,400 cargo test --test adv adv_crowd_long -- --ignored --nocapture` (about 10 and 20 minutes; it now fails if anybody is short)

### 19 Dec: the long run's seed 155: a repayment that weakens its own position (rule 15), a hole, not mended

The other machine ran `the_streams_hold_no_default_long` at ba0d0c697b and it failed:
`K6 booked a loss: (1, 1, 196198, 0) (seed 155, flavour 5, step 1333 at 174021151: erin Two(Poke { market: 1 }))`.

**It reproduces here with the same text at a42575367b**, the rules as they stand: neither
K1b (b) (a cover made ahead pays the pool) nor C4b (a) (the rounding's ppm) moves it. It is
committed as the always-run test `seed_155_books_nothing` (`tests/fuzz2.rs`), which is **RED ON
PURPOSE**: the suite is red by this one test until rule 15 is mended.

**The trace.** The loss is booked in step 1333, it was made in step 1332, and the rule is
**rule 15, "No margin test: it only lowers debt (D18)"**.

| | before step 1332 | after step 1332 | after step 1333 |
|---|---|---|---|
| bob owes (quote) | 85,703,630 | 19,760,525 | 0 (K6 booked 196,198) |
| bob's collateral (base) | 849,488 | 184,976 | 0 |
| his break-even, debt over collateral | 100.889 | 106.827 | |
| the pool's price | 105.897 | 105.893 | 105.852 |
| the average | 108.613 | 108.608 | 105.859 |
| collateral over debt at the average | 1.0766 (inside his line) | 1.0167 (outside) | |
| I16 at the average | holds | holds: 20,073,000 against 19,800,000 | |
| the same at the pool as it stands | holds | SHORT: 19,571,000 against 19,800,000 | |

- Step 1332, bob: `payBack(65,943,103, worstPrice = any price)`. The pool stands at the band's
  lower edge (2.5% under the average), so 9b stops the pool leg after 21,237 base (665 of it
  the fee) for 2,178,472 quote. The sale goes on, as his `worstPrice` allows, into a resting
  bid at 99.125: 643,275 base for 63,764,634. That bid is under his own break-even of 100.889:
  each base sold there repays less than its share of the debt. He repays 77% of the debt with
  78% of the collateral, at 6.4% under the pool, and what is left is weaker than what he had.
- Rule 15 asks no test after the sale; (h), the least position, passes (184,976 atoms).
  `payBack`'s K1 ran before the sale, when he was inside his line.
- I16 after step 1332 holds, because it values the pool at the average; at the pool as it
  stands he is already short. So no check fires in step 1332.
- Step 1333, erin: `poke`, 3,600 s later. The clock brings the average onto the pool, C4b cuts
  the interest (25 atoms not charged: the weakest cannot be covered in full), K1c covers bob
  whole: 184,791 base sold and 185 of fee raise 19,564,326; K6 books 196,198.

So I16 was asserted at every step and held at every step before the booking: the state passed
I16 and still booked, because I16 reads the average and a cover sells into the pool as it
stands. The tie (rule 21) keeps the band's width between the two harmless for a position
inside its line; nothing keeps it harmless for a position that its owner's own repayment
left outside its line.

**A hole in the rule set, not a slip of the model**: the model does what rule 15 says.
Nothing is mended and no parameter is touched.

**What closes it by construction** (written at rule 15 with shapes; NOT built, it changes when a
borrower can sell out): a repayment never weakens the position.
- (a) rule 15's sale is bounded by the better of `worstPrice` and the position's own break-even
  with the fee counted; it fills what helps and stops; then `C' * D >= C * D'` exactly, and both
  sides of M3 and I16 grow with `C / D`. `payBack` is still never stopped by covers. My reading.
- (b) the same as a test after the sale; the action is refused whole (a text is needed).
- (c) D18's test for a trade without new debt (M3 after it): refuses a person outside his line
  who repays a part, which the 21:00 decision's point 7 forbids.
- Cost of (a) or (b): a borrower cannot sell collateral through `payBack` below his own
  break-even; he can still bring the owed token (`toMargin`), add collateral, or name a price
  that helps.

**Measured** (seeds 0 to 300 of the borrowing stream, 1,500 steps each, one run of 531 s):

| | |
|---|---|
| seeds that fail | 1: seed 155 |
| `payBack`s that repaid, in the 300 other seeds | 2,518 |
| of them left their sender weaker | 16 (none short) |
| steps of any action that first left a position short at the pool as it stands while I16 held | 0 in the 300; 1 in seed 155 (step 1332) |
| seed 155 with no weakening `payBack` sent (emulated in the test, no rule built) | 1,500 steps, 1 repayment held, nothing short, nothing booked |

The last row is the always-run test `seed_155_holds_when_no_repayment_weakens`: a measure of
the candidate, not a test of a rule. It goes when rule 15 is mended.

**Aids added to `tests/fuzz2.rs`** (none changes a stream that does not ask for it):
- `EX_TRACE=a..b`: prints the steps a to b of every stream run: the action, the state before and
  after (pool, average, debts, positions, lend levels, I16), what the step did.
- `EX_NOW=1`: prints each step that first leaves a position short at the pool as it stands.
- `EX_FROM=n` and `EX_ALL=1` for `the_streams_hold_no_default_long`: the first seed; and every
  failing seed is printed with its text and the run goes on (it fails at the end if any did).
- `EX_GUARD=1`: the emulated mend (a `payBack` that would weaken its sender is not sent).
- `check2::no_default_at(m, true)`: I16's test with the pool as it stands. A measure, asserted
  nowhere. Offered at I16: assert it beside I16, so a failure names the step that causes it.

**For another machine**, on the commit of this section, in `packages/user/Ex/model` of a full
checkout (not run here beyond seeds 0 to 300):

- `EX_SEEDS=1000 EX_ALL=1 cargo test --offline --locked -p ex-model --target <host> --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
  (about 35 minutes; seeds 11 to 1010; expected to fail at its end naming seed 155 and any
  other seed, each with its text)
- the same with `EX_GUARD=1` in front (about 35 minutes): what is left with the candidate
  emulated; expected: no failing seed, and the count of repayments held
- `EX_CROWD=300,400 cargo test --offline --locked -p ex-model --target <host> --test adv adv_crowd_long -- --ignored --nocapture`
  (about 10 and 20 minutes; it asserts nobody short)

**Not done**: no hand-made smallest case (one position, one bid, a pool at the band's edge);
the seed's own step is the case. The walks and worlds of `tests/adv.rs` are not measured with
the test at the pool as it stands.

**Checks on this commit**:
- Suite through the logger, every test binary run (`--no-fail-fast`), note "run 5: seed 155 (red on
  purpose by seed_155_books_nothing)": `ex model stage2: 387.7 s, fail, 135 tests`:
  134 pass, 1 fails on purpose (`seed_155_books_nothing`), 2 ignored (the two long runs). It is
  also the first whole logged run since a42575367b: every other binary is green.
- `ex-vec check`: 191 vectors, 0 failed.
- `ex-vec coverage`: 191 vectors, 33 rules and 25 refusal texts looked for, 0 not covered (rule 17
  and 2g not looked for).
- `ex-vec faults`: 193 caught, 0 still passing, 15 held by the crate's tests, 1 waits
  (`LossFromOwed`).

### The merge of claude/exchange at c8cd292167: rule 4b's read `inProportion` under stage 2 (2026-12-19)

**What was taken from which side.** Everything outside `model/` is claude/exchange's, whole (no
file there was changed on this branch but `vectors/README.md`, which merged by itself). In
`model/` eight files conflicted (`CONTRACT-NOTES.md`, `src/bin/ex_vec.rs`, `src/check.rs`,
`src/ledger.rs`, `src/model.rs`, `src/scenarios.rs`, `src/vector.rs`, `tests/common/mod.rs`): in
every hunk this branch's side is kept (it is in the tree's format and has stage 2), and rule 4b's
additions are carried in: the action `InProportion` and its arm, `Answer::Amount`, the action's
name in the reader and writer of vectors, the helper `proportion`, the text `not this market's
token`, the rule `4b`, and the 4b section of these notes (placed before the stage 2 sections). The
rest of 4b merged by itself (`Market::totals`, `Model::in_proportion`, the eight faults of family
`proportion`, the checker's "a read changed something", `tests/hand.rs`, `tests/proportion.rs`,
the four `proportion-` vectors).

**Two things stage 2 asked of what came in.**
- `tests/proportion.rs` plants states by hand; a state whose markets have no stage 2 figures is no
  state here (`check_state`). Its planted markets now get what rule 3 gives a new market: the
  defaults, the clock at the pool's own price at the test's time, nothing owed, no queue.
- The scratch manifest under `target/standalone/crate` (not in git) lists the test binaries by
  name: `proportion` was added to it.

**The figure.** `inProportion` and rule 4's conversion (`enter`) measure the pool by one function,
`Market::totals`: reserve plus fee pot of each token as counted. Stage 2 changes neither of the
two users and has nothing else that belongs in the measure (what is lent is still in the reserve
figure; `OWED` is the lenders'; the queue's dues are the leavers'). What a service must not do
under stage 2 is answer from the POOL row's token balance: that is `X + FX` less what is lent,
plus `OWED`, plus the queue's dues (I1').

**What stage 2 does to the read's promise** (dated line at rule 4 of `actions-2.md`, with shapes;
nothing of `inProportion` was changed). The read does no clock step and no cover and is never
stopped. `enterPool` does both before its legs, and both move the pool's rows. Vector
`hold-read-answers` (family `hold`), one block, three longs outside after a day:

| step | what | answer or result |
|---|---|---|
| 22 | alice's `toSpot` | `covers come first` |
| 23 | `inProportion(1, base, 1,000,000)`, the clock a day behind | 99,131,596 |
| 24 | alice's take: clock step, two covers, one still outside | legs end (`stopped` 2) |
| 25 | the read again | 98,908,961 |
| 26 | alice enters with (1,000,000, 98,908,961); her own K1 covers the third first | sells 56,610 quote for 573 base, fee 57 |
| 27 | the read again | 98,795,625 |
| 28 | alice enters with (1,000,000, 98,795,625), nobody outside | sold 0, bought 0, fee 0 |

So the answer is exact for an entry in the same block after a clock step of the market and with
nobody outside. Shapes at the rule: (a) as built, the caller pokes first and bounds the rest by
`atLeast`; (b) the read answers on the rows as the entry's own clock step would leave them (more
rows read, and K1's covers still not foreseen); (c) `enterPool` takes one amount "in proportion".

**Fault to red.**

| fault | red in |
|---|---|
| `ProportionHeld` (new, family `hold`: the read stopped while somebody is outside) | `hold-read-answers`, steps 23 and 25 |
| `ProportionStepsClock` (new, family `proportion`: the read steps the clock) | the checker's "4b: a read changed something" in `hold-read-answers` and the four `proportion-` vectors |
| the eight `Proportion...` faults that came with 4b | their vectors as before, and `each_planted_fault_of_the_read_is_found` under the stage 2 engine |

**Checks on the merge.**
- `tools/check-rustfmt.sh`: names 7 files, all under `packages/user/Tokens` (older, not this
  branch's); none under `packages/user/Ex`.
- `ex-vec check`: 196 vectors, 0 failed (191, the four `proportion-`, `hold-read-answers`); the
  scripts regenerate every other file byte-equal.
- `ex-vec coverage`: 196 vectors, 34 rules and 26 refusal texts looked for, 0 not covered (rule 17
  and 2g not looked for).
- `ex-vec faults`: 203 caught, 0 still passing, 15 held by the crate's tests, 1 waits
  (`LossFromOwed`).
- Suite through the logger, every binary, note "run 5: merge of claude/exchange c8cd292167":
  `ex model stage2: 384.8 s, fail, 140 tests`: 139 pass, 2 ignored, and the one red is
  `seed_155_books_nothing` in `tests/fuzz2.rs`, red on purpose (a finding that waits), untouched.
  Every other binary green: adv 21, adversarial 9, clock 3, fuzz 3, fuzz2 6 of 7, hand 18,
  hand2 40, k2 10, lend 2, live 7, live2 3, math 10, proportion 2, vectors 5.

`hold-read-answers` step 22 is the refusal `covers come first` of a `toSpot`; the coordinator's
22:30 decision E (accepted with nothing moved) will re-pin that step when it is built.

### 19 Dec: rule 15 built: a repayment never weakens the position (the coordinator's word, shape (a)); I17; I16 at the pool as it stands

The coordinator's word on rule 15 is in `actions-2.md` at the rule, verbatim (the `COORDINATOR`
line after the seed-155 finding). This section is what was built for it and what it measured.
The section before the merge ("the long run's seed 155 ... a hole, not mended") stands as the
finding; its emulation is gone (below).

**The rule** (`src/debt.rs`: `Own`, the sale's `own`, `pay_back`). `C`, `D`: the position's
collateral and debt in atoms when the sale begins (after C1, M1, M2, K1), taken once.
`F = 1,000,000 + fee_ppm`.

| | a long (owes quote, sells base) | a short (owes base, buys it) |
|---|---|---|
| a resting level at `P` is filled only if | `P * C * 1,000,000 >= D * F` | `P * D * F <= C * 1,000,000` |
| a pool leg is the largest `dx` (within `worstPrice`, 9b, the next level, the need) with | `(Y - dy) * C * 1,000,000 >= (X + dx) * D * F` | `(Y + dy) * D * F <= (X - dx) * C * 1,000,000` |
| the exact test after every leg (`S` given so far with fees, `D'` by M2's own arithmetic) | `D' = 0` or `(C - S) * D >= C * D'` | the same |

A leg that fails the exact test is not made and the sale ends. Part sold: accepted, `stopped` as
before (0 for a price bound, 3 where the band left pool trade undone that the price bounds
allowed). Nothing sold: `nothing done`. A repayment so small that M2 would lower `SD` by nothing
is left to M2's refusal `too little to repay` (so `repay-too-little` did not change).
The cost, as the coordinator wrote it: he cannot sell collateral through `payBack` below his own
break-even; he can bring the owed token, add collateral, or name a better price.

**Thing 1: the trace, by hand** (`tests/fuzz2.rs`, `seed_155_step_1332_by_hand`; the state is the
trace's own, reached with `RepayAnyPrice` planted up to the step). Fee 1,000 ppm; pool
975,017,828 base and 103,251,715,839 quote (105.897); bob owes 85,703,630 quote against 849,488
base (break-even 100.889, with the fee 100.990); `payBack(65,943,103, any price)`; a bid rests at
99.125.

| | the rule | the rule before (`RepayAnyPrice`) |
|---|---|---|
| pool leg | 20,572 base for 2,178,472 (the band ends it) | the same |
| the bid at 99.125 | not touched | 643,275 base for 63,764,634 |
| sold, fee, `stopped` | 20,572, 21, 3 | 663,847, 665, 0 |
| owes against | 83,525,159 against 828,895 | 19,760,525 against 184,976 |
| `C' * D` and `C * D'` | 71,039,310,388,850 >= 70,953,620,268,592 | 15,853,114,662,880 < 16,786,328,861,200 |
| inside his line; coverable at the pool as it stands | yes; yes | no; no |

(The finding's "pool leg of 21,237" was the transfer to the pool under the rule before: 20,572
sold and the whole sale's fee of 665. Under the rule 20,593 leave his row: 20,572 and a fee of 21.)

`seed_155_books_nothing` is green by the rule. `seed_155_is_red_under_any_price`: with the rule
before planted the same stream is red at step 1332, named by the checker ("rule 15: a repayment
left its sender weaker: bob in market 1, token 1: collateral 849488 -> 184976, debt 85703632 ->
19760525"), one step before K6 booked.

The same shape made by actions, both sides: vectors `payback-not-under-break-even` and
`payback-short-not-over-break-even`; the long's figures typed in `tests/hand2.rs`
(`a_repayment_sells_nothing_under_break_even`). The pool leg's bound to the atom needs a state
set by hand (`a_repayments_pool_leg_ends_at_break_even_to_the_atom`: `dx` = 953,918 holds, one
atom more does not): under the rules the band ends a pool leg before the break-even does, a
position being covered long before the pool is that near its break-even.

**The emulation is deleted** from `tests/fuzz2.rs`: `EX_GUARD`, the `GUARD` switch, `guarded`,
`seed_155_holds_when_no_repayment_weakens` and `HELD_155`; and the measuring aids `EX_NOW`,
`short_now`, `first_now` (the test at the pool as it stands is asserted now). `EX_TRACE`,
`EX_FROM` and `EX_ALL` stay.

**Thing 2: I17, never weaker by one's own action** (`check2::never_weaker`, called first in
`check2::check_step`: every vector, stream, world and walk). Weaker: `C' * D < C * D'`, with `D`
the debt his shares before are worth at the share price after. Every action:

| action | what holds it | rule |
|---|---|---|
| `take` in margin mode, new debt | the creation test | M4 (9m step 5) |
| `take` in margin mode, no new debt | inside the line after | M3 (9m step 5) |
| `toSpot`, `withdrawMargin` | inside the line after | M3 (12) |
| `payBack` | never weaker, by the sale's own test | 15 |
| `toMargin`, `credit`, M2 inside any action | they add or repay: never weaker | 12, 23, M2 |
| a cover step of the sender's own position (K1, K1b, K1c, 14) | left out: K3 to K6, with their own checks | K3 to K6 |
| every other action | does not debit the sender's margin row | S2, I10 |

No other action was found that weakens its sender with no test after: nothing stopped this part.
Fault for the property itself: `ToSpotNoLine` (new: `toSpot` and `withdrawMargin` skip M3); the
checker names `m-move-line` step 5 by I17 (`collateral_taken_out_past_the_line_is_named`).

**The count of weakening repayments.** The streams print two counts. By the rule's reading: 0,
asserted (the checker after every step, and the long test at its end). By the raw figures (the
debt before the action began, so the action's own clock step's interest is counted against the
repayment): 2 in seeds 0 to 300; the finding's 16 were counted this way. Such a repayment sold
over its break-even; the hour's interest charged by the same action was more than the sale
gained, and a `poke` would have charged it too. By hand, typed:
`a_repayment_is_not_weakened_by_its_own_sale_though_interest_is_charged` (30,023 repaid over
break-even, 2,427 of interest: `C' * D` by the rule's reading 1,937,804,802,960,150 >=
1,937,799,109,563,159; by the raw figures 1,937,793,732,272,460, lower). The emulation's guard
used the raw figures, so it also held repayments of this kind.

**Seeds 0 to 300, once** (`EX_FROM=0 EX_SEEDS=301 EX_ALL=1`, 525 s; the line as printed, the
"weaker" count then still by the raw figures):

| | the rule built, seeds 0 to 300 | the emulation (`EX_GUARD`), the other machine's 1,000 seeds at 9af1d4964a |
|---|---|---|
| failing seeds | none | none |
| repayments that repaid | 2,511 | 8,220 |
| the bound cut short (sold less than the rule before would have) | 1 | (the guard held 56 whole) |
| the bound left nothing to sell (`nothing done`) | 14 | |
| left weaker, the rule's reading | 0 (asserted every step) | |
| left weaker, raw figures | 2 | 0 (the guard withheld them) |
| borrows, cover steps | 9,718, 5,537 | 32,604, 17,848 |
| K6 losses, steps short | 0, 0 | 0, 0 |

Read against the guard: it held 56 in 1,000 seeds, about 17 in 300; here 1 + 14 are the bound's
and 2 are repayments the guard would have held for interest alone. A held repayment mostly
becomes `nothing done`, seldom a partial fill: in these streams a repayment that would weaken
usually has nothing but prices under its break-even to sell into.

**Thing 3: I16 at the pool as it stands** (`check2::no_default_at(m, true)`): asserted by
default beside I16 in `check2::held_as_written` (the vectors), `World` (every held world and
walk of `tests/adv.rs`, `tests/k2.rs`, `tests/lend.rs`) and the streams (`tests/fuzz2.rs`,
`tests/lend.rs`). It holds everywhere it was run with rule 15 in: the 198 vectors, the whole
suite, seeds 0 to 300. What it adds: it names the step that leaves a position short (seed 155:
step 1332), where I16 at the average did not and K6 named the poke after (1333).

**Pinned rows that moved** (`the_streams_hold_no_default`; rule 15 is in force in every row):

| row | before | now |
|---|---|---|
| the rules before 21:00 | 487, 1,058, 21, 240,303, 22, 454, 47, 0, 0, 0 | 486, 1,058, 20, 240,303, 19, 457, 44, 0, 0, 0 |
| part one | 487, 576, 3, 36, 1, 0, 36, 22, 28, 0 | 489, 571, 6, 41, 1, 0, 39, 22, 27, 0 |
| the least position planted off | 493, 602, 5, 89, 0, 5, 44, 19, 21, 0 | 490, 605, 3, 89, 0, 0, 43, 20, 22, 0 |
| the rules as they stand | 429, 222, 0, 0, 0, 0, 22, 2, 6, 252 | the same |
| tenth steps | 427, 298, 0, 0, 0, 0, 21, 24, 6, 253 | the same |

The first failure of the first row is now "erin owes 1199491 ... collateral 16073" (seed 12, step
567). With the least position planted off K6 still books 3 times; no step is left short of dust
by I16's measure any more, so that test asks only for K6's bookings.

**Fault to red.**

| fault | red in |
|---|---|
| `RepayAnyPrice` (new, `payback`: rule 15 as it was) | both new vectors (step 11 of the long's: the checker's "rule 15: a repayment left its sender weaker"); `seed_155_is_red_under_any_price`; the trace's step and the hand cases |
| `EvenWithoutFee` (new, `payback`) | `payback-not-under-break-even` step 12 (the bid at 93.375 is filled) and the short's; the pool leg by hand (1,454,270 base where 953,918) |
| `EvenGuardOff` (new, `payback`) | `payback-not-under-break-even` step 11 (the one atom is sold: 501,086,458 against 5,369,069) |
| `ToSpotNoLine` (new, `m-move`) | `m-move-line` step 5, named by I17 |

**What the text did not decide** (each built in its smallest reading; shapes at the rule):
1. `C` and `D` are taken once, when the sale begins. So a second `payBack` in the same block can
   fill a level the first left (the vectors' last step). Other shape: re-read after every fill.
2. Nothing sold is `nothing done`. Other shape: accepted with nothing sold, so that K1's covers
   and the clock step stand (as K2's `stopped` 2).
3. No `stopped` code says "his own break-even ended the sale": it is 0, as for `worstPrice`.
   Other shape: a code 4.
4. A leg the exact test refuses ends the sale, also where a better level waits behind a pool leg
   of a few atoms. Other shape: pass over that leg and go on.
5. "Weaker" is read with the debt before at the share price after the action (the action's own
   interest is not the repayment's doing). Other shape: the raw figures, under which a small
   repayment after a gap would be cut by the interest its own clock step charges.

**Not done.** The trace's own state is pinned in `tests/fuzz2.rs` (it needs the stream), not in
`tests/hand2.rs`; `tests/hand2.rs` and the vectors carry the same shape made by actions. The
1,000-seed run was not made here.

**For another machine**, on the commit of this section, in `packages/user/Ex/model` of a full
checkout (not run here):

- `EX_SEEDS=1000 EX_ALL=1 cargo test --offline --locked -p ex-model --target <host> --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
  (about 30 to 35 minutes; seeds 11 to 1010). Expected: no failing seed, and one line beginning
  `RULE 15, seeds 11..1011:` with the rule's own figures (repaid; cut short; nothing sold; weaker
  0, and the count by the raw figures alone with its first case; borrows; cover steps; K6 losses
  0; steps short 0), to be read against the emulation's run at 9af1d4964a.

**Checks on this commit.**
- `tools/check-rustfmt.sh`: names 7 files, all under `packages/user/Tokens`; none under
  `packages/user/Ex`.
- `ex-vec check`: 198 vectors, 0 failed (I16 at the pool as it stands held with it).
- `ex-vec coverage`: 198 vectors, 34 rules and 26 refusal texts looked for, 0 not covered (rule 17
  and 2g not looked for).
- `ex-vec faults` (once): 207 caught, 0 still passing, 15 held by the crate's tests, 1 waits
  (`LossFromOwed`).
- Suite through the logger, every binary, note "run 5: rule 15, a repayment never weakens":
  `ex model stage2: 431.2 s, pass, 145 tests`: ALL GREEN, 2 ignored (the two long
  runs): adv 21, adversarial 9, clock 3, fuzz 3, fuzz2 8, hand 18, hand2 44, k2 10, lend 2,
  live 7, live2 3, math 10, proportion 2, vectors 5.

### 19 Dec: the decided small things (R1): the readings at rule 15, the read after a poke, C4b's exact margin, the cover made ahead of a pusher's buy, the clock's K1 covers the sender's own, the leaver's wait

Each decision is in `actions-2.md` at its rule, as a line of this date. This section is what was
built for each and what it measured.

**1. The two repayments that are lower by the raw figures (seeds 0 to 300).** Both are the
interest of the action's own clock step and nothing else. The reading, in one sentence, is at
I17: a repayment leaves the position never weaker than the position as time left it at this
action. I17 is as it was.

| | seed 65, step 841: carol `payBack(market 1, 9, any price)` | seed 132, step 456: dave `payBack(market 2, 242, any price)` |
|---|---|---|
| before the action: collateral, owed | 2,097,439 base, 64,158,332 | 29,607 base, 2,059,034 |
| the interest her / his action's clock step charges | 36 (owed 64,158,368) | 590 (owed 2,059,624) |
| the sale | 2 base, repays 82 | 3 base, repays 301 |
| after the action | 2,097,437 base, 64,158,286 | 29,604 base, 2,059,323 |
| collateral per 1,000 owed: before, after the clock step, after the sale | 32.69161, 32.69159, 32.69160 | 14.37907, 14.37495, 14.37560 |
| raw `C' * D` against `C * D'` | 134,568,059,395,084 < 134,568,091,229,554 | 60,955,642,536 < 60,970,376,061 |
| from the clock step, `C' * Dp` against `C * D'` | 134,568,134,902,816 >= it | 60,973,108,896 >= it |

(Figures at commit 6b68675be9, the run that found them; seed 65's are the other machine's state
of that step to the atom: his raw test fails by 31,834,470 and holds with 16 or more of interest;
`SD`'s 126 in the step is the 208 of interest on the whole debt less the 82 repaid.)

AT THE RULES AS THEY STAND (nothing sold is accepted), seeds 0 to 300 again: 932 repayments are
lower by the raw figures.

| how many | what they are |
|---|---|
| 903 | sold nothing; lower by the clock step's interest alone |
| 2 | sold something: the two above (seed 65's figures moved with its stream: 2,211,957 against 73,410,710, interest 42, 2 base for 83); by the clock step's interest alone |
| 20 | sold nothing; ONE ATOM over the clock step's figure |
| 7 | sold nothing; what he owes is the clock step's figure to the atom; the poke alone moved his shares or collateral (seed 76, step 909; not traced further) |

A FINDING WITH ITS CASE (the 20): seed 7, step 533, traced. Dave's `payBack` sells nothing. Its
own K1 looks at frank, the weakest beside him, finds 244 of the owed token in frank's margin row
and repays it (M1, M2). That repayment rounds the price of a debt share: dave owes 1,829,038 where
his clock step alone leaves 1,829,037. One atom, by another person's repayment inside his action.
None of the 27 is the sale's doing: measured from the same `payBack` at a price nothing sells at
(`not_by_the_sale`, tests/fuzz2.rs: the action up to its sale) no repayment weakened its sender.
I17's words hold them ("other people's covers move the share price inside the same action"); the
coordinator's one sentence, read alone, does not say it.

The stream's line prints the raw count beside "of which by the interest of the action's own clock
step only"; `raw = interest only + own position covered in the same action` is asserted
(`the_streams_hold_no_default_long`, and always run in `the_raw_cases_are_the_clock_steps_interest`,
tests/fuzz2.rs, which runs the two seeds). Seen red: seed 155 on the trace's rules (planted
`RepayAnyPrice`): its step 1332 is lower by the raw figures and NOT by the interest alone.

**The readings at rule 15** (the coordinator's, 19 Dec).

| | reading | state |
|---|---|---|
| (1) | `C` and `D` are taken once, when the sale begins | decided, as built |
| (2) | nothing sold is ACCEPTED, not `nothing done` | changed: vector `payback-nothing-sold`, fault `NothingSoldRefused` |
| (3) | `stopped` 4 for the own break-even; 3 stays the band's; where both bound a sale: 3 | built: faults `EvenCodeOff`, `EvenCodeFirst`; seed 155's step 1332 returns 3 |
| (4) | a leg the exact test refuses ends the sale | decided, as built |

(2) is built for EVERY `payBack` whose sale sells nothing, whatever left nothing to sell: the band,
his own break-even, his own `worstPrice` (`stopped` 0), an empty book. The text named the price;
the other cases are this builder's reading (a refusal would take back the clock step's covers in
each of them alike).

**2. The read after a poke** (rule 4b). `proportion-after-poke`: the read before the poke
99,130,599; the poke's clock step covers bob; the read after it 98,987,196; the entry with it in
the same block: 0 sold, 0 bought, no leg (1,000,000 and 98,987,041 in, 155 quote back, 994,916
shares). Faults `ClockTwice` (new) and `ClockNoCover`.

A FINDING: poke-then-read is NOT exact while more positions are outside than one action covers.
`proportion-after-poke-crowd`, three outside, `covers_per_action` 2:

| step (one block) | answer for 1,000,000 base | what it did |
|---|---|---|
| the read before the poke | 99,131,596 | |
| `poke` | | covers carol and dave |
| the read | 98,909,115 | |
| `enterPool` with it | | its own K1 covers bob; sells 56,511 quote, buys 572 base, fee 57 |
| the read | 98,795,858 | |
| `enterPool` with it | | 0 sold |

Not mended and not tuned. The shapes are at rule 4b.

**3. C4b's exact margin.** `ceil(FF0 / (min_position - 1))` in `debt::payable_with` and in the
checker's own `check2::can_pay`; the derivation is at C4b and at
`the_interest_bound_takes_its_margin_of_the_whole_factor` (tests/hand2.rs). At the defaults it is
101 either way and nothing moved. At a penalty of 10% it is 111 against 101: vector
`interest-bound-penalty` (124,015,880 charged where the form before charges 124,031,092; fault
`InterestBoundOfOne`).

THE CROWD AT A PENALTY OF 10%: NOT MADE RED. The form before (101) left nobody short in any
crowd tried, and in the two crowds of 300 neither did I16's own test with nothing more (`adv_crowd_ten_percent_search`,
measuring; `penalty_ppm` 100,000, the rate at its ceiling, the other parameters the defaults but
the two margins; the tie allows each):

| the crowd | maintenance margin | hours | short | largest shortfall | the bound binds |
|---|---|---|---|---|---|
| 150 longs of 10,000 | 1,150,000 | 450 | nobody | 0 | never (32,164 due, all charged) |
| 150 of 10,500 | 1,150,000 | 300 | nobody | 0 | never (33,773 due) |
| 300 of 10,000 | 1,175,000 | 150 | nobody | 0 | never (131,389 due) |
| 300 of 10,000 | 1,180,000 | 150 | nobody | 0 | never (131,389 due) |

This builder's reading of why: 101 can fall short only for a position owing under 10,905 atoms
(an atom of it is then over 101 / 1,101,000 of it); a cover of a position that small takes all of
it, so such a crowd is gone two positions an hour before the bound is reached; at the crowd's
usual size (100,100 owed) an atom is 10 ppm and 101 is ample. So the planted form is red by what
it CHARGES (vector, hand test; the checker's own copy names the step), not by anybody left short.
A world that could show it, not built: positions owing just over the least, with collateral of
many atoms per atom owed (a short in a market priced near 100), in a crowd the bound binds on.

The long crowd test's line per size now gives THE INTEREST DUE and THE LARGEST SHORTFALL (in atoms
of one position's debt, at an hour's end). In the suite's sizes (1, 2, 10, 40 at 240 hours): due
4,755, 9,684, 55,639 and 307,799, all of it charged, largest shortfall 0, A alone and A and B alike.

**4. The cover made ahead of a pusher's buy** (the K1b finding, named; `adv_weakest_nobody_else_below`).
The pool: 100,000,000 base and 100,000,000 quote, fee 1,000 ppm; 60,000,000 base offered at 1. Ann:
33,113,900 base against 20,020,000 owed, a thousandth inside her line. The pusher moves
100,000,000 base into his margin row and buys 25,000,000 base on credit (he owes 24,609,820). Her
cover, made ahead of his buy: 15,916,887 repaid, 18,929,945 base sold, fee 18,930, penalty 18,929
(all to the fee pot). Covered with nobody pushing (after 40 hours of interest, by a keeper's poke:
10,000 repaid, 10,002 sold, fee 11, penalty 10) the cover costs her 293.

| the pusher holds | ann | of it his doing | the pusher | the pool's other members | the maker of the asks | the arbitrageur |
|---|---|---|---|---|---|---|
| 0% of the pool's shares | -3,051,005 | -3,050,712 | +389,656 | +94,416 | 0 | +2,566,932 |
| 50% | -3,051,005 | -3,050,712 | +436,864 | +47,208 | 0 | +2,566,932 |
| 90% | -3,051,005 | -3,050,712 | +474,630 | +9,441 | 0 | +2,566,932 |

Asserted: nobody other than ann is below where the same world without him leaves them: nobody.
NOT SEEN RED, said plainly: fourteen planted faults and three pairs were tried on that line
(`adv_weakest_below_search`); under each the others still gain by her cover's sale into the pool.
The line is asserted because the decision asks for it; no planted fault proves it.

**5. The clock's K1 covers the weakest whoever owns it.** The reward when the covered position is
the sender's own: as the trade's cover step does it: K5 unchanged, the reward's half of the
penalty goes from his margin row to his own spot row. The measure (`adv_self_cover`; ann at her
line to the atom, an hour's interest; her cover step: 10,000 repaid, 10,002 base sold, fee 11,
penalty 10, reward 5):

| she holds | her own poke | a keeper's poke | not covered (planted) | covering herself costs her | her own `payBack` of 1,000,000: the rule / the rule before |
|---|---|---|---|---|---|
| none of the pool's shares | -133 | -138 (keeper +5) | -114 | 19 | -11,450 / -11,228 |
| 90% | -14 | -19 (keeper +5) | -12 | 2 | -1,145 / -1,123 |

No gain: never better off than not covered; against a keeper's cover, better off by the reward (5)
and nothing else. Both asserted; red under `ClockPassesOwn`.

WHAT MOVED (re-pinned):
- vectors: `clock-covers` (rewritten to the rule); `interest-bound`, `band-reserve-lent`,
  `notice-thins` (`coversPerAction` 0 in their config); `repay-once-on-deposit`, `repay-too-little`,
  `hold-take-ends` (steps put in one block); `cover-before-own-margin`, `payback-outside-and-band`
  (the rate at 1 ppm a year). Each still shows what it was written for.
- tests/hand2.rs: `a_poke_covers_after_the_interest` (the rule's figures; the old ones under the
  planted fault), the `interest-bound` test (carol's poke is step 22), the fee-pot test's figures,
  `a_repayment_is_not_weakened_by_its_own_sale_though_interest_is_charged` (moved to a state where
  bob is inside his line: an hour after the vector's last step the clock now covers him first).
- tests/k2.rs: `the_walkers_own_position_now` plants `ClockPassesOwn` beside `K1PassesOwn`.
- tests/fuzz2.rs: the five rows of `the_streams_hold_no_default` (under the rules: 426 borrows, 255
  cover steps, nothing short, nothing booked; were 429 and 222); flavour 5's floor of accepted
  `cover`s is 3 (the clock's covers leave fewer for a keeper).
- tests/adv.rs: no pin moved.

**6. The leaver's wait** (`check2::Leavers`: from the action after which shares of theirs wait in
a market's exit queue to the action after which none do; block times, seconds). Printed, not
asserted.

| where | waits that ended | the longest | still waiting at the end | the longest so far |
|---|---|---|---|---|
| `adv_drain`, nobody else trades (20 days of slices, a poke every 600 s) | 0 | | 1 | 1,728,000 s |
| `adv_drain`, an arbitrageur after every cover | 0 | | 1 | 1,728,000 s |
| drained by pokes (30 days; ann owes 40% of the quote reserve) | 0 | | 1 | 2,592,000 s |
| streams, flavour 0 (3 seeds of 1,500 steps) | 194 | 104,903,255 s | 19 | 68,414,590 s |
| streams, flavour 1 | 55 | 74,073,074 s | 4 | 104,012,122 s |
| streams, flavour 2 | 58 | 132,727,401 s | 4 | 3,855,775 s |
| streams, flavour 3 | 499 | 130,963,057 s | 18 | 67,488,984 s |
| streams, flavour 4 | 878 | 97,140,826 s | 20 | 32,336,645 s |
| streams, flavour 5 (borrowing) | 16 | 101,104,743 s | 0 | |
| streams, flavour 5, seeds 0 to 300 | 1,583 | 262,770,475 s | 120 | 227,929,638 s |

In the three drain walks the leaver is the founder asking for EVERY share while a borrower owes
over half of what the reserve would be without him: no slice runs (the 22:30 decision C keeps what
is lent within the debt limit) and his wait does not end in the walk; he still holds 100.0% of his
shares. The nine walks of `adv_no_default_walk` and the walks of tests/k2.rs have no leaver. A
stream's clock jumps (a gap may be months), so a stream's longest wait is mostly its own gaps.

**Not decided by the text** (each with this builder's reading, built as read):
1. Nothing sold is accepted in every case, not only for the price (above).
2. `stopped` where both bound a sale: 3 (the band's) goes before 4; the text asked which and to
   test it.
3. A sender's own `payBack` whose clock step covered him: the cover comes first, with its penalty.
   Read: as decided ("whoever owns it"). The case in which that cover repays ALL he owes
   (`nothing owed`, the cover undone) is not tested.
4. Poke-then-read with more outside than one action covers: left in (2)'s "otherwise".

**7. The order among people** (the coordinator's decision, 19 Dec; NO change to the model or to
any vector). On the chain a table lists accounts by account number, which is not the alphabet; the
model orders people by name. The rule (actions-2.md, at the weakest index): among equals, the
lower account number first; in the model and the vectors the names stand for people in that
order, as written in the alphabet. Where the model does it: the first of equally weak positions
(`src/stage2.rs:318`, `weakest`, `min_by_key` over the map), K1b's trial (`src/debt.rs:2043`), the
order of the position events and of the exit events of one action (`src/stage2.rs:2427`, `2449`).

FOR THE SERVICE BUILDER. A harness that runs the model beside a chain (the join rig; vectors
replayed on the chain) gives the model's people chain names whose account numbers are in the
model's order, WORKED OUT FROM THE NUMBERS: sort a pool of names by their `AccountNumber` value
and hand them out in the model's alphabet order. Never assumed from the spelling. A test that
lists accounts in table order takes the order from the numbers.

A FIFTH PLACE, found by a search of src/ for orderings over owners (`min_by_key`, `max_by_key`,
sorts, maps keyed by account): `src/debt.rs:483` to `489`, M4 (g), reached only with
`protect_weakest` on (it is off). The sender is found there as the first position EQUAL IN VALUE
to his, in the map's order, with no test of the market: of two people with the same figures the
earlier name is taken for the sender. Not changed. Two more are under planted faults only
(`src/debt.rs:792`, `CoverOldestFirst`; `src/stage2.rs:1448`, `SlicePaysLeavers`). Stage 1's
levels and the lend orders go by order id; the other sorts in `src/stage2.rs` (2246, 2345, 2376)
are over generation numbers, level keys and order ids.

**Checks on this commit.**
- `tools/check-rustfmt.sh`: names 7 files, all under `packages/user/Tokens`; none under
  `packages/user/Ex`.
- `ex-vec check`: 202 vectors, 0 failed.
- `ex-vec coverage`: 202 vectors, 34 rules and 26 refusal texts looked for, 0 not covered (rule 17
  and 2g not looked for).
- `ex-vec faults` (once): 213 caught, 0 still passing, 15 held by the crate's tests, 1 waits
  (`LossFromOwed`).
- Seeds 0 to 300 of the borrowing stream (301 streams of 1,500 steps, `EX_ALL=1`): PASSED. Its line:
  "RULE 15, seeds 0..301: failing seeds []; in the seeds that passed: payBacks that repaid 2499; of them the break-even bound cut short 0; payBacks it left with nothing sold (accepted, nothing sold: the readings at rule 15, 19 Dec) 16; left their sender weaker 0; weaker by the raw figures (the debt before the action began) 932, of which by the interest of the action's own clock step only 905, with his own position covered in the same action 0, and by what the action did before its sale began (a found deposit repaid, somebody else covered: an atom of rounding), not by the sale 27; borrows 9713; cover steps 5806; K6 losses 0; steps short 0 and of dust 0 (I16 at the average AND at the pool as it stands, asserted after every step: a step short is a failing seed)"
- Suite through the logger, every binary, note "run 5: decided small things R1": 
  `testlog: ex model stage2: 421.2 s, pass, 152 tests`: ALL GREEN, 152 tests, 4 ignored (the long runs and the two searches): adv 23, adversarial 9, clock 3, fuzz 3, fuzz2 9, hand 18, hand2 48, k2 10, lend 2, live 7, live2 3, math 10, proportion 2, vectors 5.

### 19 Dec: the coordinator's 22:30 decisions D to H, and two leftovers (the fork after R1)

**G. `covers_per_action` is in 1 to 8** (`MarginParams::valid`; planted `CoversNone`, family
`tie`, vector `tie-covers-per-action`: 0 refused for the defaults, beside `debtLimitPpm` 0, and
for a market's own; 1 and 8 taken, 9 refused). Not decided by the text: whether 0 may stand
where nothing can be borrowed; the smallest reading (never) is built and the question is at
rule 21.

Every vector that set 0 moved to 1:

| vector | what it had with 0 | what it shows with 1 |
|---|---|---|
| `params-bad-each` | 0 an accepted edge | 0 among the refused, 1 the edge |
| `ahead-borrow` | the take ends with no step to its name | two positions at their lines: bob's cover is made ahead (4,493,654 base for 447,913,082 quote) and stands, the trial leaves dave outside, the legs end (`stopped` 2); with two steps dave's cover (4,595,545 for 453,940,716) and the legs run |
| `notice-thins` | dave's `cancel` was `covers come first` at the notice's end | bob's own `endNotice` covers him in its clock step; the cancel is taken |
| `interest-bound` | bob long, never covered | bob SHORT behind carol's long, which takes the one step each clock step: the eighth poke charges 947,884 base of 1,430,185 (949,668 by I16's own test), the ninth 15,322 |
| `interest-bound-penalty` | the same at a 10% penalty | 230,000 (231,716; 230,154 with the form before R1) |
| `band-reserve-lent` (by hand) | the poke booked interest only | bob's own poke covers him (see H) |

`hold-take-out` is new here (three longs outside, one step an action): it carries the three
`covers come first` texts until E re-pins it.

Two things this shows (no rule changed; both at rule 21): C4b's bound binds only where more
positions are outside than the clock steps cover, and the smallest such state is a long that
takes the step and a short that waits; K1's order is fixed (quote before base), so a base
debtor waits while a quote debtor is outside at every clock step.

Typed tests re-pinned (tests/hand2.rs): `interest_stops_at_what_the_weakest_can_pay`,
`the_interest_bound_takes_its_margin_of_the_whole_factor`, `a_cover_made_ahead_pays_the_pot`
(steps 16 and 18), `the_vector_runner_holds_no_default` (a notice that does not thin no longer
breaks "no default" in `notice-thins`: the clock's step covers bob; the fault is caught by
the vector's own steps).

**D. `cover_step_ppm` is struck** from `MarginParams` (37 fields), from `setParams`' argument,
the params queries and event 16, from service-2.schema and live-2.md (dated lines; old words
stand). The tenth step of the rule before run 5 is left only behind the planted fault
`CoverNotToInside` and in the measure `liquidate_all`, as the model-only figure
`S2::old_cover_step_ppm`. `adv_walk_residual` loses its two candidates that set the field.

For the service builder: do not declare `coverStepPpm`; the order of the other fields does not
change (`coverRewardPpm`, then `coversPerAction`); `coversPerAction` is from 1 to 8.

Vectors: 121 files change. 118 in that field only (the params objects and the field list of the
params query); `cover-penalty-capped` and `loss-reaches-lost` in the field and the words of their
note; `params-bad-each` loses the field's two refused steps and two accepted edges (56 steps to
54). 83 files do not change.

**F. K2a is NOT struck: a finding.** The reading it was to be struck on holds for a trade's
legs (K1a ends them before their first) and misses `payBack`'s sale, which K1a never stops and
K2 bounds. The case is the vector `payback-lend-level-held` (the crowd of `interest-bound` on a
build with LEND): dave's `payBack` buys 4,615,191 base from the pool up to alice's lend level at
98.75 and ends there, `stopped` 2, while bob's short, which has waited nine clock steps, is
outside and does not count that level. Pressed again, the action's cover step is bob's and the
sale goes on.

| planted | what it does there | seen |
|---|---|---|
| `K2aOff` (now family `payback`) | the first press takes the lend level while bob is outside | red: `payback-lend-level-held`, `k2a_alone_ends_a_paybacks_sale` |
| `K2Off` | nothing: bob does not count the level | asserted equal |
| `HoldSkipped` (new) | K1a and K1b's last resort skipped: a trade's legs begin while bob is outside | the check panics: `the_check_at_k2a_trips_when_the_hold_is_skipped` |

The check of the coordinator's answer 3 is built for a trade's legs (`Run::k2_ends2`, an
`assert!`): the model panics if K2a's condition would end a trade's leg. Vectors, streams and
walks run with it. It stands aside in K1b's trial (no leg) and where `LegsPastBacklog` is planted
(the rule sets of earlier times in tests/k2.rs, where K2a is the rule). Shapes for the
coordinator are at K2a in actions-2.md. Not measured: how often a stream reaches K2a through
`payBack` (a probe on every real leg did not trip in the default streams).

**Leftover 1: the 27 repayments that sold nothing and end lower by the raw figures** (seeds 0
to 300, R1's saved run). All traced; no rule changed; none is a finding.

| kind | how many | what happens | figures |
|---|---|---|---|
| one atom | 20 | the `payBack`'s own K1 repays what it finds in another's margin row; the repayment lowers `SD` by a whole atom less than the shares it burns are worth; the sender's figure, rounded up, is one atom over his clock step's | seed 7 step 533: 1,829,038 for 1,829,037; each of the 20 is exactly +1, collateral unchanged |
| interest alone | 7 | the sender's own margin row held an uncounted deposit of the owed token; the clock step alone counts and repays it and leaves the very state the `payBack` leaves | 76/909 (deposit 466,568, interest 25), 94/709 (3,875,398; 4), 144/488 (779,636; 91), 144/1137 (6; 1), 162/471 (93,565; 24), 259/1375 (198; 1), 277/1216 (190; 1) |

The seven were apart only because `interest_only` (tests/fuzz2.rs) asked the sender's shares to
stand still across the clock step alone; it now asks that the clock step alone did not cover him
and left his collateral alone. `before_sale_atoms` measures the class "before its sale began";
the stream's line prints how many are exactly one atom, the largest difference, and how many
could not be measured. No bound is asserted (reason at rule 15). Pinned in
`the_raw_cases_are_the_clock_steps_interest`: seed 7 step 533 (1 atom), seed 76 step 909 and
seed 144 step 1137 (interest only, a found deposit).

**E: what is taken out waits for the covers and each press moves on.** `toSpot`,
`withdrawMargin` and a lend order's `cancel` (`cancelAll` once for the market) run K1 after
their clock step, the sender's own position covered like any other. If somebody is still
outside after it the action is accepted with nothing moved, the covers stand, and event 18
says so to the sender:

`coversFirst(account, market, action, token, amount, order)`: `action` 1 `toSpot`, 2
`withdrawMargin`, 3 `cancel` of a lend order, 4 `cancelAll` (one per lend order that stayed);
`token`, `amount` what was asked (1, 2); `order` the lend order (3, 4). Sent last.

`covers come first` is said by no action now; it remains only behind the planted faults
`TakeOutRefused`, `PayBackHeld` and `ProportionHeld`.

| vector | what it shows |
|---|---|
| `hold-take-out` (`coversPerAction` 1) | three outside; `toSpot` 1,000,000 base: bob covered (798,867 base for 79,131,060 quote, reward 399), nothing moved, event 18; `cancel`: carol covered (724,243 for 71,700,057), the order stays, event 18; `toSpot` again: dave covered (649,799 for 64,330,101), the 1,000,000 move; `cancel` again: the order leaves; `withdrawMargin`: 1,000,000 |
| `hold-take-ends` (re-pinned) | a request wrong in itself (2,000 out of a row of 1,000) is still refused, `insufficient funds`, and the refusal undoes the covers it made: all three still outside; then the take ends `stopped` 2 with two covers, and bob's `payBack` is made while he is outside |
| `hold-read-answers` (re-pinned) | step 21: `toSpot` of 1 atom makes two covers and moves nothing, event 18 |

| planted | seen |
|---|---|
| `TakeOutRefused` (refused as before; the covers undone) | red: `hold-take-out`, `hold-read-answers`; typed in `what_is_taken_out_waits_for_the_covers_and_each_press_moves_on` |
| `TakeOutPastBacklog` (moved although somebody is outside) | red: the same; the row falls to 2,000,000 with two outside |
| `LegsPastBacklog`, `PayBackHeld` | went UNSEEN once the takings out of `hold-take-ends` made covers (its take then found nobody outside); red again with the script above |
| `InterestInTwo` | went unseen while a lend order's `cancel` row was loosened by K1's whole bound; K1's transfers before a taking out are now counted apart (`Outcome.more.out`), and it is red again |

Streams (the 12 of `the_streams_hold_no_default`): the 7 takings out that were refused now go
through after their own covers; event 18 was sent 0 times under the rules as they stand (once
under part one of the 21:00 decisions, twice with tenth steps). Borrows 426, cover steps 255,
takes ended 1, nothing short, nothing booked: as before. `the_streams_keep_every_invariant`:
2 `cover`s still find something where 3 did (the floor moved with a line saying why).

**H: K6 and K5's cap.** Confirmed asserted by default, with the by-hand exceptions named at K6
in actions-2.md. Nothing reaches either through actions here. For the service builder: build
neither path; a position K1 cannot cover in full is left outside (no step, nothing sold), K1a
holds the takers, `payBack` and `toMargin` are not stopped, and event 19 says so to everybody:

`coverShort(market, token, short, time)`: `token` the token it owes; `short` what the sale of
all its collateral would leave unpaid (0: only the penalty could not be paid in full).

The model keeps K6 as the detector: its K6 books in a state made by hand; the service's rule is
the switch `no_booking` (`config.noBooking` beside `config.byHand`). Vector `hold-cannot-cover`
(by hand): `cover` is `nothing to cover`; a buy is accepted with `stopped` 2 and event 19
(short 25,696,420,976 quote); bob's `payBack` of 100,000,000 base is accepted and sells nothing
(`stopped` 4: rule 15); his `toMargin` of 30,000,000,000 quote takes him inside; the buy is
taken; his `payBack` of the rest sells 838,160,843 base for 10,090,010,996.

| planted | seen |
|---|---|
| `ShortBooked` (new, family `hold`) | red: `hold-cannot-cover` (the step is made and K6 books 25,696,420,976) |
| `LossFromOwed` | RETIRED: it changed who pays inside a booking the service never makes; no detector reads it |

Findings: `payBack` does not help a position that cannot be covered (rule 15 lets it sell
nothing below break-even); with G's one step, `band-reserve-lent` (by hand) books 25,696,420,976
by K6 at bob's own poke. Questions with shapes are at K6.

**Leftover 2: the cover made ahead of a pusher's buy, every other party to the atom**
(`adv_weakest_nobody_else_below`). With the pusher (0 for each without him), holding 0% | 50% |
90%: the pool's other members +94,416 | +47,208 | +9,441; the maker of the asks 0; the
arbitrageur +2,566,932; the fee pot +94,404. Seen red by `AheadFromPot` (new; the pusher is
paid the pool's whole fee pot of the collateral token, 37,859): the pot +56,545, the others
+56,557 | +28,278 | +5,655. NOT SHOWN and taken out: "nobody but ann is below where they would
have been". Without the pusher every other figure is 0 and his push pays them, so the sentence
says only "none ends under 0"; the fault made for it leaves it true. The family rows missing
from vectors-2.md's table (`tie`, `least`, `ahead`, `hold`, `proportion`) are added as dated
rows.

### 19 Dec: K1 takes turns (the coordinator's decision on K1's order)

His words are at K1 in actions-2.md (one `COORDINATOR 2026-12-19, K1's ORDER:` line, verbatim),
with the dated line that states what was built. No run-5 line "about the fixed order" stood at
K1 (the reading "quote first" was in K1's own words and in two vectors' notes), so both lines
are at the end of K1's lines, before K2.

**Asked before building.** (1) Does a shape with no stored figure do the same? No: which token
was covered last is in no row; a turn read from the clock's time or "the one further outside
first" is another rule (M3 gives no measure across the two tokens). (2) Is there a state where
turns are worse for "no default" than the fixed order? None found: I16 does not rest on K1's
order (C4b, K1a, K1b hold it). What turns change the other way: ONE position of the other
token at its line takes every second step; under the fixed order a long at its line took
every step and the shorts none.

**The stored figure.** `Market2.cover_turn: u8` (1 quote at `createMarket`, 0 base); on the
wire `coverTurn` in the clock query and as the fourth field of event 8,
`clockChanged(market, slow, time, coverTurn)`; event 8 is also sent by a cover step that moves
the turn. No row and no index more: a cover step already writes the market row.

**Kept (the coordinator's answer, 19 Dec).** `coverTurn` stays the fourth field of event 8, and
event 8 stays sent by a cover step that moves the turn: the page's picture is built from
events alone (no read repairs it), and the plugin's preview of an action's covers needs the
turn exact. EVENT 8 HAS FOUR FIELDS FROM THE FIRST STAGE 2 PACKAGE,
`clockChanged(market, slow: i64, time: u32, coverTurn: u8)`: nothing of stage 2 is on a chain,
so no stage 2 package ever declares it with three. The field is on the list for the service
builder and the page builder (the section of that name, below).

**Who uses it** (`Model::cover_order`, one place): the trade's K1; the clock's K1 (K1c); rule
14's `cover`; `payBack`'s K1 (passes over the sender's own, as before); the K1 before a taking
out (`toSpot`, `withdrawMargin`, `cancel`, `cancelAll`); K1b's choice when the trial leaves a
position of each token outside. Every step that covered moves the turn to the other token.

**The checker** (`check2::check_step`, from the cover steps the action reports, not from the
engine's figure): the turn after an action is the token its last cover step did not cover,
unchanged with no step; and for `poke` and `cover`: a turn's token that a step passed over,
with no later step for it, has its weakest position inside at the end.

**Vector `turn-long-short`** (typed: `k1_takes_turns`, tests/hand2.rs). One step an action,
100% a year, bob short at his line (926,102,058 quote, owing 5,005,000 base), carol long at
hers (9,215,712 base, owing 498,009,966 quote); four pokes thirty days apart, then a `cover`.

| step | with turns | fixed order (`CoverFixedOrder`) |
|---|---|---|
| 11 | carol: 901,870 base sold for 90,105,736, penalty 901 | carol, the same |
| 12 | BOB: 186,828,800 quote for 1,868,166, penalty 186,828 | carol: 815,013 for 81,288,300 |
| 13 | carol: 1,655,398 for 165,585,809 | carol: 735,649 for 73,259,143 |
| 14 | bob: 147,737,811 for 1,477,231, penalty 147,737 | carol: 663,881 for 66,019,934 |
| 15 (`cover`) | carol: 628,323 for 62,891,909 | carol: 100,322; then bob: debt 6,864,693, 401,871,108 quote for 4,028,366, penalty 401,871 |
| bob at the end | 590,866,315 quote, owes 3,199,581 | 523,427,207 quote, owes 2,836,328 |

Under the fixed order bob waits 120 days outside his line with no step (debt 5,005,000 ->
6,864,693) and his one cover costs him 67,304,497 more quote sold and 67,306 more penalty than
the two steps with turns.

| planted | seen |
|---|---|
| `CoverFixedOrder` (family `turn`) | red: `turn-long-short`, the checker at step 12: "K1's turn: market 1: it was token 0's turn, a step covered the other token ([1]), and bob, owing token 0, is outside its line" |
| `TurnNotKept` (crate tests) | red: the checker at step 11: "the turn was 1 and the action's cover steps covered [1]; it is 1 and should be 0" |
| `TurnNotSaid` (crate tests) | red: tests/live2.rs, the picture's `clock` |

**Every pinned figure that moved.**
- `interest-bound`, `interest-bound-penalty`, `payback-lend-level-held`: a short no longer
  waits behind ONE long, so their crowd grew (five shorts of 2,000,000 base at their line, bob
  the last by 1,000 atoms; dave 2,500,000 with collateral to spare; carol's long). 27 -> 48,
  27 -> 48, 27 -> 46 steps. `interest-bound`: the eighth poke charges 591,475 of 1,148,276 due
  (592,900 by I16's own test), the ninth 25,477. `interest-bound-penalty`: 18,848 of 1,116,085
  (20,182; 18,969 with the form before R1). `payback-lend-level-held`: the sale buys 904,999
  base and ends by K2a alone (`stopped` 2); pressed again 3,647,642.
- `cover-order-weakest`: its last `cover` makes the same five transfers in another order.
- 115 more vector files: the new field alone.
- tests/fuzz2.rs, `the_streams_hold_no_default` (12 seeds): under the rules as they stand no
  figure moved ([426, 255, 0, 0, 0, 0, 28, 1, 0, 246]); the four rows that plant something off
  made fewer cover steps: [490, 1_197, ..] -> 1_179; [465, 592, ..] -> 589; [474, 635, ..] ->
  633; [429, 324, .., 22, 0, 255] -> 322 and 21.
- No walk and no report figure moved (tests/adv.rs, tests/adversarial.rs: their pins passed
  unchanged).

### 19 Dec: no thinning of a lender's notice (the coordinator's 21:50 decision, C and D)

Dated lines in actions-2.md at W, L2, rule 16 (the rule, the three conditions, the five
things the text did not decide), K1a, I11, I18 (new), events 9 and 18, section 6;
service-2.schema (the level), live-2.md, vectors-2.md.

**The rule.** Each noticed order counts WHOLE until it has left; its end is fixed when the
notice is given; from `giveNotice` on it earns nothing. At or after its end it leaves by
anybody's `endNotice` (kept, a leaving now), its owner's `cancel` or `cancelAll` (one order
at a time). The leaving: C1, K1, K1a's test, then THE COVERS ITS LEAVING CAUSES, at the state
before it leaves: while the weakest position owing the token the order offers would not be
inside its line without the order, one cover step of the least amount after which it is
(penalty to the pool's fee pot, nobody rewarded), counted in the action's
`covers_per_action` with K1's; then it leaves. Steps run out: accepted with nothing of the
order moved, event 18 (`action` 3, 4, 5), the next press goes on.

**(i) No default at every step.** `notice-whole`: row SL 4,950,000,000, SN 4,950,000,000,
count whole from the notice (1,018) to its end (87,418); no cover in the day; at 87,422 the
leaving covers bob first (2,183,982 base for 218,194,367 quote, penalty 2,183), then the
row is 0, 0 and nobody is outside. The vector runner holds I16 after every step of the four
vectors; `adv_notice_lump` asserts it over its eight rows; the 24 lender streams hold it
(17 notices, 14 `endNotice`). New checker rule I18: a leaving leaves nobody outside.

**(ii) One action's bound, and how long an order is kept.** A leaving's covers are the
action's own cover steps; I13 and `most_transfers` are unchanged. Presses until the order
had left:

| case | positions | steps an action | presses | kept past its end |
|---|---|---|---|---|
| `adv_notice_lump`, notice 20%, 50%, 100% of the level, nobody trades | 2 at their line | 2 | 2 (4 cover steps) | 6 s (one block a press) |
| the same, a trade one block before the end | 2 | 2 | 1 | 0 s |
| `notice-leave-waits` | 3 need it | 2 | 2 | same block |
| `hold-take-out` | 3 outside and needing it | 1 | 6 leaving presses | same block |
| 24 lender streams | | 2 | 1 waited, left at the next press | 86,408 s (nobody pressed) |

The 100% row is the lump larger than the lend levels can buy: 3,221,437 base sold, the
level's count 4,900,000 -> 0. Bound: `ceil((O + P) / covers_per_action)` presses for O
positions outside and P needing the order, one step each; no bound under D20's 5,000
borrowers a side, and a second step for one position is possible (not seen). While kept the
lender earns nothing, is charged nothing, and his order may still be filled at its price.

**(iii) The trader who knows the end** (`adv_notice_lump`): the waiting trader -10,574
(20%, 1,000,000 base sold) and -848 (50%, 431,859 sold); the walker -10,574 and -798, selling
no more than the one sale. Ann, with nobody trading: 61,845 less when the 20% order has left
(2,998 before the end; thinning: 62,303 by hour 23, 64,195 at 24 h), 33,984 at 50%, 17,047
at 100%.

**What left.** The level row: `E`, `due`, `base`, `SN0`, `E0`, `base0` (it is `SL`, `SN`,
`gacc`, `snapA`; `SN` stays for the earning size, W does not read it). Event 9: 15 -> 9
fields. `lendBook`: `noticeWeight`, `dueShares`, `noticeBase` and the three `older…` fields.
"N leaves at T" for one's own order: event 11's `noticeEnds`; no level figure.
Vectors retired: `notice-thins`, `notice-run-out`, `notice-rebase`; new: `notice-whole`,
`notice-leave-waits`, `notice-end-fixed`; re-pinned: `hold-take-out` (29 -> 32 steps).
Tests retired (tests/hand2.rs): the four tests of the batches and `notice_schedules`; new:
`the_noticed_order_counts_whole_until_it_has_left`,
`a_leaving_waits_for_its_covers_and_the_next_press_goes_on`,
`a_notices_end_is_fixed_when_it_is_given`. Reports retired (tests/adv.rs):
`adv_notice_left`, `adv_notice_overlap`, `adv_notice_chain`; `adv_notice_lump` rewritten.
Commit 4954408f82 stays in history as the measured alternative. The pool's exit queue keeps
its thinning (not touched).

| planted | seen |
|---|---|
| `NoticeCountedLess` (new) | red: `notice-whole` (I7 at step 22: the engine's thinner count forgoes interest the checker sees due; typed: the count 0 and bob outside at the notice); the report's "the notice takes nothing from the level's count: 9800000 before it, 4900000 after"; the lender streams (I7) |
| `LeavesBeforeCovers` (new) | red: I18 in `notice-whole` (step 27, bob), `notice-leave-waits` (27, frank), `notice-end-fixed` (19), `hold-take-out` (25); the report's "when the order has left nobody is outside" |
| `LeavePastBound` (new) | red: I18 in `notice-leave-waits` (27, bob); typed in `hold-take-out` (step 25: all three outside) |
| `NoticeEndFollows` (new) | red: `notice-end-fixed` (order 2's end 4,614 where 87,414; its `cancel` at 4,714 is taken) |
| `NoticedEarns` (kept) | red: I11 at the notice (`notice-whole` step 18: "LIN is 4950000000, the earning levels hold 0") |
| `EndNoticeKeepsWeight` (kept, reworded) | red: I11 at `notice-whole` step 27; the lender streams |
| retired with the batches | `NoticeNotThinned`, `NoRebase`, `RebaseWhenAllOut`, `RebaseEarly`, `RebaseWrongSide`, `OldBatchDropped`, `OlderNotCounted`, `FoldNever`, `NoticeSpillOff`, `NoticeNotClamped` |

**Suspected, not shown, not built.** 7L reads L2 before the action's clock step; the step's
interest could make a free order needed. A re-read after C1 was tried with a planted fault
for it; no vector and none of the 24 lender streams saw the fault red, so both were taken
out again.

**Long runs for the other machine** (not run here):
`EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
(about 2 s a seed: 35 minutes);
`LEND_SEEDS=1000 cargo test --test lend streams_of_lenders -- --nocapture` (24 seeds take
under 20 s here: about 12 minutes; it prints the tally with `waited`, `left_late`,
`kept_most`, `presses_most`, `pending`).

### 19 Dec: rule C's five shapes answered; L2 for `cancel` is read after the clock step and K1

The coordinator's answer is at rule 16 in actions-2.md (one `COORDINATOR 2026-12-19, RULE C's
SHAPES:` line, verbatim): the five shapes of "no thinning" stand AS BUILT (who may make a
noticed order leave; the next press goes on with nothing stored, the mark NOT built; `SN` kept;
a new borrow may lean on a noticed order; a noticed order nobody needs may leave at once), and
one change, (a): L2 for `cancel` is read after the action's clock step and K1.

**What was there.** The note of the section above ("7L reads L2 before the action's clock
step") was not right: 7L makes C1 first (`Run::before2`), so `leave2` read L2 after the clock
step's interest and the clock's K1, and BEFORE the K1 a taking out makes (E of 22:30).
`cancelAll` already read it per order after both; `endNotice` reads no L2 (the notice's end is
the order's own time); `giveNotice` reads `not needed` after C1.

**What is built** (`Run::leave2`, src/lend.rs): C1; K1; `notice needed` (L2); K1a's test
(accepted with nothing moved, event 18); for an order whose notice has ended the covers its
leaving causes; then it leaves. A refused `cancel` changes nothing, so the covers its K1 made
do not stand.

**The difference is real in one direction; the fault is not an equivalent.** Vector
`lend-leave-after-covers` (typed: `a_cancel_reads_l2_after_its_clock_step_and_covers`,
tests/hand2.rs). Bob, erin and frank stand at their line on dave's bid at 99 (order 2); nobody
reaches his bid at 80 (order 3); no notice. A day (the average comes to the pool's price; each
takes back to its line), then an hour: its interest puts all three outside.

| step | what | with the read after K1 | read before K1 (`LeaveReadsFirst`) |
|---|---|---|---|
| 27 | carol's `poke` | the clock's K1 covers frank (99,612 base for 10,040,096 quote) and bob (99,622 for 10,039,096); erin is still outside | the same |
| 28 | dave's `cancel` of the bid at 99, same block | K1 covers erin; the bid is still needed: `notice needed`, nothing stands | `notice needed` (erin outside) |
| 29 | dave's `cancel` of the bid at 80 | K1 covers erin (99,632 for 10,038,096, penalty 99, 49 of it dave's reward); nobody needs the bid: it leaves with 4,000,000,000 quote | `notice needed`: RED, `steps[29]` |
| 30 | `cancel` of the bid at 99 again | `notice needed` | |

Step 28's refusal is L2's own: planted `LeaveNotFree`, the bid at 99 leaves and I18 names who
is outside without it. In the 24 lender streams (tests/lend.rs, printed): of 218 `cancel`s of
lendable orders 4 are taken now that the read before K1 refused, none the other way.

**The other direction (the suspected path out) was looked for again and not found.** Free at
the read and needed once K1 has covered would need a cover that weakens the order's own
debtors. An order free by M3 means the weakest owing its token is inside, so K1 covers only
positions owing the OTHER token; such a cover takes the other side's levels and moves the pool
and the average in favour of the order's debtors. No vector, and none of the 218 stream
cancels, shows it. It is closed by where the read stands.

**Not decided by the text** (written at L2): somebody owing the order's token still outside
after the action's K1, the order under no notice: built `notice needed`, the covers do not
stand (as before, and as `cancelAll` passes it over); the other shape is K1a's test first
(accepted, the covers stand, event 18).

**For the owner's sheet, rule C in three figures.**
1. `notice-whole`, the cover at the notice's end (step 27): bob's row gave 2,188,349 base:
   2,183,982 sold for 218,194,367 quote (99.907 a base), the pool's trading fee 2,184, the
   penalty 2,183. Against being covered at that price with no penalty he lost the penalty:
   2,183 base, 218,096 quote at the cover's own price (a thousandth of what was sold).
2. The penalty, 2,183 base, went whole to the pool's fee pot (the pot's base 4,367 after the
   step: the fee and the penalty); nobody was rewarded (a cover a leaving causes pays the pool).
3. The 24 lender streams gave 17 notices: 6 reached their end with somebody still needing the
   order, 10 reached it with nobody needing it, 1 left free before its end by its owner's
   `cancel`; none was filled before its end, none was still running at its stream's end.
   ("Needing" at the end: at the first block at or past it, on a copy that has made the clock
   step and K1 as any action there would, the weakest owing its token is not inside its line
   without the order.)

**Decided by the coordinator, 19 Dec (the question at L2 above).** "The reading at L2
(somebody owing the order's token is still outside after the action's K1, and the order is
under no notice): AS BUILT, `notice needed`, and the refused action's covers do not stand.
Reason: pressing again cannot help there (the lender has to give notice), and a service that
calls `cancel` must see the abort. Event 18's 'accepted with nothing moved' stays for the
cases where another press goes on." Nothing changes in the model.

### 19 Dec: rule H's trial is the very step that is made (found by the stage 2 service's builder)

The finding, in its words (the service's commit 5e0dd1d253, built against 76226001a9):
"`left_outside` (the model's switch for rule H, behind `no_booking`) tries a step whose amount
K3 searched WITHOUT the action that follows (`x2.ahead` is not carried into its trial), while
the step K1b then makes searches WITH it and can be larger: where they differ the model can
say 'can be covered in full' and then book. The service tries the very step it makes."

**(1) Read in the code: yes, the two searches could differ, in K1b alone.** `left_outside`
made its trial on a fresh run and copied `covering`, `to_pot` and `leaving` into it, not
`ahead`. The trial's `cover_step` then searched K3's amount with no action following: the
least after which the position is inside as the state stands. K1b's own step searches the
least after which it is inside AFTER the action's legs (the whole debt if no amount does).
They differ whenever the action's legs weaken the covered position, which is the only case
K1b is for. The other users were whole: the trade's K1, the clock's K1 (K1c), rule 14's
`cover`, `payBack`'s K1 and the K1 before a taking out set no `ahead`; the covers a leaving
causes (rule C) set `leaving`, which was carried.

**(2) The state, and what the model did there** (vector `hold-cannot-cover-ahead`; by hand:
the band off and `config.noBooking`; typed:
`the_trial_of_a_cover_made_ahead_is_the_step_that_is_made`). Bob owes 10,022,473,504 quote
against 131,852,130 base, a million base atoms inside his line. Carol sells 1,500,000,000
base: the pool's price is a sixth of what it was, the average has not moved in that block, so
bob is still inside his line, and the sale of all his base at the pool as it stands would
leave 8,021,354,514 unpaid. In that block dave's margin buy of 280,000,000 base would borrow
3,576,280,363 quote; with that much more owed bob would be outside.

| dave's buy (step 11) | at 8b9beb2afd (now planted `TrialWithoutAction`) | built |
|---|---|---|
| the trial | a least step (bob is inside as the state stands): can be covered in full | the whole debt, the step K1b would make: cannot |
| cover step | all 131,852,130 base: 131,588,953 sold for 2,001,118,991 quote, fee 131,589, penalty 131,588 | none |
| K6 | BOOKS 8,021,354,514 | nothing |
| event 19 | none | market 1, token 2, short 8,021,354,514 |
| dave's legs | run: 280,000,000 base for 3,572,707,655 | end before their first: `stopped` 2, nothing borrowed |
| bob | no base, no debt | as he was |

So under the switch the model booked where the service's rule says nothing is booked. It
broke nothing else there: I16 is promised by nobody in a state made by hand.
**Under the rules as they stand for everybody (no switch) the gap did nothing:** the trial is
asked only under the switch; K1b's step is made as searched and "K6 books nothing" is asserted
after every step of every tied vector, walk and stream.

**(3) Built.** `Run::cover_amount` (src/debt.rs) is the one function that decides a cover
step's amount (K3's search with the action that follows and the leaving order).
`left_outside` asks it and hands that amount to its trial; `cover_step` asks it on the same
state. New checker line (`check2::check_step`): under the service's rule a step that books
fails, "H: under the service's rule nothing is booked".

| planted | seen |
|---|---|
| `TrialWithoutAction` (new, family `hold`) | red: `hold-cannot-cover-ahead`, the checker at step 11: "H: under the service's rule nothing is booked, and K6 booked a loss of 8021354514 of token 1 of market 1"; typed: the cover of all bob's base and the loss |
| `ShortBooked` (kept) | red by the same checker line in that vector (step 11); red in `hold-cannot-cover` as before (the step is made and K6 books) |

**(4) Could any of the 1,000 streams have reached it? No, from the generator.** The switch
is set in one place, `vector2::setup`, from a vector's `config.noBooking` beside
`config.byHand`; two vectors ask for it. tests/fuzz2.rs (`start`), tests/lend.rs and the
worlds of tests/common/world.rs never set it, so no stream ever ran the trial. The borrowing
flavour of fuzz2 does make margin takes that K1b covers ahead of, on the default path, where
the step is made as searched and its K6 is asserted 0 after every step.

**The rig's I7.** Agreed, no action: the model's I7 holds `SD`'s fall to what each cover step
raised (`min(raised, debt)` and K6's loss), and the vectors compare the service's figures to
the model's to the atom, so the rig's looser bound (whom a cover covered) loses nothing the
vectors do not hold.

**Accepted as built by the coordinator, 19 Dec** (commit a9705fee5c).

### 19 Dec: the streams and the coarse tokens (a seventh flavour on grown rows; counts per market)

The coordinator's word: the streams hardly borrowed in market 2 and on market 3's quote
side, so "no loss in 1,000 streams" said little about coarse tokens; measure per market,
then make the streams borrow, cover and repay there too; the least position stays as it is.

**Measured first, before any draw changed.** Flavour 5 (the borrowing streams) on the
fixture as it stood, under the rules. Each cell: borrows of base / of quote; cover steps of
a base debt / of a quote debt; repayments of base / of quote; `position too small`.

| | market 1 | market 2 (base row 50,000 atoms, precision 0) | market 3 (quote row 90,000 atoms) |
|---|---|---|---|
| seeds 11 to 22 (always run) | 47 / 111; 46 / 164; 6 / 55; 1 | 0 / 169; 0 / 45; 0 / 37; 190 | 99 / 0; 0 / 0; 22 / 0; 55 |
| seeds 11 to 210 (419 s here) | 662 / 1,790; 540 / 2,710; 122 / 858; 11 | 0 / 2,378; 0 / 687; 0 / 454; 2,781 | 1,487 / 0; 0 / 0; 235 / 0; 1,095 |

The coarse token of each market (market 2's base, market 3's quote) was never borrowed, and
market 3 made no cover step at all.

**Why: the fixture, not the rule.** The least position is 10,000 atoms a side.

| | the pool's row | room under the debt limit (half the row) | what one block's band lets through | can it be opened |
|---|---|---|---|---|
| market 2, owing base | 50,000 | 2 debts of the least size | about 620 atoms | no: the borrow is sold in the action that makes it, 10,000 at once |
| market 2, owing quote | 7,000,000 | 350 | | yes, with 10,000 base atoms of collateral: a fifth of the pool's base row; near its line it owes about 19% of the quote row, so two such at once |
| market 3, owing quote | 90,000 | 4 | about 1,100 atoms | no, for the same reason |
| market 3, owing base | 4,000,000,000 | 200,000 | | yes, with 10,000 quote atoms of collateral: a ninth of the row; near its line it owes about 10.5% of the base row |

**What was built.** A seventh flavour, 6: flavour 5's weights on a second fixture
(`start_as(faults, bits, coarse)` in tests/fuzz2.rs) whose coarse rows are 10,000,000 atoms
at the same prices: market 2 is 10,000,000 base and 1,400,000,000 quote (200 times the row),
market 3 is 444,444,444,444 base and 10,000,000 quote (111 times). The least position is
then a thousandth of the row and about a twelfth of what the band lets through in a block.
Nine actions in ten are in markets 2 and 3 (one in ten in market 1). Nine borrowing draws in
ten are counted in UNITS: a unit is the least position in both tokens (10,000 atoms of the
coarse token, or their worth of the other at the pool's price); a margin take is of 1 to 4
units, a `toMargin` of 2 to 10, a `payBack` of 1 to 5. The tenth draw is as flavour 5's.
Flavours 0 to 5 draw as they did on the fixture they had: the whole of tests/fuzz2.rs
passes with every pin as it was (the five rows of `the_streams_hold_no_default`, seed 155's
three tests, the five raw cases); NO PIN MOVED.

**After** (flavour 6; the same cells):

| | market 1 | market 2 | market 3 |
|---|---|---|---|
| seeds 11 to 22 (always run) | 2 / 2; 4 / 9; 0 / 1; 0 | 58 / 93; 76 / 72; 10 / 29; 32 | 79 / 56; 110 / 37; 6 / 12; 23 |
| seeds 11 to 210 (297 s here, with the build) | 19 / 21; 30 / 50; 1 / 5; 0 | 1,051 / 1,675; 1,264 / 1,882; 159 / 495; 591 | 1,265 / 807; 1,661 / 655; 146 / 163; 339 |

In those 200 streams: 4,838 borrows, 5,542 cover steps, 941 of them of the whole debt; K6
booked nothing; no step short, of dust or not ("no default" at the average and at the pool
as it stands, asserted after every step); rule 15: no repayment left its sender weaker.
NO DEFAULT HOLDS in the coarse streams by the rules as they are.

**The floors, and the fault that turns them red.** `the_coarse_markets_borrow_cover_and_repay`
(always run, seeds 11 to 22) asks of each coarse market: borrows at least 40, cover steps at
least 10, repayments at least 5, borrows of the coarse token at least 10, cover steps of a
debt in the coarse token at least 3 (measured: 151, 148, 39, 58, 76 in market 2 and 135,
147, 18, 56, 37 in market 3).

| planted | what it is | seen |
|---|---|---|
| `LeastWrongSide` (new, family `least`) | the least position reads the collateral on the row of the token OWED | red: the 12 coarse streams borrow, cover and repay nothing (`position too small` 172 and 140), the floors fail; red in the vector `least-position` |

**The stream lines.** `the_streams_hold_no_default` and both long runs print one line
`PER MARKET ...`: for each market the borrows of base and of quote, the cover steps of a
base debt and of a quote debt, the repayments of base and of quote, and the refusals
`position too small`. A printed figure is not an assertion; the floors above are.

**The long runs** (another machine; about 2 s and about 1 s a seed here):
`EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
and
`EX_SEEDS=1000 cargo test --test fuzz2 the_coarse_streams_hold_no_default_long -- --ignored --nocapture`.

**Not decided by the text** (at rule 21, nothing built): a market whose pool holds only a
few least positions of a token has no borrowers of that token, and nothing says so at
`create`; shapes: nothing more; the page says it from the pool's row and `minPosition`; a
refusal of its own.

### 19 Dec: the leaver's-wait trial (MEASURED, NOT A RULE; nothing adopted)

The coordinator's question on finding 3 (a leaver's wait has no bound in time): what the waiting
founder is paid as built, and what the wait becomes, and costs borrowers, if a waiting exit
counted as a notice exactly as a lender's notice does. A switch in the model's stage 2 state
(`s2.leaver`, `LeaverTrial`, off by default; no vector, rule text or default sets it; with it
off nothing of it runs: `ex-vec check` 209 vectors, 0 failed, no vector and no pin moved).
Printed by two tests that assert nothing: `adv_leavers_wait` (tests/adv.rs, `--ignored`, about
100 s) and `the_leavers_wait_trial_in_the_streams` (tests/fuzz2.rs, `--ignored`).

**The plain answer on "at its end".** A lender's notice at its end (rule 16b as built) makes,
before the order leaves, one cover step for each position that would NOT be inside its line
(M3) with the order's counted size out of `B`: weakest first, the least amount after which it
is inside without the order, penalty to the fee pot, within `covers_per_action`. So it DOES
reach a position that is inside its line as the state stands: exactly those that are inside
only because the order is counted. It reads the line and nothing else. IT HAS NOTHING FOR THE
DEBT LIMIT (`SD * 1,000,000 <= debt_limit_ppm * R`): a lend order is no part of `R`, so a
lender's leaving cannot break that limit and nothing at a notice's end asks it. And the debt
limit is the one thing that holds the founder in the drain walks: there the largest borrower
is inside his line nearly twice over (400,000,000 base against 50,000,000 quote owed), and
not one share can leave because `SD` is half of `R` already.

**The shapes measured.** In all three a request stands as a notice of `notice_secs` (a day; the
rate of both tokens climbs until then, `notice_until`), the queue's own rate goes on as built,
and at or after the end a PRESS (anybody's `poke`, as `endNotice`; the leaver's `claimExit`)
makes K1, K1a's test, the covers the leaving causes, then a slice of the request's own
generation for what the floors and the debt limit allow.
- **B1, the literal transfer:** the covers are rule 16b's with the request's reserve for the
  order: a position that would not be inside its line with both reserves less the WHOLE
  request's part gets the least cover after which it is (the whole debt if no amount does).
  The debt limit only cuts the slice afterwards; what it cuts waits on, and every later
  press covers again.
- **B2:** the same, and the covers go on (weakest first, the least amount) until the whole
  request fits the debt limit too.
- **B0:** as B1, but covers are asked only for the shares the debt limit lets leave as the
  state stands (nobody is covered for reserve that then stays).

**What B1 does where the leaver is the whole pool.** With every share gone there is nothing left
to cover from, so no position that owes is "inside its line without the leaving reserve":
every debt is covered WHOLE before he leaves, and then the debt limit holds nothing. That is
why B1 and B2 are the same in the first three walks; they part where the leaver is a part of
the pool (the fourth walk, 30%).

**The walks** (a pool of 100,000,000 a side, fee 1,000 ppm; the founder holds every share; a
poke every 600 s, which under a shape is also the press). Worth is counted at the price
outside (1 quote a base); "paid" is against the 200,049,951 all his shares were worth at
the request. In every row: I16 held after every step, also at the pool as it stands, K6
booked nothing, nobody was outside after a leaving.

1. `adv-drain`, nobody else trades, 20 days: ann owes 10,000,000 quote, mal the most the rules
   allow; `SD` 50,000,000 of `R` 100,000,000 (the limit is half: `R` may not fall at all;
   without his shares `R` would be 0).

| | the wait | the founder | the borrowers |
|---|---|---|---|
| nobody asks to leave | | +12,472,288 (113.8% a year): 12,387,971 quote of interest and 10,208 base of fees and penalties in the fee pots | interest 12,387,971 quote (the rate climbs 5% an hour to its ceiling, 500% a year, because the debt stands at its limit); 638 cover steps, 6,589,099 base sold, penalties 6,380; mal -10,445,293, ann -2,401,240 |
| A, as built | never: 100% of the request waits after 20 days, no slice ran | the same to the atom | the same to the atom |
| B0 | as A | as A | as A |
| B1 and B2 | all but the floors' 4,998 shares had left 86,400 s after the request, in 2 presses | got 200,240,912 base and 50,047,446 quote: +50,254,924 | 2 cover steps, both caused by the leaving, both of positions inside their own line, each the whole debt; 100,050,822 base sold to repay both debts whole (50,000,000 quote at the request and 12,702 of interest), penalties 100,050 (all to the fee pot); interest 12,702; mal -49,112,072, ann -1,138,852 |

   So AS BUILT THE WAITING FOUNDER IS PAID WHAT HE WOULD BE PAID IF HE HAD NOT ASKED: the
   request changes nothing while the debt stands at its limit. What he is paid is the
   borrowers' interest at the ceiling rate, 113.8% a year of his shares' worth, for as long as
   they do not repay. With an arbitrageur after every cover (the second `adv-drain` walk) the
   figures are: as built +12,615,702 (115.1% a year), interest 12,572,801, 459 cover steps, mal
   -10,411,546, ann -2,171,813; B1 and B2: left after 86,400 s, +50,280,796, mal -49,112,072,
   ann -1,138,852.

2. "Drained by pokes", 30 days: ann alone owes 40,040,000 quote of `R` 100,000,000 (`R` must
   stay at or over 80,080,000). Played under the rules as they stand (the printed report of
   the same name holds the clock's K1 back; this one does not).

| | the wait | the founder | the borrower |
|---|---|---|---|
| nobody asks to leave | | +17,832,530 (108.5% a year), all of it interest | interest 17,832,530 quote, no cover; ann -17,832,530 |
| A, as built | never: 18.8% left by the queue's rate until `R` stood at twice `SD`; 81.24% waits after 30 days | got 18,758,155 base and 18,788,775 quote; +16,889,029 (102.7% a year) | interest 16,655,321; 1,042 cover steps, 28,635,311 base sold, penalties 28,127; ann -24,304,257 (6,471,727 more than if nobody had asked) |
| B0 | 80.10% waits: one press at the notice's end took the 15,021,775 shares the limit still allowed | +16,652,406 | 1,159 cover steps; ann -25,653,897 |
| B1 and B2 | all but the floors' 5,789 shares had left 86,400 s after the request, 2 presses | got 169,304,346 base and 59,996,642 quote: +29,278,356 | 1 cover step, of a position inside its own line, the whole debt: 69,176,003 base sold to repay it (40,040,000 quote at the request and 10,171 of interest), penalty 69,176 (to the fee pot); ann -29,274,356 |

3. `adv-drain` again, the founder asks for 30% of his shares (without them `R` would be
   70,000,000; the limit allows none to leave), 20 days.

| | the wait | the founder | the borrowers |
|---|---|---|---|
| A and B0 | never: 100% of the request waits, as in walk 1 | +12,472,288 | mal -10,445,293, ann -2,401,240 |
| B1 | never: 53.77% of the request still waits after 20 days; 2,365 presses each took what the limit allowed after its covers | got 16,223,614 base and 12,389,244 quote; +9,209,007 | 2,711 cover steps, ALL caused by the leaving and ALL of positions inside their own line; 41,755,137 base sold, penalties 40,468; interest 8,462,668; mal -19,217,048, ann -2,302,642 |
| B2 | all 30,000,000 shares left 86,400 s after the request, in 1 press | got 39,027,929 base and 23,089,855 quote; +9,307,847 | 2 cover steps caused by the leaving, both of positions inside their own line (ann, the weakest, first; then mal), 122 more by K1 in the 19 days after; 33,318,300 base sold, penalties 33,245; interest 7,000,740; mal -14,388,023, ann -1,138,852 |

**The rate's climb** added nothing in any walk: the debt stands at its limit, or at four times
the target, so the rate already climbs at its fastest under A (to 5,000,000 ppm a year).
Under B1 and B2 the walks end the debt after a day, at 161,238 ppm (24 steps of 5% from
50,000). In a pool lent at or under its target a day's notice multiplies the rate by 3.2.

**No default under each shape:** held in every walk and every stream played (I16 after every
step, also at the pool as it stands; K6 nothing; no leaving left anybody outside; no press was
kept for want of cover steps, two borrowers and two steps an action).

**The streams** (1,500 steps each; the generator's people press at random: a `poke` or the
leaver's `claimExit` in that market). The three shapes gave THE SAME FIGURES in every run:
the streams have no leaver held by the debt limit, so they do not tell the shapes apart;
the walks do.

| streams | shape | waits ended | the longest | their mean | still waiting at a stream's end | the longest so far |
|---|---|---|---|---|---|---|
| 6 seeds (11 to 16) of each of the 7 flavours | A | 3,400 | 132,727,401 s | 5,007,922 s | 130 | 227,929,638 s |
| | B0, B1, B2 | 3,973 | 96,013,466 s | 2,918,230 s | 86 | 33,543,430 s |
| 30 seeds (11 to 40) of flavours 5 and 6 (the borrowing ones) | A | 373 | 262,770,475 s | 13,733,023 s | 30 | 227,929,638 s |
| | B0, B1, B2 | 405 | 65,679,918 s | 3,804,377 s | 10 | 31,536,677 s |

Under the shapes: 1,025 and 158 presses moved shares; a leaving caused 1 and 4 cover steps,
all of positions inside their own line; no press was kept; no stream failed a check.

**How long a stream is in its own time, and how to read 262,770,475 s (3,041 days) against it.**
A stream's clock (`tick`): of 40 steps about 16 share the block before, 12 come a second
later, 5 within half a minute, 3 after ten minutes, 2 after an hour, 1 after a day and 1
after a week (five times in six) or a year. Over 1,500 steps that is, first block to last:
the shortest 80,458,976 s, the median 238,816,838 s (7.6 years), the longest 460,871,050 s
(14.6 years) in the 60 borrowing streams; 20,217,142 s, 210,637,716 s and 435,974,381 s in
the 42 of all flavours. So the longest wait is a request that stood through most of a long
stream. It says little of days: rule 18 pays for at most `exit_gap_cap` (600 s) at each
clock step, 0.035% of the pool's shares, whatever time has passed, and a stream makes an
action about every 44 hours of its own time, in one of three markets; a request for a fifth
of a pool needs some 640 such steps, more than the 500 a stream has for a market. The same
is true under the shapes for the press: the longest a request had stood past its notice's
end when a press came was 95,927,066 s (65,592,918 s in the borrowing streams). Every
stream line now prints the stream's own time beside the two figures.

**What the words did not decide** (each built as read, for the trial only):
1. "Whatever the lender's notice does to the debt in its way": read as B1 (the line without
   the whole request's reserve). B0 and B2 are the two other readings, measured beside it.
2. Who presses: anybody's `poke` and the leaver's own `claimExit` (no new action). A request
   leaves only by a press, as a lend order does; the queue's rate goes on beside it.
3. A further request of an account that still waits restarts its notice (the later end).
4. Each request waits in a generation of its own, so that it can leave by itself;
   `exit_generations_max` is not asked under the switch (the checker's three lines that say
   otherwise are not asked under it either: the rate's bound on a step's slices, the split of
   a slice over all live generations, the generations' cap).
5. A cover a leaving causes pays the fee pot and rewards nobody, as rule 16b's.

**For the Linux machine** (the figures an owner is asked on come from there, not from the few
seeds above; commit of this section; from the model's standalone crate; one run at a time,
each about 40 minutes at the 2.25 s a seed measured here on 20 seeds):
- as built: `EX_ALL=1 EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
- B1: `EX_LEAVER=B1 EX_ALL=1 EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
- B2: `EX_LEAVER=B2 EX_ALL=1 EX_SEEDS=1000 cargo test --test fuzz2 the_streams_hold_no_default_long -- --ignored --nocapture`
  (`EX_LEAVER=B0` likewise). Each prints, near its end, the line `THE LEAVER'S WAIT, seeds
  11..1011: waits ended …, the longest … s; still waiting at a stream's end … (the longest so
  far … s); A STREAM'S OWN TIME, first block to last: the shortest … s, the median … s, the
  longest … s`, and under a shape the line `THE LEAVER'S-WAIT TRIAL, seeds …: presses that
  moved shares …, presses kept …, cover steps a leaving caused … (of positions inside their
  own line …), shares that left by a press …`. A seed that breaks "no default" is printed
  with its text and the run goes on (`EX_ALL`); under a shape that is a RESULT of the trial.
- all seven flavours side by side, A and the three shapes in one table:
  `EX_SEEDS=40 cargo test --test fuzz2 the_leavers_wait_trial_in_the_streams -- --ignored --nocapture`
  (1,120 streams; about 30 minutes).
- the walks (about 100 s; run here): `cargo test --test adv adv_leavers_wait -- --ignored --nocapture`.

### 19 Dec: the merge of claude/exchange at ccd3b134ea: rule 4c's entry `enterInProportion` under stage 2 (the coordinator's six points; the bound)

Stage 1's rule 4c came with the merge (commit b0d0b8889e): `enterInProportion(market, token,
amount, atMost) -> EnterResult`, rule 4's entry of `amount` of one token and of rule 4b's
figure of the other, refused `too much` over `atMost`, with no trade ever. The coordinator's
six points for stage 2 are at rule 4 in actions-2.md (a `COORDINATOR` line and the line under
it, which decides); all six are built as written. This section says how, the smallest cases,
and what the words left open.

**The action, in order** (`Run::enter_in_proportion`, src/model.rs). (i) What reads no figure:
`no market`, `not this market's token`, `zero amount`. (ii) `enter_first2` (src/stage2.rs): the
action's clock step (C1; K1c when interest was due), then K1 by `k1_out` (the turns; up to
`coversPerAction` steps with the clock's; the sender's own position covered like any other;
counted apart in `More::out`, as before a taking out). (iii) The figure, `Model::proportion` on
the rows (ii) leaves: `overflow`, then `too much`. (iv) `enter_alone`: rule 4's `enter(mk,
base, quote, 0)` with K1 switched off for it (`x2.in_proportion`; the amounts are exact, so
there is no leg, K1a ends nothing, K1b makes nothing ahead); the guard `fault: leg` reads the
entry's own result and tape only. (v) 4n in `after2`, as for `enterPool`. `before2` no longer
steps the clock for this action: the action does it itself, after its first refusals.

**A difference from `enterPool` to know about.** `enterPool` with two amounts exactly in
proportion makes no K1 (rule 4: K1 comes before a conversion's legs). `enterInProportion`
always makes K1, because point 1 puts the covers before the figure. So the two actions with the
same two amounts are not the same action under stage 2 when somebody is outside: one covers,
the other does not.

**The result.** `shares` and `paidIn` are rule 4's; `paidIn` is at most (amount, figure), a few
atoms under where shares are whole. `sold`, `bought`, `fee` and `levels` are 0 whatever the
action's covers traded: a cover step's trade is on the cover's own tape (`x2.cover_events`,
event 13 and its `traded`), never on the action's (`self.traded`). `returned` is {0, 0}. Under
4n the result is the same as with nobody waiting: the slice retires waiting shares, not the
entrant's. An entry whose shares all net leaves the pool's row as it was and sends no
`poolChanged` (the check asks for one whenever the pool's row changed, at either stage).

**The step check** (`check::entered_in_proportion`), apart from the engine: `Model::step_by`
plays `Run::replay_entry` on the state before with no fault planted, twice. First half only
(the clock step and the covers): the figure is read from the rows it leaves by the check's own
arithmetic, and the action's transfers must begin with its transfers. Both halves with
`enterPool(amount, figure)`: the state, the transfers, stage 1's events, everything stage 2
says (`More`: cover steps, events 7 and up), and the answer must be the same. "No trade" is
asked of the entry alone: the block's count of trades and the last price are compared with what
the first half left.

**A refused `too much` after the entry's own covers: the state exists.**
`proportion-enter-crowd`: three longs outside, the poke covers two, the read says 1,011,030
base for 100,000,000 quote; the entry from quote would first cover the third long (his base is
sold into the pool), which makes the figure 1,012,190: `too much`. Nothing stands, the cover
included, so the same entry is refused again and again until some other action makes that
cover. From base the same cover lowers the figure, and the entry is made: the third cover is
the entry's (576,321 base sold for 56,970,260 quote, fee 577, penalty 576, reward 288 to the
sender), then 0 sold and 0 bought, 993,948 shares for (1,000,000, 98,795,627).

**The bound** (point 6; the formulas and their derivation are at rule 4 in actions-2.md). In
one line each: (a) same transaction after a `poke`: 0 when nobody is outside after the poke;
with somebody outside NO BOUND OF USE, because a cover step's legs are not bounded by the band
(K4) and carry the average (D28), and `coversPerAction` bounds the count of steps, not their
size; the only true bound is the debt, `(1 + (f + pen) * u) / (1 - u)^2` with `u` = what the
steps raise over the reserve, 4.004 times at the debt limit. (b) Same block, others' trade
through the pool, nobody outside: `(1 + s) / (1 - s) * (1 + f * T)`, under `(1 + s) / (1 - s) *
(1 + f)` = 5.2334% at the defaults; not covering cover steps and the fees of trade through
levels. (c) Across N seconds: times `(1 + s)^(N / W)` for the average's walk and `1 + d *
(e^(rho * N / YEAR) - 1)` for interest; with one cover step between, no bound. The vector at
the bound is (b)'s, `proportion-enter-band-edge`: read 97,498,774, figure 102,501,210
(5.1308%), stated bound 102,601,210.

**What it means for a caller.** `atMost` is a budget, not a price guard: the entry sells and
buys nothing at any figure and takes no more than the proportion. A caller that wants the entry
made gives what it is ready to put in. A caller that gives the read's answer must be ready for
`too much`, and where the cause is the entry's own cover it must have that cover made by
another action first (`cover(market, max)`, rule 14), then read and enter.

**Tests** (tests/hand2.rs, every figure typed):
`an_entry_in_proportion_makes_its_clock_step_and_covers_first` (the crowd; red under
`EnterFigureStale`, `EnterNoCovers`, `EnterGuardWholeAction`, `EnterResultWithCovers`, and
under `CheckEnterFromBefore`, which is planted in the check itself);
`the_clock_step_moves_the_proportion_between_a_read_and_the_entry` (point 5, both tokens; the
figure to the atom: one under it is `too much`; red under `EnterFigureStale`);
`an_entry_in_proportion_nets_against_the_exit_queue` (red under `EnterNotNetted`;
`QueueEventDifference` shows the check compares what stage 2 says);
`the_figure_rises_by_the_band_and_the_fee_in_a_block` (red under `BandTwice`);
`an_entry_in_proportion_refuses_its_question_before_its_clock_step` (point 4, on a state by
hand, the only kind where the clock step itself refuses: the quote pot at the end of a u64; red
under `EnterClockBeforeChecks`).

**Not decided by the words; built as said.** (1) The entry's K1 covers the sender's own
position like any other (as before a taking out); `payBack`'s K1 passes it over. (2) "18/19":
an entry sends no event 18 (nothing of it is held back). (3) The vector "at the bound" is at
the band's bound, because the case after a poke has no bound of use. (4) The check's line
"accepted where its clock step and covers are refused" was not seen red: no planted fault
reaches it. (5) Point 4's order shows only where the clock step or a cover refuses, which in
play they never do; it is held on a state by hand.


### 19 Dec: three faults in the vectors, found by the service's builder

Found while the stage 2 service played the lend vectors (2e). No rule changed; one commit.

**1. A lend order's kind is `LEND`.** The final query `me { orders { kind } }` was written
`if kind == 0 { "STANDARD" } else { "POST_ONLY" }`, so a lend order (kind 2) was answered
`POST_ONLY`. Stage 1's schema is `enum OrderKind { STANDARD POST_ONLY LEND }` (wire 0, 1, 2).
`vector::kind_name` now names the three; any other kind panics (the model makes no such order).
Ten vectors have a lend order resting at their end and were reprinted in that field
(`POST_ONLY` to `LEND`): `cover-before-ended`, `cover-before-k2`, `lend-leave-after-covers`,
`lend-place-refusals`, `line-levels`, `notice-leave-waits`, `notice-whole`,
`payback-lend-level-held`, `role-one-at-a-time`, `threshold-walk`.

| planted | seen |
|---|---|
| `LendKindPostOnly` (family `lend-place`) | red: `lend-place-refusals` and the nine others, at `final.queries[..].answer.me.orders.edges[..].node.kind`; typed: `a_lend_order_is_named_lend` (tests/hand2.rs: dave's lendable bid at the end of `lend-leave-after-covers` is `LEND`, alice's post-only ask `POST_ONLY`) |

**2. `built` holds LEND.** `params::bit::BUILT` is 63: MARGIN, BAND, BORROW, COVER, LEND,
QUEUE (it was 47; 2e, lending by people, is built, all but rule 17). What follows:
- `open-bits-each`: `setOpen(16)` and `setOpen(17)` (steps 1 and 7) are `missing part` (LEND
  needs BORROW), no longer `not built`. `not built` stays covered there by 64, 128, 256, 512
  (the parts of 2g), 1024 (no part) and 111. Two steps are added at its end, so no step moved:
  `setOpen(63)` (LEND opens with BORROW) and `setOpen(47)` (LEND may be cleared).
- Every stage 2 vector answers `config { open built }` with `built` 63, and event 17
  (`openChanged(open, built, borrowSince)`) carries 63: 114 files reprint in that figure
  alone (108 in the final query only; 6 also in event 17's fields: `events-2-every-event`,
  `m-credit-deposits`, `m-move-refusals`, `m-open-terms`, `open-bits-closed-texts`,
  `rate-gate`), and `open-bits-each` in that figure beside its changes above. The one stage 2
  file that did not move is `open-bits-missing-part` (its `config.built` is 1023).
- The seventeen vectors that place a lend order no longer carry `config.built` 63, nor the
  `modelOnly` that went with it (`scenarios2::lend_build` is gone): a build that has 2e plays
  them as any other vector. The ten above and `bounds-lend-order`, `hold-take-out`,
  `lend-earn-pool-short`, `lend-earn-settle`, `lend-leave-free`, `notice-end-fixed`,
  `role-filled-lender`. Their steps, events and figures did not move. `config.built` stays
  for `open-bits-missing-part` alone (1023: the parts no build has yet).
- The line "LEND needs BORROW" of `set_open` has no planted fault of its own (nor has
  `not built`): the fault set has room for one more beside rule 17's seven, and this commit's
  one is the kind's. The typed test `the_parts_this_build_has` holds both answers: 63 as
  built, and `not built` for 16 and 17 with the bits put back to 47 by hand.

**3. `place-refusals` asks `bad kind` with kind 3.** Stage 1's vector sent kind 2 at steps 4
(side 2 and kind 2: `bad side`) and 5 (kind 2, amount 0: `bad kind`). Kind 2 is a real kind
on a build that has lend orders; there, with LEND closed, step 5 answers `zero amount`
(6L's own `lending not open` is asked after rule 6's checks). Both steps
now send kind 3, which no build has: the texts are as they were (`bad side`, `bad kind`), and
step 4 still shows `bad side` going before `bad kind`. `lending not open` (kind 2 while LEND
is closed) is held by `lend-place-refusals`, step 1. THE INPUT OF A STAGE 1 VECTOR CHANGED
(two steps' `kind`): the stage 1 service plays it as before (3 is `bad kind` there too).

**The streams.** tests/fuzz2.rs opens 35 or 47 (never LEND) and its `setOpen` draws are
35, 3, 39 and 1023, none of which changed its answer; an order of kind 2 (one draw in fifty)
is refused there as before, by another text where its other figures allowed. No pinned
stream figure moved. tests/common/world.rs no longer puts `built` to 63 by hand.


### 19 Dec: one rule for both entries: `enterPool` makes its clock step and K1 first, always (the coordinator's decision on the entries)

The coordinator's five answers to what rule 4c's report left open are at rule 4 in
actions-2.md (the line `COORDINATOR 2026-12-19, THE ENTRIES`, and the lines under it). Two of
them ask for building (2 and 4), one for words to a caller (5), two keep what stood (1 and 3).

**The rule before.** `enterPool` made its clock step, read whether its two amounts were in the
proportion of the pool's rows AS THE ACTION FOUND THEM, and made K1 only where they were not
(before the conversion's legs). The test is equality of two products (`base * RY` against
`quote * RX`, rows with the fee pot), so an entry with an `inProportion` answer, which is
rounded up, was almost never "in proportion" for it and covered already; an entry whose
amounts were exactly so covered nobody, whoever was outside.

**The rule now** (`Run::before2` and `Run::enter_first2`, src/stage2.rs; `Run::k1_enter2`,
src/debt.rs). An `enterPool` is, in order: (i) its clock step (C1; K1c when interest was due);
(ii) K1 by the turns, up to `coversPerAction` steps with the clock's, the sender's own position
covered like any other: the SAME function as `enterInProportion`'s (`enter_first2`), its
transfers and steps counted apart (`More::out`); (iii) rule 4's entry on the rows (i) and (ii)
leave. Whether the entry converts is read THEN. A conversion keeps its own rules, and there is
NO SECOND K1 in the action (one count, `coversPerAction`): K1b makes a cover its legs would
cause ahead of them if a step is left, K2 reads the weakest, and K1a ends the legs before
their first while somebody is still outside. `exitPool`, `inProportion` and every other action
are as they were. Stage 1 has nobody outside and no clock: nothing of it changes.

**(a) Amounts exact before a cover are a conversion after it.** A cover step sells the
position's collateral into the pool, so the rows move, and two amounts that were exactly in
proportion no longer are. What then happens is the conversion's own rules, and the arithmetic
gives two cases, each pinned in a vector:

- ONE OUTSIDE (`cover-before-enter-exact`; three longs, the block's `poke` covered two). The
  entry brings the pool's own two rows, 1,005,510,446 base and 99,454,147,781 quote (their
  ratio in lowest terms is the rows themselves here: the one pair surely exact). K1 covers bob:
  576,321 base sold into the pool for 56,970,260 quote, penalty 576, reward 288 to the sender.
  Nobody is outside then, so the conversion's legs RUN: there is too much quote now, and
  28,488,090 quote are sold for 288,273 base, fee 28,489; 999,999,363 shares for
  (1,005,798,719, 99,425,630,768), 434 quote returned; five transfers, the cover's two first.
  With no cover first the same amounts are given 1,000,000,000 shares and nothing is traded.
- THREE OUTSIDE, TWO STEPS AN ACTION (`cover-before-enter-exact-crowd`; five longs, the
  block's `poke` covered two). K1 covers erin (467,601 base for 46,247,060 quote) and frank
  (472,152 for 46,653,555). Somebody is still outside: bob, whom no step reached. So K1a ends
  the conversion's legs before their first, and THE ENTRY GOES IN WITH NO LEG: nothing sold,
  nothing bought, 999,064,676 shares for (1,005,304,033, 99,289,688,663) on the rows the
  covers left, and the 185,855,584 quote that are over never leave the sender (`returned`).
  An entry's result has no `stopped`, and it sends no event 18 (the coordinator's answer 3):
  `returned` is what says it. Seven transfers: the two covers' four, then the entry's three.

Two things the crowd vector also shows, neither new with this rule. A cover leaves its
position nothing to spare, and the next cover's sale moves the pool: after erin's and frank's
steps carol, dave and erin are a hair outside again beside bob (the typed test shows it with a
`cover` of two steps on the same state). And an entry of the pool's own size makes the pool
twice as deep, which puts everybody inside the line without a further cover: `cover` right
after the entry is `nothing to cover`, and the next exact entry converts nothing.

**(b) The planted fault and the checker.**

| planted | seen |
|---|---|
| `EnterPoolNoCovers` (family `cover-before`): the rule before | red: `cover-before-enter-exact` and `cover-before-enter-exact-crowd`, at the exact entry's step, named by the step check: `4: an entry's transfers do not begin with those of its clock step and covers (2 of them, in 1 cover steps)`; typed: `an_entry_with_exact_amounts_makes_its_covers_first` (no cover, 1,000,000,000 shares, nothing traded; and the entry with `atLeast` 1,000,000,000 is accepted where the rule says `too few shares`), `an_exact_entry_past_the_cover_bound_goes_in_with_no_leg` (no cover; all of the amounts go in) |
| `HoldSkipped` (K1a skipped; it stood) | typed, the crowd vector: the legs run while somebody is outside (46,451,098 quote sold for 470,104 base) |
| `CheckEntryRefusedQuiet` (no family; planted in the check) | typed: `an_entry_accepted_where_its_covers_are_refused_fails_the_check_loudly` (below) |

THE STEP CHECK (`check::entered_after_covers`, apart from the engine) holds every accepted
`enterPool` to "clock step, K1, then the entry", as `entered_in_proportion` holds rule 4c's:
it makes the first half (`Run::replay_entry` with no amounts) on the state before, by the
rules the action ran under less the one fault that bends this order, and the action's
transfers and its cover steps must BEGIN with that half's. What comes after (a cover made
ahead, the conversion, the minting) is held by the vectors' figures, as before.

**(c) What moved.** Nothing that was pinned. `ex-vec gen` wrote the two new files and changed
no file that existed (221 vectors). Every typed figure of tests/fuzz2.rs and tests/lend.rs
passed as it stood, none re-pinned, and no traced case lost its stream:
`seed_155_books_nothing` with `seed_155_is_red_under_any_price` and
`seed_155_step_1332_by_hand`; the raw cases of seeds 0 to 300 and seed 65
(`the_raw_cases_are_the_clock_steps_interest`); the 12-seed rows
(`the_streams_hold_no_default`); the coarse flavour's floors
(`the_coarse_markets_borrow_cover_and_repay`); the lenders' tally (`streams_of_lenders`).
WHY: the streams draw an entry "in proportion" as `(b, floor(b * Y / X))`, the reserves alone
and rounded down, which is not exact on the rows with the fee pot, so such an entry covered
already under the rule before. MEASURED (a run made once, not kept as a test): 24 streams
(flavour 5, seeds 11 to 22; flavour 6, seeds 11 to 16; flavours 0 and 3, seeds 11 to 13)
played under `EnterPoolNoCovers` with the step check on are the same as under the rule in
everything the stream records, and the check names no step: no entry in them is exact with
somebody outside. NO DEFAULT held in everything the suite plays (I16, K6 books nothing, rule
15, I17, I18, asserted after every step of every stream and vector): nothing booked, nothing
broken.

**(d) `exitPool`, `inProportion` and every other action are not changed.** `inProportion`'s
read after a `poke` that leaves nobody outside is still exact for a following `enterPool`
(`proportion-after-poke`: 0 sold, 0 bought, three transfers; the file did not move). Past the
cover bound it still is not, and the entry still behaves as `enterPool`, not as
`enterInProportion`'s crowd case (`proportion-after-poke-crowd`: the entry's K1 covers the
third long and it sells 56,511 quote for 572 base, fee 57; the file did not move, because the
read's answer, rounded up, was not "exactly in proportion" for the rule before either, so that
entry covered already; `enterInProportion` at the same state sells nothing and is bounded by
`atMost`, `enterPool` converts the difference and is bounded by `atLeast`).

**Point 4: the step check's line "accepted where its clock step and covers are refused".**
As it stood it was not a quiet way to "accepted": the branch already failed the check
(`return fail(...)`). What was missing was a state that reaches it, so nothing had ever seen it
fire. It is kept, LOUD, with its own words, and now shared by both entries' checks
(`check::first_half`): `4c: ...` or `4: accepted where its clock step and covers are refused
`overflow` (no play reaches this; a state made by hand does)`. Why no play reaches it: the
engine's own first half IS these rules, so an entry the engine accepted had a first half the
rules accept; the line fires only where a build skips or bends its clock step or covers on a
state where the rules refuse them. THE STATE BY HAND: the crowd state with bob outside, and the
sender's spot row of base put at 100 under the most a row holds: the reward of bob's cover
(288, to the sender) does not fit it, so by the rules the entry's covers are `overflow` and the
entry with them. A build that makes no covers (`EnterNoCovers` for `enterInProportion` on
`proportion-enter-crowd`; `EnterPoolNoCovers` for the exact `enterPool` on
`cover-before-enter-exact`) accepts the entry there, and the check says the line for each.
PLANTED IN THE CHECK (`CheckEntryRefusedQuiet`): the branch passes quietly, and the same two
states pass the whole step check: seen red in
`an_entry_accepted_where_its_covers_are_refused_fails_the_check_loudly` (tests/hand2.rs). The
new check of rule 4 goes through the same function, so it has no quiet way either.

**Not decided by the words; built as said.** (1) WHERE `enterPool`'S OWN REFUSALS STAND.
`enterInProportion` refuses `no market`, `not this market's token` and `zero amount` BEFORE
its clock step (the coordinator's point 4 for rule 4c). `enterPool` made its clock step before
`zero amount` and `insufficient funds` already, and K1 now stands with the clock step, before
them too; `no market` comes first. Shapes: (a) as built, the stage 2 part first, as every
other stage 2 action; (b) `zero amount` and `insufficient funds` first, as rule 4c. A refused
action changes nothing, so the two differ only where the clock step or a cover refuses, which
in play they never do. Built: (a); nothing was moved. (2) AN ENTRY THAT K1a LEAVES WITHOUT ITS
CONVERSION IS ACCEPTED with what its amounts pay for, and the rest returned; it is not refused
and sends no event 18. That is K1a's rule for an entry as it stood (and the coordinator's
answer 3); the new rule only makes it reachable with amounts that were exact. A caller who
wants all of it in gives `atLeast`. (3) THE COVER BEFORE AN ENTRY THAT WOULD HAVE MADE IT
UNNEEDED. In `cover-before-enter-exact` the entry makes the pool twice as deep, and with the
rule before bob was inside his line after it without any cover; now he is covered first (576
base of penalty). "Everything is covered first" decides it; it is the same for
`enterInProportion` and for every entry whose amounts were not exact.


### 19 Dec: three from the service: what `cancelAll` reads, K2a by lendable shares, `pool is lent out` reached by play

The stage 2 service's builder met three things that are the model's to settle; the coordinator's
words are in actions-2.md at 7L (`COORDINATOR 2026-12-19, THREE FROM THE SERVICE`), with the dated
lines of what was built at 7L, K2a, 18b, the texts and section 6. One commit.

**1. `cancelAll` examines the sender's first 64 orders of the market, and its answer says whether more remain.**

Before: it collected ALL the sender's orders of the market (a number only the sender's own history
limits), passed over lend orders that are not free without counting them, and let any order of
kind LEND anywhere among them decide the clock step. Now (`Run::cancel_all`,
`math::CANCEL_ALL_EXAMINED` = `2 * CANCEL_ALL_MAX` = 64): the first 64 by id, read from the index
(owner, market, order id), and one entry more to answer `more`; each is judged in that order as
before; it stops when 32 are cancelled. The clock step and K1 are made when an order of kind LEND
is AMONG THE 64 (`lenders_clock2` takes the ids examined; no kept figure, no new row).

THE ANSWER'S SHAPE CHANGED, and the action is stage 1's: `Answer::Number(count)` became
`Answer::CancelAll(CancelAllResult { cancelled: u32, more: bool })`, printed `{ "cancelled": n,
"more": bool }`. `more`: an order of the sender's in the market lies beyond the last one this
action judged (beyond the 64, or beyond the order at which the 32 were reached); orders judged and
left are not `more`. Weighed and not taken: the count with a convention (under stage 2 a count
below 32 no longer means "no more", and no value of a count says "none of these, but more
behind"); an event (also a declared shape, read by pages, where the caller of the action is who
must know); a third field for the orders left (the caller sees them by event 18 and by its own
orders). `nothing done` is said only when nothing was cancelled, nothing stayed with event 18 and
`more` is false: a call that cancels nothing while orders lie beyond the 64 is accepted with `{ 0,
true }`, because a refusal carries no answer (not decided by the words; the other shape is the
refusal).

Why 64 and not another number: twice the cancel limit, as proposed; nothing found against it. An
order of kind LEND is at least `min_lend_ppm` of the reserve when placed, so a front of 64 that
cannot leave is many small lend orders by the lender's own choice, and the orders behind it stay
reachable by `cancel(order)`. Per examined LEND order the cost is L2's one index read and one
walk; the covers a leaving causes are within the action's `covers_per_action` however many are
examined; event 18 is at most one per examined order (64 where it had no bound).

The vector `lend-leave-bound` (148 steps): dave has 64 lend bids at 99 of 1,100,000 base (orders 2
to 65) and an ordinary bid at 80 (order 66); bob's position, at its line to the atom, needs each
of the 64. Step 141, dave's `cancelAll`: `{ 0, true }`, nothing sent; 142, `cancel(66)`:
cancelled; 143, `cancelAll`: `nothing done`. Erin has 64 ordinary bids (67 to 130) and a lend ask
(131); an hour passes. Step 145: `{ 32, true }` and NO clock step (no `clockChanged`); 146: `{ 32,
true }` with the clock step; 147: `{ 1, false }`. THE STEP CHECK (`check::cancelled_all`, after
every accepted `cancelAll` of every vector and stream): the orders gone are as many as the answer
says, at most 32, all among the sender's first 64 before the action, and `more` is as the orders
before say. Planted `CancelAllReadsOn` (all the sender's orders, as before): at step 141 it takes
order 66 and the check says `7b: cancelAll took order 66, number 65 of the sender's in the market:
it examines the first 64 and reads no further`; at 145 it makes the clock step. Typed:
`cancel_all_reads_no_further_than_its_bound` (tests/hand2.rs).

Pins that moved: the answer of `cancelAll`, 18 answers in 8 files (stage 1: `cancel-all` 32 ->
`{32, true}`, 2 -> `{2, false}`; `adv-time-crowd` 8 answers; `paid-long-mixed` 3;
`timeless-a-second-apart` and `timeless-ten-years-apart` 1 each; stage 2: `lend-leave-free`,
`timeless-2-a-second-apart`, `timeless-2-five-years-apart` 1 each), and the notes of `cancel-all`
and `lend-leave-free`. No transfer, event, row or other answer of any vector moved. One typed
figure of the crate's tests followed: tests/adversarial.rs,
`a_crowd_of_old_orders_costs_others_nothing`, read the eight answers of `adv-time-crowd` as 2 and
reads `{2, false}` (the suite was red there on the first run of this change, and on nothing else).

**2. K2a: the words are the rule (`SL > 0`); the model follows.**

The contract: "the action's own legs take from no level of that side whose open generation has `SL
> 0`". The model (`k2_ends2`) asked whether the generation has a lend ROW, which it keeps while an
order of kind LEND rests in it, lendable or not. K2a is for one thing: a repayment's sale must not
take away lendable shares that a position outside its line may be counted on. Only `SL` counts in
a `B`; a generation whose row has `SL = 0` (rule 16b took every LEND-kind order in it out of the
count; they rest on as ordinary orders) is in nobody's `B`. Ending the sale there protects nobody
and leaves a debt standing that the sale would have repaid. So the words stand and `k2_ends2`
reads `SL > 0`, for K2a and for K2's first sentence (a generation with `SL = 0` has no counted
size; with somebody outside, K2's own test would otherwise have ended the leg on "not inside with
`B` lowered by 0").

The difference is reached by play: `payback-lend-level-ended` (28 steps; one cover step an action,
100% a year, clock steps of thirty days). Three longs at their lines count alice's lend bid at 99
(order 2, 1,980,000,000 quote); she gives notice; a day and a second later six presses of
`endNotice` make six covers and the sixth takes the order out of the count (`SL` 0, the order and
its row stay). Thirty days later all three are outside. Step 26, bob's `payBack`: the one cover
step (864,539 base for 86,367,460 quote), somebody still outside, and the sale: 4,105,162 base to
the pool and 245,620 to the level for 24,316,380 quote; 432,394,171 repaid, `stopped` 0. Planted
`K2aByRow` (the reading before): `stopped` 2, 408,077,866 repaid, the level untouched, bob still
owes. Typed: `a_sale_takes_a_level_no_longer_lendable`. No vector that existed moved.

For the notes, the coordinator's sentence on K1a's hold, read against `held2`: it holds. A
lendable order in an open generation is kept by L2 (`notice needed`: the weakest is not inside
with or without it) and, once its notice has ended, by rule C's test of the covers its leaving
causes; `held2` reads the kind and the open generation and not `sl`, so K1a's own test decides
alone only for a LEND-kind order that is no longer lendable. Not decided by the words: by the
reason K2a now follows, that hold protects nobody either; K1a's words say "an order of kind LEND
resting in an open generation" and the model keeps to them.

**3. `pool is lent out`: BOTH places are reached by play. A finding; the refusal stays.**

Run 5's note said no vector reaches 7L's refusal under the rules and listed the text as
unreachable; that was wrong. A lender's interest is paid in tokens out of the POOL row, and the
interest the borrowers were charged is not in the row until they repay. By I1' the row holds `R +
F + OWED + EXITDUE - SD`, so it holds everything it owes its lenders and leavers exactly while `SD
<= R + F`. A borrow and a slice keep `SD` within the debt limit of `R`; interest does not: C4's
bound asks that the weakest can be covered in full, and W's levels count in that test (the note
had taken it to ask the reference reserve alone to exceed the debt). Where lend orders several
times the pool stand behind the debt, C4's split gives their level most of the interest, which is
`OWED`, and `SD` passes `R + F`.

`lend-earn-pool-lent-out` (22 steps; the market of `lend-earn-pool-short`, dave's lending a
hundred times larger: two lend bids at 99 of 150,000,000 base). Alice's exit leaves a pool of
2,487,289,201 quote with `SD` at the debt limit; three clock steps of thirty days at 500% a year
carry `SD` to 3,493,328,679 beside `R + F` = 3,049,741,866; `OWED` is 1,687,351,929 and the row is
443,586,813 short of it. Nobody is outside a line. The row pays whoever asks first: step 14, the
`claim` for order 2, is paid 843,675,964; steps 15 to 17, `cancel` of order 1 (free), `cancelAll`
and the `claim` for order 1, are `pool is lent out`; after bob repaid 400,000,000 the claim is
still refused, after 50,000,000 more it is paid. `exit-claim-pool-lent-out` (20 steps): the same,
but alice leaves her 97,513,951,263 quote in the row as `EXITDUE`; dave's two claims are paid
843,675,757 each out of it, and her `claimExit` is `pool is lent out` (443,586,398 short) until
bob has repaid 450,000,000. Nothing is lost in either and I16 holds after every step; what is owed
waits for repayments. Planted: `InterestPoolUnchecked` (now in the family `lend-earn`) and
`ExitPoolUnchecked` (family `exit-claim`): the action is not refused and its transfer fails in
Tokens (`insufficient funds`). Typed: `the_pool_row_short_of_interest`, rewritten on the vector
(it reached the state by planting three rules off), and `the_pool_row_short_of_a_leaver`.
`UNREACHABLE2` is empty and `REFUSALS2` has the text for `claim`, `cancel`, `cancelAll` and
`claimExit`.

Not decided (the rule stands as it was; none of the other shapes is built or measured): whether
the state should be closed at its source (it takes two tests: no interest charged past `SD + j <=
R + F`, and a trade's pool leg ending before it takes `R` of the token it pays out under `SD -
F`), and whether a lender's interest may be paid out of what slices put aside for a leaver (7L's
test could read the row less `EXITDUE`). A lender who is free to leave cannot `cancel` while the
row is short of his order's interest (A2b's point (5) of 18 Dec, now seen by play).

Gates at this commit: `ex-vec check` 225 vectors, 0 failed; `ex-vec coverage` 0 not covered;
`ex-vec faults` the whole table, 0 still passing; the whole suite through the logger; the three
long runs for the Linux machine are the same three commands.

### 19 Dec: the POOL row emptied on purpose: a cover that cannot send its excess stops the market (PLAYED; a fault of the rules as built, not mended here)

The coordinator's (iii), after the finding that `pool is lent out` is reached by play: "PLAY THE
THIRD THING on a state reached by ACTIONS ... does the cover fail, does every K1 action fail,
can a loss or a shortfall follow." Nothing in `src` changed. The play is typed in
`tests/hand2.rs`: `an_emptied_pool_row_stops_the_market`, with its scenario
`pool_row_scenario`; the contract's line is at K4 (actions-2.md, 19 Dec), the coordinator's rule
that mends it at 7L ("NO ACTION FAILS FOR A PAYMENT THAT IS NOT ITS PURPOSE"), NOT BUILT YET.
There is no vector: a step refused in the ledger's words has no text of the contract's. The
piece that builds the rule turns the typed test and makes the scenario its vector.

**What it is.** K4: "if it exceeds `D` the excess goes POOL -> MARGIN". What a cover step
raised repays without leaving the POOL row, so only the excess moves: under what one atom of
the collateral fetches, 0 to about 100 quote atoms here. Nothing tests that the row holds it.

**The state, by actions only.** The market of `lend-earn-pool-lent-out` (its first eight
steps), then:

| who | action | what |
|---|---|---|
| carol | `openMargin` twice, `toMargin` 2,000,000 base | her margin rows |
| carol | `take` in margin mode, buy 100,000 base | borrows 10,011,003 quote (a borrow is at least `min_debt_ppm` of the reserve, about 10,000,000 here) |
| carol | `toMargin` 9,911,004 quote; `toSpot` 2,083,000 base | she owes 100,002 on 17,000 base |
| alice | `exitPool` 999,000,000 shares; ten minutes; `claimExit` | the queue pays her to the debt limit |
| anybody | `poke` three times, thirty days apart (500% a year) | `SD` is past `R + F`; carol owes 280,925 and is inside her line; nobody is outside |
| dave | `claim` for order 2 | paid 843,746,303; the row holds 400,123,230 |
| dave | `enterInProportion` of 443,623,112 quote | pays in 443,623,085 (and 3,617,395 base); the row holds 843,746,315 |
| dave | `claim` for order 1 | paid 843,746,303: **the row holds 12 atoms** |

One account, the lender, made the last two. (An entry's quote lands on a grid of about 123
atoms here, so one entry leaves the row within that of the claim; 12 is what this one leaves.)

**What happens.**
- 1,084,428 s later interest alone has taken carol outside her line (a second sooner a poke
  covers nobody). Her least cover is her whole debt: it is under twice the market's least debt
  (`ceil(R * min_debt_ppm / PPM)` = 284,931), so `fit` makes every amount the whole. Every
  cover of her therefore has an excess.
- A poke is accepted only in a second at which the excess is 12 atoms or less. The debt grows
  an atom every 22 s and the excess falls with it from about 100 to 0, then jumps back: of
  every tenth second of the 20,000 s that follow, the poke is accepted in 242 and refused in
  1,758. At +1,084,472 the sale of 3,298 base raises the debt to the atom (accepted, no excess);
  at +1,084,473 it is refused; at +1,104,484 the excess is 8 and the row is left with 4.
- The refusal's words are the ledger's: `insufficient funds`. No rule of `ex` owns them here;
  to the sender they say his own funds are short.
- FROM THIRTY DAYS ON (the market's `accrue_max`) every clock step charges the same thirty
  days, so the debt and the excess are the same at every later time, and the poke is refused
  at 0 s, 1 s, a day, a year and five years after. So is EVERY action of the market that makes
  its clock step (each played at the thirty days): `poke`; `take` in both modes and both
  sides; `placeLimit` (an order that rests, one that crosses, a lend order); `enterPool`;
  `enterInProportion`; `payBack` (bob's and carol's); `cover`; dave's `cancel`, `cancelAll`,
  `claim`, `giveNotice`; `claimExit`, `cancelExit`, `exitPool`; `toMargin` of either token
  (carol's own added collateral, carol's own repayment of all she owes, bob's repayment that
  would have put tokens into the row); `toSpot`, `withdrawMargin`, `credit`; the owner's
  `setParams` of the market.
- NOT STOPPED: `openMargin`, the read `inProportion`, `endNotice` (its `no notice` comes
  first), the owner's `setOpen` and his `setParams` of the defaults.
- On the state BEFORE dave's entry and second claim the same poke at the thirty days is
  accepted: it covers carol whole by a sale of 3,970 base and sends the excess of 43.

**What ends it.** Nothing `ex` offers. From outside: a Tokens deposit of quote into CAROL's
margin row (100 atoms do: the next poke counts them as her repayment, covers what she still
owes by a sale of 3,969 base and sends the excess of 51; the row is left with 61). A deposit
into bob's margin row does not (K1 looks at the weakest, carol, first, and fails there).
Nobody may deposit into the POOL row (`NoDeposits`). The account that emptied the row has no
action against such a deposit: his own actions in the market are refused like everybody's, and
Tokens accepts anybody's deposit into a margin row. Before the thirty days, time alone ends it
about one second in eight (a poke that lands on a small excess covers carol whole); after
them, never.

**Can a loss or a shortfall follow.** Not in the model. While it lasts no action of the
market is accepted, so nothing moves: no trade moves the pool's price, no interest is charged.
Ended at once or after five years, the first accepted action charges thirty days (the same
`SD`, 4,928,952,585, in both), covers carol whole, books nothing (K6), sends no event 19, and
"no default" (I16) and the step check hold after it. What it costs is the time: for as long as
it lasts nobody is covered, repaid or paid, nobody trades, enters or leaves, and a position
that is outside its line stays there (carol's here; anybody's behind hers too, since K1 fails
at the first). A price that moves OUTSIDE the market meanwhile is not in the model; that is
where a shortfall would come from, and it is the reason the coordinator gives for the rule.

**What the state needs.** (1) A row that claims can empty: by I1' the row holds
`(R - SD) + F + OWED + EXITDUE`, and claims take at most what is owed, so it reaches 0 only
where `SD >= R + F`: the lent-out state of the 19 Dec finding (interest took `SD` there; so far
only that hand-made market reaches it; the streams' count of it is the coordinator's (3c), not
done here). (2) A position whose least cover is its whole debt (a small one, or any position
at its last step). (3) A cover filled at the pool: a level's payment enters the row before the
excess leaves it. A taker's price move does not make it: in that state the pool pays the token
to no taker (9b), so no trade moves the pool's price that way; interest does it.

**`payBack`'s excess cannot fail.** It is the same transfer (rule 15), but its sale is bounded
by 9b: its pool leg pays at most `R - SD`, which the row holds beside the rest. Played with
the row at 12: carol's `payBack` of all she owes is filled at dave's level (the pool may pay
out no quote there), whose 280,962 enter the row first; the excess of 37 is paid.

#### The POOL row's payments

Every transfer OUT of a market's POOL row in the model (`grep "Address::pool"` in `src`), for
the rule "no action fails because the POOL row cannot make a payment that is not the action's
purpose":

| payment | action | its purpose? | what stands before it today | can it fail in the ledger |
|---|---|---|---|---|
| a trade's pool leg (`"fill"`) | `take` in both modes, the crossing legs of `placeLimit` | yes | 9b's second bound: after the leg `R[t] >= SD[t]`, so it pays at most `R - SD`, which the row holds beside `F + OWED + EXITDUE` (I1') | no (played, 19 Dec: in the lent-out state the pool leg trades nothing) |
| what an entry's conversion bought and does not need (`"enter"`, POOL -> SPOT) | `enterPool`, `enterInProportion` | part of it | the conversion's pool leg is bounded by 9b; a level's payment enters the row first | no (played, not asserted: a base-only entry with the row at 12 brings 54,747,990 quote in from dave's level and 61 go back) |
| a borrow (`"borrow"`, POOL -> MARGIN) | `take` in margin mode (9m step 3) | yes | M4's debt limit: `debt_limit_ppm` of `R`, at most 900,000 by rule 21, so the borrow is under `R - SD`; `over the debt limit` in the lent-out state | no |
| a cover step's EXCESS (`"cover"`, POOL -> MARGIN) | every action that makes K1, K1c (a clock step that charged), `cover` | NO | NOTHING: no test, and K4's sale is not bounded by 9b | YES: this section |
| `payBack`'s excess (`"repay"`, POOL -> MARGIN) | `payBack` | no | no test of its own; its sale is bounded by 9b | no (played with the row at 12) |
| a lend order's interest (`"interest"`, POOL -> SPOT) | `claim`, `cancel`, `cancelAll` of an order of kind LEND | `claim` with nothing else to do: yes; `cancel`, `cancelAll`, a `claim` that pays proceeds or removes the order: NO | 7L's test of the row against the interest: `pool is lent out`, the whole action | no; it REFUSES, which the coordinator's rule ends for the "no" cases |
| a leaver's payment (`"exit"`, POOL -> SPOT) | `claimExit` | yes | 18b's test of the row against each token's payment: `pool is lent out` | no; refused |
| stage 1's exit (`"exit"`, POOL -> SPOT) | `exitPool` while the bit QUEUE is closed (rule 5) | yes | nothing; but rule 20: BORROW needs QUEUE and QUEUE is never cleared once set, so rule 5 never runs in a market that has debt, lenders or a queue: its row is `R + F` whole | no |

CORRECTED 19 Dec (the due figure's piece, the section after this one): THE ROW OF THE BORROW IS WRONG. The borrow's
transfer is made before M4 is read, and M4 (d) counts what the take's own pool legs paid in:
a borrow CAN fail in the ledger, and did (`insufficient funds`) wherever the row held less than
it. Since that piece the take asks the row first and is `pool is lent out` (9m, step 3). The
row of the cover step's excess is ended by the due figure; the rows of a lend order's interest
read as that section says (`cancel` and `cancelAll` never refused; `claim` only with nothing
else to do).

Not payments of the rules: three planted faults send from the row (`SlicePaysLeavers`,
`RewardFromPool`, `AheadFromPot`). K5's reward is paid from the MARGIN row. The leaver's-wait
trial sends nothing from the row itself (its leaving is paid by 18b's claim). Everything else
that names the row pays INTO it (M2's repayments, a level's payment in a cover or a
`payBack`, the collateral sold to the pool, the entries, stage 1's dust).

For the builder of the rule (read in `src/debt.rs`, shown by the play): `least_cover` tries a
cover step on a copy and counts a step that FAILS as "not inside"; today a step whose excess
cannot be sent fails in every trial, the search ends at the whole debt, and the step that is
made fails too. Once the excess is owed instead, the trial and the step agree again. Today the
excess is also added to `held[t]` (it is in the margin row); an excess that is owed is in no
margin row and must not be counted there.

NOT DECIDED BY THE WORDS, for the piece that builds the rule (smallest reading named):
1. An excess the row DOES hold: paid as today (two paths, "what the row cannot pay now stays
   owed"; the reading to build), or always owed (one path and one transfer fewer a cover step,
   but every whole-debt cover then leaves atoms to claim).
2. A covered account is left a `due` of atoms (0 to about 100 here) that costs more to claim
   than it is worth, and its position row stays for it. Shapes: (a) as the rule says, the row
   stays until `claimDue`; (b) anybody may send `claimDue` for an account (it pays that
   account's SPOT row), so a row can be cleared by whoever minds it; (c) an unpaid excess under
   a least goes to the fee pot (against "what the row cannot pay stays owed"). Nothing built.

### 19 Dec: the due figure (rule 24, I19): what the POOL row cannot pay stays owed; an emptied row no longer stops the market

The coordinator's decision, built: "NO ACTION FAILS BECAUSE THE POOL ROW CANNOT MAKE A PAYMENT
THAT IS NOT THE ACTION'S PURPOSE. What the row cannot pay now stays owed to the account on its
position row and is claimed later." It ends the stop of the section "the POOL row emptied on
purpose" above. The contract's lines are at section 2 (the rows, I1', I19), 7L, K4, 9m, rule 15,
rule 24 and events 7 and 10 (actions-2.md, 19 Dec).

**The shape.** The POSITION row gains `due[2]: u64` (base, quote); the market's row of a token
gains `DUE[t]: u64`. I1' counts it: `balance(POOL(M), t) = R + F - SD + OWED + EXITDUE - LOST +
DUE`. I19, after every action: `DUE[t]` = the sum of the positions' `due[t]` (an equality; no
floor). No index and no table: two u64 more on a position row, one more on each of the market's
two token rows; a position row that holds a figure stays although it holds and owes nothing
else. A figure is neither collateral nor set against debt: no line, no margin test and no
repayment reads it.

**Where a figure rises** (never by a transfer):
1. A LEND ORDER LEAVES and the row cannot pay its interest `i` whole (`cancel`, `cancelAll`, a
   `claim` that removes the order): `OWED -= i`, `DUE += i`, the owner's `due[t] += i`; the
   order's `itaken` counts it. A row that holds `i` pays it as before. `cancel` and `cancelAll`
   of a lend order are never `pool is lent out`.
2. `claim` makes stage 1's part whatever the row holds (proceeds to pay, an order of a closed
   generation to remove). Where the order is removed its interest goes as in 1; where the order
   stays its interest stays on the order. `pool is lent out` only for a `claim` that would do
   nothing else (interest due, the row short, nothing of stage 1's to do).
3. A COVER STEP'S EXCESS (K4, a cover of the whole debt that raised more than is owed) that the
   row does not hold after the step's own level payments came in: `DUE += excess`, the covered
   account's `due[t] += excess`, `held[t]` is not raised. An excess the row holds is paid as
   before (the coordinator's reading 1). Never in part.

**Where it falls:** `claimDue(market)` alone (rule 24). `no market`; the clock step (C1, with
its covers, as `claimExit`); then per token, the figures as the clock step left them: the row
pays `due[t]` POOL -> SPOT whole (data word `due`) or that token waits. Both 0: `nothing to
claim`. Something due and neither paid: `pool is lent out`. At most 2 transfers beside the
clock's. Nobody else sends it for the account, nothing of it goes to a fee pot, and it has no
bit in `open` (readings 2 and 3).

**`payBack`'s excess is as it was** (reading 4): its sale is bounded by 9b, its pool leg pays at
most `R - SD`, which the row holds beside the rest; no branch was added that no play reaches.

**The least-cover search** (`least_cover`, `cover_amount`) no longer counts a trial that FAILS
as "not inside": a trial's refusal is the action's (`R<u64>`). No trial fails for the excess
any more; nothing else was seen to fail in one (no plant can show the difference today).

**Events and answers.** Event 7 `debtChanged` gains `due: u64` (last field); event 10
`positionChanged` gains `dueBase: u64`, `dueQuote: u64` (last two). The answers `DebtPool` and
`Position` gain `due` (`position(market) { ... due { base quote } }`). The page's fold
(`tests/common/picture2.rs`, live-2.md) carries them from the events alone.

**The step check** (`check2::due_moves`, apart from the engine): a figure falls only in its
owner's `claimDue`, to nothing, by a payment `due` of exactly that; no other payment `due`; a
figure rises only by the excess of the action's cover steps of that account that was not paid
(each step's excess paid whole or owed whole) and, for the sender of a `cancel`, `cancelAll` or
`claim` whose lend order left the book, by that order's interest. `check_state` holds I1' with
`DUE` and I19.

**The vectors** (family `due`, four, stage 2; the lent-out market of
`lend-earn-pool-lent-out`: `OWED` 1,687,351,929 quote, the row 443,586,813 short):

| vector | the steps that matter |
|---|---|
| `due-lender-leaves` | 14 dave `claim` 2: paid 843,675,964. 15 `cancel` 1: ACCEPTED, 14,850,000,000 back, the interest 843,675,964 owed (`DUE[quote]` and his `due`). 16 `claimDue`: `pool is lent out`. 17 bob repays 400,000,000. 18 `claimDue`: `pool is lent out`. 19 bob repays 50,000,000. 20 `claimDue`: paid 843,675,964 (`due`). 21 `nothing to claim`. 22 `claimDue(9)`: `no market`. |
| `due-lender-leaves-all` | 15 dave `cancelAll`: `{ cancelled 1, more false }`, order 1 leaves, 14,850,000,000 back, 843,675,964 owed; order 2 is not free once order 1 is out and stays. 16 `claimDue`: `pool is lent out`. |
| `due-claim-filled` | order 1: 90,000,000 base at 99.5; order 2: 210,000,000 at 99, beyond the earning edge: all the interest, 1,687,351,928, is order 1's. 14 carol sells 1,000,000 base (99,500,000 quote). 15 dave `claim` 1: ACCEPTED, 999,999 base, the order and its interest stay. 16 carol sells 89,000,000 (8,855,500,000 quote). 17 `claim` 1: 89,000,000 and the atom of dust, the order removed, 1,687,351,928 owed. 18 `claimDue`: `pool is lent out`. 19 bob repays 600,000,000. 20 `claimDue`: paid 1,687,351,928. |
| `due-cover-excess` | the emptied row (12 atoms of quote; the play of the section above). 23 alice `poke`: K1 covers carol: 3,293 base sold for 329,327 quote (3,299 leave her row with fee and penalty; reward 1), 329,228 repay her whole debt, THE EXCESS 99 IS OWED (`DUE[quote]` 99, her `due` 99, `held` 13,700 base and 0 quote). 24 bob's margin `take`: `pool is lent out` (9m, below). 25 carol `toSpot` 13,700 base: all her collateral, her row stays for the figure. 26 `claimDue`: `pool is lent out`. 27 bob repays 1,000. 28 `claimDue`: paid 99. 29 `nothing to claim`. |

`lend-earn-pool-lent-out` lost its steps 15 and 16 (`cancel` and `cancelAll` refused `pool is
lent out`: they are accepted now and are the two vectors above); its refused `claim` is step 15,
the repayments 16 and 18, the claims 17 and 19. The other 100 stage 2 files that were reprinted
differ only by the new fields of events 7 and 10 and of the two answers (compared file by file:
no step, refusal, result or transfer of theirs changed).

**The typed test turned over** (`tests/hand2.rs`, `an_emptied_pool_row_does_not_stop_the_market`;
it was `..._stops_the_market`). The same state by actions. A second before carol is outside a
poke covers nobody (+1,084,427) and a second later one step; of the 2,000 seconds sampled 242
pay the excess out of a row that holds it and 1,758 leave it owed, and with the test of the row
taken out (`ExcessUntested`) exactly those 1,758 are refused, `fault: row`. At +1,084,472 the
sale of 3,298 base raises the debt to the atom (no excess); at +1,084,473 the sale of 3,299
leaves 99 owed, `held[quote]` 0, `DUE` 99, and the invariants and "no default" hold; at
+1,104,484 the excess of 8 is paid and the row is left with 4. From the thirty days on (0 s,
1 s, a day, a year, five years after) the poke is accepted alike: 3,970 base sold, 51 owed.
EVERY ACTION THE SECTION ABOVE LISTED AS REFUSED IS PLAYED AGAIN at the thirty days, 27 of them
and the owner's `setParams`: 22 are accepted; five are refused in their own rule's words:

| action | answer | why |
|---|---|---|
| bob's `take` in margin mode (buy 1,000 base) | `pool is lent out` | 9m: its borrow of 100,096 quote is its means and the row holds 12 |
| carol's `payBack` | `nothing owed` | its clock step's cover repaid her whole debt (refused, so the cover does not stand either) |
| dave's `claim` 1 | `pool is lent out` | the order stays on the book: the claim would do nothing else |
| dave's `giveNotice` 1 | `not needed` | rule 16 |
| alice's `claimExit` | `nothing to claim` | 18b |

Under `ExcessUntested` every one of the 27 and the `setParams` is `fault: row`: the stop
returns. Then carol's `claimDue` is `pool is lent out`, bob's deposit of 1,000 quote repays into
the row and she is paid 51. On the state before dave's entry and second claim the same poke
pays the excess of 43 out of a row that holds it. The deposit of 100 atoms into carol's margin
row and her `payBack` of the section above are played as before (61 left in the row; 37 paid).

**A finding on the way: a margin take's borrow was sent without asking the row** (rule 9m,
step 3). The table of the row's payments above said of the borrow "M4's debt limit ... so the
borrow is under `R - SD`": NOT SO. The borrow's transfer is made before M4 is read, and M4 (d)
is read after the legs, where the reserve counts what the take's own pool legs paid in. Where
the row holds less than the borrow the take was refused in the ledger's words (`insufficient
funds`). At the default limit only the words differed (M4 refuses a few lines later); a take
that M4 would ACCEPT is refused by the row only when its pool legs pay in `q > R * (1 - lim) /
lim`: more than the whole reserve at `debtLimitPpm` 500,000 (the band forbids it), more than a
ninth at 900,000, which a band of about 10.5% allows (valid by rule 21 with a maintenance
margin over about 216%). THE COORDINATOR'S DECISION (at 9m): shape (a), built: the take asks
the row before the borrow's transfer and is `pool is lent out`. (b) `over the debt limit` is
out (false in the wide-band case). (c), netting the borrow against the take's own pool legs, is
NOT ordered: a known narrowing, written at 9m with these figures. Reached by a vector
(`due-cover-excess`, step 24), by the typed test, and by a stream (below).

**Planted, each seen red** (`ex-vec faults`, family `due`; the typed test for the two that no
vector can see):

| plant | what it does | `ex-vec faults` |
|---|---|---|
| `DueCancelRefused` | a lend order's `cancel` or `cancelAll` is refused `pool is lent out` while the POOL row is short of the order's interest (the rule before the due figure) | 2 vectors red, 2 of family `due`; the first: `due-lender-leaves-all` |
| `ClaimRefusedWhole` | a `claim` that has proceeds to pay or an order to remove is refused whole, `pool is lent out`, while the POOL row is short of the order's interest (the rule before) | 1 vectors red, 1 of family `due`; the first: `due-claim-filled` |
| `DueInterestDropped` | a leaving lend order's interest that the POOL row cannot pay leaves `OWED` and is written nowhere | 3 vectors red, 3 of family `due`; the first: `due-claim-filled` |
| `DueOwedKept` | a leaving lend order's unpaid interest goes to the account's due figure and `OWED` still counts it | 3 vectors red, 3 of family `due`; the first: `due-claim-filled` |
| `DuePaidInPart` | `claimDue` pays what the POOL row holds of a figure, not the whole of it or none | 4 vectors red, 4 of family `due`; the first: `due-claim-filled` |
| `DueClaimUnasked` | `claimDue` does not ask whether the POOL row holds the figure (the transfer fails in the ledger) | 4 vectors red, 4 of family `due`; the first: `due-claim-filled` |
| `DueRowRemoved` | a position row that holds nothing but a due figure is removed | 1 vectors red, 1 of family `due`; the first: `due-cover-excess` |
| `ExcessUntested` | a cover step sends its excess out of the POOL row without asking whether the row holds it (the rule before: one emptied row stops the market) | 1 vectors red, 1 of family `due`; the first: `due-cover-excess` |
| `ExcessDropped` | a cover step's excess that the POOL row cannot pay is written nowhere | 1 vectors red, 1 of family `due`; the first: `due-cover-excess` |
| `ExcessOwedHeld` | a cover step's excess that is left owed is counted in the position's holding too | 1 vectors red, 1 of family `due`; the first: `due-cover-excess` |
| `BorrowRowUnasked` | a margin take's borrow is sent without asking whether the POOL row holds it: where it does not the take is refused in the ledger's words (the alarm `fault: row`), not `pool is lent out` | 1 vectors red, 1 of family `due`; the first: `due-cover-excess` |
| `RowAlarmOff` | the alarm `fault: row` taken out: the ledger's words come back | no vector (no honest step reaches the alarm): `tests/fuzz2.rs` `the_streams_alarm_at_a_row_that_cannot_pay`: the stream that is red under `BorrowRowUnasked` runs green under both |

Typed beside the table (`tests/hand2.rs`, the test above): `ExcessUntested` (`fault: row` in the 1,758 sampled seconds whose excess the row does not hold, at +1,084,473, and for each of the 27 actions and the `setParams`) and `BorrowRowUnasked` (bob's take: `fault: row`).

**Not decided by the words, built as said.** (1) `claimDue` reads the figures after its clock
step (a cover of the sender in that step can add to what is claimed). (2) A `claim` that pays
proceeds while the order stays leaves the interest on the order: the lender is paid it by a
later `claim`, or owed it when the order goes. (3) "One token paid while the other waits" is
built and no play reaches it (a market short in both tokens with one account owed both). (4)
`itaken` counts interest that went to the due figure (it left the order; the figure says where
it is). (5) The new fields stand LAST in events 7 and 10 and in the answers. (6) A trial of the
least-cover search that fails now refuses the action; before, it counted as "not inside". No
state is known in which a trial fails.

### 19 Dec: the audit of what can make a cover step fail (the clock step and K1); the streams' alarm

The coordinator, after the emptied row: "because K1 is what 'everything is covered first'
stands on and this showed one failing transfer stops a market: AN AUDIT OF WHAT CAN MAKE A
COVER STEP FAIL ... every transfer and every refusal inside the clock step and K1 (K1, K1b, K2,
K1a, K4, K6), and for each: why, after the due figure, neither the ledger nor `ex` can refuse
it whatever any account has done before." Read in `src/stage2.rs` (`clock_step`, `slice`,
`count_of`), `src/debt.rs` (`k1_steps`, `cover_one`, `k1b`, `leaving_covers`, `least_cover`,
`cover_step`, `sale`, `repay`, `m2`, `lose`), `src/model.rs` (`send`, `close`, `sweep`) and
`src/ledger.rs` (`transfer`).

**What the ledger can refuse, and why it does not for a transfer `ex` makes.**

| the ledger's word | why not |
|---|---|
| `NoToken`, `NotAccepted` | a market's tokens were accepted at `createMarket` (stage 1: a listable token gave up freeze and take for good) |
| `MayNotWithdraw`, `TermsDiffer`, `NotOpen`, `NoDeposits` | a row under `ex` is opened by `ex` alone, by its first transfer, with the terms of its kind; no account can open, close or re-term one (a beneficiary may only deposit into its own row, which M1 counts) |
| `Frozen`, `Rejected`, `HolderRejected` | not for an accepted token; `Rejected` reads only rows a holder owns outright, and `ex` sends to none in a cover step or a clock step |
| `overflow` of the destination | two rows of one token hold at most its supply, a u64 (the model's ledger reaches it only in a state made by hand) |
| `insufficient funds` of the source | row by row, below |
| a transfer of 0 | not sent (`send`) |

**Every transfer of the clock step and K1.**

| transfer | where | why the source holds it |
|---|---|---|
| none | C1 to C6, the slice (18s), K1c's turn, K2, K1a, the least-cover search and K1b's trial | the slice moves figures only (`EXITDUE`); a trial runs on a copy |
| MARGIN(covered) -> POOL, `repay` | M1 before the step (a found deposit) | the amount is what the row holds over `held` (I9) |
| LEVEL -> POOL, `repay`, per level | K4, a level leg | the generation's remaining, which its LEVEL row holds (stage 1's I2) |
| MARGIN(covered) -> PAID, `cover` | K4, what the level legs were paid | within `held[c]`: each leg is the largest whose payment and fee the collateral left pays |
| MARGIN(covered) -> POOL, `cover` | K4 and K5: the pool leg's payment, the fees, the penalty less the reward, a last atom of dust | within `held[c]`: the legs as above; the penalty is capped at what is held after them |
| POOL -> MARGIN(covered), `cover` | K4's excess | THE DUE FIGURE: sent only where the row holds it after the level payments of the step |
| MARGIN(covered) -> SPOT(sender), `reward` | K5 | a part of the penalty, which the row held; the sender's SPOT row is opened by the transfer |

What a step raised repays without leaving the POOL row. K6 moves figures only.

**Every refusal of `ex` inside them.**

| refusal | where | why it is not reached |
|---|---|---|
| `too little to repay` | M2 | only for the owner's own repayment; a cover's and M1's are never refused it |
| `fault: repay` | M2 | an alarm: the shares burnt are worth at most what was repaid (floor both ways) |
| `fault: spot`, `fault: margin` | `send` | alarms of the wall (I10): a cover step debits only the covered account's MARGIN row |
| `fault: row` | `send` | the alarm of this audit (below) |
| the trial's refusal | K3 | a trial makes the same step on a copy; nothing a step can refuse is left but the lines below |
| `overflow` | see below | |

**THE ONE CLASS WITH NO RULE BEHIND IT: `overflow` OF A FIGURE THAT COUNTS TOKENS THE ROW DOES
NOT HOLD.** `SD`, the fee pots, `OWED`, `DUE` and `LOST` count what is owed, not what is held.
C4 treats `SD` (interest that does not fit it is not charged) and adds the pool's part of the
interest to the pot with a checked add: an `overflow` there refuses the clock step, and with it
every action of the market, for good. `OWED`'s add beside it is not checked in the model.
`DUE`'s and `LOST`'s are checked (K4, K6: the cover step would be refused). Each of them is at
most the POOL row plus the debt of that token, so it fits a u64 unless the row and `SD` of one
token pass 2^64 atoms together: by play that needs a token whose supply is over 2^63 atoms
mostly in one pool, or a debt that interest has carried to several times the supply with
nobody covered. NO RULE STATES EITHER BOUND. Smallest case, by reading and not played: a state
by hand with `F[quote]` = 2^64 - 1; a clock step that charges one atom to the pot is
`overflow`. THE COORDINATOR'S DECISION (at C4 in actions-2.md): THE CLOCK STEP NEVER REFUSES
FOR A FIGURE THAT DOES NOT FIT: for one token in one clock step the interest is charged whole
or not at all, and C4's event says what was forgone. Refusing a token's listing for its supply
is out (2^62 atoms is a real supply at 8 decimals). NOT IN THIS COMMIT: it is the commit that
follows, with its typed tests on states set by hand.

The other `overflow`s of a cover step count tokens that are held and so fit: the reserves and
pots that rise by a payment into the row, `held`, the sums of one sale, `RETIRED`. The pool
leg's cost is narrowed only after the search bounded it by the collateral left.

**OPEN, TO BE PLAYED (not in this piece): stage 1's `overflow` at a level, inside a cover
step.** A cover step's LEVEL legs are stage 1's fill. The state of knowledge, from the stage 1
builder:
- "`placeLimit` checks the quote of a BID only (`quote_ceil(o.amount, g)` -> `overflow`,
  model/src/model.rs:1539). An ASK offers base; the quote of its amount is never looked at when
  it is placed."
- "Vector `rounding-grid-top` (model/src/scenarios.rs:885) holds the opposite of the bound: an
  ask of 5 atoms at (1023, 54) is ACCEPTED and rests; a take that reaches it for two atoms is
  refused `overflow` (the amount paid, `quote_ceil(d, p)` with d = min(what is left of the
  take, the level's r), model.rs:1289 and 1957). So a fill's `overflow` is reachable whenever
  (base one step takes from a level) x (the level's price) passes a u64: at the top of the grid
  with 2 atoms, and by the same line at a lower price with a large resting ask and a large
  step."
- "The generation's accumulator (`gen.acc.checked_add(acc_step(gives, s))`, model.rs:1967;
  SHARE_LIMIT at resting, :1087): no test reaches its `overflow` and none holds it
  unreachable."

THE QUESTION (the coordinator's words): "can anybody, by resting orders of their own (an ask
whose r x p passes a u64 at a price a cover step may walk; a bid side likewise if a mirrored
line exists; a generation brought near its accumulator's limit), make a cover step, K1/K1b's
walk, or anything else inside the clock step answer `overflow`, so that the clock step is
refused?"

What the cover's sale does with it today (`src/debt.rs`, `sale`; read, not played):
- The level walked is the best of the book each round, after a pool leg that runs to that
  level's price; a cover's pool leg is not bounded by the band, so a far level is reached only
  when the pool cannot raise the need before its price. At most `cover_levels_max` a step.
- Buying (the position owes base, asks are walked): the amount is the largest whose quote FITS
  and that the collateral left pays with its fee: a quote that does not fit a u64 counts as
  "the collateral cannot pay it". With nothing that fits, the sale ends as OUT OF COLLATERAL,
  which in the cover step is the branch that takes the rest of the collateral and books the
  rest of the debt (K6) unless rule H held the step back. No `overflow` is passed up there;
  whether a resting ask at the top of the grid can bring a cover to that branch is the first
  thing to play.
- Selling (the position owes quote, bids are walked): a quote that does not fit raises 0 and
  ends the sale the same way.
- PASSED UP, so that the step is refused `overflow`: the generation's accumulator, the
  generation's `due`, the market's `unclaimed`, the pots and the sums of the sale.
- The least-cover search passes a failing trial's refusal up (since this piece; before, a
  failed trial counted as "not inside" and the step that was then made failed alike). Rule H's
  look (`left_outside`) counts a failing search as not left outside, so the step is made and
  refuses. K1b's trial counts an action that fails on its copy as pushing nobody.

A2c 2026-12-19 (run 5), later: THIS ITEM IS PLAYED (the section "the far-level play" below).
What the reading above had right: a quote that does not fit is not passed up; the sale ends
OUT OF COLLATERAL. What it left open and the play shows: that branch IS reached, by actions,
on the default parameters, through somebody else's resting ask once a provider's exit has
taken the pool to its floor, and K6 then books; the accumulator's `overflow`, set by hand,
stops the whole market from the next clock step that charges.

**The streams' alarm.** "The step check asserts that no action of a stream is ever refused in
the ledger's words for a transfer `ex` itself makes that is not the sender's own payment": it
was cheap, and it is in the model's `send`: such a refusal is answered `fault: row`, and every
stream fails on a refusal that begins `fault:` (`tests/fuzz2.rs`). The sender's own payment is
a debit of its SPOT row, or of its MARGIN row outside a cover step; its refusal keeps the
ledger's words (`insufficient funds`). So does a credit the sender's own SPOT row cannot take
(`overflow`: the state made by hand at rule 4c, a row filled to the top of its type; it refuses
that sender's action alone). No vector changed by it. Two tests of the suite met it on the
first whole run and were red: stage 1's stream under the planted `CancelKeepsR` now stops at
the alarm (the second order a `cancelAll` takes off a level is sent out of a row the first
left short; before, that was a refusal in the ledger's words and I2 named a later step): its
table takes either; and rule 4c's hand state, which is why the sender's own row keeps
`overflow`. IT FOUND A REAL THING at once:
the borrow of 9m above, which a stream reaches (seed 17 of flavour 5, step 348: carol's margin
sale of 20,000,000,000 in market 3; seed 21 of flavour 6, step 1,091). Test
`the_streams_alarm_at_a_row_that_cannot_pay`: the honest stream counts one `pool is lent out`;
with the row's test taken out (`BorrowRowUnasked`) it is red, `fault: row` at step 348; THE
ALARM'S OWN PLANT (`RowAlarmOff`, the ledger's words let through) makes that same faulty
stream run green to its end, the take one more `insufficient funds` among its refusals.

WHAT THE STREAMS DO NOT REACH: a due figure. Their accounts send `claimDue` one time in four
while a figure stands (drawn only then, so a stream in which none stands is the stream it was);
in 24 streams looked at (flavours 5 and 6, seeds 11 to 22, 1,500 steps each) none ever stood,
so none sent it. The lent-out state the figures need (interest past `R + F`, then a lender
leaving or a small position covered whole) is reached by the vectors and the typed test, by
hand-made play, not by a stream.

### 19 Dec: the clock step never refuses for a figure that does not fit (C4c); an excess that does not fit stays in the reserve

The audit above found one class with no rule behind it: figures that count tokens the row does
not hold (`SD`, the pots, `OWED`, `DUE`, `LOST`) can pass a u64, and C4's add to the pot
answered `overflow` inside the clock step. The coordinator's decision (at C4 in actions-2.md,
verbatim there): "the clock step never refuses for a figure that does not fit. For one token in
one clock step the interest is charged WHOLE OR NOT AT ALL ... Never a part." Refusing a
token's listing for its supply is out; leaving it is out.

**C4c, built** (`src/stage2.rs`, `clock_step`). For a token's charge `I` (C4b's), its lenders'
part `IL` and the step of `A`: if `SD + I`, the pot `+ (I - IL)`, `OWED + IL` or `A` + its step
would pass its type, nothing of `I` is charged in that clock step: the four figures stand,
nothing is carried, the clock step and its K1 go on, the other token is judged on its own.
`OWED`'s add, which nothing asked before, is in the test. No event says the amount (none says
C4b's forgone part either; the coordinator: "No event for forgone interest: agreed, none is
declared"); the model's measure `forgone` has it and the new `unfit` names it.

**K4, built** (`src/debt.rs`, `cover_step`). A cover step's unpaid excess that does not fit
`DUE[t]` or the covered account's own figure STAYS IN THE RESERVE `R[t]` it was raised from:
the step is made, the debt repaid whole, nothing is owed for it. This is the one place where an
account goes without atoms that were its own: at most one excess (under what one atom of its
collateral fetches), and only with the row short of it and `DUE` of the token within one excess
of 2^64. The model's `kept` names it.

**Where the other adds sit, and what was left.** `DUE[t]` and a position's `due[t]` at a lend
order's leaving: the sender's own action, `overflow` is that action's refusal: left. `LOST[t]`:
K6's `lose` alone writes it, inside a cover step, only where a position ran out of collateral;
I16 already fails that step and the service does not build K6: left as it is, so that nothing
hides a booked loss. The add of the kept excess to `R[t]` is itself checked: it can answer
`overflow` only with the reserve within one excess of 2^64 (not this rule's state).

**A failed step, not a quiet branch.** `check2::check_step` fails a step whose `unfit` or
`kept` is not empty (`C4: ... of interest was not charged: a figure it feeds would not fit`;
`K4: ... an excess of ... did not fit what the pool owes and stayed in the reserve`). The
streams run it after every accepted action (`check_invariants`), and so does the vectors'
runner: a stream or a vector that reached either would be red, like a default under I16. No
reason was seen against failing the interest's case the same way as the excess's.

**Typed, on states set by hand that no play reaches** (`tests/hand2.rs`; `LOST` is raised by as
much as the figure, so that I1' holds in the state as set):

| test | the state | what the step does | planted, red |
|---|---|---|---|
| `the_clock_step_never_refuses_for_a_figure_that_does_not_fit` | the lent-out market; (a) the quote pot at 2^64 - 1; (b) `OWED[quote]` at 2^64 - 1 | an hour's poke is accepted; the 1,994,074 of quote interest are not charged (`SD`, pot, `OWED`, `A` as they were); `forgone` and `unfit` say the amount; the state check holds; the step check fails the step by name | `ClockFigureUnchecked`: the poke is `overflow`. `InterestHalfCharged`: `SD` rises by the interest and I1' fails |
| `an_excess_that_does_not_fit_stays_in_the_reserve` | the emptied row (12 atoms); `DUE[quote]` and carol's figure at 2^64 - 1 | the poke covers carol (3,299 base leave her row, reward 1); her debt is 0; her figure and `DUE` stand; the quote reserve is 99 larger than in the play where the 99 are owed; `kept` says (carol, 99); the state check holds; the step check fails the step by name | `ExcessFitUnasked`: the poke is `overflow`. `ExcessKeptDropped`: I1' fails |

The four plants have no family (`ex-vec faults` lists them under "held by the crate's tests"):
no vector can reach a figure at the top of its type.

ONE TEST OF RULE 4c STOOD ON THE OLD REFUSAL and was red on the first whole run (535.9 s,
fail, 179 tests): `an_entry_in_proportion_refuses_its_question_before_its_clock_step` set the
quote pot to the end of a u64 so that the entry's clock step itself answered `overflow`, and
showed there that `no market`, `not this market's token` and `zero amount` come first (planted
`EnterClockBeforeChecks`: the clock step and covers first, `overflow`). The clock step no
longer refuses there, so that state shows nothing. What still refuses before the figure is
read is the entry's COVERS: a cover's reward that does not fit the sender's own spot row is
`overflow` (the sender's own row, so the action's own refusal and not the row alarm). The test
now stands on that state, the one of the test beside it (`proportion-enter-crowd` with bob
outside, alice's base row 100 under the most a row holds), with the same plant and no second
one: honest `not this market's token` and `zero amount`, planted `overflow` for both. The
sentence at rule 4c further up in these notes ("the only kind where the clock step itself
refuses: the quote pot at the end of a u64") is as of before this section. Tests only: nothing
under `src` changed for it. Not looked for: whether anything else in a clock step can still
refuse; the four figures C4c names are the ones the interest feeds.

### 19 Dec: the far-level play (the audit's item 2): PLAYED; faults of the rules as built, NOT MENDED

The audit left one item open ("stage 1's `overflow` at a level, inside a cover step") and the
coordinator asked for it by play, not by reading, in two targets. NO RULE IS BUILT HERE: the
findings went to the coordinator with their shapes; the tests of this piece (tests/hand2.rs,
the block "THE FAR-LEVEL PLAY") ASSERT TODAY'S OUTCOME and are turned when a rule is built.
Everything is by actions unless it says BY HAND. No file under src changed.

**TARGET (1), REACHED ON THE DEFAULT PARAMETERS: a third party's resting ask turns "wait" into
a booked loss.** A cover's sale reaches a level beyond the pool's price exactly when the pool
cannot raise the need for a reason other than price, and the only such reason found is the
pool's FLOOR (`min_x = max(10^bp, 2048)` base atoms, `MIN_Y` 2048 quote atoms): a cover's pool
leg is bounded by the next level's price, by what the collateral pays, and by the floor;
neither M3, I16 nor C4b's arithmetic knows the floor, and a provider's exit takes the pool to
it (a slice is cut by the debt limit and the floors only). NOTHING bounds the price a cover
pays at a level (no band, no limit, no worst price); its amount is the least of the need and
the level's size, then the largest whose quote fits a u64 and, with its fee, is within what is
left. A quote that does not fit is "this much cannot be taken", never passed up; when not one
atom can be taken the sale ends `out_of_collateral` and K6 takes everything.

The market: base precision 6 (the base floor is one whole token, 1,000,000 atoms), quote
precision 4, pool 5,000,000 base and 500,000,000 quote, fee 1000. Ann brings 3,000,000 quote
and sells 100,000 base on margin (the band ends it: 63,696 sold, 63,760 borrowed), then takes
out all the margin limit allows (2,374,817; she holds 6,914,660). The provider leaves with
all 5,000,000 shares.

| the same state | what the cover step does |
|---|---|
| DEFAULT PARAMETERS, a poke every hour. After 4,651 pokes the pool stands at its base floor (76 cover steps at the pool on the way, nothing booked, I16 held after every step); ann owes 36,717 base and holds 4,213,080 quote, worth about 41,800 base at the pool's price. NO ASK | two steps that sell nothing; she keeps both; `LOST` 0 |
| the same, with an ask of 3,000 atoms at the grid's top resting since before the exit | K6: her 4,213,080 quote to the fee pot as dust, 36,717 base BOOKED (`LOST` 36,425) |
| ONE CLOCK STEP (the fast queue of `lend-earn-pool-short`: `exit_rate_ppm` 1,000,000, `exit_day` 600; the tie holds): x 1,000,000, y 97,500,028; she owes 63,760 and holds 6,914,660. NO ASK | `cover`: 2, two empty steps; a spot sale afterwards is accepted with nothing sold (`stopped` 2) |
| an ask of 3,000 at the grid's top, or at 10,000,000 a base atom | K6: dust 6,914,660, loss 63,760 (`LOST` 63,747) |
| an ask of 3,000 at 600,064 a base atom (the pool's price is 97.5) | the cover BUYS 11 atoms for 6,600,704 (fee 6,601, penalty 6,600), then K6: dust 300,755, loss 63,749. The asker has 6,600,704 for 11 atoms |
| an honest ask of 100,000 at 105 | 30,304 bought for 3,181,920 (fee 3,182, penalty 3,181); she owes 33,456 against 3,726,377, inside; nothing booked |
| the far asks UNDER THE SERVICE'S RULE (H; `no_booking`, by hand) | no step; `cover` is `nothing to cover`; a take's K1 says event 19 with a shortfall of her WHOLE debt, for a position worth more than it owes; nothing taken or booked. Without the ask no event is said |

(An ask of 5 or 10 atoms is `order too small` in this market; the far asks are 3,000 atoms.)
Tests: `a_far_ask_turns_a_wait_into_a_booked_loss`,
`a_far_ask_books_a_loss_on_the_default_parameters`,
`under_the_service_rule_a_far_ask_is_a_false_shortfall` (seen red under `ShortBooked`).

**The coordinator's three points.**
1. THE COMPARISON: the table. In no far case is the difference "the far level was honestly
   bought": without it the step waits, with it K6 books (or, under H, a false event 19).
2. THE PROPERTY ("a third party's resting order at a price worse than every level a cover can
   pay for never changes what that cover step does"): it does not hold today; the tests above
   are its two sides pinned as they stand. As a stream flavour the comparison is cheap (a copy
   of the state, a far ask and a far bid by an outsider, the same action on both, the covers,
   positions, lenders and pool compared: one more step for each step sampled), but it bites
   only where the pool leg cannot raise the need, which no stream reaches: the cost is a
   flavour that drives a provider's whole exit beside standing debt (about 4,700 hourly steps
   a case at the default exit rate, under a second each; or one step with the fast queue).
3. WHAT ENDS A SALE `out_of_collateral` TODAY (`src/debt.rs`, `sale`): (a) the sell-side pool
   leg: no leg could be made although the pool would pay: nothing is left after the fee, or
   what is left sells for under one quote atom AT THE POOL; (b) the buy-side pool leg: what is
   left does not pay one base atom at the pool with its fee (or one atom's cost at the pool
   does not fit a u64); (c) a level, buying: what is left does not pay ONE atom AT THE LEVEL'S
   PRICE with its fee: left 0, or the price too high for what is left, or a quote that does not
   fit; (d) a level, selling: all that can be sold raises under one quote atom at the bid's
   price. NOT so marked: a level with nothing left, a sell whose quote does not fit (the sale
   ends plain). K6's other arm is `held = 0`. Only (a), (b) and "left 0" are what the words say.

THE SERVICE: NOT READ (another session's tree; the service folder of this tree is stage 1's).
What the model does under the service's rule is the table's last line.
THE MIRRORED SIDE (a long, a bid far below, `MIN_Y`): the line exists (the level leg's sell
arm). Not reached: a quote debt is at least `min_position` (10,000) and the debt limit keeps
the pool's quote at twice the debt, far above 2,048; it needs a step whose target is over the
pool's quote above its floor. The play of it found the next thing instead.

**FINDING B, no order on the book at all: the 22:30 decision C does not close C5's finding of
18 Dec. One exit slice can leave a position that cannot be covered, and K6 books.** Pool
5,000,000,000 base and 2,000,000 quote, the fast queue (rule 21 takes it; the tie holds). Ann
brings 6,000 quote, buys 60,000,000 base on margin (18,317 borrowed), takes out what the
margin limit allows (10,698,399 base; 49,301,601 held). The provider leaves; one clock step
600 s later pays the exit down to the debt limit: y 36,634 = 2 x 18,317, x 89,397,687. I16
does not hold ("the pool is left 18154 of 36471"), she is outside, and `cover` sells all her
base at the pool (49,207,491, fee 49,208, penalty 44,902) for 13,006 of the 18,317: 5,311
BOOKED. Why: M3 and I16 price a debt after EVERY debt of that token is covered, `KR / z^2`
with `z = RR - SD`; a slice that takes the lent part from under 1% to a half multiplies that
price by about four, and a cut at `SD <= debt_limit * R` asks nothing of it. On the default
exit rate a clock step's slice is at most 0.21% and the covers keep up: I16 held after every
one of the 4,651 hourly steps of the play above. Test
`one_exit_slice_can_leave_a_position_that_cannot_be_covered`. The mend offered on 18 Dec and
not built ("a slice retires no more than leaves `weakest(t)` of each token inside its line")
is one shape; a bound in rule 21 on what one clock step's slice may take is the other.

**TARGET (2), `overflow` inside a cover's level leg.**
- The quote of the amount bought: cannot fail (the amount passed the same test).
- `unclaimed`, the generation's `due`, the pots, the sale's sums: each is a part of what `ex`
  holds of ONE token, and what a fill adds comes out of the covered row, so each sum is within
  the token's supply, which fits a u64 (I1, held by the checker after every step). By play at
  the grid's top (precisions 0 and 8, a quote supply of 18,440,002,199,023,255,552, one atom
  bought at (1023, 54)): with 18,428,729,675,200,069,632 unclaimed a second fill is
  `insufficient funds`, never `overflow`. No plant and no test of its own (the coordinator:
  it would be vanity): a fault that breaks it is red by I1 long before a sum is near the top.
- THE ACCUMULATOR is not an amount held and the supply does not bound it. BY HAND (the level's
  `acc` put one under the top of a u128; the rest by actions): the fill answers `overflow` and
  THE ENGINE PASSES IT UP: `cover` and a take are refused, and from the first clock step that
  charges interest EVERY action of the market is refused `overflow`: her own deposit and
  payBack, a bystander's deposit, the provider's claim, a take, the asker's cancel
  (`a_level_at_the_top_of_its_accumulator_stops_the_market`). WHETHER PLAY BRINGS `acc` THERE
  AT A PRICE A REAL POSITION PAYS: NOT SHOWN. My arithmetic, not a test: a fill of `d` atoms
  adds `quote * 2^64 / S` with `S >= R >= d`, so a generation that is filled once from full to
  empty has at most `P * 2^64` (`P` the quote of one atom), and joins that round shares down
  lift that only by a factor near one unless their number doubles round after round; so it
  needs fills that pay on the order of 2^62 atoms each: a token whose supply fills a u64, most
  of it in one row. At the grid's top the play met another fault first:
- A FAULT OF STAGE 1'S RULES (found, NOT MENDED and NOT PINNED here: it is stage 1's, mended
  on claude/exchange by its builder; the exact play, action by action, with two shapes of a
  bound, is in the file `build/stage1-grid-top-claim-play.txt` of this tree, not tracked):
  precisions 0 and 8, fee 100, a quote supply of 18,440,002,199,023,255,552. An ask of 3 atoms
  at (1023, 54); a take buys one atom there; the asker claims, passes the quote back and asks
  one atom more (3 shares become 4 against 3 atoms); a take of one atom is ACCEPTED, after
  which order 1 has earned 1.75 times the price since it joined, which does not fit a u64:
  the checker's own line is red ("claimable does not fit"), `claim` and `cancel` of order 1
  are refused `overflow`, and 13,821,547,256,400,052,224 quote stays unclaimed. A fill checks
  the accumulator, not what an order has earned.

**THE SHAPES put to the coordinator (nothing chosen here).** For the level: S1, a level at
which the cover can trade nothing is no level (the sale ends as on an empty book; the mark
keeps its meaning only at the pool and at nothing left): this leaves the ask she CAN pay
eleven atoms of. S2, S1 and a worst price for a cover's level leg: (a) the pool's own price at
that moment (a level is taken only when the pool's price has reached it; at the floor she
waits even beside the honest ask at 105); (b) the band's far edge; (c) her own break-even
(what is left over what is still owed: 108.4 here; 105 passes, 600,064 does not; an asker can
sit just under it). S3, a reason on the cover leg or event 19 for "could not be covered now"
(a declared shape). THE ROOT is the floor: at it the pool sells none of that token, the debt
cannot be covered at the pool, K1a ends every trade while she is outside, and the lenders
wait on her: R1, a slice keeps above the floor what covering every debt of that token needs
(M3 and I16 learn the floor); R2, a cover's pool leg may go under the floor. For finding B:
B1, a slice is the largest after which I16 still holds; B2, rule 21 bounds a clock step's
slice against the cushion. For the accumulator: a level whose fill would not fit is no level
for a cover (C4c's spirit: the clock step never refuses).

### 19 Dec: a cover and the book's levels (the coordinator's rulings A, B and D on the play); the alarm at a pool that can sell nothing

The play above went to the coordinator, who ruled the same day: both booked losses are faults
of the model, not branches to keep. THIS PIECE BUILDS THE THREE RULINGS ABOUT LEVELS AND THE
ALARM; the exit slice (his ruling C, which makes the floor unreachable) is the next piece, so
the floor is still reached by a provider's exit here and the alarm names it.

**B, "the pool's own reach" (his S2(a)): a cover's level leg takes a level only when the
pool's leg has reached its price.** In the sale of a cover step (`src/debt.rs`, `sale`), when
the round's pool leg trades nothing, the best level is taken only if the pool leg that the
level's price ALONE allows (the floor and the collateral set aside) trades nothing more: a
buy: one more base atom at the pool would pass the level's price; a sell: the most the pool
takes before its price is under the bid's raises nothing. Otherwise the pool cannot sell for
another reason, and the sale ends there as on an empty book. So: AN ORDER OF A THIRD PARTY AT
A PRICE WORSE THAN THE POOL'S NEVER CHANGES A COVER STEP. Away from the floor nothing changes:
a level was always reached that way (229 vectors, none moved).

**A (his S1): a level at which the cover can trade nothing is NO LEVEL.** Where the level IS
reached and not one atom can be paid for (or what can be sold raises under one quote atom),
the sale goes on as on an empty book: the pool alone, or its end. `out_of_collateral` is set
only at the pool: what is left pays for nothing, or sells for nothing, at the pool's own
price. K6 is never entered because of a level's price.

**D: a level whose figures would not take the fill is no level for a cover** (under C4c:
never a refusal inside the clock step or K1). Before a cover's fill the sale asks whether the
generation's accumulator, its `due`, the market's `unclaimed` and the fee pot take it; if one
would pass its type the level is no level. A TAKER'S own take at such a level stays
`overflow` (the sender's own action). Whether play can bring an accumulator there at a price a
real position pays is NOT SHOWN REACHABLE (the play's section: it needs fills of about 2^62
atoms each).

**THE ALARM (`More::dry`, like `unfit` and `kept`): a cover that was due and sold nothing
because the pool can sell none of the token fails the step in `check2::check_step`, by name**
("K4: <account> market <m> token <t>: a cover was due and nothing could be sold: the pool can
sell none of the token"). "Wait" there is not a quiet branch: a due cover that cannot be made
is a fault of construction. The engine still makes the empty step (nothing is refused); the
checker names it. THE DOOR IS THE FLOOR ALONE (the coordinator's question F): the lent-out
state does not open it by itself: a cover's pool leg is not asked 9b's second bound
(`Band::NONE` for a cover) and what it buys repays inside the POOL row without passing through
any row (`src/debt.rs`, `cover_step`: "what was raised repays as M2"); what stops a cover's
pool leg is only the reserve's floor, so the door is exactly `SD[t] > R[t] - floor`. By
reading; the floor case is the played one. NOT DECIDED BY THE WORDS, and read the smallest
way: the alarm is said of a step that SOLD NOTHING (the ruling's words); a step that sold part
and then met the floor is not named, the next one is. Shapes: as built; every step that ends
short at the floor.

WHO REACHES THE ALARM TODAY: WHO REACHES THE ALARM (asked by the coordinator before it was made to fail): nobody but the play. With the alarm failing the step, all 229 vectors check (0 failed, none re-pinned) and the whole suite passes (184 tests, logged; the tests marked `ignore`, the long ones, were not run): no vector, no by-hand world and no stream of the suite has a cover that was due at a pool that can sell none of the token. The states that reach it are the play's own two, BOTH BY ACTIONS AND BOTH TIED (rule 21 accepts their parameters): the fast queue's one clock step (`tests/hand2.rs`, `an_order_worse_than_the_pool_never_changes_a_cover`) and the default parameters after 4,651 hourly pokes (`a_far_ask_changes_nothing_on_the_default_parameters`). They assert the alarm by name until ruling C's slice makes the floor unreachable beside debt.

**The tests** (tests/hand2.rs, the block "THE FAR-LEVEL PLAY"; the pinned tests of the play
turned over):
- `an_order_worse_than_the_pool_never_changes_a_cover` (the property, one clock step): the
  cover's answer, legs, the position, the pool and `LOST` are the same with no ask and with an
  ask at the grid's top, at 10,000,000, at 600,064 and at 105; the step check names the alarm.
- `a_far_ask_changes_nothing_on_the_default_parameters`: 4,651 hourly pokes of a whole exit,
  with and without the far ask: the same cover legs at every step (76 in all), nothing booked,
  I16 held; then the floor, the same two empty steps, the alarm.
- `under_the_service_rule_a_far_ask_says_no_shortfall`: under rule H no event 19 either way.
- `a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`: by actions a level the pool's
  price HAS reached (an ask at 99.5, a take up to it) is taken (24,919 atoms for 2,479,441);
  with its accumulator set BY HAND at the top the market goes on.
- `one_exit_slice_can_leave_a_position_that_cannot_be_covered`: UNCHANGED, still a fault of
  the rules as built (finding B: ruling C's piece turns it).

| fault (no family: held by these typed tests) | red |
|---|---|
| `CoverPaysAnyLevel` (the pool's own reach taken out alone) | the ask at 600,064 is paid 6,600,704 for 11 atoms; the ask at 105 is bought; the ask at the top still changes nothing |
| `LevelEndsCover` (the whole reading before 19 Dec) | the ask at the top: K6 takes 6,914,660 and books 63,760 (one step); 4,213,080 and 36,717 on the default parameters; under rule H event 19 with her whole debt and `nothing to cover` |
| `LevelFigureUnasked` | the accumulator at its top: `cover` is `overflow`, and every action after the first clock step that charges |
| `DryCoverUnsaid` | `dry` is empty and the step check passes the empty steps |

The fault set holds 512; 274 are used. `LevelEndsCover` alone is "the reading before": with
the pool's own reach in force, ruling A's line is met only at a level the pool's price HAS
reached of which nothing can be paid, which no play of mine makes; so that plant takes both
out, and `CoverPaysAnyLevel` shows A still standing when B is gone.

**K1a at the floor, a known narrowing (the coordinator's G: no build).** While the weakest is
outside and the pool can sell none of the token owed, K1a ends every trade before its first
leg, also a sale of that very token INTO the pool, which is the trade that would help: in the
play a spot sale of 1,000 base is accepted with nothing sold (`stopped` 2, two empty cover
steps before it). What brings such a market back is the owed token brought by its owner
(`toMargin`, `payBack`) or a level at the pool's price. Ruling C is to make the state
unreachable by an exit.

### 19 Dec: a trade leaves the pool able to sell what is lent (the coordinator's ruling on the stream's finding, shape (a))

**The finding.** The stream written for ruling C (a provider's whole exit beside standing debt;
not committed yet) failed the checker's floor-aware I16 at the pool as it stands: the play's
short market, the fast queue, seed 1, step 79. After the slices had stopped where they must,
a TAKER'S SPOT BUY of 13,416 base took the pool's base reserve to 1,019,713 beside 21,663
lent, with a floor of 1,000,000: the pool could sell 19,713, less than is lent. The door of
ruling F (`SD[t] > R[t] - floor[t]`) is opened by a trade, not only by a slice, and it stood
open the same way before ruling C.

**The ruling** (COORDINATOR 2026-12-19, verbatim): "RULING on your finding: shape (a). It is
not a new rule, it is "one debt-limit reading everywhere" finished at the one place still
missing: no action may leave `R[t] - floor[t] < SD[t]`. [...] 1. THE TRADE'S POOL LEG (a): a
take's pool leg that sells token t ends where `R[t] - floor[t] = SD[t]` (9b's second bound,
read above the floor). The take ends there, partly filled, with that bound's stop code (use
the code 9b's bound has today; the 5 comes with the stop-code work). It is the HARD bound
(all of SD), not the debt_limit_ppm fraction: the fraction stays what it is for borrow, slice
and C3. 2. A COVER is never stopped by it: its pool leg lowers R[t] and SD[t] together, so
test the bound after the repayment of the same step. Say in the notes how a rule-15 `payBack`
sale stands to it (same reason, or its own)."

**What is built** (`src/stage2.rs`, `Run::band2`, the one place 9b's bounds are made). The
second bound of the band was `R[t] - paid >= SD[t]`; it is `R[t] - paid >= SD[t] + floor[t]`
wherever something of `t` is lent (floor: MINX for base, MINY for quote). Nothing lent of
`t`: the floor's own rule, as before (no stop code changes there). The leg that it cuts ends
the take with `stopped = 3`, as the bound did.

**Who asks it** (by reading; every caller of `band2`):
- a take's pool legs, spot and margin (`src/model.rs`, the legs);
- a conversion's pool legs (rule 4, `enterPool` with amounts out of proportion);
- rule 15's `payBack` sale (`SaleOpts::bounded`).
**Who does not:** a cover step's sale (K1, `cover`, the clock's K1: no band at all). Its pool
leg lowers `R[t]` and `SD[t]` by the same amount (what it buys is the repayment), so
`R[t] - floor[t] - SD[t]` does not move by it.

**`payBack` stands to it ON ITS OWN, not for the cover's reason.** It is the owner's own
trade and asks 9b as a take does, with `SD[t]` as it stands when the leg begins, that is
BEFORE its own repayment. So a `payBack` sale at the pool is cut where
`R[t] - floor[t] = SD[t]` although what it raises would lower `SD[t]` by as much. It stood
the same way to the bound before (`R[t] >= SD[t]`), so nothing new is refused but the floor's
width. NOT DECIDED BY THE WORDS, shapes: (i) as built; (ii) `payBack`'s pool leg is tested
after its own repayment, as a cover's is in effect. My reading: (i), the smallest; (ii) would
let an owner repay at a pool whose reserve is all lent, which today only a cover can.

**Seen by test, with the plant** (LegReadsWholeReserve, family `band`: the reading before):
- `tests/hand2.rs`, `a_pool_leg_never_pays_out_what_is_lent` (the debt SET): 1,000,000 base
  not lent and a base floor of 10,000: a buy of 5,000,000 gets 990,000 (before: 1,000,000) and
  says 3; quote the same with its floor of 2,048. Planted: the whole 1,000,000.
- `a_trade_leaves_the_pool_able_to_sell_what_is_lent` (the play's short, 63,760 base lent;
  the pool's reserves set BY HAND to 1,068,760 base at the same price): a taker asking for
  50,000 base gets 5,000, the pool stands at 1,063,760 = 1,000,000 + 63,760, stopped 3.
  Planted: the leg goes on past it.
- the faults table on the four vectors below: LegReadsWholeReserve is caught by all four
  (`band-reserve-lent` is of its family).
- `tests/adv.rs`, `the_reserve_against_what_is_lent` (the band off BY HAND, 40,040,000 quote
  lent), RE-PINNED: the sale that reached "the reserve is exactly what is lent" now ends at
  40,042,048 (the floor's 2,048 above it), still stopped 3; after the cover the reserve is
  42,048 (before 40,000) and the second sale of 1,000,000 is paid 95 (before 90), leaving
  41,953 (before 39,910). Planted: the figures of before, pinned beside the new ones.

**Vectors re-pinned (four; `ex-vec gen`; all four are the by-hand market with the band off,
`lent_out`).** In each, carol's sale of base into a pool whose quote is nearly all lent now
ends 2,058 quote atoms sooner (the floor of 2,048, and 10 of rounding to whole base atoms):
- `band-reserve-lent`: 1,495,011,230 base for 59,972,467,365 quote (before: 1,495,011,358 for
  59,972,469,423); the two takes that probe the edge follow it (their amounts are
  1,495,011,231 and 1,495,011,230). The cover in its later step raises 14,393,591,225 (before
  14,393,590,013: 1,212 more, out of the quote the sale left).
- `hold-cannot-cover`: the same sale (stopped 3); bob's `payBack` then sells 838,160,742 base
  (before 838,160,843) for the same repayment.
- `loss-pot-then-reserve`: the same sale; dave's cover raises 14,393,591,225 (before
  14,393,590,013).
- `loss-reaches-lost` (no fee): the sale is 1,497,505,617 base for 60,012,517,331 (before
  1,497,505,745 for 60,012,519,385); dave's cover raises 14,379,202,815 (before
  14,379,201,605); the loss is 25,670,758,212 (before 25,670,759,422) and NOTHING OF IT GOES
  TO LOST (before: 1,982): see the next paragraph.

**A CONSEQUENCE: no vector reaches LOST any more.** K6 takes a loss from the pot, then from
the reserve down to its floor, then writes the rest to LOST. A loss is never more than what
is lent; after a trade the reserve holds its floor ABOVE what is lent; so the reserve takes
all of it. `loss-reaches-lost` ends with the quote reserve 72 over its floor (2,120) and
`lost` 0; its text says so (a dated sentence at its end; its name is kept, tests and builders
know it by it). What says LOST is held where a state can still be SET to reach it:
`tests/hand2.rs`, `a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost` (the reserve
set by hand to 1,000 over its floor) now also asserts event 15's last figure and the query's
`lost`, and the two plants LostUntold and LostUnanswered are red THERE (their family is now
empty: held by the crate's tests). `tests/live2.rs` no longer lists LostUntold against
`loss-reaches-lost`: no vector pictures a `lost` over 0.
NOT SHOWN EITHER WAY: whether play can still reach LOST by interest (C4 adds to `SD[t]`
without adding to `R[t]`, so after a trade stopped at the bound a later clock step can put
what is lent over the reserve above its floor again; the next piece, ruling C, makes C4b and
the slice read the floor too).
NOT DECIDED BY THE WORDS, for the coordinator: the DECLARED shapes that say LOST (the market
row's `lost`, event 15's last figure, the query's `debt.lost`) are untouched. Shapes: (1) as
built: they stay and read 0 in every vector; (2) LOST leaves the row, the event and the
query (a change of declared shapes; under rule H the service books nothing anyway). My
reading: (1) until he rules.

**Not in this piece** (they come with ruling C, whose slice can still open the same door):
the named checker line `R[t] - floor[t] >= SD[t]` after every action of every stream, the
list of every action that can lower `R[t] - floor[t] - SD[t]` with the rule that keeps the
line for each, and the stream's answer on price alone.

### 19 Dec: ruling C (the exit slice's cut, reading (alpha), one reading of the debt limit, K1c (b)); the line "the pool can sell what is lent"

On top of d32efbc954 (shape (a), its own commit before this one).

**What is built (the engine).**
- **C5, the slice's cut.** A slice of `n` shares is `ok(n)` when the pool it would leave
  `(x', y')` has (1) both reserves at their floors or above; (2) for each token the debt
  limit ON WHAT THE POOL CAN SELL, `SD[t] * 1,000,000 <= debt_limit_ppm * (R'[t] - floor[t])`;
  (3) I16 for the weakest position of each token that is owed, by C4b's own test ("can be
  covered in full": `FF0` raised by `ceil(FF0 / (min_position - 1))`), once with the
  reference reserves of `(x', y')` at the average and once with `(x', y')` as it stands.
  `ok(n)`: all `n`. Not `ok(0)`: nothing. Else the largest `n` by bisection
  (`math::largest`: at most 2 + 64 probes). Walk W, the weakest positions and what is lent are
  read ONCE before the search (`Model::slice_cut`); a probe is arithmetic
  (`Model::slice_fits`): a slice moves the two reserves and nothing else, and whether a
  level is reached reads the position and the level's price, never a reserve.
- **Reading (alpha).** M3 and I16 ask `z >= floor[t]`, `z = RR[t] + B - SD[t]` (before:
  `z > 0`). The price stays the true one. `Line.floor`, `Line::inside`; the checker's I16 at
  the average (`Owing::short`), its C4b (`can_pay`).
  **TURNED OVER THE SAME DAY** (the section "the floor leaves the average's reading" below):
  the average's reading is `z > 0` again; the floor is read only at the pool as it stands.
- **K1c (b).** K1 follows a clock step whose slice PAID as it follows one that charged
  interest: once, if both happened; bounded by `covers_per_action` as before.
- **ONE READING OF THE DEBT LIMIT, `R[t] - floor[t]`** (`debt::sellable`). Every place
  `debt_limit_ppm` is read, all changed: 9m's borrow, M4 (d) (`over the debt limit`); the
  slice's cut (2 above); C3's "debt is at its limit" for the rate (`rate_step`,
  `rate_after`: `can_sell`; the utilisation still reads the whole reserve); the
  leaver's-wait trial (`limit_fits_less`, `fits`, which asks the same three things as the
  slice). Planted: DebtLimitOfReserve (all four places read the whole reserve).
- **C4b ALSO ASKS THE TOKENS AT THE POOL AS IT STANDS** (built today; see finding 1):
  `R[t] + B >= SD[t] + j + floor[t]` beside its test at the average.

**THE COST at C5** (per clock step that has shares waiting): at most 66 probes (2 + 64),
each probe 2 floors, 2 limits and at most 2 positions x 2 readings (average, as it stands)
of M3's wide products: under 300 line tests, NO READS. Read once before the search: the
weakest position of each token (2 rows) and walk W of each (`edge_walk_max` lend-index
levels a token: 32 by default, 256 the most rule 21 accepts), so at most 2 + 2 x 256 rows.

**(alpha)'s CONSEQUENCE, ACCEPTED (the coordinator's point 8)** (NO LONGER SO: the section
"the floor leaves the average's reading" below; the D test buys 24,919 again). A cover lowers the reserve
and what is lent together, so it does not raise `z`. Beside a pool at (or near) its floor no
smaller amount than the whole debt brings a position inside, and the cover step's target is
ALL IT OWES. The D test's figures (`a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`,
the pool at its base floor of 1,000,000, 63,760 owed, an ask the pool's price has reached):
the step bought 24,919 before (the least that brought her inside `z > 0`); now it buys all
63,760 for 6,344,120 quote (fee 6,345, penalty 6,344).

**THE LEAVER'S WAIT.** A provider who leaves beside standing debt is paid down to where the
reserve above its floor is `SD / debt_limit` (twice what is lent at the default 50%), or
sooner where I16's cut binds, and from there only as fast as what is lent falls: each
paying slice is followed by K1c, each cover lets the next slice go on, and the pool comes
to its floor only when nothing of the token is lent. Default parameters, the play's short
(63,760 base lent, 5,000,000 shares asked): 449 cover steps over 5,200 hourly pokes, every
one sells, none is dry, nothing booked; the pool ends at its floor with nothing owed and
she holds 70,276 quote. Fast queue (a whole exit in one clock step), finding B's long: one
step pays 3,932,507,724 of 5,000,000,000 shares and the rest waits for her covers (two more
pokes). Before the ruling the same exits were paid at once and left a position that could
not be covered (the play).

**THE LINE, "THE POOL CAN SELL WHAT IS LENT"** (`check2::sells_what_is_lent`, in the step
check after every action of every stream, world and vector whose parameters keep the tie).
AT THE POOL AS IT STANDS, for every token owed and every position that owes it:
`R[t] - floor[t] + B >= SD[t]` (`B` the levels of W the position reaches, as I16 counts
them; no lend levels: the coordinator's `R[t] - floor[t] >= SD[t]`), OR a cover of the token
is due and the pool above its floor with the levels that position reaches holds ALL it owes.
THE WORDS DID NOT DECIDE TWO THINGS; the smallest reading is built and both are questions:
- `B` IS COUNTED. Without it the line fails in vectors where lend levels fund the debt
  (`lend-earn-pool-lent-out`: 3,493,328,679 lent beside a reserve and pot of 3,049,741,866,
  nobody due). Shapes: (i) with `B`, as built: it is the tokens half of I16 at the pool as
  it stands; (ii) without `B`: a new rule for every market with lend levels.
- "CAN BE MADE" IS READ "IN FULL". "The pool is over its floor" would pass the step before a
  dry cover (seed 2 with C4b's tokens test planted off: the step passes, the next cover of
  10,862 raises 10,860 and the alarm follows on 3 atoms).

**EVERY ACTION THAT CAN LOWER `R[t] - floor[t] + B - SD[t]`, the rule that keeps the line,
its plant:**
| what | the rule | planted, red |
|---|---|---|
| a take's and a conversion's pool leg | 9b's second bound above the floor (shape (a)) | LegReadsWholeReserve: the stream, seed 1, step 79 (the play's): the pool lacks 1,950; the line by name |
| `payBack`'s sale | the same bound, today tested BEFORE its repayment (ruled 19 Dec: to be tested AFTER it; not in this commit) | the same plant |
| an exit slice | C5's cut: its debt limit of the reserve above its floor (a limit of 100% or less is the line itself) and I16 at the pool as it stands | SliceUnaskedI16 with SliceIgnoresDebtLimit and DebtLimitOfReserve: seed 1, step 8: the pool at its floor beside 58,827 lent, the cover of the same step dry: the alarm. (SliceIgnoresDebtLimit alone reads "100% of the reserve above its floor", which keeps the line.) |
| a borrow | 9m (d), of the reserve above its floor | DebtLimitOfReserve, DebtLimitOff: the vector `creation-debt-limit-floor`, one atom either side (not planted in a stream) |
| a clock step's interest | C4b: with it the weakest can be covered in full at the average, AND the tokens are there at the pool as it stands (built today) | InterestPastSellable: seed 2, step 77: the cover of 10,862 raises 10,860, 3 atoms dry: the alarm |
| A COVER STEP ITSELF | NONE: finding 2 below; the line allows it, as I8 does | - |
| a lend order leaving, a taker's leg at a lend level (`B` falls) | L2, K1a, K2 (the covers a leaving causes come first) | their own plants and vectors; these streams have no lend levels (`B` is 0 in them); the 230 vectors pass the line at every step |
| fees paid out, `claimExit`, `claimDue`, a lender's `claim` | paid out of `F`, `EXITDUE`, `DUE`, `OWED`: the reserve is not touched | - |
| K6 | lowers what is lent; takes the pot, then the reserve to its floor, never under | LossReserveFirst (family `loss`) |

**FINDING 1, INTEREST AT A POOL AT ITS BOUND (met by the stream, mended, a question).**
With (a) and C in, the stream's seed 2 (short, fast queue): after step 76, a taker's
`poke`, the pool held 1,010,860 base beside 10,862 lent: with every debt covered it would
stand at 999,998, 2 under its floor, and nobody was due. C4b had passed the step's interest
at the AVERAGE, whose reserve of base stood over the pool's. What follows (the same seed
with the new test planted off): the next poke's cover of the whole 10,862 raises 10,860,
the pool is at its floor and 3 atoms are left dry: the alarm.
BUILT, the smallest rule that keeps the line: C4b also asks
`R[t] + B >= SD[t] + j + floor[t]` at the pool as it stands (the engine's `interest_bound`,
the checker's `can_pay`); what it does not charge is forgone as C4b's is. NOT DECIDED BY THE
WORDS, shapes: (i) the tokens only, as built; (ii) C4b's whole test at the pool as it stands
too, as the slice asks it (then a price move against the weakest stops the token's interest
as well); (iii) nothing, and the line allows a clock step's interest (I8's old sentence):
then the last atoms of a whole cover are not there. CONSEQUENCE OF (i), said plainly: while
a pool stands exactly at its bound the token's interest is not charged, and a trade can put
it there (at the trade's own price; any sale of the token into the pool lifts it).

**FINDING 2, A COVER DOES NOT LOWER THE RESERVE AND WHAT IS LENT BY THE SAME AMOUNT (not
mended).** The ruling's "a cover's pool leg lowers `R[t]` and `SD[t]` together" holds but
for two things I8's checker already counted: the repayment of `r` lowers `SD` by M2's
`drop <= r` (the rest, under three atoms, goes to the FEE POT), and what a step raised over
the debt (K4's excess) is paid to the position. The smallest trace: seed 4 (short, fast
queue), step 72, a taker's `cover(max 2)`: before, 1,013,345 base beside 13,345 lent (the
bound exactly); the step raises 1,243 from the pool and what is lent falls by 1,242: after,
1,012,102 beside 12,103: the pool lacks ONE ATOM above its floor, nobody due. AS BUILT the
line allows, where it fails, 2 atoms and the excess for each cover step of the action over
what it lacked before (I8's own allowance, raised above the floor); interest is no longer
allowed. By reading, not by a stream: such atoms are met again only by the LAST cover of the
token, which would end dry by them (the alarm), unless somebody sold the token into the pool
in between; the pot holds exactly those atoms. Shapes: (i) as built, the allowance; (ii) a
cover's repayment rounding goes back to the reserve it came from and not to the pot (then
"together" is exact; it re-pins every vector with a rounded cover and the fee-pot figures);
(iii) the bounds of (a), the slice and C4b keep the pot's atoms as a margin. No stream of the
four flavours (6 seeds of 400 steps each) reaches a dry cover without a plant.

**THE COORDINATOR'S POINT 4, BY THE STREAM.** Floor-aware I16 at the pool as it stands does
NOT hold after every action as one test: it failed on TOKENS, never on price: (1) the
taker's step 79 before (a); (2) interest, finding 1 (2 atoms); (3) a cover's rounding,
finding 2 (1 atom). So the checker now asks the two halves by name: the tokens by the line
above (with its allowance), and `no_default_at(m, true)` reads THE PRICE ALONE (tokens
there, is her collateral enough at the pool's price). WITH (a), C and finding 1's rule, in
all four flavours (the play's short and finding B's long, default and fast queue; 6 seeds
of 400 steps; 5,592 accepted steps, 799 cover steps, every one sells): the price-alone test
holds after every accepted step, I16 at the average (floor-aware) holds, the line holds,
nothing is booked, no cover is dry. No taker made I16 fail by price alone in them. (b) is
not built.

**THE COORDINATOR'S POINT (1), `LOST`, BY THE STREAMS.** Does any play or stream still reach
a step where K6 books anything? In these streams: no (a booked loss fails the stream by
name, `a loss was booked`). In the vectors: the runner fails any step that books under
parameters that keep the tie (`held_as_written`), and all 230 pass; the vectors that do
book (`loss-`, `band-reserve-lent`, `hold-cannot-cover`) are the market made BY HAND with
the band off. With a plant: yes, each of the rules above planted off reaches a dry cover or
a booked loss. So nothing reachable books in what was run here (the long runs on the other
machines have not been run on this tree). THE STOPGAP, named as asked: LostUntold and
LostUnanswered are held by `a_loss_takes_the_pot_then_the_reserve_to_its_floor_then_lost`
alone, on A STATE SET BY HAND WHICH NO PLAY REACHES; `lost`, event 15's last figure and
`debt.lost` are kept as declared until the ruling.

**THE COORDINATOR'S POINT 5, THE SLICE'S OWN LIMIT.** It binds before I16's cut wherever the
limit is under about 100%: at the default 50% the slices stop where the reserve above its
floor is twice what is lent (the default route above). The plant SliceIgnoresDebtLimit is
pinned at a state a person reaches by actions, the vector `exit-queue-debt-limit` (its
owner's `setParams` to 1%): as built step 8 leaves 50,108,704,777 quote beside 501,087,027
lent; planted, I16's cut lets the slice go to 1,149,995,670 and K1c repays 38,688,360 of
what is lent; "no default" still holds, so the red is the vector's figures (the faults
table: caught, family `exit-queue`) and the typed pin in
`a_slice_keeps_what_is_lent_within_the_debt_limit`. The guard stays. The two typed tests
that expected the CHECKER's red from that plant alone now plant both of the slice's guards
(SliceIgnoresDebtLimit with SliceUnaskedI16): `the_vector_runner_holds_no_default` (K6 books
27,109,207 at step 10 of `lend-earn-pool-short`; before 27,110,818) and
`an_exit_slice_no_longer_leaves_a_position_short`; each guard alone keeps "no default"
there, asserted.

**THE COORDINATOR'S POINT 6.** `creation-limits` did not move because a base atom costs 100
quote atoms there and the quote floor's 0.2% is 4 quote atoms. NEW VECTOR
`creation-debt-limit-floor` (230 vectors now): dave sells base he borrows under a limit of
0.2%: 2,003,983 lent against 1,002,001,981 less the floor's 10,000; one atom more sold is
`over the debt limit`. DebtLimitOfReserve (family `creation`) and DebtLimitOff are caught
by it.

**Vectors re-pinned (eight; `ex-vec gen`).** One cause in all: the slice stops where the
debt limit of the reserve ABOVE ITS FLOOR holds, about 2,100 quote atoms sooner (the floor's
2,048 and the share's grain).
- `exit-queue-debt-limit` (the limit of 1%): step 8 leaves 50,108,704,777 (before
  50,108,702,776), alice's `claimExit` is paid 49,954,025,780 (before 49,954,027,781); step
  11 leaves 20,108,724,169 (before 20,108,722,168); her last claim 50,008,892,908 (before
  50,008,890,907). No cover moved.
- `lend-earn-pool-lent-out`, `exit-claim-pool-lent-out`, `due-claim-filled`,
  `due-lender-leaves`, `due-lender-leaves-all` (the lent-out market): alice's `claimExit` is
  paid 97,513,949,163 quote (before 97,513,951,263) and the reserve keeps the 2,100; the row
  is short 443,584,713 (before 443,586,813) in the first and 443,584,298 (before
  443,586,398) in the second. No cover moved.
- `lend-earn-pool-short`: the same claim (97,514,015,124, before 97,514,017,224); THE COVERS
  THAT MOVED: carol's poke at step 10 covers 8,332,256 for 736,092,857 (before 8,332,294 for
  736,095,368); dave's `claim` at step 11 covers 52,260 for 3,537,595 (before 52,261 for
  3,537,652).
- `due-cover-excess`: the same claim; and ITS SCRIPT IS RETUNED: with the row 2,101 fuller
  the excess of 99 was PAID and the vector had lost its subject. Dave's entry is 443,621,090
  (before 443,623,112): 3,617,379 base and 443,621,054 quote go in, the row is left 82 atoms
  (before 12), and the excess of 99 is owed as before.
K1c (b) re-pins no exit-queue vector: in none of them does a paying slice leave somebody
outside.

**Typed tests re-pinned (`tests/hand2.rs`), each with its reason at the place:**
`a_slice_keeps_what_is_lent_within_the_debt_limit` (the limit's edge; the limit-off pin);
`the_pool_row_short_of_interest`, `the_pool_row_short_of_a_leaver` (the 2,100);
`the_vector_runner_holds_no_default`, `an_exit_slice_no_longer_leaves_a_position_short`
(both guards planted); `a_level_whose_figures_would_not_fit_is_no_level_for_a_cover` and
`an_order_worse_than_the_pool_never_changes_a_cover` ((alpha): the whole debt);
`a_trade_leaves_the_pool_able_to_sell_what_is_lent` (commit (a)'s: the by-hand pool of
1,068,760 left her outside under (alpha); 1,080,000 now, the leg sells 16,240);
`an_emptied_pool_row_does_not_stop_the_market` and
`an_excess_that_does_not_fit_stays_in_the_reserve`: THEIR STATE IS MADE UNDER THE DEBT LIMIT
AS IT WAS READ BEFORE (DebtLimitOfReserve planted while `pool_row_scenario` runs, taken off
at its end): with the rules as built no entry amount leaves the row under the 51 atoms
their later steps need; every step the tests make on the state runs the rules as built.
The far tests' floor states (`short_at_the_line(fast)`, T5) are made the same way, under
`before_ruling_c()`: since the ruling no action reaches a pool at its floor beside debt.
NEW: `a_whole_exit_on_the_default_parameters_reaches_the_floor_only_with_nothing_lent`,
`an_exit_slice_stops_where_the_weakest_can_still_be_covered`,
`a_pool_left_under_its_floor_by_the_covers_puts_a_position_outside`,
`the_rate_is_at_its_limit_by_what_the_pool_can_sell`,
`a_whole_exit_beside_standing_debt_in_streams` (the four flavours; the twin: every action
is made in a copy with an outsider's far orders and must answer, transfer, cover and leave
the market the same: ruling B as a stream; red under the rules before in the short's
market, seed 1, step 8; in the long's market no seed of the six reaches such a step).

**Re-pinned in the other test files.** `tests/adv.rs`, `adv_cover_worst_price`, the eight
drains (the founder leaves beside the largest debt, 20 days of slices): the attackers' and
ann's figures move by a few hundred atoms (the slices are cut a little sooner); as many
cover steps, nothing booked, nothing unpaid; the figures of before are in the comment.
`tests/fuzz2.rs`, `the_streams_hold_no_default`: the four rows that plant a rule off moved
(the old rows are in the comment, as that file does it), and its first failure under the
rules before 21:00 is the same seed, flavour and step with erin owing 1,211,354 (before
1,194,295); THE ROW OF THE RULES AS THEY STAND DID NOT MOVE: [426, 255, 0, 0, 0, 0, 28, 1,
0, 246], nothing short, nothing booked in its 12 streams.

**Fault -> red.** SliceUnaskedI16: the stream (seed 1, long, fast: I16 or a loss), T4,
both-guards tests. LineFloorUnread: `a_pool_left_under_its_floor...`, T3. DebtLimitOfReserve:
`creation-debt-limit-floor`, the limit's typed pin, T3, `the_rate_is_at_its_limit...`.
ClockK1ChargedOnly: T4 (no cover follows the paying slice, she stays outside).
InterestPastSellable: the stream, seed 2. LegReadsWholeReserve: the stream, seed 1, by the
line.

### 19 Dec: the merge of claude/exchange at d3ae46d3e6: a paid order stands at its level's figure (rule 8's last line) under stage 2

The coordinator's order: ONE merge by hash, after (a) and ruling C. `d3ae46d3e6` is stage 1's
mend `de82d6a1bf` with the head `47f386a4ab` merged in and one docs-tool commit. Stage 1's
rules are taken AS ON THEIR SIDE; the stage 1 service, plugin and page are theirs and are not
touched here. The rule itself, the play that found the fault and the shapes not taken are in
`service/CONTRACT-NOTES.md` and in this file's section "Rule 8's last line".

**What met, and how each was resolved** (four files; everything else merged by itself):
- `src/model.rs`, rule 7b (`cancel_all`), four hunks. Their side had ported the answer
  `{cancelled, more}` and the bound of 64 to stage 1 (every order may leave); ours is the same
  rule with 7L in it (the lend orders' clock step, K1 before something is taken out, an order
  that is held, the interest and the due figure). OURS is kept whole; their sentence on
  stage 1 ("every order may leave, so it judges the first 32 and no further") is kept in the
  comment. With no lend order the two are the same statements in the same order.
- `src/check.rs`: both sides added the call of `cancelled_all` and the function itself, word
  for word. The call met beside our `entered_after_covers` (kept, both); the FUNCTION was
  merged in twice without a conflict (the build said so): one copy removed after comparing
  the two as text.
- `src/vector.rs`, the `me.orders` answer: theirs has no `taken`; ours names the kind by
  `kind_name` (LEND). Both: our kind, no `taken`.
- `CONTRACT-NOTES.md`: their section "Rule 8's last line" and all of stage 2's sections were
  added at the same place; both kept, theirs first.
Nothing under `packages/user/Ex` outside the model and the vectors met.

**What stage 2 had to change for it: nothing in its rules.** No stage 2 code read an
order's `taken` or its `acc0` (the lend order's own figures are `itaken`, `gacc0`; the exit
row's `taken[2]` is another thing and stays until its own piece). A lend order is paid its
stage 1 part by `settle` as any order, so it stands at its level's `acc` after a `claim`
too.

**The vectors** (`ex-vec gen`; 232 now: their two, `claim-past-u64-ask` and
`claim-past-u64-bid`).
- Stage 1's files: every one is byte for byte theirs but `place-refusals` (ours since stage 2
  has a kind 2: `bad kind` is asked with kind 3), `README.md` and `clock-functions.txt`
  (stage 2's own additions).
- Stage 2's files: 69 of 144 reprinted. 563 changed lines only lose the field (`orderChanged`
  has eleven fields; the `me.orders` query asks and answers no `taken`); 18 more also show an
  order's `acc0` at its level's `acc` after it was paid.
- ONE STAGE 2 VECTOR MOVED IN ITS AMOUNTS, by the rule's atom a payment:
  `due-claim-filled`: dave's second `claim` of the filled lend order 1 is paid 88,999,999
  base (before 89,000,000); the level's dust to the pool is 2 (before 1); the pool's fee pot
  of base ends at 90,308 (before 90,307) and dave's spot row at 10,000,089,999,998.

**Fault -> red.** `ClaimKeepsAcc0` (family `claim`) is theirs and is caught by the table on
the merged tree, by `tests/hand.rs` and by the stage 1 stream as on their side. Nothing was
added by the merge itself.

### 19 Dec: the floor leaves the average's reading (the coordinator's ruling on the play at the bound; reading (alpha) of ruling C turned over)

**The play** (found by the stage 2 service's builder in the model at 6a8cdcacec; reproduced
at 5a5bb3a220 before the mend, `tests/hand2.rs`, under the plant that keeps that reading). By
actions only, the far play's market (5,000,000 base and 500,000,000 quote, base floor
1,000,000, the fast queue): ann brings 3,000,000 quote and sells 10,400 base on margin (owes
10,411, holds 4,037,841 quote, 3.8 times her debt); the provider asks for all its shares; the
poke's slice stops at 1,020,822 base (the debt limit of what the pool can sell); tak buys
20,000 base and the leg ends at 1,010,411 = floor + what is lent, `stopped` 3 (shape (a)).
Thirty days on the average has caught up and `clock::ref_reserves` reads ONE ATOM UNDER the
pool's own reserves ((1010411, 102706316) -> [1010410, 102706315]). Under reading (alpha)
M3's `z = RR - SD` was then `floor - 1`: ann was OUTSIDE her line whatever she held, and the
next poke covered her WHOLE: 1,069,276 quote sold for the 10,411, fee 1,070, penalty 1,069,
reward 534 to the poker, the pool left at exactly its floor. Anybody could do that to every
borrower of a token for the price of moving a thin pool to the bound.

**The ruling** (COORDINATOR 2026-12-19, verbatim at M3 in actions-2.md). P1: a position is
covered only for a reason in ITS OWN collateral at the worst price. P2: whether the pool
holds the tokens is asked where the tokens are, at the pool as it stands, by the line, exact
to the atom. The mechanism he expected is CONFIRMED: nothing broke it.

**What is built.**
- `Line::inside` (M3) asks `z > 0` and `C * z^2 * PPM >= D * KR * FF`. The floor is not read.
  It is the one test behind M3, K3's least-cover search, M4 (b) and (c), K2 and K2a, L2, the
  leaver's cover test and C4b's test at the average: all of them follow.
- `Line::inside_at_pool`: the same with `z >= floor[t]`, for the ONE place the engine reads
  the line with the pool's reserves as they stand: the slice's own test there
  (`Model::slice_fits`; its test at the average is `inside`).
- C4b's tokens test (`interest_bound`: `R[t] + B >= SD[t] + j + floor[t]`), 9b's second
  bound (a), the slice's floors and its debt limit of `R - floor`, 9m (d): unchanged.
- The checker: I16 (`Owing::short`) reads `z > 0` and the price at both readings; its C4b
  (`can_pay`) reads `z > 0` at the average and keeps the tokens test at the pool as it
  stands; the line `sells_what_is_lent` is unchanged.
- `clock::ref_reserves` is not changed. No atom is added to any bound.

**The play is a vector and a typed test.** `line-pool-at-bound` (233 vectors; family `line`;
the provider keeps 100,000 of her 5,000,000 shares there, so that no planted fault takes a
reserve to nothing: with all her shares asked the plant SliceIgnoresFloor empties the pool
and the faults table itself stopped on the engine's `log2` of 0; the slice stops at the same
1,020,822). Carol, in ann's place, is covered by no poke: an hour on, thirty days on, ten
minutes after that; `cover` is `nothing to cover`. `tests/hand2.rs`,
`a_pool_at_its_bound_puts_nobody_outside`: the same with ann and all the shares, each poke
through the step check.
THE INTEREST IN THE PLAY, as F1 has it: the interest of 10,411 base is under an atom at the
hour's poke and at the thirty days' (carried); the atom that comes due at the third poke is
FORGONE by C4b's tokens test (`forgone` = 1 of base): the pool, exactly at its bound, could
not sell it. What is lent stays 10,411.

**Planted, each red on the vector and in the typed test.**
- LineFloorAtAverage (new, family `line`; reading (alpha) put back into M3 at the average):
  at the thirty days' poke ann is outside; the poke after it covers her whole, the figures
  above, pinned.
- LineFloorUnread, REWRITTEN (family `line`, before: none): the floor is not read where the
  engine asks for the tokens at the pool as it stands (C4b's tokens test; the slice's test
  there). The third poke charges the atom: 10,412 lent beside 10,411 the pool can sell; the
  step check names it (I7, which works C4b's bound again).
  What the floor in the slice's test guards BY ITSELF: nothing while the debt limit is 100%
  or less, since test (2), `SD * 1,000,000 <= debt_limit_ppm * (R' - floor)`, already keeps
  `R' - floor >= SD`. It binds where (2) is planted off: `a_whole_exit_on_the_default_
  parameters_...`, DebtLimitOfReserve alone: the slices stop with the pool 36,870 over its
  floor beside 36,870 owed (under (alpha): 36,871, the average an atom under the pool);
  with LineFloorUnread beside it the line fails by name at poke 4,521 (189 short).

**The far play of the morning still ends with nothing booked and no dry cover.** Its typed
tests pass as they stood but for the figures below; `a_whole_exit_beside_standing_debt_in_
streams` (four flavours, 6 seeds of 400 steps: the step check with the alarm, nothing
booked, I16 at the average and at the pool as it stands, the twin) passes; the default route
is unchanged to the atom (449 cover steps over 5,200 hourly pokes, the pool at its floor
only with nothing lent, ann left 70,276 quote). Nothing made the coordinator's STOP apply.

**What moved, with its figures.**
- VECTORS: none. (The eight vectors of ruling C moved for the slice's debt limit of the
  reserve above its floor, which stays; none had moved for (alpha).)
- THE D TEST (`a_level_whose_figures_would_not_fit_is_no_level_for_a_cover`): the cover's
  target beside the pool at its floor is 24,919 again (2,479,441 quote, fee 2,480, penalty
  2,479); under (alpha) it was all 63,760 (6,344,120, fee 6,345, penalty 6,344).
- `an_order_worse_than_the_pool_never_changes_a_cover`, its planted row (CoverPaysAnyLevel,
  the ask at 105): 30,304 bought for 3,181,920, she is left owing 33,456 against 3,726,377;
  under (alpha) 63,760 for 6,694,800. The rows as built did not move.
- `a_whole_exit_on_the_default_parameters_...`, the two planted rows named above.
- `a_whole_exit_beside_standing_debt_in_streams`: the plant InterestPastSellable is now met
  at seed 2, step 98, by I7 ("SD went from 10762 to 10763; interest 0": the checker works
  C4b's bound again); before, by the alarm of a dry cover at step 77: that cover was one
  (alpha) made due.
- `a_pool_left_under_its_floor_by_the_covers_puts_a_position_outside` (the test OF (alpha))
  is turned over: `the_floor_is_read_at_the_pool_as_it_stands_not_at_the_average`.
- `tests/adv.rs`, `tests/fuzz2.rs`, `tests/lend.rs`: no pin moved.

### For the service builder and the page builder: the list (declared shapes as run 5 leaves them)

No list under this name stood before 19 Dec (the notes said "for the service builder" rule by
rule); it is here, in the notes both builders read, so that a declared shape is found in one
place. Each line names where the contract states it; the contract's dated line decides.

1. **Event 8 has four fields from the first stage 2 package:**
   `clockChanged(market, slow: i64, time: u32, coverTurn: u8)` (the coordinator's answer of
   19 Dec; service-2.schema at event 8; actions-2.md section 5 and K1).
   - Service: `coverTurn` is stored on the market's stage 2 row (1 quote at `createMarket`,
     0 base); every cover step that covered moves it to the token it did not cover. Event 8 is
     sent when the clock stepped, when a cover step moved the average, AND when a cover step
     moved the turn. The clock query answers it as `Clock.coverTurn`.
   - Page: `market.clock.coverTurn` is taken from every event 8, never from a read made to
     repair the picture (live-2.md, section 3). The plugin's preview of an action's covers
     starts from it: the weakest position outside of the token whose turn it is, or of the
     other token if that one has nobody outside; after a step that covered, the other token.
2. Event 9 has nine fields: `lendChanged(market, side, m, x, generation, SL, SN, gacc, snapA)`
   (no thinning; actions-2.md section 5, service-2.schema at event 9 and at the level).
3. Event 18 `coversFirst(account, market, action, token, amount, order)`, `action` 1 to 5,
   and event 19 `coverShort(market, token, short, time)` are declared; the service builds
   neither K6 nor K5's cap and never sends event 15 (service-2.schema at events 18, 19).
4. `MarginParams`: `minPosition` is a field (after `protectWeakest`); `coverStepPpm` is not
   a field; `coversPerAction` is 1 to 8 (service-2.schema, the three dated lines there).
5. **Page: a token that cannot be borrowed in a market** (the coordinator's decision of
   19 Dec, at rule 21 in actions-2.md: nothing more in the rules, no refusal or notice of its
   own at `createMarket`). The rules say nothing but `position too small` to the borrow
   that tries. So the page says it beside the market, from two figures it already has, the
   pool's row of the token and `minPosition`: the token cannot be borrowed there when the
   pool holds only a few least positions of it (the debt limit is half the row), or when a
   block's band passes less than one least position through the pool (a borrow is sold or
   spent in the action that makes it, at least `minPosition` atoms at once).
6. **`enterInProportion` under stage 2, for the service** (actions-2.md at rule 4, the 19 Dec
   line "RULE 4c UNDER STAGE 2"; no declared shape changes).
   - Order: `no market`, `not this market's token`, `zero amount`; then the clock step and K1
     (always; `enterPool` makes them always too since the decision on the entries, item 12);
     then the figure from the
     rows they leave (`overflow`, `too much`); then rule 4's entry of the two amounts with no
     K1 of its own; then 4n.
   - The leg guard reads the ENTRY alone. Stage 1's guard reads "the action traded"; under
     stage 2 a cover step in the same action trades, and a guard left as it is refuses every
     entry that covers (`fault: leg`).
   - The figure is the market's own (reserve and fee pot of each token), not the pool's row at
     the token service: under stage 2 that row is less what is lent.
   - `EnterResult`: `sold`, `bought`, `fee`, `levels` 0 whatever the covers traded; `returned`
     {0, 0}; `paidIn` at most (amount, figure).
   - Transfers: the covers' first, then the entry's three; section 6 counts the covers' apart.
7. **`enterInProportion` under stage 2, for the page** (the same line, "WHAT A CALLER CAN DO").
   - `atMost` is a budget. The read's answer is exact for an entry only in the same transaction
     after a `poke` with nobody outside; otherwise the figure can move, and no parameter bounds
     it once a cover step comes between. Trade alone moves it by at most the band and the fee:
     5.2334% in a block at the defaults.
   - On `too much` nothing happened. Where somebody is outside owing the token the user gives,
     the same entry is refused again until that position is covered: send `cover` first, then
     read and enter.
   - The user who enters may be paid a cover reward in the same action (the entry's own
     covers); history should name it as such. `EnterResult` never shows the covers' trade.
   - An entry whose shares all net against the exit queue sends event 12 and no `poolChanged`:
     do not wait for one (live-2.md, the 19 Dec line).
8. **The model's planted faults are at 248 of 256** (`Faults([u128; 2])`, `Fault` is a `u8`):
   the next families need a wider set before they are planted.
9. **`built` holds LEND: 63** (19 Dec, found by the service's builder). `config { open built }`
   answers 63 and event 17 carries it; `setOpen(16)` and `setOpen(17)` are `missing part`.
   The vectors that place a lend order have no `config.built` and no `modelOnly` any more:
   a build that has 2e plays all of them. `open-bits-each` has two more steps at its end
   (`setOpen(63)`, `setOpen(47)`).
10. **An order's kind in `me { orders { kind } }`: `STANDARD`, `POST_ONLY`, `LEND`** (stage
   1's `enum OrderKind`, wire 0, 1, 2). The vectors with a lend order resting at their end
   say `LEND` (they said `POST_ONLY`). Page: a lend order is told from a post-only order by
   this field. (The planted faults are at 249 of 256 with `LendKindPostOnly`.)
11. **Stage 1's `place-refusals`, steps 4 and 5, send kind 3** (they sent 2): `bad side` and
   `bad kind` as before. Both services play the file as it is; a stop-gap that skipped
   step 5 can go.
12. **`enterPool` makes its clock step and K1 FIRST, whatever its amounts** (the coordinator's
   decision of 19 Dec, ONE RULE FOR BOTH ENTRIES: actions-2.md at rule 4, the line
   `COORDINATOR 2026-12-19, THE ENTRIES` and the line under it; no declared shape changes).
   - Service, what to add: in `enterPool`, the clock step and then K1 (by the turns; up to
     `coversPerAction` steps with the clock's; the sender's own position covered like any
     other; the reward to the sender) in EVERY case, not only before a conversion's legs: the
     same code as `enterInProportion`'s first half.
   - Service: whether the entry converts is read AFTER them, from the rows they leave (rule
     4's own test, `base * RY` against `quote * RX`, rows with the fee pot). For a conversion
     only, and with no second K1: K1b's cover ahead of the legs if a step is left of
     `coversPerAction`; K2's reading; K1a: while somebody is still outside the legs end before
     their first, and the entry is given the shares its two amounts pay for as they are, the
     rest returned (accepted; no `stopped` in `EnterResult`, no event 18).
   - Service: transfers and events: the clock step's and the covers' first, then the entry's.
     Stage 1's refusals of `enterPool` (`zero amount`, `insufficient funds`) stay where they
     were, after the clock step.
   - What a build with the rule before gets wrong: only an entry whose two amounts are EXACTLY
     in proportion on the rows the action finds (it made no cover there). An entry with an
     `inProportion` answer, rounded up, covered already.
   - Vectors to play: `cover-before-enter-exact` (one outside: the cover, then the conversion
     of what its move left over) and `cover-before-enter-exact-crowd` (three outside, two steps:
     two covers, then no leg and 185,855,584 quote returned), both new, both red for the rule
     before at the exact entry's step. `cover-before-enter`, `proportion-after-poke` and
     `proportion-after-poke-crowd` did not move.
   - Page: an entry with two amounts may pay its sender a cover reward and may convert a
     little although the amounts matched the read; where somebody is still outside after its
     covers, part of one amount comes back (`returned`) and nothing is traded. With `atLeast`
     at the shares of the exact amounts the entry can be `too few shares` again and again
     while its own cover moves the rows: send `cover` first, then read and enter.
   - The model's planted faults are at 251 of 256 (`EnterPoolNoCovers`, family `cover-before`;
     `CheckEntryRefusedQuiet`, planted in the step check).

13. **`cancelAll` answers `CancelAllResult { cancelled: u32, more: bool }` and reads the sender's
    first 64 orders of the market** (19 Dec; actions-2.md at 7L, service-2.schema's line of that
    date). A DECLARED SHAPE OF A STAGE 1 ACTION: it answered the count.
    - Service: read at most 65 entries of the index (owner, market, order id): judge the first 64
      in order, cancel what may leave, stop at 32; the 65th only says whether one is there. `more`
      = an order lies beyond the last one judged. Make the clock step and K1 only when an order of
      kind LEND is among the 64. `nothing done` only when nothing was cancelled, nothing stayed
      with event 18 and `more` is false; `{ 0, true }` is an accepted action. With stage 2 closed
      the same code answers `{ count, a 33rd order is there }`.
    - Page and plugin: `more` with `cancelled > 0`: send it again; `more` with `cancelled = 0`:
      the first 64 cannot leave now, offer `cancel` of single orders. The result is an object in
      the vectors (`"result": { "cancelled": 32, "more": true }`): five stage 1 files and three
      stage 2 files reprint it.
    - Vectors to play: `lend-leave-bound` (steps 141 to 147); stage 1's `cancel-all`. A build that
      reads on past the 64 is red at step 141 (order 66 goes) and at 145 (a clock step).
14. **K2a reads lendable shares: `SL > 0` of the generation the leg would take from** (19 Dec;
    actions-2.md at K2a). A generation whose lend row has `SL = 0` is an ordinary level to K2 and
    K2a: a `payBack`'s sale takes from it while somebody is outside. Service: test `SL > 0`, not
    the presence of the row. Vector: `payback-lend-level-ended`, step 26 (`stopped` 0, 432,394,171
    repaid; a build that tests the row answers `stopped` 2, 408,077,866).
15. **`pool is lent out` stays, and vectors reach it** (19 Dec; actions-2.md at 7L, 18b and the
    texts). Service: keep both tests: before a lend order's interest is paid (`claim`, `cancel`,
    `cancelAll`: the POOL row's balance of the token against the interest due, refusing the whole
    action) and in `claimExit` (the row's balance against each token's payment). Vectors:
    `lend-earn-pool-lent-out` (steps 15, 16, 17, 19 refused; 14 and 21 paid) and
    `exit-claim-pool-lent-out` (steps 15, 17 refused; 19 paid). Page: the text means "the pool
    cannot pay this yet; it can when borrowers have repaid"; a lender's `cancel` can be refused by
    it.
16. **The model's planted faults are at 254 of 256** (new: `CancelAllReadsOn`, `K2aByRow`,
    `ExitPoolUnchecked`).
17. **Page: a pool that is lent out shows a price and sells none of that token** (19 Dec;
    actions-2.md at 9b, the line of that date). While `debt.debt` of a token is at or over the
    pool's reserve of it, no pool leg of a trade pays that token out (9b's `R >= SD`): a taker
    is filled at the levels only, in `lend-earn-pool-lent-out` at dave's lend bid, a full 1%
    under the pool's price, and where no level stands a take is `nothing done`. The stop code
    is 3, the band's (no code of its own is built). Show the pool's depth on that side as
    none, from the two figures the page already has.
18. **Service: a cover step's excess is not tested against the POOL row today, and the rule
    that ends it is not built yet** (19 Dec; actions-2.md at K4 and the COORDINATOR line at 7L;
    above, "the POOL row emptied on purpose"). Do not build a test of your own for it: the
    coming piece adds the account's `due[2]`, the market's `DUE[t]` and `claimDue(market)`, and
    with them changes event 7, event 10, I1' and what `cancel`, `cancelAll` and `claim` of a
    lend order do when the row is short.

19. **THE DUE FIGURE (19 Dec; actions-2.md at section 2, I1' and I19, 7L, K4, 9m, rule 24,
    sections 5 and 6; service-2.schema's lines of that date; above, "the due figure"). It ends
    the stop of item 18: build it as written here, with no test of your own.** DECLARED SHAPES,
    every one an addition at the end:
    - Rows: the POSITION row gains `due: [u64; 2]` (base, quote); the market's stage 2 row gains
      per token `due: u64` (`DUE[t]`). A position row that holds a figure is kept although it
      holds and owes nothing else.
    - Action: `claimDue(market: u32)`, no result, no bit of `open`. `no market`; the clock step
      (with its covers); then per token the row pays `due[t]` whole POOL -> SPOT (data word
      `due`) or that token waits; `nothing to claim`; `pool is lent out`.
    - Events: 7 `debtChanged` gains `due: u64` last; 10 `positionChanged` gains `dueBase: u64`,
      `dueQuote: u64` last. Answers: `DebtPool.due`, `Position.due { base quote }`. No index,
      no table.
    - Service, the three places a figure rises: (1) `cancel`, `cancelAll` of a lend order: never
      `pool is lent out`; the interest is paid where the POOL row holds it whole, else
      `OWED -= i`, `DUE += i`, the owner's `due[t] += i`, `itaken += i`, no transfer. (2) `claim`
      of a lend order: stage 1's part always; the interest paid where the row holds it; else owed
      as in (1) when the claim removed the order, left on the order when the order stays;
      `pool is lent out` only when the claim would do nothing else. (3) A cover step's excess:
      after the step's level payments came in, sent POOL -> MARGIN where the row holds it
      (`held[t]` rises), else `DUE += excess`, the covered account's `due[t] += excess`, nothing
      sent, `held[t]` NOT raised. I1' counts `DUE`. `payBack`'s excess is not changed.
    - Service: A MARGIN TAKE'S BORROW ASKS THE ROW FIRST (9m step 3, the COORDINATOR line there):
      `balance(POOL, p) < b` is `pool is lent out`, tested BEFORE the borrow's transfer. A build
      that follows 9m's transfers without it meets the ledger's refusal there.
    - Page: `me.position.due` and `market.debt[t].due` come from events 10 and 7 alone
      (live-2.md, the line of that date). A figure is not part of the margin account's worth.
      Offer `claimDue` where a figure stands; `pool is lent out` means "the pool cannot pay this
      yet; it can when borrowers have repaid". A lender's `cancel` is no longer refused by it; a
      margin take can be.
    - Vectors to play: `due-lender-leaves` (15 accepted with 843,675,964 owed; 16, 18 refused;
      20 paid; 21, 22), `due-lender-leaves-all` (15), `due-claim-filled` (15, 17, 18, 20),
      `due-cover-excess` (23 the cover with 99 owed; 24 the take refused; 26; 28 paid 99).
      `lend-earn-pool-lent-out` changed (item 15's steps: the refused `claim` is 15, the
      repayments 16 and 18, the claims 17 and 19; its `cancel` and `cancelAll` steps are gone).
      100 other stage 2 files were reprinted for the new fields alone.
20. **The model answers `fault: row` where the ledger refuses a transfer that is not the
    sender's own payment** (19 Dec; above, "the audit"). It is the model's alarm, not a text of
    the contract: no vector prints it and no honest action reaches it. A service aborts in the
    token service's words in the same place; a test of the service that meets such an abort has
    found a row that ran short, never a refusal to pin.
21. **The model's planted faults are at 266 of 512** (the set holds 512 since 9564868f2d; new:
    the eleven of family `due` and `RowAlarmOff`).

22. **Service: the clock step never refuses for a figure that does not fit (C4c), and a cover
    step never refuses for its excess** (19 Dec; actions-2.md at C4, K4 and 7L, the lines of that
    date; above, "the clock step never refuses"). NO SHAPE CHANGES, no event.
    - C4: before charging a token's interest, test all four adds (`SD + I`, the pot `+ (I - IL)`,
      `OWED + IL`, `A` + its step). If one would pass its type, charge nothing of that token in
      this clock step and go on; never charge a part. Do not abort.
    - K4: an unpaid excess is added to `DUE[t]` and the account's `due[t]` only where both adds
      fit; where one does not, add the excess to the reserve `R[t]` instead and go on.
    - At a lend order's leaving the same adds may abort the action (`overflow`): the sender's own.
    - No play at a real supply reaches either (a figure within reach of 2^64 atoms); the model's
      step check fails a step that does, so a test of the service that meets one has found a
      state to report, not a branch to pin.
    - The model's planted faults are at 270 of 512 (new, held by typed tests on hand states:
      `ClockFigureUnchecked`, `InterestHalfCharged`, `ExcessFitUnasked`, `ExcessKeptDropped`).

23. **LEFT FOR THE NEXT BUILDER, FIRST: THE FAR-LEVEL PLAY** (19 Dec; above, the audit, "OPEN,
    TO BE PLAYED"). Not built and not played here. The question, the coordinator's words: "can
    anybody, by resting orders of their own (an ask whose r x p passes a u64 at a price a cover
    step may walk; a bid side likewise if a mirrored line exists; a generation brought near its
    accumulator's limit), make a cover step, K1/K1b's walk, or anything else inside the clock
    step answer `overflow`, so that the clock step is refused?" What is known is in the audit:
    stage 1's three facts (`placeLimit` checks the quote of a bid only; `rounding-grid-top`: an
    ask of 5 atoms at the top of the grid rests and a take that reaches it is `overflow`; no
    test holds the generation's accumulator) and what the cover's sale does with a level today
    (`src/debt.rs`, `sale`): a quote that does not fit counts as "the collateral cannot pay it"
    and ends the sale as OUT OF COLLATERAL (the branch that books a loss unless rule H held the
    step back): play that first; the accumulator, the generation's `due`, `unclaimed`, the pots
    and the sale's sums pass `overflow` up and refuse the step. The rule a finding there would
    fall under is C4c's: never a refusal inside the clock step or K1.
    A2c 2026-12-19 (run 5), later: **PLAYED, NOT MENDED** (above, "the far-level play"). For a
    build of the service today: (a) K6 is not built, so the far ask shows as rule H's branch:
    a position the trial cannot cover in full is left outside with event 19, and a level the
    collateral cannot pay ONE atom of makes the trial say so although the position is worth
    more than it owes (the model's test `under_the_service_rule_a_far_ask_is_a_false_shortfall`
    has the case); do not pin that event as right: the rule for such a level is with the
    coordinator. (b) A cover pays a level whatever price it names; the same. (c) One exit
    slice can leave a position that cannot be covered when a market's exit queue is fast
    (`exit_rate_ppm` 1,000,000, `exit_day` 600): under rule H that is a position left outside
    with event 19 and a market that takes no trade; the slice's rule is with the coordinator.
    (d) Stage 1: at the grid's top a take can leave an order whose earned figure does not fit
    a u64 (`claim` and `cancel` then abort for that order): a finding for stage 1's builder,
    with the coordinator; not pinned in this branch.
    A2c 2026-12-19 (run 5), later still: (a) and (b) ARE RULED AND BUILT IN THE MODEL: item 25.
25. **A COVER AND THE BOOK'S LEVELS** (the coordinator's rulings A, B and D of 19 Dec; the
    contract: actions-2.md at K4, the dated line "A COVER TAKES A LEVEL ONLY WHEN THE POOL'S
    LEG HAS REACHED ITS PRICE", and at K6; the model: `src/debt.rs`, `sale`, the level leg).
    No declared shape changes: no action, result, event or row. What a build of the service
    does in the sale of a COVER step (K1, K1b, K1c, `cover`, rule 16b's covers; NOT rule 9's
    takes and NOT `payBack`'s own sale, which keep their limits):
    - B: when the round's pool leg traded nothing, take the best level ONLY IF the pool's own
      price has reached it: a buy: buying one more base atom at the pool would leave the
      pool's price over the level's (TS's bound `quote_floor(X - 1, P) >= Y + dy` fails); a
      sell: the largest `dx` the pool takes before its price is under the bid's raises 0.
      Else the sale ENDS there (as on an empty book).
    - A: at a level so reached of which not one atom can be traded (what is left does not pay
      one atom with its fee; or all that can be sold raises under one quote atom): treat the
      book as EMPTY for the rest of this sale (the pool alone, then the end). Never mark the
      sale as out of collateral there. Out of collateral (K6's other arm; under rule H the
      trial's "cannot be covered in full") is only: what is left pays or sells for nothing AT
      THE POOL.
    - D: before a cover's fill at a level, test the adds the fill makes (the generation's
      accumulator, its `due`, `unclaimed`, the fee pot); if one would pass its type, the level
      is no level (as A). Do not abort. A taker's own take there still aborts (`overflow`).
    - UNDER RULE H TODAY, WITHOUT THESE, THE SERVICE SENDS A FALSE EVENT 19: a third party's
      ask far above the pool's price, met by a cover whose pool leg cannot sell, makes the
      trial read "the sale of all its collateral would not pay its debt" and event 19 says
      the position's WHOLE debt as the shortfall, for a position worth more than it owes
      (`under_the_service_rule_a_far_ask_says_no_shortfall`, its plant `LevelEndsCover`).
      With B that level is not looked at: no event.
    - THE ALARM is the model's (`More::dry`, the step check): a cover that was due and sold
      nothing because the pool can sell none of the token. It is not a text or an event of
      the service; a test of the service that meets such a step has found a state to report.
      Until the exit slice's rule (the coordinator's ruling C, the next piece) a provider's
      whole exit beside standing debt reaches it.
    - LATER, with ruling C (not built): the exit slice is cut to the largest after which I16
      still holds, and the reserve is read above its floor; its lines will stand at C5.
26. **A TRADE LEAVES THE POOL ABLE TO SELL WHAT IS LENT** (the coordinator's ruling of 19
    Dec, shape (a); CONTRACT-NOTES "a trade leaves the pool able to sell what is lent";
    actions-2.md, the dated lines of 19 Dec at I8 and at K6). FOR B2: 9b's second bound reads
    the reserve ABOVE ITS FLOOR: a pool leg of a take, of an `enterPool` conversion and of
    `payBack`'s sale that pays out token `t` ends where `R[t] - floor[t] = SD[t]` (before:
    where `R[t] = SD[t]`), wherever something of `t` is lent; floor: MINX for base, MINY for
    quote. The take ends there with `stopped = 3`, as today (a code of its own, 5, comes with
    the stop-code work). It is all of `SD[t]`, not the `debt_limit_ppm` part. A cover step's
    sale is not bounded by it. Vectors that pin it: `band-reserve-lent`, `hold-cannot-cover`,
    `loss-pot-then-reserve`, `loss-reaches-lost` (which now ends with `lost` 0).
27. **RULING C AND THE LINE** (19 Dec; the notes' section "ruling C"; the contract: C5, C3,
    C4b, K1c, M3 and I8's dated lines of 19 Dec in `actions-2.md`). For the service:
    (a) C5's slice is cut by `ok(n)`: both floors; `SD[t] * 1,000,000 <= debt_limit_ppm *
    (R'[t] - floor[t])`; C4b's test for the weakest of each token at the average and at the
    pool as it stands; all, nothing, or the largest by bisection (2 + 64 probes); W and the
    weakest read once before the search. (b) M3 and I16 ask `z >= floor[t]`. (c) ONE
    reading of the debt limit, the reserve above its floor: 9m (d), the slice, C3's "at its
    limit". (d) K1c follows a clock step whose slice paid as one that charged. (e) C4b also
    asks `R[t] + B >= SD[t] + j + floor[t]` at the pool as it stands (a question to the
    coordinator: finding 1). (f) the step check's line "the pool can sell what is lent".
    No declared shape changes: no row, event, answer or refusal text is added or removed.
    One vector more (`creation-debt-limit-floor`), eight re-pinned (the notes name them).
    RULED 19 Dec AND NOT YET BUILT (its own commit, after this one): `payBack`'s sale is
    bounded AFTER the repayment of the same step, as a cover's; only a part of the sale
    that is not repaid in that step stays bounded as a take's.

24. **LEFT FOR THE NEXT BUILDER, SECOND: STOP CODE 5** (the coordinator, 19 Dec: "YES, a stop
    code of its own (5, the pool has none of this token unlent) so a page can tell it from the
    band; `stopped` 3 keeps the band alone ... with its vector re-pinned (`band-reserve-lent` and
    whatever else answers 3 for this reason) and its plant (5 answered as 3)"). NOT BUILT: item
    17 above still describes what a build answers (3 for both bounds). What it takes, as read:
    the take's legs (`src/model.rs`, where `band_cut` is set for a buy and for a sell) and the
    repayment's sale (`src/debt.rs`, the two places that set `stopped = 3`) learn WHICH of 9b's
    two bounds ended the last pool leg: the leg the second bound allows by itself (a band with
    no reference reserves and the same `sd`) equals the leg that was made; `stopped2`
    (`src/stage2.rs`) then answers 5, and the break-even's rule about 3 (`EvenCodeFirst`) reads
    3 or 5; the streams' count of takes ended at the band counts both. NOT DECIDED BY THE WORDS:
    a leg both bounds end at the same atom (the reading prepared: 5, the lent reserve does not
    pass with time alone; shapes: 5; 3; a code for both), and 5's place among 1, 2 and 4 (the
    reading prepared: exactly 3's). A scratch script with these edits stands at
    `model/target/d4/edit_c.py` on the machine of this piece (not in git; NEVER RUN; its dry
    run found every anchor once on the tree of the due figure's commit): a start, not a
    finished piece: no vector was regenerated with it and nothing of it was compiled.

#### For the caller of enterInProportion (PSI-dev)

`atMost` is a budget, not a price guard: `enterInProportion` sells nothing and buys nothing at
any figure; it takes `amount` of the token you name and, of the other token, the pool's
proportion as it stands when the entry is made, never more than `atMost`, and what is not
needed never leaves your account. The figure can differ from an earlier `inProportion` read,
because the entry first makes the market's clock step and covers positions that are outside
their line (at most `coversPerAction` cover steps, 2 at the defaults), and both move the pool's
rows. With somebody outside there is NO BOUND OF USE on how far the figure moves between a
read and the entry: a cover step's trade is not bounded by the band. The read that is exact is
the one made after a `poke` or a `cover` of that market that leaves nobody outside, in the
same transaction: `poke`, then `inProportion`, then `enterInProportion` with `atMost` = the
answer. An entry can also refuse itself: where its own cover raises the figure over `atMost`
it is `too much`, nothing stands (the cover neither), and the same entry is refused again
until another action makes that cover; so on `too much` send `cover(market, max)` first, then
read and enter (a `poke` makes covers only as the market's first action at a block time, where
interest was due; `cover` itself is refused `nothing to cover` when nobody is outside, so send
it on `too much`, not blind). A caller that cannot poke first sizes its budget by what trade
alone can do while nobody is outside: within one block the figure rises by at most `(1 + s) /
(1 - s) * (1 + f)` over the read, with `s = speedPpm / 1,000,000` and `f = feePpm /
1,000,000`: 5.2334% at the default figures with a fee of 1,000 ppm; across N seconds by at
most that times `(1 + s)^(N / slowWindow)`, and times `1 + d * (e^(rho * N / 31,536,000) - 1)`
for interest (`d` = the lent part of the other token's row, at most `debtLimitPpm /
1,000,000`; `rho = rateCeilingPpm / 1,000,000`): 5.388% after 60 s and 7.756% after 600 s by
the band's part; neither formula covers a cover step that comes between. THE SAME HOLDS FOR
`enterPool` WITH TWO EXACT AMOUNTS since 19 Dec: it makes the same clock step and covers
first, so amounts that were exactly in proportion at the read are a small conversion after
them (a trade with its fee, which `atLeast` bounds), or, while somebody is still outside after
its covers, go in with no trade and the part that is over stays yours (`returned`); an
`atLeast` at the shares of the exact amounts can be `too few shares` again and again for the
same reason, and the remedy is the same: `poke` or `cover` first, then read and enter in the
same transaction.

**19 Dec, ON HOLD: each ruling of 19 Dec against r4 and the earlier models (by reading only;
NOT COMMITTED; nothing built).** The owner, at the coordinator's terminal: "wait a second, it
seems like you are reinventing the lending algorithm changing the rules from the design we
tested in python". On that word nothing of ruling (13) is built (neither the withdrawn nor the
replaced one), b (`payBack`'s bound and F2) is not started, no source is changed. The tree is
834bb12895 but for this section. Where a thing below was not read again, it says so.

WHAT "THE DESIGN WE TESTED" IS, AS FAR AS I CAN FIND.
- P: `c++/exchange-check/model.py` (c-a6, Python, 11 Dec, 748 lines; its
  `REPORT.md` beside it). It models REVISION 3 of the design note
  (`c++/notes/exchange-margin-lending-design.md`), the one before r4: every resting order
  lends, ratio levels, displacement paid by whoever causes it, redemption on 24 hours' notice;
  no averages, no speed limit, no lender's notice.
- R: psibase-ea's Rust host model, the checkout `exchange-model`, `packages/user/
  Exchange/margin-model/` (`src/model.rs`, `src/model/r4.rs`; report
  `app/notes/exchange-r4-model-report.md`, 12 Dec). r4 was "built and
  tested" in it; it is what this contract calls "the paper model". It was cross-checked against
  P at revision 3 (`app/notes/exchange-model-crosscheck.md`).
- I FOUND NO PYTHON MODEL OF r4. If the owner means one, I do not know where it is.
  (`c++/notes/tools/depth_chart.py` and `rate_chart.py` were not read; by name they draw
  charts.)
- READ: of P, `model.py` 84 to 662 and the top of its report; of R, `r4.rs` 104-182, 404-500,
  583-603 and `model.rs` 583-612, 726-790; r4 whole. NOT READ: P's `a_time` (its catch-up), R's
  borrow, lock, notice, redemption and gap cover, and the r4 report past its first table.

WHERE THIS MODEL ALREADY DIFFERED FROM r4, P AND R BEFORE THE RULINGS (1) TO (13).
1. THE POOL'S FLOOR. Not in r4, P or R. P's relay sells down to its last atom (`plan_buy`:
   `min(need, v - vt, v - 1)`), R's too (`buy_exact`: `vlim = 1` with no order). Here the pool
   keeps stage 1's least reserve (`debt::floor_of`: `MINX(bp)` of base, `MIN_Y` of quote;
   1,000,000 base in the plays). EVERY PLAY OF (12) AND (13) TURNS ON IT: in b4 the pool holds
   1,010,411 base with 11,411 lent (a pool thinned to 1% above its least size); by P's and R's
   own figure that is `z = R - SD = 999,000 > 0`, and a cover of the whole debt is 1.1% of the
   relay's reserve.
2. THE POOL LENDS ITS OWN TOKENS, AND EACH PART HAS ITS OWN ROW. r4 section 2: "Debt is not
   matched to particular orders. The relay is the lender of last resort." P has ONE balance for
   the whole exchange (`tokens(S) = free + collateral + orders + R + E - SD`) and counts debt
   as funded by the lendable orders FIRST (`charge`: `min(SD, lend(S, d))` is "order-funded"),
   the relay for the rest; nothing in it can ask whose tokens went out. Here a borrow is paid
   from the POOL row alone (I1'; `pool is lent out`); a lend order's tokens stay in its own row
   and are only counted. From that, before these rulings: 9b's second bound on a pool leg
   (`R[t] >= SD[t]`, "the reading before 19 Dec" in `LegReadsWholeReserve`), and on 19 Dec the
   owed figure with `claimDue`. None of the three is in r4, P or R. Where the contract first
   says that the pool lends its own tokens I did not look up again.
3. ONE `z` FOR TOKENS AND PRICE THERE, SEPARATE TOKENS TESTS HERE. P (`maint_fail`) and R
   (`bound_ratio`, `r4_failing_levels`) have ONE figure, `z = relay + B - SD` (R: the relay AT
   THE AVERAGE, `ref_reserve`): `z <= 0` fails, then `ratio * z^2 >= K * (1 + fee [+ penalty +
   margin])`. A lend order counted in `B` backs the debt as tokens AND as price in the same
   sum; that is r4 section 3 ("maintenance against all committed depth") and section 10 as R
   built them. This model's M3 is that form (the contract cites `model.rs:587-599`). The tokens
   tests at the pool AS IT STANDS (9b's second bound, C4b's tokens test, the slice's test, the
   checker's line) are this contract's own, from points 1 and 2.
4. `reaches` AND W's 32 LEVELS. `reaches` is R's `line_reaches` ("whether a level of collateral
   ratio `ratio` can pay an order at price `pt`, fee, penalty and margin on top"), there per
   RATIO LEVEL and over EVERY lend level of the book (no bound on the walk in
   `r4_failing_levels`), the level's own members' orders left out. Here it is per POSITION, by
   its own collateral and debt, over the first `edge_walk_max` = 32 lend levels. The 32 is this
   contract's: r4 section 10 asks "a bounded walk over levels; the worst walk measured" and
   names no figure. P counts by the WORST level's ratio only (`band_levels`), all levels, every
   order.
5. HOW A COVER BUYS. P (`plan_buy`, `buy_exact`) and R (`buy_exact`) buy an EXACT amount of the
   owed token, "relay and orders together, best price first": the relay to the best order's
   price, then that order, and on, from EVERY resting order; where the market cannot supply it
   the state is thrown away (P: `Insolvent`; R: "the market cannot supply the cover"). r4
   section 5: "one batch at one price for everything covered in the step, bought from the
   market including limit orders; no backlog ... Collateral goes to the committed orders at
   their own prices first." Here a cover is a SALE of one position's collateral in steps (K1's
   turns; the pressed `cover` with a reward to whoever presses, r4: the penalty "to relay
   equity"); before 19 Dec it took any level whatever its price, and a level it could pay
   nothing at ended it as out of collateral (`LevelEndsCover`, "the whole reading before 19
   Dec"). R's `buy_exact` asks no speed limit; whether a cover's pool leg here is held to the
   band I did not read again.
6. NO RATIO LEVELS, NO LEVEL CAPACITY, NO CATCH-UP IN VIRTUAL TIME. r4 sections 1, 3 and 4; R
   has all three (`ratio_of`, `level_cap`, `r4_gap_cover`). The contract's text names none
   (searched "ratio level", "level cap", "virtual time": no line). A position here is one
   account's collateral and debt (the owner, 18 Dec: no leverage presets). Interest that does
   not fit a clock step is forgone or carried (C4b, `accrue_max`); r4 section 4 and the note's
   0a.1 charge to the moment the worst reaches its line, cover it, and go on. How C4b compares
   with R's `r4_gap_cover` in figures: NOT READ.
7. THE EXIT QUEUE'S SETTINGS. r4: 5% of the shares per 24 hours, the slice after a gap bounded.
   Here `exitRatePpm` and `exitDay` are parameters, and the second play of (3), the play of
   (12), and b4 and b5 of (13) all set every share in ten minutes (1,000,000 ppm, 600 s). The
   coordinator's page says of (3): "At your 5% a day the covers kept up at every one of 7,000
   hourly steps."
8. A LOSS RULE EXISTED (K6: the pot, then the reserve, then LOST). r4 section 10, P and R: a
   cover that cannot be paid is a failed run. Taken back by the owner's answer of 18 Dec and
   ruling (9).
9. A NOTICED ORDER'S COUNT THINS over its notice (the contract's; measured against "r4's own
   notice" in `adv_notice_lump`). r4's sixth addition counts it whole until it leaves.
10. R's THREE CORRECTIONS, of which r4's sixth addition says they "are not yet accepted or
    refused by him", are in this contract: covers before the action that causes them (K1b),
    the margin tied to the speed limit (rule 21's tie); "a cover carries the average" I did not
    look up.
11. NOT BUILT of r4: section 6's no chase and surcharge (rule 29), support (rule 30),
    close-early (rule 31), server-side stops.

EACH RULING, ONE LINE. (1) to (13) are the numbers of `OWNER-2.md`; A, B, D are the rulings on
the far-level play, C the slice's; F1 and F2 the two findings of the streams ruled 20:30.
- (1) = A. A price at which a cover can buy nothing is no level: ADDS, to this model's
  cover-as-a-sale (point 5). P and R buy an exact amount and charge afterwards, so the case
  does not exist in them. No rule of r4 changes.
- D. A level whose figures would pass their type is no level for a cover: ADDS, for this
  model's bounded types. P's integers have no bound; R goes on to the order when the relay's
  figure would pass its type (`relay_dead`). No rule of r4 changes.
- (2) = B. A cover takes a resting order only when the pool's price has reached it; where the
  pool can sell no more the sale ends. The first half ONLY APPLIES P's and R's order (the relay
  to the order's price, then the order). The second half CHANGES r4 section 5 ("bought from the
  market including limit orders; no backlog"): P's relay never stops, and R goes on to the
  order when its relay cannot move. With the floor (point 1) this is what makes (13)'s empty
  cover.
- (3) = C. A leaver's slice is cut so that every debt can still be covered: CHANGES r4's third
  addition, where a slice is never cut for the borrowers' sake; the thinning makes covers due
  ("a cover caused by the pool thinning happens when its own slice makes it due"; R measured
  292 covers of about 10,000 in 3 days). It ADDS the leaver's wait.
- (4), with C. A cover a slice makes due follows in the same clock step: ONLY APPLIES that
  same line of r4.
- (5), with C. The debt limit is read against the reserve above the floor: CHANGES the base of
  r4 section 3's debt limit ("a fraction of what relay equity holds of it") by the floor.
- (6). A trade at the pool stops where `R[t] - floor[t] = SD[t]`: ADDS a bound on takers that
  r4, P and R do not have (r4 bounds a trade at the pool by the speed limit only). It is 9b's
  second bound of point 2 moved up by the floor.
- (7). A leaver's claim works out only what is still unclaimed: applies stage 1's convention;
  no rule of r4.
- (8). `payBack`'s own sale is not stopped by (6): an exception to (6). P's repayment pays from
  the borrower's free balance and r4's text has no rule for one made by selling collateral
  (this contract's rule 15). NOT BUILT (b, on hold).
- (9). The booked loss becomes an alarm only: ONLY APPLIES r4 section 10 and S2 (point 8).
- (10) = F1, shape (i). Interest is not charged past what the pool can sell: ADDS a second cap
  beside r4 section 4's ("never charged past what the worst level can pay"). P's cap has the
  same shape WITH the orders counted (`cap_growth`: `Z = R + B`, nothing charged when
  `Z <= SD`) and no floor; as built (C4b's tokens test `R + B >= SD + j + floor`) it follows P
  but for the floor. F1's shape (ii) and the attempt (c): not started.
- (11) = F2. A cover buys back exactly what is owed and the rounding stays in the reserve:
  brings this model's cover to what P and R have by construction (an exact purchase); the
  rounding goes to relay equity in both (`S.E`, `residual`), here to `R[t]`. It REPLACES this
  contract's own "the excess is paid back or stays owed". NOT BUILT (b, on hold).
- (12). The floor leaves the average's reading: TAKES BACK reading (alpha) of C, which had
  changed r4 section 5's trigger; after it M3 is R's test again (`z > 0` and the price, at the
  average). The floor stays in the tests at the pool as it stands. Built: 834bb12895.
- (13), WITHDRAWN (21:16). The cover goes on to the lender's order at the lender's price:
  would have APPLIED r4 section 5 and R's `buy_exact`. It failed here because a counted order
  can leave with the tokens unasked (L2, K2 and M3 ask the price; played: b4, v2, v3). In R one
  `z` asks both (point 3); how R's lock and notice keep an order there I did not read.
- (13), REPLACED (21:23). A lend order is never counted as tokens; `R[t] - floor[t] >= SD[t]`
  at every state: CHANGES r4 section 2 ("the relay is the lender of last resort"), section 3
  ("maintenance against all committed depth"), section 10 ("the committed orders and the
  relay at the average can buy all collateral at prices that repay all debt") and P's and R's
  one `z = relay + B - SD`. Under it a lend order backs no debt; it only holds the price. NOT
  BUILT: the edits were begun and taken out again, never compiled
  (`model/target/g6/ruling13-replaced-wip-NOT-BUILT.patch`). PREDICTED FROM I1', NOT PLAYED:
  under it the POOL row always holds every payment it owes, so `pool is lent out`, the owed
  figure and `claimDue` could be reached by no action.

WHAT I READ OUT OF THIS (mine, not a ruling). The empty cover of (13) needs three things that
r4, P and R do not have, together: the floor (point 1), a cover that ends where the pool stops
(ruling B's second half), and tests that ask tokens and price apart (point 3), in a market set
to pay every share in ten minutes (point 7). In P's and R's terms the same state is
`z = 999,000 > 0`: the cover buys the whole 11,411 from the relay, which has no floor, and the
lender's order far above is never needed. By reading, not by a run of either model.

**19 Dec, 22:25: BACK TO THE TESTED DESIGN, STEP 1: the port map (by reading; NOT COMMITTED; no
model code).** The owner, first-hand: "I believe R4 is the design that was tested"; "There is
no need for a minimum reserve because the math should always balance out"; "One position per
person"; the ratio is "implicitly ... total debt / total collatearl ... not a fixed multiple
you pick once". The reference is r4 and the model that tested it. `T/` below is
`packages/user/Exchange/margin-model/src/` of the tested model's checkout `exchange-model`, at
43d171db86 (read, never built or changed); plain names are this crate's `src/` at 5dc78b2d37.
READ of T: `params.rs` 96-507; `model.rs` 70-102, 244-396, 583-612, 706-790, 1254-1485,
1706-2262, 2300-2358, 2508-2539, 2797-2864; `model/r4.rs` 104-210, 356-654; `check.rs` 13-60
and its index. NOT READ: `route_dir`, `schedule`, `update_averages`, `nc_*` (the speed limit,
surcharge, no chase), `do_add_equity`, the `rq_*` queue, `gen.rs`, `sim.rs`, the tests, the two
redemption reports. Nothing was run.

THE PORT MAP.

| Rule of the shape | The tested model | This model: what holds it, or will | Of this model, what has no place in it |
|---|---|---|---|
| 1. Positions on the ladder | `Pos { level, units }` `T/model.rs:305`; `RatioLevel { units, locked, members, ratio }` `:286`; `Debt.levels`, `Debt.pos` `:310`; `join` `:1339`, `leave` `:1325`, `leave_keeping` `:1315`; `locked_at` `T/model/r4.rs:91`, `ratio_of` `:85`; `level_ok` `T/model.rs:1356` (`ratio_stride` 2 on the 1% grid); `max_ratio_levels` 32 ("position: ratio level cap" `:1345`); level capacity `level_cap` `T/model/r4.rs:195`, `cap_ok` `T/model.rs:1360`, `level_cap_ppm` 1,000,000; one debt a market ("the account owes the other token" `:1368`) | `Position { held, ds, .. }` (stage2.rs), `position_of` / `put_position_of` stage2.rs:1737, 1746; `rkey(collateral, ds)` debt.rs:120 is already the ladder's measure (collateral per debt share), `weakest` stage2.rs:345. WILL: a level record per market and token, the position's level | the line per position (`inside_position` debt.rs:365, `inside_less`, `inside_without`); `position_cap_ppm`, `protect_weakest` (no tested counterpart) |
| 2. No floor | `buy_exact` `T/model.rs:732` (`unwrap_or(1)` `:741`: down to 1 atom), `route` `:778` likewise; the only least-size rule is `min_equity_lock` 1,000 SHARES locked at genesis (`T/params.rs`, "so the relay never empties") | nothing to add | `floor_of` debt.rs:45, `sellable` :40, `Line.floor`, `inside_at_pool` :213, the floor in `band2` stage2.rs:1147, `slice_fits` debt.rs:489, `creation` :622, `limit_fits_less` :436, `clock_step`'s `can_sell` stage2.rs:1260, `can_pay` check2.rs:572; plants `LineFloorUnread`, `LineFloorAtAverage`, `SliceIgnoresFloor`, `DebtLimitOfReserve`, `LegReadsWholeReserve`; vector `line-pool-at-bound` |
| 3. The one test | `bound_ratio` `T/model.rs:587` (`z <= 0` fails; `shares * ratio * z^2 * PPM >= k * fee_factor * sd`); `fee_factor` `:597` = 1,000,000 + fee 1,000 + penalty 1,000 + margin 55,000; creation `creation_ok` `:601` (`z = res[d] - sd`, the pool alone, at SPOT); maintenance `r4_failing_levels` `T/model/r4.rs:135` (`ref_reserve(d) - sd` plus every lend level the level's ratio reaches, `line_reaches` `:124`, the level's own members' orders left out); `ref_reserve` `:108`, `TriggerRef::AverageWithCovers`. The walk's bound is the book's: `max_price_levels` 64 a side ("post: price level cap" `T/model.rs:1269`) | `Line` debt.rs:142 (`reaches` :172, `inside` :188), `Model::line` :256, `walk_w` :285, `creation` :622, `clock::ref_reserves`; the checker's `no_default_at` check2.rs:131 | `sells_what_is_lent` check2.rs:218; C4b's tokens test in `interest_bound` debt.rs:1504; `inside_at_pool`; 9b's second bound; `creation_margin_ppm` 1,250,000 (T has no such figure: the level's own ratio is the collateral); `edge_walk_max` 32 (T: every lend level, at most 64) |
| 4. Covers before the action, one batch | `apply_r4` `T/model/r4.rs:604` (the time step, then) `r4_covers` `:519`: the action is tried on a copy, the levels failing after it are covered FIRST from the state as it stood, least cover by `least_fraction` `T/model.rs:2515` (bisection over `DEN` = 2^20, at most 21 trials), `r4_least` `T/model/r4.rs:507` (never under `min_order`), `r4_cover_frac` `:498`, `r4_cover_part` `:406`; else whole levels `cover` `T/model.rs:2196`, `detach` `:2205`, `settle` `:2229` (both tokens' covers crossed at the opening spot, `buy_exact`, the taker fee on top, the penalty to `Market.penalty`, "relay equity's, outside the curve"); at most `2 * max_ratio_levels + 8` = 72 rounds; a cover carries the average (`nc_note`) | `k1b` debt.rs:1181, `cover_one` :1001, `cover_step` :2271, `least_cover` :2148, `sale` :1714; the cover carries the average already (debt.rs:2325, D28) | the steps (`cover_step_ppm`, `covers_per_action`, `cover_max`, `cover_levels_max`), the turn between tokens (`cover_one`), the pressed `Cover` action and `cover_reward_ppm` (T has no such action: a `Poke` carries the time step, and nobody is paid for a cover), `lose` debt.rs:2557 (K6), rulings (1), (2), D as code (`CoverPaysAnyLevel`, `LevelEndsCover`, `LevelFigureUnasked`, `DryCoverUnsaid`) |
| 5. Interest and the rate | `step` `T/model.rs:2115`: `update_averages`, then `catch_up_gap` `:1970` (the first second at which a level fails with the interest to then, by bisection, `triggered` `:1943`; `accrue` to that second; `r4_gap_cover` `T/model/r4.rs:558`: the least cover that holds to the END of the gap, else the whole level; on with what is left of the gap), then `rate_steps` `:1901` (`rate_step` `:1861`, `catch_up_at` `:1885`, `max_catchup_steps` 512, utilisation against the pool alone `:1898`, at the debt limit a largest step up each period). `accrue` `:2030`: no cap on the seconds; 25% to the pool's owners; the lenders' part `r4_lenders` `T/model/r4.rs:583` to `claims` | `clock_step` stage2.rs:1245, `debt::interest` debt.rs:10, `rate_step` :57, `rate_after` :83, `lenders_part` :22, `lend::c6` lend.rs:347, `threshold` :181 | `accrue_max` 3,600 and the carried figure, the forgone figure, `interest_bound` debt.rs:1504 (C4b, both its halves as built), plants `InterestPastSellable`, `InterestWholeGap`'s reading |
| 6. Leaving the pool | `slice_due` `T/model.rs:1469` (`redeem_limit_ppm` 50,000 of ALL shares per `redeem_day` 86,400, `redeem_slice` 1 s, `redeem_gap_cap` 600, the fraction carried); `pool_payout` `:1758`, NOT cut (`limit_cuts_redemption: false`, `redeem_keeps_creation: false`); it runs as the `after` of `r4_covers` inside `step` (`:2178`), so that step's covers come first; `CancelRedeem` allowed (`redeem_cancel: true`), a deposit nets (`deposit_nets: true`) | `slice` stage2.rs:1483, `exit2` :2163, `claim_exit` :2349, `exit_slice` debt.rs:1474 | `slice_cut` debt.rs:455, `slice_fits` :489, `exit_leaves` :1373's wait, the leaver's-wait trial; `exit_rate_ppm` and `exit_day` as market settings |
| 7. Lenders | `PostLend` (`r4_post` `T/model/r4.rs:358`), `Move` (`:374`); the LOCK: a cancel or a move away is refused when any level fails after it (`apply_r4` `:604`, refused at `:612` and `:619`); `r4_edge` `:159`; interest to `claims`, taken by `ClaimInterest` `T/model.rs:2758`. THE TESTED MODEL HAS NO NOTICE (r4's sixth and ninth additions were written after its verdict) | lend.rs (`lend_index` :148, `free_order` :229, `notice2` :690, `notice_ended` :258), `inside_without` debt.rs:374, `leaving_covers` :1276 | nothing named. SILENT in T: what happens at a notice's end (below) |
| 8. Gone | | | ruling (3) `slice_cut`; (4) the cover after every clock step (`ClockK1ChargedOnly`'s rule); (5) `sellable`; (6) `band2`'s bound above the floor; (10) `interest_bound`; (12)'s `inside_at_pool`; "a repayment never weakens" (`Own` debt.rs:736, `never_weaker` check2.rs:445); the turns; `Position.due`, `claim_due` stage2.rs:1783, `row_pays2` lend.rs:590, `owe_interest2` :619 (see b) |

A AND B IN THE TESTED LOOP (`T/model/r4.rs:519-556`). B holds: the levels covered first are
every level that fails after the action and existed before it, the sender's own included
(`:525-530`); nothing leaves the sender out. A holds in this sense: an action is kept only
from a trial in which no level fails (`:531-537`), so no trade that takes a lend order ends
with a borrower past the line. TWO PLACES WHERE IT IS NOT BY CONSTRUCTION: after the 72nd
round the action is run with no further test (`:554`); and the whole-level cover "is never
refused" (`:552`) but writes off what the market could not supply (`T/model.rs:2259-2262`,
`loss`), which only the checker names.

a. `Borrow { level }` AND `SetLevel` WHEN THE PERSON STATES AMOUNTS ONLY.
- In T a position is `(level, units)` and nothing else. Its collateral is not a figure of its
  own: it is `locked_at(units, level)`, taken from the wallet at `join` and given back whole
  at `leave`. `Borrow` (`T/model.rs:1363`): the old position leaves, the whole position joins
  the level named with the old and the new units, the borrowed amount goes to the WALLET,
  free. `SetLevel` (`:1394`): leave and join with the same units; downward is a withdrawal and
  asks `creation_ok` and the capacity; upward is always allowed. `Repay` (`:1417`) pays from
  the wallet and joins the SAME level with fewer units.
- A position is filed again only by its owner's `Borrow`, `SetLevel`, `Repay`, or stays in a
  level whose ratio a least cover raised (`RatioLevel.ratio`, `T/model/r4.rs:471`). Interest
  and the price never file anybody again: units and collateral per unit do not change.
- With amounts (collateral `C`, units `n`) the level at or under `C / n` locks no more than
  `C`. CHOICES THE TESTED MODEL DOES NOT MAKE (named, not made):
  1. What becomes of `C - locked` (under one level's step, 2.01% of the lock). T has only the
     free wallet for it. Here the margin balance is all collateral (`Position.held`).
  2. Events that change `C` or `n` here and do not exist in T: a resting margin order filled
     by a stranger's take, `toMargin` and `toSpot`, a margin take that borrows and sells in
     one action. In T every filing is the owner's own action or a cover.
  3. The two refusals that name a level: the 33rd occupied level of a side (`:1345`) and "the
     level is at its capacity, pick a higher one" (`:1389`). What they become when nobody
     picks.
  4. Where the borrowed tokens are. T: in the free wallet, and the line counts only the
     level's lock. Here they stay in the margin row.
  5. T refuses a borrow of one token while the account owes the other (`:1368`). `Position`
     here has a debt figure for each token (`ds: [u128; 2]`); I found no line that refuses
     owing both (not searched beyond stage2.rs and debt.rs).

b. THE STATE THE OWED FIGURE, `claimDue` AND `pool is lent out` WERE BUILT FOR.
- T has ONE holding per token for the whole market: `Market.cash` (`T/model.rs:359`, "Tokens
  the contract holds"). A lend order's funds go into it at `do_post` (`:1285-1286`) and are
  named `orders` on the balance sheet (`T/check.rs:29-32`). A borrow is paid out of it
  (`:1380-1381`). "Orders lend first, the relay the remainder" (`:2041`).
- A lender who is FILLED is paid at once from what the taker or the cover paid (`fill_level`
  `:711-726`). A lender who LEAVES is refunded from `cash` (`do_cancel` `:1291`), and refused
  by the lock if a level then fails. A lender's INTEREST is never paid inside another action:
  it is always a figure, `claims[acct][token]` (`:2098`), taken by its own action
  `ClaimInterest` (`:2758`).
- So T cannot reach "the row that should pay is empty" as a row: there are no rows. Its
  nearest lines are the checker's, asserted after every action of every stream:
  `cash-not-negative` (`T/check.rs:16`) and `relay-holding`, `res + min(sd, orders) >= sd`
  (`:36`, EVERY resting order of the token counted at its size, no price). With the balance
  sheet those two give `cash >= locked + claims + ...`, so a claim, a refund the lock allows
  and a fill are payable.
- THE DIFFERENCE IS CUSTODY. Tested: one holding per token per market, the pool's, the
  orders', the collateral and the unclaimed interest all in it. Here: the POOL row, order
  rows and margin rows apart (I1'), and what is lent leaves the POOL row only. The owed
  figure and `pool is lent out` exist because of that split.
- SILENT in T: no RULE asks `res + orders >= sd`; only the checker does. Whether it follows
  from the one test at the average while spot is at the speed limit's 5% from it, I did not
  derive and did not run. The report says S1 held in its streams.

c. NUMBERS OF `Params::r4()` (`T/params.rs:402`, over `daily()` `:425`) THAT DIFFER FROM
   actions-2.md's TABLE P. Tested first, the table second.
- speed limit: `speed_ppm` 50,000 / 25,000 (run 4's row; the first row still says 50,000).
- no chase: `nochase_window` 600 / 0. Surcharge: on (`dir.mode = R4`, `cap_ppm` 30,000,
  `steps_per_dev` 4, `start_steps` 4, `growth_milli` 1,000, `fast_window` 300, `vol_window`
  3,600, `vol_sample` 300, `vol_horizon` 3,600, `vol_floor_ppm` 2,500, `vol_twap` true) /
  `surcharge_cap_ppm` 0.
- creation: no figure (the same test against the pool alone, at the level's own ratio) /
  `creation_margin_ppm` 1,250,000.
- interest of one step: the whole gap / `accrue_max` 3,600.
- least sizes: `min_order`, `min_borrow`, `min_trade` 10,000 atoms each / `min_debt_ppm` 100
  and `min_lend_ppm` 1,000 of the reserve, `min_position` 10,000 atoms.
- ladder: `ratio_stride` 2, `max_ratio_levels` 32, `level_cap_ppm` 1,000,000 (not cumulative)
  / none; `position_cap_ppm` 0, `protect_weakest` false.
- walks: `max_price_levels` 64 a side / `edge_walk_max` 32, `earn_step` 4.
- covers: one batch, `min_cover` true, nobody paid / `cover_step_ppm` 100,000,
  `covers_per_action` 2, `cover_max` 8, `cover_levels_max` 8, `cover_reward_ppm` 500,000.
- leaving: `redeem_limit_ppm` 50,000, `redeem_day` 86,400, `redeem_gap_cap` 600,
  `redeem_slice` 1, fixed / the same three as defaults, but settings of a market (rule 21
  takes up to 1,000,000 ppm and a day of 1 s); `exit_generations_max` 8.
- lender leaving: the lock, no figure / `notice_secs` 86,400.
- debt limit: 500,000 of `res[d]`, order-funded debt counted (`limit_counts_order_debt`) /
  500,000 of the reserve above its floor.
- taker fee: `taker_fee_ppm` 1,000 / the market's own, set at creation.
- least pool: `min_equity_lock` 1,000 shares / stage 1's `MINX`, `MIN_Y`.
- an amount: at most 2^40 - 1 (`MAX`) / a u64.
- THE SAME in both: `slow_window` 600; `util_target_ppm` 105,573; `rate_period` 3,600;
  `rate_gain_ppm` 125,000; the largest step 50,000 (one figure there, up and down here); rate
  floor, ceiling, start 5,000, 5,000,000, 50,000 a year; 512 rate steps; `equity_cut_ppm`
  250,000; `penalty_ppm` 1,000; margin 55,000 (1,055,000 here; how the fee and the penalty
  enter the line here I did not compare with `fee_factor`).

d. THE SAME STREAM THROUGH BOTH, THE TESTED MODEL AS THE JUDGE.
- It can be built unchanged: its `Cargo.toml` has no dependencies and its own `[workspace]`,
  so a harness crate of ours can take it by path, offline, into a target folder of ours. Its
  entry is `Market::genesis` (`T/model.rs:398`) and `apply(&Action)` (`:2797`); it says what
  happened in `events` (`Event::Batch`: levels, sold, bought, from the pool, from orders, fee,
  the part covered) and `check::invariants` judges the state.
- MAPS: time (`NewBlock { dt }`, a block is a second) and `Poke`; entering and leaving the
  pool (`AddEquity`, `RequestRedeem`, `CancelRedeem`, `ClaimRedeemed`); orders (`Post`,
  `PostLend`, `Cancel`, `Move`); a take (`Trade { sell, amount, min_out }`); `Repay { ppm }`;
  `ClaimInterest`.
- DOES NOT MAP WITHOUT A RULE OF TRANSLATION: every margin action (T's `Borrow { level }` and
  `SetLevel` against `toMargin`, `toSpot` and margin orders here: the choices of a); the grid
  (T: a table of ticks, coarser with distance from the average, checked at placement; here
  one grid everywhere); a lender's leaving (lock there, notice here); a filled order (paid at
  once there, claimed here: compare after the claims); fees (T keeps fee, surcharge and
  penalty outside the curve; here stage 1's pot; no surcharge or no chase here); units (T:
  amounts to 2^40, debt in 2^-32 of an atom, the rate per second at 2^64; here atoms and ppm
  a year), so figures agree to a stated number of atoms, not bit for bit.
- NO TESTED ACTION for: the pressed `cover`, `claimDue`, `giveNotice`, `endNotice`,
  `setParams`, `payBack` by a sale, entering with one token or in proportion.
- WHAT CAN BE COMPARED: who is covered, how much debt, the batch's sold and bought (its
  price), the pool's reserves, and each account's total per token (there wallet + orders +
  lock + claims; here its rows).
- COST, in parts: a harness crate; a translator from this model's steps to T's actions; a
  comparer with the dust allowance. BEFORE the port only streams with NO borrow compare (pool,
  orders, takes, leaving), and they differ by grid, fee and rounding alone. A margin step
  translates only once the choices of a are made. I give no time for it: nothing was built.

e. WHAT OF THE TESTED DESIGN `ex` CANNOT HOLD AS IT IS, each with the reason.
1. THE COST OF AN ACTION. `r4_covers` copies the whole market and replays the action: up to
   72 rounds, each a bisection of up to 21 trials, each trial a batch cover and the action.
   `catch_up_gap` bisects on the gap's seconds, each probe reading every ratio level against
   every lend level (32 x 64), for up to `4 * 32 + 8` = 136 rounds, each with its own
   21-trial least cover that accrues to the gap's end. A service pays for each read.
2. A COVER TOUCHES EVERY MEMBER. `detach`, `settle` and `r4_cover_part` loop over a level's
   members (`T/model.rs:2221`, `T/model/r4.rs:429`): each one's units and lock are
   rewritten and each one's surplus paid in that action. T has no bound on the members of a
   level. Likewise `fill_level` pays every maker at once (`:716-720`); stage 1 already has
   the claim for that.
3. ONE HOLDING AGAINST ROWS (b). "Orders lend first" needs a lend order's tokens to reach the
   borrower. With each person's funds in that person's own row, a batch that sells a level's
   collateral takes from every member's row.
4. THE BORROWED TOKENS (a.4): free in the wallet there.
5. THE BOOK'S BOUND: T refuses a 65th price level a side, and every walk is bounded by that.
   Here the book's bound is the service's `max_levels` and the line reads 32.
6. ONE MARKET, ONE CLOCK: T's time step is the first action of a block for its one market.
7. AMOUNTS to 2^40 there.
8. THE NOTICE: not in T at all. SILENT, the play: a lender's order is counted for a level; he
   gives notice; 24 hours pass and nobody acts for the borrower. r4:256-257 proposes "the
   positions that still need the order are covered by section 5 (weakest first, minimum
   cover)" and marks it "NOT decided".

## 19 Dec, 22:45: READINGS NOTED AFTER STEP 1 (nothing of these is built)

The coordinator's message after step 1, kept as it was given. "READINGS THAT ARE NOT MINE TO
CHOOSE (they follow from r4's text and the owner's first-hand words; note them, build nothing
yet)":

- COORDINATOR, a.1: "the margin balance of the token that is not owed is the collateral ("the
  funds in the margin account are collateral"; "your margin ratio should be your debt /
  collateral"); the position is filed on the level at or below what it really has; what lies
  above the level's ratio stays the person's and is not counted."
- COORDINATOR, a.3: "a full level takes no new debt (r4 section 3): the borrow is refused,
  saying what the next level up needs."
- COORDINATOR, a.4: "the borrowed token in the margin row is not collateral there either; it
  leaves to spot "so long as maintenance margin invariants are not violated" (owner, 18 Dec),
  which for an uncounted token is always."
- COORDINATOR, a.5: "one debt per market (r4 section 1; model.rs:1368): owing both tokens is
  refused."
- COORDINATOR, b: "the tested custody is ONE holding per market and token. In `ex` the
  market's own rows together are that holding: what the market owes is paid from them in a
  fixed order and never waits; `owed`, `claimDue` and "pool is lent out" go. The two checker
  lines (cash never negative; reserve plus resting orders at least the debt) stay checker
  lines: a stream that breaks one is a failed test and goes to the owner with its play."
- COORDINATOR, e.8: "the notice is the owner's (sixth and ninth additions), tested by nobody;
  what happens at its end is r4:256-257 as written (those who still need the order are covered
  by section 5, weakest first, least cover), marked "designed, not tested" wherever it is
  said."
- COORDINATOR, c: "where table P differs from `Params::r4()` and the owner did not set P's
  value himself, the tested number is the default."
- COORDINATOR: "The three corrections of the tested model (a cover carries the average; covers
  before the action that causes them; the margin 1.1 times the speed limit) are part of what
  was tested and are taken with it. The round bound (your "after the 72nd round the action
  runs untested") and the write-off line (model.rs:2259-2262) are NOT taken silently: a stream
  that reaches either is a failed test."

WAITING AT THE OWNER (the coordinator's words): a level closed in one batch at one price needs
its members' collateral in one hand at that moment; the custody words of 18 Dec keep margin
funds in each person's own one-way row. "Either collateral that stands behind a loan is held
per level in the exchange's hands (the tested shape whole), or it stays in each person's row
and covers go person by person with a waiting line." Neither is built until he answers.

A THIRD WAY, asked for and answered: none that needs no new rule.
- Left in the members' rows and moved at the close: as many moves as the level has members.
  Not bounded work.
- Left in the members' rows and moved later, the close written as one line (price and cost
  per unit of the level): until the rows are emptied the market's rows are short by what is
  still in them. The play: a level of 1,000 members is closed against a resting sell order for
  1,200,000,000 quote atoms; the maker claims in the next block; the level's row holds only
  what the rows emptied so far have brought. That is the waiting line again.
- The one shape that meets all three conditions: a level takes at most a small fixed number
  of members (say 16), so a close is at most 16 moves at one price and nothing is owed after
  it. r4 limits a level by its debt (section 3), not by heads: this would be a NEW rule, and
  it refuses borrowers or spreads them over more levels. Noted, not proposed.

WHICH OF TABLE P'S DIFFERING VALUES ARE THE OWNER'S OWN, by P's own Source column
(`actions-2.md`, table P) and the 18 Dec words:
- The owner's: `notice_secs` 86,400 ([owner r4:L330]; T has a lock and no notice). The
  market's fee is set when the market is created (owner, 18 Dec; T has one `taker_fee_ppm` of
  1,000 for all). The two the coordinator names: 5% a day of leaving (T's `redeem_limit_ppm`
  is the same 50,000, so no difference in the number), stops by the client.
- `equity_cut_ppm` 250,000 is the owner's ([owner r4:L31]) and is the same in T.
- NOT the owner's, so the tested number becomes the default: `speed_ppm` 25,000 (COORDINATOR
  2026-12-18 (ii); T 50,000); the surcharge and the no-chase window switched off (D4, D7b; T:
  cap 30,000, window 600); `accrue_max` 3,600 (D22; T charges the whole gap in virtual time);
  `creation_margin_ppm` 1,250,000 (D1; T has no such figure, the level is the ratio);
  `cover_step_ppm`, `covers_per_action`, `cover_max`, `cover_levels_max`, `cover_reward_ppm`
  (D6, D21; T covers a level whole in one batch, penalty to the pool's owners);
  `edge_walk_max` 32 (D3; T 64 levels a side); `min_debt_ppm`, `min_lend_ppm` (D20; T: 10,000
  atoms); `exit_generations_max` 8 (rule 18 (g); T has no generations: every waiting request
  is filled by the same part in each payout, `redeem_fifo` false); `position_cap_ppm`,
  `protect_weakest` (D7a, D25; both off here, absent in T). `exit_gap_cap` 600 (D9) is the
  same number as T's `redeem_gap_cap`.

## 19 Dec, 23:05: THE JUDGE: streams with no borrow through this model and the tested one

`model/judge/judge.rs`. One stream of actions (in this model's terms) goes through this model
and through the tested model T (`Params::r4()`, taken by path, unchanged; nothing is written
into its folder), and after every step every balance and every fill of the two are compared.
It is in no manifest of the repo: it is built from a scratch manifest under `model/target/`
whose text is at the top of the file. A stream holds time, pokes, takes, resting orders, lend
orders, cancels, pool entry and exit. NO BORROW. Each mapping (people, tokens, time, the price
grid, orders, takes, makers' payment, shares, the fee pots) is written at the top of the file
and at the function that makes it.

WHAT AGREES TO THE ATOM (pool of 1,000,000,000 base and 150,000,000,000 quote, fee 0.1%):
- one take from equal pools, 48 sizes from 10,000 to 1,000,000 base atoms, buys and sells:
  what moves, what the pool holds after, and each fee by its own rule on the same amount;
- every person's balances, shares and the pool's base after every step of: 24 pool takes by
  two people with waits and pokes between; an ask above and a bid below the pool, taken in
  part by four takes and cancelled; the same with lend orders; two entries in proportion; a
  request to leave, 600 seconds, a collect, a day, a poke; the creator leaving in part.
  "Exact" here is after the differences below are added, each checked where it arises.
- THE GAP CAP of leaving is the same 600 seconds in both: after a day's wait both pools hold
  1,004,302,205 base atoms (with our planted "a slice paid for the whole gap": 1,003,000,000).

THE DIFFERENCES IT FOUND (each has a test named `finding_...` that holds its stream and its
figures; mended in neither model):
1. THE FEE'S BASE. Here the fee is a part of what reaches the pool or the makers, on top,
   rounded up. There it is the same part of what the taker hands over, inside it. A buy of
   1,000,000 base atoms from the first pool: fee 150,151 quote atoms here, 150,301 there. A
   sell of 1,000,000: 1,000 base atoms here, 1,002 there. r4 section 7 says who pays and who
   gets it, not of which amount.
2. THE POOL'S ROUNDING. Both round each pool leg in the pool's favour. Here the atom stays
   (the next leg is priced from the reserves as they stand); there the pool is priced from
   a product it keeps (set when the pool is made and when shares enter), so the next leg
   gives it back. After the 24 legs of the pool
   stream our pool holds 12 quote atoms more. Never fewer.
3. A PART FILL'S ATOM. A take that fills an order in part pays the order's price rounded up
   to an atom. There the maker gets that atom. Here a claim pays whole atoms of what the
   order earned and the rest goes to the pool's fee pot when the level empties (stage 1's
   rule for a level's dust). In the order stream: 3 atoms.
4. THE HAND-OVER. Where a pool leg ends before an order, the two can end it one base atom
   apart (here the price is read from the two reserves the leg leaves; there from one
   reserve and the product it keeps, `v_lim`). In the order stream the buy that reaches the ask moves
   832,293 base atoms through the pool in both; the sell that reaches the bid 466,669 here
   and 466,670 there.
5. FAR FROM THE AVERAGE T adds a surcharge (r4 section 6); here it is switched off (table P,
   D4). A buy of 4,000,000 base atoms from the first pool (the price moves 0.8%): surcharge
   658,501 quote atoms there on top of the fee; a sell of 4,000,000: 4,333 base atoms. The
   judge stops there. The streams that agree stay within about 0.2% of the average.
6. THE LEAST LEND ORDER. A lend bid for 1,000,000 base atoms at 149.75 (149,750,000 quote
   atoms) is taken there (least 10,000 atoms) and refused here (`lend too small`: least a
   thousandth of the pool's reserve, D20). The judge stops there.
7. A NEWCOMER AND THE FEE POT. After one buy of 500,000 base atoms, an entry of 5,000,000
   base atoms pays 750,750,902 quote atoms here and 750,750,526 there for the same shares:
   here the newcomer pays for his part of the fees already earned (the pot is counted in the
   proportion), there for his part of the reserves alone. The judge stops there. NOT LOOKED
   AT YET: who gets T's fees when shares leave.
8. A LEAVER'S LAST ATOM. Entry of 5,000,000 base atoms, a request to leave with 2,000,000
   shares, 600 seconds, a collect, a day, a second collect: all agrees up to the second
   collect, after which the leaver holds one base atom more here. The judge stops there.
   NOT LOOKED AT YET: which rounding of the two it is.

NOT COMPARED (said so, not hidden): the averages themselves and the speed limit (no stream
goes near it); more than one order at a price or more than one price a side; an order filled
whole; a take that is filled in part only; entry and exit after the first difference of 7.

THE PLANTED FAULTS, all in THIS model's `src`, each turning the judge red in a test:
- a fee rounded the other way: `TakeFeeRoundsDown` (NEW, family take-pool);
- a level skipped in a take: `TakeSkipsLevels` (NEW, family take-level);
- the pool's leg one atom off: `PoolBuyRoundsDown`, `PoolSellRoundsUp`;
- and, for the other assertions: `TakeBuyRoundsDown`, `TakeSellRoundsUp`, `CancelPaysTwice`,
  `CancelKeepsR`, `EnterProportionSidesSwapped`, `SliceIgnoresGapCap`; for the findings'
  figures: `DustKept`, `TakeFeeNotTaken`, `LendTooSmallOff`, `ProportionWithoutPot`.
A standing check "time and pokes alone move nothing" was written and taken out again: no
planted fault of ours turns it red (time and pokes are in the streams above instead).

The heading of the section before this one says 22:45; the clock said 22:43.

## 19 Dec, 23:33: THE TESTED SPOT ARITHMETIC, for the stage 1 builder (nothing is built here)

COORDINATOR (19 Dec, "mine, a detail that can be changed"): "our SPOT arithmetic follows the
tested model T to the atom. Reason: T is the reference, and a judge that has to add
differences cannot judge margin streams, where one atom flips a threshold. It will be BUILT on
the stage 1 branch by the stage 1 builder (so it reaches you by merge), from what you write
now. You change no arithmetic in this tree." And, after the two plays below: "7 and 8 are NOT
aligned to T. Ours stays." Differences 5 (surcharge, averages) and 6 (least lend order) "come
with the stage 2 shape after the owner's answer".

The numbers are the judge's findings above. T's lines are of
`exchange-model/packages/user/Exchange/margin-model/src/model.rs` at `43d171db86`; ours of
this tree. Words: x and y the pool's base and quote; u and v the pool's reserve of the token
handed in and of the token paid out; f the fee in parts per million; PPM 1,000,000; p an
order's price, quote per base, times 2^48; k the product T keeps.

### 1. THE FEE (to align)

- T, `route_dir`'s `split` (:989-997), f = `taker_fee_ppm` (:985). A take is made of parts: a
  pool leg up to an order's price, an order's level, a pool leg again.
  A part used whole (the pool leg that reaches an order's price; a level taken whole) of
  `net` atoms: fee = ceil(net * f / (PPM - f)) (:990).
  The last part, of what is left `rem`: net = floor(rem * (PPM - f) / PPM); fee = rem - net
  (:994-995).
  The fee is of the token handed in, inside what is handed, and is kept outside the pool
  (`fees[s]`, :1061). Rounding: against the taker, part by part.
- For a take that names BASE atoms, as ours does: the least a taker can hand for a part's net
  is net + ceil(net * f / (PPM - f)). So the fee of EVERY part is
  ceil(net * f / (PPM - f)), net being what reaches the pool or the makers. The judge holds
  this of T on 48 single takes and on every take of its streams (`fee_inside`).
- OURS today: ceil(net * f / PPM) on top. `fee` (model/src/math.rs:197; service/src/math.rs:215),
  called for each leg in `legs` (model/src/model.rs:1376, 1418, 1492 through `leg_fee`;
  service/src/rules.rs:979) and for the legs of a one-sided entry in `enter`
  (model.rs:2173-2271, seven sites; rules.rs:1570).
- Declared shapes: NONE. The answers and events of `take`, `placeLimit` and `enterPool` keep
  their fields; the fee's number changes.
- SILENT in T: a one-sided entry (T's entry is in proportion only, :1510). Ours charges its
  legs as a take's.
- To check when building: T's form divides by PPM - f; the service's bound on `fee_ppm` must
  keep f below PPM.

### 2. THE POOL LEG (to align)

- T keeps k. It is x * y when the pool is made (:427), again after shares enter (:1552) and
  after a payout to leavers (:1807, :1854). A trade does not change it.
- A leg that hands in `net`: nu = u + net; nv = min(ceil(k / nu), v); the taker gets v - nv
  (:1014-1022). T's own exact-out form (`buy_exact`, :743-745): to take `d` out, nv = v - d;
  nu = ceil(k / nv); the taker hands nu - u.
- In our terms. A buy of dx base: dy = ceil(k / (x - dx)) - y.
  A sell of dx base: dy = y - min(ceil(k / (x + dx)), y).
  Rounding: the reserve that is computed is rounded up, the pool's favour. Because k is kept,
  the atom one leg rounds is given back by the next: after any number of legs y is
  ceil(k / x).
- OURS today: `buy_cost` = ceil(y * dx / (x - dx)), `sell_proceeds` = floor(y * dx / (x + dx)),
  from the reserves as they stand (model/src/math.rs:369, 379; service/src/math.rs:394, 418).
  Used by `legs`, `buy_pool_leg`, `sell_pool_leg`, `buy_within`, `sell_within`, the legs of
  `enter`, and stage 2's band.
- Declared shapes: ONE. The pool's row needs the kept product: `PoolRow`
  (service/src/lib.rs:469: id, x, y, fx, fy, t, unclaimed_base, unclaimed_quote, next_g,
  handed) gains a field of 128 bits; the model's `Market` the same; the market figures of
  every vector gain it, so every vector is reprinted. It cannot be worked out from x and y.
  It is set by `create_market` (rules.rs:342), `enter` (:1570), `enter_with_no_leg` (:1926)
  and `exit` (:1941), each after the reserves have their new values, as T does; in stage 2
  also by each payout to leavers. No action, argument or event changes.

### 3. A PART FILL'S ATOM (to align for a maker alone; not possible for several)

- T, `fill_level` (:711-726): the makers of the level are paid at once, each
  floor(in * his shares / the level's shares) (:717); what that leaves is booked in
  `fill_dust` (:725), which no action pays. A maker alone on a level gets all the taker paid
  for the level's part, the atom of rounding up included.
- OURS today: the payment goes to the PAID row and raises the generation's `acc`; a claim pays
  `earned(o.s, g.acc, o.acc0)` in whole atoms (`order_figures`, model.rs:623; rules.rs:518);
  when the generation's last order goes, `sweep` (model.rs:1132; rules.rs:666) sends what is
  left of `due` to the pool's fee pot (stage 1's E5).
- To the atom for a maker ALONE in his generation: the claim or cancel that removes the
  generation's last order pays him the whole of `due`; nothing is left to sweep. Functions:
  `settle` (model.rs:1843; rules.rs:719) and `sweep`. Declared shapes: NONE (`GenRow.due` is
  there). The rule it changes is stage 1's E5 for `due` (the dust of `r` is not touched).
- With SEVERAL makers in a generation it cannot be to the atom. T pays every maker at every
  fill (a walk over all of them, :716-720: work without a bound), each rounded down per fill;
  ours pays by claim. They can be an atom apart per maker per fill, and T's remainder has no
  owner. The vectors made from T keep to one maker a price.

### 4. THE HAND-OVER (to align)

- T, `v_lim(o, tick)` (:513-517): the pool's reserve of the token the order holds, under
  which the pool would be dearer than the order:
  for a bid (it holds quote): isqrt(floor(k * p / 2^48)) + 1;
  for an ask (it holds base): isqrt(floor(k * 2^48 / p)) + 1.
  A pool leg ends where that reserve would reach it. Handing in: target = ceil(k / v_lim), at
  most target - u net (:1005, :1013). Exact out: at most v - v_lim (:743). If v is not above
  v_lim the order is taken first (:1004, :1031).
- In our terms. A buy before an ask at p: dx <= x - (isqrt(floor(k * 2^48 / p)) + 1).
  A sell before a bid at p: dx <= ceil(k / (isqrt(floor(k * p / 2^48)) + 1)) - x.
- OURS today: the largest dx after which quote_floor(x - dx, p) >= y + dy (a buy) or
  quote_ceil(x + dx, p) <= y - dy (a sell): `buy_within`, `sell_within` (model/src/math.rs:389,
  406), `buy_pool_leg`, `sell_pool_leg` (:418, :435; service/src/math.rs:412, 444) and the
  test `pool_beats_level` in `legs` (model.rs:1334; rules.rs:979).
- Declared shapes: NONE beyond 2's kept product. The taker's own worst price (`Bound::Ratio`)
  is ours (T has `min_out` only) and stays.
- With a surcharge T moves this bound (`v_lim_fee`, :965-974). That comes with 5, not now.

### ENTRY IN PROPORTION, before any fee is earned (agrees today)

T names shares: each token costs ceil(shares * reserve / all shares) (:1519). Ours names
atoms of one token and takes ceil of the other in proportion. With empty fee pots the judge
finds the same atoms (two entries). After a fee is earned they differ: that is 7.

### 7. A NEWCOMER AND THE FEES: T'S HOLE. Ours kept, not tested by T.

T books taker fees in `fees` ("relay equity's, kept outside the curve", :380-381). Four lines
add to it (:1061, :2257, :2414; model/r4.rs:456). No line takes from it; it is otherwise only
a line of the balance-sheet check (check.rs:30). Entry and payout read the reserves alone
(:1519, :1773, :1802). The play, on T alone, first pool, fee 0.1%:
- a taker buys 500,000 base: hands 75,112,632 quote, fee 75,113. `fees` 75,113; reserves
  999,500,000 and 150,075,037,519;
- a newcomer adds 5,000,000 shares: pays 4,997,500 base and 750,375,188 quote, his part of
  the reserves rounded up. `fees` 75,113;
- he leaves with all of them (15 payouts of 600 seconds): he ends 8 base and 9 quote atoms
  short of what he paid in, with nothing of the fees. `fees` 75,113;
- the creator leaves with the 999,999,000 shares he may (38,616 payouts): he gets 999,499,006
  base and 150,074,886,526 quote. What the exchange still holds: 1,000 and 151,000 for the
  1,000 locked shares, 2 and 2 atoms of 8's dust, and the 75,113 of fees.
So in T an owner loses nothing to a newcomer and gains nothing from a taker: who receives the
fees was never tested. r4 section 7: "all taker fees and surcharges go to relay equity".
OURS, kept: the pot is counted in what a share is worth (`totals`, model.rs:40;
`pool_totals`, rules.rs:2007): a newcomer pays for his part of it, a leaver takes his part.

### 8. A LEAVER'S ATOMS: T'S HOLE. Ours kept, not tested by T.

T: a payout to leavers raises an index, rounded down (`rq_pay_in`, :1611-1616); a collect
pays units * index, rounded down, and sets the leaver's mark to the index (`rq_view`,
:1566-1586; `rq_settle`, :1601-1609). The fraction is dropped at every collect and stays in
the queue's holding (`rq.held`) with no owner. The play (the judge's stream: entry of
5,000,000 base, 2,000,000 shares asked out, 600 seconds, collect, a day, collect):
- the payouts are the same in both: 348,958 base and 52,343,700 quote, then 348,837 and
  52,325,550;
- first collect: both pay 348,957 and 52,343,699;
- second collect: T pays 348,836 and 52,325,549; ours 348,837 and 52,325,550, the whole
  payout. `rq.held` is 2 and 2 after it. (In 7's play, two collects: the 2 and 2 atoms are
  still held when the queue is empty and everyone has left.)
How many atoms a leaver loses in T depends on how often he collects. OURS, kept: a collect
rounds down too but what was taken is remembered (`exit_earned`, stage2.rs:63), so a leaver
is at most one atom short in all, and what a closed round of the queue leaves goes to the fee
pots.

THE SAME KIND OF ACCOUNT in T, for whoever reads its balance sheet (check.rs:30): `fees`,
`surcharge`, `fill_dust`, the dust in `rq.held`: booked, and paid by no action.

## 19 Dec, 23:42: THE TESTED MODEL'S OWN ANSWERS AS VECTORS (`vectors/tested/*.tvec.json`)

COORDINATOR (19 Dec): "the judge writes T's OWN answers as vectors: a no-borrow stream and,
after every step, every balance, share count, pool figure and fill AS T HAS THEM (no
difference added) ... These vectors are what the stage 1 builder will build against." And:
"T-made vectors only for streams where 7 and 8 cannot arise ... No vector made by T holds an
entry after fees or a collect."

WHERE: eight files in `packages/user/Ex/vectors/tested/`, written by the judge
(`EX_JUDGE_WRITE=1`, test `the_tested_vectors_are_the_files`; without the switch the same test
fails if a file is not what the judge writes now). Never edited by hand.

WHY A FORM OF ITS OWN ("tested 1"). A stage 1 vector is compared whole by `ex-vec check`:
every transfer with its data, every event with every field, the final rows by address, the
book with each generation's figures; a vector that leaves one out fails. Those are shapes of
this service, and T has none of them (one holding a token, makers paid at once, no
generations), so T cannot state them. The form is the smallest that carries what T does have:
- the head and the steps of a stage 1 vector word for word (`tokens`, `accounts`, `funds`,
  `config`, and per step `time`, `sender`, `action`, `args`), so a driver runs them as it runs
  any vector;
- per step, in place of `expect`, a `tested` object: `balances` (every account, both tokens),
  `shares` (every account), `pool` (`base`, `quote`, `feeBase`, `feeQuote`, `shares`,
  `product`: the kept product of 2), `orders` (every order still resting and the atoms it
  still offers), and the step's own answer: `fill` of a take (base, quote, fee, and the parts
  through the pool and through the orders), `entered` of an entry, `order` of a placement;
- each file says how to read it (`how`) and which of 1 to 4 it bears on (`bears`).
The files end in `.tvec.json`: `ex-vec`, the service's build and the stress tool read only
names ending in `.vec.json`, so none of them picks these up (`ex-vec check` still counts 233).

HOW A DRIVER COMPARES: after each step, what `tested` states. A maker's earnings count as his
at once (T pays makers when the order is filled): a driver claims every open order after a
take before it compares balances. The 1,000 shares T locks are counted as the creator's.
Orders are numbered from 1 in the order they are placed.

THE STREAMS (pool of 1,000,000,000 base and 150,000,000,000 quote, fee 0.1%):
- `tested-first-buy`, `tested-first-sell`: one take of 1,000,000 base atoms (1, 2);
- `tested-pool-legs`: 24 pool takes by two people with time between (1, 2);
- `tested-orders-as-found`: the judge's order stream, where finding 3 and 4 were seen (the
  sell that reaches the bid moves 466,670 base atoms through the pool);
- `tested-orders-in-part`: the same shape with sizes that do not divide (1 to 4);
- `tested-hand-over`: four takes that each go from the pool to an order, two each way (2, 3, 4);
- `tested-lend-orders-in-part`: lend orders taken as resting orders are, nobody borrowing; it
  needs stage 2's lend orders (`config.open`), so it is not for the stage 1 branch alone;
- `tested-entry-first`: two entries before any fee is earned, then pool legs priced from the
  product each entry sets again (2).
Each of these streams also runs through the judge today (ours against T with the carried
differences), and our planted `TakeFeeNotTaken` turns each red there.

NOT WRITTEN, and refused by the reader if a stream asks: an entry after a fee was earned (7),
leaving and collecting (8), a take T adds a surcharge to (5), a poke (no stage 1 action). In
the judge the steps of 7 and 8 keep their stated difference as OUR rule, each with its
`finding_...` test.

THE READER'S OWN CHECKS (the mapping can be wrong where T is right). After every step: no
atom of either token is lost or made between balances, pool, fee pots and orders; the shares
add up. Of a take: the taker's balances move by what T's trade says, its parts add up, and
one atom less handed would not move as much. Of an order: it rests at the price it names and
offers the base atoms it names. Of a cancel: it gives back what the order offered. Of an
entry: it costs the base atoms it names. PLANTED IN THE READING (`Slip`, never in T), each
turning one check red in `a_slip_in_the_reading_turns_one_of_its_checks_red`: an order one
tick off; a bid's quote rounded down; a take one atom over the least; the locked shares left
out; the fee pots read without their scale; every balance read from the next account. A
seventh slip takes the reader's refusals out and is seen by
`the_reader_writes_nothing_the_tested_model_did_not_test`.

## 19 Dec, 23:57: THE TESTED SPOT PROTECTIONS, for the stage 2 rebuild (nothing is built here)

COORDINATOR (19 Dec): "T's spot protections exactly, as you did for 1 to 4: the averages
(what is averaged, over what, when it moves, rounding), the speed limit (what the pool refuses
or stops, the 50,000, what a take gets back), the surcharge of 5 (formula, the cap 30,000,
`v_lim_fee`, who is booked it), the no-chase window 600, a take filled in part (what returns),
several makers at a price and an order filled whole (where ours can and cannot be to the atom,
as 3). For each: T's lines, OUR functions and params it meets (table P's row), and whether a
declared shape of the stage 1 service or of stage 2's rows as they stand would change."

T's lines are of `exchange-model/packages/user/Exchange/margin-model/src` at `43d171db86`:
`model.rs`, `model/r4.rs` (written r4.rs), `dirfee.rs`, `params.rs`. Words as in the section
of 23:33; `lq` is the logarithm to base 2 of the pool's price (quote per base) times 2^32.
The figures are of plays on T alone under `Params::r4()` (first pool 1,000,000,000 base and
150,000,000,000 quote, fee 0.1%, nobody borrowing); T's own `check::invariants` (check.rs:13)
held after every step of them.

THE QUESTION ASKED FIRST: can T's speed limit book a loss to anyone, or leave atoms with no
owner beyond the four accounts of 23:33 (`fees`, `surcharge`, `fill_dust`, the dust in
`rq.held`)? NO.
- By reading: the limit ends a pool leg (model.rs:1002-1011) and, with no order resting
  beyond, ends the take (:1044). What the taker offered and was not used is never taken from
  him (`r4_trade`, r4.rs:388-396; `settle_trade` takes `used`, model.rs:1059). A take writes
  the taker's and the makers' balances, the reserves, the orders, `fees`, `surcharge` and
  `fill_dust`, and no other account (:714-725, :1019-1020, :1059-1064). `loss` is written by a cover alone
  (:2262, :2296), and a cover does not read the limit (B).
- By play: at the limit and past it, both ways, `loss`, `penalty`, `residual`, `surplus_dust`,
  `equity_interest` and the queue's holding stayed 0 for both tokens.
- What it does leave: the surcharge is not dust. ONE buy to the limit books 88,065,498 quote
  atoms to `surcharge` (C), an account no action of T pays out, as `fees` (7). Who receives
  it was never tested; r4 section 7 says relay equity.

### A. THE AVERAGES

- WHAT: `lq = log2_q32(quote reserve) - log2_q32(base reserve)` (model.rs:830-832), each
  logarithm rounded down to 2^-32 (dirfee.rs:50-63). Three averages of it are kept, times
  2^16 more (`Averages`, dirfee.rs:221-232): `slow` (window 600 s, params.rs:410), `fast`
  (300 s, dirfee.rs:191), `reference` (600 s, params.rs:468). When the pool is made all three
  are `lq << 16`, the variance is 0 and the last sample is `lq` (model.rs:458-461).
- WHEN: at the first action of a block (`step`, model.rs:2115-2124; `NewBlock` only moves the
  time, :2799-2803), with `dt` the seconds since the last such step, from the pool as it
  stands then: the price the last action of an earlier block left ("the averages see the
  price before this block's trades", :2122). A refused action keeps nothing, its step
  included (:2825-2827).
- HOW: `avg = ema(avg, lq << 16, pow_q64(decay(window), dt))` (:846-848). `decay` is
  1 - 1/window a second, times 2^64 (dirfee.rs:105-108); the power is by squaring, each
  product rounded down (:110-130); the distance to the price is multiplied by it and rounded
  toward zero (:133-137). After 600 s the slow average has gone 63.2% of the way.
- THE DEVIATION, what the surcharge's bands are measured in. `vol_twap` is on
  (params.rs:418): chain time is cut in samples of 300 s (`vol_sample`). `vol_acc` adds `lq`
  times the seconds it stood. At a sample's end: twap = vol_acc / 300 (toward zero);
  r = |twap - last|; `var = var * g + r * r * (1 - g)`, g = `decay(3,600 / 300)` = 11/12, each
  product rounded down; `last = twap`; `vol_acc = 0` (model.rs:853-881). A gap over more than
  two ends: the first two as said, each further one only multiplies `var` by g (:866-869).
  One deviation: `sigma_q32 = max(isqrt(var * 3,600 / 300), 2,500 * 6,196, 1)` (:912-915;
  6,196 is `LQ_PER_PPM`, 2^32 / (10^6 ln 2) rounded down, dirfee.rs:195). At the floor,
  15,490,000, a deviation is 0.25% of the price.
- WHAT READS THEM in a stream with no borrow: the slow average and the deviation make the
  fee's bands and the limit (B, C); the slow average makes the grid an order may be placed
  on (`grid_bits`, `grid_ok`, r4.rs:211-233; "post: the price is not on the grid at this
  distance from the average"): within 1% of it every ten-bit price, one bit fewer for each
  doubling of the distance, never fewer than 4. Seen at the first pool: asks at 632/4 and
  640/4 taken; at 631/4, 633/4 and 636/4 refused (over 4% away: every 8th price). `fast` and
  `reference` are moved and read by nothing of rules r4 in such a stream (model.rs:928 is
  another fee mode; :894-910 the earlier trade rule).
- A COVER moves all three averages by as much as it moved the price (`nc_note`,
  r4.rs:283-289; `TriggerRef::AverageWithCovers`, params.rs:412). Not in a no-borrow stream.
- FIGURES. At the start `lq` 31,047,539,865; `slow` 2,034,731,572,592,640. A buy to the
  limit at second 1 leaves `lq` 31,357,339,862; then a sell of 1,000,000 base and, at second
  2, a buy to the limit again (`lq` 31,357,835,051). At second 601: `slow >> 16`
  31,243,770,934; `var` 7,304,028,743,654,232; one deviation 296,054,631, 19 times the floor
  (4.8% of the price). After one more buy to the limit there (`lq` 31,553,570,931), at second
  4,201: `slow >> 16` 31,552,806,847; `var` 3,788,827,310,681,189; one deviation 213,227,408.
- OURS. `model/src/clock.rs` lines 17-136 are T's integer functions bit for bit (`isqrt`,
  `log2_q32`, `exp2_q32`, `exp2_int`, `decay`, `pow_q64`, `ema`); `lq`, `slow_at`,
  `slow_after` (:144-161) are T's slow average, moved by the clock step of the first action
  of a later block from the pool as it stands (C2; stage2.rs:1280-1294). Table P:
  `slow_window` 600, T's value. NOT in ours: the variance (`var`, `last`, `vol_acc`) and so
  the deviation; `fast`; `reference`; a grid that depends on the average (ours is stage 1's
  fixed grid). One reading differs: the reference reserves are worked out from x * y as the
  pool stands (`ref_reserves`, clock.rs:167-175), in T from the kept product (r4.rs:114,
  :335); the same once 2's kept product is in.
- DECLARED SHAPES. Stage 1: none (it has no clock). Stage 2 as it stands: `Clock`
  (service-2.schema: `time`, `slow`, `coverTurn` stored) gains three stored figures for the
  deviation: the variance (128 bits), the last sample (64, signed), the running sum (128,
  signed). Event 8 (`clockChanged(market, slow, time, coverTurn)`) gains them or a reader
  cannot follow the bands. `MarginParams` has no row for the sample (300), the variance's
  window (3,600), its horizon (3,600) or the floor (2,500): see C.

### B. THE SPEED LIMIT

- T, `r4_schedule` (r4.rs:346-349): `stop`, the pool's reserve of the token HANDED IN at
  which the pool stops: `exp2_int((e0 + 50,000 * 6,196) >> 1, 2^40 - 1)`, with
  `e0 = log2_q32(k) + (slow >> 16)` when quote is handed in (a buy) and
  `log2_q32(k) - (slow >> 16)` when base is (a sell) (:334-336). In words: the reserve the
  pool holds where its price is 50,000 millionths, as a natural logarithm, past the slow
  average. A buy can lift the pool's price to e^0.05, 5.127% over the average; a sell can
  lower it to 4.877% under. Both powers round down. 50,000 is `speed_ppm` (params.rs:416).
- WHAT THE POOL DOES THERE (`route_dir`, model.rs:998-1047). A pool leg never takes the
  reserve past `stop` (:1009-1011): it ends with the reserve exactly at it. With the reserve
  at or past it the pool trades nothing that way (`halted`, :1002-1003); the other way it
  trades, at the base fee. Orders resting beyond are filled, each at its own price and the
  base fee (:1031-1043). Pool halted and no order: the take ends (:1044).
- WHAT A TAKE GETS BACK: what it offered and the pool did not use is not taken (`used =
  amount - left`, r4.rs:389, :396); the trade's event says how much (`stopped`). Fees are of
  the used part alone.
- REFUSED: a take of which nothing is filled, "trade: nothing fills: the relay is at its
  speed limit and no order rests beyond it" (r4.rs:390-392). A least amount asked is held for
  the part: "trade: output below the least asked" unless out * amount >= min_out * used
  (:393-395). A take handing under 10,000 atoms: "trade: below the least order" (`min_trade`,
  model.rs:2817-2821).
- A COVER is not stopped: it buys through `buy_exact` (model.rs:732-745; r4.rs:450), which
  reads no bands and no stop. Stage 2's; said here because it is the other half of the
  question asked first.
- FIGURES.
  A buy offering 10,000,000,000 quote at second 1: 3,889,019,040 taken; 3,797,064,531 to the
  pool; fee 91,954,509, of it surcharge 88,065,498; 24,688,797 base received; 6,110,980,960
  not taken. The pool after: 975,311,203 base and 153,797,064,531 quote, the limit. A second
  buy in the same block: refused, "trade: nothing fills ...". A sell of 1,000,000 base right
  after: taken whole at the base fee (fee 1,000; 157,371,389 quote received).
  A sell offering 100,000,000 base at second 1: 25,926,803 taken; 25,313,763 to the pool; fee
  613,040, of it surcharge 587,119; 3,703,319,497 quote received; 74,073,197 not taken. The
  pool after: 1,025,313,763 base, the limit, and 146,296,680,503 quote.
  With time (the play of A): a second later the buy's limit is 153,803,210,105 quote (a buy
  from 153,639,693,142 takes 168,574,189 for 1,037,971 base, fee 5,057,226); at second 601 it
  is 156,251,741,624 (2,451,015,311 taken for 15,282,932 base, fee 2,483,792, of it surcharge
  32,777: the deviation is wide, the surcharge starts only just before the limit); at second
  4,201 it is 160,197,183,766 (3,949,753,024 taken for 23,643,251 base, fee 4,310,882, of it
  surcharge 361,128).
  An ask beyond the limit, 2,000,000 base at 158 (632/4), and a buy of 4,200,000,000 quote:
  all taken; 3,791,889,234 to the pool for 24,655,976 base; the ask whole for 316,000,000;
  fee 92,110,766, of it surcharge 87,910,773. (The ask is reached before the limit: C.)
- OURS: rule 9b. `Band` (clock.rs:182-224), `band2` (stage2.rs:1147), read in `legs`
  (model.rs:1327, :1358-1364, :1404-1406) and in `enter`'s conversion (:2145); the bit BAND.
  The same in both: only pool legs are bounded; orders beyond are filled; a pool past its
  bound trades nothing that way and freely the other; the part not filled is not taken.
  What differs, each moving the place of the limit:
  (1) the form. Ours bounds the PRICE after the leg in a straight line: at most the
  reference price times (1 + speed / 10^6) for a buy, at least times (1 - speed / 10^6) for a
  sell. T's is a reserve at e^(+-speed / 10^6): at 50,000, +5.127% and -4.877% there, +5% and
  -5% here.
  (2) table P's `speed_ppm`: 25,000 here (run 4, the coordinator's (ii)); 50,000 there, which
  P's first row had.
  (3) the last leg. Ours takes the largest whole number of BASE atoms whose leg stays inside.
  T ends the leg with the reserve of the token handed in exactly at the limit, so a buy's
  last leg is whole in quote.
  (4) the reference reserves, from x * y here and from k there (A).
  Our take answers the base it filled (`TakeResult.base`, less than asked), refuses
  `filled too little` under `at_least` and `nothing done` when nothing trades. T has no worst
  price; ours keeps its own.
- DECLARED SHAPES: none in stage 1; none in stage 2 as it stands (`speed_ppm` is a row of P,
  `slow` is in `Clock`, the take's answer says what was filled). To the atom, the bound of
  9b changes its form: a rule, no row.

### C. THE SURCHARGE (5)

- THE BANDS (`r4_schedule`, r4.rs:329-345), over the pool's reserve of the token handed in.
  Band j (0, 1, 2, ...) starts at the reserve `exp2_int((e0 + j * sig / 4) >> 1, 2^40)`: where
  the price is j quarter deviations past the slow average (`sig` the deviation of A, `e0` as
  in B; 4 is `steps_per_dev`). Under the first band's start, that is toward the average, the
  rate is the base fee f.
- THE RATE of band j (`DirFee::rate`, dirfee.rs:214-216): `min(f + surcharge(j + 1), 30,000,
  500,000)`. `surcharge(o)` (:199-212): 0 while o <= 4 (`start_steps`: the first whole
  deviation is free of it); beyond, `unit * (2^((o - 4) / 4) - 1)`, the power in 32-bit
  fixed point and the product rounded down, at most the cap; `unit` is the base fee
  (`unit_ppm` 0), the growth one doubling a deviation (`growth_milli` 1,000). A band pays the
  rate of its OUTER edge. The bands end at the first one at the cap (r4.rs:342): every
  reserve beyond pays 30,000.
  THE CAP 30,000 (`cap_ppm`, dirfee.rs:183, :191) is on the whole rate, base fee and
  surcharge together: at f = 1,000 the surcharge alone is at most 29,000.
  Seen at the first pool, a buy (quote handed in): f = 1,000 up to a reserve of
  150,187,607,292 (the price 0.25% over the average); then 1,189; 1,414; 1,681; 2,000; 2,378;
  2,828; 3,363; 4,000; 4,756; 5,656; 6,727; 8,000; 9,513; 11,313; 13,454; 16,000; 19,027;
  22,627; 26,908; and 30,000 from 151,081,951,320 (1.44% over) to the limit. A sell: the same
  rates from a base reserve of 1,001,250,715 to 1,007,213,008.
- THE FEE of a pool leg is 1's form with the band's rate in place of f, band by band
  (`split`, model.rs:989-997, called with `rate` at :1013): a band used whole of `cap` net
  pays ceil(cap * rate / (PPM - rate)); the last part of `rem`: net =
  floor(rem * (PPM - rate) / PPM), fee = rem - net. A pool leg ends at a band's end (:1006-
  1008). An order's fill pays f (:1035).
- WHO IS BOOKED IT (:1025-1027, :1061-1062): of each pool leg's fee,
  floor(fee * f / rate) goes to `fees` and the rest to `surcharge` (a leg at rate f: all of
  it to `fees`). `surcharge` is written by that one line and read by the balance sheet alone
  (check.rs:30): booked, paid by no action. In the plays it held whole atoms.
- `v_lim_fee` (model.rs:965-974; `route_fee_aware`, params.rs:410): in a band whose rate is
  over f, the reserve of the token the order holds under which the pool WITH its surcharge is
  dearer to the taker than the order with the base fee:
  for a bid: isqrt(floor(floor(k * p / 2^48) * (PPM - f) / (PPM - rate))) + 1;
  for an ask: isqrt(floor(floor(k * 2^48 / p) * (PPM - f) / (PPM - rate))) + 1;
  never under 4's `v_lim`, and 4's `v_lim` itself in a band at f. The pool leg ends there, at
  the band's end or at the limit, whichever comes first (:1003-1011); the band is read again
  after every leg (:1000), so the place of the hand-over moves band by band. An order is
  therefore taken BEFORE the pool's price reaches the order's.
  Seen: an ask of 300,000 base at 151 and a buy of 600,000,000 quote: 553,618,088 to the
  pool for 3,677,215 base, the ask whole for 45,300,000, fee 1,081,912, of it surcharge
  481,914; 3,977,215 base received. With no ask the same buy receives 3,975,831 (fee
  1,244,708, of it surcharge 644,710).
- OURS: none. A pool leg's fee is the market's `fee_ppm` wherever the pool stands
  (`leg_fee`, model.rs:1376, :1418). Table P: `surcharge_cap_ppm` 0 (2g, off); rule 29 names
  T's `r4_schedule`, `nc_sched`, `surcharge`, `rate` as what is to be ported and is not
  built. Rule 29's words "a surcharge ... up to `surcharge_cap_ppm`" read as a cap on the
  surcharge alone; T's 30,000 caps fee and surcharge together.
  To the atom the port needs: A's deviation; 1's fee form per band; pool legs that end at a
  band's edge (a reserve of the token handed in); this hand-over; and where the surcharge is
  booked. By 7 ("ours kept") our fee pots are counted in a share's worth; nothing says
  whether a surcharge goes there with the fee. A vector made by T states `fees` and
  `surcharge` apart, as T has them.
- DECLARED SHAPES. Stage 1: none (its fee stays flat). Stage 2 as it stands:
  `MarginParams` has ONE of the numbers T's bands are made of (`surcharge_cap_ppm`). The
  others are constants of the port or new rows (38 rows now; event 16 carries them): the
  sample 300, the variance's window 3,600, the horizon 3,600, the floor 2,500, 4 bands a
  deviation, the surcharge from the 5th band, growth 1,000, the unit (the base fee), the
  fee-aware hand-over (on). `Clock`: A's three figures. The take's answer (`base`, `quote`,
  `fee`, `levels`) can carry the surcharge inside `fee`; T's event states it apart.

### D. NO CHASE (the window 600)

- T keeps, a side, `NoChase { top, low, t0 }` (model.rs:335), set ONLY by a cover that
  bought from the pool (`nc_note`, r4.rs:278-302, called at r4.rs:454 and model.rs:2254):
  `top` the pool's price before the cover (or the price still standing from an earlier one,
  if further), `low` the price after, `t0` the time.
- For 600 s (`nochase_window`, params.rs:417) the price a reversal trades at stands at
  `top` and falls in a straight line to `low` (`nc_now`, r4.rs:268-276:
  low + (top - low) * (600 - age) / 600, as `lq`).
- As fee bands (`nc_sched`, :306-325): 16 equal bands between the pool's reserve now and its
  reserve at the standing price `ua`; a band starting at reserve b pays
  f + (10^6 - floor(b * b * 10^6 / (ua * ua))), at most 900,000; none when the two reserves
  are within 16 atoms. A take pays the greater of this and C's rate at every reserve; the
  limit is C's (`max_with`, dirfee.rs:244-253; r4.rs:350-352). So this charge is not under
  the cap 30,000. It is booked as C's is: the part over f to `surcharge`.
- With no cover there is none: `nc` stayed empty in every play. NOT WRITTEN AS VECTORS: it
  needs a borrow and a cover.
- OURS: `nochase_window` 0 (table P, 2g, off); nothing built.
- DECLARED SHAPES (stage 2, when built): three figures a side in the clock's row; a cover
  step that sets them says so (event 8 today carries `slow`, `time`, `coverTurn`).

### E. A TAKE FILLED IN PART

- In T a take is filled in part in ONE case: the pool is at its limit and no order rests
  beyond (model.rs:1044). Otherwise it is filled whole or refused: "trade: no liquidity"
  (:1045), "trade: amount limit" (a reserve past 2^40 - 1, :1016), "trade: funds"
  (r4.rs:385). T's take has no worst price, only a least amount out.
- WHAT RETURNS: B. Nothing of the part not filled is taken or charged.
- OURS fills in part also at the taker's worst price, at `max_levels` and, in stage 2, at the
  cuts of K1 and K2 and at what the pool has lent (`Band.sd`). Those have no counterpart in
  T's take and no vector made by T.
- THE MAPPING for a vector: our take names base atoms; T's names what is handed. Past the
  limit T's fill is the same whatever more is handed, so the reader hands T more than it
  will use, and checks that handing exactly what it used fills the same with nothing left.
  The vector states what was filled and the base atoms that were not.

### F. SEVERAL MAKERS AT A PRICE; AN ORDER FILLED WHOLE

- T's LEVEL is one pot a price and side: `out` (what it still offers), `shares`, each
  maker's shares (`PriceLevel`). The first maker gets amount * 2^16 shares; a later one
  floor(amount * shares / out) (`do_post`, model.rs:1275): he joins what is left pro rata,
  there is no order of arrival. A second order of one account at the price adds to its
  first (:1284). Least order: 10,000 atoms of the token held (`min_order`, :1255).
- A FILL (`fill_level`, :711-726) pays each maker floor(in * his shares / all shares) at
  once; the rest goes to `fill_dust`. When `out` reaches 0 the level and every order on it
  are gone (:721-723): a cancel after it is "cancel: no such order".
- WHAT THE TAKER PAYS (:1033-1036). A level taken whole: ceil of its price for all of `out`
  (`lvl_in`, :507-510: an ask ceil(out * p / 2^48) quote, a bid ceil(out * 2^48 / p) base),
  and he gets all of `out`. In part: he gets floor of what he hands (`lvl_out`, :502-505).
- A CANCEL returns floor(out * his shares / all shares); the last maker gets all of `out`
  (`do_cancel`, :1296).
- SEEN. Two makers, 300,001 and 200,002 base at 150.25: a buy takes 498,183 of it for
  74,852,055 quote; they get 44,911,113 and 29,940,941; 1 atom to `fill_dust`. A third joins
  with 100,000 beside the 1,820 left; a buy takes the level whole, 101,820 for 15,298,455;
  the three get 164,072, 109,382 and 15,024,999; 2 atoms to `fill_dust`.
  ONE maker, 300,007 base at 150.25, taken whole for 45,076,052: he gets all of it; nothing
  to `fill_dust`.
  ONE maker, a bid for 300,011 base at 149.75 (it holds 44,926,648 quote), taken whole: the
  taker hands 300,012 base for it, one atom more than the order names, and the maker gets
  them.
- OURS: the orders of a price share a GENERATION pro rata as T's share a level
  (`shares_for`, math.rs:314; `acc`, `earned`); a generation filled whole is closed and the
  next order at the price opens another (stage 1's list 13); makers are paid by claim.
  WHERE IT CAN BE TO THE ATOM:
  (i) one maker, an ASK, in part or whole: yes, with 3. Both charge the taker
  ceil(d * price) and the maker gets all of it.
  (ii) one maker, a BID in part: yes. The taker hands d base and gets floor(d * price) in
  both.
  (iii) one maker, a BID WHOLE whose quote is not a whole number of base atoms at its price:
  NOT as ours stands. T takes ceil(out / price) base and pays out all of `out`. Ours takes
  `max_base` = floor(out / price) base (math.rs:301; `legs`, model.rs:1466-1477), pays
  floor(d * price), and the quote atom left in the level goes back to the maker with his
  claim (corrected 20 Dec, see the next section; it said "to the fee pot"). To the atom, the
  level leg of a sell changes for the whole fill: a rule of stage 1's rule 9, no declared
  shape. A bid whose quote divides (at 600/4) agrees today.
  (iv) several makers: no (3). T rounds down a maker a fill and books the rest to
  `fill_dust`; ours rounds a claim over the generation's `acc`. Vectors made by T keep one
  maker a price.
  (v) after a whole fill T has no order. Ours keeps the order's row until its claim or
  cancel pays it. A driver claims after each take (23:42), then neither has one.
- DECLARED SHAPES: none.

## 20 Dec, 00:15: THE TESTED PROTECTIONS AS VECTORS, AND THIS MODEL BESIDE THEM

COORDINATOR (19 Dec): "(b) VECTORS made by T, form "tested 1" (extend the form only where it
cannot carry a figure, and say why): streams that go to the speed limit and past it, a take
with a surcharge, a take filled in part, a level with one maker filled whole, time passing
between so the averages move. The reader's refusals for a surcharge and a poke come out where
T's answer is now read; each new reading gets a self-check that a fault planted in the READING
turns red. (c) In the judge these streams run through OURS too and every difference is PINNED
as a finding with its figures (ours is not mended): that list is what the stage 2 rebuild has
to close."

WHERE: ten more files in `packages/user/Ex/vectors/tested/` (18 in all), written by the judge
as the first eight are (`EX_JUDGE_WRITE=1`, `the_tested_vectors_are_the_files`); the first
eight are unchanged to the byte. The streams are `further_streams` in `judge/judge.rs`.

TWO OF THE TEN ARE PLAIN "tested 1" (no surcharge is reached, nothing of the form is added):
- `tested-ask-filled-whole`: one maker's ask of 300,007 base at 150.25, a buy of 1,150,000
  (849,993 through the pool, the ask whole for 45,076,052, fee 172,859), a buy of 200,000;
- `tested-bid-filled-whole`: one maker's bid for 300,011 base at 149.75, a sell of 1,150,000
  (849,988 through the pool, 300,012 to the order for its 44,926,648 quote, fee 1,153), a
  sell of 200,000. This is F (iii), 11 below. It is NOT among the four differences the
  stage 1 builder was given (1, 2, 4, 3): a stage 1 driver differs on this file at the sell
  of 1,150,000 until the level leg of a sell is aligned too. Whether and where that is built
  is the coordinator's; until then the file stays out of a stage 1 driver's list.

EIGHT READ THE PROTECTIONS, AND THE FORM IS EXTENDED FOR THEM ALONE. Why: "tested 1" has no
place for a surcharge, for a take the limit stops, for a refusal, or for the clock, and those
are what T answers in these streams. What is added (the vector's `extended` names the keys;
its `how` explains them; a driver that does not know them must not call the vector passed):
- `fill.surcharge`: the part of `fill.fee` above the market's fee; `pool.surchargeBase`,
  `pool.surchargeQuote`: the pot T keeps it in, beside the fee pots;
- `fill.unfilled`: the base atoms the take names that were not filled at the limit;
- `refused`: T refuses the step, in its own words; nothing moves;
- `clock`, after every step: `slow` (as our `Clock.slow`), `variance`, `sample`, `sum` (A's
  three figures of the deviation), `deviation`, and `sellLimit`, `buyLimit` (B's `stop` for a
  sell and for a buy);
- the market is created at second 86,400, not 1. T's clock is 0 at creation and it samples
  at every whole 300 s of its clock; with a whole day between them the vector's times and
  T's clock cross every whole 300 s, hour and day together, and T is not touched. (At 1 the
  samples would fall a second apart from a service that samples by chain time.)
- `config.open` is 63: the limit, the surcharge and `poke` are stage 2's. A stage 1 driver
  runs none of the eight, as it does not run `tested-lend-orders-in-part` (23:42).

HOW A TAKE PAST THE LIMIT IS READ (E's mapping). The take names base atoms; T is first
offered far more than they cost. If it refuses with the limit's words, the step is written
`refused`. If it takes less than offered and moves less than the take names, the take is
read from that trade (what T used, never what it was offered). Otherwise the least is found
as before.

THE STREAMS that read the protections (first pool; times are seconds after the creation):
- `tested-surcharge-buy`, `tested-surcharge-sell`: one take of 4,000,000 base: fee 1,262,171
  quote of which surcharge 658,501; fee 8,341 base of which surcharge 4,333;
- `tested-surcharge-ask-reached-early`: an ask of 300,000 at 151, a buy of 2,800,000:
  2,628,644 through the pool (its price then 150.79), 171,356 from the order; fee 556,703 of
  which surcharge 134,937;
- `tested-surcharge-ask-whole`, `tested-surcharge-bid-whole`: the ask at 151 and a bid for
  300,011 at 149 (its quote divides), each taken whole inside a take of 4,100,000;
- `tested-limit-buy`: at 0 a buy of 30,000,000 fills 24,688,797 (fee 91,954,509 of which
  surcharge 88,065,498), a second buy is refused, a sell of 1,000,000 is taken at the
  market's fee; at 60 a buy fills 3,224,316 (surcharge 15,220,024); at 600 a poke (the
  average has gone about 63% of the way to the pool's price, the deviation is 20 times its
  floor), a buy fills 14,336,482 with no surcharge, a sell of 5,000,000; at 4,200 a buy
  fills 23,747,941 (surcharge 455,911);
- `tested-limit-sell`: at 0 a sell of 40,000,000 fills 25,313,763 (fee 613,040 of which
  surcharge 587,119), a second is refused, a buy of 1,000,000 is taken; at 300 a sell fills
  10,743,781; at 600 a poke; at 7,800 a sell fills 26,201,104;
- `tested-limit-order-beyond`: an ask of 2,000,000 at 158 beyond the limit; a buy of
  30,000,000 fills 26,688,797 (24,688,797 through the pool, the ask whole) and stops; an ask
  of 1,000,000 at 160 placed then is taken by a buy of 500,000 with the pool standing still
  (fee 80,081, the market's), and a buy of 2,000,000 gets its last 500,000 and stops.

THE READER'S REFUSALS. Out, where the protections are read: a take with a surcharge or
stopped, a poke. Still refused everywhere: an entry after a fee (7), leaving and collecting
(8). Still refused in a plain vector: surcharge, stop, poke (its form cannot carry them).
New: a take T refuses for another reason than its limit is not written (seen: a sell of
4,000 base, "trade: below the least order").

THE READER'S NEW CHECKS, each seen red from a fault planted in the READING
(`a_slip_in_reading_the_protections_turns_one_of_its_checks_red`; the slip in brackets):
- no order is listed that T holds no more [an order filled whole is kept in the list];
- the surcharge pots are counted with balances, pool, fee pots and orders, and the fee pot
  and the surcharge pot move by the fee less its surcharge and by the surcharge [the pot is
  left out; the surcharge is not read apart; the pots are read without their scale];
- the taker's balances move by what T took, not by what it was offered [offered read as
  taken];
- only the limit's refusal is written [any refusal is written];
- the limits read are where the average read puts them, worked out again with our port of
  T's logarithm and power (`clock.rs`) [the average read without its last 16 bits];
- the deviation read is what the variance read gives [the variance read without 32 bits];
- the last sample and the running sum read are what the reader's own count of the price and
  the seconds it stood gives (`Sampling`) [the sample read from the price now; a poke
  written and not handed to T].

### THIS MODEL BESIDE THE VECTORS (c)

`side_by_side` runs each of the ten streams through this model alone, as a driver would
(every open order claimed after a take; default parameters), and sets each step beside the
vector's: the step's answer, what every balance moved by, the pool, all that is kept of fees
(our fee pots; T's fee pots and surcharge pots together), the average. Every step at which
the two differ is in `PINNED` with both sides (27 lines;
`the_further_streams_differ_from_the_tested_model_where_pinned`, red also when a take here
loses its fee). After a stream's first such step the two pools stand apart, so its later
lines are the same kinds again from other places. Nothing of ours is mended.

WHAT THE REBUILD HAS TO CLOSE, a kind at a time (figures from equal pools):
- 5, THE SURCHARGE (C). A buy of 4,000,000: the same 602,409,639 quote for it; fee 602,410
  here, 1,262,171 there. A sell: fee 4,000 here, 8,341 there. Where an order whose quote
  divides is taken whole inside such a take (4,100,000 against the ask at 151: 3,800,000
  through the pool in both) the fee differs, 617,475 here and 1,163,031 there, and nothing
  else beyond the atoms of 1, 2, 3.
- 9, THE LIMIT'S PLACE (B). A buy of 30,000,000: 12,270,403 filled here, 24,688,797 there. A
  sell of 40,000,000: 12,739,366 and 25,313,763. With OUR `speed_ppm` set to T's 50,000
  (`finding_at_the_same_number_the_limit_still_stands_elsewhere_here`): 24,099,927 against
  24,688,797, and 25,978,351 against 25,313,763: a straight 5% of the price here, e^0.05 on
  the reserve there. Both refuse the next take that way; both fill orders beyond.
- 10, AN ORDER REACHED BEFORE ITS PRICE (C, `v_lim_fee`). An ask at 151, a buy of 2,800,000:
  here all through the pool (421,179,303 quote, fee 421,180); there 2,628,644 through the
  pool and 171,356 from the order (421,210,554 quote, fee 556,703).
- 11, A BID TAKEN WHOLE (F iii), a bid for 300,011 base at 149.75 inside a sell of
  1,150,000. There the order gets 300,012 base for its 44,926,648 quote and 849,988 go
  through the pool. Here the level takes 300,011 for 44,926,647 (the maker is paid 300,010
  of them, the atom of 3), the last quote atom goes back to the maker with his claim,
  849,989 go through the pool, and the taker ends with 172,316,716 quote, 148 atoms more
  than there. This one is a stage 1 take: see the file's line above.
- 12, THE LEAST TAKE. A take that hands under 10,000 atoms is refused there (`min_trade`);
  here a sell of 4,000 base is taken (599,997 quote, fee 4)
  (`finding_a_take_handing_under_ten_thousand_atoms_is_refused_there_alone`). Also a stage 1
  take; no vector made by T can hold it (the reader does not write such a refusal).
- 13, THE GRID FAR FROM THE AVERAGE (A). An ask at 631/4 (157.75, 5.2% over the average) is
  refused there; one step on, at 632/4, it rests. Here the ask at 631/4 rests, and a buy
  that goes past our limit takes it
  (`finding_far_from_the_average_an_order_must_be_on_a_coarser_grid_there`).
- 1, 2, 3 show on every line (the fee's base, the pool's rounding, the maker's atom); they
  leave with the stage 1 alignment.
AGREES TODAY: the slow average. After a buy of 1,000,000, 600 s and a poke it is
2,035,245,464,977,118 in both, and after 45 s more and a sell 2,035,267,063,820,745
(`the_slow_average_is_the_same_in_both`; our planted `ClockIgnoresGap` and
`AverageAfterTrade` each part them).
NOT COMPARED: no chase (it needs a cover); the deviation (ours keeps none).

WHY THESE STREAMS ARE NOT PUT THROUGH THE JUDGE'S OWN COMPARISON (`judge`, the carried
differences): it was made for differences of atoms. Its rule for T's fee counts a take's
pool part as one piece, and T rounds each of two pool legs: on `tested-ask-filled-whole` it
stops at T's fee, "it is 172859, the rule gives 172858". That is the judge's limit, not a
difference of the models; the rule leaves the judge with the four carried differences.

CORRECTION to the section of 23:57, F (iii), and to my message at its commit. It said the
quote atom a bid taken whole leaves in the level "goes to the fee pot when the generation is
swept (E5)". The run shows it goes back to the maker: a claim on a closed level gives the
order what is left of it (`settle`, model.rs:1843-1881). The text there is corrected.

## 20 Dec, 16:07: THE TESTED SHAPE, JOB 1: the merge, the old stage 2 margin removed, the judge exact

THE OWNER'S WORDS OF 20 DEC, as the coordinator passed them on (verbatim, his spelling):
- about 12:47: "you close the least collateralized borrowers until the least collateralized
  borrower's position moves enough that the market depth and pool can cover it..."
- about 13:10: "ok, and all new positions must open up above 1.25x for maitenance margin." and
  "Creatign a loan is implicit in a sell, covering is implicit in a buy, no one ever just
  "borrows" right... ?" (the inner quotation marks are his)
- about 14:20: "ok, lets get margin margin working fully... do you have all questions
  answered?"
- about 14:27, on custody: "collateral is in ex:user:market-margin  balance which is a one
  way... ex is trustee"
- about 14:40: "no collateral backing the loan is the user's market account.. only thing that
  is held pools is open limit orders.  The total debt position is tracked and must be backed
  by 1.25x collatearl after any movement from the margin balance.  Below 1.25x the margin
  balance cannot be removed (except to open limit orders)... which means that attempts to
  take margin balances and the calculation of your collateral position would require moving
  matched margin limit orders into the user's margin balance... Margin limit orders cannot
  earn interest... or alternatively we only allow fill or return market orders if the amount
  taken to fund the order reduces your margin position... I think this simplifies things...
  We would need an index that tracks debt/collatearl by account so we can quickly find least
  collateralized, then use of limit orders from your margin account must borrow the assert
  before posting the limit order.."
- earlier, still his: "you total up the sum that needs to be liquidated, and then do one
  bancor covering ... the least collateralized person doesn't get the best price by going
  first"; one position per person as the person sees it; no level picker; no minimum reserve;
  nobody ever loses; lend-order rules A and B; his rule for leaving a pool (below).

THE COORDINATOR'S DIRECTIVE AND READINGS (his, not the owner's; none is a new rule of mine):
- Margin is built in the TESTED shape: exchange-rules-r4.md and its tested model
  (`exchange-model/packages/user/Exchange/margin-model` at 43d171db86, `Params::r4()`). What
  the earlier stage 2 model built from his rulings is REMOVED where the tested rule replaces
  it, not kept beside it. A hole is answered by the tested rule; a real gap goes to him as a
  play, and nothing is built from it until the owner answers.
- Defaults, each a parameter: opening margin 1.25; the tested rate (toward 10.6% of the pool
  lent, at most 5% of the rate an hour, 0.5% to 500% a year, starting at 5%); opening counts
  the pool alone and lending orders count for staying open; no reserve floor.
- Custody: collateral stays in each person's own one-way row PER MARKET (trustee ex,
  beneficiary the person, kind = that market's margin; one row a token), also while it backs
  a loan. The position is filed at the tested ladder's step at or under its collateral per
  debt; the rest is the person's and uncounted.
- An order whose funding would lower the margin position is fill-or-return only; 1.25 is the
  test after anything leaves the margin balance; a resting order from margin is funded from
  free funds or from a loan taken at posting; no lend order from margin funds.
- Forced closing "price once, collect after" (the model, when reached, marked "designed, not
  tested (custody of 20 Dec)"): a record per market, token and step with a running factor;
  an action never fails for the pool row being short; three collectors bounded by one
  parameter N (16 to start) and a bare `collect`; nobody is paid; a stranger's deposit is free
  money, uncounted; leftover atoms to the fee pot; the judge's allowance stated and never
  widened; the cap is not built.
- RULE 32 (resting margin orders that count their held funds as collateral) is STRUCK:
  "opposite to the tested model, not built". An order is funded from free funds only;
  counted collateral never rests. r4's close-early line stays "designed, not modelled".
- The parts: P1 the clock and trade protections; P2 positions on the tested ladder with
  interest and the rate (its first commit is the declared shapes); P3 forced closing; P4
  lending by people; P5 leaving the pool while lent, and the removal of what is left.

CARRIED INTO P5, so it is not lost with the old exit queue's surroundings: THE OWNER'S OWN
RULE FOR LEAVING A POOL IS HIS AND STAYS: gradual, 5% of the shares a day, pro rata,
cancellable, new money nets first. Only the coordinator's additions around it left (the debt
limit and the floors of what is lent in the slice, the leaver's wait).

THE COMMITS (none pushed by me):
1. 89a4cf5ade: the merge of `claude/exchange` e838a5b92f. Stage 1's point 6 arrives: the fee
   on top (`ceil(a * ppm / (1e6 - ppm))`), the kept product `Market.k` (set at creation,
   entry and exit; a trade does not move it), a least reserve of one atom, the least take of
   10,000 atoms (`order too small`), accounts ordered by account number. Red at that commit,
   said in its message: the old stage 2 margin's tests (adv 13, hand2 45, k2 6, fuzz2 8,
   vectors 2), because stage 1's arithmetic changed under them.
2. cc74f2cf0b: THE STEP CHECK'S OWN FAULT. I6 said "the kept product moved in a trade" where
   an entry bought leavers out (4n's netting slice sets the product as an exit does). The
   check now lets a netting slice set it; `ProductNotSetAtExit` is its plant; scenario
   `exit-net-entry-rounded`, hand test `a_buy_out_sets_the_product_again`. Seen red before,
   green after. It stands BEFORE the removal because its test needs the queue, which stays.
3. 59ab68729f: THE OLD STAGE 2 MARGIN LEAVES (the coordinator's Way B: no re-tuning of tests
   whose rules leave, no dead code carried). All of it stays readable at 46ddd102b8.
   LEFT: 2a (margin rows and moves, openMargin, credit, margin takes, positions), 2c and 2d
   (`src/debt.rs`: borrowing, the line, the covers, payBack, cover, interest, the rate,
   claimDue), 2e (`src/lend.rs`: lend orders, notice); events 7, 9, 10, 11, 13, 15, 18, 19;
   159 planted faults; 107 vector files; tests adv, k2, lend whole and the margin parts of
   hand2 and fuzz2. `pool is lent out` (the take's and the exit claim's, the one text the
   coverage table had left uncovered) LEFT WITH LENDING, its rule; it comes back with its
   vector in the part that owns it.
   STAYS: stage 1 whole; the clock (slow average), the band, `stopped`, poke (19), setOpen
   (20; bits BAND 2 and QUEUE 32), setParams (21; `MarginParams` with the six fields its code
   reads: speedPpm, slowWindow, exitRatePpm, exitDay, exitGapCap, exitGenerationsMax); the
   exit queue (the owner's leaving rule) with its slice cut at one atom of each reserve;
   events 8, 12, 14, 16, 17; a take's result gains `stopped` alone. Everything of margin
   answers stage 1's `margin not open`. P1 replaces this clock and band with the tested ones.
   New or re-scripted for what stays: `proportion-enter-clock` (a slice of the queue moves
   rule 4b's figure by 7 atoms between a read and the entry: 1,060,930,942 then
   1,060,930,949), `exit-queue-floors` (the floor of one atom), `timeless-2` (a level fill
   past the year 2033, so TimeMatters is red at step 13).
4. b1fd913442: THE CLOCK STEP OF AN EMPTIED POOL REFUSES `overflow`; it stopped the program
   in the logarithm's assertion. No play empties a reserve; stage 1's planted MinPoolIgnored
   does, and the stress crate plays it. Red in stress since the merge (seen at cc74f2cf0b and
   at 59ab68729f), green now; hand test `the_clock_step_of_an_emptied_pool_refuses`, seen red
   with the line off.
5. 1f363bf5c6: THE JUDGE EXACT. The four carried differences are out (stage 1 is aligned).
   PINNED, each from a run:
   - several makers at one price: asks of 100,003 and 200,004 at 150.25, a buy of 1,000,000
     and a buy of 200,000 that fills the level whole: the last maker holds 30,050,602 quote
     here, 30,050,600 there (there each part of each fill is rounded down and the market
     keeps the atoms; here the last in the generation is paid what is left). After the first
     take, a part fill, every balance is equal. (The coordinator's figures for this kind,
     1,301/1,402 + 1 kept against 1,301/1,403, are of another stream; these are of mine.)
   - the protections: 23 steps of eight streams (27 of ten before): the two plain streams
     `tested-ask-filled-whole` and `tested-bid-filled-whole` agree at every step now;
   - a leaver's last base atom; a newcomer and the fee pot: as before.
   A take handing under ten thousand atoms is refused by both now (no finding any more).
   Lend orders left the judge with the model's; the file `tested-lend-orders-in-part` left
   with them and comes back with lending. The eight tested files that read the protections
   say `config.open` 2 (the protections' bit alone) where they said 63.

GATES AT THE TIP (1f363bf5c6): the model's suite 103 tests, 0 failed; `ex-vec check` 140
vectors, 0 failed; coverage 36 rules and 27 refusal texts, 0 not covered; faults 130 caught,
11 with no family (each named by a test), 0 still passing; the judge 25, 0 failed; rustfmt
clean. THE CRATES THAT DEPEND ON THE MODEL, each built in a target folder of this tree:
plugin and mock 123 tests, 0 failed; the terminal view 23, 0 failed; stress 4, 0 failed; the
service `ex` with its chain tests and the join type-checked for wasm32-wasip1 (a placeholder
stood in for the built page `ui/dist/index.html` and was removed). NOT RUN: the service's
chain suite (`tests/run.sh` builds and runs in another tree with that tree's psitest).

NOT TOUCHED, AND STALE BY ONE WORD: `packages/user/Ex/README.md`, "Not built", says rule 4c is
built "without what stage 2 puts before its figure, the action's own clock step and its
covers": the covers are gone from this model; the line is the service's to change.

## 20 Dec, 16:29: PART 1, FIRST PIECE: the declared shapes, and the deviation in the clock row

PART 1 is the clock and the trade protections in the tested shape (the averages and the
deviation, the limit, the surcharge and its pot, the hand-over that knows the fee, the grid):
my notes of 19 Dec, 23:57 and 20 Dec, 00:15 hold the tested model's lines and figures.

THE SHAPES PART 1 DECLARES, as sent to the coordinator at JOB 1's end and passed by him word
for word to the service's builder and to the second model builder (part 2, in its own tree).
They are held exactly; a change goes to him BEFORE its commit.
A. `open` bit 2 = the trade protections (clock, limit, surcharge, grid). Bit 32 = the exit
   queue. The eight tested files that read the protections say `config.open` 2.
B. The clock row, one a market, written at most once per market and block time:
   market u32, time u32, slow i64, variance u128, sample i64, sum i128.
C. Event 8 `clockChanged`: market u32, slow i64, time u32, variance u128, sample i64, sum i128.
D. `MarginParams`, the six in place and two appended: speedPpm, slowWindow, exitRatePpm,
   exitDay, exitGapCap, exitGenerationsMax, surchargeCapPpm (30,000, on fee and surcharge
   together; at most 500,000), deviationFloorPpm (2,500). CONSTANTS, no rows: the sample 300 s,
   the variance's window 3,600, the horizon 3,600 (the stored sum and variance are in their
   units); 4 bands a deviation; the surcharge from the 5th band; growth 1,000; the unit is the
   market's fee; the fee-aware hand-over on; 6,196 for a millionth in the logarithm.
E. `poke(market u32)`: anyone; the market's clock step and nothing else; `no market`.
F. A take's answer: `fee` is all the taker paid on top, the surcharge in it; stage 2 adds
   `surcharge u64` beside `stopped`.
G. The surcharge pot: a row of its own a market (market u32, base u64, quote u64), beside the
   fee pots, counted in a share's worth with them, its atoms in the pool's token row. Event 9
   `surchargeChanged`: market u32, base u64, quote u64 (the pots after the action). ADDED
   TODAY, a detail of G and no change of it: in an action's fixed order event 9 stands right
   after event 1 (`poolChanged`); the order is 0, 16, 8, 12, 1, 9, 2, 4, 3, 14, 5, 6, 17.

THE COORDINATOR'S TWO ANSWERS OF 20 DEC (his; not the tested model's and not the owner's
words; the first "told to the owner"):
1. A MARKET MADE BETWEEN TWO WHOLE SAMPLES: the running sum starts as if the pool had stood
   at its first price since the sample began; the tested case (a market made at a whole
   sample) unchanged. Why it was asked: the tested model's clock starts at 0, so it has no such
   case; read plainly, a market made 10 s before a sample's end has a first sample thirty times
   too low and a deviation of many times the price for hours.
2. THE WORDS of the two refusals: "not on the grid at this distance from the average", and
   `nothing done` for a take the limit stops whole.

WHAT THIS PIECE BUILDS
- `src/clock.rs` `Deviation { variance, sample, sum }`: the tested model's `update_averages`
  with `vol_twap` on (model.rs:853-881) and `sigma_q32` (:912-915), line for line: chain time
  cut in samples of 300 s; the running sum adds the price's logarithm times the seconds it
  stood; at a sample's end the sample is the sum over 300 (toward zero), the variance takes a
  twelfth of the square of its change and keeps eleven twelfths; the first two ends in a gap
  take a sample, every further one only decays; one deviation is the root of twelve
  variances, at least `deviationFloorPpm` times 6,196. `Deviation::at` is answer 1 above.
- The clock step moves the three figures with the average, from the same price over the same
  gap (`stage2.rs` `clock_step`); `createMarket` starts them; event 8 carries them; the
  clock's query answers them and the computed `deviation`.
- The step check works them again from the state before (C2), and holds a market made by
  the action to its pool's price and to answer 1.
- The two parameters, with rule 21's condition `surchargeCapPpm` at most 500,000.
- AS SHAPES ONLY, so that they are final for those who build beside this: the take's
  `surcharge` (0), the surcharge pot's row and query (empty), event 9 (not sent). The
  surcharge that fills them is the next piece. Nothing reads `speedPpm` in the tested form
  yet either: the limit is still rule 9b's band, default 25,000, until the piece after.

COMPARED WITH THE TESTED MODEL (the judge, `the_deviation_is_the_tested_models_on_its_own_
prices`): this model's `Deviation` is fed the tested model's own pool as it stood before each
step and its own clock, over the eight streams that read the protections and one stream with
gaps of every kind (inside a sample, over one end, over two, and over many: 7,777 and 86,400
seconds): after each of
the tested model's 12 clock steps the variance, the last sample, the running sum and the
deviation are the same figure for figure. Fed the price the step LEFT instead (the slip), it
fails at `tested-limit-buy`, step 4 (sum 1,883,138,106,240 against 1,880,678,400,660).

THE VECTOR `clock-first-sample` (answer 1, with figures): the market made at 1,190, ten
seconds before the sample's end: `sum` 8,275,192,065,950, which is 290 times the price's
logarithm 28,535,145,055. A take at 1,195; a poke at 1,200 ends the sample: `sample`
28,536,180,366, variance 89,322,405,560, one deviation at its floor 15,490,000 (0.25%). A poke
at 1,500: `sample` 28,597,263,761, variance 311,013,640,932,265, one deviation 61,091,437
(nearly 1%).
PLANTED: `FirstSampleFromNothing` (the sum starts at nothing: first sample 952,206,813, one
deviation 27,582,938,241, the price 86 times over; the step check says so where the market is
made) and `DeviationNotStepped` (the clock step leaves the three figures). Both are caught by
the clock family's vectors and held by two hand tests with these figures.

PINNED, NOTHING NEW. STILL TO BUILD OF PART 1 after this piece: (b) the limit in the tested
form (BUILT: the section after this one), (c) the surcharge by bands with its pot, event 9 and
the hand-over that knows the fee, (d) the grid. The judge's list of 23 steps is what they
close.

THE PLAN FOR (c) AND (d), FOR WHOEVER CONTINUES (written 17:01 with (b)'s commit; nothing of
it is built). The shapes are final (A to G above): build INTO them; a shape that must change is
told to the coordinator BEFORE the commit. No new rule: a hole is answered by the tested code.

(c) THE SURCHARGE BY BANDS, ITS POT, EVENT 9, THE HAND-OVER THAT KNOWS THE FEE.
- Where the tested model does it (`T/`, read only):
  `model/r4.rs:329-349` `r4_schedule`: for the token handed in, `e0 = log2_q32(k) - (slow >>
  16)` (base handed in) or `+` (quote handed in); band `j` begins where that token's reserve
  is `exp2_int((e0 + j * sig / 4) >> 1, 2^40)`, `sig` = one deviation (`Deviation::one` here:
  four bands a deviation); its rate is `rate(f, 1, j + 1)`; the list ends at the first band
  whose rate is the cap; `stop` is (b)'s limit.
  `dirfee.rs:199-216` `surcharge` and `rate`: nothing through the fourth band; from the fifth
  `unit * (2^((outer - 4) / 4) - 1)` in Q32, rounded down, `unit` = the market's fee;
  `rate = min(f + surcharge, surchargeCapPpm, 500,000)`: fee and surcharge TOGETHER under the
  cap.
  `model.rs:985-1047` `route_dir` with `split`: band by band; a whole band of room `cap`
  (atoms handed in up to the band's end) costs `ceil(cap * rate / (10^6 - rate))` on top; the
  last, partial band nets `floor(rem * (10^6 - rate) / 10^6)`; each leg ends at the nearest of
  the band's end, the hand-over to the next level and the limit, with the reserve of the token
  handed in EXACTLY there (as (b) ends a leg at the limit); of each band's fee
  `floor(fee * f / rate)` is the fee pot's and the rest the surcharge's (`:1025-1027`); a
  level fills at the market's fee, never with a surcharge; stopped with no level left: the
  loop ends.
  `model.rs:965-974` `v_lim_fee`: the hand-over to a level counts the band's rate:
  `isqrt(muldiv(muldiv(k, p or 1/p), 10^6 - f, 10^6 - rate)) + 1`, at most the plain one.
- Where it goes here: `src/model.rs`, the take loop (`while l.left > 0 && l.used < max`), its
  two pool legs (the buy leg is the one that reads `band.buy`, the sell leg `band.sell`): the
  band's end as one more bound beside the limit; `leg_fee` with the band's rate; the fee's
  part to `fx`/`fy` and the rest to `Market2.surcharge` (`src/stage2.rs`); `TakeMore.surcharge`;
  event 9 `SurchargeChanged` right after event 1 whenever the pot moved. `src/clock.rs` takes
  the schedule beside `stops`. The pot COUNTS IN A SHARE'S WORTH with the fee pots (G):
  `Market::totals()` (`src/model.rs`) is the one measure of rule 4's conversion and 4b's
  figure; the exit queue's slice and its claim (`src/stage2.rs`), `exitPool`, and the step
  check's pool-row equation (`src/check2.rs`; the atoms lie in the pool's token row). The
  entry's conversion leg and a limit order's pool leg are pool legs like a take's: the same
  schedule (the tested rule is per pool leg; the tested model has no one-sided entry).
- Which pinned steps it closes: ALL 23 (the judge's `PINNED`). After (b) the pool, the
  average, the base and the quote agree in 22 of them; 12 differ in the fee (the first line of
  each of the five `tested-surcharge-*` streams; `tested-limit-buy` 0, 4, 10; `-sell` 0, 4, 8;
  `-order-beyond` 1) and 11 only in the pots those fees left. The one that differs in amounts
  is `tested-surcharge-ask-reached-early` step 1: the hand-over (there 2,628,644 base through
  the pool and 171,356 from the order; here all 2,800,000 through the pool). The judge's
  `finding_far_from_the_average_the_tested_model_adds_a_surcharge` and the fees in
  `the_limit_cuts_a_take_at_the_same_atom_in_both` (3,800,866 here, 91,954,509 there) become
  agreements; the reader must then compare the surcharge pot too.
- What to plant (each red in a vector of its family and in the judge): the surcharge booked
  to the fee pot; a band charged the rate of the band before it; the cap applied to the
  surcharge alone; the bands measured from the pool's price instead of the average; the
  hand-over by price alone; the pot left out of a share's worth; event 9 not sent.
- To redo with it: rule 4c's bound in `proportion-enter-band-edge` (its note and `most` say
  the fee of the trade in between adds no more than `feePpm`: with a surcharge it is
  `surchargeCapPpm`, and the pot is in the row), and `tests/hand2.rs`
  `the_figure_rises_by_the_band_and_the_fee_in_a_block`.

(d) THE GRID.
- Where the tested model does it: `model/r4.rs:211-233` `grid_bits` and `grid_ok`, called by
  its `post`; `params.rs` `Params::r4()`: `grid_n` 10, `grid_d0_ppm` 10,000, `grid_kmin` 4; the
  distance is measured from the slow average's price (`ref_price_q48`). Take the place of the
  check among `post`'s refusals from that function's own order.
- Where it goes here: `src/model.rs`, `placeLimit`'s price checks (where `bad price` and
  `would cross` are refused), under bit 2. The refusal's words (the coordinator's, 20 Dec):
  "not on the grid at this distance from the average". The three numbers are not among the
  eight declared parameters: as constants they change no shape; as parameters they are a
  shape change (appended after the part 2 builder's), to be asked before the commit.
- Which pinned steps it closes: none of the 23. It turns the judge's
  `finding_far_from_the_average_an_order_must_be_on_a_coarser_grid_there` into an agreement
  (an ask at 631/4, 5.2% over the average: refused there, rests here; at 632/4 taken by both).
- What to plant: the distance measured from the pool's price; one bit too many far out; the
  grid asked of a price near the average too. A vector: an ask off the grid refused, the next
  price on it accepted, the same price accepted near the average.

## 20 Dec, 17:01: PART 1, SECOND PIECE: the limit in the tested form

WHAT IT IS, IN A TRADER'S WORDS. The pool will not be traded further from its slow average
than a set distance in one go. At the default the price stops 5.127% over the average for a
buyer and 4.877% under it for a seller; as the average follows the pool, the stop moves on. A
take the stop cuts is filled as far as it goes and says so (`stopped` 3); at the stop a take
that way is `nothing done`; the other way always trades. Orders in the book are not bounded.

WHAT THIS PIECE BUILDS
- `src/clock.rs` `stops(k, slow, speed)`: the tested `r4_schedule`'s `stop` for both tokens:
  with `lk = log2_q32(k)` of the market's KEPT product, `s = slow >> 16` and
  `d = speed * 6,196`: the base reserve stops at `exp2_int((lk - s + d) >> 1)`, the quote
  reserve at `exp2_int((lk + s + d) >> 1)`. It REPLACES rule 9b's straight band (a price
  within `speed` ppm of the reference reserves' price) and the reference reserves themselves.
- `speedPpm` defaults to the tested 50,000 (it was 25,000).
- A pool leg ends with the reserve of the token handed in at or under its stop. A leg the stop
  cuts ends with that reserve EXACTLY at the stop, as the tested model's does: a cut buy gets
  the base that `ceil(k / stop)` leaves and pays `stop - Y`, not the cost of those base atoms.
- I14 (the step check) is now in reserves, read with the product the leg itself began with
  (an exit queue's slice in the same action's clock step sets the product before the legs).
- The clock's query answers `sellLimit` and `buyLimit` (0 when the limit is off) in place of
  `referenceReserves { base quote }` (agreed with the coordinator before the commit; nothing
  but `vectors/README.md` read the old name: the plugin, its mock, the terminal view and the
  stress suite do not).

FIGURES (the usual pool of the vectors, 1,000,000,000 base and 100,000,000,000 quote, at its
average): the stops are 1,025,313,763 base and 102,531,376,354 quote. The largest buy under the
stop is 24,688,797 base for 2,531,376,337 quote (one base atom more would cost 2,531,376,442);
a buy the stop cuts gets the same 24,688,797 and pays 2,531,376,354. A sell stops after
25,313,763 base, for 2,468,879,665 quote. (Vector `band-edge`; `tests/hand2.rs`
`a_pool_leg_ends_at_the_band_to_the_atom` works them out again.)

COMPARED WITH THE TESTED MODEL
- `tests/clock.rs` `the_limit_is_the_tested_reserve`: on the tested model's first pool
  (1,000,000,000 and 150,000,000,000) `stops` gives its two figures, 1,025,313,763 and
  153,797,064,531.
- The judge, `the_limit_is_the_tested_models_on_its_own_pool_and_average`: `stops` fed the
  tested model's own kept product and slow average after each of the 33 steps of the eight
  streams that read the protections gives the two reserves at which its schedules stop. With
  50,001 for the speed (the slip) it fails at the first step (1,025,314,276 against
  1,025,313,763).
- The judge, `the_limit_cuts_a_take_at_the_same_atom_in_both`: a buy of 30,000,000 is cut to
  24,688,797 base for 3,797,064,531 quote in both, a sell of 40,000,000 to 25,313,763 base for
  3,703,319,497 quote in both. The fees differ (3,800,866 here, 91,954,509 there: the
  surcharge, piece (c)).
- The pinned list: still 23 steps, and now of one kind. In all 18 steps of the three
  `tested-limit-*` streams the pool, the average, the base, the quote and the part through the
  pool are the same in both (before this piece the pools stood apart from the first cut on).
  What is left is the surcharge: 12 steps differ in the fee, 11 only in the pots it left, one
  of the 12 (`tested-surcharge-ask-reached-early`) also in the hand-over. All of it is (c).

PINNED, EACH WITH ITS REASON
1. A take is asked in BASE atoms here; the tested model's in the atoms handed in. So a buy
   the stop does not cut pays the cost of its base atoms and may leave the quote reserve some
   atoms under the stop (17 in `band-edge`); one more base atom costs more than that room:
   `nothing done`. Stage 1's shape, not changed by this part.
2. The conversion leg of a one-sided `enterPool` is bounded by the stop and pays for its
   atoms (it is not topped up to the stop). The tested model has no one-sided entry.
3. `speedPpm` 0 switches the limit off for the market, as rule 9b and table P had it.
   (CORRECTED 17:14: this is the tested model's own switch too, `r4_schedule` sets a stop only
   while `speed_ppm > 0`; the line first said the tested model had none. Not a departure.)
4. Rule 4c's bound for a caller stays `(10^6 + speedPpm) / (10^6 - speedPpm)`: the two stops
   are a ratio of e^(2 * speedPpm / 10^6) apart, which is under it for every speed (1.10517
   under 1.10526 at 50,000). Vector `proportion-enter-band-edge`, with new figures.
5. `tests/fuzz2.rs`, the fourth kind of stream: `exit queue busy` must be reached at least
   once (it was five times; the streams moved with the limit and reach it twice).

PLANTED: `LimitLegByBase` (a cut buy pays for its base atoms alone: 7 vectors fail, 5 of the
band's family; the hand test finds the quote reserve at 102,531,376,337; the judge finds
3,797,064,505 quote for 3,797,064,531). `BandTwice` and `RefFromPool` as before, now on the
stops.

## 20 Dec, 17:14: PART 1, (c) FIRST PIECE: the bands' arithmetic, held to the tested model's

ORDER OF (c)'s PIECES: (1) this one, the arithmetic alone, nothing calls it yet; (2) a pool
leg pays by the bands, with the surcharge's pot, event 9 and the pot in a share's worth, in
ONE piece (the pot cannot be filled before a leg pays a surcharge, and an empty pot cannot be
tested red; once filled it must be counted, or the pool's row holds atoms no rule owns);
(3) the hand-over that knows the fee.

WHAT IT BUILDS (`src/clock.rs`): `surcharge(fee, outer, cap)`, `rate(fee, outer, cap)` and
`schedule(k, slow, one deviation, (fee, cap, speed), base handed in)` with `Schedule { bands,
stop }` and its `at(reserve)`: the tested `DirFee::surcharge` and `rate`, `Sched` and
`r4_schedule`, line for line, with the numbers of `Params::r4()` as constants (four bands a
deviation, surcharge from the fifth band, doubling each deviation) and the market's fee as
the unit.

FIGURES (fee 1,000 ppm, cap 30,000): the surcharge of bands 1 to 4 is 0; of bands 5, 6, 7, 8:
189, 414, 681, 1,000; of 12, 16, 20: 3,000, 7,000, 15,000; of 23: 25,908; from 24 on the cap.
The usual pool at its average with one deviation at its floor (0.25%): a buy pays the fee
alone until the quote reserve is 100,125,071,528 (one deviation out), then 1,189 ppm, 1,414
from 100,156,363,845, ... and 30,000 from 100,721,300,879 (5.75 deviations out, the price
1.45% over the average); the stop is at 102,531,376,354. 21 bands.

COMPARED WITH THE TESTED MODEL (the judge,
`the_bands_are_the_tested_models_on_its_own_pool_average_and_deviation`): `schedule` fed the
tested model's kept product, slow average and deviation after each of the 33 steps of the
eight streams gives its schedule for both tokens, band for band (21 bands each at the first
step). With the cap at 30,001 or the fee at 1,001 (the slips) it fails at the first step.

A CONSEQUENCE OF THE TESTED ARITHMETIC, NOT A RULING: a leg pays `min(fee + surcharge, cap,
500,000)`. A market's fee may be up to 100,000 ppm and the cap is a parameter (default
30,000): where the cap is UNDER the market's fee, a leg away from the average pays the cap,
less than the fee, and a leg toward it the fee. The tested model never runs a fee over its
cap. A condition tying the two would be a new rule; none is made here.
(ANSWERED BY THE OWNER, 22 Dec, 17:12: no leg pays less than the market's fee. The section of
that hour, at the end of this file.)

## 20 Dec, 17:42: PART 1, (c) SECOND PIECE: a pool leg pays by the bands; the surcharge's pot

WHAT IT BUILDS. Under bit 2 every pool leg pays the rate of the band it is in.
`stage2.rs schedule2` gives a leg its bands (`clock::schedule` on the market's kept product,
its slow average, one deviation and its fee; flat at the market's fee where bit 2 is closed
or the leg goes toward the average). `model.rs legs()` asks it once a round: a leg ends where
its band ends, exactly as it ends at the limit (the reserve of the token handed in is exactly
the band's end; a buy's last leg of a band may then hand quote in for no base atom, the cost
of standing exactly on the tested model's line), and the next round goes on at the next
band's rate. A leg pays `ceil(part * rate / (1,000,000 - rate))` on top; of it
`floor(that * feePpm / rate)` is the market's and goes to the fee pot (all of it where the
rate is not over the fee), the rest to the SURCHARGE POT: `Market.sx`, `Market.sy`, atoms in
the pool's token row beside the reserve and the fee pot. A level's fill pays the market's fee
alone, as before.

THE DECLARED SHAPES, as declared (16:29), now live: a take's `fee` is all the taker pays on
top and `surcharge` the part of it that went to the pot; event 9 `surchargeChanged [market,
base, quote]` follows event 1 in every action whose pot moved (a take, a limit order's pool
leg, an entry, an exit, a slice of the queue); the query `surchargePot`. Nothing declared
changed.

THE POT IN A SHARE'S WORTH (declared at 16:29: "counted in a share's worth with the fee
pots"): every rule that reads or moves a fee pot for a share does the same to the surcharge
pot, each pot rounded by itself: `inProportion`'s answer and an entry's price (up), what a
leaver is paid at once and what a slice puts aside for the queue (down), I1's row equation
(reserve + fee pot + surcharge pot + what is put aside), the check that a share's worth never
falls (now also the surcharge pot per share), and I12 for the slices. The dust of gone
generations still goes to the fee pot alone.

WHO ELSE PAYS BY BANDS: the conversion of a one-sided entry and a limit order's pool leg are
pool legs like a take's. Their answers have `fee` alone (the surcharge is in it); event 9
tells the pot.

FIGURES (the `surcharge-*` vectors, the usual pool 1,000,000,000 base and 100,000,000,000
quote, fee 1,000 ppm, cap 30,000, one deviation at its floor):
- a buy of 4,000,000 base pays 401,606,426 quote and 841,448 on top: 402,446 fee and 439,002
  surcharge, through the fee's own stretch and nine bands; 100,000 more in the block pay
  52,391 on top of 10,081,495, of it 42,258 surcharge; a sell back pays the fee alone;
- a sell of 4,000,000 base pays 8,341 base on top, of it 4,333 surcharge;
- a buy as far as the limit (24,688,797 base through the pool, an ask of 2,000,000 on the
  way): 61,505,212 on top of 2,733,376,354, of it 58,710,335 surcharge;
- with 13,228,906 in the pot, 1,010,101 new shares pay 13,363 for their part of it, and a
  leaver with 500,000,000 of 1,001,010,101 shares is paid 6,614,453 of 13,242,269;
- a slice of 347,222 shares takes the pot from 13,228,906 to 13,224,313.
`tests/hand2.rs a_pool_leg_pays_the_rate_of_each_band_it_crosses` does the buy's and the
sell's arithmetic by hand from the bands, and holds each planted fault's figure.

COMPARED WITH THE TESTED MODEL (the judge). Its sides now carry the fee pots and the
surcharge pots apart, and a take's surcharge. Of the ten further streams,
`tested-surcharge-buy`, `tested-surcharge-sell`, `tested-limit-buy`, `tested-limit-sell`,
`tested-ask-filled-whole` and `tested-bid-filled-whole` agree at EVERY step: the answer, the
fee, the surcharge in it, every balance, the pool, both kinds of pot, the average. The steps
that differ fell from 23 to 7, in four streams, and every one of them is the hand-over, the
next piece: `tested-surcharge-ask-reached-early` (the tested model leaves the pool for the
order earlier: 2,628,644 base through the pool and 171,356 from the order; here still all
2,800,000 through the pool), and `tested-surcharge-ask-whole`, `-bid-whole` and
`tested-limit-order-beyond`, where both take the same order whole and the same base and
quote through the pool, but cut the pool's travel at another reserve, so one band's fee is
rounded up in two other parts: one atom of fee or surcharge (1,163,032 here, 1,163,031
there; surcharge 3,580 and 3,581; 88,065,498 and 88,065,499), which the later steps of the
last stream only carry in the pot. They stay pinned, word for word, until the hand-over
knows the fee.

PINNED DEPARTURES, each with its reason:
1. THE POT IS PAID OUT WITH THE SHARES. The tested model books the surcharge to a pot of its
   own and never pays it out; it has no entry or exit that reads it. Here the atoms are in
   the pool's row, so some rule must own them: the declared shape (16:29) gives them to the
   shares, like the fee pot. The judge's streams have no entry or exit after a surcharge, so
   nothing of it is compared there; the `surcharge-pot-*` vectors and I1, I12 hold it.
2. AN ENTRY'S CONVERSION AND A LIMIT ORDER'S POOL LEG PAY BY BANDS. The tested model has one
   routing for every pool leg (`route_dir`); here they are three callers of the same legs.
   No `surcharge` field in their answers: none was declared.
3. RULE 4c's BOUND, restated: the most an entry in proportion can be asked for is bounded
   with `surchargeCapPpm / (1,000,000 - surchargeCapPpm)` where the market's fee stood
   (`proportion-enter-band-edge`).
4. THE TIMELESS PAIR (`timeless-2`) sets `surchargeCapPpm` to the market's fee: a surcharge
   is priced from the clock's figures, so with the default cap the two runs differ by
   design.
5. THE FEE OVER THE CAP, exactly as tested, no condition tying the two: vector
   `surcharge-fee-over-cap` (fee 50,000 ppm, cap 30,000) shows the play: a buy of 1,000,000
   base away from the average pays 3,095,880 on top of 100,100,101 quote (the cap, all of it
   to the fee pot), a sell of 500,000 toward it pays 26,316 base (the fee). With "a trade
   never pays less than the market's fee" the buy would pay 5,268,427. The question is with
   the owner; that one vector and `clock::rate` change with his answer.
   (ANSWERED, 22 Dec, 17:12: it pays 5,268,427. This departure from the tested arithmetic is
   the owner's, and acts only where the fee is over the cap: the section of that hour.)

FAULTS (family `surcharge`), each caught by a `surcharge-*` vector and held by hand:
`SurchargeToFeePot` (all of it in the fee pot: 841,448 and 0), `BandRateOfBandBefore`,
`CapOnSurchargeAlone` (the cap on the surcharge alone: more than 58,710,335 at the limit),
`BandsFromPool` (bands measured from the pool itself: no surcharge ever), `SurchargePotLeftOut`
(a leaver paid nothing of the pot: it stays 13,242,269), `SurchargeEventNotSent`.

READERS OF `Market` THAT HAD TO CHANGE (it gained `sx`, `sy`): the client plugin's preview
(`client-plugin/src/preview.rs`) and the service's chain tests (`tests/src/proportion.rs`, two
places) build a stage 1 market by hand; each now says `sx: 0, sy: 0`. The plugin, its mock,
the terminal view and the stress suite were built and run at this piece; the service's chain
tests were changed by reading and NOT built here.

NEXT: (c) third piece, the hand-over that knows the fee (the tested `v_lim_fee`): a pool leg
goes on only while the pool's price with its band's rate beats the next order's with the
market's fee. It closes the seven pinned steps. Then (d), the grid.

## 20 Dec, 17:58: PART 1, (c) THIRD PIECE: the hand-over that knows the fee; no stream differs

WHAT IT BUILDS. An order's fill pays the market's fee alone; a pool leg pays its band's
rate. So where the band charges more, the pool is left for the order EARLIER: once the
pool's price with its band's rate is no better than the order's price with the market's fee.
`math.rs base_limit_at` and `quote_limit_at` are the tested `v_lim_fee`, line for line:
before an ask at `p` the pool is left at the base reserve
`isqrt(floor(floor(K / p) * (1,000,000 - feePpm) / (1,000,000 - rate))) + 1`, before a bid
at the quote reserve `isqrt(floor(floor(K * p) * (1,000,000 - feePpm) / (1,000,000 - rate)))
+ 1`; never under the hand-over by the price alone (stage 1's), and exactly that one where
the rate is not over the fee, so stage 1 and every market with bit 2 closed are unchanged.
`Bound::PriceAt(price, fee, rate)` carries it into `buy_pool_leg` and `sell_pool_leg`. The
rate is that of the band the pool stands in when the leg begins; a leg that ends at its
band's end is followed by a round that asks again with the next band's rate. Two callers: a
take's and a limit order's legs (`legs()`), and the conversion of a one-sided entry.

FIGURES (the usual pool, K = 10^20, fee 1,000 ppm, an ask of 2,000,000 at 101):
- by the price alone the pool would be left at the base reserve 995,037,191; where its band
  charges 4,000 ppm it is left at 996,534,614 = isqrt(floor(990,099,009,900,990,099 *
  999,000 / 996,000)) + 1;
- `surcharge-hand-over`: a buy of 4,500,000 takes 3,465,386 from the pool and 1,034,614
  from the ask; by the price alone all 4,500,000 would go through the pool, at up to 8,000
  ppm;
- `surcharge-hand-over-bid`: a bid at 99: the limit is the quote reserve 99,648,478,549, the
  pool buys 3,527,615 base and the bid 972,385;
- `surcharge-enter-hand-over`: an entry of 1,000,000,000 quote converts through the pool to
  the same reserve 996,534,614, then takes 1,499,988 from the ask.
`tests/hand2.rs the_pool_is_left_for_an_order_where_its_band_charges_more` does the
arithmetic and holds both plants.

COMPARED WITH THE TESTED MODEL: NO STEP OF ANY STREAM DIFFERS. The judge's table of pinned
steps (23 before the bands, 7 after them) is EMPTY: at every step of the ten further
streams the answer, the fee, the surcharge in it, every balance, the pool, the fee pots, the
surcharge pots and the average are the tested model's. `tested-surcharge-ask-reached-early`
now takes 2,628,644 base through the pool and 171,356 from the order, as there; the one
atom of fee or surcharge in the three other streams is gone with the hand-over's place.
`the_hand_over_that_knows_the_fee_is_the_tested_models` plants the hand-over by the price
alone and finds that stream different again at its take. What the judge still holds as
FINDINGS, each a test of its own: the grid far from the average (part 1 (d), next), the
least take, several makers at one price.

FIGURES THAT MOVED BY THE HAND-OVER'S PLACE: `surcharge-cap`'s buy pays 61,505,211 on top
(61,505,212 in the piece before): the ask on its way is taken at another reserve, so one
band's fee is rounded up in two other parts.

FAULTS (family `surcharge`): `HandOverByPrice` (a take's pool leg left for an order by the
price alone), `EnterHandOverByPrice` (an entry's conversion likewise).

PINNED: nothing new. The entry's conversion follows the take's rule (departure 2 of the
piece before: one routing for every pool leg, as the tested model has).

NOT TOUCHED, AND WHY: whether a resting order "crosses the pool" (TS A2: `bid_crosses_pool`,
`ask_crosses_pool`) is still asked by the price alone. The tested model has no such
question (its limit orders route, then rest), so there is no tested line to follow, and no
rule is made here.

NEXT: (d) the grid (the tested `grid_bits` and `grid_ok`): far from the average an order's
price must be on a coarser grid; the refusal comes in `placeLimit` under bit 2. It turns the
judge's grid finding into an agreement.

## 20 Dec, 18:07: PART 1, (d): the grid far from the average

WHAT IT BUILDS (the tested `grid_bits` and `grid_ok`, with the numbers of `Params::r4()` as
constants in `src/clock.rs`: 10 bits, 1%, never under 4). An order's price has a ten-bit
mantissa. Within 1% of the slow average it may use all ten bits; one fewer for each doubling
of the distance (over 1%: nine; 2%: eight; 4%: seven; 8%: six; 16%: five; 32%: four), never
under four. A price that may have b bits is on the grid when its mantissa's last 10 - b bits
are zero. The distance is `|price - average|` as a part of the AVERAGE, the average read as
the tested model reads it (`slow_price_q48`, its `ref_price_q48`). Under bit 2 `placeLimit`
asks it of the price the order would rest at, right after `bad price` and before anything
else (the tested model's `post` asks it first), for a posted order and for a limit order
alike, and refuses: `not on the grid at this distance from the average` (the coordinator's
words, 20 Dec). Checked when an order is placed; an order that rests stays where it is when
the average moves away. The three numbers are constants: no declared shape changes; the
refusal's text is new in `placeLimit`'s list.

FIGURES (the average at 100): an ask at 100.125 (mantissa 801) rests; at 105.5 (844), 5.5%
away, seven bits: refused, 844 is not a multiple of 8; at 106 (848) it rests; a bid at 94.5
(756) is refused, at 94 (752) it rests. After a buy that takes the pool to 104.12 in one
block the ask at 105.5 is still refused: 1.3% from the pool, 5.5% from the average. With
bit 2 closed it rests. `tests/clock.rs the_grid_is_coarser_far_from_the_average` holds the
bits at 0.125%, 1.5%, 3%, 5.5%, 10%, 20%, 40%, 300%, and under the average.

COMPARED WITH THE TESTED MODEL: the judge's finding 13 is an AGREEMENT now
(`far_from_the_average_an_order_must_be_on_a_coarser_grid_in_both`): from the tested
model's own pool an ask at 631/4 and one at 636/4 are refused by both, at 632/4 it rests in
both; with one bit too many planted here 636/4 rests here. The ten further streams still
agree at every step.

A CONSEQUENCE, NOT A RULING: the price is asked of every `placeLimit`, also of a limit order
whose remainder would be returned and never rest (the tested `post` asks first, whatever
follows). `band-enter-and-order`'s limit order far over the market had its price at 112.5
(mantissa 900: six bits there, not a multiple of 16) and was refused; the vector now says
112 (896) and its figures are what they were. So someone who uses a limit order as a
capped market order far from the average must round the cap to the grid there. Whether
such an order should rather be taken with its price moved to the grid (the tested model
has a `grid_snap`, the nearest price on the grid going away from the market, but its `post`
does not use it) is the owner's to say; nothing is built from it.

NOT PORTED, AND WHY: the tested model's price table spans sixteen octaves (`tick_ok`);
this model keeps stage 1's range of prices. Its `grid_symmetric` is false in `Params::r4()`
and is not built.

FAULTS (family `grid`), each caught by a `grid-*` vector and held by hand in
`tests/hand2.rs an_order_off_the_coarser_grid_is_refused`: `GridFromPool` (the distance
from the pool's price), `GridOneBitMore`, `GridNearToo` (the last bit refused beside the
average too).

PART 1 IS WHOLE WITH THIS: (a) the declared shapes and the deviation, (b) the limit, (c) the
surcharge by bands with its pot, event 9 and the hand-over that knows the fee, (d) the
grid. What the judge still holds apart from agreements, each a test named `finding_...`:
several makers at one price are paid the rounding differently; a newcomer pays for the fee
pot here; a leaver holds one base atom more here after the last collect. And the departures
pinned in the sections above.

## 20 Dec, 16:24: MARGIN PART 2: THE DECLARED SHAPES (positions, interest, the rate; only the shapes are built)

AMENDED by the section of 20 Dec, 16:49 below: the ladder's span, the step row's `ratio`, and
`off the ladder` dropped. Where the two differ, that one stands.

`model/src/margin.rs` holds every shape below as a type or a constant; nothing reads them yet
(every margin action still answers `margin not open`). The service and the page are built
from this section. The arithmetic follows in later commits and its vectors pin it; a shape
that has to move after this commit is said at the top of the commit that moves it.

FROM: the coordinator's brief of 20 Dec (the owner's words are in the section of 16:07) and
the tested model T (`Params::r4()`). Words: `d` the token a position owes, `c` the market's
other token; `u` the position's units; `sd`, `shares` of the token's `Debt` row; `R(s)` the
ladder's figure of step `s` (over 2^48; the step's own `ratio` where that is not 0); `x_d`,
`x_c` the pool's reserves; `k` its kept product; `F` = 1,000,000 + the market's `feePpm` +
`penaltyPpm` + `maintMarginPpm` (T `fee_factor`: 1,057,000 at the defaults and a fee of 0.1%).

### The bit

Bit 1 of `open` and `built` (`params::bit::MARGIN`, the name the crate already had). Closed:
every margin action answers `margin not open` as today. `setOpen` with bit 1 and without
bit 2 is `missing part` (T's margin was tested with its protections; the 5.5% is 1.1 times
the speed limit). Never cleared once set (`missing part`), as bits 2 and 32.

### The actions: NONE IS ADDED

There is no borrow action, no repay action, no level and no leverage (the owner, 20 Dec).
- `take(market, mode 1, side, amount, worstPrice, atLeast)`: a margin take. The same fills,
  fee, least take and refusals as mode 0, paid from and into the sender's MARGIN rows. It
  hands over the token `h` (quote for a buy, base for a sell). What the margin row of `h`
  lacks is BORROWED from the pool's row first. What it receives pays the debt back first if
  it is the token owed.
- `placeLimit(market, mode 1, side, amount, limit, kind)`: a margin order. The part that
  trades at once is a margin take. The part that rests is funded from the margin row of `h`,
  and what the row lacks is borrowed WHEN THE ORDER IS POSTED. The order's row and event 4
  say `kind + 2` (2, 3). It never lends.
- `claim`, `cancel`, `cancelAll` of an order whose `kind` is 2 or 3: what they pay goes to
  the owner's margin row of the market, then pays debt back if it is the token owed.
- `toMargin(market, token, amount)`: spot row to margin row; pays debt back first if `token`
  is the token owed. Never refused for the position.
- `toSpot(market, token, amount)`, `withdrawMargin(market, token, amount)`: margin row to the
  spot row, or to the sender's own balance. Must leave 1.25.
- Every one of these makes the market's clock step first (C1; for `claim`, `cancel` and
  `cancelAll` this is new, and only for a margin order), so the debt is up to the second
  before it is read.
- After every one of these the sender's position is FILED AGAIN. Nobody else's action files
  it (a fill of a resting margin order is paid to the PAID row, as every maker's; it reaches
  the margin row with the owner's own claim or cancel).

### The rows

- MARGIN BALANCE: the Tokens row `ex.<account>.17.<market>`, one a token, terms 0x25, as
  `Address::margin` has it. No row of `ex`. Collateral is this row: never pooled, also while
  it backs a loan.
- `Position`, by (account, market): `token` (the one owed), `step` i32, `units` u128,
  `principal` u64, `cost` u64. No row when nothing is owed. One a person a market, so one
  debt in one token.
- `Step`, by (market, token owed, step): `units` u128, `locked` u64 (the members' counted
  collateral, which stays in their own rows), `members` u32, `ratio` u128 (0 in this part;
  T `RatioLevel.ratio`, written by part 3). No row when nobody is filed there.
- `Debt`, by (market, token): `sd` u128 (all owed with interest, atoms times 2^32), `shares`
  u128, `rate` u128 (a second, times 2^64), `rateTime` u32, `time` u32 (up to when interest
  is in `sd`), `earned` u128 (interest charged so far, times 2^32: the pool's, outside the
  curve), `residual` u128 (rounding of payments, times 2^32), `steps` u32 (occupied steps).
  Both rows of a market are made with the market, or by its first clock step with bit 1
  open: `rate` = `rateInitialPpm` a year, `rateTime` = `time` = that moment.
- THE POOL'S ROW holds `X + FX` less what is lent: exactly
  `X + FX + (earned + residual - sd) / 2^32` (a whole number at all times).
- An order's row: `kind` 2 or 3 for a margin order. No other row changes.

### The ladder (constants of the port, not parameters: stored steps are indices into it)

T `tick_table(1, 100, 700)`: step 0 is 2^48, upward `p + floor(p / 100)`, downward
`floor(p * 100 / 101)`, steps -700 to 700. Positions are filed on even steps only (T
`ratio_stride` 2: about 2% apart). A unit is 2^-16 of an atom at the first loan of a token.
- counted collateral of a position: `ceil(u * R(step) / 2^64)` atoms of `c`.
- FILED AT the greatest even step whose counted collateral is at most the margin row of `c`.
  What the row holds above it stays the person's and is not counted.
- owed: `ceil(ceil(u * sd / shares) / 2^32)` atoms of `d`.

### The parameters, appended to `MarginParams` after part 1's two, in this order (u32 each)

| name | default | what |
|---|---|---|
| `openMarginPpm` | 1,250,000 | the 1.25: collateral counts at 1,000,000 / this in the opening test |
| `maintMarginPpm` | 55,000 | T `maint_margin_ppm`: in `F` |
| `penaltyPpm` | 1,000 | T `penalty_ppm`: in `F` (the charge itself is part 3's) |
| `debtLimitPpm` | 500,000 | T `debt_limit_ppm`: a token's debt against the pool's reserve of it; 0 none |
| `stepCapPpm` | 1,000,000 | T `level_cap_ppm`: scale of a step's capacity; 0 none |
| `stepsMax` | 16 | T `max_ratio_levels` (32 there, and here until 25 Dec): occupied steps a token; from 1 to 16 |
| `minBorrow` | 10,000 | T `min_borrow`: least loan of one action, atoms |
| `ratePeriod` | 3,600 | T `rate_period`, seconds |
| `rateGainPpm` | 125,000 | T `rate_gain_ppm` |
| `rateMaxStepPpm` | 50,000 | T `rate_max_step_ppm`: 5% of the rate a period |
| `rateTargetPpm` | 105,573 | T `util_target_ppm`: the part of the reserve lent at which the rate rests |
| `rateFloorPpm` | 5,000 | T `rate_floor`: 0.5% a year |
| `rateCeilingPpm` | 5,000,000 | T `rate_ceiling`: 500% a year |
| `rateInitialPpm` | 50,000 | T `rate_initial`: 5% a year |
| `rateCatchupMax` | 512 | T `max_catchup_steps` |

A rate a year in parts per million is `(ppm << 64) / (1,000,000 * 31,536,000)` a second.
`bad params`: `openMarginPpm` under 1,000,000; `ratePeriod`, `rateTargetPpm`, `rateFloorPpm`
or `stepsMax` 0; `stepsMax` over 16 (since 25 Dec); not floor <= initial <= ceiling.

### The tests (all T's; `z` is never 0 or less)

- THE OPENING TEST (T `creation_ok`, collateral counted at 1/1.25), against the pool alone,
  as it stands BEFORE the action's own trade (in T the borrow precedes the trade), the new
  loan already in `sd` and `shares`: `z = x_d - ceil(sd / 2^32)`;
  `shares * R(step) * z^2 * 10^6 * 10^6 >= k * F * sd * 2^32 * openMarginPpm`.
- THE DEBT LIMIT: `ceil(sd / 2^32) <= floor(x_d * debtLimitPpm / 10^6)`.
- A STEP'S CAPACITY (T `level_cap`): `m = floor(floor(shares * R * 2^16 / sd) * x_d * 10^6 /
  (x_c * 2^48))`; the step's debt `ceil(ceil(stepUnits * sd / shares) / 2^32)` is at most
  `floor(stepCapPpm * x_d * (m - 10^6) / (2 * m * 10^6))`, and 0 when `m <= 10^6`.
- THE LINE (T `r4_failing_levels` with nobody lending by order): `z = ref_d - ceil(sd /
  2^32)`, `ref_d` the reserve of `d` a pool of product `k` holds at the slow average (T
  `ref_reserve`); `shares * R * z^2 * 10^6 >= k * F * sd * 2^32`.
- WHEN: a loan new or enlarged: `too many steps`, the opening test, the debt limit, the
  step's capacity, the line. Anything that takes from the margin row of `c` while a debt
  stands (`toSpot`, `withdrawMargin`, the resting part of an order): `too many steps`, the
  opening test (its refusal is `collateral in use`), the capacity, the line. What adds
  collateral or pays debt back is never tested. A margin TAKE that borrows nothing is never
  refused by the opening test, whatever it leaves (the owner: under 1.25 "I cannot access
  collatearl except for market sells").

### Interest and the rate, at the market's clock step (the first action of a later second)

After the average moves and before the exit queue's slice, for each token, with `dt` the
seconds since the row's `time`: `charged = floor(sd * rate * dt / 2^64)`; `sd` and `earned`
grow by it. Then, `periods = floor((now - rateTime) / ratePeriod)` whole periods:
`util = min(floor(ceil(sd / 2^32) * 10^6 / x_d), 10^7)`; at most `min(periods,
rateCatchupMax)` steps, ending at the first that changes nothing:
- debt at its limit (`shares > 0` and `ceil(sd / 2^32) >= floor(x_d * debtLimitPpm / 10^6)`):
  `rate + floor(rate * rateMaxStepPpm / 10^6)`, held to [floor, max(ceiling, rate)];
- else `dev = rateGainPpm * (util - rateTargetPpm) / rateTargetPpm` (toward 0), held to
  plus and minus `rateMaxStepPpm`; `next = rate + rate * dev / 10^6` (toward 0), held to
  [floor, max(ceiling, min(rate, next))].
`rateTime` grows by `periods * ratePeriod`. The rate steps also while nothing is owed.
WHO IS PAID: T books interest to relay equity outside the curve (`equity_interest`) and no
action of T pays it out. Here it is `Debt.earned`, with T's figure. Moving it to where
share-holders are paid is NOT built and is asked of the coordinator.

### A payment of debt (T `do_repay`, by parts per million of the units)

Whenever the sender's own action leaves its margin row of `d` holding `P` atoms while it
owes `O`: `ppm = min(10^6, floor(P * 10^6 / O))`; `n` = all units at 10^6, else
`floor(u * ppm / 10^6)`; nothing when `n` is 0; `removed` = `sd` when `n` is all shares,
else `min(ceil(n * sd / shares), sd)`; `pay = ceil(removed / 2^32)` atoms go from the margin
row to the pool's row; `sd -= removed`, `shares -= n`, `residual += pay * 2^32 - removed`.
(T's parts per million leave up to a millionth of the debt in the row beside it.)

### Events (8 and 9 are part 1's; 12, 14, 16, 17 stay)

- 10 `positionChanged`, to the account only: `account`, `market`, `held` [base, quote] (the
  margin rows after the action), `token` (owed; 0 with `units` 0: nothing owed), `units`,
  `step`, `principal`, `cost`. Once for the sender when its margin rows or position changed.
- 11 `debtChanged`, to everybody: `market`, `token`, then the `Debt` row whole in its field
  order. Once for each token whose row changed.
- No event for a `Step` row: r4 section 9 gives no debt per step, and nothing a page shows
  needs it.
- In the fixed order of one action 11 follows 1 and 10 follows 3 (where the old model's 7
  and 10 stood): 0, 16, 8, 12, 1, 11, 2, 4, 3, 10, 14, 5, 6, 17. Part 1 says where its 9 goes.

### Answers and transfers

- `take`'s answer gains, after `stopped` and part 1's `surcharge`: `borrowed` u64 (atoms of
  the token handed over that were borrowed), `repaid` u64 (atoms of debt paid back).
  `placeLimit`'s answer gains the same two after `returned`. Both 0 in mode 0.
- Transfers (`w`, label), each naming the market only: `move` "Margin transfer" (the three
  moves); `borrow` "Margin borrow" (pool row to margin row, before the trade or placement
  that hands it on); `repay` "Margin repayment" (margin row to pool row, after what brought
  the token). A margin take's and order's own transfers are stage 1's with the margin row in
  the spot row's place.

### Refusal texts (T's text beside each; the order is the order they are tested in)

After stage 1's own for the action, and `margin not open` (bit closed, or `mode` above 1):
`not this market's token` (a move); `insufficient funds` (a move of more than the row
holds); `owes the other token` (T "borrow: the account owes the other token");
`borrow too small` (T "borrow: amount or level": under `minBorrow`); `off the ladder` (the
collateral reaches no step for this debt: T's level out of its grid, "position: collateral
funds"); `too many steps` (T "position: ratio level cap"); `under the opening margin` (T
"borrow: below the creation bound"); `collateral in use` (T "withdraw: below the creation
bound"); `over the debt limit` (T "borrow: above the debt limit"); `step full` (T "... the
level is at its capacity ..."); `under the maintenance margin` (T "... its own level would
be past the edge"); `pool is lent out` (a payment the pool's row cannot make for what it has
lent: a take, a loan, an exit, a claim of the exit queue; in a stream through the judge it
is a failed test, T never lets a reserve fall under its debt); and, UNTIL PART 3,
`a cover is due and part 3 is not built` (after the action some step is past its line: no
vector holds it, a stream that meets it is a failed test).

### What the page shows a trader: stored or computed

1. WHAT THEY OWE: computed, `ceil(ceil(units * sd / shares) / 2^32)`, from `Position.units`
   and the token's `Debt` (event 11). Between events it grows by
   `floor(sd * rate * seconds / 2^64)` on `sd`.
2. THEIR COLLATERAL: stored, the margin row of the other token (event 10's `held`). The
   counted part is computed, `ceil(units * R(step) / 2^64)`.
3. THE INTEREST THEY PAY NOW: computed, what they owe times `rate * 86,400 / 2^64` a day
   (`Debt.rate` is the present rate).
4. THE PRICE AT WHICH SOME COLLATERAL WOULD BE SOLD TO COVER: computed from `Position.step`
   and the `Debt` row, T's line (break-even with `F`), quote atoms a base atom:
   owing quote (collateral base): at or under `sd * 2^32 * F / (shares * R(step) * 10^6)`;
   owing base (collateral quote): at or over `shares * R(step) * 10^6 / (2^32 * sd * F)`.
5. UNDER 1.25: computed, the opening test above on the step as filed, from `Position`,
   `Debt`, the pool (event 1) and the parameters. It moves with the pool and with interest,
   so it is stored nowhere.
The step itself is shown to nobody; the page needs it for 4 and 5 only.

### What the position cost

`principal`: atoms of the token owed that were borrowed and are not yet paid back (interest
is never in it). `cost`: atoms of the other token those were traded for. Entry price, quote
a base: owing base `cost / principal`; owing quote `principal / cost`.
- a take that borrows `B` of the `need` it hands over and receives `got`: `principal += B`,
  `cost += floor(got * B / need)`;
- a loan of `B` taken when an order is posted: `principal += B`, `cost +=` what `B` fetches
  at the order's price, rounded down (an ask: quote; a bid: base);
- a payment of `n` of the position's `u` units, by whatever brought it: both fall by
  `floor(figure * n / u)`; at the last unit both are 0 and the row is gone;
- interest, moves of collateral, other people's trades: neither moves.

### Readings where T's shape and the owner's words had to be joined (none is a new rule; each is asked)

- T borrows, then trades in a second action. Here one take does both, so the step is filed
  from the margin row AFTER the trade's receipt, and T's tests read the pool BEFORE the
  trade, as T's borrow does.
- A move of the token owed into the margin row pays back (T's repay with the person's own
  funds). The old model did the same (its M2).
- T's withdrawal is its `SetLevel` downward and is tested by its creation bound: so "must
  leave 1.25" is the opening test, not a second figure.
- THE LADDER'S SPAN is T's: 1.01^-700 to 1.01^700, a factor of 1,059 either side of one atom
  of collateral for one atom of debt. A market whose price in atoms lies outside it can file
  no position (`off the ladder`). T's markets were all inside. Asked, not mended.

## 20 Dec, 16:49: MARGIN PART 2: THE SHAPES AMENDED (the ladder's span, the step row's `ratio`, one text dropped)

Three changes to the section of 16:24, each told to the coordinator before this commit. Nothing
read what they change: the service is on part 1 and the page reads no step.

1. THE LADDER SPANS EVERYTHING. The coordinator's decision of 20 Dec, as a matter of capacity:
   not a rule of T's and not the owner's words. T's ladder ends at 1.01^700 either way, a
   factor of 1,059 between an atom of collateral and an atom of debt; a whole-unit token
   against one of 8 decimals at a price near 1 is already outside it. T's own construction is
   carried on (the same base, the same rounding, every 2nd step kept) to `LADDER_SPAN` = 4,460
   steps of 1% each way: 1.01^4460 is over 2^64, so any ratio two 64-bit amounts can have lies
   on it. `LADDER_TICKS` = 700 stays as T's own span, whose 1,401 figures stand unchanged in
   the middle. Stored steps stay signed even numbers from the middle, now -4,460 to 4,460.
   - `R(s)` IS STATED OVER 2^112 from here on (`FINE` = 64 bits more than T's 2^48). From step
     -700 up it is T's figure times 2^64; above 700 T's upward recurrence `p + floor(p / 100)`
     goes on over 2^48. Under -700 the downward recurrence `floor(p * 100 / 101)` goes on from
     T's figure of step -700 times 2^64 (over 2^48 nothing is left of a step down there).
   - So every formula of 16:24 that has `R` carries 2^64 more on its other side:
     counted collateral `ceil(u * R(step) / 2^128)`;
     the opening test `shares * R * z^2 * 10^6 * 10^6 >= k * F * sd * 2^96 * openMarginPpm`;
     the line `shares * R * z^2 * 10^6 >= k * F * sd * 2^96`;
     the page's cover price, owing quote: at or under `sd * 2^96 * F / (shares * R * 10^6)`,
     owing base: at or over `shares * R * 10^6 / (2^96 * sd * F)`.
     In T's span each is T's figure to the atom.
   - A step's capacity: from -700 up it is the formula of 16:24 with T's own figure
     `floor(R / 2^64)`; under -700, `m = floor(floor(shares * R * 2^16 / sd) * x_d * 10^6 /
     (x_c * 2^112))` with the finer `R`. `stepsMax` is unchanged.
   - The port holds the 4,461 figures as a table made by the recurrence (16 bytes each, 71,376
     bytes); filing is a binary search in it.
2. THE STEP ROW'S `ratio` is a 256-bit figure (as the exit queue's `acc`) over 2^112, the scale
   of `R`: a member's counted collateral is `ceil(units * ratio / 2^128)`; 0, and always 0 in
   this part, is the ladder's own figure for the step. It was a u128 over 2^48, which holds no
   step under -700. It STAYS a stored field because part 3 needs one: T's cover in part
   (`T/model/r4.rs:471`) leaves a level's members the collateral it did not charge and writes
   the exact collateral a unit on the level, a figure between two of the ladder's that the
   step's number does not say (T refuses a cover that would lower it). T's figure times 2^64
   is this one.
3. `off the ladder` IS DROPPED from the refusal texts: the ladder spans everything, so no
   action can fall off it. Collateral under the lowest step is no collateral at all: `under
   the opening margin` for a loan, `collateral in use` for taking out, the part 3 failure
   otherwise.

## 20 Dec, 17:07: MARGIN PART 2: THE ARITHMETIC AS BUILT (bit 1 is built; forced covers are not)

`built` is 35 (MARGIN 1, BAND 2, QUEUE 32). Everything of the sections of 16:24 and its
amendment is in `model/src/margin.rs` under "the arithmetic", wired into `model.rs` (`take`,
`place`, `settle`, the three moves, `send`) and `stage2.rs` (`clock_step`, `set_open`,
`more2`). What a port needs beyond those two sections:

- ORDER INSIDE AN ACTION that names a market with bit 1 open: the clock step (the average;
  then, for each token, interest and the rate's whole periods; then the queue's slice); the
  sender's position leaves its step; the loan, if the margin row lacks what the action hands
  over (transfer `borrow`, pool row to margin row); the action's own transfers with the margin
  row where the spot row stood; the loan's books (`sd`, `shares`, the position's units,
  `principal`, `cost`); the payment, if the margin row now holds the token owed (transfer
  `repay`); the position is filed again from the margin row alone; the tests, in the order of
  16:24, against the pool as it stood BEFORE the action's own trade. Any refusal refuses the
  whole action.
- THE POOL'S ROW (I1'): `X + FX + EXITDUE - lent`, `lent = (sd - earned - residual) / 2^32`, a
  whole number at all times (checked after every step: `margin: lent`).
- A margin row is debited only in an action of its own account (`fault: margin`).
- Event 11 once for each token whose `Debt` row changed (so a clock step with debt sends it:
  `sd`, `earned`, `time`; a rate period: `rate`, `rateTime`). Event 10 once for the sender
  when its position or either of its margin rows of the market changed.
- UNTIL PART 3: after every accepted action that names a market, each occupied step is held
  to the line at the slow average; if one fails the action is refused `a cover is due and part
  3 is not built`. No vector holds that text.
- `pool is lent out` is said by the transfer guard when the pool's row cannot pay because of
  what it has lent. No vector and no test holds it: what an exit does while the pool is lent
  is part 5's.
- `openMarginPpm` 1,000,000 makes the opening test the tested model's own creation test.

THE VECTORS (`vectors/stage2/margin-*`, seven files; rules MG1 to MG7 are the seven points of
the design in the order of the brief: custody, one position, the implicit loan, filing, the
1.25, orders, interest and the rate): `margin-sell-borrows`, `margin-buy-borrows`,
`margin-loan-refusals` (every refusal of a loan in its turn; the collateral that passes at
the pool and not at the average is found by the script), `margin-order`, `margin-rate`,
`margin-far-near-one` (steps 1,890 and -1,818), `margin-far-atom-ratio` (steps 2,936 and
-2,864). Figures the vectors pin: a sale of 10,000,000 base at 0.1% hands over 10,010,011 and
borrows all of it; a purchase of 3,000,000 against a debt of that size pays 2,999,998 (the
tested model's parts per million: 2 atoms stay in the row beside what is left owed).
`open-bits-each` now has bit 1: alone it is `missing part`, with BAND it opens and is never
cleared.

THE TESTS (`model/tests/margin.rs`): each play is run clean and then once for every fault
planted in the model that it names, and the check it names must be the one that turns red.
After every accepted action of a play the invariants hold and a picture kept by events 10 and
11 alone equals a fresh read (`tests/common/picture2.rs`). Planted, 31, each seen red:
`MgBorrowsAll`, `MgCollateralPooled`, `MgFiledAbove`, `MgCostNotKept`, `MgOpeningAtOne`,
`MgPoolAfterTrade`, `MgOwesBoth`, `MgMinBorrowOff`, `MgDebtLimitOff`, `MgStepCapOff`,
`MgStepsMaxOff`, `MgOutUntested`, `MgStepNotLeft`, `MgPositionEventSkipsMoves`,
`MgInterestByTheHour`, `MgInterestNotBooked`, `MgDebtEventLate`, `MgRateOneStep`,
`MgRateLimitIgnored`, `MgPaymentRoundsUp`, `MgCostStaysAtPayment`, `MgResidualDropped`,
`MgUnitsRoundDown`, `MgLineAtSpot`, `MgCoverSilent`, `MgOrderLoanAtFill`, `MgClaimToSpot`,
`MgRestCounted`, `MgLadderEndsAtT`, `MgLadderFigureOff` (all with no family: held by these
tests; 27 of them also fail at least one vector), and `MgOpensWithoutBand` (family
`open-bits`).

THE JUDGE: the ladder. The tested model's table has 1,401 ticks and files positions on every
2nd; tick by tick, each even one is this model's figure of that step bit for bit (701
figures), and each odd one is no step here. Planted: one figure of the middle one more
(`MgLadderFigureOff`), seen at its step. Beyond 700 there is nothing of the tested model to
compare with: `tests/margin.rs` redoes the recurrence there.

NOT BUILT YET, in this order: `Debt.earned` counted in a share's worth (the coordinator's
ruling on who is paid the interest); the judge's margin streams (this model against the
tested model action by action). The random runs (`tests/fuzz2.rs`) do not open bit 1.

## 20 Dec, 17:17: PART 1 (f58c2336ab) MERGED INTO MARGIN PART 2: what the two say together

- `MarginParams`, and so event 16 and `setParams`: the six of before, part 1's
  `surchargeCapPpm` and `deviationFloorPpm`, then this part's fifteen from `openMarginPpm`
  to `rateCatchupMax`: 23 fields.
- The fixed order of one action's events: 0, 16, 8, 12, 1, 9, 11, 2, 4, 3, 10, 14, 5, 6, 17
  (11 right after part 1's 9; 10 after 3, as declared). The line of the 16:24 section that
  left 9 open is this one now.
- A take's answer: `stopped`, `surcharge` (part 1's), then `borrowed`, `repaid`.
- Every stage 2 vector was written again by the model after the merge (148 files check).
  With part 1's `speedPpm` of 50,000 a second sale of 10,000,000 in the same block is no
  longer stopped at the band, so `margin-loan-refusals` refuses dave's whole loan of
  10,010,011 at each of its three steps; the texts are the same.

## 20 Dec, 17:20: MARGIN PART 2: THE INTEREST IS THE POOL'S, AND A SHARE'S WORTH COUNTS IT

The coordinator's ruling of 20 Dec on who is paid the interest: it is the tested model's rule
and r4 section 7's, the pool's (relay equity). `Debt.earned` stays as declared, and wherever
this model works out a share's worth it counts the interest charged so far, in whole atoms
(`floor(earned / 2^32)` of each token), as it counts the fee pot:
- rule 4b's read and rule 4c's figure: the proportion is `X + FX + E` to `Y + FY + E'`;
- rule 4's entry: the same proportion decides what is converted, the shares minted are the
  most for which `ceil(X * sh / T) + ceil(FX * sh / T) + ceil(E * sh / T)` fits the base held
  (and the same in quote), and the entrant's payment for `E` goes into the fee pot beside its
  payment for the pot. `earned` itself does not move.
- Planted: `MgEarnedNotCounted`. `tests/margin.rs`: after a year of interest a newcomer's
  entry leaves a share worth no less in either token (red with the fault); the checker's own
  statement of 4c counts it too. Vector `margin-interest-share`.
CARRIED, not built: what a LEAVER is handed of the interest (leaving while lent, part 5). An
exit today pays reserve and fee pot by shares as before; the interest stays the pool's.

## 20 Dec, 17:29: MARGIN PART 2: THE JUDGE'S MARGIN STREAMS (this model against the tested model, loan by loan)

`model/judge/judge.rs`, "margin, part 2: streams with loans". Two streams go through this
model and the tested model, and after every step the two are compared: every person's
balance of each token, the pool, its product, the fee pots and the shares (as before), and
for each token the debt (`sd`), its units, the rate and since when, the interest earned, the
rounding of payments, every occupied step (units, counted collateral, how many stand there)
and who stands where with how many units. All equal, to the atom and to the unit.

THE MAPPINGS:
- CUSTODY, the one allowance: the tested model takes a position's counted collateral out of
  the wallet and holds it for the level; here it stays in the person's own margin row. A
  person's balance is spot plus margin rows here, the wallet plus what the level holds for
  them there.
- A LOAN: here one margin take borrows what its margin row lacks, trades, and files the
  position. There: `Borrow` of the same atoms at the step this model filed, BEFORE the trade
  (so its tests read the pool before the trade), then the trade.
- A PAYMENT: here the opposite margin trade, or a move of the token owed into the margin row.
  There: the trade, then `Repay` with the parts per million that remove the same units (a
  million when nothing is left).
- FILING: there `SetLevel` to the step this model filed, when it differs.
- TIME: the tested model charges interest when the block comes, this model at the first
  action of a later second; the debt, the rate and the interest earned are compared after
  that action. A stream never lets time pass twice with no action between.

THE STREAMS: owing base (two borrowers, interest over 3,000 s and over a day, the rate
stepping, a payment in part, collateral taken out, both closed) and owing quote (a purchase
with borrowed quote, a move of quote that pays part back, a sale that pays more, a move that
pays all). Sizes of 300,000 to 500,000 base keep the pool where neither model stops or adds
to the fee.

PLANTED in this model and seen, each as its own comparison: `MgCollateralPooled` (a
person's balance), `MgInterestByTheHour` (the debt), `MgUnitsRoundDown` (the units),
`MgRateOneStep` (the rate), `MgInterestNotBooked` (the interest earned), `MgResidualDropped`
(the rounding of payments), `MgStepNotLeft` (the steps), `MgPaymentRoundsUp` (no parts per
million remove the units we removed).

WHAT THE STREAMS DO NOT HOLD, said plainly:
- refused actions: this model's 1.25 is not a figure of the tested model, and the streams
  stay far above both tests. The refusals are held by `tests/margin.rs` and the vectors;
- a step beyond 700: the tested model has none (a second borrower with collateral over 1,059
  atoms a debt atom was refused there, `borrow: amount or level`, where this model files at
  step 708; the stream now stays inside);
- margin orders (the loan when the order is posted is this exchange's own), forced covers;
- no tested vector is written from these streams: the `margin-*` vectors are this model's
  own, and the judge says the model is the tested model's arithmetic on streams of its kind.

## 20 Dec, 17:32: MARGIN PART 2: THE PLAYS WITH FIGURES, ONE GAP FOR THE OWNER, AND WHAT OF THE TESTED MODEL DID NOT MAP

All figures are the model's, printed by `tests/margin.rs::the_figures_of_the_plays` (an
ignored test that asserts nothing; `cargo test --test margin -- --ignored --nocapture`). The
pool is the tested model's first: 1,000,000,000 base and 150,000,000,000 quote atoms (150),
fee 0.1%, tokens of 4 decimals, every parameter at its default.

1. THE LARGEST WAITING ORDER 1,000 OF ONE TOKEN CAN BACK.
   - 1,000 quote in the margin row (10,000,000 atoms): a waiting sale at 150.25 of at most
     50,237 base atoms (5.0237 base, 754.81 quote at its price). One atom more: `under the
     opening margin`.
   - 1,000 base in the margin row (worth 150,000 quote): a waiting purchase at 149.75 of at
     most 7,463,874 base atoms (746.39 base, 111,771.51 quote at its price). One atom more:
     the same text.
   So a waiting order is worth about three quarters of what backs it (75.5% and 74.5%), not
   four fifths: under the 1.25 the tested test already asks the fee, the penalty and 5.5%
   (1.057), which is 1 / (1.25 * 1.057) = 75.7%, and filing on steps 2% apart takes up to 2%
   of that.
2. A FULL STEP. One borrower, a waiting sale at 200, collateral worth `n` times the loan:
   - 2 times: at most 182,241,197 base (18.2% of the pool's base), at step 572;
   - 3 times: at most 329,810,295 base (33.0%), at step 612.
   What refuses the next atom is `under the opening margin` both times, NOT `step full`: the
   tested opening test reads the reserve less ALL that is owed, squared, so a loan of 18% of
   the reserve needs collateral of 2 times its worth. A step's capacity is
   `(m - 1) / (2 m)` of the reserve for collateral of `m` times the debt: 25% at 2, 33.3% at
   3, 37.5% at 4. With the 1.25 the opening test is the lower of the two up to about 3 times,
   so `step full` is met only by a step with collateral above 3 times its debt and debt above
   a third of the reserve. (In the tested model, without the 1.25, the capacity binds from
   about 2 times.) The debt limit is half the reserve.
3. UNDER 1.25, REDUCING BY MARKET. Ann sells 10,000,000 borrowed base on the least
   collateral that passes; ten minutes later a purchase of 20,000,000 lifts the price about
   4% from where she sold. She owes 10,010,021 base with 2,033,148,514 quote of collateral.
   A further margin sale of 1,000,000: `under the opening margin`. `toSpot` of 100,000,000
   quote: `collateral in use`. A margin purchase of 200,000 base by market: accepted; she
   owes 9,810,031 with 2,002,502,562 quote (199,990 paid back: the parts per million leave
   10 atoms of base in her row). Held by
   `under_the_opening_margin_one_can_only_reduce_by_market`, planted `MgOpeningAtOne`,
   `MgOutUntested`, `MgRepayHeldToOpening`.

A GAP, SENT TO THE COORDINATOR FOR THE OWNER (not mended, no rule made): `too many steps`
WITH NO LEVEL TO PICK. The tested model allows 32 occupied steps a token and its borrower
NAMES the level, so he can name an occupied one. Here the step follows from what the person
holds and owes. Once the allowed steps are all occupied, a new loan or a move of collateral
out is accepted only if it lands on an occupied step, a window about 2% wide. The play, with
the cap set to 1 so that one borrower fills it: bea stands on step 554; dan, borrowing the
same 10,000,000, is accepted with 1,025,000,000 to 1,073,000,000 quote of collateral beside
his proceeds, and refused `too many steps` with 900,000,000 AND with 1,200,000,000: more
collateral is refused. At the default of 32 this needs 32 different ratios among the
borrowers of one token; ratios from the 1.25 up to 3 times span about 41 steps. Nothing a
page has says which steps are occupied (no event carries a step's row). What the tested
model does is kept: the cap, and the refusal.

WHAT OF THE TESTED MODEL DID NOT MAP ONTO THE SEVEN POINTS, said plainly:
- THE LEVEL IS NAMED there (`Borrow`, `SetLevel`) and implicit here. Consequences: the gap
  above; the capacity's refusal there says "pick a higher one"; and there a person may lock
  more than the step needs, while here what the row holds above the step's counted
  collateral is simply not counted and is free to leave (a `toSpot` that does not lower the
  step is tested by nothing).
- THE PAYMENT'S PARTS PER MILLION are chosen by the person there; here they follow from what
  the margin row holds (`floor(P * 10^6 / O)`), which leaves up to a millionth of the debt.
- LENDING BY ORDER (the lend levels and the part of the line that reaches them), FORCED
  COVERS (and the exact ratio a cover in part writes on a step), LEAVING WHILE LENT: not in
  this part. The tested model's running totals (`cum_charged`, `cum_band`, `cum_equity`,
  `cum_residual`) are not kept.
- THE 1.25 is not in the tested model; `openMarginPpm` 1,000,000 gives its own test back.
- A MARGIN ORDER'S LOAN WHEN POSTED is this exchange's own; the tested model has no margin
  order.

## 20 Dec, 17:57: PART 2, WHAT WAS LEFT: the crates that read the model, and the streams with margin open

THE CRATES THAT USE THE MODEL BY PATH, built and run against ac7ca9196e, each in a target
folder of this tree, nothing of them changed:
- the client plugin and its mock (`ex-client-plugin`, `ex-mock-backends`): 123 tests, 0 failed;
- the terminal view (`ex-cli-view`): 23 tests, 0 failed;
- the stress driver (`stress`, a workspace of its own): 4 tests, 0 failed;
- the service `ex` with its chain tests and the join, TYPE-CHECKED for wasm32-wasip1
  (`cargo check -p ex --tests`; a placeholder stood in for the built page
  `ui/dist/index.html` and was removed): no error.
NOT RUN: the service's chain suite (`tests/run.sh` builds and runs in another tree with that
tree's tester). None of the four reads a type of margin part 2 yet: nothing broke, nothing
was mended on either side.

THE RANDOM STREAMS WITH MARGIN OPEN (`tests/fuzz2.rs`, flavour 4). The stream opens bit 1
(`setOpen 35`) and plays, beside spot takes, orders, the pool and pokes: funds into the
margin rows sized to back a loan; margin takes of up to three and a half times the
collateral (the opening test refuses near three), and of one who owes, the opposite trade
for an eighth to ten eighths of the debt; margin orders; moves out of a sixteenth to a half
of a row; blocks from the same second to a day apart. After every accepted action: every
invariant of the step check and both pictures against a fresh read, as in the other
flavours. Six seeds of 1,500 actions: 466 takes and 124 orders borrowed, 568 actions paid
debt back, 531 margin orders came to rest, 4,579 accepted actions found interest charged,
16 positions were open at once; `pool is lent out` was met 39 times (it had no test).
A STREAM THAT COMES TO A DUE COVER ENDS THERE BY NAME (`a cover is due and part 3 is not
built`): one of the six did, at its step 1,479; nothing after that state is claimed. Part 3
makes it go on.
PLANTED, the streams' own check: ten faults of part 2 are each reported by the invariant
they break (`MgInterestNotBooked`, `MgCollateralPooled`: I1; `MgResidualDropped`: the
debt's whole atoms; `MgRestCounted`, `MgFiledAbove`: custody; `MgStepNotLeft`: a step
nobody is filed on; `MgOwesBoth`: the books' alarm; `MgEarnedNotCounted`: 4c;
`MgDebtEventLate`, `MgPositionEventSkipsMoves`: the picture); with `MgCoverSilent` no
stream ends at a due cover (what the assertion that one does asks for). Seven faults break nothing
these seeds' invariants see and stay with their named checks in `tests/margin.rs`
(`MgUnitsRoundDown`, `MgPaymentRoundsUp`, `MgBorrowsAll`, `MgClaimToSpot`,
`MgCostStaysAtPayment`, `MgOutUntested`, `MgOrderLoanAtFill`). The flavours before 4 are
the same actions as they were (the new kinds weigh nothing there).

## 20 Dec, 18:01: PART 1 (cced467c5d) MERGED INTO MARGIN PART 2: the surcharge meets margin

Part 1's piece (c) (a pool leg pays by the bands; the surcharge's pot `sx`, `sy`; event 9; the
pot in a share's worth) merged into the tree that holds margin part 2 and its streams
(4b8a9095d4). Conflicts: this file (both sections whole, part 1's first), `model.rs` (the
entry's test of what the holding pays for), `scenarios2.rs` (both families of vectors), and
two timeless vectors. No vector was edited by hand: all were written again by the merged
model.

A SHARE'S WORTH counts each thing once: the reserve, the fee pot and the surcharge pot
(`Market::totals`), and the interest charged so far beside them (`Book::earned`), in the three
places that read it (the read `inProportion`, the entry's proportion, the entry's test of the
most shares the holding pays for) and in the step check of 4c. An entrant pays for its part
of the fee pot and of the interest into the fee pot, and for its part of the surcharge pot
into the surcharge pot.

WHAT THE SURCHARGE CHANGED IN MARGIN'S FIGURES (a margin take's pool leg pays it as any
take's does, so a margin take that moves the price away from the average hands over more
and borrows more). The vectors and plays written before this merge say the figures without
it; with it:
- a margin sale of 10,000,000 base (1% of the pool) pays 129,284 of surcharge beside the fee
  of 10,134, hands over 10,139,418 and borrows all of it (it was 10,010,011);
- the purchase of 3,000,000 that pays back moves toward the average: no surcharge; it repays
  2,999,998 as before;
- `margin-loan-refusals`: carol's row holds 2,056,000 base (it was 1,995,000), so that what
  her sale lacks is again under the least loan and `borrow too small` is shown; every other
  refusal of that vector is the one it was;
- `margin-far-near-one`: bob is filed on step 1,888 (it was 1,890); the far play of
  `tests/margin.rs` gives the buyer 4,500 of collateral (it was 4,000) to pass the opening
  test with the surcharge in what he owes;
- under 1.25 (the play of 17:32): he owes 10,139,428 with 2,059,148,514 of collateral, and
  after buying 200,000 by market 9,939,438 with 2,028,481,657.
The seven vectors of part 1's surcharge are written again too: their events 16 now list
margin's fifteen parameters and `built` says 35; no figure of theirs moved.

## 20 Dec, 18:12: PART 1 (cefd1f38d2) MERGED INTO MARGIN PART 2: the hand-over that knows the fee

Part 1's third piece of (c) merged on top of 655fe55e78. One conflict, this file (both whole,
part 1's first). Every vector written again by the merged model, none by hand. No figure of
margin's plays moved by it. THE MARGIN STREAMS MOVED: with the new hand-over the six seeds
are other streams, and none came to a due cover any more; the margin flavour's takes to the
band's edge are now purchases three times in four (the price trends up, those who owe base
come to their line), and one stream of the six ends by name again (seed 24, its step 909).
The fault of two debts of one account (`MgOwesBoth`) is reported by the books' alarm or by
the debt's units, whichever a stream meets first. The flavours before 4 are untouched.

## 20 Dec, 18:20: PART 1 WHOLE (408fca746a) MERGED INTO MARGIN PART 2: the grid

Part 1's (d), the grid far from the average, merged on top of f3d573aa52. One conflict, this
file (both whole, part 1's first). Every vector written again by the merged model, none by
hand. NO MARGIN PLAY'S ORDER MOVED: the margin vectors are byte for byte what they were, and
`tests/margin.rs` passes unchanged (its orders stand within the grid's reach of the average).
A margin order's price meets the grid as any order's does.
THE MARGIN STREAMS are other streams again, and this time none of the six seeds comes to a
due cover. The assertion that one does is taken out of `tests/fuzz2.rs` (it moved with every
change of the trade's arithmetic), and with it the stream check of `MgCoverSilent`: that the
name is given where a cover is due stays held by `tests/margin.rs`,
`a_cover_that_is_due_fails_the_stream`, with that planted fault. A stream that does come to a
due cover still ends there by name.

## 20 Dec, 18:14: MARGIN PART 3: THE DECLARED SHAPES (forced covers and no chase; only the shapes are built)

Part 3 is the forced cover, and no chase after one (r4 section 6). `src/cover.rs` holds the
types; this section the words. NOTHING OF IT RUNS YET: until the arithmetic lands, a state
that needs a cover still answers part 2's `a cover is due and part 3 is not built`. The
tested model ("T") is the same one, under `Params::r4()`.

WHAT TRIGGERS A COVER, as T has it (`T/model/r4.rs` `apply_r4`, `r4_covers`; `T/model.rs`
`step`, `catch_up_gap`). No keeper and no timer: a cover is made inside an action somebody
sends anyway.
1. WHICH ACTIONS: every action that names a market but an order's cancel (T: cancel and
   move). First the market's clock step, at the first such action of a block: the average,
   then interest second by second, and a step that comes to its line INSIDE the gap is
   covered at that moment for the least that holds to the gap's end (cause 0); then the rate;
   then the covers due at the new average, made before the exit queue's slice (cause 1).
   Then the action is tried on a copy: the steps that would be past their line AFTER it are
   covered FIRST, from the state as it stood, and then the action runs (cause 2). `poke` is
   such an action and does nothing else.
2. "DUE" is part 2's line (`margin::line_ok`, T `r4_failing_levels`): the step's collateral
   against the pool's reserve of the token owed AT THE SLOW AVERAGE less all that is owed,
   with the fee, the charge and the maintenance margin on top. Never the pool's own price,
   never the limit. A cover that buys from the pool moves the average by the pool's own move
   (T `TriggerRef::AverageWithCovers`), so one cover can make the next step due: hence rounds.
3. THE SENDER is not stopped by a cover. A cover is never refused; all due covers are made
   before the action's own effect, in at most `2 * stepsMax + 8` rounds (in part while more
   than 4 rounds are left, then whole steps), and the action goes on. It is refused only for
   itself: `under the maintenance margin` when it leaves a step of its own making past the
   line.

A COVER NEVER NEEDS A NEW STEP. T's cover in part puts what is left of a step back under the
SAME step number with the exact ratio written on it; the whole cover removes the step. No
cover is held to `stepsMax`, and the count of occupied steps never rises by one.

HOW MUCH (the owner, 20 Dec: "it only has to sell enough to move the group into safety"):
T's least cover. `n / 2^20` of every position on the due steps is covered, `n` the least for
which the steps are back inside the line after the action (found by halving, 20 trials);
raised so that at least `coverMin` atoms are bought. Where a cover in part cannot be made (T's
six "partial:" refusals), the steps are covered whole.

THE PARAMETERS, appended to `MarginParams` after part 2's fifteen (24th and 25th):
| name | default | T |
|---|---|---|
| `coverMin` | 10,000 | `min_order` as `r4_least` reads it |
| `chaseWindow` | 600 | `nochase_window`, seconds; 0: off |
`penaltyPpm` (1,000) and `maintMarginPpm` (55,000) are part 2's. T's `min_cover` (on) and
`trigger_ref` (the average, with covers) are not parameters here: they are how it is built.

THE ROWS. One new row; no field is added to an old one.
- `Chase` (T `NoChase`), keyed (market, token): `top`, `low` (the pool's price before and
  after the cover, as the clock's `lq`: log2 of quote a base, Q32), `since`. `token` is the
  token the cover bought from the pool, which is the token a trade back hands the pool.
  Older than `chaseWindow` it says nothing.
- `Step.ratio` (part 2 kept the field for this) is written by a cover in part.
- `Position` is cut pro rata (`units`, `principal`, `cost`), as a payment cuts it.
- `Debt.residual` of the token SOLD gains the cover's rounding (T's `residual` and
  `surplus_dust` of that token), in whole atoms.
- THE INDEX THE OWNER ASKED FOR ("an index that tracks debt/collatearl by account so we can
  quickly find least collateralized"): the `Step` rows ARE that index. They are keyed
  (market, token owed, step); a step is collateral a unit of debt, so the rows of a token
  stand in the order of how well they are backed, and there are at most `stepsMax` (32; 16
  since 25 Dec) of
  them. The cover tests each occupied step's own line: at most 64 rows read for a market (32),
  no position scanned. (After a cover in part a step's written ratio stands above its
  number's, so the lowest number is not always the least backed: the test reads the ratio,
  not the number.) To find the people on a due step the service keeps `Position` under a
  SECOND KEY (market, token owed, step, account): one range read. Its cost: one more index
  entry written whenever a position is filed.

FILING MEETS A WRITTEN RATIO (the coordinator's reading of point 4 of part 2's brief, 20 Dec;
not the owner's words, not T's: there the borrower names the level and takes its ratio). A
person is filed on the ladder's step for his collateral; where that step carries a written
ratio above what he has, on the next one down that he reaches. His own action can so land on
a new step and meet `too many steps`; a cover cannot. A vector shows it.

THE EVENTS: 7, 13 and 15. The fixed order of one action becomes
0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 3, 15, 10, 14, 5, 6, 17.
- 7 `chaseChanged` (market, token, top, low, since), to everybody: the `Chase` row a cover
  wrote. After 8, the clock it belongs to.
- 13 `coverMade` (market, token, cause, time, bought, sold, fee, charge, fromPool, crossed,
  partPpm, accounts), to everybody: one for each purchase a cover made (T `Batch`), in the
  order made. `token` is the token owed, `bought` what was bought of it and paid back; `sold`
  what it cost in the other token, the fee in it, the charge not; `charge` the 0.1%; `cause`
  0, 1, 2 as above, `time` the moment (inside the gap for cause 0); `crossed` what the covers
  of the other token paid of it in the same round (T crosses whole covers of both tokens at
  the pool's price before them); `partPpm` 0 for whole steps. It names no step and no
  account. A COVER IS NOT A `traded`: the tape shows it from this event (price `sold /
  bought`), and the transfers of a cover name no trade.
  (21 Dec: the event has a thirteenth field, `seq`, and the tape's ring keeps the cover's
  row under it: "A FORCED COVER IS A ROW OF THE TAPE" at the end of these notes.)
- 15 `covered` (account, market, token, sold, repaid, charge), TO THE ACCOUNT ONLY: one for
  each position a cover touched. `sold`: atoms of the other token that left his margin row,
  the charge in it; `repaid`: atoms of the token owed he owes less (what he owed before less
  what he owes after, as the page shows both); `charge`: his part of the 0.1%, atoms of the
  token sold. THE PAGE'S HISTORY ROW ("Forced cover: sold 0.021 BTC, repaid 1,328 USD, charge
  ...") is this event; the charge is taken in the token sold, as T takes it, and the page may
  say it in either token at the cover's own price `sold / repaid`.
- 10 `positionChanged` FOLLOWS 15: its shape is part 2's, but it is now sent for every
  account whose margin rows or position the action changed: each covered account once, in
  the order of its first 15, then the sender if not among them. So the position left after a
  cover is event 10's, absolute, and the picture keeps positions by 10 alone as before.
- 8 `clockChanged` is sent when a cover moved the average; 11 `debtChanged`, 1, 2, 3, 4 as
  ever for the rows a cover changed.
ORDER AMONG ACCOUNTS: events 15 follow the covers as made; on one step, `Position`'s second
key. The model's accounts are names and the service's are numbers: a vector with two people
on one step is to be compared as the harness maps names, or as a set.

THE ANSWERS: `take` and `placeLimit` gain `covers` (u32) AFTER `repaid`: how many events 13
the action made before its own effect, in any mode. No other answer changes.

THE READ FOR THE TRADER'S LINE: `coverLine(account, market)` answers, for one who owes,
`token`, `at`, `inADay`, `dueAt`. `at` is the price at which some of his collateral is sold,
given as the two reserves (base, quote) of a pool of the market's kept product standing at
it; the reserve of the token owed is exact (the least at which his step passes `line_ok`,
found by halving on that same test, interest up to the read's time counted), the other is
the product over it. It is a price OF THE SLOW AVERAGE (event 8), not of the pool: the cover
is due when the average passes it, falling for one who owes quote, rising for one who owes
base. `inADay` is the same with a day's interest more at the stored rate: the per-day figure
the page shows is the difference. `dueAt` is the chain time at which interest alone makes it
due with the average, the pool and the rate standing (0: not within a year). No page works
any of it out.

NO CHASE (r4 section 6, the owner: "the market maker shouldn't follow a liquidation sell off
immediately"). After a cover that bought from the pool, a trade back (one that hands the pool
the token the cover bought) is held to the price before the cover, falling in a straight line
to the pool's own over `chaseWindow`; the pool keeps the difference. T charges it as bands
(`nc_sched`: 16 bands between the pool's reserve and its reserve at the standing price; a
band pays the fee plus what brings its price to the standing one, at most 900,000 ppm), and a
take pays the greater of it and the surcharge's band at every reserve; the part over the
market's fee is booked as the surcharge is (part 1's pot, event 9, the take's `surcharge`).
WHAT THE PAGE NEEDS FOR THE TRUE PRICE AFTER A COVER: the `Chase` row (event 7) and
`chaseWindow`; the plugin's own copy of this arithmetic gives the quote. The take's answer
says what was paid in `fee` and `surcharge` as it does today; nothing is added to it.

THE TRANSFERS: one new `w`, `cover` ("Forced cover"), naming the market and nothing else:
each covered account's margin row to the pool's row (what the cover took of its collateral);
where the cover bought from resting orders, the pool's row to the market's PAID row (what the
orders are paid) and each level's row to the pool's row (the token owed). A margin row is
debited by an action not its owner's ONLY by a `cover` transfer.

THE TEXTS. A cover gives no refusal to anybody. Part 2's `a cover is due and part 3 is not
built` goes when the arithmetic lands. Two ALARMS (a failed test wherever met, never a
figure): `fault: cover short` (T books a loss "a level's collateral did not pay its cover")
and `fault: cover unsupplied` (T books a loss "the market could not supply the cover").

NO DEFAULT is checked after every accepted action of every test, vector and stream (r4
section 10, S2, as T's `s2_at_average` and `s2_liquidate_all` do it): with the pool set to
the reserves the average gives it and no order left (nobody lends by order), and again with
the pool and the orders as they stand, every step of both tokens covered whole at once is
paid in full by its own collateral and supplied by the market.

THE ORDER OF BUILDING: the covers with T's no chase off (the judge runs T with
`nochase_window` 0 for those pieces: a parameter of T, T unchanged), then no chase as its own
pieces, the judge then running T with its own window.

## 20 Dec, 18:47: MARGIN PART 3: THE COVERS' ARITHMETIC (T's, line for line; T's no chase still at 0)

What is built in `src/cover.rs` under the shapes above, and what it changed in them. NO CHASE
IS NOT BUILT YET (its row, event 7 and `chaseWindow` are declared and unused): this piece is
T with `nochase_window` 0, and the judge runs T so until no chase lands.

WHEN (T `apply_r4`, `step`, `r4_covers`, `catch_up_gap`). With bit 1 open, every action that
names a market makes the market's clock step first (a plain order's claim too, which made
none before; an order's cancel makes no cover, as in T). In the clock step: the average
moves; interest runs in virtual time over the gap since the last block, and where a group
comes to its line INSIDE the gap it is covered at that second for the least that holds to
the gap's end (`Run::gap`, `gap_cover`); then the rate, read from the pool as it then
stands; then the groups past their line now, before the exit queue's slice (`Run::covers`
with the slice as what follows). Then the action itself is tried on a copy; the groups that
would be past their line AFTER it and that exist BEFORE it are covered first, from the state
as it stood, and the action is tried again: at most `2 * stepsMax + 8` rounds, in part while
more than 4 are left, then whole. An action that leaves a group of its own making past the
line is refused `under the maintenance margin`; so is a cancel that leaves the sender's own
group there. `a cover is due and part 3 is not built` is gone, with its planted fault.

`cause` of event 13, said more exactly than the shapes did (the shape is unchanged): 0 is a
cover made INSIDE THE GAP, at `time`: the gap's first second where the average, moved over
the gap, already has the group past its line; a later second where interest brought it
there. 1: at the clock step after the gap (a group the gap's own covers or the slice
brought past its line). 2: before the sender's action, which would have brought it there (a
loan that raises all that is owed, a pool exit, a change of parameters).

HOW MUCH (T `r4_cover_part`, `r4_least`, `least_fraction`): `n / 2^20` of every position of
the due groups, `n` the least that leaves them inside the line after what follows, found by
halving; never less than `coverMin` atoms of debt, or all. The debt covered is rounded up to
whole atoms; it is bought from the pool and the resting orders, the better price first, with
no speed limit and no surcharge (T `buy_exact`, which has no limit of levels either; SINCE
25 DEC a purchase here buys from at most `max_levels` levels of orders and the rest from the
pool alone: the section of that day, "A FORCED COVER AND THE LEVEL LIMIT"); the market's fee comes
on top (T `fee_on`: `ceil(paid * fee / 10^6)`); each group pays its part of that cost
(`ceil(its debt * cost / all debt)`) and on it the charge `ceil(cost * penaltyPpm / 10^6)`.
What is left of the group's counted collateral is written as its exact collateral a unit,
`floor((left - members) * 2^64 / units kept)` (T's figure; over 2^128 a unit under T's
span), on the SAME step number; a group that cannot pay cost, charge and one atom a member,
or whose ratio would fall, is covered whole instead. THE WHOLE COVER (T `cover`): the group
is removed; where groups of both tokens are covered in one round the two covers pay each
other first at the pool's price before them (T `cross`) and only the rest is bought, the
quote owed first; a member gets back `floor(surplus * his units / the group's)`.

THE SLOW AVERAGE GOES WITH A COVER (T `nc_note`, `TriggerRef::AverageWithCovers`): by the
pool's own move in each purchase. The step check works C2 again with those moves
(`More.cover_legs`), and event 8 is sent in an action whose cover moved it.

CUSTODY (this exchange's own; T keeps collateral in the pool's cash). The collateral lies in
each person's margin row, so each covered row pays the pool's row what its counted
collateral falls by: `counted before - counted after` (transfer `cover`; the other way
round where rounding makes a member's counted collateral rise by an atom). Of that the
purchase goes to the reserve (or, for resting orders, on to PAID, the levels' rows handing
the pool's row the token owed); the fee AND THE CHARGE go to the fee pot of the token sold
(T: the pool's equity), so every pool share has them; what rounding leaves (T `residual` and
`surplus_dust`) goes to that token's `Debt.residual`, whole atoms, as part 2's payments do.
The token owed needs no transfer for the part bought from the pool: the reserve and what is
lent fall together. A person's holdings are T's to the atom under the judge's custody
allowance (wallet + counted there = margin row here).

A MARGIN ORDER'S BORROWED FUNDS WHEN ITS OWNER IS COVERED: T's rule is that a cover takes a
group's counted collateral and nothing else: no wallet, no order. Here the funds that rest
in an order are out of the margin row and are no collateral (part 2); so a cover leaves the
order resting as it is, whole cover or part. When it fills or is cancelled, what it brings
pays back what is still owed, as before.

FILING MEETS A WRITTEN RATIO is built as declared (`margin_end`): the ladder's step for the
collateral; where that step carries a ratio a cover wrote above it, the next one down.

THE SHAPES, WHAT CHANGED (agreed with the coordinator, 20 Dec, for the client's builder):
- EVENT 10 `positionChanged` gains ONE trailing field `ratio` (256 bits, as `Step.ratio`):
  the collateral a unit of the group the position stands in, where a cover in part wrote
  it; 0: the ladder's own figure of `step`. With it a client's picture holds every input of
  the model's `opening_ok` and of the line (11 the debt, 1 the pool, 8 the average). It is
  sent to every member of a group a cover in part touched, and to nobody else.
- THE READ `coverLineAfter(account, market, the action)` beside `coverLine`: the service
  runs the model's own step for that account on a copy, at the read's time, and answers the
  `coverLine` of the state after it, or the refusal's text (`too many steps`, `step full`,
  `under the opening margin` are foreseen by it). It answers the caller's own line or a
  text, and nothing of anyone else's position. ITS COST is one action's: the rows the action
  itself would read, and its work is bounded by the same rounds (`2 * stepsMax + 8`) as the
  action, so nobody can ask for an unbounded simulation. Not a function on a client's
  picture: one person's order can first force covers of others, who are in no picture, and
  `step full` reads a group's total. In the model: `Model::cover_line`,
  `Model::cover_line_after`.
- The answers of `take` and `placeLimit`: `covers` is left out of a vector's result where
  it is 0.

THE ALARMS, AND T'S ALLOWANCE (OPEN, WITH THE OWNER). By the owner's words any shortfall is
a failed test: a whole cover whose group cannot pay its cost answers `fault: cover short`,
one the market cannot supply `fault: cover unsupplied`, and the action that had to make the
cover fails. T ITSELF LETS A FEW ATOMS PASS: its whole cover takes what the group has and
books the rest against the pool as `dust_lost` where it is within `dust_allowance`,
`(groups + fills + 3) * (1 + the price in collateral atoms a debt atom, rounded up)` a
purchase. THE PLAY THAT REACHES IT (one person; `the_figures_of_the_covers`): at 150 quote
atoms a base atom a person borrows 15,017 quote atoms, pays back all but 101, and takes out
all collateral but 1 base atom (1.49 times: accepted). Covering her whole costs 0.6733 base
atoms rounded up to 1 and the fee rounded up to 1: 2 against 1. Twelve blocks of falling
price later her line is passed, no part can be covered, the whole cover is short by one
atom, and from then on every action on the market (her own top-up too) fails with the
alarm. The dust exists only where a payment or a withdrawal leaves a position far smaller
than any loan may be made. Nothing is built for it until the owner answers.

THE CHECKS (`cover::check_state`, in the state check after every accepted action of every
test, vector and stream): no group is left past its line; and NO DEFAULT (T
`s2_liquidate_all`, `s2_at_average`): every position of a market covered whole now, against
the pool and the orders as they stand and against the pool alone at the average, pays its
own cover in full and leaves no debt; any shortfall fails (stricter than T by its
allowance).

WHAT THE STEP CHECK AND RULE 4c'S REPLAY LEARNED (`src/check2.rs`, `Run::replay_entry`): the
slice of the exit queue is taken from the pool as the action's covers left it (the check
accepts the pool as the block found it or as one of the action's cover legs left it, the fee
pots between what they were and that plus the covers' fees); a cover's fee and charge are
counted to the fee pots of its own market only (`More.cover_market`); and the replay of an
entry makes the covers the action itself made, before the fixed entry.

PLANTED: `CvAlwaysWhole`, `CvRatioNotWritten`, `CvRatioNoHair`, `CvChargeDropped`,
`CvChargeDoubled`, `CvDueSkipped`, `CvAfterAction`, `CvAtPoolPrice`, `CvNoDefaultSilent`,
`CvAverageStays`, `CvGapIgnored`, `CvCollateralStays`, `CvLineOff`: each is seen red by a
named check of `tests/margin.rs`. `CvFiledAtLadder` is planted and HAS NO TEST YET (the
filing reading's play and vector are owed, below).

THE STREAMS (`tests/fuzz2.rs`). The margin streams as they were (opening at 1.25) make NO
cover at all: the price cannot move far enough between two actions for a position opened at
1.25 to come to its line, which is the speed limit doing its work. So a sixth flavour runs
the same actions with the opening margin at the line's own figure (`openMarginPpm`
1,000,000): there covers are made inside a gap, at the clock step and before the sender's
action, all IN PART; NO WHOLE COVER IS MADE BY ANY STREAM (the whole cover is run by the
no-default check on a copy after every step, and by hand with `CvAlwaysWhole`; its own hand
play with the crossing is owed). `the_cover_streams_find_each_planted_fault` holds the
faults a stream finds by the state and step checks: `CvDueSkipped`, `CvAtPoolPrice`,
`CvCollateralStays`, `CvAverageStays`, `CvAfterAction`, `CvGapIgnored`.

THE COST OF ONE COVER (`the_cost_of_one_cover`, a printing play; what the model can count,
and no time). A pool a thousand times the usual one; N people each put in 120,000 quote
atoms and sell 10,000 borrowed base atoms, so all N stand in ONE group; the price rises 3%
and the next block's clock step covers that group, inside whoever's action comes first.

    N       `cover` transfers   events 15   events 10   position rows   token rows
    1              1                1           1             1             2
    10            10               10          10            10            11
    100          100              100         100           100           101
    1,000      1,000            1,000       1,000         1,000         1,001

The same figures for a cover in part and a whole one (the whole one deletes each position
row where the part writes it). Beside them, whatever N: 1 group row written, the two debt
rows (the token owed; the rounding of the token sold), events 13, 8, the two events 11 and
the pool's own event. So the work of a cover is a fixed part (the market, its clock, the
pool's rows, the two debt rows, the group rows of both tokens, at most `stepsMax` each) and
FOR EACH MEMBER of a due group: one read of the position by the group's index, one write of
it, one transfer from the member's margin row to the pool's row (one balance row read and
written; the pool's row is the same each time), and two events. The search for the least
part works the cover 22 times in the model (one trial of all but a grain, 20 halvings, the
cover itself): a service reads the N positions once and repeats only arithmetic, a few
wide multiply-and-divides a member a time, and writes each row once. A WHOLE COVER SAVES THE
SEARCH AND NOT ONE ROW OR EVENT: falling back to it is no cheaper in storage.
WHAT BOUNDS N: no fixed figure. A group may owe up to its capacity (T `level_cap`: at 1.25 a
tenth of the pool's reserve of the token owed, less nearer the line) and a loan is at least
`minBorrow` (10,000 atoms): in the usual pool of 1,000,000,000 base atoms that is 10,000
people on the same footing in one group, and it grows with the pool. All of it falls in one
action, and its sender pays for it. T walks every member too (ruled: T's walk as it is, no
cap and no lazy settlement here); whether that is to stand is the owner's question.

NOT YET: no chase; the judge's cover streams against T and vectors from them; the play and
the vector of the filing reading (`CvFiledAtLadder`); the other plays' figures; a hand play
of a whole cover of both tokens with the crossing (the no-default check runs that code after
every step wherever both are owed).

## 20 Dec, 18:17: (e) MARKET SHORT NAMES, THE DECLARED SHAPES (nothing built); (f) no local path

THE OWNER (20 Dec, first-hand): "the market's creator gives short names"; the page shows a
token by that name inside that market. THE SHAPES, DECLARED (proposed here, the
coordinator's yes to every point, 20 Dec). The next run builds from this section.

1. `createMarket(base, quote, baseAmount, quoteAmount, feePpm, baseName, quoteName)`: the
   two names are its LAST two fields, each an OPTIONAL string. The older caller: the
   network's packing lets a struct's trailing optional members be left out, and an action's
   arguments are packed as such a struct; a reader built with the longer list reads what is
   missing at the end as "none". So five packed arguments are read as (..., none, none). It
   holds only while both are optional and last; whatever is added later goes after them,
   optional too. NOT VERIFIED HERE: the service proves it with a test of its own (a
   five-argument call packed the old way, read by the new service). In a vector's JSON the
   two keys may be absent.
   DECIDED (the coordinator, 20 Dec, 20 Dec, 19:44; measured by the plugin's builder, its notes
   section 19): wherever a name is PACKED it is declared `Option<BoundedString<8>>`
   (`psio::pssz`), as the repository declares every text a rule bounds: the action's two
   last arguments, event 0's two names, the market's row, the query's answer. The reason is
   the packing: with two optional strings of NO bound the action's header is four bytes
   (32 bytes with both absent) where the five arguments alone have one (29 bytes), and a
   reader built so REFUSES the older five-argument body ("record fixed region truncated");
   with names bounded to 8 the header stays one byte and the older body is read as
   (none, none), which is what this point promises. Writer and reader must declare the
   same type: a body packed with unbounded names is refused by a bounded reader. What
   follows: a ninth character cannot be packed at all, so at the service the length is
   refused by the packing and `bad name` is for the alphabet; this model takes text and
   keeps its own length test (the plugin's dry run and the page's typing meet it). The
   service's vector driver runs `names-too-long` by showing that its over-long step
   cannot be packed (not by skipping it), and the service proves the older caller with a
   five-argument body packed the old way. Whatever is added to the action later is
   optional, last, and BOUNDED too, or the header changes and every older body is refused.
2. A NAME is 0 to 8 characters, each a capital letter A to Z or a digit 0 to 9. Absent and
   empty are the same: none given (the page then falls back to the issuer's name, then the
   handle; the page itself asks for both, and converts what is typed). Anything else, a
   lowercase letter too, is refused with ONE new text: `bad name`. Its place: with
   `createMarket`'s checks of the arguments' form, before any fund is read; the exact place
   is taken from the function's own order at the build and written here. No uniqueness
   between markets: none was asked.
3. KEPT AND SAID: the market's row gains `baseName` and `quoteName` as its last two fields
   (strings, empty when none; optional in the packing, so rows already on a chain still
   read). Event `marketCreated` gains the same two, APPENDED (optional in the packing), and
   ALWAYS carries them, "" when none: a shape never depends on its content. The market's
   query answers `baseName` and `quoteName`, "" when none.
4. No action renames them. Pool-share tokens: nothing new; the page builds "BTC/USD Pool"
   from the two names itself.

WHAT FOLLOWS FROM "ALWAYS": `createMarket` is stage 1, and the stage 1 service's tests play
every vector of the folder itself. Every vector with a `createMarket` moves in one
regeneration (its event gains two fields), so the model's commit and the service's part
land in ONE merge; the coordinator tells the service's builder beforehand.

FOR THE BUILD (the next run):
- where: `src/model.rs`: `Action::CreateMarket` and `Market` gain the two names; `create()`
  refuses `bad name`. `src/vector.rs`: the action's arguments (an absent key is none), the
  appended fields of `marketCreated`, the market's query, `bad name` in the list of stage 1
  refusal texts. `src/scenarios.rs`: the vectors, in the folder itself.
- vectors: names given and read back (event and query); the older caller (neither key);
  one per way to be refused (nine characters; a lowercase letter; a character that is
  neither a capital letter nor a digit).
- faults to plant: nine characters accepted; a lowercase letter accepted; the two names
  swapped in the row; the names missing from the event.
- readers of `Market` and of `Action::CreateMarket` that must change at that commit:
  `client-plugin/src/preview.rs`; `cli-view/tests/screen.rs` (two places); and the
  service's chain tests, `tests/src/proportion.rs` (two), `tests/src/join/rig.rs`,
  `tests/src/join/mod.rs` (two), `tests/src/join/fold.rs`, which are not built in this
  tree's suites. Then the plugin, its mock, the terminal view and the stress suite built
  and run against it.

PART 1 (d)'s CONSEQUENCE, ANSWERED (the coordinator, 20 Dec): a limit order whose cap is off
the grid far from the average needs no rule. The page moves a typed price onto the grid as
it is typed (the network's rule: input is converted, never refused for its form); the
tested refusal stays as it is.

(f) NO LOCAL PATH IN THE MODEL'S TRACKED FILES. Seven lines named a folder of one machine;
what each became:
- `tools/paper_outputs.rs`, the two `#[path]` lines: paths relative to that file, which
  expect the paper model's checkout, named `exchange-model`, beside this repository's
  checkout; the file's head says so. Built again by its own `rustc` line from those paths,
  the tool writes `vectors/clock-functions.txt` byte for byte as it is tracked.
- this file, "WHAT THE DESIGN WE TESTED IS": P is `c++/exchange-check/model.py`; R is "the
  checkout `exchange-model`, `packages/user/Exchange/margin-model/`"; its report is
  `app/notes/exchange-r4-model-report.md`.
- this file, where `T/` is defined: `packages/user/Exchange/margin-model/src/` of the
  tested model's checkout `exchange-model`.
- `vectors/README.md`, the pinned pool leg's source: `c++/notes/trade-spec-stage1.md`.
A search of the model's folder and the vectors' for a home folder, a temporary folder or a
machine's absolute path comes back empty.

## 20 Dec, 18:25: (e) THE MARKET'S SHORT NAMES, BUILT in the model, exactly the declared shapes

WHAT IS BUILT (the shapes of the section "20 Dec, 18:17" above, none changed):
- `Action::CreateMarket` has `base_name` and `quote_name` as its last two fields; in a
  step's `args` the keys `baseName` and `quoteName` may be absent (the older caller) or
  `null`, both read as the empty text; `action_json` writes a key only for a name given.
- A name is 0 to 8 characters, each `A` to `Z` or `0` to `9`; anything else is refused
  `bad name`. ITS PLACE, from `create()`'s own order: `same token`, `no token`, `token not
  listable`, `token frozen`, `bad fee`, then `bad name`, then `market exists`, `pool too
  small`, `insufficient funds`: with the checks of the arguments' form, before anything is
  read of what exists or of funds.
- `Market` keeps `base_name` and `quote_name` as its last two fields; no action changes them.
- Event 0 `marketCreated` has ten fields: the two names appended, ALWAYS carried, empty
  when none.
- The market's query answers `baseName` and `quoteName`. In a vector's `final` it is asked,
  `public { market(id: N) { baseName quoteName } }`, of every market that was given a
  name; the files of markets without names keep their queries as they were.
- No rename, no uniqueness between markets.

THE FILES. Six new, family `names`, in the folder itself: `names-given` (three markets:
both names; eight characters with a digit and the other not written; an empty name and a
name of one character; read back from event 0 and from the query), `names-absent` (the
older caller: neither key), `names-too-long` (nine characters), `names-lowercase`,
`names-bad-character` (a hyphen, a space, a full stop, a capital letter outside A to Z),
`names-refusal-place`. Every file with a market was written again by `ex-vec gen`, none by
hand: 150 files moved (98 in the folder itself, 52 in `stage2/`), 179 lines, and every one
of those lines is an event 0 gaining its two fields, empty; nothing else moved in them
(`target/g7/e/moved.py`, a scratch script, compares each changed line).

FAULTS (family `names`), each caught by a `names-*` file and held by hand in
`tests/hand.rs a_markets_short_names_are_checked_kept_and_said`: `NameNineAccepted`,
`NameLowercaseAccepted`, `NameSymbolAccepted`, `NameCheckedAfterExists` (asked only after
`market exists`), `NamesSwapped` (the row keeps them the wrong way round: the query
answers `USD/BTC`), `NamesNotInEvent`.

THE JUDGE: the tested model has no names. This model's market is made with none, and the
comparison reads nothing of them: nothing to compare, no finding.

READERS CHANGED AT THIS COMMIT (they build the action, take the event apart or build the
row; each only gained the two fields, empty, or ignores them):
- `client-plugin/src/preview.rs` (the row); `client-plugin/tests/`: `stream.rs` (2),
  `intents.rs` (2), `seam.rs`, `live.rs`, `common/mod.rs` (2: one reads the five arguments
  the plugin sends, the older caller's form, into an action with no names), `names.rs`;
- `mock-backends/src/ex.rs` (takes event 0 apart: the two names are NOT sent on to the
  plugin until the service's event has them), `mock-backends/tests/names.rs`;
- `cli-view/tests/screen.rs` (2); `stress/src/lib.rs`;
- the model's own tests and the judge.
NOT TOUCHED, the service builder's: the service's chain tests (`tests/src/proportion.rs`,
`tests/src/join/rig.rs`, `join/mod.rs`, `join/fold.rs`, `join/names.rs`) and the service.
They do NOT compile against the model from this commit until the service's part lands, in
the same merge; and the stage 1 service's vector tests are red against these files until it
sends the two fields and reads the two arguments.

NOT BUILT HERE: the plugin showing the names, the page asking for them (and converting what
is typed), the terminal view showing them: this commit only keeps those crates building.

## 20 Dec, 19:13: PART 1 (f16d734650) MERGED INTO MARGIN PART 2: the market's short names

Nothing of margin meets the names. The model's sources merged with no change of ours; the
notes took both sides whole (ours, then part 1's two sections on the names). One line of
`tests/margin.rs` gives the test market the two new fields, empty. The eight margin vectors
were written again by the merged model and MOVE IN EVENT 0 ALONE (its two trailing fields,
`""` and `""`); nothing else of them moves.

## 20 Dec, 19:23: MARGIN PART 3: THE JUDGE'S COVER STREAMS (this model against T, cover by cover; T's no chase at 0)

`judge/judge.rs`, `cover_streams_agree_with_the_tested_model`. T runs with `Params::r4()`
and `nochase_window` 0, since no chase is not built here yet; this model runs with
`openMarginPpm` 1,000,000, so that a loan is held to T's own bound for a new loan and a
position can stand near its line (under this exchange's 1.25 no short stream comes to a
cover). AFTER EVERY STEP: the covers each model made in it, figure for figure (the token
owed, the cause, the second, atoms bought and sold, the fee, the charge, what the pool
supplied, the part in parts per million, how many positions); the slow average; the debt,
its rate and interest earned; every step with its units, counted collateral, members and the
exact collateral a unit a cover wrote; who stands where; each person's holdings under the
custody allowance; the pool, its product, the fee pots, the shares.

THE MAPPING, what is new in it: T's cause "interest" is 0 here and its
`VirtualLiquidation` names the second; "time" and "redemption" are 1; an action's own are
2. The charge is T's `penalty`, kept apart there and in the fee pot here: the fee pots are
compared with T's `fees + penalty`. What a cover's rounding leaves is `residual +
surplus_dust` there and the debt row's `residual` here. A take that makes a cover in its
own action: the pool the take found is the pool as the cover left it. A step of the price is
a fifth of a percent a block with the average following before the next: a larger one
meets T's surcharge, which the judge's comparison of a take does not read.

THE STREAMS, and what each reaches (asserted as its premise):
- rising: base owed, the price rising; the one group is covered IN PART TWENTY TIMES, block
  after block, each at the gap's first second.
- falling: quote owed, the price falling; the same of the other token.
- interest: no price move; a month a step; the cover is made inside a gap at the second
  interest brought the group to its line (second 30,904,029, not a gap's first).
- loan: a cover in the same action as a plain take, and a cover made BEFORE another person's
  loan that would have brought the group, left at its line, past it (cause 2; in T the loan
  and its trade are two actions, and the two still agree to the atom).
ALL FOUR AGREE WITH T AT EVERY STEP, with no allowance but custody's.

SEEN RED (`cover_faults_are_seen`), a fault planted in this model each: the covers made
(`CvAlwaysWhole`, `CvRatioNotWritten`, `CvChargeDropped`, `CvChargeDoubled`, `CvDueSkipped`,
`CvAtPoolPrice`, `CvGapIgnored`), the exact collateral a unit (`CvRatioNoHair`), the slow
average (`CvAverageStays`), a person's holdings (`CvCollateralStays`), a take's parts
(`CvAfterAction`, in the loan stream alone).

NOT COMPARED, said plainly:
- NO WHOLE COVER is made in any of the four, so T's whole cover, the crossing of two tokens'
  covers and a cover that buys from resting orders are not compared yet.
- A COVER THE MARKET CANNOT WHOLLY SUPPLY: T books what is missing as a loss of the pool
  (`written_off`); this model answers `fault: cover unsupplied`. No stream reaches it and I
  have found no play of accepted actions that does; where one is found, the two differ by
  the owner's rule (a booked loss is a failed test), and that is to be pinned, not allowed.
- The two new sums (the fee pots with the charge, the rounding with `surplus_dust`) have no
  planted fault that reaches them first; the streams agree only with them in place.
- `CvFiledAtLadder` is seen by no stream: nobody files on a step a cover wrote.
- No chase; vectors from these streams.

## 20 Dec, 19:35: MARGIN PART 3: FILING MEETS A WRITTEN RATIO, the play and the vector

THE COORDINATOR'S READING of the design's point 4 (filing), NOT THE OWNER'S WORDS: a position
is filed on the ladder's step at or under its collateral a unit; where that step carries an
exact ratio a cover in part wrote ABOVE the position's own collateral a unit, it is filed on
the next step down that it reaches. Why: every member of a step is counted at the step's
one ratio, and a member counted for more than its row holds would have collateral that is
not there.

THE PLAY (`tests/margin.rs`, `a_filing_under_a_written_ratio`; pool 1,000,000,000 base and
150,000,000,000 quote, the opening margin at the line's figure). Ann sells 10,000,000
borrowed base with the least collateral accepted: step 512. Bea's loan covers Ann in part
first; step 512 then carries 2.4% more collateral a unit than the ladder's figure of 512
(4.5% more than that of 510). Bea buys back all she owes; the price falls a little and the
average follows. Dan puts in 1,954,200 quote and sells 100,000 borrowed base for
14,375,626: 16,329,826 in his row. The ladder alone files that on 512 (it counts
16,329,758 there). At what is written on 512 he would be counted for 16,725,247, more than
he has. HE IS FILED ON 510, counted for 16,007,997, and Ann's group keeps its one member.
Planted, `CvFiledAtLadder` (filed on 512 whatever is written): the play's named check is red.

THE VECTOR, the first with a forced cover: `stage2/cover-filing-written-ratio` (pool at 100
quote a base). Bob's least collateral for a sale of 10,000,000 is 121,000,000 quote (step
472). Carol's loan covers him first: event 13 (cause 2: 1,419,909 base bought for
139,528,468 quote, the fee 139,390 in it; the charge 139,529; 140,038 parts per million of
his position; one position), event 15, and his event 10 with `ratio` written; her answer
says `covers` 1. Dave's loan of 100,101 base is filed on 470 with `ratio` 0. The planted
fault now has a family, `cover-filing`, and `ex-vec faults` holds that this vector catches
it.

RULE NAMES of part 3 in the vectors' `rules` (looked for by `ex-vec coverage` once a vector
carries them): CV1 when a cover is made; CV2 how much (the least part; the exact collateral
a unit written on the step); CV3 the charge; CV5 filing meets a written ratio. CV4, the
whole cover and the crossing, is named when its vector exists.

## 20 Dec, 19:47: MARGIN PART 3: THE WHOLE COVER AND THE CROSSING, BY HAND AND AGAINST T; A COVER THROUGH A RESTING ORDER; THE QUIET GAP

WHEN A COVER IS WHOLE, at the defaults (T `r4_covers`, `r4_least`): where no part will do
(the group cannot pay the cost, the charge and an atom a member, or the part would lower
its collateral a unit); where all the due groups together owe `coverMin` (10,000 atoms) or
less; and in the last four of an action's rounds. So with the defaults a whole cover is of a
position a loan can no longer make (a loan is at least 10,000 atoms): what a payment in part
left. WHEN BOTH TOKENS FALL DUE IN ONE ROUND: never by the price (it brings one side nearer
and takes the other away), and not inside a gap (each token's group is covered there at its
own second). Only by what moves both lines at once: a change of the maintenance margin, a
slice of the exit queue.

BY HAND (`tests/margin.rs`, `both_whole_with_the_crossing`; pool 1,000,000,000 base and
150,000,000,000 quote). The least cover is set above both debts (said in the play: at the
default neither would be covered whole). Ann owes 10,139,418 base against 1,654,148,514
quote in her row; Bea owes 1,486,635,150 quote against 11,120,000 base. The maintenance
margin is raised to 10%: that one action covers both, whole, first.
- THE CROSSING (T `settle`): at the pool's price before them Bea's whole debt is worth
  9,910,901 base. Bea's cover buys nothing: her 1,486,635,150 quote are paid by Ann's
  collateral, and 9,910,901 of Bea's base pay that much of Ann's debt. No fee on it.
- THE REST: Ann's other 228,517 base are bought from the pool for 34,285,385 quote and a
  fee of 34,286.
- WHAT EACH PAID: Ann 1,520,954,821 quote and the charge 1,520,955; her row keeps
  131,672,738. Bea 9,910,901 base and the charge 9,911; her row keeps 1,199,188.
Named checks, each seen red: `CvNoCross` (each buys all it owes), `CvFeeOnCrossed` (the fee
on the crossed part too), `CvChargeDropped`, `CvChargeDoubled`, `CvSurplusTaken` (what is
left is not left to the member), `CvCollateralStays`.

AGAINST T (`judge/judge.rs`, three more streams; after every step all that the cover
streams compare):
- crossing: the least cover above both debts in both models; one owes 500,501 base, one
  75,037,556 quote; the maintenance margin is raised in both (here `setParams`; there the
  figure and a poke). One step, two whole covers: the quote all crossed against 500,250
  base, 251 base bought from the pool (fee 38), charges 75,076 quote and 501 base. EQUAL TO
  THE ATOM, each person's holdings with what was left to them.
- orders: base owed, the price rising into a resting ask at 152; the take that reaches it
  leaves the pool at the ask's price, and the next cover buys its 10,001 base FROM THE ASK
  and nothing from the pool (1,520,152 quote, fee 1,521, charge 1,522); the maker is paid.
  EQUAL TO THE ATOM.
- quiet (the coordinator's play, the natural road): one owes base, one owes quote, and for
  TWO YEARS nobody trades or pokes. The first action after it makes three covers, all
  inside the gap: of the base owed at second 4,805,283 (day 56), of the quote owed at second
  12,335,944 (day 143), of the base owed again at second 62,894,615 (day 728). EQUAL TO THE
  ATOM. WHAT THE FIGURES SAY, and it is T's rule, kept: a cover inside a gap is the least
  that holds TO THE GAP'S END, so the first takes 63.7% of the position and the second
  60.4%, where the same market poked every month covers 2% at a time (the interest
  stream); and interest over a gap is charged at the rate that stood at its start, so the
  line is reached on day 56 here and on day 358 where a monthly poke let the rate fall. How
  much of a position a quiet market covers depends on when somebody next acts.

THE JUDGE'S TWO NEW SUMS NOW HAVE THEIR FAULTS: `CvChargeNotBooked` (the charge is taken
and counted in no pot) turns the fee pots' comparison red, `CvDustNotBooked` (what rounding
leaves is booked nowhere) the rounding's; both are red by this model's own invariants in the
hand play of a cover in part too. More, each red in the judge: `CvNoCross`,
`CvFeeOnCrossed` (the covers made), `CvSurplusTaken` (the rounding), `CvFillsUnpaid` (the
orders a cover bought from are not paid: the maker's holdings), and with the gap ignored the
quiet stream ends in this model's alarm `fault: cover short` where T goes on: interest for
two years charged at once leaves the group short, and the alarm says so.

NOT COMPARED YET: a whole cover of several groups or several members of a token (how the
cost and what is left are shared); a whole cover that buys from orders; a cover of quote
owed that buys from resting bids. A COVER THE MARKET CANNOT SUPPLY: no play fell out of
this work (the pool supplies any amount under its reserve at a rising price, and a token's
debt is at most half its reserve, so what fails first there is the group's collateral: the
alarm `fault: cover short`, not this one).

## 20 Dec, 19:59: MARGIN PART 3: THE COVER STREAMS AS VECTORS (one definition for the judge and for `ex-vec gen`)

ONE DEFINITION. The seven streams the judge compares with T (rising, falling, interest, loan,
crossing, orders, quiet) are written once, in the crate: `scenarios2::cover_streams()`, a list
of `StreamOp` (wait, poke, put in or take out collateral, margin buy or sell, a spot take, a
resting ask, the least cover, the maintenance margin). The judge runs them through both
models; `ex-vec gen` writes each as `vectors/stage2/cover-stream-<name>.vec.json`, the usual
stage 2 form and nothing added to it. The tested form (`vectors/tested`) is not extended.

WHAT A FILE HOLDS. Tokens 1 and 2 of precision 4; five people (lp, maker, taker, lender,
other) each with 2^38 atoms of both; the market made by lp with 1,000,000,000 base and
150,000,000,000 quote at 0.1%; `setParams` with `openMarginPpm` 1,000,000 (the opening
margin at the line's own figure, so that a loan can stand near its line: the judge's
setting); a poke; all in second 1. Then the stream's own steps in the stream's own seconds
(only a wait moves the clock; steps of one second are one block). The two settings a stream
changes, both in crossing, are `setParams` by the exchange's own account with every field
the stream has set so far: `coverMin` and `maintMarginPpm`. After every action each resting
order's maker claims, as the judge does; a claim with nothing to collect is in the file as
the refusal `nothing done` (16 of them in orders, no other refusal in the seven). Each
step's `expect` is this model's whole answer: the transfers, the events (13 with its cause,
15, 11, 10 with `ratio`, the pool's, 8), the result; `final` the rows and the queries.
Sizes: crossing 9 steps in 1 second, quiet 8 in 2, interest 23 in 19, loan 42 in 19, orders
43 in 10, rising and falling 53 in 25 each.
Rule names: CV1, CV2, CV3 in all; CV4 (the whole cover and the crossing) in crossing, now
in `RULES2` (`ex-vec coverage` asks for it).

THE FILES ARE HELD TO THE FAULTS. Seventeen planted faults of the covers have the family
`cover-stream` now, so `ex-vec faults` fails if no file of the family turns red under one:
`CvAlwaysWhole`, `CvRatioNotWritten`, `CvRatioNoHair`, `CvChargeDropped`,
`CvChargeDoubled`, `CvDueSkipped`, `CvAfterAction`, `CvAtPoolPrice`, `CvAverageStays`,
`CvGapIgnored`, `CvCollateralStays`, `CvNoCross`, `CvFeeOnCrossed`, `CvSurplusTaken`,
`CvFillsUnpaid`, `CvChargeNotBooked`, `CvDustNotBooked`. Two stay with the crate's tests
(nothing a vector's steps can show): `CvNoDefaultSilent` (the check itself) and `CvLineOff`
(a read no stream makes).

THE FILES ARE THE JUDGE'S STREAMS (`judge/judge.rs`,
`the_cover_vectors_are_the_streams_the_judge_compares`). This model, set up as the file says
and driven by the file's own steps (each accepted or refused as the file expects), ends
where the judge's run of the same stream against T left this model: the market, its clock
and parameters, the whole margin book, every person's spot and margin rows. So what the
service is built against is what was compared with T, step for step. Each of the six
comparisons seen red, with a fault planted in the model the file drives: the steps
(`CvFillsUnpaid`, orders: the maker's claim is `insufficient funds`), the market
(`CvChargeNotBooked`, rising), the clock and parameters (`CvAverageStays`, interest), the
margin book (`CvRatioNoHair`, rising), a margin row (`CvCollateralStays`, falling), a spot
row (`CvAtPoolPrice`, rising).

## 20 Dec, 20:11: MARGIN PART 3: THREE MORE COMPARISONS WITH T (a whole cover shared; a whole cover through an order; quote owed bought from a bid)

Three more streams in `scenarios2::cover_streams()`, each run through both models by the
judge and written as `stage2/cover-stream-<name>` (the tie test holds the files to the
judge's runs like the seven). One more `StreamOp`: a resting bid. ALL THREE EQUAL TO T TO
THE ATOM, after every step: the covers made, the debt, the exact collateral a unit, the
pool, the pots, the rounding, each person's holdings.

- groups: A WHOLE COVER OF TWO GROUPS, ONE OF TWO MEMBERS (one token). Three owe base: two
  on one step with the same units (500,506 base each), one on another (300,303). The least
  cover is above all they owe; the maintenance margin is raised to 10%. ONE purchase:
  1,301,315 base from the pool for 195,139,025 quote, the fee 194,945 in it; the charge
  195,141. HOW IT IS SHARED: each group pays its part of what was sold by what it owed;
  each member his units' part of his group's. The two of one group pay the same,
  75,128,560 with a charge of 75,054 in it; the third 45,077,047 with 45,033. What is left
  stays in each one's own row: 5,759,071 and 5,833,958 for the two (their rows held that
  much apart before: they had sold at different prices), 4,119,633 for the third.
  Planted, each red in the judge and in the file: `CvCostEvenly` (equal shares a group:
  the smaller group cannot pay, the alarm `fault: cover short`), `CvSurplusToFirst` (what a
  group has left goes to its first member: the other's holdings).
- whole-ask: A WHOLE COVER THAT AN ORDER AND THE POOL SUPPLY TOGETHER. Base owed; an ask of
  1,200,000 base rests at 152; the price rises to it (takes buy 899,268 of it); the
  maintenance margin is raised while the pool stands at the ask's price. The cover of
  500,518 base buys the ask's last 300,732 and 199,786 from the pool beyond it: 76,160,930
  quote with the fee 76,085, charge 76,161; the maker claims what the cover paid him.
  (The tested model's least cover is its least order too, so the ask is placed before the
  least cover is raised.) Planted, red: `CvFillsUnpaid` (the maker's quote).
- bid: QUOTE OWED, BOUGHT FROM A RESTING BID. A bid for 8,000,000 base rests at 148; the
  price falls to it; the maintenance margin is raised. The cover is in part (38.66% of the
  position): 29,036,693 quote, all from the bid, for 196,391 base of collateral with the
  fee 197 in it, charge 197; the bid's maker claims the base. Planted, red:
  `CvFillsUnpaid` (the maker's base).

WHY THE MARGIN IS RAISED IN THE LAST TWO: while an order stands the pool stays at its price
and the average stops there, so a group whose line lies beyond the order does not fall due
by the price until the order is used up; the raised margin makes it due while the order
stands. (The `orders` stream is the natural road: a cover in part that falls due again
once the pool has come to the ask.)

FOUND BY THE NEW FILES: with `CvRatioNoHair` planted the bid stream's cover in part counted
its member for more than was left, and the model stopped on a subtraction (the fault tool
and the suite's fault test with it) where it must answer. The subtraction is checked now:
with the fault the cover in part fails and the file turns red; without it nothing changes
(the hair is what keeps every member's rounding inside what is left).

## 20 Dec, 20:34: MARGIN PART 3, NO CHASE (1): THE ROW AND EVENT 7 (T `nc_note`, `nc_now`; the charge on a trade back is the next piece)

WHAT IS BUILT. The `Chase` row is kept (`Book.chases`, by market and the token a cover
bought from the pool) and written where both cover paths meet, `Run::cover_moved`, right
after the average has gone with the purchase (`chase_note`, T `nc_note`, r4.rs:278-302):
- only when `chaseWindow` is over 0 and the pool's price moved AWAY (up for base bought,
  down for quote bought; T's test on the two logs, so a purchase too small to move the log
  writes nothing, and a cover that orders or the other token's cover supplied whole writes
  nothing);
- `top`: the pool's price before the purchase; or, while an earlier row of the token still
  stands, the price still standing where that is further from the pool's (the lower for
  base, the higher for quote);
- `low`: the pool's price after the purchase; `since`: the block time of the action (for a
  cover inside a gap too: T's `now` is the block's time there).
THE PRICE STILL STANDING (`Run::chase_now`, T `nc_now`, r4.rs:268-276): from `top` at `since`
in a straight line to `low` at `since + chaseWindow`, the product divided toward zero as T
divides it; nothing at window 0 and nothing from the window's last second on (`age >=
window`). Several purchases of one action leave ONE row: the top of the first, the low of
the last.
EVENT 7 `chaseChanged` (market, token, top, low, since), as declared: one for each row an
action changed, the row whole, after 8. The events' picture (`tests/common/picture2.rs`)
keeps the rows by event 7 alone and must equal a read after every action.
NOT IN A FILE'S `final`: a stage 2 file's `final` holds no row of the margin book at all
(no position, no debt either: part 2's rows are in the files by events 10 and 11); the chase
row is in the files by event 7, whole, in the step that wrote it. A page that loads inside
a window needs a read of the row; none is declared yet (the coordinator's to say).
NOTHING CHARGES YET: a trade back pays what any take pays until piece (2).

BY HAND (`tests/margin.rs`, `the_chase_row`). Ann owes base with the least collateral; the
maintenance margin is raised step by step, each raise covering her in part from the pool.
The first row is the price before, the price after, the second. Half a window later the
second cover's top is the price still standing, half way down the line, not the price
before it. The margin is set back, a purchase lifts the price, and exactly a window after
the second cover a third is made: its top is the price before it. With `chaseWindow` 0 the
first cover writes no row. Planted, each on its named check: `ChaseNotWritten`,
`ChaseEventNotSent` (the picture), `ChaseTopForgotten`, `ChaseFallNotStraight`,
`ChaseWindowOff`, `ChaseZeroWrites`.

AGAINST T AT ITS OWN WINDOW (600 s; `judge/judge.rs`, `the_chase_row_agrees_with_the_tested_model`).
The ten cover streams and one new stream, `again`, run through both models with T's
`nochase_window` as `Params::r4()` has it; after every step the row of each token is T's
`nc` (top, low, and T's `t0`, whose clock begins a second before ours), with all a cover
stream compares. EQUAL at every step compared. Rows written: of base in rising, interest,
loan, crossing, orders, groups, whole-ask, again; of quote in falling; of both in quiet;
none in bid (the bid supplied all of it) and none of quote in crossing (crossed whole).
- `again` (file `stage2/chase-again`, rule name NC1; one definition for the judge and for
  `ex-vec gen`, as the cover streams): three covers of one position, at seconds 1, 301 and
  901. Rows (logs of the price, Q32): top 31,041,345,085, low 31,043,594,473; then top
  31,042,469,779 (the middle of the first two, the price still standing) with low
  31,044,890,263; then, the price lifted by a purchase and the second row just ended, top
  31,057,286,467 (the price before the cover), low 31,057,965,071.
- A TRADE BACK INSIDE A WINDOW, in the ten cover streams: ONE, `loan`'s last step (step 56
  of 57). The cover made before the maker's loan buys base, and her own sale, in the same
  action, hands the pool base: T charges it (T's answer to her sale of 1,000,000 base
  says a surcharge of 16; this model's fee there is 1,002 and no more).
  The reading sent before ("none trades back inside 600 s") was wrong by that one. Until the
  charge is built the window run stops there, uncompared, and the test says so by name and
  step; the cover streams' own tests still run T with its window at 0, as before.
- Planted, each red in the judge: `ChaseNotWritten` (the row of base in rising, of quote in
  falling), `ChaseTopForgotten` and `ChaseFallNotStraight` (again, the second cover),
  `ChaseWindowOff` (again, the third). The file `chase-again` is held to the judge's run
  like the cover files, and the five faults of the family `chase` must each turn a
  `chase-*` file red (`ex-vec faults`).

THE FILES THAT MOVED: nine cover stream files and `cover-filing-written-ratio` gained
event 7 in the steps whose covers bought from the pool (62 events in all), and nothing else.

## 20 Dec, 21:06: MARGIN PART 3, NO CHASE (2) AND (3): WHAT A TRADE BACK PAYS (T `nc_sched`, `r4_schedule`); THE READ `chase`; T's window in every cover stream

WHAT IS BUILT. While a chase row of a token stands, a pool leg that hands the pool THAT
token (the token a cover bought) pays the no chase bands (`clock::chase_schedule`, T
`nc_sched`, r4.rs:306-325):
- the reserve of that token at the price still standing, `ua` (from the kept product and the
  line's log, as T takes it); none if `ua` is not more than 16 atoms past the pool's reserve;
- SIXTEEN bands between the pool's reserve as the trade begins and `ua`, each from
  `u0 + (ua - u0) * i / 16`; a band pays the market's fee and what brings the price at its
  beginning to the price still standing: `fee + 1,000,000 - b * b * 1,000,000 / (ua * ua)`
  ppm, at most 900,000; from `ua` on, the fee.
- THE GREATER OF THE TWO at every reserve with the surcharge's own bands of part 1
  (`Schedule::max_with`, T `Sched::max_with` through `r4_schedule`, r4.rs:350-352); the
  limit's stop is part 1's.
- LAID OUT ONCE A TRADE, from the pool's reserve as the take begins (`Run::chase2`; T's
  `route_dir` takes its schedule once, model.rs:984). The surcharge's bands do not depend on
  the reserve, the no chase bands do: laid out again as the take goes on they would be other
  bands. An entry's conversion lays them out once for each token at its first pool leg.
- BOOKED AS THE SURCHARGE: what a leg pays over the market's fee goes to the surcharge pot
  of the token handed in, is told by event 9 and is the take's `surcharge`, part 1's shapes
  unchanged. A cover's own purchase pays no band (T `buy_exact` buys on the curve; the
  cover's fee and charge are its own).
THE BANDS AS A READ of the model, for the tests and the judge: `Model::bands(market,
base_in, time)`. The surcharge's part is that of the market's last clock step; the no chase
line is read at `time`. Not a declared query: a page's quote is its own copy of the
arithmetic.

THE DECLARED READ (the coordinator's, 20 Dec; shape only here, the service and the plugin
build from it). The market's read gains the chase rows, beside the clock, the parameters and
the debts: `market(id) { chase { token top low since } }`: none, one or two entries, one a
token that has a row, the base token first; `top` and `low` as strings (the clock's logs),
`token` and `since` numbers. Answered from the row keyed (market, token): no scan.
- A ROW WHOSE WINDOW HAS ENDED IS ANSWERED TOO (the model's read, `cover::chase_rows`): a
  row is never removed, only written over, and event 7 tells only writes; a read that left
  ended rows out would differ from the events' picture with no event between. Held by the
  planted `ChaseReadDropsEnded`: red in the picture test (`the_chase_row`, a poke at the
  window's end) and in the files (`chase-again` and `chase-back-after` end after the window).
- IN A FILE'S `final`: the query is written only where the market has a row.
- A PLUGIN THAT LOADS INSIDE A WINDOW stands where one that heard event 7 stands
  (`tests/margin.rs`, `a_load_inside_a_window`: the file `chase-again` driven step by step,
  one picture kept by the events from the start, one read right after the first cover and
  kept by the events from there: the same rows after every later step; red with
  `ChaseEventNotSent`).

BY HAND, THE BANDS (`the_chase_bands`). A pool of 2^31 base at the price 2^18 and a row whose
top is the price 2^16: the reserve at that price is 2^32, the bands begin every 2^27 atoms,
and the first pays 1,000 + 750,000 ppm (a quarter of the pool's price is kept), then
718,774, 684,594, 648,461, 610,375, 570,336, 528,344, 484,399, 438,500, 390,649, 340,844,
289,086, 235,375, 179,711, 122,094 and 62,524; from 2^32 on the surcharge's own band, which
is the greater there (30,000). Half the window later the bands end at 3,611,622,602, the
reserve at the price half way down the line; at the window's end there are none. A pool of
2^30 at the price 2^20 against the same top: the first two bands would pay 938,500 and
912,866 and pay 900,000; the third its own 882,836.
BY HAND, A TRADE BACK (`a_trade_back`). A short of 1,000,000 base that leaves the pool where
the fee alone is paid; the margin is raised, the cover buys base from the pool, the margin
goes back. A sale of 200,000 base in the same second pays, leg by leg, what the bands laid
out before it say (the test walks them by hand), gets no more than all it hands over would
fetch at the price BEFORE the cover less the market's fee, and what it pays over the fee is
in the surcharge pot. A purchase then lifts the price; a sale of 600,000 a second before the
window's end still pays, the same sale at the window's end pays the fee alone.
Planted, each on its named check: `ChaseBandOffByOne`, `ChaseDropsSurcharge`,
`ChaseFallNotStraight`, `ChaseWindowOff`, `ChaseCapOff` (the bands); `ChaseNotWritten`,
`ChaseBandsEachRound`, `ChaseWindowOff` (the trade back).

THE STREAMS (one definition, `scenarios2::chase_streams`, for the judge and for `ex-vec
gen`; rule name NC2 on the three new files):
- `chase-back-inside`: the cover buys 181,584 base; a sale of 50,000 base in the same second
  pays 20 atoms over the fee, the same sale half the window later 16 (an atom a band: sums
  this small are mostly rounding).
- `chase-back-after`: a purchase of 1,000,000 base lifts the price first; 599 s after the
  cover a sale of 50,000 pays 101 atoms over the fee (bands from 2,999 ppm down), one second
  later, at the window's end, nothing over it.
- `chase-back-far`: a short of 1,200,000 base, as far as the fee alone goes; its cover buys
  442,354 and the average goes with the purchase, so the surcharge's bands begin INSIDE the
  no chase bands. The bands a sale then pays: thirteen no chase bands from 1,884 ppm down to
  1,221, then the surcharge's 1,189 where the fourteenth no chase band would pay less, then
  the surcharge's own from 1,414 up. A sale of 4,000,000 base pays 11,873 atoms over the fee.
- `chase-again` goes on: the margin is set back and 600 s pass, so that the file's last read
  answers an ended row.

AGAINST T, ONE REGIME (`judge/judge.rs`). The cover streams and the no chase streams all run
with T's own figures, its window of 600 s with them; the regime with T's window at 0 is
gone, and no stream stops at a trade back. After every step: the covers made, the chase row
of each token, all the margin comparison reads, every holding, the pool, the fee pots, the
SURCHARGE POTS; a take's SURCHARGE is T's (a take the limit stops is still declined); and
after every action THE BANDS a pool leg pays for each token handed in are T's `schedule`,
band for band. EQUAL at every step of the fourteen streams.
- The trades back inside a window, by name and step: `loan` 56 (pays 16 atoms over the fee:
  T's figure, sent before; her fee is 1,011 where it was 1,002, and the market's own part
  995, floored a band); `back-inside` 4 and 6; `back-after` 6, and not 8; `back-far` 4.
  Every take that paid over the fee is one of these.
- A ROW FAR FROM THE POOL (a sixteenth of its price; no stream's cover leaves one) is put
  into both models: the bands are T's, the first two capped at 900,000.
- Planted, each red in the judge: `ChaseNotWritten`, `ChaseTopForgotten` (the row);
  `ChaseFallNotStraight` (the bands of the first action half way, and the fee of the sale
  half way: 64 against 58), `ChaseWindowOff` (the bands at the window's end; the sale at the
  end pays), `ChaseBandOffByOne`, `ChaseDropsSurcharge` (the bands after the cover),
  `ChaseBandsEachRound` (what `back-far`'s sale pays), `ChaseCapOff` (the far row).
- The files `chase-*` are held to the judge's run like the cover files, and the faults of
  the family `chase` must each turn a `chase-*` file red (`ex-vec faults`).

NO DIFFERENCE FROM T FOUND in this piece, and no place where the owner's rule (no booked
loss) keeps this model from following T. Said, as part 1 says it of its own bands: T bounds a
reserve at 2^40 - 1 where it takes `ua`; this model bounds it at the largest number an amount
can be; the two part only for reserves T's world does not hold.

THE FUZZ STREAMS, ONE SEED MORE (`tests/fuzz2.rs`, `GAP_SEED`). The first whole run of this
piece was RED in one test: with a trade back paying, every take after a cover moved, the six
seeds' cover streams go elsewhere, and none of them any longer meets the planted
`CvGapIgnored` where an invariant sees it. Seeds 21 to 59 tried: 44 meets it by rule 4c (as
the test expects), five more by rule 18 (b), the rest not at all. Seed 44 is now run with the
six, with no fault (green) and for the planted faults. The fault is held as before by its
named check by hand, by the judge (`interest`, `quiet`) and by the cover stream files.

THE FILES THAT MOVED: `cover-stream-loan` (its last sale pays the charge: fee 1,011,
surcharge 16, event 9, the pots); the ten files with a row gained the `chase` read in
`final`; `chase-again` gained its last three steps; three new files.

## 20 Dec, 22:09: TWO TAKES NO FILE HELD (found by the service's builder): a file, a planted fault and a stream beside the tested model for each

The service's builder played the stage 2 files through the service and planted faults of its
own there; two of them every file passed. Each now has its file, its planted fault in THIS
model's table (caught by the new file and by no other), its figures by hand, and a stream
the judge runs beside `T/`. No declared shape changed and no rule was added: the model did
both takes rightly already. No existing file moved: three new files in `stage2/`, two in
`tested/`.

1. AN ORDER RESTING PAST THE POOL'S STOP. `stage2/band-level-past-stop` (rules 9b, I14,
9): the head of `band-level-beyond` (two markets of 1,000,000,000 and 100,000,000,000, fee
1,000 and 1,001, the protections open), carol's ask of 5,000,000 at 110 and dave's bid for
5,000,000 at 90. The pool's limit is at 105.127 and 95.123, and near it the pool charges up
to 3% on top: an order within about 8% of the average is handed over BEFORE the pool stops
(that is `band-level-beyond`, its orders at 106 and 94), one further out only after.
- Bob's buy of 40,000,000 in market 1: the pool's part, to the atom the take
  `band-beyond-toward` begins with (24,688,797 base for 2,531,376,354, fee 61,303,008 of
  which 58,710,334 surcharge, the quote reserve at 102,531,376,354); then the ask whole with
  the pool standing at its limit, 550,000,000 with 550,551 on top (ceil(550,000,000 * 1,000
  / 999,000)). The take: 29,688,797 base for 3,081,376,354, fee 61,853,559, levels 1,
  `stopped` 3, surcharge 58,710,334.
- His sell of 40,000,000 in market 2: the pool takes 25,313,763 base (its base reserve at
  1,025,313,763) for 2,468,879,665; then the bid whole, 5,000,000 for 450,000,000 with
  5,011 base on top (ceil(5,000,000 * 1,001 / 998,999)). The take: 30,313,763 base for
  2,918,879,665, fee 618,104, levels 1, `stopped` 3, surcharge 587,149.
- PLANTED `LevelLegStopsAfterCut` (family `band`): once the limit has cut the pool leg the
  take ends, though an order rests further out. `ex-vec faults`: 1 vector fails, 1 of its
  family, `band-level-past-stop`. (`band-level-beyond` passes under it: there the order is
  taken before the cut.)
- THE JUDGE, stream `tested-order-past-the-stop` on the tested model's own pool
  (1,000,000,000 and 150,000,000,000, average 150): an ask of 5,000,000 at 164, a buy of
  40,000,000; ten minutes; a bid for 5,000,000 at 136, a sell of 60,000,000. EQUAL TO `T/`
  AT EVERY STEP in every figure compared (the answer, the fee, the surcharge in it, every
  balance, the pool, the fee pots, the surcharge pots, the average). The buy: 29,688,797
  base for 4,617,064,531, fee 92,775,330, 24,688,797 of the base through the pool. The sell:
  38,919,974 base for 5,849,075,802, fee 39,164, 33,919,974 through the pool. With the fault
  planted the stream differs, first at its buy: here the pool's part alone (test
  `an_order_past_the_pools_stop_is_taken_as_the_tested_model_takes_it`).

2. A TAKE THE LEVEL LIMIT ENDS WITH BASE LEFT. `stage2/stopped-level-limit` (rule 9, the
protections closed, `config.max_levels` 2): asks of 1,000,000 at 101 and at 102, a buy of
13,000,000. The pool up to 101 (its base reserve at 995,037,191), the first ask, the pool up
to 102 (990,147,543), the second ask, and the take ends: 11,852,457 base for 1,198,049,382
(995,049,382 to the pool, 203,000,000 to the maker), fee 1,199,252, levels 2, `stopped` 1.
`stage2/stopped-level-limit-enough`: the same steps with the 32 levels a configuration
begins with: the pool goes on to 989,000,000 and the take is whole, 13,000,000 for
1,315,234,581, fee 1,316,555, levels 2, `stopped` 0.
- PLANTED `LevelLimitNotSaid` (family `stopped`, new): a take the level limit ended says
  `stopped` 0. `ex-vec faults`: 1 vector fails, 1 of its family, `stopped-level-limit`.
- THE JUDGE: `T/` HAS NO LEVEL LIMIT. Its take goes on while base is left, and nothing in
  its configuration counts the orders passed. So the two-level ending cannot stand beside
  it: it is stage 1's rule, this model's alone, and `stopped` 1 has no figure there to be
  compared with. What stands beside `T/` is the same kind of take at 32 levels on its own
  pool, stream `tested-two-orders-on-the-way` (asks of 1,000,000 at 151.5 and at 153, a buy
  of 13,000,000): EQUAL AT EVERY STEP, the buy 13,000,000 base for 1,972,851,871, fee
  26,422,842, 11,000,000 through the pool. Test `the_level_limit_is_this_models_alone`
  holds both halves: with two levels a take this model ends at 7,298,133 base for
  1,103,453,037 (no longer the tested answer), and with one level more planted
  (`LevelLimitOffByOne`) it gives the tested answer again.

BY HAND, `tests/hand2.rs`: `an_order_past_the_pools_stop_is_taken_with_the_pool_at_its_limit`
(the pool's part taken from `band-beyond-toward`, the order's part and its fee computed;
each plant's figures) and `a_take_the_level_limit_ends_says_so` (the two reserves from the
kept product; `stopped` 1; the plant's 0; the whole take at 32 levels).

THE JUDGE'S COUNTS after the two streams: twelve further streams, none differs at any step;
the bands and the limit are each compared against the tested model's own at 41 steps (33
before), the deviation at 13 of its clock steps (12).

## 20 Dec, 22:16: THE PLAYS

What a trader meets, play by play. One market throughout: BTC against USD, a pool of
1,000 BTC and 54,000,000 USD (a price of 54,000), a fee of 0.1%, every setting as shipped.
Every figure below is held by the file named under its play, and the same steps run through
the tested model give the same figures to the last decimal. In the files Ann is `taker`,
Bea `maker`, Cyd `lender`, and the trader who moves the price `other`.

A FORCED SALE, in four lines. It is triggered by the ten-minute average price, not by the
last trade. It sells a part: enough to bring the borrower back to safety at the average as
it then stands. It costs the market's fee of 0.1% and a charge of 0.1% of what is sold.
The loan is paid back with exactly what the sale brings: in every play below the lenders
(the pool) get back in full what each forced sale covers, and nothing is written off.

THREE THINGS THE PLAYS SHOW that a trader would not guess. (1) The more is owed in all,
the more of his own a new loan needs: 1.25 is the least only while little is owed (plays
c and d). (2) After a sharp fall it makes almost no difference whether the market is
touched an hour later or a day later: the average follows a fall within ten minutes, and
the first forced sale after that is nearly all of it (play c). (3) In the fastest fall
the market allows, a borrower at the least margin keeps nothing (play e).

(a) ONE LONG WITH A LOAN, the price falling 1% an hour. Ann buys 0.1 BTC for 5,400.54 USD
and a fee of 5.41: 1,405.95 USD of her own and a loan of 4,000 USD. Another trader sells
5 BTC every hour, about 1% in the price each time. For 26 hours nothing happens to her.
In hour 27, at an average of 42,297, the first forced sale: 0.0119 BTC sold (12% of her
BTC), 502.33 USD paid back. Then one every hour: 0.0141 BTC for 589.98 USD, 0.0118 for
488.51, 0.0098 for 404.80, 0.0082 for 335.70, 0.0069 for 278.62. After the sixth, at a
price of 40,133, she holds 0.0372 BTC (worth 1,495 USD) and owes 1,400.41 USD. In all
0.0627 BTC were sold and 2,599.94 USD paid back; it cost her 0.000063 BTC in fees and
0.000063 BTC in charges (2.60 USD each).
The lenders: 4,000 USD lent; 2,599.94 back from the six sales; 1,400.41 owed, interest
included.
File: `vectors/stage2/play-long.vec.json`.

THE SAME BORROWER SHORT, the price rising 1% an hour. Ann puts in 1,800 USD and sells
0.1 BTC that she borrows, for 5,399.46 USD; the fee of 0.0001 BTC is borrowed too, so she
owes 0.1001 BTC and holds 7,199.46 USD. Another trader buys 5 BTC every hour. In hour
23, at an average of 68,157, the first forced purchase: 624.77 USD of hers buy back
0.0092 BTC (9% of what she owes), and a charge of 0.62 USD. Then one every hour: 0.0195
BTC for 1,347.71 USD, 0.0154 for 1,077.17, 0.0122 for 859.42, 0.0096 for 684.48, 0.0075
for 544.23. After the sixth, at a price of 73,008, she holds 2,056.53 USD and owes
0.0267 BTC (worth 1,949 USD). In all 5,137.79 USD bought back 0.0734 BTC; 5.13 USD of
that were fees, and 5.14 USD of charges came on top.
The lenders: 0.1001 BTC lent; 0.0734 back from the six purchases; 0.0267 owed.
File: `vectors/stage2/play-short.vec.json`.

(b) THREE BORROWERS, two with the same safety margin and one safer. Ann buys 0.2 BTC with
2,800 USD of her own and a loan of 8,012.97. Bea buys 0.1 BTC with 1,400 USD of her own
and a loan of 4,008.11: half of Ann in everything. Cyd buys 0.2 BTC with 2,968 USD of
his own, 6% more than Ann, and a loan of 7,851.46. The price falls 1% an hour. Borrowers
with about the same safety margin are covered together, each by what he owes:
- hour 27 (average 42,326): Ann and Bea. 1,482.18 USD paid back: Ann 987.99 (0.0234 BTC
  sold), Bea 494.19 (0.0117 BTC), 12% of each. Cyd is not touched.
- hour 28: Ann and Bea again. Ann 1,172.88 USD (0.0280 BTC), Bea 586.68 (0.0140 BTC).
- hour 29 (average 41,578): now Cyd too, and from here the three together, 17% of each:
  Ann 974.34 USD, Bea 487.37, Cyd 1,307.18 (0.0315 BTC).
- hour 30: Ann 810.03 USD, Bea 405.18, Cyd 1,086.74.
Cyd's 6% more of his own bought him two hours, 2% in the price. At the end, at a price of
40,853: Ann holds 0.1054 BTC against 4,068.07 USD borrowed and not yet paid back, Bea
0.0527 BTC against 2,034.86, Cyd 0.1421 BTC against 5,457.75.
The lenders: 19,872.55 USD lent; 8,312.59 back from the four sales; 11,561.72 owed,
interest included.
File: `vectors/stage2/play-three.vec.json`.

(c) THE LARGE FORCED SALE. Three borrowers hold BTC bought on loans, each with the least
of his own that the market accepted for it. The price falls 1% an hour until it stands
just above their point. Then the worst one block can do: one sale of about 28 BTC, which
the speed limit lets through at 4.87% under the price before it (the seller pays 0.92% of
it on top of the fee). Then nobody touches the market for a day. The first person who
does sets off the forced sale, all of it at once:

| owed in all | their own, put in | they hold | sold at once (with the charge) | paid back | the sale moves the price | left |
|---|---|---|---|---|---|---|
| 809,983 USD, 1.5% of the pool's USD | 328,900 USD | 20.52 BTC | 12.06 BTC, 58.8% of it | 491,097 USD, 60.6% of the debt | 41,246 to 40,392, down 2.1% | 8.46 BTC, 318,900 USD owed |
| 1,943,969 USD, 3.6% | 911,000 USD | 51.24 BTC | 18.61 BTC, 36.3% | 761,191 USD, 39.2% | 41,660 to 40,333, down 3.2% | 32.63 BTC, 1,182,830 USD owed |
| 5,400,456 USD, 10% | 3,731,300 USD | 163.62 BTC | 29.05 BTC, 17.8% | 1,189,497 USD, 22.0% | 42,077 to 40,004, down 4.9% | 134.57 BTC, 4,211,529 USD owed |
| 26,967,962 USD, the debt limit (half the pool's USD) | 2,220.4 BTC | 2,699.02 BTC | 22.06 BTC, all from the least safe of the three: 2.9% of his 770 BTC | 1,064,091 USD, 11.8% of his debt | 49,359 to 47,345, down 4.1% | 2,676.97 BTC, 25,908,399 USD owed |

Every one of these was paid back in full with what the sale brought. An hour later a
further touch finds only a remnant to do (3 USD, 7 USD, 84 USD, 751 USD).
Why the larger loans lose the smaller share: the more is owed in all, the more of his own
each loan needed (41% of the loan in the first row, 69% in the third), and the earlier
the forced sale begins, while it is still small against what the pool can take. At the
debt limit the three had to hold 2,699 BTC against 27 million USD, four times the loans,
and still the first of them is touched after a fall of only 8.6% from 54,000: with half
the pool's USD lent out, the market begins to take loans back early and in small parts.
The fall before the sale, for the first row: 22 hours of 1% (54,000 to 43,360), then the
one block (43,360 to 41,246) in hour 23, the touch in hour 47.
The lenders, first row: 809,983 USD owed before; 491,100 back; 318,897 owed after. Last
row: 26,967,962 owed before; 1,064,842 back; 25,908,257 owed after.
Files: `vectors/stage2/play-sale-1p5.vec.json`, `play-sale-3p6.vec.json`,
`play-sale-10.vec.json`, `play-sale-limit.vec.json`.

THE SAME FALL WITH SOMEBODY TOUCHING THE MARKET EVERY HOUR. It changes almost nothing,
because the average has followed the fall within the first ten minutes:

| owed in all | first hour after the fall | each hour after | 25 hours, 25 sales | the quiet day, 2 sales |
|---|---|---|---|---|
| 809,983 USD | 12.02 BTC sold, 490,285 USD back | 618 USD in the second hour, less each hour | 491,014 USD back | 491,100 USD back |
| 1,943,969 USD | 18.54 BTC, 759,153 USD | 1,523 USD, then less | 760,970 USD | 761,197 USD |
| 5,400,456 USD | 28.88 BTC, 1,183,812 USD | 2,771 USD, then less | 1,189,013 USD | 1,189,582 USD |
| 26,967,962 USD | 21.87 BTC, 1,056,164 USD | 2,831 USD, then less | 1,069,599 USD | 1,064,842 USD |

To soften a forced sale the market has to be touched inside those ten minutes, while the
average is still on its way down (play e shows what that looks like).
Files: `vectors/stage2/play-sale-1p5-hourly.vec.json`, `play-sale-3p6-hourly.vec.json`,
`play-sale-10-hourly.vec.json`, `play-sale-limit-hourly.vec.json`.

(d) INTEREST ALONE AT THE TOP RATE, the price standing still. The rate climbs while more
than about a tenth of the pool's USD is lent. A large borrower with 2,000 BTC of his own
borrows 16,904,274 USD, 31% of the pool's USD, and buys 300 BTC with it. The rate begins
at 5% a year; with the market touched once a day it is 16% after one day, 52% after two,
and at its top of 500% a year on the fourth day. There it stays.
A loan cannot open at 1.25 in this market: with so much owed, Ann, who buys 0.1 BTC on
day 4 (5,406 USD with the fee), needs 3,503 USD of her own and can borrow 1,902.95.
The price does not move. Interest at 500% a year adds 1.4% a day to what everybody owes.
Her first forced sale comes 8 days and 11 hours after she opened: 0.000073 BTC sold,
3.95 USD paid back, 0.2% of her debt. From then on about 4.20 USD every hour, as long as
the market is touched every hour (play f shows the same when nobody touches it). After
three more hours she holds 0.0997 BTC.
The lenders: 17,017,896 USD owed when she opened; 19,137,869 owed 8 days and 15 hours
later, all of the difference interest; her four sales paid back 16.57 USD.
File: `vectors/stage2/play-interest.vec.json`.

(e) THE FASTEST FALL. Ann buys 0.1 BTC with 1,379 USD of her own and a loan of 4,026.95.
The price falls 1% an hour for 23 hours, to 42,938, just above her point. Then the
fastest fall the market allows: one sale of 28.4 BTC takes the price to 40,845 in one
block, and in every block after it (one every ten seconds, for twenty minutes) somebody
sells all the speed limit lets through, about 0.48 BTC, 0.08% in the price each time.
Her first forced sale comes 110 seconds into the fall: 0.0143 BTC sold, 576.51 USD paid
back, 14% of her position. Ten seconds later 0.0161 BTC for 651.13 USD (19% of what was
left), then 0.0132 for 531.26, 0.0107 for 432.38, and so on, every block about a fifth of
what is left. After 36 forced sales, 8 minutes and 40 seconds after the first, the loan
is paid back in full (4,027.27 USD with interest) and she is left with 0.00000381 BTC of
her 0.1. Fees 0.0001 BTC, charges 0.0001 BTC. In the twenty minutes the price went from
42,938 to 37,010.
The lenders: 4,026.95 USD lent, 4,027.27 back, nothing owed. She lost what she put in.
File: `vectors/stage2/play-fast.vec.json`.

(f) THE QUIET MARKET. (The usual test market here, not BTC: a pool of 100,000 base and
15,000,000 quote, a price of 150, and loans that open at their point's own figure.) Sam
sold 50 borrowed base with 600 quote of his own beside the proceeds; Lee bought 50 base
with borrowed quote and 4.05 base of his own. The price does not move at all.
If somebody touches the market once a month: interest brings Sam to his point on day 358,
and each forced purchase takes about 2% of his position.
If nobody touches it for two years: the first person who acts settles everything that
fell due meanwhile, each at its own moment. Sam is found to have reached his point on day
56, not 358, because interest ran the whole time at the rate standing when the quiet
began; his forced purchase is 63.7% of his position at once. Lee: day 143, 60.4% of his
position. Sam again on day 728, for the least size (1.0001 base). Nobody lost: every one
was paid in full. How much of a position a quiet market sells depends on when somebody
next acts; the gentle 2% need the market to be touched.
Files: `vectors/stage2/cover-stream-interest.vec.json` (monthly),
`vectors/stage2/cover-stream-quiet.vec.json` (two years).

## 20 Dec, 22:16: THE PLAYS: HOW THEY ARE HELD (for the builders; the section above is the trader's)

EACH PLAY IS A STREAM, as the cover streams are: `scenarios2::play_streams()` (name, note,
steps). ONE DEFINITION, TWO READERS: `ex-vec gen` writes each as
`vectors/stage2/play-<name>.vec.json`; the judge runs each through this model and T and
compares after every step (`the_plays_agree_with_the_tested_model`), and checks that each
file ends where its run ends (`the_play_vectors_are_the_plays_the_judge_compares`).
A play is BUILT with this model run beside it, no fault planted, because its next step
needs a figure the model alone knows (the least of his own a loan needs; the sale that
ends at the speed limit; the hour before a cover): `Driver`, `least_own`, `to_the_limit`,
`fall_to_the_point`, `lend_out`, `lend_to_the_limit`. What comes out is a plain list of
steps; nothing of the builder is in a file.

THE PLAYS' WORLD (`PLAY_WORLD`): token 1 with 8 decimals for BTC, token 2 with 4 for USD;
the pool 1,000 BTC and 54,000,000 USD; every parameter at its default, so a loan opens at
the 1.25, which T does not have (the judge files T's loan on the step ours filed, as in
every stream); each person holds 2^41 atoms of each token; THE MARKET IS MADE AT SECOND
300.

WHY SECOND 300, and what the first judge run showed. With the plays' market made at
second 1, as the cover streams' then was, play `long` DIFFERED from T at its second hourly
sale: the surcharge in the take's fee, ours 71,323 atoms, T 70,417. The cause is neither
model.
The deviation's samples stand on whole multiples of 300 s of chain time in both. T's
market is always made at second 0. A market made between two samples begins its running
sum as the ruling of 20 Dec has it (`clock::Deviation::at`), a case T does not have: after
the first clock step the stored variances were ours 48,822,682,680 and T 49,149,274,068
(the first sample's change counted for 299 of its 300 seconds, and a second change of one
300th). In the cover and no chase streams the deviation never leaves its floor, so the
bands agree there; a play moves the price 1% an hour, the deviation leaves the floor, and
the bands differ. So `StreamWorld` gained `start`; the plays' world is made at a whole
sample, the tested case; the judge keeps T at 0 and ours `start` seconds ahead (the chase
row's `since` and the rate's time add `start`, where they added one second).

THE JUDGE NOW COMPARES THE DEVIATION in a world made at a whole sample: its three stored
figures and one deviation, after every step. Seen red: `DeviationNotStepped` in `long`
("the deviation (variance, sample, sum, one deviation)").

WHAT EACH PLAY IS THERE TO SHOW (the judge's premise): `long`, `short` six covers in part
of the one position; `three` the covers name 2, 2, 3, 3 positions; `sale-*` two covers,
the first of a tenth and more of what the covered owe, the second under a ten-thousandth;
`sale-*-hourly` twenty-five, the first as large; `interest` four covers under half a
percent with the rate at its ceiling; `fast` thirty-six covers and nothing owed at the end.

THE PLANTED FAULT THAT MAKES EACH FILE RED (one each is pinned; no new fault was planted
for a figure): `play-long` CvChargeDropped; `play-short` CvChargeDoubled; `play-three`
CvRatioNotWritten; `play-sale-1p5` CvAverageStays; `play-sale-1p5-hourly` CvRatioNoHair;
`play-sale-3p6` CvAtPoolPrice; `play-sale-3p6-hourly` CvChargeNotBooked; `play-sale-10`
CvCollateralStays (the borrowers' rows); `play-sale-10-hourly` CvDueSkipped;
`play-sale-limit` CvAlwaysWhole; `play-sale-limit-hourly` CvDustNotBooked (the margin
book); `play-interest` CvGapIgnored; `play-fast` CvSurplusTaken (her remnant after the
last, whole cover). NOT REACHED: CvAfterAction leaves `play-fast` as it is (each block's
cover is made due by the average, which moved before the block's own sale).

THREE THINGS OF THE MODEL THE PLAYS MADE PLAIN, all as T has them:
- A LOAN'S OPENING TEST COUNTS ALL THAT IS OWED. The least of his own grows with the debt
  in the market: in `sale-10` the three end on step -120 where `sale-1p5` ends on -138; in
  `interest`, with 31% of the reserve lent, 0.1 BTC needs 3,503 USD of her own. So play
  (d) as asked ("a position opened at 1.25" under the top rate) does not exist: the rate
  stays at its top only while the lent part is above the target, and then no loan opens
  at 1.25. The play shows the least the model accepts there.
- A STEP HOLDS ONLY SO MUCH (T `level_cap`): `step full` met the builder twice (one
  borrower at 38% of the reserve; three on one step toward the limit). The debt limit is
  reached by three borrowers a step each, with BTC of their own put in first.
- THE AVERAGE'S TEN MINUTES decide a forced sale's size after a one-block fall; an hourly
  touch finds what a daily one finds.

NO EXISTING FILE MOVED with this commit (the cover and no chase world stayed at second 1
here).

## 20 Dec, 22:44: THE FORCED-COVER PRICE AS ONE FUNCTION (`cover::forced_cover`)

ONE PURE FUNCTION answers "at what price is this position first sold", for the read, the
plays and any client that holds the rows:

    pub fn forced_cover(of: &LineOf, time: u32, f: Faults) -> Option<ForcedCover>

    pub struct LineOf { quote_owed: bool, ratio: W, shares: u128, sd: u128, rate: u128,
                        since: u32, k: u128, fee_ppm: u32, params: PositionParams,
                        average_reserve: u64 }
    pub struct ForcedCover { at: Pair, in_a_day: Pair, due_at: Option<u32> }

It is `Model::cover_line`'s body lifted out, nothing new: the cover rule's own test
(`margin::line_ok`, T `r4_failing_levels`) turned round by a search for the least reserve
of the token owed at which the step still holds. `Model::line_of(account, market)` gathers
`LineOf` from the model's rows; the read `coverLine` answers with the same figures in its
declared form, which did not move (`dueAt` 0 for "not within a year"; the function itself
looks as far as a u32 of seconds holds and answers None beyond). None from the function:
nothing is owed, or no price brings a cover.

WHAT THE RULE READS, which is all `LineOf` holds, and it is NOT the position's own
collateral or its own debt:
- THE STEP's collateral a unit (`ratio`): what a cover in part wrote on the step the
  position is filed on (event 10's `ratio`), else the ladder's figure of the step's number
  (`margin::rung`). Shared by everybody on the step.
- THE TOKEN'S WHOLE DEBT ROW (event 11): `shares`, `sd`, `rate`, and `since` (the row's
  `time`, up to which interest is in `sd`). The test asks whether the step holds with the
  pool as it would stand once ALL that is owed of the token had been bought back from it.
- THE MARKET: the kept product `k`, the fee, the position parameters.
- THE SLOW AVERAGE (event 8), as `margin::ref_reserve(k, slow, quote_owed)`: read by
  `due_at` alone.

WHAT THE TRADER'S FIGURE THEREFORE LEAVES OUT (said, not papered over):
- It MOVES WHEN OTHERS BORROW OR REPAY the same token: more owed in all brings every
  borrower's price nearer (plays c and d). It is the price for the market as it stands.
- A cover in part of the step rewrites `ratio` for all on it; he is covered with them,
  each by what he owes (play b), and his price is then the step's new one.
- It is a price of the TEN-MINUTE AVERAGE, not of the last trade: a fall the average has
  not yet followed has not reached it.
- `in_a_day` and `due_at` hold the stored rate still; the rate itself moves each period.
- What he holds in his row beyond what his step counts does not enter.

TESTS (`tests/forced_cover.rs`), each seen red from a fault planted in the model:
- play (a) long, right after the loan: the pool at 1,126.22973418 BTC and
  47,947,588.6322 USD, a price of 42,573.54; the rule's test holds there and not an atom
  under. Short: 892.21002106 BTC and 60,523,866.2706 USD, 67,835.89. Red: CvLineOff.
- the run beside it: play (a)'s first forced sale is made by the first hourly action
  after the pool came to stand under the function's price; the hour before, the pool
  stood above it. Red: CvDueSkipped (no sale is made).
`in_a_day` and `due_at` were held only through the read when this was written (the hand
tests of margin part 3, `interest_makes_a_cover_due_at_the_moment_it_does` and the test of
the line beside it, which run through this function); they are tested directly since the
section below.

## 20 Dec, 23:06: THE FORCED-COVER PRICE: THE DAY-ON FIGURE AND THE DUE TIME, EACH AGAINST A RUN

Two more tests in `tests/forced_cover.rs`; the function and `LineOf` are untouched.
(`scenarios2::play_model_then(name, ops, faults, then)` makes further steps after a play's
first ones, as a play's own steps are made.)

A DAY ON (`the_price_a_day_on_is_the_price_after_a_day_of_nothing_else`). `in_a_day` is the
`at` the same position has after that day, PROVIDED NOTHING ELSE HAPPENS, and that means
all of:
- NOBODY TOUCHES THE MARKET IN THE DAY. The day is then one gap, and interest runs the
  whole of it at the rate stored when it began (`accrue`, T `catch_up_gap`). A clock step
  inside the day steps the rate, and the day's interest is another: "the stored rate
  standing" in the function's doc is exactly this.
- no cover falls due in the day (a cover in part rewrites the step's figure);
- nobody else borrows or repays the token (the debt row is the token's whole debt);
- no trade moves the pool's product.
The run: play (a), long and short, right after the loan; a day with no action; one clock
step. The run's `at` is the figure foretold, to the atom, and it is not the `at` of the
day before; and the rule's own test, with the debt the RUN charged, holds at the foretold
reserve and not an atom under. Red: CvLineOff, by the rule's test (the two figures of the
function still agree with each other under it, both an atom under: that equality alone no
planted fault reaches).

THE DUE TIME (`interest_brings_the_cover_at_the_time_foretold_and_not_a_second_before`).
Play (d): the rate at its top, the price standing still. The state is her loan and the
first daily clock step after it, so that the average stands at the pool's own price
(`due_at` reads the average as stored; a clock step moves it toward the pool). From there
two runs, each one clock step and nothing else: a second before `due_at` she is not
covered; at `due_at` she is. Red: CvDueSkipped (covered at neither).

## 20 Dec, 23:08: THE COVER AND NO CHASE WORLD IS MADE AT A WHOLE SAMPLE TOO (`COVER_WORLD.start` 300)

The fourteen streams (ten `cover-stream-*`, four `chase-*`) ran with our market made at
second 1, between two samples of the deviation, where the first sample begins as ruled on
20 Dec and the tested model has no case: the two held different variances, hidden under a
deviation at its floor. Their world is now made at second 300, as the plays' is, and the
judge compares the deviation's three stored figures and the deviation after every step of
these streams too. Seen red in the cover world: `DeviationNotStepped` in `rising` ("the
deviation (variance, sample, sum, one deviation)").

WHAT MOVED: the fourteen files and no other. Each old file against the new, leaf by leaf,
both walked in parallel (a difference of type, of keys or of a list's length would show a
step, an event or a field added, dropped or reordered: there is none):
- TIMES, each by exactly +299: a step's time; event 8's time; the debt event's time and
  rate time; the pool event's time; a trade's time; a cover's time; the chase event's
  `since`; in the final reads `chase.since` and `clock.time`. 1,566 leaves.
- THE DEVIATION'S THREE STORED FIGURES, and nothing else: event 8's variance, sample and
  sum, and the same three in the final `clock` read. 276 leaves. (The running sum of a
  market made at a whole sample starts at nothing; made at second 1 it started at one
  second of the first price.) The deviation itself stays at its floor in all fourteen, so
  no band, no surcharge and no fee moves.
NO amount, fee, level, reserve, debt, position or event order moves in any file.

THE RULE FOR A MARKET MADE BETWEEN TWO SAMPLES keeps its own vector (`clock-first-sample`)
and its hand test (`tests/hand2.rs`); nothing held it through these streams alone.

## 21 Dec, 01:08: A FORCED COVER IS A ROW OF THE TAPE (event 13 takes a `seq`; the ring keeps its row; the read marks it)

WHY (found by the plugin's builder): "the tape shows it from this event" could not be
built. Event 13 had no number among the trades and no read answered a past cover, so a
cover folded from the event was gone after a reload. In play (a), long, the hour's sale
that covers the borrower gave 8, 7, 1, 11, 13, then the seller's own 3 with the block's
number 0; a read of `trades` a block later answered that trade alone.

NO TRADING RULE CHANGES: no amount, price, fee, transfer or order of events moves. What
changes is how the tape is numbered and kept.

1. THE NUMBER. `seq` = the block's number << 32 | the row's number in the block. Trades
   and covers are counted TOGETHER, over the whole service, in the order made. A cover
   takes the block's next number where it is made (`Run::cover_seq`: where its event 13 is
   written, so two covers of one round take theirs in the order of their events). The
   action's own trade, made after its covers, carries the number after them, in its event
   3 and in the `t` of its transfers; so does a trade of a later action of the block. A
   cover's own transfers name no trade, as before.
   EVENT 13 `coverMade`, its fields in order: `market` u32, `token` u32, `cause` u8,
   `time` u32, `bought` u64, `sold` u64, `fee` u64, `charge` u64, `fromPool` u64,
   `crossed` u64, `partPpm` u32, `accounts` u32, `seq` u64. The twelve before `seq` are as
   they were.
2. THE RING'S ROW (`src/tape.rs`). The model now keeps the tape the index service keeps: a
   ring a market, its newest 240 rows (`tape::TAPE`, the service's own number), a row
   for each event 3 AND each event 13, in the order of their numbers. A cover's row takes
   a place of the 240 and leaves as a trade's does. A row is made from its event's own
   fields and the market's base token, nothing else (`tape::Row::of_trade`,
   `tape::Row::of_cover`: one function for the model, the service and the plugin), so a
   picture that folds events 3 and 13 and a fresh read hold the same rows.
   A COVER'S ROW, from event 13:
   - `seq`: the event's.
   - `side`, `base`, `quote`: by the token owed. Base owed: base was BOUGHT: `side` 0,
     `base` = `bought`, `quote` = `sold`. Quote owed: base was SOLD: `side` 1, `base` =
     `sold`, `quote` = `bought`.
   - `px`: `Px::floor(quote, base)` of those two: the cover's own average, quote a base,
     the fee in it and the charge not (as in `sold`). NOT the pool's price after it, which
     is what a trade's `px` is.
   - `time`: the event's `time`, the cover's own moment (the coordinator, 21 Dec): by the
     rule the cover is made at that second, inside the gap for cause 0 (in play (a) the
     hour before the block that made it). It is never earlier than the market's block
     before, where the gap begins, so the tape's times do not run back.
   - `cover`: true.
   NO ROW WHERE EITHER AMOUNT IS 0 (the coordinator, 21 Dec): an event 13 whose `bought`
   or `sold` is 0 has its number like any other and NO row: there is no price then, and
   a price of 0 is never on the tape. `Row::of_cover` answers none; the tape then has no
   row of that number, and a page asked with that number, or with the number above it,
   begins with the row under it. (Only a cover crossed whole against the other token's
   cover for less than one atom could be one; no file and no stream makes it, so the
   function is called directly in its test.) A trade's row is as it was: its price is
   never worked out from its amounts.
3. THE READ. `public { trades(market: .., last: .., before: ..) { seq side base quote
   px { m x } time cover } }` (`Model::trades`): newest first, at most `last` and at most
   100, the rows under the seq `before`. The row gains ONE trailing field, `cover`, a
   Boolean: true, the row is a forced cover; false, a trade.
4. NOTHING ELSE IS FED BY A COVER. In the model the one other figure a trade feeds is the
   market's last price (`Market.last`, the read `market { last }`): a cover does not set
   it. The candles, the day's figures, `prevClose`, the pool's points and a person's own
   lines are the index service's and are not in the model; the vectors hold events, not
   index rows, as before.

THE STEP CHECK (`tape::check_step`, run after every accepted step by the vectors' runner
and the random streams): each row of the action carries the block's next number, the
block's count went on by as many, and the rings hold those rows after the ones they held.

THE PLANTED FAULTS, each with what turns red (`tests/tape.rs`; the figures are those of
play (a): long, the file's step 30, block 28: 0.01188809 BTC of hers sold for 502.3273
USD, 42,254.67 a BTC, then the seller's 5 BTC; short, step 26, block 24: 624.7742 of her
USD buy 0.00915732 BTC back, 68,226.75 a BTC):
- `TpCoverSeqNotTaken` (family `cover-stream`): the trade after a cover carries the
  cover's number; three covers of one clock step (`cover-stream-quiet`) and a trade later
  in that block all carry one. The step check says it by two of its three texts (a cover
  and a trade in one action; one cover and no trade, `play-interest`). (The check counts
  the numbers by the events, not by the rows: a cover without a row has its number.)
- `TpCoverNotKept`: the read after the block answers the trades alone; the step check's
  third text; the picture of tests/live2.rs.
- `TpCoverUnmarked`, `TpTradeMarked`: the mark on a cover's row and on a trade's.
- `TpCoverSideTurned`, `TpCoverAmountsTurned`: the side and the two amounts, for one who
  owed quote and for one who owed base.
- `TpCoverPxOfPool`: the price, for each.
- `TpCoverBlockTime`: the time (93,900, not the block's 97,500).
- `TpBeforeInclusive`, `TpBeforeSkipsOne`: a page asked with the seq of the trade above a
  cover begins with the cover's row, one asked with the cover's seq with the row under it;
  pages of 1, 2 and 5 rows together are the tape, each row once.
- `TpRingOneMore`: the ring holds 240 rows after 241 were written; her first cover's row
  is the oldest after 267 and gone after 268 (six covers among the 240 before, five after).
- `TpCoverZeroRowKept`: a cover with nothing bought or nothing sold, for each owed token,
  by a direct call of the function; a ring written through it (a trade, that cover, a
  trade) and its pages, with the two faults of `before` at that edge too.
THE PICTURE (`tests/common/picture2.rs`, `tests/live2.rs`): the read `trades`, then a row
for each event 3 and 13, equals a fresh read after every step of every stage 2 file.

WHAT MOVED IN THE FILES: the 28 files that held an event 13 and no other (172 the same).
Each old file against the new, leaf by leaf, both walked in parallel:
- event 13 gains its thirteenth field, the twelve before it as they were: 236 events;
- the `seq` of an event 3 made after a cover in its block: 108 events (107 by +1, one by
  +2: two covers before it);
- the `t` of that trade's transfers: 219 (217 by +1, two by +2).
Nothing else: no difference of type or of keys, no other list's length, no other leaf.
Counted again from the new files alone (a block changes when the time does; in a block a
step's events 13 in order, then its event 3): all 236 events 13, all 1,212 events 3 and
all 2,714 transfers that name a trade carry the number that count gives.

FOR THE SERVICE'S DRIVER: event 13's `seq` is numbered as event 3's is, so a driver that
maps a file's block to the chain's maps it the same way. FOR THE INDEX SERVICE: the ring's
record is 34 bytes and 240 of them fill the row; the mark is one bit, and the record's
`side` byte has room for it.

## 21 Dec, 02:23: THREE FROM THE SERVICE'S BUILDER (its margin part 2 played all eight margin files through the chain service): an order's kind as placed and its `mode`; one writing of each rule a service calls; a file that holds the pool before the trade

No trading rule changed and no figure of any step moved: what moved in the files is said
at the end, leaf by leaf.

**1. THE FINAL ANSWER NAMED A MARGIN ORDER'S KIND WRONGLY.** `vector::finals` wrote
`kind` as `STANDARD` for the row's number 0 and `POST_ONLY` for anything else; a margin
order's row keeps the kind as placed plus 2 (`margin::KIND_MARGIN`), so `margin-order`'s
final said POST_ONLY for order 3, a margin bid placed STANDARD. The rule stands as the
plugin's notes have it (their 18.4, read 7): `kind` is the kind AS PLACED, the mode is said
apart.
- `margin::placed_kind(row: u8) -> (u8, bool)`: the row's number read back, the kind as
  placed (0, 1) and whether the order was placed from margin. The writer names the order by
  it.
- IN A STAGE 2 FILE the query asks `mode` right after `kind`, as the plugin's read does:
  `me(user: "..") { orders { edges { node { id market side kind mode price { m x }
  generation shares acc0 remaining claimable open } } } }`, and each order answers `mode`
  `SPOT` or `MARGIN`. A stage 1 file keeps its query (no `mode`): `vector::finals(m,
  stage2)` takes which it is.
- `margin-order` has one step more, its last: bob's margin bid for 1,000,000 base at 97
  (776 / 8), placed POST_ONLY. It rests (97,000,000 quote out of his margin row; row and
  event 4 say kind 3) and is open at the end beside order 3 (at 97.5, placed STANDARD, kind
  2): the final says order 3 STANDARD and order 4 POST_ONLY, both MARGIN. (A price of
  97.375, 779 / 8, is refused there `not on the grid at this distance from the average`;
  97 is on it.)
- PLANTED, in the writer, family `margin` (each fails `margin-order` and no other file):
  `MgFinalKindOfRow` (the fault that was there: the row's own number), `MgFinalKindStandard`
  (every margin order STANDARD: caught by order 4 alone), `MgFinalModeSpot`. Test
  `the_final_answer_says_the_kind_as_placed_and_the_mode_apart` (tests/margin.rs): four bids
  of one person, from spot and from margin, each STANDARD and POST_ONLY; a check red for each
  of the three.

**2. ONE WRITING OF EACH RULE.** The service had written again, a line each, arithmetic
this model kept inside `Run`. Each is now a function of `src/margin.rs` beside the ones the
service already calls; `Run` calls it and has no other copy.

| the rule | the function | `Run` calls it in |
|---|---|---|
| a loan's units: the first loan's `b * UNIT`, a later one's `ceil(b * 2^32 * shares / sd)` | `loan_units(b: u64, sd: u128, shares: u128, f: Faults) -> Option<u128>` (None: past 128 bits, the refusal `overflow`) | `margin_lend` |
| the part of `principal` and of `cost` a payment of `n` of a position's `units` takes: `floor(v * n / units)` | `paid_part(v: u64, n: u128, units: u128, f: Faults) -> u64` | `margin_end` |
| what a loan fetched of the `got` received for the `need` handed over: `floor(got * b / need)`, 0 where nothing was handed over | `fetched(got: u64, b: u64, need: u128, f: Faults) -> u64` | `margin_traded`, `margin_rest` (the part that trades) |
| what a loan that rests will fetch at the order's price, rounded down: a bid's (`side` 0) `floor(b / price)` base, an ask's `floor(b * price)` quote | `fetched_at(b: u64, side: u8, at: math::Price, f: Faults) -> Option<u64>` (None: past 64 bits, `overflow`) | `margin_rest` (the part that rests) |
| the rate's whole periods since `rate_time`, and the time they are then counted to (`rate_time` and those periods on, NOT now) | `rate_periods(now: u32, rate_time: u32, period: u32, f: Faults) -> (u64, u32)` | `margin_clock` |
| what the pool has lent of a token, whole atoms: `(sd - earned - residual) >> 32` | `lent(sd: u128, earned: u128, residual: u128, f: Faults) -> i128` | `Book::lent` (read clean: the check I1', `pool is lent out`) |

A caller that plants nothing passes `Faults::NONE`. `Book::lent(market, token)` keeps its
form (the plugin's preview reads it).

PLANTED, each in its function, and the tests (tests/margin.rs,
`each_rule_a_service_calls_is_written_once`): BY HAND, each figure through the function
itself; then IN A RUN, which makes the same figure by the same function.

| planted | by hand | in a run |
|---|---|---|
| `MgFirstUnitsPlain` (one unit an atom) | 20,448,696 atoms are 1,340,125,741,056 units | a first margin sale: the units are the loan times 2^16, and the token's units the same |
| `MgUnitsRoundDown` (there before, now in the function) | the debt at 3 atoms and 2^-32 in 196,608 units: one atom more is 65,536 units, not 65,535 | `a_later_loan_is_rounded_against_the_borrower`, as before |
| `MgPartRoundsUp` | 1 unit of 3 takes 333 of 1,000 | `the_opposite_trade_pays_the_loan_back`: what it cost falls with the units |
| `MgFetchedRoundsUp` | of 100 received for 3 handed over, 1 borrowed atom fetched 33 | `a_margin_sell_borrows_what_its_row_lacks`: the cost |
| `MgRestAskFetchedUp` | 5,000,001 base at 100.125: 500,625,100 (of 500,625,100.125) | a resting margin ask of 5,000,001 at 150.25: cost 751,250,150 |
| `MgRestBidFetchedUp` | 1,000 quote at 100.125: 9 base | a resting margin bid for 1,000,001 at 149.75: 149,750,150 quote lent, cost 1,000,001 base |
| `MgRatePeriodBegun` (a period begun counts whole) | 7,199 seconds are 1 period of an hour | 3,599 seconds after the rows were made the rate has not stepped |
| `MgRateTimeToNow` (counted to now) | from 1,100, at 8,299: one period, counted to 4,700 | pokes at 8,999 and at 10,800 seconds: three steps, counted to 10,801 |
| `MgLentWithInterest` | 12 atoms owed, 3 of them (less 5 / 2^32) interest and 5 / 2^32 rounding: 9 lent; nothing owed and 2 atoms of interest paid in: 2 MORE in the row | none: no run reads it with a fault planted (`Book::lent` reads clean) |

NOT MADE A FUNCTION, and still written by the service beside the model: how a margin
order's loan is split between its part that trades and its part that rests (the margin
row's own funds go to the trade first: `b_take = min(b, take - held)`, `b_rest = b -
b_take`, in `Run::margin_rest`). It was not among the five; said here so that it is not
forgotten.

**3. A FAULT WITH NO FILE: `MgPoolAfterTrade`.** The tests of a loan read the pool as the
action found it, before the action's own trade. A margin sale adds base to the pool and a
margin purchase adds quote: read AFTER the trade, the reserve of the token borrowed is the
larger and the same loan passes with less behind it (never the other way: the reading after
the trade is the laxer one for every test of a loan, so one way is all a file can show). No
file held it, and the same fault planted in the service passed every file.
- NEW FILE `stage2/margin-pool-before-trade` (rule MG5; the usual market, 1,000,000,000
  base and 100,000,000,000 quote, fee 1,000 ppm). Bob puts 884,115,748 quote in his margin
  row and sells 20,000,000 base from margin: `under the opening margin`. He puts ONE ATOM
  more and the same sale is taken (20,448,696 base lent, 1,960,784,313 quote received; filed
  at step 496). Read after the sale, the pool would have let him pass with 773,108,729, which
  is 111,007,020 less (step 492). Then carol, the other reserve: 8,311,253 base in her
  margin row and a margin purchase of 20,000,000 base is refused; with one atom more it is
  taken (1,962,747,061 quote lent; step -426). Read after her purchase the pool would have
  let her pass with 7,206,559 base, 1,104,695 less (step -430).
- THE SCRIPT FINDS each least amount by the model (as `margin-loan-refusals` finds its
  collateral) and holds, when the file is written, that the refused take would be taken with
  the pool read after the trade: the file cannot lose its point unseen.
- `MgPoolAfterTrade` is of the family `margin` now. `ex-vec faults`: caught, by this file
  alone. Test `a_file_holds_the_pool_before_the_trade` (tests/margin.rs): the file played
  clean up to bob's refused sale, then to carol's refused purchase; each of the two steps
  taken with the fault planted is accepted, so each of the two checks is red by itself.
  (`a_loan_is_held_to_the_tested_tests` holds the same by a play, as before.)

**WHAT MOVED IN THE FILES** (each file as it was at bb36bf0734 against the new one, leaf by
leaf, all 172; and one new file):
- 161 files the same, among them every stage 1 file.
- 10 stage 2 files with orders open at the end moved in their `me.orders` queries alone:
  the query's text (13 queries) and `mode` in each order (16 orders, all `SPOT`):
  `band-level-beyond`, `band-level-past-stop`, `grid-closed`, `grid-far`,
  `stopped-level-limit`, `stopped-level-limit-enough`, `surcharge-cap`,
  `surcharge-enter-hand-over`, `surcharge-hand-over`, `surcharge-hand-over-bid`.
- `margin-order`: the query's text; order 3's `kind` POST_ONLY to STANDARD and its `mode`
  MARGIN; and what the new step brings: the note; a tenth step, one second after the
  ninth (so the clock's answer moved in its five figures that follow the time); bob's
  margin row less the 97,000,000 quote that rest, and the level's row holding them, a
  sixteenth; a second bid in the book's answer; a second order (4: POST_ONLY, MARGIN).
- Nothing else. Counted again from the new files alone: each of the 192 orders in a final
  answer says the kind and (in a stage 2 file) the mode of the `placeLimit` step that made
  it, and the number its event 4 carries is that kind plus 2 for margin.

## 21 Dec, 02:32: THE MODEL'S 749e6cba8e (the section above) MERGED INTO THE COVERS: what the two say together

- THE CLOCK STEP. Both sides had changed `margin_clock`: here the interest is charged in
  `Run::gap` (part 3), there the rate's periods became `margin::rate_periods`. Together:
  this branch's step, its periods counted by that function.
- THE COVER HAD ITS OWN COPY OF ONE OF THE RULES (a piece that is on this branch alone):
  a cover in part took `floor(v * (u0 - u1) / u0)` of each covered loan's `principal` and
  `cost` by a line of its own. It is a payment of the units covered and is taken by
  `margin::paid_part` now; no figure moved. Test: the play of
  `a_due_group_is_covered_in_part_at_its_members_cost` holds what her loan cost after the
  cover (what it was, less the part of the units covered, rounded down), red by
  `MgPartRoundsUp`. The other four rules and `lent` have no second writing in `cover.rs`.
- THE FILES, each as it was at e10e3b2eda against the new one, leaf by leaf, all 200, and
  one new file:
  - 187 the same, among them every play, every chase file and every stage 1 file.
  - 12 moved in their `me.orders` queries alone (the text of 15 queries, `mode` in 18
    orders, all `SPOT`): the ten of the section above, and `cover-stream-bid` and
    `cover-stream-orders`.
  - `margin-order`, as the section above has it (here its events 10 carry `ratio`, as
    every file's of this branch).
  - `margin-pool-before-trade`, new, written by this branch's model: the same amounts
    (bob's 884,115,748 quote, carol's 8,311,253 base) and the same answers.
  - Counted again from the new files alone: each of the 194 orders in a final answer says
    the kind and, in a stage 2 file, the mode of the `placeLimit` step that made it.

## 21 Dec, 04:02: THE HELD FOLLOW-UP: a margin order's loan split as one function; files for what a resting loan will fetch, for the split, and for the pool lent out

Asked by the coordinator after the last step's report named them (a rule still written twice,
and three rules no file held).

**1. THE SPLIT OF A MARGIN ORDER'S LOAN, one writing** (`src/margin.rs`, beside
`fetched_at`; `Run::margin_rest` calls it and keeps no line of its own):

`pub fn loan_split(b: u64, take: u128, held: u128, f: Faults) -> (u64, u64)`

- `b`: the whole loan of the order. `take`: what the order hands over AT ONCE (for a bid
  the quote paid with the fee, for an ask the base sold with the fee). `held`: what the
  margin row held of that token BEFORE the loan came in.
- The row's own funds trade first. Answer: (the loan that trades, the loan that rests) =
  (`min(b, take - held)`, nothing where the row held all of `take`; `b` less that).
- What the loan cost is then `fetched(got, trades, take)` plus `fetched_at(rests, side,
  the order's price)`, as before.
- Planted: `MgSplitLoanFirst` (the loan trades first and the row's own funds rest),
  `MgSplitAllRests` (the whole loan is counted to the part that rests). No figure of any
  file moved from the function.

**2. NEW FILE `stage2/margin-order-fetches`** (rule MG6; the usual market, 1,000,000,000
base to 100,000,000,000 quote at 0.1%). Three margin orders at prices where the
arithmetic does not come out even; each figure is the position's `cost` in its event 10.
- Step 2, bob's ask of 5,000,001 base at 100.875, placed POST_ONLY, all of it lent: it
  will sell for 504,375,100.875 quote; cost 504,375,100, ROUNDED DOWN.
- Step 4, carol's bid for 1,000,001 base at 99.125, placed POST_ONLY: it offers
  99,125,099.125 quote, rounded up to 99,125,100, all lent; they buy 1,000,001.0088
  base; cost 1,000,001, ROUNDED DOWN.
- Step 7, dave's bid for 6,000,001 base at 100.5, placed STANDARD, with 100,000,000 quote
  of his own in the margin row: 2,490,663 base bought from the pool at once for
  250,009,230 quote (fee 321,040 inside), 3,509,338 rest offering 352,688,469. Lent:
  502,697,699. His own 100,000,000 trade first, so 150,009,230 of the loan trade and
  352,688,469 rest. Cost: floor(2,490,663 x 150,009,230 / 250,009,230) = 1,494,434, and
  3,509,338 for the part that rests: 5,003,772.
- With the faults planted the same steps say: bob 504,375,101 (`MgRestAskFetchedUp`);
  carol 1,000,002 (`MgRestBidFetchedUp`); dave 5,004,976 (`MgSplitLoanFirst`) and
  5,001,967 (`MgSplitAllRests`).
- The first line `ex-vec check` turns red at, in the same order:
  `.steps[2].expect.events[4].fields[7]`, `.steps[4].expect.events[5].fields[7]`, and
  `.steps[7].expect.events[8].fields[7]` for both of dave's.

**3. NEW FILE `stage2/margin-lent-out`** (rules MG1, MG3). The refusal `pool is lent out`
is met by a loan the pool's row cannot pay.
- `stepCapPpm` is 0 in this file (a group's capacity is off), so that one loan can be half
  the pool. Step 2: bob's ask of 500,000,000 base, placed POST_ONLY, all lent, backed by
  300,000,000,000 quote: the base leaves the pool's row for his order's level. The pool's
  books still say 1,000,000,000 base; its row holds 500,000,000.
- Step 4: carol asks for a loan of 500,000,001: `pool is lent out`. The transfer guard
  speaks before any test of her loan.
- Step 5: for 500,000,000, which the row holds, the transfer could be made, and her loan
  is refused by its own test, `under the opening margin` (all of the reserve lent leaves
  nothing to buy the debt back from). So the line between the two texts is the row's own
  balance, to the atom.
- Planted: `MgLentOutUnsaid` (the guard is passed over): the ledger's own `insufficient
  funds` is met at step 4 instead (red at `.steps[4].expect.refused`).
- This takes back the sentence of 20 Dec "No vector and no test holds it" for a LOAN. What
  an exit does while the pool is lent stays part 5's.

**WHAT NO FILE CAN HOLD: the arithmetic of `lent` beyond its sign.** No action reads more
of `lent` than whether it is above nothing, and only when the pool's row is short. A row
is short only by what was really lent, and there every wrong writing that still counts
the loans is above nothing too. So `MgLentWithInterest` (the interest charged counted as
lent) cannot turn any step of any file: it changes no answer of the model. It stays
with the crate's direct test (`what the pool has lent`, by hand: 9 atoms out and 2 atoms
more than the books). `Book::lent` keeps its signature and reads clean.

**THE FAULTS**, family `margin` now, each caught by a file: `MgRestAskFetchedUp`,
`MgRestBidFetchedUp`, `MgSplitLoanFirst`, `MgSplitAllRests` (all four by
`margin-order-fetches`), `MgLentOutUnsaid` (by `margin-lent-out`).

**THE TESTS** (`tests/margin.rs`):
- `each_rule_a_service_calls_is_written_once`: by hand, `the loan of the part that trades`
  (10 lent, 4 handed over at once, none held: 4 and 6) and `the row's own funds trade
  first` (10 lent, 8 handed over, 3 held: 5 and 5); in a run, `an order that trades and
  rests, in a run` (a bid above the pool with 100,000,000 quote in the row: the cost is
  worked out in the test from the order's answer, without the function).
- `files_hold_a_resting_loan_its_split_and_the_pool_lent_out`: each file is played clean
  up to the step looked for and that step is taken with the fault planted; the check that
  names the file's own figure (read from the file's event 10, or its refusal) is the one
  red. For `margin-lent-out` the test holds too that the order asks one atom more than
  the pool's row holds.

**WHAT MOVED IN THE FILES**: two new files; no other file moved (the generator wrote the
other 172 as they were).

**FOUND ON THE WAY, NOT MENDED (told to the coordinator):** with the band open, an order
placed STANDARD that SELLS into the pool down to its limit does not rest what is left; it
is returned. A buy rests. Seen on the usual market: a sale of 6,000,001 base at 99.5
sells 2,509,414 and returns 3,490,587 (the same at 99.875: 625,586 and 5,374,415); a
purchase of 6,000,001 at 100.5 buys 2,490,663 and rests 3,509,338. After the sale the
pool stands a hair ABOVE the limit (99.50000005), where one more atom could still be sold
to it, so the rest "would cross"; after the purchase it stands a hair below (100.4999998).
That is why this file's third order is a bid.

## 21 Dec, 04:13: THE MODEL'S 05d189c47c (the section above) MERGED INTO THE COVERS: what the two say together

- THE SPLIT HAS NO SECOND WRITING HERE. `cover.rs` lends nothing and rests nothing: a
  cover pays loans back. `Run::margin_rest` is the one caller of `margin::loan_split` on
  this branch too, and the guard that says `pool is lent out` is the one in `Run::send`.
- THE TWO NEW FILES are written by this branch's model: `margin-order-fetches` and
  `margin-lent-out`. The same steps, amounts, refusals and answers as the section above
  has them, in this branch's shapes: the defaults say `coverMin` and `chaseWindow`, and
  every event 10 carries `ratio` at its end (0 in every row of the two files: no step of
  either is covered). The figure each fault turns is at the same place (`fields[7]` of
  the same events; `.steps[4].expect.refused`).
- No other file moved: the generator wrote the other 200 as they were.
- No forced cover is made in either file. In `margin-lent-out` half of the pool's base is
  lent to a resting ask against 300,000,000,000 quote, far inside its line.

## 21 Dec, 04:30 (read and measured by 03:50, before the two sections above): THE COST OF COVERS, READ AND MEASURED. Nothing changed: no direct form of the least part exists, and four changes wait for the owner

Asked by the service's builder before it builds part 3: an action's covers are made before
its effect by running the action on a copy of the state, round after round, and a service
must stay inside one transaction whatever `stepsMax` and the book hold. Read at
4c6b29f07b; lines are `src/cover.rs` of that commit. The tested model is "T".

**WHAT A ROUND DOES** (`covers_first`, 1289-1335).
- The sender's action is run on a copy (1299-1301) and the steps then past their line are
  listed. Of those, the steps that stood BEFORE the action are due (1302-1308). None due:
  the copy is the state (1313). Only a step of the sender's own making: refused (1311).
- THE TEST of a part `x` (1317-1322): on a fresh copy, `x / 2^20` of every position on
  the due steps is covered (both tokens, the same `x`), the action is run, and none of
  the covered steps is past its line after it.
- SEARCHED: the least `x` in 1 to 2^20 - 1 for which the test holds: the top first
  (1323), then twenty halvings (`least_fraction`, 528-541), then `x` is raised so that the
  cover buys `coverMin` atoms at least (`least`, 1072-1091). That cover is kept
  (1325-1329). Where it cannot be kept, or the top fails, or in the last 4 rounds, the due
  steps are covered whole (1332).
- THE BOUNDS ARE T's and T gives no reason: `2 * max_ratio_levels + 8` rounds and
  `round + 4 < rounds` (`T/model/r4.rs` 520, 538); `DEN = 1 << 20`, "at most 21
  evaluations" (`T/model.rs` 2513-2527); the gap `4 * max_ratio_levels + 8` (`T/model.rs`
  2014).

**THE WORST CASE**, S = `stepsMax` (no top: `valid` asks S >= 1 only). (SINCE 25 DEC S is 16
at the most: the figures at 16 are in that day's section on the groups of a token.)
- One action's own covers, and the clock's with the slice in the action's place: runs of
  the action 22 a round in part, 1 a round whole, 1 more when the rounds run out:
  `22 (2S + 4) + 4 + 1 = 44S + 93`. Runs of a cover: 21 tried, 1 kept, and 1 whole where
  the raised part cannot be kept: `23 (2S + 4) + 4 = 46S + 96`.
- The gap (`gap`, 1373-1413): `4S + 8` rounds in part, then at most `2S` whole (each
  removes a step): `23 (4S + 8) + 2S = 94S + 184` runs of a cover, no run of an action;
  up to 70 scans of a token's steps a round for the second a step reaches its line.
- One action in all: `186S + 376` runs of a cover (S = 32: 6,328), `44S + 93` of the
  action and as many of the slice (1,501 each); `10S + 24` rounds keep a cover (344), up
  to `14S + 40` purchases (488: a round of the action's or the clock's covers buys once a
  token).
- ONE COVER, with J steps named (at most S a token), P ACCOUNTS on them and L
  level-generations eaten. Read: the market, the clock's row, the debt row, J steps, P
  positions, the level and generation of each fill. Written: two debt rows, J steps, P
  positions, the market, the clock's row and the chase row when it bought from the pool,
  L generations. Transfers: one a covered account, one a fill, and one for all fills
  together (the pool's row to PAID). Events: 15 and 10 an account, 13 a purchase, 7.
- P IS A COUNT OF ACCOUNTS: one position a person a market (`Book.positions` by (account,
  market)); a step keeps it as `members`. Nothing bounds P but the step's capacity over
  the least loan; nothing bounds L (`buy_exact`: "No limit of levels"). Every action that
  names a market, but a cancel, makes the clock step and the covers first, so a step too
  dear to cover in one transaction would stop every such action on its market.

**THE RULE** the result must satisfy (r4, section 5): "How much [owner's intent]: only
what brings the level back inside (minimum cover), pro rata over the level's members, the
remainder keeping its exact ratio. If that cannot be made constant time, the whole level
is covered; level capacity bounds what that costs." The halving, the grain of 2^-20 and
the counts of rounds are T's way to it, not the rule's words.

**MEASURED** (a counter put into `cover.rs` for the run and taken out again byte for byte;
every vector, the whole suite and the judge):
- ROUNDS. An action's own covers kept a cover in ONE round, never two (143 searches); the
  clock's the same (once); the gap one round, but 11 times three (the two-year gap of
  `cover-stream-quiet` and its like). The rounds never ran out.
- THE TEST IS NOT "false under the part, true from it up". Probed about each part found:
  in the files 29 of 234 searches hold at the part found and FAIL one grain above it (372
  in the judge's streams, 621 in the suite); once a smaller part held (30 where the
  halving found 41, before the raise to `coverMin`). The quarter points above all held,
  and so did every raised part. The result is where the halving lands, not a threshold.
- In the files a cover names at most 3 accounts and eats at most ONE level (three covers
  buy from orders at all).

**NO DIRECT FORM.** A formula for a threshold cannot say on which of two neighbouring
grains the halving lands, and one grain moves every figure of the cover. And the test is
not separable: it runs the sender's action AFTER the cover, and the action's own size can
depend on what the cover did to the pool, the average and the chase row. THE CASE
(`stage2/cover-filing-written-ratio`, step 5: carol's margin sale of 50,000,000 base;
bob's group is covered first, in part):
- as the file has it: 146,841 of 1,048,576 parts; 1,419,909 base bought for 139,528,468
  quote (fee 139,390), charge 139,529; bob's row pays 139,667,998;
- with the action run ONCE and the part computed from that: 147,195 parts; 1,423,332 base
  for 139,865,306 (fee 139,726), charge 139,866; bob's row pays 140,005,173, which is
  337,175 more;
- why: alone carol would borrow 15,822,416 base; after the cover, with the pool and the
  average where the cover left them, the speed limit ends her sale sooner and she borrows
  15,800,172.
The same form differs in 20 more of the suite's 89 action-caused searches (to either
side) and in none of the judge's 43. Nothing was built and no file was changed for it.

**FOUR CHANGES WOULD MAKE THE COST SMALL AND FIXED; EACH IS THE OWNER'S** (named by the
service's builder; read here, not built):
1. The least part by a direct form: changes what the covered pay wherever it lands on
   another grain (above), and the tested model can no longer be compared atom by atom
   there. The check after every action does not read the part and would hold as today.
2. A cover that writes the step and lets each member settle at its next action. The
   ratio a cover in part writes on the step carries the collateral a unit of what is
   LEFT, which is all `counted` needs once the member's units are known; it does not
   carry the part taken (for the units, the principal and the cost), the ratio before
   (for what the row pays; the next cover writes over it), the debt's figures before and
   after (event 15's `repaid`) or the charge's split. The step's units, its counted
   collateral and the dust are sums of each member's rounding, held to the unit by the
   check. And the collateral a cover sold would stay in the members' own rows while the
   pool's row has paid the orders (custody: collateral is never pooled).
3. A top for `stepsMax` (no rule of r4 speaks of it) and a fixed top for the rounds of
   one action, the rest left to the next: r4 "a level is covered when its line is no
   longer inside the edge", "no backlog", "Every line must be inside the edge". The model
   has that path already (the rounds run out and the action goes on) and `check_state`
   calls it a failed test. A top of 3 rounds in the gap and 1 in an action moves no file
   and no test. One whole cover takes ALL due steps of both tokens at once.
4. A cover that stops at a number of levels and takes the rest from the pool: r4
   "bought from the market including limit orders", "Collateral goes to the committed
   orders at their own prices first". The pool's leg of a cover is in `buy_exact`
   (620-655): down to where the pool's price meets the best resting order, at the
   constant product's own price rounded against the buyer, with the market's fee on the
   whole purchase, no surcharge and no speed limit; with no order left, all from the
   pool. `check_state` already covers every position from the pool at the average with no
   orders at all; the pool as it stands with the first N levels is not checked.

## 22 Dec, 02:40: FORCED COVERS BY THE GROUP'S RECORD (the hand-over, the collection, the read `position`; the declared shapes that changed)

The owner, 22 Dec: "the money can stay in their account and their position is in the pool;
the covered postions fund a pool; and they owe collateral to the covered pool on their next
transaction. Nothing should scale linearly with the number of users - or it becomes an
attack vector." This is change 2 of the section above ("THE COST OF COVERS"), built in the
model. T covers member by member; what T's member-by-member lines give a borrower is kept as
the tests' reference (`tests/common/per_borrower.rs`) and no longer runs in `src`.

**WHAT A COVER DOES NOW** (`cover_part`, `cover_whole`). It reads and writes its group's
`Step` row and nothing of any member: no position is read, no row of a position is written,
no transfer leaves a member's margin row, no event goes to a member. The purchase, the debt
row, the fee pot, the chase row and event 13 are as before. Counted for one cover in part and
one whole cover (`the_work_of_one_cover_is_the_same_for_3_members_and_for_3000`): 1
transfer, 9 events, 6 rows written, for a group of 3 and of 3,000 alike (`sweep` 1 there: the
one transfer is the one hand-over the action's collection makes).

**THE ROWS** (the declared shapes that changed).
- `Step`, keyed (market, token owed, step) as before, gains: `round` (u32: which group this
  is, of those that stood on the step); `kept` (256 bits over 2^256: THE RUNNING FIGURE, the
  part of each unit still owed since the group began; 1 when the step is made, multiplied by
  `(2^20 - n) / 2^20` rounded down at every cover in part); `held` (u64: the sum of its
  members' `Position.held`); `spare` (u128: units kept out of a cover for its members'
  roundings); `slack` (u64: atoms of `locked` kept for the same); `behind` (u32: members a
  cover touched and nobody has brought to date); `covers` (u32), `seq` (u64), `time` (u32):
  how many covers it has had and the tape's number and the time of the last; `bought`,
  `charged` (256 bits each: what the covers bought and charged for each unit of the group at
  `kept` 1, sums of `ceil(amount * kept / units)`). `units` and `locked` now say what the
  group's members can add up to at most; while nobody is behind they are the sums, as before.
- `Position`, keyed (account, market), gains: `round` (u32), `kept`, `bought`, `charged`
  (the group's figures as they stood when the row was last brought to date), `held` (u64: its
  counted collateral as it stood then), `seen` (u32: the group's `covers` then). ITS `units`,
  `principal`, `cost` ARE AS OF THEN. What the position is now is the read, below.
- `Closed`, NEW, keyed (market, token owed, step, round): a group covered whole. `all`,
  `units` (the group's units as the cover found them; what of them no member has answered
  for yet), `kept`, `surplus`, `left` (what the cover left of the collateral; what of it no
  member has kept yet), `members` (who have not handed over), `covers`, `seq`, `time`,
  `bought`, `charged`. ONE for each whole cover of a step, never one a member; removed by
  its last member's hand-over. The step's place is free at once: the next filing there makes
  a `Step` of the next round.
- OWED TO THE POOL, NEW, keyed (market, token): atoms of that token the covered have yet to
  hand the pool's row (`Book.owed`, signed 128 bits; under 0 only by the atoms the members'
  roundings will leave). A cover adds what it took of its group, each hand-over takes what it
  hands over. It is the sum over the steps of `held - locked` and over the closed groups of
  their members' `held` less `left`; the check holds the sum.
- THE POOL'S ROW OWES THE PAID ROW, NEW, keyed (market, token): atoms (`Book.paid_due`),
  below.
- THE POSITIONS' SECOND KEY is now (market, token owed, step, round, seen, account). It was
  (market, token owed, step, account). Written only when the position's own row is written.
- `Debt.residual` of the token sold gains, as before, what the rounding leaves; it now gains
  it in two parts: at the cover, what is certain; when the group's last member behind has
  been brought to date, what the members' roundings left of the atoms kept for them.

**THE RUNNING FIGURE.** A member's true units are `ceil(units * Step.kept / Position.kept)`.
No list of covers is kept and none is played again: ten covers between two of his actions
cost one multiplication. A cover in part of `n / 2^20`: the group's units fall by
`floor(units * n / 2^20)` less what tops `spare` up to one unit a member but one; `kept`
becomes `floor(kept * (2^20 - n) / 2^20)`; the ratio written is T's own formula on the
group's figures (the hair is one atom a member, as T's); `locked` becomes
`counted(units, ratio)` and one atom a member but one. No part is made that would leave
`kept` with 160 bits or fewer (a group covered down to 2^-96 of itself): the step is then
covered whole. A group of ONE member comes out as T's cover of it, to the atom.

**THE HAND-OVER** (`Run::hand_over`): the account's position is brought to date by ONE
arithmetic (`Book::now`) and written: its units as above; `principal` and `cost` cut as at a
payment of the units covered (`paid_part`, once); its counted collateral
`min(counted(units, the step's ratio), Position.held)`, or after a whole cover
`min(floor(surplus * units / all), Position.held)` and the row goes; then ONE transfer of
`Position.held` less that, the margin row to the pool's row (`cover`), whatever the number
of covers since; then event 15. Nothing is ever handed back to a covered row.

WHO HANDS OVER, before anything else of the action reads or changes the position or the
margin row (`margin_enter`), each with its own planted fault:
| action | fault that skips it |
|---|---|
| `take` with `mode` 1 | `CaTakeUnhanded` |
| `placeLimit` with `mode` 1 | `CaPlaceUnhanded` |
| `claim` of the sender's margin order | `CaClaimUnhanded` |
| `cancel` of the sender's margin order | `CaCancelUnhanded` |
| `cancelAll` that reaches one | `CaCancelAllUnhanded` |
| `toMargin` | `CaInUnhanded` |
| `toSpot` | `CaOutUnhanded` |
| `withdrawMargin` | `CaWithdrawUnhanded` |
No other action reads or changes a position or a margin row. (A cover reads the group's
record; the line of a step reads the step.)

**THE COLLECTION** (`Run::collect`; the new parameter `sweep`). Every action that names a
market, a `cancel` among them, hands over for at most `sweep` positions of that market that
are behind, whoever they belong to, before its own effect; the covers the action makes and
its own effect share the one count. The groups covered whole first.
- THE PARAMETER, appended after `chaseWindow` (the 26th): `sweep`, default 2, at most 16
  (`bad params` above it), 0: nobody collects and a position is brought to date by its
  owner's own action alone. Not T's.
- THE INDEX, no scan of positions: (1) the first `Closed` row of the market (one range read);
  else (2) the market's `Step` rows in key order for the first with `behind` over 0 (at most
  `stepsMax` rows a token, the rows the cover test reads anyway); then (3) the first row of
  that group's range in the positions' second key, which is the member furthest behind (one
  range read: `seen` stands before the account in the key). ITS COST: the second key is
  written again at every hand-over (one index entry removed, one added), as it already was
  at every filing.

**EVENTS.**
- 13 `coverMade`: unchanged. `accounts` is the members of the groups it covered, from their
  records.
- 15 `covered` is now (account, market, token, sold, repaid, charge, covers, time, seq), to
  the account only, SENT BY THE HAND-OVER, one for each hand-over: `sold` all that left the
  margin row; `repaid` and `charge` the account's part of what the covers bought and charged
  (`floor(units * (the group's sum now - the sum then) / kept)`); `covers` how many covers it
  answers for; `time` and `seq` the last of those covers' own (the tape's row of that cover
  is `seq`). In JSON `covers`, `time`, `s`.
- 10 `positionChanged` follows 15 as before, for each account handed over for and for the
  sender.
- A PAGE THAT SHOWS A POSITION: no event reaches the account at the cover. Event 13 goes to
  everybody; a page that hears it for a market and token it owes in reads `position` again
  (`tests/common/picture2.rs` does, and is held to a fresh read after every action).

**THE READ** `position(account, market)` (`Model::position`): the position as it truly is
now, by the hand-over's own arithmetic and nothing written: `token`, `step`, `units`,
`principal`, `cost`, `keeps` (what of its margin row stays the position's), `owes` (what the
row has yet to hand the pool's row), `answers`, `covers`, `seq`, `time`, `repaid`, `charge`
(the covers since the row was written). `units` 0: its group was covered whole, nothing is
owed, and no forced-cover price is read (`coverLine` answers none).

**THE TRANSFERS.** At a cover: each level's row to the pool's row (the token owed), as
before; the pool's row to PAID as far as it reaches (below); nothing from any member. At a
hand-over: the margin row to the pool's row, `cover`, once; then the pool's row to PAID
where it owes. Transfers of a cover name no trade, as before.

**THE POOL'S ROW PAYS THE ORDERS BEFORE THE COVERED HAVE HANDED OVER** (the owner's page,
"the one open point", way 1, as far as built). The books credit `unclaimed` in full, as
before. The transfer pool's row to PAID moves what the pool's row holds; what it is short of
is recorded as owed by the pool's row to the PAID row and is paid first out of every
hand-over. The checks count it: I1 (the pool's row is its reserves and pots, less what is
lent, less what it is owed, plus what it owes PAID), I3 and E4 (PAID and what it is owed are
`unclaimed`). NOT BUILT: a `claim` paid in part. A claim, a cancel or any transfer the PAID
row or the pool's row cannot make in full while it is owed is refused whole with the new
text `pool is owed collateral`; nothing is lost and the order stays claimable. The action's
own collection runs first and counts if the transfer can then be made in full. IF THE ACTION
IS REFUSED, NOTHING OF IT STAYS, its collection neither: a refused action leaves the state
as it was, so the same claim sent again is refused again, and only ACCEPTED actions in the
market bring hand-overs in (corrected 22 Dec, 04:10; this sentence said "each try brings up
to `sweep` hand-overs in", which is not what is built: see the section of that time).
Paying a claim in part needs a remainder carried on the order, which no row has.
MEASURED: in the 28 cover, chase and play streams of the vectors (1,133 actions, 232 with a
cover) and in the seven cover streams of the fuzz, the pool's row reached every time: short
0 times, 0 atoms, no refusal. In the case made for it
(`a_tiny_pool_beside_a_large_book_pays_the_orders_as_the_covered_hand_over`: a pool of
1,000,000 base and 150,000,000 quote with no debt limit, half its base and all but a
seventy-fifth of its quote lent, orders fifty times its size) the cover of the four who owe
base bought from the orders and the pool's row was short of 4,063,134 quote atoms of what it
had to pay them; the two hand-overs of that same action paid 3,178,202 of it, and the
owner's next claim collected the other two and was paid in full: no claim was refused. (A
loan is tested against the pool alone, so who borrows half of a reserve needs four times
the collateral: the case needs borrowers who put that up.)

**THE ROUNDINGS, AND WHAT IS HELD AGAINST T's MEMBER-BY-MEMBER LINES.** T rounds a member at
every cover; here he is rounded once for each time his row is brought to date. At a
hand-over that answers for `k` covers (`tests/common/per_borrower.rs`, held at every
hand-over of the plays of `tests/cover_accounting.rs`, of every cover, chase and play stream
of the vectors with `sweep` 2 and 0, and of the fuzz's margin streams):
- UNITS: never more than T's, at most `k - 1` fewer, never fewer than had every cover
  rounded him down. (T rounds his units up `k` times, this once.) His exact share is never
  undercut by more than 2^-96 of itself.
- COLLATERAL HIS ROW KEEPS (CORRECTED 22 Dec, 05:50, by the judge's finding; the section
  "THE JUDGE AGAINST THE GROUP'S RECORD" below). Against the member-by-member lines worked
  from the figure each cover WROTE: never more; fewer by no more than the collateral of the
  units he holds fewer, and by what that way's rounding would have handed him back (it can
  hand a covered row an atom; nothing is handed back here). That is not yet T: T starts
  each cover from the sum of its members, this build from what the group holds for
  certain. AGAINST T, in four points:
  1. A group of one, and a group all of whose members have handed over: the cover starts
     from the members' sum, T's to the atom.
  2. A group of several covered again before all of its members have handed over: the
     cover starts UNDER the members' sum by at most `members - 1` atoms for this cover,
     plus the atoms its members still behind already stand under T's figure from the covers
     before. It carries while somebody stays behind; once every member has handed over,
     the next cover is point 1 again.
  3. Each member then keeps never more than T's member, and fewer by at most his share of
     that difference, rounded up.
  4. All of it goes to the pool's rounding, never to a borrower.
- `principal`, `cost`: never more than T's, lower by at most `k - 1` and the part of the
  units he holds fewer.
- His part of what the covers bought and charged: within `k - 1` atoms of his part by his
  units of the GROUP's units. (CORRECTED 22 Dec, 05:50: T's level has its members' units
  alone, not the units a group of several keeps spare; against it his part is the atom
  under where it is a whole number of atoms. The second finding of the section below.)
- ONE COVER between two hand-overs (CORRECTED 22 Dec, 05:50): every figure is the
  member-by-member way's from the figure the cover wrote, to the atom. Against T: his
  units, `principal` and `cost` to the atom always; his collateral where point 1 above
  holds; his part of what the cover bought but for the exact share.
Seen in the streams and plays of the vectors: with `sweep` 2 no hand-over answered for more
than 2 covers, 35 of 328 left a borrower 1 unit fewer than T (a unit is 1/65,536 of an atom
at the first loan), none an atom of collateral fewer; with `sweep` 0, up to 36 covers a
hand-over, at most 15 units fewer, 1 atom of collateral fewer in 1 hand-over of 45.
THE GROUP: a cover of a group of `n` buys at most `n - 1` units fewer than T's sum over the
members (the units kept spare). What the members' roundings leave of them stays in the
step's units and LEAVES THE TOKEN'S UNITS when the group's last member leaves the step (a
choice of this build, not T's: all who owe the token then owe it between them; nothing leaves
what is owed, no total goes under zero).

**WHAT THE STATE CHECK HOLDS NOW** (`margin::check_state`, after every accepted action):
every position's own margin row holds at least its `held`, and what it has yet to hand over
is inside that (the pool's claim is backed by tokens that are there); each group's members
add up to its `held`, its `members` and its `behind`, their true units to no more than its
units and what they keep to no more than its `locked`; a closed group likewise; the
positions' second key says what the rows say; what the pool's row is owed is what the groups
add up to; the token's units are the steps' units.

**PLANTED FAULTS**, 24 new, family "" (each caught by a named check of
`tests/cover_accounting.rs`; four also by the fuzz's cover streams): the eight above;
`CaKeptForgotten`, `CaUnitsRoundDown`, `CaCountedAtLadder`, `CaPartsNotKept`,
`CaSeenNotWritten`, `CaKeptNotCut`, `CaNoSpare`, `CaOwedNotCounted`, `CaLeftoverKept`,
`CaEventAtCover`, `CaReadStale`, `CaLineReadStale`, `CaSweepUnbounded`, `CaSweepLiveFirst`,
`CaPaidDueForgotten`, `CaPaidDueNotFirst`. Four older ones act where the work now is:
`CvSurplusTaken` and `CvSurplusToFirst` in the hand-over after a whole cover,
`CvCollateralStays` skips the hand-over's transfer, `CvDustNotBooked` also the rounding a
group's last hand-over books.

**FOR THE CHECKS ALONE** (no declared shape): an outcome's `More` lists what each cover did
to each group (`cover_steps`), what each hand-over wrote (`handed`) and the atoms the pool's
row was short of (`paid_short`); `scenarios2::walk` walks a stream with a caller looking on.

**THE VECTORS** (`ex-vec gen`): all 95 files of `vectors/stage2` changed. 67 only in the
parameter list (`"sweep": 2`). The 28 with covers (`chase-*`, `cover-filing-written-ratio`,
`cover-stream-*`, `play-*`) also in event 15 (its three new fields; one for each hand-over,
where there were one for each cover and account), in the transfers out of the covered rows
(at the hand-over, not at the cover) and in the positions as rows (as last written).

**NOT DONE HERE** (DONE 22 Dec, 05:50: the section "THE JUDGE AGAINST THE GROUP'S RECORD"
below). The judge (`judge/judge.rs`) compares positions and steps with T atom by atom after
every step: it must read `position` and allow the bounds above where a hand-over answers
for more than one cover; it was not changed and not run.

## 22 Dec, 03:30: THE ROUNDING ALLOWANCE (two parameters; the filing counts them; a cover may spend them)

**WHY.** A cover buys whole atoms and pays whole atoms. The debt is rounded up to an atom
(`ceil_atoms`), the purchase from the pool rounds up an atom, the fee rounds up an atom, and
a step's share of a batch rounds up an atom. Every test of "enough collateral" is exact
arithmetic on a ratio, so a position whose collateral is a few atoms can pass them all and
still cost its cover an atom or two more than it holds. The model as it stood refused
nothing of this: a borrower who paid back all but a few atoms and took his collateral out
to the last atom was left in a state where NO DEFAULT fails (`fault: cover short`).

**THE TWO PARAMETERS**, appended to `MarginParams` after `sweep` (the 27th and 28th field;
event 16 carries them in this order; u32 like the rest; rule 21's `bad params` above
`ROUNDING_MOST`, 1,000):

| schema name | default | what it is |
|---|---|---|
| `roundingAtoms` | 3 | atoms of collateral every test counts FEWER than the margin row holds |
| `roundingDebt` | 1 | atoms of debt every test counts MORE than the position owes |

0 and 0: T's own figures, as before.

**WHERE THEY ARE COUNTED: THE FILING, AND SO EVERY TEST.** `margin_end` files a position on
the greatest step whose counted collateral for `units + extra` is at most `collateral -
roundingAtoms`; `extra` is what `roundingDebt` atoms are in units at that moment
(`ceil(roundingDebt * 2^32 * Debt.shares / Debt.sd)`). The opening test, the test of a
take-out, the filing after a pay-back, the step's capacity and the line itself all read the
step, so each of them counts both. A row that holds fewer atoms than `roundingAtoms` files
nowhere (the action's own refusal: `under the opening margin`, `collateral in use`,
`under the maintenance margin`). No minimum loan; nothing is written off against the pool.

**THE ROWS.** `Position` gains `extra` (units) and `allow` (atoms), as it was filed:
`held = counted(units + extra, ratio) + allow`. `Step` gains their sums, `extra` and
`allow`. The atoms are LOCKED with the position, in the borrower's own margin row, as its
counted collateral is: they are part of `held`, and of the group's `locked`.

**A COVER.** A cover of the WHOLE step pays out of all the group's `locked`, the allowance
in it; what it does not spend is in the surplus the members keep, shared by units as the
rest of the surplus is. A cover IN PART leaves the allowance aside: what it may spend is
`locked - slack - allow`, the ratio it writes is what is left over `kept units + extra`
(a hair down, as before), and the group's new `locked` is
`counted(kept units + extra, ratio) + (members - 1) + allow`. A member brought to date
keeps `counted(his units + his extra, ratio) + his allow` (never more than his row was
counted for). So a group covered in part stands inside its line with its allowance whole,
as each member was filed. `extra` is not cut by a cover: it stays the units of the atoms of
debt it was filed for (interest only makes an atom fewer units).

**THE LEAST FIGURES, AND WHY TWO.** `tests/rounding.rs` SEARCHES for a counter-example: a
borrower borrows, pays back all but 1 to 1,000 atoms and takes his collateral out to the
last atom the rules let go; then the price moves against him up to his line and past it;
alone, beside a large position, and beside another small one; both tokens owed; pools where
an atom of base is worth 150, 1 and 1/150 atoms of quote. After every action every
invariant is held, NO DEFAULT among them, and no action may end in an alarm. What it finds
(2,160 plays for each pair, loans of 10,000 and of 15,000 atoms, run once on 22 Dec; the
tests that stay play the 1,080 of the one loan size, and the printing test prints the
table for those):

| `roundingAtoms`, `roundingDebt` | plays that are counter-examples |
|---|---|
| 0, 0 (the model as it stood) | 630: every pool, both tokens |
| 3, 0 | 127: all where an atom of the token owed is worth 150 of the collateral |
| 0, 1 | 358: where it is worth one or a 150th |
| 1, 1 | 3: two small steps covered as one purchase, at their line |
| 2, 1 | none |
| 3, 1 (the defaults) | none |

No count of collateral atoms alone does: where one atom of the token owed is worth many of
the collateral (a short of the dear token; in a market of BTC at 8 decimals against a
dollar at 6, one satoshi is worth about 600 atoms of the dollar), the atom the cover rounds
the debt up by costs that many. Hence the second parameter, in atoms of DEBT. With it, by
the roundings: one atom for the fee, one for the purchase where a batch shares it, and one
more for each price level of resting orders the purchase passes (each level's payment
rounds up). 2 is the least the search leaves standing where a cover buys from the pool; the
default 3 allows one level of orders. The search does not play covers through resting
orders: that part is reasoning, not a found figure.

**PLANTED FAULTS**, 4 new, family "": `RaAtomsNotCounted`, `RaDebtNotCounted` and
`RaNotLocked` (the atoms counted in the filing and not written as the group's) are each
found by the search with the defaults (`tests/rounding.rs`); `RaSpentInPart` (a cover in
part folds the allowance into what it leaves counted) ends in the model's own alarm in the
play of a cover in part (`tests/margin.rs`), whose check of the written ratio now reads the
allowance kept aside.

**THE CHECKS THAT MOVED.** `margin::check_state` holds a step's `extra` and `allow` to its
members' sums. The per-borrower reference (`tests/common/per_borrower.rs`) keeps a member's
allowance through a cover in part; `tests/cover_accounting.rs` and the fuzz hold as before,
with the defaults in force. `tests/tape.rs` pins the long play's cover row at its new
figures (0.01188781 base for 502.3158 quote; it was 0.01188809 for 502.3273).

**THE VECTORS** (`ex-vec gen`): all 95 files of `vectors/stage2` changed: every one in the
parameter list (the two new names). 21 also in figures of positions, covers and what
follows from them, because every position now holds its allowance: `play-*` (13),
`cover-stream-falling`, `-interest`, `-loan`, `-orders`, `-quiet`, `-rising`, `chase-again`
and `margin-pool-before-trade`.

## 22 Dec, 03:40: NO STEP IS FREE: A BORROWER JOINS THE NEAREST GROUP IN USE (the cap on occupied steps refuses nobody who has the collateral)

**THE OWNER, 22 Dec.** "He joins the nearest group in use that counts LESS collateral than he
has. The extra stays his and is free to take out, and the form shows the forced-cover price
he gets before he confirms. Only if he has less than every group in use is he told how much
more collateral he needs."

**WHAT IT WAS.** T's "position: ratio level cap": a loan or a move down that needed a step
of its own while `stepsMax` steps of the token were occupied was refused, `too many steps`.
Any other filing took a step past the cap.

**WHAT IT IS** (`margin_end`, where the filing has found the ladder's step for the
collateral). While a step is free nothing changes. When the step would be a new one and
`stepsMax` are occupied:

- the position is filed on THE OCCUPIED STEP WITH THE MOST COLLATERAL A UNIT THAT ITS
  COLLATERAL STILL REACHES: `counted(units + extra, that step's ratio) <= collateral -
  roundingAtoms`. The steps are compared by what they count, not by their numbers: a step
  whose ratio a cover in part wrote is a step in use like any other;
- what is counted, and locked, is that step's figure (`held = counted(units + extra, ratio)
  + allow`, as for anybody on the step). What the margin row holds beyond it is NOT counted:
  it is no part of the group's collateral, no cover takes it, and `toSpot` lets it go;
- the step's capacity, the opening test, the line and every other test read the step joined;
- only if EVERY occupied step counts more than the collateral is the action refused, with
  the text `needs more collateral: N`: N is the atoms of collateral more that join the
  lowest occupied step (`counted(units + extra, lowest ratio) + roundingAtoms - collateral`).
  With N more the filing joins that step; with N - 1 the refusal says 1.

A walk of the token's occupied steps: at most `stepsMax` rows, and only when no step is free.

**THE READ BEFORE HE CONFIRMS** is `coverLineAfter(account, market, the action)`, unchanged:
it steps a copy with the action, so it answers with the line of the step he WOULD join (the
group's own line), or with the refusal and its figure.

**THE TEXT.** `too many steps` is gone; `needs more collateral: N` takes its place in the
list of a `take`'s refusals (the coverage list matches it up to the colon). The text
constant is `margin::text::NEEDS_MORE`.

**CHOICES THE OWNER'S WORDS DO NOT SETTLE** (the pool's side each time):

1. EVERY filing that would need a step past the cap joins a group in use, not only a loan
   and a move down. T let a pay-back or a top-up take a new step past the cap, so the cap
   bound nothing: the steps could grow with the borrowers, and with them every walk "of at
   most `stepsMax` rows". Now the cap holds. Nobody is refused by this who was not before:
   a position that neither borrows nor falls reaches a group in use, its own.
2. The tests read the step joined, so a borrower with much collateral who joins a low group
   is tested, and later covered, as that group is. If the group joined fails the opening
   test he is refused `under the opening margin` though he holds more: more collateral
   helps him only where it reaches a higher group in use. The refusal does not say so.
3. He is refused with the figure only when he reaches no group. The figure is to the lowest
   group in use; it does not promise the loan (the opening test of that group comes after).
4. After a change of `roundingAtoms` or `roundingDebt` a position counted to its last atom
   may not reach its own group any more: its next action joins a lower group, or is refused
   with the figure, as anybody's.

**PLANTED FAULTS**, 6 new, family "", each red at its own check of the play `joining`
(`tests/margin.rs`): `JnAlways` (joins though a step is free), `JnLowest` (the group that
counts the least), `JnHigher` (the nearest group above), `JnQuoteFreeStep` (the read before
he confirms worked out as if a step were free), `JnExtraLocked` (what he holds beyond his
group's count cannot leave), `JnFigureOff` (the figure forgets `roundingAtoms`).
`MgStepsMaxOff` still turns the play of a loan's tests red: with one step allowed Dan now
stands in Bea's group, and with the fault on a step of his own.

**THE VECTORS** (`ex-vec gen`): one file changed, `margin-loan-refusals`: with one occupied
step allowed carol's loan, whose collateral is under what bob's group counts, is refused
`needs more collateral: 230807948` (it was dave's, refused `too many steps`; dave has more
than bob's group counts and would now join it), and the step that follows sets `stepsMax`
back so that alice's order is tested as before.

## 22 Dec, 04:10: A REFUSED CLAIM BRINGS NOTHING IN; HOW LONG AN ORDER WAITS FOR THE COVERED (counted; nothing new is ruled)

The owner, 22 Dec, of the refusal `pool is owed collateral`: "refused until it can be paid
whole... when is this until?" Two points about what is built. No rule changed.

**A CORRECTION.** The section of 02:40 said of that refusal "after the action's collection
has run (so each try brings up to `sweep` hand-overs in)". That is not what is built. An
action is all or nothing (`Model::step` answers a new state only for an accepted action;
`apply` writes none for a refused one). A claim's own collection runs first, and if what it
hands over lets the claim be paid IN FULL the claim is accepted and the hand-overs stay. If
not, the claim is refused and its hand-overs are undone with it: the next try finds the
state the first found and is refused again, however often. Held by
`a_refused_claim_leaves_nothing_of_its_collection` (`tests/cover_accounting.rs`): forty
covered, `sweep` 2; after each of three refused claims the count of covered borrowers still
to hand over (38) and what the pool's row owes the PAID row are exactly as before, and the
whole state is equal; a `poke` then brings two in. Planted: `CaRefusalCollects` (a refusal
with that text keeps what its collection handed over) is red at that check;
`CaPaidDueNotFirst` at the poke's.

**SO "UNTIL" IS: UNTIL ENOUGH ACCEPTED ACTIONS IN THAT MARKET HAVE COLLECTED.** Anybody's:
a trade, an order, a cancel, a `poke`; the claimant's own `poke` too. Each brings at most
`sweep` hand-overs, and every hand-over pays the PAID row first.

**THE WAIT, COUNTED** (`how_long_an_order_waits_for_the_covered`, a printing test, run
22 Dec; `four_covered_borrowers_keep_no_order_waiting` asserts the line for four). The case
of the tiny pool beside a large book with N borrowers of base in ONE covered group who
never act again, each the same loan with the same collateral; four others have borrowed
nearly all of the pool's quote. Two asks rest at the one price the cover buys at: a large
one (fifty times the pool) and one of 100,000 base, the smallest order the cover bought
from. Both owners collected everything before the cover. N = 4 and 40 in the pool of
1,000,000 base and 150,000,000 quote; N = 400 in the same case ten times the size, because
the least loan (`minBorrow`, 10,000 atoms) lets at most 50 borrow half of the smaller pool
between them. Quote atoms; "pokes" are accepted actions in the market, sent between two
tries of the claim, and as many claims were refused before the one that was paid:

| N | `sweep` | to hand over after the cover's action | the pool's row owes PAID | the large order: claim; by claims alone; pokes | the smallest: claim; by claims alone; pokes |
|---|---|---|---|---|---|
| 4 | 2 | 2 | 884,932 | 6,331,043; paid at the first try; 0 | 12,662; first try; 0 |
| 4 | 16 | 0 | 0 | 6,331,043; first try; 0 | 12,662; first try; 0 |
| 40 | 2 | 38 | 3,747,169 | 6,332,993; NEVER; 11 | 12,665; first try; 0 |
| 40 | 16 | 24 | 1,521,743 | 6,332,993; first try; 0 | 12,665; first try; 0 |
| 400 | 2 | 398 | 40,330,541 | 63,441,793; NEVER; 126 | 12,688; first try; 0 |
| 400 | 16 | 384 | 38,105,185 | 63,441,793; NEVER; 14 | 12,688; first try; 0 |

What the figures say:
- BY CLAIMS ALONE the first try is paid or none ever is (the correction above).
- THE ACCEPTED ACTIONS NEEDED are the hand-overs the claim still needs over `sweep`, less
  the one batch the claim brings itself. Not all N are needed where the pool's own row paid
  part at the cover: at N = 400 about 254 of the 400 (each hands over about 158,600), which
  is 126 pokes at `sweep` 2 and 14 at `sweep` 16; at N = 40, 24 of 38. Where the pool's row
  could pay nothing at the cover it is N over `sweep`.
- THE SMALLEST ORDER never waited. The PAID row is one row for all the market's orders,
  first come first served: it holds what the pool's row could pay at the cover and what has
  been handed over since, and a small claim fits in that at once. A claim for nearly all of
  it waits for nearly all of the hand-overs.

## 22 Dec, 05:50: THE JUDGE AGAINST THE GROUP'S RECORD (the read compared with T after every step; every bound with a fault one outside it; two findings, as built stands; T's start in the model's own proof)

No rule of lending or margin is changed or made here. The model's code changed in two ways
only: planted faults (19, family ""), and one more figure in the record a cover leaves for
the checks (`StepCover::slack`: the atoms of the group's count the cover before kept for its
members' roundings; no declared shape, no vector).

**WHAT THE JUDGE DOES NOW.** A cover here writes its group's record and no member's row; T
covers member by member. The judge therefore reads every person's position by THE READ
(`Model::position`), never the row, and after EVERY step compares
- each cover of a group with T's cover of that level: the debt bought, what it cost the
  group and the charge, to the atom; the units it took (at most one a member but one fewer
  than T's members add up to: the spare units); the collateral a unit it wrote (T's own
  formula on what T's cover left its level);
- each hand-over with T's member as T's own lines have him by then;
- every position with T's member; every step with T's level; each token's debt, rate and
  interest; the rounding (one figure here, two there).
T's member is read out of T's own batches where the cover is made (`read_cover`: T has no
event for a member, so his part is worked by T's lines and checked to add up to T's level).

**WHERE T's SIDE IS SET so that the two can be compared, one place each.**
- THE ROUNDING ALLOWANCE (T has none): this model runs with `roundingAtoms` 0 and
  `roundingDebt` 0 (`as_the_tested_model_counts`). A stream with any other figure is not
  judged; the vectors' files have the defaults and each is tied to its stream step for step.
- THE JOIN OF A GROUP IN USE (T refuses the loan past its cap, or takes a new level): T is
  told the step this model filed, as for every loan; a level in use takes a member at any
  count (`joined`: one step a token in both, a second borrower joins, the group of two is
  covered twice: to the atom).
- ONE ROUNDING FOR SEVERAL COVERS (T rounds its member at each cover): T's member is set to
  the row only when the member acts for himself, or after his hand-over for a whole cover
  (`the_row_as_written`, `what_a_whole_cover_left`); between those he is compared inside
  the bounds and never set.

**WHAT RAN** (the judge whole: 50 tests green, 2.7 s).
- AS BUILT (`sweep` 2), every cover stream, chase stream and play (the six plays with three
  in a group as far as the step before the first finding): 1,576 steps compared; 163 covers
  of a group (the most members 3); 170 hand-overs, ONE of them for more than one cover (2
  covers, stream `quiet`). Largest differences: 1 unit fewer (one hand-over, two
  comparisons); 0 atoms of collateral; `principal` and `cost` 1 lower; his part of what the
  covers bought 1 off; a cover took at most 2 units fewer than T's members add up to. T's
  member was set 0 times.
- NOBODY COLLECTING (`sweep` 0), the same and two streams in which the owner acts after his
  covers: 1,220 steps; 186 covers; a read answered for up to 35 covers; 2 hand-overs (20 and
  15 covers). Largest differences: 13 units fewer (496 comparisons found a position under
  T's member); 1 atom of collateral (109 comparisons, the remnant after a whole cover);
  `principal` and `cost` 5 lower; his part 1 off. T's member was set twice.

**EVERY BOUND IS AS TIGHT AS STATED** (`a_fault_one_outside_each_bound_is_seen`): twenty
cases, each a fault planted in the model that puts one figure EXACTLY one unit or one atom
outside its bound; the judge's own line for that figure is red and its figures are read
back (one over where the bound is "never more"; under by the bound and one where it is
"fewer by at most"). Units: one over; one under with one cover; two under with two (bound
1); the same on the read. Collateral: an atom over; an atom under; two under where one unit
fewer allows one. A whole cover's remnant: an atom over, an atom under. `principal`: an
atom over; an atom under; three under with two covers (bound 2). `cost`: an atom under. His
part of what the covers bought and charged: an atom over each; two under with two covers
(bound 1). The units a cover takes: one fewer than the bound, for a group of one and of
several.

**FINDING 1 (the owner's to rule; AS BUILT STANDS; no bound was widened): A GROUP OF SEVERAL
COVERED AGAIN BEFORE ALL OF ITS MEMBERS HAVE HANDED OVER.** T starts a cover from the sum of
its members' counted collateral. This model's cover reads the group's record alone, and of
a member who has not handed over the record cannot say what he will keep (each is rounded
up): it starts from what the group holds for certain, the record less the atoms kept for
the members' roundings, one a member but one. What is true, in four points (the corrected
text of the section of 02:40 above):
1. A group of one, and a group all of whose members have handed over: the cover starts from
   the members' sum, T's to the atom.
2. A group of several covered again before all of its members have handed over: the cover
   starts UNDER the members' sum by at most `members - 1` atoms for this cover, plus the
   atoms its members still behind already stand under T's figure from the covers before.
3. Each member then keeps never more than T's member, and fewer by at most his share of
   that difference, rounded up.
4. All of it goes to the pool's rounding, never to a borrower.
WHAT ENDS THE CARRY: once every member of the group has handed over, the next cover starts
from the members' sum to the atom (point 1). The play that shows it:
`a_group_covered_again_before_all_handed_over_is_held_to_the_tested_designs_start` (three
on one step, ten raises of the line with somebody always behind, then everybody is handed
over for, and the eleventh cover starts from the members' sum and leaves each member T's
figure).
THE PLAY THAT FOUND IT (`sale-3p6`, the allowance at nothing, `sweep` 2): three owe USD in
one group. Step 66, a clock step: the group's first cover; the action's collection hands
over for two, maker has not. Step 68, a clock step an hour later: its second cover. T's
level counts 2 atoms more than this model's cover starts from, and maker, taker and lender
keep 1,025,628,037, 1,256,841,925 and 980,626,888 atoms of BTC against T's ...038, ...926
and ...889 (maker and lender with T's units; taker, after two covers, one unit under T).
The six plays part from T at steps 61, 61, 68, 68, 93, 93.
THE FIGURES, collateral atoms under T's member-by-member figure (the model's own proof,
`how_far_under_the_tested_designs_start_a_cover_comes`; "start": the most a cover started
under the members' sum; "member": the most one member stood under T's figure after a
cover; "group": the most its members together):

| the play (24 such covers in an hourly play, 1 in the others) | collection 1 an action: start, member, group | collection 2: the same | nobody collecting: the same |
|---|---|---|---|
| sale-1p5, allowance 0 | 2, 1, 1 | 2, 1, 1 | 2, 1, 1 |
| sale-1p5-hourly, allowance 0 | 5, 4, 6 | 4, 3, 4 | 33, 25, 34 |
| sale-3p6, allowance 0 | 2, 1, 3 | 2, 1, 3 | 2, 1, 3 |
| sale-3p6-hourly, allowance 0 | 6, 2, 6 | 3, 2, 4 | 36, 14, 36 |
| sale-10, allowance 0 | 2, 1, 1 | 2, 1, 1 | 2, 1, 1 |
| sale-10-hourly, allowance 0 | 6, 3, 6 | 3, 2, 4 | 37, 14, 37 |
| sale-1p5, allowance at its defaults (3, 1) | 2, 2, 2 | 2, 2, 2 | 2, 2, 2 |
| sale-1p5-hourly, defaults | 5, 4, 6 | 4, 3, 4 | 34, 25, 33 |
| sale-3p6, defaults | 2, 1, 2 | 2, 1, 2 | 2, 1, 2 |
| sale-3p6-hourly, defaults | 5, 2, 6 | 3, 2, 4 | 35, 14, 35 |
| sale-10, defaults | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 |
| sale-10-hourly, defaults | 6, 3, 7 | 3, 2, 4 | 34, 13, 34 |
| three of nearly one size (the new play: 2 covers with nobody collecting, then 8) | 9, 3, 9 | 5, 2, 5 | |
| three, one holding four fifths (8,000,003; 1,000,001; 977,777) | 10, 8, 10 | 4, 4, 5 | |

(The collection at 1 an action is the figure the owner chose on 22 Dec; the default in
this commit is still 2.) Never once did a cover start OVER the members' sum: 0 of 232 covers
in part in each of the six settings. With nobody collecting the group's start falls behind
by about one and a half atoms a cover, never more than `members - 1`.

**FINDING 2 (the owner's to rule; AS BUILT STANDS): A MEMBER'S PART OF WHAT A COVER BOUGHT
CAN BE ONE ATOM UNDER HIS PART BY T's LEVEL, WITH ONE COVER BETWEEN.** Only the figure of his
event 15; his units, his collateral and what his loan cost agree. A group of several keeps
units no member answers for (one a member but one), and a member's part is by his units of
ALL the group's units; T's level has its members' units alone. The two are the same atom
unless his part is a whole number of atoms to within the part of those spare units (a few
millionths of an atom here). THE PLAY (`joined` with two equal loans): taker and maker each
borrow 500,000 base in the same second, one step a token, so maker joins taker's group with
the same units. The line is raised: the group's first cover, both are handed over for.
Raised again: the cover buys 208,348 atoms; T's part for maker is 104,174, his event here
says 104,173. With unequal loans (300,000) the same stream agrees to the atom to its end.

**THE SIX PLAYS FROM THE FINDING ON** are not compared step for step (T's state is atoms
apart) and not left unjudged: each whole play, with the allowance at nothing and at its
defaults, is walked through this model alone and held after every step to (a) every
invariant of the model; (b) the four points above at every cover (the start against the
members' sum; each member against T's member-by-member cover from the members' sum) and the
member-by-member lines at every hand-over; (c) every covering action against THE SAME ACTION
FROM THE MEMBERS' SUM: no cover later, none smaller. WHAT (c) IS: this model's own cover
rule run a second time from this model's state with each group's start set to its members'
sum, which is T's start. It is not a second run of T: T cannot be set to a state of this
model. From the same state the SECOND of a cover does not move (0 of 75 covering actions in
each setting); the cover is larger by one part of 2^20 in 2 of them (3,042 and 11,300 atoms
more bought), the rest identical. AGAINST T's OWN RUN of the same plays, whose state is
already atoms apart, the next cover comes 8 s earlier (`sale-1p5-hourly`, step 65: second
94,036 against 94,044), one part of 2^20 larger (`sale-3p6-hourly`, step 68: 15,242,758
bought against 15,231,458), 1 s earlier (`sale-10-hourly`, step 99).

**NOT JUDGED, each with its reason.** The six plays step for step from the finding on (held
as above). With nobody collecting: `three` and the six plays, for the same finding, met at
the group's second cover (each is held to part from T, so the list cannot outlive its
reason). "Never fewer units than had every cover rounded him down": T has no such figure;
the model's proof holds it. A member whose row keeps atoms fewer than T's rounding would
have handed back to him, who then acts for himself: T's member cannot be set to his row; an
error names him; no stream meets it. Any stream with the allowance at another figure than
nothing. Whom the collection takes, and that it skips nobody: a read answers the same
whether the collection has come or not, so no comparison of positions sees it; the model's
own tests hold it. What T would have done of itself where this model joins, and this
model's own refusal where every group in use counts more than he has.

**THE MODEL'S OWN PROOF SEES THE FINDING NOW** (`tests/common/per_borrower.rs`). It took the
figure each cover wrote as given, and so started where the cover started. It now carries a
second line for every member, T's member-by-member cover with the members' sum as each
cover's start, and holds at EVERY cover of every play, stream and fuzz stream: the start
(point 2: `a cover starts from the members' sum, or under it by the atoms kept for
roundings`), each member (points 1 and 3: `a cover leaves each member what the tested
design's would from the members' sum`), and where the atoms go (point 4: `what a cover
takes beyond what it sold and charged is the pool's rounding`: the counts of the groups
covered fall by exactly what was sold, what was charged and what the pool's rounding row
gained; held for an action whose covers are all in part and of one token, in which nobody
is handed over for, while nobody owes the collateral token). `walk_held` walks a stream
with all of it, every invariant and point (c) above.

**PLANTED FAULTS**, 19 new, family "". By the judge, one outside a bound each:
`CaUnitOver`, `CaManyUnitFewer`, `CaAtomBack`, `CaAtomTaken`, `CaManyAtomsTaken`,
`CaLeftOver`, `CaLeftUnder`, `CaPrincipalOver`, `CaManyPrincipalLower`, `CaCostLower`,
`CaPartOver`, `CaChargePartOver`, `CaManyPartUnder`, `CaSpareOver` (with the older
`CaUnitsRoundDown`, `MgPartRoundsUp`). By the model's proof: `CaStartTwoUnder` (a cover
starts two atoms a member low: the member check), `CaSlackOver` (one atom more kept out of
the next start: the start check), `CaDustElsewhere` (the kept atoms go to the fee pot: the
pool's rounding check), `CaAtomBack`, `CaAtomTaken`, `CaTwoAtomsTaken` (the hand-over: the
row check), `CaPartSmaller` and the older `CvGapIgnored` (a cover smaller, a cover later:
point (c)).

**ADDING AN ATOM OF COLLATERAL AFTER A SECOND COVER IS REFUSED: NOT T's, AND NOT NEW.** The
play: three borrow on one step with the opening margin at the line's own figure; the line
is raised twice (120,000 and 135,000 ppm), two covers in part; then a covered borrower moves
1 atom of collateral into his margin row. Here: refused `under the maintenance margin` (1
to 10,000 atoms; 1,000,000 is accepted and files him two steps up; after ONE cover 1 atom
is accepted). T does not refuse it: T has no margin row and a deposit files nothing; its
member stays on his level at the exact figure the cover wrote. The refusal is this
exchange's own rule of stage 2 that a person's own action files his position again by the
ladder: the ladder's step under the written figure counts less collateral a unit than the
cover left him at, and on the raised line that is under it. The same play run on the model
as it stood BEFORE the group accounting (the commit before 821655363a, built in a scratch
folder) answers the same, action for action. With the rounding allowance at nothing: the
same.

**THE PRINTING TESTS** (ignored; they hold nothing) all run in their final form: the wait
of an order, the figures above, the cost of one cover, the figures of the covers, what the
search finds at each allowance, and the judge's own totals. One had stopped before this
work: `the_figures_of_the_plays` at its play of a full step (a sale resting at 200 beside a
pool at 150 has been refused `not on the grid at this distance from the average` since the
grid far from the average came in). It now prints that refusal and goes on.

**NOT DONE.** The collection at 1 an action, the claim paid as far as the pot reaches, the
collection as an action needs it: the owner's answers of 22 Dec, the next commits.

## 22 Dec, 06:30: WHAT THE COLLECTION COSTS, AND WHAT AN ACTION NEEDS COLLECTED (read and measured for the owner's answers of 22 Dec; nothing is built here)

The owner's answer to the open point of 04:10 (first-hand, 22 Dec): the pool advances what a
cover's orders earned and is paid back as borrowers hand over; it must not touch the pool's
pricing; each order that comes in processes one covering claim, "assuming we don't have to
add indicies"; and, rather than refuse, an action that needs more than the row holds should
"attempt to proesss enough to cover then execute. Only really big orders wouldn't beable to
processs enough and those can be rerun in smaller attempts". This section is what was read
and counted for it. The printing test is `what_an_action_needs_collected`.

**WHAT THE COLLECTION COSTS WITH THE POSITIONS' SECOND KEY** (`filed`: market, token owed,
step, round, covers seen, account).
- Key writes. A cover: none (it writes its group's record alone). A hand-over: two (the old
  entry out, the new one in: `seen` is part of the key); one where his group was covered
  whole (his row goes). A person's own margin action that files him again: two; his first
  filing one, his last pay-back one. Kept besides: one small entry a position.
- Reads for each borrower the collection takes (`Book::late`): one seek among the groups
  covered whole; where there is none, the market's step rows up to the first with somebody
  behind (at most `stepsMax` a token, never the users); one seek in the key. Then the
  hand-over's own.
- One hand-over, by the model's counter (a `poke` that collects one against one that
  collects none): 2 transfers (his margin row to the pool's row; the pool's row on to the
  orders' pot while it is owed), 2 events, his position row and the 2 key writes; the
  group's record once an action. 64 in one action with 400 covered: 128 transfers, 128
  events, 193 rows besides the balances.

**WITHOUT THE SECOND KEY.** No existing key gives a market's positions in order: a position
is keyed (account, market), so one person's positions lie together and a market's lie
scattered over all accounts; the margin rows of the ledger are by the account first too;
the service's own second keys are on markets (by pair, by base, by quote) and on orders (by
owner and market, by owner). Worked for 400 positions in the market with 40 behind (with
the key: all 40 are found by 40 orders, two seeks each):
1. A pointer for each market that walks the positions' own key, one checked an order. No
   key writes: a pointer row, a position row and a group's record read an order. One who is
   behind is met every tenth order; all 40 after one pass of 400 orders, ten times slower,
   and a pass goes over every market's positions (the key begins with the account), so
   slower again by the number of markets. Checking ten an order is as fast as the key here,
   at ten reads every order. "The groups covered whole first" cannot be kept. And an action
   that must collect what it NEEDS (below) walks until it has found them: 27 needed is
   about 270 positions read in the one action, and more the more borrowers are NOT behind.
2. Positions keyed (market, account): the same pointer over this market's rows alone (400
   orders a pass). "All my positions" then needs the second key: the index moves.
3. A chain through the rows (each position names the next of its group; the group's record
   the first who is behind): as fast as the key; every hand-over, filing and leaving writes
   one or two OTHER borrowers' rows in place of the two key writes.
4. Nothing on chain: the action names whom to hand over for; one read to check him. The
   chain can then promise neither one hand-over an order nor what an action needs: somebody
   outside it has to know who is behind.
Every way that finds them as fast keeps the same information somewhere.

**WHAT AN ACTION NEEDS COLLECTED, MEASURED** on the code as it stands (the need is the fewest
hand-overs with which the action is accepted, found by setting the collection of the one
action; the order of the collection is the one it has; the one hand-over every action makes
counts toward it). The case of 04:10 (`a_covered_group`), the collection at 1 an action. A
spot sale of base of 1%, 10% and 50% of the pool's base.

40 covered. After the cover's action 39 are behind; the pool's row of quote holds 0, is owed
6,199,400 by the covered, owes the orders' pot 3,906,128, and has LENT 147,992,327 of its
reserve of 150,124,904.
- With the large bid beside the pool: each of the three sales needs 27 hand-overs. (The
  pool's part of the sale is 235,821 quote whatever its size; the bid pays the rest out of
  its own row.) Within 64: they go.
- With that bid cancelled (the sale moves the pool alone): 1% needs 34 and goes. 10% and 50%
  are refused `pool is lent out` with EVERYBODY handed over: the quote is out on loan, and
  no hand-over brings it. In smaller attempts 15,499 base (1.5%) goes once, with all 39
  collected; then no size does.
- The large order's claim: needs 25.

400 covered. 399 behind; the row holds 0, is owed 63,422,489, owes the pot 40,489,495, has
lent 1,479,923,247 of 1,501,249,340.
- With the bid beside the pool: each of the three sales needs 270. With 64 at most: REFUSED,
  AND NO SMALLER SALE GOES EITHER: the orders' pot is paid first out of every hand-over,
  255 of them before the row holds one atom, whatever the size of the sale.
- With the bid cancelled: 1% needs 349; 10% and 50% `pool is lent out`.
- The large order's claim: needs 255; collecting 64 an action it is paid in full by the
  fourth.

**THE WAIT OF 04:10 AGAIN, the collection at 1 an action** (as the code stands, a claim
refused whole): 4 covered: 3 behind after the cover's action, the large order's claim
refused until 1 other action has been accepted; 40: 39 behind, 24 other actions; 400: 399
behind, 254. The smallest order is paid at its first claim in all three.

**WHAT THE MEASUREMENT SHOWS THAT THE OWNER'S WORDS DO NOT SETTLE** (his to rule; nothing is
built for it). "Those can be rerun in smaller attempts" does not hold with 400: a refused
action leaves nothing, and no smaller sale goes until the pot is paid. What brings it in is
other accepted actions: 206 orders that do not need the row (one each), or the order
owner's claims. Three ways were put to him: as worded, with a refusal that does not promise
a smaller order where none will go; an action that reaches the most ends accepted having
only collected; a larger most.

**THE SIZE OF THE MOST, by count** (not measured on a node): a hand-over while the pot is
owed is two transfers and about as much again in rows and events. If a transaction carries
about a thousand transfers, 250 to 330 hand-overs fill one that does nothing else: 64 is
about a quarter of a transaction, 256 a whole one.

## 22 Dec, 06:45: THE POOL'S PRICE IS ITS BOOK'S, WHATEVER ITS ROW HOLDS (the owner's first condition; a test, no rule changed)

The owner, 22 Dec: the pool advances what a cover's orders earned and is paid back as the
covered hand over, and "it shouldn't impact the pools pricing algorithm". It does not, and
never did: every price is worked from the pool's BOOK (its two reserves and the kept
product, `Market.x`, `.y`, `.k`), and a hand-over moves tokens between rows and writes no
book. What is new is that it is held, and that the book is read for a price in one place.

**ONE PLACE FOR A TRADE.** `Run::book(market)` answers the reserves and the kept product. The
legs of a take, the stop of the speed limit, the surcharge's bands and the no chase bands
read it. (A cover's own purchase, the clock's average and the tests of a loan read the same
two figures of the market's row where they stood, as before; none reads a ledger row.)

**THE TEST** (`the_pools_price_is_its_books_whatever_its_row_holds`). Forty covered in a pool
whose quote nobody has borrowed; the cover bought from the asks and the pool's row paid
their owners at once. One book, three states of the pool's row of the collateral token:
ADVANCED (as the cover's action left it: the row holds less than before the cover and is
owed), OWED (twenty more have handed over), PAID BACK (everybody has). In each, on a copy,
to the atom the same:
- the price the pool quotes: what the least sale is paid, all of it by the pool;
- the pool's leg of a trade: a sale of 1% of its base, through the pool and on into the bid
  (the answer, what moved between the seller and the exchange, the reserves after);
- the bands a trade is given either way (`Model::bands`) and the stops of the speed limit
  (`State::limits`).
The play is held to be the play: the row holds more from state to state and is owed less,
nothing at the end; the market's two rows (stage 1's and stage 2's) are equal in all three.

**PLANTED** (`CaPriceFromRow`, family ""): the reserves less what the rows have yet to be
handed, and the kept product of those. Each of the three comparisons is red by itself.

**NOT HERE.** A trade the row cannot pay until it has collected (the owner's fourth
condition): the same test is run over such a trade with that rule.

## 22 Dec, 06:55: A KNOWN DIVERGENCE FROM THE TESTED DESIGN, PINNED AS IT IS (MENDED on 22 Dec, 08:30: the section of that hour; what follows is how it stood)

**NO LONGER SO.** Every deposit of collateral is accepted now, from one atom up (the section
of 08:30). The test named below is gone; its play is the first state of
`a_deposit_after_covers_in_part_leaves_him_on_the_group_he_stood_on`, and the rule as it
stood here is the planted fault `DpOff`.

**WHAT A PERSON SAW.** After forced covers in part, a borrower who adds a little collateral
is refused `under the maintenance margin`; one who adds enough is accepted. The tested
design (T) accepts every deposit: it has no margin row, and a deposit files nothing there.
It is older than the covers by the group's record: the model as it stood before them
answers the same, action for action (the section of 05:50).

**THE PLAY** (`known_divergence_a_little_collateral_after_two_covers_in_part_is_refused`).
Three borrow on one step, and the line is raised.
- After ONE cover in part: one atom of collateral is accepted.
- After TWO: the least deposit that is accepted is 665,607 atoms of quote, about half a
  hundredth of the 135,838,080 his position counts; 665,606 is refused.

**WHY.** A person's own action files his position again by the ladder. The figure a cover
writes for a group is the raised line's own, between two steps of the ladder; the ladder's
step under it counts LESS collateral a unit than the cover left him at, so on the raised
line that step is under it. He has to add enough to reach the next step of the ladder.
(After the first cover here his row already holds what the next step counts, to within an
atom, and the one atom files him there; after the second it does not.)

**PLANTED** for the pin: `MgFiledAbove` (filed one step higher than his collateral reaches):
one atom is then enough.

## 22 Dec, 07:10: ONE COVERING CLAIM FOR EACH ORDER THAT COMES IN: `sweep` IS 1 BY DEFAULT (the owner's second condition)

The owner, 22 Dec: "each order that comes in should process one covering claim". The
parameter stays (`sweep`, 0 to 16); its default is 1, was 2. Nothing else in the model's
code changes.

**THE VECTORS** (`ex-vec gen`): all 95 files of `vectors/stage2` changed. 85 in the
parameter alone (`"sweep": 1`, wherever the parameters are set or listed); 10 also in what
follows from who has handed over when: `play-three`, the six `play-sale-*`, and
`cover-stream-groups`, `-crossing`, `-quiet` (one hand-over in the action of a cover,
where there were two).

**WHAT MOVED IN THE TESTS.**
- `the_collection_is_bounded`: six on one step, the cover's action hands over for one and
  so does each action after it: six actions, where three handed over for two each. The
  same play at two an action stays beside it (`the_collection_at_two`): the planted fault
  of a row that forgets what it has seen is found by the hand-over's own check only where
  one action hands over for two (the same one twice); at one an action the model's
  invariants are red first.
- The pin of 06:55 reads 665,608 atoms, was 665,607: with one collected an action two of
  his group are behind at its second cover, and he keeps an atom fewer (the finding of
  05:50).
- THE JUDGE. The play `three` (two in one group) now meets the same finding and parts from
  T at its step 61 (`quote through the pool: ours 2088267563, tested 2088267564`), the step
  at which it parted with nobody collecting: with two collected an action both of its group
  had handed over before their second cover, with one the second is still behind. It
  joins the six in the judge's list `BEHIND` (seven plays), is compared step for step as
  far as step 60, and is held from there by the model alone like the six. The play of the
  finding (`sale-3p6`) keeps its figures to the atom; two are behind at its second cover
  where one was. The test of the plays held past the finding is named
  `the_plays_of_the_finding_are_held_past_it_by_the_model_alone`.

**WHAT RAN.** The judge whole, 50 green. As built now: 1,571 steps compared, 158 covers of a
group, 154 hand-overs, one of them for more than one cover; the largest differences as at
05:50 (1 unit, 0 atoms of collateral, 1 atom of `principal` and `cost`, 1 atom of his
part). With nobody collecting: as at 05:50, figure for figure.

**THE FINDING'S FIGURES WITH ONE COLLECTED AN ACTION** (start, member, group: atoms under T's
member-by-member figure, as in the table of 05:50). The allowance at nothing: `three` 2, 1,
2; `sale-1p5` 2, 1, 1; `-hourly` 5, 4, 6; `sale-3p6` 2, 1, 3; `-hourly` 6, 2, 6; `sale-10`
2, 1, 1; `-hourly` 6, 3, 6. At its defaults: `three` 2, 2, 2; 2, 2, 2; 5, 4, 6; 2, 1, 2; 5,
2, 6; 1, 1, 1; 6, 3, 7. Against the same action from the members' sum no cover is later
and none smaller; 2 of 75 in the six plays are one part of 2^20 larger (3,042 and 11,300
atoms more bought), in `three` 3 of 3 (2 of 3 at the defaults) by up to 2 parts (167, 168
atoms).

**THE WAIT WITH ONE COLLECTED AN ACTION** is in the section of 06:30 (a claim is still
refused whole here: 1, 24 and 254 other actions for 4, 40 and 400 covered).


## 22 Dec, 07:40: AN ACTION COLLECTS FOR ITS OWN PAYMENT (the owner's fourth condition; `collectMost`; the read `payable`)

The owner's ruling, 22 Dec, as the coordinator gave it: an action that needs the pool's
row, or the row the orders are paid from, to pay out more than it holds while covered
borrowers are behind FIRST collects hand-overs until the row holds enough, then executes
in full, in the same action. At most `collectMost` hand-overs in one action. Where that
many do not bring the row enough the action is refused whole, and leaves nothing.

**AS BUILT.**
- THE PARAMETER `collectMost` (`CoverParams.collect_most`, the last field of the market's
  parameters, the 29th of event 16): 64 by default, 0 to 256 (`bad params` over it). 0: an
  action collects nothing for its payment.
- ONE COUNT. The one hand-over every action makes (`sweep`) counts toward what the payment
  needs and toward the most: an action collects one always, then more only if its payment
  is short, and never more than `collectMost` in all. It collects ONLY AS MANY AS IT NEEDS,
  in the order the collection has (the groups covered whole first).
- WHICH ACTIONS: every transfer of an action's own out of the pool's row or out of the
  row the orders are paid from: a trade's pool leg, a loan, what a cancel or `cancelAll`
  pays an order's owner, a claim, an exit's claim. (A cover's own transfers never ask a
  row for more than it holds.)
- HOW (`Run::collected`, `Run::short`, `Run::collect_enough`, src/cover.rs). The action's
  effect is tried on a copy. Where a transfer of it finds its row short and somebody who
  owes that row is behind, the copy is thrown away, the collection hands over on the
  state for as many as bring the row what was missing, and the effect is tried again. So
  every hand-over's transfer and event 15 comes BEFORE the action's own transfers, and
  the action's prices and amounts are those it has with the row full: nothing of them
  reads a row (the test of 06:45, which now also sends the two sales of the play below as
  the cover's action left the pool and with everybody handed over: the answers, what moved
  and the reserves after are the same to the atom).
- AT THE MOST, the row still short: ONE PLACE, `Run::at_the_most`. Today it REFUSES THE
  ACTION WHOLE, with `order too large to fill in one go right now: a smaller one will go`
  where the pool's row holds something after the hand-overs, else with `pool is still
  collecting from covered borrowers: try again shortly` (the row holds nothing: every
  hand-over went to the orders' row first; or the row is the orders' own). A refused
  action leaves nothing, the hand-overs it made among it.
- AT ONCE `pool is lent out`, and nothing collected: where all that the covered owe the
  pool's row, less what the row owes the orders' row, would not bring it what is missing,
  and the token is lent. (To the few atoms a group keeps for its members' roundings: they
  come to the row with the group's last hand-over. 21 atoms in the play below.) Before
  this the text was said wherever the row was short and the token lent, collected or not.
- `pool is owed collateral` is said by nothing now. The constant stays for the planted
  fault that says it.

**WHAT THE TEXT `a smaller one will go` DOES NOT PROMISE.** It is true of the PAYMENT: the
pool's row holds something after the most. It is not always true of an ORDER: a take hands
in 10,000 atoms at least, and beside a large resting order the pool's leg of a sale is the
same for every size (the pool goes to the order's price and no further). Where the least
order's own payment is more than the row holds after the most, no order goes. The read
below says the figure itself, so a form can say it before the press.

**THE READ `payable(market, token)`** (`Model::payable`): what the pool's row of the token
can pay out. Three figures.
- `holds`: what the row holds. One read.
- `now`: THE MOST ONE ACTION CAN HAVE IT PAY RIGHT NOW: what it holds after the hand-overs
  one action may make. An action that needs no more of the row goes; one that needs more
  is refused. Cost: the collection of one action without the writing: at most `collectMost`
  positions, each found through the index the collection reads, with its group's record.
  No scan.
- `once_all`: what it holds once everybody has handed over and the orders' row is paid:
  `holds`, and what the covered owe the row, less what the row owes the orders' row. A
  payment over it the pool cannot make whoever hands over: the rest is lent. Cost: three
  reads, whatever the number behind. It is `now` where no more than `collectMost` are
  behind, to the roundings' atoms (those are in `now`).
A form: the payment is no more than `now`: the button is on. More than `now` and no more
than `once_all`: off, "the pool is still collecting"; more than `once_all`: off, "the pool
is lent out".

**THE PLAY OF THE TESTS** (`a_lent_pool_owed`, tests/cover_accounting.rs): forty covered in
a pool of 10,000,000 base and 1,500,000,000 quote whose quote is lent out, the large bid
cancelled. 38 are behind; the pool's row of quote holds nothing. A spot sale of 10,000
base needs 25 collected, one of 100,000 base 33. `payable`: holds 0, now 22,932,979,
once_all 22,932,958.

**THE TESTS, each seen red by its planted fault** (the family "", crate tests only):
| the check | the planted fault |
|---|---|
| an action collects what its payment needs, and no more (25 and 33 hand-overs) | `CaExecutesFirst` (nothing is collected: the transfer fails), `CaCollectsMore` (one more) |
| at the most an action is refused whole, with its own text (the larger sale at 32: `order too large ...`; the smaller at 8: `pool is still collecting ...`) | `CaCollectsPastMost`, `CaOldRefusal` (the old `pool is owed collateral`) |
| a refused action leaves nothing of its collection (the kept state is the state before) | `CaRefusalCollects` |
| a smaller attempt goes and keeps what it collected (25 fewer are behind) | `CaCollectsMore` |
| what all the covered owe would not pay is refused as lent out, at once (half the pool, with 8 and with all collected) | `CaLentNotAtOnce` |
| the read says what one action can have the pool pay; and what it holds once everybody has handed over | `CaReadPastMost`, `CaReadForgetsPot` |
| `collectMost` over 256 is refused | `CaMostAnyNumber` |
| a trade that collects first is paid what it is with the row full | `CaPriceFromRow` |
The tiny pool's play (`a_tiny_pool`): the owner's ONE claim hands over for two and is paid
in full, where it was refused until others had collected. `CaExecutesFirst` and the
hand-over that does not pay the orders' row first turn it red.

**MEASURED, as the rule is built** (`what_an_action_needs_collected`, `--ignored`; the tiny
pool, lent, as the cover's action left it; one collected an action, at most 64 for a
payment; a spot sale of base sized at 1%, 10%, 50% of the pool's base).
| | 40 covered (39 behind) | 400 covered (399 behind) |
|---|---|---|
| the pool's row of quote: holds; is owed; owes the orders' row | 0; 6,199,400; 3,906,128 | 0; 63,422,489; 40,489,495 |
| `payable`: now; once everybody has handed over | 2,293,273; 2,293,272 | 0; 22,932,994 |
| the large order's claim | goes, 25 hand-overs | refused `pool is still collecting ...` (needs 255) |
| a sale, the bid beside the pool, each size | goes, 27 hand-overs, the pool pays 235,821 | refused `pool is still collecting ...` (needs 270); no smaller order goes |
| a sale of 1%, the bid cancelled | goes, 34 hand-overs, the pool pays 1,486,285 | refused `pool is still collecting ...` (needs 349) |
| a sale of 10% or 50%, the bid cancelled | `pool is lent out`, at once; one smaller sale of 15,499 base goes (39 hand-overs), then nothing: the row holds 121 atoms | `pool is lent out`, at once |
THE WORK of one action (transfers, events, rows written): no hand-over 0, 0, 0 more than
its own; one 2, 2, 4; a claim that collects 25: 51, 52, 76; a sale that collects 27: 56,
58, 82; one that collects 34: 61, 71, 103; 64 hand-overs: 128, 128, 193.

**NOT SETTLED, THE OWNER'S** (put to him by the coordinator; nothing of it is built): with
400 behind no order that needs the pool's row goes until the orders' row is paid (255
hand-overs), and a refused action brings nothing in: only actions that go (a poke, a
trade that needs nothing of the row, a borrower's own action) and, from the next section
on, claims, bring it nearer. What an action at the most does sits in `Run::at_the_most`
alone.

**THE VECTORS.** 95 of the 96 files of `vectors/stage2` that stood changed, in this
alone: `collectMost` in their parameters. ONE NEW FILE, `cover-collect-for-payment` (71
steps): twenty-four covered in the tiny lent pool; a sale refused `pool is still
collecting ...` with `collectMost` 1; a sale of 14,000 base refused `order too large ...`
with `collectMost` 17, and the sale of 10,000 base that then goes, handing over for 17
first; with `collectMost` back at 64 the sale of 14,000 refused `pool is lent out`. The
two refusals at the most are in the list every stage 2 set must show (`REFUSALS2`).

**ALSO.** The streams and plays are walked against the member-by-member reference with
one collected an action (the default), with two, and with nobody collecting: 1,143, 1,133
and 1,187 actions, no action refused at the most in any.

## 22 Dec, 07:50: A CLAIM IS PAID AS FAR AS ITS ROW REACHES; THE REST STAYS CLAIMABLE ON THE ORDER (the owner's fifth condition; `Order.unpaid`, event 18)

The owner's ruling, 22 Dec, as the coordinator gave it: a claim also collects what it
needs, up to the same most, and is then paid in full; if the most is reached it is paid as
far as the row the orders are paid from reaches, keeps what it collected, and the rest
stays claimable on the order. A claim is never refused whole for this reason (a claim
cannot be sent again smaller).

**AS BUILT** (`Run::claim_pays`, src/cover.rs; `settle`, src/model.rs).
- A claim whose row holds less than it may claim, covered borrowers who owe that row being
  behind, collects as any payment does. At the most, the row still short, IT IS ACCEPTED:
  it is paid all the row holds, the hand-overs it made stay, and the rest stays claimable.
  Nothing there to pay even then: accepted, the order's row as it was (the collection
  stays). The one case it is refused, with `pool is still collecting ...`: the market
  collects nothing at all (`sweep` 0 and `collectMost` 0) and the row holds nothing, so
  the action would do nothing.
- WHAT THE ORDER'S ROW GAINS: `unpaid`, a u64, atoms of the token the order is paid in:
  what a claim did not pay of what the order had earned by its shares up to its `acc0`.
  0 for every order but one whose claim was paid in part. `acc0` moves to the level's
  `acc` as at every claim; what a claim pays is the figure by shares since then PLUS
  `unpaid`; the next claim, or the cancel, pays it first. (An order alone in its
  generation is paid all the generation is due, as before: what a claim paid in part
  leaves of that stays in the generation's `due`.)
- An order paid in part STAYS, whatever its generation: the claim that pays the rest
  gives back what it did not sell and removes it.
- THE READS: `order_figures` and `order_pays` (the final `me.orders` answer's
  `claimable`) count `unpaid`: SHOWN = PAID still means what the order may claim; a claim
  pays that much as far as the row reaches. In a stage 2 file the query asks `unpaid`
  too, after `claimable`.
- EVENT 18, `orderUnpaid`, to the account: `[account, order, market, unpaid]`, the
  absolute value, whenever an order's `unpaid` changes; right after the order's event 4.
  The fixed order of an action's events: 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 18, 3, 15,
  10, 14, 5, 6, 17. The picture a page keeps from the events alone (live.md; the tests'
  `common/picture.rs`) folds it and says what the order may claim.
- A CANCEL IS NOT A CLAIM: it is paid in full or refused whole at the most, as any
  payment. The owner's claims bring his row in; then the cancel goes.

**THE TESTS** (`a_claim_in_part`, tests/cover_accounting.rs: forty covered in the lent
pool ten times the tiny one, 39 behind, the most one action may collect set to 10; the
large order shares its generation with the small one and may claim 63,423,316):
| the check | the planted fault |
|---|---|
| a claim at the most is paid as far as its row reaches, and keeps what it collected (3 claims: 40,285,835, 15,890,740, 7,246,741; 10, 10 and 5 hand-overs) | `CaClaimPaysPastPot` (an atom more than the row holds: the transfer cannot be made) |
| the rest stays claimable on the order (its `unpaid` and the read, after every claim; in all he is paid what he could claim, to the atom; then `nothing done`) | `CaRemainderLost`, `CaRemainderTwice` |
| the events say what a claim left unpaid (the picture against a fresh read after every claim) | `CaUnpaidUnsaid` |
| at the most a cancel is refused whole | `CaCollectsPastMost`, `CaOldRefusal` |
Every claim of the wait below also passes the member-by-member reference and every
invariant of the model.

**THE WAIT, IN CLAIMS** (`how_long_an_order_waits_for_the_covered`, `--ignored`; the tiny
pool, lent; nobody else acts and the owner sends nothing but his claim; at most 64
collected by one action). One collected an action:
| covered | behind after the cover's action | the pool's row owes the orders' row | the large order | the smallest order |
|---|---|---|---|---|
| 4 | 3 | 2,474,033 | may claim 6,331,043: 1 claim (2 hand-overs) | 12,662: 1 claim |
| 40 | 39 | 3,906,128 | 6,332,993: 1 claim (25 hand-overs) | 12,665: 1 claim |
| 400 | 399 | 40,489,495 | 63,441,793: 4 claims, paid 33,138,044, 10,173,069, 10,173,056, 9,957,624 (64, 64, 64, 63 hand-overs) | 12,688: 1 claim |
With 2 and with 16 collected an action: the same counts of claims (1, 1 and 4); at 400 the
first claim pays 33,296,998 and 35,522,354. Where these lines said "by claims alone:
NEVER" (the section of 04:10, and of 06:30 for 400), they now say a count.
THE WORK of the claim that collects 64 (transfers, events, rows written): 129, 131, 193.

**WHAT THIS DOES TO THE POINT NOT SETTLED** (the section of 07:40): with 400 behind, no
order that needs the pool's row goes until the orders' row is paid, and a refused action
still brings nothing in; but the owner's own four claims now pay that row (255
hand-overs). After them (`what_an_action_needs_collected`, `--ignored`): 144 behind, the
orders' row owed nothing, and the sale of 1% beside the large bid, which needed 270, hands
over for 15 and goes. (At 40: after his one claim 14 are behind and that sale needs 2.)

**THE VECTORS.** 15 files of `vectors/stage2` moved in the `me.orders` query alone
(`unpaid` asked and answered, "0"). `cover-collect-for-payment` has two steps more (73):
with `collectMost` 1 the owner's claim of order 2 hands over for one, is paid 3,339,605 and
event 18 says 3,001,997 unpaid; his claim at the end pays 3,002,299 (all his generation is
due) and event 18 says 0.

## 22 Dec, 08:30: A DEPOSIT AFTER COVERS IN PART LEAVES HIM ON THE GROUP HE STOOD ON (the divergence of 06:55 is mended: "filed no lower than the cover left him")

The ruling, 22 Dec, as the coordinator gave it: of the three ways the first and no other,
"filed no lower than the cover left him". A deposit of collateral that does not reach the
next step of the ladder puts him back on the group he stood on, at the figure the cover
wrote; so any deposit is accepted, as the tested design (T) accepts it. No new row, no new
index, no change to where new loans file. The other two ways are not built.

**WHAT A DEPOSIT DOES NOW.** A borrower may put any amount of collateral into his margin
row, from one atom up, whatever covers came before. Where what his row then holds reaches a
higher step of the ladder he is filed there, as always. Where it does not, and a cover has
written the figure of the group he stands on, he stays on that group exactly as his
hand-over left him: the same step, the same units, the same collateral counted. Nobody else
of the group moves, and the group's record (its units, its collateral, the atoms it keeps
for its members' roundings, so where its next cover starts) is to the atom what it was.
What he put in lies in his margin row, his own, counted for nothing until, with what he
adds later, it reaches a step; then all his row holds is counted, as the filing always
counted it. His own action hands over for him first, as every action of his does, and his
event 10 says the same step, units and `ratio`.

**WHERE THE RULE BEFORE REFUSED** (the section of 06:55; measured again while the vector
was made). A cover in part keeps the group's place, the number of its step, and writes its
figure, the raised line's own. A person's own action filed him again by the ladder. While
the figure the covers wrote has not passed the ladder's next step above the group's own,
the ladder's step for his collateral is his group's own and that filing put him back on it
by itself. Once it has, the ladder's step for his collateral is a fresh one UNDER the
figure, and so under the raised line: `under the maintenance margin`, until he added enough
to reach the ladder's next step (665,608 atoms in the pin's play, about half a hundredth
of the 135,838,080 his position counts).

**AS BUILT** (`margin_enter`, `margin_end`, `stands_on`, src/margin.rs).
- `margin_enter` takes the sender's position off its group, as before; where a cover wrote
  the group's figure it keeps the group's row as it was, for this action alone (`Stood`:
  the row; and, where he was the group's last member and the row went, the units of the
  group nobody answered for, which left the token's units with it). Nothing is stored.
- `margin_end` works out where the filing puts him BEFORE it writes anything: the step
  and the collateral a unit that step counts, or the refusal.
- A DEPOSIT is `toMargin` of the token he does not owe, in an action that paid nothing
  back, borrowed nothing and took nothing out. Where the filing would refuse it, or put him
  on a figure NOT ABOVE the one the cover wrote for the group he stood on, `stands_on`
  puts back exactly what `margin_enter` took: the group's row, his second key and, for the
  group's last member, its spare units in the token's units and the count of steps in use.
  His position's row is not written.
- Every other action of his own (collateral taken out, a payment back, a loan, an order, a
  cancel, a claim) is filed as before, and a cover reads the group as before.

**THE TESTS** (`a_deposit_after_covers_in_part_leaves_him_on_the_group_he_stood_on`,
tests/cover_accounting.rs). The pin's play: three borrow 1,000,003, 2,500,001 and 777,777
base on one step and the line is raised to 0.12 and to 0.135, ten minutes apart. Four
states: as the pin stood (two covers, two of the three behind); everybody handed over for;
the last of his group (the other two have put in more and stand higher; the units their
roundings left spare, three, are the group's still); one cover only. In each, 1, 10 and 10,000
atoms and one atom less than reaches the next step (665,607 in the pin's state, the
largest the rule before refused; after one cover one atom already reaches it).
| the check | the planted fault, and what is red |
|---|---|
| a deposit after covers in part is accepted | `DpOff`, the rule before: `m1 puts in 1 atoms: under the maintenance margin` |
| it leaves him where his hand-over alone leaves him (his row and its read against the same state after actions that only collect) | `DpAtomCounted`, an atom of what he put in counted as his group's: his row counts 135,838,081, with nothing put in 135,838,080 |
| it moves nobody else and nothing of his group (the whole margin book against that state) | `DpSlackDropped`: the group keeps 0 atoms for roundings, kept 2. `DpSpareNotBack`, the last of his group: the token's units are 223,287,695,537, were ...540 |
| what he put in is his own (every row of the ledger against that state, but for the atoms moved from his spot row to his margin row) | `DpAtomGained`, an atom of the pool's row paid into his margin row: after a deposit of 1 atom his row holds 137,258,452; with nothing put in, 137,258,450 |
| a deposit that reaches the next step files him there, as before (one deposit of the least that reaches it; and the rest on top of what an earlier deposit left in his row: the books the rule before leaves) | `DpNeverUp` |
| collateral taken out and a new loan after such a deposit file as they did before (each against the rule before, at the raised line and with the line back) | `DpAnyAction`: `m1 takes out what he put in: accepted; by the rule before: collateral in use` |

**THE MEMBER-BY-MEMBER REFERENCE HAS TWO MORE CHECKS** (tests/common/per_borrower.rs; they
hold in every play and stream the tests walk, with and without deposits):
- a cover never starts OVER its members' sum (it was measured, 0 of 232; now it is held);
- his own action leaves his row counting never more than his units at his group's figure.

**DEPOSITS MIXED INTO THE HOURLY PLAYS**
(`deposits_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings`). The four hourly
plays of the vectors (three who owe USD between them, the price falling, a clock step
every hour for twenty-five hours and a cover in part at each); after
the clock step of every hour, and of every third hour, one of the three in turn puts in 1,
10, 100, 1,000, 10,000, 2, 37, 512, 4,999 or 9,999 atoms of BTC. The allowance at nothing
and at its defaults; one collected an action and nobody collecting: 32 walks, each held as
every stream is (the reference at every cover and hand-over, every invariant, each
covering action against the same action from the members' sum) and EVERY DEPOSIT ACCEPTED.
Planted, red by name in the walks of one play: `DpOff` (`every deposit is accepted`),
`DpAtomCounted` (`his own action leaves his row counting never more ...`: 1,027,224,187
for units his group's figure counts 1,027,224,186 for), `DpSlackDropped` (`a cover never
starts over the members' sum`: from 3,264,391,342 where its 3 members count ...341).
THE TABLES (`the_tables_with_deposits_mixed_into_the_hourly_plays`, `--ignored`; the four
plays together, 100 covers in part in every line; "before all": covers of the group of
several before all had handed over; "start", "member", "group": the most atoms a cover
started under the members' sum, one member stood under T's member-by-member figure, the
members of one group together):
| the allowance, collected an action | no deposit: before all; start, member, group; hand-overs | a deposit every hour | every third hour |
|---|---|---|---|
| nothing, 1 | 72; 6, 4, 6; 106 | 30; 3, 2, 3; 220 | 66; 5, 4, 6; 136 |
| nothing, 2 | 72; 4, 3, 4; 178 | 0; 0, 0, 0; 250 | 48; 3, 2, 3; 202 |
| nothing, nobody collecting | 72; 37, 25, 37; 10 | 72; 5, 4, 6; 90 | 72; 14, 9, 14; 37 |
| defaults, 1 | 72; 6, 4, 7; 106 | 30; 3, 2, 3; 220 | 66; 5, 4, 6; 136 |
| defaults, 2 | 72; 4, 3, 4; 178 | 0; 0, 0, 0; 250 | 48; 3, 2, 3; 202 |
| defaults, nobody collecting | 72; 35, 25, 35; 10 | 72; 6, 4, 7; 90 | 72; 14, 9, 15; 37 |
In every line: no cover started over the members' sum; none came earlier than from the
members' sum and none was made only here; at most 2 of the 100 were one part of 2^20
larger (11,300 atoms more bought), as without deposits. In these walks no figure is larger
with deposits than without: a deposit is the depositor's own action, which hands over for
him, so fewer covers find somebody behind.

**THE JUDGE** (`a_deposit_after_covers_in_part_stands_where_the_tested_models_member_stands`,
judge/judge.rs). T has no margin row and no deposit: collateral is what a level counts for
a member's units, taken from his wallet when he joins the level, and all else he holds is
his wallet's. So a deposit that leaves him on his group is no action there, and one that
files him higher is its `SetLevel`; the judge counts his spot row and his margin row
together against T's wallet, as everywhere. THE WORLD: the pin's loans and raises in a pool
seven times the streams' (the pin's own pool is over the 2^40 - 1 atoms T's amounts end
at), the allowance at nothing as in every judged run; so the figures are not the pin's own
(the least that reaches the next step is 665,675 here).
- The three after two covers, everybody handed over for: deposits of 1, 10, 10,000 and
  665,674 atoms. The whole play is the same in both, step for step: before and after the
  deposit he stands on step 514 with 52,232,674,083 units and 135,952,496 atoms counted,
  here and in T; the later cover (the line to 0.15) buys 336,060 and sells 50,412,773 for
  the three, the same in both; and so does every hand-over after it.
- One alone after two covers (a group of one): 1, 10, 10,000 and 681,847 atoms, the same
  ((514; 52,205,164,529; 135,863,633); the later cover buys 79,395). 681,848 file him on
  step 518 in both (137,944,745 counted), and the later raise does not cover him.
- The three after ONE cover: one atom already reaches the next step; he is filed on 516
  in both and the later cover is the same.
- Planted, the judge's own lines: `DpOff`: `we refuse the move: under the maintenance
  margin`. `DpAtomCounted`: `taker's collateral counted on the base step 514: ours
  135952497, tested 135952496`. `DpAtomGained`: `taker's quote: ours moved by 119351707,
  tested by 119351706`.
- SOMEBODY BEHIND (nobody collecting): the judge cannot go past finding 1 of 05:50. The
  three after two covers part at the second cover, BEFORE the deposit (the figure a cover
  writes); after one cover they part at the cover after the deposit, by the same line.
  These states are held by the model's own walks above, inside the bounds of that finding.

**FINDING 3 (met by the judge's play of the deposit; NOT OF THE DEPOSIT: the same with the
rule before planted; the owner's to rule; AS BUILT STANDS; no bound was widened): A MEMBER'S
COUNTED COLLATERAL CAN BE ONE ATOM UNDER T's MEMBER WITH EVERYBODY HANDED OVER.** Point 3 of
finding 1 ("each member keeps never more than T's member, and fewer by at most his share
of that difference", none here) is one atom too strong, for the cause of finding 2: a
group of several keeps units no member answers for, and the figure a cover writes is what
is left over ALL the group's units; T's level has its members' units alone. The two give a
member the same atom unless his count is a whole number of atoms to within the part of
those spare units. THE PLAY
(`finding_a_member_is_counted_an_atom_under_where_his_count_is_whole_to_within_a_spare_unit`):
the three after two covers, everybody handed over for; taker puts in the least that
reaches the next step (665,675) and is filed on 518, in both; the line is raised to 0.15
and the two who remain are covered, the same cover in both (257,483 bought), both counting
406,956,912 for the group. Over T's 154,332,144,603 units maker's count is 310,390,940.0006,
rounded up 310,390,941; over this model's 154,332,144,604 it is 310,390,939.9986, rounded
up 310,390,940. Never an atom more for him; the atom stays in the group's count and is the
pool's rounding. The judge's line for it is red in that play and the test pins the line.

**WHERE THE MODEL AND T STILL PART AFTER A DEPOSIT** (neither was bent):
1. WHAT HE PUT IN UNDER A STEP CANNOT LEAVE AGAIN WHILE HE STANDS AT THE RAISED LINE:
   taking out the 10,000 atoms he put in, or one atom, is `collateral in use` (a withdrawal
   files him by the ladder, under the figure the cover wrote), and so are the atoms his row
   held uncounted before (1,420,370 in the pin's play). With the line back where it was all
   three are accepted. As before the mend, action for action (`AFTER_A_DEPOSIT`). In T
   those atoms never left his wallet: there is nothing for it to refuse.
2. THE OTHER ACTIONS OF HIS OWN AT THE RAISED LINE ARE FILED BY THE LADDER STILL (printed
   by `what_a_borrower_covered_in_part_is_answered_at_the_raised_line`, `--ignored`): in
   the pin's play he owes 796,469 base; paying back 1 or 100 is `under the maintenance
   margin`, the least payment accepted is 3,844; buying back 10,000 by a margin take is
   refused, 100,000 accepted; the cancel and the `cancelAll` of his own small resting
   margin ask (10,000 base) are accepted after the first cover and `under the maintenance
   margin` after the second. T accepts every payment back. Not of this job.
3. With somebody behind: finding 1, as above. 4. Finding 3, one atom.

**THE VECTORS.** One new file, `cover-deposit-after-covers` (stage 2, 13 steps; rules CV2,
MG4); no other file moved, and none moved before it was added (no file deposited a little
after covers that had carried the figure past a step). Bob and carol sell 1,000,000 base
borrowed on one step, each with the least quote of his own that files him there (11,983,535
and 12,213,561); the line is raised to 0.12 and to 0.15, a cover in part each; bob puts in
1 atom, 10,000, then 800,571 (all but one atom of what reaches the next step): accepted,
his event 10 the same step, units and `ratio` each time; one atom more files him on the
next step (event 11: two steps in use; `ratio` 0); the line to 0.16 covers carol's group
alone. Planted, of the family `cover-deposit`: `DpOff` (refused at the first deposit),
`DpNeverUp` (the atom that reaches the next step does not file him there).

**WHAT RAN.** The model's suite whole: 179 green (10 more are printers, `--ignored`). The
judge whole, printers too: 54 green. `ex-vec gen`: the one new file, no other moved.
`check`: 204 vectors, none failed. `faults`: 194 caught by their families, 134 held by the
crate's tests, none uncaught. `coverage`: 36 rules and 28 refusals looked for, none not
covered.

## 22 Dec, 10:00: HIS OTHER ACTIONS AFTER COVERS IN PART LEAVE HIM ON THE GROUP HE STOOD ON TOO (a payment back, a buy-back, a cancel, a claim; the model is brought to the tested design)

The ruling, 22 Dec, as the coordinator gave it, on the one ground that the tested design
(T) is the reference: for a part payment back (from one atom), a buy-back by a margin take,
a cancel and a `cancelAll` of his own resting margin order, and a claim that brings little,
FIRST ask T what it does; where T accepts and leaves him on his level with fewer units the
model does the same, and where T refuses the model refuses too.

**WHAT T ANSWERS** (asked alone, on a copy of its side as each play of the pin leaves it:
`what_the_tested_model_answers_a_borrower_covered_in_part`, judge/judge.rs, `--ignored`;
the three after two covers, the three after one, one alone after two; taker's level is 514
in each, and its ratio is the figure the cover wrote).
- A PAYMENT BACK (`Repay`, by parts in a million of his units): ACCEPTED in every state
  and at every size, from 1 part in a million (one atom of base here) to all of it. He
  stays on his level with the units left, counted at the level's figure; what the level no
  longer counts is his wallet's again; the level's ratio does not move. After two covers,
  the three: 52,232,674,083 units and 135,952,496 atoms counted; after 1 part in a million
  52,232,621,851 and 135,952,360 (136 atoms back in his wallet, one atom of base paid);
  after 100,000 parts 47,009,406,675 and 122,357,246. All of it paid: no position, and
  where he was alone the level is gone. `Repay` has no test of a margin or of the line.
  Its only refusals: no debt, nothing to remove (parts that round to no unit), no funds.
- A BUY-BACK is two actions there, a purchase from his wallet and the payment: ACCEPTED,
  the same.
- A LEVEL DOWN (collateral out): REFUSED `withdraw: below the creation bound` in every
  state. A LEVEL UP: accepted after one cover (516); after two covers the grid's next level
  counts less a unit than the figure the cover wrote, so the move is a move down and is
  refused by the same words (here: the ladder's step under the figure is under the line).
- A LOAN MORE on his level: REFUSED `borrow: its own level would be past the edge`.
- T HAS NO MARGIN ORDER (the loan of an order as it is posted is this exchange's own) and
  pays the makers of an order as it fills, into the wallet: no cancel and no claim files a
  position there. What a cancel of his margin order gives back here pays back: T's `Repay`.
  What a claim brings is collateral come in: in T it is in his wallet, and nothing is
  filed.
- T HAS NO BORROWER WHO IS BEHIND: its cover brings every member to date, so with nobody
  collecting here its side, and its answers, are the same as with everybody handed over.

**WHAT HE IS ANSWERED NOW.** An action of his own that borrows nothing and takes nothing
out, after covers in part, is accepted whatever its size: collateral put in; a payment
back by a move of the token owed or by a margin take that buys it; the cancel or
`cancelAll` of his own margin order; a claim. Where it reaches a higher step of the ladder
he is filed there, as before. Where it does not, he stays on the group he stood on, at
the figure the cover wrote: with the units he had, exactly as his hand-over left him;
with fewer (he paid back), counted for exactly the units he has left at that figure, the
rest of what his row holds lying there uncounted, his own. Nobody else of the group
moves; the group's units and count change by his change and nothing else of its record
does. A loan, collateral taken out and a margin order that needs a loan are judged as
before.

**AS BUILT** (`margin_end`, `stands_on`, `back_on`, src/margin.rs). The rule of 08:30 read
"a deposit of collateral"; it now reads "an action that borrowed nothing and took nothing
out". With the units he had: `stands_on`, as for the deposit, where his row still holds
what his position counts. With fewer: `back_on` (where he was the group's last member the
row is back as he left it, emptied, with the units nobody answers for back in the token's
units; T keeps such a level, empty, for its member to join again at once), and then the
filing's own lines at the group's step and figure, where his row holds what the group
counts for the units he has left. Where his row does not hold it, the ladder's answer
stands as before. No row, no index; a cover reads the group as before; new loans file as
before.

**WHAT IS HELD** (tests/cover_accounting.rs; every line has a planted fault that turns it
red, by name).
`his_other_actions_after_covers_in_part_leave_him_on_the_group_he_stood_on`. THE STATES:
the pin's play after two covers in part as it stood (two of the three behind), with
everybody handed over for, and with `m1` the last of his group; the three after ONE cover
with nothing in `m1`'s row that his step did not count; and ten times the pin's sizes with
two small margin asks of `m1` (one filled and not claimed, one resting). In each of the
pin's three states, for a payment by a move of 1 and 100 base and of one atom less than
the rule of 08:30 accepted (3,843 as the pin stood), and for a margin take that buys 1,000
and 5,000 base and one atom less than that rule accepted; in the state after one cover for
the small ones; in the state with orders for the claim of the filled ask, the cancel of
the resting one, and `cancelAll` (each `under the maintenance margin` by the rule of
08:30). Against the same state after pokes that hand over for the same people:
| held | planted | its red line |
|---|---|---|
| the action is accepted | `RpOff` (the rule of 08:30: only a deposit of collateral is left so) | `[an action that makes him no weaker is accepted after covers in part] as the pin stood: m1 pays back 1 base: under the maintenance margin` |
| (a) he stays on the group he stood on, counted for exactly the units he has left: the same step, round and covers seen; with the units he had his row is the hand-over's to the atom, with fewer it counts them at the group's figure and not an atom more | `RpAtomKept` (an atom more counted) | `[he stays on the group he stood on, counted for exactly the units he has left] ... his row (step, units, collateral counted) is (514, 52197217034, 135837946), was (514, 52197269231, 135838080); the group's figure counts Some(135837945) for the units he has left` |
| the units he paid back leave the token's units and nothing else does (the group's units nobody answers for come back with a group he was the last of) | `RpSpareNotBack` | `[the units he paid back leave the token's units, and nothing else does] the last of his group: m1 pays back 1 base: he paid back 52197 units; the token's units and steps in use are (223287643340, 2), were (223287695540, 2)` |
| (c) nobody else moves, and his group changes by exactly his change: the whole margin book is the pokes' but for his row, the payment's debt rows, and his group's units and count less what he had plus what he has | `RpUnitsStay` (the group keeps the units he paid back) | `[nobody else moves, and his group changes by exactly his change] ... the groups (step, units, count, kept for roundings, members) are [(514, 223287695540, 581083144, 2, 3)]; by his change alone, [(514, 223287643343, 581083144, 2, 3)]` |
| (b) no atom comes to him that his action did not bring (a move, a cancel, a claim: the pool's row of his collateral is the pokes'; for a take the judge holds his balances) | `DpAtomGained` | `[no atom comes to him that his action did not bring] ... the pool's row of his collateral holds 149999452438690; after the pokes alone, 149999452438691` |
| an action that reaches a higher step files him there, as before (the same books as the rule of 08:30 leaves) | `DpNeverUp` | `[an action that reaches a higher step files him there, as before] as the pin stood: m1 pays back 3844 base: accepted; by the rule before: accepted` |
| (d) what makes him weaker is judged as before: after a payment of 100 base, taking out one atom of collateral, borrowing 100,000 base more and posting a margin ask of 100,000 are answered as the rule of 08:30 answers them, books and words (`collateral in use`, `under the opening margin`, `under the opening margin`) | `DpAnyAction` (a withdrawal and a loan are left so too) | `[what makes him weaker is judged as before] after a payment, m1 takes out one atom of collateral: accepted; by the rule before: collateral in use` |
| a take that spends collateral his group counts and pays nothing back is judged as before | `RpShortStands` | `[a take that spends collateral his group counts and pays nothing back is judged as before] m2 buys 1 base with his collateral: accepted; by the rule before: under the maintenance margin` |
| a payment that frees less than his row is short of is judged as before | `RpShortStays` | `[a payment that frees less than his row is short of is judged as before] m3 pays back 1 base after the allowance was raised to 1000: accepted; by the rule before: under the maintenance margin` |

(d) AGAINST T. T refuses each of the three as well: a level down is `withdraw: below the
creation bound`, a loan more `borrow: its own level would be past the edge`. But T's member
has the collateral a payment freed back in his wallet, where there is nothing to refuse;
here those atoms lie in his margin row and cannot leave while he stands at the raised line
(`collateral in use`, as measured for the deposit at 08:30). The coordinator's proviso
("provided the tested design refuses it too") is not met for them: its own job follows.

`his_other_actions_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings` (e). The
four hourly plays, with every hour and with every third hour an action of one of the three
borrowers in turn: a payment back by a move (1 atom, which pays nothing back yet and lies
in his row, to 20,000,000), a margin take that buys back (1,000 to 1,000,000), a deposit.
Every walk passes every check of the reference (a cover never starts over the members'
sum; no member's row counts more than his units at his group's figure; the bounds of the
findings of 05:50), and no action of theirs is refused `under the maintenance margin`.
Planted, red by name in the walks of one play: `RpOff` (`[every action of his own that
makes him no weaker is accepted] maker ToMargin { market: 1, token: 2, amount: 1 }: under
the maintenance margin`), `RpAtomKept` (`[his own action leaves his row counting never
more than his units at his group's figure] lender: his row counts 980969905 for
233018810905210 units on step -134; his group's figure counts Some(980969904) for them`).
THE TABLE (`the_table_with_his_other_actions_mixed_into_the_hourly_plays`, `--ignored`;
the four plays together; the columns as in the table of 08:30; with an action every hour
the payments keep them over the line longer, and 49 covers in part are made, not 100):
| the allowance, collected an action | no action of his: before all; start, member, group; hand-overs | an action every hour (49 covers) | every third hour (100 covers) |
|---|---|---|---|
| nothing, 1 | 72; 6, 4, 6; 106 | 18; 3, 3, 4; 88 | 72; 6, 5, 7; 127 |
| nothing, 2 | 72; 4, 3, 4; 178 | 3; 2, 1, 3; 106 | 51; 3, 2, 3; 199 |
| nothing, nobody collecting | 72; 37, 25, 37; 10 | 27; 6, 4, 7; 41 | 72; 16, 11, 16; 34 |
| defaults, 1 | 72; 6, 4, 7; 106 | 18; 3, 2, 3; 88 | 72; 5, 4, 5; 127 |
| defaults, 2 | 72; 4, 3, 4; 178 | 3; 2, 1, 3; 106 | 51; 3, 3, 4; 199 |
| defaults, nobody collecting | 72; 35, 25, 35; 10 | 27; 5, 3, 6; 41 | 72; 16, 12, 16; 34 |
In every line: no cover started over the members' sum; none came earlier than from the
members' sum and none was made only here; at most 2 were one part of 2^20 larger (11,300
atoms more bought), as without his actions. In one line (the allowance at nothing, one
collected an action, every third hour) the largest a member stood under T's figure and the
largest for a group are one atom more than without his actions (5 and 7 against 4 and 6):
other plays, the same bound, which the walks hold cover for cover.

**THE JUDGE** (`a_payment_back_after_covers_in_part_stands_where_the_tested_models_member_stands`,
judge/judge.rs; the world of the judge's deposit plays). T's side of a payment: its `Repay`
with the parts in a million that remove the units removed here; of a buy-back: the
purchase from his wallet, then `Repay`; a move of level only where this model filed him on
another step. In each state, for payments of 1, 100 and 1,000 atoms by a move and margin
takes that buy 1,000 and 5,000, the whole play is the same in both, step for step: the
action is accepted, he stands on the step he stood on with T's units to the unit, counted
for what T's level counts to the atom; the later cover of his group is the same cover in
both, and so is every hand-over after it.
- The three after two covers, everybody handed over for: (514; 52,232,674,083 units;
  135,952,496 counted) before. After 1 atom: 52,232,621,851 and 135,952,360 in both (T
  asked alone answers the same figures); after 100: 52,226,144,999 and 135,935,502; after
  1,000 by a move or bought: 52,167,174,310 and 135,782,011; after 5,000 bought:
  51,905,018,519 and 135,099,666. The later cover (the line to 0.15) buys 336,060, 336,047,
  335,955 or 335,958, and 335,554 for the three.
- One alone after two covers (a group of one, the last of his group at every action):
  (514; 52,205,164,529; 135,863,633); after 1 atom 52,205,112,324 and 135,863,498; after
  5,000 bought 51,877,524,917 and 135,010,953.
- The three after ONE cover, where taker took out before it all that his step did not
  count: (514; 58,543,714,863; 150,411,344); after 1 atom 58,543,656,320 and 150,411,193
  (T asked alone: the same); after 5,000 bought 58,216,045,691 and 149,569,491.
- The three after one cover as the pin's play leaves them: his row already holds what the
  next step counts (one atom put in reaches it, 08:30), and every one of these actions
  files him on step 516, as before the ruling and as his deposit does. T's `Repay` alone
  leaves its member on 514; the judge brings it to 516 by T's own move a level up, which T
  accepts in that state, and the two are the same to the atom ((516; 58,543,656,320;
  151,645,241) after 1 atom).
- Planted, the judge's own lines (the three after two covers; a payment of 100 atoms, a
  purchase of 1,000). `RpOff`: `we refuse the move: under the maintenance margin`, `we
  refuse the take: under the maintenance margin`. `RpAtomKept`: `taker's collateral counted
  on the base step 514: ours 135935503, tested 135935502`, and `ours 135782012, tested
  135782011` (b). `DpAtomGained`: `taker's quote: ours moved by 119351707, tested by
  119351706`, and `119201701` against `119201700` (b). `RpUnitsStay`: `the base debt's
  units: ours 223432620119 are 1 more than the tested model's; the steps keep 6529085 that
  no member answers for`.
- SOMEBODY BEHIND (nobody collecting): as at 08:30 the judge cannot go past finding 1 of
  05:50 (the three after two covers part at the second cover, before the action; after one
  cover at the cover after it, by the same line). Held by the model's own walks above,
  inside the bounds of that finding.

**WHERE THE MODEL AND T STILL PART AFTER SUCH AN ACTION** (neither was bent; none is new
but 3):
1. WHAT A PAYMENT FREES CANNOT LEAVE while he stands at the raised line: (d) above.
2. WHERE HIS ROW ALREADY HOLDS WHAT A HIGHER STEP COUNTS, every action of his files him
   there, as before (the three after one cover). T's member stays on its level until it
   moves itself; it may, and then the two are the same.
3. WHERE HIS ROW DOES NOT HOLD WHAT HIS GROUP WOULD COUNT FOR HIM, the ladder's answer
   stands as before (in these states `under the maintenance margin`). Two ways into it,
   neither of which T has: (i) a margin take pays from his margin row, T's purchase from
   the wallet: with nothing uncounted in his row, a take that buys less than one part in a
   million of what he owes (it pays nothing back), or one that buys dearer than his
   group's collateral a unit, would leave him counted for less; (ii) the rounding
   allowance (T has none) raised since he was filed, where a payment frees less than the
   raise: one atom paid back frees about 100 atoms, the raise from 3 to 1,000 asks 997. A
   deposit first, or a larger payment, is accepted in both.
4. A PAYMENT UNDER ONE PART IN A MILLION OF WHAT HE OWES pays nothing back yet, as before
   (T: `repay: nothing`); the atoms lie in his margin row, and he stands as he stood.
5. With somebody behind: finding 1. One atom under T's member: finding 3 (not met in
   these plays).
6. T has no margin order: the cancel, `cancelAll` and the claim are held by the model's
   own play alone.

**THE VECTORS.** One new file, `cover-payment-after-covers` (stage 2, 15 steps; rules CV2,
MG4); no other file moved, and none moved before it was added (no file paid back a little,
cancelled or claimed after covers that had carried the figure past a step). The least loan
is set to 100 atoms. Bob and carol sell 1,000,000 base borrowed on one step, each with the
least quote of his own that files him there (11,983,535 and 12,213,561); bob puts in 12,000
more and posts a margin ask of 100 base at 110 (order 1; the loan is made as it is posted);
the line is raised to 0.12 and to 0.15, a cover in part each. Then bob, in one block: moves
1 atom of base into his margin row (his hand-over first: 17,908,910 of his row to the
pool's; the atom pays back, 50,749,904,323 units left); cancels order 1 (the 100 base come
back and pay back: 50,743,357,586); moves 100 atoms in (50,736,811,693); buys 1,000 by a
margin take for 99,691 and a fee of 100 (50,671,310,470). Each is accepted; his event 10
says step 474 and the same `ratio` each time, and his margin row holds the 89,258,638 quote
it held until the take pays 99,791 of it. The line to 0.16 covers the group of two in part
again (event 13: 2 accounts). Planted, of the family `cover-payment`: `RpOff` (the move of
one atom is refused).

**WHAT RAN.** The model's suite whole: 181 green (12 more are printers, `--ignored`). The
judge whole, printers too: 57 green. `ex-vec gen`: the one new file, no other moved.
`check`: 205 vectors, none failed. `coverage`: 36 rules and 28 refusals looked for, none
not covered. `faults`: its result is in the next section.

## 22 Dec, 11:30: WHAT NO GROUP COUNTS GOES BACK TO HIS WALLET, ALSO WHILE HE STANDS AT THE RAISED LINE (the owner, 18 Dec: "margin to wallet is also allowed on same invariants"; and a finding the walks made on the way)

(What the section of 10:00 left open: its `ex-vec faults` run ended with every fault that
has a family caught, 195 of them, and none uncaught; `RpOff` by
`cover-payment-after-covers`.)

The ruling, 22 Dec, as the coordinator gave it. The proviso of 10:00 (d) was not met: in
the tested design (T) the atoms a payment frees, and the atoms of a deposit that reaches no
level, are simply his wallet's. So:
- atoms in his margin row that no group counts and that no hand-over of his is owed from
  may go back to his wallet, in any amount up to all of them, also while he stands at the
  raised line;
- a hand-over he owes is settled first, as at any act of his; what may leave is what is
  left uncounted after it;
- after the move, what is counted for him, his step and units, and everything of his group
  (figure, units, the atoms kept for roundings) are exactly as before the move; nobody
  else moves;
- one atom more than the uncounted is refused as before (`collateral in use`);
- no new row, no index, nothing linear in members.

**WHAT HE IS ANSWERED NOW.** A `toSpot` or a `withdrawMargin`, in an action that borrows
nothing and pays nothing back, by a borrower whose group stands at a figure a cover wrote:
where his margin row still holds what his position counts once the atoms are out, the move
is accepted and HE STANDS AS HE STOOD, exactly as his hand-over left him. One atom, half
or all of what is not counted; in one move or in several; to his spot row or to his own
balance; what he put in under a step, what a payment freed, what a claim brought. Also
where what his row still holds reaches a higher step of the ladder: a move out brings him
nothing, so it files him on no other step (any other action of his files him there, as
before; were a move out to file him higher, atoms he could take out in one move would be
counted for him after the first of two). ONE ATOM MORE, an atom his position counts, is
judged by the ladder as before: at the raised line `collateral in use`. A group whose
figure is the ladder's own is filed as it was: there the ladder already let what the step
does not count leave.

**AS BUILT** (`margin_move`, `margin_end`, `stands_on`, src/margin.rs). One more flag of
the action's notes (`moved_out`: a `toSpot` or `withdrawMargin`). In `margin_end` the rule
of 10:00 has one more case: a move out alone (nothing borrowed, nothing paid back), where
`margin_enter` kept the group he stood on (a figure a cover wrote) and his row holds at
least what his position counts, is left by `stands_on` as the deposit is: the group's row
as it was before he was taken off it, his own row as his hand-over wrote it. Whether the
ladder would file what his row holds on a higher figure is not asked for a move out. No
row, no index, no walk of members; a cover reads the group as before; loans, orders and
every other action file as before.

**WHAT IS HELD** (tests/cover_accounting.rs; every line has a planted fault that turns it
red, by name).
`what_no_group_counts_goes_back_to_his_wallet_at_the_raised_line`. THE STATES, in the play
of the pin: after two covers in part with everybody handed over for (`m1`'s row holds
1,420,370 atoms that his position does not count; he stands on (514; 52,197,269,231 units;
135,838,080 counted)); the same after he put in 10,000 atoms, and after he paid back 100
base; `m1` the last of his group; as the pin stood (`m1` and the others behind); with the
line back at 55,000; and the three after ONE cover, where `m1`'s row holds what the next
step counts (a deposit of one atom files him on 516). In each a move out is compared with
the same state after pokes that hand over for the same people: the whole margin book the
same, and the ledger the same but for his atoms, which are in his own row.
| held | planted | its red line |
|---|---|---|
| what no group counts goes back: 1 atom, half, all to his spot row, all to his own balance; what he put in, and with it all his row held; what a payment freed | `OutOff` (the rule before: a move out filed by the ladder whatever leaves) | `[what no group counts goes back to his wallet] everybody handed over for: m1 takes out 1: collateral in use` |
| after the move he stands as he stood, and so does everybody else: what is counted for him, his step, units and covers seen; his group's figure, units, count and the atoms it keeps for roundings; every other position, group and debt row (also as the last of his group; also with the others of his group behind) | `OutSlackDropped` (the group's kept atoms are dropped) | `[after the move he stands as he stood, and so does everybody else] as the pin stood: m1 takes out 1420370: ... the groups (step, units, count, kept for roundings, members) are ... [(514, 223287695540, 581083279, 0, 3)]; after the pokes alone, ... [(514, 223287695540, 581083279, 2, 3)]` |
| what left is in his own row, and no other row moved | `DpAtomGained` (an atom of the pool's row comes with it) | `[what left is in his own row, and no other row moved] everybody handed over for: m1 takes out 1: these rows are not the pokes' with his 1 atoms moved: [((Address { trustee: "ex", beneficiary: "ex", kind: 18, tag: 1 }, 2), 149999489842262), ((Address { trustee: "ex", beneficiary: "m1", kind: 17, tag: 1 }, 2), 137258450)]` |
| one atom more than what no group counts is refused as before (books and words as the rule before leaves them) | `OutCountedAtom` (one counted atom may leave) | `[one atom more than what no group counts is refused as before] m1 takes out 1420371 where 1420370 are not counted: accepted; by the rule before: collateral in use` |
| a hand-over he owes is settled first, and what is left uncounted after it may leave | `CaOutUnhanded` (the move does not hand over for him first) | `[a hand-over he owes is settled first, and what is left uncounted after it may leave] as the pin stood, m1 takes out the 1420370 atoms ...: his row (step, units, counted, covers seen) and what his margin row holds are Ok((Some((514, 58721017873, 150799559, 1)), 150799559)); handed over for, (Some((514, 52197269231, 135838080, 2)), 137258450)` |
| with the line back he is filed on no other step | `OutLadderFirst` (where the ladder's own step is not past the line he is filed there) | `[with the line back he is filed on no other step] m1 takes out 1420370: his row ... (Some((516, 52197269231, 135206410, 0)), [(514, 171090426309, 445245198, 0, 2), (516, 52197269231, 135206410, 0, 1)]); after the pokes alone, (Some((514, 52197269231, 135838080, 2)), [(514, 223287695540, 581083278, 0, 3)])` |
| where his row reaches a higher step he is filed on no other step either | `OutUp` (he is filed higher, as his other actions file him) | `[where his row reaches a higher step he is filed on no other step either] after one cover: m1 takes out 1: his row ... (Some((516, 58721017873, 152104832, 0)), ...); after the pokes alone, (Some((514, 58721017873, 150799559, 1)), [(514, 251194764662, 645084982, 0, 3)])` |

THE PLAYS OF 08:30 (c) AND 10:00 (d) took out one atom of what he had put in, or of what
his payment had freed, and held `collateral in use`: that atom now leaves. They take out
one atom more than his row holds uncounted instead, which is `collateral in use` as it
was; the loan and the margin ask are answered as they were. `AFTER_A_DEPOSIT` has four
answers now (the withdrawal and the loan, at the raised line and with the line back),
`AFTER_A_PAYMENT` the three it had. Two faults read differently by it: `DpAnyAction` is red
there by the loan (`m1 borrows more: accepted; by the rule before: under the opening
margin`), and `RpShortStands` is planted for actions that move nothing out.

`moves_out_mixed_into_the_hourly_plays_keep_the_bounds_of_the_findings`. The four hourly
plays, with every hour and with every third hour an action of one of the three borrowers
in turn: a deposit, the same atoms taken out again, a payment back, a little collateral
taken out (1 to 20,000 atoms), a buy-back. THEN THE END, new with these walks: each of the
three in turn takes out one atom (his hand-over first), then ALL THE REST that his row
holds uncounted (each accepted: held), then one atom more (judged as before, whatever it
is answered); ten minutes on the line is raised by a twentieth, which covers again the
groups that stand at it. After every action the reference and every invariant, as in the
walk. 30 of the 32 walks are green: no cover starts over its members' sum, and every
bound of the findings of 05:50 holds cover for cover. Planted, red by name in the walks of
one play: `OutOff` (`[what no group counts goes back to his wallet] at the end maker takes
out 1 of the 169008 atoms his row holds uncounted: collateral in use`), `OutSlackDropped`
(`[a cover never starts over the members' sum] the cover of step -134 starts from
3109638169; its 3 members count 3109638168 (any of them behind: true)`), `OutCountedAtom`
(`[invariants] margin: custody: maker in market 1 is counted 1025937097 and its own row
holds 1025937096`).
THE TABLE (`the_table_with_moves_out_mixed_into_the_hourly_plays`, `--ignored`; the four
plays together, the end's covers with them; the columns as in the table of 10:00, then the
moves out of the plays' own hours: sent, refused, refused by the rule before; then the end:
atoms that left, covers in part, of them with one of the group behind):
| the allowance, collected an action | an action every hour | every third hour |
|---|---|---|
| nothing, 1 | 83 covers, 21 before all; 3, 2, 3; 159; out 40, 0, 31; end 1,943,621,151, 21, 6 | 120, 72; 5, 4, 6; 171; out 12, 0, 10; end 1,929,800,942, 20, 6 |
| nothing, 2 | 83, 4; 2, 1, 1; 180; out 40, 0, 31; end 1,943,621,135, 21, 4 | 120, 52; 3, 2, 3; 243; out 12, 0, 10; end 1,929,800,943, 20, 4 |
| nothing, nobody collecting | 83, 47; 7, 3, 8; 68; out 40, 0, 31; end 1,943,621,157, 21, 13 | three plays (the fourth is pinned, below): 90, 58; 13, 5, 14; 35; out 9, 0, 10; end 1,929,521,583, 15, 10 |
| defaults, 1 | 83, 21; 3, 2, 3; 159; out 40, 0, 31; end 1,943,621,110, 21, 6 | 120, 72; 5, 4, 6; 171; out 12, 0, 10; end 1,929,800,902, 20, 6 |
| defaults, 2 | 83, 4; 2, 1, 2; 180; out 40, 0, 31; end 1,943,621,096, 21, 4 | 120, 52; 3, 2, 3; 243; out 12, 0, 10; end 1,929,800,903, 20, 4 |
| defaults, nobody collecting | 83, 47; 7, 4, 8; 68; out 40, 0, 31; end 1,943,621,117, 21, 13 | three plays: 90, 58; 14, 6, 15; 35; out 9, 0, 10; end 1,929,521,551, 15, 10 |
In every line: no cover started over the members' sum; none came earlier than from the
members' sum and none was made only here; at most one was one part of 2^20 larger (at
most 11,300 atoms more bought), as without the moves. No move out of the plays' own hours is refused;
by the rule before 31 of the 40 (10 of the 12) were.

**A FINDING THE END OF THESE WALKS MADE: AFTER A MEMBER HAS LEFT A GROUP WHOSE OTHERS ARE
BEHIND, ITS NEXT COVER CAN START ONE ATOM FURTHER UNDER THE MEMBERS' SUM THAN THE BOUND OF
05:50. KNOWN, NOT MENDED, PINNED AS IT IS; NOT OF THE MOVES OUT.** Told to the coordinator
at once; by his word no bound is widened and nothing of the model is changed for it, and it
goes to the owner with his open question on roundings.
- THE PLAY: the hourly play of the 1.5% sale, an action every third hour, nobody
  collecting (the figures here with the allowance at nothing; at its defaults the two
  members count 828,307,373, the bound is 8 and it is 9). The
  three borrowers stand on one group (step -138), all three behind after the hourly covers
  in part, and the group keeps 2 atoms for their roundings (one a member but one). At the
  play's last hour lender pays back 5,000,000 atoms of what he owes: his hand-over is made
  first, the payment reaches a higher step (-126) and he is filed there. The group: 2
  members, both behind, 2 atoms kept still (count 828,307,366; before he left 3 members, 2
  kept, 846,205,058). Ten minutes on the line is raised by a twentieth (57,750; here with
  no move out at the end: with the end's moves out the two members count 828,307,372, the
  bound is 7 and it is 8): the cover
  of the group starts from 828,307,364, the count less the 2 kept. By T's figures the two
  members count 828,307,374, and they stand 8 under already: the bound is one atom a
  member but one and what the members behind stand under already, 1 + 8 = 9. It is 10.
  The reference: `[a cover starts from the members' sum, or under it by the atoms kept for
  roundings] the cover of step -138 starts from 828307364; its 2 members count 828307374
  (under it by at most 9; any of them behind: true)`.
- NOT OF THE MOVES OUT, AND NOT OF THIS DAY'S RULES
  (`the_ends_of_the_walks_with_moves_out_apart`,
  `how_the_group_of_the_red_walks_came_to_two_members`, `--ignored`): red the same way
  with the raises alone at the end and no move out; red the same way with the rule before
  11:30 planted (`count 828307375 (under it by at most 10`); and with the rules before
  10:00 and before 08:30 planted the group goes from (3 members, 2 kept, 3 behind) to (2
  members, 2 kept, 2 behind) at the same payment. A payment that reaches a higher step was
  always accepted, and always filed him there. No walk before these had a cover of a group
  right after a member left it with the others behind.
- WHY, as measured and not ruled: the atoms kept for roundings are as many as the last
  cover's members but one. When one leaves, the two left may still need both (the gap
  between the group's count and the members' own counts was made by three), so the group
  keeping 2 looks right; the bound's sentence counts the members as they are now. THE
  SENTENCE THAT WOULD HOLD HERE, a proposal only: "one atom a member the cover before left
  in the group but one, and what the members behind stand under already". After several
  have left between two covers that is one atom more for each of them (not measured beyond
  one of three). The direction: the cover starts from less than the members hold, never
  from more.
- PINNED (`A_MEMBER_GONE`, in the walks' test): those two walks are red by exactly that
  line; red by the same line with the rule before planted and no move out at the end; and
  green without the end. The 30 others are held green. Mended, the pin fails and says to
  take it out.

**THE JUDGE** (`what_he_put_in_under_a_step_and_took_out_again_never_left_his_wallet`,
judge/judge.rs; the world of the judge's deposit plays). T's side of both moves is no
action: there the atoms never left his wallet (the judge counts his spot row and his
margin row together against it). THE PLAY: the pin's play with everybody handed over for;
taker puts X atoms of quote into his margin row; (in half the plays) the line is raised
once more and everybody is handed over for, a cover of his group between the two moves;
he takes the X atoms out; the line is raised once more and everybody is handed over for.
For the three after two covers and for one alone after two; X of 1, 10,000 and one atom
less than reaches the next step (665,674; alone 681,847). In all twelve the two are the
same step for step, and THE PLAY ENDS IN THE STATE OF THE PLAY IN WHICH THE ATOMS NEVER
LEFT HIS WALLET, TO THE ATOM (a poke of his in the place of each move): this model's
whole margin book and ledger, and T's whole state. Taker ends on (514; 47,084,205,816;
124,155,873), with a cover between on (514; 42,838,268,151; 114,426,336); alone on (514;
47,001,953,942; 123,933,127) and (514; 42,736,762,937; 114,153,201).
Planted, the judge's own lines (the three after two covers). `OutOff`, the 10,000 taken
out at once: `the play: step 1 (Out(2, 1, 10000)): we refuse the move: collateral in use`.
`DpAtomGained`, one atom taken out: `the play: step 1 (Out(2, 1, 1)): taker's quote: ours
moved by 119351707, tested by 119351706`. And the play's end: with `OutOff` planted and a
cover between, the ladder's own step for what his row holds is not past the line after
the third cover, the rule before files him there as he takes the atoms out (518;
42,838,223,248; 114,683,687), the two agree step for step (T is moved to the level this
model filed him on), and the play does NOT end where the atoms never left his wallet:
that is what the comparison of the ends is red by.

**WHERE THE MODEL AND T STILL PART AFTER SUCH A MOVE** (neither was bent).
1. Point 1 of 10:00 is closed: what a payment frees, and what he put in under a step,
   leaves again.
2. WHERE HIS ROW HOLDS WHAT A HIGHER STEP COUNTS, any other action of his files him there
   (10:00, point 2); a move out does not. T's member stays on its level until it moves
   itself, so here the two are the same.
3. ONE ATOM MORE THAN THE UNCOUNTED is this model's own refusal at the raised line
   (`collateral in use`); T's level down is refused there too (`withdraw: below the
   creation bound`).
4. The points 3 to 6 of 10:00 stand as they were.
5. THE FINDING ABOVE (a member gone from a group whose others are behind) is with somebody
   behind, where T has nobody: the judge cannot reach it; the model's walks pin it.

**THE VECTORS.** One new file, `cover-withdrawal-after-covers` (stage 2, 13 steps; rules
CV2, MG4); no other file moved. Bob and carol sell 1,000,000 base borrowed on one step,
each with the least quote of his own that files him there (11,983,535 and 12,213,561);
the line is raised to 0.12 and to 0.15, a cover in part each. Then bob, in one block: puts
10,000 atoms of quote into his margin row (his hand-over first: 17,905,520 of his row to
the pool's; his row holds 89,258,618); moves 4,000 back to his spot row (the action hands
over for carol, the collection); moves the other 6,000, all that his row holds uncounted
(89,248,618 left, all of it counted). Each is accepted; his event 10 says step 474,
50,744,704,122 units and the same `ratio` each time. One atom more: `collateral in use`.
The line to 0.16 covers the group of two in part again. Planted, of the family
`cover-withdrawal`: `OutOff` (the move of 4,000 is refused), `OutCountedAtom` (the one
atom more is accepted).

**WHAT RAN.** The model's suite whole: 183 green (16 more are printers, `--ignored`). The
judge whole, printers too: 59 green. `ex-vec gen`: the one new file, no other moved.
`check`: 206 vectors, none failed. `coverage`: 36 rules and 28 refusals looked for, none
not covered. `faults`: 197 caught, none uncaught; `OutOff` and `OutCountedAtom` each by
`cover-withdrawal-after-covers` alone; `DpOff` now fails three vectors (the three of this
day), one of its family.

## 22 Dec, 17:12: THE MARKET'S FEE IS THE LEAST A POOL LEG PAYS (the owner: "a trade never pays less than the market's fee. Wherever the fee is under the cap this is the same as tested.")

**THE QUESTION AND THE ANSWER.** Asked on 20 Dec (17:14 above, "a consequence of the tested
arithmetic, not a ruling"; pinned departure 5 of 17:42): a market's fee may be up to 100,000
ppm and `surchargeCapPpm` is 30,000 by default, and the tested arithmetic, `min(fee +
surcharge, cap, 500,000)`, makes a pool leg AWAY from the average pay the cap where the fee
is over it: less than the market's fee, which a leg TOWARD the average pays. The owner's
answer of 22 Dec, 17:12 is the first option, word for word: "Yes: a trade never pays less
than the market's fee. Wherever the fee is under the cap this is the same as tested."

**THE RULE AS IT IS NOW.** What a band charges is THE LARGER OF THE MARKET'S FEE AND (fee plus
surcharge, held to the cap):

    rate = max(fee, min(fee + surcharge, cap, 500,000))

- Fee at or under the cap: `fee + surcharge` is never under the fee and the cap is not
  either, so the larger of the two is the tested figure. No figure moves.
- Fee over the cap (a market made with a fee over 30,000 ppm): every band pays the fee, at
  any distance from the average. No part of it is surcharge: all of it is the market's and
  goes to the fee pot.
- A cap SET under a market's fee by `setParams`, 0 included (rule 21 has no least for the
  cap): the same. As tested a cap of 0 made a leg away from the average pay NOTHING on top.

NO SECOND READING GIVES OTHER FIGURES. "Each band is held to the fee" and "the cap is lifted
to the fee where the fee is over it" are the same number in every band: over the cap both
are the fee; at or under it both are the tested figure. The ceiling of 500,000 cannot meet
the least: `bad fee` holds a market's fee to 100,000.

**WHERE IT IS.** One function, `clock::rate`, which `clock::schedule` lays the bands out
with. Every pool leg goes through it: a take's, a limit order's, the conversion of a
one-sided entry, a forced cover's, and the read `Model::bands`. Outside the model the
service's action and the query service's quote (on the margin service's line; not in this
tree, whose service is stage 1's) lay their bands out with the same `clock::schedule`,
compiled in from this crate: they have no arithmetic of their own for the rate, so the
figure quoted and the figure charged change together when that line takes this commit.
`rate_over` and `schedule_over` (crate-only) are the same two with the least stated, for
the planted faults; `rate` and `schedule` call them with the market's fee.

NOT CHANGED, and why: `surcharge` (the tested function); the no chase bands (`fee + what
brings the price back`, at most 900,000: never under the fee); an order's fill (the
market's fee alone, as ever); the split of what a leg pays between the fee pot and the
surcharge pot (`floor(fee * feePpm / rate)` is the market's where the rate is over the
fee, all of it where it is not: with the least the rate is never under the fee).

**THIS IS A DEPARTURE FROM THE TESTED ARITHMETIC, AND THE OWNER'S.** The tested `DirFee::rate`
has no least. The two differ only where the fee is over the cap, a case the tested model
never runs (its `cap_ppm` is 30,000 and its streams trade at a fee of 1,000 ppm): the
judge's `the_bands_are_the_tested_models_on_its_own_pool_average_and_deviation` holds
`schedule` to the tested schedule band for band as before.

**THE PLAYS.**
- `surcharge-fee-over-cap` MOVED (fee 50,000 ppm, cap 30,000; the usual pool, 1,000,000,000
  base and 100,000,000,000 quote). (1) Bob buys 1,000,000 base from the average, away from
  it: the pool gets 100,100,101 quote and he pays 5,268,427 on top, ceil(100,100,101 *
  50,000 / 950,000): 5% of the 105,368,528 he hands over. It was 3,095,880, the cap: 3% of
  103,195,981. (2) His sell of 500,000 back toward the average pays 26,316 base on top, as
  it did (5% of 526,316). (3) NEW STEP: 10,000,000 base more, far out (the quote reserve
  to 101,061,141,991, 1.06% over the average, where a market at the usual fee has been at
  its cap since 0.72%): the fee still, 53,216,684 on top of 1,011,116,978. The fee pots
  hold 26,316 base and 58,485,111 quote; the surcharge pots nothing.
- `surcharge-cap-under-fee` NEW (5 steps; rules 9b, 21, P): the usual market, fee 1,000
  ppm; `ex` sets its `surchargeCapPpm` to 0. The same first buy pays 100,201 on top of
  100,100,101 (ceil(100,100,101 * 1,000 / 999,000)), where the tested figure alone charged
  0; 10,000,000 base more, far out, pay 1,013,148 on top of 1,012,134,480, no surcharge;
  the sell of 500,000 back pays 501 base.
- No other file moved.

**THE CHECKS, each with what turns it red.**
- `tests/clock.rs`, `no_band_pays_less_than_the_markets_fee`: the rate of a fee of 50,000
  under a cap of 30,000 at the first band, the fourth, the fifth, the eighth, the 24th and
  the 200th is 50,000; a fee of 1,000 under a cap of 0 and of 400 is 1,000; a fee at the
  cap is the cap; a fee one under the cap, 29,999, is 29,999 through the fourth band and
  30,000 after; the bands of such a market are one, `(0, fee)`, on both sides.
- `tests/clock.rs`, `the_surcharge_grows_by_bands_to_its_cap`: ONE FIGURE OF IT PINNED THE
  RULE BEFORE and is changed: a fee of 3,000 under a cap of 2,000 was 2,000 and is 3,000.
- `tests/hand2.rs`, `a_pool_leg_never_pays_less_than_the_markets_fee`: the figures of the
  two plays by hand, and `surcharge-buy`'s first buy as it was.
- Planted in the model (`Fault`, family `surcharge`): `FeeFloorOff` (the tested figure
  alone: the rule before) makes the first play's buys pay 3,095,880 and 31,271,660 and the
  second's nothing, and leaves `surcharge-buy` as it is; `FeeFloorAtCap` (the least is the
  cap: a fee under the cap is raised to it) makes `surcharge-buy`'s first buy pay
  12,420,818 with 12,006,791 of surcharge where it pays 841,448 with 439,002.
- Planted in the source of `rate_over` itself, the file put back by copy and compared
  after each. (1) THE LEAST TAKEN OUT: red are the two tests of `tests/clock.rs` ("left:
  [30000, 30000, 30000, 30000, 30000, 30000] right: [50000, ...]"; "left: [1000, 2000,
  30000, 2000, 500000] right: [1000, 2000, 30000, 3000, 500000]"), the test of
  `tests/hand2.rs` ("left: [100100101, 3095880, 0] right: [100100101, 5268427, 0]") and
  the vectors ("surcharge-cap-under-fee: differs at .steps[2].expect.result.fee: expected
  "100201", the model has "0""; "surcharge-fee-over-cap: the file differs from what the
  model writes"). (2) THE LEAST WHERE IT MUST NOT ACT (the larger of the fee and the cap, so
  that a fee under the cap is raised to it): the tests that were there before turn red, in
  ten of the suite's files, among them `a_pool_leg_pays_the_rate_of_each_band_it_crosses`
  ("left: (12420818, 12006791) right: (841448, 439002)"),
  `the_pool_is_left_for_an_order_where_its_band_charges_more`, the forced cover's
  `the_price_of_play_a_long_and_short` and the vectors ("band-beyond-toward: differs at
  .steps[1].expect.result.fee: expected "61303008", the model has "78289991""); and the
  judge, against the tested model's own schedule
  (`the_bands_are_the_tested_models_on_its_own_pool_average_and_deviation`:
  "tested-surcharge-buy, step 0 (Buy(2, 4000000)), token 0 handed in: band 1 here
  Some((999999999, 30000)) of 2, tested Some((1001250715, 1189)) of 21").

**NOT SHOWN HERE.**
- THE SERVICE. This tree's service is stage 1's and has no bands. That the figure the query
  service QUOTES for the 5% market's buy is the figure the trade is then CHARGED (5,268,427
  on 100,100,101, no surcharge) is owed where the margin service's line meets this one;
  both lay their bands out with `clock::schedule` and neither has arithmetic of its own for
  the rate.
- The two plays are spot takes. A limit order's pool leg, an entry's conversion and a
  forced cover's pool leg in a market whose fee is over its cap go through the same
  `schedule` and are played by no vector and by no random stream: the streams that run
  with the bands open trade at fees of 0, 1,000 and 3,000 ppm and none of them sets the
  cap.

**WHAT RAN.** The model's suite whole: 185 green (16 more are printers, `--ignored`). The
judge whole, printers too: 59 green, the bands held to the tested schedule as before.
`ex-vec gen`: one file moved, one new, no other. `check`: 207 vectors, none failed.
`coverage`: 36 rules and 28 refusals looked for, none not covered. `faults`: 199 caught,
none uncaught; `FeeFloorOff` fails the two plays of this hour and no other file;
`FeeFloorAtCap` fails 68, the 11 of its family among them (the nine that were there before
and the two).

## 23 Dec: THE RATE AND ITS BOUNDS ARE HELD AS WHAT AN ACTION MAY DO, NOT AS WHAT A STATE MUST SHOW (a check that was stricter than the rule)

No rule changes. "Interest and the rate, at the market's clock step" says what a rate does when
`setParams` has moved a bound past it: at the debt limit it is held to [floor, max(ceiling,
rate)], else to [floor, max(ceiling, min(rate, next))]. So a rate over a lowered ceiling comes
down one step a period where little is borrowed, stands where it is at the debt limit, and never
climbs; and a rate under a raised floor is lifted to the floor by the first period that passes.
`rate_step` and `catch_up` do exactly that, and the service's rate is `catch_up` itself (it
calls this crate's function), so it agrees to the atom (a replay of a node's markets with a
lowered ceiling, 23 Dec).

WHAT WAS WRONG was this model's own state check. `margin::check_state` called a rate over
`max(ceiling, initial)` or under the floor "out of its bounds", in any state. That is stricter
than the rule: the writer refused every play in which `setParams` lowers the ceiling under a
standing rate, and it would refuse a rate under a just-raised floor until the next period.

THE MEND, on the checking side only: what `rate_step`, `catch_up` and `set_params` do, and the
service, are as they were. The two bounds are out of `check_state`. What an action may do to a
rate is held where the action is known, in `check2::check_step`, on every debt row before and
after, by the settings in force BEFORE the action:
- the rate moves only in a clock step of its market (the first action of a later second that
  names it) in which a whole period of it is counted (the row's `rate_time` moves on); no
  other action moves it, `setParams` neither;
- a rate inside [floor, ceiling] stays inside;
- a rate over the ceiling does not rise;
- a rate under the floor does not fall.
No field was added: the lines read the debt rows' `rate` and `rate_time`, the market's `time`
and its settings.

WHY THE SETTINGS BEFORE AND NOT AFTER (do not "mend" this to AFTER). A rate moves in an
action's clock step alone, and the action `setParams` makes the market's clock step FIRST, with
the old values (C1). So where
`setParams` is the first action after a period's end, the step of that period is taken by the
bounds the action found, and the new bounds hold from the next step on. Held to the settings
after the action, the lines would call that step wrong (a rate at the debt limit stepping up,
by the old ceiling, in the very action that lowers the ceiling under it): the play
`rate-step-in-the-action-that-moves-the-bound`, which the lines refused when they were first
written with the settings after. For every other action the settings before and after are the
same.

NOT SAID BY THESE LINES, and held by the plays' figures instead: how fast a rate over the ceiling
comes down (one step a period) inside a clock step that counts a period; and that the step of
the action `setParams` is taken by the old values (a rate over its ceiling that stands still
breaks no line). The second has a planted fault of its own, `MgRateParamsFirst`: WHERE THE
MARGIN PART IS OPEN, as in every play of this family, the clock step of an action that names a
market is made before the action's own effect (`Run::act`), `setParams` like every other, and
with the fault on the new values are written before that step. The play
`rate-step-in-the-action-that-moves-the-bound` then differs in the events of its `setParams`:
the file says the rate goes up a step (25013060879), with the new ceiling in force it stands
still (23821962742).

DO NOT RELY ON `ParamsBeforeClock` WHERE THE MARGIN PART IS OPEN: it reaches nothing there,
because its early write comes inside `set_params`, after `Run::act` has already made the
action's clock step with the old values (none of the four plays fails under it; seen 23 Dec).
It turns the order round only where the margin part is not open (the family `params`).

THE PLAYS: the family `rate` (`src/scenarios2.rs`, `rates`; the files `vectors/stage2/rate-*`,
which the service replays). Each begins with the steps of `margin-rate` as far as its poke at
15401: bob owes a little of the base and its rate stands at about 4.07% a year.
- `rate-over-a-lowered-ceiling`: little is borrowed; `setParams` (not the first action of its
  second) lowers the ceiling and the start under the standing rate. The rate stays as it is in
  that action, comes down one step each period until it is inside, three steps at once after
  three quiet periods, and then behaves as ever: `ex` sets the part lent at which the rate
  stands still under what is lent, and the rate climbs a step a period to the ceiling and
  stays there.
- `rate-at-the-debt-limit-over-the-ceiling`: the same lowering with the debt at its limit: the
  rate stays where it stands, period after period, and does not climb; with the limit lifted
  it comes down a step a period.
- `rate-under-a-raised-floor`: `setParams` raises the floor (and the start) over the standing
  rate: nothing moves in that action nor in an action of the same period; the first later
  period lifts the rate to the floor at once, and it stays there.
- `rate-step-in-the-action-that-moves-the-bound`: the debt at its limit; `setParams`, the
  first action after a period's end, lowers the ceiling under the rate: its own clock step
  takes the rate one largest step UP, by the settings as they were, and from then on the rate
  stays where it stands.

THE PLANTED FAULTS, each caught by a play of the family
(`every_planted_fault_fails_its_family`, and `ex-vec faults`): four, one for each line, each BY
THE LINE IT BREAKS, and a fifth that no line can see, by the play's figures
(`tests/vectors.rs`, `a_rate_fault_breaks_its_own_line_of_the_step_check`):
- `MgRateParamsPull` (`setParams` brings a rate over the new ceiling down to it at once): "the
  action made no clock step of the market" in `rate-over-a-lowered-ceiling`, "no period of it
  passed in the action" in `rate-at-the-debt-limit-over-the-ceiling`. Where the `setParams`
  itself counts a period (`rate-step-in-the-action-that-moves-the-bound`) no line of the step
  check can see it, since a rate over a ceiling may come down in a step: there the play's
  figures catch it (the rate after that action).
- `MgRateStepPastCeiling` (a step up is not held to the ceiling): "it was inside its bounds and
  left them", in `rate-over-a-lowered-ceiling` where the rate climbs to the ceiling.
- `MgRateLimitNotHeld` (at the debt limit the step up is held to nothing): "it rose while over
  its ceiling", in `rate-at-the-debt-limit-over-the-ceiling`.
- `MgRateStepPastFloor` (a step down is not held to the floor): "it fell while under its
  floor", in `rate-under-a-raised-floor`.
- `MgRateParamsFirst` (where the margin part is open, the new settings of `setParams` are in
  force in the action's own clock step; an inert hook in `Run::act`): no line of the step check,
  the events of step 7 of `rate-step-in-the-action-that-moves-the-bound` differ.

## 25 Dec: MARGIN TO THE WALLET IS TWO STEPS: THE SINGLE ACTION `withdrawMargin` IS GONE

SETTLED on 25 Dec. `ex` has two moves, `toMargin` and `toSpot`. From a margin row to the
person's own balance there is no action: the way is `toSpot` and then the person's own
transfer out of the spot row (a `tokens.transfer` step in a vector; the page and the client
plugin send exactly these two in one transaction, and no longer sent the single action).
WHY: what `ex` itself paid into a person's own balance waited in
the wallet until they accepted it; the person's own transfer does not.

WHAT LEFT: `Action::WithdrawMargin` and its name in a vector (`vector::action` answers
`unknown action` for it: `tests/vectors.rs`, `margin_to_the_wallet_is_no_single_action`),
`Move::Withdraw`, and the planted fault `CaWithdrawUnhanded` with its line of
`every_action_that_reads_or_changes_a_position_hands_over_first` (the hand-over before a
move out is `toSpot`'s, `CaOutUnhanded`).

WHAT IS HELD AS BEFORE, BY THE TWO STEPS: what no group counts goes back to his wallet (the
section of 22 Dec, 11:30): `what_no_group_counts_goes_back_to_his_wallet_at_the_raised_line`
takes all of it to his spot row and on to his own balance by his own transfer, and holds the
margin book and every row of the ledger as before (`tests/cover_accounting.rs`,
`out_stays`).

THE FILES THAT MOVED: `place-margin-not-open` and `stage2/open-bits-closed-texts` (the step
of the action is gone: `toMargin` and `toSpot` answer `margin not open`), and
`stage2/margin-sell-borrows` (the step is `toSpot` and bob's own transfer; every later step
is one second later).

EARLIER SECTIONS of these notes name `withdrawMargin` beside `toSpot` (the refusals of a
move out, the hand-over first, the read `coverLineAfter`, what no group counts): each holds
of `toSpot`, and none of them is changed.

A removed action is a changed shape: a chain that ran an `ex` that had it is made anew.

## 25 Dec: AT THE MOST AN ACTION IS A COLLECTION ONLY: COLLECTED, NOT DONE (the rule of 22 Dec, 07:40, turned round)

SETTLED on 25 Dec. The rule of 22 Dec refused an action whole at the most it may collect
(`collectMost`) and left nothing: sent again it found the state it had found, and nobody got
past more covered borrowers than `collectMost` by sending again. NOW an action that is not a
claim nor a move (a cancel and a pool exit among them), at the most and its payment still short, is
ACCEPTED AS A COLLECTION ONLY (`Run::at_the_limit`, the one place):

- KEPT: its market's clock step, and the collection's hand-overs in its own order as far as
  `collectMost`.
- NOT KEPT: anything of what was asked, nor a cover that only the asked effect would have
  made due.
- ITS ANSWER says so in a shape of its own, `Answer::Collected(n)`, n the hand-overs it
  kept (a vector's `"result": { "collected": n }`): nobody can take it for the answer of an
  action that was done.
- THE CORNER: nobody to hand over for as the books stood, or a market that collects nothing
  (`sweep` 0 and `collectMost` 0). There is nothing to keep, and the action is refused
  whole with the text it had. So "collected" always means at least one hand-over.
- A CLAIM is as before: paid as far as its row reaches, never a collection only.
- A MOVE into or out of a margin account (`toMargin`, `toSpot`) IS NEVER A COLLECTION ONLY
  EITHER, BY CONSTRUCTION (settled 25 Dec): `Run::act` does not ask `at_the_limit` for it,
  as it does not for a claim, and its refusal stays a refusal. A move pays between its
  sender's own rows and never from the pool's, so nothing of it comes to the most; and a
  client may put it in one transaction beside the sender's own transfer (a deposit moved on,
  a withdrawal from margin), which must not go alone: that transaction is all or nothing. NO
  TEST HOLDS this arm: no play brings a move to the most, so a test of it would have no
  fault to catch.
- `pool is lent out` is as before: what all the hand-overs together would not bring is
  refused at once, and nothing is collected for it.

SENT AGAIN, the same action finds fewer behind, and after enough sendings it is done: in
the play a sale that needs fifteen hand-overs collects twelve at `collectMost` 12 and, sent
again, is done.

THE READ `cover_line_after` has a third answer beside the line and the refusal,
`cover::LineAfter::Collects(n)`: the action would collect only, for n, and NO LINE (none is
the line after what was asked).

HELD BY `tests/cover_accounting.rs`
(`an_action_collects_for_its_own_payment_and_at_the_most_is_a_collection_only`,
`the_step_check_holds_a_collection_only_to_its_word`) and by the vector
`stage2/cover-collect-for-payment`, written again (no other file of the 211 moved).
PLANTED (`fault.rs`): `CaRefusedAtMost` (the rule before: refused whole, nothing kept),
`CaCollectedNone` (a collection of nothing is accepted), `CaCollectedNotKept` (it says how
many and keeps none), `CaCollectedNoClock` (the hand-overs without the clock step),
`CaReadCollected` (the read answers the line the collection leaves), and `CaOldRefusal`
(the corner's text).

A changed answer is a changed shape: every action of `ex` that names a market, but
`claim` and the two moves, now answers "done, with its answer" or "collected, for n". A chain that ran an
`ex` before this is made anew.

## 25 Dec: A FORCED COVER AND THE LEVEL LIMIT: A PURCHASE BUYS FROM AS MANY LEVELS AS A TAKE MAY, THE REST FROM THE POOL (a finding of the judge: the tested design has no limit)

SETTLED on 25 Dec. Until now a cover's purchase (`Run::buy_exact`, the tested `buy_exact`)
bought from every resting order on its way, however many there were: the one loop of an
action whose length the book set, and anybody can fill a book with small orders.

THE RULE.

- ONE PURCHASE BUYS FROM AT MOST `max_levels` LEVELS OF RESTING ORDERS: the configuration's
  figure (32 as a chain begins, `setMaxLevels`), the most an ordinary order's take may fill.
  Counted as a take counts them: one for each level's open generation it buys from; a leg
  from the pool is none.
- WHAT IS THEN STILL TO BUY COMES FROM THE POOL ALONE, AT THE POOL'S PRICE, as far as the
  pool goes (all but its last atom, as before). The orders that rest further on are passed
  as if they were not there.
- A PURCHASE is one call of `buy_exact`: a cover in part makes one for all its steps of a
  token, a whole cover one for each token. An action that covers in several rounds makes
  several, and the limit is each purchase's own.

WHAT FOLLOWS FROM IT (said here, nothing is built around it):

- THE COVERED PAY THE POOL'S PRICE WHERE A DEEPER BOOK WOULD HAVE BEEN CHEAPER, and never
  more than the pool alone would have cost them (an order is bought from only where its
  price is the better; rounding of a fill aside). A loan is tested against the pool alone
  when it opens, whatever the orders hold: no cover was ever promised the orders. No loss is
  booked by it.
- THE ORDERS PASSED STAY RESTING, now on the near side of the pool's price: asks under it
  after a cover that bought base, bids over it after one that bought quote. No invariant
  forbids that (the book's own is bid under ask). The next taker of that side meets them
  first, at their own prices, as he meets any better order; a trade back into the pool pays
  the no chase bands while the cover's row stands.
- WHERE THE POOL ALONE CANNOT SUPPLY THE REST the purchase is short, as it is where no order
  rests at all: a cover in part is then made whole instead, and a whole cover that is short
  is the alarm `fault: cover unsupplied`, both as before.

THE TESTED DESIGN HAS NO LIMIT: a finding of the judge, as the level limit of a take is
(`a_covers_level_limit_is_this_models_alone`). The stream made for it
(`scenarios2::cover_limit_stream`) has one whole cover of 1,001,036 base whose purchase
passes two asks. At 32 levels the two models agree at every step: 80,732 and 50,000 from the
asks, 870,304 from the pool, for 152,438,254 quote. At ONE level this model buys the 80,732
and 920,304 from the pool, for 152,439,474: 1,220 atoms more (2 of them fee) and 1 more of
charge, and the second ask rests whole. With the limit planted away the two agree again. No
other stream or play of the judge moved, and `ex-vec gen` wrote no other file again: none
had a cover past its limit.

COST: at most `max_levels` fills a purchase, whatever the book holds.

HELD BY `tests/cover_accounting.rs`
(`a_forced_cover_buys_from_as_many_orders_as_a_take_and_the_rest_from_the_pool`: four small
asks on the cover's way; at 32 levels it buys from all four; at two levels from the first two
and no more; and every figure of that cover, and the pool after it, are those of the same
cover with only the first two asks in the book) and by the vector
`stage2/cover-limit-rest-from-pool`, NEW (the stream, with the configuration at one level).
PLANTED (`fault.rs`, the family `cover-limit`): `CvNoLevelLimit` (a purchase buys from every
order on its way, as before) and `CvLimitStopsShort` (at the limit the purchase ends, and
the cover is not supplied).

## 25 Dec: THE DUST FRONT: SMALL ORDERS STOOD ON PURPOSE BEFORE A COVER'S LEVEL LIMIT (a reading; nothing is built)

THE QUESTION. A purchase of a forced cover buys from at most `max_levels` (32) levels and
takes the rest from the pool alone (the section above). Somebody can stand 32 very small
orders at the best prices on purpose, so that a cover spends its limit on them and buys the
rest from the pool, past deeper orders that rest behind. What it costs him, what it brings
him and what it can cost the covered, from the rules as they are. Reading and arithmetic:
no rule, no test and no file of vectors moves with this section.

(a) THE LEAST A RESTING ORDER MAY BE, AND WHAT 32 OF THEM ARE.

- There is a least size, and it is NOT the least take's figure. A resting order is held by
  N5 (`math::minb`, `too_small`; `placeLimit` asks it of the whole amount, and of a
  remainder before it rests): at least `max(1, ceil(10^basePrecision / m))` base atoms, `m`
  the price's ten-bit mantissa (512 to 1023), and worth at least one quote atom. That is
  between 1/1023 and 1/512 of ONE WHOLE BASE TOKEN, whatever the token; its worth is a
  whole base token's price divided by `m`.
- The least take (`math::least_take`: the configuration's `min_take`, 10,000 atoms as a
  chain begins, held to one whole token of the token the take pays with) is asked of `take`
  alone. A cover's purchase is held by neither figure.
- In figures. The cover streams' market (4 decimals, a price of 152): 17 atoms an order,
  2,584 quote atoms; 32 of them 544 base atoms, about 82,700 quote atoms, before a cover of
  1,001,036 base. The plays' market (8 decimals, 54,000 a token, mantissa 691): 144,718
  atoms an order, about 78 of the quote token; 32 of them about 0.0463 of a token, about
  2,500.
- To stand them costs the placing and nothing else: what an order offers stays its maker's
  until it is bought, and a maker pays no fee (N4: the taker's fee is on top of what
  reaches him). Filled, each pays him its own asking price: neither gain nor loss on the
  small orders themselves. Any taker fills them first as well, so in a busy market he
  stands them again all day.

WHAT THE FRONT NEEDS: 32 DIFFERENT PRICES. The limit counts levels, and a level is a price:
a small order at a price where another order rests joins that level and uses no count. So
the 32 best prices must each be held, and every order that rests at one of them is still
bought from. Only orders FURTHER than the 32nd price are passed, and only by a purchase
that moves the pool's price that far. THE GRID (part 1 (d); margin is open only where the
band is, so it is asked wherever a cover can be) sets how near 32 prices can lie: ten bits
within 1% of the slow average (a step of 1/m, 0.1% to 0.2% of the price), one bit fewer
for each doubling of the distance, never under four; asked when an order is PLACED, and an
order stays where it rests when the average moves away.

- Laid over time, as the average passed each price: 32 prices can lie within 3.1% of price
  (mantissas near 1023) to 6.2% (near 512). No front is nearer than that.
- Laid at once: within about 4.9% at the densest (the pool 2% on the near side of its
  average, so that the purchase walks through the average; mantissas near 1000), and about
  22% at the coarsest (mantissas near 600).
- Laid at once with the pool AT its average: 23 to 31 grid prices lie within 64% on one
  side, and the 32nd between 67% and 250% away. (These counts and the two of the line
  above are made by hand, at eleven mantissas from 512 to 1000; no test holds them.)
- A purchase moves the pool's price by the ratio `r` when it has bought `1 - 1/sqrt(r)` of
  the pool's reserve from the pool: 1.5% of the reserve for 3.1% of price, 2.4% for 4.9%,
  3.0% for 6.2%, 22.6% for 67%. SO A PURCHASE OF LESS THAN ABOUT 1.5% OF THE POOL'S RESERVE
  OF THE TOKEN IT BUYS NEVER REACHES ITS LIMIT BY SMALL ORDERS, however they are laid.
- The limit is each purchase's own: an action that covers in several rounds meets a front
  of 32 once, in its first purchase, which buys it whole.

(b) WHAT MAKES HIM STAND THEM AGAIN, AND WHAT HE GETS.

- Nothing stands them again. A purchase that reaches its limit has bought each of the 32
  levels whole (that is what used the count), so after every such cover he places up to 32
  orders anew. For the 32 fills he gets his 32 asking prices and nothing else: no part of
  a cover's fee or charge is a maker's.
- WHAT THE FRONT MOVES is where the payment of the covered goes. What they pay more goes
  INTO THE POOL, to those who provide it, by their shares. The makers behind the front are
  not bought from, and rest on the near side of the pool's price, first in line for the
  next taker of that side, whoever he is. The pool's price ends further than it would
  have; a trade back into the pool pays the no chase bands while the cover's row stands
  (600 s as a chain begins), so for that time it gets no more than the price before the
  cover, and after it the fee alone, for anybody.
- So he gains by it only as a provider of the pool (his share of what the covered paid
  more), or as one of those who trade the gap shut afterwards, with no place before
  anybody else.

(c) THE MOST THE COVERED CAN LOSE BY IT.

- THE BOUND is the pool alone. With `X` the pool's reserve of the token bought, `P` its
  price and `D` bought from the pool: the pool alone costs `P * D * X / (X - D)`, a book
  endlessly deep at the pool's own price `P * D`; so the most a front can cost is the part
  `D / (X - D)` of the purchase. Past a front that spans the ratio `r`, with
  `D1 = X * (1 - 1/sqrt(r))` bought on the way through it: `(D - D1) / (X - D)` of the
  rest, against a deep order resting right behind the front.
- THE STREAM'S FIGURE (`cover_limit_stream`; its pool is made with 1,000,000,000 base): at
  one level 1,220 atoms more on 152,438,254, eight parts in a million: 50,000 of the
  1,001,036 came from the pool and not from the second ask. Had no order rested at all,
  against a book endlessly deep at the price the purchase began at: about 0.1%, the cover
  being 0.1% of the reserve.
- IT SCALES WITH what the purchase buys past the front against what the pool has left of
  that token (in money, with the square of what is bought). A purchase of 1% of the
  reserve: nothing, it does not reach the limit. Of 10%, past the nearest front, with a
  deep order right behind it: about 9.4% more on the rest, about 8% on the whole. Of 25%:
  about 31% on the rest. Of 50% (a token's debt may be half the reserve, `debtLimitPpm`):
  about double.
- NO LOSS IS BOOKED BY IT: a loan is tested against the pool alone when it opens. What the
  covered lose is collateral they would have kept with the deeper book.

IN SHORT. The front is cheap to stand: 32 orders of a thousandth of a token each, paid
back at their own prices. It cannot touch a purchase under about 1.5% of the pool's
reserve, nor any order within the 32 best prices. It can cost a large cover dearly where
deep orders rest behind it and the pool is thin beside them: up to the price of the pool
alone. NOT SETTLED HERE, AND NOTHING IS BUILT AROUND IT: whether it is to be answered is
asked before this series is offered; the rule above stands as built. (Two ways named here
at first do NOT keep what the limit is for: a least size for a level to count, since a
level that is not counted is still walked; a limit by amount, since an amount is no count
of work.)

A RANGE OF LEVELS IN ONE STEP (a reading asked the same day; nothing is built). TODAY the
book's index is a side's occupied prices in order (`BookTable`: one seek for the best). A
level has a generation row and ITS OWN LEDGER ROW; a fill writes the one, moves tokens out
of the other and says an event: only the makers' side is lazy (`acc`). TO ADD: a tree of
sums over the grid's 66,048 prices (base offered, rounded worth; a path of 4 to 17 rows
written at every placing, cancel and fill); a mark "bought whole" on its nodes, read by
every claim, placing and seek; ONE ledger row for a side's levels; one event a range, each
reader of fills deriving its own. TESTED RESULTS: the same in meaning, not to the atom (pool
leg and fee are rounded once a level in both), unless 32 levels are walked as today and the
rest is a range. SIZE: a part of its own (book, ledger rows, vectors, plugin's picture).

## 25 Dec: GROUPS OF BORROWERS A TOKEN: 16 AS A MARKET IS MADE, AND 16 AT THE MOST

SETTLED on 25 Dec. `stepsMax` was 32 (the tested model's `max_ratio_levels`) with no top:
rule 21 asked only that it be at least 1.

THE RULE.

- A MARKET IS MADE WITH 16 (`margin::STEPS_MOST`, the default of `PositionParams`).
- RULE 21: `bad params` for `stepsMax` over 16, as for 0. So a token never has more than 16
  groups of borrowers, and the bounded rounds of a cover, which count from the same figure
  (`2 * stepsMax + 8` before an action, `4 * stepsMax + 8` in a gap), have a top too.
- NOTHING ELSE CHANGES. While a step is free a borrower is filed by the ladder. With all of
  a token's groups in use he joins the nearest group in use that counts less collateral
  than he has (the rule of 22 Dec), now from the 17th on where it was the 33rd.

THE DIRECTION OF THE JOIN (asked with this change; held, not new). A borrower joins only a
group whose count for his units is AT MOST what he has (`margin.rs`, the filing:
`counted(answers, r) <= has`, the greatest such `r`); with less than every group counts he
is refused `needs more collateral`. A group that counts less collateral a unit comes to its
line sooner. So a joiner is covered NO LATER than on a step of his own, a little sooner, and
what he holds beyond the group's count stays free; nobody stands past the line of what he
really holds. Held by `tests/margin.rs`
`with_no_step_free_a_borrower_joins_the_nearest_group_that_counts_less_than_he_has`: her
forced-cover price in the group she joins against the price she would have on a step of her
own (the check "joined, she is covered no later than on a step of her own would be", new
with this change), PLANTED `JnHigher` (she joins the group above, which counts more than
she has): red there. (`JnLowest` stays with the check of which group she joins.)

THE WORST CASE AT 16 (the formulas of 21 Dec, "THE COST OF COVERS", S = `stepsMax`): one
action in all `186 S + 376` runs of a cover, 3,352 where it was 6,328; `44 S + 93` runs of
the action, 797 (1,501); `10 S + 24` rounds keep a cover, 184 (344); up to `14 S + 40`
purchases, 264 (488), each filling at most `max_levels` levels since the level limit of
this day. Measured then: a cover is kept in one round.

THE TESTED MODEL has 32 and no top; it holds its groups in use to the figure
(`T/model.rs` 1344) and counts its rounds from it (`T/model/r4.rs` 520, `T/model.rs` 2014).
The judge makes it with this model's figure in ONE place (`Both::with_in`, named in the
head's list): the two are compared at 16 on both sides. NO STREAM AND NO PLAY PARTS BY IT:
the judge whole is as it was, 54 tests, none red.

THE VECTORS, WRITTEN AGAIN ONCE. Every file that carries the parameters: 129 (105 of
`vectors/` by `ex-vec gen`; the 24 of `tests/vectors-2`, whose input steps name every
parameter: their 32 was set to 16 and the answers written by `ex-vec write`). 511 lines
`"stepsMax": 32` are 16. Two files moved beyond those lines:
- `stage2/margin-loan-refusals` gained a step: `stepsMax` 17 is refused `bad params`; the
  next `setParams` sets 16, the most, where it set 32.
- `tests/vectors-2/part-cover-many-steps` (inputs kept): twenty-four borrowers stood on
  more steps than a token may now have. The first twenty-two stand on sixteen; xena and
  yuri, who opened a 17th and an 18th (506, 508), join the group at step 504; carol, at her
  settling, stays with bob on 474 where a step of her own (530) was free before; the second
  cover takes bob and carol together. No action is refused; 95 places moved. It is the one
  file that reaches the top: a cover in part across all sixteen groups, with joiners.

HELD BY `tests/margin.rs` `a_token_has_sixteen_groups_of_borrowers_at_the_most` (a market
is made with 16; 1 and 16 are taken; 17 is `bad params`) and the vectors above. PLANTED:
`MgStepsNoTop` (`fault.rs`, the family `margin`: `stepsMax` over the most is taken), red in
that test and caught by `margin-loan-refusals`; the default, by the run before the change
(red: "a market is made with `stepsMax` 32").
