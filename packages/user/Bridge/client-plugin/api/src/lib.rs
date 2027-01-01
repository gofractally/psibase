//! The interface of the bridge app's client plugin (`bridge`'s
//! `/client/client-plugin.wasm`); gofractally/psibase#2449, the design book's
//! `services/bridge.md`, and `../../MOCK.md` for the words.
//!
//! A token lives on its home chain. Sent to another chain it is LOCKED
//! here and the receiver gets a WRAPPED token there. A transfer is then ON
//! ITS WAY until somebody, anybody, receives it on the other chain, where
//! it arrives in what the bridge holds for its receiver. Not received in
//! the days its sender gave it, it EXPIRES; anybody can then have it
//! VOIDED there, and its sender TAKES IT BACK here.
//!
//! THE BODY. A transfer is a record the chains prove and a BODY: the
//! token, the amount, the receiver, the sender. The chains prove only the
//! body's hash. Whoever receives a transfer, or takes one back, brings
//! its body. The sender's device keeps it, the link the sender hands on
//! carries it, and the sending chain's history has it until a node
//! prunes it.
//!
//! - `send`: one transaction on this chain. Answers the link.
//! - `sent`, `status`: the transfers the user sent from this device, how
//!   far each is, and whether it can be taken back.
//! - `take_back`: a voided transfer, back into the balance: one
//!   transaction.
//! - `transfer`, `add_link`, `waiting`: a transfer from another chain,
//!   named by that chain, its number and its body (what a link carries).
//! - `receive`: ONE PRESS, TWO TRANSACTIONS: the bridge's `receive` with
//!   the proof the relay app's plugin attaches; then, for one's own, out
//!   of the deposit into the balance.
//! - `void`: asks the relay app to void an expired transfer here.
//! - `deposits`, `take`: what arrived and is not yet in the balance.
//! - `holdings`: the wrapped tokens here, and what is locked here.
//!
//! LISTS ARE READ BY PAGES (`Page`, `Connection`): `sent` and `waiting`
//! from this device, `deposits` and the wrapped tokens of `holdings` from
//! the chain, which is read forward only (`first`, and `after` with the
//! `end_cursor` of the page before). No call answers a whole list.
//!
//! The proof of a transfer is on the sending chain. The relay app's
//! plugin (`relay-client-api`, the interface `relay.carrier`) fetches it
//! through a provider of that chain the user entered there.
//!
//! A chain is named by its id: 64 hex digits.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "bridge";

/// The kind of a deposit at the bridge in the token ledger
/// (`{bridge, account, 16}`).
pub const KIND_DEPOSIT: u8 = 16;

/// How long a transfer can be received, where the user says nothing:
/// days. And the most.
pub const DEFAULT_DAYS: u16 = 7;
pub const MAX_DAYS: u16 = 22;
/// The most links one account keeps on a device.
pub const MAX_LINKS: usize = 100;

/// How far a transfer is ([`Progress::state`], [`Waiting::state`]): the
/// relay app's words for what a chain can tell, and this app's own.
pub mod state {
    pub use relay_client_api::state::{
        EXPIRED, LOST, NOT_RECEIVED, NOT_SENT, READY, RECEIVED, SENT, VOIDED, WAITING,
    };
    /// A transfer sent from here was voided where it was for, and this
    /// chain has been told: its sender can take it back.
    pub const CAN_TAKE_BACK: &str = "can-take-back";
    /// It was taken back.
    pub const TAKEN_BACK: &str = "taken-back";
    /// The relay app could not be asked, or could not say (`problem`
    /// says why: no provider of that chain entered, say).
    pub const UNKNOWN: &str = "unknown";
}

/// What became of `send`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SendReceipt {
    /// The transaction's id, in hex, and the block it is in (0: not said).
    pub id: String,
    pub block: u32,
    /// The transfer's number among those from this chain to that chain;
    /// none: the transaction was applied and the number could not be
    /// read. Nothing reads it later: this device keeps no row of such a
    /// transfer, and `sent` does not list it.
    pub seq: Option<u64>,
    /// What the receiving chain's bridge is opened with:
    /// `/receive?from=<this chain>&n=<seq>&body=<the body>`. Empty
    /// without a number.
    pub link: String,
    /// What happened, for the user: a sentence a person reads. Nothing
    /// chooses by it, and nothing parses it.
    pub text: String,
    /// THE TOKEN THAT WAS SENT, as it is shown: its own label
    /// ("bridge.open-gold"), never the text that was typed for it.
    pub token_name: String,
    /// THE CHAIN IT WAS SENT TO, by its id in hex. With `seq` it names
    /// the transfer: a row of `sent` has the same two ([`Progress`]),
    /// and `take_back` is asked with them. The link does not name it:
    /// two transfers alike, to two chains, with like numbers have one
    /// link.
    pub to_chain: String,
}

