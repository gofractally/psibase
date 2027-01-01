//! The runtime of a psibase client plugin and of a view.
//!
//! A client plugin is an app's client side: its state, its logic, its
//! commands. A view draws. Both are plain wasm modules with one way in and
//! one way out:
//!
//! ```text
//! imports (module "psi"):  send(ptr, len)          one packed envelope out; returns at once
//!                          log(ptr, len)           a line for the developer
//!                          now_ms() -> u64         the clock
//! exports:                 alloc(len) -> ptr       where the host writes an incoming envelope
//!                          deliver(ptr, len)       one packed envelope in; runs tasks until all wait
//!                          schema(out) -> len      the packed schema (out = 0: only its length)
//!                          memory
//! ```
//!
//! This crate is everything between that and the `async fn`s an author
//! writes:
//!
//! - [`envelope`]: the one message.
//! - [`rt`]: the executor. Every incoming request is its own task, woken by
//!   the reply it awaits; nothing blocks. Who sent a request, and on whose
//!   behalf, belong to the task ([`host::sender`], [`host::origin`]).
//! - [`interface!`]: an interface declared once; psio makes the argument
//!   records, the proxy and the schema, and this crate the async dispatcher.
//! - [`call`]: what a proxy's functions return: [`Call`] (awaited),
//!   [`Stream`] (a subscription), nothing (an event).
//! - [`table`]: tables, transient or persistent, with one async API.
//! - [`page`]: every list is a connection.
//! - [`host`]: the broker's services.
//! - [`names`]: an account's number, and what every host does to name one.
//! - [`command`]: a method made for one line of a command line.
//! - [`term`]: a terminal view's side of the screen.
//! - [`message`]: an app's message schema: the types it sends app to app
//!   outside the chain, declared once, published, and one envelope for all.
//! - [`signin`]: the records of a sign-in service's last say over a
//!   transaction.
//!
//! Built natively the three imports are a thread-local outbox and clock
//! ([`rt::testing`]), so a module's logic is tested with `cargo test`.

pub mod apps;
pub mod badge;
pub mod call;
pub mod card;
pub mod command;
pub mod envelope;
pub mod host;
pub mod live;
mod macros;
pub mod message;
pub mod message_calls;
pub mod names;
pub mod page;
pub mod rt;
pub mod signin;
pub mod stamp;
pub mod store;
pub mod table;
pub mod term;

pub use call::{Call, Notify, Remote, Signal, Stream, Streaming, Watcher};
pub use envelope::Envelope;
pub use names::{AccountNumber, MethodNumber};

/// A number from its name, made when the plugin is compiled:
/// `account!("setcode")`, `method!("setCode")`. Text that is no name does
/// not compile.
pub use psibase_names::{account, method};

/// The version of the contract between a module (a client plugin, a view)
/// and the client that runs it: the envelope, the host's services, a
/// view's frame and messages. A module says the version it was built for
/// with the export `contract() -> u32` (which `export!` makes; a module
/// without it is of version 1). A client runs the versions it knows and
/// REFUSES any other, in words, where the app would have been shown; the
/// other apps keep working.
///
/// The number changes only for a change an older reader cannot ignore.
/// Everything else is ADDITIVE and keeps the number: a new member is a
/// trailing optional of its record (pssz: a reader that does not know it
/// skips it, and a record without it reads as none), a new method or host
/// service is one more name (asked of something older, it is answered
/// "no such method", which the asker handles), a new failure kind is one
/// more word. `Frame::hits` was added that way.
///
/// From 3 on an action a module adds to a transaction is two numbers and
/// bytes ([`host::Action`]): a module of 1 or 2 hands its method as text,
/// which no client reads.
///
/// 5 is ONE STEP from 3 (4 was the number of [`CONTRACT_STREAMS`], which
/// went to 6 in the same step). What an older reader cannot ignore in it:
/// - a persistent table is read with `table_scan`, whose cursors are the
///   rows' keys as bytes ([`page::ScanPage`], [`page::ScanConnection`]).
///   `table_range`, whose cursors were text, is gone: a client of 5 does
///   not answer it, and a module of 3 asks a table's page no other way.
/// - the envelope's last member is [`Envelope::lends`], and the records
///   [`host::Stored`], [`signin::Sending`] and [`signin::Said`] are this
///   contract's names for a stored action and for a sign-in service's
///   last say. The step carries their SHAPES. A client that knows a shape
///   and does not yet act on it MUST REFUSE it in words, and never read
///   one and pass it by (not built at this commit: no client in the tree
///   refuses one yet).
///
/// A client of 5 runs modules of 5 and of 6 and refuses an older one
/// whole, as it refuses any number it does not know.
pub const CONTRACT: u32 = 5;
/// The contract of a module that answers a request more than once, or is
/// answered so by another module (`export!` with `contract: 6`): everything
/// of [`CONTRACT`], and
/// - [`rt::next`]: one more answer to the request a task is serving;
/// - a notification `cancel` from the host, whose body is the number of a
///   request the module is serving: its asker let go of it. The runtime
///   drops the tasks that serve it ([`live::withdrawn`]).
/// A client carries a stream only from a module of this contract and only
/// to one; a module of [`CONTRACT`] is run as before.
///
/// It was 4 while [`CONTRACT`] was 3: the two moved in one step, and a
/// source that still says `contract: 4` does not compile.
pub const CONTRACT_STREAMS: u32 = 6;

