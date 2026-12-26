//! Bounded fallback for ordinary payments. Discover sequences independently of
//! notional: a fixed fee can make both a tiny probe and the full send fail.

use super::*;
use crate::pricing::PoolKey;
use std::collections::VecDeque;

const MAX_SCANS: usize = 16_384;
const MAX_PREFIXES: usize = 2_048;
const MAX_ROUTES: usize = 128;
const SHORTLIST: usize = 16;
const MAX_FILLS: usize = 4_096;

type Node = (AccountNumber, u16);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Resource {
    Line(AccountNumber, AccountNumber, u16),
    Order(AccountNumber, u16, u16),
}

#[derive(Clone)]
struct Limit {
    key: Resource,
    draw: usize,
    capacity: u64,
}

#[derive(Clone, Default)]
struct Path {
    nodes: Vec<Node>,
    terms: Terms,
    limits: Vec<Limit>,
}

struct Candidate {
    path: Path,
    min: PathQuote,
    max: PathQuote,
}

fn contribution(q: &PathQuote, exact_out: bool) -> u64 {
    if exact_out {
        q.amount_out
    } else {
        q.amount_in
    }
}

type Usage = HashMap<Resource, u64>;

impl Path {
    // Every resource is unique within a path: a line repeats its destination
    // node, an order repeats its source node, and we reject repeated pools.
    fn price(&self, input: u64, used: &Usage) -> Option<PathQuote> {
        let draws = self.terms.forward(input).ok()?.draws;
        for limit in &self.limits {
            let prior = used.get(&limit.key).copied().unwrap_or(0);
            if draws[limit.draw] > i64::MAX as u64
                || draws[limit.draw] > limit.capacity.saturating_sub(prior)
            {
                return None;
            }
        }
        let amount_out = *draws.last()?;
        let hops = self
            .nodes
            .iter()
            .zip(draws)
            .map(|(&(account, asset_id), amount)| QuotedHop {
                account,
                asset_id,
                amount,
            })
            .collect();
        Some(PathQuote {
            hops,
            amount_in: input,
            amount_out,
        })
    }

    // Above the first positive send, each draw is nondecreasing until a
    // capacity, order or arithmetic limit stops it. Search inputs, not outputs:
    // an FX conversion may skip the requested output entirely.
    fn largest(
        &self,
        min: &PathQuote,
        mut hi: u64,
        cap: u64,
        exact_out: bool,
        used: &Usage,
    ) -> PathQuote {
        let mut best = min.clone();
        if !exact_out {
            hi = hi.min(cap);
        } else if let Ok(input) = self.terms.required_send(cap) {
            hi = hi.min(input);
        }
        while best.amount_in < hi {
            let mid = best.amount_in + (hi - best.amount_in).div_ceil(2);
            match self.price(mid, used) {
                Some(q) if contribution(&q, exact_out) <= cap => best = q,
                _ => hi = mid - 1,
            }
        }
        // Don't spend extra input on the same rounded output.
        if exact_out {
            if let Ok(input) = self.terms.required_send(best.amount_out) {
                if let Some(q) = self.price(input, used) {
                    if q.amount_out == best.amount_out && input < best.amount_in {
                        return q;
                    }
                }
            }
        }
        best
    }

    fn candidate(self, amount: u64, exact_out: bool) -> Option<Candidate> {
        let used = Usage::new();
        let min = self.price(self.terms.required_send(1).ok()?, &used)?;
        if contribution(&min, exact_out) > amount {
            return None;
        }
        let max = self.largest(&min, self.limits[0].capacity, amount, exact_out, &used);
        Some(Candidate {
            path: self,
            min,
            max,
        })
    }
}

fn pool_key(owner: AccountNumber, from: u16, to: u16) -> PoolKey {
    let (lo, hi) = unordered_pair(from, to);
    (owner, lo, hi)
}

