use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
mod errors;
mod interfaces;
mod invited;
mod plugin;
mod remove_account;

pub(crate) const HOST_APP: &str = "host";

use plugin::LoginPrompt;

psibase::define_trust! {
    descriptions {
        Low => "",
        Medium => "",
        High => "",
    }
    functions {
        Max => [remove_account, get_all_accounts],
    }
}

bindings::export!(LoginPrompt with_types_in bindings);
