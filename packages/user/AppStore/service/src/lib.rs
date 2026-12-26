//! `appstore`: the app store on chain (gofractally/psibase#2485; `../../STORE.md`).
//!
//! - THE INDEX: one row for each listed app. An app lists itself: the
//!   action `list` is sent by the app's own account after it deploys. The row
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
//! - REVIEWS: an account that has an app may rate it, 1 to 5 stars, with
//!   some plain text: one row for each (app, account), and for each app
//!   five small counters, one for each number of stars, from which the
//!   count and the average are exact. The author replaces or removes its
//!   own; nobody else can.
//!
//! Using an app never touches this service: only adding, removing,
//! reviewing and deploying do.
#![allow(non_snake_case)]

pub mod install;

/// The categories, in the order the store shows them. An app is in one.
/// A category's number is its place here: never reorder, only append.
pub const CATEGORIES: &[&str] = &[
    "games",
    "productivity",
    "money",
    "social",
    "tools",
    "media",
    "developer",
    "network",
];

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

/// The most stars of a rating; the fewest is 1.
pub const MAX_STARS: u8 = 5;
/// The most characters of a review's text.
pub const MAX_REVIEW_CHARS: usize = 1000;

/// Whether `c` may be in a review's text. A review is PLAIN text: no
/// control character but the line break, and none of the characters that
/// override or isolate the direction text is read in (so that no review
/// can reorder the words around it).
pub fn review_char_ok(c: char) -> bool {
    c == '\n' || !(c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

/// A review's text as it may be kept, or why not, in plain words. Empty
/// is allowed: a rating needs no words.
pub fn review_text_ok(text: &str) -> Result<(), &'static str> {
    if text.chars().count() > MAX_REVIEW_CHARS {
        return Err("A review is at most 1,000 characters");
    }
    if !text.chars().all(review_char_ok) {
        return Err("A review is plain text: it has a character that cannot be shown");
    }
    if text != text.trim() {
        return Err("A review does not begin or end with a space");
    }
    Ok(())
}

/// A review's text as a person typed it, made ready to send: one kind of
/// line break, no space at either end.
pub fn review_text_typed(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string()
}

/// A rating as it may be kept, or why not.
pub fn stars_ok(stars: u8) -> Result<(), &'static str> {
    if (1..=MAX_STARS).contains(&stars) {
        Ok(())
    } else {
        Err("A rating is 1 to 5 stars")
    }
}

/// What is said to an account that reviews an app it does not have.
pub const ADD_TO_REVIEW: &str = "Add this app to review it";
/// What is said to an account that removes a review it did not write.
pub const NO_REVIEW: &str = "You have not reviewed this app";

/// The category's number, by its name.
pub fn category_of(name: &str) -> Option<u8> {
    CATEGORIES
        .iter()
        .position(|c| *c == name)
        .map(|at| at as u8)
}

