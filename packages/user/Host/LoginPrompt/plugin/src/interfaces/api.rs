use crate::bindings::auth_sig::plugin as AuthSig;
use crate::bindings::exports::host::login_prompt::api::{Credential, Guest as Api};
use crate::bindings::host::{
    accounts::api as HostAccountsApi, client::api as Client, login::admin as HostLoginAdmin,
    types::types::Error,
};
use crate::bindings::invite::plugin::redemption as Invites;
use crate::errors::ErrorType;
use crate::invited::{self, Prompt};
use crate::plugin::LoginPrompt;
use crate::HOST_APP;

/// WHAT THE EXPORTS THAT SIGN IN, OR LOOK AT THE ACTIVE INVITE, ASK
/// (invited.rs has what they answer and the order they act in): the host's
/// plugins, the auth-sig plugin and the invite plugin. A failure of any of
/// them is handed up as it was said.
struct Live;

impl Prompt for Live {
    type Failed = Error;

    fn is_logged_in(&mut self) -> bool {
        HostAccountsApi::is_logged_in()
    }

    fn active_invite(&mut self) -> Result<Option<bool>, Error> {
        Invites::get_active_invite()
    }

    fn create_as_user(&mut self, name: &str) -> Result<String, Error> {
        AuthSig::actions::create_account(name)
    }

    fn create_with_invite(&mut self, name: &str) -> Result<String, Error> {
        Invites::create_new_account(name)
    }

    fn cannot_create(&mut self) -> Error {
        ErrorType::CannotCreateAccount().into()
    }

    fn connect(&mut self, account: &str) {
        HostLoginAdmin::add_connected_app(account, &Client::get_active_app());
    }

    fn log_in(&mut self, account: &str) -> Result<(), Error> {
        HostLoginAdmin::login_to_app(account, &Client::get_active_app())
    }

    fn disconnect(&mut self, account: &str) {
        HostLoginAdmin::remove_connected_app(account, &Client::get_active_app());
    }

    fn nobody_to_accept(&mut self) -> Error {
        ErrorType::NobodyToAccept().into()
    }

    fn accept_invite(&mut self) -> Result<(), Error> {
        Invites::accept()
    }
}

impl Api for LoginPrompt {
    fn can_create_account() -> Result<bool, Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        invited::can_create_account(&mut Live)
    }

    fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
        assert_eq!(Client::get_sender(), Client::get_receiver());
        HostLoginAdmin::import_existing(&credentials)
    }

    fn create_account(account_name: String) -> Result<String, Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        invited::create_account(&mut Live, &account_name)
    }

    fn connect_account(account: String) -> Result<(), Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        // The account must already have been imported
        assert!(HostLoginAdmin::get_connected_accounts(HOST_APP).contains(&account));

        invited::connect_account(&mut Live, &account)
    }

    fn accept_invite() -> Result<(), Error> {
        assert_eq!(Client::get_sender(), Client::get_receiver());

        invited::accept_invite(&mut Live)
    }
}
