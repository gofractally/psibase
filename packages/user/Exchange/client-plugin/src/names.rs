//! How a token is called: THE WALLET'S WORD, never worked out here.
//!
//! The wallet's plugin answers anybody `token(id)`: its record of the
//! token, whose `label()` is the one rule for every view (the registered
//! symbol, or else the issuer's name of the token). This plugin asks it
//! once for each token it meets, when a read of the exchange's own service
//! brings one, and keeps the answer for the session (a label follows what
//! the wallet says the next time the plugin starts).
//!
//! Where the wallet cannot be asked (its plugin is not there, or does not
//! answer), a token is shown as the exchange's own service names it: its
//! symbol, or its number.

use psibase_client_plugin::{interface, Remote};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

interface! {
    pub trait Wallet = "tokens" {
        fn token(id: u32) -> Option<tokens_client_api::TokenInfo>;
    }
}

thread_local! {
    /// The wallet's label of each token asked about, and the note the
    /// wallet says stands beside it on request (its (i)); `None`: the
    /// wallet was asked and had no answer (it is not asked again this
    /// session).
    static NAMES: RefCell<BTreeMap<u32, Option<(String, String)>>> = const { RefCell::new(BTreeMap::new()) };
}

/// The wallet's label of `id`, where it was learned.
pub fn known(id: u32) -> Option<String> {
    NAMES
        .with(|n| n.borrow().get(&id).cloned().flatten())
        .map(|(label, _)| label)
}

/// What the wallet says stands beside the label of `id` on request: the
/// issuer's name of the token where the label is a symbol. Empty where
/// the wallet gives none, or was not asked.
pub fn note(id: u32) -> String {
    NAMES
        .with(|n| n.borrow().get(&id).cloned().flatten())
        .map_or(String::new(), |(_, note)| note)
}

/// The numbers of the tokens a read's answer carries: every object that
/// has a token's shape (`id`, `precision`, `symbol`, `issuer`).
pub fn tokens_in(data: &Value) -> Vec<u32> {
    fn walk(v: &Value, found: &mut Vec<u32>) {
        match v {
            Value::Object(o) => {
                if o.contains_key("precision")
                    && o.contains_key("symbol")
                    && o.contains_key("issuer")
                {
                    let id = crate::query::n64(&o.get("id").cloned().unwrap_or(Value::Null)) as u32;
                    if id > 0 && !found.contains(&id) {
                        found.push(id);
                    }
                }
                o.values().for_each(|inner| walk(inner, found));
            }
            Value::Array(a) => a.iter().for_each(|inner| walk(inner, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(data, &mut found);
    found
}

/// Asks the wallet's plugin how each of `ids` is called, those not asked
/// about before. A failure is kept as "no answer": nothing waits on it.
pub async fn learn(ids: Vec<u32>) {
    for id in ids {
        if NAMES.with(|n| n.borrow().contains_key(&id)) {
            continue;
        }
        let label = match wallet::Proxy(Remote::new("tokens")).token(id).await {
            Ok(Some(info)) => Some((info.label(), info.label_note().to_string())),
            _ => None,
        };
        NAMES.with(|n| n.borrow_mut().insert(id, label));
    }
}

/// Forgets what was learned (a new session, a test).
pub fn forget() {
    NAMES.with(|n| n.borrow_mut().clear());
}
