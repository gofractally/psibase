#[allow(warnings)]
mod bindings;

mod db;
mod errors;
mod helpers;
mod import;
use db::{apps_table::AppsTable, user_table::UserTable};
/// App id for Host plugins and UI (no on-chain service).
pub(crate) const HOST_APP: &str = "host";
/// The token wallet, the one app that may ask `entered-as-me`.
pub(crate) const WALLET_APP: &str = "tokens2";
use errors::ErrorType::Unauthorized;
use errors::ErrorType::NotConnected;
use helpers::*;

use bindings::exports::host::accounts::active_app::Guest as ActiveApp;
use bindings::exports::host::accounts::admin::{Credential, Guest as Admin};
use bindings::exports::host::accounts::api::Guest as API;
use bindings::host::client::api as Client;
use bindings::host::prompt::api as Prompt;
use bindings::host::types::types::Error;

struct HostAccounts;

impl API for HostAccounts {
    fn is_logged_in() -> bool {
        Self::get_current_user().is_some()
    }

    fn get_current_user() -> Option<String> {
        AppsTable::new(&Client::get_active_app()).get_logged_in_user()
    }
}

impl ActiveApp for HostAccounts {
    fn login(user: String) -> Result<(), Error> {
        let app = get_assert_top_level_app("login", &[])?;

        if app != Client::get_receiver()
            && !UserTable::new(&user).get_connected_apps().contains(&app)
        {
            return Err(NotConnected(user).into());
        }

        AppsTable::new(&app).login(&user)
    }

    fn logout() -> Result<(), Error> {
        let app = get_assert_top_level_app("logout", &["supervisor"])?;
        AppsTable::new(&app).logout();
        Ok(())
    }

    fn disconnect(account: String) -> Result<(), Error> {
        let app = get_assert_top_level_app("disconnect", &[Client::get_receiver().as_str()])?;
        let apps_table = AppsTable::new(&app);

        if apps_table.get_connected_accounts().contains(&account) {
            apps_table.disconnect(&account);
        }
        Ok(())
    }

    fn get_connected_accounts() -> Result<Vec<String>, Error> {
        let app = get_assert_top_level_app("get_connected_accounts", &["supervisor"])?;
        Ok(AppsTable::new(&app).get_connected_accounts())
    }

    fn connect_account() -> Result<(), Error> {
        get_assert_top_level_app("connect_account", &[])?;

        Prompt::prompt("connect", None);

        Ok(())
    }

    fn entered_as_me(app: String) -> Result<bool, Error> {
        // The wallet's own page asks, and nobody for it: not another app's
        // page, and not the wallet's plugin when another app's page called
        // it (the caller has to be the app the user is looking at).
        let asking = get_assert_top_level_app("entered_as_me", &[])?;
        if asking != WALLET_APP {
            return Err(Unauthorized("only the token wallet's own page asks whether an app is entered as its user").into());
        }
        // Nobody signed in at the wallet: no. The wallet itself: not a
        // question (it is not another app).
        let Some(me) = AppsTable::new(&asking).get_logged_in_user() else {
            return Ok(false);
        };
        Ok(app != asking && AppsTable::new(&app).get_logged_in_user().is_some_and(|user| user == me))
    }
}

impl Admin for HostAccounts {
    fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
        check_caller(
            &[HOST_APP, "homepage"],
            "import-existing@host:accounts/admin",
        );
        import::import_existing(credentials)
    }

    fn adopt_account(account: String, private_key: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "adopt-account@host:accounts/admin");
        import::adopt_account(account, private_key, &Client::get_active_app())
    }

    fn adopt_account_for(app: String, account: String, private_key: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "adopt-account-for@host:accounts/admin");
        import::adopt_account(account, private_key, &app)
    }

    fn known_accounts() -> Vec<String> {
        check_caller(&["supervisor"], "known-accounts@host:accounts/admin");
        import::known_accounts()
    }

    fn login_for(app: String, account: String) -> Result<(), Error> {
        check_caller(&["supervisor"], "login-for@host:accounts/admin");
        import::login_for(&app, &account)
    }

    fn logout_for(app: String) {
        check_caller(&["supervisor"], "logout-for@host:accounts/admin");
        AppsTable::new(&app).logout();
    }

    fn forget_account(account: String) {
        check_caller(&["supervisor"], "forget-account@host:accounts/admin");
        import::forget_account(&account);
    }

    fn login(user: String, app: String) -> Result<(), Error> {
        check_caller(&[HOST_APP], "login@host:accounts/admin");
        AppsTable::new(&app).login(&user)
    }

    fn logout(app: String) {
        check_caller(&[HOST_APP], "logout@host:accounts/admin");
        AppsTable::new(&app).logout();
    }

    fn connect(account: String, app: String) {
        check_caller(&[HOST_APP], "connect@host:accounts/admin");
        AppsTable::new(&app).connect(&account);
    }

    fn disconnect(account: String, app: String) {
        check_caller(
            &["accounts", HOST_APP],
            "disconnect@host:accounts/admin",
        );
        AppsTable::new(&app).disconnect(&account);
    }

    fn get_connected_accounts(app: String) -> Vec<String> {
        // The supervisor too: its sign-in page switches an app to one of
        // the accounts the app has already been entered as without asking
        // again, and has to know which those are.
        check_caller(
            &["accounts", HOST_APP, "supervisor"],
            "get-connected-accounts@host:accounts/admin",
        );
        AppsTable::new(&app).get_connected_accounts()
    }

    fn add_connected_app(user: String, app: String) {
        check_caller(&[HOST_APP], "add-connected-app@host:accounts/admin");
        UserTable::new(&user).add_connected_app(&app);
    }

    fn remove_connected_app(user: String, app: String) {
        check_caller(&[HOST_APP], "remove-connected-app@host:accounts/admin");
        UserTable::new(&user).remove_connected_app(&app);
    }

    fn get_connected_apps(user: String) -> Vec<String> {
        check_caller(&[HOST_APP], "get-connected-apps@host:accounts/admin");
        UserTable::new(&user).get_connected_apps()
    }
}

bindings::export!(HostAccounts with_types_in bindings);
