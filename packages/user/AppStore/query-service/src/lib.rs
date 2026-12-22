//! `appstore+1`: what the store's pages read (gofractally/psibase#2485;
//! `../../STORE.md`).
//!
//! - The queries: the listed apps (all, by category, by the start of a
//!   name), one app's page, the apps of the account that asks. ONE GraphQL
//!   schema, SERVED AS pql AND NOTHING ELSE (as `forum+1`): a client
//!   compiles its query text against the schema published at
//!   `/pql-schema` and posts the compiled query to `/pql`; no query text
//!   is parsed here. (The client plugin sends its text through the host,
//!   which compiles it.)
//! - REVIEWS are other people's words, and public: an app's rating (how
//!   many reviews, the average, how many gave each number of stars), its
//!   reviews newest first, at most 20 at a time, and the asker's own. A
//!   review's text is given out as the text it is.
//! - `GET /listing/<app>/icon`, `/banner` and `/shot/<n>`: a listing's
//!   pictures, read from the app's deployed folder in the file store and
//!   answered from THIS host, so that a visitor of the store needs no
//!   session at each app's own host. Only the fixed names of the
//!   convention are read, each within its bound, each sent as a picture
//!   and sandboxed: never as a page.
//! - `GET /listing/<app>/signer`: the signer module of a key type
//!   (gofractally/psibase#2554), the one fixed file at the top of the
//!   listed folder, by the same door. The module only: no test vectors
//!   are served.
//! - Anything else is a file of the store's own site, which is kept in
//!   Files (the folder `site` of this account's files).
//!
//! A LISTING IS SHOWN ONLY WHILE IT IS TRUE: the site it was listed with
//! is the account's site now. Everything a developer wrote (name, line,
//! description, links) is given out as text; how an app's account is
//! controlled is computed here from the chain and never taken from the
//! developer.
#![allow(non_snake_case)]

pub mod listing;

/// The most cards one request is given.
pub const MAX_PAGE: usize = 48;
/// The most rows one request walks to fill a page (rows whose listing is
/// no longer true are passed over).
pub const MAX_SCAN: usize = 400;
/// The most reviews one request is given.
pub const MAX_REVIEWS: usize = 20;
/// The most apps of an account one request is given.
pub const MAX_MINE: usize = 200;

