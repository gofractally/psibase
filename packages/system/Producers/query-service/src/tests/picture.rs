//! THE PICTURE AGAINST THE CHAIN: the Producers app's client plugin,
//! linked into the test, with `producers` and this query service on a
//! tester chain, held to the client-state audit's dynamic checks
//! (`client-state-audit`: it plays the plugin's host against the chain).
//!
//! The plugin's own tests (`../../client-plugin/tests`) play it against a
//! node that answers from records a test changes by hand. Here the node
//! is the chain: after every step, for a producer and for a candidate
//! that is none, every query a page asks is answered from the plugin's
//! memory with nothing asked of the node, and each answer is this
//! service's, byte for byte.
//!
//! WHAT THE SCENARIO LEAVES OUT, and why: a change of the SET of
//! producers (an admission carried, a removal, a key taken). The service
//! says when one is decided and nothing when the node puts it in force,
//! so while a decided set waits the plugin asks the service again each
//! time it is asked for what depends on the set (one read for one
//! asking). The audit's rule is no read at all after a step: that part is
//! held by the plugin's own tests (`waiting_set.rs`), not here.

use super::*;
use client_state_audit::{Faults, Outcome, Report, Scenario, Step, Subsets};
use producers_client_plugin::__dispatcher as plugin;
use producers_core::ProducersUi;

const WREN: AccountNumber = account!("wren");

/// The numbers the scenario's decisions get: the chain's set-up used 1.
const LIMIT: u32 = 2;
const WITHDRAWN_ONE: u32 = 3;
const UPGRADE: u32 = 4;
const ADMISSION: u32 = 5;
const EXPIRING: u32 = 6;

/// A chain with three producers in force (`A`, bob and yolanda: a change
/// needs two yes), dave a candidate with no key, a stranger, and a
/// release that is published and not named. The release.
fn a_chain(chain: &Chain) -> Release {
    network(chain, &[B, Y], false);
    candidate(chain, D);
    chain.new_account(X).unwrap();
    chain.new_account(STRANGER).unwrap();
    owned_by_root(chain, WREN).unwrap();
    published(chain, "/release-1", "1", &[WREN])
}

const CARD: &str = "card { peer operator country site contact software }";
const CHANGE: &str = "change { __typename ... on Admit { account } ... on Remove { account } \
    ... on Set { bft producers } ... on MaxProducers { most } ... on SnapshotInterval { seconds } \
    ... on Upgrade { release } ... on GoBack { result } ... on MaxBlockSize { bytes } \
    ... on MaxCallDepth { depth } ... on MaxServices { services } ... on MaxUiEvents { events } \
    ... on Freeze { account } ... on Unfreeze { account } }";

/// What a page of the app asks, as `me`: every field the plugin holds,
/// whole, and queries that select less of it. A producer also asks for
/// one decision by its number (anybody else's is the service's to
/// answer: it is not held).
fn queries(me: AccountNumber) -> Vec<Subsets> {
    let all = format!(
        "{{ network {{ bft needed maxProducers \
            producers {{ account keyVerifier keyId key {CARD} }} \
            pending {{ sinceBlock bft producers {{ account keyVerifier keyId key {CARD} }} }} }} \
        candidates {{ candidates {{ account endpoint keyVerifier keyId key proven finality \
            producer {CARD} }} next }} \
        decisions {{ id kind {CHANGE} proposer proposed expires yes no needed }} \
        results {{ id kind {CHANGE} outcome yes no block at }} \
        releases {{ id folder label node accounts {{ account folder code {{ sub name hash }} }} \
            by named until }} \
        settings {{ maxProducers {{ value least most }} maxBlockSize {{ value least most }} \
            maxCallDepth {{ value least most }} maxServices {{ value least most }} \
            maxUiEvents {{ value least most }} }} \
        me {{ producer candidate ownKeyNotBefore }} }}"
    );
    let mut asked = vec![Subsets {
        full: all,
        subsets: vec![
            "{ network { needed producers { account } } }".to_string(),
            "{ candidates(first: 2) { candidates { account endpoint } next } }".to_string(),
            format!("{{ candidate(account: \"{C}\") {{ account keyId key proven producer }} }}"),
            format!("{{ candidate(account: \"{STRANGER}\") {{ account }} }}"),
            format!("{{ card(account: \"{D}\") {{ operator country software }} }}"),
            "{ decisions { id yes no needed } }".to_string(),
            "{ results { id outcome yes no } }".to_string(),
            "{ releases { id label until } }".to_string(),
            "{ settings { maxBlockSize { value least most } maxCallDepth { value } } }".to_string(),
            "{ me { producer candidate } }".to_string(),
        ],
    }];
    if me == A {
        asked.push(Subsets {
            full: format!(
                "{{ decision(id: {LIMIT}) {{ id kind {CHANGE} proposer proposed expires \
                 yes no needed }} }}"
            ),
            subsets: vec![
                format!("{{ decision(id: {LIMIT}) {{ id yes no }} }}"),
                format!("{{ decision(id: {UPGRADE}) {{ id proposer }} }}"),
            ],
        });
    }
    asked
}

