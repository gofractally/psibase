//! Planted faults: each bends ONE place of the model without changing any
//! interface. The vector runner and the tests switch one on and must then
//! fail (vectors/README.md: "no vanity vectors"). None is on unless asked.

macro_rules! faults {
    ($($name:ident = $family:literal, $what:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum Fault { $($name),* }
        impl Fault {
            pub const ALL: &'static [Fault] = &[$(Fault::$name),*];
            pub fn name(self) -> &'static str { match self { $(Fault::$name => stringify!($name)),* } }
            /// The vector family that must catch it ("" = caught by a test of the crate only).
            pub fn family(self) -> &'static str { match self { $(Fault::$name => $family),* } }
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
    // Rule 6's test of a remainder against the pool: the hand-over's test AND a pool leg the take
    // would make within its price on the reserves as they stand (`buy_leg_within`, `sell_leg_within`).
    RestAskByHandOver = "rest", "a sell's remainder is tested against the pool by the hand-over alone: where the order's own limit ended the take, the atom that limit refused counts as room and the remainder is returned";
    RestBidByHandOver = "rest", "a buy's remainder is tested against the pool by the hand-over alone: where the order's own limit ended the take, the atoms that limit refused count as room and the remainder is returned";
    LegWithinByPriceNow = "rest", "whether a pool leg is within a price is judged by the pool as it stands, not as the least leg would leave it";
    SellLegWithinOneAtom = "rest", "a sell's least leg is taken to be one base atom where the pool pays nothing for one: a remainder is returned although the take makes no such leg";
    LegWithinLastAtom = "place", "the pool's last base atom counts as a leg a buy would make";
    LegWithinNever = "place", "no pool leg is ever within a price: nothing placed ever meets the pool";
    PostOnlyCrosses = "place", "post only does not test crossing";
    // Post only asks the pool one thing: would the take make a pool leg within the price.
    PostOnlyByHandOver = "place", "post only is tested against the pool by the hand-over's room alone: refused where the same order placed plain trades nothing, accepted where it buys the pool's one atom within the price";
    PostOnlyPoolNeverMet = "place", "post only is never refused for the pool";
    PostOnlyPaidNothing = "place", "post only is refused where a sell of one base atom is within the price though the pool pays nothing for it";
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
    // Rule 4c, `enterInProportion`.
    EnterProportionTakesAtMost = "proportion-enter", "enterInProportion enters with atMost of the other token instead of the proportion (the leg rule 4 then makes is refused)";
    EnterProportionSells = "proportion-enter", "enterInProportion enters with atMost and sells the excess as enterPool would";
    EnterProportionRoundsDown = "proportion-enter", "enterInProportion's other amount rounded down";
    EnterProportionSidesSwapped = "proportion-enter", "enterInProportion's other amount taken from the pool's two rows swapped";
    EnterProportionOrderSwapped = "proportion-enter", "enterInProportion enters each of its two amounts on the other token's side";
    EnterProportionAtMostIgnored = "proportion-enter", "atMost of enterInProportion not tested";
    EnterProportionReturnedKept = "proportion-enter", "enterInProportion answers rule 4's `returned` instead of nothing";
    EnterProportionLegNotRefused = "", "enterInProportion does not refuse a leg (with EnterProportionTakesAtMost: a silent sale)";
    // Held by the stress driver (packages/user/Ex/stress), not by a vector family.
    JoinRoundsUp = "", "a joining order's shares rounded up (the others' remainders fall)";
    TradedQuoteWithFee = "", "traded.quote includes the fee";
    SweepToFirstMarket = "", "E5's sweep added to the fee pot of market 1 whatever the market";
}

/// A set of planted faults.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Faults(pub u128);

impl Faults {
    pub const NONE: Faults = Faults(0);
    pub fn has(self, f: Fault) -> bool {
        self.0 & (1u128 << f as u8) != 0
    }
    pub fn with(self, f: Fault) -> Faults {
        Faults(self.0 | (1u128 << f as u8))
    }
    pub fn without(self, f: Fault) -> Faults {
        Faults(self.0 & !(1u128 << f as u8))
    }
    pub fn one(f: Fault) -> Faults {
        Faults::NONE.with(f)
    }
}