/// THE TRANSFER AS IT WOULD BE SENT (`preview`), and which token the
/// typed text was read as.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Preview {
    /// The body `send` would give relay the hash of, as a link carries
    /// one.
    pub body: String,
    /// THE TOKEN THE TYPED TEXT NAMES HERE: its number, and its own label
    /// as it is shown ("bridge.open-gold"). What a view shows the person
    /// before they confirm is this label, never the text that was typed;
    /// and it then sends by this number.
    pub token: u32,
    pub token_name: String,
}

/// A transfer the user sent from this chain, and what this chain can say
/// of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Progress {
    pub to_chain: String,
    pub seq: u64,
    /// The token here, with its name as it is shown.
    pub token: u32,
    pub token_name: String,
    /// As a person writes it, and in the smallest unit.
    pub amount: String,
    pub units: u64,
    pub receiver: String,
    /// A token of this chain was locked here; false: a wrapped token is
    /// on its way home.
    pub locked: bool,
    /// `state::CAN_TAKE_BACK` or `TAKEN_BACK` (this chain was told it
    /// was voided there); else `SENT` or `NOT_SENT`, or `UNKNOWN`.
    /// Whether it was received on the other chain is not known here.
    pub state: String,
    /// With `state::UNKNOWN`: why the relay app could not say.
    pub problem: String,
    /// `/receive?from=<this chain>&n=<seq>&body=<the body>`: anyone can
    /// complete the transfer with it, until it expires.
    pub link: String,
    /// This device has the transfer's body: it can be taken back from
    /// here if it is voided.
    pub has_body: bool,
    /// Until when it can be received on the other chain, seconds since
    /// 1970: when this device sent it plus the days it was given (the
    /// chains' own clocks decide, within seconds of this). 0: not known.
    pub expires: i64,
    /// That time has passed by this device's clock. Not received by
    /// then, it can be voided on the other chain and then taken back.
    pub expired: bool,
    /// THE OTHER NETWORK'S PAGE SAID IT ARRIVED THERE (its word, kept on
    /// this device when that page reported it; this network is not told
    /// on chain). A view says "Arrived", and that it is as that page
    /// reported.
    pub arrived: bool,
    /// THE ACCOUNT THAT DELIVERED IT THERE, as that page reported: an
    /// account of the OTHER network (whoever was signed in on its page),
    /// which need not be the sender's. Empty: not said.
    pub arrived_by: String,
}

/// A transfer from another chain to this one: the chain and the number
/// the person entered, how far it is, and, WHERE ITS BODY IS KNOWN, what
/// it says.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    /// What was entered.
    pub from_chain: String,
    pub seq: u64,
    /// The relay app's word: `RECEIVED`, `VOIDED`, `READY`, `WAITING`,
    /// `EXPIRED`, `LOST`, `NOT_SENT`, `NOT_RECEIVED`; or `UNKNOWN`.
    pub state: String,
    /// With `state::UNKNOWN`: why the relay app could not say.
    pub problem: String,
    /// The user was given this transfer (`add_link`): it is in `waiting`.
    pub kept: bool,
    /// Its body is known here (the link carried it). Without it the
    /// transfer cannot be received from this page.
    pub has_body: bool,
    /// WHAT THE BODY SAYS, where it is known and is a transfer: the token
    /// here (0 and "wrapped token" before its first arrival), the amount,
    /// the receiver. The body's word: this chain checks it against the
    /// proven record when the transfer is received.
    pub token: u32,
    pub token_name: String,
    pub amount: String,
    pub units: u64,
    pub receiver: String,
    /// The bridge would refuse it now: why, in the service's words.
    /// Empty: nothing the bridge knows stands against it.
    pub refused: String,
}

/// What became of `receive`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Received {
    /// What happened, for the user: one or two sentences.
    pub text: String,
    /// It is in the signed-in account's balance.
    pub taken: bool,
}

