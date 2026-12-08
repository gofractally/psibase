//! The interface of the bridge app's client plugin (`bridge`'s
//! `/client-plugin.wasm`); gofractally/psibase#2449, the design book's
//! `services/bridge.md`, and `../../MOCK.md` for the words.
//!
//! A token lives on its home chain. Sent to another chain it is LOCKED
//! here and the receiver gets a WRAPPED token there. A transfer is then ON
//! ITS WAY until somebody, anybody, carries it to the other chain: there it
//! is WAITING FOR its receiver, who RECEIVES it.
//!
//! - `send`: one transaction on this chain.
//! - `sent`, `status`: the transfers the user sent from this device, and
//!   how far one is.
//! - `transfer`, `add_link`, `waiting`: a transfer from another chain,
//!   named by that chain and its number (what a link carries), and the
//!   ones the user was given.
//! - `receive`: carries one here, and takes it into the balance when the
//!   signed-in account is its receiver.
//! - `deposits`, `take`: what arrived and is not yet in the balance.
//! - `holdings`: the wrapped tokens here, and what is locked here.
//!
//! WHAT THIS PLUGIN CANNOT KNOW BY ITSELF is anything of the other chain,
//! and the proof of a message: those are the relay app's carrier's, asked
//! through ONE interface, [`carrier`].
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

/// How far a transfer is ([`Progress::state`], [`Waiting::state`]).
pub mod state {
    /// The sending chain knows no such transfer.
    pub const NOT_SENT: &str = "not-sent";
    /// Sent; the block it is in is not final yet.
    pub const WAITING: &str = "waiting";
    /// It can be received.
    pub const READY: &str = "ready";
    /// It was received on the chain it is for.
    pub const RECEIVED: &str = "received";
    /// The carrier could not be asked (`problem` says why).
    pub const UNKNOWN: &str = "unknown";
}

/// THE CARRYING INTERFACE: what the bridge's plugin asks the relay app's
/// plugin, through the broker. Everything that needs the OTHER chain's
/// state, or a proof, is behind these two calls and nowhere else.
///
/// The carrier itself (reading the sending chain, fetching a proof,
/// building `relay.checkpoint` and `relay.deliver` with their claims) is
/// the relay app's and is not built yet: the bridge's plugin and views are
/// written and tested against a played one.
pub mod carrier {
    use super::*;

    /// The app whose plugin answers.
    pub const SERVICE: &str = "relay";

    /// An action of the receiving transaction: the carrier's own
    /// (`relay.checkpoint`, `relay.deliver`).
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
    pub struct CarriedAction {
        pub service: String,
        pub method: String,
        /// The packed arguments.
        pub data: Vec<u8>,
    }

    /// A claim the receiving transaction carries, with its proof: checked
    /// by `verify_service` before any action runs.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
    pub struct CarriedEvidence {
        pub verify_service: String,
        pub claim: Vec<u8>,
        pub proof: Vec<u8>,
    }

    /// The carrier's answer about one message.
    #[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
    pub struct Carried {
        /// One of `state::NOT_SENT`, `WAITING`, `READY`, `RECEIVED`.
        pub state: String,
        /// `WAITING`: the block of the sending chain from which the
        /// message can be proven; 0: not known.
        pub ready_at_block: u32,
        /// The service that sent it, on the sending chain. Empty with
        /// `NOT_SENT`.
        pub from_service: String,
        /// The message's payload, as the sending chain has it. Empty with
        /// `NOT_SENT`.
        pub payload: Vec<u8>,
        /// `READY`: what the receiving transaction begins with, in order.
        pub actions: Vec<CarriedAction>,
        /// `READY`: the claims those actions need, with their proofs.
        pub evidence: Vec<CarriedEvidence>,
    }

