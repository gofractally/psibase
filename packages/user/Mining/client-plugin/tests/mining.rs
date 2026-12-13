//! The mining plugin with a host played here: the work is for the
//! signed-in account and its commitment is computed, not believed; a
//! found header is sent as the service's `submit` with a direct proof;
//! `collect` pays what can be paid. No node and no broker.

use mining_client_plugin::__dispatcher as plugin;
use mining_client_plugin::api::{Proof, Work};
use mining_core::testing::mine;
use mining_core::{commitment, hex, sha256d, DirectProof};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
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
            return r#"{"data":{"rules":{"pot":"5000","precision":4,"tokenName":"PSI","windowBlocks":600,"proofBlocks":60},"noteDue":true,"work":null}}"#.to_string();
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
            r#"{{"data":{{"rules":{{"pot":"5000","precision":4,"tokenName":"PSI","windowBlocks":600,"proofBlocks":60}},"noteDue":{},"work":{{"chainId":"{}","blockId":"{}","blockNum":{number},"window":0,"target":"{}","commitment":"{}","freshThrough":{}}}}}}}"#,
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
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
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

    fn work(&mut self) -> Result<Work, String> {
        self.view("work", psio::to_pssz(&()))
            .map(|body| psio::from_pssz(&body).unwrap())
    }
}

fn alice() -> u64 {
    AccountNumber::from_exact("alice").unwrap().value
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
            work.token_name.as_str(),
            work.window_blocks,
            work.proof_blocks
        ),
        (easy(), 5000, 4, "PSI", 600, 60)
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
fn collect_pays_what_can_be_paid_in_one_transaction() {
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
                state: "paid".into(),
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
        vec![vec![("pay".to_string(), psio::to_pssz(&(a,)))]]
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
