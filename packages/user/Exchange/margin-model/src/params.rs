//! Every number the design note has not fixed, and every rule it marks as
//! unconfirmed, is a field here. Nothing of the kind is a constant in the model.

/// Where the band's edge lies (note section 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandEdge {
    /// The worst position's ratio taken as a price (the author's recommendation).
    RMin,
    /// The price at which a cover of all debt against the relay alone would end.
    RelayCover,
}
/// How the lenders' part of interest is shared inside the band (section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayRule {
    /// In proportion to size; the far edge earns the same per unit as the best price.
    BySize,
    /// Only the orders nearest the price, up to the amount lent by orders.
    NearestFirst,
}
/// Which bound decides the covers when a redemption takes effect (section 4a; review r3 D3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedemptionBound {
    /// Relay plus band, as every other cover.
    Maintenance,
    /// The relay alone, as section 4a's arithmetic is written.
    RelayOnly,
}
/// What reserves a redemption is paid from (section 4a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedemptionPay {
    /// A share of the reserves as they stood before the covers of the same
    /// step (the author's section 4a as first written). Kept as a negative
    /// test: it could not always be paid, and with partial liquidation on
    /// it led to S2 violations.
    OpeningReserves,
    /// A share of the reserves after those covers. The owner's decision
    /// (note section 0a item 5), and the default.
    AfterCovers,
}
/// When and how fast relay equity leaves (note sections 4a and 16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedeemRule {
    /// The owner's ruling of note section 16, and the default: one moment a
    /// day, at most `redeem_limit_ppm` of the pool's shares leave at it,
    /// pro rata, the rest carries over; a deposit first nets pending requests.
    DailyLimit,
    /// Section 4a as first decided: each request takes effect whole,
    /// `redemption_delay` after it was made. Kept as a named older setting.
    Notice24h,
    /// The owner's ruling of 2026-12-12 (rules r4, third dated section), the
    /// default: the limit is a RATE. The first action of a block pays out
    /// `redeem_limit_ppm` of the pool's shares per `redeem_day`, in
    /// proportion to the time since the last payout, at most
    /// `redeem_gap_cap` seconds' worth; no public moment, no cutoff.
    Continuous,
}
/// What happens when both debt sides have levels to cover (review r3 C2).
/// The owner ruled `Crossed` ("crossing is fair"); the other two are kept
/// only so that the property test can show what they would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideRule {
    /// Both sides' worst levels are taken together and the two covers are
    /// crossed against each other at the opening spot price; only the rest
    /// is bought from the market.
    Crossed,
    QuoteFirst,
    BaseFirst,
}
/// Which failing levels a round of the planner adds to the batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanSearch {
    /// Every level below its bound (the owner: none is spared by the order of visiting).
    All,
    /// One at a time; kept to show what order of visiting would change.
    WorstFirst,
    BestFirst,
}

/// Who pays for the part of a minimum cover that the taker's price move calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartialPay {
    /// The covered pay the spot price when the trade reached their level;
    /// the taker pays what the cover cost above it.
    TriggerPrice,
    /// The covered pay the curve price of their own cover; the taker pays nothing extra.
    CurvePrice,
}

/// The spot price charged to the positions a trade displaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeSpot {
    AtLevel,
    AtStart,
}

/// The catch-up over a gap (section 8, owner): interest runs until the
/// level that is worst off reaches "the cap"; that level is liquidated at
/// that virtual time, and the rest go on accruing. What "the cap" is:
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUpTrigger {
    /// The break-even point: the last second at which the level's
    /// collateral still pays its part of a cover of all debt at once
    /// (relay plus band as the reserve, taker fee included). Kept as a
    /// negative test: it leaves shortfalls.
    BreakEven,
    /// The second it crosses the maintenance bound (the owner's decision,
    /// note section 0a). It keeps the cushion. Break-even stays as the last
    /// guard: a level past break-even is liquidated too.
    Maintenance,
    /// No virtual-time liquidation: interest for the whole gap, then one
    /// ordinary batch. Not a design option; kept so the test can show the
    /// smallest gap that then leaves a shortfall.
    Off,
}
/// How the liquidations of one catch-up are bought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUpCover {
    /// Each is its own cover, in time order.
    Separate,
    /// All of one catch-up are joined into one batch at one price.
    Joined,
}

