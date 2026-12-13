//! What the plugin decides without the host: a ticket's id, the amounts a
//! person typed, and what collecting takes.

use crate::errors::ErrorType;
use escrow_core::{MAX_DESCRIPTION, MAX_EXPIRY, MAX_MEMO};
use psibase::AccountNumber;
use serde::Deserialize;

/// A SEED FOR A NEW TICKET, as the caller drew it: any number but 0 (the
/// buyer's funding row under seed 0 would be the address with no tag). The escrow makes the ticket's id at `open`, from the
/// block's time, the buyer's account and this seed.
pub fn seed_from(random: u32) -> Option<u32> {
    (random != 0).then_some(random)
}

/// The tag of the buyer's funding row for a seed: the seed as a number,
/// 32 hex digits.
pub fn seed_tag(seed: u32) -> String {
    format!("{seed:032x}")
}

/// The seed as the last 8 hex digits of the ticket's id the escrow will
/// make: what a page finds the new ticket by.
pub fn seed_text(seed: u32) -> String {
    format!("{seed:08x}")
}

/// A ticket's id as a page gave it, in the one form the service takes.
pub fn ticket(text: &str) -> Result<String, ErrorType> {
    let text = text.trim().to_ascii_lowercase();
    match escrow::id_value(&text) {
        Some(id) => Ok(escrow::id_text(id)),
        None => Err(ErrorType::InvalidTicket(text)),
    }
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

/// A funding row's tag as a page gave it: 32 hex digits, not all zero.
pub fn funding_tag(text: &str) -> Result<String, ErrorType> {
    ticket(text)
}

/// Whether a row the user holds for somebody is one it set aside for the
/// escrow: `{user, escrow, FUNDING, a tag}`.
pub fn is_set_aside(
    me: &str,
    escrow: &str,
    trustee: &str,
    beneficiary: &str,
    kind: u8,
    tag: &str,
) -> bool {
    trustee == me && beneficiary == escrow && kind == escrow_core::KIND_FUNDING && !tag.is_empty()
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
pub fn ticket_query(id: &str) -> String {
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

pub fn collecting(me: &str, ticket: &Ticket) -> Result<Collecting, ErrorType> {
    let (waiting, seller) = if me == ticket.seller {
        (units(&ticket.released_to_seller)?, true)
    } else if me == ticket.buyer {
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
        assert_eq!(seed_tag(1), "00000000000000000000000000000001");
        assert_eq!(seed_tag(0xdeadbeef), "000000000000000000000000deadbeef");
        assert_eq!(seed_tag(u32::MAX).len(), 32);
        // The tag is the funding address the escrow pulls from.
        let funding = escrow_core::funding(1, 2, 0xdeadbeef);
        assert_eq!(format!("{:032x}", funding.tag), seed_tag(0xdeadbeef));
        // The ticket's id the escrow makes ends in the seed.
        let id = escrow::id_text(escrow_core::ticket_id(
            1_700_000_000,
            psibase::account!("alice").value,
            0xdeadbeef,
        ));
        assert!(id.ends_with(&seed_text(0xdeadbeef)), "{id}");
        assert_eq!(seed_text(1), "00000001");
        // A page's id, in the one form.
        assert_eq!(ticket(&format!(" {} ", id.to_uppercase())), Ok(id));
        for bad in [
            "",
            "xyz",
            &"0".repeat(32),
            &"g".repeat(32),
            &"1".repeat(31),
            &"1".repeat(33),
        ] {
            assert!(
                matches!(ticket(bad), Err(ErrorType::InvalidTicket(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_row_set_aside_for_the_escrow_is_the_users_own_under_a_tag() {
        let tag = seed_tag(7);
        assert!(is_set_aside("alice", "escrow", "alice", "escrow", 16, &tag));
        assert!(
            !is_set_aside("alice", "escrow", "alice", "escrow", 17, &tag),
            "another kind"
        );
        assert!(
            !is_set_aside("alice", "escrow", "alice", "exchange", 16, &tag),
            "for another app"
        );
        assert!(
            !is_set_aside("alice", "escrow", "escrow", "alice", 16, &tag),
            "a row the escrow holds for the user"
        );
        assert!(
            !is_set_aside("alice", "escrow", "alice", "escrow", 16, ""),
            "no tag"
        );
        assert_eq!(funding_tag(&tag), Ok(tag));
        assert!(funding_tag("7").is_err());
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
        assert!(ticket_query("ab").contains("ticket(id: \"ab\")"));
        assert!(token_query(7).contains("token(id: 7)"));
    }
}
