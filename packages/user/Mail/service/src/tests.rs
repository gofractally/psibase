//! The notices on a tester chain: who writes one, who deletes it, and who
//! is told of it. (Run by `cargo psibase test`, ctest `rs-test-Mail`.)
#![allow(non_snake_case)]

use crate::tables::*;
use crate::Wrapper;
use psibase::*;

const MAIL: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");

macro_rules! error {
    ($result:expr) => {
        $result.trace.error_text().unwrap_or_default()
    };
}

fn people(chain: &Chain) {
    for who in [ALICE, BOB, CAROL] {
        chain.new_account(who).unwrap();
    }
}

fn notices() -> Vec<(AccountNumber, AccountNumber)> {
    NoticeTable::with_service(MAIL)
        .get_index_pk()
        .iter()
        .map(|notice| (notice.to, notice.from))
        .collect()
}

/// One request of the query service's pql doors, with `login` (empty: as nobody): the reply's bytes.
/// `through`: asked at that app's host, under `/proxy/mail/`, as that app's page would ask it.
fn door(
    chain: &Chain,
    login: &str,
    through: Option<AccountNumber>,
    post: psio::graphql::Post,
) -> Result<Vec<u8>, String> {
    let mut headers = Vec::new();
    if !login.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {login}")));
    }
    let at = through.unwrap_or(MAIL);
    let under = through
        .map(|_| format!("/proxy/{MAIL}"))
        .unwrap_or_default();
    let (method, target, body) = match post {
        psio::graphql::Post::Schema => ("GET", "/pql-schema", Vec::new()),
        psio::graphql::Post::Query(body) => ("POST", "/pql", body.to_vec()),
    };
    let content = if method == "POST" {
        "application/octet-stream"
    } else {
        ""
    };
    let reply = chain
        .http(&HttpRequest {
            host: format!("{at}.psibase.io"),
            method: method.into(),
            target: format!("{under}{target}").into(),
            contentType: content.into(),
            body: body.into(),
            headers,
        })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`), sent as pql, the only form the service takes (as Chat's tests
/// send theirs): psio's client fetches the schema the service publishes, compiles the text against it,
/// posts the compiled query to `/pql` and writes the pssz answer out as a GraphQL response. The data.
fn ask_through(
    chain: &Chain,
    user: Option<AccountNumber>,
    through: Option<AccountNumber>,
    query: &str,
) -> serde_json::Value {
    let login = user
        .map(|user| chain.login(user, through.unwrap_or(MAIL)).unwrap())
        .unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| door(chain, &login, through, post),
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    let reply: serde_json::Value =
        serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"));
    assert!(reply.get("errors").is_none(), "{reply}");
    reply["data"].clone()
}

/// The answer to a query asked by `user` (None: nobody signed in).
fn ask(chain: &Chain, user: Option<AccountNumber>, query: &str) -> serde_json::Value {
    ask_through(chain, user, None, query)
}

/// The same question asked through another app's host, where `user` is signed in: the node hands it on
/// as a request from nobody.
fn passed_on(
    chain: &Chain,
    through: AccountNumber,
    user: AccountNumber,
    query: &str,
) -> serde_json::Value {
    ask_through(chain, Some(user), Some(through), query)
}

#[psibase::test_case(packages("Mail"))]
fn one_notice_for_a_pair(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    assert!(notices().is_empty());
    // The refusals.
    assert!(error!(Wrapper::push_from(&chain, ALICE).notify(ALICE)).contains("another account"));
    assert!(
        error!(Wrapper::push_from(&chain, ALICE).notify(account!("nobody")))
            .contains("no such account")
    );
    assert!(notices().is_empty());

    // The sender's own, and one however often it is sent.
    Wrapper::push_from(&chain, ALICE).notify(BOB).get()?;
    chain.finish_block();
    Wrapper::push_from(&chain, ALICE).notify(BOB).get()?;
    Wrapper::push_from(&chain, CAROL).notify(BOB).get()?;
    Wrapper::push_from(&chain, BOB).notify(ALICE).get()?;
    assert_eq!(notices(), vec![(ALICE, BOB), (BOB, ALICE), (BOB, CAROL)]);

    // Only the receiver deletes: a clear names senders AT THE ONE WHO CLEARS.
    Wrapper::push_from(&chain, ALICE).clear(vec![BOB]).get()?;
    assert_eq!(
        notices(),
        vec![(BOB, ALICE), (BOB, CAROL)],
        "alice cleared bob's notice at alice, not her own at bob"
    );
    Wrapper::push_from(&chain, CAROL)
        .clear(vec![ALICE, BOB])
        .get()?;
    assert_eq!(
        notices(),
        vec![(BOB, ALICE), (BOB, CAROL)],
        "nothing was at carol"
    );
    Wrapper::push_from(&chain, BOB).clear(vec![ALICE]).get()?;
    assert_eq!(notices(), vec![(BOB, CAROL)]);
    assert!(
        error!(Wrapper::push_from(&chain, BOB).clear(vec![ALICE; 201])).contains("at most 200")
    );
    Ok(())
}

#[psibase::test_case(packages("Mail"))]
fn a_notice_is_told_to_its_two_accounts(chain: psibase::Chain) -> Result<(), psibase::Error> {
    people(&chain);
    Wrapper::push_from(&chain, ALICE).notify(BOB).get()?;
    Wrapper::push_from(&chain, CAROL).notify(BOB).get()?;
    chain.finish_block();
    let all = "query { notices { from hasNextPage endCursor } }";

    // The receiver: who has letters for it.
    let bob = ask(&chain, Some(BOB), all);
    assert_eq!(
        bob["notices"]["from"],
        serde_json::json!(["alice", "carol"])
    );
    assert_eq!(bob["notices"]["hasNextPage"], false);
    let after = ask(
        &chain,
        Some(BOB),
        "query { notices(after: \"alice\") { from } }",
    );
    assert_eq!(after["notices"]["from"], serde_json::json!(["carol"]));
    // A sender: whether its own notice is there. Of another's it is told nothing.
    assert_eq!(
        ask(&chain, Some(ALICE), "query { noticed(to: \"bob\") }")["noticed"],
        true
    );
    assert_eq!(
        ask(&chain, Some(ALICE), "query { noticed(to: \"carol\") }")["noticed"],
        false
    );
    assert_eq!(
        ask(&chain, Some(ALICE), all)["notices"]["from"],
        serde_json::json!([])
    );

    // Nobody signed in, and a request another app's page passed on: nothing.
    assert_eq!(
        ask(&chain, None, all)["notices"]["from"],
        serde_json::json!([])
    );
    assert_eq!(
        ask(&chain, None, "query { noticed(to: \"bob\") }")["noticed"],
        false
    );
    let through = passed_on(&chain, account!("accounts"), BOB, all);
    assert_eq!(through["notices"]["from"], serde_json::json!([]));
    Ok(())
}
