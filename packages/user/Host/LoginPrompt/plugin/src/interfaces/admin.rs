use crate::bindings::exports::host::login_prompt::admin::Guest as Admin;
use crate::bindings::host::login::admin as HostLoginAdmin;
use crate::bindings::host::types::types::Error;
use crate::plugin::LoginPrompt;
use crate::remove_account::{self, Login};
use crate::trust::*;
use crate::HOST_APP;

/// host:login, as `remove_account` asks for it.
struct Live;

impl Login for Live {
    type Failed = Error;

    fn connected_apps(&mut self, account: &str) -> Vec<String> {
        HostLoginAdmin::get_connected_apps(account)
    }

    fn disconnect(&mut self, account: &str, app: &str) -> Result<(), Error> {
        HostLoginAdmin::disconnect(account, app)
    }
}

impl Admin for LoginPrompt {
    fn remove_account(account: String) -> Result<(), Error> {
        assert_authorized(FunctionName::remove_account).unwrap();

        remove_account::remove_account(&mut Live, &account, HOST_APP)
    }

    fn get_all_accounts() -> Vec<String> {
        assert_authorized_with_whitelist(FunctionName::get_all_accounts, vec!["supervisor".into()])
            .unwrap();
        HostLoginAdmin::get_connected_accounts(HOST_APP)
    }
}