/// WHAT ANOTHER CHAIN'S BRIDGE PAGE ASKS ([`Api::asked`]): a transfer as
/// it would be sent from there, read here, and what this chain's bridge
/// would do with it now. For the check window, which shows it to the
/// person and answers the asking site yes or no.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    /// This chain's bridge would receive it.
    pub ok: bool,
    /// Why not, in this chain's words; empty with `ok`.
    pub why: String,
    /// What it says: the token as it is (or would be) called here, the
    /// amount as a person writes it, the receiver and the sender.
    pub token_name: String,
    pub amount: String,
    pub receiver: String,
    pub sender: String,
    /// The chain it would come from, as it is shown.
    pub from: ChainSeen,
    /// THIS chain's id, hex: what the window names in its answer.
    pub here: String,
}

/// A provider this device has sent to, and the chain it was for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct UsedProvider {
    pub provider: String,
    pub chain: String,
}

/// WHERE A SEND IS PAID FROM: one of the places the wallet says the token
/// can be paid from (`Sendable::sources`). All empty: the user's own
/// balance.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PaidFrom {
    /// Who holds it for the user; the user themself for a sub-account.
    pub trustee: String,
    pub kind: u8,
    /// The address's tag, a number; 0 for none (the wallet's
    /// `Address::tag`, as it gave it).
    pub tag: u64,
}

/// One place a token can be paid from, as the wallet told the bridge
/// (the wallet's `sources_of_user`, under its read grant).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Source {
    /// `balance`, `sub-account`, `holding` (the wallet's words), or
    /// `bridge`: what the bridge already holds for the user to send.
    pub what: String,
    pub from: PaidFrom,
    /// A sub-account's name.
    pub name: String,
    /// What is there, as a person writes it.
    pub amount: String,
    /// It is taken out whole or not at all.
    pub whole_only: bool,
}

/// The kind of the failure of `send_to` for a network not kept yet.
pub const NOT_MET: &str = "not-met";

/// Where the wallet returns the user after deciding about a `take` of
/// `token`: a path on the bridge's own site.
pub fn back_to_take(token: u32) -> String {
    format!("/?back=take-{token}")
}

/// WHAT THE BRIDGE SAYS OF A TOKEN, for the page the wallet links as its
/// issuer's ("about"). Only what this chain holds or has proven: what it
/// does not know is left empty, and a page says "not known here".
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct About {
    /// There is such a token here.
    pub exists: bool,
    pub token: u32,
    /// As this chain's wallet calls it: the wallet's label for it.
    pub token_name: String,
    /// The bridge issued it: it stands for a token of another chain.
    pub bridged: bool,
    /// The chain it comes from, as it is shown ([`ChainSeen`]); its
    /// number there.
    pub home: ChainSeen,
    pub home_token: u32,
    /// Its issuer's name of it and its issuer on that chain. EMPTY: NOT KNOWN HERE
    /// (a transfer does not carry them yet).
    pub home_name: String,
    pub home_issuer: String,
    /// THIS TOKEN HAS NO NAME OF ITS OWN BECAUSE EVERY NAME IT COULD BE
    /// GIVEN IS ANOTHER BRIDGE TOKEN'S (`<network>-<home name>`, and
    /// that with a digit 2 to 9 after the network): the token that has
    /// the first of them, as it is shown. Empty: not so.
    pub same_name: String,
    /// Its issuer here can no longer take it back from a holder, nor
    /// freeze what one holds.
    pub unrecallable: bool,
    pub unfreezable: bool,
}

/// A TOKEN THE USER HOLDS, FOR THE SEND FORM: its balance as the wallet
/// says it, and whether it can be sent to another chain, with why not.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sendable {
    pub token: u32,
    /// As it is shown; a wrapped token says so.
    pub token_name: String,
    /// The user's own balance, as a person writes it.
    pub balance: String,
    pub can_send: bool,
    /// Why it cannot be sent, in the service's words; empty where it can.
    pub why: String,
    /// A wrapped token goes only to its home chain: that chain's id.
    /// Empty for a token of this chain.
    pub home_chain: String,
    /// Where it can be paid from: the user's own balance first.
    pub sources: Vec<Source>,
}

