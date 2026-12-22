//! THE CLIENT PLUGIN'S INTERFACE: what the Bitcoin app's page reads of the
//! bridge (live queries), the three things a person does with it, the two
//! by which a person brings their own proof, and the wallet's keys.
//!
//! The app has two halves. The WALLET (a person's own bitcoin) is the
//! page's: it reads Bitcoin from public servers, builds each payment and
//! computes what is to be signed. Its KEYS are the vault's: the page asks
//! for public keys and signatures through the `wallet_` methods here,
//! which hand the question to the host as it is (the host knows whose
//! plugin asks and has the vault use this app's keys and no other's).
//! The BRIDGE (bitcoin held by three signers, a token on this network) is
//! the chain's: everything of it is read and done here, as the signed-in
//! account.
//!
//! READING IS A LIVE QUERY (`live`, gofractally/psibase#2583): the page
//! prepares its queries against the schema this plugin publishes
//! ([`live::SCHEMA`]) and is handed each answer when it changes. There is
//! no method that reads once.
//!
//! Amounts are whole satoshis (`u64`; a GraphQL `UInt64`). A Bitcoin
//! transaction's id is the 64 hex digits Bitcoin shows it by. A Bitcoin
//! address is the text a person copies.

pub use psibase_client_plugin::host::{VaultKey, VaultSignItem};
use psibase_client_plugin::interface;
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The bridge, and the Bitcoin relay it reads.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Bridge {
    /// False until the bridge is set up on this network: the rest is empty.
    pub ready: bool,
    /// The Bitcoin network the bridge holds bitcoin on, as the relay
    /// names it: `bitcoin`, `signet` or `regtest`.
    pub network: String,
    /// The number of the bridge's token here (`btc`): one unit is one
    /// satoshi.
    pub token: u32,
    /// The bridge is stopped: nothing can be moved in or out.
    pub paused: bool,
    /// Why it stopped, in the service's words; empty while it runs.
    pub reason: String,
    /// The confirmations a deposit or a payment needs before it counts.
    /// THE RELAY'S TO SAY, as the three relay fields below are: they
    /// follow the relay's own word while its plugin is kept current,
    /// and are otherwise as of when the bridge was read.
    pub required: u32,
    /// The newest Bitcoin block the relay has, and that block's own time
    /// (seconds since 1970).
    pub relay_height: u32,
    pub relay_time: u32,
    /// The relay is stopped.
    pub relay_paused: bool,
    /// The smallest deposit the bridge credits, in satoshis.
    pub min_deposit: u64,
    /// The smallest withdrawal it pays, in satoshis.
    pub min_withdrawal: u64,
    /// What a withdrawal costs beside Bitcoin's own fee, in satoshis.
    pub service_fee: u64,
    /// The share of a deposit kept as its fee now, in hundredths of a
    /// percent.
    pub deposit_fee_bps: u32,
    /// A fee that was announced and does not apply yet: the share, and
    /// from when (seconds since 1970). None announced: the share that
    /// applies, and 0.
    pub next_fee_bps: u32,
    pub next_fee_at: u64,
}

/// A deposit address of the signed-in account: bitcoin paid to it is
/// credited to that account and to nobody else.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct DepositAddress {
    /// Its number among all the bridge's deposit addresses.
    pub index: u32,
    pub address: String,
}

/// A withdrawal of the signed-in account that is not settled yet.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Withdrawal {
    /// The request's number.
    pub id: u64,
    /// The Bitcoin address it pays.
    pub address: String,
    /// What is paid, the most its Bitcoin fee may be, and the bridge's
    /// own fee: satoshis, all three set aside when it was asked for.
    pub amount: u64,
    pub max_fee: u64,
    pub service_fee: u64,
    /// 0: waiting for the next batch. 1: in a batch (the Bitcoin
    /// transaction is fixed and being signed). 4: set aside, its fee
    /// allowance is too low for now. 5: waiting until the bridge's own
    /// bitcoin can pay it.
    pub status: u8,
    /// The batch it is in; 0: none yet.
    pub batch: u32,
    /// How many of the three signers have signed that batch's
    /// transaction (two are enough).
    pub signed: u8,
    /// The id of the Bitcoin transaction that pays it, as Bitcoin shows
    /// it, once it is in a batch (a raised fee makes it another).
    /// Empty: in no batch yet. With two signatures the transaction is
    /// whole (`payout`), and anybody may send it to Bitcoin.
    pub txid: String,
    /// While it waits for a batch (status 0): from when (seconds since
    /// 1970) its batch may be made, by anybody (`make_batch`). The bridge
    /// says it; 0 otherwise.
    pub due: u64,
    /// The signed-in account may still cancel it: it is in no batch.
    pub can_cancel: bool,
}

