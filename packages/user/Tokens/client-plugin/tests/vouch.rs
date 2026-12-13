//! What the wallet's plugin tells the host about standing permissions:
//! `vouch(app)` when the user gave one in the wallet's own view, and
//! `unvouch(app)` when none remains for an app. No node and no broker: a
//! host is played here (its storage for the persistent tables, and a list
//! of what it was told).

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use tokens_client_plugin::__dispatcher as plugin;

const VIEW: &str = "tokens/view";

/// The user holds two tokens, so that an app can have two permissions.
const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[
    {"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"","amount":"1000000","terms":3,"orders":0,
      "token":{"id":1,"precision":4,"flags":0,"issuer":"alice","issued":"10000000","retired":"0","maxIssued":"1000000000","iconHash":null,"symbol":"psi"}}},
    {"node":{"tokenId":7,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"","amount":"5000","terms":3,"orders":0,
      "token":{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"1000","retired":"0","maxIssued":"100000","iconHash":null,"symbol":"cat"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// The host: the persistent tables, and what the plugin told it.
#[derive(Default)]
struct Host {
    store: Store,
    /// `vouch` and `unvouch` as they came: (method, app).
    told: Vec<(String, String)>,
    /// What `vouch` is answered with, if not ok.
    refuses: Option<String>,
    /// What `unvouch` is answered with, if not ok.
    refuses_unvouch: Option<String>,
    /// The events the plugin told its views, by name.
    events: Vec<String>,
    /// Every other request to the host, by method.
    other: Vec<String>,
    /// The subscription's request, once made.
    subscription: Option<u64>,
}

impl Host {
    /// Signs alice in and answers the wallet query.
    fn start() -> Host {
        broker::reset();
        let mut host = Host::default();
        broker::login(plugin, "alice", "tokens", "c0ffee");
        host.serve(None);
        let subscription = host.subscription.expect("the wallet subscribes");
        let update = host::Update {
            block: 40,
            answer: Some(SNAPSHOT.as_bytes().to_vec()),
            events: vec![],
        };
        broker::reply(plugin, subscription, NEXT, psio::to_pssz(&update));
        host.serve(None);
        host.other.clear();
        host
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    /// The reply to `request`, if one was among it.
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
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()),
                        )
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    "vouch" | "unvouch" => {
                        // One String, as the broker reads it.
                        let (app,): (String,) =
                            psio::from_pssz(&envelope.body).expect("the arguments are one String");
                        assert_eq!(
                            envelope.body,
                            psio::to_pssz(&args::vouch { app: app.clone() }),
                            "packed as the interface packs it"
                        );
                        self.told.push((envelope.method.clone(), app));
                        match (
                            &self.refuses,
                            &self.refuses_unvouch,
                            envelope.method.as_str(),
                        ) {
                            (Some(why), _, "vouch") | (_, Some(why), "unvouch") => {
                                (ERROR, psio::to_pssz(why))
                            }
                            _ => (OK, Vec::new()),
                        }
                    }
                    "subscribe" => {
                        self.subscription = Some(envelope.request);
                        continue;
                    }
                    // The wait for a silence (the liveness): a clock that
                    // does not run here.
                    "sleep" => continue,
                    other => {
                        self.other.push(other.to_string());
                        (OK, Vec::new())
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of `from`, on a chain of requests `from`'s app started.
    fn call(
        &mut self,
        from: &str,
        request: u64,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        broker::request(plugin, from, request, method, body);
        self.answered(request)
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        request: u64,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        self.answered(request)
    }

    fn answered(&mut self, request: u64) -> Result<Vec<u8>, String> {
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn allow(&mut self, request: u64, app: &str, token: u32) -> Result<Vec<u8>, String> {
        self.call(
            VIEW,
            request,
            "allow",
            psio::to_pssz(&(
                app.to_string(),
                token,
                "5".to_string(),
                "12".to_string(),
                30u32,
            )),
        )
    }

    fn revoke(&mut self, request: u64, app: &str, token: u32) -> Result<Vec<u8>, String> {
        self.call(
            VIEW,
            request,
            "revoke",
            psio::to_pssz(&(app.to_string(), token)),
        )
    }

    fn told(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.told)
    }

    /// How often the views were told `permission_changed` since last asked.
    fn changes(&mut self) -> usize {
        std::mem::take(&mut self.events)
            .iter()
            .filter(|e| *e == "permission_changed")
            .count()
    }

    fn standing(&self) -> usize {
        self.store.len("Standing")
    }
}

fn said(method: &str, app: &str) -> (String, String) {
    (method.to_string(), app.to_string())
}

#[test]
fn a_permission_given_in_the_wallets_own_view_is_vouched_for_once_and_after_it_was_written() {
    let mut host = Host::start();
    assert_eq!(
        host.told(),
        vec![],
        "nothing is said from the table when the plugin starts"
    );
    host.allow(11, "shop", 1).unwrap();
    assert_eq!(host.standing(), 1, "written down");
    assert_eq!(host.told(), vec![said("vouch", "shop")], "once");
    // The name as the chain writes it is what is vouched for.
    host.allow(12, " bank ", 1).unwrap();
    assert_eq!(host.told(), vec![said("vouch", "bank")]);
    // Changed limits are given again: said again, which changes nothing.
    host.allow(13, "shop", 1).unwrap();
    assert_eq!(host.standing(), 2);
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    // An account whose name no app can have (the broker's rule: a
    // letter first, and not a node-local service's): the permission is kept as it always
    // was, and the host, which would refuse it, is not told of it.
    host.allow(14, "x-local", 1).unwrap();
    host.allow(15, "1digit", 1).unwrap();
    assert_eq!(host.standing(), 4);
    assert_eq!(host.told(), vec![]);
    host.revoke(16, "x-local", 1).unwrap();
    host.revoke(17, "1digit", 1).unwrap();
    assert_eq!(host.standing(), 2);
    assert_eq!(host.told(), vec![]);
}

#[test]
fn a_permission_is_not_vouched_for_before_it_is_written_nor_when_it_is_refused() {
    let mut host = Host::start();
    // For the wallet itself, for limits that cannot be, for a token nobody knows of.
    assert!(host.allow(11, "tokens", 1).is_err());
    assert!(host
        .call(
            VIEW,
            12,
            "allow",
            psio::to_pssz(&(
                "shop".to_string(),
                1u32,
                "5".to_string(),
                "1".to_string(),
                30u32
            ))
        )
        .is_err());
    assert!(host
        .call(
            VIEW,
            13,
            "allow",
            psio::to_pssz(&(
                "shop".to_string(),
                1u32,
                "5".to_string(),
                "12".to_string(),
                0u32
            ))
        )
        .is_err());
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![]);
}

#[test]
fn nothing_another_apps_view_started_gives_a_permission_or_vouches() {
    let mut host = Host::start();
    // Shop's plugin asks, on a request shop's view started: the request
    // goes to the user, nothing is given and nothing is vouched for.
    let asked = host
        .call(
            "shop",
            21,
            "request_permission",
            psio::to_pssz(&(1u32, "5".to_string(), "12".to_string(), 30u32)),
        )
        .unwrap_err();
    assert!(asked.starts_with("needs-user: tokens "), "{asked}");
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![]);
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();

    // The wallet's commands that give one, reached on a chain of requests
    // shop's view started (shop's plugin; and, were the broker ever to let
    // it through, the wallet's own view's name): refused, nothing written,
    // nothing vouched for.
    for (from, request) in [("shop", 22u64), (VIEW, 23)] {
        let allow = psio::to_pssz(&(
            "shop".to_string(),
            1u32,
            "5".to_string(),
            "12".to_string(),
            30u32,
        ));
        assert!(
            host.call_on("shop", from, request, "allow", allow).is_err(),
            "{from}"
        );
        assert!(
            host.call_on(
                "shop",
                from,
                request + 10,
                "decide",
                psio::to_pssz(&(id.clone(), true))
            )
            .is_err(),
            "{from}"
        );
    }
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![]);

    // The user decides it in the wallet's own view: given there, vouched
    // for there, once.
    host.call(VIEW, 24, "decide", psio::to_pssz(&(id.clone(), true)))
        .unwrap();
    assert_eq!(host.standing(), 1);
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    assert!(
        host.other.iter().any(|m| m == "dismiss"),
        "{:?}",
        host.other
    );
    // Shop hears it, on its own chain: nothing more is said to the host.
    let heard = host
        .call(
            "shop",
            25,
            "request_permission",
            psio::to_pssz(&(1u32, "5".to_string(), "12".to_string(), 30u32)),
        )
        .unwrap();
    assert!(psio::from_pssz::<bool>(&heard).unwrap());
    assert_eq!(host.told(), vec![]);
}