/// How a name is ordered and searched: lower case, without the spaces
/// around it.
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// A name or a line as it may be listed: some text, no control
/// characters, within its bound.
pub fn text_ok(text: &str, most: usize) -> bool {
    !text.trim().is_empty()
        && text.len() <= most
        && text == text.trim()
        && !text.chars().any(|c| c.is_control())
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// A LISTED APP. Written by `list`, removed by `unlist` and `refresh`.
    #[table(name = "ListingTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Count {
        #[primary_key]
        pub app: AccountNumber,
        pub added: u64,
    }

    /// The apps everybody has without adding them: one row.
    #[table(name = "PreAddedTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PreAdded {
        pub apps: Vec<AccountNumber>,
    }
    impl PreAdded {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The apps featured at the top of the store's front page: one row.
    #[table(name = "FeaturedTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Featured {
        pub apps: Vec<AccountNumber>,
    }
    impl Featured {
        #[primary_key]
        fn pk(&self) {}
    }

    /// HOW AN APP IS RATED: how many reviews gave it each number of stars
    /// (`stars[0]`: one star … `stars[4]`: five). Rewritten by `review`
    /// and `removeReview`, gone when no review is left. The count and the
    /// sum are computed from it (`reviews`, `sum`), never kept beside it.
    #[table(name = "RatingTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Rating {
        #[primary_key]
        pub app: AccountNumber,
        pub one: u32,
        pub two: u32,
        pub three: u32,
        pub four: u32,
        pub five: u32,
    }
    impl Rating {
        pub fn of(app: AccountNumber) -> Self {
            Rating {
                app,
                ..Default::default()
            }
        }
        /// The five counters, one star first.
        pub fn bars(&self) -> [u32; 5] {
            [self.one, self.two, self.three, self.four, self.five]
        }
        fn bar(&mut self, stars: u8) -> &mut u32 {
            match stars {
                1 => &mut self.one,
                2 => &mut self.two,
                3 => &mut self.three,
                4 => &mut self.four,
                _ => &mut self.five,
            }
        }
        /// One more review of `stars`.
        pub fn count(&mut self, stars: u8) {
            *self.bar(stars) += 1;
        }
        /// One review of `stars` fewer. A counter that is already zero
        /// is a fault of the store, and is said: it is never passed over.
        pub fn discount(&mut self, stars: u8) -> Result<(), &'static str> {
            let bar = self.bar(stars);
            *bar = bar.checked_sub(1).ok_or(
                "FAULT in the app store: a rating's counter would go below zero. Report this.",
            )?;
            Ok(())
        }
        /// How many reviews there are.
        pub fn reviews(&self) -> u64 {
            self.bars().iter().map(|n| *n as u64).sum()
        }
        /// All their stars together.
        pub fn sum(&self) -> u64 {
            self.bars()
                .iter()
                .zip(1u64..)
                .map(|(n, stars)| *n as u64 * stars)
                .sum()
        }
        /// The average in tenths of a star, to the nearest (45 = 4.5); 0
        /// where there is no review.
        pub fn tenths(&self) -> u32 {
            let reviews = self.reviews();
            if reviews == 0 {
                return 0;
            }
            ((self.sum() * 10 + reviews / 2) / reviews) as u32
        }
    }

    /// `account`'s REVIEW of `app`: one for each pair. Written by
    /// `review` (again: replaced), deleted by `removeReview`, and by
    /// nothing else.
    #[table(name = "ReviewTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Review {
        pub app: AccountNumber,
        pub account: AccountNumber,
        /// 1 to 5.
        pub stars: u8,
        /// Seconds: when it was written, or last replaced.
        pub time: u32,
        /// Plain text (`crate::review_text_ok`); may be empty.
        pub text: String,
    }
    impl Review {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.app, self.account)
        }
        /// An app's reviews in the order they were written.
        #[secondary_key(1)]
        fn by_time(&self) -> (AccountNumber, u32, AccountNumber) {
            (self.app, self.time, self.account)
        }
    }

    /// `account` removed the pre-added `app` from its own dock.
    #[table(name = "HiddenTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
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
    tables::PreAddedTable::with_service(service)
        .get_index_pk()
        .get(&())
        .map(|row| row.apps)
        .unwrap_or_default()
}

/// Whether the listing is TRUE: the account has a site, and the folder
/// it listed is still where it was and what it was. `site`, `folder`:
/// the ids the file store has now for the account's `/site` and for the
/// row's folder (None: there is no such folder).
///
/// A deployed app folder is listed as `/site` itself, so a deploy that
/// was not listed makes its row untrue. A listing kept in a folder of its
/// own (an app installed as a package) stays true when the package is
/// installed again and the site changes: nothing of the listing changed.
pub fn listing_true(row: &tables::Listing, site: Option<&str>, folder: Option<&str>) -> bool {
    site.is_some() && folder == Some(row.folder_id.as_str())
}

/// Whether `account` has `app`: a pre-added app unless the account hid
/// it; any other app if the account added it.
pub fn has_app(
    service: psibase::AccountNumber,
    account: psibase::AccountNumber,
    app: psibase::AccountNumber,
) -> bool {
    use psibase::Table;
    if pre_added(service).contains(&app) {
        tables::HiddenTable::with_service(service)
            .get_index_pk()
            .get(&(account, app))
            .is_none()
    } else {
        tables::AddedTable::with_service(service)
            .get_index_pk()
            .get(&(account, app))
            .is_some()
    }
}

