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
    neither has a vector. (The first was NOT SO from the hand-over on the kept product, "Point 6"
    4 below, until 2026-12-21: a remainder was sent back at the pool's edge. It is so again:
    "A remainder rests at its price, on both sides" at the end of this file.)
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
`ask_crosses_pool` are the same test with room for one atom. (That is NOT exactly where a take
would not touch the pool, by the rounding of the coarser token. Since 2026-12-21 a REMAINDER is
asked one thing more, and POST ONLY is asked that one thing alone: the last two sections of this
file.)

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

### A remainder rests at its price, on both sides (2026-12-21)

The coordinator's choice, by stage 1's own written rule (TS A2 and note 11; no ruling on lending
or margin): after a take that ended at the order's own limit the remainder RESTS at its price,
whatever a base atom is worth in quote atoms; a remainder the level limit cut is still returned
(TS K1), and so is one that would trade with the book.

- **What was wrong.** Since "Point 6", 4, rule 6 tested a remainder against the pool by the
  hand-over's test alone (`bid_crosses_pool`, `ask_crosses_pool`: room on the kept product,
  `isqrt(floor(k / p)) + 1` and `isqrt(floor(k * p)) + 1`). The take's own bound is another test:
  the pool's reserves, as a leg leaves them, against the limit, cross-multiplied (`buy_within`,
  `sell_within`). The two differ by the rounding of the coarser token, so at the very place where
  the limit had ended the take the hand-over still found "room", and the remainder was returned
  (with nothing traded: `nothing done`, an order that could neither trade nor rest). Measured on
  this tree before the mend (a scratch sweep, not kept), plain orders at a grid price that ended in
  the pool: about 100 quote atoms a base atom, 948 of 960 sells returned and 1 of 960 buys; about 1,
  335 of 1,360 sells and 273 of 1,080 buys; about 0.01, 1 of 760 sells and 734 of 743 buys.
- **The two cases of the vector** (`rest-pool-at-limit`; every figure again in `tests/hand.rs` and
  `tests/math.rs`, typed). 1,000,000,000 : 100,000,000,000, a sell of 6,000,001 down to 99.5:
  2,509,414 sold for 250,313,260, the pool at 1,002,509,414 : 99,749,686,740 (99.50000005); one atom
  more is paid 99 and leaves 99.4999998. The hand-over's limit of the quote reserve is
  99,749,686,717, the reserve 23 over it, its room one atom: 3,490,587 were returned and now rest.
  100,000,000,000 : 1,000,000,000, a buy of 600,000,001 up to 660 / 65,536: 352,135,126 bought for
  3,533,795, the pool at 99,647,864,874 : 1,003,533,795; one atom more costs a quote atom and leaves
  it over the limit. The hand-over's limit of the base reserve is 99,647,864,853, its room 21 atoms:
  247,864,875 were returned and now rest.
- **The mend tried first, and what it broke.** The cross test itself in TS A2's words, for post only
  too (one atom more within the price on the reserves as they stand, in place of the hand-over's
  room). Two things refused it, and it was put back: `tests/math.rs` `the_least_pool`,
  `!bid_crosses_pool(2, 2, 2.0)`: on 2 : 1 that keeps 2 one atom costs 1 and leaves 1 : 2, exactly
  2.0, within; the hand-over's limit is `isqrt(2 / 2) + 1 = 2`, no room. And the vector
  `place-least-pool`, step 3, a post-only bid at 2 on that pool: the file says it rests, that test
  said `would cross`. Every other file and hand test passed.
