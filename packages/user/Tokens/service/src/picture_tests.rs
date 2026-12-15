//! THE PICTURE AGAINST THE CHAIN: the token wallet's client plugin, linked
//! into the test, with the token service and its query service on a
//! tester chain (`picture_tests/bridge.rs` plays the plugin's host).
//!
//! The plugin answers a compiled query (pql) from its own memory where it
//! holds all the query selects, and what it answers must be, byte for
//! byte, what the query service answers the same query for the same
//! account: after the first read, and after any transactions whose events
//! the plugin was sent.

#![allow(non_snake_case)]

mod bridge;

use crate::{Address, Wrapper};
use bridge::Host;
use psibase::services::token_types::{Precision, Quantity};
use psibase::{account, AccountNumber, Chain, Memo, Push};
use psibase_client_plugin::host::{GRAPHQL, PQL, PQL_SCHEMA};
use tokens_client_plugin::__dispatcher as plugin;

const TOKENS: AccountNumber = Wrapper::SERVICE;

/// A query's text compiled against the schema the query service
/// publishes: the body a client posts to `/pql`.
struct Compiler {
    schema: psio::graphql::GqlSchema,
    /// How an account's name and the like are written in a query's text.
    handlers: psio::pssz::dynamic::json::CustomHandlers,
}

impl Compiler {
    fn new(chain: &Chain) -> Compiler {
        let bytes: Vec<u8> = chain
            .get(TOKENS, "/pql-schema")
            .expect("the schema")
            .body
            .into();
        Compiler {
            schema: psio::graphql::service::Published::from_bytes(&bytes)
                .expect("a schema")
                .schema,
            handlers: psibase::schema_handlers(),
        }
    }
    fn compile(&self, text: &str) -> (psio::graphql::Query, Vec<u8>) {
        let query = psio::graphql::Query::new(
            &self.schema,
            text,
            None,
            &psio::graphql::Variables::default(),
            Some(&self.handlers),
        )
        .unwrap_or_else(|e| panic!("{text}: {}", e.message));
        let body = psio::graphql::service::request(&query).expect("a request");
        (query, body)
    }
    /// An answer as JSON, for a failure's words.
    fn words(&self, query: &psio::graphql::Query, answer: &[u8]) -> String {
        query
            .response_json(&self.schema, Some(&self.handlers), answer)
            .unwrap_or_else(|e| format!("(unreadable: {e})"))
    }
}

/// How often the plugin asked its host for a compiled query, and for
/// anything else of its service, since `from`.
fn asked(host: &Host, from: usize) -> (usize, usize) {
    let since = &host.asked[from..];
    let pql = since.iter().filter(|kind| *kind == PQL).count();
    (pql, since.len() - pql)
}

/// The plugin's answer to `text`, held to the query service's. Returns
/// how often the plugin asked its host: (the compiled query, anything else).
fn same(host: &mut Host, compiler: &Compiler, text: &str, at: &str) -> (usize, usize) {
    let (query, body) = compiler.compile(text);
    let from = host.asked.len();
    let plugins: Vec<u8> = host
        .call("pql", psio::to_pssz(&(body.clone(),)))
        .unwrap_or_else(|e| panic!("{at}: the plugin refused {text}: {e}"));
    let asked = asked(host, from);
    let services = host.service_says(PQL, &body);
    assert!(
        plugins == services,
        "{at}: the plugin's answer is not the query service's for {text}\n  plugin  ({} asked of the node): {}\n  service: {}",
        asked.0,
        compiler.words(&query, &plugins),
        compiler.words(&query, &services),
    );
    asked
}

fn memo(text: &str) -> Memo {
    Memo::new(text.into()).unwrap()
}

