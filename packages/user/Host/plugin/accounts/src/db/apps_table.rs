use crate::bindings::host::db::store::{Bucket, Database, DbMode, StorageDuration};

// User logged into each app; persistent so the login survives page loads.
// The bucket's name, its key (the app) and its value (the account's name as UTF-8) are
// mirrored by the read-only reader in
// packages/user/Supervisor/ui/src/host/token-reader.ts: change both or neither.
pub(crate) fn logged_in_user_table() -> Bucket {
    Bucket::new(
        Database {
            mode: DbMode::NonTransactional,
            duration: StorageDuration::Persistent,
        },
        "logged_in_user",
    )
}

// Accounts connected to each app; persistent so connections survive sessions
// The bucket's name, its key (the app) and its value (`psio::to_pssz` of `ConnectedAccounts`
// below: one member, a list of names) are mirrored by the read-only reader in
// packages/user/Supervisor/ui/src/host/session-reader.ts (the name in token-reader.ts beside
// it), which reads the record strictly: change both or neither. A member added to
// `ConnectedAccounts` makes that reader answer nothing until it is taught the new layout.
pub(crate) fn connected_accounts_table() -> Bucket {
    Bucket::new(
        Database {
            mode: DbMode::NonTransactional,
            duration: StorageDuration::Persistent,
        },
        "connected_accounts",
    )
}

#[derive(Default, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText)]
struct ConnectedAccounts {
    accounts: Vec<String>,
}

impl ConnectedAccounts {
    pub(crate) fn add(&mut self, account: &str) {
        if self.accounts.contains(&account.to_string()) {
            return;
        }

        self.accounts.push(account.to_string());
    }

    pub(crate) fn remove(&mut self, account: &str) {
        if let Some(idx) = self.accounts.iter().position(|a| a.as_str() == account) {
            self.accounts.swap_remove(idx);
        }
    }
}

// A database with a separate namespace for each app within the `host` namespace
pub struct AppsTable {
    app: String,
}
impl AppsTable {
    pub(crate) fn new(app: &str) -> Self {
        Self {
            app: app.to_string(),
        }
    }

    pub(crate) fn get_logged_in_user(&self) -> Option<String> {
        logged_in_user_table()
            .get(&self.app)
            .map(|a| String::from_utf8(a).unwrap())
    }

    pub(crate) fn set_logged_in_user(&self, user: &str) {
        logged_in_user_table().set(&self.app, user.as_bytes());
    }

    pub(crate) fn clear_logged_in_user(&self) -> Option<String> {
        let previous = self.get_logged_in_user();
        logged_in_user_table().delete(&self.app);
        previous
    }

    pub(crate) fn revoke_login(&self, user: &str) -> bool {
        if self.get_logged_in_user().as_deref() != Some(user) {
            return false;
        }
        logged_in_user_table().delete(&self.app);
        true
    }

    pub(crate) fn connect(&self, user: &str) {
        let connected_accounts = connected_accounts_table().get(&self.app);
        let mut connected_accounts = connected_accounts
            .map(|c| psio::from_pssz::<ConnectedAccounts>(&c).unwrap())
            .unwrap_or_default();
        connected_accounts.add(user);

        connected_accounts_table().set(&self.app, &psio::to_pssz(&connected_accounts));
    }

    pub(crate) fn disconnect(&self, user: &str) {
        let connected_accounts = connected_accounts_table().get(&self.app);
        let mut connected_accounts = connected_accounts
            .map(|c| psio::from_pssz::<ConnectedAccounts>(&c).unwrap())
            .unwrap_or_default();
        connected_accounts.remove(user);

        connected_accounts_table().set(&self.app, &psio::to_pssz(&connected_accounts));
    }

    pub(crate) fn get_connected_accounts(&self) -> Vec<String> {
        let connected_accounts = connected_accounts_table().get(&self.app);
        connected_accounts
            .map(|c| psio::from_pssz::<ConnectedAccounts>(&c).unwrap())
            .unwrap_or_default()
            .accounts
    }
}
