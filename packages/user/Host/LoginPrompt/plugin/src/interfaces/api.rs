use crate::auth_service;
use crate::bindings::auth_sig::plugin as AuthSig;
use crate::bindings::exports::host::login_prompt::api::{Credential, Guest as Api};
use crate::bindings::host::{
    accounts::api as HostAccountsApi, client::api as Client, login::admin as HostLoginAdmin,
    types::types::Error,
};
use crate::bindings::invite::plugin::redemption as Invites;
use crate::errors::ErrorType;
use crate::import;
use crate::plugin::LoginPrompt;
use crate::HOST_APP;

impl Api for LoginPrompt {
    fn can_create_account() -> bool {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        if HostAccountsApi::is_logged_in() {
            return true;
        }

        if let Some(can_create_account) = Invites::get_active_invite() {
            return can_create_account;
        }

        false
    }

    fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
        assert_eq!(Client::get_sender(), Client::get_receiver());
        import::import_existing(credentials)
    }

    fn create_account(account_name: String) -> Result<String, Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        let private_key;

        if HostAccountsApi::is_logged_in() {
            private_key = AuthSig::actions::create_account(&account_name)?;
        } else if Invites::get_active_invite().unwrap_or(false) {
            private_key = Invites::create_new_account(&account_name);
        } else {
            return Err(ErrorType::CannotCreateAccount().into());
        }

        Ok(private_key)
    }

    fn connect_account(account: String) -> Result<(), Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        // The account must already have been imported
        assert!(HostLoginAdmin::get_connected_accounts(HOST_APP).contains(&account));

        let app = Client::get_active_app();
        if !HostLoginAdmin::resume_for(&app, &account, true) {
            match auth_service::login_claim(&account) {
                Ok(claim) => HostLoginAdmin::login_to_app(&account, &app, claim.as_ref())?,
                Err(e) if !HostLoginAdmin::resume_for(&app, &account, false) => return Err(e),
                Err(_) => {}
            }
        }

        if Invites::get_active_invite().is_some() {
            Invites::accept();
        }
        Ok(())
    }
}
