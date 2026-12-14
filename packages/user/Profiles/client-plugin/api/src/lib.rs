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
//!   about again. Declined: the call fails with the kind `declined`, and
//!   THE NO IS KEPT as a yes is (the persistent table `Declined`): the app
//!   is not asked about again on this device, after a reload, a sign-out
//!   or a browser restart, so that an app cannot ask until it wears the
//!   user down. A user who refused by mistake changes it in Profiles' own
//!   view (`declined`, `grant`, `ask_again`).
//!   THE QUESTION IS RAISED ONCE. The calls an app makes together (one for
//!   every account its page shows) are one request and one question. A
//!   question the user put off without deciding (the host ended the
//!   presentation: "Not now") is not raised again by the app's next calls:
//!   the request waits in Profiles, the caller is told `needs-user` at
//!   once, and the question comes up by itself again no sooner than a day
//!   later. Where the view cannot be presented now, likewise.
//! - the user's own view: `my_profile`, `save`; what was granted
//!   (`permissions`, a connection), `grant` and `revoke`; what was refused
//!   (`declined`, `ask_again`); what waits for a
//!   decision (`requests`, `pending_request`, `answer_request`).

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "profiles";

/// The most accounts one `profiles` call names.
pub const MAX_PROFILES: usize = 50;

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
    /// Where its picture is served: a path of the profiles service's own
    /// site (`/avatar/<account>`). EMPTY: it has no picture, and nothing
    /// is to be asked for (the service says which: `avatar(account)`).
    pub avatar: String,
}

/// The words of the user's own profile, as `save` takes them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Words {
    pub display_name: String,
    pub bio: String,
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
        /// Whether the gift invite `id` made THE SIGNED-IN ACCOUNT, as the
        /// invite app's plugin says it (`made_me`: asked of the invite
        /// service with the account's own session, which is answered about
        /// itself). For this app's welcome page, before it names an
        /// inviter; this app's own view only. The account is never an
        /// argument. False for nobody signed in.
        fn made_by_invite(id: u32) -> bool;
        /// What the app says of itself on the user's landing page (the
        /// convention of `psibase_client_plugin::card`): for this app's
        /// own view and for the landing page's plugin, nobody else.
        fn card() -> psibase_client_plugin::card::Card;

        /// An account's profile; none if it has made none. From another
        /// app's plugin: with the user's permission, asked for the first
        /// time (see the head of this file). From this app's own view: at once.
        fn profile(account: String) -> Option<Profile>;
        /// SEVERAL ACCOUNTS' PROFILES IN ONE CALL: what an app that shows
        /// a list of people asks (a page of contacts, of members), instead
        /// of one `profile` for each. The answer has one entry for each
        /// account asked, in the order asked; an account that has made no
        /// profile (or a name that is no account) has its `account` and
        /// the rest empty. At most [`MAX_PROFILES`] accounts; more is a
        /// failure, not a shorter answer. Whether the caller may read is
        /// decided ONCE for the call, exactly as `profile` decides it: one
        /// request, one question, and a refusal is the whole call's.
        fn profiles(accounts: Vec<String>) -> Vec<Profile>;

        // ---- for this app's own view ----
        fn my_profile() -> Profile;
        /// WHAT THE USER'S OWN PAGE SAVES, IN ONE TRANSACTION. Its id.
        /// One press of Save is one call of this, and one call is one
        /// transaction whatever it changes (an account that acts through
        /// others' approval then asks them once, not once for each part).
        /// `profile`: the words, where they changed (the service's
        /// `setProfile`). `provider`: the user's own preferred provider,
        /// where it changed (the service's `setProvider`): `http://` or
        /// `https://`, a host in lower case, an optional port, nothing
        /// after; at most 128 bytes; EMPTY: none is named any more. Both
        /// given: both actions, in that order, in the same transaction.
        /// Neither: a failure, and nothing is sent.
        fn save(profile: Option<Words>, provider: Option<String>) -> String;
        /// The user's own picture: one transaction (the service's
        /// `uploadAvatar`). Its id. `image` is the picture's bytes written
        /// as base64 (a view has them from a file the user chose; JSON
        /// carries text), at most 100 KiB of bytes; `content_type` one of
        /// `image/png`, `image/jpeg`, `image/webp`, `image/gif`.
        fn set_picture(image: String, content_type: String) -> String;
        /// AN ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which
        /// it can be reached (`https://node.example`), as the account said
        /// it on chain. EMPTY: it has named none (whoever asks then tries
        /// the node it is on). From another app's plugin: decided as
        /// `profile` is. From this app's own view: at once. (Added after
        /// `Profile` was in use by other apps' plugins, so it is a call of
        /// its own and `Profile` is as it was.)
        fn provider(account: String) -> String;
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
        /// The apps the user said no to: not asked about again until
        /// `grant` or `ask_again`.
        fn declined(page: Page) -> Connection<Granted>;
        /// Forgets a no: the app is asked about the next time it wants a
        /// profile.
        fn ask_again(app: String);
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
