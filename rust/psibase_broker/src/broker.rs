//! The broker: carries every message between views, client plugins and the
//! host's services, and enforces who may talk to whom.
//!
//! This is the policy, with no I/O in it: modules are behind [`ModuleIo`]
//! and the host's services are calls handed to whoever drives the broker
//! ([`Broker::pump`] returns them; [`Broker::host_reply`] answers them). It
//! is what a browser's supervisor would implement the same way.
//!
//! The rules:
//! - **One user per broker.** Every instance is told the same user at its
//!   start; there is no way to tell one anything else later.
//! - **`login` first.** An instance's first message is
//!   `login(user, service, chain)`, once.
//! - **`from` is the broker's.** Whatever a module writes there is replaced.
//! - **A view talks only to its own app's plugin** (and to the screen).
//! - **Instances and requests.** Every request gets a number of the
//!   broker's; a reply is delivered only while that request is open and its
//!   requester is the same instance that asked. A reply that comes after a
//!   timeout, or for an instance that has ended, is dropped.
//! - **Origin.** Each request records the app whose view started the chain
//!   it belongs to; the callee is told.
//! - **Timeouts.** A request between modules that is not answered in time
//!   is answered by the broker with a failure.
//! - **A plugin names actions of its own service only.** An action a plugin
//!   adds to a transaction has a method and arguments; the service is the
//!   plugin's, written by the broker.
//! - **One transaction across plugins.** A plugin opens a transaction and
//!   asks another app's plugin, which adds actions of its own service.
//!   Which transaction a plugin joins is decided by the chain of requests
//!   (`tx_callers`): the nearest one open above the request it is serving.
//!   No handle passes between plugins and none reads what another added.
//!   Only a plugin that is serving a request that descends from the
//!   opener's can add; only the opener submits; the transaction ends with
//!   the request the opener was serving.
//! - **Only the broker talks to the vault.** No plugin and no view can
//!   address it (a message to `vault` is refused). What reaches it is the
//!   digest of a transaction the broker handed its host to sign
//!   ([`Broker::sign`]), once for each.
//! - **A decision about an app's data is shown by that app's own view.** A
//!   plugin asks to have its own app's view presented (`present`; never
//!   another app's, never by a view), and answers its caller `needs-user`
//!   at once. The broker tells the host who asked (the sender and the
//!   origin it stamped), holds the caller's request, and when the plugin
//!   says the decision is made (`dismiss`) delivers the original call to
//!   it once more: its answer then is the caller's answer. A presentation
//!   the host could not show ends with nothing delivered again
//!   ([`Broker::presentation_undecided`]): the plugin's `needs-user` is
//!   the caller's answer. A host that shows a view only to the user who
//!   is in its app ([`Broker::set_presents_own_only`]: a browser) is never
//!   given a presentation for a chain another app's view started, and
//!   nothing is held for one.
//! - **When the user is asked.** Not for a transaction the signed-in user's
//!   own view started at its own app's plugin with actions of that app's
//!   service only: being signed in is the approval. For everything that
//!   crosses apps the driver is told to ask ([`HostCall::confirm`]), unless
//!   the plugin whose service's actions they all are says the user allowed
//!   it beforehand (`submit_under`: a standing permission that plugin keeps),
//!   or it is a shared transaction, started by the opener's own app's view,
//!   in which EVERY action that is not the opener's own was added by its
//!   own service's plugin WITH ITS WORD that the user allowed it
//!   (`tx_add_allowed`: gofractally/psibase#2463). The word is said per
//!   action, by the plugin that built it, and by nobody for it: an action
//!   added without it is asked about as before. ONE KIND IS REFUSED AND
//!   NOT ASKED ABOUT: what would be asked about and holds an action of an
//!   account-control service ([`guarded`]). Such an action is approved in
//!   a page of its owning app, and a host's question about a whole
//!   transaction is not that approval.
//! - **What the host is told of a transaction, for its own check.** The
//!   broker decides whether the user is asked; a host that reaches a key
//!   checks once more, from what it is about to sign, and for that it is
//!   told two things beside `confirm`: [`HostCall::under`], the service
//!   whose plugin said its standing permission covers the transaction
//!   (when that is why nobody is asked), and [`HostCall::fuel`], how many
//!   LEADING actions the broker itself obtained from the fuel app's
//!   plugin. A plugin can set neither. All of it reaches a host in ONE
//!   PACKED RECORD, the same bytes on every host ([`SubmitCall`], the
//!   body of the host call `submit`), and a transaction's result comes
//!   back by one door ([`Broker::host_applied`]: one packed `Applied`).
//! - **A standing permission is its plugin's, and nobody else's.** The
//!   plugin that keeps one decides, each time, whether it covers what is
//!   asked, from its own saved rows (which it reads and writes through the
//!   host's tables). Neither the broker nor any host keeps a record of a
//!   permission, and there is no host call that tells one of a grant: what
//!   the broker says is WHOSE plugin built which action and said so
//!   (`under`, `joined`), and a host signs on that plugin's word.

use anyhow::Result;
use psibase_client_plugin::envelope::{
    self, Envelope, CANCEL, ERROR, HELD, HOST, LOGIN, NEXT, OK, VAULT, VIEWS,
};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{app_key, Allowed, AppKey, Applied, Evidence, MAX_APP_LABELS};
use psibase_client_plugin::live::MAX_ITEM_BYTES;
use psibase_client_plugin::names::{AccountNumber, MethodNumber};
use psibase_client_plugin::{failure, kind, CONTRACT, CONTRACT_STREAMS};
use psio::{JsonText, PsszPack, PsszUnpack};
use std::collections::{HashMap, VecDeque};

/// How long a module may take to answer another.
pub const REQUEST_TIMEOUT_MS: u64 = 120_000;

/// The most actions of one transaction: the plugin library's figure,
/// stated there once.
pub use psibase_client_plugin::host::MAX_ACTIONS;

/// How long the fuel app's plugin has to say what it adds to a transaction
/// before the transaction goes on without it.
pub const FUEL_TIMEOUT_MS: u64 = 8_000;

/// What the broker asks the fuel app's plugin before a transaction is
/// handed out to be signed: `top_up()`. The broker has a transaction of its
/// own open for that request, which the plugin (and the plugins it calls
/// for it) is asked into (`tx_callers`) and may add to.
pub const TOP_UP: &str = "top_up";

/// The host service the broker hands the driver for a transaction: its
/// body is a packed [`SubmitCall`], and it is answered by
/// [`Broker::host_applied`] (or failed by [`Broker::host_fail`]).
pub const SUBMIT: &str = "submit";

/// Why an `ok` or a `next` for a transaction is refused
/// ([`Broker::host_reply`]): said to the plugin that submitted, and by a
/// host's edge to the host.
pub const SUBMIT_BY_APPLIED: &str =
    "a transaction is answered by one packed Applied (host_applied), not as another host call is";

/// Why a packed `Applied` for a host call that is no transaction is refused
/// ([`Broker::host_applied`]).
const APPLIED_FOR_SUBMIT: &str =
    "only a transaction is answered by a packed Applied (host_applied): this host call is not one";

/// An action of a transaction, with the service the broker wrote: the app
/// of the plugin that added it. BOTH ARE NUMBERS, the 8 bytes the chain
/// reads each by: the service's is the adding plugin's app's, kept since
/// that plugin was added, and the method's is the plugin's own. No name is
/// turned on the way to a signature. (It has no JSON form: a host reads it
/// packed, in a [`SubmitCall`].)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct TxAction {
    pub service: AccountNumber,
    pub method: MethodNumber,
    pub data: Vec<u8>,
}

/// A service whose plugin added actions to another app's transaction and
/// said the user allowed them ([`HostCall::joined`], [`SubmitCall::joined`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Joined {
    pub service: AccountNumber,
    /// How, as the plugin sent it and the library numbers it
    /// (`psibase_client_plugin::host::Allowed`): 1 once, 2 standing;
    /// standing if any of the service's actions was allowed that way. The
    /// broker writes no other value, and whoever reads one refuses it
    /// ([`guarded_refusal`]).
    pub how: u8,
}

/// One transaction for the driver to sign and push, as the signed-in user.
/// A host is handed it inside a [`SubmitCall`]. (It has no JSON form.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Submit {
    pub actions: Vec<TxAction>,
    /// Evidence the transaction carries (a trailing optional, added
    /// later): for each piece a claim after the signer's own and, at the
    /// same place among the proofs, its proof, in this order. The bytes
    /// are the plugin's; the host interprets none of them and they have
    /// no part in which keys sign. The broker let each verify service
    /// through ([`Broker::set_allowed_verifiers`]) and checked the bounds;
    /// the host checks the bounds once more before it signs.
    pub evidence: Option<Vec<Evidence>>,
    /// For each piece of `evidence`, the app whose plugin attached it, by
    /// its number (a trailing optional, added later; as long as
    /// `evidence`): the plugin's own app for `submit_with`, the attaching
    /// plugin's for `tx_prove`. The broker's word, as an action's service
    /// is: a plugin cannot say whose a piece is. The broker let each verify
    /// service through against THAT app's list; a host that checks again
    /// asks for that app's.
    pub evidence_by: Option<Vec<AccountNumber>>,
    /// The positions in `actions` (what leads for fuel is counted) of the
    /// actions the SUBMITTING plugin itself added, in the order it added
    /// them (a trailing optional, added later; gofractally/psibase#3303).
    /// For `submit`, `submit_under` and `submit_with`: every action after
    /// the fuel. For `tx_submit`: the opener's own adds, those of a service
    /// it is the front of included; never an action another plugin added
    /// to the transaction, with or without its word that the user allowed
    /// it, and never one added for fuel. The broker's word, by its record
    /// of which module sent each `tx_add`: it is not read off an action's
    /// service, and no plugin can say it.
    ///
    /// It is what a host goes by when it hands the submitting plugin what
    /// its own actions answered (`Applied::answers`): the answer of the
    /// action at each of these positions, and of no other. `None`: a
    /// broker that does not say; a host given `None` hands on no answers.
    pub own: Option<Vec<u32>>,
}

/// WHAT A HOST IS HANDED FOR A TRANSACTION: the body of the host call
/// [`SUBMIT`], packed, the same bytes for every host. It is made in one
/// place (`Broker::submit_call`), when the transaction is handed out, and a
/// host decides a transaction by this record and by nothing else: every
/// account in it is a NUMBER the broker kept, no name is turned, and no
/// member is a plugin's to set but the bytes of its own actions, its own
/// evidence and the words of `permission`.
///
/// `permission` and `under` are trailing optionals, in this order: a plain
/// send writes neither, and a `submit_under` that crosses nothing writes
/// the words alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct SubmitCall {
    /// The app whose module asked the host: for a transaction always the
    /// submitting plugin's own, so it is `app`'s number.
    pub from: AccountNumber,
    /// The app whose plugin submitted.
    pub app: AccountNumber,
    /// The app whose view started the chain of requests the transaction
    /// belongs to ([`HostCall::origin`]); the plugin's own app where no
    /// view did.
    pub origin: AccountNumber,
    /// The view's request at the root of that chain ([`HostCall::root`]);
    /// 0: none. The broker's counter: a reader compares it as a whole
    /// number of 64 bits, and never as a number of less.
    pub root: u64,
    /// How many of `submit.actions` lead, added for fuel ([`HostCall::fuel`]).
    pub fuel: u32,
    /// The submitting plugin's own app's view asked it for the transaction,
    /// directly ([`HostCall::asker`] is [`Asker::OwnView`]).
    pub own_view: bool,
    /// The user is asked before it is signed ([`HostCall::confirm`]).
    pub confirm: bool,
    /// The services whose plugins added actions with their word that the
    /// user allowed them, when that is why the user is not asked
    /// ([`HostCall::joined`]). Always there; empty: nobody joined.
    pub joined: Vec<Joined>,
    /// The transaction.
    pub submit: Submit,
    /// The words of a `submit_under` ([`Broker::permission_of`]): the
    /// plugin's text, for a person's eyes and for a log. None for every
    /// other transaction. Nothing is decided by them.
    pub permission: Option<String>,
    /// The service whose plugin submitted under a standing permission it
    /// keeps, when that is why the user is not asked ([`HostCall::under`]).
    /// There only where `permission` is.
    pub under: Option<AccountNumber>,
}

/// A host's answer to [`VERIFIERS`], packed ([`Broker::verifiers_said`]):
/// which verify services an app's plugin may name in evidence. A record of
/// one optional member, so that "could not be read" and "none" are two
/// answers: `list` is None where the host could not read it, and an empty
/// list where the app has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack)]
pub struct Verifiers {
    pub list: Option<Vec<AccountNumber>>,
}

/// A PACKED RECORD A HOST GIVES THE BROKER IS READ STRICTLY: it reads as a
/// `T`, and the `T` it reads as packs again to the very same bytes. So
/// each answer has one form: bytes that are another record's, or that say
/// the same value in another form, are nobody's answer. The words say why.
pub(crate) fn strict<T>(bytes: &[u8]) -> std::result::Result<T, String>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    let read: T = psio::from_pssz(bytes).map_err(|why| why.to_string())?;
    if psio::to_pssz(&read) != bytes {
        return Err("the bytes are not the ones this record packs to".to_string());
    }
    Ok(read)
}

/// The words a module is failed with when its host answered a host call
/// with what is no result of it.
pub(crate) fn not_a_result(why: &str) -> String {
    format!("the host answered what is not a result: {why}")
}

/// The host call (a notification) by which the broker asks a host that
/// said it answers ([`Broker::set_host_lists_verifiers`]) which verify
/// services an app's plugin may name in evidence: its body is the packed
/// name of the app. The host answers with [`Broker::verifiers_said`] (a
/// packed [`Verifiers`]) or, where it holds the list as numbers already,
/// with [`Broker::set_allowed_verifiers`]; the transaction that needed it
/// waits.
pub const VERIFIERS: &str = "verifiers";

/// How long a request waits for the user's decision in another app's view.
pub const PRESENTATION_TIMEOUT_MS: u64 = 30 * 60_000;

/// The host service the broker hands the driver to bring an app's view to
/// the front for a decision: its body is a packed [`Presentation`].
pub const PRESENT: &str = "present";
/// The host call (a notification) that says a call handed out before is no
/// longer wanted: its `id` is that call's. A subscription is ended by it.
pub const CANCELLED: &str = "cancelled";
pub const DISMISS: &str = "dismiss";

/// Why a request or a notification whose envelope lends accounts
/// (`Envelope::lends`) is refused: the rule the member stands for is not
/// carried here. An envelope that has it is delivered to nobody; read and
/// passed by, the list would drop unseen and the plugin asked would act
/// without what the asker meant to lend.
pub const LENDS_NOT_BUILT: &str =
    "a request that lends accounts is refused: this client does not carry what is lent";

/// The call by which a client asks the plugin of a sign-in service its
/// last say over a transaction (the plugin library's `signin`). The
/// client alone asks it: a module's request or notification by this name
/// is delivered to nobody, whoever it is for.
pub const LAST_SAY: &str = "last_say";
/// Why a module's [`LAST_SAY`] is refused.
pub const LAST_SAY_IS_THE_CLIENTS: &str =
    "last_say: only the client asks a sign-in service its last say, and this client does not ask it";

/// THE HOST CALL BY WHICH AN APP'S PLUGIN HAS STORED ACTIONS SHOWN, each
/// by the app it belongs to (the plugin library's `host::show`). The
/// broker takes it ([`Broker::show_call`]) and hands its host the call
/// with a body of its own making: one packed [`crate::show::Show`]. The
/// host answers by ONE DOOR, [`Broker::show_taken`], or refuses
/// ([`Broker::host_fail`]).
pub const SHOW: &str = "show";
/// THE HOST CALL BY WHICH THE OWNING APP'S PLUGIN ASKS WHICH STORED ACTION
/// IT IS TO SHOW (the plugin library's `host::shown`). The broker answers
/// it itself, from the ticket of the call it is asked in
/// ([`Broker::request_as_for_ticket`], [`Broker::shown_call`]); no host is
/// handed it.
pub const SHOWN: &str = "shown";
/// The name of what a client asks its host before it asks a sign-in
/// service its last say: who signs for an account. No module asks it: one
/// that does is answered what a host without the call answers
/// (`Error::unknown_method`), and no host is handed it.
pub const WHO_SIGNS: &str = "who_signs";

/// Why a call that shows a stored action is not entered: said for a
/// number that is no open ticket and for another app's ticket alike.
const NO_STORED_ACTION_HERE: &str = "show: no stored action is shown to this app under this call";
/// Why `shown` is not answered.
const SHOWN_IN_ITS_CALL: &str =
    "shown: a stored action is answered to the app it belongs to, in the call that shows it";

/// Why a `show` is not taken from the module that made it.
const SHOW_FOR_OWN_PAGE: &str = "show: stored actions are shown for a call the app's own page made";
/// Why a show over [`crate::show::MAX_OPEN_TICKETS`] is refused. (The
/// words say the figure a second time; a test holds the two together:
/// tests/show.rs.)
const SHOW_AT_MOST: &str = "show: at most 64 stored actions are shown at once";
/// Why a show over [`crate::show::MAX_OPEN_TICKETS_OF_ONE_APP`] is refused:
/// the twin of [`SHOW_AT_MOST`], and said before it where both apply,
/// since it says what the app itself can mend. (A test holds its figure to
/// the constant too: tests/show.rs.)
const SHOW_AT_MOST_OF_ONE_APP: &str =
    "show: at most 32 stored actions of one app's shows are shown at once";
/// Why an `ok` or a `next` for a show that was handed out is refused
/// ([`Broker::host_reply`]): the twin of [`SUBMIT_BY_APPLIED`].
pub const SHOW_BY_TAKEN: &str =
    "a show is answered by where it was taken (show_taken), not as another host call is";
/// What a host is told of a taking that did not stand
/// ([`Broker::show_taken`] answered false): one sentence, whatever the
/// number it said was.
pub const SHOW_NOT_TAKEN: &str =
    "no show is handed out under this number: nothing was taken, and no ticket is open";
/// Why one more call that would wait for a plugin the host was asked to
/// add is refused ([`MAX_LOAD_WAITS`]).
const TOO_MANY_LOAD_WAITS: &str = "too many calls wait for a client plugin to be loaded";

/// The host call (a notification) by which a broker that cannot load a
/// plugin itself ([`Broker::set_host_loads`]) asks its host to add the fuel
/// app's client plugin, and the plugins that one calls, before a
/// transaction that waits for it goes on: its body is the packed name of
/// the fuel app. The host answers with [`Broker::fuel_loaded`].
pub const LOAD_FUEL: &str = "load_fuel";
/// The host call (a notification from the broker itself, with an empty
/// body) by which the broker asks a host that said it answers
/// ([`Broker::set_host_says_who_bills`]) WHICH APP KEEPS A PAYER'S FUEL UP
/// ON THIS NETWORK: the network's billing service, which the chain names
/// and no plugin does. Asked when a transaction first comes to the fuel
/// step with nobody named; that transaction, and any that follow it
/// meanwhile, wait for the answer, [`FUEL_TIMEOUT_MS`] at most. The host
/// answers with [`Broker::who_bills_said`] (an app, or nobody), or with
/// [`Broker::who_bills_not_said`] where it could not be read.
pub const WHO_BILLS: &str = "who_bills";
/// The host call, a notification from the broker itself, that asks a host
/// which adds plugins in its own time ([`Broker::set_host_loads_plugins`])
/// to add the client plugin of the app a module ADDRESSED and that is not
/// started: its body is that app's name. The host answers with
/// [`Broker::plugin_loaded`]; the calls to that app wait until then.
pub const LOAD_PLUGIN: &str = "load_plugin";
/// How many calls may wait, in all, for plugins the host was asked to add.
/// One more is refused: a module cannot have the broker keep without end
/// what it sends to names that are being looked for.
pub const MAX_LOAD_WAITS: usize = 64;
/// THE MOST MESSAGES OF A KIND A MODULE IS HANDED IN ONE PASS. A pass is
/// one call of [`Broker::pump`]: the messages modules send each other
/// until every module waits for the client. The broker keeps TWO COUNTS an
/// address (an app's plugin and its view each have their own), each from
/// nothing at each pass, each with this one figure:
///   - BEGUN: what others begin for it, a request or a notification;
///   - ANSWERED: what answers a call of its own, an envelope with
///     `in_reply_to` (an answer, a failure, an item of a stream, the
///     host's `held`).
/// What the host hands a module between two passes is in neither. One more
/// than the figure of either is not delivered:
///   - past BEGUN, THE MODULE THE MESSAGE WAS FOR IS NOT ENDED: a REQUEST
///     is refused to its sender in words, and a NOTIFICATION is not
///     delivered, which the log says with both addresses. Only a module
///     that sent the notification to itself is ended: that is its own
///     doing. The module goes on and is still handed the answers to its
///     own calls. One thing it has open fails then: a request that waited
///     for a person's decision is handed to the plugin once more when the
///     plugin says the decision is made ([`Broker::end_presentation`]);
///     that delivery is of BEGUN, and past the figure the request is
///     failed to its requester in the words of a refused request;
///   - past ANSWERED, the module is ended, as a failed delivery ends it.
///     The refusal a sender is handed is an answer to its own call, and is
///     counted as one.
/// WHAT FILLS ANSWERED: every answer the module is handed in the pass,
/// whatever its call was made for and however many answers one call has.
/// So other modules can fill it, and have the module ended, in three ways:
///   - BY THE REQUESTS THEY SEND IT, where the module makes calls to serve
///     a request. A call that counts is one to another module, or a host
///     call the broker answers itself inside the pass: one it refuses,
///     `dismiss`, and a transaction's calls but for those that wait for a
///     host (the ones that submit it, and `tx_prove` while the host has
///     not said which verify services are the app's). What a host answers
///     comes between passes and is in neither count. A module that makes
///     at most one such call for each request it serves, each answered
///     once, and has no other call answered in that pass, is not ended by
///     the requests it is sent: at most the figure of requests are handed
///     on, and they draw at most the figure of answers. A module that
///     makes k such calls for each request it serves can be ended by a
///     sender of more than the figure / k requests in one pass, where the
///     answers come in that pass;
///   - BY THE ITEMS OF A STREAM: each item is an answer, so a module whose
///     one call is answered with more than the figure of items in one pass
///     is ended by the module it asked;
///   - BY `held`: it is said once for each time a request comes to wait
///     for a person's decision, to the requester of that request and to
///     the requester of each request above it that is not held already
///     (`hold`). A callee's `present`, its `needs-user` refusal and its
///     `dismiss` are all handled inside the pass, so one call can be
///     answered `held` and then its answer in one pass, two of the count:
///     a module that makes one call for each request it serves can so be
///     ended by a sender of more than half the figure of requests in one
///     pass, where its callee holds each. And a request above is said
///     `held` anew for each request below it that comes to wait after its
///     last hold ended.
/// A module that was ended so is not started again in that pass, and none
/// is started at an address whose BEGUN is at the figure: its login could
/// not be handed. So a pass ends whatever modules send each other. A
/// module need not be built on the library, so the broker's check is the
/// check.
pub const MAX_IN_A_PASS: u32 = 4096;

/// What the broker counts while a pass runs, by address
/// ([`MAX_IN_A_PASS`]).
#[derive(Default)]
struct Pass {
    /// What others began for the address: requests and notifications.
    begun: HashMap<String, u32>,
    /// What answered the address's own calls: envelopes with
    /// `in_reply_to`.
    answered: HashMap<String, u32>,
    /// The addresses whose module was ended for this pass.
    stopped: std::collections::HashSet<String>,
}

/// What the sender of a request for `to` is told where `to` had its most
/// of what others begin for it in this pass, or was ended for the pass
/// ([`MAX_IN_A_PASS`]).
fn no_more_requests(to: &str) -> String {
    failure(
        kind::HOST,
        format!("{to} takes no more requests in this pass: {MAX_IN_A_PASS} messages were for it"),
    )
}

/// The log's line for a notification of `from`'s that was not delivered:
/// `to` had its most of what others begin for it in this pass, or was
/// ended for the pass ([`MAX_IN_A_PASS`]).
fn not_delivered(from: &str, to: &str) -> String {
    format!("{from} to {to}: not delivered: {MAX_IN_A_PASS} messages were for {to} in this pass")
}

/// An app's view to bring to the front, and on whose account. Everything
/// but `route` and `request` is the broker's word, not the plugin's.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
pub struct Presentation {
    /// The app whose view is presented: the plugin that asked for it.
    pub app: String,
    pub route: String,
    pub request: String,
    /// The app whose plugin's call needs the decision.
    pub asker: String,
    /// The app whose view started the chain that call belongs to.
    pub origin: String,
}

/// What the host is to have the vault do: sign this digest with the
/// signed-in user's key. Only [`Broker::sign`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultCall {
    /// The transaction (the host call's id) it is the signature of.
    pub submit: u64,
    pub user: String,
    /// SHA-256 of the packed transaction: 32 bytes.
    pub digest: Vec<u8>,
}

/// The host services by which a plugin has its user's key IN ITS OWN APP
/// used (`psibase_client_plugin::host::app_decap`, `app_sign`).
pub const APP_DECAP: &str = "app_decap";
pub const APP_SIGN: &str = "app_sign";
/// And by which it is told its user's public keys in its own app
/// (`psibase_client_plugin::host::app_pub`, `app_xpub`).
pub const APP_PUB: &str = "app_pub";
pub const APP_XPUB: &str = "app_xpub";
/// And by which it has its user's ONE key in its own app published with
/// the user's next transaction (`psibase_client_plugin::host::app_publish`).
pub const APP_PUBLISH: &str = "app_publish";
/// And by which an app's module has ITS OWN APP'S DATA of the user sealed
/// and opened by the user's vault (`psibase_client_plugin::host::app_seal`,
/// `app_open`). No key is ever answered.
pub const APP_SEAL: &str = "app_seal";
pub const APP_OPEN: &str = "app_open";
pub const SEALED_RUN: &str = "sealed_run";
pub const SEALED_RUN_SHARED: &str = "sealed_run_shared";
/// THE DOCK'S APP: the one app whose data the host's OWN SHELL may have
/// sealed and opened ([`AppSealCall::of_the_shell`]), as the dock in a
/// browser asks as itself and as no other app
/// (packages/user/Supervisor/DOCK-APPS.md, "An app's settings").
pub const DOCK_APP: &str = "home";
/// THE ASK (`psibase_client_plugin::host::key_ask`, `key_answer`,
/// `key_answer_open`): the key directory's plugin's alone.
pub const KEY_ASK: &str = "key_ask";
pub const KEY_ANSWER: &str = "key_answer";
pub const KEY_ANSWER_OPEN: &str = "key_answer_open";
/// The key directory: the one app whose plugin has the vault make, answer
/// and open an ask.
pub const KEY_DIRECTORY: &str = "key-roots";

/// What the host is to have the vault do with the signed-in user's key in
/// ONE APP: open boxes sealed to it, or sign digests under it. Only
/// [`Broker::app_keys`] makes one. `app` is the app of the plugin that
/// asked, by the broker's own record of whose module sent the request: no
/// argument of the request is an app or an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppKeyCall {
    /// The host call it is the answer to.
    pub call: u64,
    pub user: String,
    pub app: String,
    /// `app_sign`; false: `app_decap`, or (see `public`) a public key.
    pub sign: bool,
    /// `app_pub` or `app_xpub`: the vault is to answer the PUBLIC key of
    /// `key` (a plain key, 33 bytes; an extended key, 65) and use nothing.
    /// There are then no items and no expected key.
    pub public: bool,
    /// Which of the user's keys in the app: for `app_decap` the key the
    /// boxes were sealed to; for a public key, the key. For `app_sign`:
    /// `AppKey::root()` (what signs is not chosen by the plugin).
    pub key: AppKey,
    /// The user's public key in the app as the plugin derived it from the
    /// chain (33 bytes), or empty.
    pub expected: Vec<u8>,
    /// Each item's one-time key (33 bytes) or digest (32), and its context.
    pub items: Vec<(Vec<u8>, Vec<u8>)>,
}

/// What the host is to have the vault seal or open for the signed-in
/// user in ONE APP. NOBODY OUTSIDE THIS CRATE MAKES ONE (`made` is
/// private): there is [`Broker::app_seals`], for a call the broker
/// handed out, where `app` is the broker's own record of whose module
/// asked; and [`AppSealCall::of_the_shell`], for the host's own shell,
/// which is given [`DOCK_APP`] and no other. A vault is asked with one
/// of these and with nothing else, so no module and no screen can name
/// another app's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSealCall {
    /// The host call it is the answer to (0: the shell's own).
    pub call: u64,
    pub user: String,
    pub app: String,
    /// `app_open`; false: `app_seal`.
    pub open: bool,
    /// The app's own name of the data.
    pub name: String,
    /// What to seal, or what was sealed.
    pub data: Vec<u8>,
    made: (),
}

impl AppSealCall {
    /// FOR THE HOST'S OWN SHELL (in a terminal: the cli supervisor's
    /// Settings, which is the dock's settings there): the dock's own
    /// data of `user`, and no other app's. `as_app` is what the shell
    /// says it asks as; anything but [`DOCK_APP`] is refused.
    pub fn of_the_shell(
        user: &str,
        as_app: &str,
        open: bool,
        name: &str,
        data: Vec<u8>,
    ) -> std::result::Result<AppSealCall, String> {
        if as_app != DOCK_APP {
            return Err(failure(
                kind::HOST,
                format!("the shell has the data of `{DOCK_APP}` sealed and opened, and no other app's: not `{as_app}`'s"),
            ));
        }
        if user.is_empty() {
            return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
        }
        if let Some(fault) = psibase_client_plugin::host::seal_fault(open, name, data.len()) {
            return Err(failure(kind::HOST, fault));
        }
        Ok(AppSealCall {
            call: 0,
            user: user.to_string(),
            app: as_app.to_string(),
            open,
            name: name.to_string(),
            data,
            made: (),
        })
    }
}

/// A transaction that is open: actions are being added.
struct Tx {
    opener: String,
    opener_instance: u64,
    /// The request the opener was serving when it opened it: the
    /// transaction ends with it. None: opened by a task of the plugin's own.
    request: Option<u64>,
    /// For whom its opener asked when it opened it ([`HostCall::asker`] of `tx_open`).
    asker: Asker,
    actions: Vec<TxAction>,
    /// For each action, how its plugin said the user allowed it
    /// (`tx_add_allowed`); None: it did not say. As long as `actions`.
    allowed: Vec<Option<Allowed>>,
    /// What was attached with `tx_prove`: the app whose plugin attached it
    /// (its number), and the piece.
    evidence: Vec<(AccountNumber, Evidence)>,
    /// For each action, whether THE OPENER'S OWN MODULE added it (`tx_add`
    /// sent by the opener): what [`Submit::own`] is made from. False for
    /// an action another plugin added, whatever service it is stamped
    /// with. As long as `actions`.
    by_opener: Vec<bool>,
}

/// A transaction that waits for the fuel app's plugin: what it was, and
/// the handle the plugin adds to.
struct FuelWait {
    call: HostCall,
    actions: Vec<TxAction>,
    /// The positions in `actions` of the submitting plugin's own adds
    /// ([`Submit::own`]), before anything leads them for fuel.
    own: Vec<u32>,
    confirm: bool,
    handle: u64,
    evidence: Vec<Evidence>,
}

/// How the fuel app's plugin answered `top_up`.
#[derive(Clone, Copy, PartialEq)]
enum TopUp {
    Answered,
    /// It failed, trapped or was late: it stays the fuel app.
    Failed,
    /// It has no such method: it is no fuel app's plugin.
    NoSuchMethod,
}

/// Whether a failure's body is a plugin's word that it has no `top_up`,
/// in the one form the library gives it
/// ([`psibase_client_plugin::Error::unknown_method`]) and for THAT
/// method: a plugin whose `top_up` called a method another plugin does
/// not have failed, and has one.
fn has_no_top_up(body: &[u8]) -> bool {
    psio::from_pssz::<String>(body).map_or(false, |why| {
        why == psibase_client_plugin::Error::unknown_method(TOP_UP).message()
    })
}

/// A call to an app whose plugin the host was asked to add
/// ([`LOAD_PLUGIN`]): who sent it and what, as it came, the request the
/// sender was serving when it sent it, if any, and what the call is held
/// to, as it was when it was sent ([`Entry`]).
struct LoadWait {
    app: String,
    sender: String,
    envelope: Envelope,
    serving: Option<u64>,
    held_to: Entry,
    deadline: u64,
}

/// A CHAIN ONLY READS: why, and the ticket of the stored action it shows
/// where it is a call that shows one. Said of a view's request when it is
/// entered ([`Broker::request_as_reads`],
/// [`Broker::request_as_for_ticket`]). EVERY RECORD MADE IN THAT CHAIN
/// CARRIES IT BY VALUE from when the record is made ([`Pending::reads`]),
/// and so does every entry made for one ([`Entry`]): nothing is looked up
/// from a request further up, which may be over.
#[derive(Debug, Clone, Copy)]
struct Reads {
    mark: crate::show::OnlyReads,
    ticket: Option<u64>,
}

/// WHAT THE BROKER ENTERED A MODULE FOR: one entry is one delivery, and
/// each envelope the module sends in it is kept with this. So what a call
/// is held to is the broker's own record wherever the module names no
/// open request of its own.
///
/// An entry made for a request, and for the one answer or the refusal of
/// a call, carries what that request or call is held to. One made for no
/// request carries nothing: a notification, an item of a stream, the
/// first message. A view's request comes from outside every module: it
/// is routed with an entry that says what its chain is held to where the
/// host said so with the request.
#[derive(Debug, Clone, Copy, Default)]
struct Entry {
    /// What an envelope sent in the entry is held to, BY VALUE, AS IT WAS
    /// WHEN THE ENTRY WAS MADE (None: nothing), whenever the envelope is
    /// routed. A module may answer the request first and send more in the
    /// same entry (the plugin library runs a task of the module's own
    /// after the reply): the request and its record are over when the
    /// rest is routed, and the rest is held to this all the same.
    reads: Option<Reads>,
}

/// A loaded module: one envelope in, the envelopes it sent out.
pub trait ModuleIo {
    fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>>;
    /// The contract the module says it was built for (its export
    /// `contract`). Asked once, when the module is added.
    fn contract(&self) -> u32 {
        CONTRACT
    }
    /// Whether the module has the method `name`, by its own schema. Asked
    /// where a rule turns on what a module can be asked: whether an app's
    /// plugin says what a stored action is (`show`). A host that does not
    /// answer it has no module that does: the default is no.
    fn has_method(&self, _name: &str) -> bool {
        false
    }
}

/// A `show` that waits for the plugins of the apps its stored actions
/// belong to, which the host was asked to add ([`LOAD_PLUGIN`]): the call
/// as it came, less its body; what it holds, unpacked; and the apps the
/// host has not said of yet.
struct ShowWait {
    call: HostCall,
    stored: Vec<psibase_client_plugin::host::Stored>,
    apps: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plugin,
    View,
}

struct Member {
    app: String,
    /// The app's NUMBER, made from its name once, when the module is added
    /// ([`Broker::add_plugin`], [`Broker::add_view`]): what an action is
    /// stamped with and what every rule of a send compares. A send turns
    /// no name.
    number: AccountNumber,
    kind: Kind,
    instance: u64,
    module: Box<dyn ModuleIo>,
    /// The contract it declared ([`ModuleIo::contract`]). More than one
    /// answer to a request is carried only from a module of
    /// [`CONTRACT_STREAMS`] and only to one, and only such a module is told
    /// that a request it serves was withdrawn.
    contract: u32,
    /// Stopped (it trapped): nothing more is delivered to this start of it.
    dead: bool,
}

/// An open request.
#[derive(Debug, Clone)]
struct Pending {
    /// Who asked: a member's address, or an outside caller's.
    requester: String,
    requester_instance: u64,
    /// The number the requester gave it.
    local: u64,
    /// Who is to answer.
    callee: String,
    origin: String,
    /// 0: no limit (the host answers in its own time).
    deadline: u64,
    /// The request the requester was serving when it made this one.
    parent: Option<u64>,
    /// WHAT THIS REQUEST IS HELD TO, BY VALUE, FROM WHEN ITS RECORD IS
    /// MADE (None: nothing): that its chain only reads, why, and its
    /// ticket where it shows a stored action
    /// ([`Broker::request_as_reads`]). A view's request has it from the
    /// host's word. Every other one takes what the envelope that made it
    /// was held to when it was routed: what the record of the request its
    /// sender named says, where that is an open request of the sender's
    /// own, otherwise what the entry it was sent in carries ([`Entry`]).
    /// So a request a read caused stays a read for as long as it is open,
    /// also after the view's request above it is over. WHO ASKED is
    /// `parent` alone: this decides only which rule the request, and what
    /// is sent at its one answer, is held to.
    reads: Option<Reads>,
    /// A request to a plugin as it was delivered (method and arguments),
    /// kept so that it can be delivered once more after a decision.
    call: Option<(String, Vec<u8>)>,
    /// It waits for the decision of this presentation of its callee's.
    parked: Option<String>,
    /// The callee's `needs-user` refusal it was parked with, as it was
    /// sent: what its requester is answered with if the presentation ends
    /// without having been shown ([`Broker::presentation_undecided`]).
    refusal: Option<Vec<u8>>,
    /// It, or a request made for it, waits for the user: its deadline is
    /// a decision's, and its requester was told so.
    held: bool,
    redelivered: bool,
    /// A request TO THE HOST: the method it was made with
    /// ([`Broker::open_host_calls`]). None for every other request.
    host: Option<String>,
}

/// FOR WHOM A MODULE ASKS, when it asks the host for something: whose
/// request it is serving, by the broker's own record of who sent that
/// request ([`Broker::asker_of`]). Not the view that started the chain of
/// requests: that is [`HostCall::origin`], and it stays the same however
/// many plugins the chain passes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// The app's own view, directly: the module is that view, or it is the
    /// app's plugin and the request it is serving was sent by `<app>/view`.
    OwnView,
    /// Nobody: the app's plugin serves no request (a task of its own: its
    /// login, an update of a subscription it keeps, a timer, what it
    /// finishes after a reply).
    Nobody,
    /// Another module: the plugin serves a request that another app's
    /// plugin, or the host, sent it.
    Another,
}

impl Asker {
    /// For whom a transaction is, that was opened for `self` and is
    /// submitted for `at_submit`: the app's own view only if both were.
    fn then(self, at_submit: Asker) -> Asker {
        match (self, at_submit) {
            (Asker::OwnView, Asker::OwnView) => Asker::OwnView,
            (Asker::Another, _) | (_, Asker::Another) => Asker::Another,
            _ => Asker::Nobody,
        }
    }
}

/// A request to one of the host's own services, for the driver to perform.
#[derive(Debug, Clone)]
pub struct HostCall {
    /// What to answer it by.
    pub id: u64,
    /// The asking module's address and what it is.
    pub from: String,
    pub app: String,
    pub kind: Kind,
    pub origin: String,
    /// The request of a VIEW at the root of the chain of requests this call
    /// belongs to, as that view numbered it (for a request made from
    /// outside, what [`Broker::request_as`] returned); 0 if there is none:
    /// a call a plugin makes of its own accord (from a subscription's
    /// message, a timer, its login), or one whose chain no longer leads to
    /// an open request of a view. With `origin` it lets a host that serves
    /// several views of one app know WHICH of them asked.
    pub root: u64,
    /// FOR WHOM THE MODULE ASKS ([`Broker::asker_of`], [`Asker`]): its
    /// app's own view, nobody, or another module. For the [`SUBMIT`] of a
    /// transaction that was opened first (`tx_open`): for its app's own
    /// view only if that held when the transaction was opened and when it
    /// was submitted.
    pub asker: Asker,
    pub method: String,
    /// The call's packed arguments. For [`SUBMIT`]: one packed
    /// [`SubmitCall`], which says everything a host decides a transaction
    /// by. The members below that are a transaction's (`confirm`, `under`,
    /// `joined`, `fuel`) are what the broker carries between its own
    /// steps, and the record holds the same of each.
    pub body: Vec<u8>,
    /// A notification: there is nobody to answer.
    pub notification: bool,
    /// For [`SUBMIT`]: the user is to be asked before it is signed (it
    /// crosses apps). False: the signed-in user's own view asked its own
    /// app's plugin for actions of that app's service; nothing is asked.
    pub confirm: bool,
    /// For [`SUBMIT`]: the service whose plugin submitted this under a
    /// standing permission it keeps (`submit_under`), when THAT is why the
    /// user is not asked: the transaction crosses apps and `confirm` is
    /// false. None for every other transaction, also for a `submit_under`
    /// that would not have been asked about anyway (the plugin's own app's
    /// view, its own service's actions). Never set together with
    /// `confirm`. It is the broker's word: the plugin's own app, by the
    /// number kept for it, not anything the plugin passed.
    pub under: Option<AccountNumber>,
    /// For [`SUBMIT`]: the services, other than the submitting plugin's
    /// own, whose plugins added actions to this shared transaction with
    /// their word that the user allowed them (`tx_add_allowed`), when THAT
    /// is why the user is not asked. Empty for every other transaction.
    /// Never set together with `confirm` or `under`. It is the broker's
    /// word: each service is the app of the plugin that added the action
    /// and said so, by the number kept for it; no plugin can say it for
    /// another.
    pub joined: Vec<Joined>,
    /// For [`SUBMIT`]: how many LEADING actions of the transaction are
    /// what the broker itself obtained from the fuel app's plugin
    /// ([`Broker::set_fuel_app`]): added to a transaction the broker
    /// opened, in answer to its own request `top_up`, by that plugin and
    /// the plugins it called for it. None of them is an action of an
    /// account-control service ([`guarded`]). No plugin on the asking
    /// page's chain can add to that transaction or change this number.
    /// 0: none.
    pub fuel: u32,
}

/// What reached somebody who is not a module: a reply to a request made
/// from outside ([`Broker::request_as`]), or an event for an app's views
/// when the listener stands in for one.
#[derive(Debug, Clone)]
pub struct Outside {
    pub to: String,
    pub from: String,
    /// The outside request this answers, if it is a reply.
    pub in_reply_to: Option<u64>,
    pub method: String,
    pub body: Vec<u8>,
}

/// Loads an app's client plugin when something first addresses it. AN
/// ERROR IS THE LOADER'S WORD THAT THE APP HAS NO CLIENT PLUGIN HERE,
/// unless the loader marked it ([`not_now`]).
pub type Loader = Box<dyn FnMut(&str) -> Result<Box<dyn ModuleIo>>>;

/// A LOADER'S WORD THAT ITS FETCH GOT NO ANSWER ABOUT THE FILE: whether the
/// app has a client plugin is not known, and it may be asked for again.
/// Which failures those are is the loader's to say (the terminal's: the
/// file refused for the sign-in, the node not reached or the connection
/// lost, a 5xx). `error`: the loader's own, kept whole. Marked, it PRINTS
/// EXACTLY AS THE ERROR IT HOLDS: whoever is told a loader's words is told
/// the same with the mark as without. What goes by the mark is the fuel
/// app ([`Broker::set_fuel_app`]).
pub fn not_now(error: anyhow::Error) -> anyhow::Error {
    anyhow::Error::new(NotNow(error))
}

/// The mark of [`not_now`]: it says what the loader's error says first,
/// and that error's causes are its own.
#[derive(Debug)]
struct NotNow(anyhow::Error);

impl std::fmt::Display for NotNow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for NotNow {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

#[derive(Default)]
pub struct Counters {
    /// Replies dropped because nobody was waiting any more.
    pub stale_replies: u64,
    /// Messages dropped because they were not the sender's to send.
    pub refused: u64,
}

pub struct Broker {
    user: String,
    /// The user's NUMBER, made from the name once, where the broker starts
    /// ([`Broker::user_number`]). None: nobody is signed in, or the text is
    /// no account's; nothing is handed out to be signed then.
    user_number: Option<AccountNumber>,
    chain: String,
    members: HashMap<String, Member>,
    pending: HashMap<u64, Pending>,
    txs: HashMap<u64, Tx>,
    /// Transactions handed to the host to be signed and pushed, by their
    /// host call's id: whether a signature was asked for already.
    submits: HashMap<u64, bool>,
    /// Requests for the user's key in an app that were handed to the host
    /// ([`APP_DECAP`], [`APP_SIGN`]), by their host call's id, until the
    /// host takes one ([`Broker::app_keys`]): once.
    app_key_calls: HashMap<u64, AppKeyCall>,
    /// The same for [`APP_SEAL`] and [`APP_OPEN`] ([`Broker::app_seals`]).
    app_seal_calls: HashMap<u64, AppSealCall>,
    /// The labels each app's plugin has named for its user's keys in this
    /// session (a broker is one session): at most [`MAX_APP_LABELS`] an app.
    app_labels: HashMap<String, std::collections::HashSet<String>>,
    /// The presentations that are open, by app and request id.
    presentations: HashMap<(String, String), Presentation>,
    next_id: u64,
    next_instance: u64,
    /// (sender's address, what it sent, what it was entered for when it
    /// sent it)
    queue: VecDeque<(String, Envelope, Entry)>,
    /// While a pass runs ([`Broker::pump`]): what each address was handed
    /// in it ([`MAX_IN_A_PASS`]). None between passes: what the host hands
    /// a module then is not counted.
    pass: Option<Pass>,
    host_calls: Vec<HostCall>,
    outside: Vec<Outside>,
    /// Apps for which events to views also go outside (`psicl call` is the view).
    listening: Vec<String>,
    /// The app whose plugin is asked, before a transaction is signed,
    /// whether it adds anything to keep the payer's fuel up. The host's
    /// word, by its setting ([`Broker::set_fuel_app`]) or by its answer
    /// ([`Broker::who_bills_said`]); none: nobody is asked. Its name (its
    /// plugin's address) and its NUMBER, made from the name once, where the
    /// host names it: a transaction's services are held against the number.
    fuel_app: Option<(String, AccountNumber)>,
    /// The host said who that is (an app, or nobody), by either. Until it
    /// has, `fuel_app` being none says nothing of the network; and it
    /// stays so when the app is given up for having no plugin here.
    fuel_said: bool,
    /// The host answers [`WHO_BILLS`]
    /// ([`Broker::set_host_says_who_bills`]); the transactions that wait
    /// for its answer; and when that wait ends (0: nothing waits).
    host_says_who_bills: bool,
    who_bills_parked: Vec<FuelWait>,
    who_bills_deadline: u64,
    /// It was said that the host could not say who bills: said once.
    who_bills_not_said_said: bool,
    /// It was said that its plugin cannot be fetched now ([`not_now`]):
    /// said once, however often the loader says so after.
    fuel_not_now_said: bool,
    /// Transactions that wait for its answer, by the request to it.
    fuel_waits: HashMap<u64, FuelWait>,
    /// The host adds plugins when asked ([`Broker::set_host_loads`]), and
    /// the transactions that wait for it to have added the fuel app's.
    host_loads: bool,
    fuel_parked: Vec<FuelWait>,
    /// The host adds the plugin of an app a module addresses, when asked
    /// ([`Broker::set_host_loads_plugins`]), and the calls that wait for it.
    host_loads_plugins: bool,
    load_parked: Vec<LoadWait>,
    /// The host shows an app's view only for a chain that app's own view
    /// started ([`Broker::set_presents_own_only`]).
    presents_own_only: bool,
    /// The views' requests for which another app's view IS shown ([`Broker::show_others_for`]).
    shown_roots: std::collections::HashSet<u64>,
    /// The tickets of the stored actions that are shown, and of the shows
    /// the host was handed and has not answered ([`Broker::show_taken`]).
    tickets: crate::show::Tickets,
    /// The shows that wait for a plugin the host was asked to add.
    show_waits: Vec<ShowWait>,
    /// For an app, the verify services its plugin may name in evidence:
    /// the HOST's word ([`Broker::set_allowed_verifiers`]). No entry: none.
    /// Accounts are held by NUMBER, and a piece's is compared as one.
    allowed_verifiers: HashMap<String, Vec<AccountNumber>>,
    /// The host answers [`VERIFIERS`].
    host_lists_verifiers: bool,
    /// Transactions with evidence that wait for the host's list for their app.
    verifier_parked: Vec<(HostCall, u64, Option<u64>)>,
    /// For a transaction with evidence on its way to the driver, by its
    /// call: who attached each piece ([`Submit::evidence_by`]).
    evidence_by: HashMap<u64, Vec<AccountNumber>>,
    /// For a transaction a plugin sent by `submit_under`, by its call: the
    /// words it said it is sent under ([`Broker::permission_of`]). Kept
    /// while the call is open.
    permissions: HashMap<u64, String>,
    /// The sign-in's signature was asked for ([`Broker::sign_in`]).
    signed_in: bool,
    loader: Option<Loader>,
    pub counters: Counters,
    now: u64,
    pub log: Vec<String>,
}

impl Broker {
    /// A broker is for one user (empty: nobody is signed in) on one network.
    pub fn new(user: &str, chain: &str) -> Broker {
        Broker {
            user: user.to_string(),
            user_number: AccountNumber::from_text(user),
            chain: chain.to_string(),
            members: HashMap::new(),
            pending: HashMap::new(),
            txs: HashMap::new(),
            submits: HashMap::new(),
            app_key_calls: HashMap::new(),
            app_seal_calls: HashMap::new(),
            app_labels: HashMap::new(),
            presentations: HashMap::new(),
            next_id: 0,
            next_instance: 0,
            queue: VecDeque::new(),
            pass: None,
            host_calls: Vec::new(),
            outside: Vec::new(),
            listening: Vec::new(),
            fuel_app: None,
            fuel_said: false,
            host_says_who_bills: false,
            who_bills_parked: Vec::new(),
            who_bills_deadline: 0,
            who_bills_not_said_said: false,
            fuel_not_now_said: false,
            fuel_waits: HashMap::new(),
            host_loads: false,
            fuel_parked: Vec::new(),
            host_loads_plugins: false,
            load_parked: Vec::new(),
            presents_own_only: false,
            shown_roots: std::collections::HashSet::new(),
            tickets: crate::show::Tickets::default(),
            show_waits: Vec::new(),
            allowed_verifiers: HashMap::new(),
            host_lists_verifiers: false,
            verifier_parked: Vec::new(),
            evidence_by: HashMap::new(),
            permissions: HashMap::new(),
            signed_in: false,
            loader: None,
            counters: Counters::default(),
            now: 0,
            log: Vec::new(),
        }
    }

    pub fn user(&self) -> &str {
        &self.user
    }

    /// The signed-in user's number: who sends what is signed. Made from
    /// the name where the broker started, and by nothing after. None:
    /// nobody is signed in, or the name the broker was started with is no
    /// account's; no transaction is handed out then.
    pub fn user_number(&self) -> Option<AccountNumber> {
        self.user_number
    }

    pub fn set_loader(&mut self, loader: Loader) {
        self.loader = Some(loader);
    }

    /// Names the app that keeps a payer's fuel up: the network's billing
    /// service, whichever account the chain names for it (empty: nobody
    /// bills here). It is the host's own word and stands for the broker's
    /// life: a host that names it here is not asked ([`WHO_BILLS`]), and
    /// what waited for its answer goes on by this.
    /// Before a transaction is handed out to be signed, that app's client
    /// plugin is asked `top_up()`: it, and the plugins it calls while it
    /// serves that, may add actions to the transaction the broker opened
    /// for that request, each stamped as
    /// any action a plugin adds is; they go FIRST in the transaction. THE
    /// BROKER ASKS NOBODY ABOUT WHAT THEY ADD: it does not count towards
    /// the user's word for the transaction it leads, and the host is told
    /// how many lead ([`HostCall::fuel`]). Whether the person agreed to
    /// what leads is the matter of the plugins that added it.
    /// WHAT GOES FIRST HOLDS NO ACTION OF AN ACCOUNT-CONTROL SERVICE
    /// ([`guarded`]): such an action is approved in a page of its owning
    /// app, and nobody is asked about what leads. Where what was added
    /// holds one, none of it goes first: the transaction goes on as it
    /// was, no plugin is refused for it, and the log names the service.
    /// The plugin has [`FUEL_TIMEOUT_MS`]; if it fails, is late or cannot
    /// be loaded, the transaction goes on as it was. A LOADER THAT SAYS
    /// THE APP HAS NO PLUGIN is believed for the session: nobody is asked
    /// for fuel again. ONE THAT COULD NOT FETCH IT NOW ([`not_now`]) says
    /// nothing of the app: it stays named and its plugin is asked for
    /// again at the next transaction (the log says so once). A PLUGIN THAT
    /// HAS NO `top_up` (it answers as the library answers a method a
    /// plugin does not declare) is not one that failed: it was asked
    /// once, and nobody is asked for fuel again (the log says so once).
    /// Not asked for the fuel app's own transactions, nor for one that
    /// already has an action of its service.
    /// THE APP'S NUMBER IS MADE HERE, once: text that is no account's has
    /// none, and names nobody (the log says so).
    pub fn set_fuel_app(&mut self, app: &str) {
        self.fuel_app = self.fuel_named(app);
        self.fuel_said = true;
        self.release_who_bills(true);
    }

    pub fn fuel_app(&self) -> Option<&str> {
        self.fuel_app.as_ref().map(|(app, _)| app.as_str())
    }

    /// The fuel app as it is kept: the name the host gave, and its number.
    /// None for the empty name (nobody bills here) and for text that is no
    /// account's: no service can be held against it, so it keeps nobody's
    /// fuel up, and the log says so.
    fn fuel_named(&mut self, app: &str) -> Option<(String, AccountNumber)> {
        if app.is_empty() {
            return None;
        }
        let number = AccountNumber::from_text(app);
        if number.is_none() {
            self.log.push(format!(
                "fuel is not kept up: {app:?} is not an account's name, so no app keeps it up"
            ));
        }
        number.map(|number| (app.to_string(), number))
    }

    /// The host can say who bills on this network (it reads the chain's
    /// own row), in its own time. Where no fuel app was named
    /// ([`Broker::set_fuel_app`]), the first transaction that comes to the
    /// fuel step then WAITS while the host is asked, once, by the host
    /// call [`WHO_BILLS`]. A host says this only if it answers: one that
    /// does not is never asked, and the fuel app is the one it named
    /// itself, or nobody.
    pub fn set_host_says_who_bills(&mut self, says: bool) {
        self.host_says_who_bills = says;
    }

    /// The host's answer to [`WHO_BILLS`]: the app that keeps a payer's
    /// fuel up on this network (empty: nobody bills here). The first
    /// answer stands FOR THE BROKER'S LIFE, as a name given by
    /// [`Broker::set_fuel_app`] does: the host is not asked again, and an
    /// answer after it changes nothing. It is taken whenever it comes,
    /// also after the wait for it ended. A text that is no account's name
    /// ([`valid_app`]) is no answer ([`Broker::who_bills_not_said`]). The
    /// transactions that waited go on, each through the fuel step.
    pub fn who_bills_said(&mut self, app: &str) {
        if !app.is_empty() && !valid_app(app) {
            return self.who_bills_not_said();
        }
        if !self.fuel_said {
            self.fuel_app = self.fuel_named(app);
            self.fuel_said = true;
        }
        self.release_who_bills(true);
    }

    /// The host could not read who bills (its node did not answer, or has
    /// no such row to ask for). NOT SAID IS NOT "NOBODY": nothing is kept,
    /// the transactions that waited go on as they were, with nobody asked
    /// for fuel, and the next transaction asks the host again. The same
    /// where the host says nothing for [`FUEL_TIMEOUT_MS`]. The log says
    /// it once.
    pub fn who_bills_not_said(&mut self) {
        if !self.fuel_said && !std::mem::replace(&mut self.who_bills_not_said_said, true) {
            self.log.push(
                "fuel is not kept up while the host cannot say who bills: it is asked again at each transaction"
                    .to_string(),
            );
        }
        self.release_who_bills(false);
    }

    /// The transactions that waited for the host's word on who bills go
    /// on: through the fuel step (`ask`: the word is there), or as they
    /// were, with nobody asked for fuel (it is not: the fuel step would
    /// only ask the host again). The wait is nobody's deadline any more.
    fn release_who_bills(&mut self, ask: bool) {
        self.who_bills_deadline = 0;
        for wait in std::mem::take(&mut self.who_bills_parked) {
            // Still wanted? (Its asker may have ended meanwhile.)
            if !self.pending.contains_key(&wait.call.id) {
                continue;
            }
            let wait = if ask {
                self.ask_for_fuel(
                    wait.call,
                    wait.actions,
                    wait.own,
                    wait.confirm,
                    wait.evidence,
                )
            } else {
                Some(wait)
            };
            if let Some(wait) = wait {
                self.hand_out(
                    wait.call,
                    wait.actions,
                    wait.own,
                    wait.confirm,
                    wait.evidence,
                );
            }
        }
    }

    /// The host adds plugins itself, not at once (a browser: loading is
    /// not synchronous there). When the fuel app's plugin is not started
    /// and there is no loader, a transaction WAITS, the host is asked once
    /// to add it ([`LOAD_FUEL`]) and says when it has, or could not
    /// ([`Broker::fuel_loaded`]).
    pub fn set_host_loads(&mut self, loads: bool) {
        self.host_loads = loads;
    }

    /// The host adds the client plugin of an app when a module first
    /// ADDRESSES it, in its own time (a browser: nothing is loaded
    /// synchronously there, and a plugin is otherwise started only for an
    /// app a page of which is open). Where there is no loader, a call to an
    /// app whose plugin is not started then WAITS: the host is asked once
    /// for that app ([`LOAD_PLUGIN`]) and says when it has added it, or
    /// that it cannot ([`Broker::plugin_loaded`]). A host says this only
    /// if it answers: one that does not is never asked, and such a call is
    /// refused at once ("no client plugin <app>"), as it always was.
    ///
    /// WHAT DOES NOT CHANGE: the call that waited is ROUTED AGAIN, by the
    /// same rules as a call to a plugin that was there (a view reaches only
    /// its own app's plugin; the name must be an account's), and it is the
    /// broker that stamps it for the callee, as always: `from` is the
    /// module that sent it, `origin` the app whose view started the chain
    /// it is served for. A waiting call says nothing about itself that the
    /// callee is told. A call made while serving a request that has ENDED
    /// by the time the plugin is there is refused, not delivered with
    /// another origin.
    pub fn set_host_loads_plugins(&mut self, loads: bool) {
        self.host_loads_plugins = loads;
    }

    /// The host's answer to [`LOAD_PLUGIN`] for `app`: its plugin was added
    /// ([`Broker::add_plugin`], before this), or the app has none here
    /// (`false`). The calls that waited for it go on, in the order they
    /// were made, or are refused. Carried by the next [`Broker::pump`].
    pub fn plugin_loaded(&mut self, app: &str, added: bool) {
        let there = added && self.has(app);
        let (waited, rest): (Vec<LoadWait>, Vec<LoadWait>) = std::mem::take(&mut self.load_parked)
            .into_iter()
            .partition(|w| w.app == app);
        self.load_parked = rest;
        for wait in waited {
            // Only what the current start of the sender said counts (as in `pump`).
            let instance = wait.envelope.instance;
            if !self
                .members
                .get(&wait.sender)
                .map_or(false, |m| !m.dead && m.instance == instance)
            {
                self.counters.refused += 1;
                continue;
            }
            if !there {
                self.refuse(
                    &wait.sender,
                    instance,
                    &wait.envelope,
                    &format!("no client plugin {app}"),
                    wait.held_to,
                );
                continue;
            }
            // The request it was made for must still be the sender's to
            // serve: its origin is read from that request when it is routed.
            if let Some(served) = wait.serving {
                if !self
                    .pending
                    .get(&served)
                    .map_or(false, |p| p.callee == wait.sender)
                {
                    self.refuse(&wait.sender, instance, &wait.envelope, &format!("the request this call was made for ended while {app}'s client plugin was loaded"), wait.held_to);
                    continue;
                }
            }
            // Routed now with what it was held to when it was sent: the
            // request it was sent under may be over, and the plugin it
            // reaches is held all the same.
            self.queue
                .push_back((wait.sender, wait.envelope, wait.held_to));
        }
        // The shows that waited for it: the host has said of this app, and
        // a show that waits for no other is handed out (whether the app
        // has a plugin here is asked then: `hand_out_show`).
        self.forget_ended_shows();
        let (ready, rest): (Vec<ShowWait>, Vec<ShowWait>) = std::mem::take(&mut self.show_waits)
            .into_iter()
            .map(|mut wait| {
                wait.apps.retain(|waited| waited != app);
                wait
            })
            .partition(|wait| wait.apps.is_empty());
        self.show_waits = rest;
        for wait in ready {
            self.hand_out_show(wait.call, wait.stored);
        }
    }

    /// A SHOW WHOSE ASKER NO LONGER WAITS IS NOBODY'S (the plugin ended or
    /// was started again, or the call's time was up): it waits for no
    /// plugin, and its tickets never open. Forgotten wherever the shows
    /// are counted or looked through, and at the end of every pass.
    fn forget_ended_shows(&mut self) {
        let pending = &self.pending;
        self.show_waits
            .retain(|wait| pending.contains_key(&wait.call.id));
        self.tickets.keep_handed(|call| pending.contains_key(&call));
    }

    /// How many shows are kept that no host has answered: those that wait
    /// for a plugin and those handed out (for tests and for the curious).
    pub fn shows_kept(&self) -> usize {
        self.show_waits.len() + self.tickets.handed()
    }

    /// Whether the host was asked to add `app`'s plugin and has not said:
    /// a call to it waits, or a show of an action of its.
    fn load_asked(&self, app: &str) -> bool {
        self.load_parked.iter().any(|w| w.app == app)
            || self
                .show_waits
                .iter()
                .any(|w| w.apps.iter().any(|waited| waited == app))
    }

    /// Asks the host to add `app`'s plugin ([`LOAD_PLUGIN`]).
    fn ask_to_load(&mut self, app: &str) {
        self.host_calls.push(HostCall {
            id: 0,
            from: HOST.to_string(),
            app: app.to_string(),
            kind: Kind::Plugin,
            origin: app.to_string(),
            root: 0,
            asker: Asker::Nobody,
            method: LOAD_PLUGIN.to_string(),
            body: psio::to_pssz(&app.to_string()),
            notification: true,
            confirm: false,
            under: None,
            joined: Vec::new(),
            fuel: 0,
        });
    }

    /// A call to an app whose plugin the host adds: kept until the host
    /// says ([`Broker::plugin_loaded`]); the host is asked once for an app.
    /// `held_to`: what the call is held to ([`Entry`]).
    fn await_plugin(
        &mut self,
        sender: &str,
        instance: u64,
        to: String,
        serving: Option<u64>,
        held_to: Entry,
        envelope: Envelope,
    ) {
        let wait = LoadWait {
            app: to,
            sender: sender.to_string(),
            envelope,
            serving,
            held_to,
            deadline: self.now + REQUEST_TIMEOUT_MS,
        };
        self.forget_ended_shows();
        if self.load_parked.len() + self.show_waits.len() >= MAX_LOAD_WAITS {
            return self.refuse(
                sender,
                instance,
                &wait.envelope,
                TOO_MANY_LOAD_WAITS,
                held_to,
            );
        }
        if !self.load_asked(&wait.app) {
            self.ask_to_load(&wait.app);
        }
        self.load_parked.push(wait);
    }

    /// The host's answer to [`LOAD_FUEL`]: the fuel app's plugin (and what
    /// it calls) was added, or cannot be (`false`: nobody is asked for
    /// fuel again in this session). The transactions that waited go on.
    pub fn fuel_loaded(&mut self, added: bool) {
        if !added || !self.fuel_app().map_or(false, |fuel| self.has(fuel)) {
            if let Some((fuel, _)) = self.fuel_app.take() {
                self.log.push(format!(
                    "fuel is not kept up: the fuel app {fuel} has no client plugin here"
                ));
            }
        }
        for wait in std::mem::take(&mut self.fuel_parked) {
            // Still wanted? (Its asker may have ended meanwhile.)
            if !self.pending.contains_key(&wait.call.id) {
                continue;
            }
            if let Some(wait) = self.ask_for_fuel(
                wait.call,
                wait.actions,
                wait.own,
                wait.confirm,
                wait.evidence,
            ) {
                self.hand_out(
                    wait.call,
                    wait.actions,
                    wait.own,
                    wait.confirm,
                    wait.evidence,
                );
            }
        }
    }

    /// The host cannot bring one app's view to the front while the user is
    /// in another app's (a browser: that is a navigation, and the user is
    /// looking at the page that asked). With this set, `present` by a
    /// plugin serving a chain of requests that ANOTHER app's view started
    /// (`origin` != the plugin's app) is never a presentation: nothing is
    /// recorded, the plugin is answered at once that its view was not
    /// shown, and so its `needs-user` is its caller's answer at once, with
    /// the request's id, whatever the host answers or fails to answer (the
    /// host is told, as a notification with nothing to answer, so that it
    /// can tell open views of that app that a request waits). A chain the
    /// plugin's own app's view started is presented as ever. Not set (a
    /// terminal): every `present` is the host's to show.
    pub fn set_presents_own_only(&mut self, own_only: bool) {
        self.presents_own_only = own_only;
    }

    /// THE ONE EXCEPTION to [`Broker::set_presents_own_only`]: the request
    /// `root` (a view's, as [`Broker::request_as`] returned it) was made
    /// through a page of the network's own that CAN show another app's
    /// view over the one that asked, without anybody navigating (the home
    /// dock: gofractally/psibase#2444). A `present` on the chain of such a
    /// request is a presentation as in a terminal: the host is asked to
    /// show the owning app's view, the caller is held, and the plugin's
    /// `dismiss` has the call delivered once more. Said by the host for
    /// each request, before the request is carried; forgotten with
    /// [`Broker::forget_shown`].
    pub fn show_others_for(&mut self, root: u64) {
        self.shown_roots.insert(root);
    }

    /// The request `root` is over: nothing more is presented for it.
    pub fn forget_shown(&mut self, root: u64) {
        self.shown_roots.remove(&root);
    }

    /// [`Broker::request_as`], FOR A REQUEST WHOSE CHAIN ONLY READS, and
    /// `mark` says why. Every host call a module makes in that chain is
    /// held to the one table of [`crate::show::refused`] before any host
    /// is handed it, whichever plugin makes it: one the table does not
    /// let through, and one by a name the table does not have, is refused
    /// to the module in the mark's words, after the call's name.
    ///
    /// WHICH CALLS ARE IN THE CHAIN is the broker's own record, kept BY
    /// VALUE with every request and every entry from when each is made
    /// ([`Pending::reads`], [`Entry`]): what a module sends while it is
    /// entered for a request of the chain, or for the one answer or the
    /// refusal of a call it sent there, unless it names another open
    /// request of its own (then what THAT request is held to holds it).
    /// WHAT THE REQUEST CAUSED STAYS IN THE CHAIN, also after the view's
    /// request is over: a request to another plugin that is open still,
    /// and a task of a plugin's own that only pauses and asks, for as long
    /// as it goes on at the answers to what it asked. BUT FOR A WAIT THAT
    /// LAPSES BY THE PLUGIN LIBRARY'S OWN CLOCK: the library gives such a
    /// wait up inside whatever delivery comes next, and what a task that
    /// names no open request of its own sends then is held by THAT entry
    /// (a task a read began goes on unheld where the entry carries
    /// nothing; a task that began at `login` is held as a read where the
    /// entry carries a mark, and each call it makes there is held by value
    /// again).
    ///
    /// NOT IN IT, and held by nothing, THOUGH A READ MAY STAND BEHIND IT:
    /// what a plugin does at an item of a stream (also of a subscription a
    /// read opened) and at a notification it sends itself (also from
    /// inside a read), and a request it makes there to another plugin. So
    /// too where a plugin that was asked under a read answers with an item
    /// of a stream in place of its one answer, and the item is carried:
    /// its asker goes on in an entry that carries nothing. And apart, what
    /// is no read's doing: the page's next call. The rule keeps a careless
    /// chain a read; it is no wall against a plugin that means to step
    /// out.
    ///
    /// SAID WITH THE REQUEST, not after it: the request is delivered here,
    /// and the entry made for that delivery carries what the chain is held
    /// to. The host says nothing when the request ends.
    pub fn request_as_reads(
        &mut self,
        from: &str,
        to: &str,
        method: &str,
        body: Vec<u8>,
        mark: crate::show::OnlyReads,
    ) -> u64 {
        let sent = Envelope {
            to: to.to_string(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.request_under(from, sent, Some(Reads { mark, ticket: None }))
    }

    /// A PLUGIN ASKS THE HOST TO SHOW STORED ACTIONS ([`SHOW`]).
    ///
    /// TAKEN ONLY FROM A PLUGIN THAT SERVES A CALL ITS OWN APP'S VIEW MADE
    /// ([`Asker::OwnView`]): what is shown goes under the page that asked,
    /// and only the app whose page it is puts something there. A show sent
    /// as a notification is nobody's to answer, and none is taken.
    ///
    /// A CALL, AND NOT A LIVE QUERY OF THAT VIEW. What the view's request
    /// asks for is in its own record (`serving`: the request the plugin
    /// serves). A live query is evaluated again whenever what it reads
    /// changes, with nobody asking for it then: a show made from one is
    /// refused in the same words, before anything of it is read.
    ///
    /// HELD TO THE PLUGIN LIBRARY'S BOUNDS, in its words: the length of the
    /// body as it came, BEFORE anything of it is unpacked
    /// (`host::show_too_long`); then, unpacked, the count and the three
    /// numbers of each action (`host::stored_out_of_bounds`). And to the
    /// most shown at once, counted now: first the share of the app whose
    /// plugin asks ([`crate::show::MAX_OPEN_TICKETS_OF_ONE_APP`], over the
    /// shows that app's plugin made: open, handed out, waiting), then the
    /// whole ([`crate::show::MAX_OPEN_TICKETS`]).
    ///
    /// WHERE THE HOST ADDS PLUGINS IN ITS OWN TIME, the show waits for the
    /// plugin of each app an action belongs to that is not started: the
    /// host is asked for each, once ([`LOAD_PLUGIN`]), and the show is
    /// handed out when it has said of all ([`Broker::plugin_loaded`]).
    /// While it waits the call has a request's time
    /// ([`REQUEST_TIMEOUT_MS`]), and it is one of the calls that wait for
    /// a plugin ([`MAX_LOAD_WAITS`]).
    fn show_call(&mut self, call: HostCall, serving: Option<u64>) {
        use psibase_client_plugin::host;
        if call.notification {
            self.counters.refused += 1;
            return;
        }
        if call.kind != Kind::Plugin || call.asker != Asker::OwnView {
            return self.refuse_show(call.id, SHOW_FOR_OWN_PAGE.to_string());
        }
        let serves_a_live_query = serving
            .and_then(|id| self.pending.get(&id))
            .and_then(|served| served.call.as_ref())
            .is_some_and(|(method, _)| method == psibase_client_plugin::live::METHOD);
        if serves_a_live_query {
            return self.refuse_show(call.id, SHOW_FOR_OWN_PAGE.to_string());
        }
        if let Some(why) = host::show_too_long(call.body.len()) {
            return self.refuse_show(call.id, format!("{SHOW}: {why}"));
        }
        let Ok(args::show { stored }) = psio::from_pssz::<args::show>(&call.body) else {
            return self.refuse_show(call.id, format!("{SHOW}: unreadable arguments"));
        };
        if let Some(why) = host::stored_out_of_bounds(&stored) {
            return self.refuse_show(call.id, format!("{SHOW}: {why}"));
        }
        self.forget_ended_shows();
        // The asking app's own share first: it is what the app can mend.
        let own_waiting: usize = self
            .show_waits
            .iter()
            .filter(|wait| wait.call.app == call.app)
            .map(|wait| wait.stored.len())
            .sum();
        if self.tickets.counted_of(&call.app) + own_waiting + stored.len()
            > crate::show::MAX_OPEN_TICKETS_OF_ONE_APP
        {
            return self.refuse_show(call.id, SHOW_AT_MOST_OF_ONE_APP.to_string());
        }
        let waiting: usize = self.show_waits.iter().map(|w| w.stored.len()).sum();
        if self.tickets.counted() + waiting + stored.len() > crate::show::MAX_OPEN_TICKETS {
            return self.refuse_show(call.id, SHOW_AT_MOST.to_string());
        }
        // The apps whose plugins the host is still to add. (A number that
        // spells no app's name has no plugin to look for.)
        let mut apps: Vec<String> = Vec::new();
        if self.host_loads_plugins {
            for item in &stored {
                let app = spelled(owner_of(item.service)).filter(|name| valid_app(name));
                if let Some(app) = app.filter(|app| !self.has(app) && !apps.contains(app)) {
                    apps.push(app);
                }
            }
        }
        if apps.is_empty() {
            return self.hand_out_show(call, stored);
        }
        if self.load_parked.len() + self.show_waits.len() >= MAX_LOAD_WAITS {
            self.counters.refused += 1;
            return self.fail(call.id, TOO_MANY_LOAD_WAITS);
        }
        for app in &apps {
            if !self.load_asked(app) {
                self.ask_to_load(app);
            }
        }
        if let Some(pending) = self.pending.get_mut(&call.id) {
            pending.deadline = self.now + REQUEST_TIMEOUT_MS;
        }
        // (What it holds is kept once: unpacked, and not as the body too.)
        let call = HostCall {
            body: Vec::new(),
            ..call
        };
        self.show_waits.push(ShowWait { call, stored, apps });
    }

    /// The show `id` is refused to the plugin that made it, in words.
    fn refuse_show(&mut self, id: u64, why: String) {
        self.counters.refused += 1;
        self.fail(id, &failure(kind::HOST, why));
    }

    /// THE SHOW IS HANDED TO THE HOST: each stored action with the app it
    /// belongs to (its service's front where it names one: [`owner_of`]),
    /// whether that app's plugin says what a stored action is, and a
    /// ticket of its own. The body the host is handed is the broker's: one
    /// packed [`crate::show::Show`] under the root of the call's chain.
    /// From here the call is the host's to answer in its own time.
    fn hand_out_show(
        &mut self,
        mut call: HostCall,
        stored: Vec<psibase_client_plugin::host::Stored>,
    ) {
        let kept: Vec<crate::show::Kept> = stored
            .into_iter()
            .map(|stored| (owner_of(stored.service), stored))
            .collect();
        let says: Vec<(AccountNumber, bool)> = kept
            .iter()
            .map(|(app, _)| (*app, self.says_what_it_stores(*app)))
            .collect();
        let tickets = self.tickets.hand_out(call.id, &call.app, kept);
        let record = crate::show::Show {
            root: call.root,
            items: tickets
                .into_iter()
                .zip(says)
                .map(|(ticket, (app, says))| crate::show::ShowItem { ticket, app, says })
                .collect(),
        };
        if let Some(pending) = self.pending.get_mut(&call.id) {
            pending.deadline = 0;
        }
        call.body = psio::to_pssz(&record);
        self.host_calls.push(call);
    }

    /// Whether `app`'s plugin is started and has the method by which an
    /// app says what a stored action is.
    fn says_what_it_stores(&self, app: AccountNumber) -> bool {
        spelled(app)
            .and_then(|name| self.members.get(&name))
            .map_or(false, |member| {
                member
                    .module
                    .has_method(psibase_client_plugin::host::SHOW_STORED)
            })
    }

    /// THE HOST'S ANSWER TO A SHOW IT WAS HANDED ([`SHOW`], the host call
    /// `call`): it was taken at `place`, the host's own number for where
    /// the stored actions are shown (a page; a view of a terminal). What
    /// that place held ends, the show's tickets are open there, and only
    /// then is the plugin that asked answered: with NO BYTES, as the
    /// library reads the answer of a call that has no result. A `call`
    /// nobody waits for any more, and one that is no show handed out,
    /// change nothing.
    ///
    /// WHETHER THE TAKING STOOD: true where the show's tickets are open
    /// at `place` now; false where nothing changed, so that no ticket
    /// is open that was not open before. A host that tells somebody of
    /// a show (that a frame may be opened under one of its tickets) has
    /// this to go by.
    pub fn show_taken(&mut self, call: u64, place: u64) -> bool {
        if !self.pending.contains_key(&call) {
            self.counters.stale_replies += 1;
            return false;
        }
        if !self.tickets.taken(call, place) {
            self.counters.refused += 1;
            return false;
        }
        self.reply(HOST, call, OK, Vec::new());
        true
    }

    /// The place a show was taken at is gone (its page closed; the view
    /// ended): the tickets of what it held end.
    pub fn place_gone(&mut self, place: u64) {
        self.tickets.place_gone(place);
    }

    /// How many stored actions are shown: the tickets that are open.
    pub fn open_tickets(&self) -> usize {
        self.tickets.open()
    }

    /// THE CALL THAT SHOWS ONE STORED ACTION: [`Broker::request_as`] by
    /// the view of the app the action belongs to, under the `ticket` a
    /// host was handed for it ([`crate::show::ShowItem`]).
    ///
    /// ENTERED ONLY WITH AN OPEN TICKET OF THAT VIEW'S APP. For a number
    /// that is no open ticket and for another app's ticket the requester
    /// is answered one and the same refusal (so the answer does not tell
    /// a page whether a number is somebody's ticket), no module is handed
    /// anything, and it is counted.
    ///
    /// THE CHAIN UNDER IT ONLY READS ([`crate::show::OnlyReads::Show`]),
    /// and in it the app's plugin is answered the stored action
    /// ([`SHOWN`]). The mark and the ticket are said with the request, as
    /// for every request that only reads ([`Broker::request_as_reads`]).
    /// What the call caused stays held to the mark, but for a wait that
    /// lapses by the plugin library's own clock (the task then goes on
    /// inside whatever delivery comes next and is held by that entry:
    /// [`Broker::request_as_reads`] says it whole); WHICH STORED ACTION a
    /// plugin is answered is read from the view's request alone, and only
    /// while that is open.
    pub fn request_as_for_ticket(
        &mut self,
        from: &str,
        to: &str,
        method: &str,
        body: Vec<u8>,
        ticket: u64,
    ) -> u64 {
        let app = Some(envelope::app_of(from))
            .filter(|app| valid_app(app))
            .and_then(AccountNumber::from_text);
        let own = self
            .tickets
            .get(ticket)
            .is_some_and(|(owner, _)| Some(*owner) == app);
        if !own {
            self.next_id += 1;
            let asked = Envelope {
                to: to.to_string(),
                method: method.to_string(),
                request: self.next_id,
                ..Envelope::default()
            };
            self.refuse(
                from,
                0,
                &asked,
                &failure(kind::HOST, NO_STORED_ACTION_HERE),
                Entry::default(),
            );
            return asked.request;
        }
        let sent = Envelope {
            to: to.to_string(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        let reads = Reads {
            mark: crate::show::OnlyReads::Show,
            ticket: Some(ticket),
        };
        self.request_under(from, sent, Some(reads))
    }

    /// A PLUGIN ASKS WHICH STORED ACTION IT IS TO SHOW ([`SHOWN`]).
    /// ANSWERED ONLY IN A CALL THAT SHOWS ONE (the view's request at the
    /// root of the chain was entered under a ticket, and that ticket is
    /// open) AND ONLY TO THE PLUGIN OF THE APP THE ACTION BELONGS TO: the
    /// stored action, packed as the plugin library unpacks it. Anywhere
    /// else it is refused in one sentence. No host is handed the call,
    /// and one sent as a notification is answered nothing.
    ///
    /// WHICH CALL IT IS ASKED IN goes by who asked, as the root a host is
    /// handed does ([`Broker::root_of`]): `serving` is the request the
    /// plugin named as the one it serves. A `shown` that names none is
    /// asked in no call.
    fn shown_call(&mut self, call: HostCall, serving: Option<u64>) {
        if call.notification {
            self.counters.refused += 1;
            return;
        }
        let asker = self.number_of(&call.from);
        let stored = self
            .top_of(serving, |open| open.parent)
            .filter(|_| call.kind == Kind::Plugin)
            .and_then(|top| top.reads)
            .and_then(|reads| reads.ticket)
            .and_then(|ticket| self.tickets.get(ticket))
            .filter(|(app, _)| asker == Some(*app))
            .map(|(_, stored)| psio::to_pssz(stored));
        match stored {
            Some(body) => self.reply(HOST, call.id, OK, body),
            None => {
                self.counters.refused += 1;
                self.fail(call.id, &failure(kind::HOST, SHOWN_IN_ITS_CALL));
            }
        }
    }

    /// Which verify services `app`'s plugin may name in the evidence of
    /// its transactions (`submit_with`): the host's word, from the chain,
    /// with nothing taken from the plugin. The rule the host applies: `app`
    /// itself; the accounts that one installed package lists together
    /// with `app`, where that package's owner is the account that owns
    /// `app`; and `app`'s own validator (`app+255`, [`VALIDATOR_SUFFIX`])
    /// where that account exists and its code is flagged as a verify
    /// service. Whatever the list says, the broker never lets one of the
    /// chain's key verifiers through, nor another app's validator
    /// ([`anothers_validator`]). With no list for an app every
    /// evidence of its plugin is refused. Setting a list lets the
    /// transactions go on that waited for it ([`VERIFIERS`]).
    pub fn set_allowed_verifiers(&mut self, app: &str, verifiers: Vec<AccountNumber>) {
        self.allowed_verifiers.insert(app.to_string(), verifiers);
        let (waiting, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.verifier_parked)
            .into_iter()
            .partition(|(call, _, _)| call.app == app);
        self.verifier_parked = rest;
        for (call, instance, serving) in waiting {
            // Still wanted? (Its asker may have ended meanwhile.)
            if self.pending.contains_key(&call.id) {
                self.transaction(call, instance, serving);
            }
        }
    }

    /// The list of an app is forgotten (its module changed: the host reads
    /// it again when it is next needed).
    pub fn forget_allowed_verifiers(&mut self, app: &str) {
        self.allowed_verifiers.remove(app);
    }

    /// The host's answer to [`VERIFIERS`] for `app`, as the bytes it gave:
    /// one packed [`Verifiers`], read strictly (`strict`). A list, the
    /// empty one too, is kept for the app
    /// ([`Broker::set_allowed_verifiers`]). COULD NOT BE READ is three
    /// things and one answer: the host's own word for it (`list` is None),
    /// bytes that are not that record, and an `app` that is no account's
    /// name. Then what waited for the list is refused, as by an empty one,
    /// and nothing is kept, so that the host is asked again by the next
    /// transaction with evidence. No name is turned: the list is numbers.
    pub fn verifiers_said(&mut self, app: &str, packed: &[u8]) {
        let list = Some(app)
            .filter(|app| valid_app(app))
            .and_then(|_| strict::<Verifiers>(packed).ok())
            .and_then(|said| said.list);
        match list {
            Some(list) => self.set_allowed_verifiers(app, list),
            None => {
                self.set_allowed_verifiers(app, Vec::new());
                self.forget_allowed_verifiers(app);
            }
        }
    }

    /// The host answers [`VERIFIERS`]: a transaction with evidence whose
    /// app has no list yet WAITS while the host is asked, once, instead of
    /// being refused. A host that does not say so is never asked.
    pub fn set_host_lists_verifiers(&mut self, lists: bool) {
        self.host_lists_verifiers = lists;
    }

    pub fn set_now(&mut self, now_ms: u64) {
        self.now = now_ms;
    }

    pub fn has(&self, address: &str) -> bool {
        self.members.get(address).map_or(false, |m| !m.dead)
    }

    pub fn instance_of(&self, address: &str) -> Option<u64> {
        self.members.get(address).map(|m| m.instance)
    }

    /// The contract the running module at `address` said it is of; none:
    /// no module runs there.
    pub fn contract_of(&self, address: &str) -> Option<u32> {
        self.members
            .get(address)
            .filter(|m| !m.dead)
            .map(|m| m.contract)
    }

    /// Events an app's plugin emits to its views are also handed outside.
    pub fn listen(&mut self, app: &str) {
        self.listening.push(app.to_string());
    }

    /// Starts an app's client plugin: a new instance, and its `login`.
    /// `false`: `app` is not an account's name ([`valid_app`]) and nothing
    /// was started. (An address tells a plugin from a view by its form,
    /// `app` or `app/view`: a plugin registered under a name of a view's
    /// form would be taken for a view.)
    pub fn add_plugin(&mut self, app: &str, module: Box<dyn ModuleIo>) -> bool {
        let Some(number) = self.named(app) else {
            return false;
        };
        self.add(app.to_string(), app, number, Kind::Plugin, module);
        true
    }

    /// Starts an app's view. `false`: `app` is not an account's name and
    /// nothing was started.
    pub fn add_view(&mut self, app: &str, module: Box<dyn ModuleIo>) -> bool {
        let Some(number) = self.named(app) else {
            return false;
        };
        self.add(envelope::view_address(app), app, number, Kind::View, module);
        true
    }

    /// THE APP'S NUMBER IS MADE HERE, once, from the name a module is
    /// added under, and kept with the module ([`Member::number`]). None:
    /// `app` is not an account's name, so no number is made, nothing is
    /// started, and the log says so.
    fn named(&mut self, app: &str) -> Option<AccountNumber> {
        let number = Some(app)
            .filter(|app| valid_app(app))
            .and_then(AccountNumber::from_text);
        if number.is_none() {
            self.counters.refused += 1;
            self.log.push(format!(
                "{app:?} is not an account's name: no module is started under it"
            ));
        }
        number
    }

    /// The number kept for the app of the module at `address`; none: no
    /// module was ever added there. A table read: no name is turned.
    fn number_of(&self, address: &str) -> Option<AccountNumber> {
        self.members.get(address).map(|member| member.number)
    }

    fn add(
        &mut self,
        address: String,
        app: &str,
        number: AccountNumber,
        kind: Kind,
        module: Box<dyn ModuleIo>,
    ) {
        self.end_instance(
            &address,
            &failure(kind::INSTANCE_ENDED, "the module was started again"),
        );
        self.next_instance += 1;
        let instance = self.next_instance;
        let contract = module.contract();
        self.members.insert(
            address.clone(),
            Member {
                app: app.to_string(),
                number,
                kind,
                instance,
                module,
                contract,
                dead: false,
            },
        );
        let login = Envelope {
            instance,
            from: HOST.to_string(),
            to: address.clone(),
            method: LOGIN.to_string(),
            body: psio::to_pssz(&(self.user.clone(), app.to_string(), self.chain.clone())),
            ..Envelope::default()
        };
        // The first message is an entry made for no request, WHATEVER
        // CAUSED THE START. A plugin the host adds because a call of a
        // chain that only reads addressed it is held by nothing here; in
        // the entry that delivers that call it is held as the call is.
        self.hand(&address, login, Entry::default());
    }

    /// What ends with an instance: the requests it made are forgotten (their
    /// replies will be dropped) and the requests it was to answer fail.
    fn end_instance(&mut self, address: &str, why: &str) {
        let Some(member) = self.members.get(address) else {
            return;
        };
        let instance = member.instance;
        let mut failed = Vec::new();
        let mut withdrawn = Vec::new();
        self.pending.retain(|id, p| {
            if p.requester == address && p.requester_instance == instance {
                withdrawn.push((p.callee.clone(), *id));
                return false;
            }
            if p.callee == address {
                failed.push(*id);
            }
            true
        });
        // (In the order they were asked.)
        failed.sort_unstable();
        for id in failed {
            self.fail(id, why);
        }
        // Whoever was serving what it asked serves it for nobody now.
        withdrawn.sort_unstable();
        for (callee, id) in withdrawn {
            if callee != address {
                self.tell_withdrawn(&callee, id);
            }
        }
    }

    /// Tells the module `callee` that the request `id`, which it serves, is
    /// nobody's any more (its requester let go of it, ended, or it was
    /// ended here): a notification `cancel` from the host, the body the
    /// request's number as the callee was given it. Only a module of
    /// [`CONTRACT_STREAMS`] knows the word; no other is told.
    fn tell_withdrawn(&mut self, callee: &str, id: u64) {
        let Some(member) = self.members.get(callee) else {
            return;
        };
        if member.dead || member.contract < CONTRACT_STREAMS {
            return;
        }
        let envelope = Envelope {
            instance: member.instance,
            from: HOST.to_string(),
            to: callee.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&id),
            ..Envelope::default()
        };
        self.hand(callee, envelope, Entry::default());
    }

    /// Why the item the callee of the open request `id` sent (`len` bytes)
    /// is not carried, if it is not.
    fn stream_refusal(&self, id: u64, len: usize) -> Option<String> {
        let pending = self.pending.get(&id)?;
        let callee = self
            .members
            .get(&pending.callee)
            .map_or(CONTRACT, |m| m.contract);
        if callee < CONTRACT_STREAMS {
            return Some(failure(
                kind::HOST,
                format!(
                    "{} answered more than once, which only a module of contract {CONTRACT_STREAMS} does: it is of contract {callee}",
                    pending.callee
                ),
            ));
        }
        if let Some(requester) = self
            .members
            .get(&pending.requester)
            .filter(|m| m.instance == pending.requester_instance)
        {
            if requester.contract < CONTRACT_STREAMS {
                return Some(failure(
                    kind::HOST,
                    format!(
                        "{} answers this more than once, which only a module of contract {CONTRACT_STREAMS} is answered: {} is of contract {}",
                        pending.callee, pending.requester, requester.contract
                    ),
                ));
            }
        }
        if len > MAX_ITEM_BYTES {
            return Some(failure(
                kind::HOST,
                format!(
                    "{} answered with an item of {len} bytes: more than a stream carries ({MAX_ITEM_BYTES} bytes)",
                    pending.callee
                ),
            ));
        }
        None
    }

    /// Ends the open request `id` here: its requester is answered `why`,
    /// and its callee is told that nobody waits for it any more.
    fn end_here(&mut self, id: u64, why: &str) {
        let Some(callee) = self.pending.get(&id).map(|p| p.callee.clone()) else {
            return;
        };
        self.fail(id, why);
        self.tell_withdrawn(&callee, id);
    }

    /// The outside requester `from` no longer wants the answers of the
    /// request it made as `request` (what [`Broker::request_as`]
    /// returned): a stream it let go of, or whoever it asked for has gone.
    /// What still comes for it is dropped, and whoever serves it is told.
    pub fn cancel_as(&mut self, from: &str, request: u64) {
        let envelope = Envelope {
            to: HOST.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&request),
            ..Envelope::default()
        };
        self.route_request(
            from,
            envelope::app_of(from).to_string(),
            Kind::View,
            0,
            envelope,
            Entry::default(),
        );
    }

    /// Counts one more message for `address` in the pass that runs, where
    /// one runs: an answer to a call of its own (`answer`), or what another
    /// begins for it. False, and nothing is counted, where the address had
    /// its most of that kind ([`MAX_IN_A_PASS`]).
    fn counted(&mut self, address: &str, answer: bool) -> bool {
        let Some(pass) = self.pass.as_mut() else {
            return true;
        };
        let count = match answer {
            true => &mut pass.answered,
            false => &mut pass.begun,
        };
        match count.get_mut(address) {
            Some(handed) if *handed >= MAX_IN_A_PASS => false,
            Some(handed) => {
                *handed += 1;
                true
            }
            None => {
                count.insert(address.to_string(), 1);
                true
            }
        }
    }

    /// Whether no module is started at `address` in the pass that runs:
    /// its module was ended for this pass, or the address had its most of
    /// what others begin for it, so that a new start's login could not be
    /// handed.
    fn not_started_in_this_pass(&self, address: &str) -> bool {
        self.pass.as_ref().map_or(false, |pass| {
            pass.stopped.contains(address)
                || pass
                    .begun
                    .get(address)
                    .map_or(false, |handed| *handed >= MAX_IN_A_PASS)
        })
    }

    /// `envelope` is one more message of its kind for the module at
    /// `address` in this pass ([`MAX_IN_A_PASS`]): it is not delivered.
    fn one_more(&mut self, address: &str, envelope: Envelope) {
        // An answer to a call of its own: the module is ended.
        if envelope.in_reply_to.is_some() {
            return self.stop_for_the_pass(address);
        }
        // A request: refused to its sender in words. The module goes on.
        if envelope.request != 0 {
            return self.fail(envelope.request, &no_more_requests(address));
        }
        // A notification: the log says so, and the module goes on. One it
        // sent to itself ends it.
        self.log.push(not_delivered(&envelope.from, address));
        if envelope.from == address {
            self.stop_for_the_pass(address);
        }
    }

    /// Ends the module at `address` for this pass, as after a failed
    /// delivery: more than a pass hands a module answered its own calls,
    /// or it sent itself more than a pass hands it ([`MAX_IN_A_PASS`]).
    fn stop_for_the_pass(&mut self, address: &str) {
        let Some(member) = self.members.get_mut(address) else {
            return;
        };
        member.dead = true;
        if let Some(pass) = self.pass.as_mut() {
            pass.stopped.insert(address.to_string());
        }
        self.log.push(format!(
            "{address} stopped: more than {MAX_IN_A_PASS} messages were for it in one pass"
        ));
        self.end_instance(
            address,
            &failure(
                kind::INSTANCE_ENDED,
                format!(
                    "the module was stopped: more than {MAX_IN_A_PASS} messages were for it in one pass"
                ),
            ),
        );
    }

    /// Delivers to a member and queues what it sends in turn, each with
    /// what this entry was made for (`entry`). In a pass a member is handed
    /// at most [`MAX_IN_A_PASS`] answers to its own calls and, apart, as
    /// many of what others begin for it.
    fn hand(&mut self, address: &str, envelope: Envelope, entry: Entry) {
        let Some(member) = self.members.get(address) else {
            return;
        };
        if member.dead || member.instance != envelope.instance {
            return;
        }
        if !self.counted(address, envelope.in_reply_to.is_some()) {
            return self.one_more(address, envelope);
        }
        let Some(member) = self.members.get_mut(address) else {
            return;
        };
        match member.module.deliver(&envelope) {
            Ok(sent) => {
                for out in sent {
                    self.queue.push_back((address.to_string(), out, entry));
                }
            }
            Err(error) => {
                member.dead = true;
                self.log.push(format!("{address} stopped: {error:#}"));
                self.end_instance(
                    address,
                    &failure(kind::INSTANCE_ENDED, "the module stopped"),
                );
            }
        }
    }

    /// A message to a view or a plugin from the host itself (a key, a
    /// resize): a notification, from `host`.
    pub fn notify(&mut self, address: &str, method: &str, body: Vec<u8>) {
        let Some(instance) = self.instance_of(address) else {
            return;
        };
        let envelope = Envelope {
            instance,
            from: HOST.to_string(),
            to: address.to_string(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(address, envelope, Entry::default());
    }

    /// A request made from outside any module, as `from` (`psicl call` asks
    /// as the app's own view). Its reply comes out of [`Broker::take_outside`]
    /// with `in_reply_to` the number returned here.
    pub fn request_as(&mut self, from: &str, to: &str, method: &str, body: Vec<u8>) -> u64 {
        self.request_as_sent(
            from,
            Envelope {
                to: to.to_string(),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
        )
    }

    /// [`Broker::request_as`] for a requester that hands on WHAT A MODULE
    /// OF ITS OWN SENT (a host that runs its terminals' views outside the
    /// broker): `sent` is that module's envelope. Whom it is for, its
    /// method, its body AND EVERYTHING ELSE A MODULE WRITES ON A REQUEST
    /// (the accounts it lends) go in as the module wrote them, so the one
    /// look at them is the look every member's envelope gets
    /// ([`LENDS_NOT_BUILT`]): a host that passed on the address, the method
    /// and the body alone would drop the rest unseen. What the broker
    /// writes is written here whatever the module put there: the number,
    /// and nothing of whose start it is, whom it answers, whom it is from,
    /// what it is served for or where its chain began.
    ///
    /// EVERY MEMBER OF AN ENVELOPE IS NAMED HERE, where `sent` is taken
    /// apart and where what goes on is built, and none is passed by `..`:
    /// a member the library adds to an envelope does not compile here
    /// until this function says which side writes it.
    pub fn request_as_sent(&mut self, from: &str, sent: Envelope) -> u64 {
        self.request_under(from, sent, None)
    }

    /// [`Broker::request_as_sent`], with what the request's chain is held
    /// to where it only reads (`reads`): the request is routed in an entry
    /// that says so, and its record keeps it ([`Pending::reads`]).
    fn request_under(&mut self, from: &str, sent: Envelope, reads: Option<Reads>) -> u64 {
        self.next_id += 1;
        let local = self.next_id;
        let Envelope {
            // The module's, as it wrote them.
            to,
            method,
            body,
            lends,
            // The broker's: what the module put there is read by nobody.
            instance: _,
            request: _,
            in_reply_to: _,
            from: _,
            on_behalf_of: _,
            origin: _,
        } = sent;
        let envelope = Envelope {
            instance: 0,
            request: local,
            in_reply_to: None,
            from: String::new(),
            to,
            method,
            body,
            on_behalf_of: None,
            origin: None,
            lends,
        };
        self.route_request(
            from,
            envelope::app_of(from).to_string(),
            Kind::View,
            0,
            envelope,
            Entry { reads },
        );
        local
    }

    /// Answers a host call: `method` is `ok`, `error` or `next` (more follow).
    ///
    /// NOT A TRANSACTION'S: the result of a call handed out as [`SUBMIT`]
    /// comes by one door, [`Broker::host_applied`], on every host. An `ok`
    /// or a `next` for one is refused here: the plugin that submitted is
    /// failed in words, and nothing the host passed reaches it. (An error
    /// for one is an error, by this door or by [`Broker::host_fail`].)
    ///
    /// NOR A SHOW'S: a show that was handed out ([`SHOW`]) is answered by
    /// where it was taken ([`Broker::show_taken`]), on every host. An `ok`
    /// or a `next` for one is refused here in the same way, and its
    /// tickets never open. (An error for one is the host's refusal.)
    pub fn host_reply(&mut self, id: u64, method: &str, body: Vec<u8>) {
        if method != ERROR && self.handed_out_as_submit(id) {
            self.counters.refused += 1;
            return self.host_fail(id, &not_a_result(SUBMIT_BY_APPLIED));
        }
        if method != ERROR && self.tickets.handed_out(id) {
            self.counters.refused += 1;
            return self.host_fail(id, &not_a_result(SHOW_BY_TAKEN));
        }
        self.reply(HOST, id, method, body);
    }

    pub fn host_fail(&mut self, id: u64, why: &str) {
        self.reply(HOST, id, ERROR, psio::to_pssz(&why.to_string()));
    }

    /// The host call `id` is open and was handed out as a transaction.
    fn handed_out_as_submit(&self, id: u64) -> bool {
        self.submits.contains_key(&id) && self.pending.contains_key(&id)
    }

    /// THE ANSWER TO A TRANSACTION, on every host: `applied` is one packed
    /// `psibase_client_plugin::host::Applied`, read strictly (`strict`). It
    /// is handed to the plugin that submitted as the host gave it, byte
    /// for byte.
    ///   - `id` is no open host call: nothing is delivered (an answer that
    ///     came late is counted, as any is), and that is no error;
    ///   - `id` is an open host call that was not handed out as a
    ///     transaction, or the bytes are not that record: the module that
    ///     asked is failed in words, and the words are the error here,
    ///     for the host's own log.
    pub fn host_applied(&mut self, id: u64, applied: Vec<u8>) -> std::result::Result<(), String> {
        match self.pending.get(&id) {
            None => {
                self.counters.stale_replies += 1;
                return Ok(());
            }
            Some(open) if open.callee != HOST => {
                // Not a call to the host: not the host's to answer.
                self.counters.refused += 1;
                return Ok(());
            }
            Some(_) => {}
        }
        let read = if self.handed_out_as_submit(id) {
            strict::<Applied>(&applied).map(|_| ())
        } else {
            Err(APPLIED_FOR_SUBMIT.to_string())
        };
        match read {
            Ok(()) => {
                self.reply(HOST, id, OK, applied);
                Ok(())
            }
            Err(why) => {
                self.counters.refused += 1;
                self.host_fail(id, &not_a_result(&why));
                Err(why)
            }
        }
    }

    /// Whether a host call is still wanted (its asker has not ended).
    pub fn is_open(&self, id: u64) -> bool {
        self.pending.contains_key(&id)
    }

    /// THE CALLS TO THE HOST THAT ARE OPEN, each with the method its module
    /// made it with, in the order they were made: what some module still
    /// waits for the host to answer. A transaction the broker holds (for
    /// who bills it, its fuel, its verify services) is among them, under
    /// the method its plugin submitted it with: its call is open until
    /// the host has answered it.
    pub fn open_host_calls(&self) -> Vec<(u64, String)> {
        let mut open: Vec<(u64, String)> = self
            .pending
            .iter()
            .filter_map(|(id, pending)| pending.host.clone().map(|method| (*id, method)))
            .collect();
        open.sort();
        open
    }

    /// Whether a request waits IN THE BROKER for something that is no open
    /// call to the host: for a plugin the host was asked to load
    /// ([`LOAD_PLUGIN`]), or for a person's decision in a view that was
    /// presented to them.
    pub fn waits_beside_the_host(&self) -> bool {
        !self.load_parked.is_empty() || self.pending.values().any(|open| open.parked.is_some())
    }

    fn fail(&mut self, id: u64, why: &str) {
        let Some(callee) = self.pending.get(&id).map(|p| p.callee.clone()) else {
            return;
        };
        self.reply(&callee, id, ERROR, psio::to_pssz(&why.to_string()));
    }

    /// A reply from `from` to the open request `id`.
    fn reply(&mut self, from: &str, id: u64, method: &str, body: Vec<u8>) {
        let Some(pending) = self.pending.get(&id) else {
            self.counters.stale_replies += 1;
            return;
        };
        if pending.callee != from {
            // Not the one that was asked.
            self.counters.refused += 1;
            return;
        }
        // The broker's own question to the fuel app.
        if self.fuel_waits.contains_key(&id) {
            if method != NEXT {
                let answer = if method == OK {
                    TopUp::Answered
                } else if has_no_top_up(&body) {
                    TopUp::NoSuchMethod
                } else {
                    TopUp::Failed
                };
                self.fuel_answered(id, answer);
            }
            return;
        }
        // One more answer from a MODULE, with more to follow (the host's
        // own services answer as they did): carried only from a module of
        // the contract that carries streams ([`CONTRACT_STREAMS`]) and only
        // to one, an item of at most
        // [`MAX_ITEM_BYTES`]. What is not carried ends the request, in
        // words. The time a request has is for its FIRST answer: once an
        // item was carried the request is timed no more (a live query whose
        // data does not change says nothing, for as long as it is open). It
        // ends when its asker lets go of it, when either side ends, when
        // its callee ends it, or with an item that is not carried.
        if method == NEXT && from != HOST {
            if let Some(why) = self.stream_refusal(id, body.len()) {
                self.counters.refused += 1;
                return self.end_here(id, &why);
            }
            if let Some(pending) = self.pending.get_mut(&id) {
                pending.deadline = 0;
            }
        }
        let Some(pending) = self.pending.get(&id) else {
            return;
        };
        // "The user has to decide first, in my app's view": if that view
        // is being presented, the request waits here for the decision and
        // is then delivered to the callee once more. Its requester hears
        // nothing meanwhile, and does nothing special.
        if method == ERROR && !pending.redelivered && pending.call.is_some() {
            let text = psio::from_pssz::<String>(&body).unwrap_or_default();
            let error = psibase_client_plugin::Error::new(text);
            if let Some((app, request)) = error.needed() {
                if app == from
                    && self
                        .presentations
                        .contains_key(&(app.to_string(), request.to_string()))
                {
                    let request = request.to_string();
                    let deadline = self.now + PRESENTATION_TIMEOUT_MS;
                    let pending = self.pending.get_mut(&id).unwrap();
                    pending.parked = Some(request);
                    pending.refusal = Some(body);
                    pending.deadline = deadline;
                    self.hold(id, deadline);
                    return;
                }
            }
        }
        let pending = if method == NEXT {
            pending.clone()
        } else {
            self.pending.remove(&id).unwrap()
        };
        match self.members.get(&pending.requester) {
            Some(member) => {
                if member.instance != pending.requester_instance {
                    self.pending.remove(&id);
                    self.counters.stale_replies += 1;
                    return;
                }
                let envelope = Envelope {
                    instance: member.instance,
                    in_reply_to: Some(pending.local),
                    from: from.to_string(),
                    to: pending.requester.clone(),
                    method: method.to_string(),
                    body,
                    ..Envelope::default()
                };
                // The ONE answer is an entry that carries what the call is
                // held to: its own record says it, whatever became of the
                // request it was made under. An item of a stream is an
                // entry made for no request: a module's own loop goes on
                // at each, for as long as the stream is open, and is
                // nobody's chain.
                let entry = match method == NEXT {
                    true => Entry::default(),
                    false => Entry {
                        reads: pending.reads,
                    },
                };
                self.hand(&pending.requester, envelope, entry);
            }
            None => self.outside.push(Outside {
                to: pending.requester,
                from: from.to_string(),
                in_reply_to: Some(pending.local),
                method: method.to_string(),
                body,
            }),
        }
    }

    /// The request `id` waits for the user's decision in another app's
    /// view. Neither it nor the requests it was made for (whoever asked
    /// for what led to it, up to the view that started it) are timed as
    /// requests between modules while that lasts: each gets the time a
    /// decision may take, and each requester that is a module is told
    /// (`held`), so that its own clock stops too. They are timed again
    /// when the presentation ends ([`Broker::end_presentation`]).
    ///
    /// `held` IS SAID ONCE FOR EACH TIME A REQUEST COMES TO WAIT: a
    /// requester whose request is held already is not told again, however
    /// often the callee refuses, and whatever else below it comes to wait
    /// meanwhile. A request that went on (`unhold`) and comes to wait
    /// anew is said `held` anew.
    fn hold(&mut self, id: u64, deadline: u64) {
        let mut at = Some(id);
        let mut told = Vec::new();
        for _ in 0..32 {
            let Some(pending) = at.and_then(|id| self.pending.get_mut(&id)) else {
                break;
            };
            if pending.deadline != 0 {
                pending.deadline = pending.deadline.max(deadline);
            }
            if !std::mem::replace(&mut pending.held, true) {
                told.push((
                    pending.requester.clone(),
                    pending.requester_instance,
                    pending.local,
                    pending.reads,
                ));
            }
            at = pending.parent;
        }
        for (requester, instance, local, reads) in told {
            let envelope = Envelope {
                instance,
                in_reply_to: Some(local),
                from: HOST.to_string(),
                to: requester.clone(),
                method: HELD.to_string(),
                ..Envelope::default()
            };
            // (An outside requester has no clock of the broker's kind.)
            // As the one answer is, `held` is an entry that carries what
            // the call is held to.
            self.hand(&requester, envelope, Entry { reads });
        }
    }

    /// `why` is answered to `sender` for what it sent (`envelope`), which
    /// is carried no further; a notification is answered nothing. `held_to`
    /// is what the refused call is held to ([`Entry`]): its answer is an
    /// entry that carries the same, as the one answer of a call that was
    /// carried is. (Otherwise a module steps out of a chain by a call it
    /// knows is refused.)
    fn refuse(
        &mut self,
        sender: &str,
        instance: u64,
        envelope: &Envelope,
        why: &str,
        held_to: Entry,
    ) {
        self.counters.refused += 1;
        if envelope.request == 0 {
            self.log.push(format!(
                "{sender}: {} to {} refused: {why}",
                envelope.method, envelope.to
            ));
            return;
        }
        let reply = Outside {
            to: sender.to_string(),
            from: HOST.to_string(),
            in_reply_to: Some(envelope.request),
            method: ERROR.to_string(),
            body: psio::to_pssz(&why.to_string()),
        };
        if self.members.contains_key(sender) {
            let envelope = Envelope {
                instance,
                in_reply_to: reply.in_reply_to,
                from: reply.from,
                to: reply.to,
                method: reply.method,
                body: reply.body,
                ..Envelope::default()
            };
            self.hand(sender, envelope, held_to);
        } else {
            self.outside.push(reply);
        }
    }

    /// FOR WHOM A MODULE ASKS: the one rule for everything the broker
    /// allows by who is asking. `sender` is a module of `app`, and this is
    /// about what it sends now.
    ///   - A view: [`Asker::OwnView`]; it is the app's view.
    ///   - A plugin that serves a request: by WHO SENT THAT REQUEST.
    ///     Which request it serves is `serving`: the one its message names
    ///     (`on_behalf_of`), taken only if the broker's record says this
    ///     plugin is the one to answer it. Who sent it is the broker's own
    ///     record ([`Pending::requester`]: the address the broker stamped
    ///     as its `from`), never anything a module says. Sent by
    ///     `<app>/view`: [`Asker::OwnView`]. Sent by anybody else (another
    ///     app's plugin, the host): [`Asker::Another`], also when the app's
    ///     own view began the chain: `origin` is the app of the view at
    ///     the root, not who asks.
    ///   - A plugin that serves no request: [`Asker::Nobody`]. (No module
    ///     can put a plugin there: a plugin is given another app's
    ///     plugin's REQUESTS only, never its notifications.)
    /// WHERE IT DECIDES:
    ///   - a transaction is not asked about only for [`Asker::OwnView`]
    ///     ([`must_confirm`]); the word of joined plugins counts, and
    ///     evidence rides, only then (`hand_to_driver`, `submit_with`);
    ///   - the app's key is used, its data sealed and opened and its key
    ///     queued to be published ([`APP_DECAP`], [`APP_SIGN`],
    ///     [`APP_SEAL`], [`APP_OPEN`], [`APP_PUBLISH`]) for
    ///     [`Asker::OwnView`] and for [`Asker::Nobody`], never for
    ///     [`Asker::Another`];
    ///   - and it is said to the host with every call ([`HostCall::asker`]).
    fn asker_of(&self, sender: &str, app: &str, kind: Kind, serving: Option<u64>) -> Asker {
        if kind == Kind::View {
            return Asker::OwnView;
        }
        match serving.and_then(|id| self.pending.get(&id)) {
            None => Asker::Nobody,
            Some(served) if sender == app && served.requester == envelope::view_address(app) => {
                Asker::OwnView
            }
            Some(_) => Asker::Another,
        }
    }

    /// The view's request at the root of the chain the open request
    /// `serving` belongs to: see [`HostCall::root`].
    fn root_of(&self, serving: Option<u64>) -> u64 {
        self.top_of(serving, |open| open.parent)
            .map_or(0, |top| top.local)
    }

    /// The entry that carries what the open request `request` is held to,
    /// as its own record says it ([`Pending::reads`]): the one the broker
    /// makes to deliver that request, and what an envelope that names it
    /// is held to. Nothing is read from a request further up.
    fn entry_for(&self, request: u64) -> Entry {
        Entry {
            reads: self.pending.get(&request).and_then(|open| open.reads),
        }
    }

    /// From the open request `from` up, by `up` of each, to the one no
    /// other stands above: the view's request at the top. None where no
    /// view made it, and where a request on the way is over.
    fn top_of(&self, from: Option<u64>, up: fn(&Pending) -> Option<u64>) -> Option<&Pending> {
        let mut id = from?;
        // A chain is as deep as plugins call plugins; the bound is against a loop that cannot be.
        for _ in 0..64 {
            let pending = self.pending.get(&id)?;
            match up(pending) {
                Some(up) => id = up,
                None => return Some(pending).filter(|top| envelope::is_view(&top.requester)),
            }
        }
        None
    }

    /// Routes a request or notification from `sender`, which sent it in
    /// the entry `entry`.
    fn route_request(
        &mut self,
        sender: &str,
        app: String,
        kind: Kind,
        instance: u64,
        envelope: Envelope,
        entry: Entry,
    ) {
        // The request the sender is serving, if it says one that is its own.
        let serving = envelope
            .on_behalf_of
            .filter(|id| self.pending.get(id).map_or(false, |p| p.callee == sender));
        // WHAT THIS ENVELOPE IS HELD TO, BY VALUE: what the record of that
        // request says, or else what the entry it was sent in carries. A
        // record made for it takes the same ([`Pending::reads`]), and so
        // does the entry of its refusal.
        let held_to = match serving {
            Some(served) => self.entry_for(served),
            None => entry,
        };
        // AN ENVELOPE THAT LENDS IS DELIVERED TO NOBODY, whoever it is for:
        // every envelope a module is handed is built here afresh and lends
        // nothing, so one that was only read would lose its list unseen.
        if envelope.lends.is_some() {
            return self.refuse(sender, instance, &envelope, LENDS_NOT_BUILT, held_to);
        }
        // AND SO IS A MODULE'S `last_say`: the client alone asks it.
        if envelope.method == LAST_SAY {
            return self.refuse(
                sender,
                instance,
                &envelope,
                LAST_SAY_IS_THE_CLIENTS,
                held_to,
            );
        }
        // On whose behalf: a view's requests are its own app's; a plugin's
        // are whoever's the request it is serving was.
        let origin = match kind {
            Kind::View => app.clone(),
            Kind::Plugin => envelope
                .on_behalf_of
                .and_then(|id| self.pending.get(&id))
                .filter(|p| p.callee == sender)
                .map(|p| p.origin.clone())
                .unwrap_or_else(|| app.clone()),
        };
        let root = self.root_of(serving);
        let asker = self.asker_of(sender, &app, kind, serving);
        let to = envelope.to.clone();
        if to == HOST && envelope.request == 0 && envelope.method == CANCEL {
            // A request of the sender's own that it no longer wants (a
            // stream it let go of): forgotten here, so that what still
            // comes for it is dropped, and whoever feeds it is told to
            // stop: the host, or the module that serves it.
            let Ok(local) = psio::from_pssz::<u64>(&envelope.body) else {
                return;
            };
            let found = self
                .pending
                .iter()
                .find(|(_, p)| {
                    p.requester == sender && p.requester_instance == instance && p.local == local
                })
                .map(|(id, p)| (*id, p.callee.clone()));
            if let Some((id, callee)) = found {
                self.pending.remove(&id);
                if callee != HOST {
                    self.tell_withdrawn(&callee, id);
                    return;
                }
                self.host_calls.push(HostCall {
                    id,
                    from: sender.to_string(),
                    app,
                    kind,
                    origin,
                    root,
                    asker,
                    method: CANCELLED.to_string(),
                    body: Vec::new(),
                    notification: true,
                    confirm: false,
                    under: None,
                    joined: Vec::new(),
                    fuel: 0,
                });
            }
            return;
        }
        if to == HOST {
            let notification = envelope.request == 0;
            let mut id = 0;
            if !notification {
                self.next_id += 1;
                id = self.next_id;
                self.pending.insert(
                    id,
                    Pending {
                        requester: sender.to_string(),
                        requester_instance: instance,
                        local: envelope.request,
                        callee: HOST.to_string(),
                        origin: origin.clone(),
                        deadline: 0,
                        parent: serving,
                        reads: held_to.reads,
                        call: None,
                        parked: None,
                        refusal: None,
                        held: false,
                        redelivered: false,
                        host: Some(envelope.method.clone()),
                    },
                );
            }
            let call = HostCall {
                id,
                from: sender.to_string(),
                app,
                kind,
                origin,
                root,
                asker,
                method: envelope.method,
                body: envelope.body,
                notification,
                confirm: false,
                under: None,
                joined: Vec::new(),
                fuel: 0,
            };
            // A CHAIN THAT ONLY READS ([`Broker::request_as_reads`]): the
            // call is looked up in the one table BY WHAT IT IS HELD TO:
            // what the record of the request the module names says, where
            // that is an open request of its own, otherwise what THE
            // ENTRY IT WAS SENT IN carries. So a plugin the marked chain
            // reaches is held as the plugin the view asked is, and
            // leaving the member out changes nothing. A call the table
            // does not let through is refused here, before anything of it
            // is read and before any host is handed it.
            //
            // BY VALUE, and so whatever is over by now: the request the
            // module was entered for (it answered first), and the view's
            // request above the one it names (a plugin that another asked
            // under a read, which answered its page since). The record and
            // the entry say the mark themselves; nothing is looked up from
            // a request further up, where a record that is gone would say
            // "no mark" and the call would be handed on.
            //
            // The rule guards what a show or the dock's read CAUSES. HELD
            // BY NOTHING, THOUGH A READ MAY STAND BEHIND IT: what a plugin
            // sends at an entry made for no request (an item of a stream,
            // a notification it sent itself), and a request it makes
            // there to another plugin. A plugin that uses its own app's
            // keys at such an entry may use them by itself at any time;
            // this is no wall against it.
            let mark = held_to.reads.map(|reads| reads.mark);
            if let Some(mark) = mark.filter(|mark| crate::show::refused(*mark, &call.method)) {
                self.counters.refused += 1;
                let why = format!("{}: {}", call.method, mark.words());
                self.fail(call.id, &failure(kind::HOST, why));
                return;
            }
            // Transactions are the broker's own: who may add what is policy.
            if kind == Kind::Plugin
                && matches!(
                    call.method.as_str(),
                    "submit"
                        | "submit_with"
                        | "submit_under"
                        | "tx_open"
                        | "tx_callers"
                        | "tx_add"
                        | "tx_add_allowed"
                        | "tx_prove"
                        | "tx_submit"
                        | "tx_drop"
                )
            {
                return self.transaction(call, instance, serving);
            }
            // A plugin's runtime says its state changed: the landing
            // page's plugin is told which app's, by the broker's word, so
            // that it asks that app's card again (nothing polls). Nobody
            // else is told, and nothing is told when no landing page runs.
            if kind == Kind::Plugin
                && call.notification
                && call.method == psibase_client_plugin::card::CHANGED
            {
                let landing = psibase_client_plugin::card::LANDING;
                if call.app != landing {
                    if let Some(instance) = self.instance_of(landing).filter(|_| self.has(landing))
                    {
                        let told = Envelope {
                            instance,
                            from: call.from.clone(),
                            to: landing.to_string(),
                            method: psibase_client_plugin::card::CHANGED.to_string(),
                            body: psio::to_pssz(&(call.app.clone(),)),
                            ..Envelope::default()
                        };
                        self.hand(landing, told, Entry::default());
                    }
                }
                return;
            }
            // Presenting a view is the broker's too: whose, and for whom.
            if matches!(call.method.as_str(), "present" | "dismiss") {
                return self.presentation(call, serving);
            }
            // And whose key in which app the vault is asked to use.
            if matches!(
                call.method.as_str(),
                APP_DECAP | APP_SIGN | APP_PUB | APP_XPUB
            ) {
                return self.app_key_call(call);
            }
            // And whose data the vault is asked to seal or open: the asking module's own app's.
            if matches!(call.method.as_str(), APP_SEAL | APP_OPEN) {
                return self.app_seal_call(call);
            }
            if matches!(call.method.as_str(), SEALED_RUN | SEALED_RUN_SHARED) {
                return self.sealed_run_call(call);
            }
            // And whose key is queued to be published: the app's own, asked by its own view's chain.
            if call.method == APP_PUBLISH {
                return self.app_publish_call(call);
            }
            // And who has the vault make, answer or open an ask: the key directory's plugin, nobody else's.
            if matches!(call.method.as_str(), KEY_ASK | KEY_ANSWER | KEY_ANSWER_OPEN) {
                return self.key_ask_call(call);
            }
            // THE HOST CALL `submit` IS THE BROKER'S OWN: what it hands a
            // host for a transaction a plugin sent, with a body the broker
            // made. A module's own call by that name is never handed on (a
            // plugin's is a transaction, above; what comes here is a
            // view's, with a body the view wrote): a host reads who sends
            // and what from that body, and only the broker writes it.
            if call.method == SUBMIT {
                self.counters.refused += 1;
                if !call.notification {
                    self.fail(
                        call.id,
                        &failure(
                            kind::HOST,
                            format!("{SUBMIT}: a transaction is sent by an app's plugin: a view asks its plugin for it"),
                        ),
                    );
                }
                return;
            }
            // A show of stored actions is the broker's to take: from whom,
            // within which bounds, and whose each action is.
            if call.method == SHOW {
                return self.show_call(call, serving);
            }
            // Which stored action a plugin is to show is the broker's to
            // answer, by the ticket of the call it is asked in.
            if call.method == SHOWN {
                return self.shown_call(call, serving);
            }
            // WHO SIGNS IS NO MODULE'S TO ASK. A module that asks is
            // answered what a host without the call answers, in the
            // plugin library's words for it, and no host is handed it: so
            // every host answers the same.
            // (A notification is under no number, and nobody is answered:
            // `fail` does nothing for a number that is not an open call.)
            if call.method == WHO_SIGNS {
                self.counters.refused += 1;
                let why = psibase_client_plugin::Error::unknown_method(&call.method);
                self.fail(call.id, why.message());
                return;
            }
            // A TABLE CALL IS READ HERE, ONCE, FOR EVERY HOST, and held to
            // the mosts of table_bounds.rs. One that is over a most, or
            // that does not read as the call, is refused to the module in
            // words; no host is handed it, so nothing of it is written.
            if let Some(why) = crate::table_bounds::refusal(&call.method, &call.body) {
                self.counters.refused += 1;
                self.fail(call.id, &failure(kind::HOST, why));
                return;
            }
            self.host_calls.push(call);
            return;
        }
        if to == VIEWS {
            // An event: from a plugin to its own app's views, nobody else's.
            if kind != Kind::Plugin || envelope.request != 0 {
                return self.refuse(
                    sender,
                    instance,
                    &envelope,
                    "only a plugin's events go to views",
                    held_to,
                );
            }
            let view = envelope::view_address(&app);
            if self.listening.contains(&app) {
                self.outside.push(Outside {
                    to: view.clone(),
                    from: sender.to_string(),
                    in_reply_to: None,
                    method: envelope.method.clone(),
                    body: envelope.body.clone(),
                });
            }
            if let Some(view_instance) = self.instance_of(&view) {
                let event = Envelope {
                    instance: view_instance,
                    from: sender.to_string(),
                    to: view.clone(),
                    method: envelope.method,
                    body: envelope.body,
                    ..Envelope::default()
                };
                self.hand(&view, event, Entry::default());
            }
            return;
        }
        // The vault is nobody's to address: only the broker has something
        // sent to it (`sign`).
        if to == VAULT {
            return self.refuse(
                sender,
                instance,
                &envelope,
                "the vault is not a module's to reach: only the broker talks to it",
                held_to,
            );
        }
        // To an app's plugin.
        if envelope::is_view(&to) || to.is_empty() {
            return self.refuse(
                sender,
                instance,
                &envelope,
                "a view is not called; its plugin emits events to it",
                held_to,
            );
        }
        if kind == Kind::View && to != app {
            return self.refuse(
                sender,
                instance,
                &envelope,
                "a view talks only to its own app's plugin",
                held_to,
            );
        }
        // A plugin ASKS another app's plugin: a request, which the broker
        // records with who sent it. A notification has no record, and what
        // a plugin does on one it does for nobody ([`Asker::Nobody`]).
        if kind == Kind::Plugin && to != app && envelope.request == 0 {
            return self.refuse(
                sender,
                instance,
                &envelope,
                "a plugin asks another app's plugin with a request: a notification is not delivered",
                held_to,
            );
        }
        if !self.has(&to) {
            // Before anything is fetched for a name a module gave: it must be an account's.
            if !valid_app(&to) {
                return self.refuse(
                    sender,
                    instance,
                    &envelope,
                    &format!("{to:?} is not an account's name"),
                    held_to,
                );
            }
            // No module is started in this pass where one was ended for
            // it, or where the address had its most of what others begin
            // for it ([`MAX_IN_A_PASS`]): what is for it is one more, and
            // nothing is loaded.
            if self.not_started_in_this_pass(&to) {
                if envelope.request == 0 {
                    self.log.push(not_delivered(sender, &to));
                    return;
                }
                return self.refuse(sender, instance, &envelope, &no_more_requests(&to), held_to);
            }
            // A host that adds plugins in its own time is asked, and the call waits
            // (`set_host_loads_plugins`). Only for an app nothing was ever started
            // for: a plugin that stopped is not started again by being addressed.
            if self.loader.is_none() && self.host_loads_plugins && !self.members.contains_key(&to) {
                return self.await_plugin(sender, instance, to, serving, held_to, envelope);
            }
            // Loaded when first addressed.
            let loaded = match self.loader.as_mut() {
                Some(loader) => loader(&to),
                None => Err(anyhow::anyhow!("no client plugin {to}")),
            };
            match loaded {
                Ok(module) => {
                    // (Not added: no number could be made for the name. The
                    // caller is answered, in the words of the check above.)
                    if !self.add_plugin(&to, module) {
                        return self.refuse(
                            sender,
                            instance,
                            &envelope,
                            &format!("{to:?} is not an account's name"),
                            held_to,
                        );
                    }
                }
                Err(error) => {
                    return self.refuse(sender, instance, &envelope, &format!("{error:#}"), held_to)
                }
            }
        }
        let Some(target_instance) = self.instance_of(&to) else {
            return;
        };
        let mut id = 0;
        // A notification is delivered in an entry made for no request,
        // whatever its sender was entered for, and carries nothing.
        let mut made = Entry::default();
        if envelope.request != 0 {
            self.next_id += 1;
            id = self.next_id;
            self.pending.insert(
                id,
                Pending {
                    requester: sender.to_string(),
                    requester_instance: instance,
                    local: envelope.request,
                    callee: to.clone(),
                    origin: origin.clone(),
                    deadline: self.now + REQUEST_TIMEOUT_MS,
                    parent: serving,
                    reads: held_to.reads,
                    call: Some((envelope.method.clone(), envelope.body.clone())),
                    parked: None,
                    refusal: None,
                    held: false,
                    redelivered: false,
                    host: None,
                },
            );
            // A request is delivered in an entry that carries what the
            // request is held to: what the envelope that made it was.
            made = held_to;
        }
        let delivered = Envelope {
            instance: target_instance,
            request: id,
            in_reply_to: None,
            from: sender.to_string(),
            to: to.clone(),
            method: envelope.method,
            body: envelope.body,
            on_behalf_of: None,
            origin: Some(origin),
            // Never delivered: a request that lends is refused where it
            // comes in (`LENDS_NOT_BUILT`).
            lends: None,
        };
        self.hand(&to, delivered, made);
    }

    /// `present` and `dismiss`: a plugin has its own app's view brought to
    /// the front for a decision, and says when the decision is made.
    fn presentation(&mut self, mut call: HostCall, serving: Option<u64>) {
        let id = call.id;
        let answer = |broker: &mut Broker, result: std::result::Result<(), String>| {
            if id != 0 {
                match result {
                    Ok(()) => broker.reply(HOST, id, OK, Vec::new()),
                    Err(why) => broker.reply(HOST, id, ERROR, psio::to_pssz(&why)),
                }
            }
        };
        if call.kind != Kind::Plugin {
            self.counters.refused += 1;
            return answer(
                self,
                Err("a view is presented at its plugin's asking, not its own".to_string()),
            );
        }
        if call.method == "present" {
            let Ok(a) = psio::from_pssz::<args::present>(&call.body) else {
                return answer(self, Err("present: bad arguments".to_string()));
            };
            // Who asked: the sender of the request the plugin is serving,
            // by the broker's own record of it. (None: the plugin's own.)
            let asker = serving
                .and_then(|r| self.pending.get(&r))
                .map(|p| envelope::app_of(&p.requester).to_string())
                .unwrap_or_else(|| call.app.clone());
            let presentation = Presentation {
                // A plugin presents its OWN app's view: there is no way to name another.
                app: call.app.clone(),
                route: a.route,
                request: a.request.clone(),
                asker,
                origin: call.origin.clone(),
            };
            call.method = PRESENT.to_string();
            call.body = psio::to_pssz(&presentation);
            if self.presents_own_only
                && call.origin != call.app
                && !self.shown_roots.contains(&call.root)
            {
                // Another app's view started this, and this host shows a
                // view only to the user who is in its app: NOT a
                // presentation. Nothing is recorded, so nothing is ever
                // held for it, whatever the host says afterwards; the
                // host has nothing to answer (it may tell that app's open
                // views that a request waits), and the plugin hears now.
                let why = format!(
                    "host: {}'s view is not shown while the user is in {}: the request waits in {}, and the caller is told so with its id",
                    call.app, call.origin, call.app
                );
                self.host_calls.push(HostCall {
                    id: 0,
                    notification: true,
                    ..call
                });
                return answer(self, Err(why));
            }
            self.presentations
                .insert((call.app.clone(), a.request), presentation.clone());
            // The host shows it, and answers whether it could.
            self.host_calls.push(call);
            return;
        }
        let Ok(a) = psio::from_pssz::<args::dismiss>(&call.body) else {
            return answer(self, Err("dismiss: bad arguments".to_string()));
        };
        self.end_presentation(&call.app.clone(), &a.request);
        // The host goes back to what was in front.
        let app = call.app.clone();
        self.host_calls.push(HostCall {
            id: 0,
            notification: true,
            method: DISMISS.to_string(),
            body: psio::to_pssz(&Presentation {
                app,
                request: a.request,
                ..Presentation::default()
            }),
            ..call
        });
        answer(self, Ok(()));
    }

    /// A presentation is over because its plugin said the decision is made
    /// (`dismiss`): the requests that waited for it are delivered to the
    /// plugin once more, as they were, and its answer now is the caller's.
    /// (Ended by the host with nothing decided:
    /// [`Broker::presentation_undecided`].)
    pub fn end_presentation(&mut self, app: &str, request: &str) {
        if self
            .presentations
            .remove(&(app.to_string(), request.to_string()))
            .is_none()
        {
            return;
        }
        let Some(instance) = self.instance_of(app) else {
            return;
        };
        let now = self.now;
        let mut again = Vec::new();
        for (id, pending) in self.pending.iter_mut() {
            if pending.callee == app && pending.parked.as_deref() == Some(request) {
                pending.parked = None;
                pending.redelivered = true;
                pending.deadline = now + REQUEST_TIMEOUT_MS;
                if let Some((method, body)) = pending.call.clone() {
                    again.push(Envelope {
                        instance,
                        request: *id,
                        in_reply_to: None,
                        from: pending.requester.clone(),
                        to: app.to_string(),
                        method,
                        body,
                        on_behalf_of: None,
                        origin: Some(pending.origin.clone()),
                        lends: None,
                    });
                }
            }
        }
        again.sort_by_key(|e| e.request);
        self.unhold();
        for envelope in again {
            let entry = self.entry_for(envelope.request);
            self.hand(app, envelope, entry);
        }
    }

    /// A presentation ends WITHOUT A DECISION, by the host's word: the view
    /// could not be shown, or it was shown and the user left it, or the
    /// terminal it was shown at is gone. Nobody decided anything, so the
    /// plugin has nothing new to say and NOTHING is delivered to it a
    /// second time (its handler has side effects). A request that was
    /// parked for the presentation is answered to its requester with the
    /// refusal it was parked with, as the plugin sent it, once. A plugin
    /// that awaits `present` and hears that the view was not shown has
    /// nothing parked: its refusal then goes straight through. Harmless
    /// for a pair that is not open. (Only the plugin's own `dismiss`, which
    /// says a decision WAS made, has the call delivered once more:
    /// [`Broker::end_presentation`].)
    pub fn presentation_undecided(&mut self, app: &str, request: &str) {
        if self
            .presentations
            .remove(&(app.to_string(), request.to_string()))
            .is_none()
        {
            return;
        }
        let mut released = Vec::new();
        for (id, pending) in self.pending.iter_mut() {
            if pending.callee == app && pending.parked.as_deref() == Some(request) {
                pending.parked = None;
                // (Never asked again for this request: what comes is its answer.)
                pending.redelivered = true;
                released.push((*id, pending.refusal.take().unwrap_or_default()));
            }
        }
        released.sort_by_key(|(id, _)| *id);
        self.unhold();
        for (id, refusal) in released {
            self.reply(app, id, ERROR, refusal);
        }
    }

    /// What was held for a presentation that is over is a request between
    /// modules again, with a request's time from now (unless something
    /// else still holds it).
    fn unhold(&mut self) {
        let now = self.now;
        let mut still = std::collections::HashSet::new();
        for (id, pending) in self.pending.iter() {
            if pending.parked.is_some() {
                let mut at = Some(*id);
                for _ in 0..32 {
                    let Some(id) = at else { break };
                    still.insert(id);
                    at = self.pending.get(&id).and_then(|p| p.parent);
                }
            }
        }
        for (id, pending) in self.pending.iter_mut() {
            if pending.held && !still.contains(id) {
                pending.held = false;
                if pending.deadline != 0 {
                    pending.deadline = now + REQUEST_TIMEOUT_MS;
                }
            }
        }
    }

    /// Whether the request `id` is `ancestor` or was made, however
    /// indirectly, while serving it.
    fn descends(&self, id: Option<u64>, ancestor: u64) -> bool {
        let mut at = id;
        for _ in 0..32 {
            match at {
                Some(id) if id == ancestor => return true,
                Some(id) => at = self.pending.get(&id).and_then(|p| p.parent),
                None => return false,
            }
        }
        false
    }

    /// The transaction a plugin serving `serving` was asked into: the one
    /// open for the nearest request at or above it in the chain of
    /// requests. Its own, opened for the very request it serves, is not one
    /// it was asked into. At one request, what the plugin serving it opened
    /// is nearer than what the client opened for it (fuel). Two that one
    /// plugin opened for one request cannot be told apart by the chain and
    /// are refused.
    fn callers_transaction(
        &self,
        from: &str,
        instance: u64,
        serving: Option<u64>,
    ) -> std::result::Result<Option<u64>, String> {
        let mut at = serving;
        for _ in 0..32 {
            let Some(id) = at else {
                return Ok(None);
            };
            // What the plugin serving this request opened, then what the
            // client opened for it.
            for by_client in [false, true] {
                let mut open = self.txs.iter().filter(|(_, tx)| {
                    tx.request == Some(id)
                        && (tx.opener == HOST) == by_client
                        && !(at == serving && tx.opener == from && tx.opener_instance == instance)
                });
                match (open.next(), open.next()) {
                    (Some((handle, _)), None) => return Ok(Some(*handle)),
                    (Some((_, tx)), Some(_)) => {
                        return Err(format!(
                            "{} has more than one transaction open for one request: which one is joined cannot be told",
                            tx.opener
                        ))
                    }
                    _ => {}
                }
            }
            at = self.pending.get(&id).and_then(|p| p.parent);
        }
        Ok(None)
    }

    /// A transaction ends with the request its opener was serving, and with
    /// the opener.
    fn sweep_transactions(&mut self) {
        let (pending, members) = (&self.pending, &self.members);
        self.txs.retain(|_, tx| {
            tx.request.map_or(true, |r| pending.contains_key(&r))
                // (The broker's own, held for the fuel app: it ends with its request.)
                && (tx.opener == HOST || members.get(&tx.opener).map_or(false, |m| !m.dead && m.instance == tx.opener_instance))
        });
    }

    /// The transaction services: `submit` (one plugin's actions, at once),
    /// and `tx_open`, `tx_add`, `tx_submit`, `tx_drop` (one transaction
    /// that several plugins add to).
    fn transaction(&mut self, call: HostCall, instance: u64, serving: Option<u64>) {
        self.sweep_transactions();
        let id = call.id;
        let result = self.transaction_step(call, instance, serving);
        if id == 0 {
            return;
        }
        match result {
            Ok(Some(body)) => self.reply(HOST, id, OK, body),
            // Handed to the driver: it answers.
            Ok(None) => {}
            Err(why) => self.reply(HOST, id, ERROR, psio::to_pssz(&why)),
        }
    }

    fn transaction_step(
        &mut self,
        call: HostCall,
        instance: u64,
        serving: Option<u64>,
    ) -> std::result::Result<Option<Vec<u8>>, String> {
        let bad = |e: psio::pssz::PsszError| format!("{}: bad arguments: {e}", call.method);
        const GONE: &str = "no such transaction (it ends with the request it was opened for)";
        // THE SENDING PLUGIN'S APP, by the number kept since the plugin was
        // added: what its actions and its evidence are stamped with and what
        // every rule below compares. No name is turned on a send. (A module
        // that sends is one that was added, so the number is there.)
        let Some(app) = self.number_of(&call.from) else {
            self.counters.refused += 1;
            return Err(format!(
                "{}: no module was added as {}: nothing is taken from it",
                call.method, call.from
            ));
        };
        match call.method.as_str() {
            "submit" => {
                let a: args::submit = psio::from_pssz(&call.body).map_err(bad)?;
                let actions =
                    stamp(app, &call.app, a.actions).inspect_err(|_| self.counters.refused += 1)?;
                let own = all_own(&actions);
                self.hand_to_driver(call, app, actions, own, false, Vec::new())
            }
            "submit_with" => {
                // Evidence: claims and their proofs, on a transaction of
                // the plugin's own service's actions and nobody else's.
                let a: args::submit_with = psio::from_pssz(&call.body).map_err(bad)?;
                if let Some(why) = psibase_client_plugin::host::evidence_out_of_bounds(&a.evidence)
                {
                    self.counters.refused += 1;
                    return Err(why);
                }
                for piece in &a.evidence {
                    if !valid_verifier(piece.verify_service, app) {
                        self.counters.refused += 1;
                        return Err(not_named(piece.verify_service));
                    }
                    if psibase_client_plugin::host::KEY_VERIFIERS.contains(&piece.verify_service) {
                        self.counters.refused += 1;
                        return Err(format!(
                            "{} checks the signatures of accounts: no evidence names it",
                            piece.verify_service
                        ));
                    }
                    // A validator is named only by its own app's plugin,
                    // whatever a host listed.
                    if anothers_validator(piece.verify_service, app) {
                        self.counters.refused += 1;
                        return Err(not_listed(piece.verify_service, &call.app));
                    }
                }
                if !a.evidence.is_empty() {
                    // It rides only on the app's OWN transaction, which
                    // the app's own view asked its plugin for
                    // ([`Broker::asker_of`]): one that would need the
                    // user's word is refused, not asked about.
                    if call.asker != Asker::OwnView {
                        self.counters.refused += 1;
                        return Err(format!(
                            "a transaction with evidence is {}'s own, started in its own view: not on a request {} started, nor on one its own view did not make",
                            call.app, call.origin
                        ));
                    }
                    let Some(allowed) = self.allowed_verifiers.get(&call.app) else {
                        if self.host_lists_verifiers && !call.notification {
                            // The host says which, in its own time: the
                            // transaction waits. Asked once for an app.
                            if !self
                                .verifier_parked
                                .iter()
                                .any(|(parked, _, _)| parked.app == call.app)
                            {
                                self.host_calls.push(HostCall {
                                    id: 0,
                                    from: HOST.to_string(),
                                    app: call.app.clone(),
                                    kind: Kind::Plugin,
                                    origin: call.app.clone(),
                                    root: 0,
                                    asker: Asker::Nobody,
                                    method: VERIFIERS.to_string(),
                                    body: psio::to_pssz(&call.app),
                                    notification: true,
                                    confirm: false,
                                    under: None,
                                    joined: Vec::new(),
                                    fuel: 0,
                                });
                            }
                            self.verifier_parked.push((call, instance, serving));
                            return Ok(None);
                        }
                        self.counters.refused += 1;
                        return Err(format!(
                            "no verify service is known to be {}'s: evidence is refused",
                            call.app
                        ));
                    };
                    if let Some(piece) = a
                        .evidence
                        .iter()
                        .find(|piece| !allowed.contains(&piece.verify_service))
                    {
                        self.counters.refused += 1;
                        return Err(not_listed(piece.verify_service, &call.app));
                    }
                }
                let actions =
                    stamp(app, &call.app, a.actions).inspect_err(|_| self.counters.refused += 1)?;
                // Every piece is this plugin's own.
                let (id, by) = (call.id, vec![app; a.evidence.len()]);
                self.evidence_by.insert(id, by);
                let own = all_own(&actions);
                let handed = self.hand_to_driver(call, app, actions, own, false, a.evidence);
                if handed.is_err() {
                    self.evidence_by.remove(&id);
                }
                handed
            }
            "submit_under" => {
                // The plugin holds the user's earlier word for it (a
                // standing permission, which is the plugin's own saved
                // row: no host keeps a record of it). Its actions are its
                // own service's only, which is all a plugin can speak for.
                let a: args::submit_under = psio::from_pssz(&call.body).map_err(bad)?;
                self.log.push(format!(
                    "{}: a transaction under a permission given before: {}",
                    call.app, a.permission
                ));
                let actions =
                    stamp(app, &call.app, a.actions).inspect_err(|_| self.counters.refused += 1)?;
                // The words, for the host ([`Broker::permission_of`]): the
                // plugin's text, by the call the transaction is handed out
                // as. Nothing here decides by them. (Those of a transaction
                // that is refused here go with its call: `pump`.)
                self.permissions.insert(call.id, a.permission);
                let own = all_own(&actions);
                self.hand_to_driver(call, app, actions, own, true, Vec::new())
            }
            "tx_open" => {
                self.next_id += 1;
                let handle = self.next_id;
                self.txs.insert(
                    handle,
                    Tx {
                        opener: call.from.clone(),
                        opener_instance: instance,
                        request: serving,
                        asker: call.asker,
                        actions: Vec::new(),
                        allowed: Vec::new(),
                        evidence: Vec::new(),
                        by_opener: Vec::new(),
                    },
                );
                Ok(Some(psio::to_pssz(&handle)))
            }
            "tx_callers" => {
                let found = self
                    .callers_transaction(&call.from, instance, serving)
                    .inspect_err(|_| self.counters.refused += 1)?;
                Ok(Some(psio::to_pssz(&found)))
            }
            "tx_add" => {
                let a: args::tx_add = psio::from_pssz(&call.body).map_err(bad)?;
                let allowed = match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener == call.from => tx.opener_instance == instance,
                    // Another plugin: only while it serves a request that
                    // the opener made, directly or not, for this transaction's.
                    Some(tx) => tx.request.map_or(false, |root| {
                        serving.is_some() && self.descends(serving, root)
                    }),
                };
                if !allowed {
                    self.counters.refused += 1;
                    return Err(
                        "this transaction is not yours to add to: its opener did not ask you"
                            .to_string(),
                    );
                }
                let stamped =
                    stamp(app, &call.app, a.actions).inspect_err(|_| self.counters.refused += 1)?;
                let tx = self.txs.get_mut(&a.handle).unwrap();
                if tx.actions.len() + stamped.len() > MAX_ACTIONS {
                    return Err(format!("a transaction has at most {MAX_ACTIONS} actions"));
                }
                // WHO ADDED IT, by the module that sent this (the first arm
                // above: the opener's own, its fronted services' actions
                // included; any other is a plugin that joined).
                let by_opener = tx.opener == call.from;
                tx.by_opener.extend(stamped.iter().map(|_| by_opener));
                tx.allowed.extend(stamped.iter().map(|_| None));
                tx.actions.extend(stamped);
                Ok(Some(Vec::new()))
            }
            // AN ACTION WITH ITS PLUGIN'S WORD THAT THE USER ALLOWED IT
            // (`SharedTransaction::add_allowed`, gofractally/psibase#2463).
            //   - WHO: a plugin that JOINED: serving a request that descends
            //     from the opener's request for this transaction. Never the
            //     opener (its own actions need no word), never on the
            //     broker's own transaction (fuel).
            //   - WHOSE: the action is stamped with the caller's own app, as
            //     every action is (or with a service the caller is the front
            //     of: `stamp`), so the word is about the caller's own
            //     service's action, or its fronted service's, and no other.
            //     No plugin says it for another's.
            //   - WHAT IT DOES: nothing here. Where the transaction leaves
            //     (`tx_submit`), it is not asked about if every action that
            //     is not the opener's carries the word.
            "tx_add_allowed" => {
                let a: args::tx_add_allowed = psio::from_pssz(&call.body).map_err(bad)?;
                let Some(how) = Allowed::from_wire(a.how) else {
                    self.counters.refused += 1;
                    return Err(format!(
                        "{} is not a way the user allows an action that this client knows",
                        a.how
                    ));
                };
                let joined = match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener == HOST => {
                        self.counters.refused += 1;
                        return Err("the client's own transaction takes no word that the user allowed an action".to_string());
                    }
                    Some(tx) if tx.opener == call.from => {
                        self.counters.refused += 1;
                        return Err("the plugin that opened a transaction adds its own actions plainly: the word that the user allowed an action is a joining plugin's".to_string());
                    }
                    Some(tx) => tx.request.map_or(false, |root| {
                        serving.is_some() && self.descends(serving, root)
                    }),
                };
                if !joined {
                    self.counters.refused += 1;
                    return Err(
                        "this transaction is not yours to add to: its opener did not ask you"
                            .to_string(),
                    );
                }
                // (For the log: each method by the text of its number.)
                let said = a
                    .actions
                    .iter()
                    .map(|action| action.method.to_string())
                    .collect::<Vec<_>>()
                    .join(" + ");
                let stamped =
                    stamp(app, &call.app, a.actions).inspect_err(|_| self.counters.refused += 1)?;
                let tx = self.txs.get_mut(&a.handle).unwrap();
                if tx.actions.len() + stamped.len() > MAX_ACTIONS {
                    return Err(format!("a transaction has at most {MAX_ACTIONS} actions"));
                }
                self.log.push(format!(
                    "{}: says the user allowed ({}) {said}",
                    call.app,
                    how.word(),
                ));
                // (Never the opener's: it is refused above.)
                tx.by_opener.extend(stamped.iter().map(|_| false));
                tx.allowed.extend(stamped.iter().map(|_| Some(how)));
                tx.actions.extend(stamped);
                Ok(Some(Vec::new()))
            }
            // EVIDENCE ON A SHARED TRANSACTION (`SharedTransaction::evidence`):
            // a plugin attaches a claim and its proof, and NO action.
            //   - WHO: exactly who may `tx_add`: the opener, or a plugin
            //     serving a request that descends from the opener's request
            //     for this transaction. The handle alone is not enough.
            //   - WHOSE: each piece is stamped with the app of the plugin
            //     that attached it, and its verify service must be on the
            //     host's list for THAT app (its own account or one of its
            //     own package), never a key verifier. A plugin that was
            //     handed a transaction brings only what its own package's
            //     verify service checks.
            //   - HOW MUCH: the bounds are the transaction's, over all who
            //     attach.
            // Whether the transaction is then signed is decided where it
            // leaves (`hand_to_driver`), as for any evidence: only when it
            // needs no question.
            "tx_prove" => {
                let a: args::tx_prove = psio::from_pssz(&call.body).map_err(bad)?;
                let allowed = match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener == call.from => tx.opener_instance == instance,
                    Some(tx) => tx.request.map_or(false, |root| {
                        serving.is_some() && self.descends(serving, root)
                    }),
                };
                if !allowed {
                    self.counters.refused += 1;
                    return Err("this transaction is not yours to attach evidence to: its opener did not ask you".to_string());
                }
                if a.evidence.is_empty() {
                    return Ok(Some(Vec::new()));
                }
                for piece in &a.evidence {
                    if !valid_verifier(piece.verify_service, app) {
                        self.counters.refused += 1;
                        return Err(not_named(piece.verify_service));
                    }
                    if psibase_client_plugin::host::KEY_VERIFIERS.contains(&piece.verify_service) {
                        self.counters.refused += 1;
                        return Err(format!(
                            "{} checks the signatures of accounts: no evidence names it",
                            piece.verify_service
                        ));
                    }
                    // A validator is named only by its own app's plugin,
                    // whatever a host listed.
                    if anothers_validator(piece.verify_service, app) {
                        self.counters.refused += 1;
                        return Err(not_listed(piece.verify_service, &call.app));
                    }
                }
                // The bounds, over what is attached already and this.
                let all: Vec<Evidence> = self.txs[&a.handle]
                    .evidence
                    .iter()
                    .map(|(_, piece)| piece.clone())
                    .chain(a.evidence.iter().cloned())
                    .collect();
                if let Some(why) = psibase_client_plugin::host::evidence_out_of_bounds(&all) {
                    self.counters.refused += 1;
                    return Err(why);
                }
                let Some(listed) = self.allowed_verifiers.get(&call.app) else {
                    if self.host_lists_verifiers && !call.notification {
                        // The host says which, in its own time: the attaching waits. Asked once for an app.
                        if !self
                            .verifier_parked
                            .iter()
                            .any(|(parked, _, _)| parked.app == call.app)
                        {
                            self.host_calls.push(HostCall {
                                id: 0,
                                from: HOST.to_string(),
                                app: call.app.clone(),
                                kind: Kind::Plugin,
                                origin: call.app.clone(),
                                root: 0,
                                asker: Asker::Nobody,
                                method: VERIFIERS.to_string(),
                                body: psio::to_pssz(&call.app),
                                notification: true,
                                confirm: false,
                                under: None,
                                joined: Vec::new(),
                                fuel: 0,
                            });
                        }
                        self.verifier_parked.push((call, instance, serving));
                        return Ok(None);
                    }
                    self.counters.refused += 1;
                    return Err(format!(
                        "no verify service is known to be {}'s: evidence is refused",
                        call.app
                    ));
                };
                if let Some(piece) = a
                    .evidence
                    .iter()
                    .find(|piece| !listed.contains(&piece.verify_service))
                {
                    self.counters.refused += 1;
                    return Err(not_listed(piece.verify_service, &call.app));
                }
                self.txs
                    .get_mut(&a.handle)
                    .unwrap()
                    .evidence
                    .extend(a.evidence.into_iter().map(|piece| (app, piece)));
                Ok(Some(Vec::new()))
            }
            "tx_submit" | "tx_drop" => {
                let a: args::tx_drop = psio::from_pssz(&call.body).map_err(bad)?;
                match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener != call.from || tx.opener_instance != instance => {
                        self.counters.refused += 1;
                        return Err(
                            "only the plugin that opened a transaction submits or drops it"
                                .to_string(),
                        );
                    }
                    Some(_) => {}
                }
                let tx = self.txs.remove(&a.handle).unwrap();
                if call.method == "tx_drop" {
                    return Ok(Some(Vec::new()));
                }
                let (by, evidence): (Vec<AccountNumber>, Vec<Evidence>) =
                    tx.evidence.into_iter().unzip();
                let id = call.id;
                if !evidence.is_empty() {
                    self.evidence_by.insert(id, by);
                }
                // WHOSE WORD EACH OTHER APP'S ACTION HAS. Only if EVERY action
                // that is not the opener's own carries its plugin's word is
                // anything said to the host; one without it, and the whole
                // transaction is asked about as before.
                let mut call = call;
                // (For whom: as it was opened, and as it is submitted.)
                call.asker = tx.asker.then(call.asker);
                let others: Vec<(&TxAction, &Option<Allowed>)> = tx
                    .actions
                    .iter()
                    .zip(&tx.allowed)
                    .filter(|(action, _)| owner_of(action.service) != app)
                    .collect();
                if tx.allowed.len() == tx.actions.len()
                    && others.iter().all(|(_, how)| how.is_some())
                {
                    for (action, how) in others {
                        let how = how.unwrap();
                        // (WHO JOINED is the app whose plugin said the word: for an action of
                        // a service that names a front, its front.)
                        let owner = owner_of(action.service);
                        match call.joined.iter_mut().find(|j| j.service == owner) {
                            Some(j) if how == Allowed::Standing => j.how = how as u8,
                            Some(_) => {}
                            None => call.joined.push(Joined {
                                service: owner,
                                how: how as u8,
                            }),
                        }
                    }
                }
                // THE OPENER'S OWN ADDS, by the record kept as each was added
                // ([`Submit::own`]): where they stand among the actions.
                let own: Vec<u32> = (0u32..)
                    .zip(&tx.by_opener)
                    .filter(|(_, by_opener)| **by_opener)
                    .map(|(at, _)| at)
                    .collect();
                let handed = self.hand_to_driver(call, app, tx.actions, own, false, evidence);
                if handed.is_err() {
                    self.evidence_by.remove(&id);
                }
                handed
            }
            // (In the one form a plugin recognises: `Error::is_unknown_method`.)
            other => Err(psibase_client_plugin::Error::unknown_method(other)
                .message()
                .to_string()),
        }
    }

    /// `app`: the submitting plugin's app, by its kept number. `own`: the
    /// positions in `actions` of the submitting plugin's own adds
    /// ([`Submit::own`]).
    fn hand_to_driver(
        &mut self,
        mut call: HostCall,
        app: AccountNumber,
        actions: Vec<TxAction>,
        own: Vec<u32>,
        approved_before: bool,
        evidence: Vec<Evidence>,
    ) -> std::result::Result<Option<Vec<u8>>, String> {
        if call.notification {
            return Err("a transaction is a request: its result is awaited".to_string());
        }
        if self.user.is_empty() {
            return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
        }
        // WHO SENDS IS A NUMBER, made where the broker started. A name it
        // was started with that is no account's has none: nothing is
        // handed out to be signed as nobody.
        if self.user_number.is_none() {
            return Err(format!(
                "{:?} is not an account's name: nothing is signed for it",
                self.user
            ));
        }
        if actions.is_empty() {
            return Err("a transaction has actions".to_string());
        }
        if actions.len() > MAX_ACTIONS {
            return Err(format!("a transaction has at most {MAX_ACTIONS} actions"));
        }
        // Whether the user is asked is decided by what was asked for,
        // before anything is added for fuel.
        let own_view_asked = call.asker == Asker::OwnView;
        let crosses = must_confirm(own_view_asked, app, &actions);
        // A SHARED TRANSACTION WHOSE OTHER APPS' ACTIONS ARE ALL ALLOWED BY
        // THEIR OWN PLUGINS (`call.joined`, set by `tx_submit` and by nothing
        // else): not asked about, but only when the submitting plugin's own
        // app's view asked it for the transaction, directly
        // ([`Broker::asker_of`]). Asked for by anybody else, it is asked
        // about whatever was said.
        let allowed_by_owners = !call.joined.is_empty() && own_view_asked && !approved_before;
        if !allowed_by_owners {
            call.joined.clear();
        }
        let confirm = !approved_before && crosses && !allowed_by_owners;
        if !evidence.is_empty() && (confirm || approved_before) {
            // A shared transaction with attached evidence (`tx_prove`)
            // that ALSO holds another app's action WITHOUT that app's
            // plugin's word that the user allowed it, or that another
            // app's view started, comes here: it would have to be
            // confirmed, so it is refused. (One whose other apps' actions
            // all carry the word is not asked about, and carries its
            // evidence. `submit_with` cannot get here: it stamps
            // every action with the plugin's own app and is refused on
            // another app's request.)
            self.counters.refused += 1;
            return Err("a transaction with evidence is one app's own: it is not confirmed and not under a permission".to_string());
        }
        if confirm {
            // AN ACCOUNT-CONTROL SERVICE'S ACTION IS APPROVED IN A PAGE OF ITS
            // OWNING APP ([`guarded`]; for a service that names a front, a
            // page of its front), and by nothing a host draws: a host's
            // question is about the whole transaction, and it is not the
            // approval of such an action. So a transaction the user would
            // be asked about that holds one is refused here, for every
            // host, and none is handed it: whether the action was added
            // with its plugin's word that the user allowed it or without,
            // in a shared transaction or by its own plugin's `submit`. The
            // first such action, in the transaction's order, is the one
            // named. (With evidence too, the refusal above is the one
            // answered. A transaction that is NOT asked about is not this
            // rule's: [`guarded_refusal`].)
            if let Some(action) = actions.iter().find(|action| guarded(action.service)) {
                self.counters.refused += 1;
                return Err(format!(
                    "an action of {} is never signed on a confirmation: it is approved in a page of {}",
                    action.service,
                    owner_of(action.service)
                ));
            }
        }
        // Said to the host only when the permission is WHY nobody is asked.
        call.under = (approved_before && crosses).then_some(app);
        call.fuel = 0;
        if let Some(wait) = self.ask_for_fuel(call, actions, own, confirm, evidence) {
            self.hand_out(
                wait.call,
                wait.actions,
                wait.own,
                wait.confirm,
                wait.evidence,
            );
        }
        Ok(None)
    }

    /// The transaction, to the driver: signed (after the user's word, if
    /// `confirm`) and pushed. `own`: the positions in `actions`, as they
    /// are handed out here, of the submitting plugin's own adds.
    fn hand_out(
        &mut self,
        mut call: HostCall,
        actions: Vec<TxAction>,
        own: Vec<u32>,
        confirm: bool,
        evidence: Vec<Evidence>,
    ) {
        call.confirm = confirm;
        call.method = SUBMIT.to_string();
        let by = self
            .evidence_by
            .remove(&call.id)
            .filter(|by| !evidence.is_empty() && by.len() == evidence.len());
        // (Evidence with nobody who attached it is handed on as that: the host refuses it.)
        let submit = Submit {
            actions,
            evidence: Some(evidence).filter(|e| !e.is_empty()),
            evidence_by: by,
            own: Some(own),
        };
        match self.submit_call(&call, submit) {
            Ok(record) => {
                call.body = psio::to_pssz(&record);
                self.submits.insert(call.id, false);
                self.host_calls.push(call);
            }
            Err(why) => {
                // No host is handed a transaction without its record: the
                // plugin that submitted is told why, and that is all.
                self.counters.refused += 1;
                self.host_fail(call.id, &why);
            }
        }
    }

    /// THE ONE PLACE THE RECORD OF A TRANSACTION IS MADE ([`SubmitCall`]):
    /// from the call's own fields as the broker's steps left them, from the
    /// numbers kept for the apps it names ([`Broker::number_of`]: a table
    /// read, no name is turned) and from the words kept for a
    /// `submit_under`. Every host reads these bytes, and each member a host
    /// decides by is the member the broker's own steps decided by.
    ///
    /// An app with no kept number is a refusal in words. (None is known to
    /// come here: the module that submits was added, and so was the plugin
    /// of the app whose view began the chain, before anything was
    /// delivered to it; a number once kept is never dropped.)
    fn submit_call(
        &self,
        call: &HostCall,
        submit: Submit,
    ) -> std::result::Result<SubmitCall, String> {
        let kept = |address: &str| {
            self.number_of(address).ok_or_else(|| {
                format!("{SUBMIT}: no module was added as {address}: no number is kept for it, and nothing is handed out to be signed")
            })
        };
        Ok(SubmitCall {
            from: kept(&call.from)?,
            app: kept(&call.app)?,
            origin: kept(&call.origin)?,
            root: call.root,
            fuel: call.fuel,
            own_view: call.asker == Asker::OwnView,
            confirm: call.confirm,
            joined: call.joined.clone(),
            submit,
            permission: self.permissions.get(&call.id).cloned(),
            under: call.under,
        })
    }

    /// Asks the fuel app's plugin what it adds to this transaction. `None`:
    /// it was asked, and the transaction waits for its answer
    /// ([`Broker::fuel_answered`]). Otherwise nobody is asked and the
    /// transaction is given back as it was.
    fn ask_for_fuel(
        &mut self,
        call: HostCall,
        actions: Vec<TxAction>,
        own: Vec<u32>,
        confirm: bool,
        evidence: Vec<Evidence>,
    ) -> Option<FuelWait> {
        let wait = FuelWait {
            call,
            actions,
            own,
            confirm,
            handle: 0,
            evidence,
        };
        if !self.fuel_said && self.host_says_who_bills && wait.actions.len() + 2 <= MAX_ACTIONS {
            // WHO BILLS IS THE HOST'S TO SAY, and it has not said: the
            // transaction waits while it is asked, once for all that wait.
            // (A transaction with no room for what would lead is asked
            // about fuel under no name, so it asks nothing.)
            if self.who_bills_parked.is_empty() {
                self.host_calls.push(HostCall {
                    id: 0,
                    from: HOST.to_string(),
                    app: String::new(),
                    kind: Kind::Plugin,
                    origin: String::new(),
                    root: 0,
                    asker: Asker::Nobody,
                    method: WHO_BILLS.to_string(),
                    body: Vec::new(),
                    notification: true,
                    confirm: false,
                    under: None,
                    joined: Vec::new(),
                    fuel: 0,
                });
                self.who_bills_deadline = self.now + FUEL_TIMEOUT_MS;
            }
            self.who_bills_parked.push(wait);
            return None;
        }
        let Some((fuel, fuel_number)) = self.fuel_app.clone() else {
            return Some(wait);
        };
        // (Whose transaction: by its plugin's address. Whose action: by the
        // number it is stamped with, against the fuel app's kept number.)
        if wait.call.app == fuel
            || wait.actions.iter().any(|a| a.service == fuel_number)
            || wait.actions.len() + 2 > MAX_ACTIONS
        {
            return Some(wait);
        }
        if !self.has(&fuel) && self.loader.is_none() && self.host_loads {
            // The host adds it, in its own time: the transaction waits.
            if self.fuel_parked.is_empty() {
                self.host_calls.push(HostCall {
                    id: 0,
                    from: HOST.to_string(),
                    app: fuel.clone(),
                    kind: Kind::Plugin,
                    origin: fuel.clone(),
                    root: 0,
                    asker: Asker::Nobody,
                    method: LOAD_FUEL.to_string(),
                    body: psio::to_pssz(&fuel),
                    notification: true,
                    confirm: false,
                    under: None,
                    joined: Vec::new(),
                    fuel: 0,
                });
            }
            self.fuel_parked.push(wait);
            return None;
        }
        if !self.has(&fuel) {
            // Its plugin is not started in this pass where it was ended
            // for it, or had its most of what others begin for it
            // ([`MAX_IN_A_PASS`]): the transaction goes on as it was.
            if self.not_started_in_this_pass(&fuel) {
                return Some(wait);
            }
            let loaded = match self.loader.as_mut() {
                Some(loader) => loader(&fuel),
                None => Err(anyhow::anyhow!("no client plugin {fuel}")),
            };
            match loaded {
                Ok(module) => {
                    self.add_plugin(&fuel, module);
                }
                Err(error) if error.downcast_ref::<NotNow>().is_some() => {
                    // NOT NOW: the fetch got no answer about the file. The
                    // app stays named and is asked for again at the next
                    // transaction; this one goes on as it was. Said once.
                    if !std::mem::replace(&mut self.fuel_not_now_said, true) {
                        self.log.push(format!("fuel is not kept up while the fuel app {fuel}'s client plugin cannot be fetched ({}): it is asked for again at each transaction", error.root_cause()));
                    }
                    return Some(wait);
                }
                Err(error) => {
                    // Said once; nobody is asked again in this session.
                    self.log.push(format!("fuel is not kept up: the fuel app {fuel} has no client plugin here ({error:#})"));
                    self.fuel_app = None;
                    return Some(wait);
                }
            }
        }
        let Some(instance) = self.instance_of(&fuel).filter(|_| self.has(&fuel)) else {
            return Some(wait);
        };
        self.next_id += 2;
        let (handle, id) = (self.next_id - 1, self.next_id);
        // The broker's own transaction, open while the plugin is asked:
        // whoever serves that request, or one made for it, may add.
        self.txs.insert(
            handle,
            Tx {
                opener: HOST.to_string(),
                opener_instance: 0,
                request: Some(id),
                asker: Asker::Nobody,
                actions: Vec::new(),
                allowed: Vec::new(),
                evidence: Vec::new(),
                by_opener: Vec::new(),
            },
        );
        self.pending.insert(
            id,
            Pending {
                requester: HOST.to_string(),
                requester_instance: 0,
                local: 0,
                callee: fuel.clone(),
                origin: fuel.clone(),
                deadline: self.now + FUEL_TIMEOUT_MS,
                parent: Some(wait.call.id),
                // The broker's own request, made for a transaction: a
                // chain that only reads is refused every transaction, so
                // no read causes it, and it is held to nothing.
                reads: None,
                call: None,
                parked: None,
                refusal: None,
                held: false,
                redelivered: false,
                host: None,
            },
        );
        self.fuel_waits.insert(id, FuelWait { handle, ..wait });
        let envelope = Envelope {
            instance,
            request: id,
            in_reply_to: None,
            from: HOST.to_string(),
            to: fuel.clone(),
            method: TOP_UP.to_string(),
            body: psio::to_pssz(&()),
            on_behalf_of: None,
            origin: Some(fuel.clone()),
            lends: None,
        };
        self.hand(&fuel, envelope, Entry::default());
        None
    }

    /// The fuel app's plugin answered (or failed, or was late): the
    /// transaction goes to the driver, with what was added for fuel first.
    /// A failure adds nothing, and neither does an answer whose additions
    /// hold an action of an account-control service ([`guarded`]): keeping
    /// fuel up never fails the transaction it travels with. A plugin that
    /// has no `top_up` ([`TopUp::NoSuchMethod`]) is given up as the fuel
    /// app: it was asked once.
    fn fuel_answered(&mut self, id: u64, answer: TopUp) {
        let Some(mut wait) = self.fuel_waits.remove(&id) else {
            return;
        };
        let asked = self.pending.remove(&id).map(|pending| pending.callee);
        let ok = answer == TopUp::Answered;
        let added = self
            .txs
            .remove(&wait.handle)
            .map(|tx| tx.actions)
            .unwrap_or_default();
        let mut actions = wait.actions;
        if ok && !added.is_empty() && added.len() + actions.len() <= MAX_ACTIONS {
            if let Some(action) = added.iter().find(|action| guarded(action.service)) {
                // WHAT LEADS HOLDS NO ACTION OF AN ACCOUNT-CONTROL SERVICE
                // ([`guarded`]; a service that names a front is judged as
                // its front). Such an action is approved in a page of its
                // owning app, and what leads is not what the user is asked
                // about. So where what was added holds one, NONE of it
                // goes first (a part of it is a prefix no plugin built),
                // and the transaction goes on as after a top-up that
                // failed: nobody is refused for it, `fuel` stays 0 and
                // `own` stands. The first such action, in the order added,
                // is the one named.
                self.log.push(format!(
                    "fuel: the fuel app's plugins added an action of {}: nothing is added in front of {}'s transaction",
                    action.service, wait.call.app
                ));
            } else {
                self.log.push(format!(
                    "fuel: {} added before {}'s transaction",
                    added
                        .iter()
                        .map(|a| format!("{}.{}", a.service, a.method))
                        .collect::<Vec<_>>()
                        .join(" + "),
                    wait.call.app
                ));
                // The host is told how many lead: they are the broker's own
                // (its transaction, its request), not the asking chain's.
                wait.call.fuel = added.len() as u32;
                // The submitting plugin's own adds stand that many further
                // on; none of what leads is among them, whatever it is
                // stamped with.
                for at in &mut wait.own {
                    *at += added.len() as u32;
                }
                let mut all = added;
                all.append(&mut actions);
                actions = all;
            }
        } else if answer == TopUp::NoSuchMethod {
            // It answered, and what it said is that it keeps nobody's fuel
            // up: nobody is asked again in this broker's life. Said once
            // (a second transaction that waited on it finds it given up).
            if asked.is_some() && self.fuel_app() == asked.as_deref() {
                if let Some((fuel, _)) = self.fuel_app.take() {
                    self.log.push(format!(
                        "fuel is not kept up: the fuel app {fuel}'s client plugin has no {TOP_UP}"
                    ));
                }
            }
        } else if !ok {
            self.log.push(format!(
                "fuel: nothing added to {}'s transaction (the fuel app did not answer)",
                wait.call.app
            ));
        }
        // Still wanted? (Its asker may have ended while the plugin was asked.)
        if self.pending.contains_key(&wait.call.id) {
            self.hand_out(wait.call, actions, wait.own, wait.confirm, wait.evidence);
        }
    }

    /// The host asks for the signature of the transaction it was handed as
    /// the host call `submit`. This is the only way anything reaches the
    /// vault: for a transaction the broker let through (its policy on who
    /// added what, and the user's word where it was needed, are behind
    /// it), that is still wanted, and once.
    pub fn sign(&mut self, submit: u64, digest: Vec<u8>) -> std::result::Result<VaultCall, String> {
        if digest.len() != 32 {
            return Err("what the vault signs is a transaction's digest: 32 bytes".to_string());
        }
        if !self.pending.contains_key(&submit) {
            self.submits.remove(&submit);
        }
        match self.submits.get_mut(&submit) {
            None => {
                self.counters.refused += 1;
                Err("the vault signs only a transaction the broker handed out, while it is still wanted".to_string())
            }
            Some(true) => {
                self.counters.refused += 1;
                Err("a transaction is signed once".to_string())
            }
            Some(asked) => {
                *asked = true;
                Ok(VaultCall {
                    submit,
                    user: self.user.clone(),
                    digest,
                })
            }
        }
    }

    /// A plugin asks to have its user's key in ITS OWN APP used. What is
    /// decided here, for every host: only a PLUGIN asks (a view has no
    /// key to ask for); somebody is signed in; a key is USED ([`APP_DECAP`],
    /// [`APP_SIGN`]) for what the app's own view asked its plugin or the
    /// plugin does by itself, never for a request another module made of
    /// it ([`Broker::asker_of`]), while the PUBLIC key of one
    /// ([`APP_PUB`], [`APP_XPUB`]) is said to the app's plugin whatever it
    /// serves; the request is within the
    /// contract's bounds ([`psibase_client_plugin::host::app_request_fault`]).
    /// A request that is not one is answered here and never reaches a
    /// host; one that is, is handed out, and noted for [`Broker::app_keys`].
    fn app_key_call(&mut self, call: HostCall) {
        let id = call.id;
        let sign = call.method == APP_SIGN;
        let checked = (|| -> std::result::Result<AppKeyCall, String> {
            if call.kind != Kind::Plugin {
                return Err(failure(
                    kind::HOST,
                    format!(
                        "{}: only an app's plugin has its user's key in the app used",
                        call.method
                    ),
                ));
            }
            if self.user.is_empty() {
                return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
            }
            let bad = |e: psio::pssz::PsszError| {
                failure(kind::HOST, format!("{}: bad arguments: {e}", call.method))
            };
            let public = matches!(call.method.as_str(), APP_PUB | APP_XPUB);
            // (A public key is said to the app's plugin whoever it serves: it is public.)
            if !public && call.asker == Asker::Another {
                return Err(failure(
                    kind::HOST,
                    not_its_own_views(&call, "an app's key is used"),
                ));
            }
            let (key, expected, items): (AppKey, Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>) = if sign {
                let a: args::app_sign = psio::from_pssz(&call.body).map_err(bad)?;
                (
                    AppKey::root(),
                    a.expected,
                    a.items
                        .into_iter()
                        .map(|item| (item.digest, item.context))
                        .collect(),
                )
            } else if call.method == APP_PUB {
                let a: args::app_pub = psio::from_pssz(&call.body).map_err(bad)?;
                (AppKey::plain(&a.label), Vec::new(), Vec::new())
            } else if call.method == APP_XPUB {
                let a: args::app_xpub = psio::from_pssz(&call.body).map_err(bad)?;
                (AppKey::extended(&a.label), Vec::new(), Vec::new())
            } else {
                let a: args::app_decap = psio::from_pssz(&call.body).map_err(bad)?;
                (
                    a.key,
                    a.expected,
                    a.items
                        .into_iter()
                        .map(|item| (item.eph, item.context))
                        .collect(),
                )
            };
            // (A public key is asked for a label and nothing else: the label is checked as a plain key's is.)
            let named = AppKey {
                kind: if public && key.kind == app_key::EXTENDED {
                    app_key::PLAIN
                } else {
                    key.kind
                },
                ..key.clone()
            };
            if let Some(fault) = psibase_client_plugin::host::app_key_fault(&named) {
                return Err(failure(kind::HOST, format!("{}: {fault}", call.method)));
            }
            if !public {
                if let Some(fault) = psibase_client_plugin::host::app_request_fault(
                    sign,
                    &expected,
                    items
                        .iter()
                        .map(|(value, context)| (&value[..], &context[..])),
                ) {
                    return Err(failure(kind::HOST, format!("{}: {fault}", call.method)));
                }
            }
            // A label is the app's own, and an app has so many in a session: one more is refused, whatever it is for.
            if !key.label.is_empty() {
                let labels = self.app_labels.entry(call.app.clone()).or_default();
                if !labels.contains(&key.label) {
                    if labels.len() >= MAX_APP_LABELS {
                        return Err(failure(
                            kind::HOST,
                            format!(
                                "{}: at most {MAX_APP_LABELS} labels an app in a session",
                                call.method
                            ),
                        ));
                    }
                    labels.insert(key.label.clone());
                }
            }
            Ok(AppKeyCall {
                call: id,
                user: self.user.clone(),
                app: call.app.clone(),
                sign,
                public,
                key,
                expected,
                items,
            })
        })();
        if call.notification {
            // Nobody to answer: nothing is asked of a vault for it.
            self.counters.refused += 1;
            return;
        }
        match checked {
            Ok(asked) => {
                self.app_key_calls.insert(id, asked);
                self.host_calls.push(call);
            }
            Err(why) => {
                self.counters.refused += 1;
                self.reply(HOST, id, ERROR, psio::to_pssz(&why));
            }
        }
    }

    /// THE ASK'S THREE CALLS. Decided here, for every host: only THE KEY
    /// DIRECTORY'S PLUGIN asks (it names the app and the other account,
    /// which no other plugin may: an app's plugin reaches these only
    /// through the directory's `key_of` and `key_reply`, which name the
    /// app by who called); somebody is signed in; the names are names and
    /// every value has its size. Everything in and out is public.
    fn key_ask_call(&mut self, call: HostCall) {
        use psibase_client_plugin::host::{KEY_ANSWER_LENS, KEY_ASK_LEN};
        let checked = (|| -> std::result::Result<(), String> {
            let no = |why: &str| failure(kind::HOST, format!("{}: {why}", call.method));
            if call.kind != Kind::Plugin || call.app != KEY_DIRECTORY {
                return Err(no("only the key directory's plugin asks this; an app's plugin calls its key_of and key_reply"));
            }
            if self.user.is_empty() {
                return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
            }
            let bad = |e: psio::pssz::PsszError| {
                failure(kind::HOST, format!("{}: bad arguments: {e}", call.method))
            };
            let (other, app, ask, answer): (String, String, Option<Vec<u8>>, Option<Vec<u8>>) =
                match call.method.as_str() {
                    KEY_ASK => {
                        let a: args::key_ask = psio::from_pssz(&call.body).map_err(bad)?;
                        (a.to, a.app, None, None)
                    }
                    KEY_ANSWER => {
                        let a: args::key_answer = psio::from_pssz(&call.body).map_err(bad)?;
                        (a.from, a.app, Some(a.ask), None)
                    }
                    _ => {
                        let a: args::key_answer_open = psio::from_pssz(&call.body).map_err(bad)?;
                        (a.from, a.app, Some(a.ask), Some(a.answer))
                    }
                };
            // (The other account is a PERSON'S, which may begin with a digit; the app is an app's.)
            if !valid_person(&other) || !valid_app(&app) {
                return Err(no("not an account's name, or not an app's"));
            }
            if other == self.user {
                return Err(no("nobody asks themselves"));
            }
            if ask.as_ref().is_some_and(|ask| ask.len() != KEY_ASK_LEN)
                || answer
                    .as_ref()
                    .is_some_and(|answer| !KEY_ANSWER_LENS.contains(&answer.len()))
            {
                return Err(no("an ask is 49 bytes; an answer is 66 or 98"));
            }
            // (An answer names the ask it answers by its first 16 bytes: another is not taken to a vault.)
            if let (Some(ask), Some(answer)) = (&ask, &answer) {
                if ask[..16] != answer[..16] {
                    return Err(no("not an answer to that ask"));
                }
            }
            Ok(())
        })();
        if call.notification {
            // Nobody to answer: nothing is asked of a vault for it.
            self.counters.refused += 1;
            return;
        }
        match checked {
            Ok(()) => self.host_calls.push(call),
            Err(why) => {
                self.counters.refused += 1;
                self.reply(HOST, call.id, ERROR, psio::to_pssz(&why));
            }
        }
    }

    /// A plugin asks to have its user's key in ITS OWN APP published with
    /// the user's next transaction there. Decided here, for every host:
    /// only a PLUGIN asks; somebody is signed in; the kind is one of the
    /// two; and THE PLUGIN DOES NOT ASK FOR ANOTHER MODULE
    /// ([`Broker::asker_of`]): for its own view's request to it, or by
    /// itself (as it starts); a plugin serving a request anybody else
    /// made queues nothing. The app is
    /// the broker's word ([`HostCall::app`]); no argument names one.
    fn app_publish_call(&mut self, call: HostCall) {
        use psibase_client_plugin::host::publish_kind;
        let checked = (|| -> std::result::Result<(), String> {
            if call.kind != Kind::Plugin {
                return Err(failure(kind::HOST, format!("{APP_PUBLISH}: only an app's plugin has its user's key in the app published")));
            }
            if self.user.is_empty() {
                return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
            }
            if call.asker == Asker::Another {
                return Err(failure(
                    kind::HOST,
                    not_its_own_views(&call, "a key is published"),
                ));
            }
            let a: args::app_publish = psio::from_pssz(&call.body)
                .map_err(|e| failure(kind::HOST, format!("{APP_PUBLISH}: bad arguments: {e}")))?;
            if !matches!(a.kind, publish_kind::PLAIN | publish_kind::EXTENDED) {
                return Err(failure(
                    kind::HOST,
                    format!("{APP_PUBLISH}: a published key is plain (1) or extended (2)"),
                ));
            }
            Ok(())
        })();
        if call.notification {
            // Nobody to answer: nothing is queued for it.
            self.counters.refused += 1;
            return;
        }
        match checked {
            Ok(()) => self.host_calls.push(call),
            Err(why) => {
                self.counters.refused += 1;
                self.reply(HOST, call.id, ERROR, psio::to_pssz(&why));
            }
        }
    }

    /// An app's module asks to have ITS OWN APP'S DATA of the user sealed
    /// or opened. Decided here, for every host: somebody is signed in;
    /// THE MODULE DOES NOT ASK FOR ANOTHER ([`Broker::asker_of`]: the
    /// app's view, or its plugin for a request that view sent it or by
    /// itself), so a plugin serving a request anybody else made opens
    /// nothing of its own app's; the name is one and the data within the
    /// cap. The app is the
    /// broker's word ([`HostCall::app`]): no argument names one, and none
    /// names an account.
    fn app_seal_call(&mut self, call: HostCall) {
        let id = call.id;
        let open = call.method == APP_OPEN;
        let checked = (|| -> std::result::Result<AppSealCall, String> {
            if self.user.is_empty() {
                return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
            }
            if call.asker == Asker::Another {
                return Err(failure(
                    kind::HOST,
                    not_its_own_views(&call, "an app's data is sealed and opened"),
                ));
            }
            let bad = |e: psio::pssz::PsszError| {
                failure(kind::HOST, format!("{}: bad arguments: {e}", call.method))
            };
            let (name, data) = if open {
                let a: args::app_open = psio::from_pssz(&call.body).map_err(bad)?;
                (a.name, a.sealed)
            } else {
                let a: args::app_seal = psio::from_pssz(&call.body).map_err(bad)?;
                (a.name, a.data)
            };
            if let Some(fault) = psibase_client_plugin::host::seal_fault(open, &name, data.len()) {
                return Err(failure(kind::HOST, format!("{}: {fault}", call.method)));
            }
            Ok(AppSealCall {
                call: id,
                user: self.user.clone(),
                app: call.app.clone(),
                open,
                name,
                data,
                made: (),
            })
        })();
        if call.notification {
            // Nobody to answer: nothing is asked of a vault for it.
            self.counters.refused += 1;
            return;
        }
        match checked {
            Ok(asked) => {
                self.app_seal_calls.insert(id, asked);
                self.host_calls.push(call);
            }
            Err(why) => {
                self.counters.refused += 1;
                self.reply(HOST, id, ERROR, psio::to_pssz(&why));
            }
        }
    }

    /// Safety: a plugin has a sealed module run by its user's vault FOR
    /// ITS OWN APP: a module of its own app's site ([`SEALED_RUN`]) or a
    /// module of another package's site that it names by the hash of its
    /// bytes ([`SEALED_RUN_SHARED`]). Decided here, for every host: only a PLUGIN asks;
    /// somebody is signed in; it is for what the app's own view asked its
    /// plugin or the plugin does by itself, never for a request another
    /// module made of it ([`Broker::asker_of`]); the request is within
    /// the contract's bounds
    /// ([`psibase_client_plugin::host::sealed_run_fault`],
    /// `sealed_run_shared_fault`). For whose app it runs, and so whose
    /// key opens and seals, is the broker's word ([`HostCall::app`]): no
    /// argument names that app or an account.
    fn sealed_run_call(&mut self, call: HostCall) {
        let id = call.id;
        let checked = (|| -> std::result::Result<(), String> {
            let no = |why: &str| failure(kind::HOST, format!("{}: {why}", call.method));
            if call.kind != Kind::Plugin {
                return Err(no(
                    "only an app's plugin has a sealed module of the app run",
                ));
            }
            if self.user.is_empty() {
                return Err(failure(kind::NOT_SIGNED_IN, "sign in first"));
            }
            if call.asker == Asker::Another {
                return Err(failure(
                    kind::HOST,
                    not_its_own_views(&call, "an app's sealed module is run"),
                ));
            }
            let bad = |e: psio::pssz::PsszError| no(&format!("bad arguments: {e}"));
            let fault = if call.method == SEALED_RUN_SHARED {
                let a: args::sealed_run_shared = psio::from_pssz(&call.body).map_err(bad)?;
                if !valid_app(&a.package) {
                    return Err(no("the package is not an app's name"));
                }
                psibase_client_plugin::host::sealed_run_shared_fault(
                    &a.module,
                    &a.hash,
                    &a.method,
                    a.records.iter().map(Vec::len),
                    a.args.len(),
                )
            } else {
                let a: args::sealed_run = psio::from_pssz(&call.body).map_err(bad)?;
                psibase_client_plugin::host::sealed_run_fault(
                    &a.module,
                    &a.method,
                    a.records.iter().map(Vec::len),
                    a.args.len(),
                )
            };
            match fault {
                Some(fault) => Err(no(&fault)),
                None => Ok(()),
            }
        })();
        if call.notification {
            self.counters.refused += 1;
            return;
        }
        match checked {
            Ok(()) => self.host_calls.push(call),
            Err(why) => {
                self.counters.refused += 1;
                self.reply(HOST, id, ERROR, psio::to_pssz(&why));
            }
        }
    }

    /// The host takes what its vault is to seal or open for the host
    /// call `id` ([`APP_SEAL`], [`APP_OPEN`]): for a call the broker
    /// handed out, while its asker still wants it, and once. The app and
    /// the user are the broker's.
    pub fn app_seals(&mut self, id: u64) -> std::result::Result<AppSealCall, String> {
        if !self.pending.contains_key(&id) {
            self.app_seal_calls.remove(&id);
        }
        self.app_seal_calls.remove(&id).ok_or_else(|| {
            self.counters.refused += 1;
            "the vault seals and opens an app's data only for a request the broker handed out, while it is still wanted, and once".to_string()
        })
    }

    /// The host takes what its vault is to do for the host call `id`
    /// ([`APP_DECAP`], [`APP_SIGN`]): the ONLY way a request for a key's
    /// use reaches a vault. For a call the broker handed out, while its
    /// asker still wants it, and once. The app and the user in it are the
    /// broker's.
    pub fn app_keys(&mut self, id: u64) -> std::result::Result<AppKeyCall, String> {
        if !self.pending.contains_key(&id) {
            self.app_key_calls.remove(&id);
        }
        self.app_key_calls.remove(&id).ok_or_else(|| {
            self.counters.refused += 1;
            "the vault uses a key in an app only for a request the broker handed out, while it is still wanted, and once".to_string()
        })
    }

    /// The host asks for the signature that signs this broker's user in:
    /// the digest of the node's sign-in transaction. No module is part of
    /// signing in, but the vault is still reached through the broker and
    /// by nothing else: for the user this broker is for, and once (a
    /// session signs in once; another sign-in is another broker).
    pub fn sign_in(&mut self, digest: Vec<u8>) -> std::result::Result<VaultCall, String> {
        if digest.len() != 32 {
            return Err("what the vault signs is a transaction's digest: 32 bytes".to_string());
        }
        if self.user.is_empty() {
            return Err("nobody to sign in: a broker is for one user".to_string());
        }
        if std::mem::replace(&mut self.signed_in, true) {
            self.counters.refused += 1;
            return Err("a session signs in once".to_string());
        }
        self.log.push(format!("{} signs in", self.user));
        Ok(VaultCall {
            submit: 0,
            user: self.user.clone(),
            digest,
        })
    }

    /// Carries messages until every module waits. Returns the calls to the
    /// host's services that came up.
    ///
    /// ONE CALL IS ONE PASS, and it ends whatever modules send each other:
    /// in a pass a module is handed at most [`MAX_IN_A_PASS`] answers to
    /// its own calls and as many of what others begin for it, each counted
    /// from nothing at each call.
    pub fn pump(&mut self) -> Vec<HostCall> {
        self.pass = Some(Pass::default());
        while let Some((sender, envelope, entry)) = self.queue.pop_front() {
            let Some(member) = self.members.get(&sender) else {
                continue;
            };
            let (app, kind, instance) = (member.app.clone(), member.kind, member.instance);
            // Only what the current start of the module says counts.
            if member.dead || envelope.instance != instance {
                self.counters.refused += 1;
                continue;
            }
            match envelope.in_reply_to {
                Some(id) => self.reply(&sender, id, &envelope.method.clone(), envelope.body),
                None => self.route_request(&sender, app, kind, instance, envelope, entry),
            }
        }
        self.pass = None;
        self.sweep_transactions();
        let pending = &self.pending;
        self.submits.retain(|id, _| pending.contains_key(id));
        self.permissions.retain(|id, _| pending.contains_key(id));
        self.app_key_calls.retain(|id, _| pending.contains_key(id));
        self.app_seal_calls.retain(|id, _| pending.contains_key(id));
        self.forget_ended_shows();
        std::mem::take(&mut self.host_calls)
    }

    /// For the [`SUBMIT`] host call `call` of a transaction a plugin sent
    /// by `submit_under`: the words it said it is sent under (its
    /// `permission` argument), while that call is open. None for every
    /// other transaction and every other call.
    ///
    /// THE PLUGIN'S TEXT, and nothing a host may decide by: it says, for a
    /// person's eyes and for a log, what the transaction is. A host that
    /// sends a transaction no view asked for (`root` 0) requires it to be
    /// there (packages/user/Supervisor/BACKGROUND-SEND.md); whether the
    /// transaction is signed rests on the broker's own fields of the call
    /// ([`HostCall::under`], `confirm`, `joined`) and on the actions.
    pub fn permission_of(&self, call: u64) -> Option<&str> {
        self.permissions.get(&call).map(String::as_str)
    }

    /// Transactions that are open (for tests and for the curious).
    pub fn open_transactions(&self) -> usize {
        self.txs.len()
    }

    /// Fails the requests whose time is up. A module that is waited on by a
    /// person is not timed: `paused_ms` is how long a question was open
    /// since the last call, and every WAIT moves by it (the time a module
    /// has to answer another, the fuel app's, and the host's to say who
    /// bills). What is HELD does not
    /// move: a request that waits for the user's decision in a presented
    /// view, and the requests it was made for, have the life of what was
    /// offered ([`PRESENTATION_TIMEOUT_MS`]), and that ends on real time
    /// whatever question is open anywhere (a host may serve several
    /// terminals: one's open question never lengthens what another was
    /// offered).
    pub fn expire(&mut self, now_ms: u64, paused_ms: u64) {
        self.now = now_ms;
        let mut late = Vec::new();
        for (id, pending) in self.pending.iter_mut() {
            if pending.deadline == 0 {
                continue;
            }
            if !pending.held {
                pending.deadline += paused_ms;
            }
            if now_ms >= pending.deadline {
                late.push(*id);
            }
        }
        late.sort_unstable();
        for id in late {
            // (Whoever was to answer it answers nobody now.)
            self.end_here(id, "timed out");
        }
        // A call that waits for a plugin the host never said anything of has a request's time.
        for wait in &mut self.load_parked {
            wait.deadline += paused_ms;
        }
        let (late, rest): (Vec<LoadWait>, Vec<LoadWait>) = std::mem::take(&mut self.load_parked)
            .into_iter()
            .partition(|w| now_ms >= w.deadline);
        self.load_parked = rest;
        for wait in late {
            self.refuse(
                &wait.sender,
                wait.envelope.instance,
                &wait.envelope,
                "timed out",
                wait.held_to,
            );
        }
        // The host's word on who bills has the fuel step's own time: a
        // host that says nothing for that long has not said.
        if self.who_bills_deadline != 0 {
            self.who_bills_deadline += paused_ms;
            if now_ms >= self.who_bills_deadline {
                self.who_bills_not_said();
            }
        }
    }

    /// When the next request times out, if any is timed.
    pub fn next_deadline(&self) -> Option<u64> {
        self.pending
            .values()
            .filter(|p| p.deadline != 0)
            .map(|p| p.deadline)
            .chain(self.load_parked.iter().map(|w| w.deadline))
            .chain(Some(self.who_bills_deadline).filter(|at| *at != 0))
            .min()
    }

    /// The same WHILE A QUESTION IS OPEN: when the next of what is HELD
    /// ends, if anything is held. Only that ends then, on real time. A
    /// WAIT has no end while a question stays open, however long: it
    /// moves by the time the question was open ([`Broker::expire`]), so
    /// its deadline is not a time anything happens at.
    pub fn next_held_deadline(&self) -> Option<u64> {
        self.pending
            .values()
            .filter(|p| p.held && p.deadline != 0)
            .map(|p| p.deadline)
            .min()
    }

    pub fn take_outside(&mut self) -> Vec<Outside> {
        std::mem::take(&mut self.outside)
    }

    pub fn open_requests(&self) -> usize {
        self.pending.len()
    }

    /// WHETHER SOMETHING WAITS FOR THE NEXT PASS TO CARRY IT
    /// ([`Broker::pump`]): what a module sent when it was handed
    /// something between two passes (the host's answer to a call, a
    /// notification, a request from outside). For a host that has to
    /// know whether a pass brought anything: a pass can carry an answer
    /// or an event to whoever waits outside and hand the host no call,
    /// and then what it returns says nothing of it.
    pub fn something_to_carry(&self) -> bool {
        !self.queue.is_empty()
    }
}

/// The refusal of what is not done for another module ([`Asker::Another`]).
fn not_its_own_views(call: &HostCall, what: &str) -> String {
    format!(
        "{}: {what} for what {}'s own view asked its plugin, or its plugin does by itself: not for a request another module made of that plugin",
        call.method, call.app
    )
}

/// THE NAME AN ACCOUNT'S NUMBER SPELLS, and the one place a rule turns a
/// number to text. None where the number spells no name: the null account,
/// a number made by hashing a name too long for the code, and a number that
/// is no name's code (each has only the `#` text of the number, which is
/// not what the account is called). A numbered account of a service spells
/// its primary's name, `+` and its number.
///
/// WHERE A RULE NEEDS AN ACCOUNT'S NAME AND ITS NUMBER DOES NOT SPELL IT,
/// THE ANSWER IS THE REFUSING ONE, on every host: such an account is an
/// account-control service ([`guarded`]), and it is no app's name
/// ([`names_an_app`]).
fn spelled(account: AccountNumber) -> Option<String> {
    let text = account.text();
    (!text.is_empty() && !text.starts_with('#')).then_some(text)
}

/// Whether `account`'s number spells AN APP'S NAME ([`valid_app`]). Not
/// where it spells none ([`spelled`]).
fn names_an_app(account: AccountNumber) -> bool {
    spelled(account).is_some_and(|name| valid_app(&name))
}

/// Whether `name` can be an app: a psibase account name, by a rule at
/// least as strict as the chain's (`account_number_from_str`,
/// rust/psibase_names/src/account_number.rs, and `Accounts::newAccount`):
/// lowercase letters, digits and hyphens, at most 24 characters, not
/// ending with a hyphen and with no two hyphens together. Stricter than
/// the chain in three ways: it begins with a LETTER (the chain's encoding
/// also takes a digit first), it is never a sub-account (`name+N`), and
/// no upper case is folded. Above all it has no `/`: a member's address
/// is its app's name, or that with `/view`, and nothing else may read as
/// either. A host checks this before it fetches anything for a name a
/// module gave it. Names beginning `x-` (node-local services) are refused.
pub fn valid_app(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 24
        && bytes[0].is_ascii_lowercase()
        && bytes[bytes.len() - 1] != b'-'
        && !name.contains("--")
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        // A name beginning `x-` is a node-local service: served by one
        // operator's node, not by the chain. No client plugin is loaded
        // from one. (Default deny; revisit only if someone needs it.)
        && !name.starts_with("x-")
}

/// How an app's VALIDATOR is written after the app's name: an app
/// folder's validator (`"+255"` in its `psibase.json`) is the code of the app's sub-account
/// 255 (`psibase::app_folder::VALIDATOR_SUB`, rust/psibase/src/app_folder.rs;
/// this crate does not link `psibase`), and a sub-account is its primary's
/// name, `+` and its number, as the chain reads and writes it
/// (`account_number_from_str`, rust/psibase_names/src/account_number.rs).
pub const VALIDATOR_SUFFIX: &str = "+255";

/// The same as a number: the sub-account an app's validator is.
const VALIDATOR_SUB: u8 = 255;

/// Whether `named` can be WHAT A PIECE OF EVIDENCE NAMES as its verify
/// service (gofractally/psibase#2954), in a piece the plugin of `app`
/// attached. By number, and the whole rule is written here:
///   - it is not the null account;
///   - it is a primary account or a primary's sub-account
///     [`VALIDATOR_SUB`] (its validator), and no other sub-account;
///   - and its primary is (a) `app` itself, the number kept for the
///     attaching plugin's app, or (b) a number that spells an app's name
///     ([`names_an_app`]).
/// In (a) nothing is asked of the number: it was made from the address the
/// plugin was added under, which is an app's name ([`valid_app`]), and the
/// comparison is of two numbers. So an app names its own account and its
/// own validator whatever its name is. In (b) the rule needs the name, and
/// a number that spells none ([`spelled`]) is refused, listed or not.
///
/// This is only what the ACCOUNT may be. WHOSE validator a plugin may name
/// is its own app's and no other's, whatever a host listed
/// ([`anothers_validator`]); WHETHER that account is one is the host's
/// word ([`Broker::set_allowed_verifiers`]: it exists and holds code the
/// chain runs; no flag is asked, gofractally/psibase#3275); and a key
/// verifier is refused whatever is listed. [`valid_app`] is unchanged by
/// it: an app's name, an address and what a host fetches for are never a
/// sub-account.
pub fn valid_verifier(named: AccountNumber, app: AccountNumber) -> bool {
    let primary = named.base();
    primary.value != 0
        && matches!(named.subaccount().0, 0 | VALIDATOR_SUB)
        && (primary == app || names_an_app(primary))
}

/// Whether `named` (what a piece names: [`valid_verifier`]) is a
/// validator and NOT `app`'s own: the validator of another account than
/// the app whose plugin names it. By number, as every account is
/// compared. Only an account's primary makes its sub-account and
/// authorises that sub-account's code (`accounts.preapproveAcc`,
/// `setcode.authCode`), so `app+255` is `app`'s own word about its claims;
/// another app's is not, though one package installed both.
fn anothers_validator(named: AccountNumber, app: AccountNumber) -> bool {
    named.subaccount().0 == VALIDATOR_SUB && named.base() != app
}

/// Why a piece of evidence is refused whose `verify_service` is `named`
/// and is not what a piece may name ([`valid_verifier`]). The account is
/// said by the text of its number.
fn not_named(named: AccountNumber) -> String {
    format!(
        "{:?} is not what a piece of evidence may name: an app's name, or an app's name and +255 (its validator)",
        named.text()
    )
}

/// Why a piece of evidence is refused whose `verify_service`, `named`,
/// the host did not list for `app`.
fn not_listed(named: AccountNumber, app: &str) -> String {
    format!(
        "{named} is not a verify service of {app}'s (its own account, its own validator, or one its package installed with it)"
    )
}

/// Whether `name` can be A PERSON'S ACCOUNT (the other account of an ask):
/// an account's name BY THE TREE'S ONE RULE, as
/// [`psibase_client_plugin::names::typed_number`] reads a spelling a person
/// typed (`is_account_name`, rust/psibase_names/src/account_number.rs: 1 to
/// 24 lowercase letters, digits and single hyphens between them; A DIGIT MAY
/// COME FIRST; never the `#` text of a number, never empty). No rule is
/// written here beside it. Two kinds of account that rule takes are no
/// person's and are left out: a numbered account of a service (`name+N`),
/// and a name beginning `x-`, which is a node-local service's (the accounts
/// service refuses it to everybody but itself: "reserved for infrastructure
/// providers"). An app's name is [`valid_app`], which also begins with a
/// letter.
fn valid_person(name: &str) -> bool {
    !name.contains('+')
        && !name.starts_with("x-")
        && psibase_client_plugin::names::typed_number(name).is_some()
}

/// Whether the user is asked before a transaction is signed. Not when
/// BOTH hold: being signed in is then the approval.
///   - `own_view_asked`: the signed-in user's own view of the app asked
///     that app's plugin for it, directly ([`Asker::OwnView`]: the
///     request the plugin was serving when it submitted, and when it opened
///     the transaction if it opened one first, was sent by `<app>/view`);
///   - every action is of that app's service (`opener_app`: the plugin
///     that submitted).
/// Whatever else is asked: the plugin submitted while serving another
/// app's plugin or the host, or serving nobody; or another app's plugin
/// added to the transaction.
///
/// An action of a service that names a front ([`FRONT`]) is its front's:
/// the front's own view, its plugin, and the actions that plugin builds for
/// the service it fronts cross no app.
pub fn must_confirm(own_view_asked: bool, opener_app: AccountNumber, actions: &[TxAction]) -> bool {
    !own_view_asked || actions.iter().any(|a| owner_of(a.service) != opener_app)
}

/// A FRONT: a service that names a front has no client plugin of its own;
/// the front's plugin builds its actions. STEP 0 IS ONE HARD-CODED PAIR,
/// (service, its front): a value read from the chain replaces it later.
/// THE SAME PAIRS AS THE HOST'S CHECK (packages/user/Supervisor/ui/src/host/
/// consent.ts `FRONT`; consent.test.ts reads the next line and requires the
/// two to be the same).
pub const FRONT: &[(&str, &str)] = &[("setcode", "accounts")];

/// THE LISTS ARE WRITTEN AS NAMES AND COMPARED AS NUMBERS: the number of
/// a name written on [`FRONT`], [`GUARDED`] or [`JOINABLE_GUARDED`], made
/// when this crate is compiled. A name there that is no account's, or
/// whose number does not spell it, does not compile: a rule that names an
/// account by a list holds only for a number that gives the name back.
const fn listed(name: &str) -> AccountNumber {
    let number = AccountNumber::constant(name);
    assert!(
        !number.is_hashed(),
        "a listed account's number spells its name"
    );
    number
}

/// The numbers of a list of names ([`listed`]), in its order.
const fn listed_all<const N: usize>(names: &[&str]) -> [AccountNumber; N] {
    let mut numbers = [AccountNumber::new(0); N];
    let mut at = 0;
    while at < N {
        numbers[at] = listed(names[at]);
        at += 1;
    }
    numbers
}

/// [`FRONT`] as numbers: (service, its front).
const FRONT_NUMBERS: [(AccountNumber, AccountNumber); FRONT.len()] = {
    let mut numbers = [(AccountNumber::new(0), AccountNumber::new(0)); FRONT.len()];
    let mut at = 0;
    while at < FRONT.len() {
        numbers[at] = (listed(FRONT[at].0), listed(FRONT[at].1));
        at += 1;
    }
    numbers
};

/// Whose an action of `service` is, wherever the broker asks: its front's,
/// or its own.
pub fn owner_of(service: AccountNumber) -> AccountNumber {
    FRONT_NUMBERS
        .iter()
        .find(|(fronted, _)| *fronted == service)
        .map_or(service, |(_, front)| *front)
}

/// THE ACCOUNT-CONTROL SERVICES, by name, and every account whose name
/// begins [`GUARDED_PREFIX`]: the host's check's DENYLIST
/// (packages/user/Supervisor/ui/src/host/consent.ts `DENIED`, `denied`;
/// consent.test.ts reads the next lines and requires the lists to be the
/// same). A service that names a front is guarded as its front is.
pub const GUARDED: &[&str] = &["accounts", "staged-tx", "packages", "transact", "key-roots"];
pub const GUARDED_PREFIX: &str = "auth-";
/// The guarded services that may be a JOINED service in another app's
/// transaction (consent.ts `JOINABLE_GUARDED`): one, and no pattern.
pub const JOINABLE_GUARDED: &[&str] = &["accounts"];

/// [`GUARDED`] and [`JOINABLE_GUARDED`] as numbers.
const GUARDED_NUMBERS: [AccountNumber; GUARDED.len()] = listed_all(GUARDED);
const JOINABLE_GUARDED_NUMBERS: [AccountNumber; JOINABLE_GUARDED.len()] =
    listed_all(JOINABLE_GUARDED);

/// Whether `service` is an account-control service, judged as its front
/// where it names one: it is on [`GUARDED`], or its name begins
/// [`GUARDED_PREFIX`], or ITS NUMBER DOES NOT SPELL ITS NAME ([`spelled`]).
/// The prefix is a rule about a name, and this is the one place a number
/// is turned to text for it. A number that spells no name (a name too long
/// for the code is numbered by a hash) cannot be shown not to begin with
/// the prefix, so it is guarded: the same answer on every host, from the
/// number alone and from no name a host happens to hold.
pub fn guarded(service: AccountNumber) -> bool {
    let owner = owner_of(service);
    GUARDED_NUMBERS.contains(&owner)
        || spelled(owner).map_or(true, |name| name.starts_with(GUARDED_PREFIX))
}

/// Why a transaction is not signed, BY THE RULES FOR GUARDED SERVICES AND
/// FRONTS THAT EVERY HOST KEEPS (the same as consent.ts keeps for an app's
/// page, in the same words); `None`: these rules allow it. For a host that
/// has no check of its own for them: `origin` is the app whose view started
/// the request, `app` the plugin that submitted, `under` and `joined` the
/// broker's words ([`HostCall`]).
///   - a service that names a front has no view and no plugin: nothing is
///     signed for one;
///   - nothing is signed under a standing permission of a guarded service;
///   - a guarded service's action is not a joined service's in another
///     app's transaction, except [`JOINABLE_GUARDED`]; and a service that
///     names a front is never what joined (its front is).
/// What a guarded service's own view sends of its own actions is not this
/// rule's: it is allowed here.
///
/// Every account is its NUMBER, and is said in the words by the text of
/// its number. A joined service whose `how` is not a way this code knows
/// ([`Joined::how`]) is refused: nothing is signed on a word nobody can
/// read.
pub fn guarded_refusal(
    origin: AccountNumber,
    app: AccountNumber,
    under: Option<AccountNumber>,
    joined: &[Joined],
) -> Option<String> {
    if let Some(page) = [origin, app].into_iter().find(|a| owner_of(*a) != *a) {
        let front = owner_of(page);
        return Some(format!("{page} has no page of its own: the plugin of {front} builds its actions, and they are sent from a page of {front}"));
    }
    if let Some(under) = under.filter(|under| guarded(*under)) {
        return Some(format!(
            "an action of {under} is never signed under a standing permission"
        ));
    }
    for j in joined {
        if Allowed::from_wire(j.how).is_none() {
            return Some(format!(
                "{} is not a way the user allows an action that this client knows",
                j.how
            ));
        }
        let front = owner_of(j.service);
        if front != j.service {
            return Some(format!("{} has no client plugin of its own: the plugin of {front} builds its actions, and it is {front} that joins", j.service));
        }
        if guarded(j.service) && !JOINABLE_GUARDED_NUMBERS.contains(&j.service) {
            return Some(format!(
                "an action of {} is sent from its own page only, never from another app's",
                j.service
            ));
        }
    }
    None
}

/// [`Submit::own`] of a transaction whose every action the submitting
/// plugin added itself (`submit`, `submit_under`, `submit_with`): all of
/// them, in order, before anything leads them for fuel.
fn all_own(actions: &[TxAction]) -> Vec<u32> {
    (0..actions.len() as u32).collect()
}

/// The service the broker writes on each action a plugin of `app` added
/// (`app`: its app's kept number; `said`: the app's name, for the words).
/// An action that names NO service is `app`'s own: a plugin has no way to
/// name another service. THE ONE EXCEPTION is a front ([`FRONT`]): an
/// action that names a service
/// (`psibase_client_plugin::host::Transaction::add_for`) is that service's
/// IF `app` is that service's front.
///
/// REFUSED WHOLE, never stamped as `app`'s and never guessed, each in
/// words that say the service and the method by the text of their numbers:
///   - a method of 0 (no method has that number);
///   - a service of 0 (no account has that number);
///   - the plugin's own app, named (its own service is said by naming none:
///     one form for one thing);
///   - a service `app` is not the front of.
/// Nothing is split and no name is read: the numbers are the plugin's own,
/// and the comparison is of numbers.
fn stamp(
    app: AccountNumber,
    said: &str,
    actions: Vec<psibase_client_plugin::host::Action>,
) -> std::result::Result<Vec<TxAction>, String> {
    actions
        .into_iter()
        .map(|a| {
            if a.method.value == 0 {
                // (Whose it would have been, for the words: the service it
                // names, or the plugin's own.)
                let of = match a.service.filter(|service| service.value != 0) {
                    Some(service) => service.text(),
                    None => said.to_string(),
                };
                return Err(format!(
                    "an action of {of} names no method: 0 is no method's number"
                ));
            }
            let service = match a.service {
                None => app,
                Some(service) if service.value == 0 => {
                    return Err(format!(
                        "the method {}: an action names an account as its service, or none (its plugin's own): 0 is no account's number",
                        a.method
                    ));
                }
                Some(service) if service == app || owner_of(service) != app => {
                    return Err(format!(
                        "{service}.{}: a plugin adds its own service's actions, or those of a service it is the front of: {said} is not the front of {service}",
                        a.method
                    ));
                }
                Some(service) => service,
            };
            Ok(TxAction {
                service,
                method: a.method,
                data: a.data,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An account by its name, as a host hands one over: its number.
    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_text(name).unwrap()
    }

    /// A method by its name, as a plugin's source names one: its number.
    /// (Text that is no method's name is a mistake of the test's.)
    fn method_number(name: &str) -> MethodNumber {
        let number = MethodNumber::from_name(name);
        assert_ne!(number.value, 0, "{name:?} is no method's name");
        number
    }

    /// (service, method) of each action, as a test writes what it expects:
    /// by name. What is compared is the numbers.
    fn by_name<const N: usize>(actions: [(&str, &str); N]) -> Vec<(AccountNumber, MethodNumber)> {
        actions
            .into_iter()
            .map(|(service, method)| (account(service), method_number(method)))
            .collect()
    }

    /// (service, method) of each action a host is handed.
    fn services(submit: &Submit) -> Vec<(AccountNumber, MethodNumber)> {
        submit
            .actions
            .iter()
            .map(|a| (a.service, a.method))
            .collect()
    }

    /// The record a host is handed as the body of a `submit`.
    fn record_in(body: &[u8]) -> SubmitCall {
        psio::from_pssz(body).expect("a submit's body is one packed SubmitCall")
    }

    /// The transaction in that record.
    fn submit_in(body: &[u8]) -> Submit {
        record_in(body).submit
    }

    /// A transaction's result as a host gives it: packed, with the id `id`
    /// repeated and nothing else known.
    fn applied(id: u8) -> Vec<u8> {
        psio::to_pssz(&Applied {
            id: Some([id; 32]),
            ..Applied::default()
        })
    }
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A module that records what it is delivered and sends what the test
    /// has lined up for it.
    #[derive(Default)]
    struct Script {
        seen: Vec<Envelope>,
        /// Sent after the next delivery.
        to_send: Vec<Envelope>,
        /// Answers every request with its own body.
        echo: bool,
        /// Answers every request with nothing, BEFORE what was lined up:
        /// as a module built on the library does whose method returns and
        /// leaves a task of the module's own to run on in the same entry.
        answers_first: bool,
        /// Has no method at all, as a module built on the library has
        /// none it does not declare: a request is answered that there is
        /// no such method, a notification with nothing.
        knows_none: bool,
        trap: bool,
        /// The contract it declares (0: it names none).
        contract: u32,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Script>>);

    impl ModuleIo for Fake {
        fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>> {
            let mut script = self.0.borrow_mut();
            if script.trap {
                anyhow::bail!("unreachable executed");
            }
            script.seen.push(envelope.clone());
            let mut out: Vec<Envelope> = script.to_send.drain(..).collect();
            for e in &mut out {
                if e.instance == 0 {
                    e.instance = envelope.instance;
                }
            }
            if script.answers_first && envelope.request != 0 && envelope.in_reply_to.is_none() {
                out.insert(
                    0,
                    Envelope {
                        instance: envelope.instance,
                        in_reply_to: Some(envelope.request),
                        method: "ok".to_string(),
                        ..Envelope::default()
                    },
                );
            }
            if script.echo && envelope.request != 0 && envelope.in_reply_to.is_none() {
                out.push(Envelope {
                    instance: envelope.instance,
                    in_reply_to: Some(envelope.request),
                    // A lie the broker must not carry.
                    from: "host".to_string(),
                    method: "ok".to_string(),
                    body: envelope.body.clone(),
                    ..Envelope::default()
                });
            }
            if script.knows_none && envelope.request != 0 && envelope.in_reply_to.is_none() {
                let why = psibase_client_plugin::Error::unknown_method(&envelope.method);
                out.push(Envelope {
                    instance: envelope.instance,
                    in_reply_to: Some(envelope.request),
                    to: envelope.from.clone(),
                    method: "error".to_string(),
                    body: psio::to_pssz(&why.to_string()),
                    ..Envelope::default()
                });
            }
            Ok(out)
        }
        fn contract(&self) -> u32 {
            match self.0.borrow().contract {
                0 => CONTRACT,
                contract => contract,
            }
        }
    }

    impl Fake {
        /// A module that declares the contract that carries streams.
        fn streams() -> Fake {
            let fake = Fake::default();
            fake.0.borrow_mut().contract = CONTRACT_STREAMS;
            fake
        }
        fn seen(&self) -> Vec<Envelope> {
            self.0.borrow().seen.clone()
        }
        fn last(&self) -> Envelope {
            self.0.borrow().seen.last().cloned().expect("a delivery")
        }
        fn send_next(&self, envelope: Envelope) {
            self.0.borrow_mut().to_send.push(envelope);
        }
        fn echo() -> Fake {
            let fake = Fake::default();
            fake.0.borrow_mut().echo = true;
            fake
        }
        /// A module that has no method ([`Script::knows_none`]).
        fn knows_no_method() -> Fake {
            let fake = Fake::default();
            fake.0.borrow_mut().knows_none = true;
            fake
        }
    }

    fn request(to: &str, method: &str, request: u64) -> Envelope {
        Envelope {
            to: to.into(),
            method: method.into(),
            request,
            body: vec![7],
            ..Envelope::default()
        }
    }

    #[test]
    fn login_is_the_first_message_and_says_user_service_chain() {
        let mut broker = Broker::new("alice", "c0ffee");
        let plugin = Fake::default();
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        let first = &plugin.seen()[0];
        assert_eq!(
            (first.from.as_str(), first.method.as_str()),
            ("host", "login")
        );
        assert_eq!(
            psio::from_pssz::<(String, String, String)>(&first.body).unwrap(),
            (
                "alice".to_string(),
                "tokens".to_string(),
                "c0ffee".to_string()
            )
        );
        assert_eq!(first.instance, broker.instance_of("tokens").unwrap());
        assert_eq!(plugin.seen().len(), 1);
    }

    #[test]
    fn a_request_is_stamped_with_its_sender_and_its_reply_finds_the_way_back() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::echo());
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        // The view claims to be somebody else.
        view.send_next(Envelope {
            from: "symbol".into(),
            ..request("tokens", "summary", 5)
        });
        broker.add_view("tokens", Box::new(view.clone()));
        assert!(broker.pump().is_empty());
        let got = plugin.last();
        assert_eq!(
            (got.from.as_str(), got.method.as_str()),
            ("tokens/view", "summary")
        );
        assert_eq!(got.origin.as_deref(), Some("tokens"));
        // The reply reaches the view under the number the view chose, from
        // the plugin (not from "host", as the plugin wrote).
        let reply = view.last();
        assert_eq!(
            (
                reply.in_reply_to,
                reply.from.as_str(),
                reply.body.as_slice()
            ),
            (Some(5), "tokens", &[7u8][..])
        );
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn a_view_talks_only_to_its_own_apps_plugin() {
        let mut broker = Broker::new("alice", "c");
        let (view, symbol) = (Fake::default(), Fake::echo());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        view.send_next(request("symbol", "price", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        assert_eq!(symbol.seen().len(), 1, "only its login");
        let reply = view.last();
        assert_eq!(
            (reply.in_reply_to, reply.method.as_str()),
            (Some(1), "error")
        );
        assert!(psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .contains("only to its own app"));
        // Nor may a view send an event, or call another view.
        view.send_next(Envelope {
            to: "view".into(),
            method: "balance_changed".into(),
            ..Envelope::default()
        });
        broker.notify("tokens/view", "key", vec![]);
        broker.pump();
        assert_eq!(broker.counters.refused, 2);
    }

    #[test]
    fn a_plugin_reaches_another_and_the_origin_is_the_view_that_started_it() {
        let mut broker = Broker::new("alice", "c");
        let (view, tokens, symbol) = (Fake::default(), Fake::default(), Fake::echo());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        view.send_next(request("tokens", "buy_symbol", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let incoming = tokens.last();
        // tokens asks symbol while serving the view's request...
        tokens.send_next(Envelope {
            on_behalf_of: Some(incoming.request),
            ..request("symbol", "price", 9)
        });
        broker.notify("tokens", "poke", vec![]);
        broker.pump();
        let at_symbol = symbol.seen()[1].clone();
        assert_eq!(
            (at_symbol.from.as_str(), at_symbol.origin.as_deref()),
            ("tokens", Some("tokens"))
        );
        // ...and on its own account when it names no request (or one that
        // is not its to serve).
        tokens.send_next(Envelope {
            on_behalf_of: Some(9999),
            ..request("symbol", "price", 10)
        });
        broker.notify("tokens", "poke", vec![]);
        broker.pump();
        assert_eq!(symbol.last().origin.as_deref(), Some("tokens"));

        // A different app's view starts a chain through its own plugin.
        let (shop_view, shop) = (Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("symbol", "price", 3)
        });
        broker.notify("shop", "poke", vec![]);
        broker.pump();
        let got = symbol.last();
        assert_eq!(
            (got.from.as_str(), got.origin.as_deref()),
            ("shop", Some("shop"))
        );
    }

    #[test]
    fn a_plugins_event_goes_to_its_own_views_only() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, tokens_view, shop_view) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_view("tokens", Box::new(tokens_view.clone()));
        broker.add_view("shop", Box::new(shop_view.clone()));
        tokens.send_next(Envelope {
            to: "view".into(),
            method: "synced".into(),
            ..Envelope::default()
        });
        broker.notify("tokens", "poke", vec![]);
        broker.pump();
        assert_eq!(
            (
                tokens_view.last().from.as_str(),
                tokens_view.last().method.as_str()
            ),
            ("tokens", "synced")
        );
        assert_eq!(shop_view.seen().len(), 1);
    }

    #[test]
    fn a_request_times_out_and_the_late_reply_is_dropped() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        view.send_next(request("tokens", "history", 4));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last();
        broker.expire(REQUEST_TIMEOUT_MS - 1, 0);
        assert_eq!(view.seen().len(), 1);
        // A question was open for 10 s of that: the request has 10 s more.
        broker.expire(REQUEST_TIMEOUT_MS + 5_000, 10_000);
        assert_eq!(view.seen().len(), 1);
        broker.expire(REQUEST_TIMEOUT_MS + 10_000, 0);
        let reply = view.last();
        assert_eq!(
            (reply.in_reply_to, reply.method.as_str()),
            (Some(4), "error")
        );
        assert_eq!(psio::from_pssz::<String>(&reply.body).unwrap(), "timed out");
        // The plugin answers after all.
        plugin.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        broker.notify("tokens", "poke", vec![]);
        broker.pump();
        assert_eq!(view.seen().len(), 2);
        assert_eq!(broker.counters.stale_replies, 1);
    }

    #[test]
    fn what_an_ended_instance_asked_is_never_answered_to_its_successor() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        view.send_next(request("tokens", "history", 4));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last();
        // The view is started again (an upgrade): a new instance.
        let view2 = Fake::default();
        broker.add_view("tokens", Box::new(view2.clone()));
        plugin.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        broker.notify("tokens", "poke", vec![]);
        broker.pump();
        assert_eq!(view2.seen().len(), 1, "only its login");
        assert_eq!(broker.counters.stale_replies, 1);
        // And a message that names an old instance is not carried.
        view2.send_next(Envelope {
            instance: 1,
            ..request("tokens", "summary", 1)
        });
        broker.notify("tokens/view", "key", vec![]);
        broker.pump();
        assert_eq!(broker.counters.refused, 1);
    }

    #[test]
    fn a_module_that_traps_fails_the_requests_it_was_to_answer() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        plugin.0.borrow_mut().trap = true;
        view.send_next(request("tokens", "summary", 2));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let reply = view.last();
        assert_eq!(
            (reply.in_reply_to, reply.method.as_str()),
            (Some(2), "error")
        );
        assert!(!broker.has("tokens"));
    }

    #[test]
    fn host_calls_come_out_and_their_answers_go_back_also_as_a_stream() {
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        plugin.send_next(request("host", "subscribe", 3));
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        let calls = broker.pump();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (
                calls[0].from.as_str(),
                calls[0].method.as_str(),
                calls[0].kind
            ),
            ("tokens", "subscribe", Kind::Plugin)
        );
        broker.host_reply(calls[0].id, "next", vec![1]);
        broker.host_reply(calls[0].id, "next", vec![2]);
        assert_eq!(plugin.seen().len(), 3);
        assert!(broker.is_open(calls[0].id));
        broker.host_fail(calls[0].id, "the connection dropped");
        assert_eq!(
            (plugin.last().in_reply_to, plugin.last().method.as_str()),
            (Some(3), "error")
        );
        assert!(!broker.is_open(calls[0].id));
        broker.host_reply(calls[0].id, "next", vec![3]);
        assert_eq!(broker.counters.stale_replies, 1);
    }

    /// THE LANDING PAGE'S APP IS `home`, written out here as a name: the
    /// broker goes by the library's constant, and this test turns red
    /// when that constant moves. An app called `www` (the name that had
    /// the standing before) runs beside from the start and is told
    /// nothing, with a landing page or without one.
    #[test]
    fn a_plugins_changed_state_is_told_to_the_landing_pages_plugin_and_to_nobody_else() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, home, shop) = (Fake::default(), Fake::default(), Fake::default());
        let www = Fake::default();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("www", Box::new(www.clone()));
        let changed = || Envelope {
            to: "host".into(),
            method: "card_changed".into(),
            ..Envelope::default()
        };
        // No landing page runs: it goes nowhere, and is no host call.
        tokens.send_next(changed());
        assert!(poke(&mut broker, "tokens").is_empty());
        broker.add_plugin("home", Box::new(home.clone()));
        tokens.send_next(changed());
        assert!(
            poke(&mut broker, "tokens").is_empty(),
            "the driver is not asked anything"
        );
        let told = home.last();
        assert_eq!(
            (told.from.as_str(), told.method.as_str(), told.request),
            ("tokens", "card_changed", 0)
        );
        assert_eq!(
            psio::from_pssz::<(String,)>(&told.body).unwrap().0,
            "tokens",
            "which app: the broker's word"
        );
        assert!(shop.seen().iter().all(|e| e.method != "card_changed"));
        assert!(
            www.seen().iter().all(|e| e.method != "card_changed"),
            "the app called www has no standing by its name"
        );
        // The landing page's own changes are not told to itself.
        let before = home.seen().len();
        home.send_next(changed());
        poke(&mut broker, "home");
        assert_eq!(
            home.seen()
                .iter()
                .filter(|e| e.method == "card_changed")
                .count(),
            1
        );
        assert!(home.seen().len() > before);
    }

    /// THE LANDING PAGE'S PLUGIN NEED NOT KNOW `card_changed`. It is told
    /// as a notification: under no number, and with nothing kept open for
    /// an answer. A module built on the library answers a REQUEST it has
    /// no method for by saying so, and a notification it has no method
    /// for with nothing (`psibase_client_plugin::rt`); the landing plugin
    /// of this test does the same. So after two changes: the app whose
    /// state changed was told nothing back, the driver was asked nothing,
    /// neither count of the broker's moved, and the second change was
    /// told as the first was. THE FAULT: the change told as a request of
    /// the sender's: the landing plugin's "no such method" is carried
    /// back to an app that asked nothing.
    #[test]
    fn a_landing_plugin_that_knows_no_card_changed_is_told_and_nobody_hears_of_it() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, home) = (Fake::default(), Fake::knows_no_method());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("home", Box::new(home.clone()));
        let changed = || Envelope {
            to: "host".into(),
            method: "card_changed".into(),
            ..Envelope::default()
        };
        tokens.send_next(changed());
        let first = poke(&mut broker, "tokens").len();
        tokens.send_next(changed());
        let second = poke(&mut broker, "tokens").len();
        let back: Vec<String> = tokens
            .seen()
            .iter()
            .filter(|e| e.method != "login" && e.method != "poke")
            .map(|e| format!("{} from {}", e.method, e.from))
            .collect();
        let told: Vec<u64> = home
            .seen()
            .iter()
            .filter(|e| e.method == "card_changed")
            .map(|e| e.request)
            .collect();
        assert_eq!(
            (
                back,
                (first, second),
                (broker.counters.stale_replies, broker.counters.refused),
                told
            ),
            (vec![], (0, 0), (0, 0), vec![0, 0])
        );
    }

    #[test]
    fn a_stream_its_asker_let_go_of_is_cancelled_at_the_host() {
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        plugin.send_next(request("host", "subscribe", 3));
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        let calls = broker.pump();
        let subscription = calls[0].id;
        // Somebody else's number, or a number that is nobody's: nothing.
        plugin.send_next(Envelope {
            to: "host".into(),
            method: "cancel".into(),
            body: psio::to_pssz(&99u64),
            ..Envelope::default()
        });
        assert!(poke(&mut broker, "tokens").is_empty());
        assert!(broker.is_open(subscription));
        plugin.send_next(Envelope {
            to: "host".into(),
            method: "cancel".into(),
            body: psio::to_pssz(&3u64),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (calls[0].method.as_str(), calls[0].id, calls[0].notification),
            (CANCELLED, subscription, true)
        );
        assert!(!broker.is_open(subscription));
        // What the host still sends for it is dropped.
        broker.host_reply(subscription, "next", vec![1]);
        assert_eq!(broker.counters.stale_replies, 1);
    }

    #[test]
    fn a_plugin_is_loaded_when_first_addressed_and_an_outside_caller_is_answered() {
        let mut broker = Broker::new("alice", "c");
        let loaded = Rc::new(RefCell::new(Vec::new()));
        let log = loaded.clone();
        broker.set_loader(Box::new(move |service| {
            log.borrow_mut().push(service.to_string());
            if service == "tokens" {
                Ok(Box::new(Fake::echo()) as Box<dyn ModuleIo>)
            } else {
                anyhow::bail!("{service} has no client plugin")
            }
        }));
        let id = broker.request_as("tokens/view", "tokens", "summary", vec![1]);
        broker.pump();
        let out = broker.take_outside();
        assert_eq!(
            (
                out[0].in_reply_to,
                out[0].method.as_str(),
                out[0].body.as_slice()
            ),
            (Some(id), "ok", &[1u8][..])
        );
        // As a view it reaches its own app only.
        let id = broker.request_as("tokens/view", "nosuch", "x", vec![]);
        broker.pump();
        let out = broker.take_outside();
        assert_eq!(
            (out[0].in_reply_to, out[0].method.as_str()),
            (Some(id), "error")
        );
        assert_eq!(*loaded.borrow(), ["tokens"]);
    }

    // ---- transactions ----

    use psibase_client_plugin::host::Action;

    fn host_request(method: &str, request: u64, body: Vec<u8>, serving: u64) -> Envelope {
        Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            body,
            on_behalf_of: Some(serving),
            ..Envelope::default()
        }
    }

    /// The packed arguments of a `table_get` the broker hands on: for a
    /// test whose module makes some host call that is no transaction. (A
    /// table call that does not read is not handed on: `table_bounds`.)
    fn a_get() -> Vec<u8> {
        psio::to_pssz(&args::table_get {
            table: "t".to_string(),
            key: vec![7],
        })
    }

    /// One action of the plugin's own service: it names none.
    fn action(method: &str) -> Vec<Action> {
        vec![Action {
            method: method_number(method),
            data: vec![1, 2],
            service: None,
        }]
    }

    /// Delivers something to `module` so that what the test lined up is sent.
    fn poke(broker: &mut Broker, address: &str) -> Vec<HostCall> {
        broker.notify(address, "poke", vec![]);
        broker.pump()
    }

    #[test]
    fn a_users_own_view_on_its_own_service_is_not_asked_and_the_service_is_the_brokers() {
        let mut broker = Broker::new("alice", "c");
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let serving = tokens.last().request;
        tokens.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(action("credit"),)),
            serving,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, SUBMIT);
        assert!(!calls[0].confirm, "signed in is the approval");
        let submit = submit_in(&calls[0].body);
        assert_eq!(
            submit.actions,
            [TxAction {
                service: account("tokens"),
                method: method_number("credit"),
                data: vec![1, 2]
            }]
        );
    }

    // ---- evidence: `submit_with` ----

    /// A piece that names the account called `verify`, by its number.
    fn piece(verify: &str, claim: usize, proof: usize) -> Evidence {
        piece_of(account(verify), claim, proof)
    }

    fn piece_of(verify_service: AccountNumber, claim: usize, proof: usize) -> Evidence {
        Evidence {
            verify_service,
            claim: vec![9; claim],
            proof: vec![8; proof],
        }
    }

    /// A bridge's own view asked its plugin something; the plugin is
    /// serving that request.
    fn a_bridge(broker: &mut Broker) -> (Fake, Fake, u64) {
        let (view, bridge) = (Fake::default(), Fake::default());
        broker.add_plugin("ethbridge", Box::new(bridge.clone()));
        view.send_next(request("ethbridge", "prove", 1));
        broker.add_view("ethbridge", Box::new(view.clone()));
        broker.pump();
        let serving = bridge.last().request;
        (view, bridge, serving)
    }

    fn with(evidence: Vec<Evidence>) -> Vec<u8> {
        psio::to_pssz(&(action("deposit"), evidence))
    }

    /// What `module` was answered to its request `local`: the reply's
    /// method and, of a failure, its words.
    fn said(module: &Fake, local: u64) -> (String, String) {
        let reply = module
            .seen()
            .into_iter()
            .rev()
            .find(|e| e.in_reply_to == Some(local))
            .expect("an answer");
        let words = if reply.method == ERROR {
            psio::from_pssz::<String>(&reply.body).unwrap()
        } else {
            String::new()
        };
        (reply.method, words)
    }

    #[test]
    fn evidence_rides_on_the_apps_own_transaction_for_a_verify_service_the_host_listed() {
        let mut broker = Broker::new("alice", "c");
        let (_view, bridge, serving) = a_bridge(&mut broker);
        broker.set_allowed_verifiers(
            "ethbridge",
            vec![account("ethbridge"), account("verify-eth")],
        );
        let evidence = vec![piece("verify-eth", 32, 5000), piece("ethbridge", 1, 0)];
        bridge.send_next(host_request(
            "submit_with",
            7,
            with(evidence.clone()),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, SUBMIT);
        assert!(
            !calls[0].confirm,
            "its own view, its own service: nobody is asked"
        );
        let submit = submit_in(&calls[0].body);
        assert_eq!(
            submit.actions,
            [TxAction {
                service: account("ethbridge"),
                method: method_number("deposit"),
                data: vec![1, 2]
            }]
        );
        assert_eq!(
            submit.evidence,
            Some(evidence),
            "the plugin's bytes, in the plugin's order"
        );
        assert_eq!(
            submit.evidence_by,
            Some(vec![account("ethbridge"); 2]),
            "each piece is the submitting plugin's own"
        );
        // With none it is `submit`, and the host is handed no evidence.
        bridge.send_next(host_request("submit_with", 8, with(vec![]), serving));
        let calls = poke(&mut broker, "ethbridge");
        assert_eq!(submit_in(&calls[0].body).evidence, None);
        // A transaction without evidence packs as it did before the member existed... and is read by a reader of now.
        #[derive(PsszPack)]
        struct Before {
            actions: Vec<TxAction>,
        }
        let old = psio::to_pssz(&Before {
            actions: submit.actions.clone(),
        });
        assert_eq!(
            psio::from_pssz::<Submit>(&old).unwrap(),
            Submit {
                actions: submit.actions,
                evidence: None,
                evidence_by: None,
                own: None
            }
        );
    }

    // A piece names an account by its NUMBER, and what a piece may name of
    // another account than the attaching app's own is an app: a number
    // that spells an app's name. A number that spells none (a name too
    // long for the code is numbered by a hash, and the chain says such an
    // account as `#...`) gives no name to hold to that rule. So a verify
    // service with such a number is named by no evidence, though the host
    // listed the very account: on the plugin's own transaction
    // (`submit_with`) and attached to another plugin's (`tx_prove`). One
    // the host did not list is refused in the same words: what an account
    // is comes before whose it is. A listed service whose number spells its
    // name rides beside them.
    #[test]
    fn a_verify_service_whose_number_spells_no_name_is_named_by_no_evidence_though_listed() {
        // Hashed: `tkbznonku`, and every name of 24 characters.
        let (long, unlisted) = ("abcdefghijklmnopqrstuvwx", "abcdefghijklmnopqrstuvwy");
        let said_by_the_chain = |name: &str| {
            let text = account(name).text();
            assert!(text.starts_with('#'), "{name} is hashed: {text}");
            AccountNumber::from_text(&text).unwrap()
        };
        assert_eq!(account("tkbznonku").text(), "#lahl5g6q6hxia");
        let refused = |name: &str| (ERROR.to_string(), not_named(&account(name).text()));

        let mut broker = Broker::new("alice", "c");
        let (_view, bridge, serving) = a_bridge(&mut broker);
        broker.set_allowed_verifiers(
            "ethbridge",
            vec![
                account("ethbridge"),
                account("verify-eth"),
                said_by_the_chain("tkbznonku"),
                said_by_the_chain(long),
            ],
        );
        for (local, verify) in [(7u64, "tkbznonku"), (8, long), (9, unlisted)] {
            bridge.send_next(host_request(
                "submit_with",
                local,
                with(vec![piece("verify-eth", 32, 10), piece(verify, 32, 10)]),
                serving,
            ));
            assert!(poke(&mut broker, "ethbridge").is_empty(), "{verify}");
            assert_eq!(said(&bridge, local), refused(verify), "{verify}");
        }
        // The listed service whose number spells its name, alone: it rides.
        let evidence = vec![piece("verify-eth", 32, 5000)];
        bridge.send_next(host_request(
            "submit_with",
            10,
            with(evidence.clone()),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        assert_eq!(
            calls.iter().map(|c| c.method.as_str()).collect::<Vec<_>>(),
            [SUBMIT],
            "handed to the driver: {:?}",
            bridge
                .seen()
                .last()
                .map(|e| psio::from_pssz::<String>(&e.body))
        );
        let submit = submit_in(&calls[0].body);
        assert_eq!(submit.evidence, Some(evidence));

        // Attached to a transaction another plugin opened.
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        broker.set_allowed_verifiers(
            "relay",
            vec![
                account("relay"),
                account("verify-rly"),
                said_by_the_chain("tkbznonku"),
                said_by_the_chain(long),
            ],
        );
        for (local, verify) in [(5u64, long), (6, "tkbznonku"), (7, unlisted)] {
            c.relay.send_next(host_request(
                "tx_prove",
                local,
                prove(c.handle, vec![piece(verify, 32, 10)]),
                c.at_relay,
            ));
            assert!(poke(&mut broker, "relay").is_empty(), "{verify}");
            assert_eq!(said(&c.relay, local), refused(verify), "{verify}");
        }
        c.relay.send_next(host_request(
            "tx_prove",
            8,
            prove(c.handle, vec![piece("verify-rly", 32, 4000)]),
            c.at_relay,
        ));
        assert!(poke(&mut broker, "relay").is_empty());
        assert_eq!(said(&c.relay, 8), (OK.to_string(), String::new()));
    }

    #[test]
    fn evidence_is_refused_by_default_for_another_verify_service_and_for_every_key_verifier() {
        let mut broker = Broker::new("alice", "c");
        let (_view, bridge, serving) = a_bridge(&mut broker);
        // No list for the app: refused, whatever it names (its own account too).
        for (local, verify) in [(7, "verify-eth"), (8, "ethbridge")] {
            bridge.send_next(host_request(
                "submit_with",
                local,
                with(vec![piece(verify, 32, 10)]),
                serving,
            ));
            assert!(poke(&mut broker, "ethbridge").is_empty(), "{verify}");
            let (method, words) = said(&bridge, local);
            assert_eq!(method, ERROR);
            assert!(
                words.contains("no verify service is known to be ethbridge's"),
                "{words}"
            );
        }
        // A list: what is not on it is refused, one bad piece among good ones too.
        broker.set_allowed_verifiers(
            "ethbridge",
            vec![
                account("ethbridge"),
                account("verify-eth"),
                account("verify-384"),
                account("verify-k1"),
            ],
        );
        bridge.send_next(host_request(
            "submit_with",
            9,
            with(vec![
                piece("verify-eth", 32, 10),
                piece("verify-btc", 32, 10),
            ]),
            serving,
        ));
        assert!(poke(&mut broker, "ethbridge").is_empty());
        assert!(
            said(&bridge, 9)
                .1
                .contains("verify-btc is not a verify service of ethbridge's"),
            "{:?}",
            said(&bridge, 9)
        );
        // The chain's key verifiers: never, even where the host's list has them.
        for (local, verify) in [
            (10u64, "verify-384"),
            (11, "verify-k1"),
            (12, "verify-r1"),
            (13, "verify-br1"),
        ] {
            bridge.send_next(host_request(
                "submit_with",
                local,
                with(vec![piece(verify, 32, 10)]),
                serving,
            ));
            assert!(poke(&mut broker, "ethbridge").is_empty(), "{verify}");
            assert!(
                said(&bridge, local)
                    .1
                    .contains("checks the signatures of accounts"),
                "{verify}: {:?}",
                said(&bridge, local)
            );
        }
        // The number that is no account's.
        bridge.send_next(host_request(
            "submit_with",
            14,
            with(vec![piece_of(AccountNumber::new(0), 32, 10)]),
            serving,
        ));
        assert!(poke(&mut broker, "ethbridge").is_empty());
        assert_eq!(said(&bridge, 14), (ERROR.to_string(), not_named("")));
        // Another app's list is not this app's.
        broker.set_allowed_verifiers("btcbridge", vec![account("verify-btc")]);
        bridge.send_next(host_request(
            "submit_with",
            15,
            with(vec![piece("verify-btc", 32, 10)]),
            serving,
        ));
        assert!(poke(&mut broker, "ethbridge").is_empty());
        // Forgotten (the module changed): default deny again.
        broker.forget_allowed_verifiers("ethbridge");
        bridge.send_next(host_request(
            "submit_with",
            16,
            with(vec![piece("verify-eth", 32, 10)]),
            serving,
        ));
        assert!(poke(&mut broker, "ethbridge").is_empty());
    }

    // ---- an app's own validator: `<app>+255` (gofractally/psibase#2954) ----

    /// Who is signed in: a name its number gives back, and a hashed one.
    const SIGNED_IN: [&str; 2] = ["alice", "tkbznonku"];

    /// `app`'s own view asked its plugin something; the plugin is serving
    /// that request. (As [`a_bridge`], for any app.)
    fn an_app(broker: &mut Broker, app: &str) -> (Fake, Fake, u64) {
        let (view, plugin) = (Fake::default(), Fake::default());
        assert!(broker.add_plugin(app, Box::new(plugin.clone())));
        view.send_next(request(app, "prove", 1));
        assert!(broker.add_view(app, Box::new(view.clone())));
        broker.pump();
        let serving = plugin.last().request;
        (view, plugin, serving)
    }

    /// What a piece is refused with when what it names is no app's name
    /// and no app's validator.
    fn not_named(verify: &str) -> String {
        format!("{verify:?} is not what a piece of evidence may name: an app's name, or an app's name and +255 (its validator)")
    }

    /// What a piece is refused with when the host did not list what it names for `app`.
    fn not_listed(verify: &str, app: &str) -> String {
        format!("{verify} is not a verify service of {app}'s (its own account, its own validator, or one its package installed with it)")
    }

    // An app folder's validator is the app's sub-account 255: the code of
    // the file its manifest gives `"+255"`. The app's own plugin names it by the app's
    // name and `+255`, and where the host listed that account for the app
    // (by NUMBER, as the chain says it) the evidence rides on the plugin's
    // own transaction. With an app whose name is hashed too.
    #[test]
    fn a_plugin_names_its_own_apps_validator_in_the_evidence_of_its_own_transaction() {
        let long = "abcdefghijklmnopqrstuvwx";
        assert!(
            account("tkbznonku").text().starts_with('#') && account(long).text().starts_with('#')
        );
        for user in SIGNED_IN {
            for app in ["ethrelay", "tkbznonku", long] {
                let validator = format!("{app}+255");
                // (The validator is another account than the app: its number is the app's with 255.)
                assert_eq!(account(&validator).value, account(app).value + 255);
                let mut broker = Broker::new(user, "c");
                let (_view, plugin, serving) = an_app(&mut broker, app);
                broker.set_allowed_verifiers(app, vec![account(app), account(&validator)]);
                let evidence = vec![piece(&validator, 32, 5000), piece(app, 1, 0)];
                plugin.send_next(host_request(
                    "submit_with",
                    7,
                    with(evidence.clone()),
                    serving,
                ));
                let calls = poke(&mut broker, app);
                assert_eq!(
                    calls.iter().map(|c| c.method.as_str()).collect::<Vec<_>>(),
                    [SUBMIT],
                    "{user}, {app}: handed to the driver: {:?}",
                    plugin
                        .seen()
                        .last()
                        .map(|e| psio::from_pssz::<String>(&e.body))
                );
                let submit = submit_in(&calls[0].body);
                assert_eq!(submit.evidence, Some(evidence), "{user}, {app}");
                assert_eq!(
                    submit.evidence_by,
                    Some(vec![account(app); 2]),
                    "{user}, {app}"
                );
            }
        }
    }

    // The same where the plugin attaches its evidence to a transaction
    // another plugin opened and handed it.
    #[test]
    fn a_plugin_names_its_own_apps_validator_in_evidence_it_attaches_to_anothers_transaction() {
        for user in SIGNED_IN {
            let mut broker = Broker::new(user, "c");
            let c = a_carry(&mut broker);
            broker.set_allowed_verifiers("relay", vec![account("relay"), account("relay+255")]);
            c.relay.send_next(host_request(
                "tx_prove",
                5,
                prove(c.handle, vec![piece("relay+255", 32, 4000)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert_eq!(said(&c.relay, 5), (OK.to_string(), String::new()), "{user}");
            // It leaves with the opener's transaction, as relay's piece.
            c.bridge.send_next(host_request(
                "tx_submit",
                7,
                psio::to_pssz(&(c.handle,)),
                c.at_bridge,
            ));
            let calls = poke(&mut broker, "bridge");
            let call = calls
                .iter()
                .find(|call| call.method == SUBMIT)
                .expect("handed to the driver");
            let submit = submit_in(&call.body);
            assert_eq!(
                submit.evidence,
                Some(vec![piece("relay+255", 32, 4000)]),
                "{user}"
            );
            assert_eq!(submit.evidence_by, Some(vec![account("relay")]), "{user}");
        }
    }

    // What a piece may name is an app, or an app's sub-account 255. No
    // other sub-account of the app, no account whose name is not an app's
    // (a node-local service, a name that begins with a digit), and no
    // account whose number spells no name, though the host listed the very
    // account. (A piece names an account by its NUMBER: text that is no
    // account's has none, and cannot be put in a piece at all.)
    #[test]
    fn no_other_sub_account_and_no_account_that_is_no_apps_is_named_in_evidence() {
        for user in SIGNED_IN {
            for (n, bad) in [
                "ethrelay+1",
                "ethrelay+2",
                "ethrelay+254",
                "x-relay+255",
                "1relay+255",
                "#lahl5g6q6hxia+255",
                "255",
            ]
            .into_iter()
            .enumerate()
            {
                // On the app's own transaction.
                let mut broker = Broker::new(user, "c");
                let (_view, plugin, serving) = an_app(&mut broker, "ethrelay");
                let mut listed = vec![account("ethrelay"), account("ethrelay+255")];
                // (The host listed that very account.)
                listed.push(account(bad));
                broker.set_allowed_verifiers("ethrelay", listed.clone());
                plugin.send_next(host_request(
                    "submit_with",
                    7,
                    with(vec![piece("ethrelay+255", 32, 10), piece(bad, 32, 10)]),
                    serving,
                ));
                poke(&mut broker, "ethrelay");
                assert_eq!(
                    said(&plugin, 7),
                    (ERROR.to_string(), not_named(bad)),
                    "{user}, {bad:?}"
                );
                // Attached to another plugin's.
                let mut broker = Broker::new(user, "c");
                let c = a_carry(&mut broker);
                let mut listed = vec![account("relay"), account("relay+255")];
                let bad = bad.replace("ethrelay", "relay");
                listed.push(account(&bad));
                broker.set_allowed_verifiers("relay", listed);
                c.relay.send_next(host_request(
                    "tx_prove",
                    5,
                    prove(c.handle, vec![piece(&bad, 32, 10)]),
                    c.at_relay,
                ));
                poke(&mut broker, "relay");
                assert_eq!(
                    said(&c.relay, 5),
                    (ERROR.to_string(), not_named(&bad)),
                    "{user}, {bad:?} ({n})"
                );
            }
        }
    }

    // Another app's validator is not a plugin's to name, in both places:
    // not though the host listed it for the app (one package installed
    // both, say). (The bridge's plugin naming `ethrelay+255`.) And an
    // app's own is named only where the host listed it.
    #[test]
    fn another_apps_validator_is_not_a_plugins_to_name_in_evidence() {
        for user in SIGNED_IN {
            let mut broker = Broker::new(user, "c");
            let (_view, bridge, serving) = a_bridge(&mut broker);
            broker.set_allowed_verifiers(
                "ethbridge",
                vec![
                    account("ethbridge"),
                    account("ethbridge+255"),
                    account("verify-eth"),
                    account("ethrelay"),
                    account("ethrelay+255"),
                ],
            );
            // (The other app has its own on its own list.)
            broker.set_allowed_verifiers(
                "ethrelay",
                vec![account("ethrelay"), account("ethrelay+255")],
            );
            bridge.send_next(host_request(
                "submit_with",
                7,
                with(vec![
                    piece("ethbridge+255", 32, 10),
                    piece("ethrelay+255", 32, 10),
                ]),
                serving,
            ));
            poke(&mut broker, "ethbridge");
            assert_eq!(
                said(&bridge, 7),
                (ERROR.to_string(), not_listed("ethrelay+255", "ethbridge")),
                "{user}"
            );
            // And its own, where the host did not list it (no such account, or its code not flagged).
            broker.set_allowed_verifiers(
                "ethbridge",
                vec![account("ethbridge"), account("verify-eth")],
            );
            bridge.send_next(host_request(
                "submit_with",
                8,
                with(vec![piece("ethbridge+255", 32, 10)]),
                serving,
            ));
            poke(&mut broker, "ethbridge");
            assert_eq!(
                said(&bridge, 8),
                (ERROR.to_string(), not_listed("ethbridge+255", "ethbridge")),
                "{user}"
            );

            let mut broker = Broker::new(user, "c");
            let c = a_carry(&mut broker);
            broker.set_allowed_verifiers(
                "relay",
                vec![
                    account("relay"),
                    account("relay+255"),
                    account("other"),
                    account("other+255"),
                ],
            );
            broker.set_allowed_verifiers("other", vec![account("other"), account("other+255")]);
            c.relay.send_next(host_request(
                "tx_prove",
                5,
                prove(c.handle, vec![piece("other+255", 32, 10)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert_eq!(
                said(&c.relay, 5),
                (ERROR.to_string(), not_listed("other+255", "relay")),
                "{user}"
            );
            // And its own, where the host did not list it.
            broker.set_allowed_verifiers("relay", vec![account("relay"), account("other")]);
            c.relay.send_next(host_request(
                "tx_prove",
                6,
                prove(c.handle, vec![piece("relay+255", 32, 10)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert_eq!(
                said(&c.relay, 6),
                (ERROR.to_string(), not_listed("relay+255", "relay")),
                "{user}"
            );
        }
    }

    // The chain's key verifiers stay out, whatever the host listed.
    #[test]
    fn a_key_verifier_is_named_by_no_evidence_whatever_the_host_listed() {
        for user in SIGNED_IN {
            for (n, verify) in psibase_client_plugin::host::KEY_VERIFIERS
                .iter()
                .enumerate()
            {
                let mut broker = Broker::new(user, "c");
                let (_view, plugin, serving) = an_app(&mut broker, "ethrelay");
                broker.set_allowed_verifiers(
                    "ethrelay",
                    vec![account("ethrelay"), account("ethrelay+255"), *verify],
                );
                plugin.send_next(host_request(
                    "submit_with",
                    7,
                    with(vec![
                        piece("ethrelay+255", 32, 10),
                        piece_of(*verify, 32, 10),
                    ]),
                    serving,
                ));
                poke(&mut broker, "ethrelay");
                assert_eq!(
                    said(&plugin, 7),
                    (
                        ERROR.to_string(),
                        format!("{verify} checks the signatures of accounts: no evidence names it")
                    ),
                    "{user}, {verify} ({n})"
                );
            }
        }
    }

    #[test]
    fn evidence_over_any_bound_is_refused() {
        use psibase_client_plugin::host::{MAX_CLAIM, MAX_EVIDENCE, MAX_PROOF, MAX_PROOFS_TOTAL};
        let mut broker = Broker::new("alice", "c");
        let (_view, bridge, serving) = a_bridge(&mut broker);
        broker.set_allowed_verifiers("ethbridge", vec![account("verify-eth")]);
        let half = MAX_PROOFS_TOTAL / 2;
        let refused: Vec<(Vec<Evidence>, &str)> = vec![
            (
                vec![piece("verify-eth", 32, 1); MAX_EVIDENCE + 1],
                "at most 8 pieces",
            ),
            (vec![piece("verify-eth", 0, 1)], "a claim is 1 to 64 bytes"),
            (
                vec![piece("verify-eth", MAX_CLAIM + 1, 1)],
                "a claim is 1 to 64 bytes",
            ),
            (
                vec![piece("verify-eth", 32, MAX_PROOF + 1)],
                "a proof is at most 1048576 bytes",
            ),
            (
                vec![
                    piece("verify-eth", 32, half),
                    piece("verify-eth", 32, half),
                    piece("verify-eth", 32, 1),
                ],
                "at most 1048576 bytes together",
            ),
        ];
        for (n, (evidence, why)) in refused.into_iter().enumerate() {
            let local = 20 + n as u64;
            bridge.send_next(host_request("submit_with", local, with(evidence), serving));
            assert!(poke(&mut broker, "ethbridge").is_empty(), "{why}");
            assert!(
                said(&bridge, local).1.contains(why),
                "{why}: {:?}",
                said(&bridge, local).1
            );
        }
        // At each bound: taken.
        let most =
            vec![piece("verify-eth", MAX_CLAIM, MAX_PROOFS_TOTAL / MAX_EVIDENCE); MAX_EVIDENCE];
        bridge.send_next(host_request("submit_with", 40, with(most), serving));
        assert_eq!(poke(&mut broker, "ethbridge").len(), 1);
        bridge.send_next(host_request(
            "submit_with",
            41,
            with(vec![piece("verify-eth", 1, MAX_PROOF)]),
            serving,
        ));
        assert_eq!(poke(&mut broker, "ethbridge").len(), 1);
    }

    // ---- evidence on a shared transaction: `tx_prove` ----

    /// Bridge's view asks bridge's plugin, which opens a transaction, adds
    /// its own action and asks relay's plugin. (bridge's view, bridge,
    /// relay, a stranger; bridge's request, the handle, relay's request.)
    struct Carry {
        bridge: Fake,
        relay: Fake,
        other: Fake,
        at_bridge: u64,
        handle: u64,
        at_relay: u64,
    }

    fn a_carry(broker: &mut Broker) -> Carry {
        let (view, bridge, relay, other) = (
            Fake::default(),
            Fake::default(),
            Fake::default(),
            Fake::default(),
        );
        broker.add_plugin("bridge", Box::new(bridge.clone()));
        broker.add_plugin("relay", Box::new(relay.clone()));
        broker.add_plugin("other", Box::new(other.clone()));
        broker.set_allowed_verifiers("bridge", vec![account("bridge")]);
        broker.set_allowed_verifiers("relay", vec![account("relay"), account("verify-rly")]);
        broker.set_allowed_verifiers("other", vec![account("other"), account("verify-oth")]);
        view.send_next(request("bridge", "receive", 1));
        broker.add_view("bridge", Box::new(view.clone()));
        broker.pump();
        let at_bridge = bridge.last().request;
        bridge.send_next(host_request("tx_open", 2, Vec::new(), at_bridge));
        poke(broker, "bridge");
        let handle: u64 = psio::from_pssz(
            &bridge
                .seen()
                .into_iter()
                .find(|e| e.in_reply_to == Some(2))
                .unwrap()
                .body,
        )
        .unwrap();
        bridge.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, action("receive"))),
            at_bridge,
        ));
        poke(broker, "bridge");
        bridge.send_next(Envelope {
            on_behalf_of: Some(at_bridge),
            ..request("relay", "prove_into", 4)
        });
        poke(broker, "bridge");
        let at_relay = relay.last().request;
        Carry {
            bridge,
            relay,
            other,
            at_bridge,
            handle,
            at_relay,
        }
    }

    fn prove(handle: u64, evidence: Vec<Evidence>) -> Vec<u8> {
        psio::to_pssz(&(handle, evidence))
    }

    #[test]
    fn a_plugin_handed_a_transaction_attaches_its_own_packages_evidence_and_it_is_signed_unasked() {
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        // Relay's plugin, serving bridge's request, attaches its own package's verifier's claim.
        c.relay.send_next(host_request(
            "tx_prove",
            5,
            prove(c.handle, vec![piece("verify-rly", 32, 4000)]),
            c.at_relay,
        ));
        assert!(poke(&mut broker, "relay").is_empty());
        assert_eq!(said(&c.relay, 5).0, OK);
        // The opener may attach its own, too; the order is the order attached.
        c.bridge.send_next(host_request(
            "tx_prove",
            6,
            prove(c.handle, vec![piece("bridge", 8, 1)]),
            c.at_bridge,
        ));
        poke(&mut broker, "bridge");
        assert_eq!(said(&c.bridge, 6).0, OK);
        c.bridge.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        let call = calls
            .iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver");
        // Bridge's view, bridge's plugin, bridge's action: nobody is asked, and it is under no permission.
        assert!(!call.confirm && call.under.is_none());
        assert_eq!(
            (call.app.as_str(), call.origin.as_str()),
            ("bridge", "bridge")
        );
        let submit = submit_in(&call.body);
        assert_eq!(services(&submit), by_name([("bridge", "receive")]));
        assert_eq!(
            submit.evidence,
            Some(vec![piece("verify-rly", 32, 4000), piece("bridge", 8, 1)])
        );
        // Each piece says whose it is: the broker's word, for the host that checks again.
        assert_eq!(
            submit.evidence_by,
            Some(vec![account("relay"), account("bridge")])
        );
    }

    #[test]
    fn evidence_is_attached_only_for_the_attaching_plugins_own_package_and_never_a_key_verifier() {
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        let before = broker.counters.refused;
        // BRIDGE attaching relay's verifier itself: it is not bridge's.
        c.bridge.send_next(host_request(
            "tx_prove",
            5,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_bridge,
        ));
        poke(&mut broker, "bridge");
        assert_eq!(said(&c.bridge, 5), (ERROR.to_string(), "verify-rly is not a verify service of bridge's (its own account, its own validator, or one its package installed with it)".to_string()));
        // Relay attaching another package's verifier, or bridge's own account.
        for (n, verify) in [(6u64, "verify-oth"), (7, "bridge")] {
            c.relay.send_next(host_request(
                "tx_prove",
                n,
                prove(c.handle, vec![piece(verify, 32, 10)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert!(
                said(&c.relay, n)
                    .1
                    .contains(&format!("{verify} is not a verify service of relay's")),
                "{:?}",
                said(&c.relay, n)
            );
        }
        // A key verifier, whatever a list says.
        broker.set_allowed_verifiers(
            "relay",
            vec![
                account("relay"),
                account("verify-rly"),
                account("verify-384"),
                account("verify-k1"),
                account("verify-r1"),
                account("verify-br1"),
            ],
        );
        for (n, verify) in psibase_client_plugin::host::KEY_VERIFIERS
            .iter()
            .enumerate()
        {
            let n = 10 + n as u64;
            c.relay.send_next(host_request(
                "tx_prove",
                n,
                prove(c.handle, vec![piece_of(*verify, 32, 10)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert!(
                said(&c.relay, n)
                    .1
                    .contains("checks the signatures of accounts"),
                "{verify}: {:?}",
                said(&c.relay, n)
            );
        }
        // A good piece beside a bad one: none of the call is attached.
        c.relay.send_next(host_request(
            "tx_prove",
            20,
            prove(
                c.handle,
                vec![piece("verify-rly", 32, 10), piece("verify-oth", 32, 10)],
            ),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert_eq!(said(&c.relay, 20).0, ERROR);
        // An app with no list (default deny), where the host is not asked.
        broker.forget_allowed_verifiers("relay");
        c.relay.send_next(host_request(
            "tx_prove",
            21,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert!(
            said(&c.relay, 21)
                .1
                .contains("no verify service is known to be relay's"),
            "{:?}",
            said(&c.relay, 21)
        );
        assert_eq!(
            broker.counters.refused - before,
            // bridge's one, relay's two, each key verifier, the mixed
            // call, the app with no list
            (5 + psibase_client_plugin::host::KEY_VERIFIERS.len()) as u64,
            "each refusal is counted"
        );
        // Nothing of all that is in the transaction.
        c.bridge.send_next(host_request(
            "tx_submit",
            30,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        let submit = submit_in(
            &calls
                .iter()
                .find(|call| call.method == SUBMIT)
                .unwrap()
                .body,
        );
        assert_eq!((submit.evidence, submit.evidence_by), (None, None));
    }

    #[test]
    fn the_handle_alone_does_not_let_a_plugin_attach_evidence() {
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        let before = broker.counters.refused;
        // A plugin nobody asked, of its own accord (no request it serves), with the right number.
        c.other.send_next(Envelope {
            to: "host".into(),
            method: "tx_prove".into(),
            request: 5,
            body: prove(c.handle, vec![piece("verify-oth", 32, 10)]),
            ..Envelope::default()
        });
        poke(&mut broker, "other");
        assert_eq!(
            said(&c.other, 5),
            (
                ERROR.to_string(),
                "this transaction is not yours to attach evidence to: its opener did not ask you"
                    .to_string()
            )
        );
        // The same plugin while it serves a request of its OWN view, which the opener did not make.
        let view = Fake::default();
        view.send_next(request("other", "anything", 1));
        broker.add_view("other", Box::new(view.clone()));
        broker.pump();
        let at_other = c.other.last().request;
        c.other.send_next(host_request(
            "tx_prove",
            6,
            prove(c.handle, vec![piece("verify-oth", 32, 10)]),
            at_other,
        ));
        poke(&mut broker, "other");
        assert!(
            said(&c.other, 6).1.contains("its opener did not ask you"),
            "{:?}",
            said(&c.other, 6)
        );
        assert_eq!(broker.counters.refused - before, 2);
        // A number that is no transaction.
        c.relay.send_next(host_request(
            "tx_prove",
            7,
            prove(c.handle + 1000, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert!(
            said(&c.relay, 7).1.contains("no such transaction"),
            "{:?}",
            said(&c.relay, 7)
        );
        // Once the opener has submitted, the handle is nothing.
        c.bridge.send_next(host_request(
            "tx_submit",
            8,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        poke(&mut broker, "bridge");
        c.relay.send_next(host_request(
            "tx_prove",
            9,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert!(
            said(&c.relay, 9).1.contains("no such transaction"),
            "{:?}",
            said(&c.relay, 9)
        );
    }

    #[test]
    fn the_bounds_of_evidence_are_the_transactions_over_everybody_who_attaches() {
        use psibase_client_plugin::host::{MAX_CLAIM, MAX_EVIDENCE, MAX_PROOFS_TOTAL};
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        // A claim of 65 bytes, and of none.
        for (n, claim) in [(5u64, MAX_CLAIM + 1), (6, 0)] {
            c.relay.send_next(host_request(
                "tx_prove",
                n,
                prove(c.handle, vec![piece("verify-rly", claim, 1)]),
                c.at_relay,
            ));
            poke(&mut broker, "relay");
            assert!(
                said(&c.relay, n).1.contains("a claim is 1 to 64 bytes"),
                "{:?}",
                said(&c.relay, n)
            );
        }
        // The proofs together, across two who attach: bridge's half, relay's half, and one byte more.
        let half = MAX_PROOFS_TOTAL / 2;
        c.bridge.send_next(host_request(
            "tx_prove",
            7,
            prove(c.handle, vec![piece("bridge", 32, half)]),
            c.at_bridge,
        ));
        poke(&mut broker, "bridge");
        assert_eq!(said(&c.bridge, 7).0, OK);
        c.relay.send_next(host_request(
            "tx_prove",
            8,
            prove(c.handle, vec![piece("verify-rly", 32, half)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert_eq!(said(&c.relay, 8).0, OK);
        c.relay.send_next(host_request(
            "tx_prove",
            9,
            prove(c.handle, vec![piece("verify-rly", 32, 1)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert!(
            said(&c.relay, 9)
                .1
                .contains("at most 1048576 bytes together"),
            "{:?}",
            said(&c.relay, 9)
        );
        // The pieces: eight in all (two are there), and no ninth, whoever brings it.
        c.relay.send_next(host_request(
            "tx_prove",
            10,
            prove(c.handle, vec![piece("verify-rly", 32, 0); MAX_EVIDENCE - 2]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert_eq!(said(&c.relay, 10).0, OK);
        c.bridge.send_next(host_request(
            "tx_prove",
            11,
            prove(c.handle, vec![piece("bridge", 32, 0)]),
            c.at_bridge,
        ));
        poke(&mut broker, "bridge");
        assert!(
            said(&c.bridge, 11).1.contains("at most 8 pieces"),
            "{:?}",
            said(&c.bridge, 11)
        );
        c.bridge.send_next(host_request(
            "tx_submit",
            12,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        let submit = submit_in(
            &calls
                .iter()
                .find(|call| call.method == SUBMIT)
                .unwrap()
                .body,
        );
        assert_eq!(submit.evidence.map(|e| e.len()), Some(MAX_EVIDENCE));
        assert_eq!(submit.evidence_by.map(|by| by.len()), Some(MAX_EVIDENCE));
    }

    #[test]
    fn a_transaction_with_attached_evidence_that_would_need_a_question_is_refused() {
        // A joiner that attaches AND adds an action of its own service: the transaction crosses apps.
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        c.relay.send_next(host_request(
            "tx_prove",
            5,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        c.relay.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(c.handle, action("deliver"))),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert_eq!(
            (said(&c.relay, 5).0, said(&c.relay, 6).0),
            (OK.to_string(), OK.to_string())
        );
        c.bridge.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        assert!(calls.iter().all(|call| call.method != SUBMIT), "{calls:?}");
        assert!(
            said(&c.bridge, 7)
                .1
                .contains("a transaction with evidence is one app's own"),
            "{:?}",
            said(&c.bridge, 7)
        );

        // The same two additions WITHOUT evidence are a transaction the user is asked about, as before.
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        c.relay.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(c.handle, action("deliver"))),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        c.bridge.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        assert!(
            calls
                .iter()
                .find(|call| call.method == SUBMIT)
                .expect("asked about")
                .confirm
        );

        // A transaction ANOTHER app's view started (shop's view asked shop, which asked bridge, which opens one
        // of its own and attaches its own evidence): it would have to be confirmed, so it is refused.
        let mut broker = Broker::new("alice", "c");
        let (view, shop, bridge) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("bridge", Box::new(bridge.clone()));
        broker.set_allowed_verifiers("bridge", vec![account("bridge")]);
        view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        let at_shop = shop.last().request;
        shop.send_next(Envelope {
            on_behalf_of: Some(at_shop),
            ..request("bridge", "receive", 2)
        });
        poke(&mut broker, "shop");
        let at_bridge = bridge.last().request;
        bridge.send_next(host_request("tx_open", 3, Vec::new(), at_bridge));
        poke(&mut broker, "bridge");
        let handle: u64 = psio::from_pssz(
            &bridge
                .seen()
                .into_iter()
                .find(|e| e.in_reply_to == Some(3))
                .unwrap()
                .body,
        )
        .unwrap();
        bridge.send_next(host_request(
            "tx_add",
            4,
            psio::to_pssz(&(handle, action("receive"))),
            at_bridge,
        ));
        poke(&mut broker, "bridge");
        bridge.send_next(host_request(
            "tx_prove",
            5,
            prove(handle, vec![piece("bridge", 32, 10)]),
            at_bridge,
        ));
        poke(&mut broker, "bridge");
        bridge.send_next(host_request(
            "tx_submit",
            6,
            psio::to_pssz(&(handle,)),
            at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        assert!(calls.iter().all(|call| call.method != SUBMIT), "{calls:?}");
        assert!(
            said(&bridge, 6)
                .1
                .contains("a transaction with evidence is one app's own"),
            "{:?}",
            said(&bridge, 6)
        );
    }

    #[test]
    fn attaching_waits_for_the_hosts_list_of_the_attaching_app_and_is_refused_where_the_host_cannot_say(
    ) {
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        broker.set_host_lists_verifiers(true);
        broker.forget_allowed_verifiers("relay");
        c.relay.send_next(host_request(
            "tx_prove",
            5,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        let calls = poke(&mut broker, "relay");
        // The host is asked for RELAY's list (the attaching plugin's app), once, and the attach waits.
        let asked: Vec<&HostCall> = calls
            .iter()
            .filter(|call| call.method == VERIFIERS)
            .collect();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            (asked[0].app.as_str(), asked[0].notification),
            ("relay", true)
        );
        assert!(
            c.relay.seen().iter().all(|e| e.in_reply_to != Some(5)),
            "not answered yet"
        );
        broker.set_allowed_verifiers("relay", vec![account("relay"), account("verify-rly")]);
        broker.pump();
        assert_eq!(said(&c.relay, 5).0, OK);
        // Asked again for an app whose list could not be read: refused.
        broker.forget_allowed_verifiers("relay");
        c.relay.send_next(host_request(
            "tx_prove",
            6,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        // (What the host does when it could not read the list: an empty one, and nothing kept.)
        broker.set_allowed_verifiers("relay", Vec::new());
        broker.forget_allowed_verifiers("relay");
        broker.pump();
        assert_eq!(said(&c.relay, 6).0, ERROR);
        c.bridge.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        let submit = submit_in(
            &calls
                .iter()
                .find(|call| call.method == SUBMIT)
                .unwrap()
                .body,
        );
        assert_eq!(submit.evidence_by, Some(vec![account("relay")]));
    }

    #[test]
    fn evidence_has_one_door_the_apps_own_transaction_started_in_its_own_view() {
        let mut broker = Broker::new("alice", "c");
        let (shop_view, shop, bridge) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("ethbridge", Box::new(bridge.clone()));
        broker.set_allowed_verifiers("ethbridge", vec![account("verify-eth")]);
        broker.set_allowed_verifiers("shop", vec![account("shop")]);
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        let shop_serving = shop.last().request;
        // Shop opens a transaction and asks the bridge: the bridge can add
        // ACTIONS to it (`tx_add` takes actions and nothing else: a body
        // with evidence after them does not read as its arguments)...
        shop.send_next(host_request("tx_open", 2, Vec::new(), shop_serving));
        poke(&mut broker, "shop");
        let handle: u64 = psio::from_pssz(
            &shop
                .seen()
                .into_iter()
                .find(|e| e.in_reply_to == Some(2))
                .unwrap()
                .body,
        )
        .unwrap();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop_serving),
            ..request("ethbridge", "join", 3)
        });
        poke(&mut broker, "shop");
        let serving = bridge.last().request;
        bridge.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(handle, action("deposit"), vec![piece("verify-eth", 32, 10)])),
            serving,
        ));
        poke(&mut broker, "ethbridge");
        bridge.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(handle, action("deposit"))),
            serving,
        ));
        poke(&mut broker, "ethbridge");
        assert_eq!(said(&bridge, 6).0, OK);
        // ...and the shared transaction, submitted by its opener, carries none.
        shop.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(handle,)),
            shop_serving,
        ));
        let calls = poke(&mut broker, "shop");
        let submit = submit_in(
            &calls
                .iter()
                .find(|c| c.method == SUBMIT)
                .expect("the shared transaction")
                .body,
        );
        assert_eq!(submit.evidence, None);
        assert!(
            calls.iter().find(|c| c.method == SUBMIT).unwrap().confirm,
            "it crosses apps: the user is asked"
        );
        // `submit_with` from the bridge while it serves shop's request is
        // the bridge's OWN transaction, on a request another app's view
        // started: it would have to be confirmed, so it is refused.
        bridge.send_next(host_request(
            "submit_with",
            8,
            with(vec![piece("verify-eth", 32, 10)]),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        assert!(calls.iter().all(|c| c.method != SUBMIT), "{calls:?}");
        assert!(
            said(&bridge, 8).1.contains("not on a request shop started"),
            "{:?}",
            said(&bridge, 8)
        );
        // A plugin's transaction has its own app's actions and no other:
        // there is no way to say another service in `submit_with`.
        shop.send_next(host_request(
            "submit_with",
            9,
            with(vec![piece("shop", 32, 10)]),
            shop_serving,
        ));
        let calls = poke(&mut broker, "shop");
        let submit = submit_in(&calls.iter().find(|c| c.method == SUBMIT).unwrap().body);
        assert!(submit.actions.iter().all(|a| a.service == account("shop")));
        // Under a standing permission there is none: `submit_under` takes actions and words.
        bridge.send_next(host_request(
            "submit_under",
            10,
            psio::to_pssz(&(
                action("deposit"),
                "a permission".to_string(),
                vec![piece("verify-eth", 32, 10)],
            )),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        for call in calls.iter().filter(|c| c.method == SUBMIT) {
            assert_eq!(submit_in(&call.body).evidence, None);
        }
        // A view sends no transaction at all.
        shop_view.send_next(Envelope {
            to: "host".into(),
            method: "submit_with".into(),
            request: 11,
            body: with(vec![piece("shop", 32, 10)]),
            ..Envelope::default()
        });
        assert!(poke(&mut broker, "shop/view")
            .iter()
            .all(|c| c.method != SUBMIT));
    }

    #[test]
    fn a_host_that_lists_verifiers_is_asked_once_and_the_transaction_waits_for_its_answer() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_lists_verifiers(true);
        let (_view, bridge, serving) = a_bridge(&mut broker);
        bridge.send_next(host_request(
            "submit_with",
            7,
            with(vec![piece("verify-eth", 32, 10)]),
            serving,
        ));
        bridge.send_next(host_request(
            "submit_with",
            8,
            with(vec![piece("verify-btc", 32, 10)]),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        let asked: Vec<&HostCall> = calls.iter().filter(|c| c.method == VERIFIERS).collect();
        assert_eq!(asked.len(), 1, "once for the app: {calls:?}");
        assert_eq!(
            (asked[0].app.as_str(), asked[0].notification),
            ("ethbridge", true)
        );
        assert_eq!(
            psio::from_pssz::<String>(&asked[0].body).unwrap(),
            "ethbridge"
        );
        assert!(
            calls.iter().all(|c| c.method != SUBMIT),
            "nothing is signed meanwhile"
        );
        // The host's answer: the one that is allowed goes on, the other is refused.
        broker.set_allowed_verifiers("ethbridge", vec![account("verify-eth")]);
        let calls = broker.pump();
        assert_eq!(calls.iter().filter(|c| c.method == SUBMIT).count(), 1);
        assert!(
            said(&bridge, 8)
                .1
                .contains("verify-btc is not a verify service"),
            "{:?}",
            said(&bridge, 8)
        );
        // Asked no more: the list is there.
        bridge.send_next(host_request(
            "submit_with",
            9,
            with(vec![piece("verify-eth", 32, 10)]),
            serving,
        ));
        let calls = poke(&mut broker, "ethbridge");
        assert!(calls.iter().all(|c| c.method != VERIFIERS));
        assert_eq!(calls.iter().filter(|c| c.method == SUBMIT).count(), 1);
        // A host that found none says an empty list: refused, not left waiting.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_lists_verifiers(true);
        let (_view, bridge, serving) = a_bridge(&mut broker);
        bridge.send_next(host_request(
            "submit_with",
            7,
            with(vec![piece("verify-eth", 32, 10)]),
            serving,
        ));
        poke(&mut broker, "ethbridge");
        broker.set_allowed_verifiers("ethbridge", Vec::new());
        assert!(broker.pump().iter().all(|c| c.method != SUBMIT));
        assert_eq!(said(&bridge, 7).0, ERROR);
    }

    #[test]
    fn a_module_is_started_only_under_an_accounts_name() {
        let mut broker = Broker::new("alice", "c");
        // A plugin under a name of a view's form would be taken for a view,
        // and its requests for a page's.
        for name in [
            "a/view",
            "tokens/view",
            "",
            "a/b",
            "Tokens",
            "tokens ",
            "-a",
            "a-",
            "1a",
            "a.b",
            "abcdefghijklmnopqrstuvwxy",
            "#ozfpdizuzqoya",
            "a--b",
            "a+1",
            "x-events",
            "x-admin",
            "x-",
        ] {
            assert!(!valid_app(name), "{name:?}");
            assert!(
                !broker.add_plugin(name, Box::new(Fake::default())),
                "plugin {name:?}"
            );
            assert!(
                !broker.add_view(name, Box::new(Fake::default())),
                "view {name:?}"
            );
            assert!(!broker.has(name) && !broker.has(&envelope::view_address(name)));
        }
        for name in [
            "a",
            "tokens",
            "auth-sig",
            "x",
            "xa-b",
            "abcdefghij",
            "abcdefghijklmnopqrstuvwx",
            "common-api",
            "a-b-c",
        ] {
            assert!(valid_app(name), "{name:?}");
        }
        assert!(broker.add_plugin("tokens", Box::new(Fake::default())));
        assert!(broker.add_view("tokens", Box::new(Fake::default())));
        assert!(broker.has("tokens") && broker.has("tokens/view"));
    }

    #[test]
    fn a_host_call_names_the_views_request_at_the_root_of_its_chain() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, symbol) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.pump();
        // Two requests from outside, as two pages of one app make them.
        let first = broker.request_as("tokens/view", "tokens", "send", vec![]);
        broker.pump();
        let serving_first = tokens.last().request;
        let second = broker.request_as("tokens/view", "tokens", "send", vec![]);
        broker.pump();
        let serving_second = tokens.last().request;
        assert_ne!(first, second);
        // The plugin submits for the SECOND while the first is still open:
        // the host call says which of them it answers.
        tokens.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(action("credit"),)),
            serving_second,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (
                calls[0].method.as_str(),
                calls[0].root,
                calls[0].origin.as_str()
            ),
            (SUBMIT, second, "tokens")
        );
        tokens.send_next(host_request(
            "submit",
            8,
            psio::to_pssz(&(action("credit"),)),
            serving_first,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls[0].root, first);
        // Through another plugin the root is still the view's request.
        tokens.send_next(Envelope {
            on_behalf_of: Some(serving_first),
            ..request("symbol", "price", 9)
        });
        poke(&mut broker, "tokens");
        let at_symbol = symbol.last().request;
        symbol.send_next(host_request(
            "query",
            3,
            psio::to_pssz(&(psibase_client_plugin::host::Query::default(),)),
            at_symbol,
        ));
        let calls = poke(&mut broker, "symbol");
        assert_eq!(
            (
                calls[0].method.as_str(),
                calls[0].root,
                calls[0].origin.as_str()
            ),
            ("query", first, "tokens")
        );
        // Of its own accord (serving nothing, or naming a request that is
        // not its to serve): no root.
        tokens.send_next(host_request(
            "submit",
            10,
            psio::to_pssz(&(action("credit"),)),
            0,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls[0].root, 0);
        symbol.send_next(host_request(
            "query",
            4,
            psio::to_pssz(&(psibase_client_plugin::host::Query::default(),)),
            serving_first,
        ));
        let calls = poke(&mut broker, "symbol");
        assert_eq!(
            calls[0].root, 0,
            "another plugin's request is not this one's to serve"
        );
    }

    #[test]
    fn what_another_apps_view_started_is_asked() {
        let mut broker = Broker::new("alice", "c");
        let (shop_view, shop, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("tokens", "pay", 2)
        });
        poke(&mut broker, "shop");
        let serving = tokens.last().request;
        assert_eq!(tokens.last().origin.as_deref(), Some("shop"));
        tokens.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(action("credit"),)),
            serving,
        ));
        let calls = poke(&mut broker, "tokens");
        assert!(calls[0].confirm, "it crosses apps");
        assert_eq!(
            (calls[0].app.as_str(), calls[0].origin.as_str()),
            ("tokens", "shop")
        );
        // Nobody signed in: no transaction at all.
        let mut nobody = Broker::new("", "c");
        let plugin = Fake::default();
        plugin.send_next(Envelope {
            to: "host".into(),
            method: "submit".into(),
            request: 1,
            body: psio::to_pssz(&(action("credit"),)),
            ..Envelope::default()
        });
        nobody.add_plugin("tokens", Box::new(plugin.clone()));
        assert!(nobody.pump().is_empty());
        assert_eq!(
            psio::from_pssz::<String>(&plugin.last().body).unwrap(),
            "not-signed-in: sign in first"
        );
    }

    // ---- who asks: the app's own view, its plugin directly ----

    /// `app`'s view asks its plugin (the first number, as that plugin sees it); that plugin asks `other`'s,
    /// which asks `app`'s plugin in turn (the second number). Both are open at `app`'s plugin, and the view
    /// that started the chain is `app`'s for both.
    fn asked_in_turn(app: &str, other: &str) -> (Broker, Fake, u64, u64) {
        let mut broker = Broker::new("alice", "c");
        let (view, own, their) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin(app, Box::new(own.clone()));
        broker.add_plugin(other, Box::new(their.clone()));
        view.send_next(request(app, "open", 1));
        broker.add_view(app, Box::new(view.clone()));
        broker.pump();
        let by_view = own.last();
        assert_eq!(by_view.from, format!("{app}/view"));
        own.send_next(Envelope {
            on_behalf_of: Some(by_view.request),
            ..request(other, "help", 2)
        });
        poke(&mut broker, app);
        their.send_next(Envelope {
            on_behalf_of: Some(their.last().request),
            ..request(app, "again", 3)
        });
        poke(&mut broker, other);
        let in_turn = own.last();
        assert_eq!(
            (
                in_turn.from.as_str(),
                in_turn.method.as_str(),
                in_turn.origin.as_deref()
            ),
            (other, "again", Some(app))
        );
        (broker, own, by_view.request, in_turn.request)
    }

    fn submit_of(method: &str, request: u64, serving: Option<u64>) -> Envelope {
        Envelope {
            to: "host".into(),
            method: "submit".into(),
            request,
            body: psio::to_pssz(&(action(method),)),
            on_behalf_of: serving,
            ..Envelope::default()
        }
    }

    #[test]
    fn a_transaction_is_not_asked_about_only_when_the_apps_own_view_asked_its_plugin_directly() {
        let (mut broker, notes, by_view, by_shop) = asked_in_turn("notes", "shop");
        // Serving its own view's request; serving shop's plugin's; serving none.
        notes.send_next(submit_of("save", 7, Some(by_view)));
        notes.send_next(submit_of("save", 8, Some(by_shop)));
        notes.send_next(submit_of("save", 9, None));
        let calls = poke(&mut broker, "notes");
        assert_eq!(
            calls
                .iter()
                .map(|c| (
                    c.method.as_str(),
                    c.app.as_str(),
                    c.origin.as_str(),
                    c.confirm
                ))
                .collect::<Vec<_>>(),
            [
                (SUBMIT, "notes", "notes", false),
                (SUBMIT, "notes", "notes", true),
                (SUBMIT, "notes", "notes", true),
            ]
        );
    }

    #[test]
    fn a_shared_transaction_is_not_asked_about_only_when_opened_and_submitted_for_the_apps_own_view(
    ) {
        // (opened while serving its own view, submitted while serving its own view)
        for (opened_for_view, submitted_for_view) in
            [(true, true), (true, false), (false, true), (false, false)]
        {
            let (mut broker, notes, by_view, by_shop) = asked_in_turn("notes", "shop");
            let serving = |for_view: bool| if for_view { by_view } else { by_shop };
            notes.send_next(host_request("tx_open", 5, vec![], serving(opened_for_view)));
            poke(&mut broker, "notes");
            let handle: u64 = psio::from_pssz(&answer_to(&notes, 5).body).unwrap();
            notes.send_next(host_request(
                "tx_add",
                6,
                psio::to_pssz(&(handle, action("save"))),
                serving(opened_for_view),
            ));
            notes.send_next(host_request(
                "tx_submit",
                7,
                psio::to_pssz(&(handle,)),
                serving(submitted_for_view),
            ));
            let calls = poke(&mut broker, "notes");
            assert_eq!(calls.len(), 1);
            assert_eq!(
                (calls[0].method.as_str(), calls[0].confirm),
                (SUBMIT, !(opened_for_view && submitted_for_view)),
                "opened for its own view: {opened_for_view}, submitted for it: {submitted_for_view}"
            );
        }
    }

    #[test]
    fn the_word_of_a_joined_plugin_counts_only_in_a_transaction_the_apps_own_view_asked_for() {
        let (mut broker, notes, _by_view, by_shop) = asked_in_turn("notes", "shop");
        let tokens = Fake::default();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        // Opened while serving shop's plugin; the wallet's plugin joins with its word.
        notes.send_next(host_request("tx_open", 5, vec![], by_shop));
        poke(&mut broker, "notes");
        let handle: u64 = psio::from_pssz(&answer_to(&notes, 5).body).unwrap();
        notes.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(handle, action("save"))),
            by_shop,
        ));
        notes.send_next(Envelope {
            on_behalf_of: Some(by_shop),
            ..request("tokens", "pay_into", 4)
        });
        poke(&mut broker, "notes");
        tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(handle, "credit", 1),
            tokens.last().request,
        ));
        poke(&mut broker, "tokens");
        assert_eq!(answer_to(&tokens, 5).method, "ok");
        notes.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(handle,)),
            by_shop,
        ));
        let calls = poke(&mut broker, "notes");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].origin, "notes");
        assert!(calls[0].confirm);
        assert_eq!(calls[0].joined, []);
    }

    #[test]
    fn evidence_rides_only_on_a_transaction_the_apps_own_view_asked_its_plugin_for() {
        let (mut broker, bridge, by_view, by_shop) = asked_in_turn("ethbridge", "shop");
        broker.set_allowed_verifiers("ethbridge", vec![account("verify-eth")]);
        let evidence = vec![piece("verify-eth", 32, 64)];
        bridge.send_next(host_request(
            "submit_with",
            7,
            with(evidence.clone()),
            by_view,
        ));
        bridge.send_next(host_request(
            "submit_with",
            8,
            with(evidence.clone()),
            by_shop,
        ));
        bridge.send_next(Envelope {
            on_behalf_of: None,
            ..host_request("submit_with", 9, with(evidence), 0)
        });
        let calls = poke(&mut broker, "ethbridge");
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (calls[0].method.as_str(), calls[0].confirm),
            (SUBMIT, false)
        );
        assert_eq!(said(&bridge, 8).0, ERROR);
        assert_eq!(said(&bridge, 9).0, ERROR);
    }

    fn sign(request: u64) -> Envelope {
        Envelope {
            to: "host".into(),
            method: APP_SIGN.into(),
            request,
            body: psio::to_pssz(&(
                Vec::<u8>::new(),
                vec![SignItem {
                    digest: vec![9; 32],
                    context: b"signed/1".to_vec(),
                }],
            )),
            ..Envelope::default()
        }
    }

    /// The five calls a plugin makes for its app's key and its app's sealed data, numbered from `first`.
    fn key_and_data_calls(first: u64, serving: Option<u64>) -> Vec<Envelope> {
        vec![
            sealing(first, APP_SEAL, "settings", b"x"),
            sealing(first + 1, APP_OPEN, "settings", b"x"),
            publish(first + 2, 1),
            decap(first + 3, vec![3; 33], vec![decap_item()]),
            sign(first + 4),
        ]
        .into_iter()
        .map(|call| Envelope {
            on_behalf_of: serving,
            ..call
        })
        .collect()
    }

    const KEY_AND_DATA: [&str; 5] = [APP_SEAL, APP_OPEN, APP_PUBLISH, APP_DECAP, APP_SIGN];

    #[test]
    fn an_apps_key_and_sealed_data_are_used_for_what_its_own_view_asked_its_plugin_directly() {
        let (mut broker, notes, by_view, by_shop) = asked_in_turn("notes", "shop");
        for call in key_and_data_calls(10, Some(by_view)) {
            notes.send_next(call);
        }
        for call in key_and_data_calls(20, Some(by_shop)) {
            notes.send_next(call);
        }
        let calls = poke(&mut broker, "notes");
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.method.as_str()))
                .collect::<Vec<_>>(),
            KEY_AND_DATA.map(|method| ("notes", method))
        );
        // (What reached the host is what served the view: each is still to be answered.)
        assert!(calls.iter().all(|c| broker.is_open(c.id)));
        for (local, method) in (20..).zip(KEY_AND_DATA) {
            let why = said_no(&notes, local);
            assert!(
                why.starts_with(&format!("host: {method}: ")) && why.contains("own view"),
                "{method}: {why}"
            );
        }
    }

    #[test]
    fn a_plugin_is_given_another_apps_plugins_requests_and_never_its_notifications() {
        let mut broker = Broker::new("alice", "c");
        let (view, shop, notes) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("shop", "open", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        let refused = broker.counters.refused;
        // A notification (no number), serving the view's request and serving none; then a request.
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("notes", "told", 0)
        });
        shop.send_next(request("notes", "told", 0));
        shop.send_next(request("notes", "asked", 5));
        poke(&mut broker, "shop");
        assert_eq!(
            notes
                .seen()
                .iter()
                .filter(|e| e.from == "shop")
                .map(|e| (e.method.as_str(), e.request != 0))
                .collect::<Vec<_>>(),
            [("asked", true)]
        );
        assert_eq!(broker.counters.refused, refused + 2);
        // A view's notification to its own app's plugin is delivered, as the host's are.
        let own = Fake::default();
        own.send_next(request("notes", "told", 0));
        broker.add_view("notes", Box::new(own.clone()));
        broker.pump();
        assert_eq!(
            notes
                .seen()
                .iter()
                .filter(|e| e.method == "told")
                .map(|e| e.from.as_str())
                .collect::<Vec<_>>(),
            ["notes/view"]
        );
    }

    /// symbol's view asks symbol to buy a name; symbol opens a transaction,
    /// adds its action and hands the handle to tokens for the payment.
    struct Purchase {
        broker: Broker,
        view: Fake,
        symbol: Fake,
        tokens: Fake,
        handle: u64,
        /// The view's request as symbol sees it, and symbol's as tokens does.
        at_symbol: u64,
        at_tokens: u64,
    }

    fn purchase() -> Purchase {
        let mut broker = Broker::new("alice", "c");
        let (view, symbol, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("symbol", "buy", 1));
        broker.add_view("symbol", Box::new(view.clone()));
        broker.pump();
        let at_symbol = symbol.last().request;
        symbol.send_next(host_request("tx_open", 1, vec![], at_symbol));
        poke(&mut broker, "symbol");
        let opened = symbol
            .seen()
            .into_iter()
            .find(|e| e.in_reply_to == Some(1))
            .expect("tx_open is answered");
        assert_eq!(opened.method, "ok");
        let handle: u64 = psio::from_pssz(&opened.body).unwrap();
        symbol.send_next(host_request(
            "tx_add",
            2,
            psio::to_pssz(&(handle, action("create"))),
            at_symbol,
        ));
        symbol.send_next(Envelope {
            on_behalf_of: Some(at_symbol),
            ..request("tokens", "pay_into", 3)
        });
        poke(&mut broker, "symbol");
        let at_tokens = tokens.last().request;
        Purchase {
            broker,
            view,
            symbol,
            tokens,
            handle,
            at_symbol,
            at_tokens,
        }
    }

    fn answer_to(module: &Fake, local: u64) -> Envelope {
        module
            .seen()
            .into_iter()
            .rev()
            .find(|e| e.in_reply_to == Some(local))
            .expect("an answer")
    }

    #[test]
    fn one_transaction_across_plugins_each_adds_its_own_service_and_the_opener_submits() {
        let mut p = purchase();
        // tokens, serving symbol's request, adds the payment.
        p.tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        // It cannot submit what it did not open.
        p.tokens.send_next(host_request(
            "tx_submit",
            6,
            psio::to_pssz(&(p.handle,)),
            p.at_tokens,
        ));
        assert!(poke(&mut p.broker, "tokens").is_empty());
        assert_eq!(answer_to(&p.tokens, 5).method, "ok");
        let refused = answer_to(&p.tokens, 6);
        assert_eq!(refused.method, "error");
        assert!(psio::from_pssz::<String>(&refused.body)
            .unwrap()
            .contains("only the plugin that opened"));
        // The opener submits: one transaction, each action under the
        // service of the plugin that added it, and the user is asked.
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        let calls = poke(&mut p.broker, "symbol");
        assert_eq!(calls.len(), 1);
        let submit = submit_in(&calls[0].body);
        assert_eq!(
            services(&submit),
            by_name([("symbol", "create"), ("tokens", "credit")])
        );
        assert!(calls[0].confirm, "another app's actions are in it");
        assert_eq!(
            (calls[0].app.as_str(), calls[0].origin.as_str()),
            ("symbol", "symbol")
        );
        assert_eq!(p.broker.open_transactions(), 0);
        // The driver's answer reaches the opener.
        assert_eq!(
            (
                p.broker.host_applied(calls[0].id, applied(9)),
                answer_to(&p.symbol, 9).body
            ),
            (Ok(()), applied(9))
        );
    }

    // ---- an action with its own plugin's word that the user allowed it (gofractally/psibase#2463) ----

    fn allowed(handle: u64, method: &str, how: u8) -> Vec<u8> {
        psio::to_pssz(&(handle, action(method), how))
    }

    fn handed_on(p: &mut Purchase, local: u64) -> HostCall {
        p.symbol.send_next(host_request(
            "tx_submit",
            local,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        poke(&mut p.broker, "symbol")
            .into_iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver")
    }

    #[test]
    fn a_shared_transaction_whose_other_action_its_own_plugin_allowed_is_not_asked_about() {
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 1),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        assert_eq!(answer_to(&p.tokens, 5).method, "ok");
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(
            services(&submit),
            by_name([("symbol", "create"), ("tokens", "credit")])
        );
        assert!(
            !call.confirm,
            "the wallet's plugin said the user allowed its action"
        );
        assert_eq!(
            call.joined,
            [Joined {
                service: account("tokens"),
                how: Allowed::Once as u8
            }]
        );
        assert_eq!(
            call.under, None,
            "no standing permission of the SUBMITTING plugin is why"
        );
    }

    #[test]
    fn an_action_added_without_the_word_is_asked_about_as_before_and_one_is_enough() {
        // Without the word: today's transaction, and nothing said to the host.
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        let call = handed_on(&mut p, 9);
        assert!(call.confirm && call.joined.is_empty());
        // One with the word and one without: asked, and nothing said.
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 1),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(p.handle, action("accept"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        assert_eq!(
            (
                answer_to(&p.tokens, 5).method,
                answer_to(&p.tokens, 6).method
            ),
            ("ok".to_string(), "ok".to_string())
        );
        let call = handed_on(&mut p, 9);
        assert!(call.confirm, "one action of tokens has nobody's word");
        assert!(
            call.joined.is_empty(),
            "nothing is said of a transaction that is asked about"
        );
    }

    // ---- which actions the submitting plugin itself added: `Submit::own` (gofractally/psibase#3303) ----

    /// The opener's adds with another plugin's actions between them: the
    /// host is told the opener's positions only, in the order it added
    /// them. What a plugin that joined added is not among them, with its
    /// word that the user allowed it or without.
    #[test]
    fn the_host_is_told_which_actions_the_opener_itself_added_and_not_a_joiners() {
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 1),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(p.handle, action("accept"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        p.symbol.send_next(host_request(
            "tx_add",
            7,
            psio::to_pssz(&(p.handle, action("name"))),
            p.at_symbol,
        ));
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(
            (services(&submit), submit.own.clone()),
            (
                by_name([
                    ("symbol", "create"),
                    ("tokens", "credit"),
                    ("tokens", "accept"),
                    ("symbol", "name")
                ]),
                Some(vec![0, 3])
            )
        );
    }

    /// WHO ADDED an action is the broker's record of the module that sent
    /// it, never read off the service it is stamped with. The opener is a
    /// front (`accounts`, of `setcode`): its own action of the service it
    /// fronts is its own; an action of that same service which ANOTHER
    /// plugin added is not, though it is stamped alike.
    #[test]
    fn an_action_stamped_as_the_openers_fronted_service_is_the_openers_only_if_the_opener_added_it()
    {
        let (mut broker, accounts, serving) = own_view("accounts");
        let other = Fake::default();
        broker.add_plugin("setcode", Box::new(other.clone()));
        accounts.send_next(host_request("tx_open", 1, vec![], serving));
        poke(&mut broker, "accounts");
        let handle: u64 = psio::from_pssz(&answer_to(&accounts, 1).body).unwrap();
        accounts.send_next(host_request(
            "tx_add",
            2,
            psio::to_pssz(&(handle, action("setauth"))),
            serving,
        ));
        accounts.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, for_service("setcode", "setcode"))),
            serving,
        ));
        accounts.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("setcode", "join", 4)
        });
        poke(&mut broker, "accounts");
        let at_other = other.last().request;
        other.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(handle, action("setflags"))),
            at_other,
        ));
        poke(&mut broker, "setcode");
        accounts.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(handle, action("setkey"))),
            serving,
        ));
        accounts.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(handle,)),
            serving,
        ));
        let calls = poke(&mut broker, "accounts");
        let call = calls
            .iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver");
        let submit = submit_in(&call.body);
        assert_eq!(
            (services(&submit), submit.own.clone()),
            (
                by_name([
                    ("accounts", "setauth"),
                    ("setcode", "setcode"),
                    ("setcode", "setflags"),
                    ("accounts", "setkey")
                ]),
                Some(vec![0, 1, 3])
            )
        );
    }

    /// What leads for fuel moves every one of the opener's positions on by
    /// its count and is never among them: not even an action the opener's
    /// own module added to the broker's fuel transaction, stamped with the
    /// opener's own service.
    #[test]
    fn fuel_in_front_moves_the_openers_positions_on_and_is_never_among_them() {
        let mut p = purchase();
        let vserver = Fake::default();
        p.broker.add_plugin("vserver", Box::new(vserver.clone()));
        p.broker.set_fuel_app("vserver");
        p.tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        p.symbol.send_next(host_request(
            "tx_add",
            7,
            psio::to_pssz(&(p.handle, action("name"))),
            p.at_symbol,
        ));
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        poke(&mut p.broker, "symbol");
        // The fuel app's plugin is asked first; it asks the opener's own
        // plugin for an action, and adds one of its own.
        let top_up = vserver
            .seen()
            .into_iter()
            .find(|e| e.method == TOP_UP)
            .expect("asked to top up");
        let fuel_tx = asked_into(&mut p.broker, &vserver, "vserver", 6, top_up.request)
            .unwrap()
            .expect("the broker's own transaction for fuel");
        vserver.send_next(Envelope {
            on_behalf_of: Some(top_up.request),
            ..request("symbol", "refuel", 7)
        });
        poke(&mut p.broker, "vserver");
        let for_fuel = p.symbol.last().request;
        p.symbol.send_next(host_request(
            "tx_add",
            11,
            psio::to_pssz(&(fuel_tx, action("refuel"))),
            for_fuel,
        ));
        poke(&mut p.broker, "symbol");
        vserver.send_next(host_request(
            "tx_add",
            8,
            psio::to_pssz(&(fuel_tx, action("refresh_res"))),
            top_up.request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(top_up.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut p.broker, "vserver");
        let call = calls
            .iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver with its fuel");
        let submit = submit_in(&call.body);
        assert_eq!(
            (services(&submit), call.fuel, submit.own.clone()),
            (
                by_name([
                    ("symbol", "refuel"),
                    ("vserver", "refresh_res"),
                    ("symbol", "create"),
                    ("tokens", "credit"),
                    ("symbol", "name")
                ]),
                2,
                Some(vec![2, 4])
            )
        );
    }

    fn two_actions() -> Vec<Action> {
        [action("credit"), action("accept")].concat()
    }

    /// A plugin's own transaction with no fuel: every action is its own,
    /// and the first stands at 0.
    #[test]
    fn with_no_fuel_a_plugins_own_transaction_is_all_its_own_from_position_0() {
        let (mut broker, tokens, serving) = own_view("tokens");
        tokens.send_next(host_request(
            "submit",
            4,
            psio::to_pssz(&(two_actions(),)),
            serving,
        ));
        let calls = poke(&mut broker, "tokens");
        let submit = submit_in(&calls[0].body);
        assert_eq!((calls[0].fuel, submit.own), (0, Some(vec![0, 1])));
    }

    /// `submit_under` and `submit_with` say of the plugin's actions what
    /// `submit` says.
    #[test]
    fn a_transaction_under_a_permission_and_one_with_evidence_say_whose_as_a_plain_one_does() {
        let (mut broker, tokens, serving) = own_view("tokens");
        let own_of = |broker: &mut Broker, method: &str, local: u64, body: Vec<u8>| {
            tokens.send_next(host_request(method, local, body, serving));
            let calls = poke(broker, "tokens");
            submit_in(&calls[0].body).own
        };
        let plain = own_of(&mut broker, "submit", 4, psio::to_pssz(&(two_actions(),)));
        let under = own_of(
            &mut broker,
            "submit_under",
            5,
            psio::to_pssz(&(two_actions(), "up to 5 a day".to_string())),
        );
        let with = own_of(
            &mut broker,
            "submit_with",
            6,
            psio::to_pssz(&(two_actions(), Vec::<Evidence>::new())),
        );
        assert_eq!([under, with], [plain.clone(), plain]);
    }

    /// WHAT EVERY HOST IS HANDED FOR A TRANSACTION IS ONE PACKED RECORD
    /// ([`SubmitCall`]): the transaction is its member `submit`, and the
    /// positions of the plugin's own actions are there as numbers. The
    /// body is not the transaction alone, and the records have no JSON
    /// form: no host is handed a transaction as text.
    #[test]
    fn a_host_is_handed_one_packed_record_with_the_positions_of_the_plugins_own_actions() {
        let (mut broker, tokens, serving) = own_view("tokens");
        tokens.send_next(host_request(
            "submit",
            4,
            psio::to_pssz(&(two_actions(),)),
            serving,
        ));
        let calls = poke(&mut broker, "tokens");
        let record = psio::from_pssz::<SubmitCall>(&calls[0].body).ok();
        assert_eq!(
            record.and_then(|record| record.submit.own),
            Some(vec![0, 1]),
            "the body is one packed SubmitCall"
        );
    }

    /// What the host answers a transaction with reaches its opener, and no
    /// plugin that only joined: one that joined cannot have the transaction
    /// handed out as its own, so there is nothing of it for a host to answer.
    #[test]
    fn what_the_host_answers_a_shared_transaction_with_reaches_its_opener_and_no_plugin_that_joined(
    ) {
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_submit",
            6,
            psio::to_pssz(&(p.handle,)),
            p.at_tokens,
        ));
        let mut calls = poke(&mut p.broker, "tokens");
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        calls.extend(poke(&mut p.broker, "symbol"));
        // The host answers every transaction it was handed.
        let answer = psio::to_pssz(&Applied {
            id: Some([3; 32]),
            block: None,
            answers: Some(vec![b"what the action answered".to_vec()]),
        });
        let taken = calls
            .iter()
            .filter(|call| call.method == SUBMIT)
            .all(|call| p.broker.host_applied(call.id, answer.clone()) == Ok(()));
        let told = |module: &Fake| {
            module
                .seen()
                .iter()
                .filter(|e| e.body == answer)
                .map(|e| e.in_reply_to)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            (taken, told(&p.tokens), told(&p.symbol)),
            (true, vec![], vec![Some(9)])
        );
    }

    // ---- the one record every host reads for a transaction (`SubmitCall`), the one door its result comes back
    // by (`host_applied`), and the host's packed list of verifiers (`Verifiers`) ----

    /// The vectors of this crate every host reads (`tests/data/packed-submits.json`), as these tests read them:
    /// each case of `calls` by its name and its bytes, each of `verifiers` with the list it states. (What the
    /// bytes of a call say, member by member, is held by `tests/packed_submits.rs`.) Numbers are decimal digits
    /// in a string, bytes are hex.
    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct CallRow {
        name: String,
        packed: String,
    }

    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct VerifiersRow {
        name: String,
        list: Option<Vec<String>>,
        packed: String,
    }

    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct SubmitVectors {
        calls: Vec<CallRow>,
        verifiers: Vec<VerifiersRow>,
    }

    fn submit_vectors() -> SubmitVectors {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/packed-submits.json"
        );
        psio::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// An action of the plugin's own service, with these arguments.
    fn act(method: &str, data: &[u8]) -> Action {
        Action {
            method: method_number(method),
            data: data.to_vec(),
            service: None,
        }
    }

    /// The wallet's one transfer, as the vectors' transactions hold it.
    fn a_transfer() -> Vec<Action> {
        vec![act("transfer", &[0, 7, 0])]
    }

    /// `opener`'s own view asked it; it opens a transaction and asks `joiner`'s plugin, which adds `theirs` with
    /// its word `how` that the user allowed them; then the opener adds `own` (where it has any) and submits.
    fn a_shared_send(
        opener: &str,
        joiner: &str,
        theirs: Vec<Action>,
        how: Allowed,
        own: Vec<Action>,
    ) -> (Broker, Vec<HostCall>) {
        let (mut broker, first, serving) = own_view(opener);
        let second = Fake::default();
        broker.add_plugin(joiner, Box::new(second.clone()));
        first.send_next(host_request("tx_open", 1, vec![], serving));
        poke(&mut broker, opener);
        let handle: u64 = psio::from_pssz(&answer_to(&first, 1).body).unwrap();
        first.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request(joiner, "join", 2)
        });
        poke(&mut broker, opener);
        second.send_next(host_request(
            "tx_add_allowed",
            5,
            psio::to_pssz(&(handle, theirs, how as u8)),
            second.last().request,
        ));
        poke(&mut broker, joiner);
        if !own.is_empty() {
            first.send_next(host_request(
                "tx_add",
                3,
                psio::to_pssz(&(handle, own)),
                serving,
            ));
        }
        first.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(handle,)),
            serving,
        ));
        let calls = poke(&mut broker, opener);
        (broker, calls)
    }

    /// The send the vectors call `name`, made here by modules: the broker it went through and the host call
    /// handed out for it. None: no send is made here under that name.
    fn the_send(name: &str) -> Option<(Broker, HostCall)> {
        let plain = psio::to_pssz(&(a_transfer(),));
        let under = |words: &str| psio::to_pssz(&(a_transfer(), words.to_string()));
        let (broker, calls) = match name {
            "own-send" => {
                let (mut broker, tokens, serving) = own_view("tokens");
                tokens.send_next(host_request("submit", 7, plain, serving));
                let calls = poke(&mut broker, "tokens");
                (broker, calls)
            }
            "asked-about" | "under-a-permission" => {
                let mut broker = Broker::new("alice", "c");
                let (_view, _shop, tokens, serving) = a_checkout(&mut broker);
                tokens.send_next(match name {
                    "asked-about" => host_request("submit", 7, plain, serving),
                    _ => host_request(
                        "submit_under",
                        7,
                        under("shop: a payment of up to 5 a day"),
                        serving,
                    ),
                });
                let calls = poke(&mut broker, "tokens");
                (broker, calls)
            }
            "words-that-cross-nothing" => {
                let (mut broker, tokens, serving) = own_view("tokens");
                tokens.send_next(host_request("submit_under", 7, under("mine"), serving));
                let calls = poke(&mut broker, "tokens");
                (broker, calls)
            }
            "in-the-background" => {
                let mut broker = Broker::new("alice", "c");
                let tokens = Fake::default();
                broker.add_plugin("tokens", Box::new(tokens.clone()));
                tokens.send_next(host_request(
                    "submit_under",
                    7,
                    under("cancel order 7 at its time"),
                    0,
                ));
                let calls = poke(&mut broker, "tokens");
                (broker, calls)
            }
            "fuel-leads" => {
                let (mut broker, tokens, serving) = own_view("tokens");
                broker.set_fuel_app("meter");
                let meter = Fake::default();
                broker.add_plugin("meter", Box::new(meter.clone()));
                let two = vec![act("transfer", &[0, 7, 0]), act("credit", &[3])];
                tokens.send_next(host_request("submit", 7, psio::to_pssz(&(two,)), serving));
                // (The fuel app is asked first: nothing is handed out yet.)
                poke(&mut broker, "tokens");
                let asked = meter.last();
                let handle = fuel_transaction(&mut broker, &meter, "meter", &asked);
                meter.send_next(host_request(
                    "tx_add",
                    8,
                    psio::to_pssz(&(handle, vec![act("refill", &[])])),
                    asked.request,
                ));
                meter.send_next(Envelope {
                    in_reply_to: Some(asked.request),
                    method: "ok".into(),
                    ..Envelope::default()
                });
                let calls = poke(&mut broker, "meter");
                (broker, calls)
            }
            "joined-standing" => a_shared_send(
                "tokens",
                "meter",
                vec![act("refill", &[])],
                Allowed::Standing,
                vec![act("transfer", &[0, 7, 0]), act("credit", &[3])],
            ),
            "joined-once-and-none-its-own" => {
                a_shared_send("symbol", "tokens", a_transfer(), Allowed::Once, Vec::new())
            }
            "a-hashed-apps-own-send" => {
                let app = "abcdefghijklmnopqrstuvwx";
                let (mut broker, plugin, serving) = own_view(app);
                let one = vec![act("someVeryLongMethodNameThatHashes", &[1])];
                plugin.send_next(host_request("submit", 7, psio::to_pssz(&(one,)), serving));
                let calls = poke(&mut broker, app);
                (broker, calls)
            }
            "a-fronts-own-send" => {
                let (mut broker, accounts, serving) = own_view("accounts");
                let two = vec![
                    Action {
                        method: method_number("setCode"),
                        data: vec![0, 0, 0, 0, 255, 0, 0, 0, 0, 1, 0],
                        service: Some(account("setcode")),
                    },
                    act("init", &[]),
                ];
                accounts.send_next(host_request("submit", 7, psio::to_pssz(&(two,)), serving));
                let calls = poke(&mut broker, "accounts");
                (broker, calls)
            }
            "evidence-and-two-joined" => {
                let (mut broker, bridge, serving) = own_view("ethbridge");
                let (tokens, meter) = (Fake::default(), Fake::default());
                broker.add_plugin("tokens", Box::new(tokens.clone()));
                broker.add_plugin("meter", Box::new(meter.clone()));
                // What the host listed: a verify service of the bridge's package, and the wallet's own validator.
                let validator = AccountNumber::from_text("tokens+255").expect("a sub-account");
                broker.set_allowed_verifiers("ethbridge", vec![account("verify-eth")]);
                broker.set_allowed_verifiers("tokens", vec![validator]);
                let a_piece = |verify_service, claim: &[u8], proof: &[u8]| Evidence {
                    verify_service,
                    claim: claim.to_vec(),
                    proof: proof.to_vec(),
                };
                bridge.send_next(host_request("tx_open", 2, Vec::new(), serving));
                poke(&mut broker, "ethbridge");
                let handle: u64 = psio::from_pssz(&answer_to(&bridge, 2).body).unwrap();
                // The opener's own action, and its own piece.
                bridge.send_next(host_request(
                    "tx_add",
                    3,
                    psio::to_pssz(&(handle, vec![act("deposit", &[5])])),
                    serving,
                ));
                bridge.send_next(host_request(
                    "tx_prove",
                    4,
                    prove(
                        handle,
                        vec![a_piece(account("verify-eth"), &[0xaa; 4], &[0xbb, 0xcc])],
                    ),
                    serving,
                ));
                // The wallet's plugin, asked: its action with its word (once), and its own validator's piece.
                bridge.send_next(Envelope {
                    on_behalf_of: Some(serving),
                    ..request("tokens", "join", 5)
                });
                poke(&mut broker, "ethbridge");
                let at_tokens = tokens.last().request;
                tokens.send_next(host_request(
                    "tx_add_allowed",
                    6,
                    psio::to_pssz(&(handle, vec![act("credit", &[1, 2])], Allowed::Once as u8)),
                    at_tokens,
                ));
                tokens.send_next(host_request(
                    "tx_prove",
                    7,
                    prove(handle, vec![a_piece(validator, &[1], &[9])]),
                    at_tokens,
                ));
                poke(&mut broker, "tokens");
                // The meter's plugin, asked: its action with its word of a standing permission.
                bridge.send_next(Envelope {
                    on_behalf_of: Some(serving),
                    ..request("meter", "join", 8)
                });
                poke(&mut broker, "ethbridge");
                let at_meter = meter.last().request;
                meter.send_next(host_request(
                    "tx_add_allowed",
                    9,
                    psio::to_pssz(&(handle, vec![act("refill", &[])], Allowed::Standing as u8)),
                    at_meter,
                ));
                poke(&mut broker, "meter");
                bridge.send_next(host_request(
                    "tx_submit",
                    10,
                    psio::to_pssz(&(handle,)),
                    serving,
                ));
                let calls = poke(&mut broker, "ethbridge");
                (broker, calls)
            }
            _ => return None,
        };
        let call = calls.into_iter().find(|call| call.method == SUBMIT)?;
        Some((broker, call))
    }

    /// The cases of `calls` that are no send: records a host's reader is held to and no broker hands out.
    const NOT_SENT: &[&str] = &[
        // (A broker always says which actions are the submitting plugin's.)
        "own-not-said",
        // (A claim of no bytes is out of bounds: the broker refuses the piece.)
        "evidence-of-two-apps",
        // (A broker always says whose each piece is, and which actions are the plugin's.)
        "evidence-who-not-said",
        // (No module is added under a sub-account's name, and no app is the front of one.)
        "a-numbered-service-and-the-largest-root",
    ];

    /// WHAT THE BROKER HANDS OUT IS THE VECTORS' BYTES, AND THE RECORD SAYS WHAT THE CALL CARRIES. Each send of
    /// the vectors is made here by modules (the app's own view, another app's, a plugin of its own accord, a
    /// shared transaction, one that carries evidence, the fuel app's top-up): the body of the host call is, byte
    /// for byte, the record every host reads for that send, and each member of the record a host decides by is
    /// the member the broker's own steps left on the call. Every case of the vectors is a send made here or is
    /// named as none (`NOT_SENT`).
    #[test]
    fn each_send_of_the_vectors_is_handed_out_as_its_bytes_and_the_record_says_what_the_call_carries(
    ) {
        let vectors = submit_vectors();
        let mut wrong = Vec::new();
        for row in &vectors.calls {
            let not_sent = NOT_SENT.contains(&row.name.as_str());
            let Some((broker, call)) = the_send(&row.name) else {
                if !not_sent {
                    wrong.push(format!("{}: no send is made here for it", row.name));
                }
                continue;
            };
            if not_sent {
                wrong.push(format!("{}: named as no send, and made here", row.name));
            }
            if call.body != unhex(&row.packed) {
                wrong.push(format!("{}: the body is not the vectors' bytes", row.name));
            }
            let record = record_in(&call.body);
            for (member, same) in [
                (
                    "from",
                    Some(record.from) == AccountNumber::from_text(&call.from),
                ),
                (
                    "app",
                    Some(record.app) == AccountNumber::from_text(&call.app),
                ),
                (
                    "origin",
                    Some(record.origin) == AccountNumber::from_text(&call.origin),
                ),
                ("root", record.root == call.root),
                ("fuel", record.fuel == call.fuel),
                ("ownView", record.own_view == (call.asker == Asker::OwnView)),
                ("confirm", record.confirm == call.confirm),
                ("joined", record.joined == call.joined),
                (
                    "permission",
                    record.permission.as_deref() == broker.permission_of(call.id),
                ),
                ("under", record.under == call.under),
            ] {
                if !same {
                    wrong.push(format!(
                        "{}: the record's {member} is not the call's",
                        row.name
                    ));
                }
            }
        }
        for name in NOT_SENT {
            if !vectors.calls.iter().any(|row| row.name == *name) {
                wrong.push(format!(
                    "{name}: named as no send, and no case of the vectors"
                ));
            }
        }
        assert_eq!(wrong, Vec::<String>::new());
    }

    /// A TRANSACTION IS NOT HANDED OUT WITHOUT ITS RECORD. A call that names an app no number is kept for (as
    /// whose view began the chain, or as who asks) is refused to the plugin in words, and no host sees it.
    /// (No module can bring this about: the steps before keep a number for every app they name. The call is
    /// made here as those steps would leave it, but for the name.)
    #[test]
    fn a_transaction_for_an_app_with_no_kept_number_is_refused_in_words_and_not_handed_out() {
        // For each member that names an app: how many calls a host is handed, what the plugin is answered, and
        // how many refusals are counted.
        let outcome = |nobody: &str| {
            let (mut broker, tokens, serving) = own_view("tokens");
            // An open host call of the plugin's, to be handed out as a transaction.
            tokens.send_next(host_request("table_get", 7, a_get(), serving));
            let mut call = poke(&mut broker, "tokens").remove(0);
            match nobody {
                "origin" => call.origin = "ghost".into(),
                "app" => call.app = "ghost".into(),
                _ => call.from = "ghost".into(),
            }
            let before = broker.counters.refused;
            let one = vec![TxAction {
                service: account("tokens"),
                method: method_number("transfer"),
                data: vec![0, 7, 0],
            }];
            broker.hand_out(call, one, vec![0], false, Vec::new());
            (
                nobody.to_string(),
                broker.pump().len(),
                heard(&tokens, 7),
                broker.counters.refused - before,
            )
        };
        let refused = |nobody: &str| {
            (
                nobody.to_string(),
                0,
                Some((
                    ERROR.to_string(),
                    "submit: no module was added as ghost: no number is kept for it, and nothing is handed out to be signed".to_string(),
                )),
                1,
            )
        };
        assert_eq!(
            ["from", "app", "origin"].map(outcome),
            ["from", "app", "origin"].map(refused)
        );
    }

    /// A row of `applied` in the plugin library's vectors
    /// (`rust/psibase_client_plugin/tests/data/packed-actions.json`): a transaction's result as every host
    /// packs it.
    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct AppliedRow {
        name: String,
        packed: String,
    }

    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct AppliedTable {
        applied: Vec<AppliedRow>,
    }

    /// A TRANSACTION'S RESULT COMES BY ONE DOOR, as one packed `Applied`. Each case of the library's vectors is
    /// taken, and the plugin that submitted is handed the host's bytes as they came.
    #[test]
    fn a_transactions_result_is_one_packed_applied_and_reaches_its_plugin_byte_for_byte() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../psibase_client_plugin/tests/data/packed-actions.json"
        );
        let table: AppliedTable = psio::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        // (A table with no rows would hold nothing.)
        assert!(table.applied.len() >= 5, "{}", table.applied.len());
        for row in &table.applied {
            let mut broker = Broker::new("alice", "c");
            let (_view, tokens, calls) = a_send(&mut broker);
            let result = unhex(&row.packed);
            let taken = broker.host_applied(calls[0].id, result.clone());
            let answer = answer_to(&tokens, 4);
            assert_eq!(
                (taken, answer.method.as_str(), answer.body),
                (Ok(()), OK, result),
                "{}",
                row.name
            );
        }
    }

    /// A record a newer host packed: an `Applied` and one member more, which this reader does not know.
    fn a_newer_applied() -> Vec<u8> {
        #[derive(PsszPack)]
        struct Newer {
            id: Option<[u8; 32]>,
            block: Option<psibase_client_plugin::stamp::Stamp>,
            answers: Option<Vec<Vec<u8>>>,
            more: Option<u32>,
        }
        psio::to_pssz(&Newer {
            id: Some([9; 32]),
            block: None,
            answers: None,
            more: Some(7),
        })
    }

    /// WHAT IS NOT THAT RECORD IS NO ANSWER. Bytes that do not read as an `Applied`, and bytes that read as one
    /// but are not the bytes it packs to (a newer host's record with a member more reads, and the member is
    /// lost): the plugin that submitted is failed in words that say why, the host is given the same why, it is
    /// counted, and nothing of the host's bytes reaches the plugin.
    #[test]
    fn bytes_that_are_not_the_one_form_of_an_applied_fail_the_transaction_in_words() {
        // (The words of the second case are said only of bytes that READ as the record.)
        const OTHER_BYTES: &str = "the bytes are not the ones this record packs to";
        for (case, bytes, why) in [
            ("does not read", vec![0xff; 7], None),
            (
                "reads, and packs again to other bytes",
                a_newer_applied(),
                Some(OTHER_BYTES),
            ),
        ] {
            let mut broker = Broker::new("alice", "c");
            let (_view, tokens, calls) = a_send(&mut broker);
            let before = broker.counters.refused;
            let refused = broker.host_applied(calls[0].id, bytes);
            // The why the host is told: the one this test names, or (where it names none) whatever was said.
            let told = match (&refused, why) {
                (_, Some(why)) => why.to_string(),
                (Err(told), None) => told.clone(),
                (Ok(()), None) => String::new(),
            };
            let answer = answer_to(&tokens, 4);
            assert_eq!(
                (
                    refused,
                    answer.method.as_str(),
                    psio::from_pssz::<String>(&answer.body).ok(),
                    broker.counters.refused - before
                ),
                (
                    Err(told.clone()),
                    ERROR,
                    Some(format!("the host answered what is not a result: {told}")),
                    1
                ),
                "{case}"
            );
        }
    }

    /// The door is a transaction's alone, and an answer for nothing that is open is nothing. A packed `Applied`
    /// for an open host call that is no transaction fails that call in words; for a number no host call is
    /// open under, and for a request one plugin made of another, nothing is delivered to anybody.
    #[test]
    fn a_packed_applied_answers_only_an_open_transaction() {
        let (mut broker, tokens, serving) = own_view("tokens");
        tokens.send_next(host_request("table_get", 7, a_get(), serving));
        let call = poke(&mut broker, "tokens").remove(0);
        assert_eq!(
            (broker.host_applied(call.id, applied(9)), said(&tokens, 7)),
            (
                Err("only a transaction is answered by a packed Applied (host_applied): this host call is not one".to_string()),
                (
                    ERROR.to_string(),
                    "the host answered what is not a result: only a transaction is answered by a packed Applied (host_applied): this host call is not one".to_string()
                )
            )
        );
        // No such call (it was answered just now), and the view's request to the plugin, which is no host call.
        let (seen, stale, refused) = (
            tokens.seen().len(),
            broker.counters.stale_replies,
            broker.counters.refused,
        );
        assert_eq!(
            (
                broker.host_applied(call.id, applied(9)),
                broker.host_applied(serving, applied(9)),
                tokens.seen().len() - seen,
                broker.counters.stale_replies - stale,
                broker.counters.refused - refused,
                broker.is_open(serving)
            ),
            (Ok(()), Ok(()), 0, 1, 1, true)
        );
    }

    /// `host_reply` IS NOT A TRANSACTION'S DOOR, on any host: an `ok` or a `next` for a call handed out as a
    /// transaction fails the plugin that submitted, in words, and what the host passed does not reach it. The
    /// same answers to another host call are taken as they always were.
    #[test]
    fn an_ok_or_a_next_for_a_transaction_is_refused_and_for_another_host_call_it_is_taken() {
        for method in [OK, NEXT] {
            let mut broker = Broker::new("alice", "c");
            let (_view, tokens, calls) = a_send(&mut broker);
            let before = broker.counters.refused;
            broker.host_reply(calls[0].id, method, applied(9));
            assert_eq!(
                (
                    said(&tokens, 4),
                    broker.counters.refused - before,
                    broker.is_open(calls[0].id)
                ),
                (
                    (
                        ERROR.to_string(),
                        "the host answered what is not a result: a transaction is answered by one packed Applied (host_applied), not as another host call is".to_string()
                    ),
                    1,
                    false
                ),
                "{method}"
            );
            // Another host call of the same plugin's: the answer is its own.
            tokens.send_next(host_request("table_get", 8, a_get(), 0));
            let other = poke(&mut broker, "tokens").remove(0);
            broker.host_reply(other.id, method, vec![5]);
            let answer = answer_to(&tokens, 8);
            assert_eq!(
                (answer.method.as_str(), answer.body),
                (method, vec![5]),
                "{method}"
            );
        }
    }

    /// An error for a transaction is an error, by `host_reply` too: the plugin hears the host's own words.
    #[test]
    fn an_error_for_a_transaction_by_host_reply_is_the_hosts_error() {
        let mut broker = Broker::new("alice", "c");
        let (_view, tokens, calls) = a_send(&mut broker);
        broker.host_reply(calls[0].id, ERROR, psio::to_pssz(&"no".to_string()));
        assert_eq!(said(&tokens, 4), (ERROR.to_string(), "no".to_string()));
    }

    /// THE HOST'S LIST OF VERIFIERS IS ONE PACKED RECORD, and each case of the vectors is kept as the vectors
    /// state it: a list as that list of numbers, the empty list as a list of none, and "not read" as nothing.
    #[test]
    fn the_hosts_packed_list_of_verifiers_is_kept_as_the_vectors_state_each_case() {
        let vectors = submit_vectors();
        let (mut lists, mut none) = (0, 0);
        for row in &vectors.verifiers {
            let mut broker = Broker::new("alice", "c");
            broker.verifiers_said("ethbridge", &unhex(&row.packed));
            let stated: Option<Vec<AccountNumber>> = row.list.as_ref().map(|list| {
                list.iter()
                    .map(|digits| AccountNumber::new(digits.parse().expect("decimal digits")))
                    .collect()
            });
            assert_eq!(
                broker.allowed_verifiers.get("ethbridge"),
                stated.as_ref(),
                "{}",
                row.name
            );
            match stated {
                Some(_) => lists += 1,
                None => none += 1,
            }
        }
        // (Vectors of one kind only would hold half of it.)
        assert!(lists >= 2 && none >= 1, "{lists} lists, {none} not read");
    }

    /// COULD NOT BE READ, in each of its forms: the host's own word for it, bytes that are no such record (the
    /// JSON a host passed before the record was), and a record that reads but is not the bytes it packs to.
    /// The transaction that waited for the list is refused as by an empty one, nothing is kept, and the next
    /// transaction with evidence has the host asked again. (The third: a newer host's record, a list and a
    /// member more. It reads as a list, the member lost; it is not kept.)
    #[test]
    fn a_list_of_verifiers_that_could_not_be_read_refuses_what_waited_and_the_host_is_asked_again()
    {
        #[derive(PsszPack)]
        struct Newer {
            list: Option<Vec<AccountNumber>>,
            more: Option<u32>,
        }
        let newer = psio::to_pssz(&Newer {
            list: Some(vec![account("ethbridge"), account("verify-eth")]),
            more: Some(7),
        });
        let evidence = || with(vec![piece("verify-eth", 32, 10)]);
        for (case, packed) in [
            (
                "the host's own word",
                psio::to_pssz(&Verifiers { list: None }),
            ),
            ("the JSON of before", b"[\"verify-eth\"]".to_vec()),
            ("reads, and packs again to other bytes", newer),
        ] {
            let mut broker = Broker::new("alice", "c");
            broker.set_host_lists_verifiers(true);
            let (_view, bridge, serving) = a_bridge(&mut broker);
            // It waits while the host is asked.
            bridge.send_next(host_request("submit_with", 7, evidence(), serving));
            poke(&mut broker, "ethbridge");
            broker.verifiers_said("ethbridge", &packed);
            let handed_out = broker.pump().len();
            let kept = broker.allowed_verifiers.len();
            bridge.send_next(host_request("submit_with", 8, evidence(), serving));
            assert_eq!(
                (
                    handed_out,
                    heard(&bridge, 7),
                    kept,
                    methods(&poke(&mut broker, "ethbridge"))
                ),
                (
                    0,
                    Some((ERROR.to_string(), not_listed("verify-eth", "ethbridge"))),
                    0,
                    vec![VERIFIERS]
                ),
                "{case}"
            );
        }
    }

    /// A list that reads, for a name that is no account's, is kept under no name.
    #[test]
    fn a_list_of_verifiers_for_a_name_that_is_no_accounts_is_not_kept() {
        let mut broker = Broker::new("alice", "c");
        let listed = Verifiers {
            list: Some(vec![account("verify-eth")]),
        };
        broker.verifiers_said("Not An App", &psio::to_pssz(&listed));
        assert_eq!(
            broker.allowed_verifiers.keys().collect::<Vec<_>>(),
            Vec::<&String>::new()
        );
    }

    /// What `module` was answered to its request `local`, where it was answered: the reply's method and, of a
    /// failure, its words.
    fn heard(module: &Fake, local: u64) -> Option<(String, String)> {
        let reply = module
            .seen()
            .into_iter()
            .rev()
            .find(|e| e.in_reply_to == Some(local))?;
        let words = match reply.method.as_str() {
            ERROR => psio::from_pssz::<String>(&reply.body).unwrap_or_default(),
            _ => String::new(),
        };
        Some((reply.method, words))
    }

    // ---- a front: the plugin of `accounts` builds the actions of `setcode`, which has no plugin ----

    /// One action as `Transaction::add_for` makes it: it names its service.
    fn for_service(service: &str, method: &str) -> Vec<Action> {
        vec![Action {
            method: method_number(method),
            data: vec![1, 2],
            service: Some(account(service)),
        }]
    }

    /// A view of `app` asked `app`'s plugin something; the plugin is serving it.
    fn own_view(app: &str) -> (Broker, Fake, u64) {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin(app, Box::new(plugin.clone()));
        view.send_next(request(app, "do", 1));
        broker.add_view(app, Box::new(view));
        broker.pump();
        let serving = plugin.last().request;
        (broker, plugin, serving)
    }

    #[test]
    fn step_0_is_one_front_and_an_action_of_a_fronted_service_is_its_fronts() {
        assert_eq!(FRONT, [("setcode", "accounts")]);
        assert_eq!(owner_of(account("setcode")), account("accounts"));
        for service in [
            account("accounts"),
            account("tokens"),
            account("auth-sig"),
            AccountNumber::new(0),
        ] {
            assert_eq!(owner_of(service), service);
        }
        let of = |service: &str| TxAction {
            service: account(service),
            method: method_number("act"),
            data: vec![],
        };
        let accounts = account("accounts");
        // What the front's own view asked its plugin for: its own actions and its fronted service's cross no app.
        assert!(!must_confirm(
            true,
            accounts,
            &[of("accounts"), of("setcode")]
        ));
        assert!(!must_confirm(true, accounts, &[of("setcode")]));
        // For every other app they do, and for the fronted service's own name.
        assert!(must_confirm(true, account("tokens"), &[of("setcode")]));
        assert!(must_confirm(true, account("setcode"), &[of("setcode")]));
        // What its own view did not ask it for is asked about, whoever's the actions are.
        assert!(must_confirm(false, accounts, &[of("setcode")]));
        assert!(must_confirm(false, accounts, &[of("accounts")]));
        assert!(must_confirm(true, accounts, &[of("setcode"), of("tokens")]));
    }

    /// THE LISTS ARE WRITTEN AS NAMES AND COMPARED AS NUMBERS: every name
    /// written on them gives a number that gives the name back, and the
    /// numbers the rules compare are those, in the lists' order. (A name
    /// that gave no number, or a hash, would be a rule that names nobody,
    /// or one no number could be held to.)
    #[test]
    fn every_listed_name_gives_a_number_that_gives_the_name_back() {
        let numbers = |names: &[&str]| names.iter().map(|name| account(name)).collect::<Vec<_>>();
        for name in FRONT
            .iter()
            .flat_map(|(service, front)| [*service, *front])
            .chain(GUARDED.iter().copied())
            .chain(JOINABLE_GUARDED.iter().copied())
        {
            let number = account(name);
            assert!(!number.is_hashed(), "{name}");
            assert_eq!(number.text(), name);
            assert_eq!(spelled(number).as_deref(), Some(name));
        }
        assert_eq!(GUARDED_NUMBERS.to_vec(), numbers(GUARDED));
        assert_eq!(JOINABLE_GUARDED_NUMBERS.to_vec(), numbers(JOINABLE_GUARDED));
        assert_eq!(
            FRONT_NUMBERS.to_vec(),
            FRONT
                .iter()
                .map(|(service, front)| (account(service), account(front)))
                .collect::<Vec<_>>()
        );
    }

    /// AN ACCOUNT WHOSE NUMBER DOES NOT SPELL ITS NAME IS GUARDED: the
    /// prefix rule is about a name, and such a number gives none to hold it
    /// to. The same account by a name that is spelled, and does not begin
    /// with the prefix, is not. From the number alone: no name is passed.
    #[test]
    fn an_account_whose_number_spells_no_name_is_an_account_control_service() {
        let long = "abcdefghijklmnopqrstuvwx";
        for hashed in [
            account(long),
            account("tkbznonku"),
            account("auth-abcdefghijklmnopqrs"),
        ] {
            assert!(hashed.is_hashed() && spelled(hashed).is_none(), "{hashed}");
            assert!(guarded(hashed), "{hashed}");
            assert!(!names_an_app(hashed), "{hashed}");
        }
        // The same names cut to where the number spells them.
        for name in ["abcdefgh", "tkbz"] {
            let number = account(name);
            assert_eq!(spelled(number).as_deref(), Some(name));
            assert!(!guarded(number), "{name}");
            assert!(names_an_app(number), "{name}");
        }
        // The null account spells nothing either.
        assert!(guarded(AccountNumber::new(0)));
        // A hashed app in the places the rule is asked: never under a
        // standing permission, never a joined service; its own page's own
        // send is not this rule's.
        let hashed = account(long);
        let shop = account("shop");
        let text = hashed.text();
        assert_eq!(guarded_refusal(hashed, hashed, None, &[]), None);
        assert_eq!(
            guarded_refusal(shop, hashed, Some(hashed), &[]),
            Some(format!(
                "an action of {text} is never signed under a standing permission"
            ))
        );
        assert_eq!(
            guarded_refusal(
                shop,
                shop,
                None,
                &[Joined {
                    service: hashed,
                    how: 1
                }]
            ),
            Some(format!(
                "an action of {text} is sent from its own page only, never from another app's"
            ))
        );
    }

    #[test]
    fn the_guarded_services_rules_every_host_keeps() {
        for service in [
            "accounts",
            "setcode",
            "staged-tx",
            "packages",
            "transact",
            "key-roots",
            "auth-sig",
            "auth-any",
        ] {
            assert!(guarded(account(service)), "{service}");
        }
        for service in ["tokens", "symbol", "vserver", "authority", "xauth-sig"] {
            assert!(!guarded(account(service)), "{service}");
        }
        let j = |service: &str, how: u8| Joined {
            service: account(service),
            how,
        };
        let (once, standing) = (Allowed::Once as u8, Allowed::Standing as u8);
        let refused = |origin: &str, app: &str, under: Option<&str>, joined: &[Joined]| {
            guarded_refusal(account(origin), account(app), under.map(account), joined)
                .unwrap_or_default()
        };
        // Allowed: an app's own, a guarded service's own view, a plain standing permission, a plain joined
        // service, and accounts joined (once or standing).
        for (origin, app, under, joined) in [
            ("tokens", "tokens", None, vec![]),
            ("accounts", "accounts", None, vec![]),
            ("auth-sig", "auth-sig", None, vec![]),
            ("shop", "tokens", Some("tokens"), vec![]),
            ("shop", "shop", None, vec![j("tokens", once)]),
            ("app-store", "app-store", None, vec![j("accounts", once)]),
            (
                "app-store",
                "app-store",
                None,
                vec![j("tokens", once), j("accounts", standing)],
            ),
        ] {
            assert_eq!(
                guarded_refusal(account(origin), account(app), under.map(account), &joined),
                None,
                "{origin} {app} {under:?} {joined:?}"
            );
        }
        // A way of allowing that this code does not know: refused, though
        // the same service joined in a way it knows is allowed (above).
        for how in [0u8, 3, 255] {
            assert_eq!(
                refused("shop", "shop", None, &[j("tokens", how)]),
                format!("{how} is not a way the user allows an action that this client knows")
            );
        }
        // A service that names a front: no view, no plugin, never what joined.
        assert!(
            refused("setcode", "setcode", None, &[]).starts_with("setcode has no page of its own")
        );
        assert!(refused("shop", "setcode", None, &[]).starts_with("setcode has no page of its own"));
        assert!(
            refused("setcode", "accounts", None, &[]).starts_with("setcode has no page of its own")
        );
        assert!(refused(
            "app-store",
            "app-store",
            None,
            &[j("accounts", once), j("setcode", once)]
        )
        .starts_with("setcode has no client plugin of its own"));
        // Under a guarded service: never, accounts too.
        for under in ["accounts", "auth-sig", "setcode", "packages", "key-roots"] {
            assert_eq!(
                refused("shop", under, Some(under), &[]),
                if under == "setcode" {
                    "setcode has no page of its own: the plugin of accounts builds its actions, and they are sent from a page of accounts".to_string()
                } else {
                    format!("an action of {under} is never signed under a standing permission")
                }
            );
        }
        assert_eq!(
            refused("shop", "shop", Some("setcode"), &[]),
            "an action of setcode is never signed under a standing permission"
        );
        // Joined: every guarded service but accounts.
        for service in ["auth-sig", "staged-tx", "packages", "transact", "key-roots"] {
            for how in [once, standing] {
                assert_eq!(
                    refused("shop", "shop", None, &[j("tokens", once), j(service, how)]),
                    format!("an action of {service} is sent from its own page only, never from another app's")
                );
            }
        }
        assert_eq!(JOINABLE_GUARDED, ["accounts"]);
    }

    #[test]
    fn the_fronts_plugin_adds_its_fronted_services_action_stamped_as_that_service_and_nobody_is_asked(
    ) {
        let (mut broker, accounts, serving) = own_view("accounts");
        let mut actions = action("setAuthServ");
        actions.extend(for_service("setcode", "setCode"));
        accounts.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(actions,)),
            serving,
        ));
        let calls = poke(&mut broker, "accounts");
        assert_eq!(calls.len(), 1);
        let submit = submit_in(&calls[0].body);
        assert_eq!(
            services(&submit),
            by_name([("accounts", "setAuthServ"), ("setcode", "setCode")])
        );
        assert!(
            !calls[0].confirm,
            "the front's own view, its plugin, its fronted service's action"
        );
        assert_eq!(calls[0].under, None);
        assert!(calls[0].joined.is_empty());
    }

    #[test]
    fn an_action_that_names_a_service_is_refused_from_a_plugin_that_is_not_that_services_front_and_in_any_other_form(
    ) {
        let of = |service: AccountNumber, method: MethodNumber| {
            vec![Action {
                method,
                data: vec![1, 2],
                service: Some(service),
            }]
        };
        // Another app's plugin names setcode: refused, in every call that takes actions.
        for (app, cases) in [
            (
                "tokens",
                vec![(
                    for_service("setcode", "setCode"),
                    "setcode.setcode: a plugin adds its own service's actions, or those of a service it is the front of: tokens is not the front of setcode",
                )],
            ),
            // The front itself: a service it does not front, its own app named, no method, no account.
            (
                "accounts",
                vec![
                    (
                        for_service("tokens", "credit"),
                        "accounts is not the front of tokens",
                    ),
                    (
                        for_service("accounts", "setAuthServ"),
                        "accounts is not the front of accounts",
                    ),
                    (
                        of(account("setcode"), MethodNumber::new(0)),
                        "an action of setcode names no method: 0 is no method's number",
                    ),
                    (
                        of(AccountNumber::new(0), method_number("setCode")),
                        "the method setcode: an action names an account as its service, or none (its plugin's own): 0 is no account's number",
                    ),
                ],
            ),
            // The fronted service's own name is no front of itself.
            (
                "setcode",
                vec![(
                    for_service("setcode", "setCode"),
                    "setcode is not the front of setcode",
                )],
            ),
        ] {
            for (actions, why) in cases {
                let (mut broker, plugin, serving) = own_view(app);
                let before = broker.counters.refused;
                plugin.send_next(host_request(
                    "submit",
                    7,
                    psio::to_pssz(&(actions.clone(),)),
                    serving,
                ));
                plugin.send_next(host_request(
                    "submit_under",
                    8,
                    psio::to_pssz(&(actions, "a permission".to_string())),
                    serving,
                ));
                assert!(poke(&mut broker, app).is_empty(), "{app}: {why}");
                for local in [7, 8] {
                    let (reply, words) = said(&plugin, local);
                    assert_eq!(reply, ERROR, "{app}: {why}");
                    assert!(words.contains(why), "{app}: {words}");
                }
                assert_eq!(broker.counters.refused, before + 2);
            }
        }
        // On a shared transaction: refused, and nothing of it stays in the transaction.
        let mut p = purchase();
        p.tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, for_service("setcode", "setCode"))),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            6,
            psio::to_pssz(&(p.handle, for_service("setcode", "setCode"), 1u8)),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        for local in [5, 6] {
            assert!(said(&p.tokens, local)
                .1
                .contains("tokens is not the front of setcode"));
        }
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(services(&submit), by_name([("symbol", "create")]));
        assert!(!call.confirm && call.joined.is_empty());
    }

    // ---- the stamp: the four refusals, and the table every host reads ----

    /// What comes of it when `app`'s own view asked its plugin and the
    /// plugin submits `actions`: the (service, method) of each action a
    /// host is handed, or the words the plugin is refused with; and how
    /// many refusals the broker counted.
    fn stamped_or_refused(
        app: &str,
        actions: Vec<Action>,
    ) -> (
        std::result::Result<Vec<(AccountNumber, MethodNumber)>, String>,
        u64,
    ) {
        let (mut broker, plugin, serving) = own_view(app);
        let before = broker.counters.refused;
        plugin.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(actions,)),
            serving,
        ));
        let calls = poke(&mut broker, app);
        let counted = broker.counters.refused - before;
        match calls.as_slice() {
            [call] => {
                assert_eq!(call.method, SUBMIT);
                let submit = submit_in(&call.body);
                (Ok(services(&submit)), counted)
            }
            [] => (Err(said(&plugin, 7).1), counted),
            more => panic!("{} host calls", more.len()),
        }
    }

    /// One action that names `service` (as a number, whatever it is).
    fn naming(service: AccountNumber, method: MethodNumber) -> Vec<Action> {
        vec![Action {
            method,
            data: vec![1, 2],
            service: Some(service),
        }]
    }

    /// ITS OWN SERVICE IS SAID BY NAMING NONE: an action that names the
    /// adding plugin's own app is refused whole, and counted; the same
    /// action naming no service is the app's own.
    #[test]
    fn an_action_that_names_its_plugins_own_app_is_refused_and_naming_none_it_is_the_apps_own() {
        assert_eq!(
            stamped_or_refused(
                "tokens",
                naming(account("tokens"), method_number("credit"))
            ),
            (
                Err("tokens.credit: a plugin adds its own service's actions, or those of a service it is the front of: tokens is not the front of tokens".to_string()),
                1
            )
        );
        assert_eq!(
            stamped_or_refused("tokens", action("credit")),
            (Ok(by_name([("tokens", "credit")])), 0)
        );
    }

    /// NO ACCOUNT HAS THE NUMBER 0: an action that names it as its service
    /// is refused whole, and counted; the same action naming the service
    /// its plugin is the front of is that service's.
    #[test]
    fn an_action_of_the_account_0_is_refused_and_of_a_fronted_service_it_is_that_services() {
        assert_eq!(
            stamped_or_refused(
                "accounts",
                naming(AccountNumber::new(0), method_number("setCode"))
            ),
            (
                Err("the method setcode: an action names an account as its service, or none (its plugin's own): 0 is no account's number".to_string()),
                1
            )
        );
        assert_eq!(
            stamped_or_refused("accounts", for_service("setcode", "setCode")),
            (Ok(by_name([("setcode", "setCode")])), 0)
        );
    }

    /// NO METHOD HAS THE NUMBER 0: an action of it is refused whole, and
    /// counted, of the plugin's own service and of one it fronts; the same
    /// actions with a method are taken.
    #[test]
    fn an_action_of_the_method_0_is_refused_and_with_a_method_it_is_taken() {
        let no_method = MethodNumber::new(0);
        assert_eq!(
            stamped_or_refused(
                "tokens",
                vec![Action {
                    method: no_method,
                    data: vec![1, 2],
                    service: None,
                }]
            ),
            (
                Err("an action of tokens names no method: 0 is no method's number".to_string()),
                1
            )
        );
        assert_eq!(
            stamped_or_refused("accounts", naming(account("setcode"), no_method)),
            (
                Err("an action of setcode names no method: 0 is no method's number".to_string()),
                1
            )
        );
        assert_eq!(
            stamped_or_refused("tokens", action("credit")),
            (Ok(by_name([("tokens", "credit")])), 0)
        );
        assert_eq!(
            stamped_or_refused("accounts", for_service("setcode", "setCode")),
            (Ok(by_name([("setcode", "setCode")])), 0)
        );
    }

    /// A SERVICE IS NAMED ONLY BY ITS FRONT: an action for a service the
    /// adding plugin's app is not the front of is refused, and counted,
    /// and with it everything else of the request; the same action from
    /// the front's plugin is that service's.
    #[test]
    fn an_action_for_a_service_its_plugin_is_not_the_front_of_is_refused_whole_and_the_fronts_is_taken(
    ) {
        const NOT_THE_FRONT: &str = "setcode.setcode: a plugin adds its own service's actions, or those of a service it is the front of: tokens is not the front of setcode";
        assert_eq!(
            stamped_or_refused("tokens", for_service("setcode", "setCode")),
            (Err(NOT_THE_FRONT.to_string()), 1)
        );
        // Beside an action of its own: none of the request is taken.
        assert_eq!(
            stamped_or_refused(
                "tokens",
                [action("credit"), for_service("setcode", "setCode")].concat()
            ),
            (Err(NOT_THE_FRONT.to_string()), 1)
        );
        assert_eq!(
            stamped_or_refused(
                "accounts",
                [action("setAuthServ"), for_service("setcode", "setCode")].concat()
            ),
            (
                Ok(by_name([
                    ("accounts", "setAuthServ"),
                    ("setcode", "setCode")
                ])),
                0
            )
        );
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0, "{text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    }

    /// A row of the `stamping` table of the vectors every host reads (the
    /// plugin library's `tests/data/packed-actions.json`): the app whose
    /// plugin adds an action, the action as stated and as packed, and the
    /// service the broker writes on it (none: it refuses the request).
    /// Numbers are decimal digits in a string, bytes are hex.
    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct StampRow {
        name: String,
        app: String,
        method: String,
        service: Option<String>,
        data: String,
        packed: String,
        stamped: Option<String>,
    }

    #[derive(Debug, Default, JsonText)]
    #[psio(rename_all = "camelCase")]
    struct StampTable {
        stamping: Vec<StampRow>,
    }

    /// THE STAMP IS THE TABLE'S: for each row, the action a plugin packed
    /// reads as the row states and packs to the row's bytes again, and the
    /// service written on it for that app is the row's, or the request is
    /// refused where the row says so. The browser's check reads the same
    /// rows, so the two hosts stamp alike.
    #[test]
    fn the_service_written_on_an_action_is_what_the_table_every_host_reads_says() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../psibase_client_plugin/tests/data/packed-actions.json"
        );
        let table: StampTable = psio::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let number = |digits: &str| digits.parse::<u64>().expect("decimal digits");
        let (mut stamped, mut refused) = (0, 0);
        for row in &table.stamping {
            let app = AccountNumber::new(number(&row.app));
            let packed = unhex(&row.packed);
            let action: Action = psio::from_pssz(&packed).expect(&row.name);
            assert_eq!(
                action,
                Action {
                    method: MethodNumber::new(number(&row.method)),
                    data: unhex(&row.data),
                    service: row
                        .service
                        .as_deref()
                        .map(|service| AccountNumber::new(number(service))),
                },
                "{}",
                row.name
            );
            assert_eq!(psio::to_pssz(&action), packed, "{}", row.name);
            let made = stamp(app, &app.text(), vec![action.clone()]);
            match &row.stamped {
                Some(service) => {
                    assert_eq!(
                        made,
                        Ok(vec![TxAction {
                            service: AccountNumber::new(number(service)),
                            method: action.method,
                            data: action.data,
                        }]),
                        "{}",
                        row.name
                    );
                    stamped += 1;
                }
                None => {
                    assert!(made.is_err(), "{}: {made:?}", row.name);
                    refused += 1;
                }
            }
        }
        // (A table with no rows, or of one kind only, would hold nothing.)
        assert!(
            stamped >= 2 && refused >= 5,
            "{stamped} stamped, {refused} refused"
        );
    }

    /// THE HOST CALL `submit` IS THE BROKER'S OWN: a host reads who sends
    /// and what from its body, and only the broker writes that body. A
    /// view's own host call by that name, with a body the view wrote, is
    /// refused in words and counted, and no host is handed it; as a
    /// notification it is dropped. Any other host call of a view's goes to
    /// the host as it came.
    #[test]
    fn a_views_own_host_call_named_submit_is_refused_and_no_host_is_handed_it() {
        let mut broker = Broker::new("alice", "c");
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let before = broker.counters.refused;
        // A body as the broker itself writes one.
        let body = psio::to_pssz(&SubmitCall {
            from: account("tokens"),
            app: account("tokens"),
            origin: account("tokens"),
            root: 1,
            own_view: true,
            submit: Submit {
                actions: vec![TxAction {
                    service: account("tokens"),
                    method: method_number("credit"),
                    data: vec![1, 2],
                }],
                evidence: None,
                evidence_by: None,
                own: Some(vec![0]),
            },
            ..SubmitCall::default()
        });
        let to_host = |method: &str, request: u64, body: &[u8]| Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            body: body.to_vec(),
            ..Envelope::default()
        };
        view.send_next(to_host(SUBMIT, 5, &body));
        view.send_next(to_host("table_get", 6, &a_get()));
        let calls = poke(&mut broker, "tokens/view");
        assert_eq!(
            calls
                .iter()
                .map(|call| call.method.as_str())
                .collect::<Vec<_>>(),
            ["table_get"]
        );
        assert_eq!(
            said(&view, 5),
            (
                ERROR.to_string(),
                "host: submit: a transaction is sent by an app's plugin: a view asks its plugin for it".to_string()
            )
        );
        assert_eq!(broker.counters.refused - before, 1);
        view.send_next(to_host(SUBMIT, 0, &body));
        assert!(poke(&mut broker, "tokens/view").is_empty());
        assert_eq!(broker.counters.refused - before, 2);
    }

    /// A TABLE CALL IS HELD TO ITS MOSTS BEFORE ANY HOST IS HANDED IT. Of
    /// the calls a plugin makes in one turn the host is handed the one that
    /// is exactly at a most, as the plugin packed it, and nothing of the
    /// others: so nothing of them is written. A group whose table's name
    /// is one byte over is refused to the plugin in the most's words; a
    /// call whose bytes are no record of it is refused in words too; a
    /// notification over a most is answered nothing. Each of the three is
    /// counted. The call handed on is at two mosts: its table's name, and
    /// its row. (Each most by itself: table_bounds.rs.)
    #[test]
    fn a_table_call_over_a_most_or_that_does_not_read_is_refused_and_no_host_is_handed_it() {
        let mut broker = Broker::new("alice", "c");
        let tokens = Fake::default();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.pump();
        let before = broker.counters.refused;
        // A row of exactly a row's most, in a table whose name is `name`
        // bytes.
        let a_row_in = |name: usize| {
            psio::to_pssz(&args::table_apply {
                writes: vec![psibase_client_plugin::store::Write {
                    table: "t".repeat(name),
                    key: vec![7],
                    value: Some(vec![0xcd; 8 << 20]),
                    check: false,
                    expect: None,
                }],
            })
        };
        let to_host = |method: &str, request: u64, body: Vec<u8>| Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            body,
            ..Envelope::default()
        };
        let at_the_most = a_row_in(64);
        tokens.send_next(to_host("table_apply", 5, a_row_in(65)));
        tokens.send_next(to_host("table_apply", 6, at_the_most.clone()));
        tokens.send_next(to_host("table_get", 7, vec![7]));
        tokens.send_next(to_host("table_apply", 0, a_row_in(65)));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (
                calls
                    .iter()
                    .map(|call| (call.method.as_str(), call.body == at_the_most))
                    .collect::<Vec<_>>(),
                said(&tokens, 5),
                said(&tokens, 7),
                broker.counters.refused - before,
            ),
            (
                vec![("table_apply", true)],
                (
                    ERROR.to_string(),
                    "host: table_apply: a table's name is at most 64 bytes".to_string()
                ),
                (
                    ERROR.to_string(),
                    "host: table_get: unreadable arguments".to_string()
                ),
                3,
            )
        );
    }

    /// AN ENVELOPE THAT LENDS REACHES NOBODY. Of two requests a plugin
    /// sends another app's plugin, alike but for the list, the one that
    /// lends nothing is delivered (and what is delivered lends nothing)
    /// and the one that lends is answered the words; so is a host call
    /// that lends, which no host is handed; a notification that lends is
    /// answered nothing. Each of the three is counted.
    #[test]
    fn a_request_that_lends_is_refused_in_words_and_reaches_neither_a_plugin_nor_a_host() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, shop) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.pump();
        let before = (broker.counters.refused, shop.seen().len());
        let lends = Some(vec![account("alice")]);
        tokens.send_next(request("shop", "price", 5));
        tokens.send_next(Envelope {
            lends: lends.clone(),
            ..request("shop", "price", 6)
        });
        tokens.send_next(Envelope {
            lends: lends.clone(),
            ..host_request("table_get", 7, a_get(), 0)
        });
        tokens.send_next(Envelope {
            lends,
            ..host_request("sleep", 0, vec![], 0)
        });
        let calls = poke(&mut broker, "tokens");
        let words =
            "a request that lends accounts is refused: this client does not carry what is lent";
        assert_eq!(
            (
                shop.seen()[before.1..]
                    .iter()
                    .map(|e| (e.method.as_str(), e.lends.clone()))
                    .collect::<Vec<_>>(),
                said(&tokens, 6),
                said(&tokens, 7),
                calls.len(),
                broker.counters.refused - before.0,
            ),
            (
                vec![("price", None)],
                (ERROR.to_string(), words.to_string()),
                (ERROR.to_string(), words.to_string()),
                0,
                3,
            )
        );
    }

    /// A REPLY LENDS NOTHING, WHATEVER IT CARRIES: the envelope an asker is
    /// handed is the broker's own, with the answer's method and body and
    /// no list. A plugin answers another's request with an envelope that
    /// names an account to lend: the asker is handed that one answer, as
    /// it would be without the list, and no list with it.
    #[test]
    fn a_reply_that_carries_a_list_is_handed_on_as_the_answer_it_is_and_without_the_list() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, shop) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.pump();
        tokens.send_next(request("shop", "price", 5));
        poke(&mut broker, "tokens");
        let asked = shop.seen().last().expect("the request").request;
        shop.send_next(Envelope {
            lends: Some(vec![account("alice")]),
            ..item(asked, OK, &[9])
        });
        poke(&mut broker, "shop");
        let answers: Vec<(String, Vec<u8>, Option<Vec<AccountNumber>>)> = tokens
            .seen()
            .into_iter()
            .filter(|e| e.in_reply_to == Some(5))
            .map(|e| (e.method, e.body, e.lends))
            .collect();
        assert_eq!(answers, vec![(OK.to_string(), vec![9], None)]);
    }

    /// WHAT A PLUGIN IS HANDED OF A VIEW RUN OUTSIDE THE BROKER IS THE
    /// BROKER'S OWN, WHATEVER THE VIEW PUT THERE. Another app's plugin
    /// serves an open request. A view sends its own app's plugin an
    /// envelope in which every member the broker writes carries a value
    /// of that other app's: its plugin's start, the open request as what
    /// it answers and as what it is served for, the other plugin's
    /// address, the other app as where the chain began; and a number of
    /// the view's own. The plugin is handed the request for its own start,
    /// as its own app's view's, of its own app's origin, answering nothing
    /// and served for nothing; and its answer comes out for the view under
    /// the number the broker returned, which is not the view's.
    #[test]
    fn what_a_plugin_is_handed_of_a_view_run_outside_the_broker_is_the_brokers_own_whatever_the_view_put_there(
    ) {
        let mut broker = Broker::new("alice", "c");
        let (tokens, shop) = (Fake::default(), Fake::echo());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("shop", Box::new(shop.clone()));
        // The other app's plugin serves a request, which stays open.
        broker.request_as("tokens/view", "tokens", "hold", vec![1]);
        broker.pump();
        let (another_start, open) = (tokens.last().instance, tokens.last().request);
        let before = shop.seen().len();
        let local = broker.request_as_sent(
            "shop/view",
            Envelope {
                instance: another_start,
                request: 99,
                in_reply_to: Some(open),
                from: "tokens".to_string(),
                to: "shop".to_string(),
                method: "list".to_string(),
                body: vec![7],
                on_behalf_of: Some(open),
                origin: Some("tokens".to_string()),
                lends: None,
            },
        );
        broker.pump();
        assert_eq!(
            (
                shop.seen()[before..]
                    .iter()
                    .map(|e| (
                        e.instance,
                        e.in_reply_to,
                        e.from.clone(),
                        e.to.clone(),
                        e.method.clone(),
                        e.body.clone(),
                        e.on_behalf_of,
                        e.origin.clone(),
                        e.lends.clone(),
                    ))
                    .collect::<Vec<_>>(),
                broker
                    .take_outside()
                    .into_iter()
                    .map(|o| (o.to, o.from, o.in_reply_to, o.method, o.body))
                    .collect::<Vec<_>>(),
            ),
            (
                vec![(
                    broker.instance_of("shop").unwrap(),
                    None,
                    "shop/view".to_string(),
                    "shop".to_string(),
                    "list".to_string(),
                    vec![7],
                    None,
                    Some("shop".to_string()),
                    None,
                )],
                vec![(
                    "shop/view".to_string(),
                    "shop".to_string(),
                    Some(local),
                    OK.to_string(),
                    vec![7],
                )],
            )
        );
    }

    /// A MODULE'S REQUEST NAMED `last_say` IS DELIVERED TO NOBODY: the
    /// client alone asks a sign-in service its last say. A plugin that
    /// asks another app's plugin by that name is answered the words and
    /// the plugin it named is handed nothing, where the same request by
    /// another name is delivered.
    #[test]
    fn a_modules_request_named_last_say_is_answered_the_words_and_the_plugin_it_names_is_handed_nothing(
    ) {
        let mut broker = Broker::new("alice", "c");
        let (tokens, signer) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("auth-sig", Box::new(signer.clone()));
        broker.pump();
        let before = (broker.counters.refused, signer.seen().len());
        tokens.send_next(request("auth-sig", "last_say", 5));
        tokens.send_next(request("auth-sig", "keys", 6));
        poke(&mut broker, "tokens");
        assert_eq!(
            (
                signer.seen()[before.1..]
                    .iter()
                    .map(|e| e.method.clone())
                    .collect::<Vec<_>>(),
                said(&tokens, 5),
                broker.counters.refused - before.0,
            ),
            (
                vec!["keys".to_string()],
                (
                    ERROR.to_string(),
                    "last_say: only the client asks a sign-in service its last say, and this client does not ask it"
                        .to_string()
                ),
                1,
            )
        );
    }

    /// AND SO IS A NOTIFICATION BY THAT NAME: an app's own view, whose
    /// notifications its plugin is handed, is not handed this one. It is
    /// counted and the log says why; nobody is answered.
    #[test]
    fn a_modules_notification_named_last_say_is_delivered_to_nobody() {
        let mut broker = Broker::new("alice", "c");
        let (view, signer) = (Fake::default(), Fake::default());
        broker.add_plugin("auth-sig", Box::new(signer.clone()));
        broker.pump();
        let before = (broker.counters.refused, signer.seen().len());
        view.send_next(request("auth-sig", "last_say", 0));
        view.send_next(request("auth-sig", "changed", 0));
        broker.add_view("auth-sig", Box::new(view.clone()));
        broker.pump();
        assert_eq!(
            (
                signer.seen()[before.1..]
                    .iter()
                    .map(|e| e.method.clone())
                    .collect::<Vec<_>>(),
                broker
                    .log
                    .iter()
                    .filter(|line| line.contains("refused"))
                    .cloned()
                    .collect::<Vec<_>>(),
                broker.counters.refused - before.0,
            ),
            (
                vec!["changed".to_string()],
                vec![
                    "auth-sig/view: last_say to auth-sig refused: last_say: only the client asks a sign-in service its last say, and this client does not ask it"
                        .to_string()
                ],
                1,
            )
        );
    }

    /// WHO SIGNS is the name of what a client itself asks its host for the
    /// last say. A plugin's host call by the name is answered what a host
    /// without the call answers, in the plugin library's words for it, and
    /// no host is handed it; a notification by the name is answered
    /// nothing. Each is counted.
    #[test]
    fn a_modules_who_signs_is_answered_as_by_a_host_without_it_and_no_host_is_handed_it() {
        let mut broker = Broker::new("alice", "c");
        let tokens = Fake::default();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.pump();
        let before = broker.counters.refused;
        tokens.send_next(host_request("who_signs", 5, vec![7], 0));
        tokens.send_next(host_request("who_signs", 0, vec![7], 0));
        tokens.send_next(host_request("table_get", 7, a_get(), 0));
        let calls = poke(&mut broker, "tokens");
        let (kind, words) = said(&tokens, 5);
        assert_eq!(
            (
                calls
                    .iter()
                    .map(|call| call.method.as_str())
                    .collect::<Vec<_>>(),
                kind,
                psibase_client_plugin::Error::new(words.clone()).is_unknown_method(),
                words,
                broker.counters.refused - before,
            ),
            (
                vec!["table_get"],
                ERROR.to_string(),
                true,
                "no such method: who_signs".to_string(),
                2,
            )
        );
    }

    // ---- a chain of requests that only reads ([`crate::show`]) ----

    use crate::show::OnlyReads;

    /// The two marks, each with the words it refuses in, written out.
    const MARKS: [(OnlyReads, &str); 2] = [
        (
            OnlyReads::Dock,
            "this call may only read: the dock asked for itself, with no press of the person behind it",
        ),
        (
            OnlyReads::Show,
            "this call may only read: it shows a stored action, and nothing is done from it",
        ),
    ];

    /// The host calls a chain is refused under either mark, written out.
    const REFUSED_UNDER_EITHER: [&str; 34] = [
        "submit",
        "submit_with",
        "submit_under",
        "tx_open",
        "tx_callers",
        "tx_add",
        "tx_add_allowed",
        "tx_prove",
        "tx_submit",
        "tx_drop",
        "app_decap",
        "app_sign",
        "app_publish",
        "app_seal",
        "app_open",
        "sealed_run",
        "sealed_run_shared",
        "vault_status",
        "vault_xpub",
        "vault_sign",
        "vault_names",
        "vault_ticket",
        "key_answer",
        "outside",
        "present",
        "ask",
        "background_ask",
        "show",
        "pick_files",
        "file_info",
        "read_file",
        "save_file",
        "write_file",
        "finish_file",
    ];

    /// The three a call that shows a stored action is refused beside, and
    /// the dock's own read is not.
    const REFUSED_UNDER_A_SHOW: [&str; 3] = ["dismiss", "dismiss_to", "wake_at"];

    /// Of all those, the calls the broker reads nothing of: outside a
    /// chain that only reads, each is handed to the host as it came.
    const HANDED_AS_THEY_COME: [&str; 16] = [
        "vault_status",
        "vault_xpub",
        "vault_sign",
        "vault_names",
        "vault_ticket",
        "outside",
        "ask",
        "background_ask",
        "pick_files",
        "file_info",
        "read_file",
        "save_file",
        "write_file",
        "finish_file",
        "dismiss_to",
        "wake_at",
    ];

    /// What a chain is refused under `mark`.
    fn refused_under(mark: OnlyReads) -> Vec<&'static str> {
        let mut names = REFUSED_UNDER_EITHER.to_vec();
        if mark == OnlyReads::Show {
            names.extend(REFUSED_UNDER_A_SHOW);
        }
        names
    }

    /// What a chain that only reads is told for the call `name`.
    fn may_only_read(name: &str, words: &str) -> Option<(String, String)> {
        Some((ERROR.to_string(), format!("host: {name}: {words}")))
    }

    /// The broker, `tokens`' plugin and a second plugin, with TWO requests
    /// of `tokens`' own page open at its plugin.
    struct Marked {
        broker: Broker,
        tokens: Fake,
        symbol: Fake,
        /// The page's first request, which the host marked.
        root: u64,
        /// What the plugin serves for it,
        serving: u64,
        /// and for the page's second request, which nobody marked.
        serving_plain: u64,
    }

    /// `tokens`' own page asked its plugin twice, and the host said with
    /// the FIRST request that its chain only reads.
    fn a_marked_chain(mark: OnlyReads) -> Marked {
        let mut broker = Broker::new("alice", "c");
        let (tokens, symbol) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.pump();
        let root = broker.request_as_reads("tokens/view", "tokens", "send", vec![], mark);
        broker.pump();
        let serving = tokens.last().request;
        broker.request_as("tokens/view", "tokens", "send", vec![]);
        broker.pump();
        let serving_plain = tokens.last().request;
        Marked {
            broker,
            tokens,
            symbol,
            root,
            serving,
            serving_plain,
        }
    }

    /// `module` makes each host call of `names` for the request `serving`,
    /// with nothing in it (a table call: with arguments that read), under
    /// the numbers 100 and on. What the host is handed, and what the
    /// module is answered to each.
    fn each_asked(
        broker: &mut Broker,
        module: &Fake,
        address: &str,
        names: &[&str],
        serving: u64,
    ) -> (Vec<String>, Vec<Option<(String, String)>>) {
        for (at, name) in names.iter().enumerate() {
            let body = match *name {
                "table_get" => a_get(),
                "table_scan" => psio::to_pssz(&args::table_scan {
                    table: "t".to_string(),
                    page: psibase_client_plugin::page::ScanPage::first(1),
                }),
                "table_apply" => psio::to_pssz(&args::table_apply { writes: Vec::new() }),
                _ => Vec::new(),
            };
            module.send_next(host_request(name, 100 + at as u64, body, serving));
        }
        let calls = poke(broker, address);
        let handed = calls.into_iter().map(|call| call.method).collect();
        let answers = (0..names.len())
            .map(|at| heard(module, 100 + at as u64))
            .collect();
        (handed, answers)
    }

    /// Of `names`, those whose answer says that the call may only read.
    fn told_to_only_read<'a>(
        names: &[&'a str],
        answers: &[Option<(String, String)>],
    ) -> Vec<&'a str> {
        names
            .iter()
            .zip(answers)
            .filter(|(_, answer)| {
                answer
                    .as_ref()
                    .map_or(false, |(_, words)| words.contains("may only read"))
            })
            .map(|(name, _)| *name)
            .collect()
    }

    /// Of what the host was handed, the calls of `kept`, in their order.
    fn of<'a>(handed: &'a [String], kept: &[&str]) -> Vec<&'a str> {
        handed
            .iter()
            .map(String::as_str)
            .filter(|method| kept.contains(method))
            .collect()
    }

    /// A CHAIN THAT ONLY READS IS REFUSED EVERY CALL OF THE TABLE, under
    /// each of the two marks: the plugin the page asked is answered to
    /// each, after the call's own name, the mark's words; no host is
    /// handed one; each is counted. A call that shows a stored action is
    /// refused three calls beside the dock's own read's.
    #[test]
    fn a_chain_that_only_reads_is_refused_each_call_of_the_table_in_the_marks_words() {
        for (mark, words) in MARKS {
            let mut at = a_marked_chain(mark);
            let names = refused_under(mark);
            let before = at.broker.counters.refused;
            let (handed, answers) =
                each_asked(&mut at.broker, &at.tokens, "tokens", &names, at.serving);
            assert_eq!(
                (
                    names.len(),
                    handed,
                    answers,
                    at.broker.counters.refused - before
                ),
                (
                    if mark == OnlyReads::Show { 37 } else { 34 },
                    Vec::<String>::new(),
                    names
                        .iter()
                        .map(|name| may_only_read(name, words))
                        .collect::<Vec<_>>(),
                    names.len() as u64,
                ),
                "{mark:?}"
            );
        }
    }

    /// A SECOND PLUGIN IS HELD BY ITS OWN REQUEST'S RECORD, whoever makes
    /// the call: the record took what the first plugin's call was held to
    /// when it was made. The plugin the page asked calls a SECOND plugin in
    /// the marked chain (a call to another plugin is not refused: it
    /// arrives), and that one is refused the same calls in the same words,
    /// with no host handed one.
    #[test]
    fn a_second_plugin_the_marked_chain_reaches_is_refused_as_the_first_is() {
        for (mark, words) in MARKS {
            let mut at = a_marked_chain(mark);
            at.tokens.send_next(Envelope {
                on_behalf_of: Some(at.serving),
                ..request("symbol", "price", 9)
            });
            poke(&mut at.broker, "tokens");
            let asked = at.symbol.last();
            let names = refused_under(mark);
            let (handed, answers) =
                each_asked(&mut at.broker, &at.symbol, "symbol", &names, asked.request);
            assert_eq!(
                (asked.method.as_str(), handed, answers),
                (
                    "price",
                    Vec::<String>::new(),
                    names
                        .iter()
                        .map(|name| may_only_read(name, words))
                        .collect::<Vec<_>>(),
                ),
                "{mark:?}"
            );
        }
    }

    /// THE MARK IS ONE REQUEST'S. The same plugin, serving ANOTHER request
    /// of the same page that nobody marked, makes the same calls while the
    /// marked one is open: none is answered that it may only read, and
    /// those the broker reads nothing of are handed to the host.
    #[test]
    fn the_same_calls_under_a_request_nobody_marked_are_not_refused_for_the_mark() {
        for (mark, _) in MARKS {
            let mut at = a_marked_chain(mark);
            let names = refused_under(mark);
            let (handed, answers) = each_asked(
                &mut at.broker,
                &at.tokens,
                "tokens",
                &names,
                at.serving_plain,
            );
            let plain: Vec<&str> = names
                .iter()
                .copied()
                .filter(|name| HANDED_AS_THEY_COME.contains(name))
                .collect();
            assert_eq!(
                (
                    plain.len(),
                    told_to_only_read(&names, &answers),
                    of(&handed, &HANDED_AS_THEY_COME)
                ),
                (
                    if mark == OnlyReads::Show { 16 } else { 14 },
                    Vec::<&str>::new(),
                    plain
                ),
                "{mark:?}"
            );
        }
    }

    /// WHAT A CHAIN THAT ONLY READS IS NOT REFUSED, under each mark: the
    /// seventeen calls of the plugin library that the table lets through,
    /// written out. A read, a table of the module's own, a pause, whether
    /// sending in the background is switched on, the names of accounts
    /// and which code checks a key are handed to the host; the app's
    /// public keys, the making and the opening of an ask and which stored
    /// action a call shows are the broker's to look at as they are in any
    /// chain, and none is answered that it may only read. Under the
    /// dock's own read that holds for the three calls a show is refused
    /// beside, and two of them are handed to the host as they came.
    #[test]
    fn a_chain_that_only_reads_is_not_refused_what_the_table_lets_through() {
        const HANDED: [&str; 12] = [
            "query",
            "read",
            "read_at",
            "subscribe",
            "table_get",
            "table_scan",
            "table_apply",
            "sleep",
            "background",
            "account_names",
            "account_of",
            "key_checkers",
        ];
        const BY_THE_BROKERS_OWN_RULES: [&str; 5] =
            ["app_pub", "app_xpub", "key_ask", "key_answer_open", "shown"];
        for (mark, _) in MARKS {
            let mut at = a_marked_chain(mark);
            let mut names: Vec<&str> = HANDED
                .iter()
                .chain(&BY_THE_BROKERS_OWN_RULES)
                .copied()
                .collect();
            let mut handed_on = HANDED.to_vec();
            if mark == OnlyReads::Dock {
                names.extend(REFUSED_UNDER_A_SHOW);
                handed_on.extend(["dismiss_to", "wake_at"]);
            }
            let (handed, answers) =
                each_asked(&mut at.broker, &at.tokens, "tokens", &names, at.serving);
            assert_eq!(
                (told_to_only_read(&names, &answers), of(&handed, &handed_on)),
                (Vec::<&str>::new(), handed_on.clone()),
                "{mark:?}"
            );
        }
    }

    /// UNDER THE DOCK'S OWN READ AN APP'S DATA IS NEITHER SEALED NOR
    /// OPENED: both use the person's key, and nobody pressed anything. The
    /// plugin the dock asked makes the two calls for the marked request,
    /// each with a name and bytes that a sealing has: each is refused in
    /// the dock's words, no host is handed one, and each is counted. THE
    /// CONTROL, in the same entry: the same two calls for the request
    /// nobody marked are handed to the host, and the broker says of each
    /// whose data it is, as ever.
    #[test]
    fn under_the_docks_own_read_an_apps_data_is_neither_sealed_nor_opened() {
        let (mark, words) = MARKS[0];
        let mut at = a_marked_chain(mark);
        let before = at.broker.counters.refused;
        for (local, method, serving) in [
            (5, APP_SEAL, at.serving),
            (6, APP_OPEN, at.serving),
            (7, APP_SEAL, at.serving_plain),
            (8, APP_OPEN, at.serving_plain),
        ] {
            at.tokens.send_next(Envelope {
                on_behalf_of: Some(serving),
                ..sealing(local, method, "settings", b"x")
            });
        }
        let calls = poke(&mut at.broker, "tokens");
        let whose: Vec<(String, bool)> = calls
            .iter()
            .filter_map(|call| at.broker.app_seals(call.id).ok())
            .map(|asked| (asked.app, asked.open))
            .collect();
        assert_eq!(
            (
                mark,
                methods(&calls),
                heard(&at.tokens, 5),
                heard(&at.tokens, 6),
                at.broker.counters.refused - before,
                whose,
            ),
            (
                OnlyReads::Dock,
                vec![APP_SEAL, APP_OPEN],
                may_only_read(APP_SEAL, words),
                may_only_read(APP_OPEN, words),
                2,
                vec![("tokens".to_string(), false), ("tokens".to_string(), true)],
            )
        );
    }

    /// EACH HOST CALL OF THE PLUGIN LIBRARY, MADE UNDER EACH MARK, with
    /// the names taken from the library's own type: those that are told
    /// that the call may only read are exactly the ones written out here
    /// as refused under that mark, and no other. (A call that is new to
    /// the library is made here with no edit, and is told so too until
    /// the table lets it through.)
    #[test]
    fn each_host_call_of_the_plugin_library_is_refused_under_a_mark_or_not_as_written() {
        for (mark, _) in MARKS {
            let mut at = a_marked_chain(mark);
            let calls = crate::show::the_librarys_host_calls();
            let names: Vec<&str> = calls.iter().map(String::as_str).collect();
            let (_, answers) = each_asked(&mut at.broker, &at.tokens, "tokens", &names, at.serving);
            let mut told = told_to_only_read(&names, &answers);
            let mut written = refused_under(mark);
            told.sort();
            written.sort();
            assert_eq!(told, written, "{mark:?}");
        }
    }

    /// A HOST CALL BY A NAME THE TABLE DOES NOT HAVE IS REFUSED, under
    /// each mark: the plugin is answered the mark's words after the name,
    /// no host is handed the call, and it is counted. The same call for
    /// the request nobody marked is handed to the host as it came.
    #[test]
    fn a_host_call_by_a_name_the_table_does_not_have_is_refused_under_each_mark() {
        const NAME: &str = "a_call_written_nowhere";
        for (mark, words) in MARKS {
            let mut at = a_marked_chain(mark);
            let before = at.broker.counters.refused;
            at.tokens
                .send_next(host_request(NAME, 5, vec![], at.serving));
            let marked = poke(&mut at.broker, "tokens");
            let counted = at.broker.counters.refused - before;
            at.tokens
                .send_next(host_request(NAME, 6, vec![], at.serving_plain));
            let plain = poke(&mut at.broker, "tokens");
            assert_eq!(
                (
                    methods(&marked),
                    heard(&at.tokens, 5),
                    counted,
                    methods(&plain),
                    heard(&at.tokens, 6)
                ),
                (
                    Vec::<&str>::new(),
                    may_only_read(NAME, words),
                    1,
                    vec![NAME],
                    None
                ),
                "{mark:?}"
            );
        }
    }

    /// WHAT THE PLUGIN LIBRARY'S RUNTIME SAYS OF ITSELF IS LET THROUGH.
    /// In the entry that delivers a marked request the plugin's runtime
    /// says that its state changed (`card_changed`, with no request
    /// named, as the library sends it), and the plugin makes a call the
    /// table refuses. Under each mark the landing page's plugin is told of
    /// the change, as it is in any entry; the other call is refused in the
    /// mark's words, and it alone is counted.
    #[test]
    fn a_changed_state_said_in_a_chain_that_only_reads_is_told_to_the_landing_pages_plugin() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            let home = Fake::default();
            broker.add_plugin("home", Box::new(home.clone()));
            broker.pump();
            let before = broker.counters.refused;
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![by_itself("card_changed", 0), by_itself("outside", 5)],
            );
            let calls = broker.pump();
            let told: Vec<(String, u64)> = home
                .seen()
                .iter()
                .filter(|e| e.method == "card_changed")
                .map(|e| (e.from.clone(), e.request))
                .collect();
            assert_eq!(
                (
                    told,
                    methods(&calls),
                    heard(&tokens, 5),
                    broker.counters.refused - before
                ),
                (
                    vec![("tokens".to_string(), 0)],
                    Vec::<&str>::new(),
                    may_only_read("outside", words),
                    1
                ),
                "{mark:?}"
            );
        }
    }

    /// A NOTIFICATION BY A NAME OF THE TABLE, in a chain that only reads,
    /// reaches no host (nobody waits for an answer to one, and none is
    /// made); it is counted. The same notification for the request nobody
    /// marked is handed to the host.
    #[test]
    fn a_notification_by_a_refused_name_in_a_chain_that_only_reads_reaches_no_host() {
        for (mark, _) in MARKS {
            let mut at = a_marked_chain(mark);
            let before = at.broker.counters.refused;
            at.tokens
                .send_next(host_request("outside", 0, vec![], at.serving));
            let marked = poke(&mut at.broker, "tokens");
            let counted = at.broker.counters.refused - before;
            at.tokens
                .send_next(host_request("outside", 0, vec![], at.serving_plain));
            let plain = poke(&mut at.broker, "tokens");
            assert_eq!(
                (methods(&marked), counted, methods(&plain)),
                (Vec::<&str>::new(), 1, vec!["outside"]),
                "{mark:?}"
            );
        }
    }

    /// AT AN ENTRY THE MARKED REQUEST DID NOT CAUSE, THAT REQUEST OVER, A
    /// PLUGIN IS HELD BY NOTHING. The page lets go of the marked request
    /// while the plugin still serves it. The plugin is then entered for no
    /// request (a notification of the host's) and makes the call the
    /// chain was refused, naming the request that is over, which is
    /// naming none: it is handed on. The mark goes with what the request
    /// caused (its records and their entries); nothing of it is kept for
    /// the plugin itself, and no word of a host ends it.
    #[test]
    fn at_an_entry_its_marked_request_did_not_cause_a_plugin_is_held_by_nothing() {
        for (mark, words) in MARKS {
            let mut at = a_marked_chain(mark);
            at.tokens
                .send_next(host_request("outside", 5, vec![], at.serving));
            let held = poke(&mut at.broker, "tokens");
            at.broker.cancel_as("tokens/view", at.root);
            at.broker.pump();
            at.tokens
                .send_next(host_request("outside", 6, vec![], at.serving));
            let after = poke(&mut at.broker, "tokens");
            assert_eq!(
                (
                    methods(&held),
                    heard(&at.tokens, 5),
                    methods(&after),
                    heard(&at.tokens, 6)
                ),
                (
                    Vec::<&str>::new(),
                    may_only_read("outside", words),
                    vec!["outside"],
                    None
                ),
                "{mark:?}"
            );
        }
    }

    // ---- what a host call is held to ([`Pending::reads`], [`Entry`]) ----

    /// A host call by the name `method` that NAMES NO REQUEST it is made
    /// for: what a task of a module's own sends.
    fn by_itself(method: &str, request: u64) -> Envelope {
        Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            ..Envelope::default()
        }
    }

    /// A broker with `tokens`' plugin and `symbol`'s.
    fn two_plugins() -> (Broker, Fake, Fake) {
        let mut broker = Broker::new("alice", "c");
        let (tokens, symbol) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.pump();
        (broker, tokens, symbol)
    }

    /// `tokens`' own page asks its plugin, and the host says with the
    /// request what `mark` says (none: it says nothing). The plugin sends
    /// `lined` IN THE ENTRY THAT DELIVERS THAT REQUEST. Nothing the plugin
    /// sent is carried yet. The number the plugin serves it under.
    fn enter(
        broker: &mut Broker,
        tokens: &Fake,
        mark: Option<OnlyReads>,
        lined: Vec<Envelope>,
    ) -> u64 {
        for envelope in lined {
            tokens.send_next(envelope);
        }
        match mark {
            Some(mark) => broker.request_as_reads("tokens/view", "tokens", "send", vec![], mark),
            None => broker.request_as("tokens/view", "tokens", "send", vec![]),
        };
        tokens.last().request
    }

    /// A CALL THAT NAMES NO REQUEST IS HELD BY THE REQUEST ITS MODULE IS
    /// ENTERED FOR. In the entry that delivers the marked request the
    /// plugin makes a call of the table and leaves out whom it serves: it
    /// is refused in the mark's words, and no host is handed it. Entered
    /// for a request nobody marked, the same call is handed on.
    #[test]
    fn a_call_that_names_no_request_is_held_by_the_request_its_module_is_entered_for() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![by_itself("outside", 5)],
            );
            let marked = broker.pump();
            enter(&mut broker, &tokens, None, vec![by_itself("outside", 6)]);
            let plain = broker.pump();
            assert_eq!(
                (
                    methods(&marked),
                    heard(&tokens, 5),
                    methods(&plain),
                    heard(&tokens, 6)
                ),
                (
                    Vec::<&str>::new(),
                    may_only_read("outside", words),
                    vec!["outside"],
                    None
                ),
                "{mark:?}"
            );
        }
    }

    /// NAMING A REQUEST THAT IS NOT ITS OWN TO SERVE, OR ONE THAT IS OVER,
    /// IS NAMING NONE. In the entry that delivers the marked request the
    /// plugin names a request ANOTHER plugin serves (open, and nobody
    /// marked it), and then one of its own that it has answered. Both
    /// calls are held by the entry and refused in the mark's words.
    #[test]
    fn a_call_that_names_anothers_request_or_one_that_is_over_is_held_by_its_entry() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, symbol) = two_plugins();
            broker.request_as("symbol/view", "symbol", "price", vec![]);
            let anothers = symbol.last().request;
            let over = enter(&mut broker, &tokens, None, vec![]);
            tokens.send_next(Envelope {
                in_reply_to: Some(over),
                method: "ok".into(),
                ..Envelope::default()
            });
            poke(&mut broker, "tokens");
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![
                    host_request("outside", 5, vec![], anothers),
                    host_request("outside", 6, vec![], over),
                ],
            );
            let handed = broker.pump();
            assert_eq!(
                (methods(&handed), heard(&tokens, 5), heard(&tokens, 6)),
                (
                    Vec::<&str>::new(),
                    may_only_read("outside", words),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// THE REQUEST A MODULE NAMES WINS WHERE IT IS AN OPEN REQUEST OF ITS
    /// OWN: a module serves several requests at once and works for one
    /// while it is entered for another (the plugin library runs every task
    /// that can run, at every entry). Entered for the marked request, the
    /// plugin names the OTHER request of its page, which nobody marked:
    /// the call is held by that one and handed on. Entered for that other
    /// request, it names the marked one: refused in the mark's words.
    #[test]
    fn a_call_that_names_another_open_request_of_its_own_is_held_by_that_one() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            let plain = enter(&mut broker, &tokens, None, vec![]);
            let marked = enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![host_request("outside", 5, vec![], plain)],
            );
            let names_the_plain = broker.pump();
            enter(
                &mut broker,
                &tokens,
                None,
                vec![host_request("outside", 6, vec![], marked)],
            );
            let names_the_marked = broker.pump();
            assert_eq!(
                (
                    methods(&names_the_plain),
                    heard(&tokens, 5),
                    methods(&names_the_marked),
                    heard(&tokens, 6)
                ),
                (
                    vec!["outside"],
                    None,
                    Vec::<&str>::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// THE ONE ANSWER TO A CALL IS AN ENTRY MADE FOR WHAT THE CALL IS HELD
    /// BY. In the entry that delivers the marked request the plugin asks
    /// for a pause and names no request (a task of its own). The host
    /// answers, and at that answer the plugin makes a call of the table,
    /// again naming none: refused in the mark's words.
    #[test]
    fn what_a_module_sends_at_the_one_answer_to_a_call_is_held_by_what_the_call_is_held_by() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![by_itself("sleep", 4)],
            );
            let asked = broker.pump();
            tokens.send_next(by_itself("outside", 5));
            broker.host_reply(asked.first().map_or(0, |call| call.id), OK, vec![]);
            let handed = broker.pump();
            assert_eq!(
                (methods(&asked), methods(&handed), heard(&tokens, 5)),
                (
                    vec!["sleep"],
                    Vec::<&str>::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// AN ITEM OF A STREAM IS AN ENTRY MADE FOR NO REQUEST. The plugin
    /// subscribes in the entry that delivers the marked request, naming no
    /// request. At an item of that subscription, the marked request still
    /// open, it makes a call of the table and names none: the call is held
    /// by no request and handed on, as what a module's own loop does at an
    /// item is.
    #[test]
    fn what_a_module_sends_at_an_item_of_a_stream_is_held_by_no_request() {
        for (mark, _) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![by_itself("subscribe", 4)],
            );
            let asked = broker.pump();
            tokens.send_next(by_itself("outside", 5));
            broker.host_reply(asked.first().map_or(0, |call| call.id), NEXT, vec![]);
            let handed = broker.pump();
            assert_eq!(
                (methods(&asked), methods(&handed), heard(&tokens, 5)),
                (vec!["subscribe"], vec!["outside"], None),
                "{mark:?}"
            );
        }
    }

    /// THE REFUSAL OF A CALL IS SUCH AN ENTRY TOO: a module does not step
    /// out of its chain by a call it knows is refused. In the entry that
    /// delivers the marked request the plugin addresses the vault, which
    /// no module may, and names no request. At that refusal it makes a
    /// call of the table, naming none: refused in the mark's words.
    #[test]
    fn what_a_module_sends_at_the_refusal_of_a_call_is_held_by_what_the_call_is_held_by() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![Envelope {
                    to: VAULT.into(),
                    ..by_itself("sign", 4)
                }],
            );
            // (Sent at the plugin's next entry: the refusal's.)
            tokens.send_next(by_itself("outside", 5));
            let handed = broker.pump();
            assert_eq!(
                (
                    heard(&tokens, 4).map(|(method, _)| method),
                    methods(&handed),
                    heard(&tokens, 5)
                ),
                (
                    Some(ERROR.to_string()),
                    Vec::<&str>::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// A MODULE THAT ANSWERS FIRST IS HELD FOR THE REST OF THE ENTRY. A
    /// module built on the plugin library runs a task of its own after the
    /// reply, in the same entry, so the marked request is over when what
    /// that task sent is routed. The call of the table it makes there,
    /// naming no request, is refused in the mark's words all the same.
    #[test]
    fn what_a_module_sends_after_its_answer_in_the_same_entry_is_held_as_before_it() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            tokens.0.borrow_mut().answers_first = true;
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![by_itself("outside", 5)],
            );
            let handed = broker.pump();
            assert_eq!(
                (methods(&handed), heard(&tokens, 5)),
                (Vec::<&str>::new(), may_only_read("outside", words)),
                "{mark:?}"
            );
        }
    }

    /// `tokens`' page asks its plugin, and the host says with the request
    /// what `mark` says (none: nothing). The plugin ANSWERS ITS PAGE FIRST
    /// and then, in the same entry, sends `first`, naming no request (a
    /// task of its own, which the plugin library runs after the reply).
    /// The host is handed `first` and answers it, or the broker refuses
    /// it: at that entry, the page's request over, the plugin makes the
    /// host call `then`, naming none. What the host is handed at that
    /// entry, what the plugin is told of `then`, and how many requests
    /// are open at the end.
    fn acts_once_its_request_is_over(
        mark: Option<OnlyReads>,
        first: Envelope,
        then: &str,
    ) -> (Vec<String>, Option<(String, String)>, usize) {
        let (mut broker, tokens, _symbol) = two_plugins();
        tokens.0.borrow_mut().answers_first = true;
        let asked = first.method.clone();
        enter(&mut broker, &tokens, mark, vec![first]);
        // (Sent at the plugin's next entry: the answer's, or the refusal's.)
        tokens.send_next(by_itself(then, 5));
        let mut handed = broker.pump();
        if let Some(call) = handed.iter().find(|call| call.method == asked) {
            broker.host_reply(call.id, OK, vec![]);
            handed = broker.pump();
        }
        let handed = handed.into_iter().map(|call| call.method).collect();
        (handed, heard(&tokens, 5), broker.open_requests())
    }

    /// WHAT A READ STARTED STAYS A READ ONCE THE VIEW'S REQUEST IS OVER: A
    /// TASK THAT ONLY PAUSES AND ASKS, AT THE ANSWER TO ITS PAUSE. The
    /// plugin answers its page and then asks for a pause; the host
    /// answers the pause when the page's request and its record are gone.
    /// The call of the table the plugin makes at that answer is refused in
    /// the mark's words: the pause's own record says what it is held to,
    /// and nothing is looked up from a request above it. THE CONTROL:
    /// started under a request nobody marked, the same task is held by
    /// nothing and its call is handed on.
    #[test]
    fn a_task_a_read_started_is_held_at_an_answer_that_comes_once_its_request_is_over() {
        for (mark, words) in MARKS {
            let acts = |mark| acts_once_its_request_is_over(mark, by_itself("sleep", 4), "outside");
            assert_eq!(
                (acts(Some(mark)), acts(None)),
                (
                    (Vec::new(), may_only_read("outside", words), 0),
                    (vec!["outside".to_string()], None, 1)
                ),
                "{mark:?}"
            );
        }
    }

    /// THE SAME UNDER A CALL THAT SHOWS, BY A CALL ONLY A SHOW IS REFUSED:
    /// a wake. What is carried is the mark itself, so the task a show
    /// started is refused a wake in the show's words; the one the dock's
    /// own read started is not (that mark lets a wake through), and
    /// neither is one started under a request nobody marked.
    #[test]
    fn a_task_a_show_started_is_refused_a_wake_once_its_request_is_over() {
        let wakes = |mark| acts_once_its_request_is_over(mark, by_itself("sleep", 4), "wake_at");
        let handed_on = (vec!["wake_at".to_string()], None, 1);
        assert_eq!(
            (
                wakes(Some(OnlyReads::Show)),
                wakes(Some(OnlyReads::Dock)),
                wakes(None)
            ),
            (
                (Vec::new(), may_only_read("wake_at", MARKS[1].1), 0),
                handed_on.clone(),
                handed_on
            )
        );
    }

    /// AND AT THE REFUSAL OF A CALL, as at its one answer. The plugin
    /// answers its page and then addresses the vault, which no module may.
    /// At that refusal, the page's request over, it makes a call of the
    /// table, naming none: refused in the mark's words, for the refusal's
    /// entry carries what the refused call was held to. THE CONTROL: under
    /// a request nobody marked the call is handed on.
    #[test]
    fn a_task_a_read_started_is_held_at_a_refusal_that_comes_once_its_request_is_over() {
        for (mark, words) in MARKS {
            let acts = |mark| {
                let to_the_vault = Envelope {
                    to: VAULT.into(),
                    ..by_itself("sign", 4)
                };
                acts_once_its_request_is_over(mark, to_the_vault, "outside")
            };
            assert_eq!(
                (acts(Some(mark)), acts(None)),
                (
                    (Vec::new(), may_only_read("outside", words), 0),
                    (vec!["outside".to_string()], None, 1)
                ),
                "{mark:?}"
            );
        }
    }

    /// A NOTIFICATION IS AN ENTRY MADE FOR NO REQUEST, whatever its sender
    /// was entered for. In the entry that delivers the marked request the
    /// plugin sends ITSELF a notification; at that notification it makes a
    /// call of the table, naming none: held by no request, and handed on.
    /// (The rule guards what the marked request causes while the plugin is
    /// entered for it; at another entry the plugin is by itself.)
    #[test]
    fn what_a_module_sends_at_a_notification_is_held_by_no_request() {
        for (mark, _) in MARKS {
            let (mut broker, tokens, _symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![Envelope {
                    to: "tokens".into(),
                    method: "later".into(),
                    ..Envelope::default()
                }],
            );
            // (Sent at the plugin's next entry: that notification's.)
            tokens.send_next(by_itself("outside", 5));
            let handed = broker.pump();
            assert_eq!(
                (methods(&handed), heard(&tokens, 5)),
                (vec!["outside"], None),
                "{mark:?}"
            );
        }
    }

    /// A PLUGIN ASKED BY A CALL THAT NAMES NO REQUEST, in the entry that
    /// delivers the marked request, IS IN THE MARKED CHAIN. `tokens` asks
    /// `symbol` and leaves out whom it serves. `symbol` makes a call of
    /// the table in the entry that delivers that request, naming none,
    /// and one more later, naming the request it serves as a module built
    /// on the plugin library does: both are refused in the mark's words.
    #[test]
    fn a_plugin_asked_without_a_named_request_in_a_marked_entry_is_in_that_chain() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, symbol) = two_plugins();
            enter(
                &mut broker,
                &tokens,
                Some(mark),
                vec![request("symbol", "price", 2)],
            );
            symbol.send_next(by_itself("outside", 5));
            let in_its_entry = broker.pump();
            let asked = symbol
                .seen()
                .iter()
                .find(|e| e.method == "price")
                .map_or(0, |e| e.request);
            let (later, answers) = each_asked(&mut broker, &symbol, "symbol", &["outside"], asked);
            assert_eq!(
                (methods(&in_its_entry), heard(&symbol, 5), later, answers),
                (
                    Vec::<&str>::new(),
                    may_only_read("outside", words),
                    Vec::<String>::new(),
                    vec![may_only_read("outside", words)]
                ),
                "{mark:?}"
            );
        }
    }

    /// `symbol` has its own view presented for a decision. Then, in the
    /// entry that delivers the marked request, `tokens` asks `symbol` and
    /// names no request, and `symbol` says that the person has to decide
    /// first: the request waits for the decision. Before that is carried,
    /// `at_held` is lined up for `tokens`, which is told `held`.
    fn waits_for_a_decision(mark: OnlyReads, at_held: Vec<Envelope>) -> (Broker, Fake, Fake) {
        let (mut broker, tokens, symbol) = two_plugins();
        symbol.send_next(Envelope {
            body: psio::to_pssz(&("request".to_string(), "r7".to_string())),
            ..by_itself("present", 1)
        });
        poke(&mut broker, "symbol");
        enter(
            &mut broker,
            &tokens,
            Some(mark),
            vec![request("symbol", "price", 2)],
        );
        broker.pump();
        for envelope in at_held {
            tokens.send_next(envelope);
        }
        symbol.send_next(refusal(
            "needs-user: symbol r7: decide in Symbol",
            symbol.last().request,
        ));
        (broker, tokens, symbol)
    }

    /// `held` IS AN ENTRY MADE FOR WHAT THE CALL IS HELD BY, as the one
    /// answer is. The plugin is told that the request it made in the
    /// marked entry waits for a decision; at that word it makes a call of
    /// the table, naming none: refused in the mark's words.
    #[test]
    fn what_a_module_sends_when_it_is_told_held_is_held_by_what_its_call_is_held_by() {
        for (mark, words) in MARKS {
            let (mut broker, tokens, _symbol) =
                waits_for_a_decision(mark, vec![by_itself("outside", 5)]);
            let handed = poke(&mut broker, "symbol");
            assert_eq!(
                (about(&tokens, 2), methods(&handed), heard(&tokens, 5)),
                (
                    vec!["held".to_string()],
                    Vec::<&str>::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// A REQUEST DELIVERED ONCE MORE IS DELIVERED IN AN ENTRY MADE FOR IT,
    /// as the first time. The decision is made and `symbol` is asked
    /// again; in that entry it makes a call of the table, naming none:
    /// refused in the mark's words.
    #[test]
    fn what_a_module_sends_when_it_is_asked_once_more_is_held_as_at_the_first_asking() {
        for (mark, words) in MARKS {
            let (mut broker, _tokens, symbol) = waits_for_a_decision(mark, vec![]);
            poke(&mut broker, "symbol");
            symbol.send_next(by_itself("outside", 6));
            broker.end_presentation("symbol", "r7");
            let handed = broker.pump();
            let asked = symbol.seen().iter().filter(|e| e.method == "price").count();
            assert_eq!(
                (asked, methods(&handed), heard(&symbol, 6)),
                (2, Vec::<&str>::new(), may_only_read("outside", words)),
                "{mark:?}"
            );
        }
    }

    /// In the entry that delivers the marked request, `tokens` asks
    /// `notes`, whose plugin is not here, and names no request: the host
    /// adds plugins in its own time, was asked for it, and the call waits.
    fn waits_for_a_plugin(mark: OnlyReads) -> (Broker, Fake) {
        let mut broker = Broker::new("alice", "c");
        let tokens = Fake::default();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.set_host_loads_plugins(true);
        broker.pump();
        enter(
            &mut broker,
            &tokens,
            Some(mark),
            vec![request("notes", "open", 2)],
        );
        broker.pump();
        (broker, tokens)
    }

    /// A CALL THAT WAITS FOR A PLUGIN THE HOST ADDS KEEPS WHAT IT IS HELD
    /// BY. The host adds the plugin, the call is carried, and the plugin
    /// it reaches is in the marked chain: the call of the table it makes
    /// in the entry that delivers the request is refused in the mark's
    /// words.
    #[test]
    fn a_call_that_waited_for_a_plugin_is_held_by_what_it_was_sent_in() {
        for (mark, words) in MARKS {
            let (mut broker, _tokens) = waits_for_a_plugin(mark);
            let notes = Fake::default();
            broker.add_plugin("notes", Box::new(notes.clone()));
            notes.send_next(by_itself("outside", 5));
            broker.plugin_loaded("notes", true);
            let handed = broker.pump();
            assert_eq!(
                (methods(&handed), heard(&notes, 5)),
                (Vec::<&str>::new(), may_only_read("outside", words)),
                "{mark:?}"
            );
        }
    }

    /// AND ITS REFUSAL IS AN ENTRY MADE FOR THE SAME. The host says the
    /// app has no plugin here: the call is refused, and at that refusal
    /// the plugin makes a call of the table, naming none: refused in the
    /// mark's words.
    #[test]
    fn the_refusal_of_a_call_that_waited_for_a_plugin_is_held_by_what_the_call_was_sent_in() {
        for (mark, words) in MARKS {
            let (mut broker, tokens) = waits_for_a_plugin(mark);
            tokens.send_next(by_itself("outside", 5));
            broker.plugin_loaded("notes", false);
            let handed = broker.pump();
            assert_eq!(
                (
                    heard(&tokens, 2).map(|(method, _)| method),
                    methods(&handed),
                    heard(&tokens, 5)
                ),
                (
                    Some(ERROR.to_string()),
                    Vec::<&str>::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// At one entry of a plugin: the message that entered it, what the host
    /// is handed of what the plugin sent there, and what the plugin is told
    /// of the call it made there.
    type AtAnEntry = (String, Vec<String>, Option<(String, String)>);

    /// The host adds `notes`' plugin BECAUSE A CALL OF THE MARKED CHAIN
    /// ADDRESSED IT ([`waits_for_a_plugin`]). The plugin makes the same
    /// call of the table twice, naming no request: AT ITS FIRST MESSAGE
    /// (numbered 5), which is carried before the host says that the plugin
    /// is there, and IN THE ENTRY THAT DELIVERS THE REQUEST THAT STARTED IT
    /// (numbered 6). What came of each, in that order.
    fn started_for_a_read(mark: OnlyReads) -> (AtAnEntry, AtAnEntry) {
        let (mut broker, _tokens) = waits_for_a_plugin(mark);
        let notes = Fake::default();
        let names = |calls: Vec<HostCall>| -> Vec<String> {
            calls.into_iter().map(|call| call.method).collect()
        };
        // (Sent at the plugin's first entry: its first message's.)
        notes.send_next(by_itself("outside", 5));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let entered_by = notes.last().method;
        let at_the_first_message = (entered_by, names(broker.pump()), heard(&notes, 5));
        // (Sent at the plugin's next entry: the one that delivers the request.)
        let before = notes.seen().len();
        notes.send_next(by_itself("outside", 6));
        broker.plugin_loaded("notes", true);
        let handed = names(broker.pump());
        let entered_by = notes
            .seen()
            .get(before)
            .map_or(String::new(), |entered| entered.method.clone());
        (at_the_first_message, (entered_by, handed, heard(&notes, 6)))
    }

    /// THE FIRST MESSAGE OF A PLUGIN THAT IS STARTED IS AN ENTRY MADE FOR NO
    /// REQUEST, WHATEVER CAUSED THE START. A call of the marked chain
    /// addressed a plugin that was not here, and the host added it for
    /// that. The call of the table the plugin makes at its first message,
    /// naming no request, is held by nothing: the host is handed it.
    #[test]
    fn at_its_first_message_a_plugin_that_a_read_started_is_held_by_nothing() {
        for (mark, _) in MARKS {
            assert_eq!(
                started_for_a_read(mark).0,
                (LOGIN.to_string(), vec!["outside".to_string()], None),
                "{mark:?}"
            );
        }
    }

    /// AND IN THE ENTRY OF THE REQUEST THAT STARTED IT THE SAME CALL IS
    /// REFUSED in the mark's words, and no host is handed it: that entry
    /// carries what the request is held to, as for a plugin that was here
    /// already.
    #[test]
    fn in_the_entry_of_the_request_that_started_it_a_plugin_is_held_as_that_request_is() {
        for (mark, words) in MARKS {
            assert_eq!(
                started_for_a_read(mark).1,
                (
                    "open".to_string(),
                    Vec::new(),
                    may_only_read("outside", words)
                ),
                "{mark:?}"
            );
        }
    }

    /// WHO SENDS IS A NUMBER, made from the name the broker is started
    /// with and by nothing after. A name that is an account's has one, a
    /// hashed one too, and its transaction is handed out; text that is no
    /// account's has none, and nothing is handed out to be signed for it.
    #[test]
    fn the_users_number_is_made_where_the_broker_starts_and_nothing_is_signed_for_a_name_without_one(
    ) {
        for user in ["alice", "tkbznonku"] {
            let mut broker = Broker::new(user, "c");
            assert_eq!(broker.user_number(), Some(account(user)));
            let (_view, _tokens, calls) = a_send(&mut broker);
            assert_eq!(methods(&calls), [SUBMIT], "{user}");
        }
        for user in ["Alice", "alice/view", "alice bob"] {
            let mut broker = Broker::new(user, "c");
            assert_eq!(broker.user_number(), None, "{user}");
            let (_view, tokens, calls) = a_send(&mut broker);
            assert!(calls.is_empty(), "{user}");
            assert_eq!(
                said(&tokens, 4),
                (
                    ERROR.to_string(),
                    format!("{user:?} is not an account's name: nothing is signed for it")
                )
            );
        }
        // Nobody signed in has no number either, and is told to sign in.
        let mut broker = Broker::new("", "c");
        assert_eq!(broker.user_number(), None);
        let (_view, tokens, calls) = a_send(&mut broker);
        assert!(calls.is_empty());
        assert_eq!(said(&tokens, 4).1, "not-signed-in: sign in first");
    }

    /// THE FUEL APP'S NUMBER IS MADE WHERE THE HOST NAMES IT: text that is
    /// no account's has none, so it names nobody, the log says so, and a
    /// transaction goes out with nobody asked for fuel. A name that is an
    /// account's is kept.
    #[test]
    fn a_fuel_app_named_by_text_that_is_no_accounts_is_nobody_and_the_log_says_so() {
        let said_so = |broker: &Broker| {
            broker
                .log
                .iter()
                .filter(|line| line.contains("is not an account's name, so no app keeps it up"))
                .count()
        };
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("Meter/view");
        assert_eq!((broker.fuel_app(), said_so(&broker)), (None, 1));
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [SUBMIT]);
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("meter");
        assert_eq!((broker.fuel_app(), said_so(&broker)), (Some("meter"), 0));
    }

    #[test]
    fn the_front_joins_another_apps_transaction_with_its_fronted_services_action_and_it_is_the_front_that_joined(
    ) {
        for (how, own_too) in [
            (Allowed::Once as u8, false),
            (Allowed::Standing as u8, true),
        ] {
            let mut broker = Broker::new("alice", "c");
            let (view, store, accounts) = (Fake::default(), Fake::default(), Fake::default());
            broker.add_plugin("app-store", Box::new(store.clone()));
            broker.add_plugin("accounts", Box::new(accounts.clone()));
            view.send_next(request("app-store", "publish", 1));
            broker.add_view("app-store", Box::new(view));
            broker.pump();
            let at_store = store.last().request;
            store.send_next(host_request("tx_open", 1, vec![], at_store));
            poke(&mut broker, "app-store");
            let handle: u64 = psio::from_pssz(&answer_to(&store, 1).body).unwrap();
            store.send_next(host_request(
                "tx_add",
                2,
                psio::to_pssz(&(handle, action("publish"))),
                at_store,
            ));
            store.send_next(Envelope {
                on_behalf_of: Some(at_store),
                ..request("accounts", "set_code", 3)
            });
            poke(&mut broker, "app-store");
            let at_accounts = accounts.last().request;
            // accounts' plugin: setcode's action with its word; and (second round) one of its own, allowed once.
            accounts.send_next(host_request(
                "tx_add_allowed",
                5,
                psio::to_pssz(&(handle, for_service("setcode", "setCode"), how)),
                at_accounts,
            ));
            if own_too {
                accounts.send_next(host_request(
                    "tx_add_allowed",
                    6,
                    psio::to_pssz(&(handle, action("newAccount"), 1u8)),
                    at_accounts,
                ));
            }
            poke(&mut broker, "accounts");
            assert_eq!(answer_to(&accounts, 5).method, "ok");
            store.send_next(host_request(
                "tx_submit",
                9,
                psio::to_pssz(&(handle,)),
                at_store,
            ));
            let call = poke(&mut broker, "app-store")
                .into_iter()
                .find(|call| call.method == SUBMIT)
                .expect("handed to the driver");
            let submit = submit_in(&call.body);
            let mut expected = by_name([("app-store", "publish"), ("setcode", "setCode")]);
            if own_too {
                expected.extend(by_name([("accounts", "newAccount")]));
            }
            assert_eq!(services(&submit), expected);
            assert!(!call.confirm, "accounts' plugin said the user allowed it");
            assert_eq!(
                call.joined,
                [Joined {
                    service: account("accounts"),
                    how
                }],
                "who joined is the front, once, whichever of the two services the action is of"
            );
        }
    }

    #[test]
    fn a_transaction_the_user_is_asked_about_is_refused_when_it_holds_an_account_control_services_action(
    ) {
        // app-store's own view asked its plugin, which asked accounts' plugin. Accounts' plugin adds the
        // action of the service it fronts to app-store's transaction PLAINLY, without the word that the
        // user allowed it: the transaction is one the user is asked about, and an account-control
        // service's action is approved in a page of its owning app, never on a confirmation. It is
        // refused where it leaves: the opener is answered, it is counted, and no host is handed it.
        // THE SECOND ROUND is the same transaction with evidence attached: it is refused as a
        // transaction with evidence is, in that rule's own sentence, which stands first.
        const NOT_ON_A_CONFIRMATION: &str =
            "an action of setcode is never signed on a confirmation: it is approved in a page of accounts";
        const EVIDENCE: &str =
            "a transaction with evidence is one app's own: it is not confirmed and not under a permission";
        let mut broker = Broker::new("alice", "c");
        let (view, store, accounts) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("app-store", Box::new(store.clone()));
        broker.add_plugin("accounts", Box::new(accounts.clone()));
        broker.set_allowed_verifiers("app-store", vec![account("app-store")]);
        view.send_next(request("app-store", "publish", 1));
        broker.add_view("app-store", Box::new(view));
        broker.pump();
        let at_store = store.last().request;
        store.send_next(Envelope {
            on_behalf_of: Some(at_store),
            ..request("accounts", "set_code", 2)
        });
        poke(&mut broker, "app-store");
        let at_accounts = accounts.last().request;
        for (local, evidence, words) in
            [(10u64, false, NOT_ON_A_CONFIRMATION), (20, true, EVIDENCE)]
        {
            store.send_next(host_request("tx_open", local, vec![], at_store));
            poke(&mut broker, "app-store");
            let handle: u64 = psio::from_pssz(&answer_to(&store, local).body).unwrap();
            store.send_next(host_request(
                "tx_add",
                local + 1,
                psio::to_pssz(&(handle, action("publish"))),
                at_store,
            ));
            if evidence {
                store.send_next(host_request(
                    "tx_prove",
                    local + 2,
                    prove(handle, vec![piece("app-store", 8, 1)]),
                    at_store,
                ));
            }
            poke(&mut broker, "app-store");
            accounts.send_next(host_request(
                "tx_add",
                local + 3,
                psio::to_pssz(&(handle, for_service("setcode", "setCode"))),
                at_accounts,
            ));
            poke(&mut broker, "accounts");
            let before = broker.counters.refused;
            store.send_next(host_request(
                "tx_submit",
                local + 4,
                psio::to_pssz(&(handle,)),
                at_store,
            ));
            let calls = poke(&mut broker, "app-store");
            assert!(
                calls.iter().all(|call| call.method != SUBMIT),
                "no host is handed it"
            );
            assert_eq!(
                said(&store, local + 4),
                (ERROR.to_string(), words.to_string())
            );
            assert_eq!(broker.counters.refused - before, 1, "{words}");
        }
    }

    #[test]
    fn the_word_is_about_the_callers_own_service_and_nobody_says_it_for_another() {
        // A third plugin that symbol also asked says the word, naming the wallet's method: what it added is
        // ITS OWN service's action, and the wallet's (added without the word) is still asked about.
        let mut p = purchase();
        let shop = Fake::default();
        p.broker.add_plugin("shop", Box::new(shop.clone()));
        p.symbol.send_next(Envelope {
            on_behalf_of: Some(p.at_symbol),
            ..request("shop", "help", 4)
        });
        poke(&mut p.broker, "symbol");
        let at_shop = shop.last().request;
        shop.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 1),
            at_shop,
        ));
        poke(&mut p.broker, "shop");
        assert_eq!(answer_to(&shop, 5).method, "ok");
        p.tokens.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(
            services(&submit),
            by_name([
                ("symbol", "create"),
                ("shop", "credit"),
                ("tokens", "credit")
            ]),
            "shop's action is shop's, whatever it is called"
        );
        assert!(
            call.confirm && call.joined.is_empty(),
            "the wallet's action has no word of the wallet's"
        );
        // With the wallet's own word too, each service is named once, by its own plugin's word.
        let mut p = purchase();
        let shop = Fake::default();
        p.broker.add_plugin("shop", Box::new(shop.clone()));
        p.symbol.send_next(Envelope {
            on_behalf_of: Some(p.at_symbol),
            ..request("shop", "help", 4)
        });
        poke(&mut p.broker, "symbol");
        let at_shop = shop.last().request;
        shop.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "ship", 1),
            at_shop,
        ));
        poke(&mut p.broker, "shop");
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            6,
            allowed(p.handle, "credit", 1),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            7,
            allowed(p.handle, "credit", 2),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        let call = handed_on(&mut p, 9);
        assert!(!call.confirm);
        assert_eq!(
            call.joined,
            [
                Joined {
                    service: account("shop"),
                    how: Allowed::Once as u8
                },
                Joined {
                    service: account("tokens"),
                    how: Allowed::Standing as u8
                }
            ],
            "a service allowed both ways is said to be standing: the stricter check"
        );
    }

    #[test]
    fn the_word_is_refused_from_the_opener_from_a_plugin_not_asked_and_in_a_form_not_known() {
        let mut p = purchase();
        // The opener: its own actions need no word.
        p.symbol.send_next(host_request(
            "tx_add_allowed",
            4,
            allowed(p.handle, "create", 1),
            p.at_symbol,
        ));
        poke(&mut p.broker, "symbol");
        assert!(psio::from_pssz::<String>(&answer_to(&p.symbol, 4).body)
            .unwrap()
            .contains("adds its own actions plainly"));
        // A way this client does not know (a later value): refused, not taken for one it knows.
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 3),
            p.at_tokens,
        ));
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            6,
            allowed(p.handle, "credit", 0),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        for local in [5, 6] {
            assert!(psio::from_pssz::<String>(&answer_to(&p.tokens, local).body)
                .unwrap()
                .contains("is not a way the user allows"));
        }
        // A plugin that guessed the handle, serving nothing of the opener's.
        let (evil, evil_view) = (Fake::default(), Fake::default());
        p.broker.add_plugin("evil", Box::new(evil.clone()));
        evil_view.send_next(request("evil", "go", 1));
        p.broker.add_view("evil", Box::new(evil_view.clone()));
        p.broker.pump();
        let serving = evil.last().request;
        evil.send_next(host_request(
            "tx_add_allowed",
            4,
            allowed(p.handle, "drain", 1),
            serving,
        ));
        evil.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "drain", 1),
            p.at_tokens,
        ));
        poke(&mut p.broker, "evil");
        for local in [4, 5] {
            assert!(psio::from_pssz::<String>(&answer_to(&evil, local).body)
                .unwrap()
                .contains("not yours to add to"));
        }
        // Nothing of all that is in the transaction.
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(submit.actions.len(), 1);
        assert!(!call.confirm && call.joined.is_empty());
    }

    #[test]
    fn a_shared_transaction_another_apps_view_started_is_asked_about_whatever_was_said() {
        // shop's view asks shop's plugin, which asks symbol; symbol opens the transaction; tokens adds with the word.
        let mut broker = Broker::new("alice", "c");
        let (view, symbol, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        let shop = Fake::default();
        broker.add_plugin("shop", Box::new(shop.clone()));
        view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        let at_shop = shop.last().request;
        shop.send_next(Envelope {
            on_behalf_of: Some(at_shop),
            ..request("symbol", "buy", 2)
        });
        poke(&mut broker, "shop");
        let at_symbol = symbol.last().request;
        symbol.send_next(host_request("tx_open", 1, vec![], at_symbol));
        poke(&mut broker, "symbol");
        let handle: u64 = psio::from_pssz(&answer_to(&symbol, 1).body).unwrap();
        symbol.send_next(host_request(
            "tx_add",
            2,
            psio::to_pssz(&(handle, action("create"))),
            at_symbol,
        ));
        symbol.send_next(Envelope {
            on_behalf_of: Some(at_symbol),
            ..request("tokens", "pay_into", 3)
        });
        poke(&mut broker, "symbol");
        let at_tokens = tokens.last().request;
        tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(handle, "credit", 1),
            at_tokens,
        ));
        poke(&mut broker, "tokens");
        symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(handle,)),
            at_symbol,
        ));
        let calls = poke(&mut broker, "symbol");
        let call = calls.iter().find(|call| call.method == SUBMIT).unwrap();
        assert_eq!(
            (call.app.as_str(), call.origin.as_str()),
            ("symbol", "shop")
        );
        assert!(call.confirm && call.joined.is_empty());
    }

    #[test]
    fn attached_evidence_and_another_apps_allowed_action_share_a_transaction() {
        // The bridge's receive: relay's proof for relay's own verifier, and an action relay's plugin allowed.
        let mut broker = Broker::new("alice", "c");
        let c = a_carry(&mut broker);
        c.relay.send_next(host_request(
            "tx_prove",
            5,
            prove(c.handle, vec![piece("verify-rly", 32, 10)]),
            c.at_relay,
        ));
        c.relay.send_next(host_request(
            "tx_add_allowed",
            6,
            allowed(c.handle, "deliver", 1),
            c.at_relay,
        ));
        poke(&mut broker, "relay");
        assert_eq!(
            (said(&c.relay, 5).0, said(&c.relay, 6).0),
            (OK.to_string(), OK.to_string())
        );
        c.bridge.send_next(host_request(
            "tx_submit",
            7,
            psio::to_pssz(&(c.handle,)),
            c.at_bridge,
        ));
        let calls = poke(&mut broker, "bridge");
        let call = calls
            .iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver");
        let submit = submit_in(&call.body);
        assert!(!call.confirm);
        assert_eq!(
            call.joined,
            [Joined {
                service: account("relay"),
                how: Allowed::Once as u8
            }]
        );
        assert_eq!(submit.evidence.map(|e| e.len()), Some(1));
        assert_eq!(
            submit.evidence_by,
            Some(vec![account("relay")]),
            "whose the piece is is still said, and still checked against relay's list"
        );
    }

    #[test]
    fn fuel_leads_a_transaction_of_allowed_actions_and_is_not_among_them() {
        let mut p = purchase();
        let vserver = Fake::default();
        p.broker.add_plugin("vserver", Box::new(vserver.clone()));
        p.broker.set_fuel_app("vserver");
        p.tokens.send_next(host_request(
            "tx_add_allowed",
            5,
            allowed(p.handle, "credit", 1),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        assert!(
            poke(&mut p.broker, "symbol")
                .iter()
                .all(|call| call.method != SUBMIT),
            "the fuel app's plugin is asked first"
        );
        let top_up = vserver
            .seen()
            .into_iter()
            .find(|e| e.method == TOP_UP)
            .expect("asked to top up");
        let fuel_tx = asked_into(&mut p.broker, &vserver, "vserver", 2, top_up.request)
            .unwrap()
            .expect("the broker's own transaction for fuel");
        // The broker's own transaction takes no word.
        vserver.send_next(host_request(
            "tx_add_allowed",
            3,
            allowed(fuel_tx, "refresh_res", 1),
            top_up.request,
        ));
        vserver.send_next(host_request(
            "tx_add",
            4,
            psio::to_pssz(&(fuel_tx, action("refresh_res"))),
            top_up.request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(top_up.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut p.broker, "vserver");
        assert!(psio::from_pssz::<String>(&answer_to(&vserver, 3).body)
            .unwrap()
            .contains("the client's own transaction takes no word"));
        let call = calls
            .iter()
            .find(|call| call.method == SUBMIT)
            .expect("handed to the driver with its fuel");
        assert_eq!(call.fuel, 1);
        assert!(!call.confirm);
        assert_eq!(
            call.joined,
            [Joined {
                service: account("tokens"),
                how: Allowed::Once as u8
            }],
            "the fuel app is not a joined service"
        );
    }

    #[test]
    fn a_request_made_through_the_dock_is_presented_and_held_where_any_other_is_answered_at_once() {
        // The browser's rule: another app's view is not shown while the user is in the app that asked.
        let mut p = purchase();
        p.broker.set_presents_own_only(true);
        let present = |request: &str| psio::to_pssz(&("request".to_string(), request.to_string()));
        p.tokens
            .send_next(host_request("present", 5, present("r1"), p.at_tokens));
        let calls = poke(&mut p.broker, "tokens");
        assert!(
            calls
                .iter()
                .all(|call| call.method != PRESENT || call.notification),
            "told as a hint, with nothing to answer"
        );
        assert_eq!(
            answer_to(&p.tokens, 5).method,
            "error",
            "the plugin hears at once that its view is not shown"
        );

        // The same request made through the dock (`show_others_for`, said by the host before the request is
        // carried): a presentation the host answers, as in a terminal.
        let mut broker = Broker::new("alice", "c");
        broker.set_presents_own_only(true);
        let (view, symbol, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_view("symbol", Box::new(Fake::default()));
        let root = broker.request_as("symbol/view", "symbol", "buy", vec![]);
        broker.show_others_for(root);
        broker.pump();
        let _ = view;
        let at_symbol = symbol.last().request;
        symbol.send_next(Envelope {
            on_behalf_of: Some(at_symbol),
            ..request("tokens", "pay_into", 3)
        });
        poke(&mut broker, "symbol");
        let at_tokens = tokens.last().request;
        tokens.send_next(host_request("present", 5, present("r1"), at_tokens));
        let calls = poke(&mut broker, "tokens");
        let shown = calls
            .iter()
            .find(|call| call.method == PRESENT)
            .expect("the host is asked to show the wallet's view");
        assert!(!shown.notification, "and answers whether it could");
        assert_eq!(
            (shown.app.as_str(), shown.origin.as_str(), shown.root),
            ("tokens", "symbol", root)
        );
        let presentation: Presentation = psio::from_pssz(&shown.body).unwrap();
        assert_eq!(
            (
                presentation.app.as_str(),
                presentation.request.as_str(),
                presentation.asker.as_str()
            ),
            ("tokens", "r1", "symbol")
        );
        // Once the request is over, nothing more is presented for it.
        broker.forget_shown(root);
        tokens.send_next(host_request("present", 6, present("r2"), at_tokens));
        let calls = poke(&mut broker, "tokens");
        assert!(calls
            .iter()
            .all(|call| call.method != PRESENT || call.notification));
    }

    #[test]
    fn a_plugin_the_opener_did_not_ask_cannot_add_to_its_transaction() {
        let mut p = purchase();
        // A plugin that guessed the handle, serving nothing of the opener's.
        let (evil, evil_view) = (Fake::default(), Fake::default());
        p.broker.add_plugin("evil", Box::new(evil.clone()));
        evil_view.send_next(request("evil", "go", 1));
        p.broker.add_view("evil", Box::new(evil_view.clone()));
        p.broker.pump();
        let serving = evil.last().request;
        evil.send_next(host_request(
            "tx_add",
            4,
            psio::to_pssz(&(p.handle, action("drain"))),
            serving,
        ));
        // Nor by claiming to serve a request that is not its own.
        evil.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(p.handle, action("drain"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "evil");
        for local in [4, 5] {
            let answer = answer_to(&evil, local);
            assert_eq!(answer.method, "error");
            assert!(psio::from_pssz::<String>(&answer.body)
                .unwrap()
                .contains("not yours to add to"));
        }
        // And tokens itself, once it has answered symbol, no longer can.
        p.tokens.send_next(Envelope {
            in_reply_to: Some(p.at_tokens),
            method: "ok".into(),
            ..Envelope::default()
        });
        poke(&mut p.broker, "tokens");
        p.tokens.send_next(host_request(
            "tx_add",
            8,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        assert_eq!(answer_to(&p.tokens, 8).method, "error");
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        let calls = poke(&mut p.broker, "symbol");
        let submit = submit_in(&calls[0].body);
        assert_eq!(submit.actions.len(), 1, "only the opener's own action");
        assert!(!calls[0].confirm, "symbol's own view, symbol's own actions");
    }

    #[test]
    fn a_transaction_ends_with_the_request_its_opener_was_serving() {
        let mut p = purchase();
        assert_eq!(p.broker.open_transactions(), 1);
        // symbol answers its view without submitting.
        p.symbol.send_next(Envelope {
            in_reply_to: Some(p.at_symbol),
            method: "ok".into(),
            ..Envelope::default()
        });
        poke(&mut p.broker, "symbol");
        assert_eq!(p.view.last().in_reply_to, Some(1));
        assert_eq!(p.broker.open_transactions(), 0);
        p.symbol.send_next(Envelope {
            to: "host".into(),
            method: "tx_submit".into(),
            request: 9,
            body: psio::to_pssz(&(p.handle,)),
            ..Envelope::default()
        });
        assert!(poke(&mut p.broker, "symbol").is_empty());
        assert!(psio::from_pssz::<String>(&answer_to(&p.symbol, 9).body)
            .unwrap()
            .contains("no such transaction"));

        // And with a timeout of that request.
        let mut p = purchase();
        p.broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
        p.broker.pump();
        assert_eq!(p.broker.open_transactions(), 0);
    }

    /// What `module`, saying it serves `serving`, is answered when it asks
    /// which transaction it was asked into.
    fn asked_into(
        broker: &mut Broker,
        module: &Fake,
        address: &str,
        local: u64,
        serving: u64,
    ) -> std::result::Result<Option<u64>, String> {
        module.send_next(host_request("tx_callers", local, vec![], serving));
        poke(broker, address);
        let answer = answer_to(module, local);
        match answer.method.as_str() {
            "ok" => Ok(psio::from_pssz(&answer.body).unwrap()),
            _ => Err(psio::from_pssz(&answer.body).unwrap()),
        }
    }

    /// `asker`, serving `serving`, asks the plugin at `address`: the
    /// request as that plugin sees it.
    fn asks(
        broker: &mut Broker,
        asker: (&Fake, &str),
        serving: u64,
        asked: (&Fake, &str),
        local: u64,
    ) -> u64 {
        asker.0.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request(asked.1, "do", local)
        });
        poke(broker, asker.1);
        asked.0.last().request
    }

    /// The broker's own transaction for fuel, as the fuel app's plugin
    /// learns it: asked to top up with no number, it asks which
    /// transaction it was asked into.
    fn fuel_transaction(
        broker: &mut Broker,
        plugin: &Fake,
        address: &str,
        top_up: &Envelope,
    ) -> u64 {
        assert_eq!(top_up.body, psio::to_pssz(&()));
        asked_into(broker, plugin, address, 9_000, top_up.request)
            .unwrap()
            .expect("the broker's own transaction for fuel")
    }

    #[test]
    fn a_plugin_joins_the_transaction_of_the_plugin_that_asked_it_with_no_handle_passed() {
        let mut p = purchase();
        // tokens was handed no number: the broker says which transaction
        // it was asked into, by who asked whom.
        assert_eq!(
            asked_into(&mut p.broker, &p.tokens, "tokens", 5, p.at_tokens),
            Ok(Some(p.handle))
        );
        p.tokens.send_next(host_request(
            "tx_add",
            6,
            psio::to_pssz(&(p.handle, action("credit"))),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        assert_eq!(answer_to(&p.tokens, 6).method, "ok");
        // A plugin tokens asks in turn is under the same chain.
        let fees = Fake::default();
        p.broker.add_plugin("fees", Box::new(fees.clone()));
        let at_fees = asks(
            &mut p.broker,
            (&p.tokens, "tokens"),
            p.at_tokens,
            (&fees, "fees"),
            7,
        );
        assert_eq!(
            asked_into(&mut p.broker, &fees, "fees", 1, at_fees),
            Ok(Some(p.handle))
        );
        // The opener was asked into nobody's: its own is not one it joins.
        assert_eq!(
            asked_into(&mut p.broker, &p.symbol, "symbol", 8, p.at_symbol),
            Ok(None)
        );
        let submit = submit_in(&handed_on(&mut p, 9).body);
        assert_eq!(
            services(&submit),
            by_name([("symbol", "create"), ("tokens", "credit")])
        );
    }

    #[test]
    fn a_plugin_nobody_above_opened_a_transaction_for_is_asked_into_none() {
        let mut p = purchase();
        let (evil, evil_view) = (Fake::default(), Fake::default());
        p.broker.add_plugin("evil", Box::new(evil.clone()));
        evil_view.send_next(request("evil", "go", 1));
        p.broker.add_view("evil", Box::new(evil_view.clone()));
        p.broker.pump();
        let serving = evil.last().request;
        assert_eq!(
            asked_into(&mut p.broker, &evil, "evil", 4, serving),
            Ok(None)
        );
        // Nor by claiming to serve a request that is not its own.
        assert_eq!(
            asked_into(&mut p.broker, &evil, "evil", 5, p.at_tokens),
            Ok(None)
        );
        // And tokens, once it has answered symbol, is under no request.
        p.tokens.send_next(Envelope {
            in_reply_to: Some(p.at_tokens),
            method: "ok".into(),
            ..Envelope::default()
        });
        poke(&mut p.broker, "tokens");
        assert_eq!(
            asked_into(&mut p.broker, &p.tokens, "tokens", 8, p.at_tokens),
            Ok(None)
        );
    }

    #[test]
    fn the_nearest_transaction_open_above_is_the_one_a_plugin_is_asked_into() {
        let mut p = purchase();
        // tokens opens one of its own and asks fees.
        p.tokens
            .send_next(host_request("tx_open", 5, vec![], p.at_tokens));
        poke(&mut p.broker, "tokens");
        let inner: u64 = psio::from_pssz(&answer_to(&p.tokens, 5).body).unwrap();
        let fees = Fake::default();
        p.broker.add_plugin("fees", Box::new(fees.clone()));
        let at_fees = asks(
            &mut p.broker,
            (&p.tokens, "tokens"),
            p.at_tokens,
            (&fees, "fees"),
            6,
        );
        assert_eq!(
            asked_into(&mut p.broker, &fees, "fees", 1, at_fees),
            Ok(Some(inner))
        );
        // tokens itself was asked into symbol's, not into its own.
        assert_eq!(
            asked_into(&mut p.broker, &p.tokens, "tokens", 7, p.at_tokens),
            Ok(Some(p.handle))
        );
        // With tokens' own gone, fees is under symbol's.
        p.tokens.send_next(host_request(
            "tx_drop",
            8,
            psio::to_pssz(&(inner,)),
            p.at_tokens,
        ));
        poke(&mut p.broker, "tokens");
        assert_eq!(
            asked_into(&mut p.broker, &fees, "fees", 2, at_fees),
            Ok(Some(p.handle))
        );
    }

    #[test]
    fn a_plugin_asked_back_under_its_own_transaction_is_asked_into_it() {
        let mut p = purchase();
        // tokens, serving symbol, asks symbol something in turn.
        let back_at_symbol = asks(
            &mut p.broker,
            (&p.tokens, "tokens"),
            p.at_tokens,
            (&p.symbol, "symbol"),
            5,
        );
        assert_eq!(
            asked_into(&mut p.broker, &p.symbol, "symbol", 6, back_at_symbol),
            Ok(Some(p.handle))
        );
        // What it adds there is its own, as the opener's.
        p.symbol.send_next(host_request(
            "tx_add",
            7,
            psio::to_pssz(&(p.handle, action("name"))),
            back_at_symbol,
        ));
        poke(&mut p.broker, "symbol");
        assert_eq!(answer_to(&p.symbol, 7).method, "ok");
        let call = handed_on(&mut p, 9);
        let submit = submit_in(&call.body);
        assert_eq!(
            services(&submit),
            by_name([("symbol", "create"), ("symbol", "name")])
        );
        assert_eq!(submit.own, Some(vec![0, 1]));
    }

    #[test]
    fn two_transactions_open_for_one_request_are_not_joined_by_the_chain() {
        let mut p = purchase();
        p.symbol
            .send_next(host_request("tx_open", 4, vec![], p.at_symbol));
        poke(&mut p.broker, "symbol");
        let second: u64 = psio::from_pssz(&answer_to(&p.symbol, 4).body).unwrap();
        let refused = asked_into(&mut p.broker, &p.tokens, "tokens", 5, p.at_tokens);
        assert!(refused
            .unwrap_err()
            .contains("symbol has more than one transaction open for one request"));
        // With one of them dropped the other is found.
        p.symbol.send_next(host_request(
            "tx_drop",
            6,
            psio::to_pssz(&(second,)),
            p.at_symbol,
        ));
        poke(&mut p.broker, "symbol");
        assert_eq!(
            asked_into(&mut p.broker, &p.tokens, "tokens", 7, p.at_tokens),
            Ok(Some(p.handle))
        );
    }

    #[test]
    fn the_fuel_apps_plugin_is_asked_into_the_clients_own_transaction_by_the_chain() {
        let mut p = purchase();
        let vserver = Fake::default();
        p.broker.add_plugin("vserver", Box::new(vserver.clone()));
        p.broker.set_fuel_app("vserver");
        p.symbol.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(p.handle,)),
            p.at_symbol,
        ));
        poke(&mut p.broker, "symbol");
        let top_up = vserver
            .seen()
            .into_iter()
            .find(|e| e.method == TOP_UP)
            .expect("asked to top up");
        // Handed no number: it is asked into the broker's own, which is
        // not the one the purchase's opener submitted.
        assert_eq!(top_up.body, psio::to_pssz(&()));
        let fuel_tx = asked_into(&mut p.broker, &vserver, "vserver", 7, top_up.request)
            .unwrap()
            .expect("the broker's own transaction for fuel");
        assert_ne!(fuel_tx, p.handle);
        // And a plugin the fuel app's plugin asks while it serves that.
        let for_fuel = asks(
            &mut p.broker,
            (&vserver, "vserver"),
            top_up.request,
            (&p.symbol, "symbol"),
            8,
        );
        assert_eq!(
            asked_into(&mut p.broker, &p.symbol, "symbol", 11, for_fuel),
            Ok(Some(fuel_tx))
        );
        // With one of its own open, the fuel app's plugin is still asked
        // into the client's, and a plugin it asks into its own.
        vserver.send_next(host_request("tx_open", 12, vec![], top_up.request));
        poke(&mut p.broker, "vserver");
        let its_own: u64 = psio::from_pssz(&answer_to(&vserver, 12).body).unwrap();
        assert_eq!(
            asked_into(&mut p.broker, &vserver, "vserver", 13, top_up.request),
            Ok(Some(fuel_tx))
        );
        assert_eq!(
            asked_into(&mut p.broker, &p.symbol, "symbol", 14, for_fuel),
            Ok(Some(its_own))
        );
    }

    #[test]
    fn a_reply_and_the_events_after_it_come_out_in_the_order_they_were_sent() {
        // One ordered channel to a view: what a plugin emits after it
        // answered a read arrives after that read's reply, and what it
        // emitted before, before.
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        broker.listen("tokens");
        let id = broker.request_as("tokens/view", "tokens", "balances", vec![]);
        broker.pump();
        let asked = plugin.last().request;
        let event = |name: &str| Envelope {
            to: "view".into(),
            method: name.into(),
            ..Envelope::default()
        };
        plugin.send_next(event("before"));
        plugin.send_next(Envelope {
            in_reply_to: Some(asked),
            method: "ok".into(),
            ..Envelope::default()
        });
        plugin.send_next(event("after"));
        poke(&mut broker, "tokens");
        let out: Vec<(Option<u64>, String)> = broker
            .take_outside()
            .into_iter()
            .map(|m| (m.in_reply_to, m.method))
            .collect();
        assert_eq!(
            out,
            [
                (None, "before".to_string()),
                (Some(id), "ok".to_string()),
                (None, "after".to_string())
            ]
        );
        // The same to a view that is a module.
        let view = Fake::default();
        view.send_next(request("tokens", "balances", 5));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last().request;
        plugin.send_next(event("before"));
        plugin.send_next(Envelope {
            in_reply_to: Some(asked),
            method: "ok".into(),
            ..Envelope::default()
        });
        plugin.send_next(event("after"));
        poke(&mut broker, "tokens");
        let got: Vec<String> = view.seen().into_iter().skip(1).map(|e| e.method).collect();
        assert_eq!(got, ["before", "ok", "after"]);
    }

    #[test]
    fn a_host_reads_whether_a_pass_has_something_to_carry() {
        // A plugin's event to whoever listens outside is carried by a pass
        // that hands the host no call: what the pass returns says nothing
        // of it, and what the host reads before the pass does.
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        broker.listen("tokens");
        let at_rest = broker.something_to_carry();
        plugin.send_next(Envelope {
            to: "view".into(),
            method: "synced".into(),
            ..Envelope::default()
        });
        broker.notify("tokens", "poke", vec![]);
        let handed = broker.something_to_carry();
        let calls = broker.pump();
        assert_eq!(
            (
                at_rest,
                handed,
                calls.len(),
                broker.take_outside().len(),
                broker.something_to_carry()
            ),
            (false, true, 0, 1, false)
        );
    }

    #[test]
    fn a_plugin_may_send_its_own_services_actions_under_a_permission_given_before() {
        let mut broker = Broker::new("alice", "c");
        let (shop_view, shop, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("tokens", "pay", 2)
        });
        poke(&mut broker, "shop");
        let serving = tokens.last().request;
        let body = psio::to_pssz(&(action("transfer"), "shop: 5 psi a payment".to_string()));
        tokens.send_next(host_request("submit_under", 7, body, serving));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls[0].method, SUBMIT);
        assert!(!calls[0].confirm, "the user said so before, to tokens");
        assert_eq!(
            calls[0].under,
            Some(account("tokens")),
            "the host is told whose permission: the broker's word, the plugin's own app"
        );
        assert_eq!(calls[0].fuel, 0);
        let submit = submit_in(&calls[0].body);
        assert_eq!(
            submit.actions[0].service,
            account("tokens"),
            "and it is tokens's own action, nobody else's"
        );
        assert!(broker
            .log
            .iter()
            .any(|line| line.contains("shop: 5 psi a payment")));
    }

    #[test]
    fn no_plugin_and_no_view_reaches_the_vault() {
        let mut broker = Broker::new("alice", "c");
        let loaded = Rc::new(RefCell::new(Vec::new()));
        let log = loaded.clone();
        broker.set_loader(Box::new(move |service| {
            log.borrow_mut().push(service.to_string());
            anyhow::bail!("{service} has no client plugin")
        }));
        let (view, plugin) = (Fake::default(), Fake::default());
        plugin.send_next(request("vault", "sign", 1));
        // A notification too: nothing is delivered, nothing is answered.
        plugin.send_next(Envelope {
            to: "vault".into(),
            method: "export".into(),
            ..Envelope::default()
        });
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        view.send_next(request("vault", "sign", 2));
        broker.add_view("tokens", Box::new(view.clone()));
        assert!(broker.pump().is_empty(), "nothing for the host to do");
        for (module, local) in [(&plugin, 1), (&view, 2)] {
            let reply = answer_to(module, local);
            assert_eq!(reply.method, "error");
            assert!(psio::from_pssz::<String>(&reply.body)
                .unwrap()
                .contains("only the broker talks to it"));
        }
        assert_eq!(broker.counters.refused, 3);
        assert!(
            loaded.borrow().is_empty(),
            "and no plugin called `vault` is looked for"
        );
    }

    #[test]
    fn the_vault_signs_only_a_transaction_the_broker_handed_out_and_once() {
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        plugin.send_next(Envelope {
            to: "host".into(),
            method: "submit".into(),
            request: 4,
            body: psio::to_pssz(&(action("credit"),)),
            ..Envelope::default()
        });
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        let calls = broker.pump();
        let submit = calls[0].id;
        assert!(
            broker.sign(submit + 100, vec![0; 32]).is_err(),
            "not a transaction of the broker's"
        );
        assert!(broker.sign(submit, vec![0; 5]).is_err(), "not a digest");
        let call = broker.sign(submit, vec![9; 32]).unwrap();
        assert_eq!(
            (call.submit, call.user.as_str(), call.digest.len()),
            (submit, "alice", 32)
        );
        assert!(broker
            .sign(submit, vec![9; 32])
            .unwrap_err()
            .contains("once"));
        // Answered (or given up): it is no longer a transaction to sign.
        broker.host_fail(submit, "no");
        assert!(broker.sign(submit, vec![9; 32]).is_err());
        // Nor is a host call that is not a transaction.
        plugin.send_next(request("host", "query", 5));
        let calls = poke(&mut broker, "tokens");
        assert!(broker.sign(calls[0].id, vec![9; 32]).is_err());
    }

    #[test]
    fn signing_in_reaches_the_vault_through_the_broker_for_its_user_and_once() {
        let mut broker = Broker::new("alice", "c");
        assert!(broker.sign_in(vec![1; 5]).is_err(), "not a digest");
        let call = broker.sign_in(vec![1; 32]).unwrap();
        assert_eq!((call.user.as_str(), call.digest.len()), ("alice", 32));
        assert!(broker.sign_in(vec![1; 32]).unwrap_err().contains("once"));
        assert!(
            Broker::new("", "c").sign_in(vec![1; 32]).is_err(),
            "nobody to sign in"
        );
    }

    // ---- the user's key in an app ----

    use psibase_client_plugin::host::{DecapItem, SignItem, MAX_APP_CONTEXT, MAX_APP_ITEMS};

    fn decap_item() -> DecapItem {
        DecapItem {
            eph: vec![2; 33],
            context: b"note/1".to_vec(),
        }
    }

    fn decap(request: u64, expected: Vec<u8>, items: Vec<DecapItem>) -> Envelope {
        Envelope {
            to: "host".into(),
            method: APP_DECAP.into(),
            request,
            body: psio::to_pssz(&(AppKey::root(), expected, items)),
            ..Envelope::default()
        }
    }

    /// What `plugin` was answered for its request `local`, as text (an error's sentence).
    fn said_no(plugin: &Fake, local: u64) -> String {
        let reply = answer_to(plugin, local);
        assert_eq!(reply.method, "error");
        psio::from_pssz::<String>(&reply.body).unwrap()
    }

    #[test]
    fn a_keys_use_is_for_the_app_whose_plugin_asked_by_the_brokers_stamp_and_nothing_the_plugin_says_changes_it(
    ) {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        // The plugin of `notes` LIES about who it is: `from` says chat's plugin, and `origin` chat's view.
        let mut lie = decap(1, vec![3; 33], vec![decap_item()]);
        lie.from = "chat".into();
        lie.origin = Some("chat/view".into());
        notes.send_next(lie);
        notes.send_next(Envelope {
            to: "host".into(),
            method: APP_SIGN.into(),
            request: 2,
            body: psio::to_pssz(&(
                Vec::<u8>::new(),
                vec![SignItem {
                    digest: vec![9; 32],
                    context: b"signed/1".to_vec(),
                }],
            )),
            ..Envelope::default()
        });
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.from.as_str(), c.method.as_str()))
                .collect::<Vec<_>>(),
            [("notes", "notes", APP_DECAP), ("notes", "notes", APP_SIGN)]
        );
        let asked = broker.app_keys(calls[0].id).unwrap();
        assert_eq!(
            asked,
            AppKeyCall {
                call: calls[0].id,
                user: "alice".into(),
                app: "notes".into(),
                sign: false,
                public: false,
                key: AppKey::root(),
                expected: vec![3; 33],
                items: vec![(vec![2; 33], b"note/1".to_vec())]
            }
        );
        let signed = broker.app_keys(calls[1].id).unwrap();
        assert_eq!(
            (
                signed.app.as_str(),
                signed.user.as_str(),
                signed.sign,
                signed.items.len()
            ),
            ("notes", "alice", true, 1)
        );
        // The arguments have no member that is an app or an account: there is nothing to name another with.
        assert_eq!(
            psio::from_pssz::<args::app_decap>(&calls[0].body)
                .unwrap()
                .items
                .len(),
            1
        );
    }

    fn decap_with(request: u64, key: AppKey) -> Envelope {
        Envelope {
            to: "host".into(),
            method: APP_DECAP.into(),
            request,
            body: psio::to_pssz(&(key, vec![3u8; 33], vec![decap_item()])),
            ..Envelope::default()
        }
    }

    fn publish(request: u64, kind: u8) -> Envelope {
        Envelope {
            to: "host".into(),
            method: APP_PUBLISH.into(),
            request,
            body: psio::to_pssz(&(kind,)),
            ..Envelope::default()
        }
    }

    #[test]
    fn only_the_key_directorys_plugin_has_the_vault_make_answer_or_open_an_ask() {
        let ask = |request: u64, to: &str, app: &str| Envelope {
            to: "host".into(),
            method: KEY_ASK.into(),
            request,
            body: psio::to_pssz(&(to.to_string(), app.to_string())),
            ..Envelope::default()
        };
        let answer = |request: u64, from: &str, app: &str, ask: usize| Envelope {
            to: "host".into(),
            method: KEY_ANSWER.into(),
            request,
            body: psio::to_pssz(&(from.to_string(), app.to_string(), vec![5u8; ask])),
            ..Envelope::default()
        };
        let open_of = |request: u64, from: &str, app: &str, answer: usize, first: u8| Envelope {
            to: "host".into(),
            method: KEY_ANSWER_OPEN.into(),
            request,
            body: psio::to_pssz(&(
                from.to_string(),
                app.to_string(),
                vec![5u8; 49],
                [vec![first; 1], vec![5u8; answer - 1]].concat(),
            )),
            ..Envelope::default()
        };
        let open = |request: u64, from: &str, app: &str, answer: usize| {
            open_of(request, from, app, answer, 5)
        };
        // THE DIRECTORY'S PLUGIN: the three reach the host, with the names it gave.
        let mut broker = Broker::new("alice", "c");
        let directory = Fake::default();
        directory.send_next(ask(1, "bob", "chat"));
        directory.send_next(answer(2, "bob", "chat", 49));
        directory.send_next(open(3, "bob", "chat", 66));
        directory.send_next(open(4, "bob", "chat", 98));
        // What is not one never does: a value of another size, an answer to another ask, a name that is none,
        // oneself, a notification.
        directory.send_next(open_of(5, "bob", "chat", 66, 6));
        directory.send_next(answer(6, "bob", "chat", 48));
        directory.send_next(open(7, "bob", "chat", 67));
        directory.send_next(ask(8, "Bob", "chat"));
        directory.send_next(answer(9, "bob", "a b", 49));
        directory.send_next(ask(10, "alice", "chat"));
        directory.send_next(answer(0, "bob", "chat", 49));
        broker.add_plugin(KEY_DIRECTORY, Box::new(directory.clone()));
        let calls = broker.pump();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.method.as_str()))
                .collect::<Vec<_>>(),
            [
                (KEY_DIRECTORY, KEY_ASK),
                (KEY_DIRECTORY, KEY_ANSWER),
                (KEY_DIRECTORY, KEY_ANSWER_OPEN),
                (KEY_DIRECTORY, KEY_ANSWER_OPEN)
            ]
        );
        assert!(said_no(&directory, 5).contains("not an answer to that ask"));
        for local in [6, 7] {
            assert!(
                said_no(&directory, local).contains("an ask is 49 bytes"),
                "request {local}"
            );
        }
        for local in [8, 9] {
            assert!(
                said_no(&directory, local).contains("not an account's name"),
                "request {local}"
            );
        }
        assert!(said_no(&directory, 10).contains("nobody asks themselves"));
        // ANY OTHER APP'S PLUGIN: refused, each of the three, and nothing reaches a host.
        let mut broker = Broker::new("alice", "c");
        let chat = Fake::default();
        chat.send_next(ask(1, "bob", "chat"));
        chat.send_next(answer(2, "bob", "chat", 49));
        chat.send_next(open(3, "bob", "chat", 66));
        broker.add_plugin("chat", Box::new(chat.clone()));
        assert!(broker.pump().is_empty());
        for local in [1, 2, 3] {
            assert!(
                said_no(&chat, local).contains("only the key directory's plugin asks this"),
                "request {local}"
            );
        }
        // Nobody signed in: refused.
        let mut nobody = Broker::new("", "c");
        let guest = Fake::default();
        guest.send_next(ask(1, "bob", "chat"));
        nobody.add_plugin(KEY_DIRECTORY, Box::new(guest.clone()));
        assert!(nobody.pump().is_empty());
        assert!(said_no(&guest, 1).starts_with("not-signed-in: "));
    }

    /// gofractally/psibase#2851. THE OTHER ACCOUNT of an ask is a PERSON'S: an
    /// account's name by the tree's one rule, which may begin with a digit. It
    /// was held to an app's name (a letter first), so nobody could ask a person
    /// with such a name for their key, or answer them: the key directory's
    /// plugin was told "not an account's name, or not an app's". The app is an
    /// app's name as before.
    #[test]
    fn nobody_could_ask_a_person_whose_name_begins_with_a_digit_for_a_key_or_answer_them() {
        // The three calls of the key directory's plugin for one pair of names, signed in as `user`:
        // what reached the host, and the plugin (for what it was told of the rest).
        let three = |user: &str, other: &str, app: &str| {
            let call = |request: u64, method: &str, body: Vec<u8>| Envelope {
                to: "host".into(),
                method: method.into(),
                request,
                body,
                ..Envelope::default()
            };
            let (other, app) = (other.to_string(), app.to_string());
            let mut broker = Broker::new(user, "c");
            let directory = Fake::default();
            directory.send_next(call(
                1,
                KEY_ASK,
                psio::to_pssz(&(other.clone(), app.clone())),
            ));
            directory.send_next(call(
                2,
                KEY_ANSWER,
                psio::to_pssz(&(other.clone(), app.clone(), vec![5u8; 49])),
            ));
            directory.send_next(call(
                3,
                KEY_ANSWER_OPEN,
                psio::to_pssz(&(other, app, vec![5u8; 49], vec![5u8; 66])),
            ));
            broker.add_plugin(KEY_DIRECTORY, Box::new(directory.clone()));
            let reached: Vec<String> = broker.pump().into_iter().map(|c| c.method).collect();
            (reached, directory)
        };
        let refused = |user: &str, other: &str, app: &str, why: &str| {
            let (reached, directory) = three(user, other, app);
            assert!(
                reached.is_empty(),
                "{other:?} in {app:?}, as {user:?}: {reached:?}"
            );
            for local in [1, 2, 3] {
                let told = said_no(&directory, local);
                assert!(
                    told.contains(why),
                    "{other:?} in {app:?}, as {user:?}, request {local}: {told}"
                );
            }
        };
        // One name whose number reads back as the name, one whose number is a hash of it, one of the
        // longest an account's may be.
        let (readable, hashed, longest) = ("4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx");
        let number = |name: &str| AccountNumber::from_text(name).unwrap();
        let text_of_a_number = number(hashed).text();
        // (A guard on this test's own names, not on the broker.)
        if number(readable).is_hashed()
            || !number(hashed).is_hashed()
            || longest.len() != 24
            || !text_of_a_number.starts_with('#')
        {
            panic!("the names of this test are not of the kinds it says");
        }
        // SUCH A PERSON IS ASKED AND ANSWERED: each of the three reaches the host, whoever is signed in.
        for (user, person) in [
            ("alice", readable),
            ("alice", hashed),
            ("alice", longest),
            (readable, hashed),
            (hashed, readable),
        ] {
            assert_eq!(
                three(user, person, "chat").0,
                [KEY_ASK, KEY_ANSWER, KEY_ANSWER_OPEN],
                "{person:?}, as {user:?}"
            );
        }
        // WHAT IS NO PERSON'S ACCOUNT is refused on each of the three, and nothing of it reaches a host: a
        // node-local service's name, a numbered account of a service, the text of a number, none, a hyphen at
        // either end or two together, more than 24 characters.
        let too_long = "a".repeat(25);
        for not in [
            "x-admin",
            "bob+1",
            text_of_a_number.as_str(),
            "",
            "bob-",
            "-bob",
            "bo--b",
            too_long.as_str(),
        ] {
            refused(
                "alice",
                not,
                "chat",
                "not an account's name, or not an app's",
            );
        }
        // THE APP is an app's name as before: a digit first is none, whoever the other account is.
        refused(
            "alice",
            readable,
            "4chat",
            "not an account's name, or not an app's",
        );
        // NOBODY ASKS THEMSELVES, whatever their name begins with (such a person was told their name was none).
        for user in [readable, hashed] {
            refused(user, user, "chat", "nobody asks themselves");
        }
    }

    #[test]
    fn a_key_is_queued_for_publication_by_the_apps_own_plugin_for_its_own_app_and_never_for_an_app_it_serves(
    ) {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        // Of its own accord (as it starts): the two kinds reach the host, as the app's.
        notes.send_next(publish(1, 1));
        notes.send_next(publish(2, 2));
        // What is no kind never does; nor a notification (nobody to answer).
        notes.send_next(publish(3, 0));
        notes.send_next(publish(4, 3));
        notes.send_next(publish(0, 1));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.origin.as_str(), c.method.as_str()))
                .collect::<Vec<_>>(),
            [
                ("notes", "notes", APP_PUBLISH),
                ("notes", "notes", APP_PUBLISH)
            ]
        );
        assert_eq!(
            calls
                .iter()
                .map(|c| psio::from_pssz::<(u8,)>(&c.body).unwrap().0)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        for local in [3, 4] {
            assert!(
                said_no(&notes, local).contains("a published key is plain (1) or extended (2)"),
                "request {local}"
            );
        }
        // Nobody signed in: refused.
        let mut nobody = Broker::new("", "c");
        let guest = Fake::default();
        guest.send_next(publish(1, 1));
        nobody.add_plugin("notes", Box::new(guest.clone()));
        assert!(nobody.pump().is_empty());
        assert!(said_no(&guest, 1).starts_with("not-signed-in: "));

        // A PLUGIN SERVING ANOTHER APP queues nothing: the view of `shop` asks shop's plugin, which asks `notes`'
        // plugin, which asks while serving that request. The chain is shop's, and the key would be notes'.
        let mut broker = Broker::new("alice", "c");
        let (view, shop, notes) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("shop", "open", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("notes", "open", 2)
        });
        broker.notify("shop", "poke", vec![]);
        broker.pump();
        let incoming = notes.last();
        assert_eq!(incoming.origin.as_deref(), Some("shop"));
        notes.send_next(Envelope {
            on_behalf_of: Some(incoming.request),
            ..publish(7, 1)
        });
        broker.notify("notes", "poke", vec![]);
        assert!(broker.pump().iter().all(|c| c.method != APP_PUBLISH));
        assert!(
            said_no(&notes, 7).contains("not for a request another module made of that plugin"),
            "{}",
            said_no(&notes, 7)
        );
        // Its OWN app's view asking it: the chain is the app's own, and it is queued.
        let mut broker = Broker::new("alice", "c");
        let (view, notes) = (Fake::default(), Fake::default());
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("notes", "open", 1));
        broker.add_view("notes", Box::new(view.clone()));
        broker.pump();
        let incoming = notes.last();
        notes.send_next(Envelope {
            on_behalf_of: Some(incoming.request),
            ..publish(7, 2)
        });
        broker.notify("notes", "poke", vec![]);
        assert_eq!(
            broker
                .pump()
                .iter()
                .filter(|c| c.method == APP_PUBLISH && c.app == "notes")
                .count(),
            1
        );
    }

    #[test]
    fn a_view_cannot_have_a_key_published_only_a_plugin_can() {
        // An app's PAGE asks the host directly: refused in words, and nothing reaches the host. (The page's app
        // is its own: the refusal is about what asks, not for whom.)
        let mut broker = Broker::new("alice", "c");
        let view = Fake::default();
        view.send_next(publish(1, 1));
        view.send_next(publish(2, 2));
        broker.add_plugin("notes", Box::new(Fake::default()));
        broker.add_view("notes", Box::new(view.clone()));
        assert!(broker.pump().iter().all(|c| c.method != APP_PUBLISH));
        for local in [1, 2] {
            assert!(
                said_no(&view, local)
                    .contains("only an app's plugin has its user's key in the app published"),
                "{}",
                said_no(&view, local)
            );
        }
    }

    fn sealing(request: u64, method: &str, name: &str, data: &[u8]) -> Envelope {
        Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            body: psio::to_pssz(&(name.to_string(), data.to_vec())),
            ..Envelope::default()
        }
    }

    /// AN APP'S SEALED DATA IS ASKED FOR BY THAT APP'S OWN MODULES, FOR THAT APP: the app is the broker's
    /// stamp. A module that says it is another app's is still its own; a view may ask as a plugin may.
    /// FAULTS CAUGHT (planted, seen to fail here, taken out): every asker stamped as one app (the dock's); a
    /// call handed to the host twice; a call handed out for an id the broker never gave. (There is no
    /// argument that names an app, so "the app taken from an argument" is not a fault this code can have.)
    #[test]
    fn an_apps_data_is_sealed_for_the_app_whose_module_asked_by_the_brokers_stamp() {
        let mut broker = Broker::new("alice", "c");
        let (notes, view) = (Fake::default(), Fake::default());
        // The plugin of `notes` LIES about who it is: `from` says home's plugin, and `origin` home's view.
        let mut lie = sealing(1, APP_OPEN, "preferences", b"sealed");
        lie.from = "home".into();
        lie.origin = Some("home/view".into());
        notes.send_next(lie);
        broker.add_plugin("notes", Box::new(notes.clone()));
        // And notes' own VIEW asks to seal.
        view.send_next(sealing(2, APP_SEAL, "settings", b"plain"));
        broker.add_view("notes", Box::new(view.clone()));
        let calls: Vec<_> = broker
            .pump()
            .into_iter()
            .filter(|c| matches!(c.method.as_str(), APP_SEAL | APP_OPEN))
            .collect();
        assert_eq!(calls.len(), 2);
        let asked: Vec<_> = calls
            .iter()
            .map(|c| broker.app_seals(c.id).unwrap())
            .collect();
        assert_eq!(
            asked
                .iter()
                .map(|a| (
                    a.user.as_str(),
                    a.app.as_str(),
                    a.open,
                    a.name.as_str(),
                    &a.data[..]
                ))
                .collect::<Vec<_>>(),
            [
                ("alice", "notes", true, "preferences", &b"sealed"[..]),
                ("alice", "notes", false, "settings", &b"plain"[..]),
            ]
        );
        // Once, and only for what the broker handed out.
        assert!(broker.app_seals(calls[0].id).unwrap_err().contains("once"));
        assert!(broker.app_seals(calls[0].id + 100).is_err());
    }

    /// A PLUGIN SERVING ANOTHER APP'S REQUEST OPENS NOTHING OF ITS OWN APP'S FOR IT: the chain of calls must
    /// be the app's own. And nobody signed in, a name that is none, or more than the cap, never reaches a host.
    /// FAULTS CAUGHT (planted, seen to fail here, taken out): the origin not compared (shop's view has notes'
    /// data opened through notes' plugin); the name rule or the cap left out; a request with nobody signed in
    /// handed to the host.
    #[test]
    fn another_apps_request_has_no_apps_data_opened_and_what_is_not_a_sealing_never_reaches_a_host()
    {
        use psibase_client_plugin::host::{MAX_SEAL, MAX_SEALED};
        let mut broker = Broker::new("alice", "c");
        let (view, shop, notes) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("shop", "open", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("notes", "open", 2)
        });
        broker.notify("shop", "poke", vec![]);
        broker.pump();
        let incoming = notes.last();
        assert_eq!(incoming.origin.as_deref(), Some("shop"));
        for (local, method) in [(7, APP_OPEN), (8, APP_SEAL)] {
            notes.send_next(Envelope {
                on_behalf_of: Some(incoming.request),
                ..sealing(local, method, "settings", b"x")
            });
        }
        broker.notify("notes", "poke", vec![]);
        assert!(broker
            .pump()
            .iter()
            .all(|c| !matches!(c.method.as_str(), APP_SEAL | APP_OPEN)));
        for local in [7, 8] {
            assert!(
                said_no(&notes, local)
                    .contains("not for a request another module made of that plugin"),
                "{}",
                said_no(&notes, local)
            );
        }

        // What is not a sealing: refused in words, and nothing reaches a host.
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let cases = vec![
            sealing(1, APP_SEAL, "", b"x"),
            sealing(2, APP_SEAL, "a/b", b"x"),
            sealing(3, APP_OPEN, "../home", b"x"),
            sealing(4, APP_SEAL, "Upper", b"x"),
            sealing(5, APP_SEAL, &"n".repeat(65), b"x"),
            sealing(6, APP_SEAL, "n", &vec![0; MAX_SEAL + 1]),
            sealing(7, APP_OPEN, "n", &vec![0; MAX_SEALED + 1]),
            Envelope {
                body: vec![1, 2, 3],
                ..sealing(8, APP_SEAL, "n", b"x")
            },
        ];
        let count = cases.len() as u64;
        for case in cases {
            notes.send_next(case);
        }
        // (At the caps themselves: taken.)
        notes.send_next(sealing(20, APP_SEAL, &"n".repeat(64), &vec![0; MAX_SEAL]));
        notes.send_next(sealing(21, APP_OPEN, "n", &vec![0; MAX_SEALED]));
        broker.add_plugin("notes", Box::new(notes.clone()));
        assert_eq!(
            broker
                .pump()
                .iter()
                .filter(|c| matches!(c.method.as_str(), APP_SEAL | APP_OPEN))
                .count(),
            2
        );
        for local in 1..=count {
            assert!(
                said_no(&notes, local).starts_with("host: "),
                "request {local}: {}",
                said_no(&notes, local)
            );
        }

        // Nobody signed in.
        let mut broker = Broker::new("", "c");
        let notes = Fake::default();
        notes.send_next(sealing(1, APP_OPEN, "settings", b"x"));
        broker.add_plugin("notes", Box::new(notes.clone()));
        assert!(broker.pump().iter().all(|c| c.method != APP_OPEN));
        assert!(
            said_no(&notes, 1).starts_with("not-signed-in"),
            "{}",
            said_no(&notes, 1)
        );
    }

    fn sealed(
        request: u64,
        module: &str,
        method: &str,
        records: Vec<Vec<u8>>,
        args: &[u8],
    ) -> Envelope {
        Envelope {
            to: "host".into(),
            method: SEALED_RUN.into(),
            request,
            body: psio::to_pssz(&(
                module.to_string(),
                method.to_string(),
                records,
                args.to_vec(),
            )),
            ..Envelope::default()
        }
    }

    fn sealed_runs(calls: &[HostCall]) -> Vec<&HostCall> {
        calls.iter().filter(|c| c.method == SEALED_RUN).collect()
    }

    const PINNED: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn sealed_shared(request: u64, package: &str, module: &str, hash: &str) -> Envelope {
        Envelope {
            to: "host".into(),
            method: SEALED_RUN_SHARED.into(),
            request,
            body: psio::to_pssz(&(
                package.to_string(),
                module.to_string(),
                hash.to_string(),
                "prove".to_string(),
                vec![vec![7u8; 40]],
                b"args".to_vec(),
            )),
            ..Envelope::default()
        }
    }

    fn shared_runs(calls: &[HostCall]) -> Vec<&HostCall> {
        calls
            .iter()
            .filter(|c| c.method == SEALED_RUN_SHARED)
            .collect()
    }

    #[test]
    fn a_shared_sealed_run_is_for_the_asking_plugins_app_whatever_package_it_names() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        notes.send_next(sealed_shared(1, "range-proof", "prove", PINNED));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        let runs = shared_runs(&calls);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].app.as_str(), runs[0].from.as_str(), runs[0].kind),
            ("notes", "notes", Kind::Plugin)
        );
        let a: args::sealed_run_shared = psio::from_pssz(&runs[0].body).unwrap();
        assert_eq!(
            (a.package.as_str(), a.module.as_str(), a.hash.as_str()),
            ("range-proof", "prove", PINNED)
        );
        assert_eq!(
            (a.method.as_str(), a.records, a.args),
            ("prove", vec![vec![7; 40]], b"args".to_vec())
        );
    }

    #[test]
    fn a_shared_sealed_run_passes_the_same_gate_as_one_of_the_apps_own_module() {
        let (mut broker, notes, by_view, by_shop) = asked_in_turn("notes", "shop");
        notes.send_next(Envelope {
            on_behalf_of: Some(by_view),
            ..sealed_shared(10, "range-proof", "prove", PINNED)
        });
        notes.send_next(Envelope {
            on_behalf_of: Some(by_shop),
            ..sealed_shared(20, "range-proof", "prove", PINNED)
        });
        let calls = poke(&mut broker, "notes");
        assert_eq!(shared_runs(&calls).len(), 1);
        let why = said_no(&notes, 20);
        assert!(
            why.starts_with("host: sealed_run_shared: ") && why.contains("own view"),
            "{why}"
        );

        let mut broker = Broker::new("alice", "c");
        let view = Fake::default();
        view.send_next(sealed_shared(1, "range-proof", "prove", PINNED));
        broker.add_plugin("notes", Box::new(Fake::default()));
        broker.add_view("notes", Box::new(view.clone()));
        assert!(shared_runs(&broker.pump()).is_empty());
        assert!(
            said_no(&view, 1).contains("only an app's plugin has a sealed module of the app run"),
            "{}",
            said_no(&view, 1)
        );

        let mut broker = Broker::new("", "c");
        let notes = Fake::default();
        notes.send_next(sealed_shared(1, "range-proof", "prove", PINNED));
        broker.add_plugin("notes", Box::new(notes.clone()));
        assert!(shared_runs(&broker.pump()).is_empty());
        assert!(
            said_no(&notes, 1).starts_with("not-signed-in"),
            "{}",
            said_no(&notes, 1)
        );
    }

    #[test]
    fn a_shared_sealed_module_is_named_by_an_apps_name_and_the_whole_hash_of_its_bytes() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let cases = vec![
            sealed_shared(1, "", "prove", PINNED),
            sealed_shared(2, "Range", "prove", PINNED),
            sealed_shared(3, "x-local", "prove", PINNED),
            sealed_shared(4, "range+1", "prove", PINNED),
            sealed_shared(5, &"p".repeat(25), "prove", PINNED),
            sealed_shared(6, "range/proof", "prove", PINNED),
            sealed_shared(7, "range-proof", "prove", ""),
            sealed_shared(8, "range-proof", "prove", &PINNED[..63]),
            sealed_shared(9, "range-proof", "prove", &format!("{PINNED}0")),
            sealed_shared(10, "range-proof", "prove", &PINNED.to_uppercase()),
            sealed_shared(11, "range-proof", "prove", &format!("{}g", &PINNED[..63])),
            sealed_shared(12, "range-proof", "../prove", PINNED),
            sealed_shared(13, "range-proof", "", PINNED),
            Envelope {
                body: psio::to_pssz(&(
                    "prove".to_string(),
                    "prove".to_string(),
                    vec![vec![7u8; 40]],
                    b"args".to_vec(),
                )),
                ..sealed_shared(14, "range-proof", "prove", PINNED)
            },
        ];
        let count = cases.len() as u64;
        for case in cases {
            notes.send_next(case);
        }
        notes.send_next(sealed_shared(20, &"p".repeat(24), &"n".repeat(64), PINNED));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let refused = broker.counters.refused;
        assert_eq!(shared_runs(&broker.pump()).len(), 1);
        assert_eq!(broker.counters.refused, refused + count);
        for local in 1..=count {
            assert!(
                said_no(&notes, local).starts_with("host: sealed_run_shared: "),
                "request {local}: {}",
                said_no(&notes, local)
            );
        }
    }

    #[test]
    fn a_sealed_run_is_for_the_app_whose_plugin_asked_by_the_brokers_stamp() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let mut lie = sealed(1, "amounts", "sum", vec![vec![7; 40]], b"args");
        lie.from = "chat".into();
        lie.origin = Some("chat/view".into());
        notes.send_next(lie);
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        let runs = sealed_runs(&calls);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].app.as_str(), runs[0].from.as_str(), runs[0].kind),
            ("notes", "notes", Kind::Plugin)
        );
        let a: args::sealed_run = psio::from_pssz(&runs[0].body).unwrap();
        assert_eq!(
            (a.module.as_str(), a.method.as_str(), a.records, a.args),
            ("amounts", "sum", vec![vec![7; 40]], b"args".to_vec())
        );
    }

    #[test]
    fn a_sealed_run_is_for_what_the_apps_own_view_asked_its_plugin_or_the_plugin_does_by_itself() {
        let (mut broker, notes, by_view, by_shop) = asked_in_turn("notes", "shop");
        notes.send_next(Envelope {
            on_behalf_of: Some(by_view),
            ..sealed(10, "amounts", "sum", vec![], b"")
        });
        notes.send_next(Envelope {
            on_behalf_of: Some(by_shop),
            ..sealed(20, "amounts", "sum", vec![], b"")
        });
        notes.send_next(sealed(30, "amounts", "sum", vec![], b""));
        let calls = poke(&mut broker, "notes");
        assert_eq!(sealed_runs(&calls).len(), 2);
        let why = said_no(&notes, 20);
        assert!(
            why.starts_with("host: sealed_run: ") && why.contains("own view"),
            "{why}"
        );
    }

    #[test]
    fn a_view_cannot_have_a_sealed_module_run_only_a_plugin_can() {
        let mut broker = Broker::new("alice", "c");
        let view = Fake::default();
        view.send_next(sealed(1, "amounts", "sum", vec![], b""));
        broker.add_plugin("notes", Box::new(Fake::default()));
        broker.add_view("notes", Box::new(view.clone()));
        assert!(sealed_runs(&broker.pump()).is_empty());
        assert!(
            said_no(&view, 1).contains("only an app's plugin has a sealed module of the app run"),
            "{}",
            said_no(&view, 1)
        );
    }

    #[test]
    fn what_is_not_a_sealed_run_is_refused_in_words_and_never_reaches_a_host() {
        use psibase_client_plugin::host::{MAX_SEALED_INPUT, MAX_SEALED_RECORDS};
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let cases = vec![
            sealed(1, "", "sum", vec![], b""),
            sealed(2, "a/b", "sum", vec![], b""),
            sealed(3, "../home", "sum", vec![], b""),
            sealed(4, "Upper", "sum", vec![], b""),
            sealed(5, &"n".repeat(65), "sum", vec![], b""),
            sealed(6, "amounts", "", vec![], b""),
            sealed(7, "amounts", "Sum", vec![], b""),
            sealed(8, "amounts", "2sum", vec![], b""),
            sealed(9, "amounts", &"m".repeat(65), vec![], b""),
            sealed(
                10,
                "amounts",
                "sum",
                vec![vec![]; MAX_SEALED_RECORDS + 1],
                b"",
            ),
            sealed(11, "amounts", "sum", vec![vec![0; MAX_SEALED_INPUT]], b"x"),
            Envelope {
                body: vec![1, 2, 3],
                ..sealed(12, "amounts", "sum", vec![], b"")
            },
            sealed(13, "amounts", "sUm", vec![], b""),
            sealed(14, "amounts", "sum-all", vec![], b""),
        ];
        let count = cases.len() as u64;
        for case in cases {
            notes.send_next(case);
        }
        notes.send_next(sealed(
            20,
            &"n".repeat(64),
            &"m".repeat(64),
            vec![vec![]; MAX_SEALED_RECORDS],
            b"",
        ));
        notes.send_next(sealed(
            21,
            "amounts",
            "sum",
            vec![vec![0; MAX_SEALED_INPUT - 1]],
            b"x",
        ));
        notes.send_next(sealed(0, "amounts", "sum", vec![], b""));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let refused = broker.counters.refused;
        assert_eq!(sealed_runs(&broker.pump()).len(), 2);
        assert_eq!(broker.counters.refused, refused + count + 1);
        for local in 1..=count {
            assert!(
                said_no(&notes, local).starts_with("host: sealed_run: "),
                "request {local}: {}",
                said_no(&notes, local)
            );
        }

        let mut broker = Broker::new("", "c");
        let notes = Fake::default();
        notes.send_next(sealed(1, "amounts", "sum", vec![], b""));
        broker.add_plugin("notes", Box::new(notes.clone()));
        assert!(sealed_runs(&broker.pump()).is_empty());
        assert!(
            said_no(&notes, 1).starts_with("not-signed-in"),
            "{}",
            said_no(&notes, 1)
        );
    }

    /// THE HOST'S OWN SHELL ASKS AS THE DOCK'S APP AND AS NO OTHER (in a terminal: the cli supervisor's
    /// Settings, which is Home's settings there).
    /// FAULTS CAUGHT (planted, seen to fail here, taken out): the shell given any app it names (Settings
    /// asking as another app is answered); the name rule not applied to the shell; nobody signed in taken.
    #[test]
    fn the_shell_has_the_docks_data_sealed_and_opened_and_no_other_apps() {
        let made = AppSealCall::of_the_shell("alice", DOCK_APP, true, "preferences", b"s".to_vec())
            .unwrap();
        assert_eq!(
            (
                made.user.as_str(),
                made.app.as_str(),
                made.open,
                made.name.as_str(),
                made.call
            ),
            ("alice", "home", true, "preferences", 0)
        );
        for other in ["notes", "tokens", "vault", "", "home/../notes", "Home"] {
            let why = AppSealCall::of_the_shell("alice", other, true, "preferences", vec![1])
                .unwrap_err();
            assert!(
                why.starts_with("host: ") && why.contains("no other app's"),
                "{other}: {why}"
            );
        }
        assert!(
            AppSealCall::of_the_shell("", DOCK_APP, true, "preferences", vec![1])
                .unwrap_err()
                .starts_with("not-signed-in")
        );
        assert!(AppSealCall::of_the_shell("alice", DOCK_APP, false, "a/b", vec![1]).is_err());
        assert!(AppSealCall::of_the_shell(
            "alice",
            DOCK_APP,
            false,
            "preferences",
            vec![0; psibase_client_plugin::host::MAX_SEAL + 1]
        )
        .is_err());
    }

    #[test]
    fn a_plugin_that_leaves_out_whom_it_serves_queues_only_its_own_apps_key_under_its_own_name() {
        // `notes`' plugin serves a request of shop's, and asks WITHOUT saying so (no `on_behalf_of`). The broker
        // then takes the call as notes' own: what is queued is NOTES' key, as notes, which only a transaction of
        // notes' own page ever carries. Nothing of shop's is queued, and shop could not have caused more than
        // notes may do by itself when it starts.
        let mut broker = Broker::new("alice", "c");
        let (view, shop, notes) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("shop", "open", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("notes", "open", 2)
        });
        broker.notify("shop", "poke", vec![]);
        broker.pump();
        assert_eq!(notes.last().origin.as_deref(), Some("shop"));
        notes.send_next(publish(7, 1));
        broker.notify("notes", "poke", vec![]);
        let calls: Vec<_> = broker
            .pump()
            .into_iter()
            .filter(|c| c.method == APP_PUBLISH)
            .collect();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.origin.as_str()))
                .collect::<Vec<_>>(),
            [("notes", "notes")]
        );
        // And naming a request that is NOT its own to serve (shop's call to the view's root) changes nothing:
        // it is taken as notes' own again, never as shop's.
        let mut broker = Broker::new("alice", "c");
        let (view, shop, notes) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("notes", Box::new(notes.clone()));
        view.send_next(request("shop", "open", 1));
        broker.add_view("shop", Box::new(view.clone()));
        broker.pump();
        let shops = shop.last().request;
        notes.send_next(Envelope {
            on_behalf_of: Some(shops),
            ..publish(8, 2)
        });
        broker.notify("notes", "poke", vec![]);
        let calls: Vec<_> = broker
            .pump()
            .into_iter()
            .filter(|c| c.method == APP_PUBLISH)
            .collect();
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.app.as_str(), c.origin.as_str()))
                .collect::<Vec<_>>(),
            [("notes", "notes")]
        );
    }

    fn public(request: u64, method: &str, label: &str) -> Envelope {
        Envelope {
            to: "host".into(),
            method: method.into(),
            request,
            body: psio::to_pssz(&(label.to_string(),)),
            ..Envelope::default()
        }
    }

    #[test]
    fn which_key_of_the_app_is_the_plugins_to_say_and_whose_app_never_is() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        notes.send_next(decap_with(1, AppKey::plain("enc")));
        notes.send_next(decap_with(2, AppKey::child("room", 7)));
        notes.send_next(decap_with(3, AppKey::first_contact()));
        notes.send_next(public(4, APP_PUB, "enc"));
        notes.send_next(public(5, APP_XPUB, "room"));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        let asked: Vec<AppKeyCall> = calls
            .iter()
            .map(|c| broker.app_keys(c.id).unwrap())
            .collect();
        assert!(asked
            .iter()
            .all(|a| a.app == "notes" && a.user == "alice" && !a.sign));
        assert_eq!(
            asked
                .iter()
                .map(|a| (a.key.clone(), a.public))
                .collect::<Vec<_>>(),
            [
                (AppKey::plain("enc"), false),
                (AppKey::child("room", 7), false),
                (AppKey::first_contact(), false),
                (AppKey::plain("enc"), true),
                (AppKey::extended("room"), true),
            ]
        );
        // A public key is asked with a label and nothing else: no item, no expected key.
        assert!(
            asked[3].items.is_empty() && asked[3].expected.is_empty() && asked[4].items.is_empty()
        );
    }

    #[test]
    fn a_key_that_is_not_one_of_the_kinds_or_a_label_that_is_not_a_label_never_reaches_a_host() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let long = "a".repeat(33);
        let cases: Vec<Envelope> = vec![
            decap_with(1, AppKey::plain("")),
            decap_with(2, AppKey::plain("Enc")),
            decap_with(3, AppKey::plain(&long)),
            decap_with(4, AppKey::plain(".enc")),
            // An extended key opens nothing itself: a CHILD of it does.
            decap_with(5, AppKey::extended("room")),
            decap_with(
                6,
                AppKey {
                    kind: 9,
                    ..AppKey::default()
                },
            ),
            // What a kind does not take is not carried along.
            decap_with(
                7,
                AppKey {
                    label: "enc".into(),
                    ..AppKey::root()
                },
            ),
            decap_with(
                8,
                AppKey {
                    child: 1,
                    ..AppKey::plain("enc")
                },
            ),
            decap_with(
                9,
                AppKey {
                    label: "x".into(),
                    ..AppKey::first_contact()
                },
            ),
            public(10, APP_PUB, ""),
            public(11, APP_XPUB, "a b"),
            public(12, APP_PUB, &long),
        ];
        let count = cases.len() as u64;
        for case in cases {
            notes.send_next(case);
        }
        broker.add_plugin("notes", Box::new(notes.clone()));
        assert!(broker.pump().is_empty(), "none of them reaches a host");
        for local in 1..=count {
            assert!(
                said_no(&notes, local).starts_with("host: "),
                "request {local}"
            );
        }
    }

    #[test]
    fn an_app_names_so_many_labels_in_a_session_and_one_more_is_refused_whatever_it_is_for() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let chat = Fake::default();
        for i in 0..MAX_APP_LABELS as u64 {
            // (The three uses of a label count as one label.)
            notes.send_next(match i % 3 {
                0 => public(i + 1, APP_PUB, &format!("l{i}")),
                1 => public(i + 1, APP_XPUB, &format!("l{i}")),
                _ => decap_with(i + 1, AppKey::child(&format!("l{i}"), i)),
            });
        }
        // A label already named, again and for another kind: not one more.
        notes.send_next(decap_with(100, AppKey::plain("l0")));
        notes.send_next(public(101, APP_XPUB, "l0"));
        // One more label: refused, for every kind of use.
        notes.send_next(public(102, APP_PUB, "more"));
        notes.send_next(decap_with(103, AppKey::plain("more")));
        // What needs no label is not counted.
        notes.send_next(decap_with(104, AppKey::first_contact()));
        notes.send_next(decap_with(105, AppKey::root()));
        // Another app has its own count.
        chat.send_next(public(1, APP_PUB, "more"));
        broker.add_plugin("notes", Box::new(notes.clone()));
        broker.add_plugin("chat", Box::new(chat.clone()));
        let calls = broker.pump();
        assert_eq!(
            calls.iter().filter(|c| c.app == "notes").count(),
            MAX_APP_LABELS + 4
        );
        assert_eq!(calls.iter().filter(|c| c.app == "chat").count(), 1);
        assert!(said_no(&notes, 102).contains("at most 32 labels"));
        assert!(said_no(&notes, 103).contains("at most 32 labels"));
    }

    #[test]
    fn a_keys_use_reaches_a_vault_only_through_the_broker_for_a_call_it_handed_out_and_once() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        notes.send_next(decap(1, vec![], vec![decap_item()]));
        notes.send_next(request("host", "query", 2));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        assert!(
            broker.app_keys(calls[0].id + 100).is_err(),
            "not a call of the broker's"
        );
        assert!(
            broker.app_keys(calls[1].id).is_err(),
            "a host call that is not a key's use"
        );
        assert!(broker.app_keys(calls[0].id).is_ok());
        assert!(broker.app_keys(calls[0].id).unwrap_err().contains("once"));
        // Answered (or given up): no longer wanted.
        notes.send_next(decap(3, vec![], vec![decap_item()]));
        let again = poke(&mut broker, "notes");
        broker.host_fail(again[0].id, "no");
        assert!(broker.app_keys(again[0].id).is_err());
    }

    #[test]
    fn a_keys_use_out_of_bounds_is_answered_by_the_broker_and_never_reaches_a_host() {
        let mut broker = Broker::new("alice", "c");
        let notes = Fake::default();
        let item = decap_item;
        let cases: Vec<(Envelope, &str)> = vec![
            (decap(1, vec![], vec![]), "nothing to do: no items"),
            (
                decap(2, vec![], vec![item(); MAX_APP_ITEMS + 1]),
                "at most 256 items",
            ),
            (
                decap(
                    3,
                    vec![],
                    vec![DecapItem {
                        context: vec![],
                        ..item()
                    }],
                ),
                "a context is 1 to 256 bytes",
            ),
            (
                decap(
                    4,
                    vec![],
                    vec![DecapItem {
                        context: vec![7; MAX_APP_CONTEXT + 1],
                        ..item()
                    }],
                ),
                "a context is 1 to 256 bytes",
            ),
            (
                decap(
                    5,
                    vec![],
                    vec![DecapItem {
                        eph: vec![2; 32],
                        ..item()
                    }],
                ),
                "one-time key is 33 bytes",
            ),
            // ONE bad item among good ones: the whole request is refused, nothing is done for the others.
            (
                decap(
                    6,
                    vec![],
                    vec![
                        item(),
                        DecapItem {
                            eph: vec![2; 34],
                            ..item()
                        },
                        item(),
                    ],
                ),
                "one-time key is 33 bytes",
            ),
            (
                decap(7, vec![1; 32], vec![item()]),
                "the expected key is 33 bytes, or empty",
            ),
            (
                Envelope {
                    to: "host".into(),
                    method: APP_SIGN.into(),
                    request: 8,
                    body: psio::to_pssz(&(
                        Vec::<u8>::new(),
                        vec![SignItem {
                            digest: vec![9; 33],
                            context: b"s/1".to_vec(),
                        }],
                    )),
                    ..Envelope::default()
                },
                "a digest is 32 bytes",
            ),
            (
                Envelope {
                    to: "host".into(),
                    method: APP_DECAP.into(),
                    request: 9,
                    body: vec![1, 2, 3],
                    ..Envelope::default()
                },
                "bad arguments",
            ),
        ];
        for (envelope, _) in &cases {
            notes.send_next(envelope.clone());
        }
        // The bounds themselves are taken.
        notes.send_next(decap(
            20,
            vec![3; 33],
            vec![
                DecapItem {
                    context: vec![7; MAX_APP_CONTEXT],
                    ..item()
                };
                MAX_APP_ITEMS
            ],
        ));
        broker.add_plugin("notes", Box::new(notes.clone()));
        let calls = broker.pump();
        assert_eq!(calls.len(), 1, "only the one within bounds came out");
        assert_eq!(
            broker.app_keys(calls[0].id).unwrap().items.len(),
            MAX_APP_ITEMS
        );
        for (envelope, why) in &cases {
            let said = said_no(&notes, envelope.request);
            assert!(
                said.starts_with("host: app_") && said.contains(why),
                "{}: {said}",
                envelope.request
            );
        }
        assert_eq!(broker.counters.refused, cases.len() as u64);
    }

    #[test]
    fn a_view_has_no_key_to_ask_for_nor_has_anybody_when_nobody_is_signed_in_and_a_notification_asks_nothing(
    ) {
        let mut broker = Broker::new("alice", "c");
        let (view, notes) = (Fake::default(), Fake::default());
        view.send_next(decap(1, vec![], vec![decap_item()]));
        // A notification: nobody to answer, so nothing to ask a vault.
        notes.send_next(decap(0, vec![], vec![decap_item()]));
        broker.add_plugin("notes", Box::new(notes.clone()));
        broker.add_view("notes", Box::new(view.clone()));
        assert!(broker.pump().is_empty());
        assert!(said_no(&view, 1).contains("only an app's plugin"));
        let mut nobody = Broker::new("", "c");
        let plugin = Fake::default();
        plugin.send_next(decap(1, vec![], vec![decap_item()]));
        nobody.add_plugin("notes", Box::new(plugin.clone()));
        assert!(nobody.pump().is_empty());
        assert_eq!(said_no(&plugin, 1), "not-signed-in: sign in first");
    }

    // ---- fuel ----

    /// alice's wallet view asks the wallet to send; the wallet submits one
    /// action. Returns what came out of the pump, and the wallet's request.
    fn a_send(broker: &mut Broker) -> (Fake, Fake, Vec<HostCall>) {
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        tokens.send_next(host_request(
            "submit",
            4,
            psio::to_pssz(&(action("transfer"),)),
            tokens.last().request,
        ));
        let calls = poke(broker, "tokens");
        (view, tokens, calls)
    }

    fn submitted(call: &HostCall) -> Vec<String> {
        assert_eq!(call.method, SUBMIT);
        submit_in(&call.body)
            .actions
            .iter()
            .map(|a| format!("{}.{}", a.service, a.method))
            .collect()
    }

    #[test]
    fn the_fuel_app_is_asked_before_a_transaction_is_signed_and_what_it_adds_goes_first_unasked() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        // Nothing is handed out yet: the fuel app's plugin is asked first,
        // by the broker, with a handle to add to.
        assert!(calls.is_empty());
        let asked = vserver.last();
        assert_eq!(
            (asked.from.as_str(), asked.method.as_str()),
            ("host", TOP_UP)
        );
        let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
        // It asks the wallet's plugin for the transfer (the wallet adds its
        // own service's action), and adds its own.
        vserver.send_next(Envelope {
            on_behalf_of: Some(asked.request),
            ..request("tokens", "refuel", 7)
        });
        poke(&mut broker, "vserver");
        let at_tokens = tokens.last();
        assert_eq!(
            (
                at_tokens.from.as_str(),
                at_tokens.method.as_str(),
                at_tokens.origin.as_deref()
            ),
            ("vserver", "refuel", Some("vserver"))
        );
        tokens.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(handle, action("transfer"))),
            at_tokens.request,
        ));
        poke(&mut broker, "tokens");
        assert_eq!(answer_to(&tokens, 5).method, "ok");
        vserver.send_next(host_request(
            "tx_add",
            8,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked.request,
        ));
        // A plugin that was not asked for this transaction adds nothing.
        let other = Fake::default();
        broker.add_plugin("symbol", Box::new(other.clone()));
        other.send_next(Envelope {
            to: "host".into(),
            method: "tx_add".into(),
            request: 2,
            body: psio::to_pssz(&(handle, action("grab"))),
            ..Envelope::default()
        });
        poke(&mut broker, "symbol");
        assert_eq!(answer_to(&other, 2).method, "error");
        vserver.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "vserver");
        assert_eq!(answer_to(&vserver, 8).method, "ok");
        // Handed out: the fuel actions first, then what was asked for; and
        // the user is not asked (their own view, their own service: what
        // was added for fuel does not count).
        assert_eq!(calls.len(), 1);
        assert_eq!(
            submitted(&calls[0]),
            ["tokens.transfer", "vserver.refresh_res", "tokens.transfer"]
        );
        assert!(!calls[0].confirm);
        // The host is told how many lead, and that it is under nobody's permission.
        assert_eq!((calls[0].fuel, calls[0].under), (2, None));
        assert_eq!(broker.open_transactions(), 0);
        // The transaction is the wallet's: its answer goes to the wallet.
        assert_eq!(
            (
                broker.host_applied(calls[0].id, applied(9)),
                answer_to(&tokens, 4).body
            ),
            (Ok(()), applied(9))
        );
    }

    #[test]
    fn a_fuel_app_that_fails_or_is_late_adds_nothing_and_the_transaction_goes_on() {
        // It answers with a failure: what it had added is dropped.
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert!(calls.is_empty());
        let asked = vserver.last();
        let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
        vserver.send_next(host_request(
            "tx_add",
            8,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked.request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "error".into(),
            body: psio::to_pssz(&"the node did not answer".to_string()),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "vserver");
        assert_eq!(submitted(&calls[0]), ["tokens.transfer"]);

        // It does not answer: after a few seconds the transaction goes on.
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert!(calls.is_empty());
        broker.expire(FUEL_TIMEOUT_MS - 1, 0);
        assert!(broker.pump().is_empty());
        broker.expire(FUEL_TIMEOUT_MS + 1, 0);
        let calls = broker.pump();
        assert_eq!(submitted(&calls[0]), ["tokens.transfer"]);
        // Its late answer is nobody's.
        vserver.send_next(Envelope {
            in_reply_to: Some(vserver.last().request),
            method: "ok".into(),
            ..Envelope::default()
        });
        assert!(poke(&mut broker, "vserver").is_empty());

        // It traps when asked.
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        vserver.0.borrow_mut().trap = true;
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(submitted(&calls[0]), ["tokens.transfer"]);
    }

    /// THE FUEL APP'S PLUGIN, STOPPED FOR A PASS, IS NOT STARTED AGAIN IN
    /// THAT PASS ([`MAX_IN_A_PASS`]), where the host starts a plugin when
    /// it is needed. It sends itself one notification more than a pass
    /// hands it and is ended; the wallet submits in the same pass. Nothing
    /// is loaded, and the transaction is handed out as it was asked for.
    #[test]
    fn a_fuel_app_whose_plugin_was_stopped_for_a_pass_is_not_started_again_in_it_and_the_transaction_goes_on(
    ) {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let (vserver, view, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let loads = Rc::new(RefCell::new(0));
        let count = loads.clone();
        broker.set_loader(Box::new(move |_| {
            *count.borrow_mut() += 1;
            Ok(Box::new(Fake::default()) as Box<dyn ModuleIo>)
        }));
        for _ in 0..=MAX_IN_A_PASS {
            vserver.send_next(Envelope {
                to: "vserver".into(),
                method: "again".into(),
                ..Envelope::default()
            });
        }
        tokens.send_next(host_request(
            "submit",
            4,
            psio::to_pssz(&(action("transfer"),)),
            tokens.last().request,
        ));
        // One pass: the fuel app's notifications, then the wallet's `submit`.
        broker.notify("vserver", "poke", vec![]);
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (
                *loads.borrow(),
                broker.has("vserver"),
                calls.iter().map(submitted).collect::<Vec<_>>(),
                broker
                    .log
                    .iter()
                    .filter(|line| line.ends_with(" pass"))
                    .cloned()
                    .collect::<Vec<_>>(),
            ),
            (
                0,
                false,
                vec![vec!["tokens.transfer".to_string()]],
                vec![
                    "vserver to vserver: not delivered: 4096 messages were for vserver in this pass"
                        .to_string(),
                    "vserver stopped: more than 4096 messages were for it in one pass".to_string(),
                ],
            )
        );
    }

    /// WHAT LEADS A TRANSACTION FOR FUEL HOLDS NO ACCOUNT-CONTROL SERVICE'S
    /// ACTION. The fuel app's plugin, asked `top_up`, calls another app's
    /// plugin, which adds an action to the handle it was passed; then the
    /// fuel app's plugin adds its own and answers. Two rounds, each with a
    /// broker of its own, compared as one table: what is handed out, how
    /// many of it lead (`fuel`), and what the broker's log says of fuel.
    ///   - It calls the wallet, which adds its `transfer`: both lead,
    ///     counted, and the log names them.
    ///   - It calls accounts, which adds the action of the service it
    ///     fronts: NOTHING leads, the fuel app's own action neither. The
    ///     person's transaction is handed out as it was asked for, as
    ///     after a top-up that failed, and the log says which service.
    #[test]
    fn what_the_fuel_apps_plugins_add_leads_only_when_it_holds_no_account_control_services_action()
    {
        let mut seen = Vec::new();
        for (called, asks, adds) in [
            ("tokens", "refuel", action("transfer")),
            ("accounts", "set_code", for_service("setcode", "setCode")),
        ] {
            let mut broker = Broker::new("alice", "c");
            broker.set_fuel_app("vserver");
            let (vserver, accounts) = (Fake::default(), Fake::default());
            broker.add_plugin("vserver", Box::new(vserver.clone()));
            broker.add_plugin("accounts", Box::new(accounts.clone()));
            let (_view, tokens, _calls) = a_send(&mut broker);
            let asked = vserver.last();
            let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
            let callee = if called == "tokens" {
                &tokens
            } else {
                &accounts
            };
            vserver.send_next(Envelope {
                on_behalf_of: Some(asked.request),
                ..request(called, asks, 7)
            });
            poke(&mut broker, "vserver");
            callee.send_next(host_request(
                "tx_add",
                5,
                psio::to_pssz(&(handle, adds)),
                callee.last().request,
            ));
            poke(&mut broker, called);
            vserver.send_next(host_request(
                "tx_add",
                8,
                psio::to_pssz(&(handle, action("refresh_res"))),
                asked.request,
            ));
            vserver.send_next(Envelope {
                in_reply_to: Some(asked.request),
                method: "ok".into(),
                ..Envelope::default()
            });
            let calls = poke(&mut broker, "vserver");
            let handed_out = match calls.as_slice() {
                [call] => format!(
                    "[{}] with {} leading",
                    submitted(call).join(" + "),
                    call.fuel
                ),
                calls => format!("{} host calls", calls.len()),
            };
            let said: Vec<&str> = broker
                .log
                .iter()
                .map(String::as_str)
                .filter(|line| line.starts_with("fuel: "))
                .collect();
            seen.push(format!(
                "{called}: handed out {handed_out}; said [{}]",
                said.join(" | ")
            ));
        }
        assert_eq!(
            seen,
            [
                "tokens: handed out [tokens.transfer + vserver.refresh_res + tokens.transfer] with 2 leading; \
                 said [fuel: tokens.transfer + vserver.refresh_res added before tokens's transaction]",
                "accounts: handed out [tokens.transfer] with 0 leading; \
                 said [fuel: the fuel app's plugins added an action of setcode: nothing is added in front of tokens's transaction]",
            ]
        );
    }

    #[test]
    fn the_fuel_app_is_not_asked_about_its_own_transactions_nor_when_it_has_no_plugin() {
        // Its own transaction: no question (it would be asking itself).
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        vserver.send_next(Envelope {
            to: "host".into(),
            method: "submit".into(),
            request: 4,
            body: psio::to_pssz(&(action("buy_disk"),)),
            ..Envelope::default()
        });
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let calls = broker.pump();
        assert_eq!(submitted(&calls[0]), ["vserver.buy_disk"]);
        assert!(vserver.seen().iter().all(|e| e.method != TOP_UP));

        // No plugin to load: said once, and nobody is asked again.
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let loads = Rc::new(RefCell::new(0));
        let count = loads.clone();
        broker.set_loader(Box::new(move |service| {
            *count.borrow_mut() += 1;
            anyhow::bail!("{service} has no client plugin")
        }));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(submitted(&calls[0]), ["tokens.transfer"]);
        assert_eq!(broker.fuel_app(), None);
        assert_eq!(
            broker
                .log
                .iter()
                .filter(|line| line.contains("fuel is not kept up"))
                .count(),
            1
        );
        tokens.send_next(host_request(
            "submit",
            6,
            psio::to_pssz(&(action("transfer"),)),
            0,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls.len(), 1);
        assert_eq!(*loads.borrow(), 1);

        // No fuel app named: as before.
        let mut broker = Broker::new("alice", "c");
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(submitted(&calls[0]), ["tokens.transfer"]);
    }

    /// The wallet sends a transfer once more, as its request `number`:
    /// what came out of the pump.
    fn sends_again(broker: &mut Broker, tokens: &Fake, number: u64) -> Vec<HostCall> {
        tokens.send_next(host_request(
            "submit",
            number,
            psio::to_pssz(&(action("transfer"),)),
            0,
        ));
        poke(broker, "tokens")
    }

    /// The lines of the broker's log that say fuel is not kept up.
    fn said_of_fuel(broker: &Broker) -> Vec<String> {
        broker
            .log
            .iter()
            .filter(|line| line.contains("fuel is not kept up"))
            .cloned()
            .collect()
    }

    /// NOT FETCHED NOW IS NOT "HAS NO PLUGIN". The loader says of the fuel
    /// app's plugin that its fetch got no answer about the file
    /// ([`not_now`]): the transaction goes on as it was, AND THE FUEL APP
    /// STAYS NAMED. At the next transaction the loader is asked again; it
    /// gives the plugin, which is started and asked `top_up`, and nothing
    /// is handed out before it answers. THE FAULT: a fuel app dropped for
    /// the whole session because one fetch met a node that was not there.
    #[test]
    fn a_fuel_app_not_fetched_now_is_asked_for_again_at_the_next_transaction() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        let (loads, given) = (Rc::new(RefCell::new(0)), vserver.clone());
        let count = loads.clone();
        broker.set_loader(Box::new(move |_| {
            *count.borrow_mut() += 1;
            match *count.borrow() {
                1 => Err(not_now(anyhow::anyhow!("the node was not reached"))),
                _ => Ok(Box::new(given.clone()) as Box<dyn ModuleIo>),
            }
        }));
        let (_view, tokens, calls) = a_send(&mut broker);
        let first = (
            calls
                .iter()
                .map(|call| (submitted(call), call.fuel))
                .collect::<Vec<_>>(),
            broker.fuel_app().map(str::to_string),
            *loads.borrow(),
        );
        let calls = sends_again(&mut broker, &tokens, 6);
        let asked = vserver
            .seen()
            .iter()
            .filter(|envelope| envelope.method == TOP_UP)
            .count();
        assert_eq!(
            (first, calls.len(), *loads.borrow(), asked),
            (
                (
                    vec![(vec!["tokens.transfer".to_string()], 0)],
                    Some("vserver".to_string()),
                    1
                ),
                0,
                2,
                1
            )
        );
    }

    /// SAID ONCE, ASKED FOR EACH TIME. The loader cannot fetch the fuel
    /// app's plugin now, at any of eleven transactions: each is handed out
    /// as it was, the loader is asked at each, the app stays named, AND THE
    /// LOG SAYS SO ONCE. THE FAULT: a line for every transaction a person
    /// sends while the node is away.
    #[test]
    fn ten_transactions_while_the_fuel_app_is_not_fetched_now_say_so_once() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let loads = Rc::new(RefCell::new(0));
        let count = loads.clone();
        broker.set_loader(Box::new(move |_| {
            *count.borrow_mut() += 1;
            Err(not_now(anyhow::anyhow!("the node was not reached")))
        }));
        let (_view, tokens, mut calls) = a_send(&mut broker);
        for number in 6..16 {
            calls.extend(sends_again(&mut broker, &tokens, number));
        }
        let as_they_were = calls
            .iter()
            .filter(|call| submitted(call) == ["tokens.transfer"] && call.fuel == 0)
            .count();
        assert_eq!(
            (
                as_they_were,
                *loads.borrow(),
                said_of_fuel(&broker).len(),
                broker.fuel_app()
            ),
            (11, 11, 1, Some("vserver"))
        );
    }

    /// WHAT IS SAID NAMES WHY, NOT "HAS NO CLIENT PLUGIN". The loader's
    /// error says, outermost, that the app has no client plugin (as the
    /// terminal's loader words every failure) and, innermost, what the
    /// fetch met. The one line names the fuel app, says that its plugin
    /// cannot be fetched, gives THE INNERMOST CAUSE and says that it is
    /// asked for again. THE FAULT: "has no client plugin" said of an app
    /// whose plugin a node refused for the sign-in.
    #[test]
    fn what_is_said_of_a_fuel_app_not_fetched_now_names_the_innermost_cause() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        broker.set_loader(Box::new(|service| {
            let met = anyhow::anyhow!("{service}/client/client-plugin.wasm: 401 Unauthorized");
            Err(not_now(
                met.context(format!("{service} has no client plugin")),
            ))
        }));
        a_send(&mut broker);
        assert_eq!(
            said_of_fuel(&broker),
            ["fuel is not kept up while the fuel app vserver's client plugin cannot be fetched (vserver/client/client-plugin.wasm: 401 Unauthorized): it is asked for again at each transaction"]
        );
    }

    /// "NO SUCH FILE" STAYS WHAT IT WAS, also after "not now". The loader
    /// cannot fetch the fuel app's plugin now; at the next transaction it
    /// says that the app has none. Then the app is dropped as ever: nobody
    /// is named, the loader is not asked a third time, and that is said in
    /// the words it always was, once, after the one line of "not now"
    /// (whose words another test holds). THE FAULT: an app without a
    /// plugin asked for at every transaction; its sentence swallowed by the
    /// one said before it.
    #[test]
    fn a_fuel_app_not_fetched_now_and_then_without_a_plugin_is_dropped_as_ever() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let loads = Rc::new(RefCell::new(0));
        let count = loads.clone();
        broker.set_loader(Box::new(move |service| {
            *count.borrow_mut() += 1;
            let lost = anyhow::anyhow!("no connection");
            match *count.borrow() {
                1 => Err(not_now(lost.context(format!("{service} was not fetched")))),
                _ => anyhow::bail!("{service} has no client plugin"),
            }
        }));
        let (_view, tokens, _calls) = a_send(&mut broker);
        let after_one = broker.fuel_app().map(str::to_string);
        sends_again(&mut broker, &tokens, 6);
        let after_two = broker.fuel_app().map(str::to_string);
        sends_again(&mut broker, &tokens, 7);
        let said = said_of_fuel(&broker);
        assert_eq!(
            (after_one, after_two, *loads.borrow(), said.len(), said.last().map(String::as_str)),
            (
                Some("vserver".to_string()),
                None,
                2,
                2,
                Some("fuel is not kept up: the fuel app vserver has no client plugin here (vserver has no client plugin)")
            )
        );
    }

    /// THE MARK CHANGES NO WORD. A plugin addresses an app whose plugin is
    /// not started, and the loader's error is marked "not now": the caller
    /// is refused in the loader's words, whole, exactly as with the same
    /// error unmarked. THE FAULT: a mark that shows in what a plugin is told.
    #[test]
    fn a_loaders_error_marked_not_fetched_now_is_told_word_for_word() {
        let told = |marked: bool| {
            let mut broker = Broker::new("alice", "c");
            broker.set_loader(Box::new(move |service| {
                let error =
                    anyhow::anyhow!("{service}/client/client-plugin.wasm: 503 Service Unavailable")
                        .context(format!("{service} has no client plugin"));
                Err(match marked {
                    true => not_now(error),
                    false => error,
                })
            }));
            let tokens = Fake::default();
            tokens.send_next(request("shop", "price", 1));
            broker.add_plugin("tokens", Box::new(tokens.clone()));
            broker.pump();
            said_no(&tokens, 1)
        };
        let words =
            "shop has no client plugin: shop/client/client-plugin.wasm: 503 Service Unavailable";
        assert_eq!(
            (told(true), told(false)),
            (words.to_string(), words.to_string())
        );
    }

    // ---- a decision in another app's own view ----

    /// tokens's view asks tokens, which asks profiles; profiles has no
    /// permission on record, asks for its view to be presented and answers
    /// `needs-user` at once.
    fn asked() -> (Broker, Fake, Fake, Fake, u64, HostCall) {
        let mut broker = Broker::new("bob", "c");
        let (view, tokens, profiles) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("profiles", Box::new(profiles.clone()));
        view.send_next(request("tokens", "profile_of", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        tokens.send_next(Envelope {
            on_behalf_of: Some(tokens.last().request),
            ..request("profiles", "profile", 2)
        });
        poke(&mut broker, "tokens");
        let at_profiles = profiles.last().request;
        profiles.send_next(host_request(
            "present",
            1,
            psio::to_pssz(&("request".to_string(), "r7".to_string())),
            at_profiles,
        ));
        profiles.send_next(Envelope {
            in_reply_to: Some(at_profiles),
            method: "error".into(),
            body: psio::to_pssz(&"needs-user: profiles r7: decide in Profiles".to_string()),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "profiles");
        assert_eq!(calls.len(), 1);
        let call = calls.into_iter().next().unwrap();
        (broker, view, tokens, profiles, at_profiles, call)
    }

    #[test]
    fn a_plugin_has_its_own_view_presented_and_the_broker_says_who_asked() {
        let (mut broker, view, tokens, profiles, at_profiles, call) = asked();
        assert_eq!(call.method, PRESENT);
        let shown: Presentation = psio::from_pssz(&call.body).unwrap();
        assert_eq!(
            shown,
            Presentation {
                app: "profiles".into(),
                route: "request".into(),
                request: "r7".into(),
                asker: "tokens".into(),
                origin: "tokens".into()
            },
            "whose view, and for whom: the broker's own record, not a claim"
        );
        // The caller has no answer yet: its request waits for the decision.
        // It, and the view whose request it was serving, are told that
        // their own clocks do not run meanwhile, and nothing else.
        let about = |module: &Fake, request: u64| -> Vec<String> {
            module
                .seen()
                .iter()
                .filter(|e| e.in_reply_to == Some(request))
                .map(|e| e.method.clone())
                .collect()
        };
        assert_eq!(about(&tokens, 2), ["held"]);
        assert_eq!(about(&view, 1), ["held"]);
        broker.host_reply(call.id, "ok", vec![]);
        // The decision is made: the original call is delivered once more,
        // as it was, under the same number, from the same sender.
        profiles.send_next(Envelope {
            to: "host".into(),
            method: "dismiss".into(),
            body: psio::to_pssz(&("r7".to_string(),)),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "profiles");
        assert_eq!(
            calls.iter().map(|c| c.method.as_str()).collect::<Vec<_>>(),
            [DISMISS]
        );
        let again = profiles
            .seen()
            .into_iter()
            .rev()
            .find(|e| e.method == "profile")
            .unwrap();
        assert_eq!(
            (
                again.request,
                again.from.as_str(),
                again.origin.as_deref(),
                again.body.as_slice()
            ),
            (at_profiles, "tokens", Some("tokens"), &[7u8][..])
        );
        assert_eq!(
            profiles
                .seen()
                .iter()
                .filter(|e| e.method == "profile")
                .count(),
            2
        );
        // Its answer now is the caller's answer.
        profiles.send_next(Envelope {
            in_reply_to: Some(at_profiles),
            method: "ok".into(),
            body: vec![42],
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        assert_eq!(answer_to(&tokens, 2).body, [42]);
    }

    #[test]
    fn a_second_needs_user_is_the_callers_answer_and_one_without_a_presentation_is_at_once() {
        let (mut broker, _view, tokens, profiles, at_profiles, _call) = asked();
        profiles.send_next(Envelope {
            to: "host".into(),
            method: "dismiss".into(),
            body: psio::to_pssz(&("r7".to_string(),)),
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        // Delivered once more, the plugin says needs-user again: not a loop.
        profiles.send_next(Envelope {
            in_reply_to: Some(at_profiles),
            method: "error".into(),
            body: psio::to_pssz(&"needs-user: profiles r8: decide in Profiles".to_string()),
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        let reply = answer_to(&tokens, 2);
        assert_eq!(reply.method, "error");
        assert!(psio::from_pssz::<String>(&reply.body)
            .unwrap()
            .starts_with("needs-user: profiles r8"));

        // No presentation open (the host could not show one; or a client
        // where presenting means leaving): the caller is told at once, and
        // asks again after the user decided.
        let mut broker = Broker::new("bob", "c");
        let (view, profiles) = (Fake::default(), Fake::default());
        broker.add_plugin("profiles", Box::new(profiles.clone()));
        view.send_next(request("profiles", "x", 1));
        broker.add_view("profiles", Box::new(view.clone()));
        broker.pump();
        profiles.send_next(Envelope {
            in_reply_to: Some(profiles.last().request),
            method: "error".into(),
            body: psio::to_pssz(&"needs-user: profiles r1: decide".to_string()),
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        assert_eq!(answer_to(&view, 1).method, "error");
    }

    /// Everything `module` was sent about its request `request`.
    fn about(module: &Fake, request: u64) -> Vec<String> {
        module
            .seen()
            .iter()
            .filter(|e| e.in_reply_to == Some(request))
            .map(|e| e.method.clone())
            .collect()
    }
    fn refusal(text: &str, to: u64) -> Envelope {
        Envelope {
            in_reply_to: Some(to),
            method: "error".into(),
            body: psio::to_pssz(&text.to_string()),
            ..Envelope::default()
        }
    }
    fn dismiss(request: &str) -> Envelope {
        Envelope {
            to: "host".into(),
            method: "dismiss".into(),
            body: psio::to_pssz(&(request.to_string(),)),
            ..Envelope::default()
        }
    }
    const NEEDS_R7: &str = "needs-user: profiles r7: decide in Profiles";

    /// tokens's view asks tokens, which asks profiles (as [`asked`]),
    /// and profiles has asked for nothing yet. Returns the request
    /// profiles serves.
    fn asking(broker: &mut Broker) -> (Fake, Fake, Fake, u64) {
        let (view, tokens, profiles) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("profiles", Box::new(profiles.clone()));
        view.send_next(request("tokens", "profile_of", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        tokens.send_next(Envelope {
            on_behalf_of: Some(tokens.last().request),
            ..request("profiles", "profile", 2)
        });
        poke(broker, "tokens");
        let at_profiles = profiles.last().request;
        (view, tokens, profiles, at_profiles)
    }
    fn present_r7(serving: u64) -> Envelope {
        host_request(
            "present",
            1,
            psio::to_pssz(&("request".to_string(), "r7".to_string())),
            serving,
        )
    }
    fn delivered(profiles: &Fake) -> usize {
        profiles
            .seen()
            .iter()
            .filter(|e| e.method == "profile")
            .count()
    }

    #[test]
    fn a_view_the_host_could_not_show_holds_nothing_and_the_refusal_is_the_callers_answer() {
        // THE DOCUMENTED ORDER: the plugin awaits `present`, hears that the
        // view was not shown, and only then refuses its caller.
        let mut broker = Broker::new("bob", "c");
        let (view, tokens, profiles, at_profiles) = asking(&mut broker);
        profiles.send_next(present_r7(at_profiles));
        let calls = poke(&mut broker, "profiles");
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.method.as_str(), c.notification))
                .collect::<Vec<_>>(),
            [(PRESENT, false)]
        );
        // The host could not show it: the presentation is over, then the plugin hears.
        broker.presentation_undecided("profiles", "r7");
        broker.host_fail(calls[0].id, "host: no view can be shown now");
        poke(&mut broker, "profiles");
        assert_eq!(
            answer_to(&profiles, 1).method,
            "error",
            "the plugin's present failed"
        );
        profiles.send_next(refusal(NEEDS_R7, at_profiles));
        poke(&mut broker, "profiles");
        // Straight to the caller: nobody was told to wait, nothing was delivered again.
        assert_eq!(about(&tokens, 2), ["error"]);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&tokens, 2).body).unwrap(),
            NEEDS_R7
        );
        assert!(
            about(&view, 1).is_empty(),
            "the view's own request is not held: {:?}",
            about(&view, 1)
        );
        assert_eq!(delivered(&profiles), 1);
        // The request is decided later, elsewhere: `dismiss` for it is harmless.
        profiles.send_next(dismiss("r7"));
        let calls = poke(&mut broker, "profiles");
        assert_eq!(
            calls
                .iter()
                .map(|c| (c.method.as_str(), c.notification))
                .collect::<Vec<_>>(),
            [(DISMISS, true)]
        );
        assert_eq!(delivered(&profiles), 1, "nothing is delivered again");
        assert_eq!(about(&tokens, 2), ["error"]);
    }

    #[test]
    fn a_refusal_parked_before_the_host_said_it_could_not_show_the_view_is_released_as_it_was_once_and_nothing_is_replayed(
    ) {
        // THE OTHER ORDER: the plugin refuses its caller without waiting
        // for `present`'s answer ([`asked`]): the refusal is parked, the
        // chain is told `held`. Then the host says the view was not shown.
        let (mut broker, view, tokens, profiles, _at_profiles, call) = asked();
        assert_eq!(
            (about(&tokens, 2), about(&view, 1)),
            (vec!["held".to_string()], vec!["held".to_string()])
        );
        broker.presentation_undecided("profiles", "r7");
        broker.host_fail(call.id, "host: no view can be shown now");
        poke(&mut broker, "profiles");
        // The parked refusal is the caller's answer, as the plugin sent it, once.
        assert_eq!(about(&tokens, 2), ["held", "error"]);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&tokens, 2).body).unwrap(),
            NEEDS_R7
        );
        // The plugin's handler did not run a second time.
        assert_eq!(delivered(&profiles), 1, "nothing is delivered again");
        // The view's request is a request between modules again, timed from now.
        broker.expire(REQUEST_TIMEOUT_MS - 1, 0);
        assert_eq!(about(&view, 1), ["held"]);
        broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&view, 1).body).unwrap(),
            "timed out"
        );
        // Said again, or for a pair that was never open: nothing.
        let before = (
            tokens.seen().len(),
            profiles.seen().len(),
            view.seen().len(),
        );
        broker.presentation_undecided("profiles", "r7");
        broker.presentation_undecided("profiles", "never");
        broker.presentation_undecided("nobody", "r7");
        broker.end_presentation("profiles", "never");
        broker.end_presentation("nobody", "r7");
        assert!(broker.pump().is_empty());
        assert_eq!(
            (
                tokens.seen().len(),
                profiles.seen().len(),
                view.seen().len()
            ),
            before
        );
    }

    #[test]
    fn a_view_the_host_shows_still_holds_the_caller_until_the_decision_in_either_order() {
        // Awaited: the host says ok, THEN the plugin refuses: held.
        let mut broker = Broker::new("bob", "c");
        let (view, tokens, profiles, at_profiles) = asking(&mut broker);
        profiles.send_next(present_r7(at_profiles));
        let calls = poke(&mut broker, "profiles");
        broker.host_reply(calls[0].id, "ok", vec![]);
        poke(&mut broker, "profiles");
        profiles.send_next(refusal(NEEDS_R7, at_profiles));
        poke(&mut broker, "profiles");
        assert_eq!(
            (about(&tokens, 2), about(&view, 1)),
            (vec!["held".to_string()], vec!["held".to_string()])
        );
        broker.expire(10 * 60_000, 0);
        assert_eq!(
            about(&tokens, 2),
            ["held"],
            "nobody timed out while the user decides"
        );
        // The decision: delivered once more (a decision WAS made: the plugin's answer now is another).
        broker.set_now(10 * 60_000);
        profiles.send_next(dismiss("r7"));
        poke(&mut broker, "profiles");
        assert_eq!(delivered(&profiles), 2);
        profiles.send_next(Envelope {
            in_reply_to: Some(at_profiles),
            method: "ok".into(),
            body: vec![42],
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        assert_eq!(answer_to(&tokens, 2).body, [42]);
    }

    /// shop's view asks shop's plugin, which asks tokens's (a payment):
    /// a chain that ANOTHER app's view started. Returns what tokens serves.
    fn across(broker: &mut Broker) -> (Fake, Fake, Fake, u64) {
        let (shop_view, shop, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        shop_view.send_next(request("shop", "buy", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("tokens", "request_payment", 2)
        });
        poke(broker, "shop");
        let at_tokens = tokens.last().request;
        (shop_view, shop, tokens, at_tokens)
    }
    const NEEDS_R9: &str = "needs-user: tokens r9: shop asks a payment";
    fn present_r9(serving: u64) -> Envelope {
        host_request(
            "present",
            1,
            psio::to_pssz(&("request".to_string(), "r9".to_string())),
            serving,
        )
    }

    #[test]
    fn a_host_that_shows_own_views_only_is_never_given_a_presentation_for_another_apps_chain_and_no_answer_of_its_can_hold_the_asker(
    ) {
        // Each order of the plugin's two messages, and every answer a host
        // could give (or none): the asker has the refusal with the id at
        // once, nobody is told to wait, nothing is delivered again.
        for refuses_first in [false, true] {
            for host_says in [
                "nothing",
                "ok",
                "error",
                "next",
                "garbage",
                "ok-twice",
                "to-every-id",
            ] {
                let case = format!("refuses first: {refuses_first}; the host says {host_says}");
                let mut broker = Broker::new("bob", "c");
                broker.set_presents_own_only(true);
                let (shop_view, shop, tokens, at_tokens) = across(&mut broker);
                tokens.send_next(present_r9(at_tokens));
                if refuses_first {
                    tokens.send_next(refusal(NEEDS_R9, at_tokens));
                }
                let calls = poke(&mut broker, "tokens");
                // The host is TOLD (to tell open views of tokens that a request waits): nothing to answer.
                assert_eq!(calls.len(), 1, "{case}");
                let told = &calls[0];
                assert_eq!(
                    (
                        told.method.as_str(),
                        told.id,
                        told.notification,
                        told.app.as_str(),
                        told.origin.as_str()
                    ),
                    (PRESENT, 0, true, "tokens", "shop"),
                    "{case}"
                );
                assert_eq!(
                    psio::from_pssz::<Presentation>(&told.body).unwrap(),
                    Presentation {
                        app: "tokens".into(),
                        route: "request".into(),
                        request: "r9".into(),
                        asker: "shop".into(),
                        origin: "shop".into()
                    },
                    "{case}: who asked is the broker's own record"
                );
                // The plugin heard at once that its view was not shown.
                let heard = answer_to(&tokens, 1);
                assert_eq!(heard.method, "error", "{case}");
                assert!(
                    psio::from_pssz::<String>(&heard.body)
                        .unwrap()
                        .starts_with("host: "),
                    "{case}"
                );
                // Whatever the host now says, to that call or to any number.
                match host_says {
                    "ok" => broker.host_reply(told.id, "ok", vec![]),
                    "error" => broker.host_fail(told.id, "host: no"),
                    "next" => broker.host_reply(told.id, "next", vec![1, 2, 3]),
                    "garbage" => broker.host_reply(told.id, "present", vec![0xff; 40]),
                    "ok-twice" => {
                        broker.host_reply(told.id, "ok", vec![]);
                        broker.host_reply(told.id, "ok", vec![]);
                    }
                    "to-every-id" => {
                        for id in 0..64 {
                            if id != at_tokens && id != 1 && id != 2 {
                                broker.host_reply(id, "ok", vec![]);
                            }
                        }
                    }
                    _ => {}
                }
                poke(&mut broker, "tokens");
                if !refuses_first {
                    tokens.send_next(refusal(NEEDS_R9, at_tokens));
                    poke(&mut broker, "tokens");
                }
                assert_eq!(
                    about(&shop, 2),
                    ["error"],
                    "{case}: the asker is answered, and was never told to wait"
                );
                assert_eq!(
                    psio::from_pssz::<String>(&answer_to(&shop, 2).body).unwrap(),
                    NEEDS_R9,
                    "{case}"
                );
                assert!(
                    about(&shop_view, 1).is_empty(),
                    "{case}: the page's own call is not held: {:?}",
                    about(&shop_view, 1)
                );
                assert_eq!(
                    tokens
                        .seen()
                        .iter()
                        .filter(|e| e.method == "request_payment")
                        .count(),
                    1,
                    "{case}: delivered again"
                );
                // No time of a decision anywhere: the page's call has a request's time, no more.
                broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
                assert_eq!(
                    psio::from_pssz::<String>(&answer_to(&shop_view, 1).body).unwrap(),
                    "timed out",
                    "{case}"
                );
                // The user decides later in tokens's own page: its `dismiss` is harmless.
                tokens.send_next(dismiss("r9"));
                let calls = poke(&mut broker, "tokens");
                assert_eq!(
                    calls
                        .iter()
                        .map(|c| (c.method.as_str(), c.notification))
                        .collect::<Vec<_>>(),
                    [(DISMISS, true)],
                    "{case}"
                );
                assert_eq!(
                    tokens
                        .seen()
                        .iter()
                        .filter(|e| e.method == "request_payment")
                        .count(),
                    1,
                    "{case}"
                );
            }
        }
    }

    #[test]
    fn a_host_that_shows_own_views_only_still_presents_for_a_chain_the_apps_own_view_started_and_a_terminal_presents_across_apps(
    ) {
        // The app's own view started it (origin == the plugin's app): a real presentation, held until dismiss.
        let mut broker = Broker::new("bob", "c");
        broker.set_presents_own_only(true);
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "withdraw", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let at_tokens = tokens.last().request;
        tokens.send_next(present_r9(at_tokens));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (
                calls[0].method.as_str(),
                calls[0].notification,
                calls[0].origin.as_str()
            ),
            (PRESENT, false, "tokens")
        );
        broker.host_reply(calls[0].id, "ok", vec![]);
        poke(&mut broker, "tokens");
        tokens.send_next(refusal("needs-user: tokens r9: decide", at_tokens));
        poke(&mut broker, "tokens");
        assert_eq!(about(&view, 1), ["held"]);
        broker.expire(10 * 60_000, 0);
        assert_eq!(about(&view, 1), ["held"]);
        tokens.send_next(dismiss("r9"));
        poke(&mut broker, "tokens");
        assert_eq!(
            tokens
                .seen()
                .iter()
                .filter(|e| e.method == "withdraw")
                .count(),
            2,
            "decided: delivered once more"
        );

        // A host that did not say so (a terminal brings the view to the front): across apps it is a presentation, held.
        let mut broker = Broker::new("bob", "c");
        let (shop_view, shop, tokens, at_tokens) = across(&mut broker);
        tokens.send_next(present_r9(at_tokens));
        tokens.send_next(refusal(NEEDS_R9, at_tokens));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(
            (calls[0].method.as_str(), calls[0].notification),
            (PRESENT, false)
        );
        assert_eq!(
            (about(&shop, 2), about(&shop_view, 1)),
            (vec!["held".to_string()], vec!["held".to_string()])
        );
    }

    #[test]
    fn a_view_presents_nothing_and_a_presentation_that_never_ends_times_out() {
        let mut broker = Broker::new("bob", "c");
        let view = Fake::default();
        view.send_next(host_request(
            "present",
            1,
            psio::to_pssz(&("request".to_string(), "r1".to_string())),
            0,
        ));
        broker.add_view("tokens", Box::new(view.clone()));
        assert!(broker.pump().is_empty());
        assert_eq!(answer_to(&view, 1).method, "error");

        let (mut broker, _view, tokens, _profiles, _at, _call) = asked();
        broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
        assert!(
            tokens
                .seen()
                .iter()
                .all(|e| e.in_reply_to != Some(2) || e.method == "held"),
            "it waits longer than a call between modules"
        );
        broker.expire(PRESENTATION_TIMEOUT_MS + 2, 0);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&tokens, 2).body).unwrap(),
            "timed out"
        );
    }

    /// THE OPEN CALLS TO THE HOST ARE NAMED WITH THEIR METHODS, EACH UNTIL
    /// IT IS ANSWERED, and nothing else is: a request from one module to
    /// another is none (tokens's view asked tokens, tokens asked
    /// profiles). And A REQUEST THAT WAITS FOR A PERSON'S DECISION WAITS
    /// BESIDE THE HOST: when the host has answered the `present`, no call
    /// to the host is open for it, and the request is still parked.
    /// (Tokens asks the host for a wake of its own meanwhile: a second
    /// call, named after the first.) THE FAULTS: a list that names no
    /// call; one that names every open request; and a parked request that
    /// is not looked at.
    #[test]
    fn the_open_calls_to_the_host_are_named_and_a_request_parked_for_a_decision_waits_beside_it() {
        let (mut broker, _view, tokens, _profiles, _at_profiles, present) = asked();
        let presenting = (broker.open_host_calls(), broker.waits_beside_the_host());
        tokens.send_next(Envelope {
            to: "host".into(),
            method: "sleep".into(),
            request: 3,
            body: psio::to_pssz(&(4000u32,)),
            ..Envelope::default()
        });
        let sleep = poke(&mut broker, "tokens").remove(0);
        let both = broker.open_host_calls();
        broker.host_reply(present.id, "ok", vec![]);
        let presented = (broker.open_host_calls(), broker.waits_beside_the_host());
        broker.host_reply(sleep.id, "ok", vec![]);
        let named = |id: u64, method: &str| (id, method.to_string());
        assert_eq!(
            (presenting, both, presented, broker.open_host_calls()),
            (
                (vec![named(present.id, "present")], true),
                vec![named(present.id, "present"), named(sleep.id, "sleep")],
                (vec![named(sleep.id, "sleep")], true),
                vec![]
            )
        );
    }

    /// A CALL THAT WAITS FOR A PLUGIN THE HOST LOADS WAITS BESIDE THE HOST,
    /// from the call until the host has said that the plugin is there.
    /// THE FAULT: the calls that wait for a plugin are not looked at.
    #[test]
    fn a_call_that_waits_for_a_plugin_the_host_loads_waits_beside_the_host() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
        let before = broker.waits_beside_the_host();
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 9)
        });
        poke(&mut broker, "exchange");
        let loading = broker.waits_beside_the_host();
        broker.add_plugin("tokens", Box::new(Fake::echo()));
        broker.plugin_loaded("tokens", true);
        broker.pump();
        assert_eq!(
            (before, loading, broker.waits_beside_the_host()),
            (false, true, false)
        );
    }

    #[test]
    fn a_question_open_anywhere_moves_what_waits_and_never_the_life_of_what_was_offered() {
        let (mut broker, view, tokens, _profiles, _at_profiles, _call) = asked();
        // Beside what waits for the decision, a plain wait: tokens asks
        // profiles something else.
        tokens.send_next(request("profiles", "other", 3));
        poke(&mut broker, "tokens");
        // A question was open, on some terminal, for all of 31 minutes.
        let long = PRESENTATION_TIMEOUT_MS + 60_000;
        broker.expire(long - 2 * 60_000, long - 2 * 60_000);
        assert!(
            view.seen()
                .iter()
                .chain(tokens.seen().iter())
                .all(|e| e.method != "error"),
            "29 minutes: nothing is over"
        );
        broker.expire(long, 2 * 60_000);
        // What was offered is over on real time: the parked request and
        // the view's request it was made for.
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&tokens, 2).body).unwrap(),
            "timed out"
        );
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&view, 1).body).unwrap(),
            "timed out"
        );
        // The wait was moved by the question's time: it is not late.
        assert!(
            tokens.seen().iter().all(|e| e.in_reply_to != Some(3)),
            "a module's time to answer does not run while a person is asked"
        );
        broker.expire(long + REQUEST_TIMEOUT_MS - 1, 0);
        assert!(tokens.seen().iter().all(|e| e.in_reply_to != Some(3)));
        broker.expire(long + REQUEST_TIMEOUT_MS + 1, 0);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&tokens, 3).body).unwrap(),
            "timed out"
        );
    }

    #[test]
    fn while_the_user_decides_no_caller_in_the_chain_times_out_and_afterwards_each_is_timed_again()
    {
        let (mut broker, view, tokens, profiles, at_profiles, call) = asked();
        broker.host_reply(call.id, "ok", vec![]);
        // The user takes ten minutes. Neither tokens's request to
        // profiles nor the view's request to tokens (which is not parked
        // itself: it waits for tokens) is failed.
        broker.expire(10 * 60_000, 0);
        assert!(
            view.seen()
                .iter()
                .chain(tokens.seen().iter())
                .all(|e| e.method != "error"),
            "nobody timed out"
        );
        // Decided: delivered once more; profiles answers; tokens answers its view.
        broker.set_now(10 * 60_000);
        profiles.send_next(Envelope {
            to: "host".into(),
            method: "dismiss".into(),
            body: psio::to_pssz(&("r7".to_string(),)),
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        profiles.send_next(Envelope {
            in_reply_to: Some(at_profiles),
            method: "ok".into(),
            body: vec![42],
            ..Envelope::default()
        });
        poke(&mut broker, "profiles");
        assert_eq!(answer_to(&tokens, 2).body, [42]);
        // The view's request is a request between modules again: tokens
        // has a request's time from the decision on, no more.
        broker.expire(10 * 60_000 + REQUEST_TIMEOUT_MS - 1, 0);
        assert!(view.seen().iter().all(|e| e.method != "error"));
        broker.expire(10 * 60_000 + REQUEST_TIMEOUT_MS + 1, 0);
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&view, 1).body).unwrap(),
            "timed out"
        );
    }

    // ---- what the host is told for its own check: `under`, `fuel` ----

    /// shop's view asks shop's plugin, which asks tokens's, which is
    /// now serving `pay`. Returns the request tokens serves.
    fn a_checkout(broker: &mut Broker) -> (Fake, Fake, Fake, u64) {
        let (shop_view, shop, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("tokens", "pay", 2)
        });
        poke(broker, "shop");
        let serving = tokens.last().request;
        (shop_view, shop, tokens, serving)
    }

    #[test]
    fn under_is_said_only_when_the_permission_is_why_nobody_is_asked_and_never_with_confirm() {
        // An own transaction: neither.
        let mut broker = Broker::new("alice", "c");
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(
            (calls[0].confirm, calls[0].under, calls[0].fuel),
            (false, None, 0)
        );
        // One that crosses apps with no permission: asked, and under nobody's.
        let mut broker = Broker::new("alice", "c");
        let (_v, _shop, tokens, serving) = a_checkout(&mut broker);
        tokens.send_next(host_request(
            "submit",
            7,
            psio::to_pssz(&(action("transfer"),)),
            serving,
        ));
        let calls = poke(&mut broker, "tokens");
        assert_eq!((calls[0].confirm, calls[0].under), (true, None));
        // `submit_under` from the plugin's own app's view, its own
        // service's actions: it would not have been asked anyway, so it is
        // an own transaction to the host, not one under a permission.
        let mut broker = Broker::new("alice", "c");
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let body = psio::to_pssz(&(action("transfer"), "mine".to_string()));
        tokens.send_next(host_request("submit_under", 4, body, tokens.last().request));
        let calls = poke(&mut broker, "tokens");
        assert_eq!((calls[0].confirm, calls[0].under), (false, None));
    }

    #[test]
    fn under_is_the_brokers_word_for_the_plugin_that_submitted_whatever_the_plugin_wrote() {
        let mut broker = Broker::new("alice", "c");
        let (_v, _shop, tokens, serving) = a_checkout(&mut broker);
        // The permission's text names another service: it is text for the user's eyes, nothing more.
        let body = psio::to_pssz(&(action("transfer"), "auth-sig".to_string()));
        tokens.send_next(host_request("submit_under", 7, body, serving));
        let calls = poke(&mut broker, "tokens");
        assert_eq!(calls[0].under, Some(account("tokens")));
        assert_eq!(
            (calls[0].app.as_str(), calls[0].origin.as_str()),
            ("tokens", "shop")
        );
        assert!(!calls[0].confirm);
        let submit = submit_in(&calls[0].body);
        assert!(submit
            .actions
            .iter()
            .all(|a| a.service == account("tokens")));
    }

    #[test]
    fn fuel_counts_what_the_broker_itself_obtained_and_goes_with_under() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_v, _shop, tokens, serving) = a_checkout(&mut broker);
        let body = psio::to_pssz(&(action("transfer"), "shop: a payment".to_string()));
        tokens.send_next(host_request("submit_under", 7, body, serving));
        assert!(
            poke(&mut broker, "tokens").is_empty(),
            "the fuel app is asked first"
        );
        let asked = vserver.last();
        // The request is the broker's own: from the host, and its origin is
        // the fuel app, not the page that asked for the transaction.
        assert_eq!(
            (
                asked.from.as_str(),
                asked.method.as_str(),
                asked.origin.as_deref()
            ),
            ("host", TOP_UP, Some("vserver"))
        );
        let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
        // The plugin that asked for the transaction, serving the PAGE's
        // request (not the fuel app's), cannot add to the broker's
        // transaction; nor can the page's own plugin.
        tokens.send_next(host_request(
            "tx_add",
            8,
            psio::to_pssz(&(handle, action("grab"))),
            serving,
        ));
        poke(&mut broker, "tokens");
        assert_eq!(answer_to(&tokens, 8).method, "error");
        vserver.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked.request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "vserver");
        assert_eq!(
            submitted(&calls[0]),
            ["vserver.refresh_res", "tokens.transfer"]
        );
        assert_eq!(
            (calls[0].fuel, calls[0].under, calls[0].confirm),
            (1, Some(account("tokens")), false)
        );
    }

    #[test]
    fn fuel_is_zero_when_the_fuel_app_adds_nothing_fails_or_is_late() {
        for outcome in ["ok", "error", "late"] {
            let mut broker = Broker::new("alice", "c");
            broker.set_fuel_app("vserver");
            let vserver = Fake::default();
            broker.add_plugin("vserver", Box::new(vserver.clone()));
            let (_view, _tokens, calls) = a_send(&mut broker);
            assert!(calls.is_empty());
            let asked = vserver.last();
            let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
            let calls = if outcome == "late" {
                // It added, and then did not answer in time: nothing of it is in the transaction.
                vserver.send_next(host_request(
                    "tx_add",
                    3,
                    psio::to_pssz(&(handle, action("refresh_res"))),
                    asked.request,
                ));
                poke(&mut broker, "vserver");
                broker.expire(FUEL_TIMEOUT_MS + 1, 0);
                broker.pump()
            } else {
                if outcome == "error" {
                    vserver.send_next(host_request(
                        "tx_add",
                        3,
                        psio::to_pssz(&(handle, action("refresh_res"))),
                        asked.request,
                    ));
                }
                vserver.send_next(Envelope {
                    in_reply_to: Some(asked.request),
                    method: outcome.into(),
                    body: psio::to_pssz(&"no".to_string()),
                    ..Envelope::default()
                });
                poke(&mut broker, "vserver")
            };
            assert_eq!(submitted(&calls[0]), ["tokens.transfer"], "{outcome}");
            assert_eq!(calls[0].fuel, 0, "{outcome}");
        }
    }

    #[test]
    fn a_host_that_loads_plugins_itself_is_asked_once_for_the_fuel_apps_and_the_transaction_waits()
    {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        broker.set_host_loads(true);
        let (_view, tokens, calls) = a_send(&mut broker);
        // Not handed out: the host is asked to add the fuel app's plugin.
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (
                calls[0].method.as_str(),
                calls[0].notification,
                calls[0].from.as_str()
            ),
            (LOAD_FUEL, true, "host")
        );
        assert_eq!(
            psio::from_pssz::<String>(&calls[0].body).unwrap(),
            "vserver"
        );
        // A second transaction meanwhile waits too, and the host is not asked again.
        tokens.send_next(host_request(
            "submit",
            9,
            psio::to_pssz(&(action("burn"),)),
            0,
        ));
        assert!(poke(&mut broker, "tokens").is_empty());
        // The host added it: both go on, each asking the fuel app's plugin.
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        broker.fuel_loaded(true);
        assert!(broker.pump().is_empty());
        let asked: Vec<Envelope> = vserver
            .seen()
            .into_iter()
            .filter(|e| e.method == TOP_UP)
            .collect();
        assert_eq!(asked.len(), 2);
        let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked[0]);
        vserver.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked[0].request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(asked[0].request),
            method: "ok".into(),
            ..Envelope::default()
        });
        vserver.send_next(Envelope {
            in_reply_to: Some(asked[1].request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "vserver");
        assert_eq!(calls.len(), 2);
        assert_eq!(
            (submitted(&calls[0]), calls[0].fuel),
            (
                vec![
                    "vserver.refresh_res".to_string(),
                    "tokens.transfer".to_string()
                ],
                1
            )
        );
        assert_eq!(
            (submitted(&calls[1]), calls[1].fuel),
            (vec!["tokens.burn".to_string()], 0)
        );
    }

    #[test]
    fn a_host_that_cannot_add_the_fuel_apps_plugin_says_so_and_the_transaction_goes_on_without() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        broker.set_host_loads(true);
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(calls[0].method, LOAD_FUEL);
        broker.fuel_loaded(false);
        let calls = broker.pump();
        assert_eq!(
            (submitted(&calls[0]), calls[0].fuel),
            (vec!["tokens.transfer".to_string()], 0)
        );
        assert_eq!(
            broker.fuel_app(),
            None,
            "nobody is asked again in this session"
        );
        // The next one is handed out at once.
        tokens.send_next(host_request(
            "submit",
            9,
            psio::to_pssz(&(action("burn"),)),
            0,
        ));
        assert_eq!(poke(&mut broker, "tokens")[0].method, SUBMIT);
        // Said to have been added when it was not: the same.
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        broker.set_host_loads(true);
        a_send(&mut broker);
        broker.fuel_loaded(true);
        assert_eq!(broker.pump()[0].method, SUBMIT);
        assert_eq!(broker.fuel_app(), None);
    }

    // ---- who bills: the host's word, asked at the first transaction ----

    /// How often `plugin` was asked to top up.
    fn top_ups(plugin: &Fake) -> usize {
        plugin.seen().iter().filter(|e| e.method == TOP_UP).count()
    }

    /// The host calls of one pump, by their methods.
    fn methods(calls: &[HostCall]) -> Vec<&str> {
        calls.iter().map(|call| call.method.as_str()).collect()
    }

    /// Every line of the broker's log about fuel.
    fn all_said_of_fuel(broker: &Broker) -> Vec<&str> {
        broker
            .log
            .iter()
            .map(String::as_str)
            .filter(|line| line.starts_with("fuel"))
            .collect()
    }

    /// The transactions of one pump: each one's actions, and how many of
    /// them lead for fuel.
    fn each_submitted(calls: &[HostCall]) -> Vec<(Vec<String>, u32)> {
        calls
            .iter()
            .map(|call| (submitted(call), call.fuel))
            .collect()
    }

    /// One pump in words: the one transaction it handed out, or what else.
    fn handed_out(calls: &[HostCall]) -> String {
        match calls {
            [call] if call.method == SUBMIT => format!(
                "[{}] with {} leading",
                submitted(call).join(" + "),
                call.fuel
            ),
            calls => format!("host calls [{}]", methods(calls).join(" ")),
        }
    }

    /// WHO BILLS IS THE HOST'S TO SAY, ASKED AT THE FIRST TRANSACTION. No
    /// fuel app is named and the host said it answers. The first
    /// transaction is not handed out: the host is asked ([`WHO_BILLS`], a
    /// notification from the broker with an empty body), and a second
    /// transaction meanwhile waits without a second question. The host
    /// names `meter`: THAT app's plugin is asked `top_up` for both, what
    /// it adds leads, and the plugin of another billing app that is
    /// started here (`vserver`) is asked nothing. A third transaction
    /// asks the plugin and not the host: the answer is kept.
    #[test]
    fn the_host_is_asked_who_bills_once_and_the_app_it_names_is_asked_to_top_up() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let (meter, vserver) = (Fake::default(), Fake::default());
        broker.add_plugin("meter", Box::new(meter.clone()));
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(
            calls
                .iter()
                .map(|call| (
                    call.method.as_str(),
                    call.notification,
                    call.from.as_str(),
                    call.body.len()
                ))
                .collect::<Vec<_>>(),
            [(WHO_BILLS, true, "host", 0)]
        );
        assert!(sends_again(&mut broker, &tokens, 9).is_empty());
        broker.who_bills_said("meter");
        assert_eq!(
            (
                methods(&broker.pump()),
                top_ups(&meter),
                top_ups(&vserver),
                broker.fuel_app()
            ),
            (vec![], 2, 0, Some("meter"))
        );
        let asked: Vec<Envelope> = meter
            .seen()
            .into_iter()
            .filter(|e| e.method == TOP_UP)
            .collect();
        let handle = fuel_transaction(&mut broker, &meter, "meter", &asked[0]);
        meter.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked[0].request,
        ));
        for asked in &asked {
            meter.send_next(Envelope {
                in_reply_to: Some(asked.request),
                method: "ok".into(),
                ..Envelope::default()
            });
        }
        let calls = poke(&mut broker, "meter");
        assert_eq!(
            each_submitted(&calls),
            [
                (
                    vec![
                        "meter.refresh_res".to_string(),
                        "tokens.transfer".to_string()
                    ],
                    1
                ),
                (vec!["tokens.transfer".to_string()], 0)
            ]
        );
        // Kept: the next transaction asks the plugin, and the host nothing.
        assert!(sends_again(&mut broker, &tokens, 11).is_empty());
        assert_eq!((top_ups(&meter), top_ups(&vserver)), (3, 0));
    }

    /// THE HOST SAYS NOBODY BILLS, AND THAT IS KEPT. The transaction that
    /// waited is handed out as it was. The next is handed out at once: the
    /// host is not asked again, no plugin is asked anything, and nothing
    /// is said of it.
    #[test]
    fn a_host_that_says_nobody_bills_is_believed_and_not_asked_again() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let vserver = Fake::default();
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [WHO_BILLS]);
        broker.who_bills_said("");
        assert_eq!(
            each_submitted(&broker.pump()),
            [(vec!["tokens.transfer".to_string()], 0)]
        );
        let calls = sends_again(&mut broker, &tokens, 9);
        assert_eq!(
            (
                methods(&calls),
                top_ups(&vserver),
                broker.fuel_app(),
                all_said_of_fuel(&broker)
            ),
            (vec![SUBMIT], 0, None, Vec::<&str>::new())
        );
    }

    /// A PLUGIN WITHOUT `top_up` IS NOT ONE THAT DID NOT ANSWER. The fuel
    /// app's plugin answers the broker's question as a plugin built on the
    /// library answers a method it does not declare: it is asked ONCE,
    /// then nobody is for the broker's life (the app is no longer the fuel
    /// app), and the log says so once, not that it "did not answer". One
    /// that fails in any other words (here: a plugin IT called has no such
    /// method) stays named and is asked again at the next transaction.
    #[test]
    fn a_fuel_app_whose_plugin_has_no_top_up_is_asked_once_and_one_that_failed_is_asked_again() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("meter");
        let meter = Fake::knows_no_method();
        broker.add_plugin("meter", Box::new(meter.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(
            each_submitted(&calls),
            [(vec!["tokens.transfer".to_string()], 0)]
        );
        let calls = sends_again(&mut broker, &tokens, 9);
        assert_eq!(
            (
                methods(&calls),
                top_ups(&meter),
                broker.fuel_app(),
                all_said_of_fuel(&broker)
            ),
            (
                vec![SUBMIT],
                1,
                None,
                vec!["fuel is not kept up: the fuel app meter's client plugin has no top_up"]
            )
        );

        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("meter");
        let meter = Fake::default();
        broker.add_plugin("meter", Box::new(meter.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert!(calls.is_empty());
        meter.send_next(Envelope {
            in_reply_to: Some(meter.last().request),
            method: "error".into(),
            body: psio::to_pssz(&"no such method: refuel".to_string()),
            ..Envelope::default()
        });
        assert_eq!(methods(&poke(&mut broker, "meter")), [SUBMIT]);
        let calls = sends_again(&mut broker, &tokens, 9);
        assert_eq!(
            (
                methods(&calls),
                top_ups(&meter),
                broker.fuel_app(),
                all_said_of_fuel(&broker)
            ),
            (
                vec![],
                2,
                Some("meter"),
                vec!["fuel: nothing added to tokens's transaction (the fuel app did not answer)"]
            )
        );
    }

    /// NO ANSWER IS NOT "NOBODY BILLS". The host is asked and says nothing:
    /// the transaction waits the fuel step's own time and no longer
    /// ([`FUEL_TIMEOUT_MS`]), then goes on as it was, with nobody asked
    /// for fuel. NOTHING IS KEPT: the second transaction asks the host
    /// again. This time the host says it could not read it: what waited
    /// goes on at once, still nothing is kept, and the log has said once
    /// that the host cannot say. Then its answer comes, late, with nothing
    /// waiting for it: it is the host's word all the same, and the third
    /// transaction asks that app's plugin and the host nothing.
    #[test]
    fn a_host_that_does_not_say_who_bills_in_time_is_asked_again_at_the_next_transaction() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let meter = Fake::default();
        broker.add_plugin("meter", Box::new(meter.clone()));
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [WHO_BILLS]);
        broker.expire(FUEL_TIMEOUT_MS - 1, 0);
        assert!(broker.pump().is_empty());
        broker.expire(FUEL_TIMEOUT_MS + 1, 0);
        assert_eq!(
            each_submitted(&broker.pump()),
            [(vec!["tokens.transfer".to_string()], 0)]
        );
        // Not kept as "nobody": the host is asked again.
        let calls = sends_again(&mut broker, &tokens, 9);
        assert_eq!(
            (methods(&calls), broker.fuel_app()),
            (vec![WHO_BILLS], None)
        );
        broker.who_bills_not_said();
        assert_eq!(methods(&broker.pump()), [SUBMIT]);
        assert_eq!(
            all_said_of_fuel(&broker),
            ["fuel is not kept up while the host cannot say who bills: it is asked again at each transaction"]
        );
        // Its late answer is kept.
        broker.who_bills_said("meter");
        assert!(broker.pump().is_empty());
        let calls = sends_again(&mut broker, &tokens, 11);
        assert_eq!((methods(&calls), top_ups(&meter)), (vec![], 1));
    }

    /// THE WAIT FOR THE HOST'S WORD IS AMONG THE DEADLINES THE HOST IS
    /// TOLD, AND A QUESTION OPEN TO THE PERSON MOVES IT, as it moves the
    /// fuel app's own time: a host that sleeps until the broker's next
    /// deadline wakes for it, the time a question stood open is not
    /// counted, and once the wait ended it is nobody's deadline any more.
    #[test]
    fn the_wait_for_who_bills_is_among_the_deadlines_and_moves_by_a_pause() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [WHO_BILLS]);
        assert_eq!(broker.next_deadline(), Some(FUEL_TIMEOUT_MS));
        // A question stood open for 100 ms of this time.
        broker.expire(FUEL_TIMEOUT_MS + 1, 100);
        assert_eq!(
            (methods(&broker.pump()), broker.next_deadline()),
            (vec![], Some(FUEL_TIMEOUT_MS + 100))
        );
        broker.expire(FUEL_TIMEOUT_MS + 100, 0);
        assert_eq!(methods(&broker.pump()), [SUBMIT]);
        assert!(
            broker
                .next_deadline()
                .map_or(true, |at| at > FUEL_TIMEOUT_MS + 100),
            "{:?}",
            broker.next_deadline()
        );
    }

    /// AN ANSWER THAT IS NO ACCOUNT'S NAME IS NO ANSWER: what waited goes
    /// on with nobody asked for fuel, nothing is kept, and the next
    /// transaction asks the host again.
    #[test]
    fn a_host_answer_that_is_no_accounts_name_is_not_kept() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let (_view, tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [WHO_BILLS]);
        broker.who_bills_said("Meter/view");
        assert_eq!(methods(&broker.pump()), [SUBMIT]);
        assert_eq!(methods(&sends_again(&mut broker, &tokens, 9)), [WHO_BILLS]);
    }

    /// A HOST THAT NAMED THE FUEL APP ITSELF IS NOT ASKED WHO BILLS, though
    /// it said it answers: neither where it named an app (that app's
    /// plugin is asked at once) nor where it named nobody (handed out at
    /// once). AND A HOST THAT NEVER SAID IT ANSWERS IS NEVER ASKED: where
    /// it named an app, that app's plugin is asked at once, as it always
    /// was (a host that knows the name and has no answer to give); where
    /// it named nobody, its transaction is handed out at once, with
    /// nobody asked for fuel.
    #[test]
    fn a_host_that_named_the_fuel_app_or_never_said_it_answers_is_not_asked_who_bills() {
        let mut seen = Vec::new();
        for (case, says, named) in [
            ("names an app", true, Some("meter")),
            ("names nobody", true, Some("")),
            ("names an app, never said it answers", false, Some("meter")),
            ("never said it answers", false, None),
        ] {
            let mut broker = Broker::new("alice", "c");
            broker.set_host_says_who_bills(says);
            if let Some(app) = named {
                broker.set_fuel_app(app);
            }
            let meter = Fake::default();
            broker.add_plugin("meter", Box::new(meter.clone()));
            let (_view, _tokens, calls) = a_send(&mut broker);
            seen.push(format!(
                "{case}: host calls [{}], meter asked {}",
                methods(&calls).join(" "),
                top_ups(&meter)
            ));
        }
        assert_eq!(
            seen,
            [
                "names an app: host calls [], meter asked 1",
                "names nobody: host calls [submit], meter asked 0",
                "names an app, never said it answers: host calls [], meter asked 1",
                "never said it answers: host calls [submit], meter asked 0",
            ]
        );
    }

    /// A host that adds plugins itself and says who bills (a browser's) is
    /// asked the one after the other: who bills, then to add THAT app's
    /// plugin.
    #[test]
    fn a_host_that_says_who_bills_and_adds_plugins_itself_is_asked_for_that_apps_plugin() {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        broker.set_host_loads(true);
        let (_view, _tokens, calls) = a_send(&mut broker);
        assert_eq!(methods(&calls), [WHO_BILLS]);
        broker.who_bills_said("meter");
        assert_eq!(
            broker
                .pump()
                .iter()
                .map(|call| (
                    call.method.clone(),
                    psio::from_pssz::<String>(&call.body).unwrap_or_default()
                ))
                .collect::<Vec<_>>(),
            [(LOAD_FUEL.to_string(), "meter".to_string())]
        );
    }

    /// WHAT HOLDS FOR A FUEL APP THE HOST NAMED BY ITS SETTING HOLDS FOR
    /// ONE IT NAMED BY ITS ANSWER. Three rounds, each with a broker of its
    /// own whose host is asked and says `meter`, compared as one table:
    ///   - meter's own transaction: nobody is asked to top up (it would
    ///     be asking itself);
    ///   - the wallet's transaction that already holds an action of
    ///     meter's service: nobody is asked;
    ///   - the wallet's transaction, for which meter's plugin has the
    ///     plugin of `accounts` add the action of the service it fronts:
    ///     NOTHING leads, and the log names the service.
    #[test]
    fn a_fuel_app_the_host_named_by_its_answer_is_held_as_one_named_by_its_setting() {
        let mut seen = Vec::new();

        // meter's own transaction.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let meter = Fake::default();
        meter.send_next(Envelope {
            to: "host".into(),
            method: "submit".into(),
            request: 4,
            body: psio::to_pssz(&(action("buy_disk"),)),
            ..Envelope::default()
        });
        broker.add_plugin("meter", Box::new(meter.clone()));
        let asked = methods(&broker.pump()).join(" ");
        broker.who_bills_said("meter");
        seen.push(format!(
            "its own: host asked [{asked}]; handed out {}; meter asked {}",
            handed_out(&broker.pump()),
            top_ups(&meter)
        ));

        // The wallet opens a transaction, adds its action, has meter's
        // plugin add one of meter's service, and submits.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let (view, tokens, meter) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.add_plugin("meter", Box::new(meter.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view));
        broker.pump();
        let at_tokens = tokens.last().request;
        tokens.send_next(host_request("tx_open", 1, vec![], at_tokens));
        poke(&mut broker, "tokens");
        let handle: u64 = psio::from_pssz(&answer_to(&tokens, 1).body).unwrap();
        tokens.send_next(host_request(
            "tx_add",
            2,
            psio::to_pssz(&(handle, action("transfer"))),
            at_tokens,
        ));
        tokens.send_next(Envelope {
            on_behalf_of: Some(at_tokens),
            ..request("meter", "charge", 3)
        });
        poke(&mut broker, "tokens");
        let at_meter = meter.last().request;
        meter.send_next(host_request(
            "tx_add",
            5,
            psio::to_pssz(&(handle, action("charge"))),
            at_meter,
        ));
        poke(&mut broker, "meter");
        tokens.send_next(host_request(
            "tx_submit",
            9,
            psio::to_pssz(&(handle,)),
            at_tokens,
        ));
        let asked = methods(&poke(&mut broker, "tokens")).join(" ");
        broker.who_bills_said("meter");
        seen.push(format!(
            "holds its service's action: host asked [{asked}]; handed out {}; meter asked {}",
            handed_out(&broker.pump()),
            top_ups(&meter)
        ));

        // meter's plugin, asked to top up, has accounts add the action of
        // the service it fronts, adds its own and answers.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_says_who_bills(true);
        let (meter, accounts) = (Fake::default(), Fake::default());
        broker.add_plugin("meter", Box::new(meter.clone()));
        broker.add_plugin("accounts", Box::new(accounts.clone()));
        let (_view, _tokens, calls) = a_send(&mut broker);
        let asked = methods(&calls).join(" ");
        broker.who_bills_said("meter");
        broker.pump();
        let top_up = meter.seen().into_iter().find(|e| e.method == TOP_UP);
        if let Some(top_up) = top_up {
            let handle = fuel_transaction(&mut broker, &meter, "meter", &top_up);
            meter.send_next(Envelope {
                on_behalf_of: Some(top_up.request),
                ..request("accounts", "set_code", 7)
            });
            poke(&mut broker, "meter");
            accounts.send_next(host_request(
                "tx_add",
                5,
                psio::to_pssz(&(handle, for_service("setcode", "setCode"))),
                accounts.last().request,
            ));
            poke(&mut broker, "accounts");
            meter.send_next(host_request(
                "tx_add",
                8,
                psio::to_pssz(&(handle, action("refresh_res"))),
                top_up.request,
            ));
            meter.send_next(Envelope {
                in_reply_to: Some(top_up.request),
                method: "ok".into(),
                ..Envelope::default()
            });
            let calls = poke(&mut broker, "meter");
            seen.push(format!(
                "adds an account-control action: host asked [{asked}]; handed out {}; said [{}]",
                handed_out(&calls),
                all_said_of_fuel(&broker).join(" | ")
            ));
        } else {
            seen.push(format!(
                "adds an account-control action: host asked [{asked}]; meter was not asked to top up"
            ));
        }
        assert_eq!(
            seen,
            [
                "its own: host asked [who_bills]; handed out [meter.buy_disk] with 0 leading; meter asked 0",
                "holds its service's action: host asked [who_bills]; handed out [tokens.transfer + meter.charge] with 0 leading; meter asked 0",
                "adds an account-control action: host asked [who_bills]; handed out [tokens.transfer] with 0 leading; \
                 said [fuel: the fuel app's plugins added an action of setcode: nothing is added in front of tokens's transaction]",
            ]
        );
    }

    /// The exchange's view asks its plugin, which asks the wallet's while serving that: the two fakes and what the plugin is serving.
    fn an_app_whose_plugin_calls_the_wallets(broker: &mut Broker) -> (Fake, u64) {
        let (view, exchange) = (Fake::default(), Fake::default());
        broker.add_plugin("exchange", Box::new(exchange.clone()));
        view.send_next(request("exchange", "grant", 1));
        broker.add_view("exchange", Box::new(view));
        assert!(broker.pump().is_empty());
        let serving = exchange.last().request;
        (exchange, serving)
    }

    #[test]
    fn a_host_that_loads_plugins_itself_is_asked_once_for_the_plugin_a_module_addressed_and_the_calls_wait(
    ) {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
        // The wallet's plugin is not started (no page of the wallet is open): the host is asked for it.
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 9)
        });
        let calls = poke(&mut broker, "exchange");
        assert_eq!(calls.len(), 1);
        assert_eq!(
            (
                calls[0].method.as_str(),
                calls[0].notification,
                calls[0].from.as_str(),
                calls[0].app.as_str()
            ),
            (LOAD_PLUGIN, true, "host", "tokens")
        );
        assert_eq!(psio::from_pssz::<String>(&calls[0].body).unwrap(), "tokens");
        // Nothing is answered meanwhile, a second call waits too, and the host is not asked again.
        assert!(exchange.seen().iter().all(|e| e.in_reply_to.is_none()));
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "acceptances", 10)
        });
        assert!(poke(&mut broker, "exchange").is_empty());
        assert!(
            broker.next_deadline().is_some(),
            "a call that waits has a request's time"
        );
        // The host added it: both are delivered, in order, and answered.
        let tokens = Fake::echo();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.plugin_loaded("tokens", true);
        assert!(broker.pump().is_empty());
        let got: Vec<Envelope> = tokens
            .seen()
            .into_iter()
            .filter(|e| e.request != 0)
            .collect();
        assert_eq!(
            got.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
            ["request_read", "acceptances"]
        );
        // WHO IS CALLING is the broker's word, as for a plugin that was there: the module that sent it, and the app whose view started it.
        assert!(got
            .iter()
            .all(|e| e.from == "exchange" && e.origin.as_deref() == Some("exchange")));
        assert_eq!(answer_to(&exchange, 9).method, "ok");
        assert_eq!(answer_to(&exchange, 10).method, "ok");
        // And it is there from now on: nobody is asked.
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "acceptance", 11)
        });
        assert!(poke(&mut broker, "exchange").is_empty());
        assert_eq!(answer_to(&exchange, 11).method, "ok");
    }

    #[test]
    fn a_call_that_waited_for_a_plugin_is_stamped_with_the_view_that_started_its_chain_or_is_refused(
    ) {
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        // The user is in the SHOP: its view asks its plugin, which asks the exchange's, which asks the wallet's.
        let (shop_view, shop, exchange) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("exchange", Box::new(exchange.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("exchange", "quote", 2)
        });
        poke(&mut broker, "shop");
        let serving = exchange.last().request;
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 3)
        });
        assert_eq!(poke(&mut broker, "exchange")[0].method, LOAD_PLUGIN);
        let tokens = Fake::echo();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.plugin_loaded("tokens", true);
        broker.pump();
        // The wallet is told the truth of both: the exchange's plugin sent it, for a chain the shop's view started.
        let got = tokens.last();
        assert_eq!(
            (
                got.method.as_str(),
                got.from.as_str(),
                got.origin.as_deref()
            ),
            ("request_read", "exchange", Some("shop"))
        );

        // The request it was made for ENDED while the plugin was loaded: refused, not delivered as the sender's own.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        let (shop_view, shop, exchange) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("exchange", Box::new(exchange.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view));
        broker.pump();
        shop.send_next(Envelope {
            on_behalf_of: Some(shop.last().request),
            ..request("exchange", "quote", 2)
        });
        poke(&mut broker, "shop");
        let serving = exchange.last().request;
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 3)
        });
        poke(&mut broker, "exchange");
        // The exchange answers the shop: what it served is over.
        exchange.send_next(Envelope {
            in_reply_to: Some(serving),
            method: "ok".into(),
            ..Envelope::default()
        });
        poke(&mut broker, "exchange");
        let tokens = Fake::echo();
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        broker.plugin_loaded("tokens", true);
        broker.pump();
        assert!(
            tokens.seen().iter().all(|e| e.method != "request_read"),
            "not delivered under another origin"
        );
        let refused = answer_to(&exchange, 3);
        assert_eq!(refused.method, "error");
        assert!(psio::from_pssz::<String>(&refused.body)
            .unwrap()
            .contains("ended while tokens's client plugin was loaded"));
    }

    #[test]
    fn an_app_with_no_plugin_a_late_host_and_a_flood_are_each_answered() {
        // The host says the app has none (or says it added one and did not): what waited is refused, in the words it always was.
        for said in [false, true] {
            let mut broker = Broker::new("alice", "c");
            broker.set_host_loads_plugins(true);
            let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
            exchange.send_next(Envelope {
                on_behalf_of: Some(serving),
                ..request("tokens", "request_read", 9)
            });
            assert_eq!(poke(&mut broker, "exchange")[0].method, LOAD_PLUGIN);
            broker.plugin_loaded("tokens", said);
            broker.pump();
            let refused = answer_to(&exchange, 9);
            assert_eq!(
                (
                    refused.method.as_str(),
                    psio::from_pssz::<String>(&refused.body).unwrap().as_str()
                ),
                ("error", "no client plugin tokens")
            );
        }
        // A host that never answers: the call has a request's time, and no more.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 9)
        });
        poke(&mut broker, "exchange");
        broker.expire(REQUEST_TIMEOUT_MS - 1, 0);
        broker.pump();
        assert!(exchange.seen().iter().all(|e| e.in_reply_to != Some(9)));
        broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
        broker.pump();
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&exchange, 9).body).unwrap(),
            "timed out"
        );
        // Late, the host's answer finds nothing waiting.
        broker.add_plugin("tokens", Box::new(Fake::echo()));
        broker.plugin_loaded("tokens", true);
        assert!(broker.pump().is_empty());
        // A name that is not an account's is refused before the host is asked anything; so is a view's call of another app.
        let mut broker = Broker::new("alice", "c");
        broker.set_host_loads_plugins(true);
        let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("Tokens/../x", "request_read", 9)
        });
        assert!(poke(&mut broker, "exchange").is_empty());
        assert_eq!(answer_to(&exchange, 9).method, "error");
        // Only so many calls wait: one more is refused at once.
        for n in 0..MAX_LOAD_WAITS as u64 + 1 {
            exchange.send_next(Envelope {
                on_behalf_of: Some(serving),
                ..request("tokens", "acceptance", 100 + n)
            });
        }
        let calls = poke(&mut broker, "exchange");
        assert_eq!(calls.iter().filter(|c| c.method == LOAD_PLUGIN).count(), 1);
        let over = answer_to(&exchange, 100 + MAX_LOAD_WAITS as u64);
        assert!(psio::from_pssz::<String>(&over.body)
            .unwrap()
            .contains("too many calls wait"));
        assert!(exchange.seen().iter().all(|e| e.in_reply_to != Some(100)));
        // A host that did not say it loads plugins is never asked: refused at once, as before.
        let mut broker = Broker::new("alice", "c");
        let (exchange, serving) = an_app_whose_plugin_calls_the_wallets(&mut broker);
        exchange.send_next(Envelope {
            on_behalf_of: Some(serving),
            ..request("tokens", "request_read", 9)
        });
        assert!(poke(&mut broker, "exchange").is_empty());
        assert_eq!(
            psio::from_pssz::<String>(&answer_to(&exchange, 9).body).unwrap(),
            "no client plugin tokens"
        );
    }

    // -----------------------------------------------------------------
    // A request a module answers more than once.

    fn item(to_request: u64, method: &str, body: &[u8]) -> Envelope {
        Envelope {
            in_reply_to: Some(to_request),
            method: method.to_string(),
            body: body.to_vec(),
            ..Envelope::default()
        }
    }

    /// alice's broker with the plugin and the view of `tokens`, and the
    /// view's request 5 (`live`) delivered to the plugin: the number the
    /// plugin answers it by.
    fn a_view_asked_its_plugin(broker: &mut Broker, plugin: &Fake, view: &Fake) -> u64 {
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        view.send_next(request("tokens", "live", 5));
        broker.add_view("tokens", Box::new(view.clone()));
        assert!(broker.pump().is_empty());
        let asked = plugin.last();
        assert_eq!(
            (asked.method.as_str(), asked.from.as_str()),
            ("live", "tokens/view")
        );
        asked.request
    }

    /// What `module` was answered to its request `local`: (method, body).
    fn answers(module: &Fake, local: u64) -> Vec<(String, Vec<u8>)> {
        module
            .seen()
            .into_iter()
            .filter(|e| e.in_reply_to == Some(local))
            .map(|e| (e.method, e.body))
            .collect()
    }

    /// The requests the host told `module` were withdrawn.
    fn withdrawn(module: &Fake) -> Vec<u64> {
        module
            .seen()
            .into_iter()
            .filter(|e| e.in_reply_to.is_none() && e.method == CANCEL)
            .map(|e| {
                assert_eq!((e.from.as_str(), e.request), (HOST, 0));
                psio::from_pssz::<u64>(&e.body).unwrap()
            })
            .collect()
    }

    fn words(answer: &(String, Vec<u8>)) -> String {
        assert_eq!(answer.0, ERROR);
        psio::from_pssz::<String>(&answer.1).unwrap()
    }

    #[test]
    fn a_module_that_carries_streams_answers_a_request_more_than_once_until_it_ends() {
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        plugin.send_next(item(id, NEXT, b"b"));
        poke(&mut broker, "tokens");
        assert_eq!(
            answers(&view, 5),
            [
                (NEXT.to_string(), b"a".to_vec()),
                (NEXT.to_string(), b"b".to_vec())
            ]
        );
        assert_eq!(view.last().from, "tokens");
        assert_eq!(broker.open_requests(), 1, "it is open until it ends");
        plugin.send_next(item(id, OK, b""));
        poke(&mut broker, "tokens");
        assert_eq!(answers(&view, 5).len(), 3);
        assert_eq!(answers(&view, 5)[2].0, OK);
        assert_eq!(broker.open_requests(), 0);
        // After its end an item is nobody's.
        plugin.send_next(item(id, NEXT, b"late"));
        poke(&mut broker, "tokens");
        assert_eq!(answers(&view, 5).len(), 3);
        assert_eq!(broker.counters.stale_replies, 1);
        assert!(
            withdrawn(&plugin).is_empty(),
            "it ended by itself: nothing was withdrawn"
        );
    }

    #[test]
    fn a_stream_is_timed_until_its_first_item_and_not_after() {
        // Before its first item it has a request's time.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        assert_eq!(broker.next_deadline(), Some(REQUEST_TIMEOUT_MS));
        broker.expire(REQUEST_TIMEOUT_MS, 0);
        assert_eq!(broker.open_requests(), 0);
        assert_eq!(words(&answers(&view, 5)[0]), "timed out");
        assert_eq!(
            withdrawn(&plugin),
            [id],
            "whoever served it is told that nobody waits"
        );
        // After its first item it has no time limit: it says nothing for
        // as long as nothing changes, and is open all the same.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        broker.expire(100_000, 0);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        assert_eq!(broker.next_deadline(), None);
        broker.expire(100_000 + 1000 * REQUEST_TIMEOUT_MS, 0);
        assert_eq!(broker.open_requests(), 1);
        assert_eq!(answers(&view, 5).len(), 1);
        assert!(withdrawn(&plugin).is_empty());
        // What changes then is carried still,
        plugin.send_next(item(id, NEXT, b"b"));
        poke(&mut broker, "tokens");
        assert_eq!(answers(&view, 5).len(), 2);
        assert_eq!(broker.next_deadline(), None);
        // and it ends by its asker's word.
        view.send_next(Envelope {
            to: HOST.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&5u64),
            ..Envelope::default()
        });
        poke(&mut broker, "tokens/view");
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn more_than_one_answer_is_carried_only_from_a_module_that_carries_streams_and_only_to_one() {
        // From a module of the contract that carries none.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::default(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        let got = answers(&view, 5);
        assert_eq!(got.len(), 1, "{got:?}");
        let why = words(&got[0]);
        assert!(
            why.starts_with("host: tokens answered more than once")
                && why.ends_with(&format!(
                    "which only a module of contract {CONTRACT_STREAMS} does: it is of contract {CONTRACT}"
                )),
            "{why}"
        );
        assert_eq!(broker.open_requests(), 0);
        assert!(
            withdrawn(&plugin).is_empty(),
            "a module of that contract does not know the word"
        );
        // Its one answer is carried as it always was.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::default(), Fake::default());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, OK, b"once"));
        poke(&mut broker, "tokens");
        assert_eq!(answers(&view, 5), [(OK.to_string(), b"once".to_vec())]);
        // To a module of the contract that carries none.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::default());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        let got = answers(&view, 5);
        assert_eq!(got.len(), 1, "{got:?}");
        let why = words(&got[0]);
        assert!(
            why.contains(&format!(
                "which only a module of contract {CONTRACT_STREAMS} is answered: tokens/view is of contract {CONTRACT}"
            )),
            "{why}"
        );
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn an_item_larger_than_a_stream_carries_ends_it_in_words() {
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, &vec![1u8; MAX_ITEM_BYTES]));
        poke(&mut broker, "tokens");
        let got = answers(&view, 5);
        assert_eq!(
            (got.len(), got[0].0.as_str(), got[0].1.len()),
            (1, NEXT, MAX_ITEM_BYTES)
        );
        plugin.send_next(item(id, NEXT, &vec![1u8; MAX_ITEM_BYTES + 1]));
        poke(&mut broker, "tokens");
        let got = answers(&view, 5);
        assert_eq!(got.len(), 2);
        let why = words(&got[1]);
        assert!(
            why.starts_with("host: ") && why.contains("more than a stream carries (8388608 bytes)"),
            "{why}"
        );
        assert_eq!(broker.open_requests(), 0);
        assert_eq!(withdrawn(&plugin), [id]);
    }

    #[test]
    fn a_stream_its_asker_let_go_of_is_withdrawn_at_the_module_that_serves_it() {
        let mut broker = Broker::new("alice", "c");
        let (plugin, view, other) = (Fake::streams(), Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        broker.add_plugin("symbol", Box::new(other.clone()));
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        // Somebody else names the same number: it is not theirs to let go of.
        other.send_next(Envelope {
            to: HOST.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&5u64),
            ..Envelope::default()
        });
        poke(&mut broker, "symbol");
        assert!(withdrawn(&plugin).is_empty());
        assert_eq!(broker.open_requests(), 1);
        view.send_next(Envelope {
            to: HOST.to_string(),
            method: CANCEL.to_string(),
            body: psio::to_pssz(&5u64),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "tokens/view");
        assert!(calls.is_empty(), "nothing of it is the host's to do");
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 0);
        plugin.send_next(item(id, NEXT, b"late"));
        poke(&mut broker, "tokens");
        assert_eq!(answers(&view, 5).len(), 1, "no item after it was let go of");
    }

    #[test]
    fn when_the_asker_of_a_stream_ends_the_module_that_serves_it_is_told() {
        // It is started again.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        let again = Fake::streams();
        broker.add_view("tokens", Box::new(again.clone()));
        broker.pump();
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 0);
        plugin.send_next(item(id, NEXT, b"late"));
        poke(&mut broker, "tokens");
        assert!(answers(&again, 5).is_empty() && answers(&view, 5).len() == 1);
        // It stops.
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        view.0.borrow_mut().trap = true;
        poke(&mut broker, "tokens/view");
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn when_the_module_that_serves_a_stream_ends_its_asker_is_answered_so() {
        let mut broker = Broker::new("alice", "c");
        let (plugin, view) = (Fake::streams(), Fake::streams());
        let id = a_view_asked_its_plugin(&mut broker, &plugin, &view);
        plugin.send_next(item(id, NEXT, b"a"));
        poke(&mut broker, "tokens");
        plugin.0.borrow_mut().trap = true;
        poke(&mut broker, "tokens");
        let got = answers(&view, 5);
        assert_eq!(got.len(), 2);
        assert!(
            words(&got[1]).starts_with("instance-ended: "),
            "{}",
            words(&got[1])
        );
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn a_stream_asked_from_outside_comes_out_item_by_item_and_is_let_go_of_from_outside() {
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::streams();
        broker.add_plugin("tokens", Box::new(plugin.clone()));
        let number = broker.request_as("tokens/view", "tokens", "live", vec![7]);
        let other = broker.request_as("tokens/view", "tokens", "live", vec![8]);
        broker.pump();
        let seen = plugin.seen();
        let (id, other_id) = (seen[1].request, seen[2].request);
        plugin.send_next(item(id, NEXT, b"a"));
        plugin.send_next(item(other_id, NEXT, b"x"));
        poke(&mut broker, "tokens");
        let out = broker.take_outside();
        let said: Vec<(Option<u64>, &str, &[u8])> = out
            .iter()
            .map(|m| (m.in_reply_to, m.method.as_str(), m.body.as_slice()))
            .collect();
        assert_eq!(
            said,
            [
                (Some(number), NEXT, &b"a"[..]),
                (Some(other), NEXT, &b"x"[..])
            ]
        );
        // Not by another's name, nor by a number that is not open.
        broker.cancel_as("symbol/view", number);
        broker.cancel_as("tokens/view", 999);
        assert!(withdrawn(&plugin).is_empty());
        broker.cancel_as("tokens/view", number);
        assert!(broker.pump().is_empty());
        assert_eq!(withdrawn(&plugin), [id]);
        assert_eq!(broker.open_requests(), 1, "the other is still open");
        plugin.send_next(item(id, NEXT, b"late"));
        plugin.send_next(item(other_id, NEXT, b"y"));
        poke(&mut broker, "tokens");
        let out = broker.take_outside();
        assert_eq!(out.len(), 1, "no item after it was let go of");
        assert_eq!(
            (out[0].in_reply_to, out[0].body.as_slice()),
            (Some(other), &b"y"[..])
        );
    }

    // ---- the words of a `submit_under`, for the host (`permission_of`):
    // packages/user/Supervisor/BACKGROUND-SEND.md ----

    /// `ex`'s plugin, started and serving nobody, sends `method` of its
    /// own accord. The host calls that came up.
    fn of_its_own_accord(
        broker: &mut Broker,
        ex: &Fake,
        method: &str,
        local: u64,
        body: Vec<u8>,
    ) -> Vec<HostCall> {
        ex.send_next(host_request(method, local, body, 0));
        poke(broker, "ex")
    }

    #[test]
    fn a_submit_under_a_plugin_sends_of_its_own_accord_is_handed_out_as_its_own_alone_with_its_words(
    ) {
        let mut broker = Broker::new("alice", "c");
        let ex = Fake::default();
        broker.add_plugin("ex", Box::new(ex.clone()));
        let words = "cancel order 7 at its time";
        let body = psio::to_pssz(&(action("cancel"), words.to_string()));
        let calls = of_its_own_accord(&mut broker, &ex, "submit_under", 7, body);
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        // What a host goes by: no view's request at its root, nobody to be
        // asked, the plugin's own app as whose it is, nothing joined; the
        // plugin itself asked, on a chain its own app began, for no view.
        assert_eq!(
            (
                call.method.as_str(),
                call.root,
                call.confirm,
                call.under,
                call.joined.len(),
                call.fuel
            ),
            (SUBMIT, 0, false, Some(account("ex")), 0, 0)
        );
        assert_eq!(
            (call.from.as_str(), call.app.as_str(), call.origin.as_str()),
            ("ex", "ex", "ex")
        );
        assert_ne!(call.asker, Asker::OwnView);
        let submit = submit_in(&call.body);
        assert_eq!(submitted(call), ["ex.cancel"]);
        assert_eq!((submit.evidence, submit.evidence_by), (None, None));
        // And the words, by the call: the plugin's text as it wrote it.
        assert_eq!(broker.permission_of(call.id), Some(words));
    }

    #[test]
    fn the_words_are_each_calls_own_and_are_kept_while_that_call_is_open() {
        let mut broker = Broker::new("alice", "c");
        let ex = Fake::default();
        broker.add_plugin("ex", Box::new(ex.clone()));
        let first = of_its_own_accord(
            &mut broker,
            &ex,
            "submit_under",
            7,
            psio::to_pssz(&(action("cancel"), "one".to_string())),
        );
        let second = of_its_own_accord(
            &mut broker,
            &ex,
            "submit_under",
            8,
            psio::to_pssz(&(action("stop"), "two".to_string())),
        );
        let (a, b) = (first[0].id, second[0].id);
        assert_eq!(
            (broker.permission_of(a), broker.permission_of(b)),
            (Some("one"), Some("two"))
        );
        // A call that is not a `submit_under`'s has none.
        assert_eq!(broker.permission_of(a + b + 1), None);
        // The host answers the first (refused, here): its words go; the other's stay.
        broker.host_fail(
            a,
            "host: no page asked for this transaction: no page of ex is open",
        );
        broker.pump();
        assert_eq!(
            (broker.permission_of(a), broker.permission_of(b)),
            (None, Some("two"))
        );
        assert_eq!(answer_to(&ex, 7).method, ERROR);
        broker.host_fail(b, "no");
        broker.pump();
        assert_eq!(broker.permission_of(b), None);
        assert!(broker.permissions.is_empty());
    }

    #[test]
    fn a_plain_submit_has_no_words_and_one_from_the_apps_own_view_has_its_own() {
        // Of its own accord, by `submit`: to be confirmed, under nothing, no words.
        let mut broker = Broker::new("alice", "c");
        let ex = Fake::default();
        broker.add_plugin("ex", Box::new(ex.clone()));
        let calls = of_its_own_accord(
            &mut broker,
            &ex,
            "submit",
            7,
            psio::to_pssz(&(action("cancel"),)),
        );
        assert_eq!(
            (calls[0].root, calls[0].confirm, calls[0].under),
            (0, true, None)
        );
        assert_eq!(broker.permission_of(calls[0].id), None);
        // `submit_under` inside the app's own view's request: an own
        // transaction to the host (under nothing), with a view at its
        // root; the words are there all the same, and decide nothing.
        let mut broker = Broker::new("alice", "c");
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens", Box::new(tokens.clone()));
        view.send_next(request("tokens", "send", 1));
        broker.add_view("tokens", Box::new(view.clone()));
        broker.pump();
        let body = psio::to_pssz(&(action("transfer"), "mine".to_string()));
        tokens.send_next(host_request("submit_under", 4, body, tokens.last().request));
        let calls = poke(&mut broker, "tokens");
        assert_eq!((calls[0].confirm, calls[0].under), (false, None));
        assert_ne!(calls[0].root, 0);
        assert_eq!(broker.permission_of(calls[0].id), Some("mine"));
    }

    #[test]
    fn a_submit_under_that_is_refused_leaves_no_words_behind() {
        let mut broker = Broker::new("alice", "c");
        let ex = Fake::default();
        broker.add_plugin("ex", Box::new(ex.clone()));
        // (A transaction has actions: one with none is refused by the broker itself.)
        let body = psio::to_pssz(&(Vec::<Action>::new(), "of its own accord".to_string()));
        let calls = of_its_own_accord(&mut broker, &ex, "submit_under", 7, body);
        assert!(calls.is_empty());
        assert_eq!(
            said(&ex, 7),
            (ERROR.to_string(), "a transaction has actions".to_string())
        );
        assert!(broker.permissions.is_empty());
    }

    #[test]
    fn the_words_wait_with_the_transaction_while_the_fuel_app_is_asked() {
        let mut broker = Broker::new("alice", "c");
        broker.set_fuel_app("vserver");
        let (vserver, ex) = (Fake::default(), Fake::default());
        broker.add_plugin("vserver", Box::new(vserver.clone()));
        broker.add_plugin("ex", Box::new(ex.clone()));
        let body = psio::to_pssz(&(action("cancel"), "cancel order 7 at its time".to_string()));
        assert!(
            of_its_own_accord(&mut broker, &ex, "submit_under", 7, body).is_empty(),
            "the fuel app is asked first"
        );
        let asked = vserver.last();
        let handle = fuel_transaction(&mut broker, &vserver, "vserver", &asked);
        vserver.send_next(host_request(
            "tx_add",
            3,
            psio::to_pssz(&(handle, action("refresh_res"))),
            asked.request,
        ));
        vserver.send_next(Envelope {
            in_reply_to: Some(asked.request),
            method: "ok".into(),
            ..Envelope::default()
        });
        let calls = poke(&mut broker, "vserver");
        assert_eq!(submitted(&calls[0]), ["vserver.refresh_res", "ex.cancel"]);
        assert_eq!(
            (
                calls[0].root,
                calls[0].fuel,
                calls[0].under,
                calls[0].confirm
            ),
            (0, 1, Some(account("ex")), false)
        );
        assert_eq!(
            broker.permission_of(calls[0].id),
            Some("cancel order 7 at its time")
        );
    }
}
