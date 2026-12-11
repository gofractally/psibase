//! `appstore`: the app store on chain (gofractally/psibase#2485; `../../STORE.md`).
//!
//! - THE INDEX: one row for each listed app. An app lists itself: the
//!   action `list` is sent by the app's own account, in the transaction
//!   that deploys it, and names the folder that was deployed. The row
//!   records the id of the site that was deployed with it, and is TRUE
//!   only while that is still the account's site: the queries show no row
//!   whose site is not the account's site now, and anyone may send
//!   `refresh` to remove one.
//! - ADDED: (account, app), written by the account itself, and a count for
//!   each app in a small row of its own.
//! - PRE-ADDED: a short list set by the store's own account. A pre-added
//!   app counts as added for every account, with no row. Removing one
//!   writes a row that hides it for that account; adding it again removes
//!   that row.
//!
//! Using an app never touches this service: only adding, removing and
//! deploying do.
#![allow(non_snake_case)]

/// The categories, in the order the store shows them. An app is in one.
/// A category's number is its place here: never reorder, only append.
pub const CATEGORIES: &[&str] = &["games", "productivity", "money", "social", "tools", "media", "developer", "network"];

/// An app's name, in bytes.
pub const MAX_NAME: usize = 40;
/// Its one line, in bytes.
pub const MAX_LINE: usize = 100;
/// The path of its folder, in bytes.
pub const MAX_PATH: usize = 160;
/// The most apps that are pre-added.
pub const MAX_PRE_ADDED: usize = 24;
/// The most apps that are featured at the top of the front page.
pub const MAX_FEATURED: usize = 4;

/// The category's number, by its name.
pub fn category_of(name: &str) -> Option<u8> {
    CATEGORIES.iter().position(|c| *c == name).map(|at| at as u8)
}

/// How a name is ordered and searched: lower case, without the spaces
/// around it.
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// A name or a line as it may be listed: some text, no control
/// characters, within its bound.
pub fn text_ok(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.len() <= most && text == text.trim() && !text.chars().any(|c| c.is_control())
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// A LISTED APP. Written by `list`, removed by `unlist` and `refresh`.
    #[table(name = "ListingTable", index = 0)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Listing {
        pub app: AccountNumber,
        /// The developer's words: name, one line, category.
        pub name: String,
        pub line: String,
        pub category: u8,
        /// `crate::name_key(name)`: what the name is ordered and found by.
        pub name_key: String,
        /// The deployed folder, as a path of the app's files, and its
        /// content id when it was listed. The listing's files are in it.
        pub folder: String,
        pub folder_id: String,
        /// The content id of the site that was deployed with it. The row
        /// is true while this is the account's `/site`.
        pub site_id: String,
        /// Seconds. `published`: when the app was first listed, kept for
        /// as long as the row is. `updated`: when the folder last changed.
        pub published: u32,
        pub updated: u32,
    }
    impl Listing {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.app
        }
        #[secondary_key(1)]
        fn by_name(&self) -> (String, AccountNumber) {
            (self.name_key.clone(), self.app)
        }
        #[secondary_key(2)]
        fn by_category(&self) -> (u8, String, AccountNumber) {
            (self.category, self.name_key.clone(), self.app)
        }
    }

    /// `account` added `app`.
    #[table(name = "AddedTable", index = 1)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Added {
        pub account: AccountNumber,
        pub app: AccountNumber,
    }
    impl Added {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }

    /// How many accounts added `app`: a small row, rewritten by `add` and
    /// `remove`, gone at zero.
    #[table(name = "CountTable", index = 2)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Count {
        #[primary_key]
        pub app: AccountNumber,
        pub added: u64,
    }

    /// The apps everybody has without adding them: one row.
    #[table(name = "PreAddedTable", index = 3)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct PreAdded {
        pub apps: Vec<AccountNumber>,
    }
    impl PreAdded {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The apps featured at the top of the store's front page: one row.
    #[table(name = "FeaturedTable", index = 5)]
    #[derive(Debug, Clone, Default, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Featured {
        pub apps: Vec<AccountNumber>,
    }
    impl Featured {
        #[primary_key]
        fn pk(&self) {}
    }

    /// `account` removed the pre-added `app` from its own dock.
    #[table(name = "HiddenTable", index = 4)]
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Hidden {
        pub account: AccountNumber,
        pub app: AccountNumber,
    }
    impl Hidden {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }
}

/// The apps that are pre-added.
pub fn pre_added(service: psibase::AccountNumber) -> Vec<psibase::AccountNumber> {
    use psibase::Table;
    tables::PreAddedTable::with_service(service).get_index_pk().get(&()).map(|row| row.apps).unwrap_or_default()
}

