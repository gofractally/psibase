//! THE PICTURE AGAINST THE CHAIN: the token wallet's client plugin, linked
//! into the test, with the token service and its query service on a tester
//! chain, held to the client-state audit's dynamic checks
//! (`client-state-audit`: it plays the plugin's host against the chain).
//!
//! - [`scenario`]: what the audit plays for Tokens, and [`KNOWN_FAILURES`]:
//!   the checks Tokens fails today, each with what it would take to pass.
//!   The list is held true both ways: a check that starts to fail, or one
//!   of these that starts to pass, fails the test.
//! - one negative test for each check: a fault that is to fail it, and
//!   does. The plugin's faults are `tokens_client_plugin::faults` (a
//!   feature only this crate's tests turn on); the others are put in by the
//!   harness, or by the scenario itself.
//! - a miss: a query for what is not held goes to the service whole, and
//!   is held after it.

#![allow(non_snake_case)]

use crate::{Address, Wrapper};
use crate::{Kind, Tag, Terms, TransferFlags};
use client_state_audit::{Budget, Faults, Host, Outcome, Report, Scenario, Step, Subsets};
use psibase::services::token_types::{Precision, Quantity};
use psibase::{account, AccountNumber, Chain, Memo, Push};
use psibase_client_plugin::host::PQL;
use tokens_client_plugin::__dispatcher as plugin;
use tokens_client_plugin::faults::{self, Fault};

const TOKENS: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const CAROL: AccountNumber = account!("carol");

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
            TransferFlags::NONE,
            Terms::NONE,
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
        kind: Kind(1),
        tag: tag_of(&row["tag"]),
    }
}

/// A tag as an answer written as text has it: bare where a JSON number
/// holds it exactly, else its decimal digits in quotes.
fn tag_of(value: &serde_json::Value) -> Tag {
    Tag(match value {
        serde_json::Value::String(digits) => digits.parse().expect("a tag's digits"),
        other => other.as_u64().expect("a tag is a number"),
    })
}

/// The addresses of every transfer of `sender`'s that waits for `receiver`, as the chain lists them.
fn all_waiting(
    chain: &Chain,
    token: u32,
    sender: AccountNumber,
    receiver: AccountNumber,
) -> Vec<Address> {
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
    reply["data"]["heldByMe"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| &edge["node"])
        .filter(|node| node["kind"] == 1 && node["beneficiary"] == receiver.to_string())
        .map(|node| Address {
            trustee: sender,
            beneficiary: receiver,
            kind: Kind(1),
            tag: tag_of(&node["tag"]),
        })
        .collect()
}

