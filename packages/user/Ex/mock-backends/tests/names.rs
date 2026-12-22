//! AN ACCOUNT IS A NUMBER, for the mock as for the services it plays
//! (gofractally/psibase#2608). The model names its accounts by text; the
//! query service `ex+1` holds numbers: `me(user:)` is an `AccountNumber`,
//! read from a spelling or from the `#` text of a number alike, compared
//! with the reader's number, and every account in an answer is written as
//! the text of its number. A name the coding does not hold is HASHED: the
//! text of its number is `#` and 13 characters, not the spelling. (The
//! join holds these answers to the real query service: `tests/src/join`.)

use ex_mock_backends::MockEx;
use ex_model::ledger::{flags, terms, Token};
use ex_model::{Action, Address, Ledger, OrderInput, Ratio};
use psibase::AccountNumber;
use serde_json::{json, Value};

/// A name whose number does not give it back.
const LONG: &str = "tkbznonku";
/// The text of that number.
const NUMBER: &str = "#lahl5g6q6hxia";
const T0: u32 = 1_800_000_000;

/// One market (tokens 1 and 2) made by carol; the person with the hashed
/// name and bob hold both tokens at the exchange and in their own balance.
fn chain() -> MockEx {
    let mut ledger = Ledger::default();
    for (id, precision) in [(1, 4u8), (2, 2)] {
        ledger
            .create(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        ledger.accepted.insert(id);
        for person in [LONG, "bob", "carol"] {
            ledger
                .issue(&Address::spot(person), id, 1_000_000_000, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(person), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    let mut chain = MockEx::new(ledger);
    chain.next_block(T0);
    chain
        .act(
            "carol",
            &Action::CreateMarket {
                base: 1,
                quote: 2,
                base_amount: 10_000_000,
                quote_amount: 20_000_000,
                fee_ppm: 3000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    chain.next_block(T0 + 1);
    chain
}

fn said(chain: &mut MockEx, reader: Option<&str>, text: &str) -> Value {
    serde_json::from_str(&chain.answer(reader, text)).unwrap()
}

const ORDERS: &str = "{ orders(first: 10) { edges { node { id market } } } }";

#[test]
fn the_name_is_one_the_number_does_not_give_back() {
    let account = AccountNumber::from_exact(LONG).unwrap();
    assert!(account.is_hashed());
    assert_eq!(account.to_string(), NUMBER);
    assert_eq!(AccountNumber::from_exact(NUMBER).unwrap(), account);
}

/// `me(user:)` is the account's whatever text its number is asked under:
/// the spelling and the `#` text name one account, the reader is held to
/// its NUMBER, and the refusal names the number's text (as the service's
/// `Display` of an `AccountNumber` writes it).
#[test]
fn the_personal_root_is_answered_to_the_account_under_either_text_of_its_number() {
    let mut chain = chain();
    // A resting bid of theirs, far below the pool's price.
    chain
        .act(
            LONG,
            &Action::PlaceLimit(OrderInput {
                market: 1,
                mode: 0,
                side: 0,
                amount: 40_000,
                limit: Ratio {
                    quote: 150,
                    base: 100,
                },
                kind: 0,
            }),
        )
        .unwrap();
    chain.next_block(T0 + 2);
    let theirs = json!({ "me": { "orders": { "edges": [{ "node": { "id": 1, "market": 1 } }] } } });
    for asked in [NUMBER, LONG] {
        let text = format!("query {{ me(user: \"{asked}\") {ORDERS} }}");
        assert_eq!(
            said(&mut chain, Some(LONG), &text)["data"],
            theirs,
            "asked as {asked}"
        );
        // Another reader, and nobody: refused, and the account is named by the text of its number.
        for reader in [Some("bob"), None] {
            let refused = said(&mut chain, reader, &text);
            assert_eq!(
                (
                    &refused["data"],
                    refused["errors"][0]["message"].as_str()
                ),
                (
                    &Value::Null,
                    Some("permission denied: this is answered to '#lahl5g6q6hxia' only, signed in to ex")
                ),
                "asked as {asked} by {reader:?}"
            );
        }
    }
    // (Bob's own root is bob's, and holds no order.)
    let bobs = format!("query {{ me(user: \"bob\") {ORDERS} }}");
    assert_eq!(
        said(&mut chain, Some("bob"), &bobs)["data"],
        json!({ "me": { "orders": { "edges": [] } } })
    );
}

/// The accounts of a transfer are written as the texts of their numbers:
/// the exchange's is its name, the person's is `#...`.
#[test]
fn a_transfers_accounts_are_the_texts_of_their_numbers() {
    let mut chain = chain();
    chain.tokens.links.insert("ex".into());
    chain
        .transfer(
            LONG,
            1,
            &Address::wallet(LONG),
            &Address::spot(LONG),
            500,
            "deposit",
        )
        .unwrap();
    chain.next_block(T0 + 2);
    let text = format!(
        "query {{ me(user: \"{NUMBER}\") {{ transfers(limit: 10) {{ rows {{ by from {{ trustee beneficiary kind }} to {{ trustee beneficiary kind }} amount }} }} }} }}"
    );
    assert_eq!(
        said(&mut chain, Some(LONG), &text)["data"]["me"]["transfers"]["rows"],
        json!([{
            "by": NUMBER,
            "from": { "trustee": NUMBER, "beneficiary": NUMBER, "kind": 0 },
            "to": { "trustee": "ex", "beneficiary": NUMBER, "kind": 16 },
            "amount": 500
        }])
    );
}
