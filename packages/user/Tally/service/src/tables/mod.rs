mod asset;
mod book_auth;
mod cash_quote;
mod claim_offer;
mod connection;
mod forward_offer;
mod fx_offer;
mod group;
mod group_debt;
mod group_invite;
mod helpers;
mod init;
mod invite;
mod pair;
mod path;
mod pay_auth;
mod pay_request;
mod tally_relay;
mod token_relay;
mod vault;

use psibase::{Table, TableRecord};

pub use connection::Connection;
pub(crate) use helpers::{
    apply_hop_fee, apply_rate, apply_spread, emit_path_draw, expires_live, invert_hop_fee,
    live_specific_or_global, now,
};
pub use helpers::{
    assert_account_exists, emit_activity_row, emit_pair_activity, live_at,
    ActivityKind, GLOBAL,
};
pub(crate) use path::draw_payment_leg;
pub use path::{draw_path, last_hop_debtor, path_required_send, run_path, run_sell_path};
#[cfg(test)]
pub(crate) use path::{peek_required_send, price_test_hops};
pub use vault::{pay_from_vault, vault_balance};

// Fracpack requires a payload for each variant. These action enums carry only a tag.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum ClaimSide {
    Buy(()),
    Sell(()),
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum FxSide {
    Buy(()),
    Sell(()),
}

/// A rebook follows the existing claim; an order selects a specific posted side.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum FxExecution {
    RebookOnly(()),
    TakeOrder(FxSide),
}

