//! The interface of accounts' client plugin (`accounts`'s
//! `/client/client-plugin.wasm`).
//!
//! ACCOUNTS IS THE FRONT OF `setcode` (the broker's `FRONT`): setcode has no
//! client plugin of its own, and this plugin builds its actions. Step 0 is
//! one of them: `set_code(account, inflated_size, code)`, the chain's
//! `setcode::setCode(service, vmType, vmVersion, inflatedSize, code)`. On
//! the chain nothing is different: the action is sent by the account whose
//! program it replaces.
//!
//! WHO MAY ASK FOR IT:
//!
//! - accounts' own view: the plugin sends its own transaction.
//! - ANOTHER APP'S PLUGIN, in the transaction that plugin has open when it
//!   asks (the broker finds it by who asked whom: no handle is passed),
//!   while the person is on that app's page: only if the
//!   person allowed that app. The question is accounts' own, asked in
//!   accounts' own view ([`question`]); no host and no other app asks it.
//!   The plugin writes the request down (the persistent table `Asked`: which
//!   app, by the broker's word; which account; the SHA-256 of exactly the
//!   code that was handed over and the size it was stated to inflate to),
//!   asks the client to present
//!   accounts' view for it, and answers at once with a failure of kind
//!   `needs-user`. The view shows the request (its live query's `request(id)`
//!   and `requests`, see [`live`]) and tells the plugin the answer
//!   (`answer_request`):
//!     - allowed, this once: the call, delivered once more, uses the
//!       approval up and adds the action with the word `once`. It covers
//!       that program only: other bytes, or another stated size, are
//!       another request.
//!     - allowed, and "always trust <app> for this" ([`always`]): a row of
//!       the persistent table `Trusted` for (account, app). That row is
//!       the whole permission: the plugin decides by it each time,
//!       and no host keeps a record of it. From then on that app's requests
//!       for that account are added with the word `standing` and nobody is
//!       asked, until the person takes it back (`distrust`).
//!     - refused: the call fails with the kind `declined`, once.
//!   A request nobody decided, and an approval nobody used, are dropped
//!   after [`REQUEST_KEPT_S`].
//!   The view has the person choose the program from a file
//!   (`choose_program`, then `replace_program`): the plugin reads the file
//!   through the host, so the bytes are never a view's.
//! - anybody else (another app's view; a plugin on a page that is not its
//!   own app's): refused.
//!
//! THE CODE OF `set_code` IS PASSED ON AS GIVEN: the code as the chain
//! stores it (one Brotli stream) and the size it is stated to inflate to.
//! The plugin inflates nothing, compresses nothing and reads nothing of
//! it; whoever calls `set_code` formed the stream, and the chain holds the
//! code to the stated size and to its own rules, or refuses the action.
//! Refused here is only what is no program by its length: NO CODE AT ALL
//! (the chain's `setCode` takes that as the removal of the account's
//! program, and this plugin replaces a program: it removes none), a stated
//! size of zero, and a stated size or a code above [`MAX_CODE`] bytes.
//!
//! A FILE THE PERSON CHOSE IS CHECKED ON THE DEVICE before anything else:
//! it is a plain core WebAssembly module that parses (every section, every
//! function's body), of at most [`MAX_CODE`] bytes. It is read, not
//! validated: what the chain admits it decides itself. It is sent as a
//! stream that holds it not compressed (`psibase::code_not_compressed`),
//! with its own length as the stated size.
//!
//! THE SECOND ACTION IS AN ACCOUNT'S PAGES (gofractally/psibase#3374):
//! `set_entry(account, kind, hash)`, the chain's
//! `setcode::setEntry(account, kind, hash)`. Publishing an account's pages
//! is one entry of the account: its kind is the pages' ([`ENTRY_HASH_BYTES`]
//! bytes of hash: the hash inside the id of the folder that holds them), and
//! a hash of zeros TAKES THE PAGES DOWN.
//!
//! - WHO: `account` is the signed-in account, as for a program. The asker
//!   is ANOTHER APP'S OWN PLUGIN while the person is on that app's page,
//!   with the transaction it opened. Accounts' own view publishes nothing:
//!   pages are published from the app that holds them.
//! - WHAT: the pages' kind only, and a hash of exactly
//!   [`ENTRY_HASH_BYTES`] bytes. Anything else is refused in words.
//! - THE PERSON IS ASKED as for a program, in words of their own
//!   ([`pages_question`], [`pages_note`], [`pages_always`]), and the request
//!   is of that app, that account and THAT FOLDER: another hash is another
//!   question, and takes the older one's place. The rows are tables of
//!   their own (`AskedEntry`, `TrustedEntry`): TRUSTING AN APP TO PUBLISH
//!   AN ACCOUNT'S PAGES IS NOT TRUSTING IT TO REPLACE THE PROGRAM, nor the
//!   other way round, and each trust is taken back by itself (`distrust`,
//!   `distrust_entry`).
//! - TAKING PAGES DOWN IS ASKED EVERY TIME ([`no_pages_question`],
//!   [`no_pages_note`]): no trust covers it, no choice to remember it is
//!   offered, and a decision that says "always" to it is refused.

