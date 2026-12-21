//! What the plugin decides without the host: a ticket's id, the amounts a
//! person typed, and what collecting takes.

use crate::errors::ErrorType;
use escrow_core::{MAX_DESCRIPTION, MAX_EXPIRY, MAX_MEMO};
use psibase::AccountNumber;
use serde::Deserialize;

/// A SEED FOR A NEW TICKET, as the caller drew it: any number but 0 (the
/// buyer's funding row under seed 0 would be the address with no tag).
/// The escrow counts the ticket's number at `open` and keeps the seed in
/// the ticket: the page finds its new ticket by the user and the seed.
pub fn seed_from(random: u32) -> Option<u32> {
    (random != 0).then_some(random)
}

/// The tag of the buyer's funding row for a seed: the seed.
pub fn seed_tag(seed: u32) -> u64 {
    u64::from(seed)
}

/// A ticket's number as a page gave it: any number but 0 (no ticket has
/// the number 0).
pub fn ticket(number: u64) -> Result<u64, ErrorType> {
    if number == 0 {
        return Err(ErrorType::InvalidTicket);
    }
    Ok(number)
}

pub fn account(name: &str) -> Result<AccountNumber, ErrorType> {
    let name = name.trim();
    AccountNumber::from_exact(name)
        .ok()
        .filter(|a| a.value != 0)
        .ok_or_else(|| ErrorType::InvalidAccount(name.to_string()))
}

/// An amount a person typed, in the token's smallest unit. May be zero.
pub fn amount(text: &str, precision: u8) -> Result<u64, ErrorType> {
    tokens_core::decimal::parse(text, precision)
        .ok_or_else(|| ErrorType::InvalidAmount(text.trim().to_string()))
}

/// The same, and not zero.
pub fn nonzero(text: &str, precision: u8) -> Result<u64, ErrorType> {
    match amount(text, precision)? {
        0 => Err(ErrorType::AmountIsZero),
        amount => Ok(amount),
    }
}

/// The amount of a release or a refund: nothing typed means all that is
/// held, which the service takes as 0. A typed zero is refused: it would
/// be taken as all.
pub fn part_or_all(text: &str, precision: u8) -> Result<u64, ErrorType> {
    if text.trim().is_empty() {
        Ok(0)
    } else {
        nonzero(text, precision)
    }
}

pub fn memo(text: &str) -> Result<psibase::Memo, ErrorType> {
    if text.len() > MAX_MEMO {
        return Err(ErrorType::MemoTooLong);
    }
    psibase::Memo::new(text.to_string()).map_err(|_| ErrorType::MemoTooLong)
}

pub fn description(text: &str) -> Result<String, ErrorType> {
    if text.len() > MAX_DESCRIPTION {
        return Err(ErrorType::DescriptionTooLong);
    }
    Ok(text.to_string())
}

pub fn term(seconds: u32) -> Result<u32, ErrorType> {
    if seconds > MAX_EXPIRY {
        return Err(ErrorType::TermTooLong);
    }
    Ok(seconds)
}

/// A funding row's tag as a page gave it: a row's own tag, so not 0.
pub fn funding_tag(tag: u64) -> Result<u64, ErrorType> {
    if tag == 0 {
        return Err(ErrorType::NothingSetAside);
    }
    Ok(tag)
}

/// WHETHER TWO TEXTS NAME THE SAME ACCOUNT: by NUMBER, never by their
/// letters (gofractally/psibase#2718). The host says who is signed in by
/// the NAME; a row and a ticket say an account as the text of its NUMBER,
/// which for an account whose name does not fit the number (a hashed one)
/// is `#...` and never that name. Both are the same number. A text that
/// is no account's (and the empty text) is the same as nothing.
pub fn same_account(a: &str, b: &str) -> bool {
    let number = |text: &str| {
        AccountNumber::from_exact(text)
            .ok()
            .filter(|account| account.value != 0)
    };
    matches!((number(a), number(b)), (Some(a), Some(b)) if a == b)
}

/// Whether a row the user holds for somebody is one it set aside for the
/// escrow: `{user, escrow, FUNDING, a tag}`. `me` is the name the user
/// signed in with; the row's accounts are the texts of their numbers.
pub fn is_set_aside(
    me: &str,
    escrow: &str,
    trustee: &str,
    beneficiary: &str,
    kind: u8,
    tag: u64,
) -> bool {
    same_account(trustee, me)
        && same_account(beneficiary, escrow)
        && kind == escrow_core::KIND_FUNDING
        && tag != 0
}

