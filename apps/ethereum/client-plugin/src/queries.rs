//! What the plugin asks the bridge's query service (`eth+1`,
//! ../../query/src/graphql.rs), how it reads the answer, and how it
//! applies the service's word (`BridgeUi`) to what it read: the texts, the
//! answer's shape, the fold, and nothing else. Nothing here asks a host.
//!
//! WHAT IS HELD IS THE WHOLE OF WHAT IS ANSWERED: every coin (ETH and each
//! ERC20 coin the bridge has, with its token), each deposit and withdrawal
//! with its coin, each batch with its payments. What the views show of it
//! is `live.rs`'s to choose. An address and a hash are bytes in the
//! service's events and in the query service's schema (which a JSON answer
//! writes as their hex digits); they are held as their hex digits (lower
//! case, no `0x`), and a block of all zeros (none yet) as the empty text.
//!
//! In a file of its own because the service's tests ask a real query
//! service these very texts on a simulated chain, read its answer with
//! this very code, and apply the events the service really emitted with
//! this very fold (../../service/src/tests.rs names this file): the
//! plugin's own tests play the node, and a field renamed in the query
//! service alone, a number it writes another way, or an event applied
//! otherwise than the service means it would otherwise fail nowhere.
//!
//! THE FOLD ONLY ADDS, REPLACES AND REMOVES. It reads nothing and asks
//! nothing; an event about something that is not held is ignored. That
//! an event is newer than what is held is its caller's to know (the
//! plugin compares blocks; `live.rs`).
use super::BridgeUi;
use psibase::AccountNumber;
use serde::Deserialize;

/// The most deposits, and withdrawals, of one account that are held (the
/// query service's own bound).
pub const MAX_ROWS: usize = 50;
/// The most batches held (the query service's own bound).
pub const MAX_BATCHES: usize = 20;
/// The most coins held: the first of them, by their tokens (the query
/// service's own bound of one `coins`).
pub const MAX_COINS: usize = 50;
/// A batch's `status` when the vault's execution of it is proven.
const SETTLED: u8 = 1;

/// What is everybody's: the bridge (null before it is set up), the coins
/// (the first 50, by their tokens) and the newest batches.
pub const PUBLIC_QUERY: &str = "query { bridge { chainId vault paused feeBps publisherBps nextFeeBps nextPublisherBps nextFeeAt withdrawalFee batchSize treasury signers { index provider address } batch } coins { token contract decimals places reserve locked } batches { nonce status gathered made settled block digest payments { token receiver units } signatures } }";
/// The fields of what is one account's own (`mine(owner: ...)`).
pub const MINE_FIELDS: &str = "{ held deposits { id token amount credited fee bounty publisher block time } withdrawals { id token receiver amount fee created finished status batch } }";
/// The fields of one batch's detail (`batch(nonce: ...)`).
pub const BATCH_FIELDS: &str = "{ batch { nonce status gathered made settled block digest payments { token receiver units } signatures } published call }";

/// The most deposits one read asks about (the query service's own bound
/// of one `credited`).
pub const MAX_CREDITED: usize = 32;
/// The fields of what the relay holds that a proof of finality must
/// agree with (`relay`; the query service asks the relay).
pub const RELAY_FIELDS: &str = "{ network period current next slot root }";

/// The query of what is `owner`'s own. `owner` is an account's name: the
/// caller holds it to letters, digits and `-` before it is written here.
pub fn mine_query(owner: &str) -> String {
    format!("query {{ mine(owner: \"{owner}\") {MINE_FIELDS} }}")
}
/// The query of one batch's detail.
pub fn batch_query(nonce: u64) -> String {
    format!("query {{ batch(nonce: {nonce}) {BATCH_FIELDS} }}")
}
/// THE ONE READ A PERSON'S OWN PROOF IS MADE WITH: whether each of these
/// deposits of the vault's is credited (at most [`MAX_CREDITED`]), and
/// what the relay holds. Asked inside a read the person caused.
pub fn proving_query(ids: &[u64]) -> String {
    let list: Vec<String> = ids.iter().map(u64::to_string).collect();
    format!(
        "query {{ credited(ids: [{}]) relay {RELAY_FIELDS} }}",
        list.join(", ")
    )
}
/// The query of whether each of these deposits of the vault's is credited.
pub fn credited_query(ids: &[u64]) -> String {
    let list: Vec<String> = ids.iter().map(u64::to_string).collect();
    format!("query {{ credited(ids: [{}]) }}", list.join(", "))
}

