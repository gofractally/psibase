mod http;

use crate::bindings::host::client::api as Client;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::types::types::{Claim, Error};
use crate::errors::ErrorType::{BadResponse, InvalidAccountName};

use psibase::fracpack::Pack;
use psibase::{
    login_action, AccountNumber, Hex, Seconds, SignedTransaction, Tapos, TimePointSec, Transaction,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
}

fn build_signed_login_tx(
    app: &str,
    account: &str,
    root_host: &str,
    claim: Option<&Claim>,
) -> Result<SignedTransaction, Error> {
    let sender = AccountNumber::from_exact(account).map_err(|_| InvalidAccountName(account))?;
    let service = AccountNumber::from_exact(app).map_err(|_| InvalidAccountName(app))?;
    let claims = claim
        .iter()
        .map(|c| {
            Ok(psibase::Claim {
                service: AccountNumber::from_exact(&c.verify_service)
                    .map_err(|_| InvalidAccountName(&c.verify_service))?,
                rawData: Hex::from(c.raw_data.clone()),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;

    let expiration = TimePointSec::from(chrono::Utc::now()) + Seconds::new(3);
    let tx = Transaction {
        tapos: Tapos {
            expiration,
            refBlockSuffix: 0,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
        },
        actions: vec![login_action(sender, service, root_host)],
        claims,
    };

    let tx_packed = tx.packed();
    let tx_hash = Sha256::digest(&tx_packed);
    let proofs: Vec<Hex<Vec<u8>>> = tx
        .claims
        .iter()
        .map(|c| HostCrypto::sign(&tx_hash, &c.rawData).map(Hex::from))
        .collect::<Result<_, _>>()?;

    Ok(SignedTransaction {
        transaction: Hex::from(tx_packed),
        proofs,
        subjectiveData: None,
    })
}

pub(crate) fn mint(app: &str, account: &str, claim: Option<&Claim>) -> Result<String, Error> {
    let transact_url = Client::get_app_url(&psibase::services::transact::SERVICE.to_string());

    let root_body = http::get_json(format!("{transact_url}/common/rootdomain"))?;
    let root_host: String = serde_json::from_str(&root_body)
        .map_err(|e| BadResponse(format!("Failed to deserialize rootdomain: {e}")))?;

    let signed_tx = build_signed_login_tx(app, account, &root_host, claim)?;

    let login_body = http::post_bytes_get_json(format!("{transact_url}/login"), signed_tx.packed())?;
    serde_json::from_str::<LoginReply>(&login_body)
        .map(|reply| reply.access_token)
        .map_err(|e| BadResponse(format!("Failed to deserialize login reply: {e}")).into())
}
