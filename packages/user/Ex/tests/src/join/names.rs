//! A PERSON WHOSE NAME IS HASHED, on the real chain (long account names,
//! gofractally/psibase#2608).
//!
//! An account is a number. A name the coding does not hold is hashed: its
//! number does not give the spelling back, and the text of the number is
//! `#` and 13 characters. The services write an account as that text (an
//! event's `account` is the number itself), and the token service's wallet
//! takes an address's accounts as spellings. Here such a person is made on
//! the chain under their spelling and trades through the plugin: what the
//! plugin, the rig and the mock hold of them they hold by NUMBER.

use super::super::bench::acct;
use super::played;
use super::rig::Rig;
use super::*;
use ex_client_plugin::api::{state, OrderInput, RatioInput};
use ex_client_plugin::memo::{self, what};
use ex_client_plugin::wire;
use psibase::*;
use serde_json::Value;

/// A name whose number does not give it back.
const LONG: &str = "tkbznonku";
/// The text of that number.
const NUMBER: &str = "#lahl5g6q6hxia";

fn digits(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

/// One intent of the person's view. The transaction the plugin built goes
/// to the chain as it is and, unpacked by the rig, to the mock (a payment
/// with the wallet's memo, as the chain has it); it must be applied (and,
/// the rig, the chain's events must be the model's, byte for byte).
fn intent(rig: &mut Rig, method: &str, body: Vec<u8>) {
    let receipt = rig.intent(method, body);
    assert_eq!(receipt.state, state::APPLIED, "{method}: {receipt:?}");
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_person_whose_name_is_hashed_trades_through_the_plugin_over_the_chain(
    chain: Chain,
) -> Result<(), Error> {
    let mut rig = Rig::new(chain);
    let people = [LONG, CAROL];
    for person in people {
        rig.person(person);
    }
    let (base, quote) = (rig.token(4), rig.token(2));
    for person in people {
        for token in [base, quote] {
            rig.give(person, token, 1_500_000_000);
            rig.deposit(person, token, 1_000_000_000);
        }
    }
    rig.act(
        CAROL,
        &model::Action::CreateMarket {
            base,
            quote,
            base_amount: 10_000_000,
            quote_amount: 20_000_000,
            fee_ppm: 3000,
        },
    )
    .unwrap();

    // THROUGH THE PLUGIN: a deposit (the wallet is given the spelling), an
    // ask that rests, a withdrawal.
    rig.sign_in(LONG);
    let orders = rig.open("{ orders { id market remaining open } }", "{}");
    let balances = rig.open(
        &format!("{{ balances(tokens: [{base}]) {{ wallet spot }} }}"),
        "{}",
    );
    rig.roll();
    intent(
        &mut rig,
        "deposit",
        psio::to_pssz(&(base, 12_345u64, "SPOT".to_string(), None::<u32>, false)),
    );
    let ask = OrderInput {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 40_000,
        limit: RatioInput {
            quote: 260,
            base: 100,
        },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    };
    intent(&mut rig, "place_limit", psio::to_pssz(&(ask,)));
    intent(&mut rig, "withdraw", psio::to_pssz(&(base, 345u64)));
    rig.roll();

    // THEIR ORDER, by the chain's own event, which names the account by
    // its number.
    let shown = rig.latest(&orders);
    let theirs: Vec<u64> = shown["data"]["orders"]
        .as_array()
        .unwrap_or_else(|| panic!("the orders: {shown}"))
        .iter()
        .map(|order| digits(&order["remaining"]))
        .collect();
    assert_eq!(theirs, [40_000], "their order: {shown}");

    // THEIR BALANCES as the view is shown them: the rows the real token
    // service answers for the account (it writes an account as the text of
    // its number), against the chain's own figures for that number.
    let account = acct(LONG);
    let shown = rig.latest(&balances);
    let said = &shown["data"]["balances"][0];
    assert_eq!(
        (said["spot"].clone(), said["wallet"].clone()),
        (
            Value::from(rig.b.spot(account, base)),
            Value::from(rig.b.wallet(account, base))
        ),
        "their balances: {shown}"
    );

    // THE PERSON'S ROOT, asked as the plugin asks it (under the text of the
    // number): answered to the person by the service as by the mock, and
    // refused to another by both, in the same words, which name the number.
    let text = wire::mine_query(played::number(LONG));
    rig.both("mine", Some(LONG), &text);
    rig.both("mine, asked by another", Some(CAROL), &text);
    let words = format!("permission denied: this is answered to '{NUMBER}' only, signed in to ex");
    assert_eq!(
        (rig.refusals.clone(), rig.differences.clone()),
        (
            vec![("mine, asked by another".to_string(), words.clone(), words)],
            Default::default()
        )
    );

    // THE TOKEN SERVICE'S LOG of the exchange's transfers with people, row
    // by row the mock's; and read by the plugin's reader for this person,
    // their own deposits and their withdrawal are theirs (newest first).
    let log = super::wire::the_token_services_log_is_the_mocks(&mut rig, &people);
    let (me, ex) = (played::number(LONG), played::number("ex"));
    let own: Vec<(String, u64, bool)> = log
        .iter()
        .map(|row| memo::decode(row, me, ex).entry)
        .filter(|entry| entry.what == what::DEPOSIT || entry.what == what::WITHDRAW)
        .map(|entry| (entry.what, entry.amount, entry.incoming))
        .collect();
    assert_eq!(
        own,
        [
            (what::WITHDRAW.to_string(), 345, false),
            (what::DEPOSIT.to_string(), 12_345, true),
            (what::DEPOSIT.to_string(), 1_000_000_000, true),
            (what::DEPOSIT.to_string(), 1_000_000_000, true)
        ]
    );
    rig.b.sound();
    Ok(())
}
