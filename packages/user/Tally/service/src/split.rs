//! Quote an exact input across independent pools of the same pair. Direct
//! token sales and IOU swaps via one intermediary share this bounded search.

use crate::math::{try_apply_hop_fee, try_invert_hop_fee, try_swap_in, try_swap_out, PPM_SCALE};
use psibase::AccountNumber;
use std::cmp::Reverse;

pub const MAX_LEGS: usize = 4;
const MAX_CANDIDATES: usize = 8;

#[derive(Clone, Copy, Debug, Default)]
pub struct Fee {
    pub fixed: u64,
    pub ppm: u32,
}

impl Fee {
    fn apply(self, amount: u64) -> Option<u64> {
        try_apply_hop_fee(amount, self.fixed, self.ppm)
    }

    fn input(self, amount: u64) -> Option<u64> {
        try_invert_hop_fee(amount, self.fixed, self.ppm)
    }
}

/// One curve, its input fee, and the owner's forward in the output asset.
#[derive(Clone, Copy, Debug)]
pub struct Pool {
    pub owner: AccountNumber,
    pub reserve_in: u64,
    pub reserve_out: u64,
    pub swap_fee_ppm: u32,
    pub fee: Fee,
}

impl Pool {
    pub fn owed(&self, amount: u64) -> Option<u64> {
        let face = try_swap_out(self.reserve_in, self.reserve_out, amount, self.swap_fee_ppm)?;
        self.fee.apply(face)
    }

    /// First input paying at least `owed`, including all rounding steps.
    fn input(&self, owed: u64) -> Option<u64> {
        let face = self.fee.input(owed)?;
        try_swap_in(self.reserve_in, self.reserve_out, face, self.swap_fee_ppm)
    }

