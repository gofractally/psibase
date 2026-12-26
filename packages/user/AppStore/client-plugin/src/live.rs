//! The App Store's live schema: what its own view (and the dock, which
//! speaks as it) reads, as queries that are answered again when their
//! answer changes (gofractally/psibase#2583).
//!
//! A view prepares its queries against the schema this module's [`Root`]
//! publishes (`api/schema.bin`; the same as text, with every field's
//! description, is `api/schema.graphql`), opens each with `live`, and is
//! handed the first answer at once and the next whenever what the query
//! selects changed. It keeps no event handler, no timer, and never decides
//! when to read again.
//!
//! HOW AN ANSWER IS MADE. A resolver never waits and asks nobody. Each
//! field is answered from reads of the store's own query service: the
//! resolver NOTES the read it needs ([`Need`]) and answers null for the
//! moment; [`evaluate`] makes the noted reads and runs the query once more
//! over what they answered, until nothing is missing: an answer is given
//! whole. What was read is kept FOR EVERY OPEN QUERY (one read however
//! many views show it) until something is said to have changed it.
//!
//! WHEN IT IS MADE AGAIN, AND WHAT IS READ FOR IT. Nothing is read because
//! time passed. What says that something changed is THE SERVICE'S UI
//! EVENTS (`appstore::ui::AppStoreUi`), which the plugin follows for a
//! signed-in account ([`took`]):
//! - `Mine` (to the account alone: it added or removed an app, here or on
//!   another device): put into what is kept WITH NO READ. Whether the
//!   account has the app, the app's count on every card held, and the
//!   account's own apps (the card joins them if a card of the app is held
//!   and the app is not a pre-added one; else that one list is read).
//! - `Reviewed` (to the reviewer and to the app): the app's rating on its
//!   page and on every card held is replaced by the event's counters WITH
//!   NO READ; a removal takes the review out of what is held. The words of
//!   a review are not in the event: where a view shows the app's reviews
//!   (or the account's own), the newest are read once.
//! - `Listing` (to everybody; one for each deploy of a listed app): what
//!   is held of that app, and every list, is read again by the queries
//!   that select it. A listing's files are read by the store's queries,
//!   so nothing can be folded.
//! - `FeaturedSet`, `PreAddedSet` (to everybody; the store's own account
//!   sets them): the lists are read again.
//! - The subscription was lost and made again (events may have been
//!   missed), or another account signed in: everything is read again.
//! - The plugin's own command while the service's events are NOT followed
//!   (nobody's connection, a node with no place): what it changed is read
//!   again once it is applied.
//!
//! How many accounts added an app is said only to the account that added
//! it: on another account's open page the count is as of when it was read.
//!
//! A VISITOR (nobody signed in) is served what the store serves anybody:
//! the catalogue, read when its query is opened. No event is followed for
//! nobody, and nothing is read that the visitor's view did not select.
//!
//! WHO MAY OPEN ONE: this app's own view, and nobody else.
//!
//! A read that failed FAILS ITS FIELD: it is null and its reason is among
//! the answer's errors, in the plugin's words. The failure is KEPT, and
//! the read is made again when the view opens the query anew (its "Try
//! again"), or when something is said to have changed.

use crate::api::live::{AppEdge, Apps, Reviews, MAX_CARDS, MAX_LISTED};
use crate::api::{ApiHandler, AppPage, Card, Rating, Review};
use crate::{average_says, Store};
use appstore::ui::AppStoreUi;
use psibase::UiEvents;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, rt, Page, Result, Signal};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// The cards of one read of the list, and the reviews of one read: a view
/// that shows more is answered from several, each read once.
pub const CARDS_AT_ONCE: u32 = 24;
pub const REVIEWS_AT_ONCE: u32 = crate::MAX_REVIEWS;

thread_local! {
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// What was read, for every open query.
    static KEPT: RefCell<Kept> = RefCell::default();
    /// The node sends this plugin its service's events now.
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
    /// The newest block anything kept is known to be as of.
    static BLOCK: Cell<u32> = const { Cell::new(0) };
    /// How many events were put into what is kept: a read that was on its
    /// way meanwhile may lack them, and is made again.
    static FOLDS: Cell<u64> = const { Cell::new(0) };
    /// The one subscription is being kept.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct Kept {
    /// Who the reads were made for.
    user: String,
    reads: BTreeMap<Need, (u64, Read)>,
    /// How many times each was said to need reading: everything; the
    /// lists; the account's own apps; and, by app, its page and its
    /// reviews.
    all: u64,
    lists: u64,
    mine: u64,
    pages: BTreeMap<String, u64>,
    reviews: BTreeMap<String, u64>,
    /// By app: how many times the account's OWN review was said to have
    /// changed, and the count the app's page (which holds it) is as of.
    own_reviews: BTreeMap<String, u64>,
    own_review_read: BTreeMap<String, u64>,
}