/// ACCEPT ALL, AS THE CHAIN SEES IT (gofractally/psibase#2549): `receiver`
/// takes every transfer of `sender`'s that waits for it, each whole (the
/// amounts in the order sent), in ONE transaction of one transfer each.
/// What the wallet's client plugin sends for `accept_all`
/// (client-plugin/tests/wallet.rs holds the plugin to exactly these
/// actions). Returns how many were taken.
fn accept_all(
    chain: &Chain,
    token: u32,
    sender: AccountNumber,
    receiver: AccountNumber,
    amounts: &[u64],
) -> usize {
    use psibase::{ServiceWrapper, SignedTransaction, Transaction};
    let held = all_waiting(chain, token, sender, receiver);
    assert_eq!(held.len(), amounts.len(), "what waits for {receiver}");
    // (The chain lists them by their tags; which amount is behind which is read.)
    let login = chain.login(receiver, TOKENS).unwrap();
    let actions = held
        .iter()
        .map(|from| {
            let reply: serde_json::Value = chain
                .graphql_auth(
                    TOKENS,
                    &format!(
                        "query {{ address(tokenId: {token}, trustee: \"{sender}\", beneficiary: \"{receiver}\", kind: 1, tag: \"{}\") {{ amount }} }}",
                        from.tag.0
                    ),
                    &login,
                )
                .unwrap();
            assert!(
                !reply["data"]["address"]["amount"].is_null(),
                "no amount at {}: {reply}",
                from.tag.0
            );
            let amount: u64 = crate::tests::digits(&reply["data"]["address"]["amount"])
                .parse()
                .unwrap();
            assert!(amounts.contains(&amount), "{amount} waits and was not sent");
            Wrapper::pack_from(receiver).transfer(
                token,
                from.clone(),
                Address::own(receiver),
                Quantity::new(amount),
                memo(""),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
        })
        .collect::<Vec<_>>();
    let taken = actions.len();
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    assert!(
        trace.error.is_none(),
        "accepting {taken} in one transaction: {:?}",
        trace.error
    );
    taken
}

/// alice's token, minted to her; bob and carol exist and have done nothing.
fn a_chain_with_a_token(chain: &Chain) -> u32 {
    for account in [ALICE, BOB, CAROL] {
        chain.new_account(account).unwrap();
    }
    let a = Wrapper::push_from(chain, ALICE);
    let token = a
        .create(Precision::new(4).unwrap(), Quantity::new(1_000_000_000))
        .get()
        .unwrap();
    a.mint(token, Quantity::new(10_000_000), memo("minted"))
        .get()
        .unwrap();
    token
}

fn rows(user: AccountNumber, members: &str) -> String {
    format!(
        "query {{ mine(user: \"{user}\") {{ edges {{ cursor node {{ {members} }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} heldByMe(user: \"{user}\") {{ edges {{ cursor node {{ {members} }} }} pageInfo {{ hasNextPage hasPreviousPage }} }} }}"
    )
}

/// The whole wallet (every member of every row of the account's two
/// lists, each with its token's details), then selections of it.
fn queries(user: AccountNumber) -> Vec<Subsets> {
    vec![Subsets {
        full: rows(
            user,
            "tokenId trustee beneficiary kind tag amount terms orders \
             token { id precision flags issuer issued retired maxIssued label }",
        ),
        subsets: vec![
            rows(user, "amount terms"),
            rows(user, "amount"),
            rows(user, "terms"),
            rows(user, "tokenId token { precision issued }"),
        ],
    }]
}

/// WHAT THE AUDIT PLAYS FOR TOKENS: between alice and bob, a send that
/// waits, an acceptance and a claim, a send that is refused, a send that
/// lands, two in a block with one back, and a mint. carol is party to
/// nothing.
fn scenario<'a>(token: u32) -> Scenario<'a> {
    let step = |name: &'a str, may_fetch: Option<&'a str>, run: Box<dyn Fn(&Chain) + 'a>| Step {
        name,
        run,
        may_fetch,
    };
    Scenario {
        package: "Tokens",
        service: TOKENS,
        plugin,
        reload: || {
            tokens_client_plugin::state::as_new();
        },
        read: "pql",
        accounts: &[ALICE, BOB],
        outsider: CAROL,
        queries,
        steps: vec![
            step(
                "a send that waits",
                None,
                Box::new(move |chain| {
                    send(
                        chain,
                        token,
                        ALICE,
                        Address::own(BOB),
                        100_000,
                        "ten, which waits",
                    )
                }),
            ),
            step(
                "the receiver accepts the token",
                None,
                Box::new(move |chain| {
                    Wrapper::push_from(chain, BOB).accept(token).get().unwrap();
                }),
            ),
            step(
                "the receiver claims it",
                None,
                Box::new(move |chain| {
                    let held = waiting(chain, token, ALICE, BOB);
                    Wrapper::push_from(chain, BOB)
                        .transfer(
                            token,
                            held,
                            Address::own(BOB),
                            Quantity::new(100_000),
                            memo("claimed"),
                            vec![],
                            TransferFlags::NONE,
                            Terms::NONE,
                        )
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "a second send that waits",
                None,
                Box::new(move |chain| {
                    send(
                        chain,
                        token,
                        ALICE,
                        Address::own(BOB),
                        70_000,
                        "seven, which waits",
                    )
                }),
            ),
            step(
                "the receiver refuses it",
                None,
                Box::new(move |chain| {
                    let held = waiting(chain, token, ALICE, BOB);
                    Wrapper::push_from(chain, BOB)
                        .transfer(
                            token,
                            held,
                            Address::own(ALICE),
                            Quantity::new(70_000),
                            memo("no, thanks"),
                            vec![],
                            TransferFlags::NONE,
                            Terms::NONE,
                        )
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "two more that wait, accepted together in one transaction",
                None,
                Box::new(move |chain| {
                    send(
                        chain,
                        token,
                        ALICE,
                        Address::own(BOB),
                        40_000,
                        "four, which waits",
                    );
                    send(
                        chain,
                        token,
                        ALICE,
                        Address::own(BOB),
                        60_000,
                        "six, which waits",
                    );
                    assert_eq!(accept_all(chain, token, ALICE, BOB, &[40_000, 60_000]), 2);
                }),
            ),
            step(
                "a send that lands",
                None,
                Box::new(move |chain| {
                    Wrapper::push_from(chain, BOB)
                        .setState(token, tokens_core::State::Accept as u8)
                        .get()
                        .unwrap();
                    send(
                        chain,
                        token,
                        ALICE,
                        Address::own(BOB),
                        50_000,
                        "five, which lands",
                    );
                }),
            ),
            step(
                "one more, and three back",
                None,
                Box::new(move |chain| {
                    send(chain, token, ALICE, Address::own(BOB), 10_000, "one");
                    send(chain, token, BOB, Address::own(ALICE), 30_000, "three back");
                }),
            ),
            step(
                "a mint",
                None,
                Box::new(move |chain| {
                    Wrapper::push_from(chain, ALICE)
                        .mint(token, Quantity::new(5_000), memo("more"))
                        .get()
                        .unwrap();
                }),
            ),
        ],
        // What an event of Tokens is about: its token (every event's data
        // but an account's state begins with the token's number).
        event_about: |_, data| data.iter().take(4).copied().collect(),
        // Tokens declares no PSSZ type for any of its UI events: their data
        // is `event-wire`'s hand-written layout.
        event_is_pssz: |_, _| None,
        // Tokens states no budget.
        budget: None,
        faults: Faults::default(),
    }
}

/// THE CHECKS TOKENS FAILS TODAY, and what each would take to pass.
///
/// - D5: the plugin's start-up subscription is GraphQL text answered in
///   JSON, and so is its read of a token's details. To pass: both as
///   compiled queries (`subscribe_pql`, `query_as`) with their answers
///   read as PSSZ.
/// - D8: the UI events' data is `event-wire`'s hand-written layout, with no
///   declared type. To pass: each event a PSSZ record, declared.
const KNOWN_FAILURES: [&str; 2] = ["D5", "D8"];

fn play(chain: &Chain, change: impl FnOnce(&mut Scenario)) -> Report {
    let token = a_chain_with_a_token(chain);
    let mut scenario = scenario(token);
    change(&mut scenario);
    faults::set(Fault::None);
    let report = client_state_audit::run(chain, &scenario);
    faults::set(Fault::None);
    report
}

/// THE MOST `accept_all` PUTS IN ONE TRANSACTION IS TAKEN BY THE CHAIN:
/// sixteen waiting transfers, accepted by sixteen transfers of one
/// transaction (`tokens_client_api::ACCEPT_ALL_MOST`).
/// FAULT: a bound the chain does not take in one transaction.
#[psibase::test_case(packages("Tokens"))]
fn sixteen_waiting_transfers_are_accepted_in_one_transaction(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    Wrapper::push_from(&chain, BOB).accept(token).get().unwrap();
    let most = tokens_client_plugin::api::ACCEPT_ALL_MOST as u64;
    let amounts: Vec<u64> = (1..=most).map(|i| i * 1_000).collect();
    for amount in &amounts {
        send(
            &chain,
            token,
            ALICE,
            Address::own(BOB),
            *amount,
            "one of sixteen",
        );
    }
    assert_eq!(accept_all(&chain, token, ALICE, BOB, &amounts), 16);
    // (A query answers as of the last block made.)
    chain.start_block();
    assert!(
        all_waiting(&chain, token, ALICE, BOB).is_empty(),
        "nothing waits after it"
    );
    Ok(())
}

/// AN APP'S TRANSFERS, READ FROM THE SERVICE'S OWN ANSWER
/// (gofractally/psibase#3209): the query text the wallet's plugin sends
/// for them (`logic::app_history_query`) is asked of the query service on
/// a chain, and the answer, as the service wrote it, is read by the
/// plugin's own reader (`logic::history_from_json`, `with_app`).
///
/// FAULT: the plugin reading a form the service does not write. It read a
/// transfer's data as hex digits; the node's text door writes the list of
/// the bytes' numbers, `[]` for none, so every page with a transfer on it
/// failed, on a chain only: the plugin's other tests are fed answers
/// written by hand. Also: a member the plugin asks for that the service
/// does not have.
#[psibase::test_case(packages("Tokens"))]
fn the_services_own_answer_is_read_as_an_apps_transfers(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use tokens_client_plugin::logic;
    let token = a_chain_with_a_token(&chain);
    // (Here an "app" is any account that is a side of a transfer.)
    let carried = psio::pjson::to_pjson(&vec![1u8, 2, 3]);
    Wrapper::push_from(&chain, ALICE)
        .transfer(
            token,
            Address::own(ALICE),
            Address::own(BOB),
            Quantity::new(25_000),
            memo("with data"),
            carried.clone(),
            TransferFlags::NONE,
            Terms::NONE,
        )
        .get()
        .unwrap();
    send(&chain, token, ALICE, Address::own(CAROL), 30_000, "without");
    // (A query answers as of the last block made.)
    chain.start_block();

    let query = logic::app_history_query("alice", 0, 10, "").unwrap();
    let login = chain.login(ALICE, TOKENS).unwrap();
    let answer: Vec<u8> = chain
        .post_auth(
            TOKENS,
            "/graphql",
            psibase::HttpBody::graphql(&query),
            &login,
        )
        .unwrap()
        .body
        .into();
    let answer = String::from_utf8(answer).unwrap();
    let of = |app: &str| {
        logic::history_from_json(&answer)
            .unwrap_or_else(|e| panic!("the service's answer is not read: {e}: {answer}"))
            .with_app(app, &std::collections::BTreeMap::from([(token, 4)]))
            .unwrap_or_else(|e| panic!("{app}: {e}: {answer}"))
            .items
    };
    let with_bob = of("bob");
    assert_eq!(with_bob.len(), 1, "{answer}");
    assert_eq!(
        (
            with_bob[0].data.clone(),
            with_bob[0].memo.as_str(),
            with_bob[0].units,
            with_bob[0].amount.as_str(),
            with_bob[0].by.as_str(),
        ),
        (carried, "with data", 25_000, "2.5000", "alice"),
        "{answer}"
    );
    let with_carol = of("carol");
    assert_eq!(with_carol.len(), 1, "{answer}");
    assert_eq!(
        (with_carol[0].data.len(), with_carol[0].memo.as_str()),
        (0, "without"),
        "{answer}"
    );
    assert!(of("shop").is_empty(), "nobody moved funds with shop");
    Ok(())
}

/// THE AUDIT'S ROW FOR TOKENS. It fails if a check that passed fails (the
/// faults each check names, below), and if a check on the known list
/// passes: the list is then to be shortened.
#[psibase::test_case(packages("Tokens"))]
fn the_audit_of_the_tokens_picture(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |_| {});
    report.print();
    if let Some(path) = report.write() {
        println!("CLIENT-STATE Tokens: written to {path}");
    }
    assert_eq!(
        report.failed(),
        KNOWN_FAILURES,
        "the checks Tokens fails are not the known ones"
    );
    // D3, the case that is allowed: the receiver's first sight of the token
    // makes its plugin read the token's details, once; the six later steps
    // about that token (a claim, a second send, a refusal, a send that
    // lands, two more movements, a mint) make it read nothing, and the
    // sender, who held the token from the start, reads nothing at all.
    assert_eq!(report.first_sights.len(), 1, "{:?}", report.first_sights);
    assert!(
        report.first_sights[0].starts_with("as bob, after \"a send that waits\": 1 read(s)"),
        "{:?}",
        report.first_sights
    );
    Ok(())
}

/// What a fault did to the report: the check it is to fail fails, and the
/// row is printed.
fn fails(report: &Report, check: &str, fault: &str) {
    println!("CLIENT-STATE fault \"{fault}\": {}", report.row());
    match report.outcome(check) {
        Outcome::Fail(why) => println!("CLIENT-STATE fault \"{fault}\": {check} FAIL: {why}"),
        other => panic!("with the fault \"{fault}\", {check} is {other:?}"),
    }
}

/// D1's FAULT: a read that goes to the node though what it selects is held.
#[psibase::test_case(packages("Tokens"))]
fn a_plugin_that_forwards_what_it_holds_fails_d1(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let scenario = scenario(token);
    faults::set(Fault::ForwardsWhatItHolds);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D1", "the plugin forwards what it holds");
    Ok(())
}

/// D2's FAULT, in the plugin: a fold that differs from what the service did.
#[psibase::test_case(packages("Tokens"))]
fn a_fold_that_drops_a_waiting_transfer_fails_d2(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let scenario = scenario(token);
    faults::set(Fault::FoldDropsWaitingTransfers);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D2", "the fold drops a transfer that waits");
    Ok(())
}

/// D2's FAULT, in the service: an account left out of an event's audience.
/// (The harness withholds from bob's plugin the events addressed to him:
/// the service itself cannot be given the fault without another build.)
#[psibase::test_case(packages("Tokens"))]
fn an_account_left_out_of_an_audience_fails_d2(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.faults.withhold_from = Some(BOB));
    fails(&report, "D2", "the receiver is left out of the audience");
    Ok(())
}

/// D3's FAULT: a fold that reads the node again after a movement (the same
/// request, after every block of events).
#[psibase::test_case(packages("Tokens"))]
fn a_plugin_that_reads_again_after_events_fails_d3(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let scenario = scenario(token);
    faults::set(Fault::ReadsAgainAfterEvents);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D3", "the plugin reads again after events");
    Ok(())
}

/// D4's FAULT: a picture that outlives the reload (the instance after it
/// answers from what the one before held).
#[psibase::test_case(packages("Tokens"))]
fn a_picture_that_outlives_a_reload_fails_d4(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.faults.memory_outlives_reload = true);
    fails(&report, "D4", "the picture outlives the reload");
    Ok(())
}

/// D6's FAULT: a plugin that gives its subscription up and subscribes again.
#[psibase::test_case(packages("Tokens"))]
fn a_plugin_that_subscribes_again_fails_d6(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let scenario = scenario(token);
    faults::set(Fault::SubscribesAgain);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D6", "the plugin subscribes again");
    Ok(())
}

/// D7's FAULT: an event addressed to an account that is party to nothing.
/// (No build of the service widens an audience: the scenario names as its
/// outsider an account the events ARE addressed to.)
#[psibase::test_case(packages("Tokens"))]
fn an_event_addressed_to_the_outsider_fails_d7(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.outsider = BOB);
    fails(&report, "D7", "an event is addressed to the outsider");
    Ok(())
}

