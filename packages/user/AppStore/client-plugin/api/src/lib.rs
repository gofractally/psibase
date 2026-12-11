//! The interface of the app store's client plugin: what the store's page
//! asks of it. Every text here that a developer wrote (a name, a line, a
//! description, a link) is TEXT: a view shows it as text and never as
//! markup.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// An app as a card shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Card {
    pub account: String,
    pub name: String,
    pub line: String,
    pub category: String,
    /// The addresses of its icon and of its banner on the store's own
    /// host; "" for one it has not.
    pub icon: String,
    pub banner: String,
    /// "" (nothing is shown), "robot", "lock" or "other".
    pub control: String,
    /// How many accounts added it; not counted for a pre-added app.
    pub added: u64,
    pub pre_added: bool,
    /// Seconds since 1970.
    pub published: u32,
    pub updated: u32,
}

/// An app the app works with.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WorksWith {
    pub account: String,
    /// The name people know it by; the account's name where it has none.
    pub name: String,
    pub reason: String,
}

/// An app's page.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppPage {
    pub card: Card,
    /// The developer account's own name for itself, or "".
    pub developer_name: String,
    /// The sentence that says how the app's account is controlled.
    pub control_says: String,
    /// The description: the developer's markdown, as text.
    pub about: String,
    /// The addresses of its screenshots on the store's own host.
    pub shots: Vec<String>,
    pub works_with: Vec<WorksWith>,
    /// Where the source code is: an https link, or "".
    pub source: String,
    /// The app's terms of service: its own markdown, as text. "" for none.
    pub terms: String,
    /// Whether the signed-in account has it.
    pub mine: bool,
}

interface! {
    pub trait Api = "appstore" {
        fn login(user: String, service: String, chain: String);

        /// The store's categories, in its order.
        fn categories() -> Vec<String>;

        /// The listed apps by name: all (`category` and `search` empty),
        /// those of a category, those whose name starts with `search`.
        fn apps(category: String, search: String, page: Page) -> Connection<Card>;

        /// The apps featured at the top of the front page.
        fn featured() -> Vec<Card>;

        /// One app's page. None: it is not in the store.
        fn app(account: String) -> Option<AppPage>;

        /// Adds the app to the signed-in account's dock, or removes it:
        /// one transaction each. The answer is a sentence saying what was
        /// done.
        fn add(account: String) -> String;
        fn remove(account: String) -> String;
    }
}

/// What the plugin tells its views without being asked.
pub mod events {
    use super::*;
    interface! {
        pub trait Api = "appstore.events" {
            /// The signed-in account added or removed `account`: a view
            /// reads that app again.
            fn changed(account: String);
        }
    }
}
