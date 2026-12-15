use crate::bindings::host::types::types::Pem;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
pub struct AuthKey {
    pub key: Pem,
    /// The service a claim for this key must name
    pub verifier: String,
}

/// The part of an account's record that this plugin uses: the active key,
/// which is the key a device holds and signs transactions with.
#[derive(Deserialize, Debug)]
pub struct AuthRecord {
    pub active: AuthKey,
}

#[derive(Deserialize, Debug)]
pub struct AccountDetails {
    pub account: AuthRecord,
}

#[derive(Deserialize, Debug)]
pub struct Response {
    pub data: AccountDetails,
}

#[derive(Deserialize, Debug)]
pub struct OptionalAccountDetails {
    pub account: Option<AuthRecord>,
}

#[derive(Deserialize, Debug)]
pub struct OptionalResponse {
    pub data: OptionalAccountDetails,
}

#[derive(Deserialize, Debug)]
pub struct AccountName {
    pub account: String,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct PageInfo {
    pub hasNextPage: bool,
    pub endCursor: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct AccountEdge {
    pub node: AccountName,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct AccountConnection {
    pub pageInfo: PageInfo,
    pub edges: Vec<AccountEdge>,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct AccWithKeyData {
    pub accWithKey: AccountConnection,
}

#[derive(Deserialize, Debug)]
pub struct AccWithKeyResponse {
    pub data: AccWithKeyData,
}

// ------------------------------------------------------------------
// An account's whole record, for auth-sig's own page (`queries.get-status`
// and the two partner lists).

/// The chain writes a 64-bit number as a number or as text.
fn seq_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Seq {
        Number(u64),
        Text(String),
    }
    match Seq::deserialize(d)? {
        Seq::Number(n) => Ok(n),
        Seq::Text(t) => t.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Deserialize, Debug)]
pub struct StatusKey {
    pub key: Pem,
    pub verifier: String,
    #[serde(deserialize_with = "seq_value")]
    pub seq: u64,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct StatusPending {
    pub kind: String,
    pub owner: Option<StatusKey>,
    pub partner: Option<String>,
    pub pauseSeconds: Option<u32>,
    pub freezeSeconds: Option<u32>,
    pub requested: String,
}

#[derive(Deserialize, Debug)]
pub struct StatusRecovery {
    pub id: u32,
    pub owner: StatusKey,
    pub active: StatusKey,
    pub time: String,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct Status {
    pub account: String,
    pub owner: StatusKey,
    pub active: StatusKey,
    pub partner: Option<String>,
    pub pauseSeconds: u32,
    pub freezeSeconds: u32,
    pub state: String,
    pub stateSince: Option<String>,
    pub stateUntil: Option<String>,
    pub pending: Option<StatusPending>,
    pub recoveryRequests: Vec<StatusRecovery>,
}

#[derive(Deserialize, Debug)]
pub struct StatusData {
    pub account: Option<Status>,
}

#[derive(Deserialize, Debug)]
pub struct StatusResponse {
    pub data: StatusData,
}

#[derive(Deserialize, Debug)]
pub struct StatusEdge {
    pub node: Status,
}

#[allow(non_snake_case)]
#[derive(Deserialize, Debug)]
pub struct StatusConnection {
    pub pageInfo: PageInfo,
    pub edges: Vec<StatusEdge>,
}

#[derive(Deserialize, Debug)]
pub struct StatusListResponse {
    pub data: std::collections::HashMap<String, StatusConnection>,
}
