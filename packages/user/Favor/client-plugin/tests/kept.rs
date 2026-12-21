//! The secret of a request made on this device: when it is kept and when
//! it is erased.
//!
//! It is kept BEFORE the request's transaction is sent, with the request's
//! own expiry (the chain time the action is given). It is erased when this
//! account's own withdrawal of the request is applied, and when a chain
//! answer's own time is past the kept expiry, whether or not the chain
//! lists the request: after that time the request can be neither made nor
//! used. It is erased on nothing else: not on the device's clock, and not
//! because the chain does not list the request (it may be on its way; it
//! may have been used or withdrawn, which the list cannot tell apart from
//! that).
//!
//! A host is played here: the device's tables, the node's answers (the
//! chain's time and the requests it lists) and what becomes of a submitted
//! transaction are the test's.
//!
//! BOTH WAYS A VIEW READS ITS REQUESTS are held to this. The call
//! `requests` (what the page still calls) by the host of this file. The
//! live query (`live`, what the terminal view reads) by the host of the
//! live tests (`common`), at the end of this file: there the kept secrets
//! are looked at wherever the plugin READS THE REQUESTS FROM THE NODE,
//! with the chain's time of that same answer.
#![cfg(not(target_arch = "wasm32"))]

mod common;

use favor_client_api::{self as api, api::args};
use favor_client_plugin::__dispatcher as plugin;
use favor_client_plugin::Kept;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{self, api::args as asked};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{kind, Connection, Error, Page, Row};

const VIEW: &str = "favor/view";
/// The chain's time when a test begins: seconds since 1970.
const T: u32 = 1_800_000_000;
const USD: u16 = 840;

