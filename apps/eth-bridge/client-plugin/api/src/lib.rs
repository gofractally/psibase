//! The interface of the ETH bridge's client plugin (`ethbridge`'s
//! `/client-plugin.wasm`): everything a view shows and everything a user
//! does with the bridge.
//!
//! Amounts are in the bridge token's smallest unit (eight decimal places:
//! one unit is 10 gwei), as digits in a string, and as a person writes
//! them (`*_text`, a decimal with "ETH"). Ids, nonces and slots are digits
//! in a string. An Ethereum address or hash is hex without `0x` where it
//! comes from the chain, and with `0x` in what a person is to copy.
//!
//! A proof of what happened on Ethereum is published by `prove`: the
//! plugin is handed the proof (it has no source of one: it reaches
//! nothing outside its host) and sends it with the bridge's action.
//!
//! NOTHING HERE HOLDS OR USES AN ETHEREUM KEY. Three things happen on
//! Ethereum and need a transaction there: the deposit, executing a signed
//! batch, and collecting what a batch allocated. For each the plugin says
//! exactly what the transaction is ([`EthCall`]: to, value, data, chain),
//! and the user's own Ethereum wallet sends it.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "ethbridge";

/// How current what the plugin holds is.
pub mod sync {
    /// Nothing was read yet.
    pub const STARTING: &str = "starting";
    /// Read at a block and followed: the bridge's events keep it current.
    pub const LIVE: &str = "live";
    /// Read at a block and not followed (nobody is signed in, or the node
    /// is at its limit of subscribers): as of that block until `refresh`.
    pub const READ: &str = "read";
    /// The last read failed: what is shown is from before.
    pub const STALE: &str = "stale";
}

/// One of the three custody signers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Signer {
    pub index: u32,
    pub provider: String,
    /// `0x` and 40 hex digits; empty before the bridge is initialized.
    pub address: String,
}

/// The bridge, the relay, and who is signed in.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Summary {
    /// Empty: nobody is signed in, or the caller is not this app's own
    /// view (who is signed in is not another app's to be told here).
    pub user: String,
    /// `sync::*`
    pub sync: String,
    /// Why it is stale, when it is.
    pub reason: String,
    /// The block this is as of; 0: not read yet.
    pub block: u32,
    pub initialized: bool,
    pub paused: bool,
    pub chain_id: String,
    /// `0x` and 40 hex digits.
    pub vault: String,
    pub token: u32,
    /// Hundredths of a percent.
    pub fee_bps: u32,
    /// The publisher's share of the fee, hundredths of a percent.
    pub publisher_bps: u32,
    pub withdrawal_fee: String,
    pub withdrawal_fee_text: String,
    /// A batch is made at this many queued requests, or after five minutes.
    pub batch_size: u32,
    /// The batch that is outstanding; empty: none.
    pub active_batch: String,
    pub reserve: String,
    pub reserve_text: String,
    pub liability_text: String,
    /// What is locked for withdrawals that were asked for.
    pub escrow_text: String,
    pub finalized_slot: String,
    pub relay_paused: bool,
    pub relay_reason: String,
    pub signers: Vec<Signer>,
    /// The chain's time when this was read: seconds since 1970.
    pub now: String,
}

/// A credited deposit.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Deposit {
    pub id: String,
    pub owner: String,
    pub amount: String,
    pub amount_text: String,
    pub credited_text: String,
    pub fee_text: String,
    pub bounty_text: String,
    pub publisher: String,
    /// The Ethereum block of its receipt: 64 hex digits.
    pub block: String,
}

/// `Withdrawal::status`
pub mod status {
    pub const QUEUED: u32 = 0;
    pub const COMMITTED: u32 = 1;
    pub const ALLOCATED: u32 = 2;
    pub const CANCELLED: u32 = 3;
    pub fn text(status: u32) -> &'static str {
        match status {
            QUEUED => "queued",
            COMMITTED => "in a batch",
            ALLOCATED => "allocated on Ethereum",
            CANCELLED => "cancelled",
            _ => "unknown",
        }
    }
}

