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
//! THE BRIDGE'S COINS are ETH and every ERC20 coin the vault registered
//! ([`Coin`]). Each is a token of this network's, and WHAT A COIN IS CALLED
//! IS THE TOKEN SERVICE'S WORD (`name`, `label`), asked of the wallet's
//! app: never what the coin's contract calls itself, which is a stranger's
//! word and is marked as one (`said`). An amount is a whole number of the
//! coin's units, and a unit is `10^-places` of a coin: a view writes it
//! with the coin's own `places` ([`coin_text`]; a unit of ETH is 10 gwei,
//! eight places).
//!
//! WHAT THE USER DOES is a typed intent of this interface: a coin is its
//! token's number, an amount its units, a request and a batch are their
//! numbers. Each answers the id of the transaction that was applied; what
//! it changed reaches the views through their live queries.
//!
//! WHAT THE BRIDGE NEEDS ON ETHEREUM is said, not done: `deposit_call`,
//! `approve_call`, `register_call`, `batch_call` and `claim_call` answer an
//! [`EthCall`], which the user's own Ethereum wallet sends.
//!
//! THE ACCOUNT'S OWN ETHEREUM WALLET (`wallet`, `servers` and the
//! `wallet_` and `servers_` intents) is the app's own too: addresses whose
//! keys are in the user's vault on the device, what they hold as an
//! Ethereum node says it, and sending. The plugin holds no key: it asks
//! the vault for a public key and for a signature, each inside a call the
//! app's page began. It reaches an Ethereum node only through the host's
//! `outside` call, only inside such a call, and only a node the person
//! allowed. An amount there is a whole number of the coin's smallest part
//! in 32 BYTES, THE BIG END FIRST (Ethereum's amounts are 256 bits; a
//! 64-bit number does not hold them): never a decimal, which a view makes.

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

/// The vault's state, as the wallet says it (`Wallet.vault`).
pub mod vault {
    /// The account has no vault on this device.
    pub const NONE: u8 = 0;
    /// It has one, and it is locked: the passkey opens it, in the client's
    /// own screen.
    pub const LOCKED: u8 = 1;
    /// Its keys can be used now.
    pub const READY: u8 = 2;
    /// The vault could not be asked.
    pub const UNAVAILABLE: u8 = 3;
    /// No view has asked since the plugin started (`wallet_open` asks).
    pub const NOT_ASKED: u8 = 4;
    /// This client has no vault at all: a terminal.
    pub const NOT_HERE: u8 = 5;
}

/// A send's `state`.
pub mod send_state {
    /// Handed to an Ethereum node, and not seen in a block yet.
    pub const SENT: u8 = 0;
    /// In a block, and it did what it said.
    pub const IN_BLOCK: u8 = 1;
    /// In a block, and it failed there: nothing moved, the fee was paid.
    pub const FAILED: u8 = 2;
}

/// How far a deposit the person brings over themselves has come
/// (`OwnDeposit::state`). Each changes only by a read the person caused:
/// nothing looks because time passed.
pub mod move_state {
    /// Sent to Ethereum, and not seen in a block yet.
    pub const SENT: u8 = 0;
    /// In a block that Ethereum has not made final yet.
    pub const IN_BLOCK: u8 = 1;
    /// Final on Ethereum: its proof can be made.
    pub const FINAL: u8 = 2;
    /// Its proof is made and checked on this device, and waits for the
    /// press that publishes it.
    pub const READY: u8 = 3;
    /// The bridge has credited it.
    pub const CREDITED: u8 = 4;
    /// Nothing to bring over: the transaction failed in its block, or it
    /// is no deposit into the bridge's vault.
    pub const NOTHING: u8 = 5;
}

/// The name, in the vault, of the wallet this app has by itself: a phrase
/// the vault derives for the app. A phrase the person brought in has a
/// name that begins `imported/`.
pub const WALLET_SEED: &str = "ethereum";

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

/// The most decimal places an amount of a coin has here (the vault's own
/// rule: a coin of more is counted in units of eight).
pub const MAX_PLACES: u8 = 8;

/// Units of a coin as a person reads them: the whole coins, a point, and
/// exactly `places` digits (`2.500000` for 2,500,000 units of a coin of
/// six places); of a coin of no places, the number alone. What a coin is
/// called is not part of it. (`places` beyond eight are taken as eight:
/// no coin of the bridge's has more.)
pub fn coin_text(units: u64, places: u8) -> String {
    let places = places.min(MAX_PLACES) as usize;
    if places == 0 {
        return units.to_string();
    }
    let one = 10u64.pow(places as u32);
    format!("{}.{:0places$}", units / one, units % one)
}

