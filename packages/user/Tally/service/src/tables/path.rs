use psibase::{services::token_types::Quantity, AccountNumber};

use super::{emit_pair_activity, live_at, now, ActivityKind, Connection};
use crate::pricing::{Hop, Swap, Terms};
use crate::route::QuotedHop;
use crate::tables::tables::{ForwardOffer, FxOffer, PayRequest, TallyRelay};

/// A path's offers, read once, and the [`Terms`] they price at.
struct ReadPath {
    terms: Terms,
    /// The forward offer each hop after the first draws through.
    forwards: Vec<ForwardOffer>,
    /// The fixed-rate order each hop after the first converts at, if any.
    orders: Vec<Option<FxOffer>>,
    /// The pool rows, in `terms.pools` order.
    relays: Vec<TallyRelay>,
}

/// Read what each hop of `hops` charges, at `now`. Fails with the reason a
/// hop has no live offer.
fn read_path(hops: &[QuotedHop], now: i64) -> Result<ReadPath, &'static str> {
    let mut read = ReadPath {
        terms: Terms::default(),
        forwards: Vec::new(),
        orders: Vec::new(),
        relays: Vec::new(),
    };
    for pair in hops.windows(2) {
        let (prev, hop) = (pair[0], pair[1]);
        let mut order = None;
        let swap = if hop.asset_id == prev.asset_id {
            None
        } else if let Some(relay) = TallyRelay::get(prev.account, prev.asset_id, hop.asset_id) {
            let from_lo = prev.asset_id == relay.asset_lo;
            let pool = read.terms.pools.index(
                (relay.owner, relay.asset_lo, relay.asset_hi),
                relay.reserve_lo.value,
                relay.reserve_hi.value,
            );
            if pool == read.relays.len() {
                read.relays.push(relay);
            }
            Some(Swap::Pool {
                pool,
                from_lo,
                fee_ppm: read.relays[pool].fee_ppm,
            })
        } else {
            let row = FxOffer::get_path(prev.account, prev.asset_id, hop.asset_id)
                .ok_or("FxOffer not found")?;
            if !live_at(row.expires_at, now) {
                return Err("fx offer expired");
            }
            let swap = Swap::Order {
                fee_fixed: row.fee_fixed.value,
                rate: row.fx_rate,
                remaining: row.remaining.value,
            };
            order = Some(row);
            Some(swap)
        };
        let forward = ForwardOffer::find_live(prev.account, hop.account, hop.asset_id, now)
            .ok_or(ForwardOffer::NOT_FOUND)?;
        read.terms.hops.push(Hop {
            swap,
            fee_fixed: forward.fee_fixed.value,
            fee_ppm: forward.fee_ppm,
        });
        read.forwards.push(forward);
        read.orders.push(order);
    }
    Ok(read)
}

/// Exact-out send: the smallest send that delivers `target_out` on the last
/// hop, with fees and conversions on the way.
pub fn path_required_send(hops: &[QuotedHop], target_out: Quantity) -> Quantity {
    assert!(!hops.is_empty(), "path_pay must include at least one hop");
    let read = read_path(hops, now().ticks()).unwrap_or_else(|e| panic!("{e}"));
    let send = read
        .terms
        .required_send(target_out.value)
        .unwrap_or_else(|stop| panic!("{stop}"));
    Quantity::new(send)
}

/// The same account once per asset. The sender may be the last hop only
/// when that asset differs from the first (those two claims do not net away),
/// or when `allow_same_asset_return` is set for `tok_sell_path` with at least
/// 3 hops (hop 0 unwinds the sale's claim on the pool owner and the last hop
/// comes from a distinct middleman).
fn assert_path_shape(sender: AccountNumber, hops: &[QuotedHop], allow_same_asset_return: bool) {
    let first_asset = hops[0].asset_id;
    let last_index = hops.len() - 1;
    let mut debtor = sender;
    for (i, hop) in hops.iter().enumerate() {
        assert!(hop.account != debtor, "path cannot draw on self");
        let self_return_ok = i == last_index
            && (hop.asset_id != first_asset || (allow_same_asset_return && hops.len() >= 3));
        assert!(
            hop.account != sender || self_return_ok,
            "path cannot route back through the sender"
        );
        assert!(
            !hops[..i]
                .iter()
                .any(|seen| seen.account == hop.account && seen.asset_id == hop.asset_id),
            "path cannot revisit an account in the same asset"
        );
        debtor = hop.account;
    }
}

const PRICE_CHANGED: &str = "path price changed since the quote";

