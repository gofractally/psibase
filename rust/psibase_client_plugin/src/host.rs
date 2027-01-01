//! What the broker itself offers a client plugin: the network, the user and
//! the device, as typed async calls. This is the whole of a client plugin's
//! reach outside its own memory.

use crate::call::{Call, Remote, Stream, Streaming};
use crate::envelope::HOST;
use crate::names::{AccountNumber, MethodNumber};
use crate::page::{ScanConnection, ScanPage};
use crate::store::Write;
use crate::Result;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// What a plugin asks its own service: opaque to the host and to the
/// broker, which carry it. A plugin writes GraphQL text and reads the JSON
/// of a GraphQL answer ([`GRAPHQL`]), whatever its service takes: for a
/// service that answers pql (a compiled query, answered in pssz) the HOST
/// compiles the text and writes the answer as that JSON, so that no plugin
/// carries a compiler. A query compiled before it reaches the host (at
/// build time, say) is [`PQL`]. The content type says which, and so which
/// door of the plugin's own service the host knocks at ([`door`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Query {
    /// What `body` is: [`GRAPHQL`], or whatever the service's query
    /// endpoint takes.
    pub content_type: String,
    pub body: Vec<u8>,
}

/// GraphQL text, answered with JSON.
pub const GRAPHQL: &str = "application/graphql";

/// A pql request (a GraphQL query compiled against the schema the service
/// publishes: `psio::graphql`), answered in pssz. The host posts the body
/// to the service's `/pql` exactly as it posts GraphQL text to `/graphql`:
/// as the signed-in user, and (for `read`) with the block of the answer.
/// For a query that was compiled already: GraphQL text ([`GRAPHQL`]) is
/// compiled by the host.
pub const PQL: &str = "application/x-pql";

/// The schema the service publishes for pql (its `GET /pql-schema`): the
/// body of such a query is empty, and the answer is the schema's bytes.
/// A content type and not a path: a plugin names what it wants of its own
/// service, never where a host is to look for it.
pub const PQL_SCHEMA: &str = "application/x-pql-schema";

impl Query {
    pub fn graphql(text: impl Into<String>) -> Query {
        Query {
            content_type: GRAPHQL.to_string(),
            body: text.into().into_bytes(),
        }
    }
    /// A compiled query: `body` as `psio::graphql::service::request` wrote it.
    pub fn pql(body: Vec<u8>) -> Query {
        Query {
            content_type: PQL.to_string(),
            body,
        }
    }
    /// The service's pql schema.
    pub fn pql_schema() -> Query {
        Query {
            content_type: PQL_SCHEMA.to_string(),
            body: Vec::new(),
        }
    }
}

/// Where a query of a content type goes on the service's host: what every
/// host does with a [`Query`], in one place. `None`: GraphQL text and
/// whatever else, posted to `/graphql` with its content type as it is.
pub struct Door {
    /// `GET` or `POST`.
    pub method: &'static str,
    pub path: &'static str,
    /// The request's `Content-Type`; none for a `GET`.
    pub content_type: Option<&'static str>,
}

/// See [`Door`].
pub fn door(content_type: &str) -> Option<Door> {
    match content_type {
        PQL => Some(Door {
            method: "POST",
            path: "/pql",
            content_type: Some("application/octet-stream"),
        }),
        PQL_SCHEMA => Some(Door {
            method: "GET",
            path: "/pql-schema",
            content_type: None,
        }),
        _ => None,
    }
}

/// One message of a subscription. The first carries the query's answer
/// (`answer`: its bytes, as the service gave them; `block` the block it
/// was read at). Each one after
/// is a block that followed, with the bodies of the service's events in it
/// that the user may read (often none: the block still moved on). A block's
/// events may come in more than one message.
///
/// The stream ends, with the reason as its error, when what the plugin
/// holds can no longer be kept current. The error has a kind
/// ([`crate::kind`]): `lost` (the connection dropped), `too-slow` (the node
/// closed it), `reset` (the chain switched forks, or the node no longer
/// keeps the blocks since the answer), and `no-place`: the node answered
/// the query but is at its limit of subscribers and sends no events. What
/// was answered then stands as a snapshot ("answered, not live"), and is
/// still to be shown.
///
/// After any end the plugin says so to its views and subscribes again AT
/// ONCE, with no pause of its own: the host holds the subscription until
/// the node can be asked (after `no-place` that is 30 to 60 seconds, kept
/// by the host for all plugins together) and answers then.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Update {
    pub block: u32,
    pub answer: Option<Vec<u8>>,
    pub events: Vec<Vec<u8>>,
    /// The time of `block`: its header's, in seconds since 1970. None:
    /// the host does not know it (an answer of a block the host was told
    /// nothing else of, as the first answer after a connect usually is).
    pub time: Option<u32>,
}

/// An action of the plugin's own service, for a transaction: the method's
/// NUMBER and its packed arguments. The sender is the signed-in user and
/// the service is the plugin's; neither can be said otherwise. THE ONE
/// EXCEPTION: a plugin whose app is the FRONT of a service that has no
/// client plugin of its own adds that service's action with
/// [`Transaction::add_for`], which names the service in `service`; the
/// broker stamps it with that service only if this plugin's app is its
/// front, and refuses it otherwise.
///
/// NO NAME TRAVELS: the method is the 8 bytes the chain calls it by
/// ([`MethodNumber`]), made when the plugin was compiled
/// ([`crate::method!`]) or taken from generated code, and the service,
/// where one is said, is its account's number. The broker refuses, whole,
/// a method of 0, a service of 0, and a service that is the plugin's own
/// (its own service is said by saying none).
///
/// Packed, `service` is the trailing optional: an action of the plugin's
/// own service is the method's 8 bytes and the arguments, nothing more.
///
/// ANOTHER SENDER AND PROOFS ARE NEVER MEMBERS OF THIS RECORD. An action
/// sent as somebody other than the signed-in user is handed over by a call
/// of its own, whose arguments are the sender, the action and its proofs:
/// a host that does not know the call answers "no such method", which is a
/// refusal. A member is not: NO TRAILING MEMBER IS ADDED TO THIS RECORD
/// LATER, because a host built before it would skip the member it does not
/// know and sign the action as the signed-in person.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Action {
    pub method: MethodNumber,
    pub data: Vec<u8>,
    /// None: the plugin's own service. Some: a service this plugin's app
    /// is the front of.
    pub service: Option<AccountNumber>,
}

/// The most actions of one transaction, stated ONCE for this crate and for
/// whoever is built on it: what a list handed to `submit`, `tx_add` and
/// their kin comes to at most in one transaction, and the most a sign-in
/// service is asked about ([`crate::signin::Sending`], whose list is held
/// to it wherever one is unpacked).
pub const MAX_ACTIONS: usize = 64;

/// AN ACTION AS NUMBERS AND BYTES, wherever one crosses a module's boundary
/// that is not being added to a transaction: one an app stored and its
/// owning app is to show, one of a transaction a sign-in service is asked
/// about ([`crate::signin::Sending`]). All four members are said: an
/// [`Action`] leaves its service and its sender to the broker, and a
/// stored one has nobody to fill them in.
///
/// NO NAME TRAVELS, and no address: the service and the sender are their
/// accounts' numbers, the method the 8 bytes the chain calls it by, the
/// data the arguments as the service packs them. Whoever is handed one
/// reads `data` by its own service's types and by nothing else.
///
/// [`show`] hands a list of them to the host and [`shown`] hands one to the
/// app that owns it.
///
/// It can be read IN PLACE (`psio::PsszView`): a host counts a show's
/// actions and looks at each one's three numbers on the bytes that came,
/// before it copies any arguments.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    psio::PsszView,
    ToPsszSchema,
    JsonText,
)]
pub struct Stored {
    /// The service the action is of.
    pub service: AccountNumber,
    pub method: MethodNumber,
    /// The method's packed arguments.
    pub data: Vec<u8>,
    /// The account the action is sent as.
    pub sender: AccountNumber,
}

/// What became of a transaction that was applied.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Applied {
    /// The transaction's id: its 32 bytes. None: the host that had it
    /// signed was not told its id (a host says so; it never makes one up).
    pub id: Option<[u8; 32]>,
    /// The block it was applied in, where the node said (a trailing
    /// optional, added later). What a plugin changes of its own state
    /// because of this transaction is as of this block.
    pub block: Option<crate::stamp::Stamp>,
    /// What the calling plugin's OWN actions answered: one entry for each
    /// action this plugin itself added to the transaction, in the order it
    /// added them (all of the actions of `submit`, `submit_under` and
    /// `submit_with`; for `tx_submit` the opener's own, those of
    /// [`Transaction::add_for`] included). An entry is the bytes the
    /// action returned, as its service packed them, and is empty for an
    /// action that returns nothing.
    ///
    /// NEVER an entry for an action another app's plugin added to a shared
    /// transaction, nor for one the host added: a plugin learns nothing
    /// here of any action but its own, not an answer, not how many there
    /// were, not where they stood ("apps never see the whole transaction").
    /// A plugin that only joined a transaction is told nothing afterwards.
    ///
    /// `None`: the node's reply did not carry the actions' answers (or
    /// the host does not hand them on). It is never a part of the list:
    /// a host gives every entry or none. A plugin that must know what an
    /// action answered and is given `None` reads it from its service.
    /// (A trailing optional, added later.)
    pub answers: Option<Vec<Vec<u8>>>,
}

impl Applied {
    /// What the plugin's `index`-th own action answered, unpacked as `T`:
    /// `Ok(None)` where the host gave no answers, an error where the
    /// bytes are not a `T` or the plugin added no such action.
    pub fn answer<T>(&self, index: usize) -> Result<Option<T>>
    where
        T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
    {
        let Some(answers) = &self.answers else {
            return Ok(None);
        };
        let bytes = answers.get(index).ok_or_else(|| {
            crate::Error::new(format!(
                "the transaction has {} answers of this plugin's actions, and none numbered {index}",
                answers.len()
            ))
        })?;
        psio::from_pssz(bytes).map(Some).map_err(|why| {
            crate::Error::new(format!("an action's answer could not be read: {why}"))
        })
    }
}

/// Evidence a transaction carries: a claim that a verify service of the
/// chain checks against a proof BEFORE any action runs. An action that
/// requires the claim (it recomputes it from its own arguments) then knows
/// the proof was accepted: a finality proof of another chain, say. The
/// claim and the proof are the plugin's bytes: no host interprets them, and
/// they have no part in which keys sign.
///
/// The verify service is constrained by the host, not by the plugin: an
/// app's plugin may name only its own account or an account installed by
/// the same package as the app, and never one of the chain's key verifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Evidence {
    /// The account of a verify service: its number (a numbered account of
    /// a service, `name+255`, is a number like any other).
    pub verify_service: AccountNumber,
    /// The claim's bytes: 1 to [`MAX_CLAIM`].
    pub claim: Vec<u8>,
    /// The proof for it: at most [`MAX_PROOF`] bytes.
    pub proof: Vec<u8>,
}

/// The most pieces of evidence one transaction carries.
pub const MAX_EVIDENCE: usize = 8;
/// The most bytes of one proof.
pub const MAX_PROOF: usize = 1 << 20;
/// The most bytes of all the proofs of one transaction together. (A node
/// does not bill a proof to the sender today, neither its bytes nor the
/// time of checking it, gofractally/psibase#2367: so the bound is here.)
pub const MAX_PROOFS_TOTAL: usize = 1 << 20;
/// The most bytes of one claim (and it has at least one).
pub const MAX_CLAIM: usize = 64;

/// The chain's key verifiers: what checks the signatures of accounts. No
/// evidence names one, whatever a package lists.
///
/// EXACTLY the accounts of the library's table of verifiers that take a
/// key by its type (`psibase::verifier`: the allowed verifiers of every
/// key type), and no other name. The four are written out here because
/// this crate links no chain crate (a client plugin's module carries
/// none); a test holds the list equal to the table
/// (packages/system/MultiAuth/client-plugin/tests/key_verifiers.rs, in a
/// crate that links both). `verify-bls` is not one of them: its keys are
/// not account keys.
///
/// AS NUMBERS, made when this crate is compiled: a piece of evidence is
/// held against them by its verify service's number.
pub const KEY_VERIFIERS: &[AccountNumber] = &[
    crate::account!("verify-k1"),
    crate::account!("verify-r1"),
    crate::account!("verify-br1"),
    crate::account!("verify-384"),
];

/// Why evidence is out of bounds, in words; `None`: within them. The
/// broker checks this, and the host once more before it signs.
pub fn evidence_out_of_bounds(evidence: &[Evidence]) -> Option<String> {
    if evidence.len() > MAX_EVIDENCE {
        return Some(format!(
            "a transaction carries at most {MAX_EVIDENCE} pieces of evidence"
        ));
    }
    for piece in evidence {
        if piece.claim.is_empty() || piece.claim.len() > MAX_CLAIM {
            return Some(format!("a claim is 1 to {MAX_CLAIM} bytes"));
        }
        if piece.proof.len() > MAX_PROOF {
            return Some(format!("a proof is at most {MAX_PROOF} bytes"));
        }
    }
    if evidence
        .iter()
        .map(|piece| piece.proof.len())
        .sum::<usize>()
        > MAX_PROOFS_TOTAL
    {
        return Some(format!(
            "the proofs of one transaction are at most {MAX_PROOFS_TOTAL} bytes together"
        ));
    }
    None
}

