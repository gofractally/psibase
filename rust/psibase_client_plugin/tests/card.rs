//! The card convention's gate, without a host: a plugin that declares
//! `card` and answers it to the callers a card is for
//! (`card::for_this_caller`), and to nobody else. What it sends is read from
//! the outbox (`rt::testing`), as an app's own tests read it.

use pcp::card::{self, Card};
use pcp::envelope::{Envelope, ERROR, OK};
use pcp::rt::testing as host;
use pcp::{interface, Error, Result};
use psibase_client_plugin as pcp;

interface! {
    pub trait Api = "test" {
        /// What the app says of itself on the person's landing page.
        fn card() -> Card;
    }
}

const NOT_FOR_YOU: &str = "a card is for the landing page and the app's own view";

struct Plugin;

impl ApiHandler for Plugin {
    async fn card(&self) -> Result<Card> {
        if !card::for_this_caller() {
            return Err(Error::new(NOT_FOR_YOU));
        }
        Ok(Card {
            title: "Test".to_string(),
            ..Card::default()
        })
    }
}

pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Plugin, &m.method, &m.body).await },
}

const ALICE: &str = "alice-4821";
const VIEW: &str = "test/view";

fn start() {
    host::reset();
    host::login(__dispatcher, ALICE, "test", "c0ffee");
    assert!(host::sent().is_empty());
}

/// `from` asks `card`, on a chain of requests that a view of `origin`
/// started. The plugin's one reply to it.
fn asked(from: &str, origin: &str, request: u64) -> Envelope {
    pcp::rt::deliver(
        Envelope {
            instance: pcp::rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: card::METHOD.to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        },
        __dispatcher,
    );
    let sent = host::sent();
    assert_eq!(sent.len(), 1, "{from} on {origin}: {sent:?}");
    let reply = sent.into_iter().next().unwrap();
    assert_eq!(
        (reply.in_reply_to, reply.to.as_str()),
        (Some(request), from),
        "{from} on {origin}"
    );
    reply
}

/// Whether the plugin answered its card to that caller; if not, it refused
/// in its own words.
fn answered(from: &str, origin: &str, request: u64) -> bool {
    let reply = asked(from, origin, request);
    if reply.method == OK {
        let card: Card = psio::from_pssz(&reply.body).unwrap();
        assert_eq!(card.title, "Test", "{from} on {origin}");
        return true;
    }
    assert_eq!(reply.method, ERROR, "{from} on {origin}");
    assert_eq!(
        psio::from_pssz::<String>(&reply.body).unwrap(),
        NOT_FOR_YOU,
        "{from} on {origin}"
    );
    false
}

#[test]
fn a_card_is_answered_to_the_apps_own_view_and_to_the_plugin_of_home() {
    start();
    // The app's own view, on a chain of requests its own app began.
    assert!(answered(VIEW, "test", 1));
    // The landing page's plugin, for the landing page: the dock, `home`.
    assert!(answered("home", "home", 2));
}

#[test]
fn a_card_is_answered_to_nobody_else() {
    start();
    for (n, (from, origin)) in [
        // The name the landing page had. No package makes that account now:
        // whoever took the name would be answered a person's card.
        ("www", "www"),
        // Another app's plugin, for its own page.
        ("shop", "shop"),
        // Another app's plugin, asked by this app's own view to do something.
        ("shop", "test"),
        // A view of another app, and the landing page's own view (a card is
        // asked by its plugin).
        ("shop/view", "shop"),
        ("home/view", "home"),
        // The app's own plugin, and its own view on a chain another app began.
        ("test", "test"),
        (VIEW, "shop"),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            !answered(from, origin, 1 + n as u64),
            "{from} on {origin} was answered a card"
        );
    }
}