    /// A split leg must pay something and fit the seller's willingness to hold
    /// this claim. The last affordable input may be on a long rounding plateau.
    pub fn candidate(self, capacity: u64, reverse: u64) -> Option<Candidate> {
        let min = self.input(1)?;
        let max = match capacity.checked_add(1).and_then(|next| self.input(next)) {
            Some(next) => next - 1,
            None => {
                // Only floor(gross * keep / PPM_SCALE) enters the reserve.
                // Include the last plateau before that exceeds the room.
                let room = (u64::MAX - self.reserve_in) as u128;
                let keep = (PPM_SCALE - self.swap_fee_ppm) as u128;
                let gross = ((room + 1) * PPM_SCALE as u128 - 1) / keep;
                gross.min(u64::MAX as u128) as u64
            }
        };
        (min <= max).then_some(Candidate {
            pool: self,
            before: Fee::default(),
            after: Fee::default(),
            min,
            max,
            reverse,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pool: Pool,
    // For a remote pool, the intermediary forwards both before and after it.
    before: Fee,
    after: Fee,
    min: u64,
    max: u64,
    reverse: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub owner: AccountNumber,
    pub amount_in: u64,
    pub owed: u64,
    netted: u64,
}

#[derive(Default, Debug)]
pub struct Plan {
    pub legs: Vec<Leg>,
    pub owed: u64,
    netted: u64,
}

impl Candidate {
    /// The two inner lines carry the amounts *after* the intermediary's
    /// input fee and the pool owner's output fee, respectively. Translate
    /// their limits back to sends, keeping the last affordable rounding step.
    pub(crate) fn via(mut self, before: Fee, capacity: u64, after: Fee) -> Option<Self> {
        self.before = before;
        self.after = after;
        self.min = self.input(1)?;
        self.max = self
            .max
            .min(capacity)
            .checked_add(1)
            .and_then(|next| before.input(next))
            .map_or(u64::MAX, |next| next - 1);
        (self.min <= self.max).then_some(self)
    }

    fn input(&self, owed: u64) -> Option<u64> {
        self.before.input(self.pool.input(self.after.input(owed)?)?)
    }

    fn fill(&self, amount_in: u64) -> Option<Leg> {
        if !(self.min..=self.max).contains(&amount_in) {
            return None;
        }
        let received = self.before.apply(amount_in)?;
        let owed = self.after.apply(self.pool.owed(received)?)?;
        Some(Leg {
            owner: self.pool.owner,
            amount_in,
            owed,
            netted: owed.min(self.reverse),
        })
    }

    fn rank(&self, amount: u64) -> (u64, u64) {
        self.fill(amount.min(self.max))
            .map_or((0, 0), |leg| (leg.owed, leg.netted))
    }

    // Probe the adjacent raw units and the two ends of the current output
    // plateau. A small input change can be worth many units, or none at all.
    fn nearby(&self, x: u64) -> Vec<Leg> {
        let Some(base) = self.fill(x) else {
            return Vec::new();
        };
        let mut choices = vec![base];
        for amount in [
            x.saturating_add(1),
            x - 1,
            self.input(base.owed).unwrap_or(x),
            self.input(base.owed + 1).unwrap_or(x),
        ] {
            if !choices.iter().any(|leg| leg.amount_in == amount) {
                choices.extend(self.fill(amount));
            }
        }
        choices
    }
}

/// Multiply by a fraction <= 1 without overflowing a normalised product.
/// Both terms are at most PPM_SCALE squared, so the remainder product fits.
fn scale(value: u128, n: u128, d: u128) -> u128 {
    value / d * n + value % d * n / d
}

/// With reserves T,F, input after fees p*x - b and output fraction q,
/// equal marginal returns give x + (T-b)/p = lambda * sqrt(T*F*q/p).
/// Clamp to each usable input range and solve again as limits bind. Only
/// this estimate ignores rounding; every comparison uses actual draws.
fn allocate(pools: &[Candidate], amount: u64) -> Option<[u64; MAX_LEGS]> {
    let min: u128 = pools.iter().map(|p| p.min as u128).sum();
    let max: u128 = pools.iter().map(|p| p.max as u128).sum();
    if !(min..=max).contains(&(amount as u128)) {
        return None;
    }

    let s = PPM_SCALE as u128;
    let mut keep = [0u128; MAX_LEGS];
    let mut weights = [0u128; MAX_LEGS];
    let mut lower = [0u128; MAX_LEGS];
    let mut upper = [0u128; MAX_LEGS];
    let mut remaining = amount as u128 - min;
    for (i, p) in pools.iter().enumerate() {
        // Shift the minimum rather than T alone: b can exceed T, but the
        // smallest viable send always covers the fixed fee.
        let before_keep = s - p.before.ppm as u128;
        let pool_keep = s - p.pool.swap_fee_ppm as u128;
        keep[i] = before_keep * pool_keep;
        let paid = p.min as u128 * before_keep - p.before.fixed as u128 * s;
        lower[i] = (p.pool.reserve_in as u128 * s * s + paid * pool_keep) / keep[i];
        upper[i] = lower[i] + (p.max - p.min) as u128;
        remaining += lower[i];
        weights[i] = p.pool.reserve_in as u128 * p.pool.reserve_out as u128;
    }
    // Normalise together to retain small pools. Use min(p)/p rather than
    // 1/p so no fraction grows the product. Leave room for the sum of four
    // weights times the shifted bounds (which can be larger than u64).
    let min_keep = *keep[..pools.len()].iter().min()?;
    let shift = weights.iter().max()?.leading_zeros();
    // Keep the original 60-bit seeds for direct pools; changing a seed by a
    // single unit can change which rounding thresholds get probed.
    let trim = 66u32
        .saturating_sub(upper.iter().sum::<u128>().leading_zeros())
        .max(4);
    for (i, p) in pools.iter().enumerate() {
        let w = scale(weights[i] << shift, min_keep, keep[i]);
        let w = scale(w, s - p.pool.fee.ppm as u128, s);
        let w = scale(w, s - p.after.ppm as u128, s);
        weights[i] = (w.isqrt() >> trim).max(1);
    }

    let mut inputs = [0; MAX_LEGS];
    loop {
        let denominator: u128 = weights.iter().sum();
        let mut shares = [0u128; MAX_LEGS];
        for i in 0..pools.len() {
            if weights[i] != 0 {
                shares[i] =
                    (remaining * weights[i]).clamp(lower[i] * denominator, upper[i] * denominator);
            }
        }
        let assigned: u128 = shares.iter().sum();
        let target = remaining * denominator;
        if assigned == target {
            for (i, p) in pools.iter().enumerate() {
                if weights[i] != 0 {
                    inputs[i] = p.min + (shares[i] / denominator - lower[i]) as u64;
                }
            }
            return Some(inputs);
        }
        // If clamping assigned too much, lambda has to fall, so only lower
        // bounds are final. If too little, only upper bounds are final.
        for (i, p) in pools.iter().enumerate() {
            let (bound, reserve) = if assigned > target {
                (p.min, lower[i])
            } else {
                (p.max, upper[i])
            };
            if weights[i] != 0 && shares[i] == reserve * denominator {
                inputs[i] = bound;
                weights[i] = 0;
                remaining -= reserve;
            }
        }
    }
}

/// An IOU split has one shared exit. If the peak pays too much, look for
/// an affordable allocation at a corner (all but one input at a bound).
/// The unrounded return is concave, so its minimum is at such a corner.
/// Bisect towards the peak, keeping the full input and an affordable side
/// even when individual rounding steps make the return non-monotone.
fn fit_exit(
    pools: &[Candidate],
    mut high: [u64; MAX_LEGS],
    amount: u64,
    limit: u64,
) -> Option<[u64; MAX_LEGS]> {
    let fits = |inputs: &[u64; MAX_LEGS]| {
        let total = pools
            .iter()
            .zip(inputs)
            .try_fold(0u128, |sum, (p, &x)| Some(sum + p.fill(x)?.owed as u128));
        total.is_some_and(|out| out <= limit as u128)
    };
    // The continuous allocation rounded down each share independently.
    let mut dust = amount - high.iter().sum::<u64>();
    for (p, x) in pools.iter().zip(&mut high).rev() {
        let add = dust.min(p.max - *x);
        *x += add;
        dust -= add;
    }
    if fits(&high) {
        return Some(high);
    }

    let mut low = (0..1 << pools.len()).find_map(|mask| {
        let mut corner = [0; MAX_LEGS];
        let mut left = amount;
        for (i, p) in pools.iter().enumerate() {
            corner[i] = if mask & (1 << i) == 0 { p.min } else { p.max };
            left = left.checked_sub(corner[i])?;
        }
        for (i, p) in pools.iter().enumerate() {
            if left <= p.max - corner[i] {
                let mut trial = corner;
                trial[i] += left;
                if fits(&trial) {
                    return Some(trial);
                }
            }
        }
        None
    })?;
    loop {
        let mut mid = [0; MAX_LEGS];
        let mut carry = 0u128;
        for i in 0..pools.len() {
            let sum = low[i] as u128 + high[i] as u128 + carry;
            mid[i] = (sum / 2) as u64;
            carry = sum % 2;
        }
        if mid == low || mid == high {
            return Some(low);
        }
        if fits(&mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
}

/// Reprice nearby integer allocations. The last pool takes the exact residual,
/// so no input is dropped. At most 5^3 trials, regardless of trade size.
fn reprice(
    choices: &[Vec<Leg>],
    last: &Candidate,
    remaining: u64,
    room: u64,
    legs: &mut Vec<Leg>,
    best: &mut Plan,
) {
    if let Some((head, rest)) = choices.split_first() {
        for leg in head {
            if leg.amount_in < remaining && leg.owed < room {
                legs.push(*leg);
                reprice(
                    rest,
                    last,
                    remaining - leg.amount_in,
                    room - leg.owed,
                    legs,
                    best,
                );
                legs.pop();
            }
        }
    } else if let Some(final_leg) = last.fill(remaining).filter(|leg| leg.owed <= room) {
        let owed = final_leg.owed + legs.iter().map(|l| l.owed).sum::<u64>();
        let netted = final_leg.netted + legs.iter().map(|l| l.netted).sum::<u64>();
        if (owed, netted, Reverse(legs.len() + 1))
            > (best.owed, best.netted, Reverse(best.legs.len()))
        {
            best.owed = owed;
            best.netted = netted;
            best.legs.clone_from(legs);
            best.legs.push(final_leg);
        }
    }
}

/// Best split found among distinct neighbours. The caller also prices all
/// single-pool alternatives, including sales that do not require a credit line.
pub fn best(pools: Vec<Candidate>, amount: u64, max_pools: usize) -> Option<Plan> {
    search(pools, amount, max_pools, None)
}

/// Unlike a direct token sale, every IOU leg draws on the same two lines.
pub(crate) fn best_swap(
    mut pools: Vec<Candidate>,
    amount: u64,
    exit_capacity: u64,
) -> Option<Plan> {
    let mut seen = std::collections::HashSet::new();
    pools.retain_mut(|p| {
        // Each draw must fit a signed delta. Leave at least one output unit
        // for another leg *before* shortlisting, not just at settlement.
        p.max = p.max.min(i64::MAX as u64);
        if let Some(next) = p.input(exit_capacity) {
            p.max = p.max.min(next - 1);
        }
        p.min <= p.max && seen.insert(p.pool.owner)
    });
    search(pools, amount, MAX_LEGS, Some(exit_capacity))
}

fn search(
    mut pools: Vec<Candidate>,
    amount: u64,
    max_pools: usize,
    shared_exit: Option<u64>,
) -> Option<Plan> {
    let limit = max_pools.min(MAX_LEGS);
    pools.retain(|p| p.min < amount);
    if limit < 2 || pools.len() < 2 {
        return None;
    }
    // Bound the subset search to 154 combinations. Keep strong full-size
    // fills and also pools competitive at the size of a smaller leg.
    if pools.len() > MAX_CANDIDATES {
        pools.sort_by_cached_key(|p| Reverse(p.rank(amount)));
        pools[MAX_LEGS..].sort_by_cached_key(|p| Reverse(p.rank(amount / limit as u64)));
        pools.truncate(MAX_CANDIDATES);
    }

    let mut best = Plan::default();
    let mut legs = Vec::with_capacity(limit);
    for mask in 0usize..1 << pools.len() {
        if !(2..=limit).contains(&(mask.count_ones() as usize)) {
            continue;
        }
        let group: Vec<_> = pools
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (mask & (1 << i) != 0).then_some(*p))
            .collect();
        let Some(inputs) = allocate(&group, amount) else {
            continue;
        };
        // Rounding can make neighbours fit even when no corner does.
        let inputs = shared_exit
            .and_then(|cap| fit_exit(&group, inputs, amount, cap))
            .unwrap_or(inputs);
        let (last, rest) = group.split_last().unwrap();
        let choices: Vec<_> = rest.iter().zip(inputs).map(|(p, x)| p.nearby(x)).collect();
        reprice(
            &choices,
            last,
            amount,
            shared_exit.unwrap_or(u64::MAX),
            &mut legs,
            &mut best,
        );
        if best.legs.len() == 2 && shared_exit == Some(best.owed) {
            break;
        }
    }
    (best.owed > 0).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(owner: u64, tokens: u64, tally: u64) -> Pool {
        Pool {
            owner: AccountNumber::new(owner),
            reserve_in: tokens,
            reserve_out: tally,
            swap_fee_ppm: 0,
            fee: Fee::default(),
        }
    }

    fn open(p: Pool) -> Candidate {
        p.candidate(i64::MAX as u64, 0).unwrap()
    }

    #[test]
    fn identical_pools_share_equally_but_a_better_price_gets_more() {
        let mut pools: Vec<_> = (1..=3)
            .map(|i| open(pool(i, 9_000_000, 9_000_000)))
            .collect();
        let even = best(pools.clone(), 3_000_000, 4).unwrap();
        assert_eq!(even.owed, 2_700_000);
        assert!(even.legs.iter().all(|leg| leg.amount_in == 1_000_000));

        pools[0] = open(pool(1, 9_000_000, 9_090_000));
        let better = best(pools, 3_000_000, 4).unwrap();
        // Rounding each continuous share independently leaves a raw unit on the table.
        assert_eq!(better.owed, 2_709_134);
        assert_eq!(
            better.legs.iter().map(|l| l.amount_in).sum::<u64>(),
            3_000_000
        );
        assert!(better.legs[0].amount_in.abs_diff(1_033_195) <= 2);
    }

    #[test]
    fn percentage_changes_the_weights_and_fixed_fees_can_erase_the_gain() {
        let a = pool(1, 9_000_000, 9_000_000);
        let mut b = pool(2, 9_000_000, 9_000_000);
        b.fee.ppm = 190_000;
        let quote = best(vec![open(a), open(b)], 3_000_000, 2).unwrap();
        // The post-trade token reserves should be in the ratio 1 : sqrt(0.81).
        assert!(quote.legs[0].amount_in.abs_diff(2_052_632) <= 2);
        assert_eq!(quote.owed, 2_365_713);
        b.fee.fixed = 200_000;
        let costly = best(vec![open(a), open(b)], 3_000_000, 2).unwrap();
        assert_eq!(costly.owed, quote.owed - b.fee.fixed);
        assert!(costly.owed < a.owed(3_000_000).unwrap());
    }

    #[test]
    fn swap_fee_keeps_a_pool_out_until_slippage_justifies_it() {
        let mut costly = pool(3, 8_100, 8_100);
        costly.swap_fee_ppm = 190_000;
        let pools = vec![
            open(pool(1, 8_100, 8_100)),
            open(pool(2, 8_100, 8_100)),
            open(costly),
        ];
        let small = best(pools.clone(), 200, 3).unwrap();
        assert!(small.legs.iter().all(|leg| leg.owner != costly.owner));

        // Equal marginal returns at 2,700 each in the free pools and
        // 2,000 gross (1,620 priced) in the third.
        let large = best(pools, 7_400, 3).unwrap();
        assert_eq!(large.owed, 5_400);
        assert_eq!(large.legs[2].amount_in, 2_000);
    }

    #[test]
    fn swap_and_forwarding_fees_round_on_opposite_sides_of_the_curve() {
        let mut p = pool(1, 10, 100);
        p.swap_fee_ppm = 500_000;
        p.fee = Fee {
            fixed: 5,
            ppm: 500_000,
        };
        let c = p.candidate(3, 0).unwrap();
        assert_eq!((c.min, c.max), (4, 5));
        assert_eq!(p.owed(3), None);
        assert_eq!(p.owed(5), Some(3));
        assert_eq!(p.owed(6), Some(6));

        // The inner line carries the gross pool input, not the priced two.
        let before = Fee {
            fixed: 1,
            ppm: 500_000,
        };
        let via = c.via(before, 4, Fee::default()).unwrap();
        assert_eq!((via.min, via.max), (10, 11));
    }

    #[test]
    fn exact_credit_bounds_include_rounding_plateaus_and_skip_empty_fills() {
        let mut p = pool(1, 1_000, 10);
        p.fee.fixed = 1;
        p.fee.ppm = 200_000;
        let first = p.candidate(2, 0).unwrap();
        assert_eq!((first.min, first.max), (429, 999));
        assert_eq!(p.owed(first.min - 1), None);
        assert_eq!(p.owed(first.max), Some(2));
        assert_eq!(p.owed(first.max + 1), Some(3));
        assert!(p.candidate(0, 0).is_none());
        assert!(pool(2, 1, 100).candidate(49, 0).is_none());

        p.owner = AccountNumber::new(2);
        let pair = vec![first, p.candidate(2, 0).unwrap()];
        assert!(best(pair.clone(), 857, 2).is_none());
        assert_eq!(best(pair.clone(), 1_998, 2).unwrap().owed, 4);
        assert!(best(pair, 1_999, 2).is_none());
    }

    #[test]
    fn direct_sale_keeps_its_rounding_neighbour() {
        let mut a = pool(1, 114, 114);
        a.fee.fixed = 9;
        let quote = best(vec![open(a), open(pool(2, 171, 171))], 95, 2).unwrap();
        assert_eq!((quote.legs[0].amount_in, quote.owed), (39, 62));
    }

    #[test]
    fn iou_swap_checks_rounding_even_if_all_corners_exceed_the_exit() {
        let pair = (1..=2)
            .map(|id| {
                open(pool(id, 100, 100))
                    .via(Fee::default(), 52, Fee::default())
                    .unwrap()
            })
            .collect();
        // (48,52) and (50,50) both pay 66; only (49,51) fits.
        let plan = best_swap(pair, 100, 65).unwrap();
        assert_eq!(plan.owed, 65);
        assert_eq!(plan.legs[0].amount_in.abs_diff(50), 1);
    }

    #[test]
    fn iou_swap_drops_unusable_pools_before_shortlisting() {
        let pools = (1..=9)
            .map(|id| {
                let p = if id <= 7 {
                    pool(id, 1, 200)
                } else {
                    pool(id, 100, 100)
                };
                open(p).via(Fee::default(), 50, Fee::default()).unwrap()
            })
            .collect();
        let plan = best_swap(pools, 100, 66).unwrap();
        assert_eq!(plan.owed, 66);
        assert!(plan.legs.iter().all(|leg| leg.amount_in == 50));
    }

    #[test]
    fn iou_swap_input_fee_can_exceed_the_reserve() {
        let before = Fee {
            fixed: 100,
            ppm: 500_000,
        };
        let after = Fee { fixed: 100, ppm: 0 };
        let pair: Vec<_> = (1..=2)
            .map(|id| {
                let p = pool(id, 10, 1_000)
                    .candidate(166, 0)
                    .unwrap()
                    .via(before, 2, after)
                    .unwrap();
                assert_eq!((p.min, p.max), (204, 205));
                p
            })
            .collect();
        assert_eq!(best_swap(pair.clone(), 409, 132).unwrap().owed, 132);
        assert!(best_swap(pair, 411, 132).is_none());
    }

    #[test]
    fn swap_fee_applies_after_the_intermediary_fixed_charge() {
        let mut remote = pool(2, 1_000, 1_000);
        remote.swap_fee_ppm = 500_000;
        let before = Fee {
            fixed: 100,
            ppm: 500_000,
        };
        let via = open(remote).via(before, u64::MAX, Fee::default()).unwrap();
        let pair = vec![open(pool(1, 1_000, 1_000)), via];
        // Sending 1,200 through the intermediary prices (600 - 100) / 2.
        let peak = best_swap(pair.clone(), 2_700, 800).unwrap();
        assert_eq!((peak.legs[1].amount_in, peak.owed), (1_200, 800));
        assert_eq!(best_swap(pair, 2_700, 799).unwrap().owed, 799);
    }

    #[test]
    fn recompute_after_both_upper_and_lower_bounds_bind() {
        let capped = pool(1, 1_000, 10_000).candidate(200, 0).unwrap();
        let mut expensive = pool(2, 1_000, 100);
        expensive.fee.fixed = 40;
        let group = [capped, open(expensive), open(pool(3, 1_000, 1_000))];
        assert_eq!(allocate(&group, 2_000), Some([20, 695, 1_285, 0]));
    }

    #[test]
    fn ties_prefer_netting_then_fewer_legs() {
        let mut pools: Vec<_> = (1..=2)
            .map(|i| open(pool(i, 9_000_000, 9_000_000)))
            .collect();
        let mut third = pool(3, 9_000_000, 9_000_000);
        third.fee.fixed = 128_572; // Exactly the benefit of adding this pool.
        pools.push(open(third));
        let two = best(pools.clone(), 3_000_000, 3).unwrap();
        assert_eq!(two.legs.len(), 2);
        pools[2] = third.candidate(1_000_000, 500_000).unwrap();
        let three = best(pools, 3_000_000, 3).unwrap();
        assert_eq!(three.legs.len(), 3);
        assert_eq!(three.owed, two.owed);
        assert_eq!(three.netted, 500_000);
    }

    #[test]
    fn shortlist_includes_pools_competitive_only_at_smaller_sizes() {
        let mut pools: Vec<_> = (1..=9)
            .map(|i| open(pool(i, 9_000_000, 9_000_000)))
            .collect();
        let small = pool(10, 1_000_000, 1_700_000);
        pools.push(open(small));
        let quote = best(pools, 3_000_000, 10).unwrap();
        assert_eq!(quote.legs.len(), MAX_LEGS);
        assert!(quote.legs.iter().any(|l| l.owner == small.owner));
        assert_eq!(
            quote.legs.iter().map(|l| l.amount_in).sum::<u64>(),
            3_000_000
        );
    }

    #[test]
    fn small_high_price_pool_keeps_its_weight_beside_a_deep_pool() {
        let small = pool(1, 10, 10_000);
        let deep = pool(2, 1 << 62, 1 << 62);
        let quote = best(vec![open(small), open(deep)], 8_000, 2).unwrap();
        // 300 in the small pool pays 9,677. Putting everything there pays only 9,987.
        assert!(quote.owed >= 9_677 + 7_699, "{quote:?}");
    }

    #[test]
    fn reserve_headroom_includes_the_last_net_input_plateau() {
        let mut p = pool(1, u64::MAX - 2, u64::MAX);
        p.swap_fee_ppm = 600_000;
        let c = p.candidate(u64::MAX, 0).unwrap();
        assert_eq!((c.min, c.max), (3, 7));
        assert_eq!(p.owed(7), Some(2));
        assert_eq!(p.owed(8), None);
        p.swap_fee_ppm = PPM_SCALE;
        assert!(p.candidate(u64::MAX, 0).is_none());
    }

    #[test]
    fn full_gross_range_and_minimal_combined_keep_do_not_wrap() {
        let mut p = pool(1, u64::MAX / 2, u64::MAX);
        p.swap_fee_ppm = PPM_SCALE - 1;
        let c = open(p);
        assert_eq!(c.max, u64::MAX);
        let before = Fee {
            fixed: 1,
            ppm: PPM_SCALE - 1,
        };
        let via = c.via(before, u64::MAX, Fee::default()).unwrap();
        assert_eq!((via.min, via.max), (1_000_001_000_000, u64::MAX));
        assert!(!via.nearby(u64::MAX).is_empty());
        assert_eq!(allocate(&[via; 4], u64::MAX), Some([u64::MAX / 4; 4]));
    }

    #[test]
    fn large_reserves_and_aggregate_outputs_do_not_wrap() {
        let room = (1u64 << 62) - 1;
        let pools: Vec<_> = (1..=4)
            .map(|i| open(pool(i, u64::MAX - room, u64::MAX)))
            .collect();
        let quote = best(pools.clone(), 4 * room, 4).unwrap();
        assert_eq!(quote.owed, 4 * room);
        assert!(quote.legs.iter().all(|l| l.amount_in == room));
        assert!(best(pools, 4 * room + 1, 4).is_none());
        let overflow = (1..=4)
            .map(|i| pool(i, 1, 1 << 63).candidate(1 << 62, 0).unwrap())
            .collect();
        assert!(best(overflow, 4, 4).is_none());
    }
}
