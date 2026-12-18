# Stress driver against malicious traders: findings

Package G, 2026-12-18. Engine: the model (`packages/user/Ex/model`, contract list (12)). The
Rust service was not played here: its driver replays the same traces (`ex-stress export`, and
the files of `vectors/found/`).

The run these figures come from (logged as "ex stress"):

    cd packages/user/Ex/stress
    ./target/aarch64-apple-darwin/release/ex-stress run --steps 15000000 --go-on

15 strategies, 1,000,000 steps each: 15,001,016 actions in 691.7 seconds, one thread. No model
invariant broke and no guard of the service (`fault:`) fired in any of them. ONE strategy still
breaks its own bound: `tape` (F2 below; list (12) narrowed it and did not close it).

The first run (14 strategies, the model at list (11)) found F1 and F2. Both became contract list
(12). This file says what was found then, what list (12) changed, and what the run on the model
at list (12) shows.

Amounts are atoms. "At the price before" means: every row and order of the account, shares
counted as what leaving the pool pays, the base valued at the pool's price before the attack.

## 1. Findings

Neither finding moved funds to an attacker.

### F1. Proceeds stayed in PAID when the last order left an OPEN generation (`dust`): CLOSED by list (12)

- Bound: "when no order is left, every LEVEL row and every PAID row is zero". At list (11) it
  broke 243 times in 8,645 worlds, with up to 7 atoms left in a market's PAID row and up to 37
  emptied generations still stored in one small world.
- The trace (once `vectors/found/found-dust-4`, 5 steps): a market at 2,500; mallory rests an
  ask of 2,229,304 at 2,512; carol walks the pool to under that price, then buys 1,660,328, of
  which the level sells 467,492 for 1,174,339,904 quote; mallory cancels and is paid her
  remaining base and `floor(s * acc)` of quote, one atom less than the level took in (`acc` is
  itself rounded down). E5 swept only a CLOSED generation, so the atom stayed in PAID and the
  generation's row stayed stored.
- List (12): E5 when the last order leaves ANY generation. The same steps are now the vector
  `claim-open-generation-swept`: the atom goes PAID -> POOL into the fee pot, the row is gone,
  one `levelChanged` (R 0, S 0, open false), and the next order starts generation 1.
- On the model at list (12): the bound now also says "and no generation is stored". 8,645
  worlds, 1,000,127 steps: PAID 0, LEVEL 0, generations stored 0. The old rule is the planted
  fault `OpenDustKept`, which the strategy finds in 10,713 steps (seed 3).

### F2. A small take prints a last price far from the pool's (`tape`): NARROWED by list (12), still OPEN

- Bound: "a trade under the N5 minimum does not set the market's last price; setting it x away
  from the pool's costs at least the fee on the volume that walks the pool there".
- At list (11) (once `vectors/found/found-tape-1`): a pool at 1.0000, fee 0.3%; `take(buy, 1)`
  pays 2 quote and 1 of fee for 1 base atom and `traded` says base 1, quote 2: a last price of
  2.0000 for a few atoms. Walking the pool to 1.05 and back costs 209,130.
- List (12): a trade under the N5 minimum at its own price is on the tape and does not set
  `last` nor a candle's prices. Vectors `events-dust-trade-not-last` and
  `events-dust-trade-alone`. On the model at list (12): 230,720 takes under the minimum were
  tried and none set `last`; the old rule is the planted fault `DustSetsLast`, found in 18 steps.