/// Unsigned limit on the taker's net change in the destination asset.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum FxBound {
    MinReceive(psibase::services::token_types::Quantity),
    MaxDebt(psibase::services::token_types::Quantity),
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum CashDirection {
    In(()),
    Out(()),
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack, psio::PsszView, psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum RequestKind {
    Invoice(()),
    PleaseBook(()),
}

/// A reference is unique only among a poster's open requests.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszView,
    psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct InvoiceRef {
    pub poster: psibase::AccountNumber,
    pub ref_id: u64,
}

/// Use Id for an existing invoice, Ref for atomic creation and payment.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszView,
    psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum InvoiceId {
    Id(u32),
    Ref(InvoiceRef),
}

impl InvoiceId {
    pub(crate) fn resolve(self) -> u32 {
        match self {
            Self::Id(id) => {
                assert!(id != 0, "request id must not be zero");
                id
            }
            Self::Ref(r) => tables::PayRequest::get_by_ref_assert(r.poster, r.ref_id).id,
        }
    }
}

/// Payer-supplied expectations, independent of the sealed route.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszView,
    psio::JsonText,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct PaymentRequirements {
    pub payee: psibase::AccountNumber,
    pub from_asset: u16,
    pub to_asset: u16,
    pub first_hop: Option<psibase::AccountNumber>,
    /// The first draw must only reduce an existing claim of the payer.
    pub unwind_only: bool,
}

#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::{
        services::token_types::{Precision, Quantity},
        AccountNumber, Memo, TimePointSec,
    };
    use serde::{Deserialize, Serialize};

    pub use crate::math::{PPM_SCALE, RATE_SCALE};

    #[table(name = "InitTable", index = 0)]
    #[derive(Serialize, Deserialize, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Debug)]
    pub struct InitRow {
        /// Next primary key for [`Asset`] rows (u16 space).
        pub next_asset_id: u16,
        /// Next primary key for [`PayRequest`] rows.
        pub next_request_id: u32,
        /// Next primary key for [`PayAuth`] rows.
        pub next_pay_auth_id: u32,
    }

    impl InitRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// Registered currency / asset. Compact `id` is used everywhere else;
    /// `symbol` is the human/name identity.
    #[table(name = "AssetTable", index = 4)]
    #[derive(psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug, Clone)]
    pub struct Asset {
        #[primary_key]
        pub id: u16,
        pub symbol: AccountNumber,
        pub precision: Precision,
        /// Human-readable description (max 80 bytes).
        pub description: Memo,
    }

    impl Asset {
        #[secondary_key(1)]
        fn by_symbol(&self) -> AccountNumber {
            self.symbol
        }
    }

    /// Independent permissions for one account and currency. Counterparty 0
    /// sets the defaults; a specific row may override either without the other.
    #[table(name = "RoutingPolicyTab", index = 1)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize, Debug)]
    pub struct RoutingPolicy {
        pub account: AccountNumber,
        pub counterparty: AccountNumber,
        pub asset_id: u16,
        pub forwarding: Option<ForwardOffer>,
        /// None inherits the currency default, which is off if not set.
        pub netting: Option<bool>,
    }

    impl RoutingPolicy {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
            (self.account, self.counterparty, self.asset_id)
        }
    }

    /// Terms for sitting in the middle of `path_pay`. Expiry and fees
    /// apply only to forwarding, never to circular settlement.
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize, Debug)]
    pub struct ForwardOffer {
        pub fee_fixed: Quantity,
        /// ppm (`10_000` = 1%); must be `< PPM_SCALE`.
        pub fee_ppm: u32,
        /// Absolute expiry (`seconds == 0` → never).
        pub expires_at: TimePointSec,
        /// If false, poster must already know the next hop (lined them in any
        /// asset, even at 0). A hop that only unwinds a reverse claim does
        /// not need that. If true, anyone who lined the poster can become
        /// their creditor.
        pub allow_unknown: bool,
    }

    /// Standing claim offer. `side` is [`Self::BUY`] (poster will buy via
    /// `sell_claim`) or [`Self::SELL`] (poster will sell via `buy_claim`).
    /// `debtor = 0` is global. Residual and debtor-line checks run at take
    /// time, not at post.
    #[table(name = "ClaimOfferTab", index = 5)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug)]
    pub struct ClaimOffer {
        pub poster: AccountNumber,
        /// Underlying debtor, or [`Self::GLOBAL`].
        pub debtor: AccountNumber,
        pub asset_id: u16,
        /// [`Self::BUY`] or [`Self::SELL`].
        pub side: u8,

        pub fee_fixed: Quantity,
        /// ppm (`10_000` = 1%). Buy: positive haircuts the seller, negative
        /// is a premium the buyer pays. Sell: positive is the seller's
        /// profit, negative is a discount. `|fee_ppm| < PPM_SCALE`.
        pub fee_ppm: i32,
        /// Face still available. 0 means spent; the row stays so it can be topped up.
        pub remaining: Quantity,
        /// Absolute expiry (`seconds == 0` → never).
        pub expires_at: TimePointSec,
    }

    impl ClaimOffer {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u16, u8) {
            (self.poster, self.debtor, self.asset_id, self.side)
        }
    }

    /// Invoice (`INVOICE`): poster is the payee; last hop must be the poster.
    /// `counterparty` is who was billed (`0` = anyone). Anyone with a path
    /// to the poster may fulfill. Does **not** shrink an existing debt to
    /// the poster.
    ///
    /// Please-book (`PLEASE_BOOK`): poster asked the counterparty (creditor)
    /// to `deposit` them — off-graph value received. Only the creditor can
    /// fulfill; the poster cannot clear their own debt.
    #[table(name = "RequestTab", index = 6)]
    #[derive(
        Default, Clone, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug,
    )]
    pub struct PayRequest {
        pub id: u32,
        /// [`Self::INVOICE`] or [`Self::PLEASE_BOOK`].
        pub kind: u8,
        pub poster: AccountNumber,
        pub counterparty: AccountNumber,
        pub asset_id: u16,
        pub amount: Quantity,
        pub remaining: Quantity,
        pub memo: Memo,
        pub expires_at: TimePointSec,
        pub created_at: TimePointSec,
        /// Invoice only: invoke `on_inv_paid` on `poster` when a payment is applied.
        pub notify: bool,
        /// Invoice only: if non-zero, every payment leg must arrive directly from this account.
        pub settle_via: AccountNumber,
        /// Optional poster-scoped reference id (`0` = none) for lookup without knowing `id`.
        pub ref_id: u64,
    }

    impl PayRequest {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }

        /// Requests an account posted, for listing without a scan.
        #[secondary_key(1)]
        fn by_poster(&self) -> (AccountNumber, u32) {
            (self.poster, self.id)
        }

        /// Requests that name an account, for listing without a scan.
        #[secondary_key(2)]
        fn by_counterparty(&self) -> (AccountNumber, u32) {
            (self.counterparty, self.id)
        }

        /// Open requests keyed by poster-chosen `ref_id` (`0` = none).
        #[secondary_key(3)]
        fn by_ref(&self) -> (AccountNumber, u64, u32) {
            (self.poster, self.ref_id, self.id)
        }
    }

    /// Standing from→to quote posted by `poster`, for one debt direction.
    ///
    /// `poster_is_creditor` selects the book it applies to. The other
    /// direction is a second row. RebookOnly loads only the row that matches
    /// the leftover from-asset debt. The poster's fee is added when they are
    /// owed that asset and subtracted when they owe it.
    ///
    /// `path_pay` uses only the creditor-side row (`poster_is_creditor`).
    /// It sizes the next hop with the fee subtracted. It does not rebook:
    /// the payer still owes the middle man the full from-asset.
    ///
    /// `rebook_only` narrows a creditor-side row to settling debt the taker
    /// already owes the poster. A take can never exceed that debt, so it never
    /// opens a new trade, and path pay ignores the row. It has no effect on a
    /// debtor-side row, which only ever rebooks.
    #[table(name = "FxOfferTab", index = 3)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug)]
    pub struct FxOffer {
        /// Who posted the from→to offer.
        pub poster: AccountNumber,
        pub from_asset: u16,
        pub to_asset: u16,
        /// True when this quote applies to debt the poster is owed.
        pub poster_is_creditor: bool,

        /// Flat fee in **from_asset**. On a rebook it is added when
        /// `poster_is_creditor` and subtracted otherwise. Path subtracts it.
        pub fee_fixed: Quantity,
        /// Convert: `to = (amount ± fee_fixed) * fx_rate / RATE_SCALE`.
        /// Path: `to = (amount - fee_fixed) * fx_rate / RATE_SCALE`.
        pub fx_rate: u64,
        /// From-asset still accepted. Rebooks, trades and path FX spend it.
        /// The last unit deletes the row. An empty offer is not a trade.
        pub remaining: Quantity,
        /// Absolute expiry (`seconds == 0` → never). Prefer short TTL for FX.
        pub expires_at: TimePointSec,
        /// Creditor side only: settle existing debt, never open a new trade
        /// and never price a path payment.
        pub rebook_only: bool,
    }

    impl FxOffer {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u16, u16, bool) {
            (
                self.poster,
                self.from_asset,
                self.to_asset,
                self.poster_is_creditor,
            )
        }
    }

    /// One direction of a [`Pair`]: the creditor's facility to the debtor.
    ///
    /// `limit` is a stable cap on what the debtor may owe. A draw of `amount`
    /// requires `owed + amount <= limit`. When `deplete_on_debit`, `remaining`
    /// shrinks on a new draw or claim take (unwinding a reverse claim does
    /// not; repayment does not restore it). A revolving line ignores `remaining`
    /// but preserves any budget set when it was depleting.
    ///
    /// A zero limit is still a line: it is consent to be a known counterparty.
    #[derive(
        Default, Clone, Copy, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug,
    )]
    pub struct Line {
        pub limit: Quantity,
        pub deplete_on_debit: bool,
        /// Tracks `limit` until depletion is first enabled, then can only decrease.
        pub remaining: Quantity,
        /// Stays true even if a limit cut makes `remaining == limit` again.
        pub budget_started: bool,
    }

    /// Everything between two accounts in one asset: the net balance and each
    /// side's credit line. `low` is the account with the smaller account
    /// number, so a pair has exactly one row.
    ///
    /// `balance` is signed. Positive means `high` owes `low`; negative means
    /// `low` owes `high`. Only one direction can be owed at a time, so every
    /// write nets: a claim that meets a reverse claim cancels it first.
    ///
    /// A row with no balance and no line is deleted.
    #[table(name = "PairTable", index = 2)]
    #[derive(
        Default, Clone, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug,
    )]
    pub struct Pair {
        pub low: AccountNumber,
        pub high: AccountNumber,
        pub asset_id: u16,
        /// `> 0`: `high` owes `low`. `< 0`: `low` owes `high`.
        pub balance: i64,
        /// `low`'s facility to `high` (`low` is the creditor).
        pub low_line: Option<Line>,
        /// `high`'s facility to `low` (`high` is the creditor).
        pub high_line: Option<Line>,
    }

    impl Pair {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
            (self.low, self.high, self.asset_id)
        }

        #[secondary_key(1)]
        fn by_high(&self) -> (AccountNumber, AccountNumber, u16) {
            (self.high, self.low, self.asset_id)
        }
    }

    /// Maker quote: Tally asset ↔ Tokens `token_id`. Poster is the cashier.
    ///
    /// `is_out`: taker draws Tally on the poster and receives tokens.
    /// Otherwise taker sends tokens; poster is deposited (repay or a new
    /// claim on the poster).
    ///
    /// `to = (from − fee_fixed) * fx_rate / RATE_SCALE`. Out `from` is Tally;
    /// in `from` is tokens.
    #[table(name = "CashQuoteTab", index = 7)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug)]
    pub struct CashQuote {
        pub poster: AccountNumber,
        pub asset_id: u16,
        pub token_id: u32,
        /// True: Tally → tokens (`cash_out`). False: tokens → Tally (`cash_in`).
        pub is_out: bool,
        pub fee_fixed: Quantity,
        pub fx_rate: u64,
        /// Taker input still available: Tally units when `is_out`, token units
        /// otherwise. 0 means spent; the row stays so it can be topped up.
        pub remaining: Quantity,
        pub expires_at: TimePointSec,
    }

    impl CashQuote {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u16, u32, bool) {
            (self.poster, self.asset_id, self.token_id, self.is_out)
        }
    }

    /// Invite created through Tally: the first accept extends a credit line to
    /// that claimee (skipped if a line already exists), books the deposit if
    /// there is one, and records `claimed_by`.
    #[table(name = "TallyInviteTable", index = 8)]
    #[derive(Default, Clone, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize, Debug)]
    pub struct TallyInvite {
        #[primary_key]
        pub id: u32,
        pub inviter: AccountNumber,
        pub asset_id: u16,
        pub limit: Quantity,
        pub deplete_on_debit: bool,
        pub created_at: TimePointSec,
        /// Set on the first successful claim; `None` until then.
        pub claimed_by: Option<AccountNumber>,
        /// What the inviter will owe the claimee, in `asset_id`, booked at the
        /// claim. `None` (rows from before this field) or zero means none.
        pub deposit: Option<Quantity>,
    }

    impl TallyInvite {
        #[secondary_key(1)]
        fn by_inviter(&self) -> (AccountNumber, u32) {
            (self.inviter, self.id)
        }
    }

    /// Standing book-auth: `debtor` lets `creditor` `book` deposits onto them
    /// in `asset_id`, spending [`Self::remaining`]. Dual of a credit line
    /// (who may *write* that I owe them, not who may *draw*).
    #[table(name = "BookAuthTab", index = 9)]
    #[derive(
        Default, Clone, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug,
    )]
    pub struct BookAuth {
        pub debtor: AccountNumber,
        pub creditor: AccountNumber,
        pub asset_id: u16,
        /// Live budget the creditor may still book. 0 means spent; row stays so it can be topped up.
        pub remaining: Quantity,
        /// Absolute expiry (`seconds == 0` → never).
        pub expires_at: TimePointSec,
    }

    impl BookAuth {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
            (self.debtor, self.creditor, self.asset_id)
        }

        /// Grants an account received, for listing without a scan. The
        /// primary key already lists the grants an account made.
        #[secondary_key(1)]
        fn by_creditor(&self) -> (AccountNumber, AccountNumber, u16) {
            (self.creditor, self.debtor, self.asset_id)
        }
    }

    /// Repeating path payment. The payer signs once. A later `run` draws
    /// the payer and delivers `amount` to the payee. One row is one series.
    #[table(name = "PayAuthTab", index = 10)]
    #[derive(
        Default, Clone, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug,
    )]
    pub struct PayAuth {
        #[primary_key]
        pub id: u32,
        /// Drawn on each paid period. `get_sender()` at create.
        pub payer: AccountNumber,
        /// Receives `amount`. Last hop of a run.
        pub payee: AccountNumber,
        /// Asset the payee receives. Every hop must use it.
        pub asset_id: u16,
        /// Delivered to the payee for one period.
        pub amount: Quantity,
        /// Most the payer will be drawn for one period, same asset. At least `amount`.
        pub max_spend: Quantity,
        /// Length of one period. Greater than 0.
        pub period_seconds: u32,
        /// Start of the oldest period that has not been paid.
        pub next_due: TimePointSec,
        /// A period may be paid only when its start is before this. 0 means no scheduled end.
        pub ends_at: TimePointSec,
    }

    impl PayAuth {
        /// Series an account pays, for listing without a scan.
        #[secondary_key(1)]
        fn by_payer(&self) -> (AccountNumber, u32) {
            (self.payer, self.id)
        }

        /// Series an account is paid by, for listing without a scan.
        #[secondary_key(2)]
        fn by_payee(&self) -> (AccountNumber, u32) {
            (self.payee, self.id)
        }
    }

    /// Constant-product curve between two Tally assets, posted by `owner`.
    ///
    /// Both reserves are virtual reserves. A path that changes asset on
    /// `owner` uses this curve instead of a [`FxOffer`] for the pair.
    /// One row prices both directions. `asset_lo` is the lower asset id.
    #[table(name = "TallyRelayTable", index = 11)]
    #[derive(
        Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug, Clone,
    )]
    pub struct TallyRelay {
        pub owner: AccountNumber,
        pub asset_lo: u16,
        pub asset_hi: u16,
        pub reserve_lo: Quantity,
        pub reserve_hi: Quantity,
        /// Input fee in either direction, in parts per million.
        pub fee_ppm: u32,
    }

    impl TallyRelay {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u16, u16) {
            (self.owner, self.asset_lo, self.asset_hi)
        }
    }

    /// A signed allocation of tokens to one pool in [`crate::service::tok_split_in`].
    /// All the legs use the same asset and token.
    #[derive(Clone, Copy, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct TokenSellLeg {
        pub owner: AccountNumber,
        pub tokens: Quantity,
    }

    /// Constant-product curve between one Tally asset and one token.
    ///
    /// `reserve_tally` is virtual. The owner funds the token reserve in
    /// `{owner}/{asset_id}/{token_id}` and receives its balance on close.
    /// Each owner can post one pool per pair.
    #[table(name = "TokenRelayTable", index = 12)]
    #[derive(
        Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, SimpleObject, Serialize, Deserialize, Debug, Clone,
    )]
    pub struct TokenRelay {
        pub owner: AccountNumber,
        pub asset_id: u16,
        pub token_id: u32,
        pub reserve_tally: Quantity,
        pub reserve_tag: u64,
        /// Input fee in either direction, in parts per million.
        pub fee_ppm: u32,
    }

    impl TokenRelay {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u16, u32) {
            (self.owner, self.asset_id, self.token_id)
        }
    }

    /// A token `owner` has put in their cash vault, so the vault can be
    /// listed. The Tokens service owns the balances and the platform only lets
    /// a service read its own tables, so Tally keeps this index itself and asks
    /// for each balance by action.
    #[table(name = "VaultTokenTab", index = 14)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize, Debug, Clone)]
    pub struct VaultToken {
        pub owner: AccountNumber,
        pub token_id: u32,
    }

    impl VaultToken {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.owner, self.token_id)
        }
    }

    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupExpense {
        pub author: AccountNumber,
        pub payer: AccountNumber,
        pub memo: Memo,
        pub asset_id: u16,
        /// Raw amounts aligned with the immutable member list.
        pub shares: Vec<Quantity>,
    }

    #[table(name = "ExpenseGroupTable", index = 15)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct ExpenseGroup {
        #[primary_key]
        pub id: u32,
        pub name: Memo,
        pub owner: AccountNumber,
        pub members: Vec<AccountNumber>,
        pub revision: u32,
        pub expenses: Vec<GroupExpense>,
        /// Retained for deployed rows: unanimous legacy sheets stay read-only.
        pub approvals: Vec<AccountNumber>,
        pub cancelled: bool,
        pub invoice_ids: Vec<u32>,
    }

    #[table(name = "GroupMemberTable", index = 16)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupMember {
        pub account: AccountNumber,
        pub group_id: u32,
    }

    impl GroupMember {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.group_id)
        }
    }

    #[table(name = "GroupInvoiceTable", index = 17)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupInvoice {
        #[primary_key]
        pub invoice_id: u32,
        pub group_id: u32,
    }

    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupTransfer {
        pub debtor: AccountNumber,
        pub creditor: AccountNumber,
        pub asset_id: u16,
        pub amount: u64,
    }

    #[table(name = "GroupPaymentsTable", index = 18)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupPayments {
        #[primary_key]
        pub group_id: u32,
        pub transfers: Vec<GroupTransfer>,
    }

    /// Outstanding subset of a pair balance, not the cumulative payments on a sheet.
    #[table(name = "GroupDebtTable", index = 19)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupDebt {
        pub group_id: u32,
        pub asset_id: u16,
        pub debtor: AccountNumber,
        pub creditor: AccountNumber,
        pub amount: u64,
    }

    impl GroupDebt {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u16, u32) {
            (self.debtor, self.creditor, self.asset_id, self.group_id)
        }

        #[secondary_key(1)]
        fn by_group(&self) -> (u32, u16, AccountNumber, AccountNumber) {
            (self.group_id, self.asset_id, self.debtor, self.creditor)
        }
    }

    /// Seat indices stay stable through revocation, replacement and acceptance.
    #[table(name = "GroupSeatTable", index = 20)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupSeat {
        pub group_id: u32,
        pub index: u32,
        pub label: Memo,
        pub invite_id: Option<u32>,
    }

    impl GroupSeat {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.group_id, self.index)
        }
    }

    #[table(name = "GroupLinkTable", index = 21)]
    #[derive(Clone, Debug, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize)]
    pub struct GroupLink {
        #[primary_key]
        pub invite_id: u32,
        pub group_id: u32,
        pub index: u32,
    }

    /// Service key for sealed routes and settlement proposals. The key is
    /// objective state and arrives as an action argument. The seal keeps
    /// details out of the UI and plugin, not from services, validators or
    /// people reading chain history. `deploy.sh` sets it when none exists.
    #[table(name = "RouteKeyTable", index = 13)]
    #[derive(Default, psio::ToPsszSchema, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::JsonText, Serialize, Deserialize, Debug, Clone)]
    pub struct RouteKey {
        #[primary_key]
        pub key: u8,
        pub epoch: u64,
        pub secret: Vec<u8>,
    }
}

