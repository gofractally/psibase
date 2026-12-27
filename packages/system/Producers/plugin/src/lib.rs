use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

use crate::bindings::host::client::api as Client;

use psibase::services::auth_sig::SubjectPublicKeyInfo;

use host::http::api::post_graphql_get_json;
use host::types::types::Error;
use transact::plugin::api::add_action_to_transaction;

use exports::producers::plugin::api::Guest as Api;
use exports::producers::plugin::authorized::Guest as Authorized;
use producers::plugin::types::*;

use psibase::services;
use psio::pssz::BoundedList;
use serde::Deserialize;
use services::producers::action_structs as Actions;
use services::producers::Change;

mod errors;
use errors::ErrorType::*;

struct ProducersPlugin;

/// The producers in force, as the query side answers them in text.
/// That service's own test holds this text to its answer
/// (query-service/src/tests.rs, Q18): when it changes here it changes
/// there.
const PRODUCERS: &str = "{ network { producers { account } } }";

#[derive(Deserialize)]
struct Seat {
    account: String,
}

#[derive(Deserialize)]
struct Network {
    producers: Vec<Seat>,
}

#[derive(Deserialize)]
struct ProducersData {
    network: Option<Network>,
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
}

#[derive(Deserialize)]
struct ProducersResponse {
    data: Option<ProducersData>,
    #[serde(default)]
    errors: Vec<Refusal>,
}

/// The accounts of the producers in force, out of the query side's
/// answer. A refusal (the service answers an account that is signed in,
/// and nobody else) is the service's own words, never an empty set: with
/// an empty set every name wanted would be proposed as new, those that
/// produce already among them, and nobody would be proposed for removal.
fn producers_in(response: &str) -> Result<Vec<String>, String> {
    let response: ProducersResponse =
        serde_json::from_str(response).map_err(|error| error.to_string())?;
    match response.data.and_then(|data| data.network) {
        Some(network) => Ok(network
            .producers
            .into_iter()
            .map(|seat| seat.account)
            .collect()),
        None => Err(response
            .errors
            .into_iter()
            .next()
            .map(|refusal| refusal.message)
            .unwrap_or_else(|| "the producers were not answered".to_string())),
    }
}

/// What `change-producers` proposes: the names to add, in the order
/// given, and the producers to remove, in their order. A name given twice
/// is added once.
fn producer_changes(current: &[String], wanted: &[String]) -> (Vec<String>, Vec<String>) {
    let mut add: Vec<String> = Vec::new();
    for name in wanted {
        if !current.contains(name) && !add.contains(name) {
            add.push(name.clone());
        }
    }
    let remove = current
        .iter()
        .filter(|name| !wanted.contains(name))
        .cloned()
        .collect();
    (add, remove)
}

fn parse_account(name: &str) -> Result<psibase::AccountNumber, Error> {
    if name.is_empty() {
        return Err(InvalidAccount(name).into());
    }
    psibase::AccountNumber::from_exact(name).map_err(|_| InvalidAccount(name).into())
}

impl ProducersPlugin {
    /// The names of the producers of the current consensus
    fn current_producers() -> Result<Vec<String>, Error> {
        let response = post_graphql_get_json(PRODUCERS)?;
        producers_in(&response).map_err(|why| InvalidResponse(why).into())
    }

    /// Adds to the transaction the sender's proposal of `change`
    /// (`producers.propose`, gofractally/psibase#2484): the producers
    /// decide a change of their set by the votes of their accounts, so
    /// the chain takes it from a producer in force and from nobody else.
    fn propose(change: Change) -> Result<(), Error> {
        add_action_to_transaction(
            <Actions::propose as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::propose { change }),
        )
    }

    /// The whole set `prods`, in this order, under BFT or else CFT.
    fn propose_set(bft: bool, prods: &[String]) -> Result<(), Error> {
        let mut producers = Vec::new();
        for name in prods {
            producers.push(parse_account(name)?);
        }
        Self::propose(Change::Set {
            bft,
            producers: BoundedList(producers),
        })
    }
}

impl Api for ProducersPlugin {
    fn set_cft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::propose_set(false, &prods)
    }

    fn set_bft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::propose_set(true, &prods)
    }

    fn set_producers(prods: Vec<String>) -> Result<(), Error> {
        // (the set `prods` in the form in force: what `change-producers`
        // proposes, one decision for each account that joins or leaves)
        Self::change_producers(prods)
    }

    fn add_producer(name: String) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::propose(Change::Admit(parse_account(&name)?))
    }

    fn remove_producer(name: String) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::propose(Change::Remove(parse_account(&name)?))
    }

    fn change_producers(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        let (add, remove) = producer_changes(&Self::current_producers()?, &prods);
        if add.is_empty() && remove.is_empty() {
            return Err(NothingToChange().into());
        }
        // Additions first: the set is never left without a producer.
        for name in &add {
            Self::propose(Change::Admit(parse_account(name)?))?;
        }
        for name in &remove {
            Self::propose(Change::Remove(parse_account(name)?))?;
        }
        Ok(())
    }

    fn register_candidate(endpoint: String, claim: ClaimType, proof: Vec<u8>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        let claim = match claim {
            ClaimType::PubkeyPem(pem) => {
                let spki: SubjectPublicKeyInfo =
                    serde_json::from_value(serde_json::Value::String(pem))
                        .map_err(|e| InvalidResponse(format!("Invalid PEM: {}", e)))?;

                psibase::Claim {
                    service: psibase::verifier_for(&spki.0)
                        .ok_or_else(|| InvalidResponse("Unsupported public key".to_string()))?,
                    rawData: spki.0.into(),
                }
            }
            ClaimType::Generic(claim) => psibase::Claim {
                service: claim.verify_service.parse().unwrap(),
                rawData: claim.raw_data.into(),
            },
        };

        add_action_to_transaction(
            <Actions::regCandidate as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::regCandidate {
                endpoint,
                claim,
                proof: proof.into(),
            }),
        )
    }

    fn unregister_candidate() {
        assert!(Client::get_sender() == "config");
        add_action_to_transaction(
            <Actions::unregCand as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::unregCand {}),
        )
        .unwrap();
    }

    fn set_max_prods(max_prods: u8) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::propose(Change::MaxProducers(max_prods))
    }
}

impl Authorized for ProducersPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        post_graphql_get_json(&query)
    }
}

bindings::export!(ProducersPlugin with_types_in bindings);