/// D8's FAULT: data that is not the PSSZ of the declared type. (Tokens
/// declares none, which fails D8 by itself; here a type IS declared for
/// every event, and the hand-written data is not of it.)
#[psibase::test_case(packages("Tokens"))]
fn data_that_is_not_its_declared_type_fails_d8(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| {
        s.event_is_pssz = |_, data| Some(psio::from_pssz::<(u32, String)>(data).is_ok())
    });
    fails(&report, "D8", "the data is not the declared type");
    Ok(())
}

/// R3's FAULT: more events for a step than the package said it emits.
#[psibase::test_case(packages("Tokens"))]
fn more_events_than_the_stated_budget_fails_r3(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| {
        s.budget = Some(Budget {
            events_per_step: 1,
            bytes_per_step: 4096,
        })
    });
    fails(&report, "R3", "a step emits more than the budget");
    Ok(())
}

/// D9's FAULT, a fold that differs from the service: the HOST says so, of
/// the answer the plugin said it gave.
#[psibase::test_case(packages("Tokens"))]
fn the_host_reports_a_fold_that_drops_a_waiting_transfer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let scenario = scenario(token);
    faults::set(Fault::FoldDropsWaitingTransfers);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D9", "the fold drops a transfer that waits");
    Ok(())
}

/// D9's FAULT, a default for what is not held: asked for a token that is
/// not there, the plugin answers a token; the host says so.
#[psibase::test_case(packages("Tokens"))]
fn the_host_reports_a_default_for_what_is_not_held(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let token = a_chain_with_a_token(&chain);
    let mut scenario = scenario(token);
    scenario.queries = |_| {
        vec![Subsets {
            full: "query { token(tokenId: 77) { precision issuer } }".to_string(),
            subsets: vec![],
        }]
    };
    let clean = client_state_audit::run(&chain, &scenario);
    println!(
        "CLIENT-STATE without the fault: the host found {:?} (equal, different, not compared)",
        clean.guard
    );
    assert_eq!(
        clean.guard.1, 0,
        "the host reports a difference without the fault"
    );
    faults::set(Fault::DefaultsWhatItDoesNotHold);
    let report = client_state_audit::run(&chain, &scenario);
    faults::set(Fault::None);
    fails(&report, "D9", "a default for what is not held");
    Ok(())
}