/// The three accounts of a deal: all different.
pub fn parties(
    buyer: AccountNumber,
    seller: AccountNumber,
    agent: AccountNumber,
) -> Result<(), ErrorType> {
    if buyer == seller || buyer == agent || seller == agent {
        return Err(ErrorType::SameParty);
    }
    Ok(())
}

/// The query for a token's decimal places.
pub fn token_query(id: u32) -> String {
    format!("query {{ token(id: {id}) {{ precision }} }}")
}

/// The query for what the plugin needs of a ticket.
pub fn ticket_query(id: u64) -> String {
    format!("query {{ ticket(id: \"{id}\") {{ open tokenId buyer seller held releasedToSeller releasedToBuyer token {{ precision }} }} }}")
}

#[derive(Deserialize)]
struct Reply<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

fn data<T: for<'a> Deserialize<'a>>(json: &str) -> Result<T, ErrorType> {
    let reply: Reply<T> =
        serde_json::from_str(json).map_err(|e| ErrorType::Query(e.to_string()))?;
    if let Some(errors) = reply.errors {
        return Err(ErrorType::Query(errors.to_string()));
    }
    reply.data.ok_or_else(|| ErrorType::Query("no data".into()))
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct TokenFacts {
    precision: u8,
}

#[derive(Deserialize)]
struct TokenData {
    token: Option<TokenFacts>,
}

pub fn precision_from_json(id: u32, json: &str) -> Result<u8, ErrorType> {
    data::<TokenData>(json)?
        .token
        .map(|t| t.precision)
        .ok_or(ErrorType::TokenNotFound(id))
}

/// A ticket as the plugin reads it (as the signed-in user).
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Ticket {
    pub open: bool,
    pub token_id: u32,
    pub buyer: String,
    pub seller: String,
    pub held: Option<String>,
    pub released_to_seller: Option<String>,
    pub released_to_buyer: Option<String>,
    token: Option<TokenFacts>,
}

impl Ticket {
    pub fn precision(&self) -> Result<u8, ErrorType> {
        self.token
            .as_ref()
            .map(|t| t.precision)
            .ok_or(ErrorType::TokenNotFound(self.token_id))
    }
}

#[derive(Deserialize)]
struct TicketData {
    ticket: Option<Ticket>,
}

pub fn ticket_from_json(json: &str) -> Result<Ticket, ErrorType> {
    data::<TicketData>(json)?.ticket.ok_or(ErrorType::NoTicket)
}

/// What collecting is: how much of which token leaves the user's
/// released row, and whether the ticket is finished in the same
/// transaction.
#[derive(Debug, PartialEq, Eq)]
pub struct Collecting {
    pub token: u32,
    /// All that waits for the user, as a decimal of the token.
    pub amount: String,
    /// The user is the seller, the ticket is open and nothing is held:
    /// with this collected nothing is left of it.
    pub finish: bool,
}

fn units(text: &Option<String>) -> Result<u64, ErrorType> {
    text.as_deref()
        .and_then(|t| t.parse().ok())
        .ok_or(ErrorType::NoTicket)
}

/// `me` is the name the user signed in with; the ticket's accounts are the
/// texts of their numbers ([`same_account`]).
pub fn collecting(me: &str, ticket: &Ticket) -> Result<Collecting, ErrorType> {
    let (waiting, seller) = if same_account(me, &ticket.seller) {
        (units(&ticket.released_to_seller)?, true)
    } else if same_account(me, &ticket.buyer) {
        (units(&ticket.released_to_buyer)?, false)
    } else {
        return Err(ErrorType::NothingToCollect);
    };
    if waiting == 0 {
        return Err(ErrorType::NothingToCollect);
    }
    Ok(Collecting {
        token: ticket.token_id,
        amount: tokens_core::decimal::format(waiting, ticket.precision()?),
        finish: seller && ticket.open && units(&ticket.held)? == 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_is_any_number_but_zero_and_tags_the_funding_row() {
        assert_eq!(seed_from(0), None, "seed 0 is the address with no tag");
        assert_eq!(seed_from(1), Some(1));
        assert_eq!(seed_from(u32::MAX), Some(u32::MAX));
        // The tag is the funding address the escrow pulls from.
        for seed in [1, 0xdeadbeef, u32::MAX] {
            assert_eq!(escrow_core::funding(1, 2, seed).tag, seed_tag(seed));
        }
        assert_eq!(seed_tag(0xdeadbeef), 0xdeadbeef);
        // A ticket's number: any but 0.
        assert_eq!(ticket(1), Ok(1));
        assert_eq!(ticket(u64::MAX), Ok(u64::MAX));
        assert_eq!(ticket(0), Err(ErrorType::InvalidTicket));
    }

    #[test]
    fn a_row_set_aside_for_the_escrow_is_the_users_own_under_a_tag() {
        let tag = seed_tag(7);
        assert!(is_set_aside("alice", "escrow", "alice", "escrow", 16, tag));
        assert!(
            !is_set_aside("alice", "escrow", "alice", "escrow", 17, tag),
            "another kind"
        );
        assert!(
            !is_set_aside("alice", "escrow", "alice", "exchange", 16, tag),
            "for another app"
        );
        assert!(
            !is_set_aside("alice", "escrow", "escrow", "alice", 16, tag),
            "a row the escrow holds for the user"
        );
        assert!(
            !is_set_aside("alice", "escrow", "alice", "escrow", 16, 0),
            "no tag"
        );
        assert_eq!(funding_tag(tag), Ok(tag));
        assert_eq!(funding_tag(0), Err(ErrorType::NothingSetAside));
    }

    #[test]
    fn amounts_are_read_with_the_tokens_decimal_places() {
        assert_eq!(amount("12.5", 2), Ok(1250));
        assert_eq!(amount("12", 2), Ok(1200));
        assert_eq!(amount("0.01", 2), Ok(1));
        assert_eq!(amount("7", 0), Ok(7));
        assert_eq!(amount("0", 2), Ok(0));
        for bad in [
            "12.345",
            "-1",
            "1e3",
            "1,000",
            "",
            "abc",
            "1.2.3",
            "99999999999999999999999",
        ] {
            assert!(
                matches!(amount(bad, 2), Err(ErrorType::InvalidAmount(_))),
                "{bad}"
            );
        }
        assert_eq!(
            amount("0.5", 0),
            Err(ErrorType::InvalidAmount("0.5".into()))
        );
        assert_eq!(nonzero("0.00", 2), Err(ErrorType::AmountIsZero));
        assert_eq!(nonzero("0.01", 2), Ok(1));
        // A release or a refund: nothing typed is all; a typed zero is not.
        assert_eq!(part_or_all("", 2), Ok(0));
        assert_eq!(part_or_all("  ", 2), Ok(0));
        assert_eq!(part_or_all("3", 2), Ok(300));
        assert_eq!(part_or_all("0", 2), Err(ErrorType::AmountIsZero));
    }

    #[test]
    fn what_a_person_typed_is_bounded_before_it_is_sent() {
        assert!(memo(&"m".repeat(80)).is_ok());
        assert_eq!(memo(&"m".repeat(81)).unwrap_err(), ErrorType::MemoTooLong);
        assert_eq!(
            memo(&"é".repeat(41)).unwrap_err(),
            ErrorType::MemoTooLong,
            "bytes, not letters"
        );
        assert!(description(&"d".repeat(80)).is_ok());
        assert_eq!(
            description(&"d".repeat(81)),
            Err(ErrorType::DescriptionTooLong)
        );
        assert_eq!(term(0), Ok(0));
        assert_eq!(term(365 * 24 * 3600), Ok(365 * 24 * 3600));
        assert_eq!(term(365 * 24 * 3600 + 1), Err(ErrorType::TermTooLong));
        assert_eq!(account(" alice "), Ok(psibase::account!("alice")));
        for bad in ["", "Alice", "a b", "@alice"] {
            assert!(
                matches!(account(bad), Err(ErrorType::InvalidAccount(_))),
                "{bad}"
            );
        }
        let (a, b, c) = (
            psibase::account!("alice"),
            psibase::account!("bob"),
            psibase::account!("carol"),
        );
        assert_eq!(parties(a, b, c), Ok(()));
        for same in [(a, a, c), (a, b, a), (a, b, b)] {
            assert_eq!(parties(same.0, same.1, same.2), Err(ErrorType::SameParty));
        }
    }

    fn reply(open: bool, held: &str, to_seller: &str, to_buyer: &str) -> String {
        format!(
            r#"{{"data":{{"ticket":{{"open":{open},"tokenId":7,"buyer":"alice","seller":"bob","held":"{held}","releasedToSeller":"{to_seller}","releasedToBuyer":"{to_buyer}","token":{{"precision":2}}}}}}}}"#
        )
    }

    #[test]
    fn collecting_takes_all_that_waits_and_the_seller_finishes_an_emptied_ticket() {
        let t = ticket_from_json(&reply(true, "0", "1000", "250")).unwrap();
        assert_eq!(
            collecting("bob", &t),
            Ok(Collecting {
                token: 7,
                amount: "10.00".into(),
                finish: true
            })
        );
        assert_eq!(
            collecting("alice", &t),
            Ok(Collecting {
                token: 7,
                amount: "2.50".into(),
                finish: false
            }),
            "the buyer never finishes"
        );
        assert_eq!(collecting("carol", &t), Err(ErrorType::NothingToCollect));
        // Something is still held: the ticket goes on.
        let t = ticket_from_json(&reply(true, "700", "300", "0")).unwrap();
        assert_eq!(
            collecting("bob", &t),
            Ok(Collecting {
                token: 7,
                amount: "3.00".into(),
                finish: false
            })
        );
        assert_eq!(collecting("alice", &t), Err(ErrorType::NothingToCollect));
        // The ticket is over already (a refund closed it): nothing to finish.
        let t = ticket_from_json(&reply(false, "0", "0", "1000")).unwrap();
        assert_eq!(
            collecting("alice", &t),
            Ok(Collecting {
                token: 7,
                amount: "10.00".into(),
                finish: false
            })
        );
        let t = ticket_from_json(&reply(false, "0", "5", "0")).unwrap();
        assert_eq!(
            collecting("bob", &t),
            Ok(Collecting {
                token: 7,
                amount: "0.05".into(),
                finish: false
            })
        );
    }

    // ---------------------- an account whose name does not fit its number
    //
    // gofractally/psibase#2718 item 9. An account is a NUMBER. A name that
    // does not fit the number is hashed: the number's own text is `#` and
    // 13 characters, and is never the name. The host says who is signed in
    // by the NAME; the wallet's rows and the escrow's ticket say an account
    // as the text of its NUMBER. Whose a row or a ticket's part is, is
    // therefore said by comparing numbers.

    /// The names of issue 2718's rule: one that is hashed, one that reads back.
    const HASHED: &str = "tkbznonku";
    const READABLE: &str = "tkaghnhqw";
    /// Another account whose name is hashed.
    const OTHER_HASHED: &str = "mhcfhrdpw";

    /// An account as a query writes it: the text of its number.
    fn written(name: &str) -> String {
        AccountNumber::from_exact(name).unwrap().to_string()
    }

    fn the_names_are_what_the_tests_take_them_for() {
        for name in [HASHED, OTHER_HASHED] {
            assert!(
                written(name).starts_with('#') && written(name) != name,
                "{name} is written {}",
                written(name)
            );
        }
        assert_eq!(written(READABLE), READABLE);
        assert_ne!(written(HASHED), written(OTHER_HASHED));
    }

    /// A ticket of `buyer` and `seller` as the escrow's query answers it:
    /// 10.00 waits for the seller, 2.50 for the buyer, nothing is held.
    fn ticket_of(buyer: &str, seller: &str) -> Ticket {
        let json = reply(true, "0", "1000", "250")
            .replace(
                r#""buyer":"alice""#,
                &format!(r#""buyer":"{}""#, written(buyer)),
            )
            .replace(
                r#""seller":"bob""#,
                &format!(r#""seller":"{}""#, written(seller)),
            );
        let ticket = ticket_from_json(&json).unwrap();
        assert_eq!(
            (ticket.buyer.as_str(), ticket.seller.as_str()),
            (written(buyer).as_str(), written(seller).as_str())
        );
        ticket
    }

    /// THE FAULT THIS CATCHES (`is_set_aside`): the row's trustee, which the
    /// wallet writes as the text of its number, compared with the NAME the
    /// user signed in with. For a user whose name is hashed none of its own
    /// rows was its own: what it set aside for the escrow listed empty, and
    /// taking it back answered that nothing is set aside.
    #[test]
    fn what_a_user_set_aside_is_its_own_whether_or_not_its_name_is_hashed() {
        the_names_are_what_the_tests_take_them_for();
        let tag = seed_tag(7);
        for me in [READABLE, HASHED] {
            assert!(
                is_set_aside(me, "escrow", &written(me), "escrow", 16, tag),
                "{me}'s own row, its trustee written {}",
                written(me)
            );
            // Another account's row is not, hashed or not; nor a row the
            // escrow holds for the user.
            for other in [OTHER_HASHED, "alice"] {
                assert!(
                    !is_set_aside(me, "escrow", &written(other), "escrow", 16, tag),
                    "{other}'s row is not {me}'s"
                );
            }
            assert!(!is_set_aside(me, "escrow", "escrow", &written(me), 16, tag));
            assert!(!is_set_aside(me, "escrow", &written(me), "escrow", 16, 0));
            assert!(!is_set_aside(
                me,
                "escrow",
                &written(me),
                "exchange",
                16,
                tag
            ));
        }
        // Nobody: no row is nobody's.
        assert!(!is_set_aside("", "escrow", "", "escrow", 16, tag));
    }

    /// THE FAULT THIS CATCHES (`collecting`, the seller's side): the NAME
    /// the user signed in with compared with the ticket's seller, which the
    /// escrow's query writes as the text of its number. A seller whose name
    /// is hashed could not collect what was released to it: "nothing to
    /// collect".
    #[test]
    fn a_seller_collects_what_was_released_to_it_whether_or_not_its_name_is_hashed() {
        the_names_are_what_the_tests_take_them_for();
        for seller in [READABLE, HASHED] {
            let t = ticket_of("alice", seller);
            assert_eq!(
                collecting(seller, &t),
                Ok(Collecting {
                    token: 7,
                    amount: "10.00".into(),
                    finish: true
                }),
                "the seller {seller}, written {}",
                written(seller)
            );
            assert_eq!(
                collecting(OTHER_HASHED, &t),
                Err(ErrorType::NothingToCollect)
            );
        }
    }

    /// THE FAULT THIS CATCHES (`collecting`, the buyer's side): the same
    /// comparison with the ticket's buyer. A buyer whose name is hashed
    /// could not collect a refund released to it.
    #[test]
    fn a_buyer_collects_what_was_released_to_it_whether_or_not_its_name_is_hashed() {
        the_names_are_what_the_tests_take_them_for();
        for buyer in [READABLE, HASHED] {
            let t = ticket_of(buyer, "bob");
            assert_eq!(
                collecting(buyer, &t),
                Ok(Collecting {
                    token: 7,
                    amount: "2.50".into(),
                    finish: false
                }),
                "the buyer {buyer}, written {}",
                written(buyer)
            );
            assert_eq!(
                collecting(OTHER_HASHED, &t),
                Err(ErrorType::NothingToCollect)
            );
        }
    }

    #[test]
    fn a_reply_that_is_a_refusal_or_no_ticket_says_so() {
        assert_eq!(
            ticket_from_json(r#"{"data":{"ticket":null}}"#),
            Err(ErrorType::NoTicket)
        );
        assert!(
            matches!(ticket_from_json(r#"{"data":null,"errors":[{"message":"permission denied"}]}"#), Err(ErrorType::Query(m)) if m.contains("permission denied"))
        );
        assert!(matches!(
            ticket_from_json("not json"),
            Err(ErrorType::Query(_))
        ));
        // The agent before a dispute is told no amounts: nothing to collect from.
        let brief = r#"{"data":{"ticket":{"open":true,"tokenId":7,"buyer":"alice","seller":"bob","held":null,"releasedToSeller":null,"releasedToBuyer":null,"token":{"precision":2}}}}"#;
        assert_eq!(
            collecting("bob", &ticket_from_json(brief).unwrap()),
            Err(ErrorType::NoTicket)
        );
        assert_eq!(
            precision_from_json(7, r#"{"data":{"token":{"precision":4}}}"#),
            Ok(4)
        );
        assert_eq!(
            precision_from_json(7, r#"{"data":{"token":null}}"#),
            Err(ErrorType::TokenNotFound(7))
        );
        assert!(ticket_query(12).contains("ticket(id: \"12\")"));
        assert!(token_query(7).contains("token(id: 7)"));
    }
}
