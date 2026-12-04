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

use psibase::account;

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

    fn set_consensus_internal(consensus_data: psibase::ConsensusData) -> Result<(), Error> {
        let set_consensus = Actions::setConsensus {
            consensus: consensus_data,
        };

        add_action_to_transaction(<Actions::setConsensus as psio::interface::Method>::NAME, &psio::to_pssz(&set_consensus))
    }
}

impl Api for ProducersPlugin {
    fn set_cft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::set_consensus_internal(psibase::ConsensusData::CftConsensus(psibase::CftConsensus {
            producers: Self::lookup_candidates(&prods)?,
        }))
    }

    fn set_bft_consensus(prods: Vec<String>) -> Result<(), Error> {
        assert!(Client::get_sender() == "config");
        Self::set_consensus_internal(psibase::ConsensusData::BftConsensus(psibase::BftConsensus {
            producers: Self::lookup_candidates(&prods)?,
        }))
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

    fn register_candidate(endpoint: String, claim: ClaimType) -> Result<(), Error> {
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
            &psio::to_pssz(&Actions::regCandidate { endpoint, claim }),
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
            &psio::to_pssz(&Actions::setMaxProds { maxProds: max_prods }),
        )
    }
}

impl Authorized for ProducersPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        post_graphql_get_json(&query)
    }
}

bindings::export!(ProducersPlugin with_types_in bindings);