/// What is the signed-in account's own at the bridge.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Mine {
    /// What the bridge holds for the account, in satoshis: the account's
    /// to move out, and (with the wallet) to take into its own balance.
    pub held: u64,
    /// Its deposit addresses, newest first (at most 50).
    pub addresses: Vec<DepositAddress>,
    /// Its withdrawals that are not settled yet, newest first (at most 50).
    pub withdrawals: Vec<Withdrawal>,
    /// The next batch may be started now (`make_batch`, the person's
    /// press): a withdrawal of the account's waits for one (status 0),
    /// the time the bridge named for it (`due`) has come (the plugin has
    /// its client wake it then, three seconds late rather than early,
    /// and reads nothing), the plugin's own start for that time, where
    /// the person allowed one, is over, and neither the bridge nor its
    /// relay is stopped. (In a client that cannot wake a plugin:
    /// whenever a withdrawal waits; the bridge refuses a start before
    /// the time.)
    pub startable: bool,
    /// The person switched "Background transactions" on for this app
    /// (their client's own setting, for this account on this device),
    /// as the client last said. Then the plugin starts the batch itself
    /// when a withdrawal's time comes while the app is open, once for
    /// each such time; the client tells the person of each.
    pub background: bool,
    /// Why the batch the plugin started itself was not made, in the
    /// client's words or the bridge's; empty: nothing was refused. It
    /// is not started again by itself: a press (`make_batch`) is next.
    pub start_said: String,
}

/// A Bitcoin block of the chain the relay selected.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct RelayBlock {
    pub height: u32,
    /// The block's hash as Bitcoin shows it.
    pub id: String,
    /// The block's own time, as its header says it (seconds since 1970).
    pub time: u32,
    /// How deep it is: 1 for the newest block.
    pub confirmations: u32,
    /// A proof may name it: it is the relay's trusted block or after
    /// it, and it has the confirmations a proof needs.
    pub provable: bool,
}

/// The Bitcoin relay the bridge reads, as the relay's own app says it:
/// the block headers it has, and which of them a proof may name.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Relay {
    /// The relay's app is told each block as the relay takes it. False:
    /// this is as of when the relay's app last read it.
    pub current: bool,
    /// The Bitcoin network it follows: `bitcoin`, `signet` or `regtest`.
    pub network: String,
    /// The newest block of the chain the relay selected (the one with
    /// the most work from its trusted block), and that block's own time
    /// (seconds since 1970).
    pub height: u32,
    pub time: u32,
    /// The confirmations a block needs before a proof in it counts.
    pub required: u32,
    /// The relay's trusted block: the first block a proof may name. The
    /// relay keeps every header from it on.
    pub first: u32,
    /// The relay is stopped: no header is taken and no proof counts.
    pub paused: bool,
    /// Why it stopped, in the relay's words; empty while it runs.
    pub reason: String,
    /// The newest blocks of that chain, newest first: at most 100.
    pub blocks: Vec<RelayBlock>,
}

/// A LIVE QUERY'S SCHEMA (`live(query)`): the file `schema.bin` beside this
/// crate's manifest; the same as text, with every field's description, is
/// `schema.graphql`.
pub mod live {
    /// The schema the plugin publishes: what queries are prepared against.
    /// (Kept the plugin's own by a test of the plugin's crate.)
    pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

    /// The most outputs `credited(outpoints)` names.
    pub const MAX_OUTPOINTS: usize = 32;
}

interface! {
    pub trait Api = "btc" {
        /// Sent once by the host when the plugin starts.
        fn login(user: String, service: String, chain: String);

