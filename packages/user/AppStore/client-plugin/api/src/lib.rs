//! The interface of the app store's client plugin: what the store's page
//! asks of it. Every text here that a developer wrote (a name, a line, a
//! description, a link) is TEXT: a view shows it as text and never as
//! markup. A review is somebody else's words, and plain text: a view
//! shows it as text only, and makes no link of anything in it.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// An app as a card shows it.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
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
    /// How many reviews it has, and their average to one decimal ("4.6").
    /// Nobody reviewed it: 0 and "".
    pub reviews: u64,
    pub average: String,
}

/// How an app is rated.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Rating {
    pub reviews: u64,
    /// The average to one decimal ("4.6"); "" where there is no review.
    pub average: String,
    /// How many reviews gave 5, 4, 3, 2 and 1 stars, in that order.
    pub bars: Vec<u32>,
}

/// A review of an app: an account's rating and its own words.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Review {
    pub account: String,
    /// The account's own name for itself (Profile), or "".
    pub name: String,
    /// 1 to 5.
    pub stars: u8,
    /// Seconds since 1970: when it was written, or last changed.
    pub time: u32,
    /// PLAIN TEXT, possibly of several lines, possibly empty.
    pub text: String,
}

/// An app the app works with.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct WorksWith {
    pub account: String,
    /// The name people know it by; the account's name where it has none.
    pub name: String,
    pub reason: String,
}

/// An app's page.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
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
    pub rating: Rating,
    /// The signed-in account's own review of it, if it wrote one. (It
    /// may have one and no longer have the app.)
    pub my_review: Option<Review>,
}

/// A LIVE QUERY'S ANSWERS (`live(query)`, gofractally/psibase#2583): what
/// its fields give beside the records above. The schema a query is
/// prepared against is the file `schema.bin` beside this crate's manifest
/// ([`live::SCHEMA`]); the same as text, with every field's description,
/// is `schema.graphql`.
pub mod live {
    use super::{Card, Review};
    use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

    /// The schema the plugin publishes: what queries are prepared against.
    /// (Kept the plugin's own by a test of the plugin's crate.)
    pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

    /// The most cards `cards(accounts)` names, and `myApps` gives.
    pub const MAX_CARDS: usize = 200;
    /// The most cards `apps(first)` gives, and the most reviews
    /// `reviews(first)` gives.
    pub const MAX_LISTED: u32 = 480;

    /// One card of a list, and where the list goes on after it.
    #[derive(
        Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
    )]
    pub struct AppEdge {
        pub node: Card,
        pub cursor: String,
    }

    /// The listed apps a view shows, in the order of their names, from the
    /// first one.
    #[derive(
        Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
    )]
    pub struct Apps {
        pub edges: Vec<AppEdge>,
        /// There are more than were asked for: ask with a larger `first`.
        pub has_next_page: bool,
    }

    /// An app's reviews, newest first, from the newest.
    #[derive(
        Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
    )]
    pub struct Reviews {
        pub reviews: Vec<Review>,
        /// There are older ones: ask with a larger `first`.
        pub has_next_page: bool,
    }
}

/// One exact site publication. The broker supplies both identities.
/// The page gets this information from the request record, never the URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ReleaseRequest {
    pub id: String,
    pub app: String,
    pub account: String,
    pub folder: String,
    pub expected: String,
}

/// The public card that the app's owner approves with this exact folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Listing {
    pub title: String,
    pub summary: String,
    pub category: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Publication {
    pub release: ReleaseRequest,
    pub listing: Option<Listing>,
}

/// These inputs are part of the one-time decision. Index 0 is the
/// primary service and index 1, if present, is its +1 query.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Modules {
    /// SHA-256 of each stored code stream, as produced from the plain
    /// Wasm file by `psibase::app_deploy::deployed_code_hash`.
    pub hashes: Vec<[u8; 32]>,
    pub schemas: Vec<String>,
}

/// Public review information only. Never display executable inputs as HTML.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Installation {
    pub publication: Publication,
    pub hashes: Vec<String>,
    pub schemas: Vec<String>,
}

interface! {
    pub trait Api = "appstore" {
        fn login(user: String, service: String, chain: String);

        /// Another app's plugin asks to publish one named release from
        /// its own folder in Files, in the transaction it opened.
        fn request_release(tx: u64, name: String, expected: String);
        /// The store's own approval page reads and decides a pending release.
        fn release_request(id: String) -> ReleaseRequest;
        fn answer_release(id: String, allow: bool);
        /// Publish the site and opt into or update its /site listing atomically.
        fn request_listing(tx: u64, name: String, expected: String, listing: Listing);
        /// Review all fields. A legacy site-only approval cannot authorize a listing.
        fn publication_request(id: String) -> Publication;
        fn answer_listing(id: String, allow: bool);

        /// Explicit install approval is distinct from a site or listing approval.
        fn request_install(tx: u64, name: String, expected: String, listing: Option<Listing>, modules: Modules);
        fn installation_request(id: String) -> Installation;
        fn answer_install(id: String, allow: bool);

        /// A LIVE QUERY of this app's own view (the dock speaks as it):
        /// `query` is a request prepared against the schema this plugin
        /// publishes ([`live::SCHEMA`]); it is answered at once and again
        /// whenever its answer changes (the service's UI events, which
        /// the plugin follows for a signed-in account). Nothing is read
        /// because time passed.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// The store's categories, in its order.
        fn categories() -> Vec<String>;

        /// The listed apps by name: all (`category` and `search` empty),
        /// those of a category, those whose name starts with `search`.
        fn apps(category: String, search: String, page: Page) -> Connection<Card>;

        /// The apps featured at the top of the front page.
        fn featured() -> Vec<Card>;

        /// One app's page. None: it is not in the store.
        fn app(account: String) -> Option<AppPage>;

        /// The signed-in account's own apps, in a dock's order: the
        /// pre-added ones it did not remove, then the ones it added. An
        /// app of them that has no listing in the store has its account
        /// and `pre_added` only (its `name` is ""). Nobody signed in:
        /// none. FOR THE DOCK, which is this app's view where it asks
        /// (Home's README, decision 17).
        fn my_apps() -> Vec<Card>;

        /// Adds the app to the signed-in account's dock, or removes it:
        /// one transaction each. The answer is a sentence saying what was
        /// done.
        fn add(account: String) -> String;
        fn remove(account: String) -> String;

        /// The reviews of an app, newest first, at most 20 at a time.
        /// Everybody's, shown to everybody.
        fn reviews(account: String, page: Page) -> Connection<Review>;

        /// RATE AND REVIEW AN APP: the signed-in account gives `account`
        /// `stars` (1 to 5) and says `text` about it (plain text, at most
        /// 1,000 characters; may be empty). Only for an app the account
        /// has in its dock. An account has one review of an app: this
        /// replaces the one it wrote before. One transaction, of the
        /// store's own service. The answer is a sentence saying what was
        /// done.
        fn review(account: String, stars: u8, text: String) -> String;

        /// REMOVE YOUR REVIEW of an app: the signed-in account's own, and
        /// nobody else's. One transaction.
        fn remove_review(account: String) -> String;
    }
}

/// What the plugin tells its views without being asked.
pub mod events {
    use super::*;
    interface! {
        pub trait Api = "appstore.events" {
            /// The signed-in account added or removed `account`, or
            /// reviewed it, or removed its review: a view reads that app
            /// again.
            fn changed(account: String);
        }
    }
}
