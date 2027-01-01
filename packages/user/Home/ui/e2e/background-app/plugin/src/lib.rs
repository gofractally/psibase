//! THE CLIENT PLUGIN OF THE APP OF HOME'S NODE WALK OF "BACKGROUND
//! TRANSACTIONS" (`../../background.mjs`): an app that asks the person
//! whether it may submit transactions in the background, and sends one of
//! its own accord whether they said yes or not, so that the walk sees what
//! the host does with it either way
//! (packages/user/Supervisor/BACKGROUND-SEND.md).
//!
//! The four methods are those of psicl's test plugin
//! (rust/psicl/tests/echo-plugin: `bg_on`, `bg_ask`, `bg_arm`, `bg_sent`).
//! The one difference: that plugin is handed the action's packed arguments
//! by its caller, and a page has nothing to pack them with. This one sends
//! its own service's one action and packs it here.
//!
//! It keeps nothing on the device and is in no package but the walk's own.

use pcp::{host, interface, method, MethodNumber, Result, Signal};
use psibase_client_plugin as pcp;
use std::cell::RefCell;

/// This app's service's one action (`../service`): it takes nothing and
/// adds one stamp to the sender's card.
const ACTION: MethodNumber = method!("stamp");

interface! {
    pub trait Api = "stamp-card" {
        /// Whether the host says the person's switch is on for this app
        /// (`host::background`): nobody is asked.
        fn bg_on() -> bool;
        /// Has the person asked (`host::background_ask`), with this app's
        /// own words for why. Whether they allowed it, and the host's words
        /// if it would not ask.
        fn bg_ask(reason: String) -> (bool, String);
        /// ONE SEND OF THE PLUGIN'S OWN ACCORD. Answers at once, with the
        /// number of this send (1 for the first since the plugin started),
        /// having started a task of its own that asks for one wake, for
        /// now (`host::wake_at`). WHEN THE WAKE COMES that task, serving
        /// nobody, sends one `stamp` under `words` (`submit_under`), and
        /// keeps what became of it for `bg_sent`.
        fn bg_arm(words: String) -> u32;
        /// What became of send `number`: whether it was applied, and then
        /// the transaction's id; otherwise the refusal, in the host's
        /// words. Answered when it is known (it waits for the thing
        /// itself, on no clock).
        fn bg_sent(number: u32) -> (bool, String);
    }
}

struct StampCard;

thread_local! {
    /// What became of each transaction this plugin sent of its own accord
    /// (`bg_arm`), by its number less one: none while it is not known.
    static BG_SENT: RefCell<Vec<Option<(bool, String)>>> = const { RefCell::new(Vec::new()) };
    static BG_SENT_MORE: Signal = Signal::new();
}

impl ApiHandler for StampCard {
    async fn bg_on(&self) -> Result<bool> {
        host::background().await
    }

    async fn bg_ask(&self, reason: String) -> Result<(bool, String)> {
        match host::background_ask(reason).await {
            Ok(allowed) => Ok((allowed, String::new())),
            Err(error) => Ok((false, error.to_string())),
        }
    }

    async fn bg_arm(&self, words: String) -> Result<u32> {
        let number = BG_SENT.with(|sent| {
            let mut sent = sent.borrow_mut();
            sent.push(None);
            sent.len()
        });
        // A task of the plugin's own: it serves no request when the wake
        // comes, so what it sends then is sent of the plugin's own accord.
        pcp::spawn(async move {
            let became = match host::wake_at(pcp::now_ms() / 1000).await {
                Err(error) => (false, error.to_string()),
                Ok(()) => {
                    let mut tx = host::transaction();
                    // (The action's arguments: none, as psio packs none.)
                    tx.add(ACTION, psio::to_pssz(&()));
                    match tx.submit_under(words).await {
                        // (The id as the page shows it: hex, and nothing
                        // where the host states none.)
                        Ok(applied) => {
                            (true, applied.id.map(psio::to_hex_lower).unwrap_or_default())
                        }
                        Err(error) => (false, error.to_string()),
                    }
                }
            };
            BG_SENT.with(|sent| sent.borrow_mut()[number - 1] = Some(became));
            BG_SENT_MORE.with(|more| more.notify_all());
            Ok(())
        });
        Ok(number as u32)
    }

    async fn bg_sent(&self, number: u32) -> Result<(bool, String)> {
        let more = BG_SENT_MORE.with(|more| more.clone());
        loop {
            // (Taken before the look: what comes between the look and the
            // wait is not missed.)
            let next = more.wait();
            let known = BG_SENT.with(|sent| {
                sent.borrow()
                    .get((number as usize).wrapping_sub(1))
                    .cloned()
            });
            match known {
                None => return Err(pcp::Error::new(format!("there is no send {number}"))),
                Some(Some(became)) => return Ok(became),
                Some(None) => next.await,
            }
        }
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&StampCard, &m.method, &m.body).await },
}
