//! Where the exchange's funds are in the token ledger (`tokens`), and
//! which tokens it holds at all. The design, with its reasons, is
//! `DESIGN-TOKENS.md` beside the package.
//!
//! Two addresses, both with the exchange as trustee:
//! - `{exchange, <user>, 16}`: a user's TRADING BALANCE. It opens under the
//!   exchange's standing offer for kind 16 by the user's own first deposit
//!   (or by the exchange's first payment of proceeds). The user deposits
//!   into it and withdraws from it with their own `tokens.transfer`; every
//!   action of the exchange spends from it and pays into it, and nothing
//!   the exchange pays goes anywhere else.
//! - `{exchange, exchange, 17, <market>}`: the funds one BOOK has committed
//!   (relay reserves, resting orders, collateral, lending cash, stop
//!   principal and unclaimed proceeds), one address per market and token,
//!   tagged with the market's number. It is opened by the exchange's own
//!   first transfer, which states its terms; nothing is offered for kind 17.
//!   Only the exchange moves it.
use psibase::services::tokens::{Address, Kind, Proxies, Terms, TokenRow, TokenSettings};
use psibase::AccountNumber;

/// The kind of a user's trading balance.
pub const KIND_FUNDS: Kind = Kind(16);
/// The kind of a book's committed funds.
pub const KIND_BOOK: Kind = Kind(17);

/// A trading balance: the exchange takes from it (the net of the user's own
/// action), the user takes from it (a withdrawal, any part), only the two
/// of them pay into it (no third-party bit), and the row stays when empty:
/// a trading balance that touches zero between two orders is not removed
/// and made again.
pub const FUNDS_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS
    .with(Terms::BENEFICIARY_WITHDRAWS)
    .with(Terms::KEEP_ZERO);
/// A book's funds: only the exchange takes from them and, with no
/// third-party bit and the exchange as both parties, only the exchange
/// pays into them. Kept when empty.
pub const BOOK_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS.with(Terms::KEEP_ZERO);

/// `{exchange, user, 16}`.
pub fn funds_of(user: AccountNumber) -> Address {
    Address::held(crate::SERVICE, user, KIND_FUNDS)
}

/// `{exchange, exchange, 17, <the market's number>}`: a market's book is
/// the address whose tag is the market's own number, so two markets'
/// books are two addresses. (A market numbered 0 would have the address
/// with no tag: still an address of its own.)
pub fn book_of(market: u64) -> Address {
    Address::tagged(crate::SERVICE, crate::SERVICE, KIND_BOOK, market)
}

// ---- which tokens the exchange holds, and what it keeps of each ----

/// The three rights an issuer gives up for good.
pub const FIRM_SETTINGS: TokenSettings = TokenSettings::UNRECALLABLE
    .with(TokenSettings::UNFREEZABLE)
    .with(TokenSettings::UNCANCELLABLE);

pub const NOT_HELD_CANCELLED: &str = "the exchange does not hold a cancelled token";

/// Why the exchange does not take up this token, or `None`. Only a
/// cancelled token: every action of it is refused by the ledger, for
/// good. Everything else is held: what its issuer may do to it is the
/// risk of those who trade it, which the exchange states (the client
/// says it of every market) and does not judge.
pub fn not_held(token: &TokenRow) -> Option<&'static str> {
    (token.cancelled != 0).then_some(NOT_HELD_CANCELLED)
}

/// FIRM: nobody but the parties of an address can ever change what is at
/// it. The issuer gave up taking from any address, freezing and
/// cancelling, and the token may proxy nothing. Each of the four is for
/// good in `tokens`, so a token found firm stays firm.
pub fn is_firm(token: &TokenRow) -> bool {
    token.cancelled == 0 && token.may_proxy.is_empty() && token.flags.has(FIRM_SETTINGS)
}

/// What a book keeps of each of its tokens (`Escrow::state`), so that
/// the ledger asks the token service nothing it need not.
/// Firm: nothing can happen to the row; a user's trading balance is not
/// asked whether it is frozen.
pub const STATE_FIRM: u8 = 1;
/// The token's transfers are, or may come to be, answered by its issuer's
/// service: a payment of it is not made in an action that moves anything
/// else (the service could refuse and fail the whole action).
pub const STATE_PROXIED: u8 = 2;
/// The token is cancelled: nothing of it can be moved, ever.
pub const STATE_CANCELLED: u8 = 4;

