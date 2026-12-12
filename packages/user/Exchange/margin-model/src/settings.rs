//! The named switch settings the tests run and the replay tool reads.
use crate::params::*;

pub const SETTINGS: [&str; 19] = [
    "default",
    "note-as-written",
    "fee-outside-bounds",
    "band-edge-relay-cover",
    "pay-nearest-first",
    "redemption-relay-only-bound",
    "redemption-paid-after-covers",
    "rate-after-covers",
    "displacer-pays-off",
    "displacer-pays-trades-on",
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

/// A named setting, optionally followed by `+modifier`s (cross-check runs):
/// `rate-at-ceiling`, `dust`, `fee=<ppm>`, `tiny` (least order and borrow 1,
/// equity lock 10, as the exhaustive search's market).
pub fn setting(name: &str) -> Option<Params> {
    let mut parts = name.split('+');
    let mut p = base_setting(parts.next()?)?;
    for m in parts {
        match m {
            "rate-at-ceiling" => {
                p.rate_initial = p.rate_ceiling;
                p.rate_floor = p.rate_ceiling;
            }
            "dust" => {
                p.min_order = 1;
                p.min_borrow = 1;
            }
            "tiny" => {
                p.min_order = 1;
                p.min_borrow = 1;
                p.min_equity_lock = 10;
            }
            _ => p.taker_fee_ppm = m.strip_prefix("fee=")?.parse().ok()?,
        }
    }
    Some(p)
}

fn base_setting(name: &str) -> Option<Params> {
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
        "displacer-pays-trades-on" => Params { displacer_pays_trades: true, ..d },
        "displaced-bear-cover-fee" => Params { displacer_pays_cover_fee: false, ..d },
        "fee-on-crossed" => Params { fee_on_crossed: true, ..d },
        "catch-up-at-break-even" => Params { catch_up_trigger: CatchUpTrigger::BreakEven, ..d },
        "catch-up-joined-cover" => Params { catch_up_cover: CatchUpCover::Joined, ..d },
        "catch-up-off" => Params { catch_up_trigger: CatchUpTrigger::Off, ..d },
        "sides-quote-first" => Params { side_rule: SideRule::QuoteFirst, ..d },
        "one-level-at-a-time" => Params { plan_search: PlanSearch::WorstFirst, ..d },
        "no-fee" => Params { taker_fee_ppm: 0, ..d },
        "ratio-step-one-tick" => Params { ratio_stride: 1, ..d },
        // ---- cross-check with model P (tests/crosscheck.rs); not in SETTINGS ----
        // P's "repaired": cap by routing all debt at the worst ratio; at each
        // virtual time the worst level with everything below maintenance.
        "catch-up-worst-with-below-maintenance" => Params { catch_up_trigger: CatchUpTrigger::MarketCap, catch_up_cover: CatchUpCover::WorstWithBelowMaintenance, ..d },
        // P's "ratio": the same cap, the worst level alone as its own cover.
        "catch-up-market-cap-separate" => Params { catch_up_trigger: CatchUpTrigger::MarketCap, catch_up_cover: CatchUpCover::Separate, ..d },
        // P's "ratio-sweep": P's batch, crossed at the spot of the start of the step.
        "catch-up-worst-with-below-maintenance-cross-at-step-start" => Params { catch_up_trigger: CatchUpTrigger::MarketCap, catch_up_cover: CatchUpCover::WorstWithBelowMaintenance, cross_spot: CrossSpot::StepStart, ..d },
        // R's default with only the crossing spot changed to the note's words.
        "cross-at-step-start" => Params { cross_spot: CrossSpot::StepStart, ..d },
        // R's own trigger (maintenance) with P's batch.
        "catch-up-maintenance-with-below-maintenance" => Params { catch_up_cover: CatchUpCover::WorstWithBelowMaintenance, ..d },
        // The stress settings of the solvency search.
        "rate-at-ceiling" => Params { rate_initial: d.rate_ceiling, rate_floor: d.rate_ceiling, ..d },
        "dust" => Params { min_order: 1, min_borrow: 1, ..d },
        _ => return None,
    })
}