/// An average in tenths of a star as it is shown: "4.6"; "" for none.
pub fn average_says(tenths: u32) -> String {
    if tenths == 0 {
        String::new()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

#[psibase::service(name = "appstore+1", query = "Query")]
mod service {
    use crate::listing::{self, Control};
    use crate::{MAX_MINE, MAX_PAGE, MAX_REVIEWS, MAX_SCAN};
    use appstore::tables::*;
    use appstore::{category_of, has_app, name_key, pre_added, CATEGORIES};
    use psibase::services::http_server;
    use psibase::*;

    const STORE: AccountNumber = appstore::Wrapper::SERVICE;

    /// An app as a card shows it.
    #[derive(psio::GraphqlObject, Clone)]
    struct Card {
        account: String,
        name: String,
        line: String,
        category: String,
        /// Whether the listing has an icon (`/listing/<account>/icon`)
        /// and a banner (`/listing/<account>/banner`) the store shows.
        icon: bool,
        banner: bool,
        /// The id of the listed folder: it changes when the listing does.
        version: String,
        /// How the app's account is controlled: "" (one key: nothing is
        /// shown), "robot" (no key), "lock" (more than one key), "other".
        control: String,
        /// How many accounts added it. Not counted for a pre-added app.
        added: u64,
        pre_added: bool,
        published: u32,
        updated: u32,
        /// How many reviews it has, and their average in tenths of a star
        /// (46: 4.6). Both 0 where nobody reviewed it.
        reviews: u64,
        rating: u32,
    }

    /// How an app is rated.
    #[derive(psio::GraphqlObject, Clone, Default)]
    struct RatingSummary {
        reviews: u64,
        /// The average in tenths of a star, to the nearest; 0 for none.
        tenths: u32,
        /// The average as it is shown, to one decimal ("4.6"); "" for none.
        average: String,
        /// How many reviews gave 5, 4, 3, 2 and 1 stars, in that order.
        bars: Vec<u32>,
    }

    /// A review: somebody else's words, as text.
    #[derive(psio::GraphqlObject, Clone)]
    struct ReviewNode {
        account: String,
        /// The account's own name for itself (Profile), or "".
        name: String,
        stars: u32,
        /// Seconds: when it was written, or last replaced.
        time: u32,
        text: String,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct ReviewPage {
        /// Newest first.
        reviews: Vec<ReviewNode>,
        has_next_page: bool,
        /// The account of the last review given: `after` of the next page.
        end_cursor: String,
    }

    #[derive(psio::GraphqlObject)]
    struct CardEdge {
        node: Card,
        cursor: String,
    }

    #[derive(psio::GraphqlObject, Default)]
    struct CardPage {
        edges: Vec<CardEdge>,
        has_next_page: bool,
        end_cursor: String,
    }

    #[derive(psio::GraphqlObject)]
    struct Dependency {
        account: String,
        /// The app's listed name, if it is listed.
        name: String,
        reason: String,
    }

    /// An app's page.
    #[derive(psio::GraphqlObject)]
    struct AppPage {
        card: Card,
        /// The developer account's own name for itself (Profile), or "".
        developer_name: String,
        control: Control,
        /// The description, as the developer's markdown text. "" for none.
        about: String,
        /// The numbers of the screenshots there are (`/listing/<account>/shot/<n>`).
        shots: Vec<u32>,
        works_with: Vec<Dependency>,
        /// Where the source code is: an https link, or "".
        source: String,
        /// The app's terms of service, as its markdown text. "" for none.
        terms: String,
        /// Whether the account that asks has it. False for a visitor.
        mine: bool,
        rating: RatingSummary,
        /// The asker's own review of it, if it wrote one.
        my_review: Option<ReviewNode>,
        /// The bytes of a person's files the app states it needs
        /// (`minQuota` of its `profile.json`); 0: it states nothing.
        min_quota: u64,
        /// Why what it states cannot be read, in words; "": it can.
        /// With a fault `min_quota` is 0 and means nothing.
        quota_fault: String,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    fn count(app: AccountNumber) -> u64 {
        CountTable::with_service(STORE)
            .get_index_pk()
            .get(&app)
            .map_or(0, |row| row.added)
    }

    fn rating_row(app: AccountNumber) -> Rating {
        RatingTable::with_service(STORE)
            .get_index_pk()
            .get(&app)
            .unwrap_or_else(|| Rating::of(app))
    }

    fn rating(app: AccountNumber) -> RatingSummary {
        let row = rating_row(app);
        RatingSummary {
            reviews: row.reviews(),
            tenths: row.tenths(),
            average: crate::average_says(row.tenths()),
            bars: row.bars().into_iter().rev().collect(),
        }
    }

    fn review_node(row: Review) -> ReviewNode {
        ReviewNode {
            account: row.account.to_string(),
            name: listing::display_name(row.account),
            stars: row.stars as u32,
            time: row.time,
            text: row.text,
        }
    }

    fn review_of(app: AccountNumber, account: AccountNumber) -> Option<ReviewNode> {
        ReviewTable::with_service(STORE)
            .get_index_pk()
            .get(&(app, account))
            .map(review_node)
    }

    /// The card of a row, or nothing where the row is no longer true.
    fn card(row: &Listing, pre: &[AccountNumber]) -> Option<Card> {
        if !listing::is_true(row) {
            return None;
        }
        let rated = rating_row(row.app);
        Some(Card {
            reviews: rated.reviews(),
            rating: rated.tenths(),
            account: row.app.to_string(),
            name: row.name.clone(),
            line: row.line.clone(),
            category: CATEGORIES
                .get(row.category as usize)
                .copied()
                .unwrap_or("tools")
                .to_string(),
            icon: listing::icon(row).is_some(),
            banner: listing::banner(row).is_some(),
            version: row.folder_id.clone(),
            control: listing::control(row.app).kind,
            added: count(row.app),
            pre_added: pre.contains(&row.app),
            published: row.published,
            updated: row.updated,
        })
    }

    impl Query {
        /// The apps of the account that asks: the pre-added ones it did
        /// not remove, then the ones it added. At most 200.
        fn mine(&self) -> Result<Vec<AccountNumber>, String> {
            let Some(user) = self.user else {
                return Err("sign in to see your apps".to_string());
            };
            let hidden = HiddenTable::with_service(STORE);
            let mut apps: Vec<AccountNumber> = pre_added(STORE)
                .into_iter()
                .filter(|app| hidden.get_index_pk().get(&(user, *app)).is_none())
                .collect();
            let from_pre = apps.len();
            for row in AddedTable::with_service(STORE)
                .get_index_pk()
                .range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX)))
                .take(MAX_MINE)
            {
                if !apps[..from_pre].contains(&row.app) {
                    apps.push(row.app);
                }
            }
            Ok(apps)
        }
    }

    /// The block of the newest of the store's history events `event`: of
    /// `account`'s own (`added`, `shown`: each carries the account in its
    /// column `account`, which the package indexes), or, with no account,
    /// of them all (`preAddedSet`, of which there is one for each change
    /// of the network's list). 0: there is none. One row is come to: the
    /// newest. Its block is the node's own record of blocks (the newest
    /// `blockStart` at or before the event).
    fn last_block_of(event: &str, account: Option<AccountNumber>) -> u32 {
        let of = if account.is_some() {
            "WHERE account = ? "
        } else {
            ""
        };
        let sql = format!(
            "SELECT r.id AS id, b.blockNum AS block FROM \
             (SELECT ROWID AS id FROM \"history.appstore.{event}\" {of}\
             ORDER BY ROWID DESC LIMIT 1) r \
             LEFT JOIN \"history.transact.blockStart\" b ON b.ROWID=(\
             SELECT ROWID FROM \"history.transact.blockStart\" \
             WHERE ROWID<=r.id ORDER BY ROWID DESC LIMIT 1)"
        );
        let json = psibase::services::r_events::Wrapper::call().sqlQuery(
            sql,
            account
                .iter()
                .map(|account| account.to_string().into())
                .collect(),
        );
        let rows: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
        let number = |value: &serde_json::Value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        };
        rows.get(0)
            .and_then(|row| number(&row["block"]))
            .and_then(|block| u32::try_from(block).ok())
            .unwrap_or(0)
    }

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words.
    type Answer<T> = Result<T, String>;

    /// The most added apps one `cardsOf` answers (as `apps`).
    const CARDS_OF_AT_ONCE: u32 = 48;

    /// The card of `app` as its listing has it now; where it has none
    /// (a pre-added app of the network with no listing, or one whose
    /// listing is no longer true) its account and `preAdded` only.
    fn card_or_bare(table: &ListingTable, app: AccountNumber, pre: &[AccountNumber]) -> Card {
        table
            .get_index_pk()
            .get(&app)
            .and_then(|row| card(&row, pre))
            .unwrap_or_else(|| Card {
                account: app.to_string(),
                name: String::new(),
                line: String::new(),
                category: String::new(),
                icon: false,
                banner: false,
                version: String::new(),
                control: String::new(),
                added: 0,
                pre_added: pre.contains(&app),
                published: 0,
                updated: 0,
                reviews: 0,
                rating: 0,
            })
    }

    // The query root, on psio's engine alone: each method is a field, its
    // parameters the field's arguments, an `Err` the field's error.
    #[psio::graphql_object]
    impl Query {
        /// The store's categories, in its order.
        fn categories(&self) -> Vec<String> {
            CATEGORIES.iter().map(|c| c.to_string()).collect()
        }

        /// The listed apps in the order of their names: all, those of one
        /// `category`, those whose name starts with `search`. At most 48
        /// at a time; `after`: the cursor of the last one had.
        fn apps(
            &self,
            category: Option<String>,
            search: Option<String>,
            first: Option<u32>,
            after: Option<String>,
        ) -> Answer<CardPage> {
            let first = (first.unwrap_or(24) as usize).clamp(1, MAX_PAGE);
            let prefix = name_key(search.as_deref().unwrap_or(""));
            if prefix.len() > appstore::MAX_NAME {
                return Ok(CardPage::default());
            }
            let category = match category.as_deref() {
                None | Some("") => None,
                Some(name) => Some(
                    category_of(name).ok_or_else(|| "not a category of the store".to_string())?,
                ),
            };
            // The cursor is the account of the last card: its row says where the walk goes on.
            let table = ListingTable::with_service(STORE);
            let from = match after.as_deref().filter(|c| !c.is_empty()) {
                None => (prefix.clone(), AccountNumber::new(0)),
                Some(cursor) => {
                    let app = AccountNumber::from_exact(cursor)
                        .map_err(|_| "not a cursor of this list".to_string())?;
                    let row = table
                        .get_index_pk()
                        .get(&app)
                        .ok_or_else(|| "that app is no longer listed: start again".to_string())?;
                    (row.name_key, AccountNumber::new(app.value + 1))
                }
            };
            let pre = pre_added(STORE);
            let mut page = CardPage::default();
            let mut walked = 0;
            let mut take = |row: Listing| -> bool {
                if !row.name_key.starts_with(&prefix) {
                    return false;
                }
                walked += 1;
                if page.edges.len() == first || walked > MAX_SCAN {
                    page.has_next_page = true;
                    return false;
                }
                page.end_cursor = row.app.to_string();
                if let Some(node) = card(&row, &pre) {
                    page.edges.push(CardEdge {
                        cursor: row.app.to_string(),
                        node,
                    });
                }
                true
            };
            match category {
                None => {
                    for row in table.get_index_by_name().range(from..) {
                        if !take(row) {
                            break;
                        }
                    }
                }
                Some(category) => {
                    for row in table.get_index_by_category().range(
                        (category, from.0, from.1)
                            ..(category + 1, String::new(), AccountNumber::new(0)),
                    ) {
                        if !take(row) {
                            break;
                        }
                    }
                }
            }
            Ok(page)
        }

        /// One app's page. None: it is not listed, or its listing is no
        /// longer true.
        fn app(&self, account: String) -> Option<AppPage> {
            let account = AccountNumber::from_exact(&account).ok()?;
            let row = ListingTable::with_service(STORE)
                .get_index_pk()
                .get(&account)?;
            let pre = pre_added(STORE);
            let card = card(&row, &pre)?;
            let manifest = listing::manifest(&row);
            let works_with = manifest
                .dependencies
                .iter()
                .map(|(account, reason)| Dependency {
                    account: account.to_string(),
                    name: ListingTable::with_service(STORE)
                        .get_index_pk()
                        .get(account)
                        .map(|row| row.name)
                        .unwrap_or_default(),
                    reason: reason.clone(),
                })
                .collect();
            let stated = listing::min_quota(&row);
            Some(AppPage {
                min_quota: stated.unwrap_or(0),
                quota_fault: stated.err().unwrap_or("").to_string(),
                developer_name: listing::display_name(account),
                control: listing::control(account),
                about: listing::about(&row),
                shots: listing::shots(&row),
                works_with,
                source: manifest.source,
                terms: listing::terms(&row),
                mine: self.user.is_some_and(|user| has_app(STORE, user, account)),
                rating: rating(account),
                my_review: self.user.and_then(|user| review_of(account, user)),
                card,
            })
        }

        /// The number of the block in which the list `account` sees
        /// (`myApps`, `dock`) last changed: by its own act (it added an
        /// app, removed one, hid a pre-added one or took it back), or
        /// because the apps everybody has were set anew (`setPreAdded`),
        /// whichever is later. 0: neither ever happened (or the node keeps
        /// no events that far back). Of any account, TO ANYBODY WHO IS
        /// SIGNED IN: a page that kept an account's list asks this one
        /// number to know whether what it kept is still so
        /// (gofractally/psibase#2315). NOBODY IS REFUSED: the store is a
        /// public app, and when a named account changed its apps is not
        /// for somebody who is no account.
        //
        // A BLOCK NUMBER AND NOT A HASH OF THE LIST: the list is the
        // account's own, and a hash of a small set lets anybody test a
        // guess of what is in it. The number says only when.
        //
        // NO ROW IS KEPT FOR IT: it is read from the events the changes
        // emit already (`added` and `shown`, by the index over their
        // account; `preAddedSet`, the newest).
        fn myAppsStamp(&self, account: String) -> Answer<u32> {
            if self.user.is_none() {
                return Err("sign in to ask when an account's apps changed".to_string());
            }
            let account = AccountNumber::from_exact(&account)
                .map_err(|_| "that is not an account".to_string())?;
            Ok(last_block_of("added", Some(account))
                .max(last_block_of("shown", Some(account)))
                .max(last_block_of("preAddedSet", None)))
        }

        /// Whether `account` ADDED `app`: its row of the store's table
        /// (one keyed read). An add is public (the event `added` is to
        /// everybody), so this is answered to anybody, of any account.
        /// It says nothing of the apps everybody has without adding
        /// them: whether an account hid one of those is the account's
        /// own, and is not answered here (false for a pre-added app).
        ///
        /// What it is for: the store's client plugin, which is told the
        /// account a person ACTS AS and must know whether THAT account's
        /// add has reached the chain. The other reads of an account's
        /// apps (`myApps`, `app { mine }`) answer for whoever's session
        /// asks, which while a person acts as another account is the
        /// person's and not that account's.
        fn added(&self, account: String, app: String) -> bool {
            let (Ok(account), Ok(app)) = (
                AccountNumber::from_exact(&account),
                AccountNumber::from_exact(&app),
            ) else {
                return false;
            };
            AddedTable::with_service(STORE)
                .get_index_pk()
                .get(&(account, app))
                .is_some()
        }

        /// THE APPS OF `account`, AS CARDS, in a dock's order: the apps
        /// everybody has without adding them, then the ones the account
        /// ADDED, by app. Paged: at most `first` (48 at the most) of the
        /// added ones after the app `after`; the first page (no `after`)
        /// begins with the pre-added ones (at most 24, which do not
        /// count against `first`). An app that has no listing now has
        /// its account and `preAdded` and nothing else, as in `myCards`.
        ///
        /// TO ANYBODY, OF ANY ACCOUNT: an add is public (the event
        /// `added` is to everybody), and this is the same table read by
        /// its key's prefix, the account. What is NOT public is which
        /// pre-added apps an account took out of its own dock: those are
        /// left out ONLY where the asker is the account itself; anybody
        /// else is answered every pre-added app.
        ///
        /// What it is for: the store's client plugin answers the apps of
        /// the account it is TOLD, which while a person acts as another
        /// account is that account and not the one whose session asks
        /// (`myApps` and `myCards` answer for the session).
        fn cardsOf(&self, account: String, first: u32, after: Option<String>) -> Answer<CardPage> {
            let account = AccountNumber::from_exact(&account)
                .map_err(|_| "that is not an account".to_string())?;
            let first = first.clamp(1, CARDS_OF_AT_ONCE) as usize;
            let pre = pre_added(STORE);
            let table = ListingTable::with_service(STORE);
            let edge = |app: AccountNumber| CardEdge {
                node: card_or_bare(&table, app, &pre),
                cursor: app.to_string(),
            };
            let mut edges = Vec::new();
            let from = match after.as_deref().filter(|after| !after.is_empty()) {
                Some(after) => {
                    let after = AccountNumber::from_exact(after)
                        .map_err(|_| "not a place in the list".to_string())?;
                    match after.value.checked_add(1) {
                        Some(next) => AccountNumber::new(next),
                        None => return Ok(CardPage::default()),
                    }
                }
                None => {
                    let own = self.user == Some(account);
                    let hidden = HiddenTable::with_service(STORE);
                    edges.extend(
                        pre.iter()
                            .filter(|app| {
                                !own || hidden.get_index_pk().get(&(account, **app)).is_none()
                            })
                            .map(|app| edge(*app)),
                    );
                    AccountNumber::new(0)
                }
            };
            let rows = AddedTable::with_service(STORE).get_index_pk();
            let mut added = rows
                .range((account, from)..=(account, AccountNumber::new(u64::MAX)))
                .filter(|row| !pre.contains(&row.app));
            let mut end_cursor = String::new();
            for row in added.by_ref().take(first) {
                end_cursor = row.app.to_string();
                edges.push(edge(row.app));
            }
            Ok(CardPage {
                has_next_page: added.next().is_some(),
                end_cursor,
                edges,
            })
        }

        /// The apps of the account that asks: the pre-added ones it did
        /// not remove, then the ones it added. At most 200. Only the
        /// account itself is answered here.
        fn myApps(&self) -> Answer<Vec<String>> {
            Ok(self.mine()?.iter().map(|app| app.to_string()).collect())
        }

        /// The same apps as a dock shows them (`myApps`, in its order):
        /// each with its card where it is listed now. An app that is not
        /// in the store (a pre-added app of the network that has no
        /// listing, or one whose listing is no longer true) has its
        /// account and `preAdded` and nothing else: its name is "".
        fn myCards(&self) -> Answer<Vec<Card>> {
            let pre = pre_added(STORE);
            let table = ListingTable::with_service(STORE);
            Ok(self
                .mine()?
                .into_iter()
                .map(|app| card_or_bare(&table, app, &pre))
                .collect())
        }

        /// The apps featured at the top of the front page: those of the
        /// store's list (at most 4) that are listed now.
        fn featured(&self) -> Vec<Card> {
            let pre = pre_added(STORE);
            let table = ListingTable::with_service(STORE);
            FeaturedTable::with_service(STORE)
                .get_index_pk()
                .get(&())
                .map(|row| row.apps)
                .unwrap_or_default()
                .iter()
                .filter_map(|app| card(&table.get_index_pk().get(app)?, &pre))
                .collect()
        }

        /// How `app` is rated: the count, the average, and how many
        /// reviews gave each number of stars.
        fn rating(&self, app: String) -> Answer<RatingSummary> {
            Ok(rating(
                AccountNumber::from_exact(&app)
                    .map_err(|_| "that is not an account".to_string())?,
            ))
        }

        /// The reviews of `app`, newest first, at most 20 at a time;
        /// `after`: the `endCursor` of the page before. Public: every
        /// review is shown to everybody, whether or not its author still
        /// has the app.
        fn reviews(
            &self,
            app: String,
            first: Option<u32>,
            after: Option<String>,
        ) -> Answer<ReviewPage> {
            let app = AccountNumber::from_exact(&app)
                .map_err(|_| "that is not an account".to_string())?;
            let first = (first.unwrap_or(MAX_REVIEWS as u32) as usize).clamp(1, MAX_REVIEWS);
            let table = ReviewTable::with_service(STORE);
            // The cursor is the account of the last review given: its row says where the walk goes on.
            use std::ops::Bound::{Excluded, Included};
            let upper = match after.as_deref().filter(|c| !c.is_empty()) {
                None => Included((app, u32::MAX, AccountNumber::new(u64::MAX))),
                Some(cursor) => {
                    let account = AccountNumber::from_exact(cursor)
                        .map_err(|_| "not a cursor of this list".to_string())?;
                    let row = table
                        .get_index_pk()
                        .get(&(app, account))
                        .ok_or_else(|| "that review is no longer there: start again".to_string())?;
                    Excluded((app, row.time, account))
                }
            };
            let mut page = ReviewPage::default();
            let index = table.get_index_by_time();
            let range = index.range((Included((app, 0, AccountNumber::new(0))), upper));
            for row in range.rev() {
                if page.reviews.len() == first {
                    page.has_next_page = true;
                    break;
                }
                page.end_cursor = row.account.to_string();
                page.reviews.push(review_node(row));
            }
            Ok(page)
        }

        /// The asker's own review of `app`. None: it wrote none, or
        /// nobody is signed in.
        fn myReview(&self, app: String) -> Option<ReviewNode> {
            review_of(AccountNumber::from_exact(&app).ok()?, self.user?)
        }

        /// The apps everybody has without adding them.
        fn preAdded(&self) -> Vec<String> {
            pre_added(STORE).iter().map(|app| app.to_string()).collect()
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        // The pictures, then the queries (`POST /pql`, `GET /pql-schema`);
        // anything else is a file of the store's own site, kept in Files.
        listing::serve(&request)
            .or_else(|| serve_pql(&request, &Query { user }))
            .or_else(|| psibase::serve_site(&request, "site"))
    }
}
