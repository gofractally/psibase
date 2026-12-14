//! The disk curve and the arithmetic of reservations and the surge fee, on
//! their own: no chain (gofractally/psibase#2445).

use crate::tables::capacity_limit_pricing::{mul_div, validate_curve_params, Curve};
use crate::tables::disk::{
    account_surge, account_surge_ppm, basis_share, decay, give_back_split, in_use_share,
    network_surge,
};

/// (budget, capacity, D)
fn test_curves() -> [(u64, u64, u64); 6] {
    [
        (1_000_000, 1_000_000, 10),                 // Some sample curve
        (1, 1, 1),                                  // The minimal curve
        (1_000_000, 1_000_000, 1),                  // D = 1
        (210_000_000_000_0000, 19_000_000_000, 15), // The default: 21 billion tokens of 4 decimals, 19 GB
        (67_280_421_310_721, u64::MAX, 274_176),    // A maximal curve
        (u64::MAX, 67_280_421_310_721, 274_176),    // A maximal curve
    ]
}

fn empty(max_reserve: u64, max_capacity: u64, d: u64) -> Curve {
    Curve::new(0, max_capacity, max_reserve, max_capacity, d)
}

/// The curve after `amount` bytes were taken and paid for.
fn after_take(c: &Curve, amount: u64, max_reserve: u64, max_capacity: u64, d: u64) -> (Curve, u64) {
    let cost = c.cost_of(amount);
    (
        Curve::new(c.x + cost, c.y - amount, max_reserve, max_capacity, d),
        cost,
    )
}

// TAKING EVERYTHING COSTS THE BUDGET, or a hair less: the last byte has a
// finite price (VS-R7).
#[test]
fn the_whole_capacity_costs_the_budget() {
    for (max_reserve, max_capacity, d) in test_curves() {
        let c = empty(max_reserve, max_capacity, d);
        let all = c.cost_of(max_capacity);
        assert!(all <= max_reserve, "{all} > {max_reserve}");
        // Within the rounding of the offsets (x0 and y0 are floored).
        let slack = max_reserve / 100 + d + 1;
        assert!(
            max_reserve - all <= slack,
            "curve ({max_reserve}, {max_capacity}, {d}): all = {all}"
        );
    }
}

#[test]
fn the_price_rises_as_less_is_left() {
    for (max_reserve, max_capacity, d) in test_curves() {
        if max_capacity < 10 {
            continue;
        }
        let amount = max_capacity / 10;
        let c = empty(max_reserve, max_capacity, d);
        let (later, first) = after_take(&c, amount * 6, max_reserve, max_capacity, d);
        let early = c.cost_of(amount);
        let late = later.cost_of(amount);
        assert!(
            late >= early,
            "({max_reserve}, {max_capacity}, {d}): {late} < {early}"
        );
        assert!(first >= early);
        assert!(later.spot_price() >= c.spot_price());
    }
}

// WHAT IS PAID IN COMES OUT, never more: taking bytes and returning them
// releases what was paid, less the rounding, which is the curve's.
#[test]
fn a_take_returned_releases_what_it_cost_and_no_more() {
    for (max_reserve, max_capacity, d) in test_curves() {
        let c = empty(max_reserve, max_capacity, d);
        for tenth in [1u64, 3, 5, 10] {
            let amount = (max_capacity / 10 * tenth).max(1).min(max_capacity);
            let (taken, cost) = after_take(&c, amount, max_reserve, max_capacity, d);
            let released = taken.release_of(amount);
            assert!(released <= cost, "released {released} > cost {cost}");
            assert!(released <= taken.x);
            // In two halves, no more than in one.
            let half = amount / 2;
            let first = taken.release_of(half);
            let rest = Curve::new(
                taken.x - first,
                taken.y + half,
                max_reserve,
                max_capacity,
                d,
            )
            .release_of(amount - half);
            assert!(first + rest <= cost);
        }
    }
}

// THE COST OF A WHOLE IS THE COST OF ITS PARTS, up to rounding up once per
// part: nothing is gained by splitting a purchase.
#[test]
fn splitting_a_purchase_gains_nothing() {
    let (max_reserve, max_capacity, d) = (210_000_000_000_0000u64, 19_000_000_000u64, 15u64);
    let c = empty(max_reserve, max_capacity, d);
    let whole = c.cost_of(3_000_000);
    let (c1, a) = after_take(&c, 1_000_000, max_reserve, max_capacity, d);
    let (c2, b) = after_take(&c1, 1_000_000, max_reserve, max_capacity, d);
    let (_, e) = after_take(&c2, 1_000_000, max_reserve, max_capacity, d);
    assert!(a + b + e >= whole);
    assert!(a + b + e - whole <= 3);
}

