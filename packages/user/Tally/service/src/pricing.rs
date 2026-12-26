//! One pricing walk for a path, shared by the chain and the path search.
//!
//! A caller reads what each hop charges into [`Terms`] once: the chain from
//! its tables (`tables/path.rs`), the search from its graph (`path_find.rs`).
//! Pricing reads nothing else, so the amounts a quote seals are the amounts
//! the chain computes when it runs the route.

use std::fmt;

use psibase::AccountNumber;

use crate::math::{
    move_curve, smallest_input_for_output, try_apply_hop_fee, try_apply_rate, try_invert_hop_fee,
    try_invert_rate, try_swap_in, Unpriced,
};

/// A pool: its owner and its two assets, low first.
pub type PoolKey = (AccountNumber, u16, u16);

/// The pools a path touches, with their reserves `(lo, hi)`.
///
/// A pool touched twice has one entry, so the second touch sees the
/// reserves the first one moved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pools(Vec<(PoolKey, u64, u64)>);

impl Pools {
    /// The index of `key`, adding it with these reserves the first time.
    pub fn index(&mut self, key: PoolKey, reserve_lo: u64, reserve_hi: u64) -> usize {
        if let Some(i) = self.0.iter().position(|(k, _, _)| *k == key) {
            return i;
        }
        self.0.push((key, reserve_lo, reserve_hi));
        self.0.len() - 1
    }

    /// Each pool with its reserves `(lo, hi)`, in index order.
    pub fn iter(&self) -> impl Iterator<Item = &(PoolKey, u64, u64)> {
        self.0.iter()
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    /// Reserves `(in, out)` for a swap out of the low asset when `from_lo`.
    fn reserves(&self, pool: usize, from_lo: bool) -> (u64, u64) {
        let (_, lo, hi) = self.0[pool];
        if from_lo {
            (lo, hi)
        } else {
            (hi, lo)
        }
    }

    fn set_reserves(&mut self, pool: usize, from_lo: bool, reserve_in: u64, reserve_out: u64) {
        let entry = &mut self.0[pool];
        (entry.1, entry.2) = if from_lo {
            (reserve_in, reserve_out)
        } else {
            (reserve_out, reserve_in)
        };
    }
}

/// How a hop changes currency before its forward fee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swap {
    /// A fixed-rate order: `(in - fee_fixed) * rate / RATE_SCALE`, taking at
    /// most `remaining` in.
    Order {
        fee_fixed: u64,
        rate: u64,
        remaining: u64,
    },
    /// A constant-product pool in [`Pools`], swapped out of its low asset
    /// when `from_lo`. Its fee comes off the input before conversion.
    Pool {
        pool: usize,
        from_lo: bool,
        fee_ppm: u32,
    },
}

impl Swap {
    /// What `amount` converts to. A pool's reserves move.
    pub fn convert(&self, amount: u64, pools: &mut Pools) -> Result<u64, Stop> {
        match *self {
            Swap::Order {
                fee_fixed,
                rate,
                remaining,
            } => {
                if amount > remaining {
                    return Err(Stop::OverRemaining);
                }
                if fee_fixed >= amount {
                    return Err(Stop::OrderFeeTakesAll);
                }
                try_apply_rate(amount, fee_fixed, rate).ok_or(Stop::OrderRateFails)
            }
            Swap::Pool {
                pool,
                from_lo,
                fee_ppm,
            } => {
                let (reserve_in, reserve_out) = pools.reserves(pool, from_lo);
                let (out, reserve_in, reserve_out) =
                    move_curve(reserve_in, reserve_out, amount, fee_ppm)
                        .ok_or(Stop::PoolPaysNothing)?;
                pools.set_reserves(pool, from_lo, reserve_in, reserve_out);
                Ok(out)
            }
        }
    }
}

/// What a hop passes on after a forward fee: `fee_ppm` of `amount`, then
/// `fee_fixed`.
pub fn forward_fee(amount: u64, fee_fixed: u64, fee_ppm: u32) -> Result<u64, Stop> {
    try_apply_hop_fee(amount, fee_fixed, fee_ppm).ok_or(Stop::ForwardFeeTakesAll)
}

/// Hop `i >= 1` of a path: what the account drawn at hop `i - 1` does with
/// that draw before the account at hop `i` is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hop {
    /// Set when the asset changes at this hop.
    pub swap: Option<Swap>,
    /// That account's forward fee.
    pub fee_fixed: u64,
    pub fee_ppm: u32,
}

/// A path's prices: a [`Hop`] for each hop after the first, and the pools
/// they touch. The first hop is the sender's own draw and has no terms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    pub hops: Vec<Hop>,
    pub pools: Pools,
}

/// A send priced along a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Priced {
    /// What each hop draws. The first is the send.
    pub draws: Vec<u64>,
    /// The pools after the path, in [`Terms::pools`] order.
    pub pools: Pools,
}

impl Terms {
    /// What each hop draws for a send of `amount`.
    pub fn forward(&self, amount: u64) -> Result<Priced, Stop> {
        let mut pools = self.pools.clone();
        let mut draws = Vec::with_capacity(self.hops.len() + 1);
        let mut draw = amount;
        draws.push(draw);
        for hop in &self.hops {
            if let Some(swap) = hop.swap {
                draw = swap.convert(draw, &mut pools)?;
            }
            draw = forward_fee(draw, hop.fee_fixed, hop.fee_ppm)?;
            draws.push(draw);
        }
        Ok(Priced { draws, pools })
    }