/// What a read answered: its value, or the failure's words.
type Read = std::result::Result<Rc<dyn Any>, String>;

/// One read of the store's query service that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The featured apps' cards.
    Featured,
    /// [`CARDS_AT_ONCE`] cards of the list, after a cursor ("": the first).
    Apps {
        category: String,
        search: String,
        after: String,
    },
    /// One app's page.
    App(String),
    /// The cards of these apps, each by its account.
    Cards(Vec<String>),
    /// The signed-in account's own apps.
    MyCards,
    /// [`REVIEWS_AT_ONCE`] reviews of an app, after a cursor.
    Reviews { app: String, after: String },
    /// The signed-in account's own review of an app: read after an event
    /// said it changed, and put into the app's page.
    MyReview(String),
}

impl Kept {
    /// The count of changes a read of `need` is as of.
    fn count(&self, need: &Need) -> u64 {
        let of = |map: &BTreeMap<String, u64>, app: &String| map.get(app).copied().unwrap_or(0);
        self.all
            + match need {
                Need::Featured | Need::Apps { .. } | Need::Cards(_) => self.lists,
                Need::MyCards => self.lists + self.mine,
                Need::App(app) => of(&self.pages, app),
                Need::Reviews { app, .. } | Need::MyReview(app) => of(&self.reviews, app),
            }
    }
}

fn tell() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

fn kept<R>(f: impl FnOnce(&mut Kept) -> R) -> Option<R> {
    KEPT.try_with(|kept| f(&mut kept.borrow_mut())).ok()
}

/// Everything is to be read again by the queries that select it.
pub fn all_changed() {
    kept(|k| k.all += 1);
    tell();
}

/// The plugin's own command about `app` was applied. While the service's
/// events are followed the event says it, and nothing is read; otherwise
/// what the command changed is read again.
pub fn own_command(app: &str, review: bool) {
    if FOLLOWED.try_with(Cell::get).unwrap_or(false) {
        return;
    }
    kept(|k| {
        *k.pages.entry(app.to_string()).or_default() += 1;
        if review {
            *k.reviews.entry(app.to_string()).or_default() += 1;
        } else {
            k.mine += 1;
        }
    });
    tell();
}

/// Whether the node sends the plugin its service's events now.
pub fn followed(now: bool) {
    if FOLLOWED.try_with(|f| f.replace(now)).unwrap_or(now) != now {
        tell();
    }
}

/// A block something kept is as of.
pub fn at_block(block: u32) {
    let _ = BLOCK.try_with(|b| b.set(b.get().max(block)));
}

/// The rating a page shows, from the counters of an event (one star first).
fn rating_of(bars: &[u32; 5]) -> (Rating, u32) {
    let reviews: u64 = bars.iter().map(|n| *n as u64).sum();
    let sum: u64 = bars
        .iter()
        .zip(1u64..)
        .map(|(n, stars)| *n as u64 * stars)
        .sum();
    let tenths = if reviews == 0 {
        0
    } else {
        ((sum * 10 + reviews / 2) / reviews) as u32
    };
    (
        Rating {
            reviews,
            average: average_says(tenths),
            // (A page draws five stars first.)
            bars: bars.iter().rev().copied().collect(),
        },
        tenths,
    )
}

