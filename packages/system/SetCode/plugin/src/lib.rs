#[allow(warnings)]
mod bindings;

use bindings::*;
use exports::setcode::plugin::api::Guest as Api;
use exports::setcode::plugin::authorized::Guest as Authorized;
use host::http::api as Server;
use host::types::types::Error;
use psibase::services::setcode::action_structs::{setCode, stageCode};
use transact::plugin::api::add_action_to_transaction;

use crate::trust::*;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "
            - Set service code for accounts
            - Stage service code for accounts
        
        Warning: This grants the caller the ability to publish/update services to your account, which could be used to take control of your account! Make sure you completely trust the caller's legitimacy.
        ",
    }
    functions {
        None => [],
        Low => [],
        High => [set_service_code, stage_service_code],
    }
}

struct SetcodePlugin;

impl Api for SetcodePlugin {
    fn set_service_code(account: String, inflated_size: u32, code: Vec<u8>) {
        assert_authorized_with_whitelist(FunctionName::set_service_code, vec!["workshop".into()])
            .unwrap();

        add_action_to_transaction(
            <setCode as psio::interface::Method>::NAME,
            &psio::to_pssz(&setCode {
                service: account.parse().unwrap(),
                vmType: 0,
                vmVersion: 0,
                inflatedSize: inflated_size,
                code: code.into(),
            }),
        )
        .unwrap();
    }
    fn stage_service_code(account: String, id: u64, inflated_size: u32, code: Vec<u8>) {
        assert_authorized_with_whitelist(
            FunctionName::stage_service_code,
            vec!["workshop".into(), "packages".into()],
        )
        .unwrap();

        add_action_to_transaction(
            <stageCode as psio::interface::Method>::NAME,
            &psio::to_pssz(&stageCode {
                service: account.parse().unwrap(),
                id,
                vmType: 0,
                vmVersion: 0,
                inflatedSize: inflated_size,
                code: code.into(),
            }),
        )
        .unwrap();
    }
}

impl Authorized for SetcodePlugin {
    fn graphql(query: String) -> Result<String, Error> {
        Server::post_graphql_get_json(&query)
    }
}

bindings::export!(SetcodePlugin with_types_in bindings);