/// A decimal a person typed of a coin of `places`, in units: at most that
/// many digits after the point, more than nothing, within what a token can
/// hold. Otherwise why not, in words.
pub fn coin_units(text: &str, places: u8) -> Result<u64, String> {
    let places = places.min(MAX_PLACES) as usize;
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || !plain(whole)
        || !plain(fraction)
        || (text.contains('.') && fraction.is_empty())
    {
        return Err("an amount is a number, like 0.1".to_string());
    }
    if fraction.len() > places {
        return Err(match places {
            0 => "an amount of this coin is a whole number".to_string(),
            1 => "an amount of this coin has at most one decimal place".to_string(),
            places => format!("an amount of this coin has at most {places} decimal places"),
        });
    }
    let too_much = || "that is more than the coin's token can hold".to_string();
    let whole: u64 = whole.parse().map_err(|_| too_much())?;
    let fraction: u64 = match places {
        0 => 0,
        _ => format!("{fraction:0<places$}")
            .parse()
            .map_err(|_| too_much())?,
    };
    let units = whole
        .checked_mul(10u64.pow(places as u32))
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

/// One of the bridge's coins: ETH, or an ERC20 coin the vault registered.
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
pub struct Coin {
    /// The coin's token on this network: what is held, sent and withdrawn
    /// here, and what an intent names the coin by.
    pub token: u32,
    /// THE TOKEN'S NAME AS THE TOKEN SERVICE SAYS IT (`eth`, `usdt`),
    /// asked of the wallet's app for every coin in one request. Null: the
    /// token has no name yet (anyone may bring a coin over, and only the
    /// bridge's account names its token), or the wallet's app has not said
    /// (nobody is signed in). NEVER what the coin's contract calls itself.
    pub name: Option<String>,
    /// What the coin is called here, for a view to show as it is: the
    /// wallet's app's word for the token (`eth`, `eth.usdt`), and
    /// `eth.#7`, by the token's number, until the token is named.
    pub label: String,
    /// The coin's contract on Ethereum: its 20 bytes. WHAT THE COIN IS,
    /// whatever it is called. Empty for ETH, which has none.
    pub contract: Vec<u8>,
    /// How many decimal places the contract said an amount of it has, as
    /// the vault read it when the coin was registered (ETH: 18).
    pub decimals: u8,
    /// How many decimal places an amount of its token has HERE (at most
    /// 8): a unit is 10^-places of a coin. What a view writes an amount of
    /// this coin with.
    pub places: u8,
    /// The units of it in the vault.
    pub reserve: u64,
    /// Of them, locked for withdrawals asked for and not yet paid.
    pub locked: u64,
    /// What the bridge charges for one withdrawal of this coin, in its own
    /// units, taken with the amount: the bridge's withdrawal fee for ETH,
    /// nothing for another coin. (What `withdraw` adds to the amount.)
    pub withdrawal_fee: u64,
    /// WHAT THE CONTRACT SAYS its symbol is (`symbol()`): A STRANGER'S
    /// WORD, never the coin's name, to be shown in quotes as the
    /// contract's own claim beside its address (any contract may say
    /// "USDT"). As the account's own wallet here read it when the person
    /// put the coin on their list; null: the plugin holds none, or the
    /// contract said none. Always null for ETH.
    pub said: Option<String>,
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
    /// ETH's token: one unit is 10 gwei. The coin the withdrawal fee is
    /// charged in.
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
    /// A FEE THAT WAS ANNOUNCED: the share of a deposit kept as its fee
    /// when the deposit is proven at `next_fee_at` or later. None
    /// announced: the share above.
    pub next_fee_bps: u32,
    /// The share of the announced fee paid to whoever published the
    /// deposit's proof. None announced: the share above.
    pub next_publisher_bps: u32,
    /// From when the announced fee applies, by this chain's time (seconds
    /// since 1970); 0: no fee is announced. It stays as it is until the
    /// first deposit proven from that time on, which makes it the fee.
    pub next_fee_at: u64,
    /// What a withdrawal of ETH costs, in units of ETH. A withdrawal of
    /// another coin costs nothing here.
    pub withdrawal_fee: u64,
    /// How many queued withdrawals make a batch at once (fewer wait five
    /// minutes).
    pub batch_size: u32,
    /// The account the bridge's fees are held for.
    pub treasury: String,
    /// The vault's three signers, two of whom must sign a batch.
    pub signers: Vec<Signer>,
    /// The units of ETH in the vault (each coin's: `coins`).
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
    /// The coin deposited.
    pub coin: Coin,
    /// What was deposited, in the coin's units.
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
    /// The coin it pays.
    pub coin: Coin,
    /// The Ethereum address it pays (40 hex digits, no `0x`).
    pub address: String,
    /// What is paid, in the coin's units.
    pub amount: u64,
    /// What it costs, in the coin's units: the bridge's fee for ETH, and
    /// nothing for another coin.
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

/// What the bridge holds for the account of one coin.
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
pub struct Held {
    /// The coin.
    pub coin: Coin,
    /// In the coin's units: what a withdrawal of the coin is taken from,
    /// and the account's to take into its own balance.
    pub amount: u64,
}

/// What the vault keeps for an address: a payment of a batch that could
/// not be delivered when the batch was executed (its recipient refused
/// it). It stays in the vault until anybody sends the vault's `claimFor`
/// for that coin and that address (`claim_call`).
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
pub struct Kept {
    /// The coin kept.
    pub coin: Coin,
    /// The Ethereum address it is kept for: its 20 bytes.
    pub address: Vec<u8>,
    /// How much, in the coin's units.
    pub amount: u64,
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
    /// What the bridge holds for the account of each of the bridge's
    /// coins (the first 50, by their tokens: ETH is first), nothing held
    /// included.
    pub held: Vec<Held>,
    /// Its credited deposits, the newest (the vault's highest number)
    /// first: at most 50.
    pub deposits: Vec<Deposit>,
    /// Its withdrawals, whatever became of them, the newest first: at
    /// most 50.
    pub withdrawals: Vec<Withdrawal>,
    /// WHAT THE VAULT KEEPS for the addresses the account's paid
    /// withdrawals went to, AS AN ETHEREUM NODE SAID when the account's
    /// wallet here last read (`wallet_read`; `wallet.asOf` says when):
    /// the node's word, which nothing here proves, and nothing is read
    /// because time passed. Empty: nothing is kept for them, or no node
    /// has been asked since the plugin started.
    pub kept: Vec<Kept>,
}

/// What a batch pays of one coin.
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
pub struct Sum {
    /// The coin.
    pub coin: Coin,
    /// How many of the batch's payments are of it.
    pub count: u32,
    /// Their sum, in the coin's units.
    pub total: u64,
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
    /// How many payments it makes, of every coin.
    pub count: u32,
    /// What it pays coin by coin, by the coins' tokens (ETH is first).
    pub sums: Vec<Sum>,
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
    /// The coin paid.
    pub coin: Coin,
    /// The Ethereum address paid (40 hex digits, no `0x`).
    pub address: String,
    /// In the coin's units.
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
    /// The contract called (40 hex digits, no `0x`): the vault, or, for
    /// `approve_call`, the coin's own contract.
    pub to: String,
    /// The ETH sent with it, in wei, as digits.
    pub value_wei: String,
    /// The call's data.
    pub data: Vec<u8>,
    /// What it does, in words for a person.
    pub text: String,
}

/// What one of the wallet's addresses holds of one coin.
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
pub struct WalletHeld {
    /// The coin: its contract (40 hex digits, no `0x`); empty for ETH.
    pub contract: String,
    /// How much, in the coin's smallest part: 32 bytes, the big end first.
    pub amount: Vec<u8>,
}

/// One address of the wallet.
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
pub struct WalletAddress {
    /// Its place in the wallet: the n of the path m/44'/60'/0'/0/n.
    pub index: u32,
    /// The address (40 hex digits, no `0x`).
    pub address: String,
    /// How many transactions it has sent, as the last read said; null: not
    /// read since the plugin started.
    pub nonce: Option<u64>,
    /// What it holds of each coin, as the last read said: ETH, and each
    /// coin on the list whose contract answered. A coin that is not here
    /// was not read, or its contract did not answer.
    pub held: Vec<WalletHeld>,
}

/// A coin the wallet shows: ETH, or an ERC20 the person added by its
/// contract.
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
pub struct WalletCoin {
    /// Its contract on Ethereum (40 hex digits, no `0x`): what it IS.
    /// Empty for ETH.
    pub contract: String,
    /// WHAT THE CONTRACT SAYS its symbol is (`symbol()`), read once when
    /// the coin was added. A STRANGER'S WORD, to be shown in quotes beside
    /// the contract's address: any contract may say "USDT". Empty: it said
    /// none. For ETH: `ETH`, which is this app's word.
    pub symbol: String,
    /// What the contract says its name is (`name()`): a stranger's word,
    /// as `symbol`. For ETH: `Ether`.
    pub name: String,
    /// How many decimal places the contract says an amount has
    /// (`decimals()`); null: it answered none, and an amount of it is
    /// shown as the whole number it is. For ETH: 18.
    pub decimals: Option<u8>,
}

/// Something the wallet sent.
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
pub struct WalletSend {
    /// The transaction's hash (64 hex digits).
    pub hash: String,
    /// The address it was sent from (40 hex digits, no `0x`).
    pub from: String,
    /// The coin sent: its contract; empty for ETH.
    pub coin: String,
    /// Who it was sent to (40 hex digits, no `0x`).
    pub to: String,
    /// How much, in the coin's smallest part: 32 bytes, the big end first.
    pub amount: Vec<u8>,
    /// The sending address's number of the transaction.
    pub nonce: u64,
    /// The most gas it may use.
    pub gas: u64,
    /// The most it pays a gas, in wei.
    pub max_fee: u64,
    /// Of that, the most that is the block maker's tip, in wei a gas.
    pub tip: u64,
    /// When it was sent (milliseconds since 1970, by this device).
    pub sent: u64,
    /// 0 sent, and not seen in a block yet; 1 in a block; 2 failed in its
    /// block ([`send_state`]). It changes only when a read asks an
    /// Ethereum node for its receipt.
    pub state: u8,
    /// The block it is in; 0 while `state` is 0.
    pub block: u64,
}

/// The account's own Ethereum wallet on this device.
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
pub struct Wallet {
    /// The Ethereum network it is on: the one the bridge is bound to.
    pub chain_id: u64,
    /// The vault that holds its keys: 0 the account has none on this
    /// device; 1 locked; 2 ready; 3 it could not be asked; 4 no view has
    /// asked yet (`wallet_open` asks); 5 this client has no vault at all,
    /// as a terminal ([`vault`]). As the vault said WHEN A VIEW LAST ASKED:
    /// nothing tells the plugin that a vault was locked since.
    pub vault: u8,
    /// That state in words for a person, where there is something to say;
    /// empty for 2 and 4.
    pub vault_said: String,
    /// The wallets in the vault, as it listed them when it was last ready:
    /// `ethereum` (the app's own phrase) and each phrase the person
    /// brought in on the vault's page (`imported/...`).
    pub wallets: Vec<String>,
    /// The wallet that is shown: one of `wallets`.
    pub shown: String,
    /// Its addresses, from the first (m/44'/60'/0'/0/0): kept on the
    /// device once the vault gave them, so they show while it is locked.
    /// Empty until then.
    pub addresses: Vec<WalletAddress>,
    /// The coins shown: ETH first, then each ERC20 the person added on
    /// this network, in the order added.
    pub coins: Vec<WalletCoin>,
    /// What the wallet sent on this network, the newest first: at most 50.
    pub sends: Vec<WalletSend>,
    /// An Ethereum node is being asked now (`wallet_read`).
    pub reading: bool,
    /// When what the addresses hold was last read (milliseconds since
    /// 1970, by this device); 0: not since the plugin started. NOTHING IS
    /// READ BECAUSE TIME PASSED: it is as of then until a view asks again.
    pub as_of: u64,
    /// The Ethereum node that answered that read: its address as
    /// `servers` lists it.
    pub server: String,
    /// What the last read has to say, in words for a person: why nothing
    /// was read, or which node did not answer and which was used instead.
    /// Empty: nothing.
    pub said: String,
}

/// An Ethereum node the wallet may ask.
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
pub struct Server {
    /// Where it is: its host (with a port, if any) and its path where that
    /// is more than `/`. Always `https`. What `servers_pick` takes.
    pub address: String,
    /// Its host alone (with a port, if any): the name the client's list of
    /// hosts this app may reach has it under, and so what the person is
    /// asked to allow.
    pub host: String,
    /// It is the person's own (`servers_own`), not one the app names.
    pub own: bool,
    /// It is the one asked first.
    pub picked: bool,
    /// Whether the person has allowed this app to reach it, AS THE CLIENT
    /// LAST SAID when it was asked: false is the client's refusal (it is
    /// not on the person's list), which is not the node failing. Null: not
    /// asked since the plugin started.
    pub allowed: Option<bool>,
    /// Whether it answered when it was last asked; null: not asked since
    /// the plugin started, or not allowed.
    pub answering: Option<bool>,
    /// Why it is not allowed or not answering, in words for a person;
    /// empty otherwise.
    pub said: String,
    /// When it last answered (milliseconds since 1970, by this device); 0:
    /// not since the plugin started.
    pub answered: u64,
}

/// Where the wallet reads Ethereum, and the person's choices about it.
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
pub struct Servers {
    /// The Ethereum network: the one the bridge is bound to.
    pub chain_id: u64,
    /// The nodes for it: the ones the app names (none for a network it
    /// names none for), then the person's own if they gave one.
    pub servers: Vec<Server>,
    /// The person's own node, as `servers` lists it; empty: none.
    pub own: String,
    /// When the node asked first does not answer, the next one is asked
    /// in the same read.
    pub next: bool,
}

/// What a contract says of itself: see [`WalletCoin`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TokenSaid {
    /// The contract asked (40 hex digits, no `0x`).
    pub contract: String,
    /// What it says its symbol is: a stranger's word. Empty: none.
    pub symbol: String,
    /// What it says its name is: a stranger's word. Empty: none.
    pub name: String,
    /// How many decimal places it says an amount has; null: none.
    pub decimals: Option<u8>,
}

/// What a send would cost now, and the transaction it would be.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// The address sending (40 hex digits, no `0x`).
    pub from: String,
    /// The coin: its contract; empty for ETH.
    pub coin: String,
    /// Who it is sent to (40 hex digits, no `0x`).
    pub to: String,
    /// How much, in the coin's smallest part: 32 bytes, the big end first.
    pub amount: Vec<u8>,
    /// The sending address's number of the transaction.
    pub nonce: u64,
    /// The gas the node estimates it uses.
    pub estimate: u64,
    /// The most gas it may use: the estimate and a fifth more.
    pub gas: u64,
    /// The next block's base fee as the node says it, in wei a gas.
    pub base_fee: u64,
    /// The tip the node suggests, in wei a gas.
    pub tip: u64,
    /// The most it pays a gas: twice that base fee, and the tip.
    pub max_fee: u64,
    /// What Ethereum's fee is likely to be, in wei (the estimate at the
    /// base fee and the tip): 32 bytes, the big end first.
    pub fee: Vec<u8>,
    /// The most Ethereum's fee can be, in wei (`gas` at `max_fee`): 32
    /// bytes, the big end first.
    pub fee_most: Vec<u8>,
    /// The Ethereum node that said it, as `servers` lists it.
    pub server: String,
}

