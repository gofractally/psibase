use crate::bindings::auth_sig::plugin as AuthSig;
use crate::bindings::host::accounts::admin as HostAccounts;
use crate::bindings::host::crypto::keyvault as HostCrypto;
use crate::bindings::host::types::types::{Claim, Error};
use crate::errors::ErrorType::UnknownAccount;
use crate::helpers::HOST_APP;
use crate::session;

/// Adopts an account whose active key the key vault holds already. Nothing is
/// stored unless the login, which that key signs, succeeds.
pub fn adopt_vault_account(account: String, app: &str, claim: Option<&Claim>) -> Result<(), Error> {
    session::mint(&account, app, claim)?;
    HostAccounts::connect(&account, HOST_APP);
    Ok(())
}

/// The accounts known to this device
pub fn known_accounts() -> Vec<String> {
    HostAccounts::get_connected_accounts(HOST_APP)
}

fn is_known(account: &str) -> bool {
    known_accounts().iter().any(|known| known == account)
}

/// Logs a known account in to `app` and connects the two. Nothing changes
/// if the login fails.
pub fn login_for(app: &str, account: &str, claim: Option<&Claim>) -> Result<(), Error> {
    if !is_known(account) {
        return Err(UnknownAccount(account.to_string()).into());
    }
    session::login(account, app, claim)
}

pub fn resume_for(app: &str, account: &str, recent: bool) -> bool {
    is_known(account)
        && if recent {
            session::resume_recent(account, app)
        } else {
            session::resume_live(account, app)
        }
}

/// Removes an account, and the key stored for it, from this device.
pub fn forget_account(account: &str) {
    if !is_known(account) {
        return;
    }
    // Out of every app first: a logout needs nothing that is removed below.
    for app in HostAccounts::get_connected_apps(account) {
        session::disconnect(account, &app);
    }
    session::disconnect(account, HOST_APP);

    // The key that is stored is the one for the account's active key, as the
    // chain has it now. If that cannot be found out (the account is gone, or
    // the node cannot be reached), the account is forgotten all the same.
    if let Ok(Some(public_key)) = AuthSig::queries::get_pubkey(account) {
        if let Ok(der) = HostCrypto::to_der(&public_key) {
            let _ = HostCrypto::delete_key(&der);
        }
    }
}
