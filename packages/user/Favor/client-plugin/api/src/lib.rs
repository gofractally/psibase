//! The interface of Favor's client plugin (`favor`'s `/client/client-plugin.wasm`).
//!
//! A FAVOR is a non-binding accounting of good will or favors done; favors
//! should balance out. Nothing here is a claim on anybody: it is a record
//! two people keep of what they have done for each other, in a unit they
//! name themselves (a SYMBOL: 2 to 12 upper-case letters, such as `PSI`,
//! `HOURS` or `USD`; a word the two agree on, tied to no token).
//!
//! The plugin's API is the UI: a view draws what these calls return and
//! sends what the person does, and holds no logic of its own. All of it is
//! for this app's own views (the page of `favor` and its terminal view),
//! as the signed-in account: no other app's plugin or page is answered.
//!
//! Every list is a connection, read a page at a time with the cursors the
//! plugin gives; a view never builds a cursor. Amounts are decimals as
//! text with at most 8 places (`"200"`, `"0.5"`); times are seconds since
//! 1970; account names are plain (`alice`).
//!
//! How the names are spelled for a page (psio's `JsonText`): a record's
//! members and a method's parameters as they are written here (snake
//! case), a connection's own members in camel case (`pageInfo`,
//! `hasNextPage`), an absent optional as `null`. Arguments are an object
//! by parameter name.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "favor";

/// The symbol an invite's favor is recorded in: where a newcomer's first
/// tie is, and what a view opens on.
pub const INVITE_SYMBOL: &str = "PSI";

/// You and one other person, in one symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tie {
    pub peer: String,
    pub symbol: String,
    /// "Favors they have shown you". `"0"` where the balance is in your
    /// favor: of this and `shown_by_you` at most one is not zero.
    pub shown_to_you: String,
    /// "Favors you have shown them".
    pub shown_by_you: String,
    /// "Good will you extend": how much favor you are willing to show them
    /// before any comes back. Yours alone to set (`extend`).
    pub you_extend: String,
    /// "Good will they extend": theirs alone to set.
    pub they_extend: String,
    /// How much more favor they can show you now (what `record_favor` has
    /// room for with them directly).
    pub can_flow_to_you: String,
    /// "Can flow back to @peer": how much favor you can show them now.
    pub can_flow_to_them: String,
    /// What you keep of a favor you pass on to them, in millionths.
    pub your_fee_ppm: u32,
    pub their_fee_ppm: u32,
    /// Whether favors between others may go by way of you toward them.
    pub your_forwarding: bool,
    pub their_forwarding: bool,
}

/// The kinds of a history entry (`Entry::kind`).
pub mod kind {
    /// You recorded a favor `peer` showed you.
    pub const SHOWN_TO_YOU: &str = "SHOWN_TO_YOU";
    /// `peer` recorded a favor you showed them.
    pub const SHOWN_BY_YOU: &str = "SHOWN_BY_YOU";
    /// A favor between two others went by way of you (`from`, `to`).
    pub const PASSED_ON: &str = "PASSED_ON";
    /// You recorded that `peer` returned a favor.
    pub const RETURN_RECORDED: &str = "RETURN_RECORDED";
    /// `peer` recorded that you returned a favor.
    pub const RETURNED: &str = "RETURNED";
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    pub const INVITE_SHOWN_TO_YOU: &str = "INVITE_SHOWN_TO_YOU";
    /// The favor you showed an account you invited.
    pub const INVITE_SHOWN_BY_YOU: &str = "INVITE_SHOWN_BY_YOU";
    /// A kind this plugin's service does not name.
    pub const OTHER: &str = "OTHER";
}

/// Something that was recorded for you.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    /// Its number, as digits: the same for everybody one record is about.
    pub id: String,
    /// One of [`kind`].
    pub kind: String,
    pub symbol: String,
    /// The one other person it is about; empty for `PASSED_ON`.
    pub peer: String,
    /// The favor's size: what was shown, passed on or returned.
    pub amount: String,
    /// Who it reached you from, and who it went on to from you; empty
    /// where there is none. Both are set for `PASSED_ON`.
    pub from: String,
    pub to: String,
    /// What reached you, and what went on from you.
    pub received: String,
    pub sent: String,
    /// What you kept of a favor you passed on; `"0"` otherwise.
    pub earned: String,
    /// The note; a favor passed on has none.
    pub memo: String,
    /// When: seconds since 1970.
    pub time: u32,
}

/// A request you made: whoever holds its secret may record a favor you
/// showed them against it, once, until it runs out.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Request {
    /// Its name: the SHA-256 of its secret, 64 hex digits.
    pub hash: String,
    pub symbol: String,
    /// `"0"`: any amount.
    pub amount: String,
    /// Seconds since 1970.
    pub expires_at: u32,
    /// The one account it is for; empty: whoever holds the secret.
    pub from: String,
    pub used: bool,
    pub revoked: bool,
    /// Its secret, if THIS DEVICE made it and it can still be used; empty
    /// otherwise. What the other person is given (`quote`'s `request_secret`).
    pub secret: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Settings {
    /// A favor you showed somebody is recorded only against a request of yours.
    pub request_only: bool,
    /// The network has provisioned what a quote is sealed with. While it
    /// has not, no favor can be recorded (`quote` fails); ties, returns
    /// and requests work.
    pub routing_ready: bool,
    /// The chain's time: seconds since 1970.
    pub server_time: u32,
}