/// ANOTHER CHAIN, AS IT IS SHOWN: never by its id alone. Two things are
/// known of it and both are shown, side by side: the name it has PROVEN
/// through the channel this chain accepts it on, and the DNS name of the
/// provider the person entered for it, which is the host their device
/// actually reaches. Nothing compares the two.
///
/// The rule for a page: "calls itself <name>, as of <date>" beside the
/// provider; with no name, "name not proven yet" and the provider; with
/// no provider, "no provider entered"; and where `same_name` is true,
/// never the name alone: the provider and a short chain id with it, and
/// one plain line that another chain here uses the same name.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChainSeen {
    /// The chain's id, hex: for details, not for a label.
    pub chain: String,
    /// The name the other chain's branding has proven; empty: none yet.
    pub name: String,
    /// When that name was proven, seconds since 1970 by the OTHER
    /// chain's clock; 0 with no name.
    pub name_time: i64,
    /// Another channel on this chain holds the same name.
    pub same_name: bool,
    /// The provider the person entered for it: a DNS name, with a port
    /// where it has one; empty: none entered.
    pub provider: String,
    /// The relay app could not say (its sentence); empty otherwise. The
    /// provider is still given where it could be read.
    pub problem: String,
}

/// ONE TOKEN THAT CROSSED between this network and another, for a
/// network's card. Counts are decimal text; amounts are written as a
/// person writes them, in the token's own places.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NetworkToken {
    pub token: u32,
    /// As this network's wallet calls it.
    pub token_name: String,
    /// It stands for a token of that network (it was received here);
    /// false: a token of this network, sent there.
    pub received_here: bool,
    /// For a token received here: what that network calls it and who
    /// issues it there, as the last transfer of it said; empty: not said.
    pub home_name: String,
    pub home_issuer: String,
    /// What stands behind it now: held here for that network (a token of
    /// this network), or issued here (one received here).
    pub standing: String,
    /// Since the first transfer: how many left for that network and how
    /// much, how many were received from it and how much, and how many
    /// of those sent came back (not received there in time).
    pub sent: String,
    pub sent_amount: String,
    pub received: String,
    pub received_amount: String,
    pub returned: String,
    pub returned_amount: String,
    /// TODAY, by this device's clock against the network's day: the same
    /// two ways. "0" where the last transfer was on another day.
    pub sent_today: String,
    pub sent_amount_today: String,
    pub received_today: String,
    pub received_amount_today: String,
}

/// Whether a connection to another network can be used, as the relay
/// app's row says.
pub mod link {
    /// Tokens move, and its block producers stand behind what it says.
    pub const CONNECTED: &str = "connected";
    /// Tokens move; what it says rests on any ONE of its producers.
    pub const ONE_PRODUCER: &str = "one-producer";
    /// Relay knows it and says the connection is not usable yet:
    /// nothing moves.
    pub const PROPOSED: &str = "proposed";
}

/// ANOTHER NETWORK THIS ONE KNOWS, as a card shows it. Never by its id as
/// the label: the name it confirmed here, and the address this device
/// reaches it at where it has one.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Network {
    /// Its id, hex: for details and for calls, not for a label.
    pub chain: String,
    /// The name it confirmed here; empty: none yet. And when (seconds
    /// since 1970 by ITS clock; 0 with no name).
    pub name: String,
    pub name_time: i64,
    /// Another network here holds the same name.
    pub same_name: bool,
    /// The address this device reaches it at (a DNS name, with a port
    /// where it has one); empty: this device has none for it.
    pub provider: String,
    /// One of [`link`].
    pub status: String,
    /// The id of its profile document, which names its picture (the
    /// relay app's id, hex; its form is relay's matter); empty: it has none.
    pub logo: String,
    /// The name its profile document gives it, where this network's own
    /// store holds the document (so that everybody reads it here); empty
    /// otherwise: the page shows the confirmed name.
    pub display_name: String,
    /// How many changes of its block producers this network has followed.
    pub changes: u32,
    /// When this network last took in something new from it (seconds
    /// since 1970 by THIS network's clock); 0: nothing held (it is kept
    /// 30 days).
    pub last_update: i64,
    pub tokens: Vec<NetworkToken>,
    /// All its tokens together: transfers sent there and received from
    /// it, since the first (decimal text).
    pub sent: String,
    pub received: String,
}