/// Reprice every hop before writing. A changed fee, rate or reserve must not
/// change any quoted draw, even when the result would still meet min_return.
fn execute_path(
    sender: AccountNumber,
    hops: &[QuotedHop],
    amount: Quantity,
    allow_same_asset_return: bool,
) -> (Quantity, u64) {
    assert!(!hops.is_empty(), "path must include at least one hop");
    assert!(amount.value > 0, "path amount must be positive");
    assert_path_shape(sender, hops, allow_same_asset_return);
    let read = read_path(hops, now().ticks()).unwrap_or_else(|e| panic!("{e}"));
    let priced = read
        .terms
        .forward(amount.value)
        .unwrap_or_else(|stop| panic!("{stop}"));
    assert!(
        priced
            .draws
            .iter()
            .copied()
            .eq(hops.iter().map(|h| h.amount)),
        "{PRICE_CHANGED}"
    );

    let first = hops[0];
    let created = Connection::get_live(first.account, sender, first.asset_id).draw(amount, sender);
    for (pair, (forward, order)) in hops.windows(2).zip(read.forwards.iter().zip(read.orders)) {
        let (prev, next) = (pair[0], pair[1]);
        if let Some(mut order) = order {
            order.spend(Quantity::new(prev.amount));
        }
        let conn = Connection::get_live(next.account, prev.account, next.asset_id);
        forward.path_draw(conn, Quantity::new(next.amount), sender);
    }
    for (relay, &(_, reserve_lo, reserve_hi)) in read.relays.into_iter().zip(priced.pools.iter()) {
        relay.save_reserves(reserve_lo, reserve_hi);
    }
    // Intermediaries did not accept a group invoice. Their claims are never tagged.
    let direct = if hops.len() == 1 { created } else { 0 };
    (Quantity::new(hops[hops.len() - 1].amount), direct)
}

/// Execute hops and write no summary row. Returns the last-hop amount, which
/// must be positive.
///
/// [`run_path`] also writes a `path_pay` row between the sender and the last
/// hop. A path that buys tokens from a pool must not: the buyer is not told
/// whose pool filled the trade, and that row would name its owner. Each hop
/// still writes its own `path_draw` row for the two accounts on that hop.
pub fn draw_path(sender: AccountNumber, hops: &[QuotedHop], amount: Quantity) -> Quantity {
    draw_payment_leg(sender, hops, amount).0
}

pub(crate) fn draw_payment_leg(
    sender: AccountNumber,
    hops: &[QuotedHop],
    amount: Quantity,
) -> (Quantity, u64) {
    let result = execute_path(sender, hops, amount, false);
    assert!(result.0.value > 0, "path_pay final amount below min_return");
    result
}

/// The debtor on the final hop (the account delivering directly into the payee).
pub fn last_hop_debtor(payer: AccountNumber, hops: &[QuotedHop]) -> AccountNumber {
    if hops.len() >= 2 {
        hops[hops.len() - 2].account
    } else {
        payer
    }
}

/// Execute hops, optionally tick an invoice, emit sender↔payee activity.
/// Returns last-hop amount. Panics if `forward < min_return`.
///
/// `memo` is stored on the `path_pay` activity. A direct hop emits that
/// activity only when `memo` is set, so a normal one-hop `path_pay` stays
/// a `path_draw` and a repeating payment still shows up. The actor is the
/// drawer (`sender`), not whoever submitted the transaction.
pub fn run_path(
    sender: AccountNumber,
    hops: &[QuotedHop],
    amount: Quantity,
    min_return: Quantity,
    request_id: u32,
    memo: &str,
) -> Quantity {
    let hop_count = hops.len();
    let first_asset = hops[0].asset_id;
    let last_hop = hops[hops.len() - 1];
    let (forward, direct) = execute_path(sender, hops, amount, false);
    assert!(
        forward.value >= min_return.value,
        "path_pay final amount below min_return"
    );
    if request_id != 0 {
        let via = last_hop_debtor(sender, hops);
        PayRequest::fulfill_invoice(
            request_id,
            sender,
            last_hop.account,
            last_hop.asset_id,
            &[via],
            forward,
            direct,
        );
    }
    if hop_count >= 2 || !memo.is_empty() {
        emit_pair_activity(
            sender,
            sender,
            last_hop.account,
            first_asset,
            ActivityKind::PathPay,
            amount,
            forward,
            last_hop.asset_id,
            request_id,
            memo,
        );
    }
    forward
}

/// Like [`run_path`], for [`crate::service::tok_sell_path`], where hop 0
/// unwinds the claim just booked by `TokenRelay::relay_in` and a same-asset
/// return of `>= 3` hops delivers the claim back to `sender` via a middleman.
pub fn run_sell_path(
    sender: AccountNumber,
    hops: &[QuotedHop],
    amount: Quantity,
    min_return: Quantity,
) -> Quantity {
    let hop_count = hops.len();
    let first_asset = hops[0].asset_id;
    let last_hop = hops[hops.len() - 1];
    let (forward, _) = execute_path(sender, hops, amount, true);
    assert!(
        forward.value >= min_return.value,
        "path_pay final amount below min_return"
    );
    if hop_count >= 2 {
        emit_pair_activity(
            sender,
            sender,
            last_hop.account,
            first_asset,
            ActivityKind::PathPay,
            amount,
            forward,
            last_hop.asset_id,
            0,
            "",
        );
    }
    forward
}

/// Populate test routes from the same live terms used during execution.
/// Invalid paths still need a signed first draw so tests reach the pricing error.
#[cfg(test)]
pub(crate) fn price_test_hops(hops: &mut [QuotedHop], amount: u64, now: i64) {
    if let Some(priced) = read_path(hops, now)
        .ok()
        .and_then(|read| read.terms.forward(amount).ok())
    {
        for (hop, draw) in hops.iter_mut().zip(priced.draws) {
            hop.amount = draw;
        }
    } else {
        hops[0].amount = amount;
    }
}

/// [`path_required_send`] at `now`, for a path that may be broken.
#[cfg(test)]
pub(crate) fn peek_required_send(hops: &[QuotedHop], target_out: u64, now: i64) -> Option<u64> {
    if hops.is_empty() {
        return None;
    }
    read_path(hops, now)
        .ok()?
        .terms
        .required_send(target_out)
        .ok()
}
