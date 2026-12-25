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
const GROUPS: &str = include_str!("../../ui/src/queries/groups.graphql");
const FIGURES: &str = include_str!("../../ui/src/queries/figures.graphql");
const TOKEN_LIST: &str = include_str!("../../ui/src/queries/tokenList.graphql");
const OWN_NAMES: &str = include_str!("../../ui/src/queries/ownNames.graphql");

/// Every query of the page that reads a token's details (the page holds
/// each answer to one shape, `zTokenInfo`: a member the query does not
/// select is not there, and the page then has no token at all).
const TOKEN_READERS: [(&str, &str); 10] = [
    ("wallet", WALLET),
    ("tokens", TOKENS),
    ("groups", GROUPS),
    ("figures", FIGURES),
    ("tokenList", TOKEN_LIST),
    ("token", TOKEN),
    (
        "findToken",
        include_str!("../../ui/src/queries/findToken.graphql"),
    ),
    (
        "issuedTokens",
        include_str!("../../ui/src/queries/issuedTokens.graphql"),
    ),
    (
        "keptByIssuer",
        include_str!("../../ui/src/queries/keptByIssuer.graphql"),
    ),
    (
        "acceptance",
        include_str!("../../ui/src/queries/acceptance.graphql"),
    ),
];
const TOKEN: &str = include_str!("../../ui/src/queries/token.graphql");