/// Every card of `app` that is held, in every read: changed by `change`.
fn each_card(reads: &mut BTreeMap<Need, (u64, Read)>, app: &str, change: &dyn Fn(&mut Card)) {
    for (need, (_, read)) in reads.iter_mut() {
        let Ok(value) = read else { continue };
        let next: Option<Rc<dyn Any>> = match need {
            Need::Featured | Need::MyCards => value.downcast_ref::<Vec<Card>>().and_then(|cards| {
                cards.iter().any(|c| c.account == app).then(|| {
                    let mut cards = cards.clone();
                    cards
                        .iter_mut()
                        .filter(|c| c.account == app)
                        .for_each(change);
                    Rc::new(cards) as Rc<dyn Any>
                })
            }),
            Need::Apps { .. } => value.downcast_ref::<Listed>().and_then(|page| {
                page.edges.iter().any(|e| e.node.account == app).then(|| {
                    let mut page = page.clone();
                    page.edges
                        .iter_mut()
                        .filter(|e| e.node.account == app)
                        .for_each(|e| change(&mut e.node));
                    Rc::new(page) as Rc<dyn Any>
                })
            }),
            Need::Cards(_) => value.downcast_ref::<Vec<Option<Card>>>().and_then(|cards| {
                cards.iter().flatten().any(|c| c.account == app).then(|| {
                    let mut cards = cards.clone();
                    cards
                        .iter_mut()
                        .flatten()
                        .filter(|c| c.account == app)
                        .for_each(change);
                    Rc::new(cards) as Rc<dyn Any>
                })
            }),
            Need::App(of) if of == app => {
                value.downcast_ref::<Option<AppPage>>().and_then(|page| {
                    page.clone().map(|mut page| {
                        change(&mut page.card);
                        Rc::new(Some(page)) as Rc<dyn Any>
                    })
                })
            }
            _ => None,
        };
        if let Some(next) = next {
            *read = Ok(next);
        }
    }
}

/// A card of `app` that is held anywhere.
fn card_held(reads: &BTreeMap<Need, (u64, Read)>, app: &str) -> Option<Card> {
    reads.iter().find_map(|(need, (_, read))| {
        let value = read.as_ref().ok()?;
        match need {
            Need::Featured | Need::MyCards => value
                .downcast_ref::<Vec<Card>>()?
                .iter()
                .find(|c| c.account == app)
                .cloned(),
            Need::Apps { .. } => value
                .downcast_ref::<Listed>()?
                .edges
                .iter()
                .find(|e| e.node.account == app)
                .map(|e| e.node.clone()),
            Need::Cards(_) => value
                .downcast_ref::<Vec<Option<Card>>>()?
                .iter()
                .flatten()
                .find(|c| c.account == app)
                .cloned(),
            Need::App(of) if of == app => value
                .downcast_ref::<Option<AppPage>>()?
                .as_ref()
                .map(|page| page.card.clone()),
            _ => None,
        }
        // (A card with no name is of an app that is not listed.)
        .filter(|card| !card.name.is_empty())
    })
}

fn number(account: &str) -> u64 {
    psibase::AccountNumber::from_exact(account).map_or(0, |a| a.value)
}

/// The signed-in account has `app` now (`on`) or no longer: put into
/// what is kept WITH NO READ. `added`: how many accounts added the app,
/// where that is known (the service's event says it; an add kept on this
/// device changes no count). Whether the account has the app, and its own
/// apps: the card joins them if a card of the app is held and the app is
/// not a pre-added one; else that one list is read.
fn fold_mine(k: &mut Kept, app: &str, on: bool, added: Option<u64>) {
    let app = app.to_string();
    each_card(&mut k.reads, &app, &|card| {
        if let (false, Some(added)) = (card.pre_added, added) {
            card.added = added;
        }
    });
    if let Some((_, Ok(value))) = k.reads.get_mut(&Need::App(app.clone())) {
        if let Some(Some(page)) = value.downcast_ref::<Option<AppPage>>() {
            let mut page = page.clone();
            page.mine = on;
            *value = Rc::new(Some(page));
        }
    }
    let card = card_held(&k.reads, &app);
    let mut folded = true;
    if let Some((_, Ok(value))) = k.reads.get_mut(&Need::MyCards) {
        if let Some(cards) = value.downcast_ref::<Vec<Card>>() {
            let mut cards = cards.clone();
            let at = cards.iter().position(|c| c.account == app);
            match (on, at, card) {
                (false, Some(at), _) => {
                    cards.remove(at);
                }
                (false, None, _) | (true, Some(_), _) => {}
                // The store's order: the pre-added apps, then the
                // ones the account added, by account.
                (true, None, Some(card)) if !card.pre_added => {
                    let place = cards
                        .iter()
                        .position(|c| !c.pre_added && number(&c.account) > number(&app))
                        .unwrap_or(cards.len());
                    if cards.len() < MAX_CARDS {
                        cards.insert(place, card);
                    }
                }
                // (No card of it is held, or it is a pre-added
                // app, whose place the store's list says.)
                (true, None, _) => folded = false,
            }
            *value = Rc::new(cards);
        }
    }
    if !folded {
        k.mine += 1;
    }
}