/// A deposit the person brings over THEMSELVES: one they sent from this
/// wallet, or any deposit into the bridge's vault they named by its
/// Ethereum transaction's hash.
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
pub struct OwnDeposit {
    /// The deposit's Ethereum transaction: its hash (64 hex digits).
    pub hash: String,
    /// This wallet sent it (`movein_send`). False: the person named it by
    /// its hash (`deposit_add`).
    pub started: bool,
    /// The coin's token here; 0: not known yet (a deposit named by its
    /// hash, before its receipt was read).
    pub token: u32,
    /// How much, in the coin's units here; 0: not known yet.
    pub units: u64,
    /// The account it is for, as the deposit itself says; empty: not
    /// known yet. THE BRIDGE CREDITS THAT ACCOUNT, whoever brings it over.
    pub account: String,
    /// When it was sent, or named (milliseconds since 1970, by this
    /// device).
    pub added: u64,
    /// One of [`move_state`].
    pub state: u8,
    /// The Ethereum block it is in; 0 while it is in none.
    pub block: u64,
    /// With the proof ready: how many proof steps the press publishes.
    /// 0 otherwise.
    pub steps: u32,
    /// With the proof ready: in how many transactions of this network
    /// the press publishes them. 0 otherwise.
    pub transactions: u32,
    /// With the proof ready: how many Ethereum blocks the relay is still
    /// short of the deposit's AFTER those steps (it is too far back for
    /// one press: press again then). 0: the steps end with the deposit.
    pub short: u64,
    /// What there is to say of it, in words for a person: when to come
    /// back, what the press sends, why there is nothing to bring over.
    pub said: String,
    /// It is being brought over now (`deposit_bring` is under way).
    pub bringing: bool,
}