/// THE HOST CHECKS EVERY COMPILED QUERY AGAINST THE SERVICE'S SCHEMA
/// before it goes to the service. THE FAULT: a query that names a field
/// the schema has not reaching the chain.
#[psibase::test_case(packages("Tokens"))]
fn a_query_that_is_not_of_the_schema_is_refused_by_the_host_and_never_sent(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let _token = a_chain_with_a_token(&chain);
    faults::set(Fault::None);
    tokens_client_plugin::state::as_new();
    let mut host = Host::start(&chain, plugin, TOKENS, ALICE);
    // A compiled query of the schema: `headBlock`, one field unit.
    let schema: Vec<u8> = chain.get(TOKENS, "/pql-schema").unwrap().body.into();
    let schema = psio::graphql::service::Published::from_bytes(&schema)
        .unwrap()
        .schema;
    let query = psio::graphql::Query::new(
        &schema,
        "query { headBlock }",
        None,
        &psio::graphql::Variables::default(),
        None,
    )
    .unwrap();
    let good = psio::graphql::service::request(&query).unwrap();
    // The same with its field unit naming a place the root has no field at
    // (the request is a signature of 8 bytes, a header of 8, then the units).
    let mut bad = good.clone();
    bad[16..18].copy_from_slice(&0x0AAAu16.to_le_bytes());

    let from = host.asked.len();
    let taken: Result<Vec<u8>, String> = host.call("pql", psio::to_pssz(&(good,)));
    assert!(taken.is_ok(), "a query of the schema: {taken:?}");
    assert_eq!(
        host.asked.len(),
        from + 1,
        "a query of the schema went to the chain"
    );
    assert!(host.refused.is_empty(), "{:?}", host.refused);

    let from = host.asked.len();
    let refused: Result<Vec<u8>, String> = host.call("pql", psio::to_pssz(&(bad,)));
    let why = refused.expect_err("a query that is not of the schema was answered");
    println!("PICTURE the host refused: {why}");
    assert!(why.contains("the host refused a compiled query"), "{why}");
    assert_eq!(host.asked.len(), from, "the query reached the chain");
    assert_eq!(host.refused.len(), 1);
    Ok(())
}

