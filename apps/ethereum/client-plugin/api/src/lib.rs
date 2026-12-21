//! The interface of the Ethereum bridge's client plugin (`eth`'s
//! `/client/client-plugin.wasm`): what a view links.
//!
//! WHAT A VIEW SHOWS it reads through LIVE QUERIES: it prepares its
//! queries against the schema this crate carries ([`live::SCHEMA`], the
//! file `schema.bin`; the same as text, with every field described, is
//! `schema.graphql`), opens each with `live`, and is handed the first
//! answer at once and the next whenever what the query selects changed. A
//! view keeps no event handler, no cache and no timer, and never asks
//! again by itself.
//!
//! WHAT THE USER DOES is a typed intent of this interface: amounts are the
//! token's units (one is 10 gwei), a request and a batch are their
//! numbers. Each answers the id of the transaction that was applied; what
//! it changed reaches the views through their live queries.
//!
//! WHAT HAPPENS ON ETHEREUM is said, not done: `deposit_call`,
//! `batch_call` and `claim_call` answer an [`EthCall`], which the user's
//! own Ethereum wallet sends. The plugin holds no Ethereum key and reaches
//! no Ethereum node.

use psibase_client_plugin::interface;
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The bridge's account, and its app.
pub const SERVICE: &str = "eth";

/// A withdrawal's `status`.
pub mod status {
    /// Waiting for the next batch: its owner may still cancel it.
    pub const QUEUED: u8 = 0;
    /// In a batch: the bridge fixed the payment the vault is to make.
    pub const IN_BATCH: u8 = 1;
    /// The vault's execution of its batch is proven: paid on Ethereum (or
    /// kept by the vault for its recipient to collect).
    pub const PAID: u8 = 2;
    /// Cancelled: what was locked for it is held for its owner again.
    pub const CANCELLED: u8 = 3;
}

/// A batch's `status`.
pub mod batch_status {
    /// Made: being signed, or signed and not yet proven executed.
    pub const OUTSTANDING: u8 = 0;
    /// The vault's execution of it is proven: settled.
    pub const SETTLED: u8 = 1;
}

/// Wei in one unit of the bridge's token (10 gwei).
pub const WEI_PER_UNIT: u128 = 10_000_000_000;

/// Units as a person reads them: `1.50000000 ETH`.
pub fn eth(units: u64) -> String {
    format!("{}.{:08} ETH", units / 100_000_000, units % 100_000_000)
}

/// A decimal a person typed, in units: at most eight places, more than
/// nothing, within what the token can hold. Otherwise why not, in words.
pub fn units(text: &str) -> Result<u64, String> {
    let text = text.trim();
    let text = text
        .strip_suffix("ETH")
        .or_else(|| text.strip_suffix("eth"))
        .unwrap_or(text)
        .trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || !plain(whole)
        || !plain(fraction)
        || (text.contains('.') && fraction.is_empty())
    {
        return Err("an amount is a number of ETH, like 0.1".to_string());
    }
    if fraction.len() > 8 {
        return Err("an amount has at most eight decimal places (one unit is 10 gwei)".to_string());
    }
    let too_much = || "that is more than the bridge's token can hold".to_string();
    let whole: u64 = whole.parse().map_err(|_| too_much())?;
    let fraction: u64 = format!("{fraction:0<8}").parse().map_err(|_| too_much())?;
    let units = whole
        .checked_mul(100_000_000)
        .and_then(|n| n.checked_add(fraction))
        .ok_or_else(too_much)?;
    if units == 0 {
        return Err("an amount is more than nothing".to_string());
    }
    Ok(units)
}

/// One of the vault's three signers.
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
pub struct Signer {
    /// 0, 1 or 2.
    pub index: u32,
    /// The signing provider whose key it is.
    pub provider: String,
    /// The key's Ethereum address (40 hex digits, no `0x`).
    pub address: String,
}

/// The bridge: its terms and its totals.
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
    /// The bridge's token: one unit is 10 gwei.
    pub token: u32,
    /// The Ethereum network the vault is on.
    pub chain_id: u64,
    /// The vault's address there (40 hex digits, no `0x`).
    pub vault: String,
    /// The bridge is stopped: it takes no deposit proof and no withdrawal.
    pub paused: bool,
    /// The share of a deposit kept as its fee, in hundredths of a percent.
    pub fee_bps: u32,
    /// The share of that fee paid to whoever published the deposit's
    /// proof, in hundredths of a percent; the rest is the treasury's.
    pub publisher_bps: u32,
    /// What a withdrawal costs, in units.
    pub withdrawal_fee: u64,
    /// How many queued withdrawals make a batch at once (fewer wait five
    /// minutes).
    pub batch_size: u32,
    /// The account the bridge's fees are held for.
    pub treasury: String,
    /// The vault's three signers, two of whom must sign a batch.
    pub signers: Vec<Signer>,
    /// The units in the vault.
    pub reserve: u64,
    /// Of them, locked for withdrawals asked for and not yet paid.
    pub locked: u64,
    /// The one batch outstanding; null: none is.
    pub batch: Option<u64>,
}