/// The most accounts one request lends ([`crate::Envelope::lends`]).
pub const MAX_LENT: usize = 8;

/// Why a list of lent accounts is out of bounds, in words; `None`: within
/// them. A list is 1 to [`MAX_LENT`] different numbers, none of them 0: an
/// empty list is not "nothing lent" (that is said by saying no list), and
/// no account has the number 0. The one statement of the rule, for a
/// module before it sends and for the broker when it takes the envelope.
pub fn lent_out_of_bounds(accounts: &[AccountNumber]) -> Option<&'static str> {
    if accounts.is_empty() {
        return Some("a request that lends names at least one account: nothing lent is said by saying no list");
    }
    if accounts.len() > MAX_LENT {
        // The words say MAX_LENT's figure a second time; a test holds the
        // two together (tests/contract_shapes.rs).
        return Some("a request lends at most 8 accounts");
    }
    if accounts.iter().any(|account| account.value == 0) {
        return Some("a lent account is an account's number: 0 is no account's");
    }
    if accounts
        .iter()
        .enumerate()
        .any(|(at, account)| accounts[..at].contains(account))
    {
        return Some("a request lends an account once: the list names one twice");
    }
    None
}

/// The most stored actions one [`show`] holds.
pub const MAX_SHOWN: usize = 16;

/// The most bytes the BODY of one [`show`] is, PACKED: what crosses from
/// the plugin to the host, which is the list with each action's four
/// members and their places, and not the arguments (`data`) alone. A host
/// holds a show to it by the length of what came, before it unpacks
/// anything ([`show_too_long`]). The envelope around it is not counted,
/// and whatever carries an envelope must carry a body of that length.
///
/// ONE ITEM HAS NO SMALLER BOUND OF ITS OWN. A stored action is shown
/// whatever it is (a stored `setCode` carries a whole program), so one
/// item may be as long as an action in a transaction may be, and the
/// chain gives an action no figure of its own: it holds the whole
/// transaction, with its proofs, to its `maxBlockSize`, which a chain
/// sets (4 MiB where it says nothing) and which is never over 8 MiB. That
/// ceiling is this figure: no chain takes an action longer than it. What
/// a particular chain takes is less, and is its host's to know.
pub const MAX_SHOWN_BYTES: usize = 8 << 20;

/// Why a show's body of `packed` bytes is too long, in fixed words;
/// `None`: it is within [`MAX_SHOWN_BYTES`]. For a host, on the length of
/// the body that came, BEFORE it unpacks any of it; a list it has
/// unpacked, or one a module is about to send, is held by
/// [`stored_out_of_bounds`], which says the same words.
pub fn show_too_long(packed: usize) -> Option<&'static str> {
    // The words say MAX_SHOWN_BYTES's figure a second time; a test holds
    // the two together (tests/show.rs).
    (packed > MAX_SHOWN_BYTES).then_some("the stored actions of one show are at most 8 MiB packed")
}

/// The length of the body of [`show`] for this list, as it packs: psio
/// counts it, nothing is packed.
fn show_body_len(stored: &[Stored]) -> usize {
    psio::pssz::PsszPack::<psio::Pssz>::pssz_size(&(stored,))
}

/// Why a list of stored actions is out of a show's bounds, in fixed
/// words; `None`: within them. At most [`MAX_SHOWN`] actions (none is a
/// show of nothing); each with a service, a method and a sender that are
/// not 0 (no account and no method has that number); the body they pack
/// to at most [`MAX_SHOWN_BYTES`] ([`show_too_long`]). Outside them the
/// WHOLE show is refused.
///
/// THE ONE STATEMENT OF THE RULE. [`show`] holds a list to it before
/// anything is sent, and A HOST MUST CHECK BY IT TOO when it takes a
/// show: a module need not be built on this crate, and one that is can
/// send any body.
///
/// A 0 REFUSES THE WHOLE SHOW; the record is not listed beside the
/// others. That fails closed, on purpose: a record with a service, a
/// method or a sender of 0 is nobody's, no app can show what it is, and a
/// show that leaves out part of what was stored is one nobody should
/// decide by, since what a person cannot see they do not sign. (The rule
/// that an item over a bound is LISTED in the host's words and does not
/// refuse the rest is about an item's SIZE, where a chain takes less than
/// this crate's ceiling. It is the host's rule, and is not here.)
pub fn stored_out_of_bounds(stored: &[Stored]) -> Option<&'static str> {
    if stored.len() > MAX_SHOWN {
        // The words say MAX_SHOWN's figure a second time; a test holds
        // the two together (tests/show.rs).
        return Some("a show holds at most 16 stored actions");
    }
    let mut arguments = 0usize;
    for item in stored {
        if item.service.value == 0 {
            return Some("a stored action's service is an account's number: 0 is no account's");
        }
        if item.method.value == 0 {
            return Some("a stored action's method is a method's number: 0 is no method's");
        }
        if item.sender.value == 0 {
            return Some("a stored action's sender is an account's number: 0 is no account's");
        }
        arguments = arguments.saturating_add(item.data.len());
    }
    // A body is longer than the arguments in it. Looking at their sum
    // first (which saturates) keeps the exact length below a sum of at
    // most 8 MiB and a few hundred bytes: it cannot wrap on any target.
    show_too_long(arguments).or_else(|| show_too_long(show_body_len(stored)))
}

/// A question for the user, shown by the client and never by a view.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Question {
    pub title: String,
    pub text: String,
    /// What can be answered; the answer is the index of one.
    pub choices: Vec<String>,
}

crate::interface! {
    /// The broker's services.
    pub trait Api = "host" {
        /// A query of the plugin's own service, as the signed-in user: an
        /// opaque request, the answer's bytes. Use [`query`] for GraphQL
        /// text, [`query_as`] for another form.
        fn query(request: Query) -> Vec<u8>;
        /// The same, with the block the answer was read at (see
        /// [`crate::stamp`]). Use [`read`]. A client that has no such
        /// service answers "no such method" (`Error::is_unknown_method`): then use `query`.
        fn read(request: Query) -> crate::stamp::Stamped;
        /// The same, of block `at_least` or later: the client asks the
        /// node for that block (`Psibase-At-Least-Block`), and an answer
        /// the node still stamps a little earlier is asked for again by
        /// the client (a bounded number of times; then it is given as it
        /// is, and its stamp says so: [`crate::stamp::against_floor`]).
        /// Use [`read_at`]. EVERY read (`query`, `read`) is already asked
        /// for at the block of the last event the client delivered and of
        /// the user's last transaction: `at_least` is for a block only
        /// the plugin knows of.
        fn read_at(request: Query, at_least: u32) -> crate::stamp::Stamped;
        /// The same query on the event socket: answered at a block, then
        /// followed by the service's events from the next block on. Use
        /// [`subscribe`].
        fn subscribe(request: Query) -> Update;
        /// One transaction of these actions, shown to the user, signed and
        /// pushed. Replies when it was applied, or with why it was not.
        fn submit(actions: Vec<Action>) -> Applied;
        /// Asks the user. The index of the choice taken.
        fn ask(question: Question) -> u32;
        /// Replies after this long. For the pause before trying again what
        /// just failed; nothing is polled with it.
        fn sleep(ms: u32);
        /// One transaction that several plugins add to. `tx_open` gives its
        /// handle; `tx_add` adds actions of the calling plugin's own
        /// service; `tx_submit` (the opener only) has it signed and pushed;
        /// `tx_drop` (the opener only) forgets it. Use [`open_transaction`]
        /// and [`callers_transaction`].
        fn tx_open() -> u64;
        fn tx_add(handle: u64, actions: Vec<Action>);
        /// `tx_add` by a plugin that JOINED the transaction, with its word
        /// that the user allowed these actions: `how` is an [`Allowed`].
        /// Use [`SharedTransaction::add_allowed`]. A host without it
        /// answers "no such method".
        fn tx_add_allowed(handle: u64, actions: Vec<Action>, how: u8);
        fn tx_submit(handle: u64) -> Applied;
        fn tx_drop(handle: u64);
        /// The handle of the transaction the caller was asked into: the
        /// one open for the request it is serving, found by the chain of
        /// requests above it. None: nobody above opened one. Use
        /// [`callers_transaction`]. A host without it answers "no such
        /// method".
        fn tx_callers() -> Option<u64>;
        /// Attaches evidence to a transaction the caller opened or was
        /// asked into, and no action. Use [`SharedTransaction::evidence`]. A
        /// host without it answers "no such method".
        fn tx_prove(handle: u64, evidence: Vec<Evidence>);
        /// `submit`, for a transaction the user approved BEFOREHAND with
        /// this plugin (a standing permission the plugin keeps): signed
        /// and pushed without a question whoever started it. `permission`
        /// says, for the user's eyes, under what. Its actions are the
        /// calling plugin's own service's, as always: a plugin speaks for
        /// what its own service does and for nothing else. The permission
        /// is the plugin's own saved row and the decision is the plugin's:
        /// no host keeps a record of one, and a host signs on this word.
        fn submit_under(actions: Vec<Action>, permission: String) -> Applied;
        /// `submit`, with evidence ([`Evidence`]): one transaction of the
        /// calling plugin's own service's actions that also carries claims
        /// and their proofs. The only way evidence gets into a
        /// transaction: none can be added to a shared transaction, and
        /// none goes under a standing permission. Use
        /// [`Transaction::evidence`]. A host without it answers "no such
        /// method".
        fn submit_with(actions: Vec<Action>, evidence: Vec<Evidence>) -> Applied;
        /// Brings the calling plugin's OWN app's view to the front, for a
        /// decision only that app can explain to the user (see [`present`]).
        fn present(route: String, request: String);
        /// The decision of `request` is made: the client goes back to the
        /// view that was in front, and the call that needed the decision is
        /// delivered to this plugin once more.
        fn dismiss(request: String);
        /// See [`dismiss_to`]. A host without it answers "no such method".
        fn dismiss_to(request: String, asker: String, back: String);
        /// See [`show`]. A host without it answers "no such method".
        fn show(stored: Vec<Stored>);
        /// See [`shown`]. A host without it answers "no such method".
        fn shown() -> Stored;
        /// A row of one of the calling module's persistent tables.
        ///
        /// OF ALL THREE TABLE CALLS: the packed arguments are at most
        /// [`crate::page::MAX_TABLE_CALL`] bytes, and a host holds a
        /// call to that by the length of the body that came, BEFORE it
        /// unpacks any of it ([`crate::page::table_call_too_long`]). No
        /// type and no store can do that for it.
        ///
        /// THE NAME AND THE KEY HAVE NO TYPE THAT BOUNDS THEM (each is an
        /// argument by itself). A host that answers from
        /// [`crate::store::Store`] is held by it: `Store::get` refuses a
        /// longer name or key. A host that keeps its rows otherwise MUST
        /// CALL [`crate::page::name_out_of_bounds`] and
        /// [`crate::page::key_out_of_bounds`] and refuse in their words.
        /// Use [`crate::Table::get`], which does before it sends.
        fn table_get(table: String, key: Vec<u8>) -> Option<Vec<u8>>;
        /// A page of one of the calling module's persistent tables, in
        /// key order: the rows after the key `after` or before the key
        /// `before` (each exclusive), each with its key as its cursor.
        /// KEYS ARE BYTES both ways: no cursor is text. (It replaced
        /// `table_range`, whose cursors were text: one way to read a
        /// table.) A key is at most [`crate::page::MAX_KEY`] bytes, held
        /// on the types both ways; the table's name is held as in
        /// `table_get`. THE ROWS OF ONE ANSWER are at most
        /// [`crate::page::MAX_PAGE`] (held on the type) and at most
        /// [`crate::page::MAX_PAGE_BYTES`] together: a host ENDS THE
        /// PAGE before the row that would pass that, hands at least one
        /// row where there is one, and says that rows lie beyond
        /// ([`crate::store::Store::scan`] does). Use
        /// [`crate::Table::scan`], or [`crate::Table::range`] for text
        /// cursors.
        fn table_scan(table: String, page: ScanPage) -> ScanConnection;
        /// Writes of the calling module's persistent tables, applied
        /// together or not at all: at most [`crate::page::MAX_WRITES`]
        /// of them, each with a name, a key and values within their
        /// mosts, and all of them packing to at most
        /// [`crate::page::MAX_TABLE_CALL`] bytes. The key and the values
        /// are held on [`Write`]; THE COUNT, THE NAMES AND THE WHOLE
        /// HAVE NO TYPE THAT BOUNDS THEM. A host on
        /// [`crate::store::Store`] is held by `Store::apply`; any other
        /// MUST CALL [`crate::store::writes_out_of_bounds`] and refuse
        /// in its words; and EVERY host looks at the body's length first
        /// (see `table_get`). Use [`crate::Table`] or [`crate::Batch`].
        fn table_apply(writes: Vec<Write>) -> bool;
        // ---- the user's own files (see [`pick_files`]); a host without
        // them answers "no such method" ----
        /// The host shows ITS OWN chooser and answers what the user chose
        /// there; nothing chosen: an empty list. Use [`pick_files`].
        fn pick_files(options: PickOptions) -> Vec<Picked>;
        /// A chosen file, again.
        fn file_info(handle: u64) -> Picked;
        /// Bytes of a chosen file: at most [`MAX_READ`] of them, from
        /// `offset`; fewer where the file ends.
        fn read_file(handle: u64, offset: u64, length: u32) -> Vec<u8>;
        /// The host asks the user where a file is to be kept
        /// (`suggested_name` is the app's proposal for its name). None:
        /// nowhere. Use [`save_file`].
        fn save_file(suggested_name: String) -> Option<Picked>;
        /// Bytes of the file being kept, at `offset` (at most [`MAX_READ`]).
        fn write_file(handle: u64, offset: u64, bytes: Vec<u8>);
        /// The file is whole: it is where the user said, under its name.
        /// Until then it is beside it, under a name that says it is a part.
        fn finish_file(handle: u64);
        // ---- a host outside the network (see [`outside`]); a host without
        // it answers "no such method" ----
        /// One request to `https://<host><path>`, if the user's list
        /// allows it. Use [`outside`].
        fn outside(host: String, request: OutsideRequest) -> OutsideResponse;
        // ---- the user's key in THIS app (see [`app_decap`]); a host
        // without a vault answers "no such method" ----
        /// The secret of each box sealed to the user's key in the asking
        /// plugin's app. Use [`app_decap`].
        fn app_decap(key: AppKey, expected: Vec<u8>, items: Vec<DecapItem>) -> Vec<Vec<u8>>;
        /// The public key of the asking plugin's app's plain key under a
        /// label. Use [`app_pub`].
        fn app_pub(label: String) -> Vec<u8>;
        /// The extended public key of the asking plugin's app's extended
        /// key under a label. Use [`app_xpub`].
        fn app_xpub(label: String) -> Vec<u8>;
        /// Has the user's ONE key in the asking plugin's app published,
        /// with the next transaction they make there. Use [`app_publish`].
        fn app_publish(kind: u8) -> u8;
        /// A signature for each digest, under the user's signing key in
        /// the asking plugin's app. Use [`app_sign`].
        fn app_sign(expected: Vec<u8>, items: Vec<SignItem>) -> Vec<Vec<u8>>;
        // ---- the app's own sealed data of the user (see [`app_seal`]); a
        // host without a vault answers "no such method" ----
        /// `data` sealed by the user's vault for the asking module's app
        /// under `name`. Use [`app_seal`].
        fn app_seal(name: String, data: Vec<u8>) -> Vec<u8>;
        /// What was sealed for the asking module's app under `name`. Use
        /// [`app_open`].
        fn app_open(name: String, sealed: Vec<u8>) -> Vec<u8>;
        // ---- a sealed module of THIS app, run by the user's vault (see
        // [`sealed_run`]); a host without a vault answers "no such
        // method" ----
        /// `method` of the asking plugin's app's sealed module `module`,
        /// run on the opened `records` and `args`. Use [`sealed_run`].
        fn sealed_run(module: String, method: String, records: Vec<Vec<u8>>, args: Vec<u8>) -> SealedAnswer;
        /// `method` of the sealed module `module` of `package`'s site,
        /// whose bytes have the SHA-256 `hash`, run for the asking
        /// plugin's app. Use [`sealed_run_shared`].
        fn sealed_run_shared(package: String, module: String, hash: String, method: String, records: Vec<Vec<u8>>, args: Vec<u8>) -> SealedAnswer;
        // ---- the keys under THIS app's own sub-seeds (see [`vault_sign`]):
        // a wallet's. Only for the app's own plugin, inside a call the
        // app's own page began; a host without a vault answers "no such
        // method" ----
        /// Whether the user's vault can be used on this device now: one
        /// of [`vault_state`]. Use [`vault_status`].
        fn vault_status() -> u8;
        /// The extended public key at a path under one of the asking
        /// plugin's app's sub-seeds: 78 bytes. Use [`vault_xpub`].
        fn vault_xpub(key: VaultKey) -> Vec<u8>;
        /// A signature for each item, by the key at its path under one
        /// of the asking plugin's app's sub-seeds. Use [`vault_sign`].
        fn vault_sign(items: Vec<VaultSignItem>) -> Vec<Vec<u8>>;
        /// The names of the phrases the user brought in for the asking
        /// plugin's app. Use [`vault_names`].
        fn vault_names() -> Vec<String>;
        /// A ticket for the vault's own page to show, or take in, a
        /// phrase of the asking plugin's app. Use [`vault_ticket`].
        fn vault_ticket(kind: u8, seed: String) -> String;
        // ---- the ask (see [`key_ask`]): for the key directory's plugin
        // ALONE; a host without a vault answers "no such method" ----
        /// The 49 bytes to put beside a message to `to` in `app`. Use
        /// [`key_ask`].
        fn key_ask(to: String, app: String) -> MadeAsk;
        /// The user's vault's answer to `from`'s ask about `app`. Use
        /// [`key_answer`].
        fn key_answer(from: String, app: String, ask: Vec<u8>) -> Vec<u8>;
        /// What `from`'s answer says. Use [`key_answer_open`].
        fn key_answer_open(from: String, app: String, ask: Vec<u8>, answer: Vec<u8>) -> OpenedAnswer;
        // ---- sending in the background (see [`background`]); a host
        // without it answers "no such method" ----
        /// Whether the person switched "Background transactions" on for
        /// the asking plugin's app, for the account signed in now. Use
        /// [`background`].
        fn background() -> bool;
        /// Has the person asked, once, whether the asking plugin's app may
        /// send in the background; `reason` is the app's own words for
        /// why. Use [`background_ask`].
        fn background_ask(reason: String) -> bool;
        /// Replies at `unix_seconds` by the host's clock, never before it.
        /// Use [`wake_at`].
        fn wake_at(unix_seconds: u64);
        // ---- what accounts are called (see [`account_names`]); a host
        // without them answers "no such method" ----
        /// The name of each account, in the order asked: at most
        /// [`crate::names::MAX_ACCOUNT_NAMES`] numbers. Use [`account_names`].
        fn account_names(numbers: Vec<u64>) -> Vec<String>;
        /// The number of the account registered under exactly `spelling`;
        /// none if there is none. Use [`account_of`].
        fn account_of(spelling: String) -> Option<u64>;
        // ---- which code checks the chain's keys (see [`key_checkers`]);
        // a host without it answers "no such method" ----
        /// The body of the node's `GET /common/checkers`, as the node gave
        /// it. Use [`key_checkers`].
        fn key_checkers() -> Vec<u8>;
    }
}

