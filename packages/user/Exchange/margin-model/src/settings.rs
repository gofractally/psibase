//! The named switch settings the tests run and the replay tool reads.
use crate::params::*;

pub const SETTINGS: [&str; 48] = [
    "redemption-daily-moment",
    "note-as-written",
    "fee-outside-bounds",
    "band-edge-relay-cover",
    "pay-nearest-first",
    "redemption-relay-only-bound",
    "redemption-from-opening-reserves",
    "rate-after-covers",
    "displacer-pays-off",
    "displacer-pays-trades-off",
    "trade-spot-at-start",
    "market-order-crosses",
    "partial",
    "partial-curve-price",
    "partial-redemption-opening-reserves",
    "displaced-bear-cover-fee",
    "fee-on-crossed",
    "catch-up-at-break-even",
    "catch-up-joined-cover",
    "catch-up-off",
    "sides-quote-first",
    "one-level-at-a-time",
    "no-fee",
    "ratio-step-one-tick",
    "dir-fee-a",
    "dir-fee-b",
    "partial-small-fills",
    "ref-average-pays",
    "ref-average-stops",
    "redemption-24h-notice",
    "no-debt-limit",
    "redeem-cutoff-1h",
    "redeem-cutoff-24h",
    "redeem-no-cancel",
    "redeem-missed-all",
    "deposit-does-not-net",
    "limit-cover",
    "limit-cover-trade-displaces",
    "limit-cuts-redemption",
    "limit-cover-and-cut",
    "limit-rate-no-ceiling",
    "limit-relay-debt-only",
    "limit-f-1",
    "redeem-keeps-creation",
    "r3-default",
    "redeem-fifo",
    "redeem-slice-60",
    "default",
];

/// Rules revision 4: the default and its switches (searched by tests/r4_solvency.rs).
pub const R4_SETTINGS: [&str; 14] = [
    "default",
    "r4-whole-level",
    "r4-trigger-average",
    "r4-trigger-worse-of-spot",
    "r4-trigger-spot",
    "r4-no-margin",
    "r4-no-level-cap",
    "r4-cap-cumulative",
    "r4-no-speed-limit",
    "r4-no-chase",
    "r4-no-penalty",
    "r4-grid-other",
    "r4-fifo",
    "r4-slow-relay",
];

