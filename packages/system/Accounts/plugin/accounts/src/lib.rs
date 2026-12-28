use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
mod errors;
mod interfaces;
mod plugin;

use plugin::AccountsPlugin;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "",
    }
    functions {
        None => [],
        High => [],
        Max => [get_auth_services, preapprove_account, freeze, unfreeze],
    }
}

bindings::export!(AccountsPlugin with_types_in bindings);
