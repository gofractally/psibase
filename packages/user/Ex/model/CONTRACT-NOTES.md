# `ex-model`: what the contract did not decide, and what the model does

2026-12-18. Package A. The contract is `mocks/trade/build/` (`actions.md` with its change lists
(2) and (3), `STAGES.md`, `service.schema`, `tokens-contract.md`, `vectors/README.md`). Each entry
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
6. **UI events**, numbered 0 `marketCreated`, 1 `poolChanged`, 2 `levelChanged`, 3 `traded`,
   4 `orderChanged`; written in that order within one action, levels and orders in key order.

## The text did not decide

7. **Order of the transfers of `claim` and `cancel`.** Claim: PAID to SPOT (proceeds), then LEVEL
   to SPOT (what is left, only when the order leaves), then E5's dust. Cancel: LEVEL to SPOT, then
   PAID to SPOT, then dust. `cancelAll`: the orders by ascending id, each as a cancel.
   (`claim-bid-pinned`, `cancel-plain`, `cancel-all`.)
8. **`fault: due` in `cancel` and `cancelAll`.** Rule 8 states the test for `claim`; a cancel pays
   the same `claimable`, so the model tests it there too. Unreachable by actions; held by
   `tests/hand.rs::a_claim_cannot_exceed_its_generations_due`.
9. **A text for S1's guard.** The model refuses `fault: spot` when a transfer would leave a spot
   row whose beneficiary is not the sender. `actions.md` lists no text (S1 is stated as a
   property). Unreachable by actions; a service may assert instead. PROPOSED for the text list.
10. **E5 only for a CLOSED generation.** When the last order leaves a closed generation, its `R`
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
15. **`enterPool` emits no `traded`**, though its conversion trades with levels and the pool:
    `poolChanged`, `levelChanged`, `orderChanged` only. (`enter-through-levels`.) If candles should
    include conversions, section 5 says so and one line changes.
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

## The vector format: additions to `vectors/README.md`

- `note` (text, not compared): what the vector shows.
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

The crate is a workspace of its own (no chain crate, own `Cargo.lock` holding only versions that
`packages/user/Cargo.lock` has). The tree's `packages/.cargo/config.toml` builds for
`wasm32-wasip1`, so host runs name the target:

    cd packages/user/Ex/model
    cargo test --offline --locked --target aarch64-apple-darwin
    cargo run  --offline --locked --target aarch64-apple-darwin --bin ex-vec -- check ../vectors

`ex-vec gen ../vectors` rewrites every file from `src/scenarios.rs`; `faults` and `coverage` are
the two reports `vectors/README.md` asks of a driver. Without the default feature `vectors` the
library has no dependency (the arithmetic of `math.rs` and `wide.rs` for a plugin's previews).