/// What an answer to an ask says ([`key_answer_open`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OpenedAnswer {
    /// False: it is not the asked account's answer to an ask of this
    /// user's about that app (or it is not an answer at all). Then the
    /// rest is empty.
    pub opened: bool,
    /// 1: the app's plain key under `enc` (33 bytes); 2: its extended key
    /// (65 bytes).
    pub kind: u8,
    pub key: Vec<u8>,
    /// The asked account's published first-contact key (65 bytes) AS THE
    /// HOST READ IT FROM THE CHAIN, under which the answer opened.
    pub first_contact: Vec<u8>,
}

/// An ask the user's vault made ([`key_ask`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MadeAsk {
    /// `nonce[16] || eph[33]`.
    pub ask: Vec<u8>,
    /// The asked account's published first-contact key (65 bytes) AS THE
    /// HOST READ IT FROM THE CHAIN: the ask is for that key and no other.
    pub first_contact: Vec<u8>,
}

/// An ask is `nonce[16] || eph[33]`.
pub const KEY_ASK_LEN: usize = 49;
/// An answer is `nonce[16] || box`: a plain key's, or an extended key's.
pub const KEY_ANSWER_LENS: [usize; 2] = [66, 98];

/// THE ASK (`packages/user/KeyRoots/APP-KEYS-DESIGN.md`, 6C): an account's
/// privately derived key in an app, learned from the account's own vault
/// by two values that ride in messages the two people send anyway. THESE
/// THREE CALLS ARE THE KEY DIRECTORY'S PLUGIN'S ALONE (`key-roots`: the
/// broker refuses every other caller); an app's plugin calls the
/// directory's `key_of` and `key_reply` and carries what they give.
///
/// `key_ask`: the ask to put beside a message to `to` in `app`, made by
/// the user's vault for `to`'s published first-contact key. THE HOST
/// READS THAT KEY FROM THE CHAIN ITSELF and makes the ask's 16 random
/// bytes itself: neither is the caller's to give. Everything in and out
/// is public.
pub fn key_ask(to: &str, app: &str) -> Call<MadeAsk> {
    api::Proxy(Remote::new(HOST)).key_ask(to.to_string(), app.to_string())
}

/// THE USER'S VAULT'S ANSWER to an ask about `app`: its own key in `app`
/// under `enc`, of the kind the app declared on this device (plain where
/// it declared none), sealed for whoever made the ask. `from` is who the
/// app says sent it: used only to bound how often the vault is asked.
/// Nothing of the caller's is sealed or signed. REFUSED (the kind
/// [`KEY_HELD`]) for an app whose published key the user removed and
/// holds: the asker then stays on the public child. And refused outside
/// a call that a page of `app` began: an answer is made when the person
/// replies there, never when a message arrives.
pub fn key_answer(from: &str, app: &str, ask: Vec<u8>) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).key_answer(from.to_string(), app.to_string(), ask)
}

/// The failure kind of [`key_answer`] for an app whose key the user
/// removed and holds.
pub const KEY_HELD: &str = "key-held";

/// WHAT `from`'S ANSWER SAYS, opened by the user's vault under `from`'s
/// published first-contact key as the host reads it from the chain: it
/// opens only if whoever made it holds the private half of that key's
/// ask child. `ask`: the ask this device made for (`from`, `app`); an
/// answer that does not name it is not taken to the vault.
pub fn key_answer_open(from: &str, app: &str, ask: Vec<u8>, answer: Vec<u8>) -> Call<OpenedAnswer> {
    api::Proxy(Remote::new(HOST)).key_answer_open(from.to_string(), app.to_string(), ask, answer)
}

/// WHICH KEY of the user's in the asking plugin's app: see [`app_decap`].
/// Make one with [`AppKey::plain`], [`AppKey::child`],
/// [`AppKey::first_contact`] (or [`AppKey::root`], the form before these).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AppKey {
    /// One of [`app_key`]'s.
    pub kind: u8,
    /// The app's own label of the key: 1 to [`MAX_APP_LABEL`] bytes of
    /// `[a-z0-9][a-z0-9._-]*`; empty where the kind has none.
    pub label: String,
    /// For a child: which (not 0). Otherwise 0.
    pub child: u64,
}

/// The kinds of an [`AppKey`].
pub mod app_key {
    /// The app's child of the account's `enc` KEY ROOT: the form before
    /// the others. It goes with the root.
    pub const ROOT: u8 = 0;
    /// The app's own key under a label: nobody can compute it from
    /// anything published.
    pub const PLAIN: u8 = 1;
    /// A child of the app's own extended key under a label.
    pub const CHILD: u8 = 2;
    /// The app's child of the account's first-contact key: what a sender
    /// seals to before the account ever opened the app.
    pub const FIRST_CONTACT: u8 = 3;
    /// The app's own extended key under a label: only for [`super::app_xpub`];
    /// nothing is sealed to it.
    pub const EXTENDED: u8 = 4;
}

impl AppKey {
    pub fn root() -> AppKey {
        AppKey::default()
    }
    pub fn plain(label: &str) -> AppKey {
        AppKey {
            kind: app_key::PLAIN,
            label: label.to_string(),
            child: 0,
        }
    }
    pub fn child(label: &str, child: u64) -> AppKey {
        AppKey {
            kind: app_key::CHILD,
            label: label.to_string(),
            child,
        }
    }
    pub fn first_contact() -> AppKey {
        AppKey {
            kind: app_key::FIRST_CONTACT,
            ..AppKey::default()
        }
    }
    pub fn extended(label: &str) -> AppKey {
        AppKey {
            kind: app_key::EXTENDED,
            label: label.to_string(),
            child: 0,
        }
    }
}

/// The most bytes of a key's label.
pub const MAX_APP_LABEL: usize = 32;
/// The most labels one app's plugin names in a session.
pub const MAX_APP_LABELS: usize = 32;

/// Whether `label` is one: 1 to [`MAX_APP_LABEL`] bytes of
/// `[a-z0-9][a-z0-9._-]*` (`psibase_app_keys::is_label`).
pub fn is_app_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= MAX_APP_LABEL
        && plain(&bytes[0])
        && bytes
            .iter()
            .all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
}

