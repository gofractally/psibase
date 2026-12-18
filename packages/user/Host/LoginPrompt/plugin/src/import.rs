use crate::auth_service;
use crate::bindings::exports::host::login_prompt::api::Credential;
use crate::bindings::host::login::admin as HostLoginAdmin;
use crate::bindings::host::types::types::Error;
use crate::HOST_APP;

fn import_credential(credential: &Credential) -> Result<(), Error> {
    auth_service::import_credential(&credential.account, &credential.key)?;
    HostLoginAdmin::connect(&credential.account, HOST_APP);
    Ok(())
}

pub fn import_existing(credentials: Vec<Credential>) -> Result<(), Vec<(String, Error)>> {
    let invalid_accounts: Vec<_> = credentials
        .into_iter()
        .filter_map(|credential| {
            import_credential(&credential)
                .err()
                .map(|e| (credential.account, e))
        })
        .collect();

    if invalid_accounts.is_empty() {
        Ok(())
    } else {
        Err(invalid_accounts)
    }
}