/// THE SERVICE'S UI EVENTS (gofractally/psibase#2583): what the store's
/// client plugin is sent as it happens, so that an open page need not ask
/// again. Declarations only: the service emits a value, the plugin decodes
/// the same value, and what each does with it is its own code. The node
/// keeps nothing of them. NONE IS EMITTED BY AN ORDINARY TRANSACTION:
/// using an app never calls this service.
///
/// To whom: what is one account's (its own apps, its own review) goes to
/// that account (and a review also to the app reviewed); what is the
/// catalogue's, which anybody reads by the store's queries (`apps`,
/// `app`, `featured`, `preAdded`), goes to everybody. How many accounts
/// added an app is on every card, and is NOT said to everybody: an add is
/// said to the account that added, with the new count, and other pages
/// show the count as of when they read it.
pub mod ui {
    use psibase::AccountNumber;
    use psio::pssz::BoundedList;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum AppStoreUi {
        /// `account` ADDED `app` TO ITS OWN APPS (`on`), OR REMOVED IT:
        /// `add` and `remove`, of a listed app and of a pre-added one
        /// (which is hidden, and shown again). `added`: how many accounts
        /// have added the app now (0 for a pre-added app, which is not
        /// counted). To that account only. A reader that holds the app's
        /// card sets whether the account has it and its count, and puts
        /// the card at the end of the account's apps or takes it out,
        /// asking nothing.
        #[bit(0)]
        Mine {
            account: AccountNumber,
            app: AccountNumber,
            on: bool,
            added: u64,
        },
        /// `account` REVIEWED `app` with `stars` (1 to 5), at `time`
        /// (seconds), new or in place of its review before. `stars` 0:
        /// the account REMOVED its review (`time` is 0). `bars`: how many
        /// reviews give the app one, two, three, four and five stars NOW
        /// (the whole counters, so that taking the event twice changes
        /// nothing). To the account and to the app's own account. The
        /// review's words are not here (up to 1,000 characters, which the
        /// node would not send): a reader replaces the app's rating with
        /// `bars`, asking nothing, and reads the words where it shows
        /// them.
        #[bit(1)]
        Reviewed {
            account: AccountNumber,
            app: AccountNumber,
            stars: u8,
            time: u32,
            bars: [u32; 5],
        },
        /// THE LISTING OF `app` CHANGED: it was listed, or its row was
        /// brought up to date (`listed`), or it is no longer in the store
        /// (`unlist`, `refresh`). To everybody: the catalogue is public.
        /// One for each listing that changed, which is one for each deploy
        /// of a listed app; a `list` that changes nothing says nothing.
        /// The listing's files are read by the store's queries, not by
        /// the chain, so the event names the app and no more: a reader
        /// that shows the app or a list reads that again, any other drops
        /// the event.
        #[bit(2)]
        Listing { app: AccountNumber, listed: bool },
        /// THE FEATURED APPS ARE NOW THESE, in their order (at most 4):
        /// `setFeatured`, by the store's own account. To everybody.
        #[bit(3)]
        FeaturedSet {
            apps: BoundedList<AccountNumber, { crate::MAX_FEATURED }>,
        },
        /// THE APPS EVERYBODY HAS WITHOUT ADDING THEM ARE NOW THESE, in
        /// their order (at most 24): `setPreAdded`, by the store's own
        /// account. To everybody: every account's own apps begin with
        /// them.
        #[bit(4)]
        PreAddedSet {
            apps: BoundedList<AccountNumber, { crate::MAX_PRE_ADDED }>,
        },
    }
}

#[psibase::service(
    name = "appstore",
    tables = "tables",
    ui_events = "crate::ui::AppStoreUi"
)]
pub mod service {
    use crate::tables::*;
    use crate::ui::AppStoreUi;
    use crate::{
        category_of, has_app, listing_true, name_key, pre_added, review_text_ok, stars_ok, text_ok,
        ADD_TO_REVIEW, MAX_LINE, MAX_NAME, MAX_PATH, MAX_PRE_ADDED, NO_REVIEW,
    };
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;
    use psio::pssz::BoundedList;

    fn require(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The block's time, in seconds.
    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        u32::from_le_bytes(time.bytes()[..4].try_into().unwrap())
    }

