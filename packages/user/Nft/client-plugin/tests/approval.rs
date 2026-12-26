//! Drive the exported plugin with broker envelopes. The host plays the
//! service, persistent storage, the two views and the transaction handle.

use nft_client_plugin::{__dispatcher as plugin, api::Request};
use psibase::{services::nft::Wrapper as Service, AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{api::args, Action, Allowed};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

type Reply = Result<Vec<u8>, String>;
const APP: &str = "tickets";
const VIEW: &str = "nft/view";
const TX: u64 = 7;
const NFT: u32 = 42;
const MEMO: &str = "Accept ticket";

#[derive(Default)]
struct Host {
    store: Store,
    next: u64,
    presented: Vec<String>,
    dismissed: Vec<String>,
    added: Vec<Action>,
    issuer: &'static str,
    owner: &'static str,
    asked: usize,
    fail_tx: bool,
    lose_write: bool,
}

impl Host {
    fn new() -> Self {
        let mut host = Self {
            issuer: APP,
            owner: "alice",
            ..Self::default()
        };
        host.login("alice");
        host
    }

    fn login(&mut self, user: &str) {
        broker::reset();
        broker::login(plugin, user, "nft", "c0ffee");
        broker::sent();
    }

    fn call(&mut self, origin: &str, sender: &str, method: &str, body: Vec<u8>) -> Reply {
        self.next += 1;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request: self.next,
                from: sender.into(),
                origin: Some(origin.into()),
                method: method.into(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        for _ in 0..32 {
            for e in broker::sent() {
                if e.in_reply_to == Some(self.next) {
                    return if e.method == OK {
                        Ok(e.body)
                    } else {
                        Err(psio::from_pssz::<String>(&e.body).unwrap())
                    };
                }
                assert_eq!(e.to, HOST);
                let mut status = OK;
                let reply = match e.method.as_str() {
                    "card_changed" if e.request == 0 => continue,
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
                        assert!(a.writes.iter().all(|w| w.check));
                        psio::to_pssz(&(!self.lose_write && self.store.apply(&a.writes)))
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(a.route, "request");
                        assert_eq!(a.request.len(), 32);
                        assert!(a.request.bytes().all(|b| b.is_ascii_hexdigit()));
                        self.presented.push(a.request);
                        vec![]
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&e.body).unwrap();
                        self.dismissed.push(a.request);
                        vec![]
                    }
                    "query" => {
                        let data = serde_json::json!({"data": {"nftDetails": {
                            "issuer": {"account": self.issuer}, "owner": {"account": self.owner}
                        }}});
                        psio::to_pssz(&data.to_string().into_bytes())
                    }
                    "ask" => {
                        self.asked += 1;
                        psio::to_pssz(&1u32) // Browser refusal for a nonissuer.
                    }
                    "tx_add_allowed" => {
                        let a: args::tx_add_allowed = psio::from_pssz(&e.body).unwrap();
                        assert_eq!(a.handle, TX);
                        assert_eq!(a.how, Allowed::Once as u8);
                        assert_eq!(a.actions.len(), 1);
                        if self.fail_tx {
                            status = ERROR;
                            psio::to_pssz(&"refused: bad transaction".to_string())
                        } else {
                            self.added.extend(a.actions);
                            vec![]
                        }
                    }
                    other => panic!("unexpected host method {other}"),
                };
                broker::reply(plugin, e.request, status, reply);
            }
        }
        panic!("NFT never replied")
    }

    fn app(&mut self, method: &str, body: Vec<u8>) -> Reply {
        self.call(APP, APP, method, body)
    }

    fn view(&mut self, method: &str, body: Vec<u8>) -> Reply {
        self.call("nft", VIEW, method, body)
    }

    fn request(&mut self, id: &str) -> Request {
        let row = self
            .view("request", psio::to_pssz(&(id.to_string(),)))
            .unwrap();
        psio::from_pssz(&row).unwrap()
    }

    fn decide(&mut self, id: &str, allow: bool) -> Reply {
        self.view("answer_request", psio::to_pssz(&(id.to_string(), allow)))
    }

    fn prepare(&mut self) -> Reply {
        self.app("prepare_accept", psio::to_pssz(&(NFT, MEMO.to_string())))
    }

    fn assert_added(&self, action: psibase::Action) {
        assert_eq!(self.added.len(), 1);
        assert_eq!(self.added[0].method, action.method.to_string());
        assert_eq!(self.added[0].data, action.rawData);
    }
}