/// WHETHER A TOKEN KEEPS A RECORD OF ITS TRANSFERS is part of what the
/// page reads of a token, and is said again when the chain changes it:
/// the issuer's page offers "Keep a record from now on" from it, and
/// stops offering it when the record is on, with nothing asked again.
///
/// The faults this catches: a query of the page that reads a token's
/// details without this member (the page's shape of a token requires it:
/// every token the query answers is then refused by the page); the
/// plugin not saying the setting again when it changes.
#[test]
fn a_token_as_the_page_reads_it_says_whether_it_keeps_a_record_of_its_transfers() {
    let subscription = start();
    answer(subscription, 40);
    let token = Prepared::new(TOKEN);
    let page = open(7, token.request(r#"{"id":1}"#));
    let said = token.read(&item(page).answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    assert_eq!(
        said["data"]["token"]["keepsHistory"],
        serde_json::Value::Bool(false),
        "{said}"
    );
    // Its issuer turns the record on (settings 16 | 8): said again.
    block(
        subscription,
        41,
        vec![Event::TokenFlagsSet {
            token: 1,
            flags: 24,
        }],
    );
    let said = token.read(&last(page).answer);
    assert_eq!(
        (
            &said["data"]["token"]["issuerSeesAll"],
            &said["data"]["token"]["keepsHistory"]
        ),
        (
            &serde_json::Value::Bool(true),
            &serde_json::Value::Bool(true)
        ),
        "{said}"
    );
    // And every other query that reads a token's details reads it too,
    // wherever it reads them.
    for (name, text) in TOKEN_READERS {
        Prepared::new(text);
        assert_eq!(
            (name, text.matches(" keepsHistory ").count()),
            (name, text.matches(" issuerSeesAll ").count()),
            "each token a query of the page reads says whether it keeps a record"
        );
        assert!(text.contains(" issuerSeesAll "), "{name} reads no token");
    }
}

#[test]
fn the_pages_figures_query_and_its_answer() {
    let subscription = start();
    answer(subscription, 40);
    let figures = Prepared::new(FIGURES);
    kept("figures.request", &figures.request("{}"));
    let page = open(7, figures.request("{}"));
    let answered = item(page);
    let said = figures.read(&answered.answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    assert_eq!(
        said["data"]["figures"]["edges"][0]["node"]["token"]["label"],
        "psi"
    );
    kept("figures.answer", &answered.answer);
}

/// THE PERSON'S OWN LIST as the page reads it (`tokenList`, `ownNames`):
/// as it comes, and after the person named a token and grouped the list
/// by issuer. Three tokens of two issuers: psi in the user's balance, a
/// bond of psi's that psi keeps for the user, and bob's gold.
#[test]
fn the_pages_token_list_query_and_its_answers() {
    let token = |id: u32, issuer: &str, name: &str| {
        format!(
            r#"{{"id":{id},"precision":4,"flags":0,"issuer":"{issuer}","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"{name}"}}"#
        )
    };
    let row = |trustee: &str, kind: u8, amount: u64, id: u32, token: String| {
        format!(
            r#"{{"node":{{"tokenId":{id},"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"0","amount":"{amount}","terms":3,"orders":0,"token":{token}}}}}"#
        )
    };
    let subscription = start();
    answer_with(
        subscription,
        40,
        &format!(
            r#"{{"data":{{"mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
            row("alice", 0, 980000, 1, token(1, "psi", "psi")),
            row("psi", 16, 900000000, 5, token(5, "psi", "b2612201530")),
            row("alice", 0, 12500, 7, token(7, "bob", "gold")),
        ),
    );
    let list = Prepared::new(TOKEN_LIST);
    let request = list.request(r#"{"search":""}"#);
    kept("tokenList.request", &request);
    let page = open(7, request);
    let answered = item(page);
    let said = list.read(&answered.answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    assert_eq!(
        said["data"]["tokenList"]["groups"][0]["tokens"][1]["tokenName"], "psi.b2612201530",
        "{said}"
    );
    kept("tokenList.answer", &answered.answer);

    let names = Prepared::new(OWN_NAMES);
    let request = names.request(r#"{"tokens":[5,1]}"#);
    kept("ownNames.request", &request);
    let naming = open(8, request);
    let _ = item(naming);

    // The person names the bond, puts gold first and groups by issuer.
    let call = |n: u64, method: &str, body: Vec<u8>| {
        call_as(n, VIEW, "tokens", method, body).expect(method);
    };
    call(
        900,
        "name_token",
        psio::to_pssz(&(5u32, "Roof fund".to_string())),
    );
    call(901, "move_token", psio::to_pssz(&(7u32, 1u32, false)));
    call(902, "group_by_issuer", psio::to_pssz(&(true,)));
    let answered = last(page);
    let said = list.read(&answered.answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    assert_eq!(
        (
            &said["data"]["tokenList"]["groups"][0]["issuer"],
            &said["data"]["tokenList"]["groups"][1]["tokens"][1]["ownName"]
        ),
        (&serde_json::json!("bob"), &serde_json::json!("Roof fund")),
        "{said}"
    );
    kept("tokenList.arranged.answer", &answered.answer);
    let answered = last(naming);
    assert_eq!(
        names.read(&answered.answer)["data"]["ownNames"],
        serde_json::json!(["Roof fund", ""])
    );
    kept("ownNames.answer", &answered.answer);
}

/// THE APPROVAL PAGE'S OWN QUERY, as the page ships it, of the several
/// transfers of one action asked under one question
/// (gofractally/psibase#3230): every transfer is in the answer, as it was
/// recorded and in its order, and the members of ONE payment say nothing.
///
/// The faults this catches: the page's query not selecting the transfers
/// of a set, or `request` leaving them out of its answer (the page then
/// has a question with nothing in it, which it refuses to show); a set
/// answered with one of its transfers in the members of one payment.
#[test]
fn the_approval_pages_query_says_every_transfer_of_a_set() {
    use tokens_client_plugin::api::{Address, Payment};
    let subscription = start();
    answer(subscription, 40);
    let pays = |amount: &str, to: &str, memo: &str| Payment {
        token: 1,
        amount: amount.into(),
        from: Address::default(),
        to: Address::own(to),
        memo: memo.into(),
    };
    let set = vec![pays("2.5", "shop", "tea"), pays("3", "bank", "")];
    let asked = call_as(
        801,
        "shop",
        "shop",
        "request_payments",
        psio::to_pssz(&(9u64, set, String::new())),
    )
    .expect_err("the user has to decide");
    let id = asked.split(':').nth(1).unwrap().trim();
    let id = id.strip_prefix("tokens ").unwrap();

    let request = Prepared::new(include_str!("../../ui/src/queries/approveRequest.graphql"));
    let page = open(7, request.request(&format!(r#"{{"id":"{id}"}}"#)));
    let said = request.read(&item(page).answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    let own = |account: &str| {
        serde_json::json!({
            "trustee": account, "beneficiary": account, "kind": 0, "tag": 0, "name": ""
        })
    };
    let mut shown = said["data"]["request"].clone();
    assert_eq!(
        shown["payments"].take(),
        serde_json::json!([
            { "token": 1, "amount": "2.5000", "units": "25000",
              "from": own("alice"), "to": own("shop"), "memo": "tea" },
            { "token": 1, "amount": "3.0000", "units": "30000",
              "from": own("alice"), "to": own("bank"), "memo": "" },
        ]),
        "{said}"
    );
    assert_eq!(
        (
            &shown["id"],
            &shown["what"],
            &shown["state"],
            &shown["token"],
            &shown["amount"],
            &shown["units"],
            &shown["memo"],
        ),
        (
            &serde_json::json!(id),
            &serde_json::json!("payments"),
            &serde_json::json!("pending"),
            &serde_json::json!(0),
            &serde_json::json!(""),
            &serde_json::json!(""),
            &serde_json::json!(""),
        ),
        "{said}"
    );
}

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

/// One token's groups: alice's own balance, a payment that waits for her
/// (its tag past 2^53), what an exchange holds for her, and what she holds
/// for carol.
#[test]
fn the_pages_groups_query_and_its_answer() {
    let subscription = start();
    answer(subscription, 40);
    let groups = Prepared::new(GROUPS);
    let values = r#"{"token":1,"rows":100}"#;
    kept("groups.request", &groups.request(values));
    let page = open(7, groups.request(values));
    let row = |trustee: &str, beneficiary: &str, kind: u8, tag: u64, amount: u64, terms: u8| {
        format!(
            r#"{{"node":{{"tokenId":1,"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"{tag}","amount":"{amount}","terms":{terms},"orders":0}}}}"#
        )
    };
    let rows = format!(
        r#""mine":{{"edges":[{},{},{}],"pageInfo":{{"hasNextPage":false}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":77"#,
        row("alice", "alice", 0, 0, 1_000_000, 3),
        row("bob", "alice", 1, WAITING_TAG, 50_000, 0x43),
        row("exchange", "alice", 16, 0, 125_000, 0x23),
        row("alice", "carol", 16, 0, 20_000, 0x01),
    );
    // The token's two lists are one read; whatever else the plugin asks
    // of the node for them (what a waiting payment's sender wrote) is not
    // answered here, and the rows are shown without it.
    for _ in 0..8 {
        let asked = queries();
        if asked.is_empty() {
            break;
        }
        for (request, text) in asked {
            if text.contains("mine(user: \"alice\", tokenId: 1") {
                reply(request, OK, token_answer(&rows));
            } else {
                reply(
                    request,
                    psibase_client_plugin::envelope::ERROR,
                    psio::to_pssz(&"refused: not now".to_string()),
                );
            }
        }
    }
    let answered = last(page);
    let said = groups.read(&answered.answer);
    assert_eq!(said["errors"], serde_json::Value::Null, "{said}");
    let g = &said["data"]["groups"];
    assert_eq!(g["title"], "psi");
    assert_eq!(g["heldForYou"]["rows"][0]["actions"][0]["label"], "Claim");
    assert_eq!(
        g["heldForYou"]["rows"][0]["actions"][0]["draft"]["tag"],
        WAITING_TAG.to_string()
    );
    assert_eq!(g["heldByYou"]["rows"][0]["party"], "carol");
    kept("groups.answer", &answered.answer);
}