    /// The content id of the folder at `path` under `folder` of
    /// `account`'s files, as the file store has it now. None: no folder
    /// is there.
    fn folder_id(account: AccountNumber, folder: &str, path: &str) -> Option<String> {
        r_ipfs::Wrapper::call()
            .resolve(account, folder.to_string(), path.to_string())
            .filter(|found| found.kind == "folder")
            .map(|found| found.handle)
    }

    fn count(app: AccountNumber, up: bool) -> u64 {
        let table = CountTable::new();
        let mut row = table
            .get_index_pk()
            .get(&app)
            .unwrap_or(Count { app, added: 0 });
        row.added = if up {
            row.added + 1
        } else {
            row.added.saturating_sub(1)
        };
        if row.added == 0 {
            table.erase(&app);
        } else {
            table.put(&row).unwrap();
        }
        row.added
    }

    /// Validate the signed module, schema and routing changes against the
    /// exact staged app. A mismatch aborts everything, including the site.
    #[action]
    fn install(folder: String, expected: String, schemas: Vec<String>) {
        if let Err(error) = crate::install::check_install(get_sender(), &folder, &expected, &schemas) {
            abort_message(error);
        }
    }

    /// Publish a staged folder in the sender's own Files as its site.
    /// The path is `/name` or `/apps/<primary account>/name` (up to 286 bytes).
    /// `expected` is the 59-byte CID the sender approved. Files independently
    /// checks the owner's transaction and the folder before switching sites.
    /// A release neither installs service code nor opts an app into the store.
    #[action]
    fn release(folder: String, expected: String) {
        use psibase::services::ipfs;
        let app = get_sender();
        require(
            ipfs::release_path(&folder).is_some(),
            "invalid release folder",
        );
        require(expected.len() == 59, "expected a folder content id");
        let staged = folder_id(app, &folder, "")
            .unwrap_or_else(|| abort_message("no such release folder in your files"));
        require(staged == expected, "release folder changed");

        // Only carry forward a listing that was current immediately before
        // publication. An unlisted app and a stale card stay unlisted.
        let listed = ListingTable::new().get_index_pk().get(&app).filter(|row| {
            row.folder == "/site"
                && folder_id_of_site(app).as_deref() == Some(row.folder_id.as_str())
        });
        ipfs::Wrapper::call().releaseSite(app, folder, expected);
        if let Some(row) = listed {
            let category = crate::CATEGORIES[row.category as usize];
            if let Err(why) = put_listing(app, row.folder, row.name, row.line, category.into()) {
                abort_message(why);
            }
        }
    }

    /// The sender lists itself as an app, or brings its listing up to
    /// date: sent after the deploy, by the app's own account.
    ///
    /// REFUSED unless the sender has a site: an account with no site
    /// deployed is not listed. The row records the id of that site, and
    /// is true while it is still the sender's site.
    ///
    /// `folder`: where the listing's files are, a folder of the sender's
    /// own files. For a deployed app folder that is `/site`: a deploy
    /// makes the whole folder the site, so the listing is exactly what is
    /// deployed. For an app whose site was not deployed from a folder
    /// (one installed as a package) it is a folder that holds the listing
    /// only.
    ///
    /// `name` (at most 40 bytes), `line` (one line about it, at most 100)
    /// and `category` (one of `crate::CATEGORIES`) are the developer's own
    /// words, from the folder's `profile.json`. The rest of the listing
    /// (the description, the icon, the screenshots, the links, the terms)
    /// is read from the folder by the queries, by its id; no action reads
    /// it.
    #[action]
    fn list(folder: String, name: String, line: String, category: String) {
        if let Err(why) = put_listing(get_sender(), folder, name, line, category) {
            abort_message(why)
        }
    }