/// A network's picture as the relay app's plugin fetched and checked it
/// (`logo`): the image and its kind (`image/png`, `image/jpeg`,
/// `image/webp`); no bytes: nothing to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Logo {
    pub image: Vec<u8>,
    pub content_type: String,
}

/// A RELAY TO THE NETWORK AT AN ADDRESS (`relay_to`): the network, and
/// whether the relay app says the connection can be used.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RelayTo {
    /// Its id, hex.
    pub chain: String,
    /// The name it confirmed here; empty: none yet.
    pub name: String,
    pub usable: bool,
}

/// What became of `take` or of `take_back`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    pub id: String,
    pub block: u32,
    pub text: String,
}

/// What the bridge holds for the signed-in account in a token: arrived
/// and not yet in its balance (or put in and not sent).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Deposit {
    pub token: u32,
    pub token_name: String,
    pub amount: String,
    pub units: u64,
}

/// A wrapped token here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WrappedToken {
    /// The token here.
    pub token: u32,
    pub token_name: String,
    /// Where it was created, and its number there.
    pub home_chain: String,
    pub home_token: u32,
}

/// What is locked here of a token of this chain for another chain.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Locked {
    pub token: u32,
    pub token_name: String,
    pub chain: String,
    pub amount: String,
    pub units: u64,
}

/// One answer of `holdings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holdings {
    /// ONE PAGE of the wrapped tokens on this chain, in the order of
    /// their numbers here: the page that was asked for, with whether more
    /// follow and the cursor the next page is asked after.
    pub wrapped: Connection<WrappedToken>,
    /// What is locked here, for the tokens and chains the user sent to
    /// from this device (the bridge lists no others): at most 32. WITH
    /// THE FIRST PAGE ONLY: an answer to a page asked with `after` has
    /// none, and its caller keeps what the first page gave.
    pub locked: Vec<Locked>,
}

interface! {
    pub trait Api = "bridge" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- sending chain ----
        /// Sends `amount` (as a person writes it) of `token` (as typed) to
        /// `receiver` on the chain `to_chain` (its id, hex). `days`: how
        /// long it can be received there (1 to 22). ONE transaction: the
        /// bridge's `open` first if the token was never sent before, the
        /// user's transfer into what the bridge holds for them, and the
        /// bridge's `send`. Refused before anything is signed where the
        /// plugin can know the service would refuse.
        ///
        /// `token`: ONE READING for every method that takes a typed token
        /// here (`send`, `send_to`, `preview`, `about`): the text is
        /// trimmed and put in small letters; ONE WORD that is a name is
        /// the bridge's own token of that name (`open-gold` is
        /// `bridge.open-gold`) where the bridge has one; anything else,
        /// and a word under which the bridge has no token, is read as the
        /// wallet reads what a person types (a number, `#7`, `alice.gold`,
        /// and one word as the token of that name of the account of that
        /// name). So the token `open-gold` of an account `open-gold` is
        /// written `open-gold.open-gold` here, or by its number, while
        /// the bridge has a token of that name. The receipt names the
        /// token that was sent by its own label.
        ///
        /// THE TRANSFER IS THE WALLET'S: the bridge's plugin ASKS the
        /// wallet's plugin for it (the wallet's `request_payment`, with a
        /// proposal for a standing permission of the same size). Where
        /// the wallet holds a permission for the bridge, or the user has
        /// approved exactly this request, the wallet adds its own action
        /// and the one transaction is submitted. Where it does not, this
        /// FAILS WITH THE WALLET'S KIND `needs-user` and its words, which
        /// name the request's id (`needs-user: tokens <id>: …`): the view
        /// keeps what was entered, sends the user to the wallet to decide
        /// (in a browser `https://tokens.<network>/approve.html?request=<id>&user=<account>`;
        /// the wallet returns them to `/?back=send`), and calls `send`
        /// again, the same. Declined in the wallet: the kind `declined`.
        ///
        /// `from`: where it is paid from, one of the token's
        /// `Sendable::sources` (all empty: the user's own balance). What
        /// the bridge already holds for the user is sent as it is, and
        /// the wallet is not asked.
        fn send(token: String, amount: String, to_chain: String, receiver: String, days: u16, from: PaidFrom) -> SendReceipt;
        /// The transfers the user sent from this device, THE NEWEST
        /// FIRST, by when this device sent them, each with how far it
        /// is. `first` rows from the newest, or from after the cursor
        /// `after`, which are older ones; `last` and `before` read the
        /// list from its other end, the oldest. A cursor is one an
        /// earlier answer handed out: no text at all, or any other
        /// text, is refused ("not a cursor of this list"). So for
        /// `waiting`.
        fn sent(page: Page) -> Connection<Progress>;
        /// One transfer the user sent from this device, by the chain it
        /// is for and its number.
        fn status(to_chain: String, seq: u64) -> Progress;
        /// TAKES BACK a transfer the user sent from this device that was
        /// voided where it was for (`state::CAN_TAKE_BACK`). ONE
        /// transaction, the bridge's own `refund` with the transfer's
        /// body: it goes back into what the bridge holds for the user
        /// ("Received, not yet in your balance"), and `take` brings it
        /// into the balance.
        fn take_back(to_chain: String, seq: u64) -> Receipt;

