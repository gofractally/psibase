# Test vectors: one set for the model, the Rust service and the C++ service

2026-12-18. A vector is data, not code. One set drives (1) the pure model, (2) the Rust service in
psitest, (3) the C++ service in psitest, and (4) the plugin's own arithmetic for previews. Each
driver reads the same files and reports the first difference. Rules are those of `../actions.md`
("rule 9", "E5", "N5" below); the Tokens side is `../tokens-contract.md`.

**Changes**
- 2026-12-25 (third): GROUPS OF BORROWERS A TOKEN, 16 AS A MARKET IS MADE AND 16 AT THE MOST
  (`../model/CONTRACT-NOTES.md`, the section of 25 Dec). `stepsMax` is 16 where it was 32, and
  rule 21 refuses `bad params` over 16. EVERY FILE THAT CARRIES THE PARAMETERS IS WRITTEN AGAIN,
  ONCE: 105 here and the 24 of `../tests/vectors-2`; 511 lines `"stepsMax": 32` are 16. Beyond
  those lines ONE FILE OF THIS FOLDER MOVED: `stage2/margin-loan-refusals` gained a step
  (`stepsMax` 17: `bad params`) and its next `setParams` sets 16, the most. Of the package's
  own, `part-cover-many-steps` moved in 95 places: its twenty-four borrowers stood on more
  steps than a token may now have; the last two join the group at step 504, and its note says
  what follows. Planted, of the family `margin`: `MgStepsNoTop` (`stepsMax` over the most is
  taken).