// A BYTE NOBODY PAID FOR MOVES y ALONE (VS-R29): the price rises, the
// collateral does not, and what the curve releases afterwards is measured
// from what it holds and never passes it.
#[test]
fn an_unpaid_byte_raises_the_price_and_nothing_is_owed_for_it() {
    let (max_reserve, max_capacity, d) = (210_000_000_000_0000u64, 19_000_000_000u64, 15u64);
    let c = empty(max_reserve, max_capacity, d);
    let (paid, cost) = after_take(&c, 1_000_000_000, max_reserve, max_capacity, d);
    // The system stores 5 GB that nobody pays for.
    let squeezed = Curve::new(paid.x, paid.y - 5_000_000_000, max_reserve, max_capacity, d);
    assert_eq!(squeezed.x, cost);
    assert!(squeezed.spot_price() > paid.spot_price());
    // Returning the paid gigabyte: the curve would give more than it got
    // for it (the price is higher now); it gives what it holds.
    let released = squeezed.release_of(1_000_000_000);
    assert!(released <= cost);
    // Returning far more than was ever paid for: still no more than is held.
    assert_eq!(squeezed.release_of(6_000_000_000), cost);
    // With nothing held, nothing is released, whatever comes back.
    let nothing = Curve::new(0, c.y - 5_000_000_000, max_reserve, max_capacity, d);
    assert_eq!(nothing.release_of(5_000_000_000), 0);
    println!(
        "unpaid bytes: spot {} -> {} per MB; a paid GB cost {cost}, releases {released}",
        paid.spot_price(),
        squeezed.spot_price()
    );
}

#[test]
fn zero_bytes_cost_and_release_nothing() {
    for (max_reserve, max_capacity, d) in test_curves() {
        let c = empty(max_reserve, max_capacity, d);
        assert_eq!(c.cost_of(0), 0);
        assert_eq!(c.release_of(0), 0);
    }
}

// A FREED BYTE TAKES ITS SHARE OF THE COST IN USE, rounded down, and all
// of it when all the bytes go.
#[test]
fn a_freed_byte_takes_its_share_of_the_cost_in_use() {
    assert_eq!(in_use_share(10, 10, 999), 999);
    assert_eq!(in_use_share(20, 10, 999), 999);
    assert_eq!(in_use_share(1, 3, 10), 3);
    assert_eq!(in_use_share(2, 3, 10), 6);
    assert_eq!(in_use_share(0, 3, 10), 0);
    assert_eq!(in_use_share(5, 10, 0), 0);
    // In parts no more than in one: nothing is created.
    assert!(in_use_share(1, 3, 10) + in_use_share(2, 2, 10 - 3) <= 10);
}

#[test]
fn the_spot_price_is_the_marginal_price() {
    let (max_reserve, max_capacity, d) = (210_000_000_000_0000u64, 19_000_000_000u64, 15u64);
    let c = empty(max_reserve, max_capacity, d);
    // A marginal megabyte from the curve costs a hair more than spot.
    let cost = c.cost_of(1_000_000);
    assert!(cost >= c.spot_price() && cost - c.spot_price() <= c.spot_price() / 1000 + 1);
}

#[test]
fn curve_parameters_are_checked() {
    assert!(validate_curve_params(0, 1, 1).is_err());
    assert!(validate_curve_params(1, 0, 1).is_err());
    assert!(validate_curve_params(1, 1, 0).is_err());
    assert!(validate_curve_params(5, 100, 10).is_err());
    assert!(validate_curve_params(100, 5, 10).is_err());
    assert!(validate_curve_params(u64::MAX, u64::MAX, 1).is_err());
    for (max_reserve, max_capacity, d) in test_curves() {
        assert!(validate_curve_params(max_reserve, max_capacity, d).is_ok());
    }
}

#[test]
fn mul_div_is_exact_where_the_product_fits_and_close_where_it_does_not() {
    assert_eq!(mul_div(7, 9, 4), 15);
    assert_eq!(mul_div(u128::MAX, 1, 1), u128::MAX);
    assert_eq!(mul_div(u128::MAX, 2, 2), u128::MAX);
    assert_eq!(mul_div(1 << 100, 1 << 100, 1 << 100), 1 << 100);
    assert_eq!(mul_div(5, 5, 0), u128::MAX);
}

