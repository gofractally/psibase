//! AN ACCOUNT IS A NUMBER (long account names, gofractally/psibase#2608).
//!
//! A name the coding does not hold is HASHED: the text of its number is `#`
//! and 13 characters, which is not the spelling the person signed in
//! under. About four in ten of the free names are so. The services write
//! an account as the text of its number (an event's `account` is the
//! number itself; an address of a transfer is its text), so a plugin that
//! held the person as their spelling and compared letters would not know
//! its own person's orders or transfers. The plugin holds the NUMBER and
//! compares numbers (`src/names.rs`); the one spelling it hands on is the
//! person's own, to the wallet, which takes an address's accounts as
//! spellings and refuses the `#` text.

mod common;
use common::*;
use ex_client_plugin::api::{state, OrderInput as Order, RatioInput};
use ex_client_plugin::picture::{Ev, Mine};
use psibase_client_plugin::AccountNumber;
use serde_json::{json, Value};

/// A name whose number does not give it back.
const LONG: &str = "tkbznonku";
/// The text of that number.
const NUMBER: &str = "#lahl5g6q6hxia";

const ORDERS: &str = "{ orders { id market remaining open expires } }";
const HISTORY: &str = "{ history(last: 100) { what token amount incoming } }";
const BALANCES: &str = "{ balances(tokens: [1]) { token { id } wallet spot } }";

