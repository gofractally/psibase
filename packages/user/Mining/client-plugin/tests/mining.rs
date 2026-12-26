//! The mining plugin with a host played here: the work is for the
//! signed-in account and its commitment is computed, not believed; a
//! found header is sent as the service's `submit` with a direct proof;
//! `collect` has credited what can be; what the account has earned
//! follows the service's events with nothing asked, and one claim is one
//! transaction whose pending state is the plugin's. No node and no broker.

use mining_client_plugin::__dispatcher as plugin;
use mining_client_plugin::api::{Earned, Proof, Work};
use mining_core::testing::mine;
use mining_core::ui::MiningUi;
use mining_core::{commitment, hex, sha256d, DirectProof};
use psibase::AccountNumber;
use psibase::UiEvents;
use psibase_client_plugin::envelope::NEXT;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::host::Update;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::Stamp;

const CHAIN: [u8; 32] = [0x11; 32];
const BLOCK: [u8; 32] = [0x22; 32];
/// The block a `note` has noted.
const NOTED: [u8; 32] = [0x33; 32];

fn easy() -> [u8; 32] {
    let mut t = [0xff; 32];
    t[0] = 0x0f;
    t
}

struct Host {
    /// The account the node's answer is for; `None`: whoever is asked about.
    answers_for: Option<&'static str>,
    started: bool,
    /// The newest noted block is getting old: `noteDue`, until a `note` is submitted.
    due: bool,
    /// No noted block is fresh: no work, until a `note` is submitted.
    none: bool,
    /// header hash (hex) -> (payable, share): the proofs that wait.
    waiting: Vec<(String, bool, u64)>,
    queries: Vec<String>,
    submitted: Vec<Vec<(String, Vec<u8>)>>,
    /// The plugin's subscriptions, as it asked for them: (the request, the query).
    subscriptions: Vec<(u64, String)>,
    /// What the plugin told its views it holds as earned, in order.
    told: Vec<Earned>,
    /// The next transaction is refused, in these words.
    refuse: Option<&'static str>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        broker::login(plugin, user, "mining", "c0ffee");
        let mut host = Host {
            answers_for: None,
            started: true,
            due: false,
            none: false,
            waiting: Vec::new(),
            queries: Vec::new(),
            submitted: Vec::new(),
            subscriptions: Vec::new(),
            told: Vec::new(),
            refuse: None,
            next: 10,
        };
        host.serve(None);
        host
    }

    fn answer(&self, query: &str) -> String {
        if query.contains("proofs(") {
            let asked: Vec<&str> = query.split('"').skip(1).step_by(2).collect();
            let rows: Vec<String> = asked
                .iter()
                .map(|h| match self.waiting.iter().find(|(w, _, _)| w == h) {
                    Some((_, payable, share)) => {
                        format!(r#"{{"waiting":true,"payable":{payable},"share":"{share}"}}"#)
                    }
                    None => r#"{"waiting":false,"payable":false,"share":"0"}"#.to_string(),
                })
                .collect();
            return format!(r#"{{"data":{{"proofs":[{}]}}}}"#, rows.join(","));
        }
        if !self.started {
            return r#"{"data":{"rules":null,"noteDue":false,"work":null}}"#.to_string();
        }
        if self.none {
            return r#"{"data":{"rules":{"pot":"5000","precision":4,"tokenLabel":"psi","windowBlocks":600,"proofBlocks":60},"noteDue":true,"work":null}}"#.to_string();
        }
        let (block, number) = if self
            .submitted
            .iter()
            .any(|actions| actions.iter().any(|(method, _)| method == "note"))
        {
            (NOTED, 150)
        } else {
            (BLOCK, 100)
        };
        let asked = query.split('"').nth(1).unwrap();
        let account = AccountNumber::from_exact(self.answers_for.unwrap_or(asked)).unwrap();
        format!(
            r#"{{"data":{{"rules":{{"pot":"5000","precision":4,"tokenLabel":"psi","windowBlocks":600,"proofBlocks":60}},"noteDue":{},"work":{{"chainId":"{}","blockId":"{}","blockNum":{number},"window":0,"target":"{}","commitment":"{}","freshThrough":{}}}}}}}"#,
            self.due && number == 100,
            hex(&CHAIN),
            hex(&block),
            hex(&easy()),
            hex(&commitment(&CHAIN, &block, account.value)),
            number + 120
        )
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.method == "earned_changed" {
                    let said: mining_client_plugin::api::events::api::args::earned_changed =
                        psio::from_pssz(&envelope.body).unwrap();
                    self.told.push(said.earned);
                    continue;
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    // Answered by the test, when it says (`answer_subscription`, `events`).
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions
                            .push((envelope.request, String::from_utf8(a.request.body).unwrap()));
                        continue;
                    }
                    // A pause of the plugin's: it is not ended here.
                    "sleep" => continue,
                    "submit" if self.refuse.is_some() => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(
                            a.actions
                                .into_iter()
                                .map(|action| (action.method, action.data))
                                .collect(),
                        );
                        let words = self.refuse.take().unwrap();
                        broker::reply(plugin, envelope.request, ERROR, words.as_bytes().to_vec());
                        continue;
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        let answer = self.answer(&query);
                        self.queries.push(query);
                        psio::to_pssz(&answer.into_bytes())
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(
                            a.actions
                                .into_iter()
                                .map(|action| (action.method, action.data))
                                .collect(),
                        );
                        self.none = false;
                        psio::to_pssz(&Applied {
                            id: String::new(),
                            block: Some(Stamp {
                                number: 101,
                                id: String::new(),
                            }),
                            answers: None,
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request from `from`; the reply's kind and bytes.
    fn call(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> (String, Vec<u8>) {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        (reply.method, reply.body)
    }

    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        match self.call("mining/view", "mining", method, body) {
            (kind, body) if kind == OK => Ok(body),
            (kind, body) => {
                assert_eq!(kind, ERROR);
                Err(String::from_utf8_lossy(&body).to_string())
            }
        }
    }

    /// The node's next message on the plugin's newest subscription.
    fn update(&mut self, update: Update) {
        let (request, _) = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve(None);
    }

    /// The subscription's answer: `earned` of `token` (0: nothing), on a chain that pays in token 7, "psi".
    fn answer_subscription(&mut self, token: u32, earned: u64) {
        let answer = format!(
            r#"{{"data":{{"earned":{{"token":{token},"amount":"{earned}","precision":4,"tokenLabel":"{}"}},"rules":{{"token":7,"precision":4,"tokenLabel":"psi"}}}}}}"#,
            if token == 0 { "" } else { "psi" }
        );
        self.update(Update {
            block: 40,
            answer: Some(answer.into_bytes()),
            events: vec![],
            time: None,
        });
    }

    /// A block with these events of services, as a subscriber is sent them.
    fn events(&mut self, block: u32, events: Vec<Vec<u8>>) {
        self.update(Update {
            block,
            answer: None,
            events,
            time: None,
        });
    }

    fn earned(&mut self) -> Result<Earned, String> {
        self.view("earned", psio::to_pssz(&()))
            .map(|body| psio::from_pssz(&body).unwrap())
    }

    fn claim(&mut self) -> Result<u64, String> {
        self.view("claim", psio::to_pssz(&()))
            .map(|body| psio::from_pssz(&body).unwrap())
    }

    fn work(&mut self) -> Result<Work, String> {
        self.view("work", psio::to_pssz(&()))
            .map(|body| psio::from_pssz(&body).unwrap())
    }
}

fn alice() -> u64 {
    AccountNumber::from_exact("alice").unwrap().value
}

/// The service's event `Earned`, as the node sends a subscriber an event of `service`.
fn earned_event(service: &str, account: &str, token: u32, amount: u64) -> Vec<u8> {
    let event = MiningUi::Earned {
        account: AccountNumber::from_exact(account).unwrap(),
        token,
        amount,
    };
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(
        &AccountNumber::from_exact(service)
            .unwrap()
            .value
            .to_le_bytes(),
    );
    body.extend_from_slice(&((1u64 << 56) | (1u64 << event.ui_event_bit())).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.into_data());
    body
}

fn psi(amount: u64, claiming: bool) -> Earned {
    Earned {
        known: true,
        amount,
        token: 7,
        precision: 4,
        token_label: "psi".into(),
        claiming,
    }
}

/// THE FAULT: a plugin that asks the node again when the service says what changed, that adds an event's
/// amount to what it holds (the event carries the whole amount), or that takes another account's or another
/// service's event for its own.
#[test]
fn what_is_earned_follows_the_services_event_and_nothing_is_asked() {
    let mut host = Host::start("alice");
    // Signed in: ONE subscription, for the account's amount and the token's details. Nothing is held yet.
    assert_eq!(host.subscriptions.len(), 1);
    assert_eq!(
        host.subscriptions[0].1,
        r#"query { earned(account: "alice") { token amount precision tokenLabel } rules { token precision tokenLabel } }"#
    );
    assert_eq!(host.earned().unwrap(), Earned::default());
    assert_eq!(
        host.claim().unwrap_err(),
        "What you have earned is not known yet."
    );

    // The answer: nothing earned, shown in the token a window pays in. The views are told.
    host.answer_subscription(0, 0);
    assert_eq!(host.told, vec![psi(0, false)]);
    assert_eq!(host.earned().unwrap(), psi(0, false));

    // A proof is credited: the event carries the whole amount. Then two more in one block.
    host.events(41, vec![earned_event("mining", "alice", 7, 250)]);
    assert_eq!(host.earned().unwrap(), psi(250, false));
    host.events(
        42,
        vec![
            earned_event("mining", "alice", 7, 500),
            earned_event("mining", "alice", 7, 750),
        ],
    );
    assert_eq!(host.earned().unwrap(), psi(750, false));
    // Another account's amount, and another service's event of the same shape: not this account's.
    host.events(
        43,
        vec![
            earned_event("mining", "bob", 7, 9),
            earned_event("exchange", "alice", 7, 9),
        ],
    );
    // A block with no event.
    host.events(44, vec![]);
    assert_eq!(host.earned().unwrap(), psi(750, false));
    assert_eq!(
        host.told,
        vec![
            psi(0, false),
            psi(250, false),
            psi(500, false),
            psi(750, false)
        ],
        "the views are told at each change, and only then"
    );
    // NOTHING WAS ASKED OF THE NODE: no query, no second subscription, no transaction.
    assert!(host.queries.is_empty(), "{:?}", host.queries);
    assert_eq!((host.subscriptions.len(), host.submitted.len()), (1, 0));
}

/// THE FAULT: a claim that is more than the one action, a view left to guess whether a claim is on its way,
/// or a pending state that outlives a claim the chain refused.
#[test]
fn a_claim_is_one_transaction_and_its_pending_state_is_the_plugins() {
    let mut host = Host::start("alice");
    host.answer_subscription(7, 750);
    assert_eq!(host.told, vec![psi(750, false)]);

    // Refused by the chain: the refusal is the answer, and nothing is pending any more.
    host.refuse = Some("the claim was refused");
    assert_eq!(host.claim().unwrap_err(), "the claim was refused");
    assert_eq!(host.told[1..], [psi(750, true), psi(750, false)]);

    // Applied: ONE transaction of ONE action, the service's `claim()`. Pending until the service says so.
    assert_eq!(host.claim().unwrap(), 750);
    assert_eq!(
        host.submitted[1..],
        [vec![("claim".to_string(), psio::to_pssz(&()))]]
    );
    assert_eq!(host.earned().unwrap(), psi(750, true));
    // Again meanwhile: refused here, nothing sent.
    assert_eq!(host.claim().unwrap_err(), "Your claim is on its way.");
    assert_eq!(host.submitted.len(), 2);
    // The service's event: nothing is left, and the claim is over.
    host.events(41, vec![earned_event("mining", "alice", 7, 0)]);
    assert_eq!(host.earned().unwrap(), psi(0, false));
    assert_eq!(host.told[3..], [psi(750, true), psi(0, false)]);
    // Nothing to claim: refused here, nothing sent.
    assert_eq!(
        host.claim().unwrap_err(),
        "You have nothing earned to claim."
    );
    assert_eq!(host.submitted.len(), 2);
    assert!(host.queries.is_empty(), "{:?}", host.queries);
}

/// THE FAULT: an amount shown as current after the events stopped coming.
#[test]
fn what_is_held_is_not_shown_after_the_events_stop_and_is_asked_for_again() {
    let mut host = Host::start("alice");
    host.answer_subscription(7, 750);
    let (request, _) = host.subscriptions[0];
    broker::reply(
        plugin,
        request,
        ERROR,
        psibase_client_plugin::failure(psibase_client_plugin::kind::LOST, "the connection dropped")
            .into_bytes(),
    );
    host.serve(None);
    assert_eq!(host.earned().unwrap(), Earned::default());
    assert_eq!(host.told, vec![psi(750, false), Earned::default()]);
    // Subscribed again at once; its answer is what is held from then on.
    assert_eq!(host.subscriptions.len(), 2);
    host.answer_subscription(7, 1000);
    assert_eq!(host.earned().unwrap(), psi(1000, false));
}

#[test]
fn the_work_is_for_the_account_signed_in_and_its_commitment_is_computed() {
    let mut host = Host::start("alice");
    let work = host.work().unwrap();
    assert!(work.started);
    assert_eq!(
        (
            work.account.as_str(),
            work.block_id,
            work.block_num,
            work.fresh_through
        ),
        ("alice", BLOCK, 100, 220)
    );
    assert_eq!(work.commitment, commitment(&CHAIN, &BLOCK, alice()));
    assert_eq!(
        (
            work.target,
            work.pot,
            work.precision,
            work.token_label.as_str(),
            work.window_blocks,
            work.proof_blocks
        ),
        (easy(), 5000, 4, "psi", 600, 60)
    );
    assert!(host.queries[0].contains(r#"work(account: "alice")"#));

    // A node that answers with another account's commitment: the page is not set to hash for it.
    host.answers_for = Some("mallory");
    assert!(host
        .work()
        .unwrap_err()
        .contains("not that of its chain, its block and this account"));

    // A chain where mining has not been started.
    host.answers_for = None;
    host.started = false;
    assert_eq!(
        host.work().unwrap(),
        Work {
            started: false,
            account: "alice".into(),
            ..Work::default()
        }
    );
}

#[test]
fn the_newest_block_is_noted_when_the_noted_one_is_getting_old() {
    // Not due: `work` sends nothing.
    let mut host = Host::start("alice");
    assert_eq!(host.work().unwrap().block_id, BLOCK);
    assert!(host.submitted.is_empty());

    // Due: ONE transaction of the service's `note()`, then the work of the block it noted.
    host.due = true;
    let work = host.work().unwrap();
    assert_eq!(
        host.submitted,
        vec![vec![("note".to_string(), psio::to_pssz(&()))]]
    );
    assert_eq!(
        (work.block_id, work.block_num, work.fresh_through),
        (NOTED, 150, 270)
    );
    assert_eq!(work.commitment, commitment(&CHAIN, &NOTED, alice()));
    // And not again while that one is fresh.
    host.work().unwrap();
    assert_eq!(host.submitted.len(), 1);

    // Nothing noted is fresh (nobody has mined for a while): the same.
    let mut host = Host::start("alice");
    host.none = true;
    let work = host.work().unwrap();
    assert_eq!(
        (host.submitted.len(), work.started, work.block_id),
        (1, true, NOTED)
    );
}

#[test]
fn a_found_header_is_sent_as_a_direct_proof_for_the_account_signed_in() {
    let mut host = Host::start("alice");
    let work = host.work().unwrap();
    let header = mine(&work.commitment, &work.target);
    let answer = host
        .view("submit", psio::to_pssz(&(header.clone(), work.block_id)))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<[u8; 32]>(&answer).unwrap(),
        sha256d(&header)
    );

    // ONE transaction of ONE action of the app's own service: `submit(proof, blockId, account)`.
    assert_eq!(host.submitted.len(), 1);
    let [(method, data)] = &host.submitted[0][..] else {
        panic!("one action")
    };
    assert_eq!(method, "submit");
    let (proof, block_id, account): (mining_core::Proof, [u8; 32], AccountNumber) =
        psio::from_pssz(data).unwrap();
    assert_eq!((block_id, account.value), (BLOCK, alice()));
    assert_eq!(
        proof,
        mining_core::Proof::Direct(DirectProof {
            header: header.clone()
        })
    );
    // What was sent passes the service's own check.
    assert!(mining_core::check(
        &proof,
        &commitment(&CHAIN, &block_id, account.value),
        0,
        &easy()
    )
    .is_ok());

    // Not a header: nothing is sent.
    assert_eq!(
        host.view("submit", psio::to_pssz(&(vec![0u8; 79], BLOCK)))
            .unwrap_err(),
        "a header is 80 bytes"
    );
    assert_eq!(host.submitted.len(), 1);
}

#[test]
fn collect_has_credited_what_can_be_in_one_transaction() {
    let mut host = Host::start("alice");
    let (a, b, c) = ([1u8; 32], [2u8; 32], [3u8; 32]);
    host.waiting = vec![(hex(&a), true, 500), (hex(&b), false, 250)];
    let answer = host
        .view("collect", psio::to_pssz(&(vec![a, b, c],)))
        .unwrap();
    let proofs: Vec<Proof> = psio::from_pssz(&answer).unwrap();
    assert_eq!(
        proofs,
        vec![
            Proof {
                header: a,
                state: "credited".into(),
                amount: 500
            },
            Proof {
                header: b,
                state: "waiting".into(),
                amount: 0
            },
            Proof {
                header: c,
                state: "gone".into(),
                amount: 0
            }
        ]
    );
    assert_eq!(
        host.submitted,
        vec![vec![("credit".to_string(), psio::to_pssz(&(a,)))]]
    );

    // Nothing payable: no transaction. Nothing asked about: no query either.
    host.waiting = vec![(hex(&b), false, 250)];
    host.view("collect", psio::to_pssz(&(vec![b],))).unwrap();
    assert_eq!(host.submitted.len(), 1);
    let asked = host.queries.len();
    assert_eq!(
        psio::from_pssz::<Vec<Proof>>(
            &host
                .view("collect", psio::to_pssz(&(Vec::<[u8; 32]>::new(),)))
                .unwrap()
        )
        .unwrap(),
        vec![]
    );
    assert_eq!(host.queries.len(), asked);
    assert_eq!(
        host.view("collect", psio::to_pssz(&(vec![a; 9],)))
            .unwrap_err(),
        "at most 8 proofs are collected at once"
    );
}

#[test]
fn nobody_signed_in_and_nobody_but_the_apps_own_view() {
    // No account: nothing is given to hash for, and nothing is sent.
    let mut host = Host::start("");
    assert!(host.work().unwrap_err().contains("sign in to mine"));
    assert!(host
        .view("submit", psio::to_pssz(&(vec![0u8; 80], BLOCK)))
        .unwrap_err()
        .contains("sign in to mine"));
    assert!(host.queries.is_empty() && host.submitted.is_empty());

    // Another app's plugin, and another app's view: refused in the same words.
    let mut host = Host::start("alice");
    for (from, origin) in [
        ("exchange", "exchange"),
        ("exchange/view", "exchange"),
        ("mining", "exchange"),
    ] {
        for (method, body) in [
            ("work", psio::to_pssz(&())),
            ("submit", psio::to_pssz(&(vec![0u8; 80], BLOCK))),
            ("collect", psio::to_pssz(&(vec![[1u8; 32]],))),
            ("earned", psio::to_pssz(&())),
            ("claim", psio::to_pssz(&())),
        ] {
            let (kind, body) = host.call(from, origin, method, body);
            assert_eq!(
                (kind.as_str(), String::from_utf8_lossy(&body).as_ref()),
                (ERROR, "this is for the Mining app's own view"),
                "{from} {method}"
            );
        }
    }
    assert!(host.queries.is_empty() && host.submitted.is_empty());
}