/// A token's state from its record; a record that is gone is that of a
/// cancelled token that was swept.
pub fn state_of(token: Option<&TokenRow>) -> u8 {
    match token {
        None => STATE_CANCELLED,
        Some(t) if t.cancelled != 0 => STATE_CANCELLED,
        Some(t) => {
            (if is_firm(t) { STATE_FIRM } else { 0 })
                | (if t.may_proxy.has(Proxies::TRANSFER) {
                    STATE_PROXIED
                } else {
                    0
                })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_SETTING: TokenSettings = TokenSettings::NONE;
    const NO_PROXY: Proxies = Proxies::NONE;

    fn token(flags: TokenSettings, may_proxy: Proxies, cancelled: u32) -> TokenRow {
        TokenRow {
            id: 1,
            precision: 4,
            flags,
            proxies: Proxies::NONE,
            may_proxy,
            issuer: psibase::account!("issuer"),
            issued: 0,
            retired: 0,
            max_issued: 1,
            cancelled,
        }
    }

    #[test]
    fn terms_are_the_designed_bits_and_a_books_tag_is_its_number() {
        assert_eq!((FUNDS_TERMS.bits(), BOOK_TERMS.bits()), (0x23, 0x21));
        use psibase::services::tokens::Tag;
        assert_eq!(book_of(1).tag, Tag(1));
        assert_eq!(book_of(u64::MAX).tag, Tag(u64::MAX));
        // Two markets' books are two addresses: the tag is the number.
        let books: std::collections::BTreeSet<u64> =
            (1..=1000u64).map(|market| book_of(market).tag.0).collect();
        assert_eq!(books.len(), 1000);
        assert_ne!(book_of(7), book_of(8));
        let funds = funds_of(psibase::account!("alice"));
        assert_eq!((funds.kind.0, funds.tag), (16, Tag::NONE));
        assert_eq!(funds.trustee, crate::SERVICE);
    }

    #[test]
    fn which_tokens_are_held_and_what_is_kept_of_each() {
        // A plain token: held, not firm until all three rights are given up.
        assert_eq!(not_held(&token(NO_SETTING, NO_PROXY, 0)), None);
        assert_eq!(state_of(Some(&token(NO_SETTING, NO_PROXY, 0))), 0);
        for missing in [
            TokenSettings::UNRECALLABLE,
            TokenSettings::UNFREEZABLE,
            TokenSettings::UNCANCELLABLE,
        ] {
            assert!(!is_firm(&token(
                FIRM_SETTINGS.without(missing),
                NO_PROXY,
                0
            )));
        }
        assert_eq!(
            state_of(Some(&token(FIRM_SETTINGS, NO_PROXY, 0))),
            STATE_FIRM
        );
        // (The issuer reading everything changes nothing the exchange holds.)
        assert!(is_firm(&token(
            FIRM_SETTINGS | TokenSettings::ISSUER_SEES_ALL,
            NO_PROXY,
            0
        )));
        // A token its issuer's service answers for, or may come to: held.
        // Only the right over TRANSFERS changes how it is paid.
        for group in [Proxies::ACCEPT, Proxies::SET_UP, Proxies::READ] {
            assert_eq!(not_held(&token(NO_SETTING, group, 0)), None);
            assert_eq!(state_of(Some(&token(NO_SETTING, group, 0))), 0);
        }
        assert_eq!(not_held(&token(NO_SETTING, Proxies::TRANSFER, 0)), None);
        assert_eq!(
            state_of(Some(&token(
                NO_SETTING,
                Proxies::TRANSFER | Proxies::READ,
                0
            ))),
            STATE_PROXIED
        );
        // Cancelled, or swept: not taken up, and nothing else is said of it.
        assert_eq!(
            not_held(&token(FIRM_SETTINGS, NO_PROXY, 1)),
            Some(NOT_HELD_CANCELLED)
        );
        assert_eq!(
            state_of(Some(&token(FIRM_SETTINGS, Proxies::TRANSFER, 1))),
            STATE_CANCELLED
        );
        assert_eq!(state_of(None), STATE_CANCELLED);
    }

    #[test]
    fn the_shared_crate_knows_the_events_numbers() {
        use psibase::ToServiceSchema;

        let schema = crate::service::Wrapper::schema();
        let mut ids = std::collections::BTreeSet::new();
        for (name, number) in exchange_core::events::NUMBERS {
            assert!(schema.history.contains_key(name), "missing event {name}");
            assert!(ids.insert(number), "duplicate event ID for {name}");
            assert_eq!(psibase::MethodNumber::from(name).value, number, "{name}");
        }
    }
}