struct Host {
    /// The device's tables.
    store: Store,
    /// The chain's own time.
    time: u32,
    /// The requests the chain lists for the account: name and expiry.
    listed: Vec<([u8; 32], u32)>,
    /// What becomes of the next transaction: applied, or this failure (its
    /// kind and its words, as a host says them).
    outcome: Result<(), String>,
    /// Every action that was submitted, by method.
    submitted: Vec<host::Action>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            time: T,
            listed: Vec::new(),
            outcome: Ok(()),
            submitted: Vec::new(),
            next: 10,
        };
        broker::login(plugin, "alice", "favor", "c0ffee");
        host.serve(None);
        host
    }

    /// The node's answer to a query: the fields that were asked for.
    fn answer(&self, query: &str) -> Vec<u8> {
        let mut fields = Vec::new();
        if query.contains("requests") {
            let edges: Vec<String> = self
                .listed
                .iter()
                .map(|(hash, expires_at)| {
                    format!(
                        r#"{{"cursor":"{}","node":{{"hash":{},"unit":{USD},"amount":0,"expiresAt":{expires_at},"from":null}}}}"#,
                        psio::to_hex_lower(hash),
                        serde_json::to_string(&hash.to_vec()).unwrap()
                    )
                })
                .collect();
            fields.push(format!(
                r#""requests":{{"edges":[{}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false,"startCursor":"","endCursor":""}}}}"#,
                edges.join(",")
            ));
        }
        if query.contains("settings") {
            fields.push(format!(
                r#""settings":{{"requestOnly":false,"routingReady":true,"serverTime":{}}}"#,
                self.time
            ));
        }
        assert!(
            !fields.is_empty(),
            "the test's node has no answer to {query}"
        );
        format!(r#"{{"data":{{{}}}}}"#, fields.join(",")).into_bytes()
    }

    /// Answers what the plugin asks of its host until it asks nothing
    /// more; gives the plugin's reply to `request`, if it came.
    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..5000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                assert_eq!(envelope.to, HOST, "asked of {}", envelope.to);
                let body = &envelope.body;
                let said = match envelope.method.as_str() {
                    "table_get" => {
                        let get = psio::from_pssz::<asked::table_get>(body).unwrap();
                        Ok(psio::to_pssz(&self.store.get(&get.table, &get.key)))
                    }
                    "table_range" => {
                        let range = psio::from_pssz::<asked::table_range>(body).unwrap();
                        Ok(psio::to_pssz(
                            &self.store.range(&range.table, &range.page).unwrap(),
                        ))
                    }
                    "table_apply" => {
                        let apply = psio::from_pssz::<asked::table_apply>(body).unwrap();
                        Ok(psio::to_pssz(&self.store.apply(&apply.writes)))
                    }
                    "read" => {
                        let read = psio::from_pssz::<asked::read>(body).unwrap();
                        let query = String::from_utf8(read.request.body).unwrap();
                        Ok(psio::to_pssz(&Stamped {
                            body: self.answer(&query),
                            block: Some(Stamp {
                                number: 7,
                                id: String::new(),
                            }),
                        }))
                    }
                    "submit" => {
                        let submit = psio::from_pssz::<asked::submit>(body).unwrap();
                        self.submitted.extend(submit.actions);
                        self.outcome.clone().map(|()| {
                            psio::to_pssz(&host::Applied {
                                id: "a3f1".into(),
                                block: None,
                            })
                        })
                    }
                    other => panic!("the plugin asked its host for {other}"),
                };
                match said {
                    Ok(body) => broker::reply(plugin, envelope.request, OK, body),
                    Err(why) => broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&why)),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A call of the app's own view.
    fn call<R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        &mut self,
        method: &str,
        body: Vec<u8>,
    ) -> Result<R, Error> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: VIEW.to_string(),
                origin: Some("favor".to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(Error::new(psio::from_pssz::<String>(&reply.body).unwrap()))
        }
    }

    /// A request made here, good for `seconds`: what the plugin answered.
    fn make(&mut self, seconds: u32) -> Result<api::Made, Error> {
        self.call(
            "create_request",
            psio::to_pssz(&args::create_request {
                unit: USD,
                amount: 0,
                valid_seconds: seconds,
                from: String::new(),
            }),
        )
    }

    /// The list as the view gets it: each request's name and its secret.
    fn list(&mut self) -> Vec<([u8; 32], Option<[u8; 32]>)> {
        let page: Connection<api::Request> = self
            .call(
                "requests",
                psio::to_pssz(&args::requests {
                    page: Page::first(25),
                }),
            )
            .unwrap();
        page.edges
            .into_iter()
            .map(|edge| (edge.node.hash, edge.node.secret))
            .collect()
    }

    fn withdraw(&mut self, hash: [u8; 32]) -> Result<api::Done, Error> {
        self.call(
            "revoke_request",
            psio::to_pssz(&args::revoke_request { hash }),
        )
    }

    /// How many secrets the device keeps.
    fn kept(&self) -> usize {
        self.store.len(<Kept as Row>::NAME)
    }

    /// The name and the expiry the last `create_request` gave the chain.
    fn sent_to_the_chain(&self) -> ([u8; 32], u32) {
        let action = self
            .submitted
            .iter()
            .rev()
            .find(|action| action.method == "create_request")
            .expect("a create_request");
        let given = psio::from_pssz::<favor::action_structs::create_request>(&action.data).unwrap();
        (given.hash, u32::try_from(given.expires_at).unwrap())
    }
}

/// Fault caught: the secret of a request that can still be used is erased
/// because THE DEVICE'S CLOCK is past its expiry (a clock set wrong, or a
/// device that slept): nobody could use the request any more.
#[test]
fn a_device_clock_far_ahead_erases_nothing() {
    let mut host = Host::start();
    let made = host.make(3600).unwrap();
    assert_eq!((made.expires_at, host.kept()), (T + 3600, 1));
    host.listed = vec![(made.hash, made.expires_at)];
    // The device says it is the year 2100; the chain says ten seconds went by.
    broker::set_now(4_102_444_800_000);
    host.time = T + 10;
    assert_eq!(host.list(), [(made.hash, Some(made.secret))]);
    assert_eq!(host.kept(), 1);
    // And a device whose clock is far behind keeps nothing longer for it.
    broker::set_now(1_000);
    host.time = T + 3601;
    assert_eq!(host.list(), [(made.hash, None)]);
    assert_eq!(host.kept(), 0);
}