pub mod live;

pub use live::{Asking, AskingPages, TrustedApp, TrustedPages};
use psibase_client_plugin::{account, interface, AccountNumber};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "accounts";

/// The service accounts is the front of, whose `setCode` this plugin builds:
/// its account's number, as an action names its service.
pub const SETCODE: AccountNumber = account!("setcode");

/// The most bytes of a module chosen from a file, and the most a code
/// passed on as given may be or be stated to inflate to: the chain's default
/// `max_module_bytes` (libraries/psibase/common/include/psibase/block.hpp).
/// A chain that set a smaller limit refuses a larger program itself.
pub const MAX_CODE: usize = 8 * 1024 * 1024;

/// How long (seconds) a request waits for a decision, and an approval for
/// its use.
pub const REQUEST_KEPT_S: u64 = 60 * 60;

/// The question, in accounts' own words.
pub fn question(app: &str, account: &str) -> String {
    format!("Allow {app} to replace the program of {account}?")
}

/// The words beside the choice that is remembered for (account, app).
pub fn always(app: &str) -> String {
    format!("Always trust {app} for this")
}

/// The bytes of an entry's hash: a SHA-256.
pub const ENTRY_HASH_BYTES: usize = 32;

/// The question about publishing an account's pages, in accounts' own words.
pub fn pages_question(app: &str, account: &str) -> String {
    format!("Allow {app} to publish the pages of {account}?")
}

/// The one line under [`pages_question`]: what allowing it does.
pub fn pages_note(account: &str) -> String {
    format!("Everyone who opens {account} gets these pages.")
}

/// The words beside the choice that is remembered for (account, app), for
/// publishing pages.
pub fn pages_always(app: &str, account: &str) -> String {
    format!("Always trust {app} to publish the pages of {account}")
}

/// What the asking app hears, once, where the person did not allow it.
pub fn pages_declined(app: &str, account: &str) -> String {
    format!("You did not allow {app} to publish the pages of {account}.")
}

/// The question about taking an account's pages down. It is asked every
/// time: there are no words for a choice that is remembered.
pub fn no_pages_question(app: &str, account: &str) -> String {
    format!("Allow {app} to take down the pages of {account}?")
}

/// The one line under [`no_pages_question`]: what allowing it does.
pub fn no_pages_note(account: &str) -> String {
    format!("{account} will have no pages.")
}

/// What the asking app hears, once, where the person did not allow that.
pub fn no_pages_declined(app: &str, account: &str) -> String {
    format!("You did not allow {app} to take down the pages of {account}.")
}

/// The file the person chose as an account's next program, read and checked
/// on the device: what accounts' view shows before the person confirms.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Chosen {
    /// The host's number for the file: what `replace_program` is told.
    pub handle: u64,
    /// The file's own name.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// The SHA-256 of what was read, in hex; empty where nothing was read
    /// (the file is larger than a program may be).
    pub code_hash: String,
    /// Why it is not a program to send, in words for a person; empty: it is.
    pub problem: String,
}