        // ---- receiving chain ----
        /// A transfer from another chain, by that chain's id, its number
        /// and its body (what a link carries; `body` empty: not known),
        /// whoever is signed in.
        fn transfer(from_chain: String, seq: u64, body: String) -> Waiting;
        /// The user was given a transfer: it is kept on this device, with
        /// its body, and shown in `waiting` until it was received or
        /// forgotten.
        fn add_link(from_chain: String, seq: u64, body: String) -> Waiting;
        fn forget_link(from_chain: String, seq: u64);
        /// The transfers the user was given. (Which transfers wait for an
        /// account is not something this chain knows: bridge.md BR-O4.)
        fn waiting(page: Page) -> Connection<Waiting>;
        /// RECEIVES a transfer, by its sending chain, its number and its
        /// body (`body` empty: the one kept with the link).
        ///
        /// ONE PRESS, TWO TRANSACTIONS. The first is the bridge's
        /// `receive` alone, with the proof the relay app's plugin fetched
        /// from the sending chain and attached. The second, when the
        /// signed-in account is the receiver: out of its deposit into its
        /// balance (the wallet's plugin adds that). A proof goes only in a
        /// transaction whose actions are all this app's own, so they are
        /// never one. If the second is not applied the amount is in the
        /// deposit, and `take` finishes it.
        ///
        /// One the relay app says was received here already is answered
        /// so, and nothing is signed.
        ///
        /// Refused before anything is signed where the body is missing,
        /// is not the one the proven record names, or says what the
        /// bridge would refuse; and with the relay app's own sentence
        /// where it cannot prove the transfer (no provider entered, not
        /// ready yet, expired).
        ///
        /// A NOTICE (the other chain's word that a transfer sent from
        /// here was voided there) is received the same way, by its own
        /// number: its body is rebuilt from the transfers this device
        /// sent. Then `take_back`.
        fn receive(from_chain: String, seq: u64, body: String) -> Received;
        /// AS `receive`, WITH THE PROOF GIVEN: `proof` is what the sending
        /// chain's page got from `export` and handed to this chain's
        /// window (base64 as a body's). Nobody outside is asked: the
        /// relay app's plugin attaches what it was given, and this chain
        /// checks all of it.
        fn receive_given(from_chain: String, seq: u64, body: String, proof: Vec<u8>) -> Received;
        /// ON THE RECEIVING CHAIN: how many changes of `from_chain`'s
        /// producers this chain has followed on the channel the bridge
        /// receives on: what the sending page's `export` is given, so
        /// that the proof starts where this chain is.
        fn follows(from_chain: String) -> u32;
        /// ON THE SENDING CHAIN: transfer `seq` to `to_chain` with its
        /// whole proof, for the other chain's window (base64 as a
        /// body's). `changes`: the other chain's `follows`. Kind
        /// `not-ready`: this chain cannot prove it yet (a few seconds
        /// after the send).
        fn export(to_chain: String, seq: u64, changes: u32) -> Vec<u8>;
        /// Asks the relay app to VOID a transfer from `from_chain` that
        /// expired here unreceived: the relay app's own transaction. The
        /// chain then sends its sender a notice.
        fn void(from_chain: String, seq: u64);
        /// THE PROVIDER OF ANOTHER CHAIN: the root host of a network that
        /// runs it (`example.org`, `example.org:8443`), which the relay
        /// app asks for a transfer's proof. The relay app's plugin keeps
        /// it, for this app's pages and the signed-in user; empty: none
        /// (and `set_provider` with an empty root removes it). The two
        /// hosts it asks, `relay.<root>` and `merkle.<root>`, must be on
        /// the user's list of outside hosts for the bridge through the
        /// relay app: the host asks the user, or refuses with
        /// `not-allowed` and names the host.
        fn provider(chain: String) -> String;
        fn set_provider(chain: String, root: String);
        /// THE TOKENS THE USER CAN SEND: every token the user has a
        /// balance of, each with that balance and whether the bridge
        /// takes it. The balances are the WALLET'S, read under the
        /// wallet's read grant for this app: without it this fails with
        /// the wallet's kind `not-granted`, and `ask_balances` asks.
        fn sendable() -> Vec<Sendable>;
        /// Asks the user, in the wallet, to let the bridge read their
        /// balances (the wallet's `request_read`): "granted" or
        /// "refused" once decided.
        fn ask_balances() -> String;
        /// PROVES WHAT ANOTHER CHAIN CALLS ITSELF, for a chain whose name
        /// is not proven here yet (or has changed): asks the relay app,
        /// which fetches the name and its proof from that chain's
        /// provider and submits its own transaction. `not-ready:` where
        /// no name can be proven yet; from a page it meets the same
        /// outside-host rule as a receive.
        fn prove_name(chain: String);
        // ---- a page of this chain and a window of the other ----
        /// This chain's id, hex: what the sending page names itself by to
        /// the other chain's window.
        fn this_chain() -> String;
        /// THE TRANSFER AS IT WOULD BE SENT, read-only: the body `send`
        /// would give relay the hash of, as a link carries one, and the
        /// token the typed text was read as (`send`'s reading), by its
        /// number and its own label. Nothing is signed. The body is what
        /// the sending page hands the other chain's check window, so that
        /// chain judges exactly what would arrive; the label is what the
        /// page shows the person to confirm. Refused as `send` would
        /// refuse what it can know without the other chain.
        fn preview(token: String, amount: String, receiver: String) -> Preview;
        /// ON THE RECEIVING CHAIN, for the check window: what this
        /// chain's bridge would do now with that body from `from_chain`
        /// (whatever this chain checks), and what the body says.
        fn asked(from_chain: String, body: String) -> Asked;
        /// The providers this device has sent to, each with its chain;
        /// and keeping one, once the person has seen the chain it names
        /// and gone on. Keeping it also tells the relay app that this
        /// provider is where that chain is reached.
        fn used_providers() -> Vec<UsedProvider>;
        fn use_provider(provider: String, chain: String);
        /// Notes, on this device, that the other network's page reported
        /// that transfer `seq` to `to_chain` arrived there
        /// (`Progress::arrived`). Only for a transfer sent from this device.
        /// `by`: the account of that network its page said delivered
        /// it; empty where it did not say. Kept only if it reads as an
        /// account's name.
        fn arrived(to_chain: String, seq: u64, by: String);
        /// A NETWORK BY ITS ADDRESS, for a client with no second window
        /// (the terminal): which chain it is, as this chain shows it
        /// ([`ChainSeen`]: the name it has proven here; its address). One
        /// sent to before is answered from what was kept. Another is
        /// ASKED ITS OWN ID (one request to `relay.<address>`, under the
        /// user's list of outside hosts), and answered only if this chain
        /// has a way to hear from that chain: the id is believed for
        /// nothing but finding that. Nothing is kept: `use_provider` keeps
        /// it once the user has seen it named.
        fn meet(network: String) -> ChainSeen;
        /// `send` to `name@network`, for a network kept with
        /// `use_provider` (sent to before, or seen with `meet` and
        /// confirmed). One not kept is refused with the kind `not-met`:
        /// nobody sends to a network they have not seen named.
        fn send_to(token: String, amount: String, to: String, days: u16, from: PaidFrom) -> SendReceipt;
        /// The sites (origins of other chains' bridge pages) this device
        /// has answered in the check window before; and noting one.
        fn known_site(site: String) -> bool;
        fn know_site(site: String);
        /// One other chain, as it is shown ([`ChainSeen`]).
        fn chain(chain: String) -> ChainSeen;
        /// What the bridge says of a token of this chain, named as the
        /// wallet's link names it: its number, or its name (`send`'s
        /// reading of a typed token). Anyone may ask; nobody need be
        /// signed in.
        fn about(token: String) -> About;
        /// The other chains this device knows: those the user sent to
        /// from here and those a kept link is from, each as it is shown.
        /// Signed out: none.
        fn chains() -> Vec<ChainSeen>;
        /// RECEIVED, NOT YET IN THE BALANCE: what the bridge holds for the
        /// user, ONE PAGE of it, in the order of the tokens' numbers.
        ///
        /// `page`: `first` rows (100 at most) after the cursor `after`;
        /// a page that names no size is the first 100, and `first: 0` is
        /// read as 1. The list is read forward only: `last` and `before`
        /// are refused. Where the answer says `has_next_page`, the next
        /// page is asked with `after: end_cursor`; it goes on with no row
        /// twice and none left out.
        /// A cursor is only what an earlier answer handed out.
        ///
        /// A PAGE MAY HOLD FEWER ROWS THAN ASKED, OR NONE, AND STILL SAY
        /// THERE IS MORE: the chain finds an account's deposits by asking
        /// about each token the bridge can hold, and one page asks
        /// about so many and no more (`bridge+1`'s `MAX_SCAN`).
        ///
        /// The wallet is asked once for each token of the page.
        fn deposits(page: Page) -> Connection<Deposit>;
        /// All that the bridge holds for the user of a token, into the
        /// user's balance. THE WALLET IS ASKED, as for a send (its
        /// `accept_into` where the user does not hold the token yet:
        /// asked once per token, and that acceptance is a transaction of
        /// its own; then its `request_payment` out of the bridge's
        /// holding into the user's balance: asked each time). Where the
        /// wallet has to ask the user this FAILS WITH `needs-user` and the
        /// request's id, as `send` does; the wallet returns the user to
        /// [`back_to_take`]'s path and the view calls `take` again, the
        /// same. Declined in the wallet: the kind `declined`.
        fn take(token: u32) -> Receipt;

