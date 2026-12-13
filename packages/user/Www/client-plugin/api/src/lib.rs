//! The interface of the landing page's client plugin (`www`'s
//! `/client/client-plugin.wasm`).
//!
//! `www` is the network's landing page: an app like any other, with a
//! view for each client. Its client side holds two things: the chain's
//! head, live (it needs no account), and the signed-in user's apps as
//! cards, each as that app's own client plugin describes itself
//! (`psibase_client_plugin::card`). It also knows which of the network's
//! apps are installed here (`apps`, gofractally/psibase#2438): what the
//! landing page shows someone signed in, to open.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "www";

/// An app on the landing page.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppCard {
    pub app: String,
    /// As the app names itself; the app's account name if it says nothing.
    pub title: String,
    pub lines: Vec<String>,
    pub notice: String,
    /// The app's client plugin gave the card (false: it has none, or no
    /// client plugin: the card is only its name).
    pub described: bool,
}

/// The network, as far as a client plugin knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Network {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The network's id.
    pub chain: String,
    /// The head block, as last heard; 0: not heard yet.
    pub block: u32,
    /// Whether the head is being heard now.
    pub live: bool,
}

/// An app of this network, for the landing page's apps section.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NetworkApp {
    /// The app's account: it is served at `<app>.<network>`. A view makes
    /// the address from this and the network it is on; no address is kept
    /// or carried here.
    pub app: String,
    /// What the app is called.
    pub name: String,
    /// One line saying what it is.
    pub about: String,
}

/// The apps the landing page may show, in the order shown: their accounts.
/// What each is CALLED, and its one line, is the one list every client
/// reads (`psibase_client_plugin::apps`): the same name as in the dock and
/// in a terminal. Which of them a network HAS is asked of the network
/// (`apps`); one that is not installed is not shown.
pub const CANDIDATES: &[&str] = &[
    "ipfs", "favor", "exchange", "contacts", "profiles", "vserver",
    // The network's own terminal page (gofractally/psibase#2439).
    "cli",
];

/// The longest [`Api::pause`].
pub const LONGEST_PAUSE_MS: u32 = 5_000;

/// A candidate as the landing page shows it.
pub fn candidate(app: &str) -> NetworkApp {
    let known = psibase_client_plugin::apps::of(app);
    NetworkApp {
        app: app.to_string(),
        name: known.map_or(app, |a| a.name).to_string(),
        about: known.map_or("", |a| a.about).to_string(),
    }
}

interface! {
    pub trait Api = "www" {
        fn login(user: String, service: String, chain: String);
        fn network() -> Network;
        /// The apps to show as cards: what the client says it can open
        /// (a view tells its plugin; a plugin does not know the client).
        /// Their cards are asked for now, once; after that a card is
        /// asked again only when its app's plugin says its state changed.
        fn watch(apps: Vec<String>);
        fn cards(page: Page) -> Connection<AppCard>;
        /// From the client's broker, as a notification from another app's
        /// plugin whose state changed: that app's card is asked again.
        fn card_changed(app: String);
        /// The network's apps that are installed here, of [`CANDIDATES`],
        /// in that order. For the landing page's own view, and for someone
        /// signed in: nobody signed in, none. Asked of the network once in
        /// a session, at the first call.
        fn apps(page: Page) -> Connection<NetworkApp>;
        /// Replies after `ms` milliseconds (at most [`LONGEST_PAUSE_MS`]).
        /// For the landing page's own view, which has no clock: how long
        /// it waits for the second digit of an app's number. One reply;
        /// nothing is polled with it.
        fn pause(ms: u32);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "www.events" {
            /// A new block (or the head is no longer heard: `live` false).
            fn head_changed(block: u32, live: bool);
            /// A card changed: read them again.
            fn cards_changed();
        }
    }
}
