//! Where the exchange's funds are in the token ledger (`tokens2`).
//!
//! Two kinds of escrow, both held by the exchange as trustee:
//! - `exchange.<user>.16`: a user's TRADING BALANCE. The user deposits into
//!   it and withdraws from it with their own `tokens2.transfer`; every
//!   action of the exchange spends from it and pays into it, and nothing
//!   the exchange pays goes anywhere else.
//! - `exchange.exchange.17.<market>`: the funds one BOOK has committed
//!   (relay reserves, resting orders, collateral, lending cash, stop
//!   principal and unclaimed proceeds), one escrow per market and token,
//!   tagged with the market's number. Only the exchange moves it.
use psibase::services::tokens2::{Address, AUTO_DEPOSIT, KEEP_ZERO, ONE_WAY, PARTIAL};
use psibase::AccountNumber;

/// The escrow type of a user's trading balance.
pub const KIND_FUNDS: u8 = 16;
/// The escrow type of a book's committed funds.
pub const KIND_BOOK: u8 = 17;

/// A trading balance takes its owner's deposits, may be drawn on in part,
/// lets its owner withdraw (it is not one-way), and stays when empty.
pub const FUNDS_SETTINGS: u8 = AUTO_DEPOSIT | KEEP_ZERO | PARTIAL;
/// A book's funds are added and moved by the exchange alone, in part, and
/// the escrow stays when empty. (An escrow opened without an offer moves
/// only whole, the trustee included: hence an offer for this type too.)
pub const BOOK_SETTINGS: u8 = ONE_WAY | KEEP_ZERO | PARTIAL;

/// `exchange.<user>.16`.
pub fn funds_of(user: AccountNumber) -> Address {
    Address::held(crate::SERVICE, user, KIND_FUNDS)
}

/// `exchange.exchange.17.<market as 32 hex digits>`.
pub fn book_of(market: u64) -> Address {
    Address {
        trustee: crate::SERVICE,
        beneficiary: crate::SERVICE,
        kind: KIND_BOOK,
        tag: format!("{:032x}", market as u128),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_the_designed_bits_and_a_books_tag_is_its_number() {
        assert_eq!((FUNDS_SETTINGS, BOOK_SETTINGS), (26, 25));
        assert_eq!(book_of(1).tag, "00000000000000000000000000000001");
        assert_eq!(book_of(u64::MAX).tag, "0000000000000000ffffffffffffffff");
        assert_eq!(book_of(7).tag.len(), 32);
        let funds = funds_of(psibase::account!("alice"));
        assert_eq!((funds.kind, funds.tag.as_str()), (16, ""));
        assert_eq!(funds.trustee, crate::SERVICE);
    }
    #[test]
    fn the_shared_crate_knows_the_events_numbers() {
        for (name, number) in exchange_core::events::NUMBERS {
            assert_eq!(psibase::MethodNumber::from(name).value, number, "{name}");
        }
    }
}