/// A way for a favor to be recorded, found and sealed by the service:
/// what `record_favor` takes, as it was given. Good for about a minute.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// Who showed you the favor.
    pub payee: String,
    pub symbol: String,
    pub amount: String,
    /// What those who pass it on keep; `"0"` where it goes directly.
    pub fee: String,
    /// `amount` and `fee`: what is put on your side of your first tie.
    pub total: String,
    /// Until when it can be used: seconds since 1970.
    pub expires_at: u32,
    /// What makes this record one record: sending it twice records once.
    pub reference: String,
    /// Opaque: the sealed way. A view only hands it back.
    pub encoded_route: String,
}

/// What a command answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    /// A sentence to show.
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
    /// The transaction's id.
    pub transaction: String,
    /// The reference it was recorded under (`record_favor`,
    /// `record_return`); empty for the others.
    pub reference: String,
}

/// A request that was just made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Made {
    pub done: Done,
    pub hash: String,
    /// What to give the other person. This device keeps it while the
    /// request can be used (`Request::secret`); the chain never has it.
    pub secret: String,
    pub expires_at: u32,
}

/// A person as a view shows one: what Profiles says of the account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    /// Empty: the account has given none.
    pub display_name: String,
    /// The picture: a path of the profiles app's site (`/avatar/<account>`),
    /// which a page asks for through its own host (`/proxy/profiles/...`).
    /// Empty: no picture; the view draws the account's identicon.
    pub avatar: String,
}

/// The most accounts one `profiles` call names (Profiles' own limit).
pub const MAX_PROFILES: usize = 50;

interface! {
    pub trait Api = "favor" {
        fn login(user: String, service: String, chain: String);
        /// Whether the gift invite `id` made THE SIGNED-IN ACCOUNT, as the
        /// invite app's plugin says it (`made_me`: asked of the invite
        /// service with the account's own session, which is answered about
        /// itself). For this app's welcome page, before it names an
        /// inviter; this app's own view only. The account is never an
        /// argument. False for nobody signed in.
        fn made_by_invite(id: u32) -> bool;

        // ---- what is now ----
        /// The people you have a tie with, by symbol and then by account.
        fn people(page: Page) -> Connection<Tie>;
        /// Your tie with `peer` in `symbol`; none if there is none.
        fn tie(peer: String, symbol: String) -> Option<Tie>;
        fn settings() -> Settings;
        /// What Profiles says of these accounts (a display name, a
        /// picture), one entry for each in the order asked: ONE call for
        /// the people a view shows, at most [`MAX_PROFILES`]. It is asked
        /// of Profiles' own plugin, which decides whether Favor may read
        /// and asks the person the first time: until they have decided
        /// this call does not answer, so a view draws its people first
        /// (account names, identicons) and fills this in when it comes.
        /// Where Profiles says no the call fails with Profiles' words, and
        /// the view keeps the plain names.
        fn profiles(accounts: Vec<String>) -> Vec<Person>;

        // ---- what was ----
        /// What was recorded for you, THE NEWEST FIRST: `first` are the
        /// newest, `after` a cursor goes on to older ones.
        fn history(page: Page) -> Connection<Entry>;
        /// The requests you made, by hash.
        fn requests(page: Page) -> Connection<Request>;

        // ---- recording a favor somebody showed you ----
        /// Finds a way to record that `payee` showed you a favor of
        /// `amount`: directly where your tie has room, otherwise by way of
        /// people who pass favors on (who may keep a part: `fee`).
        /// `reference`: 8 to 64 letters, digits and `-`, or empty for the
        /// plugin to make one. `request_secret`: the secret of a request
        /// of the payee's, or empty.
        fn quote(payee: String, symbol: String, amount: String, reference: String, request_secret: String) -> Quote;
        /// Records the favor of a quote, as quoted: one transaction.
        /// `memo`: a note for the two of you, at most 256 bytes.
        fn record_favor(quote: Quote, memo: String) -> Done;

        // ---- the other commands: one transaction each ----
        /// Extends `peer` good will of `amount` in `symbol` (sets it:
        /// `"0"` ends your good will; what stands on record stays), with
        /// what you keep of a favor you pass on to them (`fee_ppm`,
        /// millionths, at most 1000000) and whether favors between others
        /// may go by way of you toward them.
        fn extend(peer: String, symbol: String, amount: String, fee_ppm: u32, forwarding: bool) -> Done;
        /// Records that `peer` returned `amount` of the favors you have
        /// shown them (at most `Tie::shown_by_you`). `reference`: as for
        /// `quote`; the same reference records once.
        fn record_return(peer: String, symbol: String, amount: String, reference: String) -> Done;
        fn set_receiving(request_only: bool) -> Done;
        /// Makes a request for `amount` of `symbol` (`"0"`: any amount),
        /// good for `valid_seconds` (at most 30 days), for the account
        /// `from` or, where that is empty, for whoever holds the secret.
        fn create_request(symbol: String, amount: String, valid_seconds: u32, from: String) -> Made;
        fn revoke_request(hash: String) -> Done;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "favor.events" {
            /// Something of the signed-in account's changed by a command
            /// made here: read again what is shown.
            fn changed();
        }
    }
}