/// THE PLUGIN'S OWN WORD that the signed-in account has `app` now (`on`)
/// or no longer, WITH NO TRANSACTION: an add kept on this device
/// (`crate::kept`), or one taken back before it reached the chain. Folded
/// as the service's own event is, and every view is told at once.
pub fn own_mine(app: &str, on: bool) {
    kept(|k| fold_mine(k, app, on, None));
    tell();
}

/// ONE EVENT OF THE SERVICE, as a subscriber is sent it (its type bits and
/// its data), of `block`, for the signed-in `user`: put into what is kept
/// with no read where the event says enough, and otherwise what it
/// changed is marked to be read again by the queries that select it.
/// Whether anything a query may select changed.
///
/// WHOSE AN EVENT IS, IS SAID BY NUMBER. An event's account is a number;
/// `user` is the NAME the account signed in with. Where the name does not
/// fit the number (a hashed account) the number's text is `#…` and never
/// that name: an account's text is not compared with `user`
/// (`psibase_client_plugin::names`, gofractally/psibase#2718). A review's
/// author, which the store writes as the text of its number, is held to
/// the event's account by number too.
pub fn took(user: &str, block: u32, type_bits: u64, data: &[u8]) -> bool {
    let Some(event) = AppStoreUi::decode(type_bits, data) else {
        return false;
    };
    at_block(block);
    let _ = FOLDS.try_with(|n| n.set(n.get() + 1));
    // (The number of who is signed in: `listen` hands on nothing once that
    // is no longer `user`.)
    let me = rt::user_number().value;
    kept(|k| match event {
        AppStoreUi::Mine {
            account,
            app,
            on,
            added,
        } => {
            // (Sent to the account alone: another's is nobody's here.)
            if account.value != me || k.user != user {
                return false;
            }
            let app = app.to_string();
            // (The chain has spoken of this app: an add of it kept here is over.)
            crate::kept::settled(&app);
            fold_mine(k, &app, on, Some(added));
            true
        }
        AppStoreUi::Reviewed {
            account,
            app,
            stars,
            bars,
            ..
        } => {
            let app = app.to_string();
            let (rating, tenths) = rating_of(&bars);
            each_card(&mut k.reads, &app, &|card| {
                card.reviews = rating.reviews;
                card.average = average_says(tenths);
            });
            let own = account.value == me && k.user == user;
            if let Some((_, Ok(value))) = k.reads.get_mut(&Need::App(app.clone())) {
                if let Some(Some(page)) = value.downcast_ref::<Option<AppPage>>() {
                    let mut page = page.clone();
                    page.rating = rating.clone();
                    if own && stars == 0 {
                        page.my_review = None;
                    }
                    *value = Rc::new(Some(page));
                }
            }
            if stars == 0 {
                // Removed: taken out of what is held, with no read.
                for (need, (_, read)) in k.reads.iter_mut() {
                    let (Need::Reviews { app: of, .. }, Ok(value)) = (need, read) else {
                        continue;
                    };
                    if *of != app {
                        continue;
                    }
                    if let Some(page) = value.downcast_ref::<Reviewed>() {
                        let mut page = page.clone();
                        page.reviews.retain(|r| number(&r.account) != account.value);
                        *value = Rc::new(page);
                    }
                }
            } else {
                // Its words are read where a view shows them.
                if own {
                    *k.own_reviews.entry(app.clone()).or_default() += 1;
                }
                *k.reviews.entry(app).or_default() += 1;
            }
            true
        }
        AppStoreUi::Listing { app, .. } => {
            *k.pages.entry(app.to_string()).or_default() += 1;
            k.lists += 1;
            true
        }
        AppStoreUi::FeaturedSet { .. } => {
            k.lists += 1;
            true
        }
        AppStoreUi::PreAddedSet { .. } => {
            // (Every card says whether its app is pre-added.)
            k.all += 1;
            true
        }
    })
    .unwrap_or(false)
}

/// One read of the list as it is kept: its cards and where it goes on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub edges: Vec<AppEdge>,
    pub more: bool,
    pub end: String,
}