- **The mend built: one condition more, at the remainder only** (`Model::rest_crosses`). A remainder
  meets the POOL only where BOTH hold: the hand-over leaves room (the test as it was), AND the take
  would make a pool leg within the remainder's price on the reserves as they stand: `buy_leg_within`
  (one base atom, not the pool's last, leaves the pool not dearer than the price) and
  `sell_leg_within` (the least sale the pool pays anything for, `least_paid_sale`, leaves it not
  cheaper). The book test, `capped` and the minimum are untouched. Since the second half only ever
  says "no" where the first said "yes", nothing that rested is returned now; no existing vector file
  moved.
- **Why the least PAID sale and not one atom.** Where a base atom is worth less than a quote atom
  the pool pays nothing for one atom, and the take makes no leg that is paid nothing (H2). One atom
  alone would say "the pool is met" where the take has just made no leg: 65,536,000 : 660,002 stands
  a hair above 660 / 65,536; a sell down to that price could hand in 99 atoms within it for nothing,
  and the 100 the pool pays its first quote atom for (the base reserve up to `ceil(k / (Y - 1))`)
  leave 65,536,100 : 660,001, under the price. It was `nothing done`; it rests (the file's last
  step; planted fault `SellLegWithinOneAtom`). A larger sale leaves the pool cheaper still, so the
  least paid sale decides for every size; a buy of any size costs at least one atom, so one atom
  decides there.
- **Note 11 is so again.** With no level within the limit left (else the book test returns the
  remainder) and the level limit not reached, the take loop ended because its pool leg, bounded by
  the limit, was nothing: for a buy not one atom within the limit, for a sell no paid sale within
  it. The remainder's price is the limit or back from it (lower for a buy, higher for a sell), so
  the same holds at that price, and the second half says "no". A scratch search (not kept) over
  47,520 made pools and plain orders at the pool's edge (five grid prices from 0.0005 to 99.5, pools
  from 8 base atoms to over 10^13) found none where it says "yes" after the order's own take; 3,866
  of them rest now that did not. So in this tree the pool half of a remainder's test is reached by
  no action (the planted fault `LegWithinNever` fails no vector; its function is held by
  `tests/math.rs`). It is kept for what ends a take besides the order's own limit, which stage 1
  does not have.
- **POST ONLY IS AS IT WAS** in this commit (RULED AND MENDED in the next section, the same day),
  by the hand-over's test alone, and so differs from a plain order at two edges. Both are pinned
  or flagged, neither is mended here. (1) At the pool's edge a post-only
  order is `would cross` where the same order placed plain trades nothing and rests whole
  (`rest-pool-at-limit`, steps 4 and 5, 10 and 11). Asking post only the same two things moves no
  existing file (tried: only those pinned steps turn). (2) `place-least-pool`, step 3: a post-only
  bid at 2 on 2 : 1 rests, and a plain bid at 2 then buys one atom from that pool first (step 5).
  That file's NOTE still says the post-only bid `would cross`; it has not said what the file does
  since the hand-over. Left as it is: which answer is meant is the coordinator's to say.
- **Planted faults** (`fault.rs`). Family `rest`, each failed by `rest-pool-at-limit`:
  `RestAskByHandOver` (step 1: `order` "1" expected, "0"), `RestBidByHandOver` (step 7: "3", "0"),
  `LegWithinByPriceNow` (the pool judged as it stands, with no leg: step 1), `SellLegWithinOneAtom`
  (step 13: `nothing done`). No family, held by `tests/math.rs` `a_pool_leg_within_a_price`:
  `LegWithinNever`, `LegWithinLastAtom`. The post-only steps are failed by `PostOnlyCrosses`. On the
  model as it was before this commit the file differs at step 1 the same way, at step 7, and at step
  13 (`nothing done`).

### Post only is refused exactly where the plain order would trade (2026-12-21)

