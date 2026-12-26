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
    FirstSampleFromNothing = "clock", "a market made between two whole samples starts its running sum at nothing: its first sample is far too low and its deviation huge for hours";
    DeviationNotStepped = "clock", "the clock step moves the average and leaves the deviation's three figures as they were";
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
    ClockTwice = "proportion", "an action's clock step is made again in the instant of an earlier one, as if an hour had passed: an entry that follows a poke in the same block runs the queue's slice a second time, and the answer of the read between them is no longer exact";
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
    EnterFigureStale = "proportion-enter", "enterInProportion reads its figure before the action's clock step (stage 2): the entry is made with a figure of rows that have moved";
    EnterNotNetted = "proportion-enter", "an entry in proportion does not net against the exit queue first (4n, stage 2)";
    EnterClockBeforeChecks = "", "enterInProportion makes its clock step before `no market`, `not this market's token` and `zero amount` (stage 2; held by tests/hand2.rs)";
    CheckEnterFromBefore = "", "IN THE STEP CHECK: an entry in proportion is compared with the figure of the rows as the action found them, before its clock step (stage 2; held by tests/hand2.rs)";
    CheckEntryRefusedQuiet = "", "IN THE STEP CHECK: an entry accepted where its own clock step is refused by the plain rules passes the check quietly (a branch no play reaches, only a state made by hand; held by tests/hand2.rs)";
    // Held by the stress driver (packages/user/Ex/stress), not by a vector family.
    JoinRoundsUp = "", "a joining order's shares rounded up (the others' remainders fall)";
    TradedQuoteWithFee = "", "traded.quote includes the fee";
    SweepToFirstMarket = "", "E5's sweep added to the fee pot of market 1 whatever the market";
    // Margin, part 2 (src/margin.rs): positions, interest, the rate. Held by tests/margin.rs
    // unless a family is named.
    MgFiledAbove = "", "a position filed on the step above its collateral";
    MgOpeningAtOne = "", "the opening test without the 1.25";
    MgInterestByTheHour = "", "interest for whole hours only";
    MgRateLimitIgnored = "", "at the debt limit the rate steps by utilisation, as below it";
    MgRateOneStep = "", "one rate step, however many periods passed";
    MgPaymentRoundsUp = "", "a payment's units rounded up";
    MgInterestNotBooked = "", "interest charged to the debt and booked to nobody";
    MgOwesBoth = "", "a loan of the other token while one is owed";
    MgMinBorrowOff = "", "a loan under the least";
    MgUnitsRoundDown = "", "a loan's units rounded down";
    MgCostNotKept = "", "what the position cost is not written";
    MgResidualDropped = "", "the rounding of a payment booked nowhere";
    MgStepsMaxOff = "", "more occupied steps than the cap";
    MgStepsNoTop = "margin", "`stepsMax` is taken over the most rule 21 allows: any number of groups a token";
    MgPoolAfterTrade = "margin", "the opening test reads the pool after the action's own trade";
    MgStepCapOff = "", "a step holds any debt";
    MgDebtLimitOff = "", "a loan past the debt limit";
    MgOutUntested = "", "collateral leaves the margin row whatever it backs";
    CvAlwaysWhole = "cover-stream", "a due step is covered whole where a part is enough";
    CvRatioNotWritten = "cover-stream", "after a cover in part the step keeps its number's figure";
    CvRatioNoHair = "cover-stream", "the ratio a cover in part writes is not taken a hair down";
    CvChargeDropped = "cover-stream", "a cover takes no charge";
    CvChargeDoubled = "cover-stream", "a cover takes the charge twice";
    CvDueSkipped = "cover-stream", "the lowest step past its line is passed over";
    CvAfterAction = "cover-stream", "covers are made after the action's own effect";
    CvAtPoolPrice = "cover-stream", "the covered pay the pool's price before the purchase, not what it cost";
    CvNoDefaultSilent = "", "the no-default check says nothing";
    CvAverageStays = "cover-stream", "the slow average does not go with a cover's purchase from the pool";
    CvGapIgnored = "cover-stream", "interest over a gap is charged at once; a step it made due inside the gap is covered at its end";
    CvCollateralStays = "cover-stream", "the covered keep in their rows what the cover cost";
    CvLineOff = "", "the read of the forced-cover price answers one atom under the least reserve that holds";
    CvFiledAtLadder = "cover-filing", "a position is filed on a step whose written ratio is above its collateral";
    CvNoCross = "cover-stream", "whole covers of both tokens in one round do not pay each other: each buys all it owes";
    CvFeeOnCrossed = "cover-stream", "a whole cover pays the market's fee on the part the other token's cover paid too";
    CvSurplusTaken = "cover-stream", "what a whole cover leaves of a group's counted collateral is not left to its members";
    CvFillsUnpaid = "cover-stream", "the orders a cover bought from are not paid: the pool's row keeps it";
    CvChargeNotBooked = "cover-stream", "a cover's charge is taken from the covered and counted in no pot";
    CvDustNotBooked = "cover-stream", "what a cover's rounding leaves is taken and booked nowhere";
    CvNoLevelLimit = "cover-limit", "a cover's purchase has no level limit: it buys from every order on its way";
    CvLimitStopsShort = "cover-limit", "at the level limit a cover's purchase ends: what is still to buy is not bought from the pool";
    ChaseNotWritten = "chase", "a cover that bought from the pool writes no chase row";
    ChaseTopForgotten = "chase", "a cover inside a standing window takes the pool's price before it for the top, though the standing price is further";
    ChaseFallNotStraight = "chase", "the standing price stays at the top until the window ends, not falling in a straight line";
    ChaseWindowOff = "chase", "the row still speaks at the window's last second";
    ChaseEventNotSent = "chase", "a chase row is written and event 7 is not sent";
        ChaseZeroWrites = "", "with `chaseWindow` 0 a cover writes a chase row all the same";
    ChaseBandOffByOne = "chase", "each no chase band begins where the next one should";
    ChaseCapOff = "", "a no chase band pays more than 900,000 ppm";
    ChaseDropsSurcharge = "chase", "while a chase row stands a pool leg pays the no chase bands alone, also where the surcharge's band is the greater";
        ChaseReadDropsEnded = "chase", "the market's read leaves out a chase row whose window has ended";
    ChaseBandsEachRound = "chase", "a take lays the no chase bands out again at every round, from the reserve as it then stands";
    CvCostEvenly = "cover-stream", "the groups of a whole cover pay equal shares of what was sold, not by what each owed";
    CvSurplusToFirst = "cover-stream", "what a whole cover leaves of a group goes to its first member, not to each by his units";
    MgCollateralPooled = "", "a loan's collateral is moved to the pool's row";
    MgLineAtSpot = "", "the line reads the pool as it stands, not the slow average";
    MgLadderEndsAtT = "", "the ladder ends at the tested model's 700 steps";
    MgOrderLoanAtFill = "", "a margin order's loan is not taken when it is posted";
    MgRestCounted = "", "what rests in a margin order is counted as collateral";
    MgClaimToSpot = "", "a margin order's proceeds are paid to the spot row";
    MgBorrowsAll = "", "a margin take borrows all it hands over, whatever its row holds";
    MgEarnedNotCounted = "", "interest charged so far is left out of a share's worth at entry";
    MgRepayHeldToOpening = "", "an action that borrows nothing and takes nothing out is held to the opening test";
    MgLadderFigureOff = "", "the ladder's figure of step 300 is one more than the tested model's";
    MgStepNotLeft = "", "a position filed again stays counted on the step it left";
    MgCostStaysAtPayment = "", "a payment leaves what the position cost as it was";
    MgDebtEventLate = "", "event 11 is not sent for a clock step's interest";
    MgPositionEventSkipsMoves = "", "event 10 is not sent when only the margin rows changed";
    // 21 Dec: the arithmetic a service calls, each one writing (src/margin.rs). Held by
    // tests/margin.rs.
    MgFirstUnitsPlain = "", "the first loan of a token gets one unit an atom, not 2^16";
    MgPartRoundsUp = "", "the part of a position's principal and cost that a payment takes is rounded up";
    MgFetchedRoundsUp = "", "what a loan fetched of the action's receipt is rounded up";
    MgRestBidFetchedUp = "margin", "what a loan resting in a bid will fetch at the order's price is rounded up";
    MgRestAskFetchedUp = "margin", "what a loan resting in an ask will fetch at the order's price is rounded up";
    MgRatePeriodBegun = "", "a rate period that has begun counts as a whole one";
    MgRateTimeToNow = "", "the rate's periods are counted up to now: the part of a period that has passed is lost";
    // 23 Dec: a rate and a bound `setParams` moved past it: the family `rate`, one for each
    // line of the step check (`check2::check_step`).
    MgRateLimitNotHeld = "rate", "at the debt limit the rate's step up is held to nothing: a rate over its ceiling climbs on";
    MgRateParamsPull = "rate", "`setParams` brings a rate over the new ceiling down to it at once";
    MgRateStepPastCeiling = "rate", "a step up is not held to the ceiling";
    MgRateStepPastFloor = "rate", "a step down is not held to the floor";
    MgRateParamsFirst = "rate", "where the margin part is open, the new settings of `setParams` are in force in the action's own clock step";
    MgLentWithInterest = "", "what the pool has lent counts the interest charged so far";
    // 21 Dec: a margin order's loan between its two parts (`margin::loan_split`), and the
    // refusal of a pool's row asked for what it has lent.
    MgSplitLoanFirst = "margin", "of a margin order that trades and rests, the loan trades first and the row's own funds rest";
    MgSplitAllRests = "margin", "the whole loan of a margin order is counted to the part that rests";
    MgLentOutUnsaid = "margin", "a pool's row asked for more than it holds while it has lent is not refused as lent out: the transfer is tried";
    // 21 Dec: the final `me.orders` answer (src/vector.rs): the kind as placed, the mode apart.
    MgFinalKindOfRow = "margin", "the final answer names an order's kind from the number its row keeps: a margin order placed STANDARD is said POST_ONLY";
    MgFinalKindStandard = "margin", "the final answer names every margin order STANDARD";
    MgFinalModeSpot = "margin", "the final answer says SPOT for a margin order";
    // Stage 2 (vectors-2.md): the fault each family names, for the sub-stages built (2b, 2f).
    AverageAfterTrade = "clock", "the average fed the price AFTER the block's first trade";
    BandOnLevelLegs = "band", "the band applied to level legs";
    LimitLegByBase = "band", "a buy leg the limit cuts pays for its base atoms alone: the quote reserve ends under the limit";
    SurchargeToFeePot = "surcharge", "the surcharge of a pool leg booked to the fee pot: the surcharge pot stays empty";
    BandRateOfBandBefore = "surcharge", "every band of the surcharge pays the rate of the band before it";
    CapOnSurchargeAlone = "surcharge", "the cap bounds the surcharge alone, not the market's fee and the surcharge together";
    BandsFromPool = "surcharge", "the surcharge's bands measured from the pool's own price instead of the average";
    SurchargePotLeftOut = "surcharge", "a leaver is paid nothing of the surcharge pot";
    SurchargeEventNotSent = "surcharge", "event 9 is not sent when the surcharge pot moved";
    HandOverByPrice = "surcharge", "a take's pool leg is left for an order by the price alone, whatever its band charges";
    EnterHandOverByPrice = "surcharge", "an entry's conversion is left for an order by the price alone, whatever its band charges";
    GridFromPool = "grid", "the grid's distance measured from the pool's own price instead of the average";
    GridOneBitMore = "grid", "an order's price may have one significant bit more than its distance from the average allows";
    GridNearToo = "grid", "near the average too an order's price may not use its last bit";
    LevelLegStopsAfterCut = "band", "after the limit cut a take's pool leg, an order resting further out is not taken";
    LevelLimitNotSaid = "stopped", "a take the level limit ended says `stopped` 0";
    NameNineAccepted = "names", "a market's short name of nine characters is accepted";
    NameLowercaseAccepted = "names", "a lowercase letter is accepted in a market's short name";
    NameSymbolAccepted = "names", "a character that is neither a capital letter nor a digit is accepted in a market's short name";
    NameCheckedAfterExists = "names", "a market's short names are asked only after `market exists`";
    NamesSwapped = "names", "the market's row keeps the two short names the wrong way round";
    NamesNotInEvent = "names", "event 0 says no short names";
    ExitNoCarry = "exit-queue", "paying by whole shares with no carried fraction";
    EntrantMintedTwice = "exit-net", "the entrant's shares minted twice";
    BurnAtSlice = "exit-claim", "burning at the slice instead of at the claim";
    // Stage 2, more: one per rule at least.
    OpenAnySender = "open-bits", "setOpen by anybody";
    KeptBitCleared = "open-bits", "BAND or QUEUE cleared once set";
    MgOpensWithoutBand = "open-bits", "margin opens without the clock's protections";
    ParamsAnySender = "params", "setParams by anybody";
    ParamsBeforeClock = "params", "the clock step of setParams run with the new values";
    ClockIgnoresGap = "clock", "the average moved as if one second had passed, whatever the gap";
    RefFromPool = "band", "the band measured from the pool's own price instead of the average";
    StoppedNotSaid = "band", "stopped = 3 not said when the band left pool trade undone";
    SliceIgnoresGapCap = "exit-queue", "a slice paid for the whole gap";
    SliceIgnoresFloor = "exit-queue", "a slice may take a reserve under its floor";
    UnitsNotProRata = "exit-queue", "a later leaver's stake not scaled by the queue's units per share";
    ClaimPaysAgain = "exit-claim", "taken not raised by a claim";
    CancelKeepsStake = "exit-claim", "cancelExit returns the shares and keeps them in the queue's figures";
    ExitDustKept = "exit-claim", "the last row of a closed queue generation does not sweep its rounding";
    SlicePaysLeavers = "bounds", "a slice sends every leaver their part";
    QueueEventDifference = "events-2", "event 12 carrying the shares that left instead of the shares that wait";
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
    BandTwice = "", "9b reads the limit twice as far as speed_ppm says";
    // Stage 2, run 4: the family `timeless-2`.
    ClockSweep = "timeless-2", "an action steps the clock of every market, not only the one it names (a queue slice applied by a sweep)";
    TakeFeeRoundsDown = "take-pool", "a take's fee rounded down";
    TakeSkipsLevels = "take-level", "a take passes over the book's levels and fills from the pool alone";
    // The tape (src/tape.rs, 21 Dec): a forced cover is a row of it. The vectors hold events,
    // not the ring's rows: all but the first are held by tests/tape.rs.
    TpCoverSeqNotTaken = "cover-stream", "a cover reads the next number of its block's tape and does not take it: the cover or the trade made next in the block carries the same seq";
    TpCoverNotKept = "", "the ring keeps no row for a cover: a read after the block answers the trades alone";
    TpCoverUnmarked = "", "a cover's row in the ring is marked as a trade's";
    TpTradeMarked = "", "a trade's row in the ring is marked as a cover's";
    TpCoverSideTurned = "", "a cover's row has its side turned: a purchase where quote was owed, a sale where base was owed";
    TpCoverAmountsTurned = "", "a cover's row has its two amounts the wrong way round";
    TpCoverPxOfPool = "", "a cover's row carries the pool's price after it, as a trade's does, not what was sold over what was bought";
    TpCoverBlockTime = "", "a cover's row carries the block's time, not the cover's own (event 13's `time`)";
    TpBeforeInclusive = "", "the read's `before` answers the row of that seq too: a page begins with the row the last one ended with";
    TpBeforeSkipsOne = "", "the read's `before` passes over the newest row under it: that row is in no page";
    TpRingOneMore = "", "the ring keeps one row more than its 240";
    TpCoverZeroRowKept = "", "a cover one of whose amounts is 0 gets a row on the tape all the same, at a price of 0";
    // Covers by the group's record (22 Dec): the hand-over. One for each kind of action
    // that must bring the sender's position to date first; then the arithmetic.
    CaTakeUnhanded = "", "a margin take goes on from the sender's position as its row stands: nothing is handed over first";
    CaPlaceUnhanded = "", "a margin order is placed from the sender's position as its row stands: nothing is handed over first";
    CaClaimUnhanded = "", "a claim of a margin order goes on from the sender's position as its row stands: nothing is handed over first";
    CaCancelUnhanded = "", "a cancel of a margin order goes on from the sender's position as its row stands: nothing is handed over first";
    CaCancelAllUnhanded = "", "a cancelAll that reaches a margin order goes on from the sender's position as its row stands: nothing is handed over first";
    CaInUnhanded = "", "toMargin goes on from the sender's position as its row stands: nothing is handed over first";
    CaOutUnhanded = "", "toSpot goes on from the sender's position as its row stands: nothing is handed over first";
    CaKeptForgotten = "", "a position is brought to date with its units as its row has them, whatever its group's covers took";
    CaUnitsRoundDown = "", "a position's units are rounded down when it is brought to date: to the borrower";
    CaLeftoverKept = "", "what the roundings left of a group's units stays in the token's units when the group's last member leaves: nobody's";
    CaNoSpare = "", "a cover in part keeps no spare units for its members' roundings";
    CaKeptNotCut = "", "a cover in part leaves the group's running figure where it was";
    CaOwedNotCounted = "", "what the covered have not handed over is not counted as owed to the pool's row";
    CaEventAtCover = "", "the covered account's event 15 carries the time and the number of the action that handed over, not the cover's own";
    CaSeenNotWritten = "", "a hand-over leaves the row's count of covers seen where it was: the same covers are handed over again";
    CaReadStale = "", "the read of a position answers its row as it stands, whatever its group's covers took";
    CaLineReadStale = "", "the read of the forced-cover price answers for a position whose group was covered whole, from its row as it stands";
    CaSweepUnbounded = "", "an action hands over for every position that is behind, however many: its work grows with the group";
    CaSweepLiveFirst = "", "the collection takes the groups covered in part before those covered whole";
    CaCountedAtLadder = "", "a position brought to date counts its collateral at the ladder's figure of its step, whatever a cover wrote there";
    CaPartsNotKept = "", "a cover in part does not add to its group's running sums of what the covers bought and charged: a member's event says nothing of them";
    CaPaidDueForgotten = "", "what the pool's row could not pay the orders a cover bought from is recorded nowhere: the PAID row stays short of it";
    CaPaidDueNotFirst = "", "a hand-over does not pay the PAID row what the pool's row owes it: the orders wait though the pool's row holds it";
    RaAtomsNotCounted = "", "the filing counts all the collateral the margin row holds: no atoms are kept for a cover's own roundings";
    RaDebtNotCounted = "", "the filing counts the collateral for what is owed alone, not for the atom more a cover buys when it rounds the debt up";
    RaNotLocked = "", "the atoms the filing did not count are not written as the group's: no cover finds them";
    RaSpentInPart = "", "a cover in part folds its group's rounding allowance into the collateral it leaves counted: the group stands at its line with none";
    JnLowest = "", "no step is free: he joins the group in use that counts the least collateral, not the nearest under what he has";
    JnHigher = "", "no step is free: he joins the nearest group in use above him, which counts more collateral than he has";
    JnFigureOff = "", "no step is free and every group counts more than he has: the refusal's figure forgets the atoms no test counts";
    JnAlways = "", "he joins a group in use though a step is free";
    JnExtraLocked = "", "no step is free: only a loan joins a group in use; a take-out of what he holds beyond his group's count is refused";
    JnQuoteFreeStep = "", "the forced-cover price quoted before he confirms is worked out as if a step were free, not for the group he would join";
    CaRefusedAtMost = "", "an action at the most it may collect is refused whole and keeps none of the hand-overs it made (the rule before 25 Dec): sent again it finds the state it found";
    CaCollectedNone = "", "an action at the most it may collect that handed over for nobody is accepted as a collection all the same: a collection of nothing, and sending it again gets no further";
    CaCollectedNotKept = "", "an action accepted as a collection only says how many it handed over for and keeps none of it: sent again it finds the state it found";
    CaCollectedNoClock = "", "an action accepted as a collection only keeps its hand-overs and not its market's clock step";
    CaReadCollected = "", "the read of the forced-cover line an action would leave answers, for an action that would collect only, the line the collection leaves and not that it would collect: a quote to be taken for the line after what was asked";
    CaManyUnitFewer = "", "a position brought to date for more than one cover stands one unit under what the one arithmetic gives";
    CaUnitOver = "", "a position brought to date for a cover stands one unit over what the one arithmetic gives";
    CaAtomBack = "", "a covered row keeps one atom of collateral more than its units count: an atom is handed to a member";
    CaAtomTaken = "", "a covered row keeps one atom of collateral fewer than its units count";
    CaTwoAtomsTaken = "", "a covered row keeps two atoms of collateral fewer than its units count";
    CaPartOver = "", "a hand-over says its part of what the covers bought one atom over";
    CaSpareOver = "", "a cover in part keeps one spare unit more than one a member but one";
    CaDustElsewhere = "", "the atoms a cover finds kept for its members' roundings go to the fee pot, not to the pool's rounding";
    CaManyAtomsTaken = "", "a row brought to date for more than one cover keeps two atoms of collateral fewer than its units count";
    CaPrincipalOver = "", "a position brought to date for a cover keeps one atom of principal more than a payment of the units covered leaves";
    CaCostLower = "", "a position brought to date for a cover keeps one atom of cost fewer than a payment of the units covered leaves";
    CaManyPrincipalLower = "", "a position brought to date for more than one cover keeps two atoms of principal fewer";
    CaManyPartUnder = "", "a hand-over for more than one cover says its part of what the covers bought one atom under";
    CaChargePartOver = "", "a hand-over says its part of what the covers charged one atom over";
    CaLeftOver = "", "a member of a group covered whole keeps one atom more than his part of what the cover left";
    CaLeftUnder = "", "a member of a group covered whole keeps one atom fewer than his part of what the cover left";
    CaStartTwoUnder = "", "a cover in part starts from two atoms a member under what its group holds for certain";
    CaPartSmaller = "", "a cover in part takes one part of 2^20 less than the least that holds";
    CaSlackOver = "", "a cover in part marks one atom more of its group's count as kept for roundings than one a member but one";
    CaPriceFromRow = "", "the pool's price, its leg of a trade, its bands and its stop are worked from its reserves less what its row has yet to be handed, not from its book";
    CaExecutesFirst = "", "an action whose payment needs more than a row holds while covered borrowers are behind collects nothing for it: the transfer is tried";
    CaCollectsPastMost = "", "an action collects for its payment past the most one action may: for as many as its payment needs";
    CaCollectsMore = "", "an action collects for its payment from one more than it needs";
    CaOldRefusal = "", "an action at the most it may collect with nobody to hand over for is refused with the old text `pool is owed collateral`";
    CaMostAnyNumber = "", "`collectMost` is accepted over the most rule 21 allows";
    CaReadPastMost = "", "the read of what the pool can pay in one action counts the hand-overs of everybody who is behind, past the most one action makes";
    CaReadForgetsPot = "", "the read of what the pool holds once everybody has handed over forgets what its row owes the orders' row";
    CaLentNotAtOnce = "", "a payment that all the covered owe the pool's row would not bring it is not refused as lent out at once: the action collects to the most first";
    CaClaimPaysPastPot = "", "a claim at the most its action may collect is paid an atom more than the row the orders are paid from holds";
    CaRemainderLost = "", "what a claim paid in part leaves unpaid of the order's part by its shares is written nowhere";
    CaRemainderTwice = "", "the claim that pays what an earlier one left unpaid leaves it written on the order's row: it is paid again";
    CaUnpaidUnsaid = "", "what a claim left unpaid on an order changes and event 18 does not say it";
    DpOff = "cover-deposit", "a deposit of collateral is filed by the ladder as every action of his own is, under the figure a cover wrote for his group where it does not reach the next step (the rule before 22 Dec, 08:30)";
    DpAtomCounted = "", "a deposit that leaves him on the group he stood on counts an atom of what he put in as his group's";
    DpSlackDropped = "", "a deposit that leaves him on the group he stood on drops the atoms the group keeps for its members' roundings";
    DpSpareNotBack = "", "a deposit by the last member of a covered group puts him back on it, and not the units of the group that nobody answers for";
    DpNeverUp = "cover-deposit", "an action that makes him no weaker leaves him on the group he stood on though it reaches a higher step";
    DpAnyAction = "", "whatever his own action is, it leaves him on the group he stood on where it would file him no higher and his row holds what the group counts for him (a loan and a margin order that rests his own too)";
    DpAtomGained = "", "an action that leaves him on the group he stood on pays an atom of the pool's row into his margin row";
    RpOff = "cover-payment", "only a deposit of collateral leaves him on the group he stood on; a payment back, a buy-back, a cancel and a claim of his own are filed by the ladder, under the figure a cover wrote (the rule of 22 Dec, 08:30)";
    RpAtomKept = "", "back on the group he stood on after a payment, he is counted an atom more than his units at its figure";
    RpUnitsStay = "", "the group he joins again after a payment keeps the units he paid back";
    RpSpareNotBack = "", "the last member of a covered group joins it again after a payment, and the units of the group that nobody answers for stay out of the token's units";
    RpShortStays = "", "after a payment he joins the group he stood on again though his margin row does not hold what it counts for the units he has left";
    RpShortStands = "", "with nothing paid back he is left on the group he stood on though his margin row holds less than it counts for him";
    OutOff = "cover-withdrawal", "a move out of the margin row is filed by the ladder whatever leaves: what no group counts cannot go back to his wallet while he stands at the figure a cover wrote (the rule before 22 Dec, 11:30)";
    OutCountedAtom = "cover-withdrawal", "a move out of the margin row may take one atom that his position counts and leave him on the group he stood on";
    OutSlackDropped = "", "a move out that leaves him on the group he stood on drops the atoms the group keeps for its members' roundings";
    OutLadderFirst = "", "a move out of what no group counts files him on the ladder's own step, under the figure a cover wrote, wherever that step is not past the line";
    OutUp = "", "a move out of what no group counts files him on a higher step where what his row still holds reaches one";
    FeeFloorOff = "surcharge", "a pool leg pays the tested figure alone, fee and surcharge held to the cap: less than the market's fee where the fee is over the cap or the cap was set under it (the rule before 22 Dec, 17:12)";
    FeeFloorAtCap = "surcharge", "the least a pool leg pays beyond the average is the cap, not the market's fee: a fee under the cap is raised to it";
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
