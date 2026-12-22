//! What the plugin asks the bridge's query service (`eth+1`,
//! ../../query/src/graphql.rs), how it reads the answer, and how it
//! applies the service's word (`BridgeUi`) to what it read: the texts, the
//! answer's shape, the fold, and nothing else. Nothing here asks a host.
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

/// What is everybody's: the bridge (null before it is set up) and the
/// newest batches.
pub const PUBLIC_QUERY: &str = "query { bridge { token chainId vault paused feeBps publisherBps withdrawalFee batchSize treasury signers { index provider address } reserve locked batch } batches { nonce status gathered ready count total block } }";
/// The fields of what is one account's own (`mine(owner: ...)`).
pub const MINE_FIELDS: &str = "{ held deposits { id amount credited fee bounty publisher block } withdrawals { id address amount fee created status batch } }";
/// The fields of one batch's detail (`batch(nonce: ...)`).
pub const BATCH_FIELDS: &str = "{ nonce payments { address amount } digest published call }";

/// The query of what is `owner`'s own. `owner` is an account's name: the
/// caller holds it to letters, digits and `-` before it is written here.
pub fn mine_query(owner: &str) -> String {
    format!("query {{ mine(owner: \"{owner}\") {MINE_FIELDS} }}")
}
/// The query of one batch's detail.
pub fn batch_query(nonce: u64) -> String {
    format!("query {{ batch(nonce: {nonce}) {BATCH_FIELDS} }}")
}
/// The query of whether each of these deposits of the vault's is credited.
pub fn credited_query(ids: &[u64]) -> String {
    let list: Vec<String> = ids.iter().map(u64::to_string).collect();
    format!("query {{ credited(ids: [{}]) }}", list.join(", "))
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
    pub address: String,
}

/// The bridge's terms and totals.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Bridge {
    pub token: u32,
    #[serde(deserialize_with = "u64_said")]
    pub chain_id: u64,
    pub vault: String,
    pub paused: bool,
    pub fee_bps: u32,
    pub publisher_bps: u32,
    #[serde(deserialize_with = "u64_said")]
    pub withdrawal_fee: u64,
    pub batch_size: u32,
    pub treasury: String,
    pub signers: Vec<Signer>,
    #[serde(deserialize_with = "u64_said")]
    pub reserve: u64,
    #[serde(deserialize_with = "u64_said")]
    pub locked: u64,
    #[serde(deserialize_with = "opt_u64_said")]
    pub batch: Option<u64>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    #[serde(deserialize_with = "u64_said")]
    pub nonce: u64,
    pub status: u8,
    pub gathered: u8,
    pub ready: bool,
    pub count: u32,
    #[serde(deserialize_with = "u64_said")]
    pub total: u64,
    pub block: String,
}

/// What is everybody's, as [`PUBLIC_QUERY`] is answered and as the
/// service's `Terms`, `Totals` and `Batch` keep it.
#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Public {
    pub bridge: Option<Bridge>,
    pub batches: Vec<Batch>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Deposit {
    #[serde(deserialize_with = "u64_said")]
    pub id: u64,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
    #[serde(deserialize_with = "u64_said")]
    pub credited: u64,
    #[serde(deserialize_with = "u64_said")]
    pub fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub bounty: u64,
    pub publisher: String,
    pub block: String,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Withdrawal {
    #[serde(deserialize_with = "u64_said")]
    pub id: u64,
    pub address: String,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
    #[serde(deserialize_with = "u64_said")]
    pub fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub created: u64,
    pub status: u8,
    #[serde(deserialize_with = "opt_u64_said")]
    pub batch: Option<u64>,
}

/// What is one account's own, as `mine(owner)` is answered and as the
/// service's `Credited` and `Request` keep it. (`held` is the token
/// service's to say: no event of the bridge's changes it here.)
#[derive(Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    #[serde(deserialize_with = "u64_said")]
    pub held: u64,
    pub deposits: Vec<Deposit>,
    pub withdrawals: Vec<Withdrawal>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    pub address: String,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
}

/// One batch's detail, as `batch(nonce)` is answered.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct BatchDetail {
    #[serde(deserialize_with = "u64_said")]
    pub nonce: u64,
    pub payments: Vec<Payment>,
    pub digest: String,
    pub published: Vec<bool>,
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
/// What [`credited_query`] was answered.
pub fn credited_of(text: &str) -> Result<Vec<bool>, String> {
    #[derive(Deserialize)]
    struct Data {
        credited: Vec<bool>,
    }
    data_of::<Data>(text).map(|data| data.credited)
}

impl Public {
    /// ONE EVENT OF THE SERVICE THAT IS EVERYBODY'S (`Terms`, `Totals`,
    /// `Batch`), put into what is held. Whether anything changed.
    pub fn take(&mut self, event: &BridgeUi) -> bool {
        let before = self.clone();
        match event {
            BridgeUi::Terms {
                token,
                chain_id,
                vault,
                paused,
                fee_bps,
                publisher_bps,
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
                // (The totals are `Totals`' to say: they stay as they are
                // held, and a bridge first heard of here holds nothing.)
                let (reserve, locked, batch) = self
                    .bridge
                    .as_ref()
                    .map_or((0, 0, None), |b| (b.reserve, b.locked, b.batch));
                let signer = |index: u32, provider: &AccountNumber, address: &str| Signer {
                    index,
                    provider: provider.to_string(),
                    address: address.to_string(),
                };
                self.bridge = Some(Bridge {
                    token: *token,
                    chain_id: *chain_id,
                    vault: vault.as_str().to_string(),
                    paused: *paused,
                    fee_bps: *fee_bps as u32,
                    publisher_bps: *publisher_bps as u32,
                    withdrawal_fee: *withdrawal_fee,
                    batch_size: *batch_size,
                    treasury: treasury.to_string(),
                    signers: vec![
                        signer(0, provider_0, signer_0.as_str()),
                        signer(1, provider_1, signer_1.as_str()),
                        signer(2, provider_2, signer_2.as_str()),
                    ],
                    reserve,
                    locked,
                    batch,
                });
            }
            BridgeUi::Totals {
                reserve,
                locked,
                batch,
            } => {
                // (Of a bridge that is not held: ignored.)
                if let Some(bridge) = self.bridge.as_mut() {
                    bridge.reserve = *reserve;
                    bridge.locked = *locked;
                    bridge.batch = *batch;
                }
            }
            BridgeUi::Batch {
                nonce,
                status,
                gathered,
                ready,
                count,
                total,
                block,
            } => {
                let row = Batch {
                    nonce: *nonce,
                    status: *status,
                    gathered: *gathered,
                    ready: *ready,
                    count: *count,
                    total: *total,
                    block: block.as_str().to_string(),
                };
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
                amount,
                credited,
                fee,
                bounty,
                publisher,
                block,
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
                            amount: *amount,
                            credited: *credited,
                            fee: *fee,
                            bounty: *bounty,
                            publisher: publisher.to_string(),
                            block: block.as_str().to_string(),
                        },
                    );
                    self.deposits.truncate(MAX_ROWS);
                }
            }
            BridgeUi::Request {
                owner,
                id,
                address,
                amount,
                fee,
                created,
                status,
                batch,
            } if *owner == me => {
                let row = Withdrawal {
                    id: *id,
                    address: address.as_str().to_string(),
                    amount: *amount,
                    fee: *fee,
                    created: *created,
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
