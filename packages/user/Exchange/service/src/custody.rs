//! Where the exchange's funds are in the token ledger (`tokens2`), and
//! which tokens it holds at all. The design, with its reasons, is
//! `DESIGN-TOKENS2.md` beside the package.
//!
//! Two addresses, both with the exchange as trustee:
//! - `{exchange, <user>, 16}`: a user's TRADING BALANCE. It opens under the
//!   exchange's standing offer for kind 16 by the user's own first deposit
//!   (or by the exchange's first payment of proceeds). The user deposits
//!   into it and withdraws from it with their own `tokens2.transfer`; every
//!   action of the exchange spends from it and pays into it, and nothing
//!   the exchange pays goes anywhere else.
//! - `{exchange, exchange, 17, <market>}`: the funds one BOOK has committed
//!   (relay reserves, resting orders, collateral, lending cash, stop
//!   principal and unclaimed proceeds), one address per market and token,
//!   tagged with the market's number. It is opened by the exchange's own
//!   first transfer, which states its terms; nothing is offered for kind 17.
//!   Only the exchange moves it.
use psibase::services::tokens2::{
    Address, TokenRow, BENEFICIARY_WITHDRAWS, KEEP_ZERO, PROXY_READ, PROXY_SET_UP, PROXY_TRANSFER, TOKEN_UNCANCELLABLE,
    TOKEN_UNFREEZABLE, TOKEN_UNRECALLABLE, TRUSTEE_WITHDRAWS,
};
use psibase::AccountNumber;

/// The kind of a user's trading balance.
pub const KIND_FUNDS: u8 = 16;
/// The kind of a book's committed funds.
pub const KIND_BOOK: u8 = 17;

/// A trading balance: the exchange takes from it (the net of the user's own
/// action), the user takes from it (a withdrawal, any part), only the two
/// of them pay into it (no third-party bit), and the row stays when empty:
/// a trading balance that touches zero between two orders is not removed
/// and made again.
pub const FUNDS_TERMS: u8 = TRUSTEE_WITHDRAWS | BENEFICIARY_WITHDRAWS | KEEP_ZERO;
/// A book's funds: only the exchange takes from them and, with no
/// third-party bit and the exchange as both parties, only the exchange
/// pays into them. Kept when empty.
pub const BOOK_TERMS: u8 = TRUSTEE_WITHDRAWS | KEEP_ZERO;

/// `{exchange, user, 16}`.
pub fn funds_of(user: AccountNumber) -> Address {
    Address::held(crate::SERVICE, user, KIND_FUNDS)
}

/// `{exchange, exchange, 17, <market as 32 hex digits>}`.
pub fn book_of(market: u64) -> Address {
    Address {
        trustee: crate::SERVICE,
        beneficiary: crate::SERVICE,
        kind: KIND_BOOK,
        tag: format!("{:032x}", market as u128),
    }
}

// ---- which tokens the exchange holds ----

/// The token's transfers, its set-up or its reads are, or may come to be,
/// answered by its issuer's service.
pub const REFUSED_PROXIES: u8 = PROXY_TRANSFER | PROXY_SET_UP | PROXY_READ;
/// The three rights an issuer gives up for good.
pub const FIRM_SETTINGS: u8 = TOKEN_UNRECALLABLE | TOKEN_UNFREEZABLE | TOKEN_UNCANCELLABLE;

pub const NOT_HELD_CANCELLED: &str = "the exchange does not hold a cancelled token";
pub const NOT_HELD_PROXIED: &str =
    "the exchange does not hold a token whose issuer's service may answer for its transfers, set-up or balances";
pub const MARGIN_NEEDS_FIRM: &str =
    "margin requires tokens whose issuer gave up taking, freezing, cancelling and every proxy right";