fn step<'a>(name: &'a str, may_fetch: Option<&'a str>, run: impl Fn(&Chain) + 'a) -> Step<'a> {
    Step {
        name,
        run: Box::new(run),
        may_fetch,
    }
}

/// What an event of `producers` is about: a candidate or what it says of
/// its node, the account; a decision, its number; a release, its id.
fn event_about(index: u8, data: &[u8]) -> Vec<u8> {
    use ProducersUi::*;
    let said = 1u64
        .checked_shl(index.into())
        .and_then(|bit| ProducersUi::decode(bit, data));
    match said {
        Some(
            CandidateSet { account, .. }
            | CandidateGone { account }
            | KeyTaken { account, .. }
            | CardSet { account, .. }
            | CardGone { account },
        ) => account.value.to_le_bytes().to_vec(),
        Some(Proposed { id, .. } | Voted { id, .. } | Decided { id, .. }) => {
            id.to_le_bytes().to_vec()
        }
        Some(ReleaseNamed { id, .. } | ReleaseGone { id } | ReleaseHeld { id }) => id.to_vec(),
        None => data.to_vec(),
    }
}

/// Every event of `producers` is declared (`producers_core::ProducersUi`):
/// its data is the PSSZ of its declaration where the declaration reads
/// it and packs the same bytes again.
fn event_is_pssz(index: u8, data: &[u8]) -> Option<bool> {
    let said = 1u64
        .checked_shl(index.into())
        .and_then(|bit| ProducersUi::decode(bit, data));
    Some(said.is_some_and(|event| event.into_data() == data))
}

