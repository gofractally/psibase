//! The interface of the contacts app's client plugin (`contacts`'s
//! `/client/client-plugin.wasm`).
//!
//! A contact is an account the user gave a name of their own (a nickname)
//! and perhaps a note. THE LIST IS THE USER'S AND STAYS ON THEIR DEVICE: it
//! is a persistent table of this plugin, kept by the host for this device
//! and this user; it is never on the chain and no other app's plugin can
//! read it. It moves to another device as a text the user exports here and
//! imports there.
//!
//! - The app's own views: the list (`contacts`, `find`, `contact`), adding,
//!   changing and removing (`add`, `edit`, `remove`), `export_list` and
//!   `import_list`, whether names and pictures are shown (`show_profiles`),
//!   and the user's decisions about other apps (`requests`, `permissions`).
//! - ANOTHER APP never reads the list. It can ask for two things:
//!   - `pick()`: the user chooses one contact, in the Contacts app's own
//!     view, and the app gets that one account. The choice is the
//!     permission: nothing is remembered, and the app learns nothing else.
//!   - `resolve(text)`: the account a name stands for (an account's name,
//!     or one of the user's nicknames). An app that could ask this freely
//!     could try nicknames until it knew the list, so the user is asked
//!     once whether the app may, in Contacts' own view, and can take it
//!     back there. The permission is kept on the device, for that user
//!     and that app, until it is taken back; a refusal is kept until the
//!     plugin starts again. `resolve_allowed()` says which, and asks
//!     nobody.
//!
//!   - `suggest(account, nickname)`: "the user might want this account in
//!     their contacts" (the invite app, of the account an invite of theirs
//!     made). THE USER ADDS IT, in the Contacts app's own view, where the
//!     nickname the app offered can be changed first; the app learns that
//!     it is a contact now, or that the user said no, of that ONE account
//!     and nothing else. An app is told nothing without that view: not
//!     even whether the account was a contact already.
//!
//!   All follow `psibase_client_plugin::host::present`: the plugin writes
//!   the request down, asks the client to bring Contacts' view to the
//!   front, and answers the caller at once with a failure of kind
//!   `needs-user`; when the user decided, the call is delivered once more
//!   and gives the account (or fails with the kind `declined`).
//!
//! What can go wrong with what the user typed (no such account, a
//! nickname used twice) is not a failure of the call: it is said in the
//! result ([`Outcome`]), with a word a view can tell apart ([`problem`]).

use psibase_client_plugin::{interface, Connection, Page};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "contacts";

/// The most contacts one list holds.
pub const MAX_CONTACTS: usize = 1000;
/// The most characters of a nickname, and of a note.
pub const MAX_NICKNAME: usize = 40;
pub const MAX_NOTE: usize = 280;
/// The most bytes of a text given to `import_list`.
pub const MAX_IMPORT: usize = 512 * 1024;

/// What a request of another app is for.
pub mod what {
    /// The user picks one contact for the app.
    pub const PICK: &str = "pick";
    /// The app may ask which account a name stands for, from now on.
    pub const RESOLVE: &str = "resolve";
    /// The app suggests an account for the list; the user adds it, or not.
    /// The request's `text` is the account, a line break, and the nickname
    /// the app offered (which may be empty).
    pub const ADD: &str = "add";
}

/// Why something the user asked for was not done ([`Outcome::problem`]).
pub mod problem {
    /// That is not a name an account can have.
    pub const NOT_AN_ACCOUNT_NAME: &str = "not-an-account-name";
    /// No account of that name is on this network.
    pub const NO_SUCH_ACCOUNT: &str = "no-such-account";
    /// It is in the list already (`add`).
    pub const ALREADY_A_CONTACT: &str = "already-a-contact";
    /// It is not in the list (`edit`, `remove`).
    pub const NOT_A_CONTACT: &str = "not-a-contact";
    /// Another contact has that nickname.
    pub const NICKNAME_TAKEN: &str = "nickname-taken";
    /// The nickname is the name of ANOTHER account (one in the list, or
    /// one on the network): typed where an account is asked for, it would
    /// stand for two.
    pub const NICKNAME_IS_AN_ACCOUNT: &str = "nickname-is-an-account";
    /// A nickname or a note is too long, or a nickname has a line break.
    pub const TOO_LONG: &str = "too-long";
    /// The list holds [`super::MAX_CONTACTS`].
    pub const LIST_FULL: &str = "list-full";
    /// The text given to `import_list` is not a list of contacts.
    pub const NOT_A_LIST: &str = "not-a-list";
}

