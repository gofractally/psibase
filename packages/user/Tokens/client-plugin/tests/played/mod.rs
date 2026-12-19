//! THE PLAYED HOST'S ACCOUNTS, for the suites of this crate: what the
//! plugin asks of the host about accounts (`account_names`, `account_of`)
//! is answered by the runtime's own played host
//! (`psibase_client_plugin::names::testing::Played`: every host's rule,
//! with a node that has the rows a test registers).

#![allow(dead_code)]

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::names::testing::Played;
use psibase_client_plugin::rt::testing as broker;
use psibase_client_plugin::rt::Dispatcher;
use psibase_client_plugin::AccountNumber;
use std::cell::RefCell;

thread_local! {
    static PLAYED: RefCell<Played> = RefCell::new(Played::new());
    /// How many times the plugin called the host's `account_names`.
    static NAMES_ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// While set: the host fails every `account_names` with these words.
    static NAMES_FAIL: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// From now on the host FAILS the plugin's `account_names` with these
/// words (`None`: it answers again).
pub fn names_fail(why: Option<&str>) {
    NAMES_FAIL.with(|f| *f.borrow_mut() = why.map(str::to_string));
}

/// A node with no account, and a host that has read nothing.
pub fn reset() {
    PLAYED.with(|p| *p.borrow_mut() = Played::new());
    NAMES_ASKED.with(|n| n.set(0));
    NAMES_FAIL.with(|f| *f.borrow_mut() = None);
}

/// How many times the plugin called the host's `account_names` (each call
/// names at most 64 accounts), whatever the host then had to ask the node.
pub fn names_asked() -> u32 {
    NAMES_ASKED.with(std::cell::Cell::get)
}

/// The account `spelling` is registered: the node has its row.
pub fn register(spelling: &str) -> AccountNumber {
    PLAYED.with(|p| p.borrow_mut().register(spelling))
}

/// Every request the node was made about accounts: the numbers asked.
pub fn node_requests() -> Vec<Vec<u64>> {
    PLAYED.with(|p| {
        p.borrow()
            .requests
            .iter()
            .map(|(_, numbers)| numbers.clone())
            .collect()
    })
}

fn serve(plugin: Dispatcher, every: bool) -> Vec<Envelope> {
    let mut rest = Vec::new();
    loop {
        let out = broker::sent();
        if out.is_empty() {
            return rest;
        }
        for e in out {
            let asked = e.to == HOST
                && e.in_reply_to.is_none()
                && (e.method == "account_names" || e.method == "account_of");
            if !asked {
                rest.push(e);
                continue;
            }
            if e.method == "account_names" {
                NAMES_ASKED.with(|n| n.set(n.get() + 1));
                if let Some(why) = NAMES_FAIL.with(|f| f.borrow().clone()) {
                    broker::reply(plugin, e.request, ERROR, psio::to_pssz(&why));
                    continue;
                }
            }
            if every && e.method == "account_of" {
                let spelling = psio::from_pssz::<args::account_of>(&e.body)
                    .unwrap()
                    .spelling;
                if psibase_client_plugin::names::typed_number(&spelling).is_some() {
                    register(&spelling);
                }
            }
            let answer = PLAYED
                .with(|p| p.borrow_mut().host_call("tokens", &e.method, &e.body))
                .expect("one of the two account calls");
            match answer {
                Ok(body) => broker::reply(plugin, e.request, OK, body),
                Err(text) => broker::reply(plugin, e.request, ERROR, psio::to_pssz(&text)),
            }
        }
    }
}

/// What the plugin sent, after the played host answered what it asked of
/// the accounts from the rows the test registered.
pub fn sent(plugin: Dispatcher) -> Vec<Envelope> {
    serve(plugin, false)
}

/// The same FOR A SUITE THAT IS NOT ABOUT NAMES: every name a person types
/// there is a registered account (it is registered as it is asked for).
pub fn sent_where_every_name_is_registered(plugin: Dispatcher) -> Vec<Envelope> {
    serve(plugin, true)
}