fn receive() -> Vec<u8> {
    psio::to_pssz(&(TX, NFT, MEMO.to_string()))
}

fn offer(to: &str) -> Vec<u8> {
    psio::to_pssz(&(TX, NFT, to.to_string(), MEMO.to_string()))
}

fn asked(reply: Reply) -> String {
    let why = reply.unwrap_err();
    why.strip_prefix("needs-user: nft ")
        .unwrap_or_else(|| panic!("{why}"))
        .split_once(": ")
        .unwrap()
        .0
        .to_string()
}

#[test]
fn prepare_across_a_wallet_prompt_preserves_the_approval_until_accept() {
    let mut h = Host::new();
    let id = asked(h.prepare());
    assert_eq!(asked(h.prepare()), id);
    assert_eq!(h.presented, vec![id.clone(), id.clone()]);
    assert_eq!(
        h.request(&id),
        Request {
            id: id.clone(),
            account: "alice".into(),
            app: APP.into(),
            operation: "accept".into(),
            nft: NFT,
            to: String::new(),
            memo: MEMO.into()
        }
    );
    h.decide(&id, true).unwrap();
    assert_eq!(h.dismissed, std::slice::from_ref(&id));
    assert!(h.decide(&id, true).is_err());
    h.prepare().unwrap();
    h.prepare().unwrap();
    assert!(h.added.is_empty());
    h.app("accept", receive()).unwrap();
    assert_ne!(asked(h.app("accept", receive())), id);
    h.assert_added(Service::pack().debit(NFT, Memo::new(MEMO.into()).unwrap()));
}

#[test]
fn only_the_nft_view_as_the_original_account_can_read_or_answer() {
    let mut h = Host::new();
    let id = asked(h.prepare());
    for (origin, sender) in [
        ("nft", APP),
        ("nft", "nft"),
        (APP, VIEW),
        ("nft", "tickets/view"),
        (APP, APP),
        ("shop", "shop/view"),
        ("nft", HOST),
    ] {
        assert!(h
            .call(origin, sender, "request", psio::to_pssz(&(id.clone(),)))
            .is_err());
        assert!(h
            .call(
                origin,
                sender,
                "answer_request",
                psio::to_pssz(&(id.clone(), true))
            )
            .is_err());
    }
    h.login("bob");
    assert!(h.decide(&id, true).is_err());
    h.login("alice");
    assert!(h.decide("wrong", true).is_err());
    h.decide(&id, true).unwrap();
    h.login("bob");
    assert_ne!(asked(h.app("accept", receive())), id);
    assert!(h.added.is_empty());
}

#[test]
fn indirect_calls_views_and_unsigned_requests_cannot_spend_approval() {
    let mut h = Host::new();
    let id = asked(h.prepare());
    h.decide(&id, true).unwrap();
    for (origin, sender) in [
        ("shop", APP),
        (APP, "shop"),
        (APP, "tickets/view"),
        ("", ""),
        ("", HOST),
        (HOST, HOST),
        ("tickets/view", "tickets/view"),
    ] {
        assert!(h
            .call(origin, sender, "accept", receive())
            .unwrap_err()
            .starts_with("refused:"));
    }
    h.login("");
    assert!(h
        .app("accept", receive())
        .unwrap_err()
        .starts_with("not-signed-in:"));
    assert!(h.added.is_empty());
    h.login("alice");
    h.app("accept", receive()).unwrap();
}

