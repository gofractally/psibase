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

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`):
/// which checker account holds which code now. It is read each time a claim
/// is made and never kept. The answer's bytes have one reader, the
/// library's (`psibase::Checkers::of_bytes`): it is called here, and
/// nothing else in this plugin reads them.
fn current_checkers() -> Result<psibase::Checkers, CommonTypes::Error> {
    let answer = server::get_bytes("/common/checkers")?;
    psibase::Checkers::of_bytes(&answer).map_err(|why| CheckersNotRead(why.to_string()).into())
}

/// The claim for a key given as a DER SubjectPublicKeyInfo. It names the
/// code that checks the key by its id, as the chain lists it now for the
/// key's type (`claim`): `auth-recover` stores no id with a key. No id, no
/// claim.
pub fn to_claim(pubkey: Vec<u8>) -> Result<Claim, CommonTypes::Error> {
    let checker = crate::claim::checker_of(&current_checkers()?, &pubkey).map_err(NoChecker)?;
    Ok(Claim {
        checker: checker.to_vec(),
        raw_data: pubkey,
    })
}

pub fn from_transact() -> bool {
    client::get_sender() == psibase::services::transact::SERVICE.to_string()
}