/// Why `key` is not a key a box can have been sealed to, in words;
/// `None`: it is one. Every host holds a request to this (the broker
/// does, for all of them).
pub fn app_key_fault(key: &AppKey) -> Option<String> {
    let label = || {
        format!("a label is 1 to {MAX_APP_LABEL} of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit")
    };
    match key.kind {
        app_key::ROOT | app_key::FIRST_CONTACT if key.label.is_empty() && key.child == 0 => None,
        app_key::ROOT | app_key::FIRST_CONTACT => {
            Some("this kind of key has no label and no child".to_string())
        }
        app_key::PLAIN if !is_app_label(&key.label) => Some(label()),
        app_key::PLAIN if key.child != 0 => Some("a plain key has no child".to_string()),
        app_key::PLAIN => None,
        app_key::CHILD if !is_app_label(&key.label) => Some(label()),
        app_key::CHILD if key.child == 0 => Some("a child is a number that is not 0".to_string()),
        app_key::CHILD => None,
        _ => Some(
            "a key is the app's plain key, a child of its extended key, or its first-contact key"
                .to_string(),
        ),
    }
}

/// One box to be opened: see [`app_decap`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DecapItem {
    /// The box's one-time public key: 33 bytes, compressed secp256k1.
    pub eph: Vec<u8>,
    /// What the box is (the app's message type name and its schema
    /// version): at most 256 bytes, bound into the secret.
    pub context: Vec<u8>,
}

/// One digest to be signed: see [`app_sign`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SignItem {
    /// SHA-256 of what is signed: 32 bytes.
    pub digest: Vec<u8>,
    /// What is signed (the app's message type name and its schema
    /// version): at most 256 bytes, bound into what the key signs.
    pub context: Vec<u8>,
}

/// The most items one [`app_decap`] or [`app_sign`] takes.
pub const MAX_APP_ITEMS: usize = 256;
/// The most bytes of an item's context; it has at least one.
pub const MAX_APP_CONTEXT: usize = 256;

/// Why these arguments are not a request for the user's key in an app, in
/// words; `None`: they are one. EVERY HOST holds a request to this before
/// its vault is asked (the broker does, for all of them): 1 to
/// [`MAX_APP_ITEMS`] items; `expected` empty or 33 bytes; a one-time key
/// of 33 bytes, or a digest of 32; a context of 1 to [`MAX_APP_CONTEXT`]
/// bytes. `value`: each item's one-time key or digest.
pub fn app_request_fault<'a>(
    sign: bool,
    expected: &[u8],
    items: impl ExactSizeIterator<Item = (&'a [u8], &'a [u8])>,
) -> Option<String> {
    if !expected.is_empty() && expected.len() != 33 {
        return Some("the expected key is 33 bytes, or empty".to_string());
    }
    if items.len() == 0 {
        return Some("nothing to do: no items".to_string());
    }
    if items.len() > MAX_APP_ITEMS {
        return Some(format!("at most {MAX_APP_ITEMS} items at a time"));
    }
    for (value, context) in items {
        if value.len() != if sign { 32 } else { 33 } {
            return Some(
                if sign {
                    "a digest is 32 bytes"
                } else {
                    "a box's one-time key is 33 bytes"
                }
                .to_string(),
            );
        }
        if context.is_empty() || context.len() > MAX_APP_CONTEXT {
            return Some(format!(
                "a context is 1 to {MAX_APP_CONTEXT} bytes: the message type and its version"
            ));
        }
    }
    None
}

/// THE USER'S KEY IN THIS APP, USED BY THE VAULT. Every account publishes
/// two key roots (the service `key-roots`); the account's key in an app is
/// derived from a root and the app's account number, by anyone for the
/// public half and only by the account's own vault for the private half.
/// A plugin never holds that private key: it asks for what the key DOES.
///
/// `app_decap` answers, for each item, the 32-byte secret of a box sealed
/// to the user's encryption key in THE ASKING PLUGIN'S OWN APP (the host
/// knows which app's plugin asks; a plugin cannot name another). The
/// secret opens that one box (`psibase_app_keys::box_open`); it is of no
/// use for any other box, app, account or context.
///
/// FOR WHOM: what the app's own view asked its plugin, or the plugin does
/// by itself (an update of a subscription it keeps). While the plugin
/// serves a request another app's plugin sent it, the key is not used
/// ([`crate::kind::HOST`]); the same holds for [`app_sign`],
/// [`app_seal`] and [`app_open`].
///
/// `expected`: the user's public key in this app as the plugin derived it
/// from the chain's row, or empty. Where the vault of this device derives
/// another (a passkey that is not the one the roots were made with) the
/// failure is [`crate::kind::OTHER_PASSKEY`] instead of secrets that open
/// nothing.
///
/// FAILURES: [`crate::kind::NOT_SIGNED_IN`]; [`crate::kind::VAULT_LOCKED`]
/// (the user's vault is not open on this device now);
/// [`crate::kind::VAULT_APART`] (this browser keeps the vault's storage
/// apart under this page, and nothing that could do this is carried
/// there); [`crate::kind::OTHER_PASSKEY`]; [`crate::kind::HOST`] for a
/// malformed item. A terminal answers "no such method".
///
/// `key`: WHICH of the user's keys in this app the boxes were sealed to.
/// [`AppKey::plain`]: the app's own key under a label, the one it
/// published ([`app_pub`]). [`AppKey::child`]: a child of the app's own
/// extended key under a label ([`app_xpub`]). [`AppKey::first_contact`]:
/// what a sender sealed to before the user ever opened this app (the
/// app's child of the account's first-contact key, which the account
/// published once for every app). The vault makes the key for THIS app
/// only: another app's plugin asking gets another key and a secret that
/// opens nothing. `expected` is then the public key the box was sealed
/// to (for a child and for first contact: the child's). A secret is
/// answered for every well-formed item, whether or not it opens anything.
pub fn app_decap(key: AppKey, expected: Vec<u8>, items: Vec<DecapItem>) -> Call<Vec<Vec<u8>>> {
    api::Proxy(Remote::new(HOST)).app_decap(key, expected, items)
}

/// THE PUBLIC KEY (33 bytes, compressed secp256k1) of the user's own key
/// in the asking plugin's app under `label`: a key the user's vault
/// makes from the app's private extension of the account's master, which
/// NOBODY CAN COMPUTE FROM ANYTHING PUBLISHED. The app publishes it for
/// others to seal to, or seals to it itself (which needs no publication).
/// `label`: the app's own name for the key, 1 to [`MAX_APP_LABEL`] bytes
/// of `[a-z0-9][a-z0-9._-]*`; at most [`MAX_APP_LABELS`] a session. The
/// failures are [`app_decap`]'s.
pub fn app_pub(label: &str) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).app_pub(label.to_string())
}

/// The most [`app_seal`] seals in one call: settings, not files.
pub const MAX_SEAL: usize = 256 * 1024;
/// The most a sealed thing is ([`app_open`]): one packed record around
/// the ciphertext, 37 bytes more than the most that is sealed (the
/// record's version, its nonce of 12, the tag of 16 and the record's own
/// framing). The vaults make the figure from the record itself and refuse
/// one byte more; this is that figure, held to it by a test on each side.
pub const MAX_SEALED: usize = MAX_SEAL + 37;

/// Whether `name` is one data is sealed under: 1 to 64 bytes of
/// `[a-z0-9][a-z0-9._-]*`.
pub fn is_seal_name(name: &str) -> bool {
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && plain(&bytes[0])
        && bytes
            .iter()
            .all(|b| plain(b) || matches!(b, b'.' | b'_' | b'-'))
}

/// Why a sealing (`open` false) or an opening is not one the contract
/// allows; None: it is.
pub fn seal_fault(open: bool, name: &str, len: usize) -> Option<String> {
    if !is_seal_name(name) {
        return Some("the name is not one data is sealed under: 1 to 64 of a-z, 0-9, `.`, `_`, `-`, the first a letter or a digit".to_string());
    }
    if len > if open { MAX_SEALED } else { MAX_SEAL } {
        return Some(format!(
            "more than {MAX_SEAL} bytes are not sealed in one piece"
        ));
    }
    None
}

/// `data`, SEALED FOR THE ASKING MODULE'S APP AND ITS USER under `name`
/// (the app's own name for the data: [`is_seal_name`]), at most
/// [`MAX_SEAL`] bytes: what an app keeps for a user in the user's own
/// files, where anybody who can read the file reads ciphertext.
///
/// THE KEY NEVER COMES HERE. The module asks the client (in a terminal:
/// the cli supervisor), which says WHICH APP by its own record of whose
/// module asked (no argument is an app or an account) and has the
/// user's vault seal; bytes come back. What is sealed is bound to the
/// network, the account, the app and the name: it opens for no other.
/// It is what the app's page in a browser has sealed there, so either
/// opens the other's.
///
/// Fails `vault-locked` where the vault is locked or does not hold what
/// it seals with (in a terminal: sign in through the browser again),
/// `not-signed-in`, and `host` for what is not a sealing.
pub fn app_seal(name: &str, data: Vec<u8>) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).app_seal(name.to_string(), data)
}

/// WHAT [`app_seal`] (here, or the app's page in a browser) SEALED for
/// the asking module's app and its user under `name`. Fails `host` where
/// it was not sealed for this app, this account and this name, or was
/// changed; otherwise as [`app_seal`].
pub fn app_open(name: &str, sealed: Vec<u8>) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).app_open(name.to_string(), sealed)
}

/// What a sealed run answered: see [`sealed_run`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SealedAnswer {
    /// 0: the module answered. Otherwise the module refused, with this
    /// code of its own (never 0), and `result` and `sealed` are empty.
    pub declined: u32,
    /// The module's public result.
    pub result: Vec<u8>,
    /// What the module had sealed, in its order.
    pub sealed: Vec<Vec<u8>>,
}

/// The most records one [`sealed_run`] takes.
pub const MAX_SEALED_RECORDS: usize = 4096;
/// The most bytes of one [`sealed_run`]'s records and arguments together.
pub const MAX_SEALED_INPUT: usize = 4 * 1024 * 1024;

/// Whether `method` is one a sealed module is asked for: 1 to 64 bytes of
/// `[a-z][a-z0-9_]*`.
pub fn is_sealed_method(method: &str) -> bool {
    let bytes = method.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
}

/// Why these arguments are not a sealed run the contract allows; None:
/// they are one. EVERY HOST holds a request to this before its vault is
/// asked (the broker does, for all of them). `records`: each record's
/// length.
pub fn sealed_run_fault(
    module: &str,
    method: &str,
    records: impl ExactSizeIterator<Item = usize>,
    args: usize,
) -> Option<String> {
    if !is_seal_name(module) {
        return Some("the module's name is 1 to 64 of a-z, 0-9, `.`, `_`, `-`, the first a letter or a digit".to_string());
    }
    if !is_sealed_method(method) {
        return Some("a method is 1 to 64 of a-z, 0-9 and `_`, the first a letter".to_string());
    }
    if records.len() > MAX_SEALED_RECORDS {
        return Some(format!("at most {MAX_SEALED_RECORDS} records at a time"));
    }
    if records.sum::<usize>().saturating_add(args) > MAX_SEALED_INPUT {
        return Some(format!(
            "the records and the arguments are at most {MAX_SEALED_INPUT} bytes together"
        ));
    }
    None
}

/// Whether `hash` is how a sealed module of another package is named:
/// the SHA-256 of its bytes as 64 characters of `0-9` and `a-f`.
pub fn is_sealed_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Why these arguments are not a sealed run of another package's module
/// the contract allows; None: they are one. As [`sealed_run_fault`], and
/// the hash is [`is_sealed_hash`]. Whether the package is an app's name
/// is the broker's to say.
pub fn sealed_run_shared_fault(
    module: &str,
    hash: &str,
    method: &str,
    records: impl ExactSizeIterator<Item = usize>,
    args: usize,
) -> Option<String> {
    if !is_sealed_hash(hash) {
        return Some(
            "the hash is the SHA-256 of the module's bytes: 64 of 0-9 and a-f".to_string(),
        );
    }
    sealed_run_fault(module, method, records, args)
}