- 2026-12-25 (second): A FORCED COVER AND THE LEVEL LIMIT (`../model/CONTRACT-NOTES.md`, the
  section of 25 Dec). One purchase of a cover buys from at most `max_levels` levels of resting
  orders, a take's top; what is then still to buy comes from the pool alone, at the pool's
  price, and the orders further on stay resting. ONE FILE IS NEW, `stage2/cover-limit-rest-from-pool`
  (49 steps; rules CV2, CV4; `config.max_levels` 1): a whole cover of 1,001,036 base buys the
  80,732 left of an ask at 152 and the other 920,304 from the pool, past a second ask of 50,000
  at 152.25, which is not bought from (its maker's claim: `nothing done`). NO OTHER FILE MOVED:
  no vector had a cover past its limit. Planted, of the family `cover-limit`: `CvNoLevelLimit`
  (the purchase buys from every order on its way, as before) and `CvLimitStopsShort` (at the
  limit the purchase ends: the cover is not supplied).
- 2026-12-25: MARGIN TO THE WALLET IS TWO STEPS (`../model/CONTRACT-NOTES.md`, the section of
  25 Dec). The single action `withdrawMargin` is gone from the model and the service: a step
  that names it is `unknown action`. The way is `toSpot` and then the person's own
  `tokens.transfer` out of the spot row. THREE FILES MOVED: `place-margin-not-open` and
  `stage2/open-bits-closed-texts` lose the step (`toMargin` and `toSpot` answer
  `margin not open`); in `stage2/margin-sell-borrows` the step is `toSpot` and bob's own
  transfer, and every later step is a second later. A STAGE 2 DRIVER PLAYS A `tokens.transfer`
  STEP, as a stage 1 driver does: the person's own transfer, with no transfer and no event of
  `ex` (in a block of several steps it starts no block of its own). The planted fault
  `CaWithdrawUnhanded` went with the action.
- 2026-12-22 (fifth): THE MARKET'S FEE IS THE LEAST A POOL LEG PAYS (`../model/CONTRACT-NOTES.md`,
  the section of 22 Dec, 17:12; the owner that day: "a trade never pays less than the market's
  fee. Wherever the fee is under the cap this is the same as tested."). What a band charges is
  the larger of the market's fee and (fee plus surcharge, held to `surchargeCapPpm`). ONE FILE
  MOVED, `stage2/surcharge-fee-over-cap` (fee 50,000 ppm, cap 30,000): its buy away from the
  average pays 5,268,427 on top of 100,100,101 quote, the fee, where it paid the cap, 3,095,880;
  its sell back pays 26,316 base as before; a third step is new, 10,000,000 base more, far out,
  at the fee still (53,216,684 on 1,011,116,978). ONE FILE IS NEW, `stage2/surcharge-cap-under-fee`
  (5 steps; rules 9b, 21, P): the usual market with `surchargeCapPpm` set to 0: the same buy pays
  the fee, 100,201, where the tested figure alone charged nothing; far out 1,013,148 on
  1,012,134,480; the sell back 501 base. No other file moved: wherever the fee is at or under
  the cap every figure is the one it was. Planted, of the family `surcharge`: `FeeFloorOff` (the
  least taken out: these two files fail and no other) and `FeeFloorAtCap` (the cap where the fee
  must stand: a fee under the cap is raised to it; every file of the family fails, the nine
  that were there before with the two).
- 2026-12-22 (fourth): WHAT NO GROUP COUNTS GOES BACK TO HIS WALLET, ALSO AT THE FIGURE A COVER
  WROTE (`../model/CONTRACT-NOTES.md`, the section of 22 Dec, 11:30; the owner, 18 Dec: "margin
  to wallet is also allowed on same invariants"; in the tested design atoms that reach no
  level never left his wallet). A `toSpot` or `withdrawMargin`, in an action that borrows
  nothing and pays nothing back, of atoms that his margin row holds and his position does not
  count (what he put in under a step; what a payment back freed; what a claim brought): IT IS
  ACCEPTED in any amount up to all of them, in one move or in several, and HE STANDS AS HE
  STOOD. His hand-over is made first, as at every action of his; his event 10 says the same
  step, the same units and the same `ratio`, and less in his margin row; what is counted for
  him, his group's figure, its units and the atoms it keeps for roundings, and every other
  position are as before the move. Also where what his row still holds reaches a higher step:
  a move out files him on no other step (his other actions file him there, as before). ONE
  ATOM MORE, an atom his position counts, is judged as before (`collateral in use` at a
  figure a cover wrote). Before, every move out was `collateral in use` while he stood at a
  figure that covers had carried past the ladder's next step. A group whose figure is the
  ladder's own is filed as it was. ONE NEW FILE in `stage2/`, `cover-withdrawal-after-covers`
  (rules CV2, MG4); no other file moved. Two borrow on one step, two raises of the line cover
  the group in part; one of them puts 10,000 atoms into his margin row, moves 4,000 of them
  back out and then the other 6,000, all that his row holds uncounted (each accepted: the same
  step, units and `ratio`), then one atom more (refused `collateral in use`); a third raise
  covers the group, both of them still, in part again. Planted faults of the family
  `cover-withdrawal`: `OutOff` (a move out filed by the ladder whatever leaves: the first move
  out is refused), `OutCountedAtom` (one counted atom may leave: the last move is accepted).
- 2026-12-22 (third): A PAYMENT BACK IS ALWAYS ACCEPTED, AND SO ARE A CANCEL AND A CLAIM OF HIS
  OWN (`../model/CONTRACT-NOTES.md`, the section of 22 Dec, 10:00; the model is brought to the
  tested design, which accepts every payment back and leaves its member on his level with
  fewer units). The rule of the entry below read "a deposit of collateral"; it now reads AN
  ACTION OF HIS OWN THAT BORROWS NOTHING AND TAKES NOTHING OUT: collateral put in; a payment
  back by a `toMargin` of the token he owes, from one atom, or by a margin take that buys it;
  the `cancel` or `cancelAll` of his own margin order (what rested comes back and pays back);
  a `claim`. Where what his margin row then holds reaches a higher step of the ladder he is
  filed there, as before. Where it does not, HE STAYS ON THE GROUP HE STOOD ON, AT THE FIGURE
  THE COVER WROTE: with the units he had, exactly as his hand-over left him; with fewer, his
  event 10 says the same step, the units he has left and the same `ratio`, he is counted for
  exactly those units at that figure, and the collateral this frees lies in his margin row,
  his own, counted for nothing until it reaches a step. His group's units and count change by
  his change alone; no other position and nothing else of any group's record moves. Before,
  each of these was `under the maintenance margin` until it was large enough to reach the
  next step. ONLY WHERE HIS ROW HOLDS WHAT THE GROUP THEN COUNTS FOR HIM: where it does not
  (a margin take that spent collateral the group counts and paid nothing back, or paid back
  less than it cost; the rounding allowance raised since he was filed and a payment that
  frees less than the raise) the ladder's answer stands, as before. A loan, collateral taken
  out and a margin order that needs a loan are judged as before. ONE NEW FILE in `stage2/`,
  `cover-payment-after-covers` (rules CV2, MG4); no other file moved. Two borrow on one step
  (the least loan set to 100 atoms), and one of them posts a margin ask of 100 base far over
  the price; two raises of the line cover the group in part; then he moves 1 atom of the
  token he owes into his margin row, cancels the ask, moves 100 atoms in, and buys 1,000 by a
  margin take: each is accepted and pays back, and his event 10 says the same step, fewer
  units and the same `ratio` each time; a third raise covers the group, both of them still,
  in part again. Planted fault of the family `cover-payment`: `RpOff` (only a deposit of
  collateral leaves him on his group: the move of one atom is refused).
- 2026-12-22 (second): A DEPOSIT OF COLLATERAL IS ALWAYS ACCEPTED (`../model/CONTRACT-NOTES.md`,
  the section of 22 Dec, 08:30; the divergence from the tested design that the section of
  06:55 pinned is mended). After forced
  covers in part the figure of a borrower's group is the raised line's own, between two steps
  of the ladder. A `toMargin` of the token he does not owe, in an action that pays nothing
  back, borrows nothing and takes nothing out, from one atom up: where what his margin row
  then holds reaches a higher step of the ladder he is filed there, as before; where it does
  not, HE STAYS ON THE GROUP HE STOOD ON, AT THE FIGURE THE COVER WROTE, as his hand-over left
  him (the action hands over for him first, like every action of his): his event 10 says the
  same step, the same units and the same `ratio`; no other position, no group's record and no
  debt row changes; what he put in lies in his margin row, his own, counted for nothing until
  with what he adds later it reaches a step, and then all of it is counted. Before, such a
  deposit was `under the maintenance margin`. Collateral taken out, a payment back, a loan, an
  order, a cancel and a claim are filed as they were. ONE NEW FILE in `stage2/`,
  `cover-deposit-after-covers` (rules CV2, MG4); no other file moved. Two borrow on one step,
  two raises of the line cover the group in part; one of them puts in 1 atom, 10,000 atoms
  and then all but one atom of what reaches the next step (each accepted, the same step,
  units and `ratio`), then the one atom more (filed on the next step: event 11 says two steps
  in use, his event 10 that step and `ratio` 0); a third raise covers the other one alone.
  Planted faults of the family `cover-deposit`: `DpOff` (a deposit filed by the ladder under
  the figure the cover wrote: refused), `DpNeverUp` (he is left on his group though he
  reaches the next step).
- 2026-12-22: FORCED COVERS BY THE GROUP'S RECORD (`../model/CONTRACT-NOTES.md`, the sections
  of 22 Dec). THE PARAMETERS HAVE FOUR MORE FIELDS, after `chaseWindow`, in this order: `sweep`
  (1), `roundingAtoms` (3), `roundingDebt` (1), `collectMost` (64). Every stage 2 file that
  sets or lists parameters moved (event 16 and `setParams` carry all of them). A cover writes
  its group's record and nothing to any account: event 15 and the one transfer of a covered
  account come with its hand-over, in its own next action or in another's that collects it
  (one in every action that names the market, `sweep`); the files with covers say who is
  handed over for in which step. ONE NEW FILE, `cover-collect-for-payment`: an action whose
  payment needs more than the pool's row holds while covered borrowers are behind hands over
  for as many as it needs first (at most `collectMost`), then is paid in full; at the most it
  is refused whole, `order too large to fill in one go right now: a smaller one will go` or
  `pool is still collecting from covered borrowers: try again shortly`; what all the covered
  owe would not pay is `pool is lent out` at once. Both new refusals are in the list a stage 2
  set must show. A CLAIM IS PAID AS FAR AS THE ROW THE ORDERS ARE PAID FROM REACHES and is
  never refused whole for it; the rest stays on the order's row, `unpaid` (a u64). IN A STAGE
  2 FILE the final `me.orders` query asks `unpaid` too, right after `claimable`: `me(user:
  "..") { orders { edges { node { id market side kind mode price { m x } generation shares acc0
  remaining claimable unpaid open } } } }`; `claimable` counts it. The 16 stage 2 files whose
  final queries ask `me.orders` moved in that query. EVENT 18, `orderUnpaid`, `[account, order,
  market, unpaid]`, the absolute value, whenever it changes, right after the order's event 4:
  the fixed order of an action's events is now 0, 16, 8, 7, 12, 1, 9, 11, 13, 2, 4, 18, 3, 15,
  10, 14, 5, 6, 17. The new file shows a claim paid in part and the claim that pays the rest.
  Stage 1's files did not move.