/// Call after single-path search fails. Returns only complete, distinct legs;
/// `exact_out` requires equality, including for invoice amounts. This is a
/// feasibility search, not a global best-price or no-route proof.
#[allow(clippy::too_many_arguments)]
pub fn find_payment_split(
    lines: &[LineEdge],
    routing: &[RoutingEdge],
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    amount: u64,
    from_asset: u16,
    to_asset: u16,
    max_hops: u8,
    now: i64,
    exact_out: bool,
) -> Option<Vec<PathQuote>> {
    if sender == payee || amount < 2 || max_hops < 2 {
        return None;
    }
    let max_hops = (max_hops as usize).min(crate::route::SLOTS);
    let index = index_lines(lines);
    let routing = LiveForwards::new(routing, now);
    // Index relay precedence in both directions without scanning all FX edges
    // for each attempted extension.
    let relays: HashSet<_> = fx
        .iter()
        .filter(|e| matches!(e.pricing, FxPricing::Relay { .. }))
        .map(|e| pool_key(e.poster, e.from_asset, e.to_asset))
        .collect();
    let mut offers = HashMap::new();
    for e in fx {
        if matches!(e.pricing, FxPricing::Order { .. })
            && (relays.contains(&pool_key(e.poster, e.from_asset, e.to_asset))
                || !fx_visible(e, &[], now))
        {
            continue;
        }
        offers
            .entry((e.poster, e.from_asset, e.to_asset))
            .or_insert(e);
    }

    let mut queue = VecDeque::from([Path::default()]);
    let mut routes = Vec::new();
    let mut scans = 0;
    let mut prefixes = 0;
    'search: while let Some(path) = queue.pop_front() {
        let (debtor, asset) = path.nodes.last().copied().unwrap_or((sender, from_asset));
        let Some(outgoing) = index.by_debtor.get(&debtor) else {
            continue;
        };
        let i = path.nodes.len();
        for line in outgoing {
            scans += 1;
            if scans > MAX_SCANS || routes.len() == MAX_ROUTES {
                break 'search;
            }
            let node = (line.creditor, line.asset_id);
            let done = node == (payee, to_asset);
            if line.creditor == sender
                || line.creditor == debtor
                || path.nodes.contains(&node)
                || (!done && (i + 1 >= max_hops || prefixes >= MAX_PREFIXES))
            {
                continue;
            }
            let mut next = path.clone();
            let limit = if i == 0 {
                if line.asset_id != from_asset {
                    continue;
                }
                line.total_limit()
            } else {
                let Some(policy) = routing.resolve(line.creditor, debtor, line.asset_id) else {
                    continue;
                };
                let swap = if line.asset_id == asset {
                    None
                } else {
                    let Some(edge) = offers.get(&(debtor, asset, line.asset_id)) else {
                        continue;
                    };
                    let swap = edge.swap(&mut next.terms.pools);
                    match swap {
                        Swap::Order { remaining, .. } => next.limits.push(Limit {
                            key: Resource::Order(debtor, asset, line.asset_id),
                            draw: i - 1, // gross input, before conversion or fees
                            capacity: remaining,
                        }),
                        Swap::Pool { .. } if next.terms.pools == path.terms.pools => continue,
                        Swap::Pool { .. } => {}
                    }
                    Some(swap)
                };
                next.terms.hops.push(Hop {
                    swap,
                    fee_fixed: policy.hop_fee_fixed,
                    fee_ppm: policy.hop_fee_ppm,
                });
                line.forward_limit(policy, &index.known)
            };
            if limit == 0 {
                continue;
            }
            next.nodes.push(node);
            next.limits.push(Limit {
                key: Resource::Line(debtor, line.creditor, line.asset_id),
                draw: i,
                capacity: limit,
            });
            if done {
                if let Some(c) = next.candidate(amount, exact_out) {
                    if contribution(&c.max, exact_out) == amount {
                        return None; // single route suffices
                    }
                    routes.push(c);
                }
            } else {
                queue.push_back(next);
                prefixes += 1;
            }
        }
    }
    routes.sort_by_key(|c| std::cmp::Reverse(contribution(&c.max, exact_out)));
    routes.dedup_by(|a, b| a.path.nodes == b.path.nodes);
    routes.truncate(SHORTLIST);
    let mut budget = MAX_FILLS;
    for n in 2..=split::MAX_LEGS.min(routes.len()) {
        if let Some(plan) = choose(&routes, n, amount, exact_out, &mut Vec::new(), &mut budget) {
            return Some(plan);
        }
    }
    None
}