// ---------------------------------------------------------------------
// A miss

/// The plugin's answer to `text`, held to the query service's. Returns how
/// often the plugin asked the node: (the compiled query, anything else).
fn same(host: &mut Host, chain: &Chain, text: &str, at: &str) -> Result<(usize, usize), String> {
    let schema: Vec<u8> = chain.get(TOKENS, "/pql-schema").unwrap().body.into();
    let schema = psio::graphql::service::Published::from_bytes(&schema)
        .unwrap()
        .schema;
    let handlers = psibase::schema_handlers();
    let query = psio::graphql::Query::new(
        &schema,
        text,
        None,
        &psio::graphql::Variables::default(),
        Some(&handlers),
    )
    .unwrap_or_else(|e| panic!("{text}: {}", e.message));
    let body = psio::graphql::service::request(&query).unwrap();
    let from = host.asked.len();
    let plugins: Vec<u8> = host
        .call("pql", psio::to_pssz(&(body.clone(),)))
        .map_err(|e| format!("{at}: the plugin refused {text}: {e}"))?;
    let since = &host.asked[from..];
    let pql = since.iter().filter(|a| a.content_type == PQL).count();
    let asked = (pql, since.len() - pql);
    let services = host.service_says(PQL, &body);
    if plugins != services {
        let words = |answer: &[u8]| {
            query
                .response_json(&schema, Some(&handlers), answer)
                .unwrap_or_default()
        };
        return Err(format!(
            "{at}: the plugin's answer is not the query service's for {text}: plugin {} | service {}",
            words(&plugins),
            words(&services)
        ));
    }
    Ok(asked)
}