- **What list (12) does NOT close.** N5 is a minimum in BASE units (`MINB(P) = max(1, ceil(10^bp
  / m))`: about a thousandth to a five-hundredth of one whole base unit), not in what the trade
  is worth. A trade of exactly the minimum counts, and its rounding (up to 2 quote atoms) is
  large wherever the minimum is worth few quote atoms. The bound broke in 32,010 of 74,461
  worlds.
  - Minimal trace: `vectors/found/found-tape-1.vec.json`, 2 steps. The same pool (713,000,000 /
    713,000,000, base precision 4, fee 0.3%): `take(buy, 20)`, the N5 minimum there, pays 21
    quote and a fee of 1; `last` is 21/20 = 1.0500, 5% over the pool's price, and the round trip
    costs 5 atoms against 209,130 for walking the pool there.
  - With base precision 0 the minimum is ONE atom, and list (12) changes nothing: a take of one
    atom still printed 2.0 times the pool's price (the largest seen).
  - Measured over all worlds: a counted take of at most 4 minimum orders is never off by more
    than 2 quote atoms on the trade (its price over the pool's, times the quote it traded). So
    the error is at most 2 / (quote atoms traded), and it is small exactly where the minimum
    order is worth many quote atoms.
- Who is touched: nothing on chain reads `last`. The index service's last trade, `prevClose`
  and the candles' open, high, low and close. No funds move.
- Not decided here. A rule that would close it: a trade is priced when its QUOTE amount is at
  least a constant, for example `MINY = 2^(GRID_BITS+1) = 2,048` quote atoms, in place of or
  besides N5. Two atoms of rounding on 2,048 are 0.1%, one grid step, in every market whatever
  its precisions. Cost: in a market where 2,048 quote atoms are a large sum (a quote token of
  precision 0) small real trades would not be priced either.

### What list (12) opens

Asked by the coordinator: generation numbers, and a claim racing the sweep.

- **Numbers.** The model never uses a generation number of a level twice: the level keeps its
  counter when its generation is removed, and `claim-open-generation-swept` pins 0, then 1. The
  contract says "the generation's row is REMOVED" and "the next order starts a new generation";
  the service builder's reading (g + 1) agrees. What is not written is WHERE the counter lives
  once a level has no generation: it needs a small row for every price level ever used, which is
  never freed (an attacker can make one for each grid price of each side of a market by resting and
  cancelling a minimum order, each paid by her own action). If a build dropped
  the counter with the last generation, numbers would start again at 0 and an event of the old
  generation applied late ("apply blind", `live.md` R-A) would overwrite the new one.
- **A claim racing the sweep: no.** A generation is swept only when it has NO order left; a
  claim on an open generation never removes the order; `claimable <= due` is tested before
  anything is paid; and the sweep takes what is left after the last order's own payment. The
  strategies `claim-race`, `dust` and `omniscient` (1,000,000 steps each) never saw `fault: due`
  or `fault: paid`, never an order paid twice, never an atom left.
- **One more transfer.** A cancel that empties a generation makes up to 4 transfers (the order's
  funds, its proceeds, the two sweeps), `cancelAll` up to 128 by the rules. Measured: 68; the strategies' own bound of 96 was not
  reached and was left as it was. The
  events are unchanged (66 of 67 for `cancelAll`).
- **Two ways a generation ends, two answers on the wire.** An emptied OPEN generation sends
  `levelChanged(R 0, S 0, open false)`; a CLOSED generation whose last order leaves sends
  nothing (list 10). A picture built from events learns that the first is gone and keeps the
  second as a closed generation for ever. No funds are involved; `live.md` may want one rule.
- **TS 7's close of an open generation "left with no share and something in R"** can no longer
  happen: such a generation has no order and is swept.
- **A maker cannot use the sweep against others.** The atom swept is the leaving maker's own
  rounding; nobody else is in the generation when it is swept.

## 2. Bounds that were wrong as first written, and what replaced them

The first run of every strategy on the correct model (list (11)) reported six more breaks. Each was read
down to its trace. None is a fault of the rules; in each the bound, or how it was measured, was
mine and wrong. They are listed so that the coordinator and the owner can judge the restated
bounds. Item 2 is the one to look at.

1. `sandwich`, around a take. First bound: gain at most (worst price - clean average price) x
   base. Wrong: `worstPrice` bounds every leg, so a take stopped early by it has traded base
   that alone would have cost much less than the worst price. Restated: the gain is at most what
   the base the victim traded costs at `worstPrice`, less what the same base costs with nobody
   in the way. Measured: at most 0.892 of that.
2. `sandwich`, around a single-token entry. First bound: gain at most (shares given up by
   `atLeast`) x (a share's value after the clean entry). EXCEEDED: the attacker's gain reached
   1.095 times that figure and the victim's loss 1.352 times it. The figure is an estimate: it
   values shares at the price before while the entry itself moves the pool, and `atLeast` counts
   shares, not what is paid in (what is returned unspent can differ by up to a share's worth a
   token: with `atLeast` equal to the clean figure the attacker still gained up to 1.41 shares'
   worth, 5,974 atoms at most). Restated, and enforced: `shares >= atLeast`; the gain is at most
   what the victim and the other pool holders lost against the entry alone, by the same meter;
   and the other holders are no worse off at the pool's own price. Measured over 62,513 gainful
   sandwiches of an entry: the gain was at most 1.011 times the victim's loss; the other
   holder's change against the entry alone was never under -1.1% of the gain at the price
   before, never under +1.1% of it at the pool's own price, and never less of both tokens. So an
   attacker takes from the entrant what `atLeast` lets go, at worst about 1.1 times what the
   tolerance suggests (the victim loses up to 1.35 times it, the rest going to the other
   holders), and nothing from the other holders at the pool's price. The restated bound is
   weaker than the one first written.
3. `capping`. First bound: the victim pays at most 2 x (levels + 1) atoms over the pool alone.
   Wrong count: a take has up to 2 x levels + 1 legs and each rounds what is paid and its fee by
   an atom. Restated: 2 x (2 x levels + 1). Measured: 99 atoms over with 32 levels (bound 130).
4. `exhaustion`. First bound: `enterPool` makes at most max_levels + 3 transfers. Miscounted:
   it is the levels, PAID, one deposit a token and the shares: max_levels + 4, as `placeLimit`.
   The contract states a number only for `take` (L + 3) and for the events (R-D).
5. `queue-jump`. The pro rata part was measured against a take that had first walked the pool;
   now against what the level itself sold. Measured: a later order sold at most 0.98 atoms over
   its pro rata part.
6. `stacked`: `createMarket` answers the market's number, one more than its twin's.
   `precision`: an order resting on a bid holds quote, not the base it rested; and an order that
   joins a level may raise another order's take-back by an atom (its own shares are rounded
   down). Restated: none falls, none rises by more than 2. Measured: 1.

## 3. What each strategy tried, its bound, and what it measured

One million steps each, on the model at list (12). A "world" is a fresh small market; the model's invariants are checked
after every action.

| strategy | tries | bound | measured on the correct model |
|---|---|---|---|
| `first-entrant` | swell a share on a new market, and on a market whose base is a share token, by self-trades, entries and gifts to the pool's row | a second entrant who leaves at once gets back what was paid in, less at most 4 atoms a token, never more; a gift is refused | 26,059 entries followed; at most 2 atoms a token lost; 1,749 entries refused (`too few shares`), nothing taken |
| `rounding` | gain by many minimum takes, places, cancels, claims, entries, exits, and takes of 1 to 5 atoms out of a level | flat in base, never more quote; a level pays base x price rounded against the taker | 788,330 accepted attacker actions in flat episodes; never a gain (best episode: 6 atoms lost); the cheapest episode lost 36,842 quote atoms per 100,000 actions; 38,728 takes answered by a level alone, all rounded against the taker |
| `sandwich` | trade before and after a victim's single-token entry or large take | section 2, items 1 and 2 | 223,475 sandwiches went through, 238 were refused by the victim's bound with nothing of his moved; take: 0.892 of the slack; entry: 1.011 of the victim's loss; the attacker got to `atLeast` exactly (0 ppm over) |
| `capping` | minimum orders on the next `max_levels` grid positions and up to 3 more | accepted; at most `max_levels` levels; exactly the result moves; no dearer than the pool alone but for rounding | the victim's first take filled as little as 0.08% of his order; he needed at most 5 takes; at most 35 attacker orders per extra take; where the pool can serve the base the attacker ended at most 33 atoms ahead; the victim's funds moved by exactly the results |
| `queue-jump` | take an earlier order's fills by placing later | pro rata at the same price, joining lowers nobody; ahead costs a grid step | 54,199 joins, 43,622 jumps; a step ahead gives up 0.42 to 6.5 times the fee in price (a step is 0.1% to 0.2%; the fees tried are 0.03% to 0.3%) |
| `claim-race` | claims and cancels between fills, repeated claims, claims after the close | a repeated claim pays nothing; an order is paid at most its base sold at the level's price plus an atom a take | never paid twice; at most 17 atoms over (one a take); nothing left in PAID |
| `cancel-all` | more than the bound, or other amounts | min(32, open orders); with no fills every atom back; 96 transfers, 67 events | at most 68 transfers and 66 events |
| `fee-evasion` | trade through entry and exit, or hold the pool during one's own take | entry and exit gives up at least what a take of the base it sold gives up; holding f of the pool the trader still loses (1 - f) of his fee | the round trip never got more quote than the take and gave up at least 2 base atoms more; (loss / fee) / (1 - f) was never under 1.00008 |
| `tape` | move the last price cheaply | F2 | no take under the N5 minimum set `last` (230,720 tried); walking the pool costs at least 2.01 times the fee on the volume; a minimum order prints for a few atoms (F2, open) |
| `exhaustion` | make others' actions write without bound | take L + 3 transfers, entry and placing L + 4; events L + 6; 6 new stored rows an action | most seen: take L + 3 transfers and L + 4 events; entry L + 4 and L + 5; placing L + 3 and L + 4; cancelAll 61 and 49 over L; rows written by one take L + 14, by an entry L + 15; an attacker action adds at most 3 stored rows; a victim's take, entry or placing never wrote more generations than `max_levels` |
| `dust` | leave dust in rows or generations stored | when no order is left every LEVEL and PAID row is zero and no generation is stored | all zero in 8,645 worlds |
| `precision` | precision 0 and 8, one token near the u64 maximum, orders of 2^62 joined after deep fills | no invariant breaks; no small honest take answers `overflow`; an order takes back what it rested | products of up to 141 bits were needed and held; nothing broke |
| `stacked` | markets on share tokens two deep, against a twin on plain tokens | the same results, refusals and amounts | 3,485 worlds, no difference |
| `two-markets` | play two unrelated markets that share a token (as quote of both, as base of both, or as quote of one and base of the other) against each other | an action on one market changes no figure, level, order or row of the other; among passive users the attacker never ends with more of one token and no less of the others | 5,268 worlds, 866,914 accepted actions: no action reached the other market, no gain |
| `omniscient` | try 8 candidate actions on a copy of the state, play the best, among random honest traders | no invariant breaks, no alarm | none broke; the attacker won what random traders with no worst price gave away |

## 4. Observations that are not breaks

- **No time priority in a level.** Orders at one price are filled pro rata by what each could
  take back: a later order k times the size of the earlier takes k / (k + 1) of the next fill.
  This is the pooled level of the rules; a maker who wants to be first pays a grid step.
- **A pool at its minimum sells nothing.** A market whose pool holds exactly MINX base refuses
  every buy from the pool. The orders are then all there is: a market buy with no worst price
  paid the attacker's asks, up to 0.79% over the pool's price, and the rest of the order was
  answered `nothing done`. Bounded by the victim's `worstPrice`, if he sets one.
- **A holder of the pool gets his own fee back in proportion.** With 98% of the pool the trader
  paid 2% of his take's fee. No more than his share comes back.
- **No limit on an account's open orders.** `vectors/README.md` (`adv-rows`) speaks of 256 open
  orders an account; no rule of `actions.md` bounds them. The attacker held 64 here and can hold
  as many as her funds allow; each is a stored row of hers, and others' actions stay within
  `max_levels`.
- **`cancelAll` is close to its event bound:** 66 of 67.

## 5. Planted faults: fault, strategy, steps to find

`ex-stress faults`. Each strategy plays a model with ONE fault, seed after seed from 1, first
with the model's invariants off, so that its own bound has to catch it. "bound": the strategy's
own bound. "guard": the service's own refusal `fault: ...` fired, which the strategy reports as
an alarm. "invariant": the strategy reached the state, and only a model invariant said so.
`tests/stress.rs` asserts every row, and that every strategy has one.

| fault | strategy | steps | seed | caught by | what the strategy said |
|---|---|---|---|---|---|
| `MintBeforeFee` | `first-entrant` | 54 | 1 | bound | the second entrant paid in 4821571 and took out 5254273 of token 2 |
| `EnterRoundsDown` | `first-entrant` | 54 | 1 | invariant | step 11: share value: market 2: sqrt(X*Y) per share fell |
| `PoolSellRoundsUp` | `rounding` | 131 | 1 | invariant | step 8: share value: market 1: sqrt(X*Y) per share fell |
| `PoolBuyRoundsDown` | `rounding` | 131 | 1 | invariant | step 14: share value: market 1: sqrt(X*Y) per share fell |
| `TakeSellRoundsUp` | `rounding` | 131 | 1 | bound | a level at Price { m: 1023, x: -10 } traded 4 base for 4 quote: rounded for the taker (3 down, 4 up) |
| `TakeBuyRoundsDown` | `rounding` | 131 | 1 | bound | a level at Price { m: 513, x: -9 } traded 5 base for 5 quote: rounded for the taker (5 down, 6 up) |
| `ExitRoundsUp` | `rounding` | 2,952 | 1 | bound | the attacker ends with her base and 11778 more quote atoms after 64 accepted actions |
| `EnterAtLeastIgnored` | `sandwich` | 9 | 1 | bound | the victim asked for at least 3521819 shares and got 1762793 |
| `BoundByDivision` | `sandwich` | 26 | 1 | bound | the victim's take traded 271960557 base for 291720347 quote, past its worst price 288577108/271960557 |
| `LevelLimitOffByOne` | `capping` | 31 | 1 | bound | the take crossed 9 levels with max_levels = 8 |
| `JoinRoundsUp` | `queue-jump` | 43,472 | 9 | bound | the attacker's order of 103206060 lowered bob's (remaining, claimable) from (17525974, Some(17693133527)) t... |
| `CancelPaysTwice` | `claim-race` | 72 | 1 | bound | order 2 was claimed or cancelled after it was gone |
| `DueNotReduced` | `claim-race` | 78 | 1 | invariant | step 7: I3: market 1: PAID row 438, unclaimed 438, sum of due 1003 |
| `ClaimFromOtherDue` | `claim-race` | 928 | 1 | guard | step 39: alarm `fault: due` |
| `CancelAllBoundOff` | `cancel-all` | 53 | 1 | bound | cancelAll with 46 open orders answered 33 and removed 33 |
| `CancelKeepsR` | `cancel-all` | 53 | 1 | bound | cancelAll with 46 open orders was refused `insufficient funds` |
| `MintBeforeFee` | `fee-evasion` | 30 | 1 | bound | entering and leaving gave up 1937251 base for 1903037 quote; a take of the 1935346 it sold gives up 1937282... |
| `PotLeftOut` | `first-entrant` | 54 | 1 | bound | the second entrant paid in 392672 and got back 9859 of token 3: 382813 atoms lost |
| `TakeFeeNotTaken` | `tape` | 14 | 1 | bound | walking the pool to print a last price of 1.0500 from 1.0000 cost 1; the fee on that volume is 101857 |
| `TradedQuoteWithFee` | `tape` | 14 | 1 | bound | the tape says Some((41, 43, 1)); 41 base was traded for 42 quote with a fee of 1 |
| `LevelLimitOffByOne` | `exhaustion` | 64 | 1 | bound | take with max_levels = 2 made 6 transfers and 7 events (at most 5 and 8) |
| `DustKept` | `dust` | 278 | 1 | bound | 1 atoms are left in LEVEL rows after every order was cancelled |
| `OpenDustKept` | `dust` | 10,713 | 3 | bound | 1 atoms are left in PAID rows after every order was cancelled and claimed (10 generations are still stored) |
| `DustSetsLast` | `tape` | 18 | 1 | bound | a take of 1 base atoms, under the N5 minimum, set the last price to 2/1 with the pool at 1.0000 |
| `SweepToFirstMarket` | `two-markets` | 135 | 1 | bound | mallory CancelAll { market: 2 } on market 2 changed market 1 |
| `Product128` | `precision` | 339 | 1 | bound | an order that rested 4610436018375309361 (4610436018375309361 atoms in its level) can take back 11123425455... |
| `MinPoolIgnored` | `precision` | 1,003 | 1 | bound | Take { market: 1, mode: 0, side: 0, amount: 100000000, worst_price: Ratio { quote: 18446744073709551615, ba... |
| `ShareTokenSpecial` | `stacked` | 4 | 1 | bound | alice CreateMarket { base: 3, quote: 2, base_amount: 1460224, quote_amount: 528018421, fee_ppm: 3000 }: on ... |
| `UnclaimedNotLoweredAtE5` | `omniscient` | 42 | 1 | guard | step 41: alarm `fault: paid` |
| `DueNotGrown` | `omniscient` | 42 | 1 | guard | step 41: alarm `fault: due` |
| `BurnSkipped` | `omniscient` | 40 | 1 | invariant | step 39: I5: market 1: supply of the share token is not T |

Left to the vectors: the two event faults of list (10), `ClosedEventNotFrozen` and
`EventsOutOfOrder` (family `events`: 1 and 37 vectors fail with them), and `FeeToReserve` (the fee in a reserve instead of the pot moves no funds
between accounts and breaks no invariant; the vectors' exact figures catch it).

## 6. Throughput

One thread, release build, this machine with other builds running beside it (the same 14
strategies took 437.5 s in the first run), the model alone. Steps are the actions recorded in a
trace; `sandwich`, `tape` and `omniscient` also try many actions on copies of the state, which
are not counted.

| strategy | steps | accepted | worlds | seconds | steps a second |
|---|---|---|---|---|---|
| `first-entrant` | 1,000,052 | 921,713 | 27,808 | 13.2 | 75,853 |
| `rounding` | 1,000,121 | 887,141 | 4,353 | 21.7 | 46,164 |
| `sandwich` | 1,000,004 | 998,345 | 223,744 | 149.5 | 6,689 |
| `capping` | 1,000,013 | 1,000,009 | 38,352 | 22.0 | 45,522 |
| `queue-jump` | 1,000,000 | 779,071 | 173,794 | 10.1 | 99,393 |
| `claim-race` | 1,000,024 | 608,461 | 19,096 | 7.7 | 130,092 |
| `cancel-all` | 1,000,042 | 978,148 | 21,894 | 38.7 | 25,868 |
| `fee-evasion` | 1,000,000 | 997,966 | 286,899 | 14.4 | 69,351 |
| `tape` | 1,000,003 | 937,145 | 74,461 | 88.7 | 11,278 |
| `exhaustion` | 1,000,127 | 959,550 | 5,634 | 38.9 | 25,736 |
| `dust` | 1,000,127 | 900,896 | 8,645 | 27.3 | 36,683 |
| `precision` | 1,000,046 | 747,834 | 5,965 | 35.4 | 28,218 |
| `stacked` | 1,000,139 | 474,682 | 3,485 | 19.5 | 51,333 |
| `two-markets` | 1,000,231 | 866,914 | 5,268 | 80.5 | 12,427 |
| `omniscient` | 1,000,087 | 958,163 | 4,403 | 124.3 | 8,044 |
| all | 15,001,016 | | | 691.7 | 21,687 |

## 7. What was not done

- The Rust service was not played. Its driver can replay `vectors/found/*.vec.json` and any
  export (`ex-stress export <strategy> <seed> <steps> <dir>`: one vector a world, rule
  `stress`).
- The time of a victim's take against the number of rows (`adv-rows`) is a measurement for a
  chain, not for the model.