        // ---- the front page: the networks ----
        /// THE OTHER NETWORKS THE RELAY APP KNOWS, each with the tokens that
        /// crossed and their totals (public: for anybody, signed in or
        /// not), and the address this device reaches it at.
        fn networks() -> Vec<Network>;
        /// IS THERE A RELAY TO THE NETWORK AT `address`? Asked of the
        /// relay app's plugin (its `need`), through the host. Where there
        /// is one, it is answered. WHERE THERE IS NONE the relay app
        /// writes the request down, asks for its own page, and this call
        /// ends with its `needs-user`: making the relay is the relay
        /// app's own transaction on its own page, and the bridge adds
        /// nothing. `back`: the path on the bridge's site the person is
        /// returned to; the page asks again there. `chain`: the network
        /// that address's own window said it is (hex), kept first as
        /// where that network is reached, so that the relay app need ask
        /// nobody outside which network the address is; empty: not known.
        fn relay_to(address: String, chain: String, back: String) -> RelayTo;
        /// THE PICTURE OF THE NETWORK `chain` (hex), for the line of
        /// networks that can be sent to: asked of the relay app's plugin
        /// (its `logo`), which reads it from this network's own store, else
        /// fetches it from that network's content host
        /// host through the host's `outside` call (only where the person
        /// has that host on their list of outside hosts) and answers it
        /// only if it hashes to what the network's name proof says. No
        /// bytes: the page shows the neutral mark.
        fn logo(chain: String) -> Logo;

        // ---- everywhere ----
        /// THE WRAPPED TOKENS HERE, ONE PAGE of them, for anybody; and,
        /// with the first page and somebody signed in, what is locked
        /// here ([`Holdings`]).
        ///
        /// `page`: as for `deposits`: `first` rows (100 at most) after the
        /// cursor `after`, forward only; a page that names no size is the
        /// first 100, and `first: 0` is read as 1; the next page is asked
        /// with `after: wrapped.page_info.end_cursor`.
        ///
        /// The wallet is asked once for each token of the answer, however
        /// many of its rows name that token.
        fn holdings(page: Page) -> Holdings;
        /// What is locked here of a token of this chain for a chain.
        fn locked(token: u32, chain: String) -> Locked;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "bridge.events" {
            /// Something the user sent, was given, or holds changed.
            fn transfers_changed();
        }
    }
}
