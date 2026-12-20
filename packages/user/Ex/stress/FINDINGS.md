# Stress driver against malicious traders: findings

Package G, 2026-12-18; run again on 2026-12-20 with N6 as the owner ruled it on 19 Dec: the
least pool is ONE ATOM of each token (before: one whole base token, or 2,048 atoms if that is
more, and 2,048 quote atoms); once more the same day on the arithmetic of point 6 (the fee
inside what is handed over; the pool priced from the product it keeps; the hand-over to an order
on that product; a sell's pool leg ending at the pool's last quote atom); again on
point 6's third item (an order alone in its generation is paid ALL the generation is due, and
nothing of proceeds is swept to the pot); on point 6's first addition (a sell
that takes a bid WHOLE is paid all the quote it holds, for the base that buys it rounded up);
and a last time with point 6's second addition in the model (the least take), every world
playing with that figure at ONE ATOM, which is the run the figures below are of. Engine: the model (`packages/user/Ex/model`, contract lists (13)
and (14)). The Rust service was not played here: its driver replays the same traces (`ex-stress
export`, and the files of `vectors/found/`).

The run these figures come from (logged as "ex stress"):

    cd packages/user/Ex/stress
    ./target/aarch64-apple-darwin/release/ex-stress run --steps 15000000 --go-on

15 strategies, 1,000,000 steps each: 15,000,990 actions in 380.2 seconds, one thread. No model
invariant broke and no guard of the service (`fault:`) fired in any of them. ONE strategy breaks
its own bound: `tape` (F3 below: `px` closes F2, and leaves one cheap far print, at a pool of a
few base atoms).

What the ruling changed here: three strategies now also play pools of a few atoms
(`first-entrant`: two markets in three are created with 1 to 3 base atoms, two in three with
1 to 2,047 quote atoms; `tape`:
one world in four has a pool of 1, 2, 4, 21, 151 or 1,001 base atoms; `precision`: pools from
one atom of each token). No bound of any strategy was loosened. F3 was found at a pool standing
at its old floor; it is now found at a pool of one base atom, and at pools of up to 151.

What point 6 changed here: no strategy and no bound. Every strategy still holds its bound but
`tape` (F3, as before). The new arithmetic's own invariants are checked after every action (the
kept product moves only where the shares do; `X * Y` is never under it; its root per share
never falls). Two of the new planted faults are found through them and one by `stacked`
(section 5); the other four move figures and break no invariant and no bound, and are held by
the vectors (section 5, "Left to the vectors").

What point 6's third item changed here (2026-12-20). The order that is alone in its generation
is paid all the generation is due, at every claim and at its cancel, so the last order of a
generation leaves nothing of `due` behind and E5 sweeps `R` alone. No strategy's bound was
loosened and none broke but `tape` (F3). What moved:

