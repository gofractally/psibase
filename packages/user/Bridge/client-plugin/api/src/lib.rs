//! The interface of the bridge app's client plugin (`bridge`'s
//! `/client-plugin.wasm`); gofractally/psibase#2449, the design book's
//! `services/bridge.md`, and `../../MOCK.md` for the words.
//!
//! A token lives on its home chain. Sent to another chain it is LOCKED
//! here and the receiver gets a WRAPPED token there. A transfer is then ON
//! ITS WAY until somebody, anybody, carries it to the other chain, where
//! it arrives in what the bridge holds for its receiver: RECEIVED, NOT YET
//! IN THE BALANCE, until the receiver takes it.
//!
//! - `send`: one transaction on this chain.
//! - `sent`, `status`: the transfers the user sent from this device, and
//!   whether this chain has sent them.
//! - `deposits`, `take`: what arrived and is not yet in the balance, and
//!   taking it: one transaction.
//! - `transfer`, `add_link`, `waiting`: a transfer from another chain,
//!   named by that chain and its number (what a link carries), and the
//!   ones the user was given: whether it was received here, and no more.
//! - `receive`: asks the relay app to carry one here.
//! - `holdings`: the wrapped tokens here, and what is locked here.
//!
//! WHAT A PAGE CANNOT KNOW is anything of the other chain: a plugin asks
//! its own chain only. So of a transfer from another chain it knows the
//! chain and the number the person entered, and whether it was received
//! here; not its amount, its token or its receiver, which are in a
//! message on the other chain. And a page does not carry a transfer: its
//! proof is on the other chain. The carrier program does; what it
//! delivered shows in `deposits`. All of this is asked of the relay app's
//! plugin (`relay-client-api`, the interface `relay.carrier`).
//!
//! A chain is named by its id: 64 hex digits.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "bridge";

/// The kind of a deposit at the bridge in the token ledger
/// (`{bridge, account, 16}`).
pub const KIND_DEPOSIT: u8 = 16;

/// How long the sending chain keeps a transfer's proof, where the user
/// says nothing: days.
pub const DEFAULT_DAYS: u16 = 7;
/// The most links one account keeps on a device.
pub const MAX_LINKS: usize = 100;

/// How far a transfer is ([`Progress::state`], [`Waiting::state`]): the
/// relay app's words for what one chain can tell, and one of this app's.
pub mod state {
    /// The sending chain, asked, knows no such transfer / has sent it
    /// (whether it was received is not known there).
    pub use relay_client_api::state::{NOT_SENT, SENT};
    /// The receiving chain, asked, has not been given it (it may not have
    /// been sent, or not carried yet) / has received it.
    pub use relay_client_api::state::{NOT_RECEIVED, TAKEN as RECEIVED};
    /// The relay app could not be asked, or could not say (`problem`
    /// says why: no channel for that chain here, say).
    pub const UNKNOWN: &str = "unknown";
}

/// What became of `send`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SendReceipt {
    /// The transaction's id, in hex, and the block it is in (0: not said).
    pub id: String,
    pub block: u32,
    /// The transfer's number among those from this chain to that chain;
    /// none: the transaction was applied and the number could not be read
    /// yet (`sent` shows it once it can).
    pub seq: Option<u64>,
    /// What the receiving chain's bridge is opened with:
    /// `/receive?from=<this chain>&n=<seq>`. Empty without a number.
    pub link: String,
    /// What happened, for the user.
    pub text: String,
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
    /// `state::SENT` or `NOT_SENT`, or `UNKNOWN`. Whether it was received
    /// on the other chain is not known here.
    pub state: String,
    /// With `state::UNKNOWN`: why the relay app could not say.
    pub problem: String,
    /// `/receive?from=<this chain>&n=<seq>`: anyone can complete the
    /// transfer with it, at any time.
    pub link: String,
}

/// A transfer from another chain to this one, AS FAR AS THIS CHAIN KNOWS
/// IT: the chain and the number the person entered, and whether it was
/// received here. Its amount, its token and its receiver are in a message
/// on the other chain, which a page cannot ask: they are not here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    /// What was entered.
    pub from_chain: String,
    pub seq: u64,
    /// `state::RECEIVED` or `NOT_RECEIVED`, or `UNKNOWN`.
    pub state: String,
    /// With `state::UNKNOWN`: why the relay app could not say.
    pub problem: String,
    /// The user was given this transfer (`add_link`): it is in `waiting`.
    pub kept: bool,
}

/// What `bridge.receive` would do with a delivered transfer now
/// ([`Delivered::would`]): the bridge service's own words for it.
pub mod would {
    /// Into its receiver's deposit.
    pub const APPLIED: &str = "applied";
    /// Its receiver is not an account here: back to who sent it.
    pub const SENT_BACK: &str = "sent-back";
    /// Kept by the bridge, with a reason, to be tried again.
    pub const HELD: &str = "held";
    /// Thrown away, with a reason: it could never be valid.
    pub const DROPPED: &str = "dropped";
    /// Left where it is: no channel of its chain is endorsed yet.
    pub const NOT_TAKEN: &str = "not-taken";
}