/// One read of an app's reviews as it is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reviewed {
    pub reviews: Vec<Review>,
    pub more: bool,
    pub end: String,
}

fn held<T: 'static>(value: T) -> Result<Rc<dyn Any>> {
    Ok(Rc::new(value))
}

/// Makes one read.
async fn read(need: &Need) -> Result<Rc<dyn Any>> {
    let store = Store;
    match need {
        Need::Featured => held(store.featured().await?),
        Need::Apps {
            category,
            search,
            after,
        } => {
            let page = match after.as_str() {
                "" => Page::first(CARDS_AT_ONCE as _),
                after => Page::after(CARDS_AT_ONCE as _, after),
            };
            let got = store.apps(category.clone(), search.clone(), page).await?;
            held(Listed {
                more: got.page_info.has_next_page,
                end: got.page_info.end_cursor,
                edges: got
                    .edges
                    .into_iter()
                    .map(|edge| AppEdge {
                        node: edge.node,
                        cursor: edge.cursor,
                    })
                    .collect(),
            })
        }
        Need::App(account) => held(store.app(account.clone()).await?),
        Need::Cards(accounts) => held(crate::cards_of(accounts).await?),
        Need::MyCards => held(store.my_apps().await?),
        Need::Reviews { app, after } => {
            let page = match after.as_str() {
                "" => Page::first(REVIEWS_AT_ONCE as _),
                after => Page::after(REVIEWS_AT_ONCE as _, after),
            };
            let got = store.reviews(app.clone(), page).await?;
            held(Reviewed {
                more: got.page_info.has_next_page,
                end: got.page_info.end_cursor,
                reviews: got.edges.into_iter().map(|edge| edge.node).collect(),
            })
        }
        Need::MyReview(app) => held(crate::my_review_of(app).await?),
    }
}

/// What one run of a query is answered from.
#[derive(Default)]
pub struct Root {
    /// What this run selected and is not kept.
    needs: RefCell<Vec<Need>>,
}

impl Root {
    /// The read's answer; `None`: it is not kept (noted, and made before
    /// the next run).
    fn get<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        let held = KEPT.with(|kept| kept.borrow().reads.get(&need).map(|(_, read)| read.clone()));
        match held {
            Some(Ok(value)) => Ok(value.downcast_ref::<T>().cloned()),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }
}