// THE ACCOUNT'S AVERAGE DECAYS BY (1 - 1/window) A BLOCK.
#[test]
fn an_average_decays_with_the_blocks() {
    assert_eq!(decay(1_000_000, 0, 3600), 1_000_000);
    // One block: 1 - 1/3600, within the fixed point's last digit.
    let one = decay(3_600_000, 1, 3600);
    assert!((3_598_999..=3_599_000).contains(&one), "{one}");
    // A window of blocks: about 1/e.
    let window = decay(1_000_000_000, 3600, 3600);
    assert!((367_700_000..=367_900_000).contains(&window), "{window}");
    // In two steps what it is in one, to the rounding.
    let two = decay(decay(1_000_000_000, 1000, 3600), 2600, 3600);
    assert!(two.abs_diff(window) <= 4, "{two} vs {window}");
    // Long after: nothing.
    assert_eq!(decay(u64::MAX, 3600 * 64, 3600), 0);
    assert_eq!(decay(5, 1, 1), 0);
    assert_eq!(decay(5, 1, 0), 0);
    // Never grows.
    for blocks in [1u32, 7, 100, 3599, 100_000] {
        assert!(decay(u64::MAX, blocks, 3600) < u64::MAX);
    }
}

#[test]
fn a_share_of_the_basis_is_rounded_up_and_all_for_all() {
    assert_eq!(basis_share(10, 10, 999), 999);
    assert_eq!(basis_share(20, 10, 999), 999);
    assert_eq!(basis_share(1, 3, 10), 4);
    assert_eq!(basis_share(0, 3, 10), 0);
    assert_eq!(basis_share(5, 10, 0), 0);
}

#[test]
fn a_give_back_pays_the_lesser_of_cost_less_a_tenth_and_what_is_released() {
    // The price held or rose: cost less a tenth; the rest is the fee receiver's.
    assert_eq!(give_back_split(1000, 1000, 100_000), (900, 100));
    assert_eq!(give_back_split(1000, 3000, 100_000), (900, 2100));
    // The price fell: what the curve releases, all of it.
    assert_eq!(give_back_split(1000, 600, 100_000), (600, 0));
    // The fee is rounded up.
    assert_eq!(give_back_split(1001, 5000, 100_000), (900, 4100));
    assert_eq!(give_back_split(0, 5000, 100_000), (0, 5000));
    assert_eq!(give_back_split(1000, 5000, 1_000_000), (0, 5000));
    assert_eq!(give_back_split(1000, 5000, 0), (1000, 4000));
}

#[test]
fn the_network_surge_is_nothing_at_the_floor() {
    assert_eq!(network_surge(1_000_000, 1_000_000), 0);
    assert_eq!(network_surge(1_000_000, 999), 0);
    assert_eq!(network_surge(1_000_000, 1_500_000), 500_000);
    assert_eq!(network_surge(1_000_000, 3_000_000), 2_000_000);
    assert_eq!(network_surge(7, 1_100_000), 0);
}

// THE ACCOUNT SURGE: nothing up to the allowance; beyond it, the curve's
// price times the factor times how far above the allowance the average
// stood, as a share of the allowance, averaged over the bytes.
#[test]
fn the_account_surge_grows_with_the_excess() {
    let (allowance, factor) = (4_000_000u64, 1_000_000u32);
    // Under the allowance: nothing.
    assert_eq!(account_surge(1000, 1_000_000, 0, allowance, factor), 0);
    assert_eq!(account_surge(1000, 4_000_000, 0, allowance, factor), 0);
    // From the allowance to twice it: the excess runs from 0 to the
    // allowance, mean a half: half the curve's price.
    assert_eq!(
        account_surge(1000, 4_000_000, 4_000_000, allowance, factor),
        500
    );
    // From twice to three times: mean excess 1.5 allowances.
    assert_eq!(
        account_surge(1000, 4_000_000, 8_000_000, allowance, factor),
        1500
    );
    // Straddling: 8 MB from nothing; the last 4 MB are above, mean excess
    // over all 8 MB is a quarter of the allowance.
    assert_eq!(account_surge(1000, 8_000_000, 0, allowance, factor), 250);
    // A factor of a half halves it; no allowance or no factor: none.
    assert_eq!(
        account_surge(1000, 4_000_000, 4_000_000, allowance, 500_000),
        250
    );
    assert_eq!(account_surge(1000, 4_000_000, 4_000_000, 0, factor), 0);
    assert_eq!(account_surge(1000, 4_000_000, 4_000_000, allowance, 0), 0);
    // In two parts what it is in one (at the same price per byte).
    let whole = account_surge(2000, 8_000_000, 2_000_000, allowance, factor);
    let parts = account_surge(1000, 4_000_000, 2_000_000, allowance, factor)
        + account_surge(1000, 4_000_000, 6_000_000, allowance, factor);
    assert_eq!(whole, parts);
    // The next byte's surge, in parts per million of the curve's price.
    assert_eq!(account_surge_ppm(4_000_000, allowance, factor), 0);
    assert_eq!(account_surge_ppm(8_000_000, allowance, factor), 1_000_000);
    assert_eq!(account_surge_ppm(6_000_000, allowance, factor), 500_000);
    // Large figures do not overflow.
    assert!(account_surge(u64::MAX / 2, 1 << 40, 1 << 44, allowance, factor) > 0);
}