// THE NEWEST CONTRACT OF THIS LIBRARY IS `CONTRACT_STREAMS`: the rule of
// a build's override (`__said_contract`) is stated by it, and this does
// not compile where a renumbering makes it untrue.
const _: () = assert!(CONTRACT < CONTRACT_STREAMS);

/// The number a module's export `contract` answers: its `own`, or the one
/// a BUILD says in its place (`PSIBASE_CLIENT_CONTRACT` in the build's
/// environment). The override is for one thing: building a module that
/// says a number NO client knows yet, for the test that a client refuses
/// such a module in words.
///
/// LOOKED AT WHEN THE MODULE IS BUILT: `export!` calls this in a `const`,
/// so what it refuses does not compile.
/// - Text that is not decimal digits, or a number too large for 32 bits.
///   (It was passed by in silence, and the module said its own number: a
///   build meant to be refused was run.)
/// - EVERY NUMBER UP TO AND INCLUDING THIS LIBRARY'S NEWEST CONTRACT
///   ([`CONTRACT_STREAMS`]): 0 among them, and the two contracts of this
///   library, and every older one. A module built to say an older number
///   would be TAKEN by a client that still runs that contract, with the
///   dispatcher of this library's contracts in it. One built to say the
///   other of this library's two has the wrong dispatcher too: a source
///   that names no contract has the one that does not drop a request its
///   asker withdrew. A module says which contract it is of in its
///   source, and there only.
///
/// TAKEN: a number above [`CONTRACT_STREAMS`]. No client built with this
/// library knows one.
#[doc(hidden)]
pub const fn __said_contract(own: u32, in_its_place: Option<&str>) -> u32 {
    let Some(text) = in_its_place else {
        return own;
    };
    let digits = text.as_bytes();
    if digits.is_empty() {
        panic!("PSIBASE_CLIENT_CONTRACT is empty: it is a number in decimal digits");
    }
    let mut said: u32 = 0;
    let mut at = 0;
    while at < digits.len() {
        let digit = digits[at];
        if !digit.is_ascii_digit() {
            panic!("PSIBASE_CLIENT_CONTRACT is not a number: decimal digits and nothing else");
        }
        said = match said.checked_mul(10) {
            Some(tens) => match tens.checked_add((digit - b'0') as u32) {
                Some(sum) => sum,
                None => panic!("PSIBASE_CLIENT_CONTRACT is too large for a contract's number"),
            },
            None => panic!("PSIBASE_CLIENT_CONTRACT is too large for a contract's number"),
        };
        at += 1;
    }
    if said <= CONTRACT_STREAMS {
        panic!(
            "PSIBASE_CLIENT_CONTRACT is for a number no client knows yet: one above every \
             contract of this library. A client that runs an older contract would take a \
             module built to say its number; a module says which contract it is of in its \
             source (`export!`)"
        );
    }
    said
}
pub use page::{Connection, Edge, Page, PageInfo};
pub use rt::{log, now_ms, spawn, Incoming, LocalFuture};
pub use table::{Batch, Row, Table};