/// Fault caught: the secret is erased because the chain does not list its
/// request, when the request is only on its way: the submit ended with no
/// reply and applied all the same.
#[test]
fn a_kept_secret_whose_request_is_not_on_the_chain_yet_stays() {
    let mut host = Host::start();
    host.outcome = Err(format!("{}: no reply came", kind::UNKNOWN_OUTCOME));
    let failure = host.make(3600).unwrap_err();
    // The failure is passed on as it is: its kind and its words.
    assert_eq!(
        (failure.kind(), failure.text()),
        (kind::UNKNOWN_OUTCOME, "no reply came")
    );
    let (hash, expires_at) = host.sent_to_the_chain();
    assert_eq!((expires_at, host.kept()), (T + 3600, 1));
    // The chain does not list it yet: nothing is erased.
    host.time = T + 30;
    assert_eq!(host.list(), []);
    assert_eq!(host.kept(), 1);
    // It applied after all: it is listed, with its secret.
    host.listed = vec![(hash, expires_at)];
    let listed = host.list();
    assert_eq!(listed.len(), 1);
    let secret = listed[0].1.expect("its secret");
    assert_eq!(
        (listed[0].0, favor::crypto::secret_hash(&secret)),
        (hash, hash)
    );
}

/// Fault caught: a secret that opens nothing any more stays on the device
/// for ever, because its request never appeared (the submit that ended
/// with no reply did not apply) and only a listed request is looked at.
#[test]
fn a_kept_secret_whose_expiry_is_behind_the_chains_time_goes() {
    let mut host = Host::start();
    host.outcome = Err(format!("{}: no reply came", kind::UNKNOWN_OUTCOME));
    host.make(60).unwrap_err();
    assert_eq!(host.kept(), 1);
    // Still within its time: kept, though the chain lists nothing.
    host.time = T + 60;
    assert_eq!(host.list(), []);
    assert_eq!(host.kept(), 1);
    // Past it, by the chain's time: it can be neither made nor used.
    host.time = T + 61;
    assert_eq!(host.list(), []);
    assert_eq!(host.kept(), 0);
}

/// Fault caught: the secret of a request that is gone from the list is
/// erased at once (it may be on its way), or never (it was used: the chain
/// deleted it, and nothing looks at a secret whose request is not listed).
#[test]
fn a_used_requests_secret_goes_only_at_its_expiry() {
    let mut host = Host::start();
    let made = host.make(3600).unwrap();
    host.listed = vec![(made.hash, made.expires_at)];
    assert_eq!(host.list(), [(made.hash, Some(made.secret))]);
    // Somebody used it: the chain deleted the request.
    host.listed.clear();
    host.time = T + 100;
    assert_eq!(host.list(), []);
    assert_eq!(host.kept(), 1, "gone from the list is not a reason");
    host.time = T + 3600;
    host.list();
    assert_eq!(host.kept(), 1);
    host.time = T + 3601;
    host.list();
    assert_eq!(host.kept(), 0);
}

/// Fault caught: the secret is erased on ANY failed submit, also one that
/// may have applied; or kept after a failure that says nothing was applied.
#[test]
fn a_failed_submit_erases_the_secret_only_where_nothing_was_applied() {
    // Nothing was applied: the chain refused, the person declined, nobody
    // is signed in, the key was replaced, no fuel.
    for said in [
        kind::CHAIN,
        kind::DECLINED,
        kind::NOT_SIGNED_IN,
        kind::KEY_REPLACED,
        kind::OUT_OF_FUEL,
    ] {
        let mut host = Host::start();
        host.outcome = Err(format!("{said}: it was not done"));
        let failure = host.make(3600).unwrap_err();
        assert_eq!(failure.kind(), said);
        assert_eq!(host.submitted.len(), 1, "{said}");
        assert_eq!(host.kept(), 0, "{said}: nothing was applied");
    }
    // It may have applied: no reply came, or the module that was asked
    // ended; and a failure whose kind does not itself say that nothing was
    // applied (the host could not do it, a module said no) is taken so.
    // The secret stays, and the failure is passed on as it is.
    for said in [
        kind::UNKNOWN_OUTCOME,
        kind::INSTANCE_ENDED,
        kind::HOST,
        kind::PLUGIN,
    ] {
        let mut host = Host::start();
        host.outcome = Err(format!("{said}: who knows"));
        let failure = host.make(3600).unwrap_err();
        // (A module's own "no" keeps its whole words.)
        assert_eq!(failure.kind(), said);
        assert!(failure.text().ends_with("who knows"), "{}", failure.text());
        assert_eq!(host.kept(), 1, "{said}: it may have applied");
    }
}