The coordinator's ruling (stage 1's own rule, recorded as changeable): a post-only order is
refused `would cross` EXACTLY where the same order placed plain would trade something at once
(book or pool, by the take's own bound on the reserves as they stand), and accepted exactly where
it would trade nothing. So post only asks the pool ONE thing, the second half of a remainder's
test: would the take make a pool leg within its price (`buy_leg_within`, `sell_leg_within`). Not
the hand-over's room. The book test is untouched.

- **The price is the one it rests at.** A post-only order with a limit between two grid prices rests
  BACK at `g`, and the question is asked at `g`: "the same order placed plain" is that order with
  `g` as its limit. (Placed plain with the typed limit it may trade between `g` and the limit; post
  only never trades, so it is not asked there.)
- **The two edges of the section above, both closed.** (1) Where the hand-over found room and the
  take trades nothing, post only rests now: `rest-pool-at-limit` steps 5 and 11 (they were `would
  cross`), and the new file `place-pool-edge`, three markets made standing at the edge of a grid
  price: 65,536,000 : 660,002 (a sell of 99 atoms would be paid nothing, of 100 would leave the pool
  under 660/65,536: an ask there rests; at 659/65,536 it is `would cross`), 1,002,509,414 :
  99,749,686,740 (an ask at 99.5 rests, at 99.375 `would cross`), 99,647,864,874 : 1,003,533,795 (a
  bid at 660/65,536 rests, at 661/65,536 `would cross`). The hand-over's room at the three resting
  prices is 100, 1 and 21 atoms. (2) Where the hand-over found none and the take buys an atom, post
  only is refused now: `place-least-pool` step 3, the bid at 2 on 2 : 1 that keeps 2 (one atom costs
  1 and leaves 1 : 2, exactly 2). That is what the file's note has said all along; the note stands,
  the file follows it.
- **What moved in `place-least-pool`, worked again by hand** (`tests/hand.rs`,
  `post_only_is_refused_where_the_plain_order_would_trade`). Step 3: it was accepted as order 2 with
  200 quote in the bid's row at 2; it is `would cross` and nothing is sent. Step 4 (post only at
  1023/512, rests offering 200): the same, as order 2 where it was 3, in the market's generation 0
  where it was 1. Step 5 (the plain bid at 2: one atom for 1 and a fee of 1, the other 99 rest
  offering 198): the same take, as order 3 where it was 4; the bid's level at 2 holds 198 and one
  order where it held 398 and two, generation 1 where it was 0. Step 6 (post only at 2 with the pool
  at its last base atom): rests as order 4 where it was 5; the level holds 398 and two orders where
  it held 598 and three. At the end the bid's row at 2 holds 398 (598) and bob's quote row 200 more.
  Nothing else of the file moved, and its note not at all.
- **Every other file is as it was**: of the 101 only `place-least-pool` and `rest-pool-at-limit`
  (its two post-only steps, the orders' numbers after them, and its note) moved; `place-pool-edge`
  is new: 102 files. No hand test went red but the two that pinned post only at these corners.
- **`bid_crosses_pool` and `ask_crosses_pool` have one caller left**, the first half of a
  remainder's test (`Model::rest_crosses`); `tests/math.rs` `the_least_pool` and `the_hand_over`
  hold them as they did.
- **Planted faults**, family `place`: `PostOnlyByHandOver` (the pool by the hand-over's room alone:
  `place-least-pool` step 3 accepted, `place-pool-edge` step 1 and `rest-pool-at-limit` step 5
  `would cross`), `PostOnlyPoolNeverMet` (never refused for the pool: `place-least-pool` step 3,
  `place-pool-edge` step 2, `place-refusals` step 14), `PostOnlyPaidNothing` (a sell of one atom
  counts though the pool pays nothing for it: `place-pool-edge` step 1). `LegWithinNever` and
  `LegWithinLastAtom`, which no vector reached while only a remainder asked, are of the family
  `place` now (`place-least-pool` steps 3 and 1).
- **Where the test is written again.** Besides this crate and the service (`service/src/math.rs`,
  `service/src/rules.rs` `plan`), in ONE place: the page's dummy (`ui/src/hooks-dummy.ts`, post
  only, with `buyLegWithin`, `leastPaidSale` and `sellLegWithin` in `ui/src/lib/pool.ts`). It asked
  the hand-over's room; it asks the pool leg now, with this crate's figures typed in
  `ui/src/lib/pool.test.ts` and the pool's edge in `ui/src/hooks-dummy.test.ts` (65,536,000 :
  660,002 and no order: a post-only ask at 659/65,536 and a bid at 661/65,536 are `would cross`, at
  660/65,536 each rests). No test held the dummy's pool question for post only before: the one
  refusal it tested came from the book. A plain order's remainder in the dummy never asked the
  pool and rests on both sides, as it did. The plugin's preview, the mock backends and the stress
  driver answer from this crate itself; the terminal view and the page hold only the words shown
  for `would cross`.