- 2026-12-21 (second): TWO NEW FILES in `stage2/`, no other file moved. `margin-order-fetches`:
  what a loan that RESTS will fetch at its order's price is rounded DOWN, on each side (bob's
  ask of 5,000,001 base at 100.875: cost 504,375,100; carol's bid for 1,000,001 base at 99.125,
  which offers 99,125,100 quote: cost 1,000,001), and a margin order that trades AND rests
  splits its loan with the row's own funds trading first (dave, 100,000,000 quote of his own,
  bids for 6,000,001 base at 100.5: 150,009,230 of his loan trade, 352,688,469 rest, cost
  5,003,772). `margin-lent-out`: the pool's row cannot pay what it has lent. With half the
  pool's base lent to a resting ask, a loan of ONE ATOM more than the row holds is `pool is lent
  out`; a loan of what the row holds is refused by its own test, `under the opening margin`.
  Planted faults of the family `margin`: `MgRestAskFetchedUp`, `MgRestBidFetchedUp`,
  `MgSplitLoanFirst`, `MgSplitAllRests`, `MgLentOutUnsaid`. A driver that lists the margin
  files by name has eleven now.
- 2026-12-21: AN ORDER'S `kind` IS THE KIND AS PLACED, ITS `mode` IS SAID APART (found by the
  service's builder). The final `me.orders` answer named an order's kind from the number its row
  keeps, and a margin order's row keeps the kind as placed plus 2: a margin order placed STANDARD
  was written POST_ONLY. Now `kind` is STANDARD or POST_ONLY as the order was placed, whatever
  the row keeps, and IN A STAGE 2 FILE the query asks `mode` too, right after `kind`:
  `me(user: "..") { orders { edges { node { id market side kind mode price { m x } generation
  shares acc0 remaining claimable open } } } }`, answered `SPOT` or `MARGIN`. Stage 1's files keep
  their query and did not move. What moved: in every stage 2 file with an order open at its end,
  that query's text and `mode` in each of its orders; `margin-order`, which has one step more (a
  margin bid placed POST_ONLY that stays open, order 4, beside order 3, a margin bid placed
  STANDARD: its final says STANDARD and POST_ONLY, both MARGIN, where the rows and event 4 keep 2
  and 3). One new file, `margin-pool-before-trade`: the tests of a loan read the pool as the action
  found it, BEFORE the action's own trade. One atom under the least amount that passes, a margin
  sale and then a margin purchase are `under the opening margin`, where the pool read after the
  trade would let them pass; with the atom each is taken. Planted faults of the family `margin`:
  `MgPoolAfterTrade`, `MgFinalKindOfRow`, `MgFinalKindStandard`, `MgFinalModeSpot`.
- 2026-12-20: TWO TAKES NO FILE HELD, found by the service's builder (two faults planted in the
  service that every file passed). Three new files in `stage2/`, no other file moved.
  `band-level-past-stop`: an order resting further out than the pool can go in the take (more
  than about 8% from the average) is taken AFTER the pool has stopped at its limit, with the
  pool standing there: levels 1, `stopped` 3. `stopped-level-limit` (family `stopped`, new): a
  take the level limit ends with base left says `stopped` 1; `stopped-level-limit-enough`: the
  same take with 32 levels is whole, `stopped` 0. Two more of the tested model's own answers in
  `tested/`: `tested-order-past-the-stop` and `tested-two-orders-on-the-way` (the tested model
  has no level limit: it is the 32-level take that stands beside it).
- 2026-12-20: THE MARKET'S SHORT NAMES (family `names`, 6 files). `createMarket` has two more
  fields at its end, `baseName` and `quoteName`, each optional: 0 to 8 characters, each a capital
  letter A to Z or a digit. A key not written (an older caller) and the empty text are the same:
  none given. Anything else is refused `bad name` (after `bad fee`, before `market exists`).
  `marketCreated` has two fields more at its end, the two names, ALWAYS, empty when none: every
  file with a market moved in that and in nothing else (150 files, 179 events). A market that
  was given a name has one more query in its file's `final`,
  `public { market(id: N) { baseName quoteName } }`; the files of markets without names keep
  their queries as they were. Planted faults of the family `names`: `NameNineAccepted`,
  `NameLowercaseAccepted`, `NameSymbolAccepted`, `NameCheckedAfterExists`, `NamesSwapped`,
  `NamesNotInEvent`.
- 2026-12-20: SHOWN = PAID. `levelChanged` has two fields more at its end, `due` and `n`: what the
  generation is still due and how many orders it has, as the action left them (never frozen; a
  swept generation says 0 and 0). The event is sent when either moved too, so a claim in an open
  generation sends its generation's event (22 steps gained one). A claim that leaves the order
  as it was (alone, standing at its level's `acc`, paid the atom the others' rounding left) sends
  that event and NO `orderChanged`. An order's `claimable` in a `me` query is what a claim pays
  it: all of `due` when it is alone in its generation, the figure by its shares otherwise (49
  answers one atom higher). 60 files written again (and `found/found-tape-1`) and one new,
  `events-alone-leftover`: 100 files. Planted fault of the family `events`: `LevelDueQuiet`.
- 2026-12-19: `cancelAll` answers `{ "cancelled": n, "more": bool }` where it answered the count
  (rule 7b; the model's commit d54388dc04): whether an order of the sender's in the market lies
  beyond the last one it judged. Five vectors reprint that one answer and nothing else:
  `cancel-all`, `adv-time-crowd`, `paid-long-mixed`, `timeless-a-second-apart`,
  `timeless-ten-years-apart`.
- 2026-12-19: family `proportion-enter`: rule 4c, the entry `enterInProportion` (numbered and
  worded in this tree: `model/CONTRACT-NOTES.md`, "Rule 4c"). One refusal text more, `too much`.
- 2026-12-19: family `proportion`: rule 4b, the read `inProportion` (numbered and worded in this
  tree: `model/CONTRACT-NOTES.md`, "Rule 4b"). One refusal text more, `not this market's token`.