/// A query for a token nothing of alice's mentions, then that token alone.
fn a_miss(chain: &Chain) -> Result<(), String> {
    let token = a_chain_with_a_token(chain);
    send(
        chain,
        token,
        ALICE,
        Address::own(BOB),
        70_000,
        "seven, which waits",
    );
    let c = Wrapper::push_from(chain, CAROL);
    let other = c
        .create(Precision::new(2).unwrap(), Quantity::new(5_000))
        .get()
        .unwrap();
    c.mint(other, Quantity::new(1_200), memo("carol's"))
        .get()
        .unwrap();

    tokens_client_plugin::state::as_new();
    let mut host = Host::start(chain, plugin, TOKENS, ALICE);
    // What is NOT held: the whole query goes to the service, once (and the
    // token is then read into the picture: a second request, of the token).
    let q4 = same(
        &mut host,
        chain,
        &format!("query {{ mine(user: \"alice\") {{ edges {{ node {{ amount }} }} }} token(tokenId: {other}) {{ precision issuer }} }}"),
        "q4",
    )?;
    println!("PICTURE q4 (rows and a token not held): {q4:?} asked of the node (the query whole; then the token, read into the picture)");
    if q4.0 != 1 {
        return Err(format!("q4 went to the service {} times", q4.0));
    }
    // From then on that token is held: the members q4 selected, each
    // alone, and members it did not select.
    for (name, members) in [
        ("q5", "precision"),
        ("q6", "issuer"),
        ("q7", "issued maxIssued"),
    ] {
        let asked = same(
            &mut host,
            chain,
            &format!("query {{ token(tokenId: {other}) {{ {members} }} }}"),
            name,
        )?;
        println!("PICTURE {name} ({members}): {asked:?} asked of the node");
        if asked != (0, 0) {
            return Err(format!(
                "{name}: {asked:?} asked of the node for a token that is held"
            ));
        }
    }
    // And it is kept current by the service's events: carol mints more.
    c.mint(other, Quantity::new(300), memo("more"))
        .get()
        .unwrap();
    host.deliver();
    let q8 = same(
        &mut host,
        chain,
        &format!("query {{ token(tokenId: {other}) {{ issued }} }}"),
        "after a mint of it",
    )?;
    println!("PICTURE after a mint of that token: {q8:?} asked of the node");
    if q8 != (0, 0) {
        return Err(format!("after a mint: {q8:?} asked of the node"));
    }
    // A field the picture has no place for goes to the service whole,
    // every time, and is answered as the service answers it.
    let other_field = format!("query {{ holder(tokenId: {token}, account: \"bob\") mine(user: \"alice\") {{ edges {{ node {{ amount }} }} }} }}");
    let q9 = same(
        &mut host,
        chain,
        &other_field,
        "a field that is not the picture's",
    )?;
    let q10 = same(&mut host, chain, &other_field, "the same again")?;
    println!("PICTURE a field the picture does not hold: {q9:?}, and again {q10:?}");
    if (q9.0, q10.0) != (1, 1) {
        return Err(format!(
            "a field the picture does not hold: {q9:?}, {q10:?}"
        ));
    }
    Ok(())
}

/// WHAT IS NOT HELD GOES TO THE SERVICE WHOLE, once, and is held from then
/// on. THE FAULTS: a member the picture does not hold answered from memory
/// (below); a token that was read not answered from memory after it.
#[psibase::test_case(packages("Tokens"))]
fn the_picture_sends_what_it_does_not_hold_to_the_service_whole(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    faults::set(Fault::None);
    a_miss(&chain).unwrap_or_else(|why| panic!("{why}"));
    Ok(())
}

/// THE FAULT: a token whose details are not held answered with a default.
#[psibase::test_case(packages("Tokens"))]
fn a_default_for_what_is_not_held_is_not_the_services_answer(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    faults::set(Fault::DefaultsWhatItDoesNotHold);
    let result = a_miss(&chain);
    faults::set(Fault::None);
    let why =
        result.expect_err("a default for a token that is not held passed for the service's answer");
    println!("PICTURE fault \"a default for what is not held\": {why}");
    assert!(
        why.starts_with("q4: the plugin's answer is not the query service's"),
        "{why}"
    );
    Ok(())
}