    /// `list`, for an app that is INSTALLED AS A PACKAGE and lists itself
    /// in its package's install scripts: the same arguments, the same
    /// sender (the app's own account, which is who gets listed), the same
    /// row and event. The one difference: where the sender has no site
    /// yet, or `folder` is not a folder of its files yet, NOTHING IS
    /// LISTED AND THE ANSWER IS FALSE, with no error. True: the sender is
    /// listed as `list` would have listed it (sent again for an app that
    /// is listed, it brings the listing up to date, or changes nothing).
    ///
    /// Why: `psibase install` names a package's site before its
    /// postinstall actions, but a boot and a test chain store every site
    /// after every package's postinstall, and then run the postboot
    /// actions. A `list` in a postinstall would stop a boot. A package
    /// names this action in BOTH its postinstall and its postboot: an
    /// install on a running chain lists in the first, a boot in the
    /// second.
    ///
    /// Words that could never be listed are still refused, as `list`
    /// refuses them (the name, the line, the category, a path that is not
    /// one): waiting does not mend them, and a package finds out the
    /// first time it is installed anywhere.
    #[action]
    fn listIfReady(folder: String, name: String, line: String, category: String) -> bool {
        match put_listing(get_sender(), folder, name, line, category) {
            Ok(()) => true,
            Err(NO_SITE | NO_FOLDER) => false,
            Err(why) => abort_message(why),
        }
    }

    const NO_SITE: &str = "you have no site: the store lists apps with a site deployed";
    const NO_FOLDER: &str = "there is no such folder in your files";