- `claim-race`: the attacker was paid at most 22 atoms over her base sold at the level's price
  (it was 15). The bound allows one atom a take, for the takers' payments rounded up; within it
  she is now also paid what the earlier payments out of her generation rounded away, when hers
  is the order left last (under one atom a payment, hers or another maker's). Before, those
  atoms went to the pot. Nobody is paid less than before: each payment of an order that shares
  its generation is still its part rounded down.
- `cancel-all`: at most 50 transfers and 64 events (68 and 65): the sweeps out of PAID are gone,
  and with them the pool's event of a `cancelAll` that swept nothing but proceeds. `exhaustion`:
  `cancelAll` 41 transfers over L (61).
- `dust`: still nothing left anywhere in 8,645 worlds. Its planted fault `OpenDustKept` (E5 not
  done for an open generation) now leaves a generation's ROW behind and no atom: the last order
  of an open generation takes all of its `R` and all of its `due`.
- F1 below was closed by sweeping the atom of an emptied open generation PAID -> POOL. That atom
  is now paid to the order that leaves last; the vector `claim-open-generation-swept` holds it.
- The planted fault `UnclaimedNotLoweredAtE5` is gone (nothing of `due` reaches E5). New:
  `LastClaimLeavesDue` (the order alone paid by its shares), found by `dust`: the last claim of
  a generation is refused `fault: due`, so orders cannot be cancelled.
- "A maker cannot use the sweep against others" (below) now reads: the order left last in a
  generation collects what the others' payments rounded away, under one atom a payment made out
  of that generation; each of those payments costs its sender more than an atom to make.

What point 6's first addition, (a), changed here (2026-12-20). A sell that takes a bid WHOLE
is paid all the quote the bid holds and hands over the base that buys it at the bid's price,
rounded UP (the tested model's rule). Before, the base was rounded down and the quote atoms
left over went back to the makers. No model invariant broke. ONE bound had to be restated,
`capping` (section 2, item 3). What moved:

- `capping`. A seller who takes a bid whole hands over under one base atom more than the quote
  he gets is worth at the bid's price, and that atom goes to the bid's makers. Before, a level
  rounded one QUOTE atom against him. With the attacker's least bids on every level in front
  of a market sell, the seller got up to 2,613 quote atoms less than from the pool alone for
  the same base, at 32 levels (it was 99): one base atom a level at the best bid's price,
  never more. The attacker who placed the bids ended at most 2,848 quote atoms ahead after
  claiming and cancelling everything (it was 33): the base atoms the seller handed over, one a
  bid. The first run on (a) broke the bound as it stood 3,093 times, each time by this (its
  trace: bids for 13 base atoms, each one that was taken whole taking 14). The bound now
  allows one base atom a level taken, at the best bid's price, on top of the legs' rounding,
  and nothing more: the planted fault `BidWholeOneMore` (one atom more than that) is found
  through it in 42 steps.
  The size does not grow with the bid, so it weighs most on a LEAST bid (13 base atoms at a
  precision of 4 take 14), and on a base token with no decimals the atom is a whole token
  (`model/CONTRACT-NOTES.md`, (a), "How much that is"). Not decided here.
- `dust`, `two-markets`. A bid taken whole leaves no atom behind, so a sell that goes THROUGH
  a bid no longer leaves the level dust; only a sell that stops one atom short of taking it
  whole does. `dust` and the random actions the other strategies share now send that sell
  (`one_under`). Without it the planted faults `DustKept` and `SweepToFirstMarket` were not
  found in 200,000 steps; with it they are (9 and 3,968 steps).
- `cancel-all`: at most 38 transfers (50): a bid filled whole has no quote left to send back.
  `exhaustion`: `cancelAll` 30 transfers and 57 events over L (41 and 59). Its figures for the
  rows one action writes (a take L + 6, an entry L + 7) replace L + 14 and L + 15, which had
  stood in section 3 since the first writing; which change lowered them was not looked up.
- `rounding`: 27,348 takes answered by a level alone (39,035), every one rounded against the
  taker; the cheapest flat episode lost 16,667 quote atoms per 100,000 actions (12,245).
- Two planted faults are new: `BidWholeByFloor` (the rule before), found by `stacked`, which
  plays its twin on the correct model, and `BidWholeOneMore`, found by `capping`.

What point 6's second addition, (b), changed here (2026-12-20). A market order that would hand
over fewer atoms than the configuration's least (10,000 on a fresh service, never more than one
whole token) is refused with `order too small`.

- Every world sets the figure to ONE ATOM (`World::new`: `"min_take": "1"`), the least the
  configuration can say: every take that trades goes through, so each bound is held where the
  smallest takes are let in. The strategies, their seeds and their bounds are untouched, and the
  run is the run before, action for action: the same 15,000,990 actions, the same number
  accepted and the same worlds in every strategy, the same 36 planted faults found at the same
  steps; the measures this file states were looked for in the run's output and are there.
- THE LEAST TAKE ITSELF WAS NOT PLAYED: no strategy runs at the default or at another figure, and
  the model's six planted faults of the least take are not in this driver's list (at a figure of
  one atom none of them shows). They are held by the vectors of the family `take-least`.
- F3 stands as it was. Its trace is on tokens with no decimals, where the least is one atom
  whatever the figure (one whole token), so it is the same at the default. On tokens with
  decimals, at the default, F3's take of one base atom would be refused; whether the far print
  is still cheap there was not measured.

History: the first run (14 strategies, list (11)) found F1 and F2, which became list (12). The
second (list (12)) showed F2 narrowed and still open, which became list (13): the printed price
is the price REACHED (`px`), in the form of list (14). This file says what each run found.

Amounts are atoms. "At the price before" means: every row and order of the account, shares
counted as what leaving the pool pays, the base valued at the pool's price before the attack.

## 1. Findings

None of the three findings moved funds to an attacker.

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

### F2. A small take prints a last price far from the pool's (`tape`): CLOSED by list (13)

- At list (11): a pool at 1.0000, fee 0.3%; `take(buy, 1)` pays 2 quote and 1 of fee for 1 base
  atom and `traded` says base 1, quote 2: a last price of 2.0000 for a few atoms. At list (12)
  (trades under the N5 minimum did not print): a take of exactly the minimum, 20 atoms, paid 21
  and printed 1.0500; with base precision 0 the minimum is one atom and nothing had changed.
- List (13): `traded` carries `px`, the price reached by the final fill (the pool's price after
  the trade, or the grid price of the level filled last), and every trade sets `last` from it.
  The N5 rule of list (12) is withdrawn. Vectors `events-px-small-take` (the same pool: takes
  of 1, 20 and 100,000 atoms print the pool's price after them) and `events-px-level-fill`.
- On the model at lists (13), (14), 75,068 worlds: a take of 1 to 64 atoms or of half to four
  minimum orders never printed a price that differs from the pool's price right after it (the
  largest ratio seen is 1 to six digits), and none printed the target for less than the walk.
  Walking the pool to the target and back costs at least 2.005 times the fee on the volume
  walked. The old rule (`px` from the trade's quote / base) is the planted fault
  `LastFromAmounts`, found in 21 steps.

### F3. One's own far level prints far from a pool of a few base atoms (`tape`): OPEN

- Bound, as restated for list (13): "moving `last` by d costs at least what moving the pool /
  filling the levels to d costs". Checked as: a print is never more than 1% from where it
  leaves the pool, and never cheaper than moving the pool to that price.
- It broke 11,875 times in 75,097 worlds, all of them worlds whose pool holds at most 151 base
  atoms: 4,527 times at a pool of ONE base atom, 4,447 at a pool of 2 or 4, 2,901 at a pool of
  21 or 151, never at a pool of 1,001. In the usual worlds (pools of 1,000,000 atoms and more)
  it never broke: of 86,485 prints at one's own level the cheapest cost 1.005 times what moving
  the pool there costs.
- Why, at a pool of one base atom: a buy takes from the pool all but its last atom (N6: the
  last atom has no price). Such a pool sells nothing, so the take goes straight on to the asks,
  and the first ask is the attacker's own, wherever she put it. `px` is that level's grid
  price, as list (13) says; the pool has not moved.
- Why, at a pool of a few atoms: its price moves in jumps, one for each atom bought (from X
  atoms to X - 1 the price rises by (X / (X - 1))^2: 4 times at 2 atoms, 10% at 21, 1.3% at
  151, 0.2% at 1,001). A level that stands inside a jump is filled while the pool stays under
  it. Seen: a pool of 21 bought down to 6 atoms (12.25 times its first price) and then a level
  at 16 times: the print stands 1.306 over the pool. A pool of 2 atoms and a level at 16 times:
  the pool goes to 1 atom (4 times), the print stands 4 over it.
- Minimal trace: `vectors/found/found-tape-1.vec.json`, 3 steps. Precisions 0 and 0, fee 0.03%.
  alice creates the market with 1 base atom and 4,096 quote (a price of 4,096); mallet rests an
  ask of ONE atom at 4,416 (m 552, x 3); mallory buys 1 with that worst price: nothing from the
  pool, one from mallet's level for 4,416 and a fee of 2. `traded` says px 4,416 (m 2315255808,
  x -19), +7.8% over the pool, which still stands at 1 : 4,096. Cost to the two together: the 2
  quote atoms of fee. No buy of any size moves that pool.
- How far: the level may stand anywhere above. Tried up to 2,048 grid steps over the pool: a
  print at 16 times the pool's price, for as little as 2 quote atoms at a pool of one base atom
  and for 1 at a pool of 2 to 151.
- The mirror, a sell into one's own far bid when the pool holds a few QUOTE atoms, was not
  played. Since point 6 a sell's pool leg ends where the pool is down to its last quote atom,
  as a buy's ends at the last base atom: a pool of one quote atom takes nothing and the take
  goes on to the bids. I expect the same; it is not measured.
- Is it "really filling a level"? Yes: the attacker sells to herself at her own price and pays
  the fee on a minimum order. At such a pool the orders are all the market there is (section 4,
  "a pool of one base atom sells nothing"), and anyone else's ask under hers would be filled
  first. But the pool's price and `last` then disagree by any factor for a few atoms.
- Who can make such a pool: anybody, by creating a market with one base atom; and the holder of
  every share, by leaving with all but one (rule 5 keeps the last share in). Before the ruling
  only the second way existed, and it left one whole base token.
- Who is touched: `last`, `prevClose` and the candles of the index service. Nothing on chain
  reads them. No funds move. A pool of a few atoms is not a market anybody trades in; the
  print matters where a view lists markets by last price or day's change.
- Not decided here, not tuned. Ways it could be closed, each with its cost: (1) a level fill
  prints only when the pool stands within the grid step under that level (the pool was really
  walked there), else the trade is on the tape without setting `last`: one compare, and a
  market whose pool is a few atoms has no last price from its levels until the pool is filled
  again; (2) the views show the pool's price as THE price and `last` only on the tape;
  (3) leave it: say that a pool of a few atoms is an empty pool and list no day's change for
  it.

### What list (12) opened, and what list (13) did about it

Asked by the coordinator at list (12): generation numbers, and a claim racing the sweep. List
(13) answered the first and the fourth point below: numbers now come from ONE counter in the
market's row (no row per emptied level, planted fault `GenerationPerLevel`), and a swept CLOSED
generation sends its one `levelChanged` (R 0, S 0, open false; planted fault
`SweptClosedSilent`). The points are kept as they were written at list (12).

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
  reached and was left as it was. (Since point 6, 3: three transfers, one sweep; `cancelAll` up
  to 96 by the rules; measured 50.) The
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
   Restated again for point 6, (a): a seller who takes a bid whole hands over under one base
   atom more than the quote he gets is worth, so for a sell the bound adds one base atom a
   level taken, at the best bid's price (rounded up to a quote atom). Measured: 2,613 quote
   atoms over with 32 levels, at most ONE base atom a level by that measure. The bound is
   weaker than before by exactly the rule; a planted fault that takes one atom more is found.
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

One million steps each, on the model at lists (13), (14) with N6 at one atom and the arithmetic of point 6. A "world" is a fresh small market; the model's invariants are checked
after every action. An action sends two events fewer than at the first writing (`balanceChanged`
is gone since); the strategies' own event bounds (67 for `cancelAll`, L + 6 for the others) are as
first written and are no longer reached.

| strategy | tries | bound | measured on the correct model |
|---|---|---|---|
| `first-entrant` | swell a share on a new market of any size down to one atom of each token, and on a market whose base is a share token, by self-trades, entries and gifts to the pool's row | a second entrant who leaves at once gets back what was paid in, less at most 4 atoms a token, never more; a gift is refused | 27,914 markets, 21,920 entries followed; at most 2 atoms a token lost; 5,994 entries refused, nothing taken |
| `rounding` | gain by many minimum takes, places, cancels, claims, entries, exits, and takes of 1 to 5 atoms out of a level | flat in base, never more quote; a level pays base x price rounded against the taker | 797,602 accepted attacker actions in flat episodes; never a gain (best episode: 4 atoms lost); the cheapest episode lost 16,667 quote atoms per 100,000 actions; 27,348 takes answered by a level alone, all rounded against the taker |
| `sandwich` | trade before and after a victim's single-token entry or large take | section 2, items 1 and 2 | 222,180 sandwiches went through, 503 were refused by the victim's bound with nothing of his moved; take: 0.892 of the slack; entry: 1.012 of the victim's loss; the attacker got to `atLeast` exactly (0 ppm over) |
| `capping` | minimum orders on the next `max_levels` grid positions and up to 3 more | accepted; at most `max_levels` levels; exactly the result moves; no dearer than the pool alone but for rounding (an atom a leg for what is paid and for its fee; a sell: and under one base atom a bid taken whole) | the victim's first take filled as little as 0.08% of his order; he needed at most 5 takes; at most 35 attacker orders per extra take; a market sell got at most 2,613 quote atoms less than from the pool alone (32 levels: one base atom a level); where the pool can serve the base the attacker ended at most 2,848 quote atoms ahead (the base atoms her bids took over their price); the victim's funds moved by exactly the results |
| `queue-jump` | take an earlier order's fills by placing later | pro rata at the same price, joining lowers nobody; ahead costs a grid step | 54,181 joins, 43,615 jumps; a step ahead gives up 0.42 to 6.5 times the fee in price (a step is 0.1% to 0.2%; the fees tried are 0.03% to 0.3%) |
| `claim-race` | claims and cancels between fills, repeated claims, claims after the close | a repeated claim pays nothing; an order is paid at most its base sold at the level's price plus an atom a take | never paid twice; at most 22 atoms over (within one a take; the order left last is also paid what earlier payments rounded away); nothing left in PAID |
| `cancel-all` | more than the bound, or other amounts | min(32, open orders); with no fills every atom back; 96 transfers, 67 events | at most 38 transfers and 64 events (by the rules 2 x 32 events and one more of the pool where a closed level's rest is swept) |
| `fee-evasion` | trade through entry and exit, or hold the pool during one's own take | entry and exit gives up at least what a take of the base it sold gives up; holding f of the pool the trader still loses (1 - f) of his fee | the round trip never got more quote than the take and gave up at least 2 base atoms more; (loss / fee) / (1 - f) was never under 1.00006 |
| `tape` | move the last price cheaply: small takes, the walk, one's own far level, at usual pools and at pools of 1 to 1,001 base atoms | moving `last` by d costs at least what moving the pool / filling the levels to d costs: a print is never over 1% from where it leaves the pool, never cheaper than the walk there; the walk costs at least the fee on its volume | small takes print the pool's price after them (ratio 1); the walk costs at least 2.005 times the fee on its volume; at usual pools one's own level costs at least 1.005 times moving the pool; at a pool of one base atom one's own level printed up to 16 times the pool's price for 2 atoms, at a pool of 2 to 151 up to 4 times for 1 atom (F3, open; 11,875 breaks) |
| `exhaustion` | make others' actions write without bound | take L + 3 transfers, entry and placing L + 4; events L + 6; 6 new stored rows an action | most seen: take L + 3 transfers and L + 2 events; entry L + 4 and L + 2; placing L + 3 and L + 2; cancelAll 30 and 57 over L; rows written by one take L + 6, by an entry L + 7; an attacker action adds at most 3 stored rows; a victim's take, entry or placing never wrote more generations than `max_levels` |
| `dust` | leave dust in rows or generations stored | when no order is left every LEVEL and PAID row is zero and no generation is stored | all zero in 8,682 worlds |
| `precision` | precision 0 and 8, one token near the u64 maximum, pools from one atom of each token, orders of 2^62 joined after deep fills | no invariant breaks; no honest take of one unit (or of half a smaller pool) answers `overflow`; an order takes back what it rested | 6,011 worlds; products of up to 141 bits were needed and held; nothing broke |
| `stacked` | markets on share tokens two deep, against a twin on plain tokens | the same results, refusals and amounts | 3,463 worlds, no difference |
| `two-markets` | play two unrelated markets that share a token (as quote of both, as base of both, or as quote of one and base of the other) against each other | an action on one market changes no figure, level, order or row of the other; among passive users the attacker never ends with more of one token and no less of the others | 5,318 worlds, 869,441 accepted actions: no action reached the other market, no gain |
| `omniscient` | try 8 candidate actions on a copy of the state, play the best, among random honest traders | no invariant breaks, no alarm | none broke; the attacker won what random traders with no worst price gave away |

## 4. Observations that are not breaks

- **No time priority in a level.** Orders at one price are filled pro rata by what each could
  take back: a later order k times the size of the earlier takes k / (k + 1) of the next fill.
  This is the pooled level of the rules; a maker who wants to be first pays a grid step.
- **A pool of one base atom sells nothing.** A buy takes from a pool all but its last atom
  (N6), so a market whose pool holds exactly one base atom refuses every buy from the pool.
  The orders are then all there is: a market buy with no worst price pays the asks as they
  stand and the rest of the order is answered `nothing done`. Bounded by the victim's
  `worstPrice`, if he sets one. (At the first writing the same was seen at a pool standing at
  its old floor of one whole base token: the victim paid the attacker's asks up to 0.79% over
  the pool's price.) Since list (13) the same fact lets one's own ask print `last` (F3).
- **A buy of all a pool sells, with no worst price, is refused, not filled.** All but the last
  atom of a pool of X : Y costs Y x (X - 1): past 2^64 that is `overflow`, and where the buyer
  cannot pay it, `insufficient funds`. Nothing moves. Before the ruling a whole base token
  stayed behind and such a buy cost at most Y x (X - 10^bp) / 10^bp. The planted fault
  `MinPoolIgnored` was found by `precision` through this refusal; it is now found through
  I6: with the last atom given away `X * Y` is under the product the pool keeps.
- **A pool can stand under the grid's lowest price.** With under 512 quote atoms and over
  2^55 times as many base atoms no grid price is as low as the pool's. No rule turns the
  pool's price into a grid price: `px` is told as it is. Such a pool can be CREATED so. It is
  no longer reached by selling into a small pool: since point 6 a sell's pool leg ends at the
  pool's last quote atom, where the base reserve equals the kept product, so a pool is never
  cheaper than one quote atom for as many base atoms as its product. The model's own stream
  over the least pools (`model/tests/fuzz.rs`) played 248 steps at pools under the grid before
  that; it now plays none, and the test holds it there (and at 100 or more with that end of the
  leg planted away, every invariant kept).
- **A holder of the pool gets his own fee back in proportion.** With 98% of the pool the trader
  paid 2% of his take's fee. No more than his share comes back.
- **No limit on an account's open orders.** `vectors/README.md` (`adv-rows`) speaks of 256 open
  orders an account; no rule of `actions.md` bounds them. The attacker held 64 here and can hold
  as many as her funds allow; each is a stored row of hers, and others' actions stay within
  `max_levels`.
- **`cancelAll` reaches its event count by the rules:** 65 (32 orders, each with its `orderChanged` and its
  generation's `levelChanged`, one `poolChanged`; 67 at the first writing, with two `balanceChanged`). List (13) (iii) does not
  raise the bound: a swept closed generation now sends the one event an open one already sent.

## 5. Planted faults: fault, strategy, steps to find

`ex-stress faults`. Each strategy plays a model with ONE fault, seed after seed from 1, first
with the model's invariants off, so that its own bound has to catch it. "bound": the strategy's
own bound. "guard": the service's own refusal `fault: ...` fired, which the strategy reports as
an alarm. "invariant": the strategy reached the state, and only a model invariant said so.
`tests/stress.rs` asserts every row, and that every strategy has one.

| fault | strategy | steps | seed | caught by | what the strategy said |
|---|---|---|---|---|---|
| `MintBeforeFee` | `first-entrant` | 140 | 1 | bound | the second entrant paid in 33763 and took out 34753 of token 1 |
| `EnterRoundsDown` | `first-entrant` | 140 | 1 | invariant | step 8: share value: market 1: sqrt(k) per share fell |
| `PoolSellRoundsUp` | `rounding` | 131 | 1 | invariant | step 8: I6: market 1: X*Y is under the kept product |
| `PoolBuyRoundsDown` | `rounding` | 131 | 1 | invariant | step 14: I6: market 1: X*Y is under the kept product |
| `TakeSellRoundsUp` | `rounding` | 3,801 | 1 | bound | a level at Price { m: 799, x: -3 } traded 5 base for 500 quote: rounded for the taker (499 down, 500 up) |
| `TakeBuyRoundsDown` | `rounding` | 131 | 1 | bound | a level at Price { m: 513, x: -9 } traded 5 base for 5 quote: rounded for the taker (5 down, 6 up) |
| `ExitRoundsUp` | `rounding` | 21,452 | 5 | bound | the attacker ends with her base and 2136 more quote atoms after 36 accepted actions |
| `EnterAtLeastIgnored` | `sandwich` | 9 | 1 | bound | the victim asked for at least 3521819 shares and got 1762791 |
| `BoundByDivision` | `sandwich` | 26 | 1 | bound | the victim's take traded 271960557 base for 291720346 quote, past its worst price 288577108/271960557 |
| `LevelLimitOffByOne` | `capping` | 31 | 1 | bound | the take crossed 9 levels with max_levels = 8 |
| `JoinRoundsUp` | `queue-jump` | 43,472 | 9 | bound | the attacker's order of 103206060 lowered bob's (remaining, claimable) from (17650740, Some(17680625736)) ... |
| `CancelPaysTwice` | `claim-race` | 72 | 1 | bound | order 2 was claimed or cancelled after it was gone |
| `DueNotReduced` | `claim-race` | 78 | 1 | bound | step 72: alarm `fault: due` |
| `ClaimFromOtherDue` | `claim-race` | 78 | 1 | bound | step 72: alarm `fault: due` |
| `CancelAllBoundOff` | `cancel-all` | 53 | 1 | bound | cancelAll with 46 open orders answered 33 and removed 33 |
| `CancelKeepsR` | `cancel-all` | 53 | 1 | bound | cancelAll with 46 open orders was refused `insufficient funds` |
| `MintBeforeFee` | `fee-evasion` | 30 | 1 | bound | entering and leaving gave up 1937252 base for 1903036 quote; a take of the 1935345 it sold gives up 193728... |
| `PotLeftOut` | `first-entrant` | 140 | 1 | bound | the second entrant paid in 9086 and got back 5629 of token 1: 3457 atoms lost |
| `TakeFeeNotTaken` | `tape` | 13 | 1 | bound | walking the pool to print a last price of 1.0100 from 1.0000 cost 0; the fee on that volume is 306702 |
| `TradedQuoteWithFee` | `tape` | 13 | 1 | bound | the tape says Some((1743169138, 1795560753, 1795561)); 1743169138 base was traded for 1793765192 quote wit... |
| `LevelLimitOffByOne` | `exhaustion` | 64 | 1 | bound | take with max_levels = 2 made 6 transfers and 5 events (at most 5 and 8) |
| `DustKept` | `dust` | 9 | 1 | bound | 1 atoms are left in LEVEL rows after every order was cancelled |
| `OpenDustKept` | `dust` | 398 | 1 | bound | 27 generations are still stored after every order was cancelled and claimed |
| `LastFromAmounts` | `tape` | 21 | 1 | bound | a take of 1 base atoms set the last price to 2.000000 with the pool at 1.000000 before and 1.000000 after ... |
| `SweepToFirstMarket` | `two-markets` | 3,968 | 1 | bound | mallory CancelAll { market: 2 } on market 2 changed market 1 |
| `Product128` | `precision` | 957 | 1 | bound | an order that rested 1216265356725219314 (1216265356725219314 atoms in its level) can take back 3350721364... |
| `MinPoolIgnored` | `precision` | 834 | 1 | invariant | step 18: I6: market 1: X*Y is under the kept product |
| `ShareTokenSpecial` | `stacked` | 4 | 1 | bound | alice CreateMarket { base: 3, quote: 2, base_amount: 1460224, quote_amount: 528018421, fee_ppm: 3000 }: on... |
| `DueNotGrown` | `omniscient` | 63 | 1 | bound | step 62: alarm `fault: due` |
| `BurnSkipped` | `omniscient` | 33 | 1 | invariant | step 32: I5: market 1: supply of the share token is not T |
| `ProductNotSetAtEntry` | `first-entrant` | 52 | 1 | invariant | step 1: share value: market 1: sqrt(k) per share fell |
| `ProductNotSetAtExit` | `rounding` | 131 | 1 | invariant | step 39: I6: market 1: X*Y is under the kept product |
| `FreeLeg` | `stacked` | 2,793 | 1 | bound | bob Take { market: 2, mode: 0, side: 0, amount: 1, worst_price: Ratio { quote: 590, base: 32768 }, at_leas... |
| `LastClaimLeavesDue` | `dust` | 9 | 1 | bound | 1 orders could not be cancelled |
| `BidWholeByFloor` | `stacked` | 261 | 1 | bound | bob Take { market: 3, mode: 0, side: 1, amount: 1662, worst_price: Ratio { quote: 941, base: 512 }, at_lea... |
| `BidWholeOneMore` | `capping` | 42 | 1 | bound | with the attacker's orders the victim traded 1100845 base for 109946407 (+0 fee); from the pool alone it i... |

Left to the vectors: the two event faults of list (10), `ClosedEventNotFrozen` and
`EventsOutOfOrder` (family `events`: 1 and 37 vectors fail with them), the two of list (13),
`SweptClosedSilent` (17 vectors) and `GenerationPerLevel` (family `place`, 24 vectors), and `FeeToReserve` (the fee in a reserve instead of the pot moves no funds
between accounts and breaks no invariant; the vectors' exact figures catch it).

Of point 6's seven planted faults three are in the table (`ProductNotSetAtEntry`,
`ProductNotSetAtExit` by the invariants of the kept product; `FreeLeg` by `stacked`, which plays
its twin on the correct model and so sees any figure that differs: a leg that costs nothing
breaks no bound of its own, because `X * Y` stays at or over the kept product). Left to the
vectors and to the tested model's own answers (`vectors/tested`): `FeeOnTop`, `LegFromReserves`
and `HandOverOff` (each is another arithmetic, a little dearer or cheaper for the taker, that
keeps every invariant) and `SellPastLastAtom` (the seller hands the pool base it does not pay
for; tried against `rounding`, `omniscient`, `precision`, `fee-evasion`, `sandwich`,
`first-entrant`, `two-markets` and `stacked`, 200,000 steps each: no bound broke and no
invariant; `take-pool-minimum` and the model's count of pools under the grid hold it).

The two of point 6's first addition are both in the table: `BidWholeByFloor` (the rule before:
another arithmetic, a little cheaper for the seller, that keeps every invariant) by `stacked`
through its twin, and `BidWholeOneMore` by the bound of `capping` restated for it (section 2,
item 3).

## 6. Throughput

One thread, release build, this machine with other builds running beside it (the first run took 437.5 s for 14
strategies, the second 691.7 s for 15, the third 393.3 s, the fourth 439.8 s, the fifth 393.3 s, the sixth 382.2 s, the seventh 382.3 s; this is the eighth), the model alone. Steps are the actions recorded in a
trace; `sandwich`, `tape` and `omniscient` also try many actions on copies of the state, which
are not counted.

| strategy | steps | accepted | worlds | seconds | steps a second |
|---|---|---|---|---|---|
| `first-entrant` | 1,000,033 | 753,581 | 27,914 | 6.6 | 151,281 |
| `rounding` | 1,000,144 | 895,276 | 4,302 | 13.7 | 73,083 |
| `sandwich` | 1,000,000 | 998,280 | 222,683 | 80.4 | 12,436 |
| `capping` | 1,000,010 | 1,000,010 | 38,352 | 12.7 | 79,046 |
| `queue-jump` | 1,000,001 | 779,120 | 173,804 | 7.0 | 143,566 |
| `claim-race` | 1,000,065 | 608,554 | 19,095 | 4.6 | 219,169 |
| `cancel-all` | 1,000,042 | 978,148 | 21,894 | 25.7 | 38,933 |
| `fee-evasion` | 1,000,000 | 997,966 | 286,899 | 9.7 | 103,012 |
| `tape` | 1,000,011 | 939,741 | 75,097 | 93.2 | 10,735 |
| `exhaustion` | 1,000,127 | 959,554 | 5,634 | 17.3 | 57,735 |
| `dust` | 1,000,187 | 904,022 | 8,682 | 11.1 | 89,865 |
| `precision` | 1,000,015 | 629,146 | 6,011 | 16.6 | 60,418 |
| `stacked` | 1,000,089 | 475,924 | 3,463 | 10.7 | 93,449 |
| `two-markets` | 1,000,054 | 869,441 | 5,318 | 33.2 | 30,147 |
| `omniscient` | 1,000,212 | 959,402 | 4,432 | 37.8 | 26,427 |
| all | 15,000,990 | | | 380.3 | 39,445 |

## 7. What was not done

- The least take (point 6, (b)) was not played: every world has its figure at one atom (above).
- The Rust service was not played. Its driver can replay `vectors/found/*.vec.json` and any
  export (`ex-stress export <strategy> <seed> <steps> <dir>`: one vector a world, rule
  `stress`).
- The time of a victim's take against the number of rows (`adv-rows`) is a measurement for a
  chain, not for the model.
