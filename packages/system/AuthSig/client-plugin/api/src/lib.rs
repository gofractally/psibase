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
//! WHAT A RECOVERY PARTNER ANSWERS IS SENT FROM HERE: `confirm`, `reject`,
//! `end_pause`, `unfreeze`, `reject_recovery`. Each is ONE action of
//! auth-sig, in a transaction of the signed-in account's own, about the
//! account THE CALL names (and the set of new keys the call names): what
//! the page shows the person is what is sent, and nothing is taken from
//! what the plugin holds. They are for auth-sig's own view, as the reads
//! are. The older plugin (`/plugin.wasm`, interface `partner`) took the
//! same five from another app that the person had given its highest
//! trust; here no other app is served: a host signs an action of an
//! `auth-` service for that service's own page only
//! (doc/src/specifications/app-architecture/client-plugins/signing.md,
//! "Restricted services"), and the plugin says so before anything is
//! sent. The older plugin goes on sending them for the web page until
//! that page asks here.
//!
//! What only the account's owner key may sign is not sent from here: it is
//! done where that key is (the sign-in page's "Account & keys").
//!
//! AN ACCOUNT IS MADE FROM HERE: `new_account`, for whoever makes accounts
//! for other people on a chain where nobody signs up by themselves. It is
//! ONE action of auth-sig (`newAccount`), in a transaction of the signed-in
//! account's own, on two public keys the person handed over as text; no
//! key file is read. THE MAKER BECOMES THE NEW ACCOUNT'S RECOVERY PARTNER:
//! see the call. For auth-sig's own view, as everything here.

pub mod live;

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "auth-sig";

/// A key of an account, as far as a screen says it.
///
/// A KEY'S CHECKER IS 32 BYTES, NEVER A NAME: the hash of the code that
/// checks signatures made with the key, as the account's record holds it
/// (hex text to a page, as every client plugin's bytes are). The name
/// beside it is for showing only.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeyInfo {
    /// The hash of the code that checks signatures made with the key: 32
    /// bytes. (Empty only where nothing is said of the account: `found` is
    /// false.)
    pub checker: Vec<u8>,
    /// FOR SHOWING ONLY. The checker account of this chain that holds the
    /// code of `checker` now, by name; empty where no checker account
    /// holds that code any more. It is never read back, and no hash is
    /// made of it.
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

/// What became of an action of the recovery partner's: it was applied.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Applied {
    /// The id of the transaction that carried it, in hex, as the host says
    /// it.
    pub transaction: String,
    /// The block it was applied in; 0: the node did not say. What a live
    /// query says of the account is as of this block or a later one, once
    /// it is answered again.
    pub block: u32,
}

/// What became of `new_account`: the account was made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Created {
    /// The new account's name, as the call gave it.
    pub account: String,
    /// The id of the transaction that made it, in hex, as the host says
    /// it.
    pub transaction: String,
    /// The block it was made in; 0: the node did not say. What a live
    /// query says of the maker's accounts is as of this block or a later
    /// one, once it is answered again.
    pub block: u32,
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

        // WHAT A RECOVERY PARTNER ANSWERS. Each of the five below is one
        // action of auth-sig, sent as the signed-in account, about
        // `account`: a name, or the text of an account's number as a
        // list says it (`#...`). An empty `account` is nobody's and is
        // refused; so is text that is no account. For auth-sig's own
        // view only; refused with nobody signed in. The chain refuses
        // who is not the account's recovery partner, and what the
        // account's state does not allow, in its own words (the
        // failure's kind is `chain`). Answered when the action was
        // applied; the open live queries that show the account are then
        // answered again, as of that block.

        /// The change that is pending for `account` takes effect now, and
        /// its pause ends (`confirm`).
        fn confirm(account: String) -> Applied;
        /// The change that is pending for `account` is dropped, and its
        /// pause ends (`reject`).
        fn reject(account: String) -> Applied;
        /// The pause of `account`, for which no change is pending, ends
        /// (`endPause`).
        fn end_pause(account: String) -> Applied;
        /// `account`, which is frozen, is let back in with the set of new
        /// keys `request_id`: they become its keys (`unfreeze`).
        fn unfreeze(account: String, request_id: u32) -> Applied;
        /// The set of new keys `request_id` of `account` is dropped
        /// (`rejectRecovery`).
        fn reject_recovery(account: String, request_id: u32) -> Applied;

        /// MAKES THE ACCOUNT `name` ON TWO PUBLIC KEYS: one action of
        /// auth-sig (`newAccount`), sent as the signed-in account. For
        /// whoever makes accounts for other people on a chain where
        /// nobody signs up by themselves: the person hands over two
        /// public keys as text, and no key file is read.
        ///
        /// WHOEVER MAKES AN ACCOUNT HERE BECOMES ITS RECOVERY PARTNER.
        /// The signed-in account is written into the new account as its
        /// recovery partner. No argument names another, and none leaves
        /// it out. So the maker gets the recovery road into every
        /// account it makes: when such an account is frozen, the maker
        /// decides which new keys let it back in, and may put in keys
        /// of its own choosing; and while a change the account asked
        /// for is pending (a new owner key, another recovery partner or
        /// none, other waits), the maker may confirm it or drop it. The
        /// account's owner key can ask for another partner; until that
        /// has taken effect the maker is the partner.
        ///
        /// `owner_key` and `active_key`: each the text that
        /// `psicl key public <name>` prints, a block from the line
        /// `-----BEGIN PUBLIC KEY-----` to the line
        /// `-----END PUBLIC KEY-----` that holds a P-256 or a secp256k1
        /// key. White space and line breaks around the block and inside
        /// it do not matter. They must be two different keys. Each is
        /// stored with the sequence value 0 and with the default
        /// checker of its kind.
        ///
        /// REFUSED IN WORDS, WITH NOTHING SENT: a caller that is not
        /// auth-sig's own view; nobody signed in; a `name` that is no
        /// account's name at all; text that is no such key (which of
        /// the two, and what is wrong with it); one key given twice; a
        /// `name` whose account is being made by a call that has no
        /// answer yet. What a name may be is the chain's rule and is not
        /// kept here: every other name is sent, and the chain's refusal
        /// is handed on in its own words (the failure's kind is
        /// `chain`), except that of a name that exists, which is said
        /// as `The name <name> is already taken. Choose another.`
        ///
        /// Answered when the account was made. The maker's open live
        /// queries that list its accounts, or show the new account, are
        /// then answered again, as of that block.
        fn new_account(name: String, owner_key: String, active_key: String) -> Created;
    }
}
