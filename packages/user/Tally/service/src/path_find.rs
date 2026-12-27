//! Off-chain multi-hop path discovery for Tally `path_pay`.
//!
//! Algorithm mirrors TokenSwap's layered max-output search (`find_path` over
//! pools), but edges are **credit lines** (+ routing fees / FX policies), not
//! AMM pools. Pure logic — no chain IO.

use std::collections::{HashMap, HashSet};

use psibase::AccountNumber;

pub use crate::math::{PPM_SCALE, RATE_SCALE};
use crate::pricing::{forward_fee, Hop, Pools, Swap, Terms};
use crate::route::QuotedHop;
use crate::split;

mod payment;
pub use payment::find_payment_split;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdge {
    pub creditor: AccountNumber,
    pub debtor: AccountNumber,
    pub asset_id: u16,
    /// Reverse claim plus line headroom (raw units). 0 = closed.
    pub capacity: u64,
    /// Reverse claim included in `capacity` (what this creditor already owes
    /// the debtor). Unwind nets that pair; FX still uses the hop notional.
    pub reverse_claim: u64,
    /// What the debtor already owes this creditor (same-direction claim).
    pub exposure: u64,
    /// True if a real credit-line row exists (not a reverse-claim-only edge).
    pub is_line: bool,
}

impl LineEdge {
    fn total_limit(&self) -> u64 {
        // A shared line can cancel a reverse claim before opening exposure.
        // Pair::add_claim also needs each individual delta to fit an i64.
        let room = (i64::MAX as u64).saturating_sub(self.exposure);
        self.capacity.min(room.saturating_add(self.reverse_claim))
    }

