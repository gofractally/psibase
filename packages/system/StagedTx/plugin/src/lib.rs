#[allow(warnings)]
mod bindings;

use bindings::*;

use exports::staged_tx::plugin::{
    authorized::Guest as Authorized, proposer::Guest as Proposer, respondent::Guest as Respondent,
};
use host::http::api as Server;
use host::types::types::Error;

use psibase::Checksum256;
use staged_tx::action_structs::*;
use transact::plugin::api::add_action_to_transaction;

use serde::{Deserialize, Serialize};

use crate::trust::*;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "
            - Accept staged transactions
            - Reject staged transactions

        Warning: This will grant the caller the ability to accept/reject transactions on your behalf! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [execute],
        Low => [],
        High => [accept, reject, remove],
        Max => [],
    }
}

#[derive(Deserialize, Serialize)]
struct StagedTxDetails {
    data: StagedTxData,
}

#[derive(Deserialize, Serialize)]
struct StagedTxData {
    details: StagedTxDetailsInner,
}

#[derive(psio::JsonText, psio::Serde)]
#[serde(rename_all = "camelCase")]
struct StagedTxDetailsInner {
    txid: Checksum256,
    propose_block: u32,
    propose_date: String,
    proposer: String,
    action_list: ActionList,
}

#[derive(psio::JsonText, psio::Serde)]
struct ActionList {
    actions: Vec<ActionDetails>,
}

#[derive(psio::JsonText, psio::Serde)]
struct ActionDetails {
    sender: String,
    service: String,
    method: String,
    #[serde(rename = "rawData")]
    raw_data: String,
}

fn get_staged_txid(id: u32) -> Result<Checksum256, Error> {
    let query = format!(
        r#"query {{
            details(id: {id}) {{
                txid
                proposeBlock
                proposeDate
                proposer
                actionList {{
                    actions {{
                        sender
                        service
                        method
                        rawData
                    }}
                }}
            }}
        }}"#,
        id = id
    );

    // (A read that failed is that failure, as the host said it: an answer
    // that is not 2xx is one. It does not stop the plugin.)
    let details = Server::post_graphql_get_json(&query)?;
    let details = serde_json::from_str::<StagedTxDetails>(&details).unwrap();
    Ok(details.data.details.txid)
}

struct StagedTxPlugin;

impl Proposer for StagedTxPlugin {
    fn remove(id: u32) -> Result<(), Error> {
        assert_authorized(FunctionName::remove)?;
        add_action_to_transaction(
            <remove as psio::interface::Method>::NAME,
            &psio::to_pssz(&remove {
                id,
                txid: get_staged_txid(id)?,
            }),
        )
    }
}

impl Respondent for StagedTxPlugin {
    fn accept(id: u32) -> Result<(), Error> {
        assert_authorized_with_whitelist(
            FunctionName::accept,
            vec!["config".into(), "workshop".into()],
        )?;

        add_action_to_transaction(
            <accept as psio::interface::Method>::NAME,
            &psio::to_pssz(&accept {
                id,
                txid: get_staged_txid(id)?,
            }),
        )
    }

    fn reject(id: u32) -> Result<(), Error> {
        assert_authorized_with_whitelist(
            FunctionName::reject,
            vec!["config".into(), "workshop".into()],
        )?;

        add_action_to_transaction(
            <reject as psio::interface::Method>::NAME,
            &psio::to_pssz(&reject {
                id,
                txid: get_staged_txid(id)?,
            }),
        )
    }

    fn execute(id: u32) -> Result<(), Error> {
        assert_authorized(FunctionName::execute)?;
        add_action_to_transaction(
            <execute as psio::interface::Method>::NAME,
            &psio::to_pssz(&execute {
                id,
                txid: get_staged_txid(id)?,
            }),
        )
    }
}

impl Authorized for StagedTxPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        Server::post_graphql_get_json(&query)
    }
}

bindings::export!(StagedTxPlugin with_types_in bindings);
