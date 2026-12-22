//! What the plugin asks the relay's query service (`ethrelay+1`,
//! ../../query/src/lib.rs) in its one read, and how it reads the answer:
//! the text, the answer's shape, and nothing else.
//!
//! In a file of its own because the service's tests ask a real query
//! service this very text on a simulated chain, and read its answer with
//! this very code (../../service/src/tests.rs names this file): the
//! plugin's own tests play the node, and a field renamed in the query
//! service alone, or a number it writes another way, would otherwise fail
//! nowhere.
use serde::Deserialize;

/// The relay's state (null before the relay is set up) and the execution
/// headers it took last, the newest taken first: anybody's to read.
pub const RELAY_QUERY: &str = "query { relay { network slot root time period kept capacity staleAt expiresAt paused reason } headers { number hash } }";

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

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RawRelay {
    pub network: String,
    #[serde(deserialize_with = "u64_said")]
    pub slot: u64,
    pub root: String,
    #[serde(deserialize_with = "u64_said")]
    pub time: u64,
    #[serde(deserialize_with = "u64_said")]
    pub period: u64,
    pub kept: u32,
    pub capacity: u32,
    #[serde(deserialize_with = "u64_said")]
    pub stale_at: u64,
    #[serde(deserialize_with = "u64_said")]
    pub expires_at: u64,
    pub paused: bool,
    pub reason: String,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct RawHeader {
    #[serde(deserialize_with = "u64_said")]
    pub number: u64,
    pub hash: String,
}

/// What [`RELAY_QUERY`] is answered.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Data {
    pub relay: Option<RawRelay>,
    pub headers: Vec<RawHeader>,
}

#[derive(Deserialize)]
struct Answer {
    data: Option<Data>,
    errors: Option<serde_json::Value>,
}

/// What the query service's answer to [`RELAY_QUERY`] says, or why it
/// says nothing. A relay that is not set up is answered null: that is a
/// state, not a failure.
pub fn data_of(text: &str) -> Result<Data, String> {
    let answer: Answer = serde_json::from_str(text)
        .map_err(|_| "the relay's answer could not be read".to_string())?;
    // (No refusal is no `errors`, a null, or an empty list.)
    let refused = answer.errors.filter(|errors| {
        !errors.is_null() && errors.as_array().map_or(true, |list| !list.is_empty())
    });
    match (answer.data, refused) {
        (Some(data), None) => Ok(data),
        (_, errors) => Err(format!("the relay refused: {}", errors.unwrap_or_default())),
    }
}