- 2026-12-18 (10): family `events`: a closed generation's events carry frozen figures, none at the
  sweep; events are compared in the fixed order of `live.md` section 4; `cancelAll`'s own bound.
- 2026-12-18 (8): expected events follow `actions.md` section 5 as changed (`live.md` section 8):
  events 5 and 6, the new fields of 0 and 3, `traded` from `enterPool`, `levelChanged` for closed
  generations. New family `events`.
- 2026-12-18 (3): the service has no expiry (actions.md T0). Families `expire`, `collect` and
  `adv-expiry` REMOVED; `timeless` and `adv-time` added; `place`, `cancel`, `spot`, `rejected`,
  `adv-claim` reworded. The client-side expiration and stops are the plugin's tests
  (WORK-PACKAGES.md D), not vectors.
- 2026-12-18 (2): family `expire` rewritten and `collect` added (actions.md E3, E7); `rejected`
  rewritten (tokens-contract.md A10, A12); `adv-expiry` restated.

## Format

A vector is one JSON value in a file `<family>-<name>.vec.json`. It is valid pjson source: a
driver may read the text, or the same value packed by the tree's pjson coder as `.vec.pjson`
(generated, never written by hand). Every u64 and u128 is a decimal STRING; small integers (side,
kind, m, x, market, counts) are numbers.

```
{
  "v": 1,
  "name": "pool-leg-pinned",
  "rules": ["9", "N2", "TS A1"],             // what it exercises; the coverage report is built from this
  "config": { "max_levels": 32, "min_take": "10000" },   // optional; defaults of actions.md otherwise
  "tokens": [ { "id": 1, "precision": 4, "listable": true }, ... ],
  "accounts": ["alice", "bob"],
  "funds": [ { "account": "alice", "token": 1, "spot": "..." , "wallet": "..." } ],   // rows before step 0
  "steps": [
    { "time": 1000,                           // block time, seconds; never goes back
      "sender": "alice",
      "action": "take",
      "args": { "market": 1, "mode": 0, "side": 0, "amount": "1000000",
                "worstPrice": { "quote": "801", "base": "8" }, "atLeast": "0" },
      "expect": {
        "refused": null,                      // or the exact text of actions.md
        "result": { "base": "624414", "quote": "62480414", "fee": "62543", "levels": 0 },
        "transfers": [                        // in order; from/to as trustee.beneficiary.kind.tag
          { "token": 2, "from": "ex.alice.16.0", "to": "ex.ex.18.1", "amount": "62542957",
            "data": { "v": 1, "w": "pay", "mk": 1, "s": 0, "o": "0", "b": "624414", "q": "62480414", "f": "62543", "t": "8589934592" } },
          ...
        ],
        "events": [ { "name": "poolChanged", "fields": [1, "999375586", "100062480414", "...", "0", "62543", 1001] }, ... ]
      } },
    ...
  ],
  "final": {                                  // optional: checked after the last step
    "rows":   [ { "address": "ex.ex.18.1", "token": 1, "amount": "..." } ],
    "queries":[ { "query": "public { market(id: 1) { pool { base quote feeBase feeQuote shares product } } }", "answer": { ... } } ]
  }
}
```

- A step with `"refused": "<text>"` must change nothing: the driver compares every row and query
  of `final`'s kind before and after it.
- `"transfers"` lists only transfers sent by `ex`. A person's own deposit or withdrawal is a step
  with `"action": "tokens.transfer"`.
- After EVERY step every driver checks invariants I1 to I6 of `actions.md` against the Tokens
  backend (real or mock), whether or not the vector asks. A vector never needs to state them.
- A vector must be derivable by the model alone: package A generates `expect` from the model and a
  person reviews the pinned ones against `actions.md` section 4 by hand.
- No vanity vectors: each family below names the planted fault that must make at least one of its
  vectors fail without changing any interface. The driver has a mode that applies each planted
  fault to the model and reports any family that still passes.

## Conformance families

