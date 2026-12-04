#![allow(non_snake_case)]
#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType::*;

use crate::bindings::host::client::api::get_sender;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::http::api as Server;
use crate::bindings::host::types::types::{self as HostTypes, BodyTypes, Claim, Error};

use exports::transact::query_auth::api::Guest as Api;

use psibase::fracpack::Pack;
use psibase::{Hex, SignedTransaction, Tapos, TimePointSec, Transaction};
use serde::Deserialize;
use sha2::{Digest, Sha256};

struct TransactQueryAuth;

fn check_caller(allowed: &[&str], context: &str) {
    let app = get_sender();
    if !allowed.contains(&app.as_str()) {
        panic!("[{}] Unauthorized caller: {}", context, app);
    }
}

impl From<Claim> for psibase::Claim {
    fn from(claim: Claim) -> Self {
        psibase::Claim {
            service: claim.verify_service.parse().unwrap(),
            rawData: Hex::from(claim.raw_data),
        }
    }
}

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
    #[allow(dead_code)]
    token_type: String,
}

impl Api for TransactQueryAuth {
    fn get_query_token(app: String, user: String, claim: Option<Claim>) -> Result<String, Error> {
        check_caller(&["host"], "get-query-token@transact:query-auth/api");

        let root_host: String = serde_json::from_str(&Server::get_json("/common/rootdomain")?)
            .map_err(|_| BadResponse("Failed to deserialize rootdomain"))?;

        let claims: Vec<psibase::Claim> = claim.into_iter().map(Into::into).collect();

        let actions = vec![psibase::Action {
            sender: user.parse().unwrap(),
            service: app.parse().unwrap(),
            method: psibase::MethodNumber::from("loginSys"),
            rawData: (root_host,).packed().into(),
        }];

        let expiration = TimePointSec::from(chrono::Utc::now() + chrono::Duration::seconds(3));
        let tapos = Tapos {
            expiration,
            refBlockSuffix: 0,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
        };

        let tx = Transaction {
            tapos,
            actions,
            claims,
        };
        let tx_hash = Sha256::digest(&tx.packed());
        let proofs: Vec<Hex<Vec<u8>>> = tx
            .claims
            .iter()
            .map(|c| HostCrypto::sign(&tx_hash, &c.rawData).map(Hex::from))
            .collect::<Result<_, _>>()?;
        let signed_tx = SignedTransaction {
            transaction: Hex::from(tx.packed()),
            proofs,
            subjectiveData: None,
        };

        let response = Server::post(&HostTypes::PostRequest {
            endpoint: "/login".to_string(),
            body: BodyTypes::Bytes(signed_tx.packed()),
        })?;

        match response {
            BodyTypes::Json(t) => serde_json::from_str::<LoginReply>(&t)
                .map(|reply| reply.access_token)
                .map_err(|_| BadResponse("Failed to deserialize login reply").into()),
            _ => Err(BadResponse("Invalid body type").into()),
        }
    }
}

bindings::export!(TransactQueryAuth with_types_in bindings);