/// Whether `account` has `app`: a pre-added app unless the account hid
/// it; any other app if the account added it.
pub fn has_app(service: psibase::AccountNumber, account: psibase::AccountNumber, app: psibase::AccountNumber) -> bool {
    use psibase::Table;
    if pre_added(service).contains(&app) {
        tables::HiddenTable::with_service(service).get_index_pk().get(&(account, app)).is_none()
    } else {
        tables::AddedTable::with_service(service).get_index_pk().get(&(account, app)).is_some()
    }
}

#[psibase::service(name = "appstore", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::{category_of, name_key, pre_added, text_ok, MAX_LINE, MAX_NAME, MAX_PATH, MAX_PRE_ADDED};
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    fn require(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The block's time, in seconds.
    fn now() -> u32 {
        let action = psio::to_pssz(&Transact::pack_from(get_service()).currentBlock());
        let header = get_result_bytes(call_or_abort(&action, 0));
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    /// The content id of the folder at `path` under `folder` of
    /// `account`'s files, as the file store has it now. None: no folder
    /// is there.
    fn folder_id(account: AccountNumber, folder: &str, path: &str) -> Option<String> {
        r_ipfs::Wrapper::call().resolve(account, folder.to_string(), path.to_string()).filter(|found| found.kind == "folder").map(|found| found.handle)
    }

    fn count(app: AccountNumber, up: bool) -> u64 {
        let table = CountTable::new();
        let mut row = table.get_index_pk().get(&app).unwrap_or(Count { app, added: 0 });
        row.added = if up { row.added + 1 } else { row.added.saturating_sub(1) };
        if row.added == 0 {
            table.erase(&app);
        } else {
            table.put(&row).unwrap();
        }
        row.added
    }

    /// The sender lists itself as an app, or brings its listing up to
    /// date: sent in the transaction that deploys it, after `ipfs.deploy`.
    ///
    /// `folder`: the deployed folder, a path of the sender's own files
    /// (`/todo-1`); `site`: its sub-folder that was deployed as the site
    /// (`site`). REFUSED unless that sub-folder IS the sender's site now:
    /// an account with no site deployed is not listed, and a folder that
    /// is not the one deployed is not its listing.
    ///
    /// `site` empty: the folder holds the listing only (an app whose site
    /// was not deployed from a folder: one installed as a package). The
    /// sender must have a site, and the row is tied to that site as any
    /// other.
    ///
    /// `name` (at most 40 bytes), `line` (one line about it, at most 100)
    /// and `category` (one of `crate::CATEGORIES`) are the developer's own
    /// words, from the folder's `profile.json`. The rest of the listing (the
    /// description, the icon, the screenshots, the links) is read from the
    /// folder by the queries, by its id; no action reads it.
    #[action]
    fn list(folder: String, site: String, name: String, line: String, category: String) {
        let app = get_sender();
        require(text_ok(&name, MAX_NAME), "an app's name is 1 to 40 bytes of text");
        require(line.is_empty() || text_ok(&line, MAX_LINE), "the line about an app is at most 100 bytes of text");
        let Some(category) = category_of(&category) else { abort_message("not a category of the store") };
        require(folder.len() <= MAX_PATH && folder.starts_with('/') && site.len() <= MAX_PATH, "not a folder of your files");
        let Some(folder_id) = folder_id(app, &folder, "") else { abort_message("there is no such folder in your files") };
        let deployed = folder_id_of_site(app);
        let site_id = if site.is_empty() {
            match deployed {
                Some(id) => id,
                None => abort_message("you have no site: the store lists apps with a site deployed"),
            }
        } else {
            let Some(site_id) = self::folder_id(app, &folder, &site) else { abort_message("that folder has no such site folder") };
            require(deployed.as_deref() == Some(site_id.as_str()), "that folder's site is not your site: deploy the folder first");
            site_id
        };

        let table = ListingTable::new();
        let now = now();
        let before = table.get_index_pk().get(&app);
        let row = Listing {
            app,
            name_key: name_key(&name),
            name,
            line,
            category,
            published: before.as_ref().map_or(now, |row| row.published),
            updated: match &before {
                Some(row) if row.folder_id == folder_id => row.updated,
                _ => now,
            },
            folder,
            folder_id,
            site_id,
        };
        if before.as_ref() == Some(&row) {
            return;
        }
        table.put(&row).unwrap();
        Wrapper::emit().history().listed(Audience::public(), app, row.name, row.line, row.category, row.folder_id, row.published, row.updated);
    }

    fn folder_id_of_site(app: AccountNumber) -> Option<String> {
        folder_id(app, "site", "")
    }

    fn drop_listing(app: AccountNumber) {
        ListingTable::new().erase(&app);
        Wrapper::emit().history().unlisted(Audience::public(), app);
    }

    /// The sender takes itself out of the store. What accounts added
    /// stays as it is.
    #[action]
    fn unlist() {
        let app = get_sender();
        require(ListingTable::new().get_index_pk().get(&app).is_some(), "you are not listed");
        drop_listing(app);
    }

    /// Removes the listing of `app` if it is no longer true: the site it
    /// was listed with is not the account's site any more. Anyone may
    /// send it. Answers whether a row was removed.
    #[action]
    fn refresh(app: AccountNumber) -> bool {
        let Some(row) = ListingTable::new().get_index_pk().get(&app) else { return false };
        if folder_id_of_site(app).as_deref() == Some(row.site_id.as_str()) {
            return false;
        }
        drop_listing(app);
        true
    }

    /// The sender adds `app`. A listed app: a row and one more in its
    /// count. A pre-added app the sender had removed: it is back.
    #[action]
    fn add(app: AccountNumber) {
        let account = get_sender();
        if pre_added(get_service()).contains(&app) {
            let hidden = HiddenTable::new();
            require(hidden.get_index_pk().get(&(account, app)).is_some(), "you have that app already");
            hidden.erase(&(account, app));
            Wrapper::emit().history().shown(Audience::of(&[account]), account, app, true);
            return;
        }
        require(ListingTable::new().get_index_pk().get(&app).is_some(), "that app is not in the store");
        let table = AddedTable::new();
        require(table.get_index_pk().get(&(account, app)).is_none(), "you have that app already");
        table.put(&Added { account, app }).unwrap();
        let added = count(app, true);
        Wrapper::emit().history().added(Audience::public(), account, app, true, added);
    }

    /// The sender removes `app`. An app it added: the row is deleted and
    /// its count is one less. A pre-added app: a row that hides it for
    /// the sender.
    #[action]
    fn remove(app: AccountNumber) {
        let account = get_sender();
        if pre_added(get_service()).contains(&app) {
            let hidden = HiddenTable::new();
            require(hidden.get_index_pk().get(&(account, app)).is_none(), "you do not have that app");
            hidden.put(&Hidden { account, app }).unwrap();
            Wrapper::emit().history().shown(Audience::of(&[account]), account, app, false);
            return;
        }
        let table = AddedTable::new();
        require(table.get_index_pk().get(&(account, app)).is_some(), "you do not have that app");
        table.erase(&(account, app));
        let added = count(app, false);
        Wrapper::emit().history().added(Audience::public(), account, app, false, added);
    }

    /// Sets the apps everybody has without adding them: at most 24, each
    /// an account, none twice. Only the store's own account, which the
    /// network owns.
    #[action]
    fn setPreAdded(apps: Vec<AccountNumber>) {
        require(get_sender() == get_service(), "only the store's own account sets the pre-added apps");
        require(apps.len() <= MAX_PRE_ADDED, "at most 24 apps are pre-added");
        for (i, app) in apps.iter().enumerate() {
            require(app.value != 0 && !apps[..i].contains(app), "an app is named once");
        }
        PreAddedTable::new().put(&PreAdded { apps: apps.clone() }).unwrap();
        Wrapper::emit().history().preAddedSet(Audience::public(), apps);
    }

    /// Sets the apps featured at the top of the front page: at most 4.
    /// Only the store's own account.
    #[action]
    fn setFeatured(apps: Vec<AccountNumber>) {
        require(get_sender() == get_service(), "only the store's own account sets the featured apps");
        require(apps.len() <= crate::MAX_FEATURED, "at most 4 apps are featured");
        for (i, app) in apps.iter().enumerate() {
            require(app.value != 0 && !apps[..i].contains(app), "an app is named once");
        }
        FeaturedTable::new().put(&Featured { apps: apps.clone() }).unwrap();
        Wrapper::emit().history().featuredSet(Audience::public(), apps);
    }

    /// The featured apps are now these.
    #[event(history)]
    pub fn featuredSet(audience: Audience, apps: Vec<AccountNumber>) {}

    /// `app` is listed, or its listing changed: the row's new values.
    #[event(history)]
    pub fn listed(audience: Audience, app: AccountNumber, name: String, line: String, category: u8, folder_id: String, published: u32, updated: u32) {}

    /// `app` is no longer listed.
    #[event(history)]
    pub fn unlisted(audience: Audience, app: AccountNumber) {}

    /// `account` added (`on`) or removed `app`; `count`: how many
    /// accounts have added it now.
    #[event(history)]
    pub fn added(audience: Audience, account: AccountNumber, app: AccountNumber, on: bool, count: u64) {}

    /// `account` removed the pre-added `app` from its own dock (`on`
    /// false) or took it back. To that account only.
    #[event(history)]
    pub fn shown(audience: Audience, account: AccountNumber, app: AccountNumber, on: bool) {}

    /// The pre-added apps are now these.
    #[event(history)]
    pub fn preAddedSet(audience: Audience, apps: Vec<AccountNumber>) {}
}

#[cfg(test)]
mod tests;