#[doc(hidden)]
pub use paste;

/// Why a call did not give its result: what the callee replied, or that no
/// reply came. Text, for a person; a module that must tell failures apart
/// models them in its results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

const TIMEOUT: &str = "timed out";
const UNKNOWN_METHOD: &str = "no such method: ";

/// What kind of failure it was, beside its text. A failure crosses every
/// boundary as one text; where it has a kind, the text begins with it:
/// `declined: you did not approve the transaction`. [`Error::kind`] reads
/// it, [`Error::text`] is the rest, for a person. A failure without one is
/// the answering module's own (`PLUGIN`): its sentence is all there is.
pub mod kind {
    /// The answering module said no, in its own words.
    pub const PLUGIN: &str = "plugin";
    /// The user was asked and said no (or closed the question).
    pub const DECLINED: &str = "declined";
    /// The chain refused the transaction: the text is the service's sentence.
    pub const CHAIN: &str = "chain";
    /// No reply came (a timeout, a connection lost while a transaction
    /// was on its way): it may still have happened. A command's `Request`
    /// and the next reads say.
    pub const UNKNOWN_OUTCOME: &str = "unknown-outcome";
    /// The module that was asked stopped or was started again.
    pub const INSTANCE_ENDED: &str = "instance-ended";
    pub const NOT_SIGNED_IN: &str = "not-signed-in";
    /// The host could not do what was asked of it (no key, no network).
    pub const HOST: &str = "host";
    /// The user has to decide something first, in the answering app's own
    /// view. The text begins with that app and the request's id
    /// (`profiles tokens-17…: …`). See [`crate::host::present`]. A caller
    /// (or a view) that gets this asks again after the user decided.
    pub const NEEDS_USER: &str = "needs-user";
    /// How a subscription ended ([`crate::host::Update`]): the node has no
    /// place for another subscriber now (it answered; it sends no events).
    pub const NO_PLACE: &str = "no-place";
    /// The connection to the node was lost.
    pub const LOST: &str = "lost";
    /// The node closed the connection because this client read too slowly.
    pub const TOO_SLOW: &str = "too-slow";
    /// The chain switched forks, or the node no longer keeps the blocks
    /// since the answer: what was delivered cannot be continued.
    pub const RESET: &str = "reset";

    /// The node refused what was asked of the plugin's own service (a
    /// query it does not answer, as when the service changed and the
    /// plugin did not): nothing was read. The text is the node's own. For
    /// a subscription the host asks again on its own schedule.
    pub const REFUSED: &str = "refused";
    /// The chain refused a transaction because the account that pays for
    /// it has no fuel left (the network's resource service bills every
    /// transaction). The account's fuel is refilled automatically where
    /// its owner has auto-fill and the tokens for it; otherwise they buy
    /// fuel first.
    pub const OUT_OF_FUEL: &str = "out-of-fuel";

    /// The network no longer takes the key this client holds for the
    /// signed-in account: the account's key was replaced (that is how
    /// access is taken back, elsewhere). Nothing was applied. The client
    /// leads the user to sign in again; a view need only say it.
    pub const KEY_REPLACED: &str = "key-replaced";

    /// A request to a host outside the network was refused because that
    /// host is not on the user's list for this app and plugin
    /// ([`crate::host::outside`]). The text names the app, the plugin and
    /// the host: the user adds it in the client's own screen, or not.
    pub const NOT_ALLOWED: &str = "not-allowed";
    /// The user's key in this app could not be used
    /// ([`crate::host::app_decap`]) because their vault is not open on
    /// this device now. It opens with their passkey, in the client's own
    /// screen; then the same request succeeds.
    pub const VAULT_LOCKED: &str = "vault-locked";
    /// The user's key in this app cannot be used under this page: the
    /// browser keeps the vault's storage apart here and nothing that could
    /// use the key is carried into it.
    pub const VAULT_APART: &str = "vault-apart";
    /// This device's passkey is not the one the account's published key
    /// roots were made with: what was sealed to the account's key cannot
    /// be opened here.
    pub const OTHER_PASSKEY: &str = "other-passkey";