/// RUNS `method` OF A SEALED MODULE OF THE ASKING PLUGIN'S APP in the
/// user's vault, on records that module sealed before.
///
/// A sealed module is a wasm file of the app's own site,
/// `/client/sealed/<module>.wasm` (its interface:
/// packages/user/Vault/README.md, "Sealed runs"; an example:
/// examples/sealed-sum). The vault opens `records` with a key made from
/// the user's vault secret, the network, the account, THE APP and THE
/// SHA-256 OF THE MODULE'S BYTES, hands the opened records and `args` to
/// the module in a walled runner, seals what the module says to seal
/// with the same key, and answers the module's public result. So what a
/// module sealed opens for this app running those bytes alone: not for
/// another module, not for another build of this one, and not for
/// another app that puts the same bytes on its own site. A changed file
/// is another module: keep the old file on the site under its own name
/// for as long as records it sealed are to be opened.
///
/// THE KEY NEVER COMES HERE, and neither do the opened records: the
/// plugin is answered the module's `result` and the `sealed` bytes. The
/// module decides what its result says.
///
/// A MODULE MAY CALL LIBRARIES that other packages publish: sealed
/// modules its imports name by package, name and the hash of their bytes
/// (packages/user/Vault/README.md, "A library a module calls"). The host
/// fetches them; a library gets no key and no records, and the key stays
/// this module's.
///
/// At most [`MAX_SEALED_RECORDS`] records, and [`MAX_SEALED_INPUT`] bytes
/// of records and arguments together. It is done for what the app's own
/// view asked its plugin or the plugin does by itself, never for a
/// request another module made of it, and not inside a call that may
/// only read.
///
/// A module's own refusal is an answer ([`SealedAnswer::declined`]), not
/// a failure. Fails `vault-locked` and `vault-apart` as [`app_decap`]
/// does, `not-signed-in`, and `host` where the app's site has no such
/// module, the file is not a sealed module, the module stopped, or a
/// record was not sealed by this module for this app and account (the
/// text says which record). A terminal's host (`psicl`) answers it too,
/// from the same vault secret, where the account was signed in through
/// the browser; signed in with a key file its vault holds no secret of
/// the account, and the call fails `vault-locked`.
pub fn sealed_run(
    module: &str,
    method: &str,
    records: Vec<Vec<u8>>,
    args: Vec<u8>,
) -> Call<SealedAnswer> {
    api::Proxy(Remote::new(HOST)).sealed_run(module.to_string(), method.to_string(), records, args)
}

/// RUNS `method` OF A SEALED MODULE THAT ANOTHER PACKAGE PUBLISHES, for
/// the asking plugin's app: code many apps share, such as a prover, kept
/// once on its publisher's site (`/client/sealed/<module>.wasm` of
/// `package`).
///
/// THE MODULE IS NAMED BY ITS HASH: `hash` is the SHA-256 of its bytes,
/// 64 characters of `0-9` and `a-f`, as `sha256sum` prints it. The host
/// runs the file only if it is those bytes. Another package's code has no
/// other name here: its publisher could otherwise change what runs over
/// this app's new secrets, and a changed module could put a secret into a
/// result this app then publishes.
///
/// EVERYTHING ELSE IS [`sealed_run`]'s. The key is THIS APP's: what the
/// module seals for this app opens for this app running those bytes
/// alone, and not for the publisher's own app or any other app that runs
/// them. What comes out is whatever the module's methods say: an app that
/// needs rules of its own has a module of its own, which calls shared
/// code as a library (packages/user/Vault/README.md, "A library a module
/// calls").
/// Fails `host` also where the package's site has another build than the
/// one named.
pub fn sealed_run_shared(
    package: &str,
    module: &str,
    hash: &str,
    method: &str,
    records: Vec<Vec<u8>>,
    args: Vec<u8>,
) -> Call<SealedAnswer> {
    api::Proxy(Remote::new(HOST)).sealed_run_shared(
        package.to_string(),
        module.to_string(),
        hash.to_string(),
        method.to_string(),
        records,
        args,
    )
}

/// THE EXTENDED PUBLIC KEY (65 bytes: a compressed point, then a chain
/// code) of the user's extended key in the asking plugin's app under
/// `label`. Anybody who has it derives its children's public keys
/// (`psibase_app_keys::child_public`); only the user's vault opens what
/// is sealed to a child ([`AppKey::child`]). A key under the same label
/// from [`app_pub`] is another, unrelated key.
pub fn app_xpub(label: &str) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).app_xpub(label.to_string())
}

/// What [`app_publish`] answers: what is true of the user's published
/// key in the app NOW.
pub mod published {
    /// The directory holds this vault's key of the kind asked for.
    pub const PUBLISHED: u8 = 0;
    /// It will go with the user's next transaction from the app's own
    /// page. Nothing was sent for it and nothing will be sent alone.
    pub const PENDING: u8 = 1;
    /// The directory holds a key that this device's passkey does not
    /// make. Nothing is published over it.
    pub const OTHER_PASSKEY: u8 = 2;
    /// The directory holds this vault's key of the OTHER kind: an app
    /// has one row. The user removes it first (their account's panel).
    pub const OTHER_KIND: u8 = 3;
    /// The vault could not be asked (locked, not on this device, or a
    /// host that has none): nothing is pending.
    pub const NO_VAULT: u8 = 4;
    /// THE USER REMOVED IT (their account's panel) and has not said to
    /// publish it again: nothing is pending and nothing will be sent
    /// from this device until they do. Not an error: people who have
    /// not written to the user in the app reach them by first contact.
    pub const REMOVED: u8 = 5;
}

/// The kinds of key an app publishes ([`app_publish`]): the directory's.
pub mod publish_kind {
    /// The app's plain key under the label `enc`: what [`AppKey::plain`]
    /// `("enc")` opens and `app_pub("enc")` says.
    pub const PLAIN: u8 = 1;
    /// The app's extended key under the label `enc` (`app_xpub("enc")`):
    /// senders seal to its children ([`AppKey::child`]).
    pub const EXTENDED: u8 = 2;
}

/// HAS THE USER'S KEY IN THE ASKING PLUGIN'S APP PUBLISHED, so that
/// others can seal to it: ONE key an app and an account, of the `kind`
/// the app chose ([`publish_kind`]), always under the label `enc`.
///
/// NOTHING IS SENT FOR IT. The host adds the publication to the next
/// transaction the user makes from this app's own page, and the answer
/// ([`published`]) says what is true now; it never waits. Nothing is
/// remembered across sessions: a plugin calls this every time it starts.
/// Only for what the app's own view asked its plugin, or the plugin does
/// by itself (as it starts): a plugin serving a request another app's
/// plugin sent it cannot queue a publication.
pub fn app_publish(kind: u8) -> Call<u8> {
    api::Proxy(Remote::new(HOST)).app_publish(kind)
}

/// A signature (64 bytes: r, s; secp256k1, low s) for each digest, under
/// the user's SIGNING key in the asking plugin's own app, bound to the
/// item's context: `psibase_app_keys::verify_for` checks one, from the
/// account's published signing root. It is not a transaction signature
/// and authorizes nothing on chain. `expected` and the failures are
/// [`app_decap`]'s.
pub fn app_sign(expected: Vec<u8>, items: Vec<SignItem>) -> Call<Vec<Vec<u8>>> {
    api::Proxy(Remote::new(HOST)).app_sign(expected, items)
}

/// A key under one of the app's own SUB-SEEDS in the user's vault: see
/// [`vault_sign`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct VaultKey {
    /// The sub-seed, by the app's own name for it (1 to 32 bytes):
    /// another app that says the same name has another seed.
    pub seed: String,
    /// The BIP32 path under the seed's master: at most [`MAX_VAULT_PATH`]
    /// steps; a hardened step has bit 31 set.
    pub path: Vec<u32>,
    /// For a Schnorr signature only: 32 bytes added to the key at use
    /// (BIP341's tweak, which the app computed). Otherwise empty.
    pub tweak: Vec<u8>,
}

/// One thing to be signed: see [`vault_sign`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct VaultSignItem {
    /// One of [`vault_sign_kind`]'s.
    pub kind: u8,
    pub key: VaultKey,
    /// The 32 bytes that are signed, as they are (no further hashing).
    pub digest: Vec<u8>,
}

/// The most steps of a [`VaultKey`]'s path.
pub const MAX_VAULT_PATH: usize = 32;

/// The kinds of a [`VaultSignItem`].
pub mod vault_sign_kind {
    /// ECDSA on secp256k1: 64 bytes, r then s, low s, the nonce the
    /// digest's own (RFC 6979).
    pub const ECDSA: u8 = 0;
    /// BIP340 Schnorr on secp256k1: 64 bytes.
    pub const SCHNORR: u8 = 1;
}

/// What [`vault_status`] answers.
pub mod vault_state {
    /// The account has no vault on this device.
    pub const NONE: u8 = 0;
    /// It has one, and it is locked: the passkey opens it.
    pub const LOCKED: u8 = 1;
    /// Its keys can be used now.
    pub const UNLOCKED: u8 = 2;
    /// The vault could not be asked.
    pub const UNAVAILABLE: u8 = 3;
}

/// The kinds of [`vault_ticket`].
pub mod vault_ticket_kind {
    /// The vault's page shows the phrase of a sub-seed.
    pub const SHOW: u8 = 1;
    /// The vault's page takes a phrase in, under a name that begins
    /// `imported/`.
    pub const BRING_IN: u8 = 2;
}

/// Whether the signed-in user's vault can be used on this device now: one
/// of [`vault_state`]. Never a failure for a vault that is locked or
/// absent: that is what it says. The rule of [`vault_sign`] on who may
/// ask holds for this and for every `vault_` call.
pub fn vault_status() -> Call<u8> {
    api::Proxy(Remote::new(HOST)).vault_status()
}

/// THE EXTENDED PUBLIC KEY at `key.path` under one of THE ASKING PLUGIN'S
/// OWN APP's sub-seeds: the 78 bytes of BIP32's serialization (version
/// `0488b21e`, whatever network the app uses it for). Whoever has it
/// derives every non-hardened key below it. The tweak is empty.
pub fn vault_xpub(key: VaultKey) -> Call<Vec<u8>> {
    api::Proxy(Remote::new(HOST)).vault_xpub(key)
}

/// A SIGNATURE FOR EACH ITEM (64 bytes each, in the order asked; all or
/// none), by the private key at the item's path under one of THE ASKING
/// PLUGIN'S OWN APP's sub-seeds in the user's vault: a BIP32 hierarchy on
/// secp256k1 whose master is a 24-word BIP39 phrase the vault derives for
/// that app and that name (or one the user brought in). A wallet's keys.
/// The private key never leaves the vault; at most [`MAX_APP_ITEMS`] items.
///
/// WHO MAY ASK. The app is the host's knowledge of whose plugin asks: no
/// argument names one, and another app's plugin that says the same seed
/// has another key. The host answers only THE APP'S OWN PLUGIN, and only
/// inside a call that A PAGE OF THE SAME APP began and that is still
/// open: not when another app's page or plugin called this plugin, and
/// not for a message, a timer or a subscription's update. The person is
/// asked nothing by the host: what is signed is the app's page's to show
/// them first.
///
/// It is not a transaction signature of this network and authorizes
/// nothing on chain. The failures are [`app_decap`]'s; a terminal
/// answers "no such method".
pub fn vault_sign(items: Vec<VaultSignItem>) -> Call<Vec<Vec<u8>>> {
    api::Proxy(Remote::new(HOST)).vault_sign(items)
}

/// The names (`imported/…`) of the phrases the user brought in for the
/// asking plugin's app: each is a seed like any other in a [`VaultKey`].
pub fn vault_names() -> Call<Vec<String>> {
    api::Proxy(Remote::new(HOST)).vault_names()
}

/// A TICKET for the vault's own page: the page (`vault.<network>/
/// ?account=<user>&export=<ticket>`, or `&import=`) names the app and the
/// seed, asks for the passkey, and shows the seed's 24 words
/// ([`vault_ticket_kind::SHOW`]) or takes a phrase in under `seed`
/// ([`vault_ticket_kind::BRING_IN`]). The words are shown and typed
/// there: no plugin and no page of the app ever has them.
pub fn vault_ticket(kind: u8, seed: &str) -> Call<String> {
    api::Proxy(Remote::new(HOST)).vault_ticket(kind, seed.to_string())
}

/// A request to a host outside the network. See [`outside`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutsideRequest {
    /// `GET` or `POST`.
    pub method: String,
    /// Begins with `/`; the query is part of it; no fragment.
    pub path: String,
    /// Of the body; empty with no body. The only header of the request
    /// that is the plugin's to say.
    pub content_type: String,
    /// Empty for a `GET`.
    pub body: Vec<u8>,
}

/// What an outside host answered. UNTRUSTED: whatever it says is that
/// host's word, to be checked like anything a stranger sends.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OutsideResponse {
    pub status: u16,
    pub content_type: String,
    /// At most [`OUTSIDE_CAP`] bytes: a longer answer is a failure, not a
    /// cut one.
    pub body: Vec<u8>,
}

/// The most an outside host's answer may be, and the most a request's body.
pub const OUTSIDE_CAP: usize = 1 << 20;

