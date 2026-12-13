//! What apps store in an account's files, and what they may: the pql door
//! of the file store's queries (`POST /pql`, `GET /pql-schema`; the answer
//! is pssz). The store's older queries are still GraphQL text at
//! `/graphql`; a text that is not in this schema goes there (the host's
//! rule for a service on its way from text to pql).
//!
//! Everything here is public, as an account's files are: which apps keep
//! something for an account, how many bytes, and the quota. What the files
//! hold is the app's to seal.

use ipfs::apps::APPS;
use ipfs::store;
use ipfs::tables::*;
use psibase::{AccountNumber, Table};

const IPFS: AccountNumber = ipfs::Wrapper::SERVICE;
/// The most apps one answer lists.
pub const MAX_APPS: usize = 100;

/// One app's folder in an account's files, and its grant.
#[derive(psio::GraphqlObject, Debug, Clone, PartialEq, Eq)]
pub struct AppFolder {
    pub app: String,
    /// The app may write now: the account granted it, or the network's
    /// default for this app holds and the account did not end it.
    pub granted: bool,
    /// The quota in force, in bytes; 0 where `granted` is false.
    pub quota: u64,
    /// The bytes of everything in `apps/<app>`: what is counted against
    /// the quota. 0: there is no such folder.
    pub used: u64,
    /// The quota is the network's default for this app, not the account's own.
    pub by_default: bool,
    /// The account ended the network's default for this app.
    pub ended: bool,
    /// The folder's content id; empty: there is no such folder.
    pub id: String,
}

fn folder_of(user: AccountNumber, app: AccountNumber) -> AppFolder {
    let name = app.to_string();
    let entry = store::find(IPFS, user, &[APPS, &name]).filter(|entry| entry.kind == ipfs::FOLDER);
    let own = AppGrantTable::with_service(IPFS)
        .get_index_pk()
        .get(&(user, app));
    let ended = AppEndedTable::with_service(IPFS)
        .get_index_pk()
        .get(&(user, app))
        .is_some();
    let default = AppDefaultTable::with_service(IPFS).get_index_pk().get(&app);
    let (granted, quota, by_default) = match (&own, &default) {
        (Some(grant), _) => (true, grant.quota, false),
        (None, Some(default)) if !ended => (true, default.quota, true),
        _ => (false, 0, false),
    };
    AppFolder {
        app: name,
        granted,
        quota,
        used: entry.as_ref().map_or(0, |entry| entry.tsize),
        by_default,
        ended,
        id: entry.map_or(String::new(), |entry| entry.cid.to_string()),
    }
}

pub struct Apps;

#[psio::graphql_object]
impl Apps {
    /// `app`'s folder in `user`'s files and its grant. Always answered: an
    /// app with nothing has `granted` false and `used` 0.
    fn app_folder(&self, user: AccountNumber, app: AccountNumber) -> AppFolder {
        folder_of(user, app)
    }

    /// Every app that has a folder in `user`'s files, a grant of the
    /// user's, or the network's default: at most 100, in the order of
    /// their names.
    fn app_folders(&self, user: AccountNumber) -> Vec<AppFolder> {
        let mut apps: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        if let Some(entry) =
            store::find(IPFS, user, &[APPS]).filter(|entry| entry.kind == ipfs::FOLDER)
        {
            if let Some(bytes) = store::folder_bytes(IPFS, &entry.cid.digest) {
                for entry in ipfs::core::folder_unpack(&bytes)
                    .into_iter()
                    .filter(|entry| entry.kind == ipfs::FOLDER)
                    .take(MAX_APPS)
                {
                    apps.insert(entry.name);
                }
            }
        }
        let low = AccountNumber::new(0);
        let high = AccountNumber::new(u64::MAX);
        for grant in AppGrantTable::with_service(IPFS)
            .get_index_pk()
            .range((user, low)..=(user, high))
            .take(MAX_APPS)
        {
            apps.insert(grant.app.to_string());
        }
        for ended in AppEndedTable::with_service(IPFS)
            .get_index_pk()
            .range((user, low)..=(user, high))
            .take(MAX_APPS)
        {
            apps.insert(ended.app.to_string());
        }
        for default in AppDefaultTable::with_service(IPFS)
            .get_index_pk()
            .iter()
            .take(MAX_APPS)
        {
            apps.insert(default.app.to_string());
        }
        apps.into_iter()
            .take(MAX_APPS)
            // (A folder under `apps` whose name is no account's is the user's own doing: it is no app's.)
            .filter_map(|name| {
                name.parse::<AccountNumber>()
                    .ok()
                    .filter(|app| app.value != 0 && app.to_string() == name)
            })
            .map(|app| folder_of(user, app))
            .collect()
    }
}
