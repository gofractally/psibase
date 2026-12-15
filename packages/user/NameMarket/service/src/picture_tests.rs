//! THE PICTURE AGAINST THE CHAIN: the name market's client plugin, linked
//! into the test, with the market and its query service on a tester chain,
//! held to the client-state audit's dynamic checks (`client-state-audit`:
//! it plays the plugin's host against the chain).
//!
//! - [`scenario`]: what the audit plays for the market. Every check passes;
//!   one that starts to fail fails the test.
//! - negative tests: faults that are to fail a check, and do (a test that
//!   cannot fail proves nothing).
//! - a miss: a query for what is not held (whether a name is taken) goes
//!   to the service whole, every time; a name the buyer registered here is
//!   held from its event on.

#![allow(non_snake_case)]

use crate::ui::NameMarketUi;
use crate::Wrapper;
use client_state_audit::{Budget, Faults, Host, Outcome, Report, Scenario, Step, Subsets};
use namemarket_client_plugin::__dispatcher as plugin;
use psibase::services::token_types::Precision;
use psibase::{account, AccountNumber, Chain, ChainPusher, Push, UiEvents};
use psibase_client_plugin::host::PQL;
use tokens::Address;

const MARKET: AccountNumber = Wrapper::SERVICE;
const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const ERIN: AccountNumber = account!("erin");

/// alice, bob and erin exist; alice has two tokens of her own (two and
/// four decimal places), the first minted to her. The market has named no
/// token and sells nothing yet.
fn a_chain_with_tokens(chain: &Chain) -> (u32, u32) {
    for account in [ALICE, BOB, ERIN] {
        chain.new_account(account).unwrap();
    }
    let a = tokens::Wrapper::push_from(chain, ALICE);
    let first = a
        .create(Precision::new(2).unwrap(), 1_000_000_000.into())
        .get()
        .unwrap();
    a.mint(first, 1_000_000.into(), "".into()).get().unwrap();
    let second = a
        .create(Precision::new(4).unwrap(), 1_000_000_000.into())
        .get()
        .unwrap();
    (first, second)
}

/// `buyer` pays `amount` of `token` in to the market.
fn pay_in(chain: &Chain, token: u32, buyer: AccountNumber, amount: u64) {
    tokens::Wrapper::push_from(chain, buyer)
        .transfer(
            token,
            Address::own(buyer),
            Address {
                trustee: MARKET,
                beneficiary: buyer,
                kind: crate::PAYMENT,
                tag: String::new(),
            },
            amount.into(),
            "".into(),
            vec![],
            0,
            0,
        )
        .get()
        .unwrap_or_else(|e| panic!("{buyer} pays in: {e:#}"));
}

/// What is asked: the market's whole state and selections of it (the q1,
/// q2, q3 of the picture's rule), and of a name what does not depend on
/// whether an account has it. (Whether a name is taken is the accounts
/// service's fact, which no event of the market's keeps current: a query
/// that selects it is not answered from memory, see `a_miss` below.)
fn queries(_user: AccountNumber) -> Vec<Subsets> {
    vec![
        Subsets {
            full: "query { saleToken salePrecision lengths { length price priceUnits priceNftId } }"
                .to_string(),
            subsets: vec![
                "query { saleToken }".to_string(),
                "query { lengths { priceUnits } }".to_string(),
                "query { lengths { length price } salePrecision }".to_string(),
                "query { lengths { priceNftId } }".to_string(),
            ],
        },
        // Text that cannot be a name is nobody's account: all of it is held.
        Subsets {
            full: "query { quote(name: \"Carol\") { name valid free taken forSale problem price priceUnits tokenId } }"
                .to_string(),
            subsets: vec![
                "query { quote(name: \"Carol\") { problem } }".to_string(),
                "query { quote(name: \"Carol\") { taken tokenId } }".to_string(),
            ],
        },
        Subsets {
            full: "query { quote(name: \"frank\") { name valid tokenId } saleToken }".to_string(),
            subsets: vec!["query { quote(name: \"frank\") { tokenId } }".to_string()],
        },
    ]
}

/// The market's own actions, sent as the market.
fn own(chain: &Chain) -> crate::Actions<ChainPusher<'_>> {
    Wrapper::push_from(chain, MARKET)
}