/// A withdrawal request.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Withdrawal {
    pub id: String,
    pub owner: String,
    /// `0x` and 40 hex digits.
    pub address: String,
    pub amount: String,
    pub amount_text: String,
    pub fee_text: String,
    /// Seconds since 1970.
    pub created: String,
    /// `status::*`
    pub status: u32,
    pub status_text: String,
    /// The batch it is in; empty: none.
    pub batch: String,
    /// The signed-in user may cancel it (theirs, and still queued).
    pub can_cancel: bool,
}

/// One payment of a batch, as Ethereum will see it. It does not say
/// whose it is: a user finds their own by their withdrawal's `batch`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Payment {
    pub address: String,
    pub amount_text: String,
}

/// A batch of withdrawals: what two of the three signers sign.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Batch {
    pub nonce: String,
    pub total_text: String,
    pub payments: Vec<Payment>,
    pub digest: String,
    /// For each signer: its provider has published its signature.
    pub published: Vec<bool>,
    /// For each signer: the bridge has gathered it.
    pub gathered: Vec<bool>,
    /// Two signatures are gathered: the batch can be executed on Ethereum.
    pub ready: bool,
    /// Its execution on Ethereum was proved here.
    pub finalized: bool,
    /// In words: what it waits for.
    pub stage: String,
    /// The Ethereum block that finalized it; empty before.
    pub block: String,
}

/// A transaction for the user's own Ethereum wallet to send. The plugin
/// sends nothing to Ethereum and holds no Ethereum key.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct EthCall {
    /// What it does, in words.
    pub what: String,
    pub chain_id: String,
    /// `0x` and 40 hex digits: the vault.
    pub to: String,
    /// Wei, as digits; "0" where the call carries none.
    pub value_wei: String,
    /// The value as a person writes it; empty where there is none.
    pub value_text: String,
    /// `0x` and the call's data.
    pub data: String,
    /// A ready command line for Foundry's `cast` (the key and the node are
    /// the user's: `--rpc-url` and a signer are left to them).
    pub command: String,
}

/// What the bridge holds for the signed-in account (`ethbridge.<account>.16`
/// at the token service): what a withdrawal is taken from. It is the
/// account's own: deposits credited by the bridge arrive here, and the
/// account takes it into its balance with the wallet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Held {
    pub units: String,
    pub text: String,
    /// The block it was read at; 0: the node did not say.
    pub block: u32,
}

/// What a command did.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    /// The transaction's id, in hex.
    pub transaction: String,
    /// The block it was applied in; 0: the node did not say.
    pub block: u32,
    /// What it was, in words.
    pub text: String,
}

interface! {
    pub trait Api = "ethbridge" {
        fn login(user: String, service: String, chain: String);
        /// What the app says of itself on the landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // WHO MAY CALL WHAT. "Anybody": any app's view or plugin; the
        // answer is the bridge's own and says nothing of the user. "Own
        // view": this app's own view (a page or terminal view of
        // `ethbridge`, with no other app in the chain of calls), for a
        // signed-in user; anybody else is refused, so no other app learns
        // what is the user's or acts for them.

        // ---- reads: anybody (the bridge's own state) ----
        /// The bridge and the relay, as last read. `user` is said to this
        /// app's own view only.
        fn summary() -> Summary;
        /// Reads the bridge's state again from the node: how a view learns
        /// of what no event of the bridge's says (Ethereum's finality).
        fn refresh() -> Summary;
        /// Batches by nonce: status, signatures, and the payments as
        /// Ethereum will see them (not whose they are).
        fn batches(page: Page) -> Connection<Batch>;
        fn batch(nonce: String) -> Option<Batch>;