/// A TRANSFER DELIVERED HERE: it waits in the relay app's inbox for the
/// bridge, which receives it when anybody asks (`receive`). It is on this
/// chain, so what it says is known.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Delivered {
    pub from_chain: String,
    pub seq: u64,
    /// The token here: 0 where its wrapped token does not exist yet.
    pub token: u32,
    pub token_name: String,
    pub amount: String,
    pub units: u64,
    pub receiver: String,
    /// `would::*`, and with held or dropped the reason's number
    /// (`bridge_core::reason`) and its words.
    pub would: String,
    pub reason: u8,
    pub why: String,
}

/// A TRANSFER THE BRIDGE HOLDS: taken from the inbox, and not applied
/// yet, for a reason. `try_again` has the bridge try it again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct HeldTransfer {
    pub from_chain: String,
    pub seq: u64,
    pub token: u32,
    pub token_name: String,
    pub amount: String,
    pub units: u64,
    pub receiver: String,
    /// The reason's number (`bridge_core::reason`) and its words.
    pub reason: u8,
    pub why: String,
}

/// What became of `receive` or of `try_again`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Received {
    /// What happened, for the user: one or two sentences.
    pub text: String,
    /// It is in the signed-in account's balance.
    pub taken: bool,
    /// How many OTHER waiting transfers were received first, because the
    /// inbox was full.
    pub drained: u32,
}

/// What became of `take`.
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

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Holdings {
    /// Every wrapped token on this chain.
    pub wrapped: Vec<WrappedToken>,
    /// What is locked here, for the tokens and chains the user sent to
    /// from this device (the bridge lists no others).
    pub locked: Vec<Locked>,
}

interface! {
    pub trait Api = "bridge" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the user's landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // ---- sending chain ----
        /// Sends `amount` (as a person writes it) of `token` (its number,
        /// "#3", or its symbol, as the wallet takes them) to `receiver` on
        /// the chain `to_chain` (its id, hex). `days`: how long this chain
        /// keeps the proof (1 to 30). ONE transaction: the bridge's
        /// `open` first if the token was never sent before, the user's
        /// transfer into their deposit (added by the wallet's plugin),
        /// and the bridge's `send`. Refused before anything is signed
        /// where the plugin can know the service would refuse.
        fn send(token: String, amount: String, to_chain: String, receiver: String, days: u16) -> SendReceipt;
        /// The transfers the user sent from this device, by the chain
        /// they are for and their number, each with how far it is.
        fn sent(page: Page) -> Connection<Progress>;
        /// One transfer the user sent from this device, by the chain it
        /// is for and its number: whether this chain has sent it.
        fn status(to_chain: String, seq: u64) -> Progress;

        // ---- receiving chain ----
        /// A transfer from another chain, by that chain's id and its
        /// number (what a link carries), whoever is signed in: whether it
        /// was received here.
        fn transfer(from_chain: String, seq: u64) -> Waiting;
        /// The user was given a transfer: it is kept on this device and
        /// shown in `waiting` until it was received or forgotten.
        fn add_link(from_chain: String, seq: u64) -> Waiting;
        fn forget_link(from_chain: String, seq: u64);
        /// The transfers the user was given, each as `transfer` answers
        /// it. (Which transfers wait for an account is not something this
        /// chain knows: bridge.md BR-O4.)
        fn waiting(page: Page) -> Connection<Waiting>;
        /// The transfers delivered here that wait to be received and whose
        /// receiver is the signed-in account. Read from the relay app's
        /// plugin, which alone can list its inbox; where it cannot (it is
        /// a partial today), this fails and says so.
        fn delivered() -> Vec<Delivered>;
        /// The transfers the bridge holds whose receiver is the signed-in
        /// account, each with why.
        fn held() -> Vec<HeldTransfer>;
        /// RECEIVES a transfer, by its sending chain and number.
        ///
        /// DELIVERED HERE AND WAITING: one transaction this plugin opens:
        /// the bridge's `receive`, and, when the signed-in account is the
        /// receiver, out of its deposit into its balance (the wallet's
        /// plugin adds that). Where the wrapped token does not exist yet
        /// the same press is two transactions (the receive makes the
        /// token; then into the balance): if the second is not applied
        /// the amount is in the deposit, and `take` finishes it. Before
        /// it, IF THE INBOX IS FULL, the other waiting transfers are
        /// received first, at most 8 a transaction (`drained`).
        ///
        /// NOT DELIVERED HERE: the relay app is asked to carry it, which a
        /// page cannot do yet: this fails with the relay app's own
        /// sentence, unchanged, with the carrier program's command.
        ///
        /// What the bridge made of it is said in `text`: held, dropped
        /// and sent back in the reason's own words.
        fn receive(from_chain: String, seq: u64) -> Received;
        /// Has the bridge try a held transfer again (`apply`): one
        /// transaction. Says whether it is still held, and why.
        fn try_again(from_chain: String, seq: u64) -> Received;
        /// RECEIVED, NOT YET IN THE BALANCE: what the bridge holds for
        /// the user, of every wrapped token here and of every token the
        /// user sent from this device.
        fn deposits() -> Vec<Deposit>;
        /// All that is in the user's deposit of a token, into the user's
        /// balance: one transaction.
        fn take(token: u32) -> Receipt;

        // ---- everywhere ----
        fn holdings() -> Holdings;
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
