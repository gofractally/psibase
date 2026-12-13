//! A deposit and a withdrawal, with the host and the wallet's plugin
//! played here: the movement is ASKED of the wallet (`request_payment`),
//! never built or added by this plugin; one transaction; while the person
//! has not decided, nothing is added and the wallet's `needs-user` goes up
//! to the view as the wallet said it; a decline is taken as no.

use exchange_client_plugin::__dispatcher as plugin;
use exchange_client_plugin::act::{WalletAddress, WalletLimits, BACK, DECLINED};
use exchange_client_plugin::api;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK, VIEWS};
use psibase_client_plugin::host::{api::args, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

const VIEW: &str = "exchange/view";
const NEEDS: &str =
    "needs-user: tokens 0123456789abcdef0123456789abcdef: approve this in your wallet";

#[derive(Clone, Copy)]
enum Wallet {
    Pays,
    Declines,
    NeedsUser,
}

#[derive(Debug, Clone, PartialEq)]
struct Asked {
    token: u32,
    amount: String,
    from: WalletAddress,
    to: WalletAddress,
    standing: Option<WalletLimits>,
    back: String,
}

struct Host {
    wallet: Wallet,
    /// Whether the exchange already holds token 3.
    offered: bool,
    store: Store,
    next: u64,
    open: std::collections::BTreeMap<u64, Vec<(String, String)>>,
    asked: Vec<Asked>,
    submitted: Vec<Vec<(String, String)>>,
    dropped: u32,
    events: Vec<String>,
}

impl Host {
    fn new(user: &str, wallet: Wallet) -> Host {
        broker::reset();
        broker::login(plugin, user, "exchange", "c0ffee");
        Host {
            wallet,
            offered: true,
            store: Store::default(),
            next: 100,
            open: Default::default(),
            asked: Vec::new(),
            submitted: Vec::new(),
            dropped: 0,
            events: Vec::new(),
        }
    }

    /// The node: token 3 is BTC of 8 decimals, token 4 has no symbol.
    fn node(&self, query: &str) -> String {
        let token = |id: u32, symbol: &str| {
            format!(
                r#"{{"id":{id},"precision":8,"symbol":"{symbol}","issuer":"bank","firm":true,"settings":7,"proxies":0,"mayProxy":0,"refused":""}}"#
            )
        };
        let mut data = Vec::new();
        if query.contains("tokenOffered") {
            data.push(format!(r#""tokenOffered":{}"#, self.offered));
        }
        if query.contains("funds(") {
            data.push(r#""funds":[{"token":3,"held":"12345","opened":true,"frozen":false,"owed":"0","short":"0"}]"#.to_string());
            data.push(format!(r#""t3":{}"#, token(3, "btc")));
        }
        if query.contains("token(id:4)") {
            data.push(format!(r#""token":{}"#, token(4, "")));
        } else if query.contains("token(") {
            data.push(format!(r#""token":{}"#, token(3, "btc")));
        }
        format!(r#"{{"data":{{{}}}}}"#, data.join(","))
    }

    fn call(&mut self, method: &str, body: Vec<u8>) -> Result<api::Receipt, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: VIEW.to_string(),
                origin: Some("exchange".to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let mut reply = None;
        for _ in 0..400 {
            let sent = broker::sent();
            if sent.is_empty() && reply.is_some() {
                break;
            }
            for envelope in sent {
                if envelope.in_reply_to == Some(request) {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let applied = || {
                    psio::to_pssz(&Applied {
                        id: "ab12".to_string(),
                        block: Some(Stamp {
                            number: 41,
                            id: "id41".to_string(),
                        }),
                    })
                };
                let (how, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "read") | (HOST, "read_at") => {
                        let query = match envelope.method.as_str() {
                            "read" => String::from_utf8(psio::from_pssz::<args::read>(&envelope.body).unwrap().request.body).unwrap(),
                            _ => String::from_utf8(psio::from_pssz::<args::read_at>(&envelope.body).unwrap().request.body).unwrap(),
                        };
                        (OK, psio::to_pssz(&Stamped { body: self.node(&query).into_bytes(), block: Some(Stamp { number: 41, id: "id41".to_string() }) }))
                    }
                    (HOST, "table_get") => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.get(&a.table, &a.key)))
                    }
                    (HOST, "table_range") => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap()))
                    }
                    (HOST, "table_apply") => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.store.apply(&a.writes)))
                    }
                    (HOST, "tx_open") => {
                        self.next += 1;
                        self.open.insert(self.next, Vec::new());
                        (OK, psio::to_pssz(&self.next))
                    }
                    (HOST, "tx_add") => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.open.get_mut(&a.handle).expect("an open transaction").extend(a.actions.into_iter().map(|action| ("exchange".to_string(), action.method)));
                        (OK, Vec::new())
                    }
                    (HOST, "tx_add_allowed") => panic!("the exchange's plugin said the person allowed an action: only the owning app's plugin says that"),
                    (HOST, "tx_submit") => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(self.open.remove(&a.handle).expect("an open transaction"));
                        (OK, applied())
                    }
                    (HOST, "tx_drop") => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.open.remove(&a.handle).expect("an open transaction is dropped");
                        self.dropped += 1;
                        (OK, Vec::new())
                    }
                    (HOST, _) => continue,
                    ("tokens", "request_payment") => {
                        let (tx, token, amount, from, to, _memo, standing, back): (u64, u32, String, WalletAddress, WalletAddress, String, Option<WalletLimits>, String) = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(Asked { token, amount, from, to, standing, back });
                        match self.wallet {
                            Wallet::Pays => {
                                // The wallet's own transfer, added by the wallet.
                                self.open.get_mut(&tx).expect("the transaction this plugin opened").push(("tokens".to_string(), "transfer".to_string()));
                                (OK, psio::to_pssz(&true))
                            }
                            Wallet::Declines => (OK, psio::to_pssz(&false)),
                            Wallet::NeedsUser => (ERROR, psio::to_pssz(&NEEDS.to_string())),
                        }
                    }
                    ("tokens", "deposit_into" | "withdraw_from") => panic!("the wallet's {} was called: a movement is asked with request_payment", envelope.method),
                    // (What the grant's reads ask: the wallet here knows none of them.)
                    ("tokens", _) => (ERROR, psio::to_pssz(&"no such method".to_string())),
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
                broker::reply(plugin, envelope.request, how, body);
            }
        }
        let reply = reply.expect("the plugin answered");
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn deposit(&mut self, token: u32, units: u64) -> Result<api::Receipt, String> {
        self.call("deposit", psio::to_pssz(&(token, units, String::new())))
    }
    fn withdraw(&mut self, token: u32, units: u64) -> Result<api::Receipt, String> {
        self.call("withdraw", psio::to_pssz(&(token, units, String::new())))
    }
}

fn pair(service: &str, method: &str) -> (String, String) {
    (service.to_string(), method.to_string())
}

fn trading(user: &str) -> WalletAddress {
    WalletAddress {
        trustee: "exchange".to_string(),
        beneficiary: user.to_string(),
        kind: 16,
        ..WalletAddress::default()
    }
}

#[test]
fn a_deposit_is_one_transaction_of_the_wallets_transfer_asked_for_not_built() {
    let mut host = Host::new("alice", Wallet::Pays);
    let receipt = host.deposit(3, 12_345).unwrap();
    // Asked once: the amount as a plain decimal of the token, from her
    // balance (no source named) into what the exchange holds for HER, no
    // standing permission proposed, and the path she returns to.
    assert_eq!(
        host.asked,
        [Asked {
            token: 3,
            amount: "0.00012345".to_string(),
            from: WalletAddress::default(),
            to: trading("alice"),
            standing: None,
            back: BACK.to_string()
        }]
    );
    assert_eq!(host.submitted, [vec![pair("tokens", "transfer")]]);
    assert_eq!(receipt.block, 41);
    // Her trading balance is read again and her views are told.
    assert!(
        host.events.iter().any(|e| e == "funds_changed"),
        "{:?}",
        host.events
    );
}

#[test]
fn a_token_the_exchange_does_not_hold_yet_is_taken_up_in_the_same_transaction() {
    let mut host = Host::new("alice", Wallet::Pays);
    host.offered = false;
    host.deposit(3, 500).unwrap();
    assert_eq!(
        host.submitted,
        [vec![pair("exchange", "offer"), pair("tokens", "transfer")]]
    );
}

#[test]
fn a_withdrawal_asks_to_bring_her_tokens_home_and_nothing_else() {
    let mut host = Host::new("alice", Wallet::Pays);
    host.withdraw(3, 10_000).unwrap();
    // Out of what the exchange holds for her, into her own balance.
    assert_eq!(
        host.asked,
        [Asked {
            token: 3,
            amount: "0.0001".to_string(),
            from: trading("alice"),
            to: WalletAddress {
                trustee: "alice".to_string(),
                beneficiary: "alice".to_string(),
                ..WalletAddress::default()
            },
            standing: None,
            back: BACK.to_string()
        }]
    );
    assert_eq!(host.submitted, [vec![pair("tokens", "transfer")]]);
}

#[test]
fn while_the_person_has_not_decided_nothing_is_sent_and_the_wallets_words_go_up_as_they_are() {
    for withdraw in [false, true] {
        let mut host = Host::new("alice", Wallet::NeedsUser);
        let refused = if withdraw {
            host.withdraw(3, 10_000)
        } else {
            host.deposit(3, 10_000)
        };
        assert_eq!(refused.unwrap_err(), NEEDS);
        assert!(host.submitted.is_empty() && host.open.is_empty());
        assert_eq!(host.dropped, 1);
        assert!(
            !host.events.iter().any(|e| e == "funds_changed"),
            "nothing is said to have moved"
        );
        // Asked again once she decided: the same request, and it goes through.
        host.wallet = Wallet::Pays;
        if withdraw {
            host.withdraw(3, 10_000)
        } else {
            host.deposit(3, 10_000)
        }
        .unwrap();
        assert_eq!(host.asked[0], host.asked[1]);
        assert_eq!(host.submitted.len(), 1);
    }
}

#[test]
fn a_decline_is_no_and_is_not_asked_again() {
    let mut host = Host::new("alice", Wallet::Declines);
    assert_eq!(
        host.deposit(3, 10_000).unwrap_err(),
        format!("declined: {DECLINED}")
    );
    assert_eq!(
        host.withdraw(3, 10_000).unwrap_err(),
        format!("declined: {DECLINED}")
    );
    assert!(host.submitted.is_empty());
    assert_eq!((host.asked.len(), host.dropped), (2, 2), "each asked once");
}

#[test]
fn nothing_is_asked_of_the_wallet_for_nobody_or_for_nothing() {
    let mut host = Host::new("alice", Wallet::Pays);
    assert!(host.deposit(3, 0).is_err() && host.withdraw(3, 0).is_err());
    let mut out = Host::new("", Wallet::Pays);
    assert!(out.deposit(3, 5).is_err() && out.withdraw(3, 5).is_err());
    assert!(host.asked.is_empty() && out.asked.is_empty());
}