| Family | Covers | Planted fault that must be caught |
|---|---|---|
| `open` | rule 0: opens once, idempotent, `no token` | open on other terms than 0x23 |
| `create` | rule 3: every refusal in order; first shares; listing rule; `market exists` in both orientations; several fees | `T` taken from the quote amount |
| `place` | rule 6 post-only and standard: every refusal in order; joining a generation; TS A4's nearly empty generation | minimum computed in atoms, not by N5 |
| `back` | N3: a typed price between two grid prices rests below (buy) and above (sell); on a grid price exactly; out of range | rounding to the nearest |
| `take-pool` | rule 9 pool legs, the pinned numbers, the Ratio bound hit exactly, one atom either side of it | bound compared by division |
| `take-level` | rule 9 level legs, TS G1, H2, N1, Q1, X2; `due` grows by exactly what the level is paid; a bid taken whole is paid the base its whole quote buys, at its bound and one atom under it | fee added to a reserve instead of the pot |
| `take-limit` | N7: stops at `max_levels`; the rest is not taken; `atLeast` 0, partial, all; `filled too little`; passed-over levels count | counting pool legs as levels |
| `take-least` | rule 9's least take and rule 11b (`setMinTake`): a take that would hand over, its fee with it, fewer atoms of the token it pays with than `min(max(1, figure), one whole token)` is `order too small`; at the default of 10,000, one atom under it and exactly at it, on each side; measured by the fill where a take fills in part; after `filled too little`; not asked of a `placeLimit`; the one-whole-token bound on a token of 2 decimals and of none; the figure set (`not owner`; 0 and 1 are one atom; held to a whole token), and `configChanged` saying both figures | the check left out; a take handing over exactly the least refused; what is received measured; the whole-token bound left out; the configured figure ignored; `setMinTake` by anybody |
| `rest` | rule 6: remainder rests back; not rested when the level limit stopped it; not rested under the minimum; never crosses | resting at the typed limit's nearest grid price |
| `claim` | rule 8, E5, TS A5, A6: partial claims, closed generations, the last order paid all its generation is due, what is left of a closed level's `R` to the pool | paying from another generation's `due` |
| `cancel` | rule 7, 7b: with and without proceeds; `cancelAll` bound and answer (`{ cancelled, more }`: 34 orders, then the two left, then `nothing done`); a second cancel of the same order is `no order` (what a second device's expiration meets) | cancel pays `claimable` twice |
| `timeless` | T0: the same steps run at block times a second apart and ten years apart give the same results, refusals, transfers, rows and query answers (only `traded.time` and the candles' starts differ); an order rests through any gap; no action changes or pays an order it neither trades with nor names; `OrderInput` has no time | an order removed, skipped or refused because of the block's time |
| `events` | `live.md`: a picture built from one read and then ONLY the events of the following steps equals a fresh read after every step, for every field of its completeness table (book, pool, the maker's remaining and claimable by section 3, config, the tape by `seq`; a balance is no event of `ex`: the token service says it); a cancel in a closed generation; `enterPool` with a conversion; `open`; `setMaxLevels`; `due` and `n` of a generation, by which an order alone in it shows what a claim pays it (`events-alone-leftover`: the atom two roundings left, collected by a claim that changes nothing of the order) | a closed generation's event carrying what is left instead of the frozen `R`; events out of the fixed order; no event when a claim moved what an open generation is due |
| `history` | actions.md list (17), tokens-contract.md M: every transfer of a trade (a take, a placing that traded with its rest, an entry that converted) carries `data.t`, the `seq` of the action's `traded`; no other transfer carries one. In a market with no fee, a take wholly from a level and in the same second an equal take wholly from the pool: equal in every figure but `t` | a trade's transfers without `t` |
| `enter` | rule 4: both tokens in proportion; one token (pool only; through levels; stopped by the limit); `too few shares`; the recomputed example of design 1.10 | minting before the fee is in the pot |
| `proportion` | rule 4b, the read `inProportion(market, token, amount)`: the least amount of the market's other token with which `amount` is not in excess by rule 4's first test, on the pool's rows (reserve plus pot), rounded up; both tokens; one atom; tokens of very different atoms; a second market on the same tokens; every refusal in its order (`no market`, `not this market's token`, `zero amount`, `overflow`); the answer entered by `enterPool` converts nothing, also beside a level at the pool's price and a bid that cannot buy (TS G1: closed and passed over, still no leg); a read sends nothing and says nothing | the answer rounded down; the pot left out; the two rows swapped; the pool of market 1 whatever the market; a token that is not the market's answered; a zero amount answered; an answer beyond a u64 cut instead of refused; a `poolChanged` sent by the read |
| `proportion-enter` | rule 4c, `enterInProportion(market, token, amount, atMost)`: rule 4's entry of `amount` of one token and of rule 4b's figure for it of the other, where that figure is at most `atMost`; the base given, the quote given; a second market on the same tokens; `atMost` equal to the figure accepted and one atom under it `too much`, where the proportion is exact and where it is not; every refusal in its order (rule 4b's four, `too much` before the funds are looked at, then rule 4's `insufficient funds` and `too few shares`); the sender must hold the two amounts, never `atMost`; beside a level at the pool's price and a bid that cannot buy (closed and passed over as `enterPool` does, no leg); tokens of very different atoms; nothing is ever sold: `sold`, `bought`, `fee`, `levels` 0, `returned` nothing, no `traded`, no transfer names a trade | entering with `atMost` instead of the figure (the leg is then refused); the same and selling the excess as `enterPool` would; the figure rounded down; the figure from the pool's two rows swapped; the two amounts each on the other token's side; `atMost` not tested; rule 4's `returned` answered |
| `exit` | rule 5: amounts with the pot; `pool too small`; `too little` | pot left out of the payment |
| `paid` | I3 and E4 across long mixed sequences; `audit` equal at every step; `due` and `unclaimed` to the last atom: an order alone in its generation is paid all of its `due` (point 6, 3) | an order alone in its generation paid by its shares |
| `spot` | S1 and I4: no debit of a spot row outside its owner's action, over every action | a fill debiting the maker's spot row |
| `rounding` | one atom, `u64` maximum, `overflow` only where an amount is stored or paid (TS A3); precision 0 and 18 tokens; prices at both ends of the grid | a 128-bit product where 256 is needed |
| `rejected` | tokens-contract.md A10, A12: a person who set "reject" on a token is still paid into SPOT by a fill, a claim and a cancel; `createMarket` answers `token not listable` for a token that can proxy ACCEPT or TRANSFER or lacks one of the three settings, `token frozen` for a frozen spot row, and fails with Tokens' text when the issuer denied `ex` | paying a person's own balance instead of SPOT |
| `shares` | markets whose token is another market's share token: same rules, `sidePoolOf` set | a special case for share tokens |

Every refusal text of `actions.md` appears in at least one vector, and every rule number in at
least one `rules` list; the driver's coverage report fails otherwise.

## Adversarial families (the stress driver, package G)

Each is a seeded generator of long action streams over many accounts and markets, played against
the service in psitest with the model beside it. The attacker knows all state. "Must not break" is
checked after every action; the generator also reports the attacker's best result.

| Family | The attack | Must not break |
|---|---|---|
| `adv-dust` | Minimum orders on every next grid position to shorten takers' orders (design 1G.4); orders exactly at N5 at both ends of the grid | I1 to I6; a take still fills those levels; the attacker's orders fill at their own prices: no gain beyond that |
| `adv-time` | Thousands of orders placed in one block and left for years; block times jumping; many accounts cancelling in the same block (what client-side expirations at one moment look like) | no action does work for orders it does not trade with or name: the transfers and the table rows touched by an action do not grow with the number or age of other people's resting orders; each cancel is paid for by its own sender |
| `adv-rounding` | Millions of one-atom and near-minimum takes, places, claims and pool entries in both directions | the attacker's total of both tokens, valued at any price, never exceeds what they put in plus honest counterparties' losses of zero: every atom of rounding goes to the pool (I1 with the pot never falling) |
| `adv-first` | The first entrant creates the least pool there is (one base atom: one share that is the whole pool), then tries to swell the share price before a second entry (gifts are impossible, A7; by trades) | the second entrant's shares are worth at least what they paid less fees; `too few shares` protects them with `atLeast` |
| `adv-sandwich` | Trades just before and after a victim's single-token `enterPool` and a victim's `take` | the victim never gets fewer shares than `atLeast` or a worse price than `worstPrice`; without those set the loss is bounded by the pool's move and is reported |
| `adv-claim` | Claims and cancels of the same generation interleaved across accounts and blocks; double claims; claims after the generation closed | I3; no order is paid more than `floor(s * (acc - acc0) / 2^64)`, `acc0` being the level's `acc` when it joined or was last paid; `fault: due` never fires on honest input |
| `adv-rows` | Opening as many level rows and orders as funds allow; 256 open orders an account; markets of one atom a side created in bulk | the cost falls on the attacker's transactions; no action of another account becomes more than a constant slower (measured: time of a take against the number of rows) |
| `adv-fee` | Entering with one token and leaving again instead of trading; round trips through a market on the shares (design 1.11) | the round trip costs at least the fee a take of the same size pays |
| `adv-spot` | Every action sent by an account that is not the beneficiary, every argument naming another account | S1: no transfer out of a spot row but its owner's |
| `adv-paid` | Any stream at all with planted faults in ONE market's arithmetic (a wrong price, share or amount, never a wrong row) | no row of another market, and no spot row, changes (design 1.4's first test) |

## Files

`pool-leg-pinned.vec.json` in this folder is the format's example. Its numbers are Trade's pinned
pool leg (the stage 1 trade specification, section 3 and A1) restated as a
`take`; the starting share count and the events are filled in by package A.

## In this folder (package A, 2026-12-18, contract list (8))

This file is the contract's `vectors/README.md` as of change list (14) of `actions.md`, copied (one line differs: the `poolChanged` example in "Format" has its seventh field, the block's time, which the contract's file still lacks; and the families `proportion`, rule 4b, and `proportion-enter`, rule 4c, are this tree's additions of 2026-12-19; and since point 6, 2026-12-20, the example's fee is the
fee inside what is handed over and its pool query asks `product`). The 106 `.vec.json` files beside
it are WRITTEN BY THE MODEL (`packages/user/Ex/model`, `ex-vec gen`) from the scripts in
`model/src/scenarios.rs`; nobody typed an `expect`. The figures worked out by hand are held apart,
in `model/tests/hand.rs` and `model/tests/live.rs`. To check a build against them: read each file,
set up `tokens`, `funds` and `config`, send the steps, compare `expect` step by step and `final`
at the end.

Additions to the format above (all in `model/CONTRACT-NOTES.md`, with the readings the text did
not decide):

- `note`: what the vector shows. Not compared.
- **`modelOnly: "<why>"`**: the vector holds something the real Tokens does not create, so NO
  chain driver plays it (skip it and count it as skipped); only the model runs it. One file has
  it: `rejected-proxy-rule`. Without the mark the model's ledger refuses, when the vector is set
  up, what Tokens refuses: a precision over 8, a token's funds over a u64 in total, a proxied
  token (`mayProxy` not 0) with any of the three settings. A vector that is not marked is
  playable.
- a transfer carries `memo` beside `data`; both are compared.
- `final.rows[]` carries `terms` beside `amount`.
- a token of the setup may carry `flags` (1 unrecallable, 2 unfreezable, 4 uncancellable;
  `listable: true` is 7, `false` is 0), `mayProxy` (1 transfer, 2 accept) and `deniesEx`. Token
  ids are the vector's own names: a driver maps them, and the ids `ex` gives its share tokens
  (the next free id, in order of `createMarket`).
- a fund may carry `frozen: true` (the spot row is frozen) and `wallet` (the person's own row).
- steps that are not actions of `ex`: `tokens.transfer` and `tokens.setReject`, sent by the step's
  sender to Tokens. Where such a step is refused, only THAT it is refused is compared: the text is
  Tokens'.
- **Time and blocks.** Nothing depends on the exact second (T0), and a driver's block may be some
  seconds after a step's `time`. The model plays ONE BLOCK A STEP, numbered from 1, so in a
  `traded` event the two last fields are: `time` = the step's `time` (a driver compares it as
  "the time of the block the step was in"; the same holds for the last field of `poolChanged`,
  the block's time, list (11)), and `seq` = `(step number + 1) << 32 | 0` (a driver
  compares the low 32 bits, the number of the trade in its block, and checks that the high 32
  bits are the block the step was in). Every other field of every event is compared exactly.
- `final.queries` are written for every market, level and account the vector touched.

Families are the file names' prefixes: `open`, `create`, `place`, `back`, `take-pool` (with
`pool-leg-pinned`, the contract's example), `take-level`, `take-limit`, `take-refusals`, `rest`,
`claim`, `cancel`, `timeless`, `events`, `enter`, `proportion`, `proportion-enter`, `exit`, `paid`,
`spot`, `rounding`, `rejected`, `shares`, and the adversarial ones as short scripts: `adv-first`,
`adv-dust`, `adv-rounding`, `adv-sandwich`, `adv-claim`, `adv-fee`, `adv-spot`, `adv-time`.
`adv-rows` and `adv-paid` are streams of the stress driver (package G) and have no file here.
(A `proportion-enter-` file also begins with `proportion-`: rule 4c takes its figure by rule 4b's
own function, so a fault planted in rule 4b fails files of both; each fault of rule 4b is still
failed by a file of its own four.)

The `events` family's property ("a picture built from one read and then ONLY the events equals a
fresh read after every step") is a property of a driver, not of a file: the model's is
`model/tests/common/picture.rs`, run over every vector here and over the random stream.

### `product`, and `tested/` (point 6, 2026-12-20)

- `final.queries` asks every market's pool for `product` too
  (`pool { base quote feeBase feeQuote shares product }`): the product the pool keeps and prices
  every leg from, a number of up to 128 bits as text. It is `base * quote` as they stood when the
  market was made or the shares last changed; a trade does not change it.
- `tested/*.tvec.json` are NOT written by this model and not of the format above. They are the
  tested model's own answers (`"form": "tested 1"`; each file's `how` says how it is read),
  copied byte for byte from the tree that prints them and never edited here: per step a
  `tested` object with every account's balances and shares, the pool (with `product`), the
  orders still resting and the step's own answer. `model/src/tested.rs` runs each through this
  model (`model/tests/tested.rs`) and `tests/src/tested.rs` through the service on a test chain
  (one test a file, listed by `service/build.rs`); each compares every figure, and refuses a
  file that carries `extended` (those are of stage 2), another form, or a configuration figure
  stage 1 does not have. The tested model pays a maker when he is filled: a driver claims every
  open order after a take before it compares. All nine agree in both (since the bid taken whole).

### `config.min_take` (point 6, (b), 2026-12-20)

- `config` may say `min_take` (a u64 as text) beside `max_levels`: the service's least take as
  the vector starts, 10,000 where it is not said. A driver sets it before step 0 (as `ex`, by
  `setMinTake`) where it differs from the service's default; that set-up is no step and its
  event is not compared.
- Thirteen files that show small amounts on purpose say `"min_take": "1"`; the four of
  `take-least` play at the default and set the figure in their own steps (`setMinTake`, rule
  tag `11b`).
- `marketCreated` has an eighth field, the quote token's precision (and since the short names a
  ninth and a tenth, `baseName` and `quoteName`), and `configChanged` two:
  `[maxLevels, "<minTake>"]`.

### `found/`: traces the stress driver finds (package G)

`packages/user/Ex/stress` plays seeded adversaries against the model (`ex-stress list`). When one
breaks its bound on the CORRECT model, the trace is shrunk and written into `found/` as
`found-<strategy>-<seed>.vec.json`, in the format above, with one more key that is not compared:
`found { strategy, seed, what, onTheCorrectModel }`. `expect` and `final` are what the model
answers, so the file pins the behaviour that was found until the rules change.

The two of the first run became contract list (12), and the one left of the second run list
(13): they are now ordinary vectors of the fixed behaviour, `claim-open-generation-swept` (was
`found-dust-4`) and `events-px-small-take` with `events-px-level-fill` (was `found-tape-1`). What
each showed, and what a file in `found/` shows now, is in `stress/FINDINGS.md`.

The same driver exports any run as vectors for a chain driver to replay
(`ex-stress export <strategy> <seed> <steps> <dir>`): one file a world, rule `stress`.

### Lists (12) to (14): the readings the vectors hold

1. **The printed price, `px`** (lists 13, 14; list 12's "a trade under the N5 minimum does not
   print" is withdrawn). In a `traded` event's `fields` it is the object `{ "m": N, "x": N }`,
   two JSON numbers: `m * 2^x` quote ATOMS per base ATOM, `2^31 <= m < 2^32`.
   - The final fill came from a level: that level's grid price `(m, x)`, exact:
     `{ m << 22, x - 22 }`.
   - It came from the pool: the pool's reserves `Y / X` AFTER the trade, taken down:
     `ex_model::math::Px::floor(Y, X)` (the crate without default features has no dependency;
     service and plugin use this one function). For `enterPool` the reserves are those after the
     conversion and BEFORE the entry's own amounts are added (the entry does not move the price
     beyond a rounding atom, and the conversion is the trade).
   - "Final fill" is the last leg of the take that filled anything, in the order the take walks:
     a take that fills a level and then goes on in the pool prints the pool.
   - Every trade sets the market's `last` to its `px`. `final.queries` has, for every market,
     `public { market(id: N) { last { m x } } }` (null: no trade yet). On a chain the index
     service answers it one block late: a driver sends a block before it reads.
   - A pool leg that runs up to a limit or to a level's price stops at the last whole atom
     BEFORE that price, so its `px` is under the grid price by a step or more, never on it
     (`events-px-level-fill`, step 5: m 3363831807 where 100.25 is 3363831808). A view that cuts
     digits instead of rounding would show 100.2499.
   Vectors: `events-px-small-take`, `events-px-level-fill`.
2. **Generation numbers** (list 13 ii) come from ONE counter per market, from 0, in the order the
   generations are opened, whatever the level or side; a number is not used twice in a market.
3. **An emptied generation**, open (list 12) or closed (list 13 iii): when its last order leaves,
   ONE `levelChanged` is sent with `R = 0`, `S = 0`, `open = false` and the generation's `acc`
   unchanged, in the place of that generation's event (order first touched); the sweep's
   transfer comes after the cancel's or claim's own payments: LEVEL -> POOL if anything is left
   of `R` (`data.w = "dust"`; a transfer of 0 is not made). NOTHING goes PAID -> POOL (point 6,
   3, 2026-12-20): the last order of a generation, alone in it, is paid all of its `due`.
   Vectors: `claim-open-generation-swept`, `events-closed-generation`.

## Stage 2 (package A2, run 1, 2026-12-18): what `vectors-2.md` adds, as these files hold it

**20 Dec: the old stage 2 margin left the model, and its files left with it.** What `stage2/`
holds now: the families of 2b (the clock and the band), 2f (the exit queue) and of rules 19 to
21: `open-bits`, `params`, `clock`, `band`, `exit-queue`, `exit-net`, `exit-claim`, `timeless-2`,
`events-2`, `bounds`, `proportion-enter`, `surcharge`, `grid`, `stopped`: 57 files. Gone with their rules, and readable at commit
46ddd102b8: `m-*`, `wall`, `borrow`, `creation`, `repay`, `interest`, `rate`, `line`, `payback`,
`cover-*`, `hold`, `loss`, `least`, `ahead`, `turn`, `lend-*`, `role`, `threshold`, `notice`,
`due`, `tie-*`, `shares-2`, `rounding-2`, `open-bits-missing-part` and the `proportion` files
that needed a position. So in the lines below, whatever speaks of those families, of events 7,
9, 10, 11, 13, 15, 18 and 19, of `borrowed`, `repaid` and `covers` in a take's result, of
`me.position`, `me.margin`, of margin rows, of `config.built` and of `config.byHand` describes
files that are no longer here. As the files stand: `MarginParams` has eight fields (`speedPpm`,
`slowWindow`, `exitRatePpm`, `exitDay`, `exitGapCap`, `exitGenerationsMax`, `surchargeCapPpm`,
`deviationFloorPpm`); `clockChanged` is `[market, slow, time, variance, sample, sum]` (the last
three are the deviation's stored figures; the clock's query also answers `deviation`, which is
computed); `surchargeChanged` (event 9, right after `poolChanged` in an action's order) is
`[market, base, quote]`, the surcharge pot, which also has its query `surchargePot`; `openChanged`
is `[open, built]`; a take's result gains `stopped` and `surcharge` (the part of `fee` booked to
the surcharge pot). Since part 1 (c) a pool leg far from the slow average pays by bands (the
`surcharge` files): `fee` is all the taker pays on top, `surcharge` the part of it that is not the
market's; `enterPool`'s and `placeLimit`'s `fee` include what their pool legs paid in the same way
and have no field for the part, event 9 says the pot. NO POOL LEG PAYS LESS THAN THE MARKET'S FEE
(the owner, 22 Dec): what a band charges is the larger of the market's fee and (fee plus
surcharge, held to `surchargeCapPpm`); with a fee over the cap, or a cap set under the fee (0
included), every leg pays the fee and none of it is surcharge (`surcharge-fee-over-cap`,
`surcharge-cap-under-fee`). The surcharge pot's atoms are in the pool's
token row with the reserve and the fee pot, and a share's worth counts all three: `quoteEnter`,
an entry, an exit and a slice of the exit queue read or move a part of each, each rounded by
itself. The hand-over between the pool and an order knows the fee (the `surcharge-hand-over`
files): an order's fill pays the market's fee alone, so where the pool's band charges more the
order is taken earlier, before the pool's price reaches the order's. Far from the slow average
an order's price must be on a coarser grid (the `grid` files): `placeLimit` refuses
`not on the grid at this distance from the average`. Everything of margin answers stage 1's `margin not open`. Borrowing, forced closing, interest
and lending come back in the tested shape (exchange-rules-r4.md), part by part, with their own
files. The owner's rule for leaving a pool stays as it is: gradual, 5% of the shares a day, pro
rata, cancellable, new money nets first.

The contract is `mocks/trade/build2/vectors-2.md` with its dated lines `A2 2026-12-18`. This run
wrote the families of sub-stages 2a (the margin account, no debt), 2b (the clock and the band),
2f (the exit queue) and of rules 20 and 21: `open-bits`, `params`, `m-open`, `m-move`, `m-credit`,
`m-take`, `wall`, `clock`, `band`, `exit-queue`, `exit-net`, `exit-claim`, `events-2`, `bounds`:
39 files. `ex-vec coverage` prints, for every rule and every refusal (action and text) of these
sub-stages, the vector that reaches it, then the texts no action can reach until a later
sub-stage is built, then what is not built.

- **Where.** The stage 2 files are in `stage2/` beside this file, not in the folder itself: the
  stage 1 service's tests and its chain driver play EVERY `.vec.json` of the folder itself and
  stop at an action they do not know. `ex-vec` and the model's tests read both folders; a stage 2
  build plays both (the stage 1 files with every part closed).
- **Stage 1 or stage 2.** A file WITHOUT `config.open` is a stage 1 vector: play it with every
  part closed and leave what stage 2 adds out of the comparison (events 7 to 17; `borrowed`,
  `repaid`, `covers`, `stopped` of a take's result). A file WITH `config.open` (0 counts) is a
  stage 2 vector: before step 0 the driver sends `setParams(0, config.params over the defaults)`
  if `config.params` is there, then `setOpen(config.open)`.
- **`config.params`**: the DEFAULTS new markets start with, as the fields that differ from
  actions-2.md's table, in the schema's names (`exitRatePpm`, ...). A `setParams` step carries
  all 36 fields.
- **`config.built`** (with `modelOnly`): the parts a later build has, so that rule 20's
  `missing part` can be reached over parts this build lacks.
- **Time.** Steps with one `time` are one block: the clock step of a market runs in the first
  of them that names it. `block` in the files advances when `time` does.
- **Events**, as stage 1's `{name, fields}`, in the fixed order of actions-2.md section 5:
  `clockChanged [market, slow, time]`; `positionChanged [account, market, heldBase, heldQuote,
  sharesBase, sharesQuote, lendOrders]`; `queueChanged [market, generation, QR, QS, accBase,
  accQuote, retired, paidAt, open]`; `exitChanged [account, market, generation, stake, acc0Base,
  acc0Quote, takenBase, takenQuote, owedBase, owedQuote, sharesIn, burnt]`; `paramsChanged
  [market, {36 fields}]`; `openChanged [open, built]`. 64-bit and wider numbers are strings.
- **A refusal with Tokens' own text** (a `tokens.transfer` step to a balance that rejects):
  compare only that the step was refused.
- **Rows**: a margin row is `ex.<account>.17.<market>` on terms 37 (0x25), the queue's
  `ex.ex.21.<market>` on 33 (0x21). A deposit `ex` did not make is a `tokens.transfer` step.
- **Final queries** gain `config { open built }`, `market.clock { time slow variance sample sum deviation sellLimit buyLimit }`,
  `market.queue`, `me.position`, `me.margin`, `me.exit` with derivation 7's `waiting` and
  `claimable`, and `params` when they are not the defaults. Not in the files:
  `clock.reference`, `bandLow`, `bandHigh`, `queue.perDay`, `audit2`.
- **`clock-functions.txt`**: the paper model's own outputs of `log2_q32`, `exp2_q32`,
  `exp2_int`, `decay`, `pow_q64`, `ema` (its test's inputs, and edges). A build that has its own
  copy of these functions recomputes every line; `model/tests/clock.rs` does it for the model.
- **Run 2 (A2 2026-12-18): rule 18 repaired.** `exit-queue-late-joiner` keeps its steps and now
  shows the joiner paid his part; `exit-queue-overflow` is gone. New in `exit-queue`:
  `-last-joiner`, `-bound`, `-busy`, `-generations`, `-three-generations`. `MarginParams` has 37
  fields (`exitGenerationsMax` after `exitGapCap`), so a `setParams` step and `paramsChanged`
  carry 37. `accBase`, `accQuote` (event 12, `market.queue`) and `acc0Base`, `acc0Quote` (event
  14, `me.exit`) are 256-bit numbers as decimal strings: 2^-160 of an atom per stake unit.
  `market.queue` answers `{ generation waiting retired paidAt live [{ generation waiting units
  accBase accQuote }] }`: the newest generation's number, the shares waiting over all
  generations, and the generations that hold waiting shares, oldest first. Event 12's `open` is
  `QR > 0`; several generations may be open at once, and an action sends one event 12 for each
  it touched, oldest first.