// Enumerate only small subsets of the shortlist. The independent maxima are
// optimistic: sharing lines or orders can only reduce them.
fn choose<'a>(
    routes: &'a [Candidate],
    slots: usize,
    amount: u64,
    exact_out: bool,
    group: &mut Vec<&'a Candidate>,
    budget: &mut usize,
) -> Option<Vec<PathQuote>> {
    if routes.len() < slots || *budget == 0 {
        return None;
    }
    let upper = group
        .iter()
        .copied()
        .chain(&routes[..slots])
        .fold(0u64, |sum, c| {
            sum.saturating_add(contribution(&c.max, exact_out))
        });
    if upper < amount {
        return None;
    }
    if slots == 0 {
        let mut used = Usage::new();
        let mut left = amount;
        let mut plan = Vec::new();
        for c in group.iter() {
            left = left.checked_sub(contribution(&c.min, exact_out))?;
            for l in &c.path.limits {
                let total = used.entry(l.key).or_default();
                *total = total.checked_add(c.min.hops[l.draw].amount)?;
                if *total > l.capacity {
                    return None;
                }
            }
            plan.push(c.min.clone());
        }
        return fill(group, plan, used, left, exact_out, 0, budget);
    }
    for (i, c) in routes.iter().enumerate() {
        if group.iter().any(|other| {
            other.path.nodes == c.path.nodes
                || other
                    .path
                    .terms
                    .pools
                    .iter()
                    .any(|(key, _, _)| c.path.terms.pools.iter().any(|(k, _, _)| k == key))
        }) {
            continue;
        }
        group.push(c);
        let result = choose(
            &routes[i + 1..],
            slots - 1,
            amount,
            exact_out,
            group,
            budget,
        );
        group.pop();
        if result.is_some() || *budget == 0 {
            return result;
        }
    }
    None
}

// Start with all minima reserved. Grow one leg at a time, trying other fill
// orders if a bottleneck strands the remainder. Never credit an opposing draw
// as fresh headroom: the original directed limits are conservative in any order.
fn fill(
    group: &[&Candidate],
    plan: Vec<PathQuote>,
    used: Usage,
    left: u64,
    exact_out: bool,
    filled: usize,
    budget: &mut usize,
) -> Option<Vec<PathQuote>> {
    if left == 0 {
        plan.iter()
            .try_fold(0u64, |n, q| n.checked_add(contribution(q, !exact_out)))?;
        return Some(plan);
    }
    for (i, c) in group.iter().enumerate() {
        if filled & (1 << i) != 0 {
            continue;
        }
        let mut other = used.clone();
        for l in &c.path.limits {
            *other.get_mut(&l.key)? -= c.min.hops[l.draw].amount;
        }
        let base = contribution(&c.min, exact_out);
        // At the last pair, try a few neighbouring fills: an FX step may
        // skip the remainder, or a fee rounding unit may free a shared line.
        let rounds = c
            .path
            .terms
            .hops
            .iter()
            .any(|h| h.swap.is_some() || h.fee_ppm != 0);
        let attempts = if rounds && group.len() - filled.count_ones() as usize == 2 {
            4
        } else {
            1
        };
        let mut cap = base + left;
        for _ in 0..attempts {
            *budget = budget.checked_sub(1)?;
            let q = c
                .path
                .largest(&c.min, c.max.amount_in, cap, exact_out, &other);
            let added = contribution(&q, exact_out) - base;
            if added == 0 {
                break;
            }
            cap = base + added - 1;
            let mut next_used = other.clone();
            for l in &c.path.limits {
                *next_used.get_mut(&l.key)? += q.hops[l.draw].amount;
            }
            let mut next = plan.clone();
            next[i] = q;
            if let Some(result) = fill(
                group,
                next,
                next_used,
                left - added,
                exact_out,
                filled | (1 << i),
                budget,
            ) {
                return Some(result);
            }
        }
    }
    None
}