/// The query of what the bridge holds for `owner` of each of the coins
/// `tokens`, in their order (at most [`MAX_COINS`]). `owner` is an
/// account's name: the caller holds it to letters, digits and `-`.
pub fn held_query(owner: &str, tokens: &[u32]) -> String {
    let list: Vec<String> = tokens.iter().map(u32::to_string).collect();
    format!(
        "query {{ held(owner: \"{owner}\", tokens: [{}]) }}",
        list.join(", ")
    )
}

/// Bytes as they are held: their hex digits, lower case.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
/// A block's hash as it is held: its hex digits, and nothing for the
/// zeros that stand for no block yet.
fn block_hex(bytes: &[u8]) -> String {
    if bytes.iter().all(|byte| *byte == 0) {
        String::new()
    } else {
        hex(bytes)
    }
}
/// Bytes of an answer (an address, a hash, a signature, a call), held as
/// their hex digits. JSON has no bytes: a door writes them as a list of
/// numbers or as their hex digits, and either is read.
#[derive(Deserialize)]
#[serde(untagged)]
enum Bytes {
    Numbers(Vec<u8>),
    Digits(String),
}
impl Bytes {
    fn hex(self) -> String {
        match self {
            Bytes::Numbers(bytes) => hex(&bytes),
            Bytes::Digits(digits) => digits.to_ascii_lowercase(),
        }
    }
}
fn hex_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(Bytes::deserialize(from)?.hex())
}
/// A block's hash of an answer, held as [`block_hex`] holds one: nothing
/// for the zeros that stand for no block yet.
fn block_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let digits = Bytes::deserialize(from)?.hex();
    Ok(if digits.bytes().all(|digit| digit == b'0') {
        String::new()
    } else {
        digits
    })
}
/// The same, where none may be said (null).
fn opt_hex_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<Bytes>::deserialize(from)?.map(Bytes::hex))
}
fn hexes_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    Ok(Vec::<Bytes>::deserialize(from)?
        .into_iter()
        .map(Bytes::hex)
        .collect())
}

/// A 64-bit number of an answer. The text door writes one as a JSON
/// number or as its digits in a string, by who compiled the query: both
/// are read.
fn u64_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Number(u64),
        Digits(String),
    }
    match Said::deserialize(from)? {
        Said::Number(number) => Ok(number),
        Said::Digits(digits) => digits.parse().map_err(serde::de::Error::custom),
    }
}
/// The same, where none may be said (null).
fn opt_u64_said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    struct Said(#[serde(deserialize_with = "u64_said")] u64);
    Ok(Option::<Said>::deserialize(from)?.map(|said| said.0))
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    pub index: u32,
    pub provider: String,
    #[serde(deserialize_with = "hex_said")]
    pub address: String,
}

/// The bridge's terms, and its one outstanding batch.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Bridge {
    #[serde(deserialize_with = "u64_said")]
    pub chain_id: u64,
    #[serde(deserialize_with = "hex_said")]
    pub vault: String,
    pub paused: bool,
    pub fee_bps: u32,
    pub publisher_bps: u32,
    /// A fee that was announced, and from when (0: none is).
    pub next_fee_bps: u32,
    pub next_publisher_bps: u32,
    #[serde(deserialize_with = "u64_said")]
    pub next_fee_at: u64,
    #[serde(deserialize_with = "u64_said")]
    pub withdrawal_fee: u64,
    pub batch_size: u32,
    pub treasury: String,
    pub signers: Vec<Signer>,
    #[serde(deserialize_with = "opt_u64_said")]
    pub batch: Option<u64>,
}

/// A coin: ETH (its contract is all zeros) or an ERC20 coin.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Coin {
    pub token: u32,
    #[serde(deserialize_with = "hex_said")]
    pub contract: String,
    pub decimals: u8,
    pub places: u8,
    #[serde(deserialize_with = "u64_said")]
    pub reserve: u64,
    #[serde(deserialize_with = "u64_said")]
    pub locked: u64,
}
impl Coin {
    /// Whether it is ETH: the coin whose contract is all zeros.
    pub fn is_eth(&self) -> bool {
        self.contract.bytes().all(|digit| digit == b'0')
    }
}