        // ---- reads: own view (the signed-in user's own) ----
        /// The signed-in user's credited deposits, newest last. There is
        /// no list of everybody's.
        fn deposits(page: Page) -> Connection<Deposit>;
        /// One deposit of the signed-in user's, by the vault's id.
        fn deposit(id: String) -> Option<Deposit>;
        /// The signed-in user's withdrawal requests. There is no list of
        /// everybody's.
        fn withdrawals(page: Page) -> Connection<Withdrawal>;
        /// What the bridge holds for the signed-in account.
        fn held() -> Held;

        // ---- what happens on Ethereum: said, not done ----
        /// The deposit of `amount` (a decimal of ETH with at most eight
        /// places) for the signed-in account: `vault.deposit(account)`.
        /// Own view: it names the account.
        fn deposit_request(amount: String) -> EthCall;
        // The next two: anybody (a batch's call and a recipient's claim
        // are the same for everybody).
        /// Executing a batch that has two signatures: `vault.execute(...)`.
        /// Anybody may send it and pays its gas.
        fn batch_call(nonce: String) -> EthCall;
        /// Collecting what batches allocated to `recipient`:
        /// `vault.claimFor(recipient)`. Anybody may send it.
        fn claim_call(recipient: String) -> EthCall;

        // ---- commands: one transaction each. Own view. ----
        /// Asks for `amount` (a decimal of ETH) to be paid to `address` on
        /// Ethereum. The amount and the bridge's fee are taken from what
        /// the bridge holds for the user; what is missing there is put in
        /// first, by the wallet's plugin, IN THE SAME TRANSACTION (which
        /// then crosses apps: the client shows it to the user).
        fn withdraw(address: String, amount: String) -> Receipt;
        /// Cancels a queued withdrawal of the user's.
        fn cancel(request: String) -> Receipt;
        /// Makes a batch of the queued withdrawals, when one is due.
        fn make_batch() -> Receipt;
        /// Has the bridge take in signer `signer`'s published signature.
        fn gather(batch: String, signer: u32) -> Receipt;

        // ---- proofs: transactions that carry evidence. Own view. ----
        /// Publishes proofs of what happened on Ethereum. `steps` is JSON
        /// text as a proof source makes it: one step
        /// `{"fact": …, "witness": …, "block": …, "batch": …, "child": …}`
        /// (the last three as the step needs them), a list of steps, or
        /// the source's whole answer `{"steps": [...]}`. Each step is one
        /// transaction, sent when the one before it was applied; what a
        /// step is decides the bridge's action:
        ///   a finality update, or a block header (`child`: the known
        ///   block it is the parent of)                       -> `relay`
        ///   a receipt with `block` and no `batch`            -> `deposit`
        ///   a receipt with `block` and `batch`               -> `complete`
        /// A transaction carries the evidence its action requires: the
        /// claim (the fact's commitment, 32 bytes) and the witness as its
        /// proof (at most 196608 bytes, the chain's own bound), checked by
        /// the chain's the relay's validator (`ethrelay+255`) before the action runs. Anybody signed
        /// in may publish (a deposit's publisher earns its bounty); the
        /// plugin checks nothing of a witness and has no source of one.
        /// Everything is read before anything is sent; a step the chain
        /// refuses stops the rest, and the failure says how many were
        /// published. A host that cannot carry evidence yet (a browser's,
        /// today) refuses in its own words and nothing is sent.
        fn prove(steps: String) -> Vec<Receipt>;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "ethbridge.events" {
            /// What the plugin holds was read at `block`.
            fn synced(block: u32);
            /// A read failed: what is shown is from before.
            fn stale(reason: String);
            /// The bridge's state as held changed.
            fn state_changed();
            /// Deposits, withdrawals or batches may have changed: a view
            /// reads the page it shows again.
            fn activity_changed();
            /// Something the user would want to know, in words (the
            /// client shows it on its frame when this app is not in front).
            fn notice(text: String);
        }
    }
}