/// WHAT THE AUDIT PLAYS. Each step is what one or two accounts do, in
/// blocks of their own. A step after which the plugin may ask the node
/// says why (`may_fetch`): the two things an event does not carry.
fn scenario(release: &Release) -> Scenario<'_> {
    const A_KEY: &str = "a candidate's key is not in the event of its registration \
        (a key may be larger than an event): the plugin asks for that one candidate";
    const A_RELEASE: &str = "a release does not fit the event of its naming: the plugin \
        asks for that one release";
    Scenario {
        package: "Producers",
        service: PRODUCERS,
        plugin,
        reload: producers_client_plugin::as_new,
        read: "read",
        accounts: &[A, D],
        outsider: STRANGER,
        queries,
        steps: vec![
            step("carol registers, with a key", Some(A_KEY), |chain| {
                keyed_candidate(chain, C, &key(3));
            }),
            step("dave says something of his node", None, |chain| {
                Producers::push_from(chain, D)
                    .setCard(Card {
                        peer: BoundedString("dave.example:8090".into()),
                        operator: BoundedString("Dave and Daughters".into()),
                        country: *b"NZ",
                        site: BoundedString("https://dave.example".into()),
                        contact: BoundedString("ops@dave.example".into()),
                        software: [0, 30, 1],
                    })
                    .get()
                    .unwrap();
                chain.start_block();
            }),
            step("dave moves his node", None, |chain| {
                Producers::push_from(chain, D)
                    .regCandidate(
                        "https://dave.example:9000".into(),
                        Claim::default(),
                        Vec::new(),
                    )
                    .get()
                    .unwrap();
                chain.start_block();
            }),
            step("a limit is proposed", None, |chain| {
                assert_eq!(propose(chain, A, Change::MaxBlockSize(2 << 20)), LIMIT);
            }),
            step("bob says no to it", None, |chain| {
                vote(chain, B, LIMIT, NO);
            }),
            step("bob says yes to it: it is carried", None, |chain| {
                vote(chain, B, LIMIT, YES);
            }),
            step("another limit is proposed", None, |chain| {
                assert_eq!(propose(chain, B, Change::MaxCallDepth(12)), WITHDRAWN_ONE);
            }),
            step("its proposer takes it back", None, |chain| {
                Producers::push_from(chain, B)
                    .withdraw(WITHDRAWN_ONE)
                    .get()
                    .unwrap();
                chain.start_block();
            }),
            step("a release is named", Some(A_RELEASE), |chain| {
                name_release(chain, A, release);
            }),
            step("the upgrade to it is proposed", None, |chain| {
                let change = Change::Upgrade {
                    release: release.id(),
                };
                assert_eq!(propose(chain, A, change), UPGRADE);
            }),
            step("bob says no to the upgrade", None, |chain| {
                vote(chain, B, UPGRADE, NO);
            }),
            step("yolanda says no: it is refused", None, |chain| {
                vote(chain, Y, UPGRADE, NO);
            }),
            step("dave's admission is proposed", None, |chain| {
                assert_eq!(propose(chain, B, Change::Admit(D)), ADMISSION);
            }),
            step(
                "yolanda says no to it, and so does the first",
                None,
                |chain| {
                    vote(chain, Y, ADMISSION, NO);
                    vote(chain, A, ADMISSION, NO);
                },
            ),
            step("carol withdraws her offer", None, |chain| {
                Producers::push_from(chain, C).unregCand().get().unwrap();
                chain.start_block();
            }),
            step("dave says nothing of his node any more", None, |chain| {
                Producers::push_from(chain, D)
                    .setCard(Card::default())
                    .get()
                    .unwrap();
                chain.start_block();
            }),
            step("a limit is proposed that nobody votes on", None, |chain| {
                assert_eq!(propose(chain, A, Change::MaxServices(48)), EXPIRING);
            }),
            step("its time passes, and a vote finds it so", None, |chain| {
                let open = answer(chain, Some(A), &decision(EXPIRING));
                let expires = open["decision"]["expires"].as_i64().expect("its time");
                chain.start_block_at(block_time_from_seconds(expires + 1).unwrap());
                vote(chain, B, EXPIRING, YES);
            }),
        ],
        event_about,
        event_is_pssz,
        // Producers states no budget.
        budget: None,
        faults: Faults::default(),
    }
}

fn play(chain: &Chain, change: impl FnOnce(&mut Scenario)) -> Report {
    let release = a_chain(chain);
    let mut scenario = scenario(&release);
    change(&mut scenario);
    client_state_audit::run(chain, &scenario)
}

/// What a fault did to the report: the check it is to fail fails.
fn fails(report: &Report, check: &str, fault: &str) {
    println!("CLIENT-STATE fault \"{fault}\": {}", report.row());
    match report.outcome(check) {
        Outcome::Fail(why) => println!("CLIENT-STATE fault \"{fault}\": {check} FAIL: {why}"),
        other => panic!("with the fault \"{fault}\", {check} is {other:?}"),
    }
}