/// Fault caught: a withdrawal that was refused erases the secret (the
/// request may still be usable), or one that was applied leaves it.
#[test]
fn a_withdrawal_erases_the_secret_when_it_is_applied_and_only_then() {
    let mut host = Host::start();
    let made = host.make(3600).unwrap();
    host.listed = vec![(made.hash, made.expires_at)];
    host.outcome = Err(format!("{}: no reply came", kind::UNKNOWN_OUTCOME));
    host.withdraw(made.hash).unwrap_err();
    assert_eq!(host.kept(), 1);
    host.outcome = Err(format!("{}: favor: Payment request not found", kind::CHAIN));
    let refused = host.withdraw(made.hash).unwrap_err();
    assert_eq!(
        refused.text(),
        "You have no such request: it may have been used or withdrawn already."
    );
    assert_eq!(host.kept(), 1);
    host.outcome = Ok(());
    host.withdraw(made.hash).unwrap();
    assert_eq!(host.kept(), 0);
}

/// Fault caught: only the first page of the kept secrets is looked at (a
/// page of a device's table is at most 100 rows), so that on a device
/// that keeps more, some that ran out stay.
#[test]
fn every_kept_secret_is_looked_at_however_many_there_are() {
    let mut host = Host::start();
    let table = <Kept as Row>::NAME;
    for n in 0..250u32 {
        let mut secret = [0u8; 32];
        secret[..4].copy_from_slice(&n.to_be_bytes());
        let row = Kept {
            hash: favor::crypto::secret_hash(&secret),
            secret,
            // Every other one ran out a second ago; the rest are good.
            expires_at: if n % 2 == 0 { T - 1 } else { T + 3600 },
        };
        assert!(host.store.apply(&[psibase_client_plugin::store::Write {
            table: table.to_string(),
            key: psio::to_key(&row.hash),
            value: Some(psio::to_pssz(&row)),
            check: false,
            expect: None,
        }]));
    }
    assert_eq!(host.kept(), 250);
    assert_eq!(host.list(), []);
    assert_eq!(host.kept(), 125);
    // The ones that are left are the ones that can still be used.
    let left = host.store.range(table, &Page::first(100)).unwrap();
    assert!(left
        .nodes()
        .all(|row| psio::from_pssz::<Kept>(row).unwrap().expires_at == T + 3600));
}

// ------------------------------------------------------------ the live path
//
// What the terminal view reads: `live`, answered from the plugin's picture.
// The picture's requests are read from the node when a query first selects
// them and whenever they may have missed a change; while the chain's events
// are not followed (the subscription is held here), that is each time a
// query is opened.

const LIVE_REQUESTS: &str = "{ requests { rows { name secret } more } }";

fn bytes(value: &serde_json::Value) -> Vec<u8> {
    value
        .as_array()
        .expect("bytes")
        .iter()
        .map(|byte| byte.as_u64().unwrap() as u8)
        .collect()
}

/// A request made by the view, good for `seconds`: what the plugin answered.
fn live_make(host: &mut common::Host, seconds: u32) -> api::Made {
    let call = host.view(
        "create_request",
        psio::to_pssz(&args::create_request {
            unit: USD,
            amount: 0,
            valid_seconds: seconds,
            from: String::new(),
        }),
    );
    psio::from_pssz(&host.reply(call).expect("an answer").expect("made")).unwrap()
}

