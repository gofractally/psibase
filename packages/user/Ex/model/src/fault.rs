//! Planted faults: each bends ONE place of the model without changing any
//! interface. The vector runner and the tests switch one on and must then
//! fail (vectors/README.md: "no vanity vectors"). None is on unless asked.

macro_rules! faults {
    ($($name:ident = $family:literal, $what:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
        #[repr(u16)]
        pub enum Fault { $($name),* }
        impl Fault {
            pub const ALL: &'static [Fault] = &[$(Fault::$name),*];
            pub fn name(self) -> &'static str { match self { $(Fault::$name => stringify!($name)),* } }
            /// The vector family that must catch it ("" = caught by a test of the crate only;
            /// "later:x" = waits for the family x of a sub-stage not built, held by nothing yet).
            pub fn family(self) -> &'static str { match self { $(Fault::$name => $family),* } }
            /// Whether a vector family of this build must catch it.
            pub fn has_family(self) -> bool { !self.family().is_empty() && !self.family().starts_with("later:") }
            pub fn what(self) -> &'static str { match self { $(Fault::$name => $what),* } }
        }
    };
}

faults! {
    // The faults vectors/README.md names, one per family.
    OpenOtherTerms = "open", "open on other terms than 0x23";
    SharesFromQuote = "create", "T taken from the quote amount";
    MinInAtoms = "place", "minimum computed in atoms, not by N5";
    BackNearest = "back", "rounding to the nearest grid price";
    BoundByDivision = "take-pool", "pool bound compared by division";
    FeeToReserve = "take-level", "fee added to a reserve instead of the pot";
    CountPoolLegs = "take-limit", "counting pool legs as levels";
    RestAtNearest = "rest", "resting at the typed limit's nearest grid price";
    ClaimFromOtherDue = "claim", "paying from another generation's due";
    CancelPaysTwice = "cancel", "cancel pays claimable twice";
    MintBeforeFee = "enter", "minting before the fee is in the pot";
    PotLeftOut = "exit", "pot left out of the payment";
    MakerSpotDebit = "spot", "a fill debiting a maker's spot row (stopped by the guard S1)";
    Product128 = "rounding", "a 128-bit product where 256 is needed";
    PayOwnBalance = "rejected", "paying a person's own balance instead of SPOT";
    ShareTokenSpecial = "shares", "a special case for share tokens";
    TimeMatters = "timeless", "an order's fill depending on the block time";
    // More: one per action and per invariant at least.
    GuardS1Removed = "", "the assertion of S1 removed (with MakerSpotDebit: a stranger's action debits a spot row)";
    PoolBuyRoundsDown = "take-pool", "the pool's dy of a buy rounded down";
    PoolSellRoundsUp = "take-pool", "the pool's dy of a sell rounded up";
    TakeBuyRoundsDown = "take-level", "a buy's level payment rounded down";
    TakeSellRoundsUp = "take-level", "a sell's level proceeds rounded up";
    BidWholeByFloor = "take-level", "a bid taken whole is paid for the base its quote buys rounded down and keeps the atoms left over (the rule before point 6, (a))";
    BidWholeOneMore = "take-level", "a bid taken whole takes one base atom more than its whole quote buys";
    TakeFeeNotTaken = "take-pool", "no fee on a take";
    FeeOnTop = "take-pool", "the fee as a part of what reaches the pool or the makers, on top of it (the form before point 6)";
    LegFromReserves = "take-pool", "a pool leg priced from the reserves as they stand, not from the kept product";
    FreeLeg = "take-pool", "a buy inside the pool's rounding costs nothing";
    HandOverOff = "take-level", "a pool leg before a level ends one atom past the hand-over";
    SellPastLastAtom = "take-pool", "a sell hands the pool base past where it is down to its last quote atom";
    LastClaimLeavesDue = "paid", "an order alone in its generation paid by its shares, not all of its `due` (the rule before point 6, 3)";
    ProductNotSetAtEntry = "enter", "the kept product not set again after an entry";
    ProductNotSetAtExit = "exit", "the kept product not set again after an exit";
    LevelLimitOffByOne = "take-limit", "one level more than max_levels";
    AtLeastIgnored = "take-limit", "atLeast not tested";
    MinPoolIgnored = "take-pool", "a buy may take the pool's last atom of the base";
    RestBuyRoundsUp = "rest", "a buy remainder rests at the price above its limit";
    RestAfterLimit = "rest", "a remainder rests although max_levels stopped the take";
    RestUnderMinimum = "rest", "a remainder under the minimum rests";
    PostOnlyCrosses = "place", "post only does not test crossing";
    NearlyEmptyJoined = "place", "TS A4's nearly empty generation is joined";
    DueNotGrown = "take-level", "due not grown by a level leg";
    DueNotReduced = "claim", "due not lowered by a claim";
    DueCheckRemoved = "", "claimable not tested against the generation's due";
    ClaimKeepsClosed = "claim", "a claim of a closed generation keeps the order";
    DustKept = "claim", "E5 not done: dust stays in the level's row";
    ClaimKeepsAcc0 = "claim", "a paid order's acc0 not moved to the level's acc: its next figure holds the same fills again (paid twice; and past a u64, claim and cancel answer overflow for good)";
    CancelKeepsR = "cancel", "cancel does not lower R";
    CancelAnyOwner = "cancel", "cancel does not test the owner";
    CancelAllBoundOff = "cancel", "cancelAll removes one more than its bound";
    EnterRoundsDown = "enter", "entering pays rounded down";
    EnterIgnoresLevels = "enter", "single-token entry converts through the pool only";
    EnterAtLeastIgnored = "enter", "atLeast of enterPool not tested";
    ExitRoundsUp = "exit", "leaving receives rounded up";
    ExitMinIgnored = "exit", "leaving may empty the pool";
    BurnSkipped = "exit", "shares not burnt";
    MintExtra = "create", "one share minted and not delivered";
    MarketExistsOneWay = "create", "market exists tested in one orientation only";
    ListingIgnored = "create", "the listing rule not tested";
    FrozenIgnored = "rejected", "a frozen spot row not tested";
    FeeNotInPot = "", "the fee is in the row but in no figure";
    SetMaxLevelsAnySender = "take-limit", "setMaxLevels by anybody";
    // The least take (point 6, (b)).
    LeastTakeNotChecked = "take-least", "a take that hands over less than the least is taken";
    LeastTakeOffByOne = "take-least", "a take that hands over exactly the least is refused";
    LeastTakeWrongSide = "take-least", "the least take measured on what the taker receives, not on what he hands over";
    LeastTakeNoTokenBound = "take-least", "the least take not held to one whole token of the token paid with";
    LeastTakeDefaultUsed = "take-least", "the least take is the default whatever the configuration says";
    SetMinTakeAnySender = "take-least", "setMinTake by anybody";
    MarginOpen = "place", "the margin actions do not refuse";
    // live.md (list 8).
    ClosedLevelEventMissing = "events", "an event left out for a closed generation";
    TradeNotNamed = "history", "a trade's transfers without the trade's seq (`t`)";
    EnterNoTraded = "events", "enterPool's conversion not on the tape";
    PoolEventNoTime = "events", "poolChanged without the block's time";
    ClosedEventNotFrozen = "events", "a closed generation's event carrying what is left instead of the frozen figures";
    EventsOutOfOrder = "events", "traded sent before the levels and orders";
    OpenDustKept = "claim", "E5 not done when the last order leaves an OPEN generation (the rule before list 12)";
    LastFromAmounts = "events", "px and the last price taken from the trade's quote / base instead of the price reached (the rule before list 13)";
    SweptClosedSilent = "events", "no event when the last order leaves a closed generation (the rule before list 13)";
    LevelDueQuiet = "events", "no levelChanged when a claim in an open generation moved what it is due (the rule before shown = paid): a view goes on showing what was already paid";
    GenerationPerLevel = "place", "generation numbers counted per level, from 0 (the rule before list 13)";
    // Rule 4b, the read `inProportion`.
    ProportionRoundsDown = "proportion", "inProportion's answer rounded down";
    ProportionWithoutPot = "proportion", "inProportion measured on the reserves, the fee pot left out";
    ProportionSidesSwapped = "proportion", "inProportion's two totals swapped";
    ProportionOfFirstMarket = "proportion", "inProportion reads the pool of market 1 whatever the market";
    ProportionAnyToken = "proportion", "inProportion does not test that the token is the market's";
    ProportionZeroAnswered = "proportion", "inProportion answers a zero amount";
    ProportionNarrowed = "proportion", "inProportion cuts an answer beyond a u64 instead of refusing it";
    ProportionSaysPool = "proportion", "inProportion, a read, sends poolChanged";
    ProportionStepsClock = "proportion", "inProportion, a read, steps the market's clock first (stage 2)";
    ClockTwice = "proportion", "an action's clock step is made again in the instant of an earlier one, as if an hour had passed: an entry that follows a poke in the same block charges the interest a second time, and the answer of the read between them is no longer exact";
    ProportionHeld = "hold", "K1a: the read inProportion is stopped while a weakest position is not inside";
    // Rule 4c, `enterInProportion`.
    EnterProportionTakesAtMost = "proportion-enter", "enterInProportion enters with atMost of the other token instead of the proportion (the leg rule 4 then makes is refused)";
    EnterProportionSells = "proportion-enter", "enterInProportion enters with atMost and sells the excess as enterPool would";
    EnterProportionRoundsDown = "proportion-enter", "enterInProportion's other amount rounded down";
    EnterProportionSidesSwapped = "proportion-enter", "enterInProportion's other amount taken from the pool's two rows swapped";
    EnterProportionOrderSwapped = "proportion-enter", "enterInProportion enters each of its two amounts on the other token's side";
    EnterProportionAtMostIgnored = "proportion-enter", "atMost of enterInProportion not tested";
    EnterProportionReturnedKept = "proportion-enter", "enterInProportion answers rule 4's `returned` instead of nothing";
    EnterProportionLegNotRefused = "", "enterInProportion does not refuse a leg (with EnterProportionTakesAtMost: a silent sale)";
    // Rule 4c under stage 2 (run 5, the coordinator's six points).
    EnterFigureStale = "proportion-enter", "enterInProportion reads its figure before the action's clock step and covers (stage 2): the entry is made with a figure of rows that have moved";
    EnterNoCovers = "proportion-enter", "enterInProportion makes its clock step and no K1 of its own before the figure (stage 2): a position a poke left outside is not covered by the entry";
    EnterGuardWholeAction = "proportion-enter", "enterInProportion's leg guard reads the whole action (stage 2): a cover's trade in it is refused `fault: leg`";
    EnterResultWithCovers = "proportion-enter", "enterInProportion reports its covers' trade in its own result (stage 2): sold, bought and fee are not 0";
    EnterNotNetted = "proportion-enter", "an entry in proportion does not net against the exit queue first (4n, stage 2)";
    EnterClockBeforeChecks = "", "enterInProportion makes its clock step and covers before `no market`, `not this market's token` and `zero amount` (stage 2; held by tests/hand2.rs)";
    CheckEnterFromBefore = "", "IN THE STEP CHECK: an entry in proportion is compared with the figure of the rows as the action found them, before its clock step and covers (stage 2; held by tests/hand2.rs)";
    EnterPoolNoCovers = "cover-before", "enterPool makes K1 only before a conversion's legs, and reads whether it converts from the rows before K1 (the rule before the coordinator's 19 Dec decision, ONE RULE FOR BOTH ENTRIES): an entry whose two amounts are exactly in the pool's proportion makes no cover, whoever is outside";
    CheckEntryRefusedQuiet = "", "IN THE STEP CHECK: an entry accepted where its own clock step and covers are refused by the plain rules passes the check quietly (a branch no play reaches, only a state made by hand; held by tests/hand2.rs)";
    // Held by the stress driver (packages/user/Ex/stress), not by a vector family.
    JoinRoundsUp = "", "a joining order's shares rounded up (the others' remainders fall)";
    TradedQuoteWithFee = "", "traded.quote includes the fee";
    SweepToFirstMarket = "", "E5's sweep added to the fee pot of market 1 whatever the market";
    // Stage 2 (vectors-2.md): the fault each family names, for the sub-stages built (2a to 2d, 2f).
    BorrowOpensWithoutQueue = "open-bits", "BORROW opening without QUEUE";
    CushionNotTied = "tie", "rule 21's tie: accepting a cushion that, at the debt limit, is under 1.1 times the speed limit";
    TieBandOff = "tie", "rule 21's tie: accepting the band off where borrowing is possible";
    TieInterest = "tie", "rule 21's tie: accepting a clock step whose interest at the ceiling is over a tenth of the cushion";
    LeastUnderFloor = "least", "rule 21: a least position under its floor is taken";
    CoversNone = "tie", "rule 21: `coversPerAction` 0 is taken (a market whose actions and clock steps make no cover step)";
    LeastOff = "least", "M4: a position may be opened or left under the least position";
    LeastWrongSide = "least", "the least position counts the collateral on the wrong row (what the position holds of the token it OWES, which a repayment keeps at nothing): every position that would owe is refused `position too small`";
    CoverLeavesDust = "least", "K3: a cover step may leave a position under the least position";
    CoverAfterCause = "ahead", "K1b: the covers an action causes are made after its legs, not before";
    CausePastBound = "ahead", "K1b: the legs run although they leave somebody outside";
    NoCoverAhead = "ahead", "K1b: the rule before it: no trial of the legs, no cover before them";
    AheadPaysSender = "ahead", "K1b: the sender is paid the reward of the cover his own action causes (the rule before 19 Dec)";
    MarginOtherTerms = "m-open", "a margin row opened on 0x21";
    MarginBeneficiaryTerms = "m-open", "a margin row opened on 0x23";
    HeldByAmountNamed = "m-credit", "held raised by the amount named instead of by reading the row";
    MarginDeliveryToSpot = "m-take", "a margin take's delivery paid into SPOT";
    SpotTakeFromMargin = "wall", "a spot take paid from MARGIN";
    AverageAfterTrade = "clock", "the average fed the price AFTER the block's first trade";
    BandOnLevelLegs = "band", "the band applied to level legs";
    ExitNoCarry = "exit-queue", "paying by whole shares with no carried fraction";
    EntrantMintedTwice = "exit-net", "the entrant's shares minted twice";
    BurnAtSlice = "exit-claim", "burning at the slice instead of at the claim";
    // Stage 2, more: one per rule at least.
    OpenAnySender = "open-bits", "setOpen by anybody";
    KeptBitCleared = "open-bits", "MARGIN, BAND, COVER or QUEUE cleared once set";
    ParamsAnySender = "params", "setParams by anybody";
    ParamsBeforeClock = "params", "the clock step of setParams run with the new values";
    MoveKeepsHeld = "m-move", "held not lowered by a move out of the margin account";
    WithdrawToSpot = "m-move", "withdrawMargin paid into SPOT";
    MoveAnyToken = "m-move", "a move of a token that is not the market's";
    MakerMarginDebit = "wall", "a take debiting somebody else's margin row (stopped by the guard S2)";
    GuardS2Removed = "", "the assertion of S2 removed (with MakerMarginDebit: a stranger's action debits a margin row)";
    ClockIgnoresGap = "clock", "the average moved as if one second had passed, whatever the gap";
    RefFromPool = "band", "the band measured from the pool's own price instead of the average";
    BandFarPoolFrozen = "band", "a pool beyond its band trades nothing, not even toward the average";
    StoppedNotSaid = "band", "stopped = 3 not said when the band left pool trade undone";
    LegIgnoresLent = "band", "a pool leg may pay out what the pool has lent";
    SliceIgnoresGapCap = "exit-queue", "a slice paid for the whole gap";
    SliceIgnoresFloor = "exit-queue", "a slice may take a reserve under its floor";
    UnitsNotProRata = "exit-queue", "a later leaver's stake not scaled by the queue's units per share";
    ClaimPaysAgain = "exit-claim", "taken not raised by a claim";
    CancelKeepsStake = "exit-claim", "cancelExit returns the shares and keeps them in the queue's figures";
    ExitDustKept = "exit-claim", "the last row of a closed queue generation does not sweep its rounding";
    SlicePaysLeavers = "bounds", "a slice sends every leaver their part";
    QueueEventDifference = "events-2", "event 12 carrying the shares that left instead of the shares that wait";
    PositionEventMissing = "events-2", "event 10 not sent for a margin take";
    ClockEventOnlyOnMove = "events-2", "event 8 not sent when the clock step left the average where it was";
    CarryKeptAcrossParams = "exit-queue", "the queue's carried fraction kept when exit_day changes (worth many shares under a shorter day)";
    ExitAccNarrow = "exit-queue", "the queue's accumulator kept in 64 fraction bits: a slice of a generation with many units pays nothing";
    ExitRemainderDropped = "exit-queue", "what a slice cannot state in the queue's accumulator dropped, not carried";
    ExitCapIgnored = "exit-queue", "a generation takes a request that carries its stake units past the bound";
    ExitBusyIgnored = "exit-queue", "a new queue generation opened beyond exit_generations_max";
    SliceOldestOnly = "exit-queue", "a slice paid to the oldest generation first, not pro rata over those with shares waiting";
    SliceLeftoverNewest = "exit-queue", "the share a slice cannot split given to the newest generation";
    ExitMoveDoubles = "exit-queue", "a row that moves to the joining generation keeps its waiting shares in the old one too";
    SliceLeftoverToOne = "exit-queue", "the shares a slice cannot split all given to the oldest generation, not one each";
    ExitDustToReserve = "exit-claim", "the rounding a generation leaves added to the reserves, not to the fee pots";
    // Stage 2, run 2: the rate (C3) and its gate.
    RateBeforeBorrow = "rate", "the rate steps from createMarket, whatever is open (it has fallen to its floor before BORROW opens)";
    RateOneStepPerBlock = "rate", "one step of the rate per block instead of per period";
    // Stage 2, runs 2 and 3: borrowing and covers (2c, 2d). `K2Off` is held by
    // tests/k2.rs, the others by their vector family.
    K2Off = "", "K2's first sentence not applied: a trade takes a lend level the weakest position needs";
    K2aByRow = "payback", "K2a read by the generation's lend ROW and not by its lendable shares: a repayment's sale ends before a level whose LEND-kind orders are all no longer lendable (SL = 0), the reading before 19 Dec";
    K2aOff = "payback", "K2a not applied: a sale takes lendable levels while the weakest position is outside its line (since run 5 the one sale it can end is `payBack`'s; in the rule sets of earlier times, a trade's)";
    HoldSkipped = "", "K1a and K1b's last resort both skipped on the rules as they stand: a trade's legs begin while a weakest position is outside (it trips the check at K2a: held by tests/hand2.rs)";
    K1PassesOwn = "cover-before", "K1 passes over the sender's own position before a take (the rule before run 4)";
    PayBackCoversOwn = "payback", "payBack's K1 covers the sender's own position too";
    OwnCoverOverwritten = "cover-before", "a margin take writes back the position it read before K1 covered it (the cover of the sender's own position is lost)";
    LineAtPool = "", "M3 read at the pool as it stands instead of the reference reserves (a push inside one block moves the line)";
    DepthNotReached = "line", "depth counted from a level the position does not reach";
    CreationAtReference = "creation", "M4 (b) taken at the reference reserves instead of the pool as it stands";
    DebtLimitOff = "creation", "M4 (d) not tested: a borrow may take SD over the debt limit";
    LeastDebtOff = "creation", "M4 (e) not tested: a debt under the least debt may be created";
    PositionCapOff = "creation", "M4 (f) not tested: one position may owe more than the cap";
    ProtectWeakestOff = "creation", "M4 (g) not tested: a borrow may put another account's weakest outside its line";
    RepayLowersByAmount = "repay", "SD lowered by r instead of drop";
    ToMarginRepaysTwice = "repay", "toMargin repays a counted deposit apart from what it moved (two repayments)";
    SharesAfterDebt = "borrow", "a borrow's shares worked out after SD was raised";
    CoverOldestFirst = "cover-order", "a cover chooses the position that has owed longest instead of the weakest index's first entry";
    CoverWithoutCount = "cover-order", "a cover does not count the rows first (M1)";
    K1Unbounded = "hold", "K1 without its limit";
    // Run 5, the coordinator's decision on K1's order, 19 Dec: K1 takes turns.
    CoverFixedOrder = "turn", "K1 looks at the weakest position owing quote first and then base, always (the rule before K1 took turns): with one step an action a short waits behind a long that is outside at every step";
    TurnNotKept = "", "a cover step leaves K1's turn where it was";
    TurnNotSaid = "", "event 8 carries K1's turn as the action found it";
    // Run 5, the coordinator's 21:00 decisions, points 1 and 2 (K3's least cover; K1a).
    CoverNotToInside = "cover", "K3: a cover step takes a tenth of the debt (the rule before run 5; its parameter `cover_step_ppm` is struck), not the least that leaves the position inside";
    CoverOneShort = "cover", "K3: the search's last failing amount is taken, not the least that passed (rounded away from inside)";
    LegsPastBacklog = "hold", "K1a: a trade's own legs go on while a weakest position is not inside after K1";
    TakeOutPastBacklog = "hold", "K1a: money leaves a margin row, or a lend order leaves, while a weakest position is not inside";
    PayBackHeld = "hold", "K1a: `payBack` is stopped while a weakest position is not inside";
    ShortBooked = "hold", "H of 22:30, the service's rule in a state made by hand: a position K1 cannot cover in full is covered all the same, and K6 books (the service builds no such path)";
    TrialWithoutAction = "hold", "H of 22:30, the trial of a cover step as it was until 19 Dec: its amount is searched WITHOUT the action that follows (K1b), so where the step made ahead of an action is larger the trial says it can be covered in full and the step then books";
    AheadFromPot = "", "a cover made ahead of an action's legs pays that action's sender the pool's whole fee pot of the collateral token: a third party pays for the push (made for tests/adv.rs, `adv_weakest_nobody_else_below`)";
    TakeOutRefused = "hold", "K1a as it was before the 22:30 decision, E: `toSpot`, `withdrawMargin` and a lend order's `cancel` make no cover step and are refused `covers come first` while somebody is outside (a refusal undoes the covers: no press gets through)";
    BandTwice = "", "9b reads the band twice as wide as speed_ppm says (the band at 5%)";
    CoversAfterLegs = "cover-before", "cover steps not made before the action's own legs";
    EndedTradeRefused = "cover-before", "a trade K2 ends before its first leg is refused (`nothing done`), and K1's covers and the clock step go with it";
    AverageNotCarried = "cover-step", "the average not moved by the cover";
    CoverLevelsUnbounded = "cover-step", "a cover step takes from more than cover_levels_max levels";
    RewardFromPool = "cover-penalty", "the reward paid out of the pool's row";
    PenaltyUncapped = "cover-penalty", "the penalty not capped by what is left of the collateral";
    PenaltyToReserve = "", "K5: what a cover leaves of the penalty is added to the reserve, not the fee pot (held by tests/hand2.rs: I12's fee-pot equation in a leaver's step)";
    RewardInTwo = "", "K5: a cover's reward sent in two transfers (one more than section 6 allows a cover step; held by tests/hand2.rs)";
    WeakestByBorrowed = "line", "the weakest chosen by collateral over the atoms borrowed, not over debt shares (interest before a later borrow is not counted)";
    CoverFromSpot = "wall", "a cover step taking from a SPOT row";
    LossReserveFirst = "loss", "the loss taken from the reserve before the pot";
    LostUntold = "", "event 15 does not say what went to LOST (its last figure is 0)";
    LostUnanswered = "", "the query answers `lost` as 0";
    PayBackPenalty = "payback", "a penalty charged on payBack";
    InterestAfterStep = "interest", "interest charged at the rate after the step";
    InterestWholeGap = "interest", "interest charged for the whole gap, not for at most accrue_max";
    ToSpotByCreation = "m-move", "toSpot tested by the creation test";
    // Stage 2, run 4: the families `timeless-2`, `shares-2`, `rounding-2`.
    LineProduct128 = "rounding-2", "a 128-bit product in M3 (both sides of the line kept to their low 128 bits)";
    RepayBurnRoundsUp = "rounding-2", "a repayment burns debt shares rounded up";
    ShareTokenNotLent = "shares-2", "a market on a share token refuses borrowing (a test of what a token is)";
    ClockSweep = "timeless-2", "an action steps the clock of every market, not only the one it names (interest and a queue slice applied by a sweep)";
    // Stage 2, run 4: lending by people (2e).
    LendInMargin = "lend-place", "a lend order accepted in margin mode";
    LendTooSmallOff = "lend-place", "6L's least lend order not tested";
    LendKindPostOnly = "lend-place", "the query `me { orders { kind } }` answers `POST_ONLY` for a lend order (kind 2), as it did until 19 Dec; the schema's name is `LEND`";
    LendCountKept = "role", "the count of lend orders not lowered at a cancel";
    LenderBorrows = "role", "a lender may borrow (9m's `lender cannot borrow` not tested)";
    ThresholdAtPool = "threshold", "the pool's part taken at the pool's price instead of the reference";
    EarnStepUnbounded = "threshold", "the earning set jumps to the threshold at once (earn_step not applied)";
    FillNotSettled = "lend-earn", "a fill that does not settle the generation first (L1 at the size the change left)";
    EquityCutOff = "lend-earn", "the pool's cut of the interest not taken: the lenders get all of it";
    InterestNotTaken = "lend-earn", "a claim does not record the interest it paid (it is paid again)";
    OwedKept = "lend-earn", "OWED not lowered by the interest paid";
    InterestPoolUnchecked = "lend-earn", "the interest paid without asking whether the POOL row holds it";
    ExitPoolUnchecked = "exit-claim", "`claimExit` pays without asking whether the POOL row holds it";
    LinKeepsClosed = "lend-earn", "a generation that closed keeps its size in LIN";
    LeaveNotFree = "lend-leave", "a cancel accepted when not free";
    CancelKeepsInterest = "lend-leave", "a cancel does not pay the order's interest";
    CancelAllReadsOn = "lend-leave", "cancelAll reads on past the 64 orders it examines: all the sender's orders of the market, as before the bound";
    CancelAllTakesLocked = "lend-leave", "cancelAll cancels lendable orders that are not free";
    LeaveReadsFirst = "lend-leave", "a `cancel` reads L2 (free to leave) before the action's K1, as it did until 19 Dec: a lend order nobody needs once the action's covers are made is refused `notice needed`";
    // Run 5, the coordinator's 21:50 decision, C and D: NO THINNING. RETIRED with the two
    // batches of notices (commit 4954408f82, the measured alternative): NoticeNotThinned
    // (it is the rule now), NoRebase, RebaseWhenAllOut, RebaseEarly, RebaseWrongSide,
    // OldBatchDropped, OlderNotCounted, FoldNever, NoticeSpillOff, NoticeNotClamped.
    NoticeCountedLess = "notice", "a level leaves its shares under notice out of its count before they have left: a position that stands on a noticed order is covered before the notice's end";
    LeavesBeforeCovers = "notice", "a noticed order leaves at its end without the covers its leaving causes: a position that stood on it is left outside its line";
    LeavePastBound = "notice", "a noticed order leaves although the covers its leaving causes did not fit the action's cover steps: a position that needed it is left outside";
    NoticeEndFollows = "notice", "a change of notice_secs moves the ends of the notices that run (a notice's end is fixed when it is given)";
    NoticeRateOff = "notice", "notice_until not kept: the rate does not climb under a notice";
    EndNoticeEarly = "notice", "endNotice accepted before the notice has ended";
    LendEventsMissing = "lend-place", "events 9 and 11 not sent";
    // Stage 2, run 5: the coordinator's (xi) to (xv); (xii) withdrawn, W as written.
    RepayForNothing = "repay", "a repayment the action itself brought that lowers the debt by nothing is accepted (the rule before run 5: the atom goes to the pot)";
    // Run 5, the 19:40 line: a noticed order earns nothing.
    NoticedEarns = "notice", "an order goes on earning under its notice (the rule before run 5's shape (c))";
    NoticeNotSettled = "notice", "giveNotice does not fix what the order earned so far: it is lost";
    EndNoticeKeepsWeight = "notice", "endNotice does not take the order's shares out of its level's SN: the level's earning size stays short of its orders";
    FilledLenderNotTold = "role", "a lender whose lend orders were all filled is refused `lender cannot borrow`, not told to claim";
    // Run 5, the coordinator's 22:30 decisions A, B, C.
    ClockNoCover = "clock", "a clock step that charged interest is not followed by K1 (the rule before run 5's 22:30 decision): a position the interest put outside waits for an action that takes";
    ClockPassesOwn = "clock", "K1c passes over the sender's own position (the rule before the coordinator's 19 Dec 01:20 decision): a sender the clock step's interest put outside is not covered by his own action";
    InterestBoundOff = "interest", "a clock step charges its interest in full, also past what the weakest position can pay (the rule between 21:00 and 22:30)";
    InterestBoundAtLine = "interest", "the interest's bound is read at the weakest position's line (M3), not at what covers it in full: a position at its line stops the interest of everybody";
    InterestBoundOther = "interest", "the interest's bound is read from the position after the weakest in the index";
    InterestBoundExact = "interest", "C4b: the interest's bound asks I16's own test of the weakest, without the ppm more that covers the rounding of the positions beside it (the rule before 19 Dec 01:20)";
    InterestBoundOfOne = "interest", "C4b: the ppm more of the interest's bound is taken of 1,000,000, `ceil(1,000,000 / (min_position - 1))`, not of FF0 (the form before run 5's derivation, R1): 101 where 111 is needed at a penalty of 10%";
    SliceIgnoresDebtLimit = "exit-queue", "a slice of the exit queue takes the reserves down to what is lent, past the debt limit (the rule before run 5's 22:30 decision)";
    // Run 5, the coordinator's word on rule 15 (19 Dec): a repayment never weakens the position.
    RepayAnyPrice = "payback", "rule 15 as it was before run 5's word on it: `payBack` sells collateral at any price `worstPrice` lets it, under the position's own break-even too, and may leave its sender weaker";
    EvenWithoutFee = "payback", "rule 15's break-even is taken without the fee: the pool leg of a `payBack` runs on to the bare break-even";
    NothingSoldRefused = "payback", "rule 15 before the coordinator's readings of 19 Dec: a `payBack` whose sale sells nothing is refused `nothing done`, and its clock step and the covers that step made go with the refusal";
    EvenCodeOff = "payback", "a `payBack` its sender's own break-even ended says `stopped` 0, not 4";
    EvenCodeFirst = "payback", "where the band left pool trade undone and the own break-even ended the sale too, `stopped` says 4, not 3";
    EvenGuardOff = "payback", "rule 15's exact test is not asked: a leg whose rounding (the fee's atom) leaves the position weaker is made";
    ToSpotNoLine = "m-move", "`toSpot` and `withdrawMargin` do not test the line (M3): collateral leaves a position that is then outside it";
    InterestInTwo = "bounds", "a lend order's interest paid in two transfers (one more than section 6 allows a cancel, a claim or a move)";
    // THE DUE FIGURE (run 5, 19 Dec): no action fails because the POOL row cannot make a
    // payment that is not the action's purpose; what the row cannot pay is owed to the
    // account on its position row and claimed by `claimDue`.
    DueCancelRefused = "due", "a lend order's `cancel` or `cancelAll` is refused `pool is lent out` while the POOL row is short of the order's interest (the rule before the due figure)";
    DueInterestDropped = "due", "a leaving lend order's interest that the POOL row cannot pay leaves `OWED` and is written nowhere";
    DueOwedKept = "due", "a leaving lend order's unpaid interest goes to the account's due figure and `OWED` still counts it";
    DuePaidInPart = "due", "`claimDue` pays what the POOL row holds of a figure, not the whole of it or none";
    DueClaimUnasked = "due", "`claimDue` does not ask whether the POOL row holds the figure (the transfer fails in the ledger)";
    DueRowRemoved = "due", "a position row that holds nothing but a due figure is removed";
    ExcessUntested = "due", "a cover step sends its excess out of the POOL row without asking whether the row holds it (the rule before: one emptied row stops the market)";
    ExcessDropped = "due", "a cover step's excess that the POOL row cannot pay is written nowhere";
    ExcessOwedHeld = "due", "a cover step's excess that is left owed is counted in the position's holding too";
    ClaimRefusedWhole = "due", "a `claim` that has proceeds to pay or an order to remove is refused whole, `pool is lent out`, while the POOL row is short of the order's interest (the rule before)";
    BorrowRowUnasked = "due", "a margin take's borrow is sent without asking whether the POOL row holds it: where it does not the take is refused in the ledger's words (the alarm `fault: row`), not `pool is lent out`";
    RowAlarmOff = "", "the alarm `fault: row` is taken out: the ledger's refusal of a transfer that is not the sender's own payment comes back in the ledger's words, as before 19 Dec (the streams let it pass as a refusal)";
    ClockFigureUnchecked = "", "C4 asks only whether `SD` takes the interest (the rule before 19 Dec): where the pot, `OWED` or `A` would pass its type the clock step answers `overflow`, and with it every action of the market";
    InterestHalfCharged = "", "interest that does not fit one of the figures it feeds is charged figure by figure, wherever it fits (the debt charged and the pot not credited)";
    ExcessFitUnasked = "", "a cover step's owed excess is added to `DUE` and the position's figure unasked: where it does not fit the cover step answers `overflow`";
    ExcessKeptDropped = "", "an excess that does not fit `DUE` is written nowhere: it does not stay in the reserve it was raised from";
    LevelEndsCover = "", "the whole reading before 19 Dec: a cover takes any level whatever its price, and a level of which it can pay nothing ends its sale as out of collateral: K6 takes all that is left and books the rest";
    CoverPaysAnyLevel = "", "the pool's own reach taken out alone: a cover takes a level the pool's price has not reached, at whatever price it names";
    LevelFigureUnasked = "", "a cover's fill at a level is made without asking whether the level's figures take it: where the accumulator would pass its type the step answers `overflow`";
    DryCoverUnsaid = "", "a cover step that was due and sold nothing at a pool that can sell none of the token is not said (`dry`): the step check passes it";
    LegReadsWholeReserve = "band", "a trade's pool leg pays out a token down to what is lent of it, `R[t] >= SD[t]` (the reading before 19 Dec): it may leave the pool less above its floor than is lent, so that a cover of all of it cannot be made";
    SliceUnaskedI16 = "", "the exit slice's cut does not ask whether the weakest positions can still be covered in full (the rule before 19 Dec's ruling C): one slice may thin the pool past what a cover can buy";
    LineFloorUnread = "line", "the floor is not read where the tokens are asked at the pool as it stands (C4b's tokens test, the slice's test there): a clock step's interest is charged down to `R + B = SD`, under what the pool can sell";
    LineFloorAtAverage = "line", "M3 asks `z >= floor` at the average too (ruling C's reading (alpha), as first built): at a pool a trade left at `R - floor = SD` every position owing the token is outside its line whatever it holds, and is covered whole";
    DebtLimitOfReserve = "creation", "the debt limit is read of the pool's whole reserve, not of the reserve above its floor (before 19 Dec's ruling C): by 9m's borrow, the slice's cut, C3's `at its limit` and the leaver's-wait trial";
    InterestPastSellable = "", "C4b does not ask whether the tokens are there at the pool as it stands: a clock step's interest may put what is lent over what the pool can sell above its floor";
    ClockK1ChargedOnly = "", "K1c follows only a clock step whose interest was due (before 19 Dec's ruling C): a position the slice's thinning put outside waits for the next step that charges or the next taker";
    TakeFeeRoundsDown = "take-pool", "a take's fee rounded down";
    TakeSkipsLevels = "take-level", "a take passes over the book's levels and fills from the pool alone";
}

/// A set of planted faults. Run 5, 19 Dec (the coordinator's "widening the planted-fault
/// set: yes"): the enum counts in a `u16` and the set holds `Faults::ROOM` (512) of them;
/// it held 256 and stood at 254. Nothing else changed: a set is still a `Copy` value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Faults(pub [u128; 4]);

impl Faults {
    pub const NONE: Faults = Faults([0; 4]);
    /// How many faults a set can hold.
    pub const ROOM: usize = 4 * 128;
    fn place(f: Fault) -> (usize, u128) {
        let i = f as u16 as usize;
        (i / 128, 1u128 << (i % 128))
    }
    pub fn has(self, f: Fault) -> bool {
        let (word, bit) = Faults::place(f);
        self.0[word] & bit != 0
    }
    pub fn with(mut self, f: Fault) -> Faults {
        let (word, bit) = Faults::place(f);
        self.0[word] |= bit;
        self
    }
    pub fn without(mut self, f: Fault) -> Faults {
        let (word, bit) = Faults::place(f);
        self.0[word] &= !bit;
        self
    }
    pub fn one(f: Fault) -> Faults {
        Faults::NONE.with(f)
    }
}

// The set has room for every fault (a build fails here before a fault could fall outside it).
const _: () = assert!(Fault::ALL.len() <= Faults::ROOM);
