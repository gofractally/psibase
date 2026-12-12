//! The named switch settings the tests run and the replay tool reads.
use crate::params::*;

pub const SETTINGS: [&str; 24] = [
    "default",
    "note-as-written",
    "fee-outside-bounds",
    "band-edge-relay-cover",
    "pay-nearest-first",
    "redemption-relay-only-bound",
    "redemption-paid-after-covers",
    "rate-after-covers",
    "displacer-pays-off",
    "displacer-pays-trades-off",
    "trade-spot-at-start",
    "market-order-crosses",
    "partial",
    "partial-curve-price",
    "partial-redemption-after-covers",
    "displaced-bear-cover-fee",
    "fee-on-crossed",
    "catch-up-at-break-even",
    "catch-up-joined-cover",
    "catch-up-off",
    "sides-quote-first",
    "one-level-at-a-time",
    "no-fee",
    "ratio-step-one-tick",
];

pub fn setting(name: &str) -> Option<Params> {
    let d = Params::default();
    Some(match name {
        "default" => d,
        // The default is the owner's decisions of note section 0a: catch-up
        // at the maintenance bound, the taker fee inside both bounds, a
        // cancel only if its maker can pay the displacement. Everything
        // below is a negative test or an undecided alternative.
        "note-as-written" => Params { fee_in_bounds: false, catch_up_trigger: CatchUpTrigger::BreakEven, ..d },
        "fee-outside-bounds" => Params { fee_in_bounds: false, ..d },
        "band-edge-relay-cover" => Params { band_edge: BandEdge::RelayCover, ..d },
        "pay-nearest-first" => Params { pay_rule: PayRule::NearestFirst, ..d },
        "redemption-relay-only-bound" => Params { redemption_bound: RedemptionBound::RelayOnly, ..d },
        "redemption-paid-after-covers" => Params { redemption_pay: RedemptionPay::AfterCovers, ..d },
        "rate-after-covers" => Params { rate_after_covers: true, ..d },
        "displacer-pays-off" => Params { displacer_pays: false, ..d },
        "displacer-pays-trades-off" => Params { displacer_pays_trades: false, ..d },
        "trade-spot-at-start" => Params { trade_spot: TradeSpot::AtStart, ..d },
        "market-order-crosses" => Params { market_order_crosses: true, ..d },
        "partial" => Params { partial_cover: true, ..d },
        "partial-redemption-after-covers" => Params { partial_cover: true, redemption_pay: RedemptionPay::AfterCovers, ..d },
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
        // The stress settings of the solvency search.
        "rate-at-ceiling" => Params { rate_initial: d.rate_ceiling, rate_floor: d.rate_ceiling, ..d },
        "dust" => Params { min_order: 1, min_borrow: 1, ..d },
        _ => return None,
    })
}
