use crate::math::PPM_SCALE;
use crate::tables::tables::Asset;
use psibase::{
    services::accounts::Wrapper as Accounts,
    services::tokens::{Decimal, Quantity},
    AccountNumber, ServiceWrapper, TimePointSec,
};

/// AccountNumber 0: currency default on a routing policy or global claim offer.
pub const GLOBAL: AccountNumber = AccountNumber::new(0);

/// What an activity row records. The string is stored in history and matched
/// by the UI (`ui/src/lib/activity.ts`), so changing one is a breaking change.
/// Older history may hold `"relay"`, from before pool swaps were split into
/// [`Self::RelayOut`] and [`Self::RelayIn`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    Book,
    BookAuth,
    BuyClaim,
    CashIn,
    CashOut,
    Convert,
    CreditLine,
    CycleNet,
    Deposit,
    Disown,
    Forgive,
    Fulfill,
    Invoice,
    PathDraw,
    PathPay,
    PleaseBook,
    /// Taker sells tokens into a pool.
    RelayIn,
    /// Taker draws Tally and receives tokens from a pool.
    RelayOut,
    ReqCancel,
    RmBookAuth,
    RmCreditLine,
    SellClaim,
    Take,
}

impl ActivityKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::BookAuth => "book_auth",
            Self::BuyClaim => "buy_claim",
            Self::CashIn => "cash_in",
            Self::CashOut => "cash_out",
            Self::Convert => "convert",
            Self::CreditLine => "credit_line",
            Self::CycleNet => "cycle_net",
            Self::Deposit => "deposit",
            Self::Disown => "disown",
            Self::Forgive => "forgive",
            Self::Fulfill => "fulfill",
            Self::Invoice => "invoice",
            Self::PathDraw => "path_draw",
            Self::PathPay => "path_pay",
            Self::PleaseBook => "please_book",
            Self::RelayIn => "relay_in",
            Self::RelayOut => "relay_out",
            Self::ReqCancel => "req_cancel",
            Self::RmBookAuth => "rm_book_auth",
            Self::RmCreditLine => "rm_credit_line",
            Self::SellClaim => "sell_claim",
            Self::Take => "take",
        }
    }
}

/// Returns what is left after `amount`, or panics with `over`.
pub(crate) fn spend_budget(remaining: Quantity, amount: Quantity, over: &str) -> Quantity {
    assert!(amount.value <= remaining.value, "{over}");
    Quantity::new(remaining.value - amount.value)
}

/// Abort unless `who` is a live chain account (not the reserved 0).
pub fn assert_account_exists(who: AccountNumber) {
    assert!(Accounts::call().exists(who), "account {who} does not exist");
}

/// Live specific row, else live global. Panics with `missing` if neither is live.
pub(crate) fn live_specific_or_global<T>(
    specific: Option<T>,
    global: Option<T>,
    is_live: impl Fn(&T) -> bool,
    missing: &str,
) -> T {
    if let Some(row) = specific {
        if is_live(&row) {
            return row;
        }
    }
    if let Some(row) = global {
        if is_live(&row) {
            return row;
        }
    }
    panic!("{missing}");
}

/// Time of the current block.
pub(crate) fn now() -> TimePointSec {
    psibase::services::transact::Wrapper::call()
        .currentBlock()
        .time
        .seconds()
}

/// Live at `now`: `expires_at` of 0 never expires, and the expiry second
/// itself is still live.
pub fn live_at(expires_at: TimePointSec, now: i64) -> bool {
    expires_at.seconds == 0 || now <= expires_at.seconds
}

/// [`live_at`] the current block. A row that never expires skips the
/// block-time call.
pub(crate) fn expires_live(expires_at: TimePointSec) -> bool {
    expires_at.seconds == 0 || live_at(expires_at, now().seconds)
}

/// `out = (in - fee_fixed) * rate / RATE_SCALE`.
pub(crate) fn apply_rate(amount_in: Quantity, fee_fixed: Quantity, rate: u64) -> Quantity {
    crate::math::try_apply_rate(amount_in.value, fee_fixed.value, rate)
        .map(Quantity::new)
        .unwrap_or_else(|| {
            assert!(
                fee_fixed.value < amount_in.value,
                "fixed fee consumes entire amount"
            );
            panic!("rate conversion failed")
        })
}

pub(super) fn checked_pool_fee(fee_ppm: u32) -> u32 {
    assert!(fee_ppm < PPM_SCALE, "pool fee must be under 100%");
    fee_ppm
}

/// Same-asset hop fee (Stripe-style): percent of gross, then fixed.
pub(crate) fn apply_hop_fee(amount_in: Quantity, fee_fixed: Quantity, fee_ppm: u32) -> Quantity {
    assert!(fee_ppm < PPM_SCALE, "hop fee must be under 100%");
    apply_spread(amount_in, fee_fixed, fee_ppm as i32)
}