/// The deposits the person brings over themselves, on the network the
/// bridge is bound to.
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
pub struct OwnDeposits {
    /// The Ethereum network: the one the bridge is bound to.
    pub chain_id: u64,
    /// WHERE THIS LIST IS KEPT, in words for a person: on this device,
    /// and on no other.
    pub kept: String,
    /// The newest first: at most 20.
    pub deposits: Vec<OwnDeposit>,
    /// Ethereum is being asked about them now (`deposit_read`).
    pub reading: bool,
    /// What the last read has to say that is of no one deposit (no node
    /// answered, a node is not allowed); empty: nothing.
    pub said: String,
}

/// One Ethereum transaction of a move in, as the review lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MoveInTx {
    /// What it does, in words for a person.
    pub text: String,
    /// The contract it calls (40 hex digits, no `0x`): the vault, or the
    /// coin's own.
    pub to: String,
    /// The sending address's number of it.
    pub nonce: u64,
    /// The most gas it may use.
    pub gas: u64,
    /// The most Ethereum's fee for it can be, in wei (`gas` at the most
    /// it pays a gas): 32 bytes, the big end first.
    pub fee_most: Vec<u8>,
}

/// THE REVIEW OF A MOVE IN: every Ethereum transaction the one press
/// sends, what Ethereum's fees can come to, and the bridge's own fee.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct MoveIn {
    /// The address sending (40 hex digits, no `0x`).
    pub from: String,
    /// The coin's token here.
    pub token: u32,
    /// How much, in the coin's units here.
    pub units: u64,
    /// The same on Ethereum, in the coin's smallest part: 32 bytes, the
    /// big end first.
    pub amount: Vec<u8>,
    /// The transactions, in the order they are sent: for a coin, its
    /// allowance set to nothing where an unspent one of another amount is
    /// there, then the allowance, then the deposit; for ETH the deposit
    /// alone.
    pub txs: Vec<MoveInTx>,
    /// The most Ethereum's fees for all of them can be, in wei: 32 bytes,
    /// the big end first.
    pub fee_most: Vec<u8>,
    /// The most each pays a gas, in wei.
    pub max_fee: u64,
    /// The bridge's fee when the deposit is credited, in the coin's units,
    /// at the fee as it is now.
    pub bridge_fee: u64,
    /// Of that fee, what is paid to whoever brings the deposit over: the
    /// person themselves, if they do.
    pub publisher_part: u64,
    /// What the account is credited, in the coin's units, at the fee as
    /// it is now.
    pub credited: u64,
    /// ANOTHER FEE IS ANNOUNCED, AND THIS DEPOSIT WOULD BE CREDITED
    /// ANOTHER AMOUNT UNDER IT: from when it applies, by this chain's time
    /// (seconds since 1970). A deposit is credited at the fee of the
    /// moment its proof is brought over, which is some time after it is
    /// sent. 0: no fee is announced, or what is credited is the same.
    pub next_fee_at: u64,
    /// What the account is credited if the deposit is brought over at
    /// that time or later, in the coin's units. Where `next_fee_at` is 0:
    /// as `credited`.
    pub next_credited: u64,
    /// The Ethereum node that said it, as `servers` lists it.
    pub server: String,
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

        /// Asks the bridge to pay `amount` units of the coin `token` to
        /// the Ethereum `address`. The amount (and, for ETH, the fee) is
        /// taken out of what the bridge holds for the user of that coin;
        /// what is missing there is put in from the user's own balance
        /// by the wallet's plugin, in the same transaction (the wallet
        /// may ask the user first). The request shows among the user's
        /// withdrawals at once, as `pending`, with its coin. Refused
        /// where the plugin holds no coin of that token. Answers the
        /// transaction's id.
        fn withdraw(token: u32, address: String, amount: u64) -> String;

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
        /// with its evidence, sent after the one before was applied: an
        /// Ethereum finality update or a block header (`relay`), a
        /// deposit of any coin (`deposit`), a batch's execution
        /// (`complete`, the step names its `batch`), and THE VAULT'S
        /// REGISTRATION OF A COIN (`register`, which makes the coin's
        /// token: a step whose fact is the vault's `Registered` event, by
        /// the vault the plugin holds; the same event of any other
        /// contract is refused here, before anything is sent). Answers
        /// the transactions' ids, in order.
        fn prove(steps: String) -> Vec<String>;

        /// The deposit of `amount` units of the coin `token` into the
        /// vault for the signed-in account, as a call for the user's
        /// Ethereum wallet: for ETH the vault's `deposit` with the ETH
        /// itself; for another coin the vault's `depositToken`, which
        /// takes the coins the vault was allowed first (`approve_call`).
        /// Answered from what the plugin holds; refused while it holds
        /// nothing of the bridge or of that coin yet.
        fn deposit_call(token: u32, amount: u64) -> EthCall;

        /// BEFORE A COIN IS DEPOSITED: the coin's own `approve`, which
        /// lets the VAULT (and nobody else) take `amount` units of the
        /// coin `token` from whoever sends it, as a call to the coin's
        /// contract for the user's Ethereum wallet. Refused for ETH,
        /// which needs none. Answered from what the plugin holds.
        fn approve_call(token: u32, amount: u64) -> EthCall;

        /// BRINGING A COIN OVER: the vault's `register` for the ERC20
        /// contract at `contract` (40 hex digits, with or without `0x`),
        /// as a call for the user's Ethereum wallet. Anybody may send
        /// it; the vault reads the coin's decimals and supply itself.
        /// The coin has a token here once that registration is proven
        /// (`prove`). Refused for what is no address, for the vault's
        /// own, and for a coin the plugin already holds.
        fn register_call(contract: String) -> EthCall;

        /// The call that executes batch `nonce` on the vault, once two
        /// signatures are gathered. Answered from what the plugin holds
        /// of that batch (a view shows the batch first); refused while it
        /// holds nothing of it.
        fn batch_call(nonce: u64) -> EthCall;

        /// The call that sends on what the vault keeps of the coin
        /// `token` for `recipient`: a payment it could not deliver when
        /// its batch was executed. Anybody may send it; it pays the
        /// recipient and nobody else. Answered from what the plugin
        /// holds; refused where it holds no coin of that token.
        fn claim_call(token: u32, recipient: String) -> EthCall;

        // THE ACCOUNT'S OWN ETHEREUM WALLET. Of the intents below, SIX
        // reach outside the plugin, each only while the call a view made
        // is open: `wallet_open` and `wallet_ticket` ask the vault;
        // `wallet_read`, `wallet_quote` and `wallet_token` ask an Ethereum
        // node; `wallet_send` asks the vault and then a node. The others
        // change what is kept on the device and ask nobody. What each
        // changed shows through the live queries (`wallet`, `servers`).

        /// ASKS THE VAULT, and says its state in `wallet.vault`. Where it
        /// is ready: lists its wallets; shows the wallet `seed` (empty:
        /// the one shown before, at first `ethereum`); takes from it the
        /// public key of each address the wallet does not hold yet (the
        /// first, and `more` beyond those held; at most 20 in all) and
        /// KEEPS THE ADDRESSES on the device. A vault that is locked,
        /// absent or (a terminal) not there is not a failure: the state
        /// says it, and the addresses kept before still show.
        fn wallet_open(seed: String, more: u32);

        /// READS ETHEREUM ONCE, from the node picked (and, where the
        /// person left that on, from the next one when it does not
        /// answer): the network's id, what each address of the shown
        /// wallet holds of ETH and of each coin on the list, its count of
        /// transactions, and the receipt of each send not yet seen in a
        /// block. `wallet.reading` is true meanwhile; then `wallet.asOf`
        /// says when, or `wallet.said` why not. A view calls it when a
        /// person opens the wallet, comes back to it, or asks: NOTHING
        /// CALLS IT BECAUSE TIME PASSED. Answers once the read is over
        /// (at once, if one is under way).
        fn wallet_read();

        /// WHAT A SEND WOULD COST NOW, with nothing signed and nothing
        /// sent: `amount` (32 bytes, the big end first, in the coin's
        /// smallest part) of `coin` (its contract; empty for ETH) from
        /// the wallet's address `from` to `to`. The node is asked for the
        /// address's next number, the gas (its estimate; a fifth is added
        /// as the limit), the base fee and a tip. Refused, in words: what
        /// is not an address, a coin that is not on the list, more than
        /// the address holds (or no ETH for the fee), and what the node
        /// says would fail. The quote is kept for `wallet_send`.
        fn wallet_quote(from: String, coin: String, to: String, amount: Vec<u8>) -> Quote;

        /// SENDS EXACTLY WHAT WAS LAST QUOTED for these four (refused if
        /// that was something else: quote first): the vault signs the
        /// transaction's digest, the plugin finds the signature's `v`,
        /// and the node that quoted is sent it. Shows at once among
        /// `wallet.sends`, as sent; a later read says the block. Answers
        /// the transaction's hash (64 hex digits). A locked vault is the
        /// failure `vault-locked`, with nothing sent.
        fn wallet_send(from: String, coin: String, to: String, amount: Vec<u8>) -> String;

        /// ADD A TOKEN, FIRST STEP: asks the contract at `contract` what
        /// it says of itself (`decimals()`, `symbol()`, `name()`), once,
        /// and answers it for the person to see before they add it.
        /// Refused where nothing there answers as a coin.
        fn wallet_token(contract: String) -> TokenSaid;

        /// ADD A TOKEN, SECOND STEP: puts the contract last asked about
        /// (`wallet_token`) on the list of coins for this network, with
        /// what it said then. Nothing is read. What the wallet holds of
        /// it shows after the next read.
        fn wallet_add_token(contract: String);

        /// Takes a coin off the list for this network. Nothing on
        /// Ethereum changes: what an address holds of it is still there.
        fn wallet_remove_token(contract: String);

        /// A TICKET FOR THE VAULT'S OWN PAGE (`vault.<network>/?account=
        /// <user>&export=<ticket>`, or `&import=`), which asks for the
        /// passkey there. `kind` 1: that page shows the recovery phrase of
        /// the wallet that is shown here. `kind` 2: it takes in a phrase
        /// the person types there, as a new wallet of this app's under
        /// the next free name (`imported/1`, `imported/2`, ...), which the
        /// plugin picks. THE WORDS ARE SHOWN AND TYPED ON THE VAULT'S
        /// PAGE: neither this plugin nor any page of the app ever has
        /// them. A locked vault is the failure `vault-locked`.
        fn wallet_ticket(kind: u8) -> String;

        /// The node asked first from now on: `address` as `servers`
        /// lists it.
        fn servers_pick(address: String);

        /// The person's own node for this network: `https://`, a host by
        /// name (with a port, if any) and a path. Never plain `http`,
        /// never a host by number. Empty: none.
        fn servers_own(address: String);

        /// Whether the next node is asked when the first does not answer.
        fn servers_next(on: bool);

        // A PERSON BRINGS THEIR OWN DEPOSIT OVER, relying on nobody
        // else. Of the intents below, FOUR reach outside the plugin, each
        // only while the call a view made is open: `movein_quote` asks an
        // Ethereum node; `movein_send` asks the vault and then that node;
        // `deposit_add` and `deposit_read` ask an Ethereum node and, where
        // finality has to be proven, a beacon node. `deposit_bring` asks
        // nobody outside: it publishes what was made. What each changed
        // shows through the live queries (`moves`, `beacons`).

        /// THE REVIEW OF A MOVE IN, with nothing signed and nothing sent:
        /// `units` of the coin `token` from the wallet's address `from`
        /// into the bridge's vault, for the signed-in account. The node
        /// is asked for the address's next number, what it holds, the
        /// fees and, for a coin, what the vault is already allowed to
        /// take. Answers every Ethereum transaction the press would
        /// send, their fees and the bridge's. Refused, in words: more
        /// than the address holds, no ETH for the fees, what the node
        /// says would fail. The review is kept for `movein_send`.
        fn movein_quote(from: String, token: u32, units: u64) -> MoveIn;

        /// SENDS EXACTLY WHAT WAS LAST REVIEWED for these three (refused
        /// if that was something else: review first): the vault signs
        /// every transaction of it in one asking, and the node that said
        /// the review is sent each in order. The deposit shows at once
        /// among `moves`, as sent. Answers the deposit's transaction's
        /// hash (64 hex digits). A locked vault is the failure
        /// `vault-locked`, with nothing sent. A second call while one is
        /// under way finds no review and sends nothing.
        fn movein_send(from: String, token: u32, units: u64) -> String;

        /// A DEPOSIT SENT FROM ANY WALLET, by its Ethereum transaction's
        /// hash (64 hex digits, with or without `0x`): put on the list
        /// of `moves` and read at once, as `deposit_read` reads. What is
        /// no deposit into the bridge's vault is said so, and can be
        /// taken off again.
        fn deposit_add(hash: String);

        /// READS ETHEREUM ONCE for every deposit on the list that is not
        /// credited: whether it is in a block, whether Ethereum has made
        /// that block final, and, where it has, MAKES ITS PROOF (the
        /// finality update, the headers back to its block, its receipt
        /// in the block's receipts), every part of it checked on this
        /// device. Nothing is published. `moves.reading` is true
        /// meanwhile. A view calls it when a person opens the list,
        /// comes back to it, or asks: NOTHING CALLS IT BECAUSE TIME
        /// PASSED. Answers once the read is over (at once, if one is
        /// under way).
        fn deposit_read();

        /// BRING IT OVER: publishes the proof made for the deposit
        /// `hash`, in as few transactions of this network as their
        /// bounds allow (the row said how many steps, in how many
        /// transactions). The bridge then credits the account
        /// the deposit names, and pays whoever published (the signed-in
        /// account) the publisher's part of its fee. Refused where no
        /// proof is ready (read first), and while it is already being
        /// brought over: a second press sends nothing. Answers the
        /// transactions' ids.
        fn deposit_bring(hash: String) -> Vec<String>;

        /// Takes a deposit off the list. Nothing on Ethereum or on this
        /// network changes: it can be named by its hash again.
        fn deposit_forget(hash: String);

        /// The beacon node asked first from now on: `address` as
        /// `beacons` lists it.
        fn beacons_pick(address: String);

        /// The person's own beacon node for this network: `https://`, a
        /// host by name and a path, as `servers_own` takes one. Empty:
        /// none.
        fn beacons_own(address: String);

        /// Whether the next beacon node is asked when the first does not
        /// answer.
        fn beacons_next(on: bool);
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

    /// The faults this catches: a coin's amount written or read with
    /// ETH's eight places whatever the coin's own are (2,500,000 units of
    /// a coin of six places would read 0.02500000), and a coin of no
    /// places given a point.
    #[test]
    fn an_amount_of_a_coin_is_written_and_read_with_the_coins_own_places() {
        assert_eq!(coin_text(2_500_000, 6), "2.500000");
        assert_eq!(coin_text(2_500_000, 8), "0.02500000");
        assert_eq!(coin_text(1, 6), "0.000001");
        assert_eq!(coin_text(7, 0), "7");
        assert_eq!(coin_text(120, 1), "12.0");
        assert_eq!(coin_text(u64::MAX, 8), "184467440737.09551615");
        assert_eq!(coin_units("2.5", 6), Ok(2_500_000));
        assert_eq!(coin_units("2.5", 8), Ok(250_000_000));
        assert_eq!(coin_units(" 0.000001 ", 6), Ok(1));
        assert_eq!(coin_units("7", 0), Ok(7));
        assert_eq!(coin_units("18446744073709.551615", 6), Ok(u64::MAX));
        for (bad, places) in [
            ("0.0000001", 6),
            ("7.0", 0),
            ("", 6),
            (".5", 6),
            ("1.", 6),
            ("-1", 6),
            ("0", 6),
            ("0.000000", 6),
            ("18446744073709.551616", 6),
            ("1 ETH", 8),
        ] {
            assert!(coin_units(bad, places).is_err(), "{bad} of {places}");
        }
        for (units, places) in [(1u64, 0u8), (123_456_789, 6), (u64::MAX, 3), (5, 8)] {
            assert_eq!(coin_units(&coin_text(units, places), places), Ok(units));
        }
    }
}