/// One market (1: BASE/QUOTE) made by carol. The person with the hashed
/// name holds every token at the exchange and in their own balance, as
/// the three of `ledger()` do, and is signed in.
fn host() -> Host {
    let mut ledger = ledger();
    for id in [BASE, QUOTE, OTHER] {
        ledger
            .issue(&Address::spot(LONG), id, 1_000_000_000, terms::SPOT)
            .unwrap();
        ledger
            .issue(&Address::wallet(LONG), id, 500_000_000, terms::OWN)
            .unwrap();
    }
    let mut host = Host::on(ledger);
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 10_000_000,
            quote_amount: 20_000_000,
            fee_ppm: 3000,
            base_name: String::new(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    host.sign_in(LONG);
    host
}

/// A resting ask of 4.0000 at 2.60, with a time or without.
fn ask(expires: Option<u32>) -> Vec<u8> {
    psio::to_pssz(&(Order {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 40_000,
        limit: RatioInput {
            quote: 260,
            base: 100,
        },
        kind: "STANDARD".into(),
        expires,
        auto: false,
    },))
}

fn list(answer: &Value, field: &str) -> Vec<Value> {
    answer[field]
        .as_array()
        .unwrap_or_else(|| panic!("{field}: {answer}"))
        .clone()
}

#[test]
fn the_name_is_one_the_number_does_not_give_back() {
    let account = AccountNumber::from_text(LONG).unwrap();
    assert!(account.is_hashed());
    assert_eq!(account.text(), NUMBER);
    assert_eq!(AccountNumber::from_text(NUMBER), Some(account));
}

/// The service's `orderChanged` names the account by its NUMBER. The
/// person's own order comes into the picture by that event and nothing
/// else, and the expiration written before the transaction is bound to the
/// order the event named. What the plugin asks of the node for the person
/// it asks under the text of the number.
#[test]
fn the_persons_own_order_is_known_by_the_events_number_whatever_the_name_is_spelled() {
    let mut host = host();
    let orders = host.open(ORDERS);
    let asked = host.open_subscriptions().join("\n");
    assert!(
        asked.contains(&format!("me(user: \"{NUMBER}\")")) && !asked.contains(LONG),
        "the person's part is asked for by the text of their number: {asked}"
    );
    host.reads_taken();
    let expires = host.chain.time + 3600;
    let receipt = host.intent("place_limit", ask(Some(expires)));
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    host.block();
    let shown = list(&host.latest(&orders), "orders");
    assert_eq!(
        shown.len(),
        1,
        "their order, by the service's event: {shown:?}"
    );
    assert_eq!(
        (
            &shown[0]["expires"],
            host.table_len("Expiry"),
            host.table_len("Unbound")
        ),
        (&json!(expires), 1, 0),
        "the time is bound to the order the event named as theirs"
    );
    let reads = host.reads_taken();
    assert!(
        reads.iter().all(|read| !read.contains("me(user")),
        "by the event alone: nothing of the person's was read again: {reads:?}"
    );
}

/// The picture's own check (the node's is another: it sends an order's
/// event to that order's account only, so over a node this one is never
/// the only one). An `orderChanged` is folded into the person's orders
/// only if it names their NUMBER.
#[test]
fn an_order_event_is_the_persons_only_if_it_names_their_number() {
    let me = number(LONG);
    let mut mine = Mine {
        user: me,
        ..Mine::default()
    };
    let event = |account: u64, order: u64| Ev::OrderChanged {
        account,
        order,
        market: 1,
        side: 1,
        m: 260,
        x: -2,
        generation: 1,
        s: 40_000,
        acc0: 0,
        kind: 0,
        open: true,
    };
    mine.apply(1, &event(number("bob"), 7));
    mine.apply(1, &event(me, 8));
    assert_eq!(mine.orders.keys().copied().collect::<Vec<_>>(), [8]);
}

/// A deposit and a withdrawal name the person to the wallet by the
/// spelling they are signed in under (the wallet refuses the text of a
/// number), and both are lines of their history, READ BACK BY NUMBER: the
/// wallet answers the accounts of a transfer as TEXT, the same account by
/// its spelling or by the `#` text of its number, and promises no equal
/// text. However it writes her (both ways within every transfer; every
/// account by its number's text; every account by its spelling), her
/// history is the same.
#[test]
fn a_deposit_and_a_withdrawal_name_the_person_by_spelling_to_the_wallet_and_are_read_back_by_number(
) {
    let scene = |written: Written| -> Value {
        let mut host = host();
        host.wallet.written = written;
        let balances = host.open(BALANCES);
        let spot = host.latest(&balances)["balances"][0]["spot"]
            .as_u64()
            .unwrap();
        let receipt = host.intent(
            "deposit",
            psio::to_pssz(&(BASE, 12_345u64, "SPOT".to_string(), None::<u32>, false)),
        );
        assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
        host.block();
        let receipt = host.intent("withdraw", psio::to_pssz(&(BASE, 345u64)));
        assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
        host.block();
        assert_eq!(
            host.latest(&balances)["balances"][0]["spot"],
            json!(spot + 12_000)
        );
        // (What the wallet answers the exchange of her history, as this wallet writes it.)
        let page = with_page(
            host.chain
                .tokens
                .transfers_with(&host.chain.model.ledger, "ex", Some(LONG), 0, 100, None)
                .unwrap(),
            written,
        );
        let hers: Vec<&str> = page
            .rows
            .iter()
            .flat_map(|t| [t.from.beneficiary.as_str(), t.to.beneficiary.as_str()])
            .collect();
        assert_eq!(hers.len(), 4, "her deposit and her withdrawal: {hers:?}");
        assert_eq!(
            (hers.contains(&LONG), hers.contains(&NUMBER)),
            (written != Written::Numbers, written != Written::Spellings),
            "{written:?}: {hers:?}"
        );
        host.block_after(2);
        let history = host.open(HISTORY);
        host.latest(&history)["history"].clone()
    };
    for written in [Written::Mixed, Written::Numbers, Written::Spellings] {
        assert_eq!(
            scene(written),
            json!([
                { "what": "WITHDRAW", "token": 1, "amount": 345, "incoming": false },
                { "what": "DEPOSIT", "token": 1, "amount": 12_345, "incoming": true }
            ]),
            "{written:?}"
        );
    }
}

/// The wallet as the real one: an address that names an account by the
/// `#` text of its number is refused, whoever it is.
#[test]
fn the_played_wallet_refuses_an_address_written_with_the_text_of_a_number() {
    let mut host = host();
    let tx = 7;
    let mut txs = std::collections::BTreeMap::from([(tx, Vec::new())]);
    let ask = |to: (&str, &str)| tokens_client_api::api::args::request_payment {
        tx,
        token: BASE,
        amount: "1.0000".into(),
        from: tokens_client_api::Address::default(),
        to: tokens_client_api::Address {
            trustee: to.0.into(),
            beneficiary: to.1.into(),
            kind: api::SPOT_KIND,
            tag: 0,
            ..tokens_client_api::Address::default()
        },
        memo: "deposit".into(),
        standing: None,
        back: "/".into(),
    };
    let mut answer = |to: (&str, &str)| {
        let envelope = psibase_client_plugin::envelope::Envelope {
            method: "request_payment".into(),
            body: psio::to_pssz(&ask(to)),
            ..Default::default()
        };
        let (kind, body) = wallet_answer(&mut host.wallet, &host.chain, LONG, &mut txs, &envelope);
        (kind, psio::from_pssz::<String>(&body).unwrap_or_default())
    };
    assert_eq!(
        answer(("ex", NUMBER)),
        (
            psibase_client_plugin::envelope::ERROR,
            "Use the account's full name.".to_string()
        )
    );
    assert_eq!(answer(("ex", LONG)).0, psibase_client_plugin::envelope::OK);
}

/// Home says who is signed in (`login`). The same person under the other
/// text of their number is the same person: nothing held of them is
/// dropped and nothing is asked again. (That another account is another
/// person, shown nothing of the one before, is `purse.rs`,
/// `another_person_or_nobody_is_not_shown_...`.)
#[test]
fn the_same_number_signed_in_again_under_its_other_text_is_the_same_person() {
    let mut host = host();
    let orders = host.open(ORDERS);
    assert_eq!(host.intent("place_limit", ask(None)).state, state::APPLIED);
    host.block();
    assert_eq!(list(&host.latest(&orders), "orders").len(), 1);
    host.subscribed_taken();
    host.reads_taken();
    host.becomes(NUMBER);
    assert_eq!(
        (host.subscribed_taken(), host.reads_taken()),
        (Vec::<String>::new(), Vec::<String>::new()),
        "the same person: nothing is asked of the node again"
    );
    assert!(
        host.answers(&orders)
            .iter()
            .all(|(_, _, answer)| answer["data"]["orders"].as_array().map(Vec::len) == Some(1)),
        "and their order is still theirs"
    );
}
