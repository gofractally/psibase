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
//! - the user's own view: `save`, `set_picture`, `remove_picture`;
//!   `grant` and `revoke`; `ask_again`; `answer_request`.
//!
//! WHAT IS READ IS READ LIVE (`live`, the module [`live`]): one prepared
//! query, answered now and again whenever what it selects changes. The
//! user's own profile, the apps that were let read, the requests that wait:
//! all of what Profiles' own views show. Another app's plugin reads the
//! same way, for its own page: whether it may (`permission`), and the
//! profiles of the accounts its page shows, in one stream (`profiles`). A
//! LIVE QUERY NEVER ASKS THE USER ANYTHING: an app that may not read is
//! told so in the answer, and asks with `request_permission(what, why)`.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "profiles";

/// The most accounts one `profiles` call names.
pub const MAX_PROFILES: usize = 50;

/// The most characters of the `why` of `request_permission`.
pub const MAX_WHY: usize = 200;

/// What a permission lets an app read.
pub mod what {
    /// Any account's display name, words about itself and picture.
    pub const PROFILES: &str = "profiles";
}

/// What an account shows of itself: a display name, a few words and a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Profile {
    /// The account's name.
    pub account: String,
    /// The name the account shows; empty if it has given none.
    pub display_name: String,
    /// A few words the account wrote about itself; empty if it has given none.
    pub bio: String,
    /// The path of the account's picture on the Profiles app's own site
    /// (`/avatar/<account>`); empty if it has no picture.
    // (The service says which accounts have one: `avatar(account)`.)
    pub avatar: String,
}

/// The words of the user's own profile, as `save` takes them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Words {
    /// The name the user shows; empty for none.
    pub display_name: String,
    /// A few words about the user; empty for none.
    pub bio: String,
}

/// What the host's file chooser says it is for (`choose_picture`).
pub const CHOOSE_PICTURE_TITLE: &str = "Choose a picture";

/// What kind of picture a file is, by how it begins: one of the four the
/// profiles service takes, as its content type; none for any other file.
pub fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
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

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to it
        /// (read with the query's own generated reader). The first comes at
        /// once; the next whenever what the query selects changed. It asks
        /// the user nothing, ever. For this app's own view (every field),
        /// and for another app's plugin on its own page (the fields
        /// [`live`] says).
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// ANOTHER APP'S PLUGIN ASKS TO READ, in so many words: `what` is a
        /// [`what`], `why` a sentence for the user (at most
        /// [`MAX_WHY`] characters), shown with the question in Profiles'
        /// own view. Answered when the user has decided: done (a dated
        /// permission is kept), or a failure of the kind `declined` (kept
        /// too). Until then the caller is told `needs-user`, and the call
        /// is delivered once more after the decision; the question is
        /// raised once, as the head of this file says. An open live query
        /// of the app is answered anew when the decision is made.
        fn request_permission(what: String, why: String);

        // ---- for this app's own view ----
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
        /// `uploadAvatar`). Its id. `image` is the picture's BYTES, at
        /// most 100 KiB of them; `content_type` one of `image/png`,
        /// `image/jpeg`, `image/webp`, `image/gif`.
        fn set_picture(image: Vec<u8>, content_type: String) -> String;
        /// THE USER CHOOSES A PICTURE FROM THEIR OWN FILES, where the view
        /// has no bytes to hand over (a terminal): the host shows its own
        /// chooser ([`CHOOSE_PICTURE_TITLE`]), and this plugin reads the
        /// one file chosen from the host; its bytes never pass through a
        /// view. The same rules as `set_picture`: at most 100 KiB (a larger
        /// file is not read at all), and a PNG, JPEG, WebP or GIF image, by
        /// how the file begins. Then the same one transaction. True: the
        /// picture was set. False: nothing was chosen.
        fn choose_picture() -> bool;
        /// The user has no picture any more: one transaction (the
        /// service's `removeAvatar`). Its id.
        fn remove_picture() -> String;
        /// AN ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which
        /// it can be reached (`https://node.example`), as the account said
        /// it on chain. EMPTY: it has named none (whoever asks then tries
        /// the node it is on). From another app's plugin: decided as
        /// `profile` is. From this app's own view: at once. (Added after
        /// `Profile` was in use by other apps' plugins, so it is a call of
        /// its own and `Profile` is as it was.)
        fn provider(account: String) -> String;
        /// Takes an app's permission back: it is asked about again the
        /// next time it wants a profile. No transaction.
        fn revoke(app: String);
        /// Lets an app read profiles without its asking first.
        fn grant(app: String);
        /// The user's decision. The request is done either way; the client
        /// goes back to where the user was.
        fn answer_request(id: String, allow: bool);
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