    fn forward_limit(&self, policy: &RoutingEdge, known: &Known) -> u64 {
        let limit = self.total_limit();
        if policy.allow_unknown || known.contains(self.debtor, self.creditor, self.asset_id) {
            limit
        } else {
            limit.min(self.reverse_claim)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutingEdge {
    /// [`AccountNumber::new(0)`] = global (any next hop).
    pub creditor: AccountNumber,
    pub debtor: AccountNumber,
    pub asset_id: u16,
    pub hop_fee_fixed: u64,
    pub hop_fee_ppm: u32,
    /// Unix seconds; `0` = never.
    pub expires_at: i64,
    /// If false, the poster must have a credit line to the next hop.
    pub allow_unknown: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxEdge {
    /// Middle man / previous-hop creditor who posted the quote.
    pub poster: AccountNumber,
    pub from_asset: u16,
    pub to_asset: u16,
    pub pricing: FxPricing,
}

/// Graph terms before a path assigns a shared pool index to each relay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxPricing {
    Order {
        fee_fixed: u64,
        rate: u64,
        /// From-asset still accepted. Zero means the order is spent.
        remaining: u64,
        expires_at: i64,
    },
    Relay {
        reserve_in: u64,
        reserve_out: u64,
        /// Input fee, independent of the forward on the output.
        fee_ppm: u32,
    },
}

impl FxEdge {
    fn swap(&self, pools: &mut Pools) -> Swap {
        match self.pricing {
            FxPricing::Order {
                fee_fixed,
                rate,
                remaining,
                ..
            } => Swap::Order {
                fee_fixed,
                rate,
                remaining,
            },
            FxPricing::Relay {
                reserve_in,
                reserve_out,
                fee_ppm,
            } => {
                // Both directions of the relay must move the same reserves.
                let (lo, hi) = unordered_pair(self.from_asset, self.to_asset);
                let from_lo = self.from_asset == lo;
                let (reserve_lo, reserve_hi) = if from_lo {
                    (reserve_in, reserve_out)
                } else {
                    (reserve_out, reserve_in)
                };
                Swap::Pool {
                    pool: pools.index((self.poster, lo, hi), reserve_lo, reserve_hi),
                    from_lo,
                    fee_ppm,
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathQuote {
    pub hops: Vec<QuotedHop>,
    /// Amount drawn on the first hop (raw units of `from_asset`).
    pub amount_in: u64,
    /// Residual amount after all fees (raw units of last hop asset).
    pub amount_out: u64,
}

fn policy_live(expires_at: i64, now: i64) -> bool {
    expires_at == 0 || expires_at >= now
}

fn unordered_pair(a: u16, b: u16) -> (u16, u16) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn relay_covers(fx: &[FxEdge], poster: AccountNumber, from_asset: u16, to_asset: u16) -> bool {
    let pair = unordered_pair(from_asset, to_asset);
    fx.iter().any(|e| {
        matches!(e.pricing, FxPricing::Relay { .. })
            && e.poster == poster
            && unordered_pair(e.from_asset, e.to_asset) == pair
    })
}

/// A posted relay replaces a fixed quote for that poster and pair.
fn fx_visible(e: &FxEdge, fx: &[FxEdge], now: i64) -> bool {
    match e.pricing {
        FxPricing::Relay { .. } => true,
        FxPricing::Order {
            rate,
            remaining,
            expires_at,
            ..
        } => {
            rate > 0
                && remaining > 0
                && policy_live(expires_at, now)
                && !relay_covers(fx, e.poster, e.from_asset, e.to_asset)
        }
    }
}

/// Index once per quote: a hub may forward to many candidate pool owners.
struct LiveForwards<'a> {
    offers: HashMap<(AccountNumber, AccountNumber, u16), &'a RoutingEdge>,
}

impl<'a> LiveForwards<'a> {
    fn new(routing: &'a [RoutingEdge], now: i64) -> Self {
        let offers = routing
            .iter()
            .filter(|r| policy_live(r.expires_at, now))
            .map(|r| ((r.debtor, r.creditor, r.asset_id), r))
            .collect();
        Self { offers }
    }

    fn resolve(
        &self,
        creditor: AccountNumber,
        debtor: AccountNumber,
        asset: u16,
    ) -> Option<&'a RoutingEdge> {
        self.offers
            .get(&(debtor, creditor, asset))
            .or_else(|| self.offers.get(&(debtor, AccountNumber::new(0), asset)))
            .copied()
    }
}

#[derive(Clone, Debug)]
struct Label {
    account: AccountNumber,
    asset: u16,
    amount: u64,
    hops: Vec<(AccountNumber, u16)>,
    /// Creditors already drawn on, keyed by the asset of that draw.
    /// The same account may be a hub again in another asset.
    visited: HashSet<(AccountNumber, u16)>,
    /// Relay reserves after the swaps already taken on this path.
    pools: Pools,
}

fn note_payee(
    best: &mut Option<Label>,
    label: &Label,
    payee: AccountNumber,
    to_asset: Option<u16>,
    sender: AccountNumber,
    from_asset: u16,
    allow_same_asset_return: bool,
) {
    if label.account != payee || label.amount == 0 {
        return;
    }
    // A payment to yourself is only the last hop, normally in another asset;
    // routed token sells may return in the same asset through a middleman (>= 3 hops).
    if payee == sender {
        let ok = if label.asset == from_asset {
            allow_same_asset_return && label.hops.len() >= 3
        } else {
            label.hops.len() >= 2
        };
        if !ok {
            return;
        }
    }
    if let Some(want) = to_asset {
        if label.asset != want {
            return;
        }
    }
    if best.as_ref().map_or(true, |b| label.amount > b.amount) {
        *best = Some(label.clone());
    }
}

fn visited_subset(a: &HashSet<(AccountNumber, u16)>, b: &HashSet<(AccountNumber, u16)>) -> bool {
    a.iter().all(|x| b.contains(x))
}

/// Keep `new` unless a label already at this node forwards the same amount
/// and can take every next hop `new` can. A larger amount does not replace
/// a smaller one: the next line may fit only the smaller draw.
fn admit(labels: &mut Vec<Label>, new: Label) -> bool {
    let mut i = 0;
    while i < labels.len() {
        let old = &labels[i];
        if old.account != new.account
            || old.asset != new.asset
            || old.amount != new.amount
            || old.pools != new.pools
        {
            i += 1;
            continue;
        }
        if visited_subset(&old.visited, &new.visited) {
            return false;
        }
        if visited_subset(&new.visited, &old.visited) {
            labels.swap_remove(i);
            continue;
        }
        i += 1;
    }
    labels.push(new);
    true
}

/// Who each account consents to as a creditor. Matches
/// [`Connection::knows`](crate::tables::Connection::knows).
#[derive(Default)]
struct Known {
    /// `(who, them)`: `who` has lined `them` in some asset.
    lined: HashSet<(AccountNumber, AccountNumber)>,
}

impl Known {
    fn contains(&self, who: AccountNumber, them: AccountNumber, _asset_id: u16) -> bool {
        self.lined.contains(&(who, them))
    }
}

struct LineIndex<'a> {
    by_debtor: HashMap<AccountNumber, Vec<&'a LineEdge>>,
    known: Known,
}

/// Index lines by debtor for expansion. Known matches Connection::knows:
/// who lined them in any asset. A debt either way is not enough; a hop with
/// new_draw == 0 still proceeds.
fn index_lines(lines: &[LineEdge]) -> LineIndex<'_> {
    let mut by_debtor: HashMap<AccountNumber, Vec<&LineEdge>> = HashMap::new();
    let mut known = Known::default();
    for l in lines {
        if l.is_line {
            known.lined.insert((l.creditor, l.debtor));
        }
        if l.capacity > 0 {
            by_debtor.entry(l.debtor).or_default().push(l);
        }
    }
    LineIndex { by_debtor, known }
}

/// Find a multi-hop path from `sender` to `payee` maximizing amount_out.
///
/// `max_hops` is the maximum number of path_pay hops (1 = direct line only).
/// `now` is unix seconds for policy expiry (use 0 to ignore wall-clock).
///
/// Optional `to_asset`: require final hop in that asset.
#[allow(clippy::too_many_arguments)]
pub fn find_tally_path(
    lines: &[LineEdge],
    routing: &[RoutingEdge],
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    amount_in: u64,
    from_asset: u16,
    to_asset: Option<u16>,
    max_hops: u8,
    now: i64,
) -> Option<PathQuote> {
    find_tally_path_inner(
        &index_lines(lines),
        &LiveForwards::new(routing, now),
        fx,
        sender,
        payee,
        amount_in,
        from_asset,
        to_asset,
        max_hops,
        now,
        false,
    )
}

/// Like [`find_tally_path`], for routed token sells (`tok_sell_path`), where
/// hop 0 unwinds a freshly booked pool-sale claim and a `>= 3`-hop same-asset
/// return delivers the claim back to `sender` via a middleman.
#[allow(clippy::too_many_arguments)]
pub fn find_tally_path_sell(
    lines: &[LineEdge],
    routing: &[RoutingEdge],
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    amount_in: u64,
    from_asset: u16,
    to_asset: Option<u16>,
    max_hops: u8,
    now: i64,
) -> Option<PathQuote> {
    find_tally_path_inner(
        &index_lines(lines),
        &LiveForwards::new(routing, now),
        fx,
        sender,
        payee,
        amount_in,
        from_asset,
        to_asset,
        max_hops,
        now,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn find_tally_path_inner(
    lines: &LineIndex<'_>,
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    amount_in: u64,
    from_asset: u16,
    to_asset: Option<u16>,
    max_hops: u8,
    now: i64,
    allow_same_asset_return: bool,
) -> Option<PathQuote> {
    if amount_in == 0 || amount_in > i64::MAX as u64 || max_hops == 0 {
        return None;
    }
    // One hop cannot draw the sender. A same-asset return requires a middleman
    // (>= 3 hops) and is only valid for `tok_sell_path`.
    if sender == payee {
        if to_asset == Some(from_asset) {
            if !allow_same_asset_return || max_hops < 3 {
                return None;
            }
        } else if max_hops < 2 {
            return None;
        }
    }

    let LineIndex {
        by_debtor: lines_by_debtor,
        known,
    } = lines;

    let mut fx_by_poster_from: HashMap<(AccountNumber, u16), Vec<&FxEdge>> = HashMap::new();
    for e in fx {
        if fx_visible(e, fx, now) {
            fx_by_poster_from
                .entry((e.poster, e.from_asset))
                .or_default()
                .push(e);
        }
    }

    let mut admitted: Vec<Label> = Vec::new();
    let mut frontier: Vec<Label> = Vec::new();

    // Hop 0: no routing fee; line debtor = sender.
    let Some(first_lines) = lines_by_debtor.get(&sender) else {
        return None;
    };
    for line in first_lines {
        if line.asset_id != from_asset || line.creditor == sender || amount_in > line.total_limit()
        {
            continue;
        }
        let label = Label {
            account: line.creditor,
            asset: line.asset_id,
            amount: amount_in,
            hops: vec![(line.creditor, line.asset_id)],
            visited: HashSet::from([(line.creditor, line.asset_id)]),
            pools: Pools::default(),
        };
        if admit(&mut admitted, label.clone()) {
            frontier.push(label);
        }
    }

    let mut best_payee: Option<Label> = None;
    for label in &frontier {
        note_payee(
            &mut best_payee,
            label,
            payee,
            to_asset,
            sender,
            from_asset,
            allow_same_asset_return,
        );
    }

    // Later hops. Asset changes use the current debtor's FX quote.
    let max_extra = max_hops.saturating_sub(1);
    for _ in 0..max_extra {
        let mut next: Vec<Label> = Vec::new();
        for label in &frontier {
            expand_hops(
                label,
                label.asset,
                label.amount,
                &label.pools,
                lines_by_debtor,
                known,
                routing,
                sender,
                allow_same_asset_return,
                &mut admitted,
                &mut next,
            );
            if let Some(fx_list) = fx_by_poster_from.get(&(label.account, label.asset)) {
                for e in fx_list {
                    let mut pools = label.pools.clone();
                    let swap = e.swap(&mut pools);
                    let Ok(after_fx) = swap.convert(label.amount, &mut pools) else {
                        continue;
                    };
                    expand_hops(
                        label,
                        e.to_asset,
                        after_fx,
                        &pools,
                        lines_by_debtor,
                        known,
                        routing,
                        sender,
                        allow_same_asset_return,
                        &mut admitted,
                        &mut next,
                    );
                }
            }
        }
        if next.is_empty() {
            break;
        }
        for label in &next {
            note_payee(
                &mut best_payee,
                label,
                payee,
                to_asset,
                sender,
                from_asset,
                allow_same_asset_return,
            );
        }
        // Do not draw onward from the sender. The return is only a final hop.
        frontier = next
            .into_iter()
            .filter(|label| label.account != sender)
            .collect();
    }

    let best_payee = best_payee?;
    if best_payee.hops.is_empty() || best_payee.hops.len() > max_hops as usize {
        return None;
    }
    if best_payee.hops.last().map(|h| h.0) != Some(payee) {
        return None;
    }

    let hops = simulate_path_fees(&best_payee.hops, amount_in, routing, fx, now)?;
    let amount_out = hops.last()?.amount;
    Some(PathQuote {
        hops,
        amount_in,
        amount_out,
    })
}

/// What each hop of `hop_keys` charges on the graph, at `now`. `None` when a
/// hop has no live routing policy, or changes currency with no visible edge.
fn path_terms(
    hop_keys: &[(AccountNumber, u16)],
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    now: i64,
) -> Option<Terms> {
    let mut terms = Terms::default();
    for pair in hop_keys.windows(2) {
        let ((debtor, from_asset), (creditor, to_asset)) = (pair[0], pair[1]);
        let swap = if to_asset == from_asset {
            None
        } else {
            let edge = fx.iter().find(|e| {
                e.poster == debtor
                    && e.from_asset == from_asset
                    && e.to_asset == to_asset
                    && fx_visible(e, fx, now)
            })?;
            Some(edge.swap(&mut terms.pools))
        };
        let policy = routing.resolve(creditor, debtor, to_asset)?;
        terms.hops.push(Hop {
            swap,
            fee_fixed: policy.hop_fee_fixed,
            fee_ppm: policy.hop_fee_ppm,
        });
    }
    Some(terms)
}

/// What each hop draws for a send of `amount_in`, priced the way `path_pay`
/// prices it on chain.
fn simulate_path_fees(
    hop_keys: &[(AccountNumber, u16)],
    amount_in: u64,
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    now: i64,
) -> Option<Vec<QuotedHop>> {
    if hop_keys.is_empty() || amount_in == 0 {
        return None;
    }
    let priced = path_terms(hop_keys, routing, fx, now)?
        .forward(amount_in)
        .ok()?;
    Some(
        hop_keys
            .iter()
            .zip(priced.draws)
            .map(|(&(account, asset_id), amount)| QuotedHop {
                account,
                asset_id,
                amount,
            })
            .collect(),
    )
}

#[derive(Debug, PartialEq, Eq)]
pub struct SwapPlan {
    pub legs: Vec<PathQuote>,
    pub amount_out: u64,
}

/// Compare an ordinary exact-in self payment (including FX and longer paths)
/// with groups of pools reached through a single neighbour. Within a group
/// only the first and last draws are shared. Every other line and every
/// curve belongs to exactly one branch, so the legs can run in any order.
#[allow(clippy::too_many_arguments)]
pub fn find_tally_swap(
    lines: &[LineEdge],
    routing: &[RoutingEdge],
    fx: &[FxEdge],
    sender: AccountNumber,
    amount_in: u64,
    from_asset: u16,
    to_asset: u16,
    max_hops: u8,
    now: i64,
) -> Option<SwapPlan> {
    if from_asset == to_asset || amount_in == 0 {
        return None;
    }
    let index = index_lines(lines);
    let routing = &LiveForwards::new(routing, now);
    let mut best = find_tally_path_inner(
        &index,
        routing,
        fx,
        sender,
        sender,
        amount_in,
        from_asset,
        Some(to_asset),
        max_hops,
        now,
        false,
    )
    .map(|single| SwapPlan {
        amount_out: single.amount_out,
        legs: vec![single],
    });
    // A split always needs at least one remote pool: user -> hub -> owner
    // in the input asset, then owner -> hub -> user in the output asset.
    if max_hops < 4 {
        return best;
    }
    let relays: HashMap<_, _> = fx
        .iter()
        .filter(|e| e.poster != sender && e.from_asset == from_asset && e.to_asset == to_asset)
        .filter_map(|e| {
            let FxPricing::Relay {
                reserve_in,
                reserve_out,
                fee_ppm,
            } = e.pricing
            else {
                return None;
            };
            let owner = e.poster;
            Some((owner, move |fee| split::Pool {
                owner,
                reserve_in,
                reserve_out,
                swap_fee_ppm: fee_ppm,
                fee,
            }))
        })
        .collect();
    if relays.len() < 2 {
        return best;
    }
    let forward = |line: &LineEdge| {
        let offer = routing.resolve(line.creditor, line.debtor, line.asset_id)?;
        let fee = split::Fee {
            fixed: offer.hop_fee_fixed,
            ppm: offer.hop_fee_ppm,
        };
        Some((fee, line.forward_limit(offer, &index.known)))
    };
    let return_to = |debtor, creditor| {
        let line = index
            .by_debtor
            .get(&debtor)?
            .iter()
            .find(|l| l.creditor == creditor && l.asset_id == to_asset)?;
        forward(line)
    };
    for first in index.by_debtor.get(&sender)? {
        let hub = first.creditor;
        if hub == sender || first.asset_id != from_asset || first.total_limit() < amount_in {
            continue;
        }
        let Some((exit_fee, exit_capacity)) = return_to(hub, sender) else {
            continue;
        };
        let best_out = best.as_ref().map_or(0, |p| p.amount_out);
        if exit_capacity <= best_out {
            continue;
        }
        // The hub's own curve converts before its one output fee. Remote
        // branches also pay the hub on the way in and the owner on the way out.
        let local = relays
            .get(&hub)
            .and_then(|pool| pool(exit_fee).candidate(exit_capacity.min(i64::MAX as u64), 0));
        let remote = index.by_debtor[&hub].iter().filter_map(|line| {
            let owner = line.creditor;
            if line.asset_id != from_asset || owner == hub {
                return None;
            }
            let pool = relays.get(&owner)?;
            let (entry_fee, entry_capacity) = forward(line)?;
            let (owner_forward, pool_capacity) = return_to(owner, hub)?;
            pool(owner_forward)
                .candidate(pool_capacity.min(i64::MAX as u64), 0)?
                .via(entry_fee, entry_capacity, exit_fee)
        });
        let candidates = local.into_iter().chain(remote).collect();
        let Some(plan) = split::best_swap(candidates, amount_in, exit_capacity) else {
            continue;
        };
        if plan.owed <= best_out {
            continue;
        }
        let mut legs = Vec::with_capacity(plan.legs.len());
        for leg in plan.legs {
            let mut keys = vec![(hub, from_asset)];
            if leg.owner != hub {
                keys.extend([(leg.owner, from_asset), (hub, to_asset)]);
            }
            keys.push((sender, to_asset));
            let hops = simulate_path_fees(&keys, leg.amount_in, routing, fx, now)?;
            if hops.last()?.amount != leg.owed {
                return None;
            }
            legs.push(PathQuote {
                hops,
                amount_in: leg.amount_in,
                amount_out: leg.owed,
            });
        }
        best = Some(SwapPlan {
            legs,
            amount_out: plan.owed,
        });
    }
    best
}

/// A payment must deliver the exact amount. A token buy only needs enough
/// Tally to fund the last swap, so rounding up there is allowed.
#[derive(Clone, Copy)]
pub enum OutputTarget {
    Exact(u64),
    AtLeast(u64),
}

impl OutputTarget {
    pub fn minimum(self) -> u64 {
        match self {
            Self::Exact(amount) | Self::AtLeast(amount) => amount,
        }
    }
}

impl From<u64> for OutputTarget {
    fn from(amount: u64) -> Self {
        Self::Exact(amount)
    }
}

/// Smallest send that meets the requested output.
///
/// Each hop sequence is monotone, so its fees are inverted on their own.
/// Output across sequences is not: a larger send can miss a tight cheap hop
/// and fall through to a worse route, or to no route.
pub fn find_tally_path_exact_out(
    lines: &[LineEdge],
    routing: &[RoutingEdge],
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    target: impl Into<OutputTarget>,
    from_asset: u16,
    to_asset: Option<u16>,
    max_hops: u8,
    now: i64,
) -> Option<PathQuote> {
    let target = target.into();
    if target.minimum() == 0 || max_hops == 0 {
        return None;
    }
    if sender == payee && (max_hops < 2 || to_asset == Some(from_asset)) {
        return None;
    }

    let LineIndex {
        by_debtor: lines_by_debtor,
        known,
    } = index_lines(lines);
    let Some(first_lines) = lines_by_debtor.get(&sender) else {
        return None;
    };
    let first: Vec<(AccountNumber, u16)> = first_lines
        .iter()
        .filter(|l| l.asset_id == from_asset && l.creditor != sender)
        .map(|l| (l.creditor, l.asset_id))
        .collect();

    let routing = &LiveForwards::new(routing, now);
    let mut best: Option<PathQuote> = None;
    for (creditor, asset) in first {
        let mut path = vec![(creditor, asset)];
        let mut visited = HashSet::from([(creditor, asset)]);
        walk_exact_out(
            &mut path,
            &mut visited,
            creditor,
            asset,
            max_hops - 1,
            &lines_by_debtor,
            &known,
            lines,
            routing,
            fx,
            sender,
            payee,
            target,
            to_asset,
            now,
            &mut best,
        );
    }
    best
}

fn walk_exact_out(
    path: &mut Vec<(AccountNumber, u16)>,
    visited: &mut HashSet<(AccountNumber, u16)>,
    account: AccountNumber,
    asset: u16,
    hops_left: u8,
    lines_by_debtor: &HashMap<AccountNumber, Vec<&LineEdge>>,
    known: &Known,
    lines: &[LineEdge],
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    sender: AccountNumber,
    payee: AccountNumber,
    target: OutputTarget,
    to_asset: Option<u16>,
    now: i64,
    best: &mut Option<PathQuote>,
) {
    if account == payee
        && to_asset.map(|want| want == asset).unwrap_or(true)
        && !(payee == sender && (path.len() < 2 || asset == path[0].1))
    {
        note_exact_sequence(path, target, sender, lines, routing, fx, known, now, best);
    }
    // The sender is only a final hop. Do not draw them and then continue.
    if hops_left == 0 || account == sender {
        return;
    }

    let first_asset = path[0].1;
    let mut nexts: Vec<(AccountNumber, u16)> = Vec::new();
    if let Some(out_lines) = lines_by_debtor.get(&account) {
        for line in out_lines {
            if line.asset_id == asset {
                push_exact_hop(
                    &mut nexts,
                    visited,
                    routing,
                    sender,
                    account,
                    line.creditor,
                    asset,
                    first_asset,
                );
            }
        }
    }
    for edge in fx {
        if edge.poster != account || edge.from_asset != asset || !fx_visible(edge, fx, now) {
            continue;
        }
        let Some(out_lines) = lines_by_debtor.get(&account) else {
            continue;
        };
        for line in out_lines {
            if line.asset_id != edge.to_asset {
                continue;
            }
            push_exact_hop(
                &mut nexts,
                visited,
                routing,
                sender,
                account,
                line.creditor,
                edge.to_asset,
                first_asset,
            );
        }
    }

    for (creditor, hop_asset) in nexts {
        if !visited.insert((creditor, hop_asset)) {
            continue;
        }
        path.push((creditor, hop_asset));
        walk_exact_out(
            path,
            visited,
            creditor,
            hop_asset,
            hops_left - 1,
            lines_by_debtor,
            known,
            lines,
            routing,
            fx,
            sender,
            payee,
            target,
            to_asset,
            now,
            best,
        );
        path.pop();
        visited.remove(&(creditor, hop_asset));
    }
}

fn push_exact_hop(
    nexts: &mut Vec<(AccountNumber, u16)>,
    visited: &HashSet<(AccountNumber, u16)>,
    routing: &LiveForwards<'_>,
    sender: AccountNumber,
    debtor: AccountNumber,
    creditor: AccountNumber,
    asset: u16,
    first_asset: u16,
) {
    if creditor == debtor || visited.contains(&(creditor, asset)) {
        return;
    }
    // Same-asset return to the sender nets the draw away.
    if creditor == sender && asset == first_asset {
        return;
    }
    if routing.resolve(creditor, debtor, asset).is_none() {
        return;
    }
    nexts.push((creditor, asset));
}

/// Smallest send on this sequence that delivers at least `need`.
fn required_in(
    hop_keys: &[(AccountNumber, u16)],
    need: u64,
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    now: i64,
) -> Option<u64> {
    if hop_keys.is_empty() || need == 0 {
        return None;
    }
    path_terms(hop_keys, routing, fx, now)?
        .required_send(need)
        .ok()
}

fn note_exact_sequence(
    hop_keys: &[(AccountNumber, u16)],
    target: OutputTarget,
    sender: AccountNumber,
    lines: &[LineEdge],
    routing: &LiveForwards<'_>,
    fx: &[FxEdge],
    known: &Known,
    now: i64,
    best: &mut Option<PathQuote>,
) {
    let Some(amount_in) = required_in(hop_keys, target.minimum(), routing, fx, now) else {
        return;
    };
    let Some(hops) = simulate_path_fees(hop_keys, amount_in, routing, fx, now) else {
        return;
    };
    let out = hops.last().map(|hop| hop.amount).unwrap_or(0);
    // An integer FX rate or curve can skip the target. Check each candidate
    // before comparing costs so a cheaper overshoot cannot hide an exact path.
    let meets_target = match target {
        OutputTarget::Exact(amount) => out == amount,
        OutputTarget::AtLeast(amount) => out >= amount,
    };
    if !meets_target || !sequence_fits(&hops, sender, lines, routing, known) {
        return;
    }
    let replace = match best {
        None => true,
        Some(quote) => {
            amount_in < quote.amount_in || (amount_in == quote.amount_in && out > quote.amount_out)
        }
    };
    if replace {
        *best = Some(PathQuote {
            hops,
            amount_in,
            amount_out: out,
        });
    }
}

/// Post-fee draw on every hop fits some line, including APR and knows checks
/// once the draw is new capacity rather than an unwind.
fn sequence_fits(
    hops: &[QuotedHop],
    sender: AccountNumber,
    lines: &[LineEdge],
    routing: &LiveForwards<'_>,
    known: &Known,
) -> bool {
    let mut debtor = sender;
    for (i, hop) in hops.iter().enumerate() {
        let draw = hop.amount;
        if draw == 0 || draw > i64::MAX as u64 {
            return false;
        }
        let ok = lines.iter().any(|line| {
            if line.creditor != hop.account
                || line.debtor != debtor
                || line.asset_id != hop.asset_id
            {
                return false;
            }
            if i == 0 {
                return draw <= line.total_limit();
            }
            let Some(policy) = routing.resolve(hop.account, debtor, hop.asset_id) else {
                return false;
            };
            draw <= line.forward_limit(policy, known)
        });
        if !ok {
            return false;
        }
        debtor = hop.account;
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn expand_hops(
    parent: &Label,
    hop_asset: u16,
    amount_in: u64,
    pools: &Pools,
    lines_by_debtor: &HashMap<AccountNumber, Vec<&LineEdge>>,
    known: &Known,
    routing: &LiveForwards<'_>,
    sender: AccountNumber,
    allow_same_asset_return: bool,
    admitted: &mut Vec<Label>,
    out: &mut Vec<Label>,
) {
    let debtor = parent.account;
    let Some(out_lines) = lines_by_debtor.get(&debtor) else {
        return;
    };
    for line in out_lines {
        if line.asset_id != hop_asset {
            continue;
        }
        if line.creditor == debtor {
            continue;
        }
        // The sender may receive the last hop in another asset, or in the same
        // asset once at least one middleman sits between hop 0 and the return.
        // The caller drops that label from the frontier so the path does not continue.
        if line.creditor == sender
            && hop_asset == parent.hops[0].1
            && (!allow_same_asset_return || parent.hops.len() < 2)
        {
            continue;
        }
        if parent.visited.contains(&(line.creditor, hop_asset)) {
            continue;
        }
        let Some(rpol) = routing.resolve(line.creditor, debtor, hop_asset) else {
            continue;
        };
        let Ok(draw) = forward_fee(amount_in, rpol.hop_fee_fixed, rpol.hop_fee_ppm) else {
            continue;
        };
        if draw > i64::MAX as u64 || draw > line.forward_limit(rpol, known) {
            continue;
        }

        let mut visited = parent.visited.clone();
        visited.insert((line.creditor, hop_asset));
        let mut hops = parent.hops.clone();
        hops.push((line.creditor, hop_asset));
        let label = Label {
            account: line.creditor,
            asset: hop_asset,
            amount: draw,
            hops,
            visited,
            pools: pools.clone(),
        };
        if admit(admitted, label.clone()) {
            out.push(label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::AccountNumber;

    fn acct(s: &str) -> AccountNumber {
        s.parse().unwrap_or_else(|_| panic!("{s}"))
    }

    fn find(
        lines: &[LineEdge],
        routing: &[RoutingEdge],
        fx: &[FxEdge],
        sender: &str,
        payee: &str,
        amount_in: u64,
        from_asset: u16,
        to_asset: Option<u16>,
        max_hops: u8,
        now: i64,
    ) -> Option<PathQuote> {
        find_tally_path(
            lines,
            routing,
            fx,
            acct(sender),
            acct(payee),
            amount_in,
            from_asset,
            to_asset,
            max_hops,
            now,
        )
    }

    fn find_out(
        lines: &[LineEdge],
        routing: &[RoutingEdge],
        fx: &[FxEdge],
        sender: &str,
        payee: &str,
        amount_out: u64,
        from_asset: u16,
        to_asset: Option<u16>,
        max_hops: u8,
        now: i64,
    ) -> Option<PathQuote> {
        find_tally_path_exact_out(
            lines,
            routing,
            fx,
            acct(sender),
            acct(payee),
            amount_out,
            from_asset,
            to_asset,
            max_hops,
            now,
        )
    }

    fn line(c: &str, d: &str, asset: u16, capacity: u64) -> LineEdge {
        LineEdge {
            creditor: acct(c),
            debtor: acct(d),
            asset_id: asset,
            capacity,
            reverse_claim: 0,
            exposure: 0,
            is_line: true,
        }
    }

    fn line_with_reverse(c: &str, d: &str, asset: u16, headroom: u64, reverse: u64) -> LineEdge {
        LineEdge {
            creditor: acct(c),
            debtor: acct(d),
            asset_id: asset,
            capacity: headroom + reverse,
            reverse_claim: reverse,
            exposure: 0,
            is_line: true,
        }
    }

    fn reverse_only(c: &str, d: &str, asset: u16, reverse: u64) -> LineEdge {
        LineEdge {
            creditor: acct(c),
            debtor: acct(d),
            asset_id: asset,
            capacity: reverse,
            reverse_claim: reverse,
            exposure: 0,
            is_line: false,
        }
    }

    fn global_rte(debtor: &str, asset: u16, fee_ppm: u32) -> RoutingEdge {
        RoutingEdge {
            creditor: AccountNumber::new(0),
            debtor: acct(debtor),
            asset_id: asset,
            hop_fee_fixed: 0,
            hop_fee_ppm: fee_ppm,
            expires_at: 0,
            allow_unknown: true,
        }
    }

    #[test]
    fn direct_line() {
        let lines = vec![line("bob", "alice", 1, 1_000_000)];
        let q = find(&lines, &[], &[], "alice", "bob", 100, 1, Some(1), 4, 0).expect("path");
        assert_eq!(q.hops.len(), 1);
        assert_eq!(q.hops[0].account, acct("bob"));
        assert_eq!(q.amount_in, 100);
        assert_eq!(q.amount_out, 100);
    }

    fn payment(
        lines: &[LineEdge],
        routing: &[RoutingEdge],
        fx: &[FxEdge],
        amount: u64,
        asset: u16,
        exact_out: bool,
    ) -> Option<Vec<PathQuote>> {
        find_payment_split(
            lines,
            routing,
            fx,
            acct("alice"),
            acct("steve"),
            amount,
            1,
            asset,
            4,
            0,
            exact_out,
        )
    }

    #[test]
    fn payment_split_uneven_in_both_directions() {
        let mut lines = vec![];
        let mut routing = vec![];
        for (via, cap) in [("bob", 40), ("gary", 35), ("tom", 25)] {
            lines.push(line(via, "alice", 1, 100));
            lines.push(line("steve", via, 1, cap));
            routing.push(global_rte(via, 1, 0));
        }
        for exact_out in [false, true] {
            let legs = payment(&lines, &routing, &[], 100, 1, exact_out).unwrap();
            assert_eq!(legs.len(), 3);
            for (leg, amount) in legs.iter().zip([40, 35, 25]) {
                assert_eq!((leg.amount_in, leg.amount_out), (amount, amount));
            }
            assert!(payment(&lines, &routing, &[], 101, 1, exact_out).is_none());
            assert!(payment(&lines, &routing, &[], 40, 1, exact_out).is_none());
        }
    }

    #[test]
    fn payment_split_reserves_fixed_fee_and_prices_percent_per_leg() {
        let lines = [
            line("bob", "alice", 1, 90),
            line("steve", "bob", 1, 90),
            line("gary", "alice", 1, 60),
            line("steve", "gary", 1, 60),
        ];
        let mut fixed = global_rte("gary", 1, 0);
        fixed.hop_fee_fixed = 15;
        let routing = [global_rte("bob", 1, 100_000), fixed];
        let legs = payment(&lines, &routing, &[], 100, 1, false).unwrap();
        assert_eq!(legs.iter().map(|q| q.amount_in).sum::<u64>(), 100);
        for q in legs {
            assert_eq!(
                q.amount_out,
                if q.hops[0].account == acct("bob") {
                    q.amount_in * 9 / 10
                } else {
                    q.amount_in - 15
                }
            );
            assert!(q.amount_out > 0);
        }
        let legs = payment(&lines, &routing, &[], 126, 1, true).unwrap();
        assert_eq!(legs.iter().map(|q| q.amount_in).sum::<u64>(), 150);
        assert_eq!(legs.iter().map(|q| q.amount_out).sum::<u64>(), 126);
    }

    #[test]
    fn payment_split_rounding_can_require_two_non_maximal_legs() {
        let lines = [
            line("bob", "alice", 1, 60),
            line("hub", "bob", 1, 60),
            line("gary", "alice", 1, 60),
            line("hub", "gary", 1, 60),
            line("steve", "hub", 1, 89),
        ];
        let routing = [
            global_rte("bob", 1, 100_000),
            global_rte("gary", 1, 100_000),
            global_rte("hub", 1, 0),
        ];
        // 60/40 draws 90 on the exit, but 59/41 draws 53 + 36.
        let legs = payment(&lines, &routing, &[], 100, 1, false).unwrap();
        assert_eq!(legs.iter().map(|q| q.amount_out).sum::<u64>(), 89);

        let lines = [
            line("bob", "alice", 1, 10),
            line("steve", "bob", 2, 20),
            line("gary", "alice", 1, 10),
            line("steve", "gary", 2, 30),
        ];
        let routing = [global_rte("bob", 2, 0), global_rte("gary", 2, 0)];
        let fx = [
            order_fx("bob", 1, 2, 2 * RATE_SCALE, 10),
            order_fx("gary", 1, 2, 3 * RATE_SCALE, 10),
        ];
        // Neither 20 + 25 nor 30 + 15 is attainable; 18 + 27 is.
        let legs = payment(&lines, &routing, &fx, 45, 2, true).unwrap();
        assert_eq!(legs.iter().map(|q| q.amount_out).sum::<u64>(), 45);
    }

    #[test]
    fn payment_split_shared_closed_exit_only_unwinds_once() {
        let lines = [
            line("bob", "alice", 1, 60),
            line("hub", "bob", 1, 60),
            line("gary", "alice", 1, 60),
            line("hub", "gary", 1, 60),
            line_with_reverse("steve", "hub", 1, 100, 75),
        ];
        let mut exit = global_rte("hub", 1, 0);
        exit.allow_unknown = false;
        exit.hop_fee_fixed = 5;
        let routing = [global_rte("bob", 1, 0), global_rte("gary", 1, 0), exit];
        for (amount, exact_out) in [(85, false), (75, true)] {
            let legs = payment(&lines, &routing, &[], amount, 1, exact_out).unwrap();
            assert_eq!(legs.iter().map(|q| q.amount_out).sum::<u64>(), 75);
            assert!(payment(&lines, &routing, &[], amount + 1, 1, exact_out).is_none());
        }
    }

    #[test]
    fn payment_split_shared_order_uses_gross_input_and_relay_is_exclusive() {
        let lines = [
            line("hub", "alice", 1, 100),
            line("bob", "hub", 2, 60),
            line("steve", "bob", 2, 60),
            line("gary", "hub", 2, 60),
            line("steve", "gary", 2, 60),
        ];
        let routing = [
            global_rte("hub", 2, 0),
            global_rte("bob", 2, 0),
            global_rte("gary", 2, 0),
        ];
        let fx = [order_fx("hub", 1, 2, RATE_SCALE * 2, 50)];
        let legs = payment(&lines, &routing, &fx, 100, 2, true).unwrap();
        assert_eq!(legs.iter().map(|q| q.amount_in).sum::<u64>(), 50);
        assert!(payment(&lines, &routing, &fx, 51, 2, false).is_none());
        assert!(payment(&lines, &routing, &fx, 99, 2, true).is_none());
        let relay = [relay_fx("hub", 1, 2, 1000, 1000)];
        assert!(payment(&lines, &routing, &relay, 90, 2, false).is_none());
    }

    #[test]
    fn payment_split_limits_and_shared_first_draw() {
        let mut lines = vec![reverse_only("hub", "alice", 1, 49)];
        let mut routing = vec![global_rte("hub", 1, 0)];
        for via in ["bob", "gary", "tom", "dan", "eve"] {
            lines.push(line(via, "hub", 1, 10));
            lines.push(line("steve", via, 1, 10));
            routing.push(global_rte(via, 1, 0));
        }
        assert_eq!(
            payment(&lines, &routing, &[], 40, 1, true).unwrap().len(),
            4
        );
        assert!(payment(&lines, &routing, &[], 41, 1, true).is_none());
        lines[0] = reverse_only("hub", "alice", 1, 34);
        assert!(payment(&lines, &routing, &[], 35, 1, false).is_none());
        for (payee, hops) in [("steve", 2), ("alice", 4)] {
            assert!(find_payment_split(
                &lines,
                &routing,
                &[],
                acct("alice"),
                acct(payee),
                20,
                1,
                1,
                hops,
                0,
                false,
            )
            .is_none());
        }
    }

    #[test]
    fn multi_hop_same_asset_with_fee() {
        // alice → gary → steve, 5% fee on second hop
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 1_000_000),
        ];
        let routing = vec![global_rte("gary", 1, PPM_SCALE * 5 / 100)];
        let q = find(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            10_000,
            1,
            None,
            4,
            0,
        )
        .expect("path");
        assert_eq!(q.hops.len(), 2);
        assert_eq!(q.hops[0].account, acct("gary"));
        assert_eq!(q.hops[1].account, acct("steve"));
        assert_eq!(q.amount_in, 10_000);
        // second hop: 10000 * 0.95 = 9500
        assert_eq!(q.amount_out, 9_500);
        assert_eq!(q.hops[0].amount, 10_000);
        assert_eq!(q.hops[1].amount, 9_500);
    }

    #[test]
    fn exact_in_still_works_with_tight_mid_capacity() {
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 20_000),
        ];
        let routing = vec![global_rte("gary", 1, PPM_SCALE * 5 / 100)];
        let q = find(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            10_000,
            1,
            Some(1),
            4,
            0,
        )
        .expect("exact-in path");
        assert_eq!(q.amount_in, 10_000);
        assert_eq!(q.amount_out, 9_500);
    }

    /// 0% route puts 100 on mid; 50% route puts 50. Steve's line is 50, so
    /// only the smaller arrival fits. Search must still return that route.
    #[test]
    fn exact_in_keeps_lower_output_route_that_fits() {
        let lines = vec![
            line("gary", "alice", 1, 1_000),
            line("bob", "alice", 1, 1_000),
            line("mid", "gary", 1, 1_000),
            line("mid", "bob", 1, 1_000),
            line("steve", "mid", 1, 50),
        ];
        let routing = vec![
            global_rte("gary", 1, 0),
            global_rte("bob", 1, PPM_SCALE / 2),
            global_rte("mid", 1, 0),
        ];
        let q = find(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("50% route still fits");
        assert_eq!(
            q.hops.iter().map(|h| h.account).collect::<Vec<_>>(),
            vec![acct("bob"), acct("mid"), acct("steve")]
        );
        assert_eq!(q.amount_in, 100);
        assert_eq!(q.amount_out, 50);

        let lines = vec![
            line("gary", "alice", 1, 1_000),
            line("bob", "alice", 1, 1_000),
            line("mid", "gary", 1, 1_000),
            line("mid", "bob", 1, 1_000),
            line("steve", "mid", 1, 1_000),
        ];
        let q = find(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("both routes fit");
        assert_eq!(q.hops[0].account, acct("gary"));
        assert_eq!(q.amount_out, 100);
    }

    #[test]
    fn exact_out_absorbs_hop_fee() {
        // alice → gary → steve, 5% fee: to deliver 9500, need send 10000
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 1_000_000),
        ];
        let routing = vec![global_rte("gary", 1, PPM_SCALE * 5 / 100)];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            9_500,
            1,
            Some(1),
            4,
            0,
        )
        .expect("path");
        assert_eq!(q.hops.len(), 2);
        assert_eq!(q.amount_in, 10_000);
        assert!(q.amount_out >= 9_500);
    }

    #[test]
    fn exact_out_when_first_hop_capacity_far_exceeds_mid_path() {
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 20_000),
        ];
        let routing = vec![global_rte("gary", 1, PPM_SCALE * 5 / 100)];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            9_500,
            1,
            Some(1),
            4,
            0,
        )
        .expect("path");
        assert_eq!(q.amount_in, 10_000);
        assert!(q.amount_out >= 9_500);
    }

    #[test]
    fn exact_out_doubling_gap_near_capacity_cap() {
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 20_000),
        ];
        let routing = vec![global_rte("gary", 1, PPM_SCALE * 5 / 100)];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            19_000,
            1,
            Some(1),
            4,
            0,
        )
        .expect("path");
        assert!(q.amount_out >= 19_000);
        // 19000 / 0.95 = 20000 exactly
        assert_eq!(q.amount_in, 20_000);
    }

