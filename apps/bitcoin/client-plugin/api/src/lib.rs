//! THE CLIENT PLUGIN'S INTERFACE: what the Bitcoin app's page asks about
//! the bridge, the three things a person does with it, and the wallet's
//! keys.
//!
//! The app has two halves. The WALLET (a person's own bitcoin) is the
//! page's: it reads Bitcoin from public servers, builds each payment and
//! computes what is to be signed. Its KEYS are the vault's: the page asks
//! for public keys and signatures through the `wallet_` methods here,
//! which hand the question to the host as it is (the host knows whose
//! plugin asks and has the vault use this app's keys and no other's).
//! The BRIDGE (bitcoin held by three signers, a token on this network) is
//! the chain's: everything of it is asked for and done here, as the
//! signed-in account.
//!
//! Amounts are whole satoshis, as digits in a string. A Bitcoin
//! transaction's id is its 32 bytes, in the order a block explorer shows
//! them. A Bitcoin address is the text a person copies.

pub use psibase_client_plugin::host::{VaultKey, VaultSignItem};
use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The bridge, and the Bitcoin relay it reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Bridge {
    /// False until the bridge is set up on this network: the rest is empty.
    pub ready: bool,
    /// The Bitcoin network the bridge holds bitcoin on: `bitcoin`,
    /// `signet` or `regtest`.
    pub network: String,
    /// The bridge's token here: one unit is one satoshi.
    pub token: u32,
    pub paused: bool,
    pub reason: String,
    /// The confirmations a deposit or a payment needs before it counts.
    pub required: u32,
    /// The newest Bitcoin block the relay has, and that block's own time
    /// (seconds since 1970).
    pub relay_height: u32,
    pub relay_time: u32,
    pub relay_paused: bool,
    pub min_deposit: String,
    pub min_withdrawal: String,
    pub service_fee: String,
    /// The share of a deposit kept as its fee, in hundredths of a percent.
    pub deposit_fee_bps: u32,
}

/// A deposit address of the signed-in account: bitcoin paid to it is
/// credited to that account and to nobody else.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DepositAddress {
    pub index: u32,
    pub address: String,
}

/// `Withdrawal::status`
pub mod status {
    /// Waiting for the next batch.
    pub const QUEUED: u32 = 0;
    /// In a batch: the Bitcoin transaction is fixed and being signed.
    pub const IN_BATCH: u32 = 1;
    /// Waiting until the bridge's confirmed bitcoin is enough.
    pub const WAITING_A: u32 = 4;
    pub const WAITING_B: u32 = 5;
}

/// A withdrawal of the signed-in account that is not settled yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Withdrawal {
    pub id: String,
    pub address: String,
    pub amount: String,
    pub max_fee: String,
    pub service_fee: String,
    /// `status::*`
    pub status: u32,
    /// The batch it is in; 0: none yet.
    pub batch: u32,
    /// How many of the three signers have signed that batch.
    pub signed: u32,
    /// The Bitcoin transaction that pays it: 32 bytes, or empty before
    /// the bridge fixed one.
    pub txid: Vec<u8>,
    /// The signed-in account may still cancel it.
    pub can_cancel: bool,
}

/// What is the signed-in account's own at the bridge.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mine {
    /// What the bridge holds for the account.
    pub held: String,
    /// Newest first.
    pub addresses: Vec<DepositAddress>,
    /// Newest first.
    pub withdrawals: Vec<Withdrawal>,
}

/// Everything the page's Bridge part shows, read together.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Overview {
    /// Who it is for; empty: nobody is signed in, and `mine` is empty.
    pub user: String,
    pub bridge: Bridge,
    pub mine: Mine,
}

/// One output of a Bitcoin transaction.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Outpoint {
    /// 32 bytes, in the order a block explorer shows them.
    pub txid: Vec<u8>,
    pub vout: u32,
}

interface! {
    pub trait Api = "bitcoin" {
        /// Sent once by the host when the plugin starts.
        fn login(user: String, service: String, chain: String);

        // Every method below is for THIS APP'S OWN VIEW, for a signed-in
        // account: another app that calls is refused, so none learns what
        // is the account's own or acts for it here.

        /// The bridge and what is the account's own, read now.
        fn overview() -> Overview;
        /// For each output: whether the bridge has credited it. At most 32.
        fn credited(outpoints: Vec<Outpoint>) -> Vec<bool>;

        /// The account's deposit address: the newest it has, or a new one
        /// (ONE transaction) if it has none. The address is bound to the
        /// account for good.
        fn deposit_address() -> String;
        /// Asks the bridge to pay `amount` to `address` on Bitcoin, with
        /// at most `max_fee` in network fees. ONE transaction: the amount,
        /// that limit and the service fee are locked out of what the
        /// bridge holds for the account. Answers a sentence saying what
        /// was done.
        fn withdraw(address: String, amount: String, max_fee: String) -> String;
        /// Cancels a withdrawal of the account's that is in no batch yet.
        fn cancel(request: String) -> String;

        // THE WALLET'S KEYS: this app's own sub-seeds in the account's
        // vault (`psibase_client_plugin::host::vault_sign` says what they
        // are and who may ask). Nothing here is a private key, a seed or
        // a phrase, and nobody is asked anything: what a person agrees to
        // is the page's review screen, before it asks for a signature.

        /// Whether the account's vault can be used on this device now:
        /// `host::vault_state`.
        fn wallet_status() -> u8;
        /// The extended public key at an account path of one of the
        /// account's wallets (`key.seed`): the 78 bytes of BIP32's
        /// serialization. The page derives every address from it.
        fn wallet_xpub(key: VaultKey) -> Vec<u8>;
        /// A signature (64 bytes) for each item, in the order asked: all
        /// or none.
        fn wallet_sign(items: Vec<VaultSignItem>) -> Vec<Vec<u8>>;
        /// The wallets the account brought in by their recovery phrase.
        fn wallet_names() -> Vec<String>;
        /// A ticket for the vault's own page to show a wallet's recovery
        /// phrase (kind 1) or take one in (kind 2): `host::vault_ticket`.
        fn wallet_ticket(kind: u8, seed: String) -> String;
    }
}

/// What the plugin tells its views without being asked.
pub mod events {
    use super::*;
    interface! {
        pub trait Api = "bitcoin.events" {
            /// Something of the account's at the bridge changed: a view
            /// reads the overview again.
            fn changed();
        }
    }
}
