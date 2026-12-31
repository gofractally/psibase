//! The standing permissions the wallet's plugin keeps: a row of its own
//! table `Standing` for (app, token), written when the user gave one in
//! the wallet's own view and removed when it was taken back or given up.
//! The row is the whole permission: the plugin decides from it, and no
//! host is told of it. No node and no broker: a host is played here (its
//! storage for the persistent tables).

mod played;

use psibase_client_plugin::envelope::{Envelope, HOST, NEXT, OK};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use tokens_client_plugin::__dispatcher as plugin;

const VIEW: &str = "tokens/view";

/// The user holds two tokens, so that an app can have two permissions.
const SNAPSHOT: &str = r#"{"data":{
  "mine":{"edges":[
    {"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
      "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}},
    {"node":{"tokenId":7,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"5000","terms":3,"orders":0,
      "token":{"id":7,"precision":2,"flags":0,"issuer":"alice","issued":"1000","retired":"0","maxIssued":"100000","icon":null,"name":"cat"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[]}}"#;

/// The host: the persistent tables, and what the plugin asked of it.
#[derive(Default)]
struct Host {
    store: Store,
    /// Every other request to the host, by method.
    other: Vec<String>,
    /// The subscription's request, once made.
    subscription: Option<u64>,
}

impl Host {
    /// Signs alice in and answers the wallet query.
    fn start() -> Host {
        broker::reset();
        played::reset();
        let mut host = Host::default();
        broker::login(plugin, "alice", "tokens", "c0ffee");
        host.serve(None);
        let subscription = host.subscription.expect("the wallet subscribes");
        let update = host::Update {
            block: 40,
            answer: Some(SNAPSHOT.as_bytes().to_vec()),
            events: vec![],
            time: None,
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
            let out = played::sent_where_every_name_is_registered(plugin);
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
                let (method, body) = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.get(&a.table, &a.key).unwrap()),
                        )
                    }
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        (
                            OK,
                            psio::to_pssz(&self.store.scan(&a.table, &a.page).unwrap()),
                        )
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes).unwrap()))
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

    fn standing(&self) -> usize {
        self.store.len("Standing")
    }
}

fn row(host: &Host, app: &str, token: u32) -> Option<Vec<u8>> {
    host.store
        .get("Standing", &psio::to_key(&(app.to_string(), token)))
        .unwrap()
}

#[test]
fn a_permission_given_in_the_wallets_own_view_is_a_row_of_its_own() {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    assert!(row(&host, "shop", 1).is_some(), "written down");
    // The name as the chain writes it is what is kept.
    host.allow(12, " bank ", 1).unwrap();
    assert!(row(&host, "bank", 1).is_some());
    // Changed limits are given again: the same row.
    host.allow(13, "shop", 1).unwrap();
    assert_eq!(host.standing(), 2);
    // An account whose name no app can have (the broker's rule: a letter
    // first, and not a node-local service's): kept and removed as any.
    host.allow(14, "x-local", 1).unwrap();
    host.allow(15, "1digit", 1).unwrap();
    assert_eq!(host.standing(), 4);
    host.revoke(16, "x-local", 1).unwrap();
    host.revoke(17, "1digit", 1).unwrap();
    assert_eq!(host.standing(), 2);
    // The permission is the row and nothing else: the host was asked for nothing beside its tables.
    assert_eq!(host.other, Vec::<String>::new());
}

#[test]
fn a_permission_is_not_written_when_it_is_refused() {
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
}

#[test]
fn nothing_another_apps_view_started_gives_a_permission() {
    let mut host = Host::start();
    // Shop's plugin asks, on a request shop's view started: the request
    // goes to the user and nothing is given.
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
    let id = asked
        .split(' ')
        .nth(2)
        .unwrap()
        .trim_end_matches(':')
        .to_string();

    // The wallet's commands that give one, reached on a chain of requests
    // shop's view started (shop's plugin; and, were the broker ever to let
    // it through, the wallet's own view's name): refused, nothing written.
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

    // The user decides it in the wallet's own view: given there.
    host.call(VIEW, 24, "decide", psio::to_pssz(&(id.clone(), true)))
        .unwrap();
    assert!(row(&host, "shop", 1).is_some());
    assert!(
        host.other.iter().any(|m| m == "dismiss"),
        "{:?}",
        host.other
    );
    // Shop hears it, on its own chain.
    let heard = host
        .call(
            "shop",
            25,
            "request_permission",
            psio::to_pssz(&(1u32, "5".to_string(), "12".to_string(), 30u32)),
        )
        .unwrap();
    assert!(psio::from_pssz::<bool>(&heard).unwrap());
}

#[test]
fn a_request_the_user_declines_gives_no_permission() {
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
}

#[test]
fn taking_a_permission_back_removes_that_row_and_no_other() {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    host.allow(12, "shop", 7).unwrap();
    host.allow(13, "bank", 1).unwrap();
    assert_eq!(host.standing(), 3);

    host.revoke(14, "shop", 1).unwrap();
    assert_eq!(row(&host, "shop", 1), None);
    assert!(row(&host, "shop", 7).is_some() && row(&host, "bank", 1).is_some());

    // Taking back what is not there changes nothing.
    host.revoke(15, "shop", 1).unwrap();
    host.revoke(16, "tokens", 1).unwrap();
    host.revoke(17, "Not A Name", 1).unwrap();
    assert_eq!(host.standing(), 2);

    host.revoke(18, "shop", 7).unwrap();
    host.revoke(19, "bank", 1).unwrap();
    assert_eq!(host.standing(), 0);
}

#[test]
fn an_app_gives_up_its_own_permission_of_one_token_on_its_own_chain() {
    let mut host = Host::start();
    host.allow(11, "shop", 1).unwrap();
    host.allow(12, "shop", 7).unwrap();
    host.allow(13, "shop2", 1).unwrap();
    host.call("shop", 14, "give_up", psio::to_pssz(&(1u32,)))
        .unwrap();
    assert_eq!(row(&host, "shop", 1), None);
    assert!(
        row(&host, "shop", 7).is_some() && row(&host, "shop2", 1).is_some(),
        "its other token's, and a neighbour's, stay"
    );
    host.call("shop", 15, "give_up", psio::to_pssz(&(7u32,)))
        .unwrap();
    assert_eq!(host.standing(), 1);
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
