use crate::errors::ErrorTypes::*;

use psibase_plugin::types::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ResponseRoot<T> {
    pub data: T,
}

pub trait TryParseGqlResponse: Sized {
    fn from_gql(s: String) -> Result<Self, Error>;
}

#[allow(non_snake_case)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixedDetailsResponse {
    pub secret: String,
    pub expiryDate: String,
}

#[allow(non_snake_case)]
#[derive(
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CurrentDetailsResponse {
    pub numAccounts: u16,
}

// (What this device KEEPS about invites, and its shapes, is in token.rs:
// `DeviceDetails`, `FixedDetails`, `CurrentDetails`.)

#[allow(non_snake_case)]
#[derive(Deserialize)]
pub struct GetInviteCostResponse {
    pub getInviteCost: String,
}

impl TryParseGqlResponse for GetInviteCostResponse {
    fn from_gql(response: String) -> Result<Self, Error> {
        let response_root: ResponseRoot<GetInviteCostResponse> =
            serde_json::from_str(&response).map_err(|e| QueryError(e.to_string()))?;
        Ok(response_root.data)
    }
}

// (An invite's own answer, `inviteById`, is read by read.rs: one reader for
// `FixedDetailsResponse` and `CurrentDetailsResponse`, which tells "no such
// invite" from a read that failed.)