#[test]
fn changing_app_nft_memo_operation_or_recipient_needs_a_new_decision() {
    for (app, method, body) in [
        ("shop", "accept", receive()),
        (
            APP,
            "accept",
            psio::to_pssz(&(TX, NFT + 1, MEMO.to_string())),
        ),
        (
            APP,
            "accept",
            psio::to_pssz(&(TX, NFT, "Other".to_string())),
        ),
        (APP, "withdraw", receive()),
    ] {
        let mut h = Host::new();
        let id = asked(h.prepare());
        h.decide(&id, true).unwrap();
        assert_ne!(asked(h.call(app, app, method, body)), id);
        assert!(h.added.is_empty());
    }
    let mut h = Host::new();
    let id = asked(h.app("offer", offer("bob")));
    h.decide(&id, true).unwrap();
    assert_ne!(asked(h.app("offer", offer("carol"))), id);
    assert!(h.added.is_empty());
}

#[test]
fn issuer_and_owner_are_checked_again_before_credit_or_uncredit() {
    for (method, body) in [("offer", offer("bob")), ("withdraw", receive())] {
        let mut h = Host::new();
        let id = asked(h.app(method, body.clone()));
        let row = h.request(&id);
        assert_eq!(row.operation, method);
        assert_eq!(row.to, if method == "offer" { "bob" } else { "" });
        h.decide(&id, true).unwrap();
        h.owner = "carol";
        assert!(h.app(method, body.clone()).is_err());
        h.owner = "alice";
        h.issuer = "shop";
        assert!(h.app(method, body.clone()).is_err());
        assert_eq!(h.asked, usize::from(method == "offer"));
        assert!(h.added.is_empty());
        h.issuer = APP;
        h.app(method, body).unwrap();
        let memo = Memo::new(MEMO.into()).unwrap();
        h.assert_added(if method == "offer" {
            Service::pack().credit(NFT, AccountNumber::from_exact("bob").unwrap(), memo)
        } else {
            Service::pack().uncredit(NFT, memo)
        });
    }
}

#[test]
fn refusal_is_reported_once_and_a_new_request_needs_a_fresh_decision() {
    let mut h = Host::new();
    let id = asked(h.app("accept", receive()));
    h.decide(&id, false).unwrap();
    assert!(h.prepare().unwrap_err().starts_with("declined:"));
    assert_ne!(asked(h.prepare()), id);
    assert!(h.decide(&id, true).is_err());
    assert!(h.added.is_empty());
}

#[test]
fn stale_dialog_expired_approval_and_clock_rollback_are_rejected() {
    let mut h = Host::new();
    let id = asked(h.prepare());
    broker::advance(300_000);
    assert!(h.decide(&id, true).is_err());
    let next = asked(h.prepare());
    assert_ne!(id, next);
    h.decide(&next, true).unwrap();
    broker::advance(300_000);
    let third = asked(h.app("accept", receive()));
    assert_ne!(next, third);
    h.decide(&third, true).unwrap();
    broker::set_now(1_000);
    assert_ne!(asked(h.app("accept", receive())), third);
    assert!(h.added.is_empty());
}

#[test]
fn concurrent_decision_or_consumption_conflicts_fail_closed_and_a_failed_tx_cannot_retry_unasked() {
    let mut h = Host::new();
    let id = asked(h.prepare());
    h.lose_write = true;
    assert!(h.decide(&id, true).is_err());
    assert!(h.dismissed.is_empty());
    h.lose_write = false;
    h.decide(&id, true).unwrap();
    h.lose_write = true;
    assert!(h.app("accept", receive()).is_err());
    h.lose_write = false;
    h.fail_tx = true;
    assert!(h
        .app("accept", receive())
        .unwrap_err()
        .contains("bad transaction"));
    h.fail_tx = false;
    assert_ne!(asked(h.app("accept", receive())), id);
    assert!(h.added.is_empty());
}

#[test]
fn invalid_arguments_never_reach_the_confirmation_view() {
    let mut h = Host::new();
    for to in ["", " ", "alice", "/invalid"] {
        assert!(h.app("offer", offer(to)).is_err());
    }
    assert!(h
        .app("prepare_accept", psio::to_pssz(&(NFT, "x".repeat(81))))
        .is_err());
    assert!(h.presented.is_empty() && h.added.is_empty());
}