/// Why the exchange does not hold this token at all, or `None`.
///
/// NOT HELD: a cancelled token (every action of it is refused), and a
/// token that routes, or may still come to route, its transfers, its
/// set-up or its reads to its issuer's service: such a token promises only
/// its interface. The exchange could not know what a book holds (the
/// issuer answers the read) nor rely on a movement between two of its own
/// addresses, and the issuer's code would run inside the exchange's
/// actions. A token that only keeps its issuer's say over WHO HOLDS it
/// (`PROXY_ACCEPT`) is held: its ledger is the built-in one.
pub fn not_held(token: &TokenRow) -> Option<&'static str> {
    if token.cancelled != 0 {
        Some(NOT_HELD_CANCELLED)
    } else if token.may_proxy & REFUSED_PROXIES != 0 {
        Some(NOT_HELD_PROXIED)
    } else {
        None
    }
}

/// FIRM: nobody but the parties of an address can ever change what is at
/// it. The issuer gave up taking from any address, freezing and
/// cancelling, and the token may proxy nothing. Each of the four is for
/// good in `tokens2`, so a token found firm stays firm. Margin and lending
/// take firm tokens only.
pub fn is_firm(token: &TokenRow) -> bool {
    token.cancelled == 0 && token.may_proxy == 0 && token.flags & FIRM_SETTINGS == FIRM_SETTINGS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(flags: u8, may_proxy: u8, cancelled: u32) -> TokenRow {
        TokenRow {
            id: 1,
            precision: 4,
            flags,
            proxies: 0,
            may_proxy,
            issuer: psibase::account!("issuer"),
            issued: 0,
            retired: 0,
            max_issued: 1,
            symbol: AccountNumber::new(0),
            cancelled,
        }
    }

    #[test]
    fn terms_are_the_designed_bits_and_a_books_tag_is_its_number() {
        assert_eq!((FUNDS_TERMS, BOOK_TERMS), (0x23, 0x21));
        assert_eq!(book_of(1).tag, "00000000000000000000000000000001");
        assert_eq!(book_of(u64::MAX).tag, "0000000000000000ffffffffffffffff");
        assert_eq!(book_of(7).tag.len(), 32);
        let funds = funds_of(psibase::account!("alice"));
        assert_eq!((funds.kind, funds.tag.as_str()), (16, ""));
        assert_eq!(funds.trustee, crate::SERVICE);
    }

    #[test]
    fn which_tokens_are_held_and_which_are_firm() {
        // A plain token: held, not firm until all three rights are given up.
        assert_eq!(not_held(&token(0, 0, 0)), None);
        assert!(!is_firm(&token(0, 0, 0)));
        for missing in [TOKEN_UNRECALLABLE, TOKEN_UNFREEZABLE, TOKEN_UNCANCELLABLE] {
            assert!(!is_firm(&token(FIRM_SETTINGS & !missing, 0, 0)));
        }
        assert!(is_firm(&token(FIRM_SETTINGS, 0, 0)));
        // (The issuer reading everything changes nothing the exchange holds.)
        assert!(is_firm(&token(FIRM_SETTINGS | psibase::services::tokens2::TOKEN_ISSUER_SEES_ALL, 0, 0)));
        // The issuer's say over who holds it: held, never firm.
        assert_eq!(not_held(&token(0, psibase::services::tokens2::PROXY_ACCEPT, 0)), None);
        assert!(!is_firm(&token(0, psibase::services::tokens2::PROXY_ACCEPT, 0)));
        // Transfers, set-up or reads that the issuer may answer: not held.
        for group in [PROXY_TRANSFER, PROXY_SET_UP, PROXY_READ] {
            assert_eq!(not_held(&token(0, group, 0)), Some(NOT_HELD_PROXIED));
        }
        // Cancelled: not held, whatever else it is.
        assert_eq!(not_held(&token(FIRM_SETTINGS, 0, 1)), Some(NOT_HELD_CANCELLED));
        assert!(!is_firm(&token(FIRM_SETTINGS, 0, 1)));
    }

    #[test]
    fn the_shared_crate_knows_the_events_numbers() {
        for (name, number) in exchange_core::events::NUMBERS {
            assert_eq!(psibase::MethodNumber::from(name).value, number, "{name}");
        }
    }
}