/// A deposit that was proven and credited.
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
pub struct Deposit {
    /// The vault's number of the deposit.
    pub id: u64,
    /// What was deposited, in units.
    pub amount: u64,
    /// What of it is held for the account.
    pub credited: u64,
    /// What was kept as the fee.
    pub fee: u64,
    /// What of the fee went to whoever published the proof.
    pub bounty: u64,
    /// Who published the proof.
    pub publisher: String,
    /// The Ethereum block it was proven in (64 hex digits).
    pub block: String,
}

/// A withdrawal as it is now.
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
    /// The request's number; 0 for one asked here that the chain has not
    /// said yet (`pending`).
    pub id: u64,
    /// The Ethereum address it pays (40 hex digits, no `0x`).
    pub address: String,
    /// What is paid, in units.
    pub amount: u64,
    /// What it costs, in units.
    pub fee: u64,
    /// When it was asked (seconds since 1970); 0 while `pending`.
    pub created: u64,
    /// 0 waiting for a batch; 1 in a batch; 2 paid; 3 cancelled
    /// ([`status`]).
    pub status: u8,
    /// The batch it is in; null: none.
    pub batch: Option<u64>,
    /// Its owner may still cancel it: it waits for a batch.
    pub can_cancel: bool,
    /// What the user did here and the chain has not yet said: asked for
    /// (the row is new), or cancelled (its status is 3). Replaced by the
    /// chain's word, or taken back if the transaction is refused.
    pub pending: bool,
}

/// What is the signed-in account's own.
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
    /// What the bridge holds for the account, in units: what a withdrawal
    /// is taken from, and the account's to take into its own balance.
    pub held: u64,
    /// Its credited deposits, the newest (the vault's highest number)
    /// first: at most 50.
    pub deposits: Vec<Deposit>,
    /// Its withdrawals, whatever became of them, the newest first: at
    /// most 50.
    pub withdrawals: Vec<Withdrawal>,
}

/// A batch of withdrawals as it is now.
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
pub struct Batch {
    /// The batch's number: the vault executes them in order.
    pub nonce: u64,
    /// 0 outstanding; 1 settled ([`batch_status`]).
    pub status: u8,
    /// Bit `i` is set when signer `i`'s signature is gathered.
    pub gathered: u8,
    /// Two are: the batch's call can be sent to the vault.
    pub ready: bool,
    /// How many payments it makes.
    pub count: u32,
    /// Their sum, in units.
    pub total: u64,
    /// The Ethereum block whose proof settled it; empty before.
    pub block: String,
}

/// One payment of a batch, as Ethereum will see it. Whose it is, is its
/// owner's to know: it is not said.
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
pub struct Payment {
    /// The Ethereum address paid (40 hex digits, no `0x`).
    pub address: String,
    /// In units.
    pub amount: u64,
}

/// What a batch pays and how it is signed.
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
pub struct BatchDetail {
    /// The batch's number: the vault's nonce it is signed for.
    pub nonce: u64,
    /// Its payments, in the order the vault makes them.
    pub payments: Vec<Payment>,
    /// What the three signers sign (64 hex digits).
    pub digest: String,
    /// For each of the three signers: its provider has published its
    /// signature, so it can be gathered. THE SIGNING APP'S, AS OF WHEN
    /// THE BATCH WAS READ: the bridge is not told when one is published.
    pub published: Vec<bool>,
    /// The call to the vault that executes the batch (hex, no `0x`), once
    /// two signatures are gathered; empty before.
    pub call: String,
}

/// An execution header the Ethereum relay holds.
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
pub struct Header {
    /// The block's number.
    pub number: u64,
    /// The block's hash (64 hex digits).
    pub hash: String,
}

/// The Ethereum relay, as the relay's own app says it.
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
    /// The relay's app is told each change as the relay makes it. False:
    /// this is as of when the relay's app last read it.
    pub current: bool,
    /// Which Ethereum network: its genesis validators root (64 hex
    /// digits).
    pub network: String,
    /// The slot of the finalized beacon block.
    pub slot: u64,
    /// That block's root (64 hex digits).
    pub root: String,
    /// That slot's time (seconds since 1970).
    pub time: u64,
    /// The sync-committee period the relay is in.
    pub period: u64,
    /// How many execution headers the relay holds.
    pub kept: u32,
    /// The most execution headers it holds.
    pub capacity: u32,
    /// From this time on (seconds since 1970) the relay is stale, until
    /// finality moves on: no proof counts.
    pub stale_at: u64,
    /// From this time on no finality update is taken.
    pub expires_at: u64,
    /// The relay is stopped: no proof counts until it runs again.
    pub paused: bool,
    /// Why it is stopped (empty while it runs).
    pub reason: String,
    /// The execution headers the relay took last, the newest taken first:
    /// a deposit's or a batch's proof names one of the blocks the relay
    /// holds.
    pub headers: Vec<Header>,
}