    interface! {
        pub trait Api = "relay.carrier" {
            /// Message number `seq` from `from_chain` to `to_chain`
            /// (chain ids in hex; one of the two is the chain the caller
            /// is on): not sent, waiting for its block to be final, ready
            /// to be received (with the actions and the evidence of the
            /// receiving transaction), or received already.
            fn carried(from_chain: String, to_chain: String, seq: u64) -> Carried;
            /// Adds, to the transaction `tx` the calling plugin opened ON
            /// THE RECEIVING CHAIN, what `carried` answered as `READY`
            /// for message `seq` from `from_chain`: the carrier's own
            /// actions, in order, before anything the caller adds after.
            /// (A plugin adds only its own service's actions to a
            /// transaction, so the caller cannot add them itself.) It
            /// submits nothing. Fails, in words, if the message is not
            /// ready.
            fn carry(tx: u64, from_chain: String, seq: u64);
        }
    }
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

/// A transfer the user sent from this chain, and how far it is.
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
    /// `state::*`.
    pub state: String,
    /// With `state::WAITING`: the block from which it can be received;
    /// 0: not known.
    pub ready_at_block: u32,
    /// With `state::UNKNOWN`: why the carrier could not be asked.
    pub problem: String,
    /// `/receive?from=<this chain>&n=<seq>`: anyone can complete the
    /// transfer with it, at any time.
    pub link: String,
}

/// A transfer from another chain to this one.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    pub from_chain: String,
    pub seq: u64,
    /// `state::*`.
    pub state: String,
    pub ready_at_block: u32,
    /// With `state::UNKNOWN`: why the carrier could not be asked. With
    /// any other state: why the transfer cannot be received as it is, if
    /// it cannot (a message that is not the bridge's). Empty otherwise.
    pub problem: String,
    /// The token here: a wrapped token, or a token of this chain coming
    /// home. 0: its wrapped token does not exist here yet.
    pub token: u32,
    pub token_name: String,
    /// The token where it was created.
    pub home_chain: String,
    pub home_token: u32,
    /// What arrives is a wrapped token (false: a token of this chain
    /// comes home).
    pub wrapped: bool,
    pub amount: String,
    pub units: u64,
    pub receiver: String,
    /// The signed-in account is the receiver.
    pub mine: bool,
    /// Its token has never arrived here: `receive` sends two
    /// transactions for it (bridge.md BR-O9). Nothing a person is told.
    pub first_arrival: bool,
    /// The user was given this transfer (`add_link`): it is in `waiting`.
    pub kept: bool,
}

/// What became of `receive`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Received {
    /// How many transactions were applied: 0 (it was received already),
    /// 1, or 2 (the first arrival of a token).
    pub transactions: u32,
    /// The transfer is delivered on this chain (now, or before).
    pub delivered: bool,
    /// It was taken into the signed-in account's balance.
    pub taken: bool,
    pub first_arrival: bool,
    pub token: u32,
    pub amount: String,
    pub receiver: String,
    /// Delivered, and taking it into the balance was refused: why. It
    /// waits in the deposit (`take`).
    pub problem: String,
    /// What happened, for the user.
    pub text: String,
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
        /// One transfer from this chain, by the chain it is for and its
        /// number: whether it can be received yet, and whether it was.
        fn status(to_chain: String, seq: u64) -> Progress;

        // ---- receiving chain ----
        /// A transfer from another chain, by that chain's id and its
        /// number (what a link carries), whoever is signed in.
        fn transfer(from_chain: String, seq: u64) -> Waiting;
        /// The user was given a transfer: it is kept on this device and
        /// shown in `waiting` until it was received or forgotten.
        fn add_link(from_chain: String, seq: u64) -> Waiting;
        fn forget_link(from_chain: String, seq: u64);
        /// The transfers the user was given, each as `transfer` answers
        /// it. (Which transfers wait for an account is not something this
        /// chain knows: bridge.md BR-O4.)
        fn waiting(page: Page) -> Connection<Waiting>;
        /// Receives a transfer that is ready: the carrier's delivery and,
        /// when the signed-in account is the receiver, out of its deposit
        /// into its balance, in ONE transaction. THE FIRST ARRIVAL of a
        /// token here takes two: the delivery, which makes the wrapped
        /// token, and then into the balance: both on this one call,
        /// with no further question of the plugin's. If the second is
        /// refused after the first was applied, the amount is in the
        /// deposit: the answer says so (`problem`), and `take` finishes it.
        fn receive(from_chain: String, seq: u64) -> Received;
        /// What the bridge holds for the user: of every wrapped token
        /// here and of every token the user sent from this device.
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