/// One request to a host OUTSIDE the network (gofractally/psibase#2456;
/// `packages/user/Supervisor/OUTSIDE-HOSTS.md` is the contract). A plugin
/// has no network of its own: this is the only way out, and the host
/// decides.
///
/// `host` is a domain name in lower case with an optional port
/// (`provider.example`, `provider.example:8443`); the request goes to
/// `https://<host><path>` and nowhere else.
///
/// THE RULE every host keeps:
/// - it is made only inside a call a PAGE (a view) started: never from a
///   subscription's update, a timer or an event;
/// - `host` must be on the USER's list for (the app whose page the user is
///   on, the app whose plugin asks, `host`), matched exactly: no wildcard,
///   no parent domain. Not on the list: the failure kind
///   [`crate::kind::NOT_ALLOWED`], whose text names the three. (A terminal
///   asks the user and remembers a yes; a browser refuses until the user
///   adds it in the supervisor's own screen.) Another app's plugin called
///   from the same page has an allowance of its own;
/// - the request carries no cookie, no credential and no header of this
///   network; a redirect is not followed; the answer is at most
///   [`OUTSIDE_CAP`] bytes; the whole exchange has 20 seconds. A browser
///   adds `Origin`, so the outside host learns which network the user came
///   from, and it must allow that origin to read its answer (CORS);
/// - any status the outside host gives is an ANSWER (`status`); every
///   other outcome is a failure of the kind [`crate::kind::HOST`].
pub fn outside(host: impl Into<String>, request: OutsideRequest) -> Call<OutsideResponse> {
    // (No time of the plugin's: the host bounds the exchange, and a person asked takes as long as they take.)
    api::Proxy(Remote::new(HOST).timeout(0)).outside(host.into(), request)
}

/// What a plugin asks the user to choose from their own files.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PickOptions {
    /// What the chooser says it is for ("Add files to site"): the app's
    /// words, shown as the app's, under the host's own word for who asks.
    pub title: String,
    /// More than one may be chosen.
    pub multiple: bool,
    /// Files may be chosen.
    pub files: bool,
    /// Whole folders may be chosen: each comes as the files beneath it.
    pub folders: bool,
}

/// A file the user chose, as a plugin knows it: a number that stands for
/// it, its name, where it is beneath what was chosen, and its size. NEVER
/// where it is on the device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Picked {
    pub handle: u64,
    /// The file's own name.
    pub name: String,
    /// For a file chosen itself: its name. For a file of a chosen folder:
    /// the folder's name, the folders between, and its name, with `/`
    /// between them (`site/css/main.css`).
    pub path: String,
    pub size: u64,
}

/// The most bytes one `read_file` gives and one `write_file` takes.
pub const MAX_READ: u32 = 4 << 20;

/// Asks the user to choose from their own files. THE HOST shows the
/// chooser (a terminal: a browser of directories; a browser: its file
/// input), never a view; the answer is what the user chose there, each a
/// [`Picked`]. A plugin never names a file of the device, and cannot: the
/// only thing it can say to [`read_file`] is a handle it was given here.
///
/// THE RULE every host keeps: a handle is good for the app it was given
/// to, while the host's session lasts, for exactly the file the user
/// chose (or, for a chosen folder, a file that was beneath it then). Any
/// other number is refused. A chooser is shown only for a request that
/// the app's own view started: an app is not made to open one by another.
///
/// Files may be large: read them in pieces ([`MAX_READ`]) and keep none.
pub fn pick_files(options: PickOptions) -> Call<Vec<Picked>> {
    api::Proxy(Remote::new(HOST).timeout(0)).pick_files(options)
}

/// Asks the user where a file is to be kept; the answer is a handle to
/// write it by ([`write_file`], then [`finish_file`]), with the name the
/// user gave it. None: the user chose nowhere. The same rule as
/// [`pick_files`]: only what the user chose can be written, and only by
/// the app that asked.
pub fn save_file(suggested_name: impl Into<String>) -> Call<Option<Picked>> {
    api::Proxy(Remote::new(HOST).timeout(0)).save_file(suggested_name.into())
}

pub fn read_file(handle: u64, offset: u64, length: u32) -> Call<Vec<u8>> {
    proxy().read_file(handle, offset, length)
}

pub fn write_file(handle: u64, offset: u64, bytes: Vec<u8>) -> Call<()> {
    proxy().write_file(handle, offset, bytes)
}

pub fn finish_file(handle: u64) -> Call<()> {
    proxy().finish_file(handle)
}

/// The host's services as a proxy: `host::proxy().query(text).await`.
pub fn proxy() -> api::Proxy<Remote> {
    api::Proxy(Remote::new(HOST))
}

/// WHAT EACH ACCOUNT IS CALLED, in the order asked: the text to word a
/// sentence with. A plugin holds and compares NUMBERS ([`crate::names`]);
/// this is the one way from a number to a name a person reads.
///
/// - a number whose name is readable from the number is answered with
///   that name, and the node is asked nothing for it;
/// - a hashed account ([`AccountNumber::is_hashed`]) is answered with the
///   spelling the Accounts service stores for it. The host reads it as the
///   signed-in user, in one request for all the unknown ones of a call, and
///   checks it: a spelling that is not this number's is not given;
/// - a numbered account (`+N`) is its primary's name and `+N`;
/// - an account with NO stored spelling (nobody registered it, or the node
///   could not be believed) is answered with the text of its number,
///   `#...`. That is an answer like any other: the call does not fail for
///   it, and the rest is answered. Asked again later, it is read again.
///
/// At most [`crate::names::MAX_ACCOUNT_NAMES`] numbers a call: more is
/// REFUSED, with a failure of the kind [`crate::kind::HOST`], and nothing
/// is asked. The call fails otherwise only where the node could not be
/// read.
///
/// A spelling never changes: what a plugin was answered it may keep. The
/// host keeps what it read too, FOR THIS PLUGIN'S APP ONLY: a number
/// another app already asked about costs this app its own request.
///
/// A host without the call answers "no such method"
/// ([`crate::Error::is_unknown_method`]): then the text of the number
/// ([`AccountNumber::text`]) is all there is.
pub fn account_names(numbers: Vec<AccountNumber>) -> Call<Vec<String>> {
    proxy().account_names(numbers.into_iter().map(|number| number.value).collect())
}

/// THE ACCOUNT A PERSON MEANS BY A NAME THEY TYPED: its number, if an
/// account is registered under EXACTLY this spelling (a name, or a name
/// with `+N`). None: nobody registered it; or the account that has this
/// spelling's number is registered under ANOTHER spelling (two spellings
/// can have one hashed number: the first registered holds it, and the
/// other names nobody); or the text is no name at all (a capital letter, a
/// space, a `#...` text, nothing), for which the node is not asked.
///
/// The host computes the number and reads the one row, as the signed-in
/// user, every time it is asked: nothing of it is kept. The call fails
/// only where the node could not be read.
///
/// For a number a plugin already holds, or the user's own
/// ([`crate::rt::user_number`]), nothing needs asking.
pub fn account_of(spelling: &str) -> Call<Option<AccountNumber>> {
    Remote::new(HOST).call_as(
        api::args::account_of {
            spelling: spelling.to_string(),
        },
        account_of_result,
    )
}

fn account_of_result(bytes: &[u8]) -> psio::pssz::PsszResult<Option<AccountNumber>> {
    psio::from_pssz::<Option<u64>>(bytes).map(|number| number.map(AccountNumber::new))
}

/// WHICH CODE CHECKS THE KEYS OF THIS CHAIN NOW: the body of the node's
/// `GET /common/checkers`, exactly as the node gave it. A key is kept with
/// the hash of the code that checks it, 32 bytes, and never with an
/// account; this is the one way from such a hash to the checker account
/// that holds the code now, for a name a person reads.
///
/// The answer is BYTES, packed as [`read_file`]'s are, and the host does
/// not read them: 40 for each entry (the account's number, least
/// significant byte first, then the hash). The one reader of them is the
/// crate `psibase_checker_list` (`of_bytes`), which the plugin links; it
/// takes the answer whole or refuses it whole. This runtime does not link
/// it: a plugin that asks nothing of the kind does not carry it.
///
/// The host makes one request to the node for each call, as nobody, and
/// keeps nothing: asked again, it reads again. A 200 is the list when the
/// MEDIA TYPE of its content type is `application/octet-stream`: the part
/// before the first `;`, trimmed, letter case not counted (so
/// `Application/Octet-Stream; charset=binary` is the list, and
/// `application/octet-stream-like` is not). The call FAILS for every
/// other answer. Every failure of this call is of the kind
/// [`crate::kind::HOST`], in the host's words, which are the same in
/// every host:
///
/// - `the node did not say which code checks a key (<status>): <the
///   node's words>`;
/// - `the node did not say which code checks a key: its answer is not
///   bytes (<content type>)`, the content type quoted as it came, whole;
/// - `the node did not say which code checks a key: it was not reached
///   (<why>)`.
///
/// "Could not be read" is never answered as an empty list. No bytes with
/// status 200 and that media type ARE an answer, the node's own: the
/// empty list, which says the chain has no checker of keys. The reader
/// takes it as that.
///
/// A host without the call answers "no such method"
/// ([`crate::Error::is_unknown_method`]): then which account holds an id
/// cannot be said, and whoever needs it fails in those words. NO HOST IN
/// THIS TREE HAS THE CALL YET: this is the plugins' side of it, held by
/// tests with a played host; the browser's host brings its side with the
/// change that moves its pages.
pub fn key_checkers() -> Call<Vec<u8>> {
    proxy().key_checkers()
}

/// A GraphQL query of the plugin's own service: the answer's text (JSON).
///
/// Only a plugin's one module of query text and answer parsing calls
/// this: nothing else in a plugin, and nothing in a view, may depend on
/// what an answer looks like.
pub async fn query(text: impl Into<String>) -> Result<String> {
    let bytes = proxy().query(Query::graphql(text)).await?;
    String::from_utf8(bytes).map_err(|_| crate::Error::new("the service's answer is not text"))
}

/// A GraphQL query of the plugin's own service, with the block its answer
/// was read at: what a plugin that KEEPS the answer uses, so that it can
/// tell an answer that is older than what it holds.
pub fn read(query: impl Into<String>) -> Call<crate::stamp::Stamped> {
    proxy().read(Query::graphql(query))
}

/// A read made BECAUSE of something of block `at_least` (an event of that
/// block; the plugin's own transaction in it): the answer is of that
/// block or later. Right in one round trip when the node waits for the
/// block it is asked for (gofractally/psibase#2425), and still right when
/// it does not: the client asks again. The stamp of what comes back tells.
///
/// A plugin seldom needs it: the client itself asks every [`read`] and
/// [`query`] for the block of the last event it delivered and of the
/// user's last transaction (the floor: [`crate::stamp::against_floor`]).
pub fn read_at(query: impl Into<String>, at_least: u32) -> Call<crate::stamp::Stamped> {
    proxy().read_at(Query::graphql(query), at_least)
}

/// A query in another form (a compiled query, say): the answer's bytes.
pub fn query_as(content_type: impl Into<String>, body: Vec<u8>) -> Call<Vec<u8>> {
    proxy().query(Query {
        content_type: content_type.into(),
        body,
    })
}

/// The schema the plugin's own service publishes for pql: its bytes
/// (`psio::graphql::service::Published::from_bytes` reads them). A plugin
/// seldom calls this: its GraphQL text is compiled by the host.
pub fn pql_schema() -> Call<Vec<u8>> {
    proxy().query(Query::pql_schema())
}

/// A compiled query (see [`PQL`]), then the service's events after its
/// answer, as [`subscribe`] does for text. The first update's answer is
/// the pql answer's bytes, to be read with the query it was compiled as.
pub fn subscribe_pql(body: Vec<u8>) -> Stream<Update> {
    api::Proxy(Streaming::new(HOST)).subscribe(Query::pql(body))
}

/// The content type of a subscription that asks nothing of any service:
/// the chain's head. The host answers at once with the head it knows (an
/// [`Update`] whose answer is empty; block 0 if it knows none yet) and
/// then says each new block. It needs no account: it is how a plugin whose
/// app has no service of its own to ask shows that the network is alive.
pub const HEAD: &str = "application/x-psibase-head";

/// The chain's head, block after block. See [`HEAD`].
pub fn subscribe_head() -> Stream<Update> {
    api::Proxy(Streaming::new(HOST)).subscribe(Query {
        content_type: HEAD.to_string(),
        body: Vec::new(),
    })
}

/// The query's answer, then the service's events after it. See [`Update`].
pub fn subscribe(query: impl Into<String>) -> Stream<Update> {
    api::Proxy(Streaming::new(HOST)).subscribe(Query::graphql(query))
}

/// Asks the client to bring this plugin's own app's view to the front, on
/// `route`, for the request `request`: a decision about this app's data
/// that only this app can explain (which app asks, for what, with what
/// consequences). It is how one app asks another for the user's data:
///
/// 1. The plugin that is asked (and has no permission on record for the
///    caller) writes the request down in a PERSISTENT table of its own,
///    under an id, calls `present(route, id)`, and answers its caller AT
///    ONCE with [`crate::Error::needs_user`]. Nothing waits in the plugin.
/// 2. The client brings the app's view to the front and tells it
///    `present(route, id)`; its frame, which no view can draw on, says
///    who asked (the broker's word for the sender and the origin, which
///    the plugin recorded too) and where the user now is.
/// 3. The view shows the request from what its plugin recorded, and tells
///    the plugin the user's answer; the plugin saves it and calls
///    [`dismiss`].
/// 4. The broker delivers the original call to the plugin once more: now
///    there is a permission (the data is returned) or a refusal (a
///    failure of kind `declined`). The caller did nothing special.
///
/// Where a view cannot be presented now (nobody is there; or the client is
/// one where presenting means leaving the page), `present` fails or the
/// call simply ends with `needs-user`: the request is on record, the user
/// decides it whenever they are in the app, and the caller asks again.
/// In a browser that is ALWAYS so for a request another app's page
/// started: the user is looking at that page, so the view is never
/// presented and the caller has the refusal with the id at once (open
/// pages of this app are told that a request waits, as a hint). The plugin
/// does nothing different for it: the difference is only in what `present`
/// answers.
///
/// THE ORDER: **await `present` before refusing the caller.** Only then is
/// it known, when the refusal is sent, whether a view is being shown (the
/// caller is held for the decision) or not (the refusal is the caller's
/// answer at once). A plugin that refuses first is held on the chance that
/// the view will be shown; if it then is not, the broker gives its caller
/// that same refusal, once, and delivers nothing again.
///
/// A plugin presents only its own app's view; the broker refuses a view,
/// and there is no way to name another app.
pub fn present(route: impl Into<String>, request: impl Into<String>) -> Call<()> {
    proxy().present(route.into(), request.into())
}

