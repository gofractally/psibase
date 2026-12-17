//! The interface of accounts' client plugin (`accounts`'s
//! `/client/client-plugin.wasm`).
//!
//! ACCOUNTS IS THE FRONT OF `setcode` (the broker's `FRONT`): setcode has no
//! client plugin of its own, and this plugin builds its actions. Step 0 is
//! one of them: `set_code(account, code, tx)`, the chain's
//! `setcode::setCode(service, vmType, vmVersion, code)`. On the chain
//! nothing is different: the action is sent by the account whose program it
//! replaces.
//!
//! WHO MAY ASK FOR IT:
//!
//! - accounts' own view: the plugin sends its own transaction (`tx` none).
//! - ANOTHER APP'S PLUGIN, in a transaction that plugin opened and handed
//!   over (`tx`), while the person is on that app's page: only if the
//!   person allowed that app. The question is accounts' own, asked in
//!   accounts' own view ([`question`]); no host and no other app asks it.
//!   The plugin writes the request down (the persistent table `Asked`: which
//!   app, by the broker's word; which account; the SHA-256 and the size of
//!   exactly the program that was handed over), asks the client to present
//!   accounts' view for it, and answers at once with a failure of kind
//!   `needs-user`. The view shows the request (`pending_request`) and tells
//!   the plugin the answer (`answer_request`):
//!     - allowed, this once: the call, delivered once more, uses the
//!       approval up and adds the action with the word `once`. It covers
//!       that program only: other bytes are another request.
//!     - allowed, and "always trust <app> for this" ([`always`]): a row of
//!       the persistent table `Trusted` for (account, app). That row is
//!       the whole permission: the plugin reads it each time and decides,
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
//! THE PROGRAM IS CHECKED ON THE DEVICE before anything else: it is a core
//! WebAssembly module that parses (every section, every function's body),
//! of at most [`MAX_CODE`] bytes. It is read, not validated: what the chain
//! admits it decides itself.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "accounts";

/// The service accounts is the front of, whose `setCode` this plugin builds.
pub const SETCODE: &str = "setcode";

/// The most bytes of a program: the chain's default `max_module_bytes`
/// (libraries/psibase/common/include/psibase/block.hpp). A chain that set a
/// smaller limit refuses a larger program itself.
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

/// A request that waits for the person's decision, as accounts' view shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asking {
    pub id: String,
    /// The app that asks: the broker's word for the calling plugin.
    pub app: String,
    /// The account whose program would be replaced.
    pub account: String,
    /// The SHA-256 of the program, in hex, and its size in bytes.
    pub code_hash: String,
    pub size: u32,
    /// [`question`] and [`always`] for this request.
    pub question: String,
    pub always: String,
    /// Seconds.
    pub asked_at: u64,
}

/// An app the person always trusts to replace an account's program.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TrustedApp {
    pub account: String,
    pub app: String,
    /// Seconds.
    pub since: u64,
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
        /// Replaces the program of `account` with `code` (the chain's
        /// `setcode::setCode`, default VM type and version). `account` is
        /// the signed-in account: the chain takes the action from no other.
        ///
        /// From accounts' own view (`tx` none): one transaction of this
        /// plugin's; its id. From another app's plugin (`tx`: the
        /// transaction it opened): the action is added there if the person
        /// allowed that app, and nothing is answered; otherwise the
        /// failure is `needs-user` (the request waits in accounts) or
        /// `declined`. See the top of this file.
        fn set_code(account: String, code: Vec<u8>, tx: Option<u64>) -> Option<String>;
        /// THE PROGRAM FROM A FILE OF THE DEVICE, in two steps of accounts'
        /// own view (the bytes go from the host's file to the plugin and
        /// never through a view). The first: the person chooses one file
        /// in the host's chooser; it is read and checked as `set_code`
        /// checks a program, and nothing is sent. None: nothing was chosen.
        fn choose_program() -> Option<Chosen>;
        /// The second, after the person confirmed: the file of `handle`
        /// is read again and replaces the program of `account` in one
        /// transaction of this plugin's; its id. Refused if what is read
        /// now is not what was shown (`code_hash`), and for everything
        /// `set_code` refuses.
        fn replace_program(account: String, handle: u64, code_hash: String) -> String;
        /// The requests that wait for the person's decision. Accounts' own
        /// view only, as everything below.
        fn requests(page: Page) -> Connection<Asking>;
        /// One of them, by its id: what the view shows when the client
        /// presents it (`present("request", id)`).
        fn pending_request(id: String) -> Option<Asking>;
        /// The person's decision. `always` (with `allow`): the app is
        /// trusted for that account from now on.
        fn answer_request(id: String, allow: bool, always: bool);
        /// The apps that are always trusted, by account.
        fn trusted(page: Page) -> Connection<TrustedApp>;
        /// Takes that trust back: the app is asked about again.
        fn distrust(account: String, app: String);
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "accounts.events" {
            /// A request for a decision came, or was decided.
            fn requests_changed();
            /// An app was trusted, or its trust taken back.
            fn trust_changed(app: String);
        }
    }
}
