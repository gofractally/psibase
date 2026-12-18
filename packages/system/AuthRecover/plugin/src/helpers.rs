use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::errors::ErrorType::*;
use psibase_plugin::host::{client, server};
use psibase_plugin::types as CommonTypes;
use psibase_plugin::types::Claim;
use psibase_plugin::types::Pem;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
struct AuthRecord {
    pub pubkey: Pem,
}

#[derive(Deserialize, Debug)]
struct AccountDetails {
    pub account: AuthRecord,
}

#[derive(Deserialize, Debug)]
struct Response {
    pub data: AccountDetails,
}

pub fn get_pubkey(account_name: &str) -> Result<Pem, CommonTypes::Error> {
    let user_key_json = server::post_graphql_get_json(&format!(
        "query {{ account(name: \"{}\") {{ pubkey }} }}",
        account_name
    ))?;

    let summary_val = serde_json::from_str::<Response>(&user_key_json)
        .map_err(|e| JsonDecodeError(e.to_string()))?;

    Ok(summary_val.data.account.pubkey)
}

/// The claim for a key given as a DER SubjectPublicKeyInfo. The key decides
/// which service verifies it.
pub fn to_claim(pubkey: Vec<u8>) -> Claim {
    Claim {
        verify_service: psibase::verifier_for(&pubkey)
            .expect("unsupported public key")
            .to_string(),
        raw_data: pubkey,
    }
}

pub fn from_transact() -> bool {
    client::get_sender() == psibase::services::transact::SERVICE.to_string()
}

pub fn from_host() -> bool {
    matches!(client::get_sender().as_str(), "host" | "supervisor")
}

pub fn key_authorizes(private_key: &Pem, account_name: &str) -> Result<bool, CommonTypes::Error> {
    let specified = HostCrypto::to_der(&HostCrypto::pub_from_priv(private_key)?)?;
    let actual = HostCrypto::to_der(&get_pubkey(account_name)?)?;
    Ok(specified == actual)
}
