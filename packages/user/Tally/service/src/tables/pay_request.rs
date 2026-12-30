use super::RequestKind;
use psibase::{services::token_types::Quantity, AccountNumber, Memo, TimePointSec};

use super::{
    assert_account_exists, emit_pair_activity, expires_live, now, ActivityKind, Row, GLOBAL,
};
use crate::tables::tables::{Asset, InitRow, PayRequest, RequestTab};
use psibase::{ServiceWrapper, Table};

impl PayRequest {
    pub const INVOICE: u8 = 1;
    pub const PLEASE_BOOK: u8 = 2;

    fn persist_or_erase(&self) {
        if self.remaining.value == 0 {
            self.erase();
        } else {
            self.save();
        }
    }

    pub fn get(id: u32) -> Option<Self> {
        Self::by_pk(&id)
    }

    pub fn get_assert(id: u32) -> Self {
        Self::get(id).unwrap_or_else(|| panic!("request {id} not found"))
    }

    pub fn get_by_ref(poster: AccountNumber, ref_id: u64) -> Option<Self> {
        if ref_id == 0 {
            return None;
        }
        RequestTab::read()
            .get_index_by_ref()
            .range((poster, ref_id, 0)..=(poster, ref_id, u32::MAX))
            .next()
    }

    pub fn get_by_ref_assert(poster: AccountNumber, ref_id: u64) -> Self {
        assert!(ref_id != 0, "ref id must not be zero");
        Self::get_by_ref(poster, ref_id)
            .unwrap_or_else(|| panic!("request ref {ref_id} not found for {poster}"))
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    fn assert_live(&self) {
        assert!(self.remaining.value > 0, "request already fulfilled");
        assert!(self.is_live(), "request expired");
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create(
        actor: AccountNumber,
        kind: RequestKind,
        poster: AccountNumber,
        counterparty: AccountNumber,
        asset_id: u16,
        amount: Quantity,
        memo: Memo,
        expires_at: TimePointSec,
        notify: bool,
        settle_via: AccountNumber,
        ref_id: u64,
    ) -> u32 {
        let kind = match kind {
            RequestKind::Invoice(()) => Self::INVOICE,
            RequestKind::PleaseBook(()) => Self::PLEASE_BOOK,
        };
        assert!(poster != counterparty, "cannot request to self");
        if kind != Self::INVOICE {
            assert!(
                counterparty != AccountNumber::new(0),
                "request counterparty required"
            );
            assert!(!notify, "notify is only supported on invoices");
            assert!(
                settle_via == GLOBAL,
                "settle_via is only supported on invoices"
            );
        }
        if counterparty != AccountNumber::new(0) {
            assert_account_exists(counterparty);
        }
        if settle_via != GLOBAL {
            assert!(
                settle_via != poster,
                "invoice settle_via cannot be the poster"
            );
            assert_account_exists(settle_via);
        }
        if ref_id != 0 {
            if let Some(existing) = Self::get_by_ref(poster, ref_id) {
                assert!(!existing.is_live(), "request ref_id already open");
                existing.erase();
            }
        }
        assert!(amount.value > 0, "request amount must be positive");
        Asset::get_assert(asset_id);
        let id = InitRow::alloc_request_id();
        let row = Self {
            id,
            kind,
            poster,
            counterparty,
            asset_id,
            amount,
            remaining: amount,
            memo,
            expires_at,
            created_at: now(),
            notify,
            settle_via,
            ref_id,
        };
        row.save();
        let kind_s = if kind == Self::INVOICE {
            ActivityKind::Invoice
        } else {
            ActivityKind::PleaseBook
        };
        emit_pair_activity(
            actor,
            poster,
            counterparty,
            asset_id,
            kind_s,
            amount,
            0.into(),
            asset_id,
            id,
            &row.memo.to_string(),
        );
        id
    }

    pub fn cancel(id: u32, sender: AccountNumber) {
        let row = Self::get_assert(id);
        assert!(row.poster == sender, "only the poster can cancel a request");
        super::GroupInvoice::update(&row, None);
        row.cancel_open(sender);
    }

    pub(super) fn cancel_open(&self, sender: AccountNumber) {
        let row = self;
        assert!(row.remaining.value > 0, "request already fulfilled");
        emit_pair_activity(
            sender,
            row.poster,
            row.counterparty,
            row.asset_id,
            ActivityKind::ReqCancel,
            row.remaining,
            Quantity::new(0),
            row.asset_id,
            row.id,
            &row.memo.to_string(),
        );
        row.erase();
    }

    fn assert_settlement(&self, settlement_accounts: &[AccountNumber]) {
        if self.settle_via != GLOBAL {
            assert!(
                !settlement_accounts.is_empty()
                    && settlement_accounts
                        .iter()
                        .all(|&via| via == self.settle_via),
                "invoice settlement account mismatch"
            );
        }
    }

    /// Live remaining for an invoice path. Same checks as fulfill; no mutate.
    pub fn live_invoice_remaining(
        id: u32,
        last_hop: AccountNumber,
        last_asset: u16,
        settlement_accounts: &[AccountNumber],
    ) -> Quantity {
        let row = Self::get_assert(id);
        assert!(row.kind == Self::INVOICE, "request is not an invoice");
        row.assert_live();
        assert!(
            last_hop == row.poster,
            "invoice path must end at the payee (poster)"
        );
        assert!(
            last_asset == row.asset_id,
            "invoice last hop asset mismatch"
        );
        row.assert_settlement(settlement_accounts);
        row.remaining
    }

    /// After a successful path_pay: last hop must be the payee (poster).
    /// Signer is recorded as `payer` on the activity; any account with a
    /// path to the poster may fulfill (`counterparty` is who was billed).
    #[allow(clippy::too_many_arguments)]
    pub fn fulfill_invoice(
        id: u32,
        payer: AccountNumber,
        last_hop: AccountNumber,
        last_asset: u16,
        settlement_accounts: &[AccountNumber],
        delivered: Quantity,
        direct_credit: u64,
    ) {
        let mut row = Self::get_assert(id);
        assert!(row.kind == Self::INVOICE, "request is not an invoice");
        row.assert_live();
        assert!(
            last_hop == row.poster,
            "invoice path must end at the payee (poster)"
        );
        assert!(
            last_asset == row.asset_id,
            "invoice last hop asset mismatch"
        );
        row.assert_settlement(settlement_accounts);
        assert!(delivered.value > 0, "invoice fulfill delivered is zero");
        // The hops already booked `delivered`. Clipping just the fulfillment
        // would leave the ledger and the invoice history out of sync.
        row.remaining = super::helpers::spend_budget(
            row.remaining,
            delivered,
            "invoice payment exceeds remaining",
        );
        let group_id = super::GroupInvoice::update(&row, Some(delivered));
        if row.notify || row.remaining.value > 0 {
            row.save();
        }
        emit_pair_activity(
            payer,
            row.poster,
            payer,
            row.asset_id,
            ActivityKind::Fulfill,
            delivered,
            Quantity::new(0),
            row.asset_id,
            row.id,
            &row.memo.to_string(),
        );
        if let Some(group_id) = group_id {
            if payer == row.counterparty && direct_credit > 0 {
                assert!(direct_credit <= delivered.value, "credit exceeds payment");
                super::GroupDebt::record(group_id, row.asset_id, payer, row.poster, direct_credit);
            }
        }
        if row.notify {
            let total_paid = Quantity::new(row.amount.value - row.remaining.value);
            crate::hooks_wrapper::call_to(row.poster).on_inv_paid(
                row.id,
                row.asset_id,
                total_paid,
                row.amount,
                payer,
                (row.ref_id != 0).then_some(row.ref_id),
            );
        }
        if row.remaining.value == 0 {
            row.erase();
        }
    }

    /// Before deposit: creditor (sender) books the poster as depositor.
    pub fn fulfill_please_book(
        id: u32,
        creditor: AccountNumber,
        depositor: AccountNumber,
        asset_id: u16,
        amount: Quantity,
    ) -> String {
        let mut row = Self::get_assert(id);
        assert!(
            row.kind == Self::PLEASE_BOOK,
            "request is not a please-book"
        );
        row.assert_live();
        assert!(
            creditor == row.counterparty,
            "only the named creditor can book this request"
        );
        assert!(
            depositor == row.poster,
            "depositor must be the please-book poster"
        );
        assert!(asset_id == row.asset_id, "please-book asset mismatch");
        assert!(
            amount.value > 0 && amount.value <= row.remaining.value,
            "please-book amount exceeds remaining"
        );
        row.remaining = (row.remaining.value - amount.value).into();
        row.persist_or_erase();
        row.memo.to_string()
    }
}