/// The requests as a view's live query is answered when it is opened:
/// each one's name and its secret (empty: none). The query is let go of
/// again, so the next one that is opened reads the node anew.
fn live_list(host: &mut common::Host, query: &common::Prepared) -> Vec<([u8; 32], Vec<u8>)> {
    let page = host.open(query.request("{}"));
    let item = host.items(page).pop().expect("an answer");
    host.withdraw(page);
    let read = query.read(&item.answer);
    read["data"]["requests"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{read}"))
        .iter()
        .map(|row| {
            (
                bytes(&row["name"]).try_into().expect("32 bytes"),
                bytes(&row["secret"]),
            )
        })
        .collect()
}

fn live_kept(host: &common::Host) -> usize {
    host.store.len(<Kept as Row>::NAME)
}

/// Fault caught: on the live path a secret is erased by the device's
/// clock, or is not erased at all (the chain's time is not asked for with
/// the requests, so a secret that opens nothing stays for ever on a
/// device that only ever reads live).
#[test]
fn a_live_read_of_the_requests_erases_by_the_chains_time_and_never_by_the_devices_clock() {
    let mut host = common::Host::start();
    host.hold_subscriptions = true;
    let made = live_make(&mut host, 3600);
    assert_eq!((made.expires_at, live_kept(&host)), (T + 3600, 1));
    host.node.requests = vec![common::request_row(&made.hash, 0, made.expires_at)];
    let requests = common::Prepared::new(LIVE_REQUESTS);
    // The device says it is the year 2100; the chain says ten seconds went by.
    broker::set_now(4_102_444_800_000);
    host.node.time = T + 10;
    assert_eq!(
        live_list(&mut host, &requests),
        [(made.hash, made.secret.to_vec())]
    );
    assert_eq!(live_kept(&host), 1);
    // And a device whose clock is far behind keeps nothing longer for it:
    // past the expiry by the chain's time, the secret is erased and the
    // request (which the chain lists until it is withdrawn) has none.
    broker::set_now(1_000);
    host.node.time = T + 3601;
    assert_eq!(live_list(&mut host, &requests), [(made.hash, Vec::new())]);
    assert_eq!(live_kept(&host), 0);
    // The chain's time was asked for IN THE SAME QUERY as the requests.
    let read = host.reads.last().unwrap();
    assert!(
        read.contains("requests") && read.contains("serverTime"),
        "{read}"
    );
}

/// Fault caught: on the live path only a listed request's secret is looked
/// at (one whose request was used, or never applied, stays for ever), or a
/// secret is erased because the chain does not list its request.
#[test]
fn a_live_read_erases_a_run_out_secret_whose_request_the_chain_does_not_list() {
    let mut host = common::Host::start();
    host.hold_subscriptions = true;
    live_make(&mut host, 60);
    assert_eq!(live_kept(&host), 1);
    let requests = common::Prepared::new(LIVE_REQUESTS);
    // Somebody used it at once: the chain lists nothing. Still within its
    // time, the secret is kept.
    host.node.time = T + 60;
    assert_eq!(live_list(&mut host, &requests), []);
    assert_eq!(live_kept(&host), 1, "gone from the list is not a reason");
    // Past it, by the chain's time: it can be neither made nor used.
    host.node.time = T + 61;
    assert_eq!(live_list(&mut host, &requests), []);
    assert_eq!(live_kept(&host), 0);
}

/// Fault caught: a query that selects the settings and the requests asks
/// for `settings` twice, or asks for the requests without the chain's
/// time when the settings are read with them.
#[test]
fn the_requests_and_the_settings_are_one_read_with_the_chains_time_in_it() {
    let mut host = common::Host::start();
    host.node.request_only = true;
    let made = live_make(&mut host, 60);
    host.node.time = T + 61;
    let both = common::Prepared::new(
        "{ settings { requestOnly routingReady } requests { rows { name } more } }",
    );
    let page = host.open(both.request("{}"));
    let read = both.read(&host.item(page).answer);
    assert_eq!(
        read["data"]["settings"],
        serde_json::json!({"requestOnly": true, "routingReady": false})
    );
    assert_eq!(read["data"]["requests"]["rows"], serde_json::json!([]));
    // One read for the chain's time when the request was made, and one
    // for the two parts: one query, `settings` asked for once.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    let query = &host.reads[1];
    assert_eq!(query.matches("settings {").count(), 1, "{query}");
    assert!(
        query.contains("requests") && query.contains("serverTime"),
        "{query}"
    );
    // And the secret that ran out by that answer's time is gone.
    assert_eq!(live_kept(&host), 0, "{:?}", made.hash);
}