/// The decision of `request` is made, AND WHERE THE PERSON GOES BACK TO,
/// from this plugin's own record of the request: `asker`, the app that
/// asked as the broker stamped it when the request was made, and `back`, a
/// path on that app's site. Call it after [`dismiss`], from the method the
/// plugin's own approval view called.
///
/// On a page of its own a host tells that page to go there (it builds the
/// address from the app's name and the path, and takes neither an origin
/// nor a whole address); in the dock and in a terminal nobody navigates and
/// this does nothing. A host takes it only on a chain of requests this
/// plugin's OWN app's view started, and only for a path (one leading `/`,
/// no `//`, no backslash, no control character).
pub fn dismiss_to(
    request: impl Into<String>,
    asker: impl Into<String>,
    back: impl Into<String>,
) -> Call<()> {
    proxy().dismiss_to(request.into(), asker.into(), back.into())
}

/// The decision of `request` is made. See [`present`].
pub fn dismiss(request: impl Into<String>) -> Call<()> {
    proxy().dismiss(request.into())
}

/// THE OWNING APP SHOWS A STORED ACTION. An app that keeps other apps'
/// actions for later (a shared account's proposal) cannot say what one of
/// them does: only the app whose service the action is of can. So the
/// plugin of the page that lists them hands them to the host, and under
/// that page, where the page cannot draw, each action's own app shows
/// what it is.
///
/// For the plugin of the ASKING page, in a call that page made. It names
/// NO APP: the client finds each action's app from the action's service
/// number. A show replaces the one the same page made before, and a show
/// of nothing shows nothing. The bounds are [`stored_out_of_bounds`]:
/// outside them the whole show FAILS HERE, in those words, and nothing is
/// sent. (The host must check too, and that function's doc says why.)
///
/// The answer is that the show was taken. Nothing of what an app then
/// drew comes back, and no word passes from a show to the page that
/// asked for it. An app that does not show its actions is named by the
/// client, which says no more of the action than that.
pub async fn show(stored: Vec<Stored>) -> Result<()> {
    if let Some(words) = stored_out_of_bounds(&stored) {
        return Err(crate::Error::new(words));
    }
    proxy().show(stored).await
}

/// THE STORED ACTION THIS APP IS TO SHOW: the owning app's side of
/// [`show`]. It takes nothing, so there is nothing to guess: the client
/// answers by the call it is asked in, which is one the app's own show
/// page (`/show.html`) or view ([`crate::term::view::Show`]) made, and it
/// answers only the plugin of the app that owns the action's service.
/// Anywhere else it fails.
///
/// The plugin reads `data` by its own service's types and answers its
/// page a record of its own, from the method [`SHOW_STORED`].
///
/// A CALL THAT SHOWS ONLY READS. Under it the client refuses, to this
/// plugin and to every plugin it calls: a transaction, a presentation, a
/// question, another show, the person's keys, an outside host, work in
/// the background and the file chooser.
pub fn shown() -> Call<Stored> {
    proxy().shown()
}

/// The method an app's plugin has if the app shows its stored actions:
/// it takes nothing, calls [`shown`], and answers the app's own show page
/// a record of the app's own. That a plugin has it is how the client
/// knows the app shows: nothing else is asked.
pub const SHOW_STORED: &str = "show_stored";

/// Asks the user; a person takes as long as they take.
///
/// For the CLIENT's own questions only (a plugin's simple confirmation).
/// A decision about an app's data is shown by that app's own view: see
/// [`present`].
pub fn ask(question: Question) -> Call<u32> {
    api::Proxy(Remote::new(HOST).timeout(0)).ask(question)
}

/// A pause, before trying again what just failed.
pub fn sleep(ms: u32) -> Call<()> {
    proxy().sleep(ms)
}

/// The most characters of the reason an app gives with [`background_ask`].
/// Plain text on one line; a host refuses more, it does not cut.
pub const BACKGROUND_REASON_MAX: usize = 160;
/// The most characters of the words a transaction is sent under in the
/// background (`permission` of [`Transaction::submit_under`]). Plain text
/// on one line; a host refuses more, it does not cut.
pub const BACKGROUND_WORDS_MAX: usize = 120;

/// Whether this plugin's app may SEND IN THE BACKGROUND: the person
/// switched "Background transactions" on for it, for the account signed
/// in now, on this device. Nobody is asked. False also for nobody signed
/// in and while a role is in use.
///
/// SENDING IN THE BACKGROUND is a transaction this plugin sends OF ITS OWN
/// ACCORD (from an event, a wake: no page asked for it), signed with no
/// question. A host signs one only if all of this holds, and refuses with
/// a sentence that names what did not:
/// - the switch is on (this call);
/// - a page of the app is open in that client, WHERE THE CLIENT CAN TELL
///   THE PERSON OF IT: in the browser, a page of the app open in Home (the
///   app open at its own address only is refused: "... no page of <app> is
///   open in Home, where the person is told of each transaction sent in
///   the background");
/// - it was sent with [`Transaction::submit_under`], with words that say
///   what it is (at most [`BACKGROUND_WORDS_MAX`] characters);
/// - every action is this plugin's own service's (never an account-control
///   service's), and nothing another app's plugin had it do;
/// - no evidence, nothing joined;
/// - it buys no fuel: it runs on the fuel the account has. Where a refill
///   would be needed it is refused ("... it needs fuel: a refill is not
///   bought in the background"), and the app says so at the person's next
///   look.
///
/// THE PERSON IS TOLD OF EACH ONE, once, when the network has answered:
/// the app, the time, whether it was applied, and THE WORDS GIVEN TO
/// `submit_under`, shown as the app's own and exactly as given. Write them
/// for the person who reads them later with nothing else beside them
/// ("Cancel order 7, which expired"). One that was signed and sent and
/// that the network refused is told as well; one a host refused before
/// signing is not.
///
/// A host without the call answers "no such method"
/// (`Error::is_unknown_method`): nothing is sent in the background there.
pub fn background() -> Call<bool> {
    proxy().background()
}

/// Asks the person, ONCE, whether this plugin's app may send in the
/// background; `reason` is the app's own words for why (plain text, at
/// most [`BACKGROUND_REASON_MAX`] characters).
///
/// THE QUESTION IS THE CLIENT'S OWN, in its own fixed sentences: "<App>
/// would like to submit transactions in the background for the following
/// purposes:", then `reason`, set apart as what the app says, then that
/// these may use the person's fuel, that they are told each time it acts,
/// and where the setting is changed. A client cannot check `reason`
/// against what the plugin later sends, so it never words the approval
/// with it: write the purposes ("Cancel your orders when they expire"),
/// not a question.
///
/// Only inside a call the app's OWN page made, while that call is open:
/// anywhere else it is refused and nobody is asked. Already on: true.
/// Already answered no, or switched off since: false, and nobody is asked
/// again (the person turns it on in the client's settings). Never asked:
/// the client asks; true if they allowed it. Closed with nothing pressed:
/// false, and the next ask is put to them again.
///
/// A person takes as long as they take: the wait has no limit of the
/// plugin's. It ends with the page's call it was asked in.
pub fn background_ask(reason: impl Into<String>) -> Call<bool> {
    api::Proxy(Remote::new(HOST).timeout(0)).background_ask(reason.into())
}

/// ONE wake: resolves at `unix_seconds` (seconds since 1970, the host's
/// clock), never before it; a time that has passed, at once. There is no
/// repeating form: a plugin that wants another asks for it when this one
/// comes.
///
/// One is pending for an app in a host: a later `wake_at` replaces it, and
/// the one replaced ends with an error that says so. It is kept while a
/// page of the app is open: asked for with none it is refused, and it ends
/// with an error when the last one closes. Nothing here says a transaction
/// may be sent when it comes: see [`background`].
pub fn wake_at(unix_seconds: u64) -> Call<()> {
    api::Proxy(Remote::new(HOST).timeout(0)).wake_at(unix_seconds)
}

/// One transaction. A plugin adds actions of its own service only (and of a
/// service its app is the front of: [`Transaction::add_for`]).
#[derive(Debug, Default)]
pub struct Transaction {
    actions: Vec<Action>,
    evidence: Vec<Evidence>,
}

pub fn transaction() -> Transaction {
    Transaction::default()
}

impl Transaction {
    /// `method` is the action's number in the service
    /// (`method!("setCode")`, or the number generated code holds); `data`
    /// its packed arguments.
    pub fn add(&mut self, method: MethodNumber, data: Vec<u8>) -> &mut Self {
        self.actions.push(Action {
            method,
            data,
            service: None,
        });
        self
    }
    /// An action of `service`, A SERVICE THIS PLUGIN'S APP IS THE FRONT OF
    /// (it has no client plugin of its own; this plugin builds its
    /// actions). Refused by the broker from any other plugin.
    pub fn add_for(
        &mut self,
        service: AccountNumber,
        method: MethodNumber,
        data: Vec<u8>,
    ) -> &mut Self {
        self.actions.push(Action {
            method,
            data,
            service: Some(service),
        });
        self
    }
    /// Evidence the transaction carries: `claim`, checked by
    /// `verify_service` against `proof` before any action runs. See
    /// [`Evidence`] for which verify service a plugin may name and for the
    /// bounds. A transaction with evidence is the plugin's own service's
    /// alone, and is not submitted under a standing permission.
    pub fn evidence(
        &mut self,
        verify_service: AccountNumber,
        claim: Vec<u8>,
        proof: Vec<u8>,
    ) -> &mut Self {
        self.evidence.push(Evidence {
            verify_service,
            claim,
            proof,
        });
        self
    }
    /// Shown to the user, signed, pushed. The user may take their time, so
    /// the wait has no limit of the plugin's; the host has its own for the
    /// network's part.
    pub async fn submit(self) -> Result<Applied> {
        if self.evidence.is_empty() {
            api::Proxy(Remote::new(HOST).timeout(0))
                .submit(self.actions)
                .await
        } else {
            api::Proxy(Remote::new(HOST).timeout(0))
                .submit_with(self.actions, self.evidence)
                .await
        }
    }
    /// Signed and pushed without a question, under a permission the user
    /// gave this plugin beforehand (said in `permission`, which the client
    /// shows). The plugin is the one that checks the permission.
    pub async fn submit_under(self, permission: impl Into<String>) -> Result<Applied> {
        if !self.evidence.is_empty() {
            return Err(crate::Error::new(
                "a transaction with evidence is not submitted under a standing permission",
            ));
        }
        api::Proxy(Remote::new(HOST).timeout(0))
            .submit_under(self.actions, permission.into())
            .await
    }
}

/// One transaction that several apps' plugins add to: "store a file and
/// make it a token's icon" is one transaction or none.
///
/// The plugin that opens it (while serving a request) adds actions of its
/// own service and asks another app's plugin, which takes
/// [`callers_transaction`] and adds actions of ITS own service. The broker
/// decides which transaction that is by the chain of requests: the plugin
/// that is asked joins the one its asker has open, and no number passes
/// between plugins. No plugin reads what another added. Only the opener
/// submits. The transaction ends with the request its opener was serving:
/// when that is answered, times out or is dropped, it is nothing.
#[derive(Debug)]
pub struct SharedTransaction {
    handle: u64,
}

/// HOW THE USER ALLOWED an action that a plugin adds to a transaction
/// another app's plugin opened ([`SharedTransaction::add_allowed`]). It is
/// the owning plugin's word, said at the line that adds the action, and it
/// is the whole reason the host signs that action without a question.
///
/// A third way ("the owning app's stated rule allows it without asking",
/// with the rule named in that app's source) is not decided and not here:
/// it would be a new value, and every host refuses a value it does not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Allowed {
    /// A one-time approval the user gave in this plugin's own app's view
    /// for exactly this request, which this plugin has just used up.
    Once = 1,
    /// A standing permission the user gave this plugin's app for the
    /// asking app, which covers this request and against which it was just
    /// counted. The permission is this plugin's own saved row and nothing
    /// else: no host keeps a record of it, and a host signs on this word
    /// as it does on [`Allowed::Once`].
    Standing = 2,
}

