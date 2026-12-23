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
use serde::Deserialize;
use services::producers::action_structs as Actions;

use psibase::Producer;

mod errors;
use errors::ErrorType::*;

struct ProducersPlugin;

#[derive(Deserialize)]
struct CandidateLookupClaim {
    service: String,
    #[serde(rename = "rawData")]
    raw_data: String,
}

#[derive(Deserialize)]
struct CandidateLookupCandidateInfo {
    account: String,
    claim: CandidateLookupClaim,
    /// The candidate's finality key, if it registered one
    /// (gofractally/psibase#2399)
    #[serde(default)]
    finality: Option<CandidateLookupClaim>,
}

#[derive(Deserialize)]
struct CandidateLookupResponse {
    #[serde(default)]
    data: CandidateLookupData,
}

#[derive(Default, Deserialize)]
struct CandidateLookupData {
    #[serde(rename = "candidatesInfo")]
    candidates_info: Vec<CandidateLookupCandidateInfo>,
}

#[derive(Deserialize)]
struct ProducerName {
    name: String,
}

#[derive(Deserialize)]
struct ProducersData {
    producers: Vec<ProducerName>,
}

#[derive(Deserialize)]
struct ProducersResponse {
    data: ProducersData,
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
    fn candidates_claims(
        accounts: &Vec<String>,
    ) -> Result<Vec<(String, psibase::Claim, Option<psibase::Claim>)>, Error> {
        let query = format!(
            r#"query {{
            candidatesInfo(names: [{names}]) {{
                account
                claim {{
                    service
                    rawData
                }}
                finality {{
                    service
                    rawData
                }}
            }}
        }}"#,
            names = accounts
                .iter()
                .map(|name| format!("\"{}\"", name))
                .collect::<Vec<_>>()
                .join(",")
        );

        let response = post_graphql_get_json(&query)?;
        let response: CandidateLookupResponse =
            serde_json::from_str(&response).map_err(|e| InvalidResponse(e.to_string()))?;
        let claims = response.data.candidates_info;

        if claims.len() != accounts.len() {
            return Err(InvalidResponse(format!("Some candidate(s) not found")).into());
        }

        let mut result: Vec<(String, psibase::Claim, Option<psibase::Claim>)> = vec![];
        for candidate_info in claims {
            let der_bytes = hex::decode(&candidate_info.claim.raw_data)
                .map_err(|e| InvalidResponse(format!("Invalid hex in candidate data: {}", e)))?;
            let spki = SubjectPublicKeyInfo(der_bytes);

            let claim = psibase::Claim {
                service: candidate_info.claim.service.parse().unwrap(),
                rawData: spki.0.into(),
            };

            // A producer's finality key is the one the candidate registered:
            // the service takes no other.
            let finality = match candidate_info.finality {
                None => None,
                Some(finality) => Some(psibase::Claim {
                    service: finality.service.parse().unwrap(),
                    rawData: hex::decode(&finality.raw_data)
                        .map_err(|e| {
                            InvalidResponse(format!("Invalid hex in candidate data: {}", e))
                        })?
                        .into(),
                }),
            };

            result.push((candidate_info.account, claim, finality));
        }

        Ok(result)
    }

    fn lookup_candidates(accounts: &Vec<String>) -> Result<Vec<psibase::Producer>, Error> {
        let account_claims = Self::candidates_claims(accounts)?;

        Ok(account_claims
            .into_iter()
            .map(|(account, auth, finality)| Producer {
                name: account.parse().unwrap(),
                auth,
                finality,
            })
            .collect())
    }

    /// The names of the producers of the current consensus
    fn current_producers() -> Result<Vec<String>, Error> {
        let response = post_graphql_get_json("query { producers { name } }")?;
        let response: ProducersResponse =
            serde_json::from_str(&response).map_err(|e| InvalidResponse(e.to_string()))?;
        Ok(response
            .data
            .producers
            .into_iter()
            .map(|p| p.name)
            .collect())
    }

    fn add_producer_action(name: &str) -> Result<(), Error> {
        add_action_to_transaction(
            <Actions::addProducer as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::addProducer {
                name: parse_account(name)?,
            }),
        )
    }

    fn remove_producer_action(name: &str) -> Result<(), Error> {
        add_action_to_transaction(
            <Actions::removeProducer as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::removeProducer {
                name: parse_account(name)?,
            }),
        )
    }

    fn set_consensus_internal(consensus_data: psibase::ConsensusData) -> Result<(), Error> {
        let set_consensus = Actions::setConsensus {
            consensus: consensus_data,
        };

        add_action_to_transaction(
            <Actions::setConsensus as psio::interface::Method>::NAME,
            &psio::to_pssz(&set_consensus),
        )
    }
}

impl Api for ProducersPlugin {
    fn set_cft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::set_consensus_internal(psibase::ConsensusData::CftConsensus(
            psibase::CftConsensus {
                producers: Self::lookup_candidates(&prods)?,
            },
        ))
    }

    fn set_bft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::set_consensus_internal(psibase::ConsensusData::BftConsensus(
            psibase::BftConsensus {
                producers: Self::lookup_candidates(&prods)?,
            },
        ))
    }

    fn set_producers(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        add_action_to_transaction(
            <Actions::setProducers as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::setProducers {
                producers: Self::lookup_candidates(&prods)?,
            }),
        )
    }

    fn add_producer(name: String) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::add_producer_action(&name)
    }

    fn remove_producer(name: String) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::remove_producer_action(&name)
    }

    fn change_producers(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        let (add, remove) = producer_changes(&Self::current_producers()?, &prods);
        if add.is_empty() && remove.is_empty() {
            return Err(NothingToChange().into());
        }
        // Additions first: the set is never left without a producer.
        for name in &add {
            Self::add_producer_action(name)?;
        }
        for name in &remove {
            Self::remove_producer_action(name)?;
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
        add_action_to_transaction(
            <Actions::setMaxProds as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::setMaxProds {
                maxProds: max_prods,
            }),
        )
    }
}

impl Authorized for ProducersPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        post_graphql_get_json(&query)
    }
}

bindings::export!(ProducersPlugin with_types_in bindings);
