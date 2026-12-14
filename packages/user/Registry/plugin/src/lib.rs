#[allow(warnings)]
mod bindings;
use bindings::*;

mod types;

use crate::trust::*;
use ::registry::action_structs::*;
use bindings::registry::plugin::types::AppMetadata;
use exports::registry::plugin::authorized::Guest as Authorized;
use exports::registry::plugin::developer::Guest as Developer;
use host::http::api as Server;
use host::types::types::Error;

use transact::plugin::api as Transact;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "
            - Set app metadata in registry
        ",
        High => "
            - Publish apps to registry
            - Unpublish apps from registry
        ",
    }
    functions {
        None => [],
        Low => [],
        Medium => [set_metadata],
        High => [publish, unpublish],
    }
}

struct RegistryPlugin;

impl Developer for RegistryPlugin {
    fn set_metadata(metadata: AppMetadata) {
        assert_authorized_with_whitelist(FunctionName::set_metadata, vec!["workshop".to_string()])
            .unwrap();

        Transact::add_action_to_transaction(
            <setMetadata as psio::interface::Method>::NAME,
            &psio::to_pssz(&setMetadata::from(metadata)),
        )
        .unwrap();
    }

    fn publish() {
        assert_authorized_with_whitelist(FunctionName::publish, vec!["workshop".to_string()])
            .unwrap();

        Transact::add_action_to_transaction(
            <publish as psio::interface::Method>::NAME,
            &psio::to_pssz(&publish {}),
        )
        .unwrap();
    }

    fn unpublish() {
        assert_authorized_with_whitelist(FunctionName::unpublish, vec!["workshop".to_string()])
            .unwrap();

        Transact::add_action_to_transaction(
            <unpublish as psio::interface::Method>::NAME,
            &psio::to_pssz(&unpublish {}),
        )
        .unwrap();
    }
}

impl Authorized for RegistryPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        Server::post_graphql_get_json(&query)
    }
}

bindings::export!(RegistryPlugin with_types_in bindings);
