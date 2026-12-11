//! The interface of the profiles service's client plugin (`profiles`'s
//! `/client/client-plugin.wasm`).
//!
//! Profiles owns what an account says of itself: a display name, a few
//! words, a picture. ANOTHER APP READS IT THROUGH THIS PLUGIN, and this
//! plugin decides whether it may:
//!
//! - `profile(account)` from another app's plugin, when the user has not
//!   let that app read profiles: ONLY PROFILES CAN EXPLAIN what is asked of
//!   it, so the request is shown by Profiles' own view, as a sign-in with
//!   another service is shown by that service. The plugin writes the
//!   request down in its persistent table `Asked` (which app asks: the
//!   broker's word for the sender, not the caller's claim; from which
//!   app's view it started; what would be read), asks the client to bring
//!   Profiles' view to the front for it (`host::present`), and answers the
//!   caller at once with a failure of kind `needs-user`. The view shows
//!   the request (`pending_request`) and tells the plugin the user's
//!   answer (`answer_request`). Allowed: a row of the persistent table
//!   `Permission` is written, and the call, delivered once more by the
//!   broker, returns the profile; from then on that app is not asked
//!   about again. Declined: the call fails with the kind `declined`,
//!   nothing is saved, and the app is not asked about again IN THIS
//!   SESSION (a refusal is remembered until the plugin starts again, so
//!   that an app cannot ask until it wears the user down, and a user who
//!   refused by mistake is asked again next time).
//!   Where the view cannot be presented now, the request stays on record:
//!   the user decides it whenever they are in Profiles, and the caller
//!   asks again.
//! - the user's own view: `my_profile`, `set_profile`; what was granted
//!   (`permissions`, a connection), `grant` and `revoke`; what waits for a
//!   decision (`requests`, `pending_request`, `answer_request`).

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "profiles";

/// What a permission lets an app read.
pub mod what {
    /// Any account's display name, words about itself and picture.
    pub const PROFILES: &str = "profiles";
}

/// What an account says of itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Profile {
    pub account: String,
    /// Empty: the account has given none.
    pub display_name: String,
    pub bio: String,
    /// Where its picture is served, if it has one: a path of the profiles
    /// service's own site (`/avatar/<account>`).
    pub avatar: String,
}

/// A request that waits for the user's decision: an app asked to read
/// profiles and has no permission. Everything in it is what the plugin
/// recorded from the broker's word when the app asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asking {
    pub id: String,
    /// The app whose plugin asked.
    pub app: String,
    /// The app whose view the user was in when it asked.
    pub origin: String,
    /// `what::*`
    pub what: String,
    /// Whose profile it wanted first.
    pub account: String,
    /// When: seconds since 1970.
    pub asked_at: u64,
}

/// An app the user let read profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Granted {
    pub app: String,
    /// `what::*`
    pub what: String,
    /// When: seconds since 1970.
    pub since: u64,
}

interface! {
    pub trait Api = "profiles" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for this app's
        /// own view and for the landing page's plugin, nobody else.
        fn card() -> psibase_client_plugin::card::Card;

        /// An account's profile; none if it has made none. From another
        /// app's plugin: with the user's permission, asked for the first
        /// time (see the head of this file). From this app's own view: at once.
        fn profile(account: String) -> Option<Profile>;

        // ---- for this app's own view ----
        fn my_profile() -> Profile;
        /// One transaction. Its id.
        fn set_profile(display_name: String, bio: String) -> String;
        /// The apps that were let read profiles.
        fn permissions(page: Page) -> Connection<Granted>;
        /// Takes an app's permission back: it is asked about again the
        /// next time it wants a profile. No transaction.
        fn revoke(app: String);
        /// Lets an app read profiles without its asking first.
        fn grant(app: String);
        /// The requests that wait for the user's decision.
        fn requests(page: Page) -> Connection<Asking>;
        /// One of them, by its id: what the view shows when the client
        /// presents it (`present(route, request)`).
        fn pending_request(id: String) -> Option<Asking>;
        /// The user's decision. The request is done either way; the client
        /// goes back to where the user was.
        fn answer_request(id: String, allow: bool);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "profiles.events" {
            /// An app was let read profiles, or its permission taken back.
            fn permission_changed(app: String);
            /// A request for a decision came, or was decided.
            fn requests_changed();
            /// The user's own profile changed.
            fn profile_changed();
        }
    }
}