#[test]
fn a_request_the_user_declines_is_not_vouched_for() {
    let mut host = Host::start();
    let asked = host
        .call(
            "shop",
            21,
            "request_permission",
            psio::to_pssz(&(1u32, "5".to_string(), "12".to_string(), 30u32)),
        )
        .unwrap_err();
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    host.call(VIEW, 22, "decide", psio::to_pssz(&(id, false)))
        .unwrap();
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![]);
}

#[test]
fn taking_back_the_last_permission_of_an_app_unvouches_and_one_of_two_does_not() {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    host.allow(12, "shop", 7).unwrap();
    host.allow(13, "bank", 1).unwrap();
    assert_eq!(host.standing(), 3);
    host.told();

    host.revoke(14, "shop", 1).unwrap();
    assert_eq!(host.standing(), 2);
    assert_eq!(
        host.told(),
        vec![],
        "shop still has one, of the other token"
    );

    host.revoke(15, "shop", 7).unwrap();
    assert_eq!(host.standing(), 1);
    assert_eq!(
        host.told(),
        vec![said("unvouch", "shop")],
        "none remains for shop; the bank's is not counted for it"
    );

    // Taking back what is not there says it again (it changes nothing),
    // and never for a name that could not have been vouched for.
    host.revoke(16, "shop", 7).unwrap();
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
    host.revoke(17, "tokens", 1).unwrap();
    host.revoke(18, "Not A Name", 1).unwrap();
    assert_eq!(host.told(), vec![]);

    host.revoke(19, "bank", 1).unwrap();
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![said("unvouch", "bank")]);
}

