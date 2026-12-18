use crate::bindings::host::client::api as Client;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types as CommonTypes;
use crate::bindings::host::types::types::Pem;
use crate::errors::ErrorType::*;
use crate::types::{
    AccWithKeyResponse, AuthKey, OptionalResponse, Response, Status, StatusListResponse,
    StatusResponse,
};

/// The account's active key and the verifier stored with it: what a claim
/// for the account is made of. The verifier is the account's choice, so it is
/// read from the chain and not derived from the key.
pub fn get_key_record(account_name: &str) -> Result<AuthKey, CommonTypes::Error> {
    let user_key_json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key verifier }} }} }}",
        account_name
    ))?;

    let summary_val = serde_json::from_str::<Response>(&user_key_json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(summary_val.data.account.active)
}

pub fn get_pubkey(account_name: &str) -> Result<Pem, CommonTypes::Error> {
    Ok(get_key_record(account_name)?.key)
}

pub fn find_pubkey(account_name: &str) -> Result<Option<Pem>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ active {{ key verifier }} }} }}",
        name
    ))?;

    let response = serde_json::from_str::<OptionalResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(response.data.account.map(|record| record.active.key))
}

pub fn get_accounts_with_key(public_key: &str) -> Result<Vec<String>, CommonTypes::Error> {
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ accWithKey(pubkeyPem: {}, first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ account }} }} }} }}",
            serde_json::to_string(public_key).unwrap(),
            serde_json::to_string(&after).unwrap(),
        ))?;

        let response = serde_json::from_str::<AccWithKeyResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response.data.accWithKey;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node.account));

        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

/// What the page of an account reads of its record.
const STATUS_FIELDS: &str = "account owner { key verifier seq } active { key verifier seq } partner pauseSeconds freezeSeconds state stateSince stateUntil pending { kind owner { key verifier seq } partner pauseSeconds freezeSeconds requested } recoveryRequests { id owner { key verifier seq } active { key verifier seq } time }";

pub fn get_status(account_name: &str) -> Result<Option<Status>, CommonTypes::Error> {
    let name = psibase::AccountNumber::from_exact(account_name)
        .map_err(|_| InvalidAccountName(account_name))?;
    let json = Server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ {} }} }}",
        name, STATUS_FIELDS
    ))?;
    let response = serde_json::from_str::<StatusResponse>(&json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;
    Ok(response.data.account)
}

/// Every account of one of the two lists a recovery partner may read
/// (`accountsByPartner`, `requestsForPartner`). The service answers them to
/// the partner's own session and refuses anybody else.
pub fn get_partner_list(query: &str, partner: &str) -> Result<Vec<Status>, CommonTypes::Error> {
    let name =
        psibase::AccountNumber::from_exact(partner).map_err(|_| InvalidAccountName(partner))?;
    let mut accounts = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let json = Server::post_graphql_get_json(&format!(
            "query {{ {}(partner: \"{}\", first: 100, after: {}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ {} }} }} }} }}",
            query,
            name,
            serde_json::to_string(&after).unwrap(),
            STATUS_FIELDS,
        ))?;
        let mut response = serde_json::from_str::<StatusListResponse>(&json)
            .map_err(|e| JsonDecodeError(e.to_string()))?;
        let connection = response
            .data
            .remove(query)
            .ok_or_else(|| JsonDecodeError(format!("no {query} in the reply")))?;
        accounts.extend(connection.edges.into_iter().map(|edge| edge.node));
        match connection.pageInfo.endCursor {
            Some(cursor) if connection.pageInfo.hasNextPage => after = Some(cursor),
            _ => break,
        }
    }
    Ok(accounts)
}

pub fn from_transact() -> bool {
    Client::get_sender() == psibase::services::transact::SERVICE.to_string()
}

/// THE PLUGIN OF `auth-delg` ASKS FOR THE PROOF OF AN ACCOUNT'S OWNER.
///
/// An account under `auth-delg` is owned by another account, and the
/// chain accepts a transaction sent as it when its owner's auth service
/// accepts the signatures (`auth-delg::checkAuthSys` asks this service
/// about the owner). The transact plugin asks the SENDER's auth plugin for
/// the proof; for an owned account that is auth-delg's plugin, which has no
/// key and passes the ask on here, under the owner's name.
///
/// WHAT THE CHECK IS THERE FOR: the proof is a signature by the account's
/// key, so only the plugin that puts together the transaction the person
/// approved (transact) may ask for one. Letting auth-delg's plugin ask as
/// well rests on that plugin holding ITS caller to the same (its proof hook
/// refuses anybody but transact) and passing on the hash it was given. It
/// is let in for the proof alone (the claim and `wrap` it answers from the
/// owner's public key record, which anybody may read), it is named here,
/// and no other plugin is let in.
pub fn from_owned_account() -> bool {
    Client::get_sender() == psibase::services::auth_delegate::SERVICE.to_string()
}