/// One payment of a batch, as Ethereum sees it.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    pub token: u32,
    #[serde(deserialize_with = "hex_said")]
    pub receiver: String,
    #[serde(deserialize_with = "u64_said")]
    pub units: u64,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    #[serde(deserialize_with = "u64_said")]
    pub nonce: u64,
    pub status: u8,
    pub gathered: u8,
    #[serde(deserialize_with = "u64_said")]
    pub made: u64,
    #[serde(deserialize_with = "u64_said")]
    pub settled: u64,
    #[serde(deserialize_with = "block_said")]
    pub block: String,
    #[serde(deserialize_with = "hex_said")]
    pub digest: String,
    pub payments: Vec<Payment>,
    /// Once two are gathered: the two the vault is called with.
    #[serde(deserialize_with = "hexes_said")]
    pub signatures: Vec<String>,
}
impl Batch {
    /// Two signatures are gathered: its call can be sent to the vault.
    pub fn ready(&self) -> bool {
        self.signatures.len() == 2
    }
    /// Its payments of the coin `token`: how many, and their units.
    pub fn of(&self, token: u32) -> (u32, u64) {
        self.payments
            .iter()
            .filter(|p| p.token == token)
            .fold((0, 0), |(count, units), p| {
                (count + 1, units.saturating_add(p.units))
            })
    }
}

/// What is everybody's, as [`PUBLIC_QUERY`] is answered and as the
/// service's `Terms`, `Coin` and `Batch` keep it.
#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Public {
    pub bridge: Option<Bridge>,
    /// By their tokens: ETH, the first made, is first.
    pub coins: Vec<Coin>,
    /// The newest first.
    pub batches: Vec<Batch>,
}
impl Public {
    /// ETH among the coins.
    pub fn eth(&self) -> Option<&Coin> {
        self.coins.iter().find(|coin| coin.is_eth())
    }
    /// The bridge as a view of ETH shows it; none: the bridge is not set
    /// up.
    pub fn of_eth(&self) -> Option<OfEth> {
        let (terms, eth) = (self.bridge.clone()?, self.eth()?);
        Some(OfEth {
            terms,
            token: eth.token,
            reserve: eth.reserve,
            locked: eth.locked,
        })
    }
}

/// THE BRIDGE'S TERMS WITH ETH'S COUNTS: its terms, and of ETH's coin its
/// token, what is in the vault and what of that is locked. (ETH is the
/// coin the bridge's fee is in; every coin is shown, `live.rs`.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfEth {
    pub terms: Bridge,
    pub token: u32,
    pub reserve: u64,
    pub locked: u64,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Deposit {
    #[serde(deserialize_with = "u64_said")]
    pub id: u64,
    pub token: u32,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
    #[serde(deserialize_with = "u64_said")]
    pub credited: u64,
    #[serde(deserialize_with = "u64_said")]
    pub fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub bounty: u64,
    pub publisher: String,
    #[serde(deserialize_with = "block_said")]
    pub block: String,
    #[serde(deserialize_with = "u64_said")]
    pub time: u64,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Withdrawal {
    #[serde(deserialize_with = "u64_said")]
    pub id: u64,
    pub token: u32,
    #[serde(deserialize_with = "hex_said")]
    pub receiver: String,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
    #[serde(deserialize_with = "u64_said")]
    pub fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub created: u64,
    #[serde(deserialize_with = "u64_said")]
    pub finished: u64,
    pub status: u8,
    #[serde(deserialize_with = "opt_u64_said")]
    pub batch: Option<u64>,
}

/// What is one account's own, as `mine(owner)` is answered and as the
/// service's `Credited` and `Request` keep it. (`held`, what the bridge
/// holds for the account of ETH, is the token service's to say: no event
/// of the bridge's changes it here. What is SHOWN as held, of ETH and of
/// every other coin, is not this figure: it is the wallet's word or a
/// read of `held(owner, tokens)`, `live.rs`.)
#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    #[serde(deserialize_with = "u64_said")]
    pub held: u64,
    pub deposits: Vec<Deposit>,
    pub withdrawals: Vec<Withdrawal>,
}

/// One batch's detail, as `batch(nonce)` is answered: the batch, whose
/// signatures its providers have published (the signing app's, as of the
/// read), and the call that executes it (hex digits; none until two
/// signatures are gathered).
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct BatchDetail {
    pub batch: Batch,
    pub published: Vec<bool>,
    #[serde(deserialize_with = "hex_said")]
    pub call: String,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

/// The data of the query service's answer, or why it says nothing: its
/// refusal in its own words.
fn data_of<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    let answer: Answer<T> = serde_json::from_str(text)
        .map_err(|_| "the bridge's answer could not be read".to_string())?;
    // (No refusal is no `errors`, a null, or an empty list.)
    let refused = answer.errors.filter(|errors| {
        !errors.is_null() && errors.as_array().map_or(true, |list| !list.is_empty())
    });
    match (answer.data, refused) {
        (Some(data), None) => Ok(data),
        (_, errors) => Err(format!(
            "the bridge refused: {}",
            errors.unwrap_or_default()
        )),
    }
}