    #[test]
    fn exact_out_direct_line_no_fee() {
        let lines = vec![line("bob", "alice", 1, 1_000_000)];
        let q = find_out(&lines, &[], &[], "alice", "bob", 100, 1, Some(1), 4, 0).expect("path");
        assert_eq!(q.amount_in, 100);
        assert_eq!(q.amount_out, 100);
    }

    #[test]
    fn exact_out_fixed_fee_needs_larger_notional() {
        // 10 fixed on second hop: tiny sends fail; desired 100 needs send 110.
        let lines = vec![
            line("gary", "alice", 1, 1_000_000),
            line("steve", "gary", 1, 1_000_000),
        ];
        let routing = vec![RoutingEdge {
            creditor: AccountNumber::new(0),
            debtor: acct("gary"),
            asset_id: 1,
            hop_fee_fixed: 10,
            hop_fee_ppm: 0,
            expires_at: 0,
            allow_unknown: true,
        }];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("grows past fixed fee floor");
        assert_eq!(q.amount_in, 110);
        assert_eq!(q.amount_out, 100);
    }

    /// Cheap capacity 50 cannot carry 80. The other route charges a fixed fee
    /// of 100, so the send is 180. Search must not stop when the cheap route
    /// runs out of capacity.
    #[test]
    fn exact_out_uses_larger_send_when_cheap_route_is_short() {
        let lines = vec![
            line("gary", "alice", 1, 1_000),
            line("steve", "gary", 1, 50),
            line("bob", "alice", 1, 1_000),
            line("steve", "bob", 1, 1_000),
        ];
        let routing = vec![
            global_rte("gary", 1, 0),
            RoutingEdge {
                creditor: AccountNumber::new(0),
                debtor: acct("bob"),
                asset_id: 1,
                hop_fee_fixed: 100,
                hop_fee_ppm: 0,
                expires_at: 0,
                allow_unknown: true,
            },
        ];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            80,
            1,
            Some(1),
            4,
            0,
        )
        .expect("fee route delivers 80");
        assert_eq!(q.hops[0].account, acct("bob"));
        assert_eq!(q.amount_in, 180);
        assert!(q.amount_out >= 80);
    }

    /// Send 100 on the 0% route delivers 100. A 50% route needs about 200.
    /// The search must keep the smaller send.
    #[test]
    fn exact_out_keeps_smaller_send_on_cheap_route() {
        let lines = vec![
            line("gary", "alice", 1, 1_000),
            line("steve", "gary", 1, 100),
            line("bob", "alice", 1, 1_000),
            line("steve", "bob", 1, 1_000),
        ];
        let routing = vec![
            global_rte("gary", 1, 0),
            global_rte("bob", 1, PPM_SCALE / 2),
        ];
        let q = find_out(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("cheap route");
        assert_eq!(q.hops[0].account, acct("gary"));
        assert_eq!(q.amount_in, 100);
        assert_eq!(q.amount_out, 100);
    }

    /// 1000 AUD at 0.70 delivers 700 USD, so delivering 700 inverts to send 1000.
    #[test]
    fn exact_out_inverts_fx() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line("gary", "alice", aud, 10_000),
            line("steve", "gary", usd, 10_000),
        ];
        let routing = vec![global_rte("gary", usd, 0)];
        let fx = vec![order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, u64::MAX)];
        let q = find_out(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            700,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("fx invert");
        assert_eq!(q.amount_in, 1_000);
        assert_eq!(q.amount_out, 700);
    }

    #[test]
    fn exact_out_skips_a_cheaper_route_that_rounds_past_the_target() {
        let lines = [
            line("gary", "alice", 1, 200),
            line("steve", "gary", 2, 200),
            line("hans", "alice", 1, 200),
            line("steve", "hans", 2, 200),
        ];
        let routing = [global_rte("gary", 2, 0), global_rte("hans", 2, 0)];
        let order = |poster, rate| order_fx(poster, 1, 2, rate, 200);
        let fx = [order("gary", RATE_SCALE * 2), order("hans", RATE_SCALE)];
        let quote = |fx: &[FxEdge]| {
            find_out(
                &lines,
                &routing,
                fx,
                "alice",
                "steve",
                101,
                1,
                Some(2),
                2,
                0,
            )
        };
        assert!(quote(&fx[..1]).is_none());
        let q = quote(&fx).expect("Hans can deliver exactly 101");
        assert_eq!(q.hops[0].account, acct("hans"));
        assert_eq!((q.amount_in, q.amount_out), (101, 101));

        let minimum = find_tally_path_exact_out(
            &lines,
            &routing,
            &fx,
            acct("alice"),
            acct("steve"),
            OutputTarget::AtLeast(101),
            1,
            Some(2),
            2,
            0,
        )
        .expect("a pool buy accepts the cheaper route");
        assert_eq!((minimum.amount_in, minimum.amount_out), (51, 102));
    }

    /// 700 USD needs 1000 AUD. A quote with 999 left cannot deliver it.
    #[test]
    fn fx_remaining_blocks_exact_out() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line("gary", "alice", aud, 10_000),
            line("steve", "gary", usd, 10_000),
        ];
        let routing = vec![global_rte("gary", usd, 0)];
        let fx = vec![order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, 999)];
        assert!(find_out(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            700,
            aud,
            Some(usd),
            4,
            0,
        )
        .is_none());
        assert!(find(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .is_none());
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            999,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("999 fits");
        assert_eq!(q.amount_out, 699);
    }

    #[test]
    fn mid_path_fx() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line("mitchell", "zac", aud, 1_000_000),
            line("john", "mitchell", aud, 1_000_000),
            line("mike", "john", usd, 1_000_000),
            line("brandon", "mike", usd, 1_000_000),
        ];
        let routing = vec![
            global_rte("mitchell", aud, PPM_SCALE * 5 / 100),
            global_rte("john", usd, 0),
            global_rte("mike", usd, PPM_SCALE * 1 / 100),
        ];
        let fx = vec![order_fx("john", aud, usd, RATE_SCALE * 65 / 100, u64::MAX)];

        let q = find(
            &lines,
            &routing,
            &fx,
            "zac",
            "brandon",
            10_000,
            aud,
            Some(usd),
            6,
            0,
        )
        .expect("path");
        assert_eq!(
            q.hops
                .iter()
                .map(|h| h.account.to_string())
                .collect::<Vec<_>>(),
            vec!["mitchell", "john", "mike", "brandon"]
        );
        // 10000 → mitchell
        // mitchell→john 5%: 9500 AUD
        // FX mitchell 0.65: 9500 * 0.65 = 6175 USD
        // john→mike 0%: 6175
        // mike→brandon 1%: 6113 (floor)
        assert_eq!(q.amount_out, 6_113);
    }

    #[test]
    fn no_path_without_capacity() {
        let lines = vec![line("bob", "alice", 1, 50)];
        assert!(find(&lines, &[], &[], "alice", "bob", 100, 1, None, 2, 0).is_none());
    }

    #[test]
    fn reverse_claim_edges_unwind_path() {
        // After A→B→C, reverse claims let C→B→A unwind without opposite lines.
        let lines = vec![line("b", "c", 1, 100), line("a", "b", 1, 100)];
        let routing = vec![global_rte("b", 1, 0)];
        let q = find(&lines, &routing, &[], "c", "a", 100, 1, Some(1), 4, 0).expect("reverse path");
        assert_eq!(q.hops.len(), 2);
        assert_eq!(q.hops[0].account, acct("b"));
        assert_eq!(q.hops[1].account, acct("a"));
        assert_eq!(q.amount_out, 100);
    }

    /// Same setup as `test_expired_specific_falls_back_to_global`.
    #[test]
    fn expired_specific_does_not_beat_live_global() {
        let lines = vec![
            line("gary", "alice", 1, 10_000),
            line("steve", "gary", 1, 10_000),
        ];
        let routing = vec![
            RoutingEdge {
                creditor: acct("steve"),
                debtor: acct("gary"),
                asset_id: 1,
                hop_fee_fixed: 0,
                hop_fee_ppm: 0,
                expires_at: 1,
                allow_unknown: true,
            },
            RoutingEdge {
                creditor: AccountNumber::new(0),
                debtor: acct("gary"),
                asset_id: 1,
                hop_fee_fixed: 10,
                hop_fee_ppm: 0,
                expires_at: 0,
                allow_unknown: true,
            },
        ];
        let q = find(
            &lines,
            &routing,
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            100,
        )
        .expect("path");
        assert_eq!(
            q.amount_out, 90,
            "expired specific (0 fee) must not beat live global (10 fixed)"
        );
    }

    #[test]
    fn fx_converts_full_hop_notional() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line("gary", "alice", aud, 10_000),
            line("steve", "gary", usd, 10_000),
        ];
        let routing = vec![global_rte("gary", usd, 0)];
        let fx = vec![order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, u64::MAX)];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("path");
        assert_eq!(
            q.amount_out, 700,
            "1000 AUD at 0.70 → 700 USD, not leftover"
        );
    }

    /// Alice can be quoted a return to herself in the other asset. Search must
    /// not keep walking after that hop, and a same-asset return is no path.
    #[test]
    fn return_to_sender_only_as_last_hop_in_another_asset() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line("bob", "alice", aud, 10_000),
            line("bob", "alice", usd, 10_000),
            line("alice", "bob", usd, 10_000),
            line("carol", "alice", usd, 10_000),
        ];
        let routing = vec![global_rte("bob", usd, 0), global_rte("alice", usd, 0)];
        let fx = vec![order_fx("bob", aud, usd, RATE_SCALE, u64::MAX)];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "alice",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("return quote");
        assert_eq!(q.amount_out, 1_000);
        assert_eq!(q.hops.len(), 2);
        assert_eq!(q.hops[0].account, acct("bob"));
        assert_eq!(q.hops[1].account, acct("alice"));
        assert_eq!(q.hops[1].asset_id, usd);

        assert!(
            find(
                &lines,
                &routing,
                &fx,
                "alice",
                "alice",
                1_000,
                usd,
                Some(usd),
                4,
                0,
            )
            .is_none(),
            "same-asset return is not a path"
        );
        assert!(
            find(
                &lines,
                &routing,
                &fx,
                "alice",
                "carol",
                1_000,
                aud,
                Some(usd),
                4,
                0,
            )
            .is_none(),
            "the path must not continue after Alice"
        );

        let exact = find_out(
            &lines,
            &routing,
            &fx,
            "alice",
            "alice",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("exact return");
        assert_eq!(exact.amount_in, 1_000);
        assert_eq!(exact.hops.last().unwrap().account, acct("alice"));
    }

    /// Unwind does not shrink the FX'd notional (1000 AUD → 700 USD).
    #[test]
    fn fx_after_partial_reverse_net_uses_hop_notional() {
        let aud = 1u16;
        let usd = 2u16;
        let hop0 = line_with_reverse("gary", "alice", aud, 10_000, 400);
        let lines = vec![hop0, line("steve", "gary", usd, 10_000)];
        let routing = vec![global_rte("gary", usd, 0)];
        let fx = vec![order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, u64::MAX)];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("path");
        assert_eq!(
            q.amount_out, 700,
            "1000 AUD hop notional at 0.70 → 700, not leftover 600 → 420"
        );
    }

    #[test]
    fn fx_after_full_reverse_net_uses_hop_notional() {
        let aud = 1u16;
        let usd = 2u16;
        let lines = vec![
            line_with_reverse("gary", "alice", aud, 10_000, 1_000),
            line("steve", "gary", usd, 10_000),
        ];
        let routing = vec![global_rte("gary", usd, 0)];
        let fx = vec![order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, u64::MAX)];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "steve",
            1_000,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("path");
        assert_eq!(q.amount_out, 700);
    }

    /// Matches `test_path_pay_fx_aud_usd_gbp_after_partial_reverse`.
    #[test]
    fn fx_aud_usd_gbp_after_partial_reverse_uses_hop_notional() {
        let aud = 1u16;
        let usd = 2u16;
        let gbp = 3u16;
        let hop0 = line_with_reverse("gary", "alice", aud, 10_000, 400);
        let lines = vec![
            hop0,
            line("steve", "gary", usd, 10_000),
            line("sam", "steve", gbp, 10_000),
        ];
        let routing = vec![global_rte("gary", usd, 0), global_rte("steve", gbp, 0)];
        let fx = vec![
            order_fx("gary", aud, usd, RATE_SCALE * 70 / 100, u64::MAX),
            order_fx("steve", usd, gbp, RATE_SCALE * 80 / 100, u64::MAX),
        ];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "sam",
            1_000,
            aud,
            Some(gbp),
            4,
            0,
        )
        .expect("path");
        assert_eq!(q.hops.len(), 3);
        assert_eq!(
            q.hops
                .iter()
                .map(|h| h.account.to_string())
                .collect::<Vec<_>>(),
            vec!["gary", "steve", "sam"]
        );
        assert_eq!(q.hops[1].amount, 700);
        assert_eq!(
            q.amount_out, 560,
            "1000 AUD × 0.70 × 0.80 → 560 GBP, not leftover 600 × 0.70 × 0.80"
        );
    }

    #[test]
    fn closed_global_requires_line_to_next_hop() {
        let hop_lines = vec![
            line("gary", "alice", 1, 10_000),
            line("steve", "gary", 1, 10_000),
        ];
        let mut closed = global_rte("gary", 1, 0);
        closed.allow_unknown = false;
        assert!(
            find(
                &hop_lines,
                &[closed.clone()],
                &[],
                "alice",
                "steve",
                100,
                1,
                Some(1),
                4,
                0
            )
            .is_none(),
            "closed forward without gary→steve line"
        );
        let mut with_known = hop_lines;
        with_known.push(LineEdge {
            creditor: acct("gary"),
            debtor: acct("steve"),
            asset_id: 1,
            capacity: 0,
            reverse_claim: 0,
            exposure: 0,
            is_line: true,
        });
        let q = find(
            &with_known,
            &[closed],
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("0-limit line is enough");
        assert_eq!(q.amount_out, 100);
    }

    /// A line says who gary trusts, in any asset. Gary lined steve in asset 2,
    /// so the closed forward may borrow from steve in asset 1.
    #[test]
    fn closed_global_knows_a_line_in_another_asset() {
        let mut lines = vec![
            line("gary", "alice", 1, 10_000),
            line("steve", "gary", 1, 10_000),
        ];
        lines.push(LineEdge {
            creditor: acct("gary"),
            debtor: acct("steve"),
            asset_id: 2,
            capacity: 0,
            reverse_claim: 0,
            exposure: 0,
            is_line: true,
        });
        let mut closed = global_rte("gary", 1, 0);
        closed.allow_unknown = false;
        let q = find(
            &lines,
            &[closed],
            &[],
            "alice",
            "steve",
            100,
            1,
            Some(1),
            4,
            0,
        )
        .expect("a line to steve in any asset is consent");
        assert_eq!(q.amount_out, 100);
    }

    /// A debt is asset-specific. Gary owing steve in asset 2 does not make
    /// steve known for a new draw in asset 1.
    #[test]
    fn closed_global_does_not_know_a_debt_in_another_asset() {
        let mut lines = vec![
            line("gary", "alice", 1, 10_000),
            line("steve", "gary", 1, 10_000),
        ];
        lines.push(reverse_only("gary", "steve", 2, 5));
        let mut closed = global_rte("gary", 1, 0);
        closed.allow_unknown = false;
        assert!(
            find(
                &lines,
                &[closed],
                &[],
                "alice",
                "steve",
                100,
                1,
                Some(1),
                4,
                0,
            )
            .is_none(),
            "a debt to steve in asset 2 is no consent in asset 1"
        );
    }

    /// Cafe coffee: john has a prepaid reverse claim, closed specific
    /// forward to the cafe. Same as Connection::knows via a live claim.
    #[test]
    fn closed_forward_known_via_reverse_claim() {
        let lines = vec![
            line("john", "mitchell", 1, 1_000_000),
            reverse_only("cafe", "john", 1, 100_0000),
        ];
        let closed = RoutingEdge {
            creditor: acct("cafe"),
            debtor: acct("john"),
            asset_id: 1,
            hop_fee_fixed: 0,
            hop_fee_ppm: PPM_SCALE / 100,
            expires_at: 0,
            allow_unknown: false,
        };
        let q = find(
            &lines,
            &[closed],
            &[],
            "mitchell",
            "cafe",
            5_0506,
            1,
            Some(1),
            4,
            0,
        )
        .expect("prepaid reverse claim is enough for closed forward");
        assert_eq!(
            q.hops
                .iter()
                .map(|h| h.account.to_string())
                .collect::<Vec<_>>(),
            vec!["john", "cafe"]
        );
        assert_eq!(q.amount_out, 5_0000);
    }

    #[test]
    fn closed_forward_dust_plus_line_does_not_open_new_draw() {
        let lines = vec![
            line("alice", "sender", 1, 10_000),
            line_with_reverse("mallory", "alice", 1, 10_000, 1),
        ];
        let mut closed = global_rte("alice", 1, 0);
        closed.allow_unknown = false;
        assert!(
            find(
                &lines,
                &[closed],
                &[],
                "sender",
                "mallory",
                100,
                1,
                Some(1),
                4,
                0,
            )
            .is_none(),
            "mallory owing alice 1 must not open a 100 new_draw hop"
        );
    }

    /// Hub is drawn in AUD, then again in USD after Relay converts. A same-asset
    /// return to Hub still does not open a second draw.
    #[test]
    fn hub_reenters_in_another_asset() {
        let aud = 1u16;
        let eur = 2u16;
        let usd = 3u16;
        let lines = vec![
            line("hub", "alice", aud, 1_000),
            line("relay", "hub", eur, 1_000),
            line("hub", "relay", usd, 1_000),
            line("dave", "hub", usd, 1_000),
        ];
        let routing = vec![
            global_rte("hub", eur, 0),
            global_rte("relay", usd, 0),
            global_rte("hub", usd, 0),
        ];
        let fx = vec![
            order_fx("hub", aud, eur, RATE_SCALE, u64::MAX),
            order_fx("relay", eur, usd, RATE_SCALE, u64::MAX),
        ];
        let q = find(
            &lines,
            &routing,
            &fx,
            "alice",
            "dave",
            100,
            aud,
            Some(usd),
            4,
            0,
        )
        .expect("hub can forward USD after the AUD draw");
        assert_eq!(
            q.hops
                .iter()
                .map(|h| (h.account, h.asset_id))
                .collect::<Vec<_>>(),
            vec![
                (acct("hub"), aud),
                (acct("relay"), eur),
                (acct("hub"), usd),
                (acct("dave"), usd),
            ]
        );
        assert_eq!(q.amount_in, 100);
        assert_eq!(q.amount_out, 100);
    }

    #[test]
    fn same_asset_reentry_is_blocked() {
        let aud = 1u16;
        let lines = vec![
            line("hub", "alice", aud, 1_000),
            line("relay", "hub", aud, 1_000),
            line("hub", "relay", aud, 1_000),
            line("dave", "hub", aud, 100),
        ];
        let routing = vec![
            global_rte("hub", aud, 0),
            global_rte("relay", aud, PPM_SCALE / 2),
        ];
        assert!(
            find(
                &lines,
                &routing,
                &[],
                "alice",
                "dave",
                200,
                aud,
                Some(aud),
                4,
                0,
            )
            .is_none(),
            "returning to hub in AUD must not shrink 200 down to dave's line"
        );
    }

    #[test]
    fn fx_visibility_checks_order_terms_and_both_relay_directions() {
        let order = FxEdge {
            poster: acct("john"),
            from_asset: 1,
            to_asset: 2,
            pricing: FxPricing::Order {
                fee_fixed: 0,
                rate: RATE_SCALE,
                remaining: 100,
                expires_at: 10,
            },
        };
        assert!(fx_visible(&order, &[], 10));
        assert!(!fx_visible(&order, &[], 11));
        assert!(!fx_visible(&order_fx("john", 1, 2, RATE_SCALE, 0), &[], 10));
        assert!(!fx_visible(&order_fx("john", 1, 2, 0, 100), &[], 10));

        let reverse = relay_fx("john", 2, 1, 10_000, 15_000);
        assert!(fx_visible(&reverse, &[], 11));
        assert!(!fx_visible(&order, &[reverse], 10));
        assert!(fx_visible(
            &order,
            &[relay_fx("gary", 2, 1, 10_000, 15_000)],
            10
        ));
    }

    /// 1000 USD into 10000/15000 yields 1363 AUD. A richer fixed quote is hidden.
    #[test]
    fn relay_curve_hides_fixed_quote() {
        let usd = 1u16;
        let aud = 2u16;
        let lines = vec![
            line("brandon", "bob", usd, 100_000),
            line("john", "brandon", usd, 100_000),
            line("alice", "john", aud, 100_000),
        ];
        let routing = vec![global_rte("brandon", usd, 0), global_rte("john", aud, 0)];
        let fx = vec![
            order_fx("john", usd, aud, RATE_SCALE * 2, u64::MAX),
            relay_fx("john", usd, aud, 10_000, 15_000),
        ];
        let q = find(
            &lines,
            &routing,
            &fx,
            "bob",
            "alice",
            1_000,
            usd,
            Some(aud),
            4,
            0,
        )
        .expect("relay path");
        assert_eq!(q.amount_out, 1_363);
        let back = find_out(
            &lines,
            &routing,
            &fx,
            "bob",
            "alice",
            1_363,
            usd,
            Some(aud),
            4,
            0,
        )
        .expect("relay invert");
        assert_eq!(back.amount_in, 1_000);
        assert_eq!(back.amount_out, 1_363);
    }

    fn order_fx(poster: &str, from_asset: u16, to_asset: u16, rate: u64, remaining: u64) -> FxEdge {
        FxEdge {
            poster: acct(poster),
            from_asset,
            to_asset,
            pricing: FxPricing::Order {
                fee_fixed: 0,
                rate,
                remaining,
                expires_at: 0,
            },
        }
    }

    fn relay_fx(
        poster: &str,
        from_asset: u16,
        to_asset: u16,
        reserve_in: u64,
        reserve_out: u64,
    ) -> FxEdge {
        FxEdge {
            poster: acct(poster),
            from_asset,
            to_asset,
            pricing: FxPricing::Relay {
                reserve_in,
                reserve_out,
                fee_ppm: 0,
            },
        }
    }

    fn reserves(edge: &mut FxEdge) -> (&mut u64, &mut u64) {
        let FxPricing::Relay {
            reserve_in,
            reserve_out,
            ..
        } = &mut edge.pricing
        else {
            panic!("expected a relay");
        };
        (reserve_in, reserve_out)
    }

    #[derive(Default)]
    struct SwapMarket {
        lines: Vec<LineEdge>,
        routing: Vec<RoutingEdge>,
        fx: Vec<FxEdge>,
    }

    impl SwapMarket {
        fn group(&mut self, hub: &str, owners: &[&str]) {
            self.lines.extend([
                line(hub, "zac", 1, 3_000_000),
                line("zac", hub, 2, 3_000_000),
            ]);
            self.routing
                .extend([global_rte(hub, 1, 0), global_rte(hub, 2, 0)]);
            for &owner in owners {
                self.fx.push(relay_fx(owner, 1, 2, 9_000_000, 9_000_000));
                if owner != hub {
                    self.lines.extend([
                        line(owner, hub, 1, 3_000_000),
                        line(hub, owner, 2, 3_000_000),
                    ]);
                    self.routing.push(global_rte(owner, 2, 0));
                }
            }
        }

        fn quote(&self, amount: u64, hops: u8) -> Option<SwapPlan> {
            find_tally_swap(
                &self.lines,
                &self.routing,
                &self.fx,
                acct("zac"),
                amount,
                1,
                2,
                hops,
                10,
            )
        }
    }

    #[test]
    fn iou_swap_prices_both_hub_forwards_and_the_owner_per_leg() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james"]);
        let mut entry = global_rte("john", 1, 100_000);
        entry.creditor = acct("james");
        entry.hop_fee_fixed = 9_000;
        market.routing.push(entry);
        market.routing[1].hop_fee_ppm = 20_000;
        market.routing[1].hop_fee_fixed = 5_000;
        market.routing[2].hop_fee_ppm = 100_000;
        market.routing[2].hop_fee_fixed = 3_000;

        let quote = market.quote(3_000_000, 4).unwrap();
        let [home, away] = quote.legs.as_slice() else {
            panic!("{quote:?}")
        };
        // The remote branch keeps 90% on both sides of the curve. Its
        // effective input reserve is (9,000,000 - 9,000) / 0.9 = 9,990,000.
        assert!(home.amount_in.abs_diff(1_995_000) <= 3);
        assert_eq!(home.amount_in + away.amount_in, 3_000_000);
        let curve = |x| 9_000_000 * x / (9_000_000 + x);
        let exit = |x| x * 98 / 100 - 5_000;
        assert_eq!(home.amount_out, exit(curve(home.amount_in)));
        let inner = away.amount_in * 9 / 10 - 9_000;
        let back = curve(inner) * 9 / 10 - 3_000;
        assert_eq!(away.hops[1].amount, inner);
        assert_eq!(away.hops[2].amount, back);
        assert_eq!(away.amount_out, exit(back));
        assert_eq!(quote.amount_out, home.amount_out + away.amount_out);

        market.routing[2].hop_fee_fixed = 200_000;
        let single = market.quote(3_000_000, 4).unwrap();
        assert_eq!(single.legs.len(), 1);
        assert_eq!(single.amount_out, exit(curve(3_000_000)));
    }

    #[test]
    fn iou_swap_uses_partial_remote_fills_without_a_local_pool() {
        let mut market = SwapMarket::default();
        market.group("john", &["james", "mike"]);
        for line in &mut market.lines[2..] {
            line.capacity = if line.asset_id == 1 {
                1_500_000
            } else {
                1_285_714
            };
        }
        let quote = market.quote(3_000_000, 4).unwrap();
        assert_eq!(quote.amount_out, 2_571_428);
        assert!(quote
            .legs
            .iter()
            .all(|leg| leg.amount_in == 1_500_000 && leg.hops.len() == 4));
        assert!(market.quote(3_000_000, 3).is_none());
        // The remote exit is an independent constraint, before the hub's fee.
        market.lines[3].capacity -= 1;
        assert!(market.quote(3_000_000, 4).is_none());
        market.lines[3].capacity += 1;
        market.lines[1].capacity = quote.amount_out - 1;
        assert!(market.quote(3_000_000, 4).is_none());
        market.lines[1].capacity += 1;
        market.lines[0].exposure = i64::MAX as u64 - 2_999_999;
        assert!(market.quote(3_000_000, 4).is_none());
    }

    #[test]
    fn iou_swap_closed_exit_allows_only_the_aggregate_unwind() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james"]);
        market.lines[0] = reverse_only("john", "zac", 1, 3_000_000);
        market.lines[1] = line_with_reverse("zac", "john", 2, 1_000_000, 2_500_000);
        market.routing[1].allow_unknown = false;
        // Equal shares would return 2,571,428, but the shared exit can only
        // unwind 2,500,000 until John consents to Zac becoming his creditor.
        let capped = market.quote(3_000_000, 4).unwrap();
        assert_eq!(capped.legs.len(), 2);
        assert!((2_499_998..=2_500_000).contains(&capped.amount_out));
        market.lines.push(line("john", "zac", 3, 0));
        assert_eq!(market.quote(3_000_000, 4).unwrap().amount_out, 2_571_428);
    }

    #[test]
    fn iou_swap_honours_closed_specific_expired_and_missing_forwards() {
        let mut market = SwapMarket::default();
        market.group("john", &["james", "mike"]);
        market.lines[2].capacity = 1_500_000;
        market.lines[4].capacity = 1_500_000;
        market.lines[3] = reverse_only("john", "james", 2, 1_285_714);
        let mut closed = global_rte("john", 1, 0);
        closed.creditor = acct("james");
        closed.allow_unknown = false;
        closed.expires_at = 10;
        market.routing.push(closed);
        assert!(market.quote(3_000_000, 4).is_none());
        market.routing.last_mut().unwrap().expires_at = 9;
        assert_eq!(market.quote(3_000_000, 4).unwrap().legs.len(), 2);
        market.routing.remove(0);
        assert!(market.quote(3_000_000, 4).is_none());
    }

    #[test]
    fn iou_swap_compares_neighbours_but_never_combines_them() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james"]);
        market.group("sarah", &["sarah", "mike"]);
        for relay in &mut market.fx[2..] {
            *reserves(relay).1 = 9_090_000;
        }
        let quote = market.quote(3_000_000, 4).unwrap();
        assert_eq!(quote.legs.len(), 2);
        assert!(quote
            .legs
            .iter()
            .all(|leg| leg.hops[0].account == acct("sarah")));
        for edge in &mut market.lines {
            if edge.debtor == acct("zac") {
                edge.capacity = 2_000_000;
            }
        }
        assert!(market.quote(3_000_000, 4).is_none());
    }

    #[test]
    fn iou_swap_keeps_longer_fx_path_on_a_tie() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james", "mike"]);
        market.lines.extend([
            line("sarah", "zac", 1, 3_000_000),
            line("bob", "sarah", 1, 3_000_000),
            line("eve", "bob", 1, 3_000_000),
            line("ray", "eve", 2, 3_000_000),
            line("zac", "ray", 2, 3_000_000),
        ]);
        market.routing.extend([
            global_rte("sarah", 1, 0),
            global_rte("bob", 1, 0),
            global_rte("eve", 2, 0),
            global_rte("ray", 2, 0),
        ]);
        let order = |rate| order_fx("eve", 1, 2, rate, u64::MAX);
        market.fx.push(order(900_000));
        let quote = market.quote(3_000_000, 5).unwrap();
        assert_eq!(
            (quote.amount_out, quote.legs.len(), quote.legs[0].hops.len()),
            (2_700_000, 1, 5)
        );
        *market.fx.last_mut().unwrap() = order(899_999);
        assert_eq!(market.quote(3_000_000, 5).unwrap().legs.len(), 3);
        *market.fx.last_mut().unwrap() = order(900_001);
        assert_eq!(market.quote(3_000_000, 5).unwrap().amount_out, 2_700_003);
    }

    #[test]
    fn iou_swap_uses_at_most_four_distinct_non_self_relays() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james", "mike", "bob", "eve", "zac"]);
        *reserves(market.fx.last_mut().unwrap()).1 *= 10;
        market.lines.push(market.lines[2].clone());
        market.fx.push(market.fx[1].clone());
        let quote = market.quote(3_000_000, 4).unwrap();
        assert_eq!(quote.legs.len(), 4);
        let mut owners = HashSet::new();
        for leg in quote.legs {
            let owner = leg
                .hops
                .iter()
                .rev()
                .find(|hop| hop.asset_id == 1)
                .unwrap()
                .account;
            assert_ne!(owner, acct("zac"));
            assert!(owners.insert(owner));
        }
        assert!(market.quote(0, 4).is_none());
        assert!(find_tally_swap(
            &market.lines,
            &market.routing,
            &market.fx,
            acct("zac"),
            100,
            1,
            1,
            4,
            10
        )
        .is_none());
    }

    #[test]
    fn iou_swap_signed_deltas_can_unwind_before_opening_new_exposure() {
        let mut market = SwapMarket::default();
        market.group("john", &["john", "james"]);
        let total = 1 << 63;
        for line in &mut market.lines {
            line.reverse_claim = 1;
            line.capacity = total;
        }
        for relay in &mut market.fx {
            let (input, output) = reserves(relay);
            *input = total / 2;
            *output = total;
        }
        let quote = market.quote(total, 4).unwrap();
        assert_eq!(quote.amount_out, total);
        assert!(quote
            .legs
            .iter()
            .all(|leg| leg.amount_in == total / 2 && leg.amount_out == total / 2));
        market.lines[0].reverse_claim = 0;
        assert!(market.quote(total, 4).is_none());
    }

    /// 1,000 in priced on the original reserves is 832. The second touch sees
    /// the reserves the first swap already moved, so execution and the quote
    /// are 999. Exact-out of 500 needs 501, not 556.
    #[test]
    fn relay_round_trip_prices_updated_reserves() {
        let usd = 1u16;
        let aud = 2u16;
        let hops = vec![
            (acct("brandon"), usd),
            (acct("john"), usd),
            (acct("alice"), aud),
            (acct("john"), aud),
            (acct("carol"), usd),
        ];
        let routing = vec![
            global_rte("brandon", usd, 0),
            global_rte("john", aud, 0),
            global_rte("alice", aud, 0),
            global_rte("john", usd, 0),
        ];
        let fx = vec![
            relay_fx("john", usd, aud, 10_000, 15_000),
            relay_fx("john", aud, usd, 15_000, 10_000),
        ];
        let routing = LiveForwards::new(&routing, 0);
        let sim = simulate_path_fees(&hops, 1_000, &routing, &fx, 0).expect("forward");
        assert_eq!(sim.last().unwrap().amount, 999);
        assert_eq!(
            required_in(&hops, 500, &routing, &fx, 0).expect("exact out"),
            501
        );
    }

    /// 1_024 prices a short output. 2_048 is past the currency cap. 1_401,
    /// which is not a power of two, still delivers 1_400.
    #[test]
    fn exact_out_survives_a_gap_with_no_power_of_two() {
        let eur = 3u16;
        let usd = 1u16;
        let aud = 2u16;
        let hops = vec![
            (acct("brandon"), eur),
            (acct("john"), usd),
            (acct("alice"), aud),
            (acct("john"), aud),
            (acct("carol"), usd),
        ];
        let routing = vec![
            global_rte("brandon", usd, 0),
            global_rte("john", aud, 0),
            global_rte("alice", aud, 0),
            global_rte("john", usd, 0),
        ];
        let fx = vec![
            order_fx("brandon", eur, usd, crate::math::RATE_SCALE, 1_500),
            relay_fx("john", usd, aud, 10_000, 15_000),
            relay_fx("john", aud, usd, 15_000, 10_000),
        ];
        let routing = LiveForwards::new(&routing, 0);
        let short =
            simulate_path_fees(&hops, 1_024, &routing, &fx, 0).expect("1024 is inside the cap");
        assert!(short.last().unwrap().amount < 1_400);
        assert!(simulate_path_fees(&hops, 2_048, &routing, &fx, 0).is_none());
        assert_eq!(
            required_in(&hops, 1_400, &routing, &fx, 0).expect("exact out"),
            1_401
        );
    }

    /// The same round trip behind a currency quote with a 1,030 fixed fee and
    /// 2,000 left. Only 1,031 to 2,000 price: 1,024 rounds to nothing and
    /// 2,048 is past the cap. The 501 the round trip needs for 500 is 1,531.
    #[test]
    fn exact_out_survives_a_gap_with_nothing_priced_at_either_end() {
        let eur = 3u16;
        let usd = 1u16;
        let aud = 2u16;
        let hops = vec![
            (acct("brandon"), eur),
            (acct("john"), usd),
            (acct("alice"), aud),
            (acct("john"), aud),
            (acct("carol"), usd),
        ];
        let routing = vec![
            global_rte("brandon", usd, 0),
            global_rte("john", aud, 0),
            global_rte("alice", aud, 0),
            global_rte("john", usd, 0),
        ];
        let fx = vec![
            FxEdge {
                poster: acct("brandon"),
                from_asset: eur,
                to_asset: usd,
                pricing: FxPricing::Order {
                    fee_fixed: 1_030,
                    rate: crate::math::RATE_SCALE,
                    remaining: 2_000,
                    expires_at: 0,
                },
            },
            relay_fx("john", usd, aud, 10_000, 15_000),
            relay_fx("john", aud, usd, 15_000, 10_000),
        ];
        let routing = LiveForwards::new(&routing, 0);
        assert!(simulate_path_fees(&hops, 1_024, &routing, &fx, 0).is_none());
        assert!(simulate_path_fees(&hops, 2_048, &routing, &fx, 0).is_none());
        assert_eq!(
            required_in(&hops, 500, &routing, &fx, 0).expect("exact out"),
            1_531
        );
    }
}
