use crate::bindings::exports::accounts::plugin::api::{Guest as API, *};
use crate::bindings::host::http::api::post_graphql_get_json;
use crate::plugin::AccountsPlugin;

impl API for AccountsPlugin {
    fn graphql(query: String) -> Result<String, Error> {
        post_graphql_get_json(&query)
    }
}