pub use tables::*;

/// A row of one of the service's tables. Every table reads by primary key,
/// saves and erases the same way, so its file only holds its own rules.
pub(crate) trait Row: TableRecord + Sized {
    /// The table the row is stored in.
    type Table: Table<Self>;

    /// The row with primary key `key`.
    fn by_pk(key: &Self::PrimaryKey) -> Option<Self> {
        Self::Table::read().get_index_pk().get(key)
    }

    /// Insert or replace this row.
    fn save(&self) {
        Self::Table::read_write().put(self).unwrap();
    }

    /// Delete this row. It is in hand, so a table with secondary keys does
    /// not read it back first, as `Table::erase` does.
    fn erase(&self) {
        Self::Table::read_write().remove(self);
    }
}

macro_rules! rows {
    ($($row:ident in $table:ident),* $(,)?) => {
        $(impl Row for $row {
            type Table = $table;
        })*
    };
}

rows! {
    Asset in AssetTable,
    BookAuth in BookAuthTab,
    CashQuote in CashQuoteTab,
    ClaimOffer in ClaimOfferTab,
    TallyInvite in TallyInviteTable,
    TallyRelay in TallyRelayTable,
    ExpenseGroup in ExpenseGroupTable,
    GroupMember in GroupMemberTable,
    GroupInvoice in GroupInvoiceTable,
    GroupPayments in GroupPaymentsTable,
    GroupDebt in GroupDebtTable,
    GroupSeat in GroupSeatTable,
    GroupLink in GroupLinkTable,
    FxOffer in FxOfferTab,
    InitRow in InitTable,
    Pair in PairTable,
    PayAuth in PayAuthTab,
    PayRequest in RequestTab,
    RoutingPolicy in RoutingPolicyTab,
    TokenRelay in TokenRelayTable,
}
