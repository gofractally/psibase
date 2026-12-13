#[allow(warnings)]
mod bindings;

use bindings::*;
use exports::branding::plugin::api::Guest as Api;
use exports::branding::plugin::queries::Guest as Queries;
use exports::branding::plugin::types::Logo;
use host::http::api as CommonServer;
use host::types::types::Error;
use transact::plugin::api::add_action_to_transaction;

use branding::action_structs as Actions;

use psibase::AccountNumber;

mod errors;
use errors::ErrorType;

fn assert_caller(allowed: &[&str], context: &str) {
    let sender = host::client::api::get_sender();
    assert!(
        allowed.contains(&sender.as_str()),
        "{} can only be called by {:?}",
        context,
        allowed
    );
}

struct BrandingPlugin;

impl Api for BrandingPlugin {
    fn set_network_name(name: String) {
        assert_caller(&["config"], "set_network_name");

        let _ = AccountNumber::from_exact(name.as_str()).expect("Network name invalid");

        let packed_network_name_args = psio::to_pssz(&Actions::setNetworkName { name });
        add_action_to_transaction(
            <Actions::setNetworkName as psio::interface::Method>::NAME,
            &packed_network_name_args,
        )
        .unwrap();
    }

    /// The logo is a file of the `branding` account's own files in the
    /// file store, which the branding service itself writes: this adds
    /// that service's own action (`setLogo`) and no other service's. What
    /// the image is, is read from its bytes here as it is on chain (the
    /// same words), so that what is not a logo is refused before anything
    /// is sent; what the caller says its type is decides nothing.
    fn set_logo(logo: Logo) -> Result<(), Error> {
        assert_caller(&["config"], "set_logo");

        if let Some(why) = branding::logo_refusal(&logo.content) {
            return Err(ErrorType::LogoRefused(why.to_string()).into());
        }

        add_action_to_transaction(
            <Actions::setLogo as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::setLogo {
                content: logo.content,
            }),
        )
    }

    fn remove_logo() -> Result<(), Error> {
        assert_caller(&["config"], "remove_logo");

        add_action_to_transaction(
            <Actions::removeLogo as psio::interface::Method>::NAME,
            &psio::to_pssz(&Actions::removeLogo {}),
        )
    }
}

#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct NetworkNameData {
    network_name: String,
}
#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct NetworkNameResponse {
    data: NetworkNameData,
}

impl Queries for BrandingPlugin {
    fn get_network_name() -> Result<String, Error> {
        let graphql_str = "query { networkName }";

        let netname_val = serde_json::from_str::<NetworkNameResponse>(
            &CommonServer::post_graphql_get_json(&graphql_str)
                .map_err(|err| ErrorType::QueryAuthError(err.to_string()))?,
        );

        let netname_val =
            netname_val.map_err(|err| ErrorType::QueryResponseParseError(err.to_string()))?;

        Ok(netname_val.data.network_name)
    }
}

bindings::export!(BrandingPlugin with_types_in bindings);
