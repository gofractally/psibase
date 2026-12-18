//! The queries the wallet's own page ships (`ui/src/queries/*.graphql`,
//! prepared when the page is built) and what the plugin answers them: the
//! request's bytes and the answers of a played session are kept as files
//! beside the page's tests (`ui/src/fixtures/`), which make the same
//! request bytes with the page's own tools and read these very answers. A
//! change of the plugin's answers fails here until the files are written
//! again (`PSIO_WRITE_FIXTURES=1`), and the page's tests then run against
//! what the plugin now says.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::OK;
use tokens_core::events::Event;
use tokens_core::ledger::Addr;

const WALLET: &str = include_str!("../../ui/src/queries/wallet.graphql");
const TOKENS: &str = include_str!("../../ui/src/queries/tokens.graphql");

fn file(name: &str) -> String {
    format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn kept(name: &str, bytes: &[u8]) {
    let file = file(name);
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// bob sent alice 2.5 psi, and it waits (its tag is past 2^53: a page
/// must not read it through a float).
fn waits() -> Event {
    let (alice, bob) = (account("alice"), account("bob"));
    Event::Transferred {
        token: 1,
        seq: WAITING_TAG,
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr::tagged(bob, alice, tokens_core::kind::WAITING, WAITING_TAG),
        to_terms: tokens_core::terms::WAITING,
        amount: 25000,
        flags: 0,
        memo: "for you".into(),
        data: vec![],
        by: bob,
    }
}

const WAITING_TAG: u64 = 18_000_000_000_000_000_001;

#[test]
fn the_pages_wallet_query_and_its_answers() {
    let subscription = start();
    let wallet = Prepared::new(WALLET);
    kept("wallet.request", &wallet.request("{}"));
    let page = open(7, wallet.request("{}"));

    // Before the wallet's own first answer.
    let starting = item(page);
    assert_eq!(
        wallet.read(&starting.answer)["data"]["balances"],
        serde_json::Value::Null
    );
    kept("wallet.starting.answer", &starting.answer);

    // Answered, and a payment waits for alice.
    answer(subscription, 40);
    block(subscription, 41, vec![waits()]);
    let answered = last(page);
    let said = wallet.read(&answered.answer);
    assert_eq!(
        said["data"]["balances"]["edges"][0]["node"]["amount"],
        "100.0000"
    );
    assert_eq!(
        said["data"]["waiting"]["edges"][0]["node"]["tag"],
        WAITING_TAG.to_string()
    );
    assert_eq!(said["data"]["mentioned"][0]["label"], "psi");
    kept("wallet.answer", &answered.answer);
}

#[test]
fn the_pages_query_of_several_tokens_and_its_answer() {
    let subscription = start();
    answer(subscription, 40);
    let tokens = Prepared::new(TOKENS);
    kept("tokens.request", &tokens.request(r#"{"ids":[9,1,8]}"#));
    let page = open(7, tokens.request(r#"{"ids":[9,1,8]}"#));
    reply(queries()[0].0, OK, token_answer(r#""token":null"#));
    reply(
        queries()[0].0,
        OK,
        token_answer(
            r#""token":{"id":8,"precision":2,"flags":0,"issuer":"carol","issued":"0","retired":"0","maxIssued":"100","icon":null,"name":"gold"}"#,
        ),
    );
    let answered = item(page);
    assert_eq!(
        tokens.read(&answered.answer)["data"]["tokens"][0],
        serde_json::Value::Null
    );
    kept("tokens.answer", &answered.answer);
}
