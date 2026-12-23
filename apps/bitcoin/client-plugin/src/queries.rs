//! What the plugin asks the app's query service (`btc+1`,
//! ../../query/src/graphql.rs) in a read, and how it reads the answer: the
//! texts, the answer's shape, and nothing else.
//!
//! In a file of their own because the service's tests ask a real query
//! service these very texts on a simulated chain, and read its answers
//! with this very code (../../service/src/tests.rs names this file): the
//! plugin's own tests play the node, and a field renamed in the query
//! service alone, or a number it writes another way, would otherwise fail
//! nowhere.
use serde::Deserialize;

/// The bridge: anybody's to read.
pub const BRIDGE_QUERY: &str = "query { bridge { ready network token paused reason required relayHeight relayTime relayPaused minDeposit minWithdrawal serviceFee coinCost depositFeeBps nextFeeBps nextFeeAt } }";

/// What is asked of an account's own (`mine(owner: "<account>")`),
/// answered to that account only.
pub const MINE_FIELDS: &str = "{ held addresses { index address } withdrawals { id address amount maxFee serviceFee status batch signed txid } }";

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

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RawBridge {
    pub ready: bool,
    pub network: String,
    pub token: u32,
    pub paused: bool,
    pub reason: String,
    pub required: u32,
    pub relay_height: u32,
    pub relay_time: u32,
    pub relay_paused: bool,
    #[serde(deserialize_with = "u64_said")]
    pub min_deposit: u64,
    #[serde(deserialize_with = "u64_said")]
    pub min_withdrawal: u64,
    #[serde(deserialize_with = "u64_said")]
    pub service_fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub coin_cost: u64,
    pub deposit_fee_bps: u32,
    pub next_fee_bps: u32,
    #[serde(deserialize_with = "u64_said")]
    pub next_fee_at: u64,
}

#[derive(Deserialize)]
pub struct RawAddress {
    pub index: u32,
    pub address: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawWithdrawal {
    #[serde(deserialize_with = "u64_said")]
    pub id: u64,
    pub address: String,
    #[serde(deserialize_with = "u64_said")]
    pub amount: u64,
    #[serde(deserialize_with = "u64_said")]
    pub max_fee: u64,
    #[serde(deserialize_with = "u64_said")]
    pub service_fee: u64,
    pub status: u8,
    pub batch: u32,
    pub signed: u8,
    pub txid: String,
}

#[derive(Deserialize)]
pub struct RawMine {
    #[serde(deserialize_with = "u64_said")]
    pub held: u64,
    pub addresses: Vec<RawAddress>,
    pub withdrawals: Vec<RawWithdrawal>,
}

#[derive(Deserialize)]
pub struct Data {
    pub bridge: Option<RawBridge>,
    pub mine: Option<RawMine>,
    pub credited: Option<Vec<bool>>,
    /// Asked: the batch's whole transaction, or none yet. Not asked: absent.
    #[serde(default, deserialize_with = "asked")]
    pub payout: Option<Option<String>>,
}

/// A field that may be null where it was asked: `Some(None)`, and `None`
/// only where the answer has no such field.
fn asked<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(from).map(Some)
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

/// The data of a GraphQL answer, or the service's refusal in words.
pub fn data(text: &str) -> Result<Data, String> {
    let answer: Answer = serde_json::from_str(text)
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
