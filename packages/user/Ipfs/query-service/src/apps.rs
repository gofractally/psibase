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

/// The most places one `ids` answers. More is refused, never cut.
pub const MAX_IDS: usize = 64;

/// A file or folder of an account's files: an argument of `ids`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::JsonText,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
)]
pub struct Place {
    pub account: AccountNumber,
    /// From the top of the account's files: `/apps/mail/out`.
    pub path: String,
}
psio::graphql_scalar!(Place);

/// The content id of what these names name in an account's files: a
/// keyed read for the account's top folder and one for each name (a
/// binary search in the folder's row: no folder is scanned).
fn id_at(account: AccountNumber, names: &[&str]) -> Option<String> {
    if names.is_empty() {
        // The account's top folder itself.
        return store::root_of(IPFS, account)
            .map(|root| ipfs::core::Cid::node(root.into()).to_string());
    }
    store::find(IPFS, account, names).map(|entry| entry.cid.to_string())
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

    /// The content id of the file or folder at each place, in the order
    /// asked (a place asked twice is answered twice); null at a place:
    /// nothing is there. A folder's id is the hash of its entries, each
    /// with its own id, so it is another id whenever anything under it
    /// changed. At most 64 places. REFUSED WHOLE: more than 64, or a place
    /// whose path cannot be a path (nothing is answered then; a refusal
    /// is never a null).
    fn ids(&self, places: Vec<Place>) -> Result<Vec<Option<String>>, String> {
        if places.len() > MAX_IDS {
            return Err(format!("at most {MAX_IDS} places in one question"));
        }
        // Every path is read as a path before anything is looked up: one
        // that cannot be a path refuses the question, whatever the others name.
        let mut asked = Vec::with_capacity(places.len());
        for (at, place) in places.iter().enumerate() {
            asked.push((
                place.account,
                ipfs::core::split_path(&place.path)
                    .map_err(|fault| format!("place {}: {fault}", at + 1))?,
            ));
        }
        Ok(asked
            .iter()
            .map(|(account, names)| id_at(*account, names))
            .collect())
    }

    /// WHAT `account`'S OWN ADDRESS SHOWS NOW: the content id of the folder
    /// its pages are served from, in the form `ids` gives a folder's. That
    /// is the folder the account's code entry names, where the store holds
    /// that folder as published (`ipfs::store::site_of`, the one rule of
    /// what is served: two keyed reads, the node's row of the account's
    /// code entries and the store's `Published` row). Null: the address
    /// serves no folder: the account has no pages, or its entry and what
    /// the store holds differ and nothing is published.
    ///
    /// NO PATH OF THE ACCOUNT'S FILES IS READ. What is KEPT at `/site` is
    /// another question (`ids`), and the two answers differ whenever the
    /// files changed since they were published.
    fn site_shown(&self, account: AccountNumber) -> Option<String> {
        match store::site_of(IPFS, account) {
            store::Site::Folder(folder) => Some(ipfs::core::Cid::node(folder.into()).to_string()),
            store::Site::None | store::Site::Differs(_) => None,
        }
    }

    /// Every app that has a folder in `user`'s files, a grant of the
    /// user's, or the network's default: at most 100, in the order of
    /// their names.
    fn app_folders(&self, user: AccountNumber) -> Vec<AppFolder> {
        let mut apps: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        if let Some(entry) =
            store::find(IPFS, user, &[APPS]).filter(|entry| entry.kind == ipfs::FOLDER)
        {
            if let Some(bytes) = store::folder_bytes(IPFS, &entry.cid.digest.into()) {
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

// (Not where the tests are built as a service: there the chain is the host.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    //! The door's own word on a question about ids, with no chain: the
    //! text the Files client plugin sends (`client-plugin/src/node.rs`,
    //! `ids`) is a question of this schema, and what refuses a question
    //! refuses it before anything stored is read. (What is answered from
    //! the store is the chain tests': `service/src/tests/apps.rs`.)
    use super::*;
    use psio::graphql::{service, Client, Limits, Post, Variables};

    /// THERE IS NO STORE HERE: what a service reads its rows with is the
    /// node's, and this test is linked without one. Each of the node's
    /// calls the store's code names is answered by ending the test, so a
    /// refusal that read anything first is seen.
    macro_rules! no_store {
        ($($name:ident)*) => {$(
            #[no_mangle]
            #[allow(non_snake_case)]
            extern "C" fn $name() -> u64 {
                eprintln!(concat!("the store was read (", stringify!($name), ") where nothing may be"));
                std::process::abort()
            }
        )*};
    }
    no_store!(abortMessage kvClose kvGet kvOpenAt kvScan psibase_proxy_kv_open);

    /// The text, as the plugin writes it.
    fn question(places: &[(&str, &str)]) -> String {
        let list: Vec<String> = places
            .iter()
            .map(|(account, path)| format!("{{account: {account:?}, path: {path:?}}}"))
            .collect();
        format!("query {{ ids(places: [{}]) }}", list.join(", "))
    }

    /// Asks the door; a question that reaches it is answered by `answer`.
    fn ask(text: &str, answer: impl Fn(&[u8]) -> Vec<u8>) -> Result<String, String> {
        let handlers = psibase::schema_handlers();
        let door = |post: Post| -> Result<Vec<u8>, String> {
            match post {
                Post::Schema => Ok(service::published_schema::<Apps>()
                    .map_err(|error| error.to_string())?
                    .0),
                Post::Query(body) => Ok(answer(body)),
            }
        };
        Client::plain_json().graphql::<String>(text, &Variables::new(), Some(&handlers), door)
    }

    fn refused(text: &str) -> String {
        // Answered by the door itself: a question it refuses reads nothing stored.
        ask(text, |body| {
            service::answer(&Apps, body, &Limits::default())
        })
        .unwrap()
    }

    #[test]
    fn the_plugins_question_about_ids_is_one_of_this_schema_with_a_hashed_account_in_it() {
        let text = question(&[
            ("alice", "/apps/mail/out/a"),
            ("#lahl5g6q6hxia", "/apps/mail/out/#lahl5g6q6hxib"),
            ("alice", "/apps/mail"),
        ]);
        // It compiles and is sent: the door is reached with it.
        let reached = std::cell::Cell::new(false);
        let _ = ask(&text, |_| {
            reached.set(true);
            Vec::new()
        });
        assert!(reached.get(), "{text}");
        // An account that is no account's text is refused where the text is read.
        let reached = std::cell::Cell::new(false);
        let answer = ask(&question(&[("Not An Account", "/apps/mail")]), |_| {
            reached.set(true);
            Vec::new()
        });
        assert!(!reached.get(), "{answer:?}");
    }

    /// The Files client plugin asks what an account's website is kept as
    /// and shown as in ONE question (`client-plugin/src/node.rs`, `site`):
    /// both of its fields are this schema's, so it is compiled here and
    /// goes through this door, and no part of it is GraphQL text sent on.
    // FAULT: the field is left out of the schema, or has another name
    // than the plugin writes: the question does not compile and the door
    // is never reached.
    #[test]
    fn the_plugins_question_about_an_accounts_site_is_one_of_this_schema() {
        // The text, as the plugin writes it.
        let site = |account: &str| {
            format!(
                "query {{ ids(places: [{{account: {account:?}, path: \"/site\"}}]) \
                 siteShown(account: {account:?}) }}"
            )
        };
        for account in ["alice", "#lahl5g6q6hxia"] {
            let reached = std::cell::Cell::new(false);
            let _ = ask(&site(account), |_| {
                reached.set(true);
                Vec::new()
            });
            assert!(reached.get(), "{account}");
        }
        // An account that is no account's text is refused where the text is read.
        let reached = std::cell::Cell::new(false);
        let answer = ask(&site("Not An Account"), |_| {
            reached.set(true);
            Vec::new()
        });
        assert!(!reached.get(), "{answer:?}");
    }

    #[test]
    fn more_than_64_places_and_a_path_that_cannot_be_one_refuse_the_question_whole() {
        let many: Vec<(&str, &str)> = (0..65).map(|_| ("alice", "/apps/mail/a")).collect();
        let answer = refused(&question(&many));
        assert!(answer.contains("at most 64 places"), "{answer}");
        assert!(!answer.contains("\"ids\":["), "{answer}");
        // The second place cannot be a path (17 names): nothing is answered for the first.
        let deep = ["n"; 17].join("/");
        let answer = refused(&question(&[("alice", "/apps/mail/a"), ("alice", &deep)]));
        assert!(
            answer.contains("place 2: a path has at most 16 names"),
            "{answer}"
        );
        assert!(!answer.contains("\"ids\":["), "{answer}");
    }
}