/// Claim-sale spread: `out = in * (1 - spread_ppm) - fee_fixed`.
pub(crate) fn apply_spread(amount_in: Quantity, fee_fixed: Quantity, spread_ppm: i32) -> Quantity {
    crate::math::try_apply_spread(amount_in.value, fee_fixed.value, spread_ppm)
        .map(Quantity::new)
        .unwrap_or_else(|| {
            let scale = PPM_SCALE as i64;
            assert!(
                (spread_ppm as i64) > -scale && (spread_ppm as i64) < scale,
                "spread must be between -100% and 100%"
            );
            panic!("spread reduced amount to zero")
        })
}

/// Smallest `in` such that [`apply_hop_fee`] ≥ `amount_out`.
pub(crate) fn invert_hop_fee(amount_out: Quantity, fee_fixed: Quantity, fee_ppm: u32) -> Quantity {
    crate::math::try_invert_hop_fee(amount_out.value, fee_fixed.value, fee_ppm)
        .map(Quantity::new)
        .unwrap_or_else(|| {
            assert!(amount_out.value > 0, "invert hop output must be positive");
            assert!(fee_ppm < PPM_SCALE, "hop fee must be under 100%");
            panic!("invert hop overflow")
        })
}

/// Tokens sub-account on Tally for one cashier + token.
///
/// Tokens already keys balances by `token_id`; the string names the
/// poster so cashiers do not share Tally's primary balance.
pub fn cash_sub(poster: AccountNumber, token_id: u32) -> String {
    format!("{poster}/{token_id}")
}

/// Tokens sub-account for one owner's pool. The pair is the Tally asset and the token,
/// so two IOUs do not share a balance.
pub fn relay_sub(owner: AccountNumber, asset_id: u16, token_id: u32) -> String {
    format!("{owner}/{asset_id}/{token_id}")
}

/// Emit history once for each party as `account`.
///
/// The caller passes `actor`. A `path_draw` is not "you" from `actor` alone.
///
/// `party_a` and `party_b` are the two accounts that get a row. They are not
/// a claim direction: callers pass them in whatever order reads naturally
/// (debtor first for a book-auth, the actor first for a take), and the order
/// only decides which row is written first. Both rows carry the same actor,
/// kind, amount and memo.
///
/// `amount` / `netted` are stored as human decimals. `netted` uses
/// `other_asset_id` when that amount is a different asset, as on a path hop.
/// The same account on both sides is one row.
pub fn emit_pair_activity(
    actor: AccountNumber,
    party_a: AccountNumber,
    party_b: AccountNumber,
    asset_id: u16,
    kind: ActivityKind,
    amount: Quantity,
    netted: Quantity,
    other_asset_id: u16,
    request_id: u32,
    memo: &str,
) {
    let asset_precision = Asset::get_assert(asset_id).precision;
    let other_asset_precision = if asset_id == other_asset_id {
        asset_precision
    } else {
        Asset::get_assert(other_asset_id).precision
    };
    let amount = Decimal::new(amount, asset_precision);
    let netted = Decimal::new(netted, other_asset_precision);
    // A return to the sender names one account twice. The second order is
    // the same row, so a sum of those payments would count one payment twice.
    let write = |account: AccountNumber, counterparty: AccountNumber| {
        crate::Wrapper::emit().history().activity(
            account,
            counterparty,
            asset_id,
            kind.as_str().to_string(),
            amount.to_string(),
            netted.to_string(),
            other_asset_id,
            actor,
            request_id,
            memo.to_string(),
        );
    };
    write(party_a, party_b);
    if party_a != party_b {
        write(party_b, party_a);
    }
}

/// Emit one history row, on `account` alone.
///
/// [`emit_pair_activity`] gives both parties a row. This is for an event the
/// two sides are told about differently: a token buy routed through the
/// network names the buyer to the pool's owner, and nobody to the buyer.
pub fn emit_activity_row(
    actor: AccountNumber,
    account: AccountNumber,
    counterparty: AccountNumber,
    asset_id: u16,
    kind: ActivityKind,
    amount: Quantity,
    memo: &str,
) {
    let precision = Asset::get_assert(asset_id).precision;
    crate::Wrapper::emit().history().activity(
        account,
        counterparty,
        asset_id,
        kind.as_str().to_string(),
        Decimal::new(amount, precision).to_string(),
        Decimal::new(Quantity::new(0), precision).to_string(),
        asset_id,
        actor,
        0,
        memo.to_string(),
    );
}

/// One path hop. `payer` started the path. Memo is the hop debtor.
pub(crate) fn emit_path_draw(
    payer: AccountNumber,
    creditor: AccountNumber,
    counterparty: AccountNumber,
    asset_id: u16,
    amount: Quantity,
    netted: Quantity,
) {
    emit_pair_activity(
        payer,
        creditor,
        counterparty,
        asset_id,
        ActivityKind::PathDraw,
        amount,
        netted,
        asset_id,
        0,
        &counterparty.to_string(),
    );
}