pub use crate::dirfee::{DirFee, FeeMode};

/// The reference price for trades that reach a liquidation level (the
/// note's author's proposal, not decided; off by default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefPrice {
    /// Spot, as `trade_spot` says. The default.
    Spot,
    /// The displaced are charged a MOVING AVERAGE of the price (the price
    /// before each block's first trade, over `ref_window`), never more
    /// than the cover cost; the taker pays the rest.
    AveragePays,
    /// A taker order STOPS at a level while that average has not come
    /// within `ref_reach_ppm` of the price at the level; once it has, the
    /// order may cross as under `Spot`.
    AverageStops,
}

/// Which rule set the market runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rules {
    /// Revision 3 and its switches: the band, displacement, the cancel that pays.
    R3,
    /// Revision 4 (notes/exchange-rules-r4.md): the lender lock, the edge,
    /// the trigger by depth at the average, the relay's discipline.
    R4,
}
/// The prices a limit order may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    /// Tick i is `(1 + tick_num/tick_den)^i`: the model's first grid.
    Geometric,
    /// A price has at most k significant binary digits; k = `grid_n` near
    /// the slow average and one less per doubling of distance from it
    /// (`grid_d0_ppm` the band with the full grid), never under `grid_kmin`.
    /// Tick i is the i-th price with `grid_n` bits; checked at placement and at a move.
    SigBits,
}
/// How the trigger values the relay's part of committed depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerRef {
    /// At the slow average (rules r4 section 5, as written). Kept as a
    /// negative: a cover moves the real relay and not the average, so the
    /// next cover is valued against reserves the relay no longer has.
    Average,
    /// At the slow average, and a cover carries the average with it: the
    /// average moves by exactly what the cover moved the relay's price.
    /// A trade still does not move it. The model's default.
    AverageWithCovers,
    /// At whichever of spot and the average gives the borrowers less depth.
    WorseOfSpotAndAverage,
    /// At spot (what revision 4 removes; kept to show why).
    Spot,
}

pub const PPM: u128 = 1_000_000;
pub const YEAR: u128 = 31_536_000;