impl Allowed {
    /// The word as hosts say it.
    pub fn word(self) -> &'static str {
        match self {
            Allowed::Once => "once",
            Allowed::Standing => "standing",
        }
    }
    /// The value a plugin sent; None: not one this code knows.
    pub fn from_wire(how: u8) -> Option<Allowed> {
        match how {
            1 => Some(Allowed::Once),
            2 => Some(Allowed::Standing),
            _ => None,
        }
    }
}

/// Opens a transaction; the caller is its opener.
pub async fn open_transaction() -> Result<SharedTransaction> {
    Ok(SharedTransaction {
        handle: proxy().tx_open().await?,
    })
}

/// The transaction this plugin was asked into: the one open for the request
/// it is serving, opened by the plugin that asked it or by one further up
/// the chain of requests (the nearest, where several are open). None:
/// nobody above opened one.
///
/// The broker finds it by who asked whom. A method that adds to its
/// caller's transaction therefore takes no handle as an argument, and a
/// plugin joins only a transaction it was asked under.
pub async fn callers_transaction() -> Result<Option<SharedTransaction>> {
    Ok(proxy()
        .tx_callers()
        .await?
        .map(|handle| SharedTransaction { handle }))
}

/// [`callers_transaction`] for a method that only adds to its caller's: a
/// failure, in words, where the plugin that asked opened none.
pub async fn join_callers_transaction() -> Result<SharedTransaction> {
    callers_transaction().await?.ok_or_else(|| {
        crate::Error::new("the app that asked has no transaction open: it opens one, then asks")
    })
}

impl SharedTransaction {
    /// Adds an action of this plugin's own service.
    pub async fn add(&self, method: MethodNumber, data: Vec<u8>) -> Result<()> {
        proxy()
            .tx_add(
                self.handle,
                vec![Action {
                    method,
                    data,
                    service: None,
                }],
            )
            .await
    }
    /// Adds an action of `service`, A SERVICE THIS PLUGIN'S APP IS THE
    /// FRONT OF ([`Transaction::add_for`]).
    pub async fn add_for(
        &self,
        service: AccountNumber,
        method: MethodNumber,
        data: Vec<u8>,
    ) -> Result<()> {
        proxy()
            .tx_add(
                self.handle,
                vec![Action {
                    method,
                    data,
                    service: Some(service),
                }],
            )
            .await
    }
    /// Adds an action of this plugin's own service to a transaction ANOTHER
    /// app's plugin opened, and says that the user allowed it.
    ///
    /// SAY IT ONLY AFTER CONSULTING THIS APP'S OWN RULES for this user and
    /// the asking app (the app as the broker stamped it): a one-time
    /// approval the user gave in this app's own view, used up before this
    /// call, or a standing permission that covers the request, counted
    /// before this call. The host signs the action on this word and asks
    /// nobody: a call here that consulted nothing is a signature the user
    /// never gave. An action added with [`SharedTransaction::add`] instead
    /// is asked about by a client that can ask and refused by one that
    /// cannot.
    ///
    /// Every call site in the tree is listed in the broker's test
    /// `the_call_sites_that_say_the_user_allowed_an_action_are_these`: a new
    /// one fails it until it is added there on purpose.
    ///
    /// Refused for the opener (its own actions need no word).
    pub async fn add_allowed(
        &self,
        method: MethodNumber,
        data: Vec<u8>,
        how: Allowed,
    ) -> Result<()> {
        proxy()
            .tx_add_allowed(
                self.handle,
                vec![Action {
                    method,
                    data,
                    service: None,
                }],
                how as u8,
            )
            .await
    }
    /// [`SharedTransaction::add_allowed`] for an action of `service`, A
    /// SERVICE THIS PLUGIN'S APP IS THE FRONT OF.
    pub async fn add_allowed_for(
        &self,
        service: AccountNumber,
        method: MethodNumber,
        data: Vec<u8>,
        how: Allowed,
    ) -> Result<()> {
        proxy()
            .tx_add_allowed(
                self.handle,
                vec![Action {
                    method,
                    data,
                    service: Some(service),
                }],
                how as u8,
            )
            .await
    }
    /// Attaches evidence to the transaction, and NO action: `claim`,
    /// checked by `verify_service` against `proof` before any action runs.
    /// For a plugin that was handed another app's transaction: the opener's
    /// action says what is claimed, and this plugin, whose package has the
    /// verify service, supplies the claim and its proof ("the bridge asks
    /// the relay's plugin to add the claim, as an exchange asks the wallet
    /// for a deposit").
    ///
    /// THE RULE every host keeps:
    /// - who may attach is who may [`SharedTransaction::add`]: the opener,
    ///   or a plugin serving a request the opener made for this
    ///   transaction. The handle alone is not enough;
    /// - each piece is the ATTACHING plugin's: its verify service must be
    ///   that plugin's app's own account or one its package installed with
    ///   it (see [`Evidence`]), never a key verifier. A plugin cannot
    ///   attach another package's verifier, and cannot say whose a piece is;
    /// - the bounds ([`MAX_EVIDENCE`], [`MAX_PROOFS_TOTAL`], [`MAX_CLAIM`])
    ///   are the transaction's, over everybody who attaches;
    /// - a transaction with evidence is signed only when it needs no
    ///   question: the view that started it is the opener's app's, and
    ///   every action is the opener's app's or was added by its own
    ///   service's plugin with its word that the user allowed it
    ///   ([`SharedTransaction::add_allowed`]). Attached evidence adds no
    ///   action, so it needs no question itself, and it may share a
    ///   transaction with such an action. A transaction that has to be
    ///   confirmed, or is under a permission (`submit_under`), is refused
    ///   with evidence.
    pub async fn evidence(
        &self,
        verify_service: AccountNumber,
        claim: Vec<u8>,
        proof: Vec<u8>,
    ) -> Result<()> {
        // (No time of the plugin's: the host may first have to read from the chain which verify services are this app's.)
        api::Proxy(Remote::new(HOST).timeout(0))
            .tx_prove(
                self.handle,
                vec![Evidence {
                    verify_service,
                    claim,
                    proof,
                }],
            )
            .await
    }
    /// The opener only: signed and pushed. Nobody is asked when every
    /// action is the opener's own or carries its own plugin's word that
    /// the user allowed it; otherwise a client that can ask does, and one
    /// that cannot refuses.
    pub async fn submit(self) -> Result<Applied> {
        api::Proxy(Remote::new(HOST).timeout(0))
            .tx_submit(self.handle)
            .await
    }
    /// The opener only: nothing is sent.
    pub async fn drop(self) -> Result<()> {
        proxy().tx_drop(self.handle).await
    }
}

pub use crate::rt::{chain, origin, sender, service, user};

#[cfg(test)]
mod action_tests {
    use super::*;
    use crate::{account, method};

    /// An action of the plugin's own service names no service; one for a
    /// service the plugin fronts names it by its NUMBER. No text is built.
    #[test]
    fn add_names_no_service_and_add_for_names_it_by_its_number() {
        let mut tx = transaction();
        tx.add(method!("setAuthServ"), vec![1]).add_for(
            account!("setcode"),
            method!("setCode"),
            vec![2],
        );
        assert_eq!(
            tx.actions,
            [
                Action {
                    method: MethodNumber::new(psio::compress_name::method_to_number("setAuthServ")),
                    data: vec![1],
                    service: None,
                },
                Action {
                    method: MethodNumber::new(psio::compress_name::method_to_number("setCode")),
                    data: vec![2],
                    service: AccountNumber::from_text("setcode"),
                },
            ]
        );
        assert!(tx.actions[1].service.is_some());
    }

    /// An action of the plugin's own service packs WITHOUT a word for the
    /// service: the bytes of the record of its two members and nothing
    /// more. And a reader that knows the service reads such bytes as "none".
    #[test]
    fn an_own_action_packs_as_the_method_and_the_arguments_alone() {
        #[derive(Debug, PartialEq, PsszPack, PsszUnpack)]
        struct TwoMembers {
            method: MethodNumber,
            data: Vec<u8>,
        }
        let own = Action {
            method: method!("transfer"),
            data: vec![0, 7, 0],
            service: None,
        };
        let two = TwoMembers {
            method: method!("transfer"),
            data: vec![0, 7, 0],
        };
        assert_eq!(psio::to_pssz(&own), psio::to_pssz(&two));
        assert_eq!(
            psio::from_pssz::<Action>(&psio::to_pssz(&two)).unwrap(),
            own
        );
        let fronted = Action {
            service: Some(account!("setcode")),
            ..own.clone()
        };
        assert_ne!(psio::to_pssz(&fronted), psio::to_pssz(&own));
        assert_eq!(
            psio::from_pssz::<Action>(&psio::to_pssz(&fronted)).unwrap(),
            fronted
        );
    }

    /// The key verifiers are the numbers of their four names.
    #[test]
    fn the_key_verifiers_are_the_numbers_of_their_names() {
        let names = ["verify-k1", "verify-r1", "verify-br1", "verify-384"];
        assert_eq!(KEY_VERIFIERS.len(), names.len());
        for (number, name) in KEY_VERIFIERS.iter().zip(names) {
            assert_eq!(Some(*number), AccountNumber::from_text(name), "{name}");
            assert_eq!(number.text(), name);
        }
    }
}

#[cfg(test)]
mod seal_bound_tests {
    use super::*;

    /// The most a sealed thing is, written out: the figure both vaults
    /// make from the record itself (each holds 262,181 in a test of its
    /// own). An opening of that many bytes is one the contract allows and
    /// one byte more is not; a sealing ends at [`MAX_SEAL`].
    #[test]
    fn an_opening_ends_at_the_sealed_records_most() {
        assert_eq!(MAX_SEALED, 262_181);
        assert_eq!(seal_fault(true, "n", MAX_SEALED), None);
        assert!(seal_fault(true, "n", MAX_SEALED + 1).is_some());
        assert_eq!(seal_fault(false, "n", MAX_SEAL), None);
        assert!(seal_fault(false, "n", MAX_SEAL + 1).is_some());
    }
}

#[cfg(test)]
mod applied_tests {
    use super::*;

    /// `Applied` as a host that knows nothing of answers writes it: the
    /// record of the two members that came before.
    #[derive(Debug, PartialEq, PsszPack, PsszUnpack)]
    struct AppliedBefore {
        id: Option<[u8; 32]>,
        block: Option<crate::stamp::Stamp>,
    }

    /// The answers are a trailing optional: a reply written without them
    /// reads as "none given" (not as an empty list, which would say the
    /// plugin added no action), a plugin built before them reads a reply
    /// that has them, and a reply with them reads back entry for entry,
    /// an empty answer among them.
    #[test]
    fn a_reply_without_answers_reads_as_none_given_and_one_with_them_reads_back() {
        let block = Some(crate::stamp::Stamp {
            number: 78,
            id: "ab".repeat(32),
        });
        let before = AppliedBefore {
            id: Some([0xcd; 32]),
            block: block.clone(),
        };
        let read: Applied = psio::from_pssz(&psio::to_pssz(&before)).unwrap();
        assert_eq!(
            read,
            Applied {
                id: Some([0xcd; 32]),
                block: block.clone(),
                answers: None
            }
        );
        let with = Applied {
            id: Some([0xcd; 32]),
            block,
            answers: Some(vec![vec![], vec![7, 0, 0, 0], vec![]]),
        };
        let bytes = psio::to_pssz(&with);
        assert_eq!(psio::from_pssz::<Applied>(&bytes).unwrap(), with);
        assert_eq!(psio::from_pssz::<AppliedBefore>(&bytes).unwrap(), before);
        // "no answers given" and "the plugin added no action" are two replies
        let none_added = Applied {
            answers: Some(Vec::new()),
            ..with.clone()
        };
        let read: Applied = psio::from_pssz(&psio::to_pssz(&none_added)).unwrap();
        assert_eq!(read.answers, Some(Vec::new()));
    }

    /// `Applied::answer` unpacks the plugin's own action's answer: nothing
    /// where the host gave none, and a failure (never a default) for a
    /// number the plugin added no action under and for bytes that are not
    /// the type asked for.
    #[test]
    fn an_answer_is_read_by_the_number_of_the_plugins_own_action() {
        let mut applied = Applied {
            id: Some([0xcd; 32]),
            block: None,
            answers: None,
        };
        assert_eq!(applied.answer::<u32>(0).unwrap(), None);
        applied.answers = Some(vec![psio::to_pssz(&7u32), psio::to_pssz(&(true, 64u16))]);
        assert_eq!(applied.answer::<u32>(0).unwrap(), Some(7));
        assert_eq!(applied.answer::<(bool, u16)>(1).unwrap(), Some((true, 64)));
        let none = applied.answer::<u32>(2).unwrap_err().to_string();
        assert!(
            none.contains("2 answers") && none.contains("none numbered 2"),
            "{none}"
        );
        let other = applied.answer::<u64>(0).unwrap_err().to_string();
        assert!(other.contains("could not be read"), "{other}");
    }
}