/// A1. THE AUDIT'S ROW FOR PRODUCERS: no check fails. And the reads of
/// the node that events caused are the two the scenario names, each once
/// for each account: a new candidate's key, a named release.
///
/// Faults it catches: a fold that differs from what the service did (an
/// event not taken in, a vote in the wrong list, a result out of place);
/// an account's event that the plugin is not sent; a read at an ask, or
/// one repeated after events; an event whose data is not its
/// declaration's.
#[psibase::test_case(packages("Producers"))]
fn the_audit_of_the_producers_picture(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |_| {});
    report.print();
    if let Some(path) = report.write() {
        println!("CLIENT-STATE Producers: written to {path}");
    }
    assert_eq!(
        report.failed(),
        [] as [&str; 0],
        "a check of the audit fails for Producers"
    );
    // The reads that events caused are allowed by name only: the two
    // steps that say why.
    assert_eq!(report.may_fetch.len(), 2, "{:?}", report.may_fetch);
    assert!(
        report.first_sights.is_empty(),
        "a read after events that no step names: {:?}",
        report.first_sights
    );
    // D9: the host held answers from the picture to this service's, and
    // found none that differs.
    let (equal, different, _) = report.guard;
    assert!(equal > 0 && different == 0, "{:?}", report.guard);
    Ok(())
}

/// A2. WHAT IS HELD OF A KEY IS WHAT THE SERVICE ANSWERS, WHATEVER THE
/// CHAIN'S RECORD LISTS LATER. Carol registers with a key: the event of
/// her registration says the code of the key by the 32 bytes her claim
/// holds, and the plugin holds them. Then the listing changes: the
/// account that held that code as a verify service loses its mark, and
/// the record that follows does not list the code. No event of
/// `producers` says so, and none has to: every query a page asks is
/// still answered from the plugin's memory as the service answers it,
/// `keyVerifier` among what is asked, with nothing asked of the node.
///
/// Fault it catches: something said of a key that is not of its claim
/// alone. (An account for the key's code, taken from the record when
/// the event was made, is what the plugin would hold; the service,
/// asked after the listing changed, would answer another, and D9 finds
/// the two different.)
#[psibase::test_case(packages("Producers"))]
fn what_is_held_of_a_key_is_the_services_answer_when_the_listing_changes(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::setcode;
    let report = play(&chain, |scenario| {
        // (Of the steps, the first: carol registers, with a key.)
        scenario.steps.truncate(1);
        scenario.steps.push(step(
            "the checker of carol's key loses its mark",
            None,
            |chain| {
                // (the keys of these tests are P-256 keys: `key`)
                setcode::Wrapper::push_from(chain, setcode::SERVICE)
                    .setFlags(VERIFY_R1, 0)
                    .get()
                    .unwrap();
                // (until the record without it is the one in force)
                settle(chain);
                settle(chain);
                assert!(status(chain)
                    .consensus
                    .current
                    .services
                    .iter()
                    .all(|listed| listed.codeNum != VERIFY_R1));
            },
        ));
    });
    report.print();
    assert_eq!(
        report.failed(),
        [] as [&str; 0],
        "a check of the audit fails where a listing changed"
    );
    let (equal, different, _) = report.guard;
    assert!(equal > 0 && different == 0, "{:?}", report.guard);
    Ok(())
}

/// THE AUDIT CAN FAIL HERE. D2's fault: an account left out of an event's
/// audience. The harness withholds from the producer's plugin the events
/// addressed to it (the open decisions and their votes go to the
/// producers in force, by name): what it holds of them is then not what
/// the service answers.
#[psibase::test_case(packages("Producers"))]
fn a_producer_left_out_of_an_audience_fails_d2(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.faults.withhold_from = Some(A));
    fails(&report, "D2", "the producer is left out of the audience");
    Ok(())
}

/// D4's fault: a picture that outlives the reload (the instance after it
/// answers from what the one before held).
#[psibase::test_case(packages("Producers"))]
fn a_picture_that_outlives_a_reload_fails_d4(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let report = play(&chain, |s| s.faults.memory_outlives_reload = true);
    fails(&report, "D4", "the picture outlives the reload");
    Ok(())
}