        // Every method below is for THIS APP'S OWN VIEW: another app that
        // calls is refused, so none learns what is the account's own or
        // acts for it here.

        /// A LIVE QUERY: `query` is a request prepared against the schema
        /// this plugin publishes ([`live::SCHEMA`]); it is answered at
        /// once and again whenever its answer changes (the bridge's UI
        /// events, which the plugin follows for a signed-in account, and
        /// the wallet's word on what the bridge holds for it). Nothing is
        /// read because time passed.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// The account's deposit address: the newest it has, or a new one
        /// (ONE transaction) if it has none. The address is bound to the
        /// account for good.
        fn deposit_address() -> String;
        /// Asks the bridge to pay `amount` satoshis to `address` on
        /// Bitcoin, with at most `max_fee` in network fees. ONE
        /// transaction: the amount, that limit and the service fee are
        /// set aside out of what the bridge holds for the account. Answers
        /// a sentence saying what was done.
        fn withdraw(address: String, amount: u64, max_fee: u64) -> String;
        /// Cancels a withdrawal of the account's that is in no batch yet:
        /// what was set aside for it is held for the account again.
        fn cancel(request: u64) -> String;

        // BRINGING YOUR OWN PROOF. Nobody's word is taken here for what
        // happened on Bitcoin, and nobody's help is needed to say it:
        // whoever has a Bitcoin server to ask can bring the block headers
        // the relay lacks and the proof of a payment, as the signed-in
        // account. The page reads them from the wallet's own servers;
        // every one of them is checked on the chain (a header by its
        // proof of work, a payment by its place in a block), so a server
        // that lies can only make the transaction fail.

        /// PROVES A PAYMENT TO A DEPOSIT ADDRESS. ONE transaction: the
        /// Bitcoin block headers the relay lacks (`headers`, each 80
        /// bytes as hex, oldest first, at most 32; none where the relay
        /// has them), then the proof that the transaction `raw` (hex) is
        /// in the block `block` (its hash as Bitcoin shows it) at
        /// `position`, by its Merkle branch `siblings` (as Bitcoin shows
        /// each), for its output `vout`. The account the address was made
        /// for is credited, whoever proves; who proves is paid the
        /// proof's share of the deposit fee. Answers a sentence saying
        /// what was done.
        fn prove_deposit(headers: Vec<String>, raw: String, block: String, siblings: Vec<String>, position: u32, vout: u32) -> String;
        /// BRINGS BITCOIN BLOCK HEADERS TO THE RELAY: ONE transaction,
        /// `headers` as above (at least one). The relay takes each that
        /// links to a block it has and carries its proof of work, and
        /// passes over one it already has. Answers a sentence saying what
        /// was done.
        fn bring_headers(headers: Vec<String>) -> String;
        /// PROVES THAT A BATCH'S PAYMENT IS IN A BITCOIN BLOCK, which
        /// settles every withdrawal the batch pays. ONE transaction: the
        /// headers the relay lacks (`headers`, as above), then the proof
        /// that the batch's transaction `raw` (hex, as Bitcoin has it) is
        /// in the block `block` at `position`, by its Merkle branch
        /// `siblings`. Anybody may prove it. Answers a sentence saying
        /// what was done.
        fn prove_payout(headers: Vec<String>, raw: String, block: String, siblings: Vec<String>, position: u32) -> String;

        /// HAS THE NEXT BATCH OF WITHDRAWALS MADE (ONE transaction, the
        /// bridge's `makeBatch`): the bridge fixes the Bitcoin transaction
        /// that pays the withdrawals that are due and asks its signers
        /// for it; everything after follows from the signers' own
        /// transactions. Anybody may send it once a batch is due (a
        /// withdrawal's `due`); before that the bridge refuses it.
        fn make_batch() -> String;
        /// ASKS THE PERSON, ONCE, WHETHER THIS APP MAY START BATCHES IN
        /// THE BACKGROUND: their client's own question ("Background
        /// transactions"), with this app's purpose beside it. Answers
        /// whether it is on; a person who said no is not asked again
        /// (they switch it on in their client's settings). With it on,
        /// the plugin sends `make_batch` itself when a withdrawal's time
        /// comes while the app is open (`mine`'s `background`).
        fn ask_background() -> bool;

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