fn send(chain: &Chain, token: u32, from: AccountNumber, to: Address, amount: u64, note: &str) {
    Wrapper::push_from(chain, from)
        .transfer(
            token,
            Address::own(from),
            to,
            Quantity::new(amount),
            memo(note),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap_or_else(|e| panic!("{note}: {e:#}"));
}

/// The address of the one transfer of `sender`'s that waits for `receiver`.
fn waiting(chain: &Chain, token: u32, sender: AccountNumber, receiver: AccountNumber) -> Address {
    let login = chain.login(sender, TOKENS).unwrap();
    let reply: serde_json::Value = chain
        .graphql_auth(
            TOKENS,
            &format!(
                "query {{ heldByMe(user: \"{sender}\", tokenId: {token}) {{ edges {{ node {{ beneficiary kind tag }} }} }} }}"
            ),
            &login,
        )
        .unwrap();
    let rows = reply["data"]["heldByMe"]["edges"]
        .as_array()
        .unwrap()
        .clone();
    let row = rows
        .iter()
        .map(|edge| &edge["node"])
        .find(|node| node["kind"] == 1 && node["beneficiary"] == receiver.to_string())
        .unwrap_or_else(|| panic!("nothing of {sender}'s waits for {receiver}: {reply}"));
    Address {
        trustee: sender,
        beneficiary: receiver,
        kind: 1,
        tag: row["tag"].as_str().unwrap().to_string(),
    }
}

/// alice's token, minted to her; bob and carol exist and have done nothing.
fn a_chain_with_a_token(chain: &Chain) -> u32 {
    for account in [account!("alice"), account!("bob"), account!("carol")] {
        chain.new_account(account).unwrap();
    }
    let a = Wrapper::push_from(chain, account!("alice"));
    let token = a
        .create(Precision::new(4).unwrap(), Quantity::new(1_000_000_000))
        .get()
        .unwrap();
    a.mint(token, Quantity::new(10_000_000), memo("minted"))
        .get()
        .unwrap();
    token
}

/// Every member of every row of the account's two lists, each with its
/// token's details.
fn wallet(user: AccountNumber) -> String {
    const ROW: &str =
        "edges { cursor node { tokenId trustee beneficiary kind tag amount terms orders \
        token { id precision flags issuer issued retired maxIssued symbol issuerName } } } \
        pageInfo { hasNextPage hasPreviousPage }";
    format!("query {{ mine(user: \"{user}\") {{ {ROW} }} heldByMe(user: \"{user}\") {{ {ROW} }} }}")
}

/// A SELECTION IS ANSWERED FROM WHAT IS HELD, whichever members it picks;
/// what is not held sends the whole query to the service, once, and is
/// held from then on.
///
/// THE FAULTS: a read that goes to the node though the picture holds what
/// it selects (the counts); a member answered from memory with another
/// value than the service's, or one the picture does not hold answered
/// with a default (the equality).
#[psibase::test_case(packages("Tokens"))]
fn the_picture_answers_a_query_from_memory_when_all_it_selects_is_held(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
    let token = a_chain_with_a_token(&chain);
    send(
        &chain,
        token,
        alice,
        Address::own(bob),
        70_000,
        "seven, which waits",
    );
    // A token alice has nothing of: carol's.
    let c = Wrapper::push_from(&chain, carol);
    let other = c
        .create(Precision::new(2).unwrap(), Quantity::new(5_000))
        .get()?;
    c.mint(other, Quantity::new(1_200), memo("carol's")).get()?;

    let compiler = Compiler::new(&chain);
    tokens_client_plugin::state::as_new();
    let mut host = Host::start(&chain, plugin, TOKENS, alice);
    let rows = |members: &str| {
        format!(
            "query {{ mine(user: \"alice\") {{ edges {{ node {{ {members} }} }} }} heldByMe(user: \"alice\") {{ edges {{ node {{ {members} }} }} }} }}"
        )
    };

    // q1: two members of the rows. q2 and q3: each of them alone. All are
    // of rows the plugin read when it started (its one subscription): none
    // is asked of the node.
    let q1 = same(&mut host, &compiler, &rows("amount terms"), "q1");
    let q2 = same(&mut host, &compiler, &rows("amount"), "q2");
    let q3 = same(&mut host, &compiler, &rows("terms"), "q3");
    println!("PICTURE q1 (amount, terms): {q1:?} asked of the node; q2 (amount): {q2:?}; q3 (terms): {q3:?}");
    assert_eq!(
        (q1, q2, q3),
        ((0, 0), (0, 0), (0, 0)),
        "asked of the node for rows that are held"
    );

    // q4 adds what is NOT held: the details of a token nothing of alice's
    // mentions. The whole query goes to the service, once.
    let q4 = same(
        &mut host,
        &compiler,
        &format!("query {{ mine(user: \"alice\") {{ edges {{ node {{ amount }} }} }} token(tokenId: {other}) {{ precision issuer }} }}"),
        "q4",
    );
    println!("PICTURE q4 (rows and a token not held): {q4:?} asked of the node (the query whole; then the token, read into the picture)");
    assert_eq!(q4.0, 1, "q4 went to the service {} times", q4.0);
    // From then on that token is held: the members q4 selected, each
    // alone, and one it did not select.
    let q5 = same(
        &mut host,
        &compiler,
        &format!("query {{ token(tokenId: {other}) {{ precision }} }}"),
        "q5",
    );
    let q6 = same(
        &mut host,
        &compiler,
        &format!("query {{ token(tokenId: {other}) {{ issuer }} }}"),
        "q6",
    );
    let q7 = same(
        &mut host,
        &compiler,
        &format!("query {{ token(tokenId: {other}) {{ issued maxIssued }} }}"),
        "q7",
    );
    println!("PICTURE after q4: q5 (precision): {q5:?}; q6 (issuer): {q6:?}; q7 (issued, not selected by q4): {q7:?}");
    assert_eq!(
        (q5, q6, q7),
        ((0, 0), (0, 0), (0, 0)),
        "asked of the node for a token that is held"
    );

    // And it is kept current by the service's events: carol mints more.
    c.mint(other, Quantity::new(300), memo("more")).get()?;
    host.deliver();
    let q8 = same(
        &mut host,
        &compiler,
        &format!("query {{ token(tokenId: {other}) {{ issued }} }}"),
        "after carol minted",
    );
    println!("PICTURE after a mint of that token: {q8:?} asked of the node");
    assert_eq!(
        q8,
        (0, 0),
        "asked of the node for a token the events keep current"
    );

    // A field the picture has no place for goes to the service whole,
    // every time, and is answered as the service answers it.
    let stats = format!("query {{ holder(tokenId: {token}, account: \"bob\") mine(user: \"alice\") {{ edges {{ node {{ amount }} }} }} }}");
    let q9 = same(
        &mut host,
        &compiler,
        &stats,
        "a field that is not the picture's",
    );
    let q10 = same(&mut host, &compiler, &stats, "the same again");
    println!("PICTURE a field the picture does not hold: {q9:?}, and again {q10:?}");
    assert_eq!((q9.0, q10.0), (1, 1));
    let _ = GRAPHQL;
    let _ = PQL_SCHEMA;
    Ok(())
}

/// One sequence of transfers between alice and bob (a send that waits, an
/// acceptance and a claim, a send that is refused, a send that lands, one
/// back, a mint), with the plugin signed in as `me` and sent each block's
/// events: after every step its answer for the whole wallet is the query
/// service's, and none of it was asked of the node.
fn the_plugin_follows(chain: &Chain, me: AccountNumber) {
    let (alice, bob) = (account!("alice"), account!("bob"));
    let token = a_chain_with_a_token(chain);
    let compiler = Compiler::new(chain);
    tokens_client_plugin::state::as_new();
    let mut host = Host::start(chain, plugin, TOKENS, me);
    let text = wallet(me);
    let mut steps = 0;
    let mut check = |host: &mut Host, at: &str| {
        host.deliver();
        let asked = same(host, &compiler, &text, at);
        assert_eq!(asked.0, 0, "{at}: the plugin asked the node for the wallet");
        steps += 1;
    };
    check(&mut host, "at the start");

    send(
        chain,
        token,
        alice,
        Address::own(bob),
        100_000,
        "ten, which waits",
    );
    check(&mut host, "a send that waits");

    Wrapper::push_from(chain, bob).accept(token).get().unwrap();
    check(&mut host, "bob accepted the token");

    let held = waiting(chain, token, alice, bob);
    Wrapper::push_from(chain, bob)
        .transfer(
            token,
            held,
            Address::own(bob),
            Quantity::new(100_000),
            memo("claimed"),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap();
    check(&mut host, "bob claimed it");

    send(
        chain,
        token,
        alice,
        Address::own(bob),
        70_000,
        "seven, which waits",
    );
    check(&mut host, "a second send that waits");
    let held = waiting(chain, token, alice, bob);
    Wrapper::push_from(chain, bob)
        .transfer(
            token,
            held,
            Address::own(alice),
            Quantity::new(70_000),
            memo("no, thanks"),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap();
    check(&mut host, "bob refused it");

    Wrapper::push_from(chain, bob)
        .setState(token, tokens_core::State::Accept as u8)
        .get()
        .unwrap();
    send(
        chain,
        token,
        alice,
        Address::own(bob),
        50_000,
        "five, which lands",
    );
    check(&mut host, "a send that lands");

    // Two in one block, and one back.
    send(chain, token, alice, Address::own(bob), 10_000, "one");
    send(chain, token, bob, Address::own(alice), 30_000, "three back");
    check(&mut host, "one more, and three back");

    Wrapper::push_from(chain, alice)
        .mint(token, Quantity::new(5_000), memo("more"))
        .get()
        .unwrap();
    check(&mut host, "a mint");
    println!("PICTURE as {me}: {steps} steps, the plugin's wallet equal to the query service's at each, none asked of the node");
}

/// THE FAULTS: an event that is not addressed to one of the two sides (its
/// picture stays as it was); a fold in the plugin that differs from what
/// the service did (a transfer that waits not put where it waits).
#[psibase::test_case(packages("Tokens"))]
fn the_senders_picture_follows_the_chain(chain: psibase::Chain) -> Result<(), psibase::Error> {
    the_plugin_follows(&chain, account!("alice"));
    Ok(())
}

#[psibase::test_case(packages("Tokens"))]
fn the_receivers_picture_follows_the_chain(chain: psibase::Chain) -> Result<(), psibase::Error> {
    the_plugin_follows(&chain, account!("bob"));
    Ok(())
}