/// A yearly rate in parts per million as the stored per-second rate (scale 2^64).
pub const fn per_year(ppm: u64) -> u128 {
    ((ppm as u128) << 64) / (PPM * YEAR)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Params {
    // ---- the grid ----
    /// The grid's base is 1 + tick_num/tick_den. Tick i is base^i.
    pub tick_num: u64,
    pub tick_den: u64,
    /// Ticks run from -ticks to +ticks.
    pub ticks: i32,
    /// Ratio levels sit on every `ratio_stride`-th tick of the same grid.
    pub ratio_stride: i32,
    /// Hard caps (review r3 C4): occupied ratio levels per debt side, price levels per book side.
    pub max_ratio_levels: usize,
    pub max_price_levels: usize,
    /// Least order and least borrow, in atoms.
    pub min_order: u64,
    pub min_borrow: u64,
    // ---- the rate (section 9) ----
    pub rate_period: u64,
    pub rate_gain_ppm: u64,
    pub rate_max_step_ppm: u64,
    pub rate_floor: u128,
    pub rate_ceiling: u128,
    pub rate_initial: u128,
    /// d* = 1 - 1/sqrt(m*), in parts per million. 105,573 for m* = 1.25.
    pub util_target_ppm: u64,
    /// Most rate steps one catch-up takes (the note says the count is bounded;
    /// it is only when this cap exists: see the decisions list).
    pub max_catchup_steps: u64,
    // ---- interest and equity ----
    /// Relay equity's cut of all interest.
    pub equity_cut_ppm: u64,
    pub redemption_delay: u64,
    /// Relay shares locked for good at genesis so the relay never empties.
    pub min_equity_lock: u64,
    // ---- switches: rules not confirmed by the owner ----
    pub band_edge: BandEdge,
    pub pay_rule: PayRule,
    pub redemption_bound: RedemptionBound,
    pub redemption_pay: RedemptionPay,
    pub side_rule: SideRule,
    pub plan_search: PlanSearch,
    /// Whether the part of two covers that is crossed pays the taker fee.
    pub fee_on_crossed: bool,
    pub catch_up_trigger: CatchUpTrigger,
    pub catch_up_cover: CatchUpCover,
    /// Section 8 sets the rate before the step's covers. True moves it after.
    pub rate_after_covers: bool,
    /// The taker's fee on every trade and every cover's market order
    /// (section 7a, owner). All of it goes to relay equity.
    pub taker_fee_ppm: u64,
    /// Whether the bounds and the band's edge allow for the taker fee a
    /// cover pays: ratio * z^2 >= K * (1 + fee), and an order is in the band
    /// only if its price with the fee on top is within the worst ratio.
    /// True by the owner's decision (note section 0a). False is the note as
    /// first written, kept as a negative test: S2 then fails by up to the fee.
    pub fee_in_bounds: bool,
    /// Displacement (section 0): the positions an action puts below
    /// maintenance are charged spot as it stood, the causer pays the rest.
    /// For a BORROW this is the owner's rule and not a switch. For a CANCEL
    /// the owner decided it too (note section 0a): the cancel goes through
    /// only if the maker can pay, else it is refused. This switch covers
    /// cancels, collateral withdrawals and any other action that is not a
    /// trade; false is kept as a negative test (review r3 B1 then pays).
    pub displacer_pays: bool,
    /// In a displacement the fee on the cover is part of what the displacer
    /// pays (the author's reading). False: the displaced bear it.
    pub displacer_pays_cover_fee: bool,
    /// Displacement for trades (owner, note section 0a item 4): a taker
    /// order fills up to a liquidation level and stops; it crosses only if
    /// its limit price covers the crossing, which it then pays. False is
    /// kept as a negative test (review r3 C3 then pays 11,112).
    pub displacer_pays_trades: bool,
    /// Which spot the positions a trade displaces are charged: the price
    /// when the trade reaches their level (the author's proposal, not
    /// confirmed) or the price before the trade began.
    pub trade_spot: TradeSpot,
    /// Partial liquidation by MINIMUM COVER (the owner's direction, not
    /// decided; note section 0a). Off: a level is always covered whole.
    pub partial_cover: bool,
    /// With minimum cover, who pays for the taker's side of a cover.
    pub partial_pay: PartialPay,
    /// Whether an order with no limit crosses liquidation levels as if its
    /// limit were unbounded. False: it stops at the first level.
    pub market_order_crosses: bool,
    /// The directional fee on the relay's part of a trade (note section
    /// 13). `FeeMode::Flat` by default: nothing of it is computed or kept.
    pub dir: DirFee,
    /// Partial liquidation only (the note's author's variant, not decided):
    /// an order whose minimum cover cannot be made (it is larger than the
    /// order, or the order is too small to pay for it) is not refused: the
    /// cover is cut to what the order's own volume allows, rounded down,
    /// possibly nothing, and the order fills as far as the bound then
    /// allows and stops.
    pub partial_small_fills: bool,
    pub ref_price: RefPrice,
    pub ref_window: u64,
    pub ref_reach_ppm: u64,
    /// The least trade, in atoms of the token sold (the owner: "there needs
    /// to be a minimum order amount"; the amount is not set). With
    /// `min_order` (resting orders) and `min_borrow` it is the minimum
    /// order size; the sweeps set all three to one number. 0 by default:
    /// trades have had no minimum, and the default must not move. It is
    /// also the least debt a partial cover in a gap takes.
    pub min_trade: u64,
    /// A fixed cost of every action, standing for fuel: quote atoms taken
    /// from the sender's wallet to a sink outside the market, whether or
    /// not the action then does anything. A refused action pays nothing
    /// here (the model's refusals leave no trace). 0 by default.
    pub fuel: u64,
    // ---- redemption, rate limited (note section 16) ----
    pub redeem_rule: RedeemRule,
    /// Seconds between redemption moments; a moment is every whole multiple of it in chain time.
    pub redeem_day: u64,
    /// The most of the pool's shares (all of them: locked, pending and free,
    /// as they stand at the moment) that leave at one moment, parts per million.
    pub redeem_limit_ppm: u64,
    /// NOT DECIDED (a): a request made less than this before a moment waits
    /// for the next one. 0: no cutoff, notice can be one second.
    pub redeem_cutoff: u64,
    /// NOT DECIDED (b): whether a pending request can be withdrawn.
    pub redeem_cancel: bool,
    /// Not decided: a day nobody acts. False: the next action runs ONE
    /// moment, at the limit of the pool as it then stands. True: one for
    /// every moment missed, each at the limit of the pool as it then stands.
    pub redeem_missed_all: bool,
    /// Not decided: whether a deposit nets pending requests (the owner's
    /// rule: yes). False stands for "the depositor chose not to net".
    pub deposit_nets: bool,
    // ---- the debt limit against relay equity (note section 16) ----
    /// Total debt of an asset is at most this fraction of the relay's curve
    /// reserve of that asset, parts per million. 0: no limit. A borrow that
    /// would pass it is refused; at or above it the rate steps up every period.
    pub debt_limit_ppm: u64,
    /// Not decided: whether debt lent by resting orders counts toward the
    /// limit. False: only what the relay itself has lent (P) counts.
    pub limit_counts_order_debt: bool,
    /// Variant: at the time step the weakest levels are covered down to the
    /// limit, at their own cost (the batch price). Default off: the rate only.
    pub limit_cover: bool,
    /// With `limit_cover`: a trade that would put debt above the limit is
    /// treated as the displacer of the levels the limit would cover (it
    /// stops there unless its limit price pays the crossing).
    pub limit_trade_displaces: bool,
    /// Variant: the daily redemption is cut back to what leaves debt at or
    /// under the limit (nothing leaves while debt is above it).
    pub limit_cuts_redemption: bool,
    /// Variant: at the limit the rate may pass section 9's ceiling (the
    /// model stops it at 1000 times the ceiling, for the arithmetic).
    pub limit_rate_no_ceiling: bool,
    /// Variant (the note's "relay-only bound tested at the daily moment"):
    /// the daily redemption is cut back to what leaves every position at or
    /// above the creation bound of the smaller relay; nothing leaves while
    /// a position is below it. A redemption then never causes a cover.
    pub redeem_keeps_creation: bool,
    // ---- continuous redemption (rules r4, third dated section) ----
    /// Seconds between payouts (a block is a second): 1 pays in every
    /// block that has an action, 60 every 60 blocks.
    pub redeem_slice: u64,
    /// The most time one payout stands for, however long nobody acted: a
    /// quiet gap cannot make a lump. Time beyond it is lost to the queue.
    pub redeem_gap_cap: u64,
    /// Variant: strict first-come order. The oldest request is paid whole
    /// before the next gets anything. False: every pending request is
    /// filled by the same fraction in each slice (the default).
    pub redeem_fifo: bool,
    // ---- rules revision 4 ----
    pub rules: Rules,
    pub grid: Grid,
    pub grid_n: u32,
    pub grid_d0_ppm: u64,
    pub grid_kmin: u32,
    /// Distance for the grid as max(p/s, s/p) - 1 instead of |p - s| / s.
    pub grid_symmetric: bool,
    /// Doublings of price the sig-bits table spans each way from 1.0.
    pub grid_octaves: i32,
    /// The maintenance margin inside a borrower's line, parts per million.
    pub maint_margin_ppm: u64,
    pub trigger_ref: TriggerRef,
    /// Level capacity as a multiple (ppm) of `(m - 1) / (2m)` of the
    /// relay's reserve of the debt token. 0: no capacity rule.
    pub level_cap_ppm: u64,
    /// The capacity binds the debt of every level at or below the ratio, not the level's own alone.
    pub level_cap_cumulative: bool,
    /// Minimum cover; false: a level past the edge is covered whole.
    pub min_cover: bool,
    /// The charge on the covered, of the collateral their cover sold, to relay equity.
    pub penalty_ppm: u64,
    /// The speed limit: the relay does not trade further than this from the slow average (ppm of price). 0: off.
    pub speed_ppm: u64,
    /// No chase: seconds over which the reversal side decays to the price a cover left. 0: off.
    pub nochase_window: u64,
    /// Volatility from the change of the time-weighted price of each
    /// sample period, so a push counts by its duration.
    pub vol_twap: bool,
}

impl Params {
    /// Whether the averages are kept at all.
    pub fn uses_averages(&self) -> bool {
        self.dir.mode != FeeMode::Flat || self.ref_price != RefPrice::Spot
    }
}

impl Default for Params {
    fn default() -> Self {
        Params::r4()
    }
}
impl Params {
    /// The default as it stood before rules revision 4, with redemption
    /// continuous (the owner's ruling of 2026-12-12): the setting `r3-default`.
    pub fn r3() -> Params {
        Params { redeem_rule: RedeemRule::Continuous, ..Params::daily() }
    }
    /// Rules revision 4, with the numbers the sweeps propose.
    pub fn r4() -> Params {
        let d = Params::r3();
        Params {
            rules: Rules::R4,
            grid: Grid::SigBits,
            min_order: 10_000,
            min_borrow: 10_000,
            min_trade: 10_000,
            dir: DirFee { mode: FeeMode::R4, route_fee_aware: true, slow_window: 600, ..d.dir.clone() },
            maint_margin_ppm: 55_000,
            trigger_ref: TriggerRef::AverageWithCovers,
            level_cap_ppm: 1_000_000,
            min_cover: true,
            penalty_ppm: 1_000,
            speed_ppm: 50_000,
            nochase_window: 600,
            vol_twap: true,
            ..d
        }
    }
    /// The default of note section 16: one redemption moment a day. The
    /// setting `redemption-daily-moment`; every older named setting is a
    /// change to this one, so that their recorded results still reproduce.
    pub fn daily() -> Params {
        Params {
            tick_num: 1,
            tick_den: 100,
            ticks: 700,
            ratio_stride: 2,
            max_ratio_levels: 32,
            max_price_levels: 64,
            min_order: 100,
            min_borrow: 100,
            rate_period: 3600,
            rate_gain_ppm: 125_000,
            rate_max_step_ppm: 50_000,
            rate_floor: per_year(5_000),
            rate_ceiling: per_year(5_000_000),
            rate_initial: per_year(50_000),
            util_target_ppm: 105_573,
            max_catchup_steps: 512,
            equity_cut_ppm: 250_000,
            redemption_delay: 86_400,
            min_equity_lock: 1_000,
            band_edge: BandEdge::RMin,
            pay_rule: PayRule::BySize,
            redemption_bound: RedemptionBound::Maintenance,
            redemption_pay: RedemptionPay::AfterCovers,
            side_rule: SideRule::Crossed,
            plan_search: PlanSearch::All,
            fee_on_crossed: false,
            catch_up_trigger: CatchUpTrigger::Maintenance,
            catch_up_cover: CatchUpCover::Separate,
            rate_after_covers: false,
            taker_fee_ppm: 1_000,
            fee_in_bounds: true,
            displacer_pays: true,
            displacer_pays_cover_fee: true,
            displacer_pays_trades: true,
            trade_spot: TradeSpot::AtLevel,
            market_order_crosses: false,
            partial_cover: false,
            partial_pay: PartialPay::TriggerPrice,
            dir: DirFee::default(),
            partial_small_fills: false,
            ref_price: RefPrice::Spot,
            ref_window: 600,
            ref_reach_ppm: 10_000,
            min_trade: 0,
            fuel: 0,
            redeem_rule: RedeemRule::DailyLimit,
            redeem_day: 86_400,
            redeem_limit_ppm: 50_000,
            redeem_cutoff: 0,
            redeem_cancel: true,
            redeem_missed_all: false,
            deposit_nets: true,
            debt_limit_ppm: 500_000,
            limit_counts_order_debt: true,
            limit_cover: false,
            limit_trade_displaces: false,
            limit_cuts_redemption: false,
            limit_rate_no_ceiling: false,
            redeem_keeps_creation: false,
            redeem_slice: 1,
            redeem_gap_cap: 600,
            redeem_fifo: false,
            rules: Rules::R3,
            grid: Grid::Geometric,
            grid_n: 10,
            grid_d0_ppm: 10_000,
            grid_kmin: 4,
            grid_symmetric: false,
            grid_octaves: 8,
            maint_margin_ppm: 0,
            trigger_ref: TriggerRef::Spot,
            level_cap_ppm: 0,
            level_cap_cumulative: false,
            min_cover: false,
            penalty_ppm: 0,
            speed_ppm: 0,
            nochase_window: 0,
            vol_twap: false,
        }
    }
}