    /// Lists `app`, or brings its listing up to date. An error is why it
    /// may not be listed: `NO_SITE` and `NO_FOLDER` are what is not there
    /// (yet); anything else is wrong with the words.
    fn put_listing(
        app: AccountNumber,
        folder: String,
        name: String,
        line: String,
        category: String,
    ) -> Result<(), &'static str> {
        if !text_ok(&name, MAX_NAME) {
            return Err("an app's name is 1 to 40 bytes of text");
        }
        if !(line.is_empty() || text_ok(&line, MAX_LINE)) {
            return Err("the line about an app is at most 100 bytes of text");
        }
        let category = category_of(&category).ok_or("not a category of the store")?;
        if !(folder.len() <= MAX_PATH && folder.starts_with('/')) {
            return Err("not a folder of your files");
        }
        let site_id = folder_id_of_site(app).ok_or(NO_SITE)?;
        let folder_id = folder_id(app, &folder, "").ok_or(NO_FOLDER)?;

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
            return Ok(());
        }
        table.put(&row).unwrap();
        Wrapper::emit().history().listed(
            Audience::public(),
            app,
            row.name,
            row.line,
            row.category,
            row.folder_id,
            row.published,
            row.updated,
        );
        AppStoreUi::Listing { app, listed: true }.emit_public();
        Ok(())
    }

    fn folder_id_of_site(app: AccountNumber) -> Option<String> {
        folder_id(app, "site", "")
    }

    fn drop_listing(app: AccountNumber) {
        ListingTable::new().erase(&app);
        Wrapper::emit().history().unlisted(Audience::public(), app);
        AppStoreUi::Listing { app, listed: false }.emit_public();
    }

    /// The sender takes itself out of the store. What accounts added
    /// stays as it is.
    #[action]
    fn unlist() {
        let app = get_sender();
        require(
            ListingTable::new().get_index_pk().get(&app).is_some(),
            "you are not listed",
        );
        drop_listing(app);
    }

    /// Removes the listing of `app` if it is no longer true: the site it
    /// was listed with is not the account's site any more. Anyone may
    /// send it. Answers whether a row was removed.
    #[action]
    fn refresh(app: AccountNumber) -> bool {
        let Some(row) = ListingTable::new().get_index_pk().get(&app) else {
            return false;
        };
        if listing_true(
            &row,
            folder_id_of_site(app).as_deref(),
            folder_id(app, &row.folder, "").as_deref(),
        ) {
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
            require(
                hidden.get_index_pk().get(&(account, app)).is_some(),
                "you have that app already",
            );
            hidden.erase(&(account, app));
            Wrapper::emit()
                .history()
                .shown(Audience::of(&[account]), account, app, true);
            mine(account, app, true, 0);
            return;
        }
        require(
            ListingTable::new().get_index_pk().get(&app).is_some(),
            "that app is not in the store",
        );
        let table = AddedTable::new();
        require(
            table.get_index_pk().get(&(account, app)).is_none(),
            "you have that app already",
        );
        table.put(&Added { account, app }).unwrap();
        let added = count(app, true);
        Wrapper::emit()
            .history()
            .added(Audience::public(), account, app, true, added);
        mine(account, app, true, added);
    }

    /// The sender removes `app`. An app it added: the row is deleted and
    /// its count is one less. A pre-added app: a row that hides it for
    /// the sender.
    #[action]
    fn remove(app: AccountNumber) {
        let account = get_sender();
        if pre_added(get_service()).contains(&app) {
            let hidden = HiddenTable::new();
            require(
                hidden.get_index_pk().get(&(account, app)).is_none(),
                "you do not have that app",
            );
            hidden.put(&Hidden { account, app }).unwrap();
            Wrapper::emit()
                .history()
                .shown(Audience::of(&[account]), account, app, false);
            mine(account, app, false, 0);
            return;
        }
        let table = AddedTable::new();
        require(
            table.get_index_pk().get(&(account, app)).is_some(),
            "you do not have that app",
        );
        table.erase(&(account, app));
        let added = count(app, false);
        Wrapper::emit()
            .history()
            .added(Audience::public(), account, app, false, added);
        mine(account, app, false, added);
    }

    /// Says to `account`, and to nobody else, that it has `app` now
    /// (`on`) or no longer, and how many accounts added the app.
    fn mine(account: AccountNumber, app: AccountNumber, on: bool, added: u64) {
        AppStoreUi::Mine {
            account,
            app,
            on,
            added,
        }
        .emit(&[account]);
    }

    /// Says a review of `app` by `account` (or, `stars` 0, its removal)
    /// to the two accounts it concerns.
    fn reviewed_ui(account: AccountNumber, app: AccountNumber, stars: u8, time: u32, now: &Rating) {
        let event = AppStoreUi::Reviewed {
            account,
            app,
            stars,
            time,
            bars: now.bars(),
        };
        if account == app {
            event.emit(&[account]);
        } else {
            event.emit(&[account, app]);
        }
    }

    fn set_pre_added(apps: Vec<AccountNumber>) {
        require(
            get_sender() == get_service(),
            "only the store's own account sets the pre-added apps",
        );
        require(apps.len() <= MAX_PRE_ADDED, "at most 24 apps are pre-added");
        for (i, app) in apps.iter().enumerate() {
            require(
                app.value != 0 && !apps[..i].contains(app),
                "an app is named once",
            );
        }
        // The same apps in the same order are no change: nothing is
        // written and nothing said, so no account's `myAppsStamp` moves.
        let table = PreAddedTable::new();
        if table
            .get_index_pk()
            .get(&())
            .is_some_and(|row| row.apps == apps)
        {
            return;
        }
        table.put(&PreAdded { apps: apps.clone() }).unwrap();
        Wrapper::emit()
            .history()
            .preAddedSet(Audience::public(), apps.clone());
        AppStoreUi::PreAddedSet {
            apps: BoundedList(apps),
        }
        .emit_public();
    }

    /// Sets the apps everybody has without adding them: at most 24, each
    /// an account, none twice. Only the store's own account, which the
    /// network owns.
    #[action]
    fn setPreAdded(apps: Vec<AccountNumber>) {
        set_pre_added(apps);
    }

    /// The apps everybody has, AS THE PACKAGE HAS THEM: kept only where
    /// no list was ever set. This is what installing the package sends,
    /// so that installing it again (an upgrade) leaves the list the
    /// network chose as it is. Only the store's own account.
    #[action]
    fn initPreAdded(apps: Vec<AccountNumber>) {
        require(
            get_sender() == get_service(),
            "only the store's own account sets the pre-added apps",
        );
        if PreAddedTable::new().get_index_pk().get(&()).is_none() {
            set_pre_added(apps);
        }
    }

    /// Writes the rating of `app` after one review went (`was`) and one
    /// came (`now`); 0 for none. The row is deleted with the last review.
    fn rate(app: AccountNumber, was: u8, now: u8) -> Rating {
        let table = RatingTable::new();
        let mut row = table
            .get_index_pk()
            .get(&app)
            .unwrap_or_else(|| Rating::of(app));
        if was != 0 {
            if let Err(fault) = row.discount(was) {
                abort_message(fault);
            }
        }
        if now != 0 {
            row.count(now);
        }
        if row.reviews() == 0 {
            table.erase(&app);
        } else {
            table.put(&row).unwrap();
        }
        row
    }

    /// The sender rates `app`, `stars` from 1 to 5, with `text`: plain
    /// text of at most 1,000 characters, which may be empty.
    ///
    /// REFUSED unless the sender has the app now (it added it, or the app
    /// is pre-added and the sender did not remove it). An account has one
    /// review of an app: sent again, this REPLACES it, stars, text and
    /// time.
    #[action]
    fn review(app: AccountNumber, stars: u8, text: String) {
        let account = get_sender();
        if let Err(why) = stars_ok(stars).and_then(|_| review_text_ok(&text)) {
            abort_message(why);
        }
        require(has_app(get_service(), account, app), ADD_TO_REVIEW);
        let table = ReviewTable::new();
        let was = table
            .get_index_pk()
            .get(&(app, account))
            .map_or(0, |row| row.stars);
        let time = now();
        table
            .put(&Review {
                app,
                account,
                stars,
                time,
                text,
            })
            .unwrap();
        let rating = rate(app, was, stars);
        Wrapper::emit().history().reviewed(
            Audience::public(),
            account,
            app,
            stars,
            was,
            time,
            rating.reviews(),
            rating.sum(),
        );
        reviewed_ui(account, app, stars, time, &rating);
    }

    /// The sender removes its own review of `app`. There is no other way
    /// a review goes: not the app's account, not the store's. An account
    /// that no longer has the app may still remove what it wrote.
    #[action]
    fn removeReview(app: AccountNumber) {
        let account = get_sender();
        let table = ReviewTable::new();
        let Some(row) = table.get_index_pk().get(&(app, account)) else {
            abort_message(NO_REVIEW)
        };
        table.erase(&(app, account));
        let rating = rate(app, row.stars, 0);
        Wrapper::emit().history().reviewRemoved(
            Audience::public(),
            account,
            app,
            row.stars,
            rating.reviews(),
            rating.sum(),
        );
        reviewed_ui(account, app, 0, 0, &rating);
    }

    /// `account` reviewed `app` with `stars`; `was`: the stars of the
    /// review this replaced, 0 if it is new. `reviews`, `sum`: how many
    /// reviews the app has now and all their stars together. (The text is
    /// in the review's row, not here.)
    #[event(history)]
    pub fn reviewed(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        stars: u8,
        was: u8,
        time: u32,
        reviews: u64,
        sum: u64,
    ) {
    }

    /// `account` removed its review of `app`, which had `stars`.
    #[event(history)]
    pub fn reviewRemoved(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        stars: u8,
        reviews: u64,
        sum: u64,
    ) {
    }

    /// Sets the apps featured at the top of the front page: at most 4.
    /// Only the store's own account.
    #[action]
    fn setFeatured(apps: Vec<AccountNumber>) {
        require(
            get_sender() == get_service(),
            "only the store's own account sets the featured apps",
        );
        require(
            apps.len() <= crate::MAX_FEATURED,
            "at most 4 apps are featured",
        );
        for (i, app) in apps.iter().enumerate() {
            require(
                app.value != 0 && !apps[..i].contains(app),
                "an app is named once",
            );
        }
        FeaturedTable::new()
            .put(&Featured { apps: apps.clone() })
            .unwrap();
        Wrapper::emit()
            .history()
            .featuredSet(Audience::public(), apps.clone());
        AppStoreUi::FeaturedSet {
            apps: BoundedList(apps),
        }
        .emit_public();
    }

    /// The featured apps are now these.
    #[event(history)]
    pub fn featuredSet(audience: Audience, apps: Vec<AccountNumber>) {}

    /// `app` is listed, or its listing changed: the row's new values.
    #[event(history)]
    pub fn listed(
        audience: Audience,
        app: AccountNumber,
        name: String,
        line: String,
        category: u8,
        folder_id: String,
        published: u32,
        updated: u32,
    ) {
    }

    /// `app` is no longer listed.
    #[event(history)]
    pub fn unlisted(audience: Audience, app: AccountNumber) {}

    /// `account` added (`on`) or removed `app`; `count`: how many
    /// accounts have added it now.
    #[event(history)]
    pub fn added(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        on: bool,
        count: u64,
    ) {
    }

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