/// A transaction for the user's own Ethereum wallet to send. The plugin
/// says what it is; it sends nothing to Ethereum.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct EthCall {
    /// The Ethereum network it is for.
    pub chain_id: u64,
    /// The contract called: the vault (40 hex digits, no `0x`).
    pub to: String,
    /// The ETH sent with it, in wei, as digits.
    pub value_wei: String,
    /// The call's data.
    pub data: Vec<u8>,
    /// What it does, in words for a person.
    pub text: String,
}

pub mod live {
    /// The schema the plugin publishes: what queries are prepared against.
    /// (Kept the plugin's own by a test of the plugin's crate.)
    pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");
    /// The most deposits one `credited` asks about.
    pub const MAX_IDS: usize = 32;
}

interface! {
    pub trait Api = "eth" {
        /// Sent once by the host when the plugin starts.
        fn login(user: String, service: String, chain: String);

        /// What the app says of itself on the landing page.
        fn card() -> psibase_client_plugin::card::Card;

        // Every method below is for THIS APP'S OWN VIEW (a page or a
        // terminal view of `eth`, with no other app in the chain of
        // calls): another app that calls is refused, so none learns what
        // is the account's own or acts for it.

        /// Opens a live query: `query` is a request a view prepared
        /// against the plugin's schema ([`live::SCHEMA`]). Answered at
        /// once, and again whenever what it selects changed.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// Asks the bridge to pay `amount` units to the Ethereum
        /// `address`. The amount and the fee are taken out of what the
        /// bridge holds for the user; what is missing there is put in
        /// from the user's own balance by the wallet's plugin, in the same
        /// transaction (the wallet may ask the user first). The request
        /// shows among the user's withdrawals at once, as `pending`.
        /// Answers the transaction's id.
        fn withdraw(address: String, amount: u64) -> String;

        /// Cancels the user's own withdrawal that still waits for a batch:
        /// what was locked for it is held for the user again. Shows at
        /// once, as `pending`. Answers the transaction's id.
        fn cancel(request: u64) -> String;

        /// Makes a batch of the queued withdrawals (anybody may, once
        /// enough wait or the oldest waited five minutes). Answers the
        /// transaction's id.
        fn make_batch() -> String;

        /// Gathers signer `signer`'s (0, 1 or 2) published signature of
        /// batch `batch` into the bridge (anybody may). Answers the
        /// transaction's id.
        fn gather(batch: u64, signer: u8) -> String;

        /// Publishes proof steps: `steps` is one step, a list of steps or
        /// a proof source's answer, as JSON (a fact and its witness
        /// each). Each step is one transaction of the bridge's own action
        /// with its evidence, sent after the one before was applied.
        /// Answers the transactions' ids, in order.
        fn prove(steps: String) -> Vec<String>;

        /// The deposit of `amount` units into the vault for the signed-in
        /// account, as a call for the user's Ethereum wallet. Answered
        /// from what the plugin holds; refused while it holds nothing of
        /// the bridge yet.
        fn deposit_call(amount: u64) -> EthCall;

        /// The call that executes batch `nonce` on the vault, once two
        /// signatures are gathered. Answered from what the plugin holds
        /// of that batch (a view shows the batch first); refused while it
        /// holds nothing of it.
        fn batch_call(nonce: u64) -> EthCall;

        /// The call that collects what batches allocated to `recipient`
        /// and the vault could not pay out at once.
        fn claim_call(recipient: String) -> EthCall;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_exact_integers_of_ten_gwei() {
        assert_eq!(units("0.1"), Ok(10_000_000));
        assert_eq!(units(" 1 ETH "), Ok(100_000_000));
        assert_eq!(units("0.00000001"), Ok(1));
        assert_eq!(units("184467440737.09551615"), Ok(u64::MAX));
        for bad in [
            "",
            ".",
            "1.",
            ".5",
            "-1",
            "1e3",
            "0x10",
            "1,5",
            "0",
            "0.0",
            "0.000000001",
            "184467440737.09551616",
            "99999999999999999999999",
        ] {
            assert!(units(bad).is_err(), "{bad}");
        }
        assert_eq!(eth(1), "0.00000001 ETH");
        assert_eq!(eth(150_000_000), "1.50000000 ETH");
        assert_eq!(units(&eth(123_456_789)), Ok(123_456_789));
    }
}
