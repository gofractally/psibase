use psibase::{services::token_types::Quantity, AccountNumber, TimePointSec};

use super::{assert_account_exists, expires_live, Connection, Row};
use crate::tables::tables::{Asset, BookAuth};

impl BookAuth {
    pub fn get(debtor: AccountNumber, creditor: AccountNumber, asset_id: u16) -> Option<Self> {
        Self::by_pk(&(debtor, creditor, asset_id))
    }

    pub fn get_assert(debtor: AccountNumber, creditor: AccountNumber, asset_id: u16) -> Self {
        Self::get(debtor, creditor, asset_id).unwrap_or_else(|| {
            panic!("book-auth not found: debtor={debtor}, creditor={creditor}, asset_id={asset_id}")
        })
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    /// Debtor (sender) posts/replaces a budget for `creditor` to `book`.
    pub fn upsert(
        debtor: AccountNumber,
        creditor: AccountNumber,
        asset_id: u16,
        remaining: Quantity,
        expires_at: TimePointSec,
    ) {
        assert!(debtor != creditor, "cannot book-auth self");
        assert_account_exists(creditor);
        Asset::get_assert(asset_id);
        assert!(remaining.value > 0, "book-auth remaining must be positive");
        Self {
            debtor,
            creditor,
            asset_id,
            remaining,
            expires_at,
        }
        .save();
    }

    /// Creditor books `amount` onto this debtor. Spends remaining (kept at 0
    /// so the debtor can top up). Returns auto-netted amount from the deposit.
    pub fn book(mut self, amount: Quantity) -> Quantity {
        assert!(amount.value > 0, "book amount must be positive");
        assert!(self.is_live(), "book-auth expired");
        assert!(
            amount.value <= self.remaining.value,
            "book amount exceeds remaining"
        );
        self.remaining = (self.remaining.value - amount.value).into();
        self.save();
        Connection::get_live(self.creditor, self.debtor, self.asset_id).deposit(amount)
    }
}
