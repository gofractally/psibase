use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;

mod adopt;
mod errors;
mod helpers;
mod import;
mod kept_token;
mod node_own;
mod passed_over;
mod session;
mod sign_out;

use errors::ErrorType::NotConnected;
use helpers::*;

use bindings::exports::host::login::admin::{Credential, Guest as Admin};
use bindings::exports::host::login::api::Guest as Api;
use bindings::host::accounts::admin as HostAccounts;
use bindings::host::client::api as Client;
use bindings::host::prompt::api as Prompt;
use bindings::host::types::types::Error;

struct HostLogin;

impl Api for HostLogin {
    fn login(user: String) -> Result<(), Error> {
        // NOT FOR AN APP: an app's own page (or its plugin) could otherwise
        // enter the app as any account it was ever entered as, with no
        // question: after the visitor logged out of it (logging out keeps
        // the connection), or in place of the account they chose. Who an
        // app is entered as changes only by the visitor's word, on the
        // supervisor's own pages (gofractally/psibase#2390); an app asks
        // for a switch through the library's `switchTo`.
        check_caller(&["supervisor", HOST_APP], "login@host:login/api");
        let app = Client::get_active_app();

        if app != Client::get_receiver() && !HostAccounts::get_connected_apps(&user).contains(&app)
        {
            return Err(NotConnected(user).into());
        }

        session::login(&user, &app)
    }

    fn logout() -> Result<(), Error> {
        let app = get_assert_top_level_app("logout", &["supervisor"])?;
        session::logout(&app)
    }

    fn disconnect(account: String) -> Result<(), Error> {
        let app = get_assert_top_level_app("disconnect", &[Client::get_receiver().as_str()])?;
        if HostAccounts::get_connected_accounts(&app).contains(&account) {
            session::disconnect(&account, &app)?;
        }
        Ok(())
    }

    fn connect_account() -> Result<(), Error> {
        get_assert_top_level_app("connect_account", &[])?;
        Prompt::prompt("connect", None);
        Ok(())
    }
}

impl Admin for HostLogin {
    fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
        check_caller(&[HOST_APP], "import-existing@host:login/admin");
        import::import_existing(credentials)
    }

    fn adopt_account(account: String, private_key: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "adopt-account@host:login/admin");
        import::adopt_account(account, private_key, &Client::get_active_app())
    }

    fn adopt_account_for(app: String, account: String, private_key: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "adopt-account-for@host:login/admin");
        import::adopt_account(account, private_key, &app)
    }

    fn adopt_vault_account_for(app: String, account: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "adopt-vault-account-for@host:login/admin");
        import::adopt_vault_account(account, &app)
    }

    fn known_accounts() -> Vec<String> {
        check_caller(&["supervisor"], "known-accounts@host:login/admin");
        import::known_accounts()
    }

    fn login_for(app: String, account: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "login-for@host:login/admin");
        import::login_for(&app, &account)
    }

    fn logout_for(app: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "logout-for@host:login/admin");
        session::logout(&app)
    }

    fn forget_passed_over_for(app: String, token: String) -> bool {
        check_caller(&["supervisor"], "forget-passed-over-for@host:login/admin");
        session::forget_passed_over(&app, &token)
    }

    fn forget_account(account: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "forget-account@host:login/admin");
        session::forget_account(&account)
    }

    fn login_to_app(user: String, app: String) -> Result<(), Error> {
        check_caller(&[HOST_APP], "login-to-app@host:login/admin");
        session::login(&user, &app)
    }

    fn logout(app: String) -> Result<(), Error> {
        check_caller(&[HOST_APP], "logout@host:login/admin");
        session::logout(&app)
    }

    fn connect(account: String, app: String) {
        check_caller(&[HOST_APP], "connect@host:login/admin");
        HostAccounts::connect(&account, &app);
    }

    fn disconnect(account: String, app: String) -> Result<(), Error> {
        check_caller(&["accounts", HOST_APP], "disconnect@host:login/admin");
        session::disconnect(&account, &app)
    }

    fn get_connected_accounts(app: String) -> Vec<String> {
        // The supervisor too: its sign-in page switches an app to one of
        // the accounts the app has already been entered as without asking
        // again, and has to know which those are.
        check_caller(
            &["accounts", HOST_APP, "supervisor"],
            "get-connected-accounts@host:login/admin",
        );
        HostAccounts::get_connected_accounts(&app)
    }

    fn add_connected_app(user: String, app: String) {
        check_caller(&[HOST_APP], "add-connected-app@host:login/admin");
        HostAccounts::add_connected_app(&user, &app);
    }

    fn remove_connected_app(user: String, app: String) {
        check_caller(&[HOST_APP], "remove-connected-app@host:login/admin");
        HostAccounts::remove_connected_app(&user, &app);
    }

    fn get_connected_apps(user: String) -> Vec<String> {
        check_caller(&[HOST_APP], "get-connected-apps@host:login/admin");
        HostAccounts::get_connected_apps(&user)
    }
}

bindings::export!(HostLogin with_types_in bindings);