#[test]
fn an_app_that_gives_its_last_permission_up_is_unvouched_on_its_own_chain() {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    host.allow(12, "shop", 7).unwrap();
    host.told();
    host.call("shop", 13, "give_up", psio::to_pssz(&(1u32,)))
        .unwrap();
    assert_eq!(host.told(), vec![], "one of two");
    host.call("shop", 14, "give_up", psio::to_pssz(&(7u32,)))
        .unwrap();
    assert_eq!(host.standing(), 0);
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
}

fn row(host: &Host, app: &str, token: u32) -> Option<Vec<u8>> {
    host.store
        .get("Standing", &psio::to_key(&(app.to_string(), token)))
}

#[test]
fn a_host_that_refuses_the_vouch_fails_the_grant_in_its_own_words_and_the_table_is_as_it_was() {
    let mut host = Host::start();
    // No permission before: none after.
    host.refuses = Some("a standing permission is given in a page of tokens".to_string());
    host.changes();
    let failed = host.allow(11, "shop", 1).unwrap_err();
    assert!(
        failed.contains("a standing permission is given in a page of tokens"),
        "{failed}"
    );
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    assert_eq!(host.standing(), 0, "no new row is left");
    assert_eq!(
        host.changes(),
        2,
        "the views were told of the row, and of its going"
    );

    // A permission before (given when the host took it): that one after,
    // byte for byte, whatever the refused change would have made of it.
    host.refuses = None;
    host.allow(12, "shop", 1).unwrap();
    let before = row(&host, "shop", 1).expect("the row");
    host.told();
    host.changes();
    host.refuses = Some("not now".to_string());
    let wider = psio::to_pssz(&(
        "shop".to_string(),
        1u32,
        "50".to_string(),
        "120".to_string(),
        7u32,
    ));
    let failed = host.call(VIEW, 13, "allow", wider).unwrap_err();
    assert!(failed.contains("not now"), "{failed}");
    assert_eq!(host.told(), vec![said("vouch", "shop")]);
    assert_eq!(
        row(&host, "shop", 1),
        Some(before),
        "the row that was there, byte for byte"
    );
    assert_eq!(host.standing(), 1);
    assert_eq!(host.changes(), 2);

    // A request an app made stays waiting when the host refuses its grant.
    let asked = host
        .call(
            "bank",
            21,
            "request_permission",
            psio::to_pssz(&(1u32, "5".to_string(), "12".to_string(), 30u32)),
        )
        .unwrap_err();
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();
    assert!(host
        .call(VIEW, 22, "decide", psio::to_pssz(&(id.clone(), true)))
        .is_err());
    assert_eq!(row(&host, "bank", 1), None);
    host.refuses = None;
    host.call(VIEW, 23, "decide", psio::to_pssz(&(id, true)))
        .unwrap();
    assert!(row(&host, "bank", 1).is_some());
}

