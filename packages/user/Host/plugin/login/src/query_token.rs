mod http;

use crate::bindings::host::client::api as Client;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::types::types::{Claim, Error};
use crate::errors::ErrorType::{BadResponse, InvalidAccountName};

use psibase::{AccountNumber, SignedTransaction, Tapos, TimePointSec, Transaction};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
}

fn account(name: &str) -> Result<AccountNumber, Error> {
    AccountNumber::from_exact(name).map_err(|_| InvalidAccountName(name.to_string()).into())
}

fn signed_login(
    app: &str,
    user: &str,
    root_host: String,
    claim: Option<&Claim>,
) -> Result<SignedTransaction, Error> {
    let actions = vec![psibase::Action {
        sender: account(user)?,
        service: account(app)?,
        method: psibase::MethodNumber::from("loginSys"),
        rawData: psio::to_pssz(&(root_host,)),
    }];
    let claims = claim
        .map(|claim| {
            Ok::<_, Error>(psibase::Claim {
                service: account(&claim.verify_service)?,
                rawData: claim.raw_data.clone(),
            })
        })
        .transpose()?
        .into_iter()
        .collect();

    let now = chrono::Utc::now();
    let expiration = TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(3)).unwrap();
    // A login is good once: the node refuses one it has already exchanged
    // for a token (gofractally/psibase#2390). Its expiry is a whole second,
    // so two logins of one account to one app made within the same second
    // were the same bytes, and the second was refused as a replay of the
    // first (seen where two frames of the supervisor each ask for a token:
    // a browser that keeps a frame's storage apart under each site). The
    // millisecond the login is made in goes into a field of the reference
    // block, which a login that is never broadcast has no other use for,
    // so each login is its own. (The clock, not a random number: while a
    // call waits for the vault's signature it is run again from the start
    // and must build the same bytes that were signed; the supervisor holds
    // the plugins' clock still for that.)
    let made_at = (now.timestamp_millis() as u64 & 0xffff_ffff) as u32;
    let tx = Transaction {
        tapos: Tapos {
            expiration,
            refBlockSuffix: made_at,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
        },
        actions,
        claims,
    };

    let tx_hash = Sha256::digest(&psio::to_pssz(&tx));
    let proofs = tx
        .claims
        .iter()
        .map(|claim| HostCrypto::sign(&tx_hash, &claim.rawData))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SignedTransaction {
        transaction: psio::pssz::Nested::new(&tx).unwrap(),
        proofs,
        subjectiveData: None,
    })
}

pub(crate) fn mint(app: &str, user: &str, claim: Option<&Claim>) -> Result<String, Error> {
    let transact = Client::get_app_url(&psibase::services::transact::SERVICE.to_string());

    let root_host: String =
        serde_json::from_str(&http::get_json(format!("{transact}/common/rootdomain"))?)
            .map_err(|_| BadResponse("Failed to deserialize rootdomain"))?;
    let signed = signed_login(app, user, root_host, claim)?;

    let reply = http::post_bytes(format!("{transact}/login"), psio::to_pssz(&signed))?;
    serde_json::from_str::<LoginReply>(&reply)
        .map(|reply| reply.access_token)
        .map_err(|_| BadResponse("Failed to deserialize login reply").into())
}
