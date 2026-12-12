//! The named switch settings the tests run and the replay tool reads.
use crate::params::*;

pub const SETTINGS: [&str; 19] = [
    "default",
    "repaired",
    "fee-in-bounds",
    "band-edge-relay-cover",
    "pay-nearest-first",
    "redemption-relay-only-bound",
    "redemption-paid-after-covers",
    "rate-after-covers",
    "displacer-pays-off",
    "displacer-pays-trades-on",
    "displaced-bear-cover-fee",
    "fee-on-crossed",
    "catch-up-at-maintenance",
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
        // The two changes the solvency search points to, together: the
        // catch-up liquidates at the maintenance bound, and the bounds
        // allow for the taker fee.
        "repaired" => Params { fee_in_bounds: true, catch_up_trigger: CatchUpTrigger::Maintenance, ..d },
        "fee-in-bounds" => Params { fee_in_bounds: true, ..d },
        "band-edge-relay-cover" => Params { band_edge: BandEdge::RelayCover, ..d },
        "pay-nearest-first" => Params { pay_rule: PayRule::NearestFirst, ..d },
        "redemption-relay-only-bound" => Params { redemption_bound: RedemptionBound::RelayOnly, ..d },
        "redemption-paid-after-covers" => Params { redemption_pay: RedemptionPay::AfterCovers, ..d },
        "rate-after-covers" => Params { rate_after_covers: true, ..d },
        "displacer-pays-off" => Params { displacer_pays: false, ..d },
        "displacer-pays-trades-on" => Params { displacer_pays_trades: true, ..d },
        "displaced-bear-cover-fee" => Params { displacer_pays_cover_fee: false, ..d },
        "fee-on-crossed" => Params { fee_on_crossed: true, ..d },
        "catch-up-at-maintenance" => Params { catch_up_trigger: CatchUpTrigger::Maintenance, ..d },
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