#[test]
fn the_key_of_an_app_alone_sorts_before_its_rows_and_after_every_smaller_apps() {
    let alone = |app: &str| psio::to_key(&app.to_string());
    let of = |app: &str, token: u32| psio::to_key(&(app.to_string(), token));
    // A key is its members' keys one after the other.
    assert!(of("shop", 7).starts_with(&alone("shop")));
    for token in [0, 1, 7, u32::MAX] {
        assert!(alone("shop") < of("shop", token));
        // Names that are prefixes of each other: "sho" < "shop" < "shop2".
        assert!(
            of("sho", token) < alone("shop"),
            "every row of a smaller app is before"
        );
        assert!(of("shop", token) < alone("shop2"));
        assert!(alone("shop") < of("shop2", token) && of("shop", u32::MAX) < of("shop2", token));
    }
}

#[test]
fn whether_a_permission_remains_is_one_keyed_read_among_apps_whose_names_begin_alike() {
    let mut host = Host::start();
    for (n, app) in ["sho", "shop", "shop2"].into_iter().enumerate() {
        host.allow(11 + n as u64, app, 1).unwrap();
    }
    host.allow(15, "shop", 7).unwrap();
    host.told();
    host.other.clear();
    host.revoke(16, "shop", 7).unwrap();
    assert_eq!(host.told(), vec![], "shop still has one");
    host.revoke(17, "shop", 1).unwrap();
    assert_eq!(
        host.told(),
        vec![said("unvouch", "shop")],
        "the neighbours' rows are not shop's"
    );
    host.revoke(18, "shop2", 1).unwrap();
    host.revoke(19, "sho", 1).unwrap();
    assert_eq!(
        host.told(),
        vec![said("unvouch", "shop2"), said("unvouch", "sho")]
    );
    assert_eq!(host.standing(), 0);
}

#[test]
fn a_permission_taken_back_while_the_host_cannot_be_told_fails_with_a_kind_of_its_own_and_again_mends_it(
) {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    host.told();
    host.changes();
    host.refuses_unvouch = Some("host: the record could not be written".to_string());
    let failed = host.revoke(12, "shop", 1).unwrap_err();
    assert_eq!(
        failed,
        "unvouch-failed: shop's permission is taken back here, but the host could not be told to forget it (the record could not be written): take it back again"
    );
    assert_eq!(host.standing(), 0, "the removal stands");
    assert_eq!(host.changes(), 1, "and the views were told");
    assert_eq!(host.told(), vec![said("unvouch", "shop")]);
    // The app that gives its own up while the host cannot be told: the same.
    host.refuses_unvouch = None;
    host.allow(13, "bank", 1).unwrap();
    host.told();
    host.refuses_unvouch = Some("no".to_string());
    assert!(host
        .call("bank", 14, "give_up", psio::to_pssz(&(1u32,)))
        .unwrap_err()
        .starts_with("unvouch-failed: bank's permission"));
    // Again, with no row there: the host's note is cleared, and that is success.
    host.refuses_unvouch = None;
    host.told();
    host.revoke(15, "shop", 1).unwrap();
    host.revoke(16, "bank", 1).unwrap();
    assert_eq!(
        host.told(),
        vec![said("unvouch", "shop"), said("unvouch", "bank")]
    );
}