/// What [`PUBLIC_QUERY`] was answered. A bridge that is not set up is
/// answered null: that is a state, not a failure.
pub fn public_of(text: &str) -> Result<Public, String> {
    data_of(text)
}
/// What [`mine_query`] was answered.
pub fn mine_of(text: &str) -> Result<Mine, String> {
    #[derive(Deserialize)]
    struct Data {
        mine: Mine,
    }
    data_of::<Data>(text).map(|data| data.mine)
}
/// What [`batch_query`] was answered; none: there is no such batch.
pub fn batch_of(text: &str) -> Result<Option<BatchDetail>, String> {
    #[derive(Deserialize)]
    struct Data {
        batch: Option<BatchDetail>,
    }
    data_of::<Data>(text).map(|data| data.batch)
}
/// What [`held_query`] was answered: units, in the order asked.
pub fn held_of(text: &str) -> Result<Vec<u64>, String> {
    #[derive(Deserialize)]
    struct Units(#[serde(deserialize_with = "u64_said")] u64);
    #[derive(Deserialize)]
    struct Data {
        held: Vec<Units>,
    }
    data_of::<Data>(text).map(|data| data.held.into_iter().map(|units| units.0).collect())
}
/// What [`credited_query`] was answered.
pub fn credited_of(text: &str) -> Result<Vec<bool>, String> {
    #[derive(Deserialize)]
    struct Data {
        credited: Vec<bool>,
    }
    data_of::<Data>(text).map(|data| data.credited)
}

/// What the relay holds that a proof of finality must agree with: its
/// network's rules as it was given them (JSON), the sync-committee period
/// it is in, the root of that period's committee and of the next one (if
/// it was shown it), and the finalized block it holds (slot and root).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RelayHeld {
    pub network: String,
    #[serde(deserialize_with = "u64_said")]
    pub period: u64,
    #[serde(deserialize_with = "hex_said")]
    pub current: String,
    #[serde(deserialize_with = "opt_hex_said")]
    pub next: Option<String>,
    #[serde(deserialize_with = "u64_said")]
    pub slot: u64,
    #[serde(deserialize_with = "hex_said")]
    pub root: String,
}
/// What the relay holds, as [`proving_query`] is answered. `Ok(None)`:
/// the relay is not set up.
pub fn relay_of(text: &str) -> Result<Option<RelayHeld>, String> {
    #[derive(Deserialize)]
    struct Data {
        relay: Option<RelayHeld>,
    }
    data_of::<Data>(text).map(|data| data.relay)
}