/// A contact, as a view shows it.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, GraphqlObject,
)]
pub struct Contact {
    pub account: String,
    /// The user's own name for it; empty: none.
    pub nickname: String,
    pub note: String,
    /// When it was added: seconds since 1970.
    pub added_at: u64,
    /// What the account says of itself, from Profiles, where the user
    /// lets Contacts read it; empty: not known (not read, not allowed, or
    /// the account gave none).
    pub display_name: String,
    /// Where its picture is served (a path of the profiles app's site);
    /// empty: not known.
    pub avatar: String,
    /// The few words the account says about itself, from Profiles; empty:
    /// not known, or it gave none.
    pub bio: String,
}

/// What became of `add`, `edit` or `remove`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Outcome {
    /// Empty: done. Otherwise one of [`problem`], and nothing changed.
    pub problem: String,
    /// The problem in words, for the user.
    pub text: String,
}

impl Outcome {
    pub fn done(&self) -> bool {
        self.problem.is_empty()
    }
}

/// A line of an import that was not taken.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Skipped {
    pub account: String,
    /// One of [`problem`].
    pub problem: String,
    pub text: String,
}

/// What became of `import_list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Imported {
    /// Not empty: the text was not a list ([`problem::NOT_A_LIST`]) and
    /// nothing was read from it.
    pub problem: String,
    pub text: String,
    pub added: u32,
    /// Contacts that were in the list already and were changed to what
    /// the text says (only where the user asked for that).
    pub changed: u32,
    /// Contacts that were in the list already and were left as they are.
    pub kept: u32,
    pub skipped: Vec<Skipped>,
}

/// What the list's page says above and below the list.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, GraphqlObject,
)]
pub struct Status {
    /// How many contacts there are (at most [`MAX_CONTACTS`]).
    pub contacts: u32,
    /// Whether the user asked for names and pictures from Profiles.
    pub profiles_on: bool,
    /// They are asked for, and Profiles does not let Contacts read them
    /// (the user decides that in Profiles).
    pub profiles_refused: bool,
    /// Requests of other apps that wait for the user.
    pub waiting: u32,
}

/// A request of another app that waits for the user.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, GraphqlObject,
)]
pub struct Asking {
    pub id: String,
    /// The app whose plugin asked (the broker's word, not the caller's).
    pub app: String,
    /// The app whose view the user was in when it asked.
    pub origin: String,
    /// `what::*`
    pub what: String,
    /// For `what::RESOLVE`: the name it wanted resolved first.
    pub text: String,
    /// When: seconds since 1970.
    pub asked_at: u64,
}

/// An app the user let ask which account a name stands for.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText, GraphqlObject,
)]
pub struct Granted {
    pub app: String,
    /// `what::RESOLVE`
    pub what: String,
    /// When: seconds since 1970.
    pub since: u64,
}

/// A LIVE QUERY'S ANSWERS (`live(query)`, gofractally/psibase#2583): what
/// its fields give beside the records above. The schema a query is
/// prepared against is the file `schema.bin` beside this crate's manifest
/// ([`live::SCHEMA`]); the same as text, with every field's description,
/// is `schema.graphql`.
pub mod live {
    use super::Contact;
    use psio::{GraphqlObject, PsszPack, PsszUnpack, ToPsszSchema};

    /// The schema the plugin publishes: what queries are prepared against.
    /// (Kept the plugin's own by a test of the plugin's crate.)
    pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

    /// Nobody is signed in: a list is somebody's.
    pub const NOT_SIGNED_IN: &str = "not-signed-in";
    /// The most accounts `contactsOf(accounts)` names.
    pub const MAX_ASKED: usize = 200;

    /// The contacts a view shows, in the list's order, from its start.
    #[derive(
        Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, GraphqlObject,
    )]
    pub struct Contacts {
        pub rows: Vec<Contact>,
        /// There are more than were asked for: ask with a larger `first`.
        pub more: bool,
    }
}