fn account(text: &str) -> std::result::Result<String, String> {
    crate::account(text).map_err(|e| e.text().to_string())
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`. EVERY FIELD IS FOR THE APP'S OWN VIEW.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The account this answer is of: who is signed in where the plugin
    /// runs; empty for nobody. A view that shows what is one account's
    /// (`myApps`, whether an app is `mine`, `myReview`) selects it with
    /// what it shows, and shows nothing of an answer that names another.
    fn user(&self) -> String {
        host::user()
    }

    /// The store's categories, in its order. They do not change.
    fn categories(&self) -> Vec<String> {
        appstore::CATEGORIES.iter().map(|c| c.to_string()).collect()
    }

    /// The apps featured at the top of the front page: their cards (at
    /// most 4), those of the store's list that are listed now. Anybody's
    /// to see. Answered again when the store's own account sets the list
    /// and when a listing changes (the service says both to everybody).
    fn featured(&self) -> std::result::Result<Option<Vec<Card>>, String> {
        self.get(Need::Featured)
    }

    /// The listed apps in the order of their names, from the first: all
    /// (`category` and `search` empty), those of one category, those whose
    /// name starts with `search`. `first`: how many cards (1 to 480; a
    /// view that shows more asks with a larger number, and only what it
    /// did not have is read). `hasNextPage`: there are more. Anybody's to
    /// see. Answered again when a listing changes; a card's count of
    /// accounts follows the signed-in account's own add and remove, and
    /// its rating a review the account wrote or (for the app's own
    /// account) received; otherwise both are as of when they were read.
    fn apps(
        &self,
        first: u32,
        category: String,
        search: String,
    ) -> std::result::Result<Option<Apps>, String> {
        let first = first.clamp(1, MAX_LISTED) as usize;
        let category = crate::word(&category, 20).map_err(|e| e.text().to_string())?;
        let search = crate::word(&search, 40).map_err(|e| e.text().to_string())?;
        let mut all = Apps::default();
        let mut after = String::new();
        loop {
            let asked_after = after.clone();
            let Some(page) = self.get::<Listed>(Need::Apps {
                category: category.clone(),
                search: search.clone(),
                after,
            })?
            else {
                return Ok(None);
            };
            all.edges.extend(page.edges);
            if all.edges.len() > first {
                all.edges.truncate(first);
                all.has_next_page = true;
                return Ok(Some(all));
            }
            // (A page that does not go on, or goes nowhere: the list ends here.)
            if !page.more
                || page.end.is_empty()
                || page.end == asked_after
                || all.edges.len() == first
            {
                all.has_next_page = page.more;
                return Ok(Some(all));
            }
            after = page.end;
        }
    }

    /// One app's page: its card, its developer's name, how its account is
    /// controlled, its description, screenshots, what it works with, its
    /// links and terms, how it is rated, and for a signed-in account
    /// whether it has the app (`mine`) and its own review (`myReview`).
    /// Null: the app is not in the store. Anybody's to see (`mine` is
    /// false and `myReview` null for nobody). Answered again when the
    /// account adds or removes the app, here or on another device (no
    /// read: the service says it to the account, with the app's new
    /// count); when the account reviews it or removes its review (the
    /// rating with no read; the review's words by one read); and when the
    /// listing changes (one read).
    fn app(&self, account: String) -> std::result::Result<Option<AppPage>, String> {
        let account = self::account(&account)?;
        let Some(page) = self.get::<Option<AppPage>>(Need::App(account.clone()))? else {
            return Ok(None);
        };
        // (The account's own review was said to have changed: it is read,
        // and `evaluate` puts it into the page.)
        if page.is_some() && review_is_stale(&account) {
            self.get::<Option<Review>>(Need::MyReview(account))?;
        }
        Ok(page)
    }

    /// The cards of several apps in one answer: one entry for each
    /// account, in the order given, NULL at the place of an account that
    /// is not in the store (or is no account's name). At most 200; more is
    /// this field's failure, not a shorter answer. Anybody's to see.
    /// Answered again as `apps` is.
    fn cards(
        &self,
        accounts: Vec<String>,
    ) -> std::result::Result<Option<Vec<Option<Card>>>, String> {
        if accounts.len() > MAX_CARDS {
            return Err(format!("at most {MAX_CARDS} cards are read in one query"));
        }
        // (A name that is no account's is null at its place, and is not asked about.)
        let named: Vec<Option<String>> = accounts.iter().map(|a| self::account(a).ok()).collect();
        let asked: Vec<String> = named.iter().flatten().cloned().collect();
        if asked.is_empty() {
            return Ok(Some(vec![None; named.len()]));
        }
        let Some(read) = self.get::<Vec<Option<Card>>>(Need::Cards(asked))? else {
            return Ok(None);
        };
        let mut read = read.into_iter();
        Ok(Some(
            named
                .into_iter()
                .map(|name| name.and_then(|_| read.next().flatten()))
                .collect(),
        ))
    }

    /// The signed-in account's own apps, in a dock's order: the pre-added
    /// ones it did not remove, then the ones it added. At most 200. An
    /// app of them that has no listing in the store has its `account` and
    /// `preAdded` only (its `name` is empty). Nobody signed in: none.
    /// Answered again when the account adds or removes an app, here or on
    /// another device (with no read where the app's card is held), when
    /// the store's own account sets the pre-added apps, and when a
    /// listing changes.
    fn my_apps(&self) -> std::result::Result<Option<Vec<Card>>, String> {
        if host::user().is_empty() {
            return Ok(Some(Vec::new()));
        }
        self.get(Need::MyCards)
    }

    /// The reviews of an app, newest first, from the newest: `first` of
    /// them (1 to 480; a view that shows more asks with a larger number,
    /// and only what it did not have is read). Everybody's, shown to
    /// everybody; each is its author's words, as plain text. Answered
    /// again when the signed-in account reviews the app or removes its
    /// review (and, for the app's own account, when anybody does);
    /// another account's review shows when the query is opened anew.
    fn reviews(&self, app: String, first: u32) -> std::result::Result<Option<Reviews>, String> {
        let app = self::account(&app)?;
        let first = first.clamp(1, MAX_LISTED) as usize;
        let mut all = Reviews::default();
        let mut after = String::new();
        loop {
            let asked_after = after.clone();
            let Some(page) = self.get::<Reviewed>(Need::Reviews {
                app: app.clone(),
                after,
            })?
            else {
                return Ok(None);
            };
            all.reviews.extend(page.reviews);
            if all.reviews.len() > first {
                all.reviews.truncate(first);
                all.has_next_page = true;
                return Ok(Some(all));
            }
            if !page.more
                || page.end.is_empty()
                || page.end == asked_after
                || all.reviews.len() == first
            {
                all.has_next_page = page.more;
                return Ok(Some(all));
            }
            after = page.end;
        }
    }
}

/// Whether the account's own review of `app`, as the app's page holds it,
/// was said to have changed since the page was read.
fn review_is_stale(app: &str) -> bool {
    KEPT.with(|kept| {
        let k = kept.borrow();
        let of = |map: &BTreeMap<String, u64>| map.get(app).copied().unwrap_or(0);
        matches!(k.reads.get(&Need::App(app.to_string())), Some((_, Ok(_))))
            && of(&k.own_reviews) != of(&k.own_review_read)
    })
}

/// The most rounds of reads one answer takes: a list of the most cards,
/// read [`CARDS_AT_ONCE`] at a time, and the reads beside it.
const MAX_ROUNDS: u32 = MAX_LISTED / REVIEWS_AT_ONCE + 4;

/// Before a query is run: another account's reads are nobody's now, and
/// what was read before the last change is read again if a query selects
/// it.
fn settle_kept() {
    let user = host::user();
    KEPT.with(|kept| {
        let mut k = kept.borrow_mut();
        if k.user != user {
            *k = Kept {
                user,
                ..Kept::default()
            };
        }
        let stale: Vec<Need> = k
            .reads
            .iter()
            .filter(|(need, (at, _))| *at != k.count(need))
            .map(|(need, _)| need.clone())
            .collect();
        for need in stale {
            k.reads.remove(&need);
        }
    });
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when something was said
/// to have changed it.
pub async fn evaluate(query: &[u8]) -> Result<Live> {
    for _ in 0..MAX_ROUNDS {
        // (Each round: who is signed in may have changed while a read was on its way.)
        settle_kept();
        let (answer, needs) = {
            let root = Root::default();
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.take())
        };
        if needs.is_empty() {
            return Ok(Live {
                block: BLOCK.with(Cell::get),
                // (Nothing is shown before the chain has said it.)
                pending: false,
                followed: FOLLOWED.with(Cell::get),
                answer,
            });
        }
        for need in needs {
            if KEPT.with(|kept| kept.borrow().reads.contains_key(&need)) {
                continue;
            }
            // (The counts as they were before the read was asked: a change
            // said while it is on its way makes it be read again.)
            let (now, folds) = (
                KEPT.with(|kept| kept.borrow().count(&need)),
                FOLDS.with(Cell::get),
            );
            let read = match read(&need).await {
                Ok(value) => Ok(value),
                Err(e) => Err(e.text().to_string()),
            };
            // (An event was put into what is kept meanwhile: this read may
            // lack it, and is made again in the next round.)
            if folds != FOLDS.with(Cell::get) && read.is_ok() {
                continue;
            }
            let asked_for = host::user();
            KEPT.with(|kept| {
                let mut k = kept.borrow_mut();
                // (An answer for an account that has since signed out is nobody's.)
                if k.user != asked_for {
                    return;
                }
                match (&need, &read) {
                    // The account's own review, read anew: into the page.
                    (Need::MyReview(app), Ok(value)) => {
                        let own = value.downcast_ref::<Option<Review>>().cloned().flatten();
                        if let Some((_, Ok(page))) = k.reads.get_mut(&Need::App(app.clone())) {
                            if let Some(Some(held)) = page.downcast_ref::<Option<AppPage>>() {
                                let mut held = held.clone();
                                held.my_review = own;
                                *page = Rc::new(Some(held));
                            }
                        }
                        // (No event came while it was read: it is as of the count now.)
                        let as_of = k.own_reviews.get(app).copied().unwrap_or(0);
                        k.own_review_read.insert(app.clone(), as_of);
                    }
                    (Need::App(app), Ok(_)) => {
                        let as_of = k.own_reviews.get(app).copied().unwrap_or(0);
                        k.own_review_read.insert(app.clone(), as_of);
                        k.reads.insert(need, (now, read));
                    }
                    _ => {
                        k.reads.insert(need, (now, read));
                    }
                }
            });
        }
    }
    Err(pcp::Error::new("what the query selects could not be read"))
}

/// Who may open a live query: this app's own view.
pub fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// Serves the live query the running task was asked: see the module.
///
/// An item's `block` is the newest block the plugin knew of when this
/// answer was FIRST given: an answer that is the same as the one before
/// is the same item, and is not sent again because blocks went by.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    if !own_view() {
        return Err(pcp::Error::new(
            "a live query is opened by the App Store's own view",
        ));
    }
    // OPENED (ANEW): a read that failed is made again. This is what a
    // view's "Try again" does; nothing else retries.
    KEPT.with(|kept| kept.borrow_mut().reads.retain(|_, (_, read)| read.is_ok()));
    tell();
    start();
    let changed = CHANGED.with(Signal::clone);
    let last: RefCell<Option<Live>> = RefCell::new(None);
    pcp::live::serve(&changed, || async {
        let mut item = evaluate(&query).await?;
        let mut last = last.borrow_mut();
        if let Some(was) = last.as_ref() {
            if (was.pending, was.followed, &was.answer)
                == (item.pending, item.followed, &item.answer)
            {
                item.block = was.block;
            }
        }
        *last = Some(item.clone());
        Ok(item)
    })
    .await
}

// ------------------------------------------------- the service's events

/// The type bits and the data of a UI event of the service in what a
/// subscriber is sent (a packed body: the service, the type, the data),
/// if that is what the body is: a UI event is the kind bit 56.
pub fn ui_event(body: &[u8]) -> Option<(u64, &[u8])> {
    let u16_at =
        |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?) as usize);
    if u16_at(0)? < 18 {
        return None;
    }
    let service = u64::from_le_bytes(body.get(2..10)?.try_into().ok()?);
    if psibase::AccountNumber::from_exact(&host::service())
        .ok()
        .map(|s| s.value)
        != Some(service)
    {
        return None;
    }
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty & psibase::UI_EVENT_KIND_BIT == 0 {
        return None;
    }
    Some((
        ty & psibase::UI_EVENT_TYPE_BITS,
        body.get(2 + u16_at(18)?..)?,
    ))
}

/// One subscription to the service as `user`: every event it is sent is
/// put into what is kept. Returns when the stream ends.
async fn listen(user: &str, again: bool) -> Result<()> {
    // (The query is what a subscription starts with, and the least the
    // store answers: what the open queries select is read by itself.)
    let mut updates = host::subscribe("query { categories }");
    let mut first = true;
    while let Some(update) = updates.next().await {
        let update = update?;
        // (Another account signed in: this subscription is the one before's.)
        if host::user() != user {
            return Ok(());
        }
        at_block(update.block);
        if std::mem::take(&mut first) {
            // FOLLOWED from here on. After a subscription that was lost,
            // events may have been missed: everything is read again.
            followed(true);
            if again {
                all_changed();
            }
        }
        let mut changed = false;
        for body in &update.events {
            if let Some((type_bits, data)) = ui_event(body) {
                changed |= took(user, update.block, type_bits, data);
            }
        }
        if changed {
            tell();
        }
    }
    Ok(())
}

/// Follows the service's events for as long as somebody is signed in:
/// subscribe, listen, and when the stream ends subscribe again (the host
/// holds the next subscription until the node can be asked; nothing here
/// pauses, and nothing here reads because time passed).
async fn follow() -> Result<()> {
    let mut again = false;
    loop {
        let user = host::user();
        if user.is_empty() {
            LISTENING.with(|l| l.set(false));
            followed(false);
            return Ok(());
        }
        let heard = listen(&user, again).await;
        // (The stream ended: nothing is sent until it is made again.)
        followed(false);
        again = true;
        if let Err(error) = heard {
            pcp::log(&format!("the store's events are not being heard: {error}"));
            // Refused (the query is not this node's): nothing to listen
            // to until the next sign-in or the next query opened.
            if error.kind() == pcp::kind::REFUSED {
                LISTENING.with(|l| l.set(false));
                return Ok(());
            }
        }
    }
}

/// Starts following the service's events, once, where somebody is signed
/// in. A visitor follows nothing.
pub fn start() {
    if host::user().is_empty() {
        return;
    }
    if !LISTENING.with(|l| l.replace(true)) {
        pcp::spawn(follow());
    }
}
