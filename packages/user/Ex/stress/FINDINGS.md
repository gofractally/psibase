# Stress driver against malicious traders: findings

Package G, 2026-12-18. Engine: the model (`packages/user/Ex/model`, contract list (11)). The
Rust service was not played here: its driver replays the same traces (`ex-stress export`, and
the files of `vectors/found/`).

The run these figures come from (logged as "ex stress"):

    cd packages/user/Ex/stress
    ./target/aarch64-apple-darwin/release/ex-stress run --steps 14000000 --go-on

14 strategies, 1,000,000 steps each: 14,000,812 actions in 437.5 seconds, one thread. No model
invariant broke and no guard of the service (`fault:`) fired in any of them. Two strategies
broke their own bound (section 1).

Amounts are atoms. "At the price before" means: every row and order of the account, shares
counted as what leaving the pool pays, the base valued at the pool's price before the attack.

## 1. Findings on the correct model

Two strategies break their stated bound on the CORRECT model. Neither moves funds to an
attacker. Both are pinned as vectors in `vectors/found/`; `tests/stress.rs` fails when either
stops showing (its list `OPEN`), so a change of the rules is noticed.

### F1. Proceeds stay in PAID when the last order leaves an OPEN generation (`dust`)

- Bound: "when no order is left, every LEVEL row and every PAID row is zero". Broken 243 times
  in 8,645 worlds; up to 7 atoms left in a market's PAID row; LEVEL rows were always zero.
- Minimal trace: `vectors/found/found-dust-4.vec.json`, 5 steps. A market at 2,500; mallory
  rests an ask of 2,229,304 at (628, 2) = 2,512; carol walks the pool to under that price, then
  buys 1,660,328, of which the level sells 467,492 for 1,174,339,904 quote; mallory cancels and
  is paid her remaining base and `floor(s * acc)` of quote, one atom less than the level took in
  (`acc` is itself rounded down). The generation is still OPEN (it was never sold out), nobody
  is in it, and its `due` is 1. PAID(1) holds 1 quote atom and `unclaimed` is 1, so E4 and I3
  hold.
- Why: E5 sweeps what is left only "when the last order of a CLOSED generation goes". An open
  generation that empties by a cancel or a claim keeps its `due`. An order that joins it later
  starts at the generation's `acc`, so it can never claim that atom; it is swept only if that
  generation is later sold out and its then last order leaves.
- Size: at most one atom for each order that leaves with a claim. Nobody can take it. It is
  locked, not stolen.
- With it: the emptied generation's row stays stored (up to 37 generations with no order in one
  small world). The contract does not say when an emptied OPEN generation's row is removed.
- Not decided here. One reading that closes it: E5 also when the last order leaves an OPEN
  generation (`S` becomes 0): `due` to the pot of its token, `unclaimed` down by it, and the row
  gone or reset. The planted fault `DustKept` (E5 not done for a closed generation) is found by
  the same strategy in 278 steps, in the LEVEL rows.

### F2. A take of a few atoms prints any last price within its rounding (`tape`)

- Bound: "printing a price x away from the pool's costs at least the fee on the volume that
  walks the pool there". Broken in 48,452 of 73,197 worlds.
- Minimal trace: `vectors/found/found-tape-1.vec.json`, 2 steps. A pool of 713,000,000 base and
  713,000,000 quote (price 1.0000), fee 0.3%. `take(buy, 1)` pays 2 quote and 1 of fee for 1 base
  atom, and `traded` says `base 1, quote 2`: a last price of 2.0000, 100% over the pool's.
  Selling the atom back, the print cost 5 atoms. Walking the pool to 1.05 and back costs
  209,130; the fee on that volume is 101,857.
- Why: every leg is rounded against the taker by up to an atom, and `traded` carries the rounded
  amounts. Measured over all worlds: a take of at most 64 base atoms prints up to 2.0 times the
  pool's price; the print is never off by more than 2 quote atoms on the trade (its price over
  the pool's, times the quote it traded). So the error falls with the size of the trade: it is
  large for takes of a few atoms, and wherever one base atom is worth few quote atoms.