/// What the host's chooser says it is for.
pub const CHOOSE_TITLE: &str = "Choose the program";

interface! {
    pub trait Api = "accounts" {
        fn login(user: String, service: String, chain: String);
        /// Ask once to create a new child controlled by the calling service.
        /// Appends to the caller's transaction. No parent capability is returned.
        fn request_child(number: u8) -> bool;
        /// Accounts approval view only. Returns the exact question on record.
        fn child_question(id: String) -> String;
        fn answer_child(id: String, allow: bool);
        /// Replaces the program of `account` with `code` (the chain's
        /// `setcode::setCode`, default VM type and version): `code` is the
        /// code as the chain stores it (one Brotli stream) and
        /// `inflated_size` the size it is stated to inflate to, both passed
        /// on as given. `account` is the signed-in account: the chain takes
        /// the action from no other.
        ///
        /// From accounts' own view: one transaction of this plugin's; its
        /// id. From another app's plugin, which has opened a transaction
        /// and then asks (no handle is passed): the action is added there
        /// if the person allowed that app, and nothing is answered;
        /// otherwise the failure is `needs-user` (the request waits in
        /// accounts) or `declined`. See the top of this file.
        fn set_code(account: String, inflated_size: u32, code: Vec<u8>) -> Option<String>;
        /// THE PROGRAM FROM A FILE OF THE DEVICE, in two steps of accounts'
        /// own view (the bytes go from the host's file to the plugin and
        /// never through a view). The first: the person chooses one file
        /// in the host's chooser; it is read and checked (a plain module
        /// that parses, within the size), and nothing is sent. None:
        /// nothing was chosen.
        fn choose_program() -> Option<Chosen>;
        /// The second, after the person confirmed: the file of `handle`
        /// is read again and replaces the program of `account` in one
        /// transaction of this plugin's; its id. Refused if what is read
        /// now is not what was shown (`code_hash`), if it is not a program
        /// (as `choose_program` tells), and for every account `set_code`
        /// refuses.
        fn replace_program(account: String, handle: u64, code_hash: String) -> String;
        /// THE VIEW'S LIVE QUERY: `query` is a request prepared against the
        /// schema this plugin publishes ([`live::SCHEMA`]); it is answered
        /// now and again whenever what it selects changes (the requests
        /// that wait for the person's decision, one of them by its id, the
        /// apps that are always trusted: see [`live`]). One field is of
        /// the chain and is answered as of when the query was opened: whom
        /// each of the accounts named has its signing done by. Accounts'
        /// own view only, as everything below. Nothing of these is read by
        /// a call.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// The person's decision about a request, whichever it is about (a
        /// program, or an account's pages). `always` (with `allow`): the
        /// app is trusted with that for that account from now on; refused
        /// for a request to take pages down, which then still waits. It
        /// answers nothing to draw: the open queries say what became of it.
        fn answer_request(id: String, allow: bool, always: bool);
        /// Takes the trust to replace the program back: the app is asked
        /// about again.
        fn distrust(account: String, app: String);
        /// Publishes the pages of `account` (the chain's
        /// `setcode::setEntry`): `kind` is the pages' kind and `hash` the
        /// 32 bytes inside the id of the folder that holds them; 32 zeros
        /// take the pages down. `account` is the signed-in account.
        ///
        /// From another app's own plugin, on that app's page, which has
        /// opened a transaction and then asks (no handle is passed): the
        /// action is added there if the person allowed that app, and
        /// nothing is answered; otherwise the failure is `needs-user` (the
        /// request waits in accounts) or `declined`. From anybody else,
        /// accounts' own view included: refused. See the top of this file.
        fn set_entry(account: String, kind: u8, hash: Vec<u8>) -> Option<String>;
        /// Takes the trust to publish entries of `kind` back (the pages'
        /// kind: the trust to publish the account's pages): the app is
        /// asked about again.
        fn distrust_entry(account: String, app: String, kind: u8);
    }
}