pub fn setting(name: &str) -> Option<Params> {
    // Every older setting is a change to the daily-moment default it was recorded under.
    let d = Params::daily();
    // The former default: 24 hours' notice, each request whole, no debt limit.
    let old = Params { redeem_rule: RedeemRule::Notice24h, debt_limit_ppm: 0, ..d.clone() };
    Some(match name {
        "default" => Params::default(),
        // ---- rules revision 4: one switch each ----
        "r4-whole-level" => Params { min_cover: false, ..Params::r4() },
        "r4-trigger-average" => Params { trigger_ref: TriggerRef::Average, ..Params::r4() },
        "r4-trigger-worse-of-spot" => Params { trigger_ref: TriggerRef::WorseOfSpotAndAverage, ..Params::r4() },
        "r4-trigger-spot" => Params { trigger_ref: TriggerRef::Spot, ..Params::r4() },
        "r4-no-margin" => Params { maint_margin_ppm: 0, ..Params::r4() },
        "r4-no-level-cap" => Params { level_cap_ppm: 0, ..Params::r4() },
        "r4-cap-cumulative" => Params { level_cap_cumulative: true, ..Params::r4() },
        "r4-no-speed-limit" => Params { speed_ppm: 0, ..Params::r4() },
        "r4-no-chase" => Params { nochase_window: 0, ..Params::r4() },
        "r4-no-penalty" => Params { penalty_ppm: 0, ..Params::r4() },
        // The price grid that is not the default's.
        "r4-grid-other" => Params { grid: if Params::r4().grid == Grid::SigBits { Grid::Geometric } else { Grid::SigBits }, ..Params::r4() },
        // The first numbers tried: a relay that keeps within 2% of an hour's average.
        "r4-slow-relay" => Params { speed_ppm: 20_000, maint_margin_ppm: 22_000, nochase_window: 3_600, dir: DirFee { slow_window: 3_600, ..Params::r4().dir }, ..Params::r4() },
        "r4-fifo" => Params { redeem_fifo: true, ..Params::r4() },
        // Rules revision 3 with continuous redemption: the default of stage 0.
        "r3-default" => Params::r3(),
        "redeem-fifo" => Params { redeem_fifo: true, ..Params::r3() },
        "redeem-slice-60" => Params { redeem_slice: 60, ..Params::r3() },
        // One moment a day (note section 16): the default before the owner's ruling of 2026-12-12.
        "redemption-daily-moment" => d,
        // The default is the owner's decisions of note section 0a: catch-up
        // at the maintenance bound, the taker fee inside both bounds, a
        // cancel only if its maker can pay the displacement; and of item 5: a
        // redemption is paid from the reserves after its covers. Everything
        // below is a negative test or an undecided alternative.
        "note-as-written" => Params { fee_in_bounds: false, catch_up_trigger: CatchUpTrigger::BreakEven, ..d },
        "fee-outside-bounds" => Params { fee_in_bounds: false, ..d },
        "band-edge-relay-cover" => Params { band_edge: BandEdge::RelayCover, ..d },
        "pay-nearest-first" => Params { pay_rule: PayRule::NearestFirst, ..d },
        "redemption-relay-only-bound" => Params { redemption_bound: RedemptionBound::RelayOnly, ..d },
        // The author's section 4a as first written; the owner fixed "after the covers" (note 0a item 5). Kept as a negative.
        "redemption-from-opening-reserves" => Params { redemption_pay: RedemptionPay::OpeningReserves, ..old },
        // Note section 16: the older form of redemption, exactly the default as it was before the ruling.
        "redemption-24h-notice" => old,
        "no-debt-limit" => Params { debt_limit_ppm: 0, ..d },
        "redeem-cutoff-1h" => Params { redeem_cutoff: 3600, ..d },
        "redeem-cutoff-24h" => Params { redeem_cutoff: 86_400, ..d },
        "redeem-no-cancel" => Params { redeem_cancel: false, ..d },
        "redeem-missed-all" => Params { redeem_missed_all: true, ..d },
        "deposit-does-not-net" => Params { deposit_nets: false, ..d },
        "limit-cover" => Params { limit_cover: true, ..d },
        "limit-cover-trade-displaces" => Params { limit_cover: true, limit_trade_displaces: true, ..d },
        "limit-cuts-redemption" => Params { limit_cuts_redemption: true, ..d },
        "limit-cover-and-cut" => Params { limit_cover: true, limit_cuts_redemption: true, ..d },
        "limit-rate-no-ceiling" => Params { limit_rate_no_ceiling: true, ..d },
        "limit-relay-debt-only" => Params { limit_counts_order_debt: false, ..d },
        "redeem-keeps-creation" => Params { redeem_keeps_creation: true, ..d },
        "limit-f-1" => Params { debt_limit_ppm: 1_000_000, ..d },
        "rate-after-covers" => Params { rate_after_covers: true, ..d },
        "displacer-pays-off" => Params { displacer_pays: false, ..d },
        "displacer-pays-trades-off" => Params { displacer_pays_trades: false, ..d },
        "trade-spot-at-start" => Params { trade_spot: TradeSpot::AtStart, ..d },
        "market-order-crosses" => Params { market_order_crosses: true, ..d },
        "partial" => Params { partial_cover: true, ..d },
        "partial-redemption-opening-reserves" => Params { partial_cover: true, redemption_pay: RedemptionPay::OpeningReserves, ..old },
        "partial-curve-price" => Params { partial_cover: true, partial_pay: PartialPay::CurvePrice, ..d },
        "displaced-bear-cover-fee" => Params { displacer_pays_cover_fee: false, ..d },
        "fee-on-crossed" => Params { fee_on_crossed: true, ..d },
        "catch-up-at-break-even" => Params { catch_up_trigger: CatchUpTrigger::BreakEven, ..d },
        "catch-up-joined-cover" => Params { catch_up_cover: CatchUpCover::Joined, ..d },
        "catch-up-off" => Params { catch_up_trigger: CatchUpTrigger::Off, ..d },
        "sides-quote-first" => Params { side_rule: SideRule::QuoteFirst, ..d },
        "one-level-at-a-time" => Params { plan_search: PlanSearch::WorstFirst, ..d },
        "no-fee" => Params { taker_fee_ppm: 0, ..d },
        "ratio-step-one-tick" => Params { ratio_stride: 1, ..d },
        // The directional fee (note section 13), both off by default.
        "dir-fee-a" => Params { dir: DirFee { mode: FeeMode::A, ..d.dir.clone() }, ..d },
        "dir-fee-b" => Params { dir: DirFee { mode: FeeMode::B, ..d.dir.clone() }, ..d },
        // The note's author's three additions, none decided.
        "partial-small-fills" => Params { partial_cover: true, partial_small_fills: true, ..d },
        "ref-average-pays" => Params { ref_price: RefPrice::AveragePays, ..d },
        "ref-average-stops" => Params { ref_price: RefPrice::AverageStops, ..d },
        // The stress settings of the solvency search.
        "rate-at-ceiling" => Params { rate_initial: d.rate_ceiling, rate_floor: d.rate_ceiling, ..d },
        "dust" => Params { min_order: 1, min_borrow: 1, ..d },
        _ => return None,
    })
}