- Who is touched: nothing on chain reads `last`. The index service's last trade, the candles'
  open, high, low and close and the day's high and low are built from `traded` (event 3), so one
  dust take in a candle can set its high or its close. No funds move.
- Not decided here. Possible: the index service leaves trades under the market's minimum order
  (N5) out of last and of the candles' prices, and still counts their volume; or a minimum size
  for a take. The tape itself is right: `traded` says exactly what moved (the same strategy
  checks it on 12 takes a world, and finds the planted `TradedQuoteWithFee` in 14 steps).

## 2. Bounds that were wrong as first written, and what replaced them

The first run of every strategy on the correct model reported six more breaks. Each was read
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

One million steps each. A "world" is a fresh small market; the model's invariants are checked
after every action.

| strategy | tries | bound | measured on the correct model |
|---|---|---|---|
| `first-entrant` | swell a share on a new market, and on a market whose base is a share token, by self-trades, entries and gifts to the pool's row | a second entrant who leaves at once gets back what was paid in, less at most 4 atoms a token, never more; a gift is refused | 26,059 entries followed; at most 2 atoms a token lost; 1,749 entries refused (`too few shares`), nothing taken |
| `rounding` | gain by many minimum takes, places, cancels, claims, entries, exits, and takes of 1 to 5 atoms out of a level | flat in base, never more quote; a level pays base x price rounded against the taker | 788,532 accepted attacker actions in flat episodes; never a gain (best episode: 6 atoms lost); the cheapest episode lost 36,842 quote atoms per 100,000 actions; 38,783 takes answered by a level alone, all rounded against the taker |
| `sandwich` | trade before and after a victim's single-token entry or large take | section 2, items 1 and 2 | 223,475 sandwiches went through, 238 were refused by the victim's bound with nothing of his moved; take: 0.892 of the slack; entry: 1.011 of the victim's loss; the attacker got to `atLeast` exactly (0 ppm over) |
| `capping` | minimum orders on the next `max_levels` grid positions and up to 3 more | accepted; at most `max_levels` levels; exactly the result moves; no dearer than the pool alone but for rounding | the victim's first take filled as little as 0.08% of his order; he needed at most 5 takes; at most 35 attacker orders per extra take; where the pool can serve the base the attacker ended at most 33 atoms ahead; the victim's funds moved by exactly the results |
| `queue-jump` | take an earlier order's fills by placing later | pro rata at the same price, joining lowers nobody; ahead costs a grid step | 54,199 joins, 43,622 jumps; a step ahead gives up 0.42 to 6.5 times the fee in price (a step is 0.1% to 0.2%; the fees tried are 0.03% to 0.3%) |
| `claim-race` | claims and cancels between fills, repeated claims, claims after the close | a repeated claim pays nothing; an order is paid at most its base sold at the level's price plus an atom a take | never paid twice; at most 17 atoms over (one a take); up to 5 atoms left in PAID (F1) |
| `cancel-all` | more than the bound, or other amounts | min(32, open orders); with no fills every atom back; 96 transfers, 67 events | at most 68 transfers and 66 events |
| `fee-evasion` | trade through entry and exit, or hold the pool during one's own take | entry and exit gives up at least what a take of the base it sold gives up; holding f of the pool the trader still loses (1 - f) of his fee | the round trip never got more quote than the take and gave up at least 2 base atoms more; (loss / fee) / (1 - f) was never under 1.00008 |
| `tape` | move the last price cheaply | F2 | walking the pool costs at least 2.01 times the fee on the volume; a dust print costs a few atoms (F2) |
| `exhaustion` | make others' actions write without bound | take L + 3 transfers, entry and placing L + 4; events L + 6; 6 new stored rows an action | most seen: take L + 3 transfers and L + 4 events; entry L + 4 and L + 5; placing L + 3 and L + 4; cancelAll 61 and 49 over L; rows written by one take L + 14, by an entry L + 15; an attacker action adds at most 3 stored rows; a victim's take, entry or placing never wrote more generations than `max_levels` |
| `dust` | leave dust in rows | F1 | LEVEL rows always zero; PAID: F1 |
| `precision` | precision 0 and 8, one token near the u64 maximum, orders of 2^62 joined after deep fills | no invariant breaks; no small honest take answers `overflow`; an order takes back what it rested | products of up to 142 bits were needed and held; nothing broke |
| `stacked` | markets on share tokens two deep, against a twin on plain tokens | the same results, refusals and amounts | 3,505 worlds, no difference |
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
| `Product128` | `precision` | 339 | 1 | bound | an order that rested 4610436018375309361 (4610436018375309361 atoms in its level) can take back 11123425455... |
| `MinPoolIgnored` | `precision` | 1,002 | 1 | bound | Take { market: 1, mode: 0, side: 0, amount: 100000000, worst_price: Ratio { quote: 18446744073709551615, ba... |
| `ShareTokenSpecial` | `stacked` | 4 | 1 | bound | alice CreateMarket { base: 3, quote: 2, base_amount: 1460224, quote_amount: 528018421, fee_ppm: 3000 }: on ... |
| `UnclaimedNotLoweredAtE5` | `omniscient` | 42 | 1 | guard | step 41: alarm `fault: paid` |
| `DueNotGrown` | `omniscient` | 42 | 1 | guard | step 41: alarm `fault: due` |
| `BurnSkipped` | `omniscient` | 40 | 1 | invariant | step 39: I5: market 1: supply of the share token is not T |

Left to the vectors: `FeeToReserve` (the fee in a reserve instead of the pot moves no funds
between accounts and breaks no invariant; the vectors' exact figures catch it).

## 6. Throughput

One thread, release build, this machine, the model alone. Steps are the actions recorded in a
trace; `sandwich`, `tape` and `omniscient` also try many actions on copies of the state, which
are not counted.

| strategy | steps | accepted | worlds | seconds | steps a second |
|---|---|---|---|---|---|
| `first-entrant` | 1,000,052 | 921,713 | 27,808 | 10.0 | 100,109 |
| `rounding` | 1,000,121 | 887,326 | 4,356 | 18.4 | 54,345 |
| `sandwich` | 1,000,004 | 998,345 | 223,744 | 109.7 | 9,117 |
| `capping` | 1,000,013 | 1,000,009 | 38,352 | 18.5 | 53,917 |
| `queue-jump` | 1,000,000 | 779,071 | 173,794 | 9.0 | 111,066 |
| `claim-race` | 1,000,024 | 608,461 | 19,096 | 7.0 | 142,000 |
| `cancel-all` | 1,000,042 | 978,148 | 21,894 | 33.9 | 29,466 |
| `fee-evasion` | 1,000,000 | 997,966 | 286,899 | 14.8 | 67,441 |
| `tape` | 1,000,013 | 921,171 | 73,197 | 73.0 | 13,704 |
| `exhaustion` | 1,000,127 | 959,550 | 5,634 | 32.3 | 30,971 |
| `dust` | 1,000,130 | 900,891 | 8,645 | 16.5 | 60,668 |
| `precision` | 1,000,135 | 748,569 | 5,908 | 22.5 | 44,539 |
| `stacked` | 1,000,064 | 475,112 | 3,505 | 13.1 | 76,588 |
| `omniscient` | 1,000,087 | 958,166 | 4,403 | 55.6 | 17,983 |
| all | 14,000,812 | | | 437.5 | 32,002 |

## 7. What was not done

- The Rust service was not played. Its driver can replay `vectors/found/*.vec.json` and any
  export (`ex-stress export <strategy> <seed> <steps> <dir>`: one vector a world, rule
  `stress`).
- No strategy plays two unrelated markets that share a token against each other; the worlds are
  one market, or a stack of three.
- The time of a victim's take against the number of rows (`adv-rows`) is a measurement for a
  chain, not for the model.
- The examples of planted faults that contract list (10) names for the family `events` (a closed
  generation's event carrying what is left instead of the frozen figures; events out of the
  fixed order) are not planted in the model yet.
