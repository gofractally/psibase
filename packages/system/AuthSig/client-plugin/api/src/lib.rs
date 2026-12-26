//! The interface of auth-sig's client plugin (`/client/client-plugin.wasm`).
//!
//! auth-sig is the account service of an account that signs with a key.
//! Its client side reads: an account's record as of the current block
//! (state, the two keys, the recovery partner, the two waits, a change
//! that is pending), and what a recovery partner is told about the
//! accounts it stands for.
//!
//! TWO WAYS TO ASK (gofractally/psibase#2712).
//! - `live(query)`: a LIVE QUERY (the module [`live`]), answered from what
//!   the plugin holds of the signed-in account, and again whenever the
//!   service's event says that something the query selects changed. This
//!   is the way that stays.
//! - `status`, `partner_of`, `waiting`: one read of the chain a call,
//!   nothing kept. Each GOES WHEN THE TERMINAL VIEW READS THE LIVE QUERY;
//!   until then they are as they were.
//!
//! WHO IS ANSWERED: auth-sig's own view (its page, its view in a terminal),
//! and nobody else. Another app's plugin that asks is told so in words and
//! nothing is read for it (gofractally/psibase#3383): what is read here is
//! read as the signed-in person, signed in to auth-sig, and a partner's two
//! lists are answered by the chain to that person alone.
//!
//! It changes nothing yet. What only the account's owner key may sign is
//! done where that key is (the sign-in page's "Account & keys"); what a
//! recovery partner answers is still sent by the older plugin
//! (`/plugin.wasm`, interface `partner`).

pub mod live;

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "auth-sig";

/// A key of an account, as far as a screen says it.
///
/// A KEY'S CHECKER IS 8 BYTES, NEVER A NAME: the id of the code that checks
/// signatures made with the key, as the account's record holds it (hex
/// text to a page, as every client plugin's bytes are). The name beside it
/// is for showing only.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeyInfo {
    /// The id of the code that checks signatures made with the key: 8
    /// bytes. (Empty only where nothing is said of the account: `found` is
    /// false.)
    pub checker: Vec<u8>,
    /// FOR SHOWING ONLY. The checker account of this chain that holds the
    /// code of `checker` now, by name; empty where no checker account
    /// holds that code any more. It is never read back, and no id is made
    /// of it.
    pub checker_account: String,
    /// The sequence value the key was derived with.
    pub sequence: u64,
    /// The last characters of the key's text: enough to tell two keys apart by eye.
    pub ending: String,
}

/// A change that waits for the recovery partner, or for the wait to run out.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Pending {
    /// "ownerKeys", "partner" or "delays".
    pub kind: String,
    /// partner: who is asked for; empty: no partner.
    pub partner: String,
    /// delays: the waits asked for; 0 with another kind.
    pub pause_seconds: u32,
    pub freeze_seconds: u32,
    /// When it was asked: the chain's time, as it writes it.
    pub requested: String,
}

/// An account's sign-in and security, as of the current block.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Status {
    pub account: String,
    /// False: the account does not sign with a key (auth-sig has no record of it). Nothing else is then said.
    pub found: bool,
    /// "normal", "paused" or "frozen".
    pub state: String,
    /// When the pause or the freeze ends by itself; empty: no such time.
    pub until: String,
    pub sign_in: KeyInfo,
    pub owner: KeyInfo,
    /// The recovery partner; empty: none.
    pub partner: String,
    pub pause_seconds: u32,
    pub freeze_seconds: u32,
    pub pending: Option<Pending>,
    /// How many sets of new keys wait for the partner while the account is frozen. It is read
    /// WITH the record, in the same request, by `status` and by `waiting` alike: of a record
    /// that is told it is always a number, and 0 says that none waits. None: nothing was read
    /// of it, which is so only where no record is told (`found` is false). What was not read
    /// is not 0, and a screen claims nothing of it.
    pub recovery_requests: Option<u32>,
}

interface! {
    pub trait Api = "auth-sig" {
        fn login(user: String, service: String, chain: String);
        /// The record of `account`; of the signed-in account when it is empty.
        /// One read of the chain. It goes when the terminal view reads the
        /// live query (`status` there).
        fn status(account: String) -> Status;
        /// The accounts the signed-in account is the recovery partner of.
        /// The chain answers it to that account alone.
        /// One read of the chain. It goes when the terminal view reads the
        /// live query (`partnerOf` there).
        fn partner_of() -> Vec<String>;
        /// Those of them that wait on it: paused (with what is pending) or frozen (with how
        /// many sets of new keys wait). Answered to that account alone, as `partner_of`.
        /// One read of the chain. It goes when the terminal view reads the
        /// live query (`waiting` there).
        fn waiting() -> Vec<Status>;

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema; each item's
        /// `answer` is the pql answer to it (read with the query's own
        /// generated reader). The first comes when what the query selects
        /// has been read; the next whenever it changed. Each item says the
        /// block it is as of and whether changes made elsewhere arrive by
        /// themselves (`followed`). For auth-sig's own view only.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
    }
}