interface! {
    pub trait Api = "contacts" {
        fn login(user: String, service: String, chain: String);
        /// A LIVE QUERY of this app's own view (the dock speaks as it):
        /// `query` is a request prepared against the schema this plugin
        /// publishes ([`live::SCHEMA`]); it is answered at once and again
        /// whenever its answer changes: the list, a request of another
        /// app, a permission, or what Profiles says of a contact. THE
        /// LIST IS ON THE DEVICE: a change made in any view of this
        /// device (another tab, the dock) is made by this same plugin and
        /// is said to every open query. Nothing is read because time
        /// passed.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Whether the gift invite `id` made THE SIGNED-IN ACCOUNT, as the
        /// invite app's plugin says it (`made_me`: asked of the invite
        /// service with the account's own session, which is answered about
        /// itself). For this app's welcome page, before it names an
        /// inviter; this app's own view only. The account is never an
        /// argument. False for nobody signed in.
        fn made_by_invite(id: u32) -> bool;
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- for another app's plugin (and this app's own view) ----
        /// One contact, chosen by the user in the Contacts app's own
        /// view: its account. From another app's plugin only. Fails with
        /// the kind `needs-user` until the user chose, and `declined` if
        /// they chose none.
        fn pick() -> String;
        /// The account `text` stands for: the account of that name if it
        /// is a contact, else the contact with that nickname (letter case
        /// does not matter), else the account of that name on the
        /// network; none if there is no such thing. From another app's
        /// plugin: with the user's permission, asked for the first time.
        fn resolve(text: String) -> Option<String>;
        /// Whether the user has let the calling app `resolve` names. From
        /// another app's plugin only. It asks the user nothing and puts
        /// no view in front: an app that only wants to know whether a
        /// name can be looked up while the user types asks this, and
        /// calls `resolve` (which may raise the question) only when the
        /// user pressed something that says so. The app learns nothing
        /// but its own permission.
        fn resolve_allowed() -> bool;
        /// "The user might want `account` in their contacts, perhaps
        /// called `nickname`." From another app's plugin only. The user
        /// decides in the Contacts app's own view, where they can change
        /// the nickname before saving. True: it is one of their contacts
        /// now (added then, or there already, which the view says). Fails
        /// with the kind `needs-user` until the user decided, and
        /// `declined` if they did not add it. `back`: a path of the
        /// asking app's site, where a person on a page of their own
        /// returns to afterwards (empty: none).
        fn suggest(account: String, nickname: String, back: String) -> bool;

        // ---- for this app's own view ----
        /// The list, ordered by the name shown (the nickname, or the
        /// account's name where there is none), then by account.
        fn contacts(page: Page) -> Connection<Contact>;
        /// The contacts whose nickname begins with `prefix` (letter case
        /// does not matter), in the same order.
        fn find(prefix: String, page: Page) -> Connection<Contact>;
        /// One contact, by its account; none if it is not in the list.
        fn contact(account: String) -> Option<Contact>;
        fn add(account: String, nickname: String, note: String) -> Outcome;
        /// Changes the nickname and the note of a contact.
        fn edit(account: String, nickname: String, note: String) -> Outcome;
        fn remove(account: String) -> Outcome;
        /// The whole list as a text the user can save (JSON): what
        /// `import_list` takes, here or on another device.
        fn export_list() -> String;
        /// Adds the contacts of a text: what `export_list` gave, or lines
        /// of `account, nickname, note`. A contact that is in the list
        /// already is left as it is, or (with `replace`) changed to what
        /// the text says.
        fn import_list(text: String, replace: bool) -> Imported;
        fn status() -> Status;
        /// Whether names and pictures are shown beside the contacts.
        /// Turning it on asks Profiles, which asks the user (in Profiles)
        /// whether Contacts may read them. True: they can be read now.
        fn show_profiles(on: bool) -> bool;

        /// The apps that may ask which account a name stands for.
        fn permissions(page: Page) -> Connection<Granted>;
        /// Takes an app's permission back: it is asked about again.
        fn revoke(app: String);
        /// The requests of other apps that wait for the user.
        fn requests(page: Page) -> Connection<Asking>;
        /// One of them, by its id: what the view shows when the client
        /// presents it (`present(route, request)`).
        fn pending_request(id: String) -> Option<Asking>;
        /// The user's answer to a `what::RESOLVE` request.
        fn answer_request(id: String, allow: bool);
        /// The user's answer to a `what::PICK` request: the account of
        /// the contact they chose; empty: none.
        fn choose(id: String, account: String);
        /// The user's answer to a `what::ADD` request. `add`: the account
        /// becomes a contact with `nickname` (as `add` does it, and with
        /// the same outcomes: a problem leaves the request waiting, for
        /// another nickname); for an account that is a contact already
        /// nothing changes. Not `add`: nothing is added.
        fn answer_suggestion(id: String, add: bool, nickname: String) -> Outcome;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "contacts.events" {
            /// The list changed, or what is known of a contact's profile.
            fn contacts_changed();
            /// A request of another app came, or was decided.
            fn requests_changed();
            /// An app was let resolve names, or its permission taken back.
            fn permission_changed(app: String);
        }
    }
}