    /// A command was ended because the live updates it waited for are on
    /// hold: a subscription of its own came to nothing, and a host asks
    /// for it again at the person's next act, not on a schedule. A host
    /// says it to whoever ran the command; no plugin answers with it.
    /// Whether a transaction the command sent was applied is said beside
    /// it, not by this kind.
    pub const NOT_LIVE: &str = "not-live";

    pub const ALL: &[&str] = &[
        DECLINED,
        CHAIN,
        UNKNOWN_OUTCOME,
        INSTANCE_ENDED,
        NOT_SIGNED_IN,
        HOST,
        NEEDS_USER,
        NO_PLACE,
        LOST,
        TOO_SLOW,
        RESET,
        REFUSED,
        KEY_REPLACED,
        OUT_OF_FUEL,
        NOT_ALLOWED,
        VAULT_LOCKED,
        VAULT_APART,
        OTHER_PASSKEY,
        NOT_LIVE,
    ];
}

/// `kind: text`, the form a failure with a kind travels in.
pub fn failure(kind: &str, text: impl std::fmt::Display) -> String {
    format!("{kind}: {text}")
}

/// The kind and the text of a failure's message.
pub fn failure_parts(message: &str) -> (&str, &str) {
    if message == TIMEOUT {
        return (kind::UNKNOWN_OUTCOME, message);
    }
    match message.split_once(": ") {
        Some((first, rest)) if kind::ALL.contains(&first) => (first, rest),
        _ => (kind::PLUGIN, message),
    }
}

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error(message.into())
    }
    /// A failure of a kind ([`kind`]).
    pub fn of(kind: &str, text: impl std::fmt::Display) -> Error {
        Error(failure(kind, text))
    }
    /// "The user has to decide first, in my app's view": what a plugin
    /// answers, at once, after it recorded the request `id` and asked the
    /// host to present its view ([`crate::host::present`]).
    pub fn needs_user(app: &str, id: &str, text: impl std::fmt::Display) -> Error {
        Error(format!("{}: {app} {id}: {text}", kind::NEEDS_USER))
    }
    /// The app and the request's id of a `needs-user` failure.
    pub fn needed(&self) -> Option<(&str, &str)> {
        if self.kind() != kind::NEEDS_USER {
            return None;
        }
        let (head, _) = self.text().split_once(": ")?;
        head.split_once(' ')
    }
    /// Which kind of failure ([`kind`]).
    pub fn kind(&self) -> &str {
        failure_parts(&self.0).0
    }
    /// The sentence, without the kind: what a person is shown.
    pub fn text(&self) -> &str {
        failure_parts(&self.0).1
    }
    pub fn timeout() -> Error {
        Error(TIMEOUT.to_string())
    }
    pub fn is_timeout(&self) -> bool {
        self.0 == TIMEOUT
    }
    pub fn unknown_method(method: &str) -> Error {
        Error(format!("{UNKNOWN_METHOD}{method}"))
    }
    pub fn is_unknown_method(&self) -> bool {
        self.0.starts_with(UNKNOWN_METHOD)
    }
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Error {
        Error(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Error {
        Error(message.to_string())
    }
}

impl From<psio::pssz::PsszError> for Error {
    fn from(error: psio::pssz::PsszError) -> Error {
        Error(error.to_string())
    }
}

pub type Result<T> = core::result::Result<T, Error>;

// (What follows was added after the rest of this file and is kept below
// it. A module that does not use it behaves as it did; the bytes it is
// built to may differ from an earlier build's.)

/// The first word of the text of the refusal a module gets when the user
/// would have to be asked and NOBODY IS THERE TO ASK (a host with no
/// terminal for what asked: a plugin acting on an event or a timer, or a
/// terminal that has left). The ONE word for it: the host builds the
/// refusal with [`no_terminal`], a module reads it with
/// [`Error::is_no_terminal`]. It is a prefix of the text today, under the
/// kind [`kind::NEEDS_USER`], and not a kind of its own: a new kind changes
/// what every built module takes a failure to be, so it waits for the next
/// change of this contract (gofractally/psibase#2382).
pub const NO_TERMINAL: &str = "no-terminal";

/// "Nobody is there to be asked", as it travels: `needs-user: no-terminal:
/// <sentence>`. The HOST's own refusal, never the user's `declined`: nobody
/// was asked, so nobody said no. It consumes nothing (no question was
/// shown, nothing was approved or signed, the host keeps no record of it),
/// and it leaves the request askable: the same call, made again when
/// somebody is there, is asked. [`Error::needed`] is none for it (it names
/// no app's view).
pub fn no_terminal(sentence: impl std::fmt::Display) -> String {
    failure(kind::NEEDS_USER, format!("{NO_TERMINAL}: {sentence}"))
}

impl Error {
    /// Whether this is the host's "nobody is there to be asked"
    /// ([`no_terminal`]): NOT a decision. A module that gets it marks
    /// nothing declined and uses nothing up; what it was about to ask stays
    /// to be asked.
    ///
    /// (`inline`, and [`no_terminal`] generic: each is built only into a
    /// module that uses it. A module that uses neither behaves as it did;
    /// the bytes it is built to may differ from an earlier build's.)
    #[inline]
    pub fn is_no_terminal(&self) -> bool {
        self.kind() == kind::NEEDS_USER
            && self
                .text()
                .split_once(": ")
                .is_some_and(|(first, _)| first == NO_TERMINAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_has_a_kind_and_a_sentence() {
        let declined = Error::of(kind::DECLINED, "you did not approve the transaction");
        assert_eq!(declined.kind(), kind::DECLINED);
        assert_eq!(declined.text(), "you did not approve the transaction");
        // It travels as one text, and is read back the same on the other side.
        assert_eq!(Error::new(declined.to_string()).kind(), kind::DECLINED);
        // A module's own failure has no kind: its sentence is all there is,
        // also when it has a colon in it.
        let own = Error::new("bob: not an account");
        assert_eq!(
            (own.kind(), own.text()),
            (kind::PLUGIN, "bob: not an account")
        );
        // No reply: nothing is known of what became of it.
        assert_eq!(Error::timeout().kind(), kind::UNKNOWN_OUTCOME);
        // The chain's refusal: the service's own sentence, with no service named before it.
        let chain = Error::new("chain: insufficient balance");
        assert_eq!(
            (chain.kind(), chain.text()),
            (kind::CHAIN, "insufficient balance")
        );
    }

    #[test]
    fn nobody_to_ask_is_told_by_one_word_and_is_nothing_else() {
        // The form on the wire is held here, literally: built modules read it.
        assert_eq!(NO_TERMINAL, "no-terminal");
        assert_eq!(
            no_terminal("nobody is here to be asked: Really?"),
            "needs-user: no-terminal: nobody is here to be asked: Really?"
        );
        let nobody = Error::new(no_terminal("nobody is here to be asked: Really?"));
        assert!(nobody.is_no_terminal());
        assert_eq!(
            (nobody.kind(), nobody.text()),
            (
                kind::NEEDS_USER,
                "no-terminal: nobody is here to be asked: Really?"
            )
        );
        assert!(nobody.needed().is_none(), "it names no app's view");
        // The user's no, a decision that waits in an app's view, the host's
        // other failures and a module's own sentence are not it, whatever
        // words they have in them.
        for other in [
            Error::of(kind::DECLINED, "you did not approve the transaction"),
            Error::of(kind::DECLINED, "no-terminal: said by nobody"),
            Error::needs_user("tokens", "tokens-17", "decide in the wallet"),
            Error::needs_user(
                "tokens",
                "tokens-17",
                "no-terminal: a sentence of the plugin's",
            ),
            Error::of(kind::NEEDS_USER, "no-terminal"),
            Error::of(kind::NEEDS_USER, "no-terminals: here"),
            Error::of(kind::HOST, "no-terminal: the key is locked"),
            Error::new("no-terminal: a module's own sentence"),
            Error::timeout(),
        ] {
            assert!(!other.is_no_terminal(), "{other}");
        }
        assert!(
            Error::needs_user("tokens", "tokens-17", "decide in the wallet")
                .needed()
                .is_some()
        );
    }
}
