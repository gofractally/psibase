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
//! - `GET /listing/<app>/icon`, `/banner` and `/shot/<n>`: a listing's
//!   pictures, read from the app's deployed folder in the file store and
//!   answered from THIS host, so that a visitor of the store needs no
//!   session at each app's own host. Only the fixed names of the
//!   convention are read, each within its bound, each sent as a picture
//!   and sandboxed: never as a page.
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
/// The most apps of an account one request is given.
pub const MAX_MINE: usize = 200;

#[psibase::service(name = "appstore+1")]
mod service {
    use crate::listing::{self, Control};
    use crate::{MAX_MINE, MAX_PAGE, MAX_SCAN};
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
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    fn count(app: AccountNumber) -> u64 {
        CountTable::with_service(STORE).get_index_pk().get(&app).map_or(0, |row| row.added)
    }

    /// The card of a row, or nothing where the row is no longer true.
    fn card(row: &Listing, pre: &[AccountNumber]) -> Option<Card> {
        if !listing::is_true(row) {
            return None;
        }
        Some(Card {
            account: row.app.to_string(),
            name: row.name.clone(),
            line: row.line.clone(),
            category: CATEGORIES.get(row.category as usize).copied().unwrap_or("tools").to_string(),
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
            let Some(user) = self.user else { return Err("sign in to see your apps".to_string()) };
            let hidden = HiddenTable::with_service(STORE);
            let mut apps: Vec<AccountNumber> = pre_added(STORE).into_iter().filter(|app| hidden.get_index_pk().get(&(user, *app)).is_none()).collect();
            let from_pre = apps.len();
            for row in AddedTable::with_service(STORE).get_index_pk().range((user, AccountNumber::new(0))..=(user, AccountNumber::new(u64::MAX))).take(MAX_MINE) {
                if !apps[..from_pre].contains(&row.app) {
                    apps.push(row.app);
                }
            }
            Ok(apps)
        }
    }

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words.
    type Answer<T> = Result<T, String>;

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
        fn apps(&self, category: Option<String>, search: Option<String>, first: Option<u32>, after: Option<String>) -> Answer<CardPage> {
            let first = (first.unwrap_or(24) as usize).clamp(1, MAX_PAGE);
            let prefix = name_key(search.as_deref().unwrap_or(""));
            if prefix.len() > appstore::MAX_NAME {
                return Ok(CardPage::default());
            }
            let category = match category.as_deref() {
                None | Some("") => None,
                Some(name) => Some(category_of(name).ok_or_else(|| "not a category of the store".to_string())?),
            };
            // The cursor is the account of the last card: its row says where the walk goes on.
            let table = ListingTable::with_service(STORE);
            let from = match after.as_deref().filter(|c| !c.is_empty()) {
                None => (prefix.clone(), AccountNumber::new(0)),
                Some(cursor) => {
                    let app = AccountNumber::from_exact(cursor).map_err(|_| "not a cursor of this list".to_string())?;
                    let row = table.get_index_pk().get(&app).ok_or_else(|| "that app is no longer listed: start again".to_string())?;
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
                    page.edges.push(CardEdge { cursor: row.app.to_string(), node });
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
                    for row in table.get_index_by_category().range((category, from.0, from.1)..(category + 1, String::new(), AccountNumber::new(0))) {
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
            let row = ListingTable::with_service(STORE).get_index_pk().get(&account)?;
            let pre = pre_added(STORE);
            let card = card(&row, &pre)?;
            let manifest = listing::manifest(&row);
            let works_with = manifest
                .dependencies
                .iter()
                .map(|(account, reason)| Dependency {
                    account: account.to_string(),
                    name: ListingTable::with_service(STORE).get_index_pk().get(account).map(|row| row.name).unwrap_or_default(),
                    reason: reason.clone(),
                })
                .collect();
            Some(AppPage {
                developer_name: listing::display_name(account),
                control: listing::control(account),
                about: listing::about(&row),
                shots: listing::shots(&row),
                works_with,
                source: manifest.source,
                terms: listing::terms(&row),
                mine: self.user.is_some_and(|user| has_app(STORE, user, account)),
                card,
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
                .map(|app| {
                    table.get_index_pk().get(&app).and_then(|row| card(&row, &pre)).unwrap_or_else(|| Card {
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
                    })
                })
                .collect())
        }

        /// The apps featured at the top of the front page: those of the
        /// store's list (at most 4) that are listed now.
        fn featured(&self) -> Vec<Card> {
            let pre = pre_added(STORE);
            let table = ListingTable::with_service(STORE);
            FeaturedTable::with_service(STORE).get_index_pk().get(&()).map(|row| row.apps).unwrap_or_default().iter().filter_map(|app| card(&table.get_index_pk().get(app)?, &pre)).collect()
        }

        /// The apps everybody has without adding them.
        fn preAdded(&self) -> Vec<String> {
            pre_added(STORE).iter().map(|app| app.to_string()).collect()
        }
    }

    #[action]
    fn serveSys(request: HttpRequest, _socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request.headers.iter().any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        // The pictures, then the queries (`POST /pql`, `GET /pql-schema`);
        // anything else is a file of the store's own site, kept in Files.
        listing::serve(&request).or_else(|| serve_pql(&request, &Query { user })).or_else(|| psibase::serve_site(&request, "site"))
    }
}