    /// The smallest send that delivers at least `target` on the last hop.
    ///
    /// Walks back from `target`, undoing each fee and conversion. A pool
    /// touched twice is searched forward instead: walking back would price
    /// both touches on the reserves the path started with.
    pub fn required_send(&self, target: u64) -> Result<u64, Stop> {
        if self.touches_a_pool_twice() {
            return smallest_input_for_output(target, |amount| {
                self.forward(amount)
                    .map(|priced| priced.draws[priced.draws.len() - 1])
                    .map_err(Unpriced::from)
            })
            .ok_or(Stop::PoolCannotPay);
        }
        let mut need = target;
        for hop in self.hops.iter().rev() {
            need = try_invert_hop_fee(need, hop.fee_fixed, hop.fee_ppm).ok_or(Stop::Overflow)?;
            match hop.swap {
                None => {}
                Some(Swap::Order {
                    fee_fixed,
                    rate,
                    remaining,
                }) => {
                    need = try_invert_rate(need, fee_fixed, rate).ok_or(Stop::Overflow)?;
                    if need > remaining {
                        return Err(Stop::OverRemaining);
                    }
                }
                Some(Swap::Pool {
                    pool,
                    from_lo,
                    fee_ppm,
                }) => {
                    let (reserve_in, reserve_out) = self.pools.reserves(pool, from_lo);
                    need = try_swap_in(reserve_in, reserve_out, need, fee_ppm)
                        .ok_or(Stop::PoolCannotPay)?;
                }
            }
        }
        Ok(need)
    }

    fn touches_a_pool_twice(&self) -> bool {
        let mut seen = vec![false; self.pools.len()];
        self.hops.iter().any(|hop| match hop.swap {
            Some(Swap::Pool { pool, .. }) => std::mem::replace(&mut seen[pool], true),
            _ => false,
        })
    }
}

/// Why a path could not be priced. The chain aborts with its message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// An order's fixed fee is all of what reaches it.
    OrderFeeTakesAll,
    /// An order's rate leaves nothing of what reaches it, or overflows.
    OrderRateFails,
    /// More reaches an order than it has remaining.
    OverRemaining,
    /// A pool pays nothing for what reaches it.
    PoolPaysNothing,
    /// No send gets that much out of the path's pools.
    PoolCannotPay,
    /// A forward fee is all of what reaches it.
    ForwardFeeTakesAll,
    /// The send it needs does not fit in a `u64`.
    Overflow,
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Stop::OrderFeeTakesAll => "fixed fee consumes entire amount",
            Stop::OrderRateFails => "rate conversion failed",
            Stop::OverRemaining => "fx offer amount exceeds remaining",
            Stop::PoolPaysNothing => "relay swap produced nothing",
            Stop::PoolCannotPay => "relay cannot produce that output",
            Stop::ForwardFeeTakesAll => "forward fee consumes entire amount",
            Stop::Overflow => "path amount overflow",
        })
    }
}

impl From<Stop> for Unpriced {
    /// An order's remaining is the one cap on how much a path takes in.
    /// Every other stop is an amount too small to survive the path.
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::OverRemaining => Unpriced::OverCap,
            _ => Unpriced::TooSmall,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{PPM_SCALE, RATE_SCALE};

    fn acct(s: &str) -> AccountNumber {
        s.parse().unwrap()
    }

    fn fee(fee_ppm: u32) -> Hop {
        Hop {
            swap: None,
            fee_fixed: 0,
            fee_ppm,
        }
    }

    /// 10,000 through a 5% fee draws 9,500, and 9,500 needs 10,000.
    #[test]
    fn a_fee_prices_both_ways() {
        let terms = Terms {
            hops: vec![fee(PPM_SCALE * 5 / 100)],
            pools: Pools::default(),
        };
        assert_eq!(terms.forward(10_000).unwrap().draws, vec![10_000, 9_500]);
        assert_eq!(terms.required_send(9_500), Ok(10_000));
    }

    /// An order checks what it has remaining before its fee.
    #[test]
    fn an_order_caps_what_it_takes() {
        let order = |fee_fixed, remaining| Terms {
            hops: vec![Hop {
                swap: Some(Swap::Order {
                    fee_fixed,
                    rate: RATE_SCALE * 70 / 100,
                    remaining,
                }),
                ..fee(0)
            }],
            pools: Pools::default(),
        };
        assert_eq!(
            order(0, 1_000).forward(1_000).unwrap().draws,
            vec![1_000, 700]
        );
        assert_eq!(order(0, 999).forward(1_000), Err(Stop::OverRemaining));
        assert_eq!(
            order(1_000, 1_000).forward(1_000),
            Err(Stop::OrderFeeTakesAll)
        );
        assert_eq!(order(0, 999).required_send(700), Err(Stop::OverRemaining));
        assert_eq!(order(0, 1_000).required_send(700), Ok(1_000));
    }

    /// The round trip of `relay_round_trip_prices_updated_reserves`: the
    /// second touch sees the first one's reserves, and the search prices it.
    #[test]
    fn a_pool_touched_twice_is_priced_on_moved_reserves() {
        let mut pools = Pools::default();
        let pool = pools.index((acct("john"), 1, 2), 10_000, 15_000);
        assert_eq!(pools.index((acct("john"), 1, 2), 1, 1), pool);
        let terms = Terms {
            hops: vec![
                fee(0),
                Hop {
                    swap: Some(Swap::Pool {
                        pool,
                        from_lo: true,
                        fee_ppm: 0,
                    }),
                    ..fee(0)
                },
                fee(0),
                Hop {
                    swap: Some(Swap::Pool {
                        pool,
                        from_lo: false,
                        fee_ppm: 0,
                    }),
                    ..fee(0)
                },
            ],
            pools,
        };
        let priced = terms.forward(1_000).unwrap();
        assert_eq!(priced.draws[4], 999);
        assert_eq!(priced.pools.iter().next().unwrap().1, 10_001);
        assert_eq!(terms.required_send(500), Ok(501));
    }
}
