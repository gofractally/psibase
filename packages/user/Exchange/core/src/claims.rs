//! What a position is worth. Every division rounds down, as the service
//! pays; a remainder stays in the book.

use crate::Q;

/// What a maker has earned at a level and not yet been paid, scaled by
/// [`Q`]: its shares of the level's index, less what it had already been
/// accounted (`debt`: the index when it joined, and what `settle` paid).
/// `None` where the figures are not of one position (debt above earnings).
pub fn earned_scaled(shares: u64, index: u128, debt: u128) -> Option<u128> {
    (shares as u128).checked_mul(index)?.checked_sub(debt)
}

/// What `settle` or `cancel` pays a maker of the level's incoming token.
pub fn proceeds(shares: u64, index: u128, debt: u128) -> Option<u64> {
    u64::try_from(earned_scaled(shares, index, debt)? / Q).ok()
}

/// What is still offered for a maker at a level, in the level's outgoing
/// token: its part of what the level still offers. This is what `cancel`
/// returns. Zero where the level has no shares.
pub fn remaining(shares: u64, level_outgoing: u64, level_shares: u64) -> u64 {
    if level_shares == 0 {
        return 0;
    }
    (shares as u128 * level_outgoing as u128 / level_shares as u128) as u64
}

/// An order's remainder as both tokens: (base, quote). A bid offers quote
/// and an ask offers base; the other is what it converts to at the price.
pub fn remaining_both(bid: bool, remaining: u64, price: u64, base_lot: u64, quote_tick: u64) -> (u128, u128) {
    let per_lot = price as u128 * quote_tick as u128;
    if per_lot == 0 || base_lot == 0 {
        return (0, 0);
    }
    if bid {
        (remaining as u128 * base_lot as u128 / per_lot, remaining as u128)
    } else {
        (remaining as u128, remaining as u128 * per_lot / base_lot as u128)
    }
}

/// What a stop position gets of a batch that executed: (refund of its
/// input, output). Zero where the batch has no input.
pub fn stop_claim(shares: u64, refund_total: u64, output_total: u64, input_total: u64) -> (u64, u64) {
    if input_total == 0 {
        return (0, 0);
    }
    (
        (shares as u128 * refund_total as u128 / input_total as u128) as u64,
        (shares as u128 * output_total as u128 / input_total as u128) as u64,
    )
}

/// What `claim` pays a borrower of a cohort that was liquidated: its part
/// of the cohort's surplus.
pub fn loan_claim(units: u64, original_surplus: u64, original_units: u64) -> u64 {
    if original_units == 0 {
        return 0;
    }
    (units as u128 * original_surplus as u128 / original_units as u128) as u64
}

/// What lending shares redeem for: their part of the vault's cash and the
/// debt owed to it.
pub fn lender_value(shares: u64, vault: u64, debt: u64, lending_shares: u64) -> u64 {
    if lending_shares == 0 {
        return 0;
    }
    (shares as u128 * (vault as u128 + debt as u128) / lending_shares as u128) as u64
}

/// What relay shares redeem for: (base, quote).
pub fn liquidity_value(shares: u64, x: u64, y: u64, lp_supply: u64) -> (u64, u64) {
    if lp_supply == 0 {
        return (0, 0);
    }
    (
        (shares as u128 * x as u128 / lp_supply as u128) as u64,
        (shares as u128 * y as u128 / lp_supply as u128) as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makers_remainder_and_proceeds_round_down_and_never_exceed_the_level() {
        // Three makers of 1000 shares in all, the level half filled.
        let (outgoing, shares) = (45_007_u64, 1000_u64);
        let parts: Vec<u64> = [100, 333, 567].iter().map(|s| remaining(*s, outgoing, shares)).collect();
        assert_eq!(parts, [4500, 14987, 25518]);
        assert!(parts.iter().sum::<u64>() <= outgoing);
        // 3000 came in for 1000 shares: the index is 3 * Q a share.
        assert_eq!(proceeds(100, 3 * Q, 0), Some(300));
        assert_eq!(proceeds(100, 3 * Q, 200 * Q), Some(100));
        assert_eq!(proceeds(100, 3 * Q + 1, 300 * Q), Some(0));
        assert_eq!(proceeds(100, 3 * Q, 301 * Q), None);
        assert_eq!(remaining(5, 10, 0), 0);
    }

    #[test]
    fn an_orders_remainder_in_both_tokens() {
        // A bid of 9000 quote at 90 ticks of 100, lots of 100 base.
        assert_eq!(remaining_both(true, 9000, 90, 100, 100), (100, 9000));
        assert_eq!(remaining_both(false, 100, 90, 100, 100), (100, 9000));
        assert_eq!(remaining_both(true, 9000, 0, 100, 100), (0, 0));
    }

    #[test]
    fn claims_of_stops_loans_lending_and_liquidity() {
        assert_eq!(stop_claim(3, 4, 10, 7), (1, 4));
        assert_eq!(stop_claim(3, 4, 10, 0), (0, 0));
        assert_eq!(loan_claim(3, 10, 7), 4);
        assert_eq!(loan_claim(3, 10, 0), 0);
        assert_eq!(lender_value(50, 70, 30, 100), 50);
        assert_eq!(liquidity_value(10, 1000, 5000, 100), (100, 500));
    }
}
