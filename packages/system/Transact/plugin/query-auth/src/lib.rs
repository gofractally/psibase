#![allow(non_snake_case)]

use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod errors;
use errors::ErrorType::*;
mod sign_in;
#[path = "../../shared/signing_head.rs"]
mod signing_head;
#[path = "../../shared/user_auth.rs"]
mod user_auth;

use accounts::query::api as AccountsQuery;
use host::client::api::get_sender;
use host::http::api as Server;
use host::types::types::{self as HostTypes, BodyTypes, Error, PluginRef};
use transact::query_auth::hook_handlers::{on_user_auth_claim, on_user_auth_proof, Claim, Proof};

use exports::transact::query_auth::api::Guest as Api;

use psibase::{SignedTransaction, TimePointSec};
use serde::Deserialize;

struct TransactQueryAuth;

fn check_caller(allowed: &[&str], context: &str) {
    let app = get_sender();
    if !allowed.contains(&app.as_str()) {
        panic!("[{}] Unauthorized caller: {}", context, app);
    }
}

// AccountNumber's lenient parser maps malformed text to zero. A sender
// or service must have a canonical spelling and a non-null base account.
fn action_account(name: &str) -> Result<psibase::AccountNumber, Error> {
    let account =
        psibase::AccountNumber::from_exact(name).map_err(|_| InvalidActionAccount(name))?;
    if account.base().value == 0 {
        return Err(InvalidActionAccount(name).into());
    }
    Ok(account)
}

impl From<Claim> for psibase::Claim {
    fn from(claim: Claim) -> Self {
        psibase::Claim {
            service: claim.verify_service.parse().unwrap(),
            rawData: claim.raw_data,
        }
    }
}

/// The asks of `user_auth`, as this plugin makes them: `accounts` for the
/// auth service, and that service's plugin's hooks.
struct Chain;

impl user_auth::Asks for Chain {
    type Claim = Claim;
    type Proof = Proof;
    type Error = Error;

    fn auth_service(&mut self, user: &str) -> Result<String, Error> {
        AccountsQuery::get_account(user)?
            .map(|account| account.auth_service)
            .ok_or_else(|| AccountNotFound(user).into())
    }

    fn claim(&mut self, auth_service: &str, user: &str) -> Result<Option<Claim>, Error> {
        let plugin_ref = PluginRef::new(auth_service, "plugin", "transact-hook-user-auth");
        on_user_auth_claim(plugin_ref, user)
    }

    fn proof(
        &mut self,
        auth_service: &str,
        user: &str,
        tx_hash: &[u8; 32],
        claim: Option<&Claim>,
    ) -> Result<Option<Proof>, Error> {
        let plugin_ref = PluginRef::new(auth_service, "plugin", "transact-hook-user-auth");
        on_user_auth_proof(plugin_ref, user, tx_hash, claim)
    }
}

#[derive(Deserialize)]
struct LoginReply {
    access_token: String,
    #[allow(dead_code)]
    token_type: String,
}

impl Api for TransactQueryAuth {
    fn get_query_token(app: String, user: String) -> Result<String, Error> {
        check_caller(&["host"], "get-query-token@transact:query-auth/api");

        let root_host: String = serde_json::from_str(&Server::get_json("/common/rootdomain")?)
            .map_err(|_| BadResponse("Failed to deserialize rootdomain"))?;
        let (sender, service) = (action_account(&user)?, action_account(&app)?);

        let user_auth = user_auth::UserAuth::of(&mut Chain, &user)?;
        let claims: Vec<psibase::Claim> = user_auth
            .claim()
            .cloned()
            .into_iter()
            .map(Into::into)
            .collect();

        let now = chrono::Utc::now();
        let expiration =
            TimePointSec::from_chrono_floor(now + chrono::Duration::seconds(3)).unwrap();
        // A login is good once: the node refuses one it has already exchanged
        // for a token (gofractally/psibase#2390). Its expiry is a whole second,
        // so two logins of one account to one app made within the same second
        // were the same bytes, and the second was refused as a replay of the
        // first (seen where two frames of the supervisor each ask for a token:
        // a browser that keeps a frame's storage apart under each site). The
        // millisecond the login is made in goes into the action's data,
        // beside the host, so each login is its own. (The clock, not a
        // random number: while a call waits for the vault's signature it is
        // run again from the start and must build the same bytes that were
        // signed; the supervisor holds the plugins' clock still for that.)
        let made_at = (now.timestamp_millis() as u64 & 0xffff_ffff) as u32;

        // The budget for the claim's proof is counted under the pair of the
        // node's signing head, asked for only where there is a claim. No
        // head, or a limit that does not cover the signature: no sign-in is
        // made and nothing is signed. No pair is assumed here.
        let budget = sign_in::budget(claims.len(), || {
            signing_head::head_of(&Server::get_bytes(signing_head::ENDPOINT)?)
                .map_err(|why| Error::from(NoHead(why)))
        })?
        .ok_or_else(|| ProofLimit(signing_head::limit_does_not_cover(claims.len())))?;

        let tx = sign_in::transaction(
            sender, service, &root_host, made_at, expiration, claims, budget,
        );
        // (What a key signs for a transaction that names no block; not the
        // transaction's id.)
        let proofs: Vec<Vec<u8>> = user_auth
            .proof(&mut Chain, &sign_in::proof_input(&tx))?
            .into_iter()
            .map(|proof| proof.signature)
            .collect();
        let signed_tx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&tx).unwrap(),
            proofs,
            subjectiveData: None,
        };
        if signed_tx.proofs.len() != tx.claims.len() {
            return Err(ClaimProofMismatch.into());
        }

        let response = Server::post(&HostTypes::PostRequest {
            endpoint: "/login".to_string(),
            body: BodyTypes::Bytes(psio::to_pssz(&signed_tx)),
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