/// WHAT THE AUDIT PLAYS FOR THE MARKET: its token named and named again,
/// lengths put on sale and taken off, and purchases by alice (as an
/// account, one action) and by bob (the right alone, registered by his own
/// action). erin is party to nothing.
fn scenario<'a>(first: u32, second: u32) -> Scenario<'a> {
    let step = |name: &'a str, run: Box<dyn Fn(&Chain) + 'a>| Step {
        name,
        run,
        may_fetch: None,
    };
    Scenario {
        package: "NameMarket",
        service: MARKET,
        plugin,
        reload: namemarket_client_plugin::as_new,
        read: "pql",
        accounts: &[ALICE, BOB],
        outsider: ERIN,
        queries,
        steps: vec![
            step(
                "the market names its token",
                Box::new(move |chain| {
                    own(chain).setSaleToken(second).get().unwrap();
                }),
            ),
            step(
                "it names another, with other decimal places",
                Box::new(move |chain| {
                    own(chain).setSaleToken(first).get().unwrap();
                }),
            ),
            step(
                "five characters go on sale",
                Box::new(move |chain| {
                    own(chain)
                        .sellLength(5, 2500.into(), 0, 1000.into())
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "eleven and three go on sale, in one block",
                Box::new(move |chain| {
                    own(chain)
                        .sellLength(11, 900.into(), 24, 900.into())
                        .get()
                        .unwrap();
                    own(chain)
                        .sellLength(3, 100_000.into(), 24, 100_000.into())
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "alice buys a name as an account: its length costs more",
                Box::new(move |chain| {
                    pay_in(chain, first, ALICE, 10_000);
                    Wrapper::push_from(chain, ALICE)
                        .buyAccount("carol".into(), 2500.into())
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "she buys a name whose number is a hash of it",
                Box::new(move |chain| {
                    Wrapper::push_from(chain, ALICE)
                        .buyAccount("abcdefghijk".into(), 900.into())
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "bob buys the right to a name, and another of that length",
                Box::new(move |chain| {
                    tokens::Wrapper::push_from(chain, BOB)
                        .accept(first)
                        .get()
                        .unwrap();
                    // (1: what is sent to bob lands, `tokens_core::State::Accept`)
                    tokens::Wrapper::push_from(chain, BOB)
                        .setState(first, 1)
                        .get()
                        .unwrap();
                    tokens::Wrapper::push_from(chain, ALICE)
                        .transfer(
                            first,
                            Address::own(ALICE),
                            Address::own(BOB),
                            50_000.into(),
                            "".into(),
                            vec![],
                            0,
                            0,
                        )
                        .get()
                        .unwrap();
                    pay_in(chain, first, BOB, 20_000);
                    Wrapper::push_from(chain, BOB)
                        .buy("frank".into(), 1_000_000.into())
                        .get()
                        .unwrap();
                    Wrapper::push_from(chain, BOB)
                        .buyAccount("grace".into(), 1_000_000.into())
                        .get()
                        .unwrap();
                }),
            ),
            step(
                "eleven characters are taken off sale",
                Box::new(move |chain| {
                    own(chain).delLength(11).get().unwrap();
                }),
            ),
        ],
        // What an event of the market's is about: the market (every event
        // but a registration is of the one public state).
        event_about: |_, _| Vec::new(),
        // Every UI event is the PSSZ record its declaration gives it
        // (`#[psibase::ui_events]`): the declaration decodes it.
        event_is_pssz: |index, data| Some(NameMarketUi::decode(1u64 << index, data).is_some()),
        // A purchase is two events (the length's price to anybody, the
        // registration to the buyer); the fullest step has two purchases.
        budget: Some(Budget {
            events_per_step: 4,
            bytes_per_step: 512,
        }),
        faults: Faults::default(),
    }
}

fn play(chain: &Chain, change: impl FnOnce(&mut Scenario)) -> Report {
    let (first, second) = a_chain_with_tokens(chain);
    let mut scenario = scenario(first, second);
    change(&mut scenario);
    client_state_audit::run(chain, &scenario)
}

/// THE AUDIT'S ROW FOR THE NAME MARKET: every check passes.
#[psibase::test_case(packages("NameMarket"))]
fn the_audit_of_the_name_markets_picture(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |_| {});
    report.print();
    if let Some(path) = report.write() {
        println!("CLIENT-STATE NameMarket: written to {path}");
    }
    assert_eq!(
        report.failed(),
        Vec::<&str>::new(),
        "the name market fails a check of the client-state audit"
    );
    // D3: no event makes the plugin read the node, not even once: every
    // event carries what it changes.
    assert!(report.first_sights.is_empty(), "{:?}", report.first_sights);
    // D9: the host compared answers, and found them the service's.
    assert!(
        report.guard.0 > 0 && report.guard.1 == 0,
        "{:?}",
        report.guard
    );
    Ok(())
}

/// What a fault did to the report: the check it is to fail fails.
fn fails(report: &Report, check: &str, fault: &str) {
    println!("CLIENT-STATE fault \"{fault}\": {}", report.row());
    match report.outcome(check) {
        Outcome::Fail(why) => println!("CLIENT-STATE fault \"{fault}\": {check} FAIL: {why}"),
        other => panic!("with the fault \"{fault}\", {check} is {other:?}"),
    }
}

/// D4's FAULT: a picture that outlives the reload (the instance after it
/// answers from what the one before held).
#[psibase::test_case(packages("NameMarket"))]
fn a_picture_that_outlives_a_reload_fails_d4(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.faults.memory_outlives_reload = true);
    fails(&report, "D4", "the picture outlives the reload");
    Ok(())
}

/// D7's FAULT: an event addressed to an account that is party to nothing.
/// (No build of the service widens an audience: the scenario names as its
/// outsider the buyer, to whom a registration IS addressed.)
#[psibase::test_case(packages("NameMarket"))]
fn an_event_addressed_to_the_outsider_fails_d7(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.outsider = ALICE);
    fails(&report, "D7", "an event is addressed to the outsider");
    Ok(())
}

/// D8's FAULT: data that is not the PSSZ of the declared type.
#[psibase::test_case(packages("NameMarket"))]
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
#[psibase::test_case(packages("NameMarket"))]
fn more_events_than_the_stated_budget_fails_r3(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| {
        s.budget = Some(Budget {
            events_per_step: 1,
            bytes_per_step: 512,
        })
    });
    fails(&report, "R3", "a step emits more than the budget");
    Ok(())
}

// ---------------------------------------------------------------------
// A miss

/// The plugin's answer to `text`, held to the query service's. Returns how
/// often the plugin asked the node for it.
fn same(host: &mut Host, chain: &Chain, text: &str, at: &str) -> usize {
    let schema: Vec<u8> = chain.get(MARKET, "/pql-schema").unwrap().body.into();
    let schema = psio::graphql::service::Published::from_bytes(&schema)
        .unwrap()
        .schema;
    let query = psio::graphql::Query::new(
        &schema,
        text,
        None,
        &psio::graphql::Variables::default(),
        None,
    )
    .unwrap_or_else(|e| panic!("{text}: {}", e.message));
    let body = psio::graphql::service::request(&query).unwrap();
    let from = host.asked.len();
    let plugins: Vec<u8> = host
        .call("pql", psio::to_pssz(&(body.clone(),)))
        .unwrap_or_else(|e| panic!("{at}: the plugin refused {text}: {e}"));
    let since = &host.asked[from..];
    assert!(since.iter().all(|asked| asked.content_type == PQL));
    let services = host.service_says(PQL, &body);
    let words = |answer: &[u8]| {
        query
            .response_json(&schema, None, answer)
            .unwrap_or_default()
    };
    assert_eq!(
        plugins,
        services,
        "{at}: the plugin's answer is not the query service's for {text}: plugin {} | service {}",
        words(&plugins),
        words(&services)
    );
    since.len()
}

/// WHETHER A NAME IS TAKEN IS NOT HELD, so a query that selects it goes to
/// the service WHOLE, each time, and is answered as the service answers
/// it; a name the signed-in account bought as an account is held from the
/// event on, for that account. THE FAULTS: an answer from memory for a
/// name that may have been registered since; a second read for a name the
/// event said is taken.
#[psibase::test_case(packages("NameMarket"))]
fn the_picture_sends_what_it_does_not_hold_to_the_service_whole(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (first, _) = a_chain_with_tokens(&chain);
    own(&chain).setSaleToken(first).get()?;
    own(&chain)
        .sellLength(5, 2500.into(), 24, 2500.into())
        .get()?;
    pay_in(&chain, first, ALICE, 10_000);

    let whole = |name: &str| {
        format!("query {{ quote(name: \"{name}\") {{ name valid free taken forSale problem price priceUnits tokenId }} }}")
    };
    namemarket_client_plugin::as_new();
    let mut host = Host::start(&chain, plugin, MARKET, ALICE);
    // For sale, free, and of a length nobody listed: each read of the
    // node, once for each asking.
    for name in ["carol", "dave1", "abcdef"] {
        for nth in ["first", "again"] {
            let asked = same(&mut host, &chain, &whole(name), nth);
            assert_eq!(asked, 1, "{name}, {nth}: {asked} reads of the node");
        }
    }
    // With a field that IS held beside it: still the whole query, once.
    let asked = same(
        &mut host,
        &chain,
        "query { saleToken quote(name: \"carol\") { forSale price } lengths { priceUnits } }",
        "held and not held together",
    );
    assert_eq!(asked, 1);
    // What does not depend on it: from memory.
    let asked = same(
        &mut host,
        &chain,
        "query { quote(name: \"carol\") { name valid tokenId } }",
        "what is held of a name",
    );
    assert_eq!(asked, 0);

    // alice buys carol as an account: her plugin is told, and answers all
    // of the name from memory from then on.
    Wrapper::push_from(&chain, ALICE)
        .buyAccount("carol".into(), 2500.into())
        .get()?;
    host.deliver();
    for nth in ["after the purchase", "again"] {
        let asked = same(&mut host, &chain, &whole("carol"), nth);
        assert_eq!(
            asked, 0,
            "{nth}: {asked} reads of the node for a name known to be taken"
        );
    }
    // Another name of that length is as unknown as before.
    assert_eq!(same(&mut host, &chain, &whole("frank"), "another name"), 1);
    Ok(())
}