impl Public {
    /// ONE EVENT OF THE SERVICE THAT IS EVERYBODY'S (`Terms`, `Coin`,
    /// `Batch`), put into what is held. Whether anything changed.
    pub fn take(&mut self, event: &BridgeUi) -> bool {
        let before = self.clone();
        match event {
            BridgeUi::Terms {
                chain_id,
                vault,
                paused,
                fee_bps,
                publisher_bps,
                next_fee_bps,
                next_publisher_bps,
                next_fee_at,
                withdrawal_fee,
                batch_size,
                treasury,
                provider_0,
                signer_0,
                provider_1,
                signer_1,
                provider_2,
                signer_2,
            } => {
                // (The outstanding batch is `Batch`'s to say: it stays as
                // it is held, and a bridge first heard of here has none.)
                let batch = self.bridge.as_ref().and_then(|b| b.batch);
                let signer = |index: u32, provider: &AccountNumber, address: &[u8; 20]| Signer {
                    index,
                    provider: provider.to_string(),
                    address: hex(address),
                };
                self.bridge = Some(Bridge {
                    chain_id: *chain_id,
                    vault: hex(vault),
                    paused: *paused,
                    fee_bps: *fee_bps as u32,
                    publisher_bps: *publisher_bps as u32,
                    next_fee_bps: *next_fee_bps as u32,
                    next_publisher_bps: *next_publisher_bps as u32,
                    next_fee_at: *next_fee_at,
                    withdrawal_fee: *withdrawal_fee,
                    batch_size: *batch_size,
                    treasury: treasury.to_string(),
                    signers: vec![
                        signer(0, provider_0, signer_0),
                        signer(1, provider_1, signer_1),
                        signer(2, provider_2, signer_2),
                    ],
                    batch,
                });
            }
            BridgeUi::Coin {
                token,
                contract,
                decimals,
                places,
                reserve,
                locked,
            } => {
                let row = Coin {
                    token: *token,
                    contract: hex(contract),
                    decimals: *decimals,
                    places: *places,
                    reserve: *reserve,
                    locked: *locked,
                };
                match self.coins.iter().position(|c| c.token == *token) {
                    Some(at) => self.coins[at] = row,
                    None => {
                        // (By their tokens, the lowest first; the first
                        // 50 are held, as the query answers them.)
                        let place = self
                            .coins
                            .iter()
                            .position(|c| c.token > *token)
                            .unwrap_or(self.coins.len());
                        self.coins.insert(place, row);
                        self.coins.truncate(MAX_COINS);
                    }
                }
            }
            BridgeUi::Batch {
                nonce,
                status,
                gathered,
                made,
                settled,
                block,
                digest,
                payments,
                signatures,
            } => {
                let row = Batch {
                    nonce: *nonce,
                    status: *status,
                    gathered: *gathered,
                    made: *made,
                    settled: *settled,
                    block: block_hex(block),
                    digest: hex(digest),
                    payments: payments
                        .0
                        .iter()
                        .map(|p| Payment {
                            token: p.token,
                            receiver: hex(&p.receiver),
                            units: p.units,
                        })
                        .collect(),
                    signatures: signatures.0.iter().map(|s| hex(s)).collect(),
                };
                // The bridge's one outstanding batch: this one until it is
                // settled, and none then.
                if let Some(bridge) = self.bridge.as_mut() {
                    if *status != SETTLED {
                        bridge.batch = Some(*nonce);
                    } else if bridge.batch == Some(*nonce) {
                        bridge.batch = None;
                    }
                }
                match self.batches.iter().position(|b| b.nonce == *nonce) {
                    Some(at) => self.batches[at] = row,
                    None => {
                        // (Newest first.)
                        let place = self
                            .batches
                            .iter()
                            .position(|b| b.nonce < *nonce)
                            .unwrap_or(self.batches.len());
                        self.batches.insert(place, row);
                        self.batches.truncate(MAX_BATCHES);
                    }
                }
            }
            _ => {}
        }
        *self != before
    }
}

impl Mine {
    /// ONE EVENT OF THE SERVICE THAT IS `me`'S OWN (`Credited`, `Request`),
    /// put into what is held. Another account's, and what is everybody's,
    /// is nothing here. Whether anything changed.
    //
    // (Told apart BY NUMBER: a number turned to text is not always the
    // account's name.)
    pub fn take(&mut self, me: AccountNumber, event: &BridgeUi) -> bool {
        let before = self.clone();
        match event {
            BridgeUi::Credited {
                owner,
                id,
                token,
                amount,
                credited,
                fee,
                bounty,
                publisher,
                block,
                time,
            } if *owner == me => {
                if !self.deposits.iter().any(|d| d.id == *id) {
                    // (Newest first: by the vault's number.)
                    let place = self
                        .deposits
                        .iter()
                        .position(|d| d.id < *id)
                        .unwrap_or(self.deposits.len());
                    self.deposits.insert(
                        place,
                        Deposit {
                            id: *id,
                            token: *token,
                            amount: *amount,
                            credited: *credited,
                            fee: *fee,
                            bounty: *bounty,
                            publisher: publisher.to_string(),
                            block: block_hex(block),
                            time: *time,
                        },
                    );
                    self.deposits.truncate(MAX_ROWS);
                }
            }
            BridgeUi::Request {
                owner,
                id,
                token,
                receiver,
                amount,
                fee,
                created,
                finished,
                status,
                batch,
            } if *owner == me => {
                let row = Withdrawal {
                    id: *id,
                    token: *token,
                    receiver: hex(receiver),
                    amount: *amount,
                    fee: *fee,
                    created: *created,
                    finished: *finished,
                    status: *status,
                    batch: *batch,
                };
                match self.withdrawals.iter().position(|w| w.id == *id) {
                    Some(at) => self.withdrawals[at] = row,
                    None => {
                        // (Newest first.)
                        let place = self
                            .withdrawals
                            .iter()
                            .position(|w| w.id < *id)
                            .unwrap_or(self.withdrawals.len());
                        self.withdrawals.insert(place, row);
                        self.withdrawals.truncate(MAX_ROWS);
                    }
                }
            }
            _ => {}
        }
        *self != before
    }
}
