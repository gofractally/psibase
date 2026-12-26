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

/// A key alone, with nothing of its checker: what `queries.get-pubkey` reads.
#[derive(Deserialize, Debug)]
pub struct PublicKey {
    pub key: Pem,
}

#[derive(Deserialize, Debug)]
pub struct ActivePublicKey {
    pub active: PublicKey,
}

#[derive(Deserialize, Debug)]
pub struct OptionalAccountDetails {
    pub account: Option<ActivePublicKey>,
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
// and the two partner lists): the record as plain members, as the one read
// of it hands it on (`helpers::read_records`). Nothing here is the form of
// an answer: what the query service's answer looks like is that one
// function's alone.

/// A key as the record holds it. `checker` is the id of the code that
/// checks the key's signatures: 8 bytes, never an account's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusKey {
    pub key: Pem,
    pub checker: psibase::CodeId,
    pub seq: u64,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusPending {
    pub kind: String,
    pub owner: Option<StatusKey>,
    pub partner: Option<String>,
    pub pauseSeconds: Option<u32>,
    pub freezeSeconds: Option<u32>,
    pub requested: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRecovery {
    pub id: u32,
    pub owner: StatusKey,
    pub active: StatusKey,
    pub time: String,
}

#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Eq)]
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
