//! The app store's client plugin (`/client/client-plugin.wasm`): the store's
//! logic on the person's own device. The page is a view of it.
//!
//! It reads the store's own query service (the host attaches the
//! person's session) and sends actions of the store's own service: `add`
//! and `remove`, `review` and `removeReview`.
//!
//! ONE THING IS ASKED OF ANOTHER APP (gofractally/psibase#2624): an app
//! is added WITH its place in the person's files, and removed with the
//! end of it, in one transaction. The grant is the file store's action,
//! so it is the Files app's plugin that builds it and the person who
//! allows it, in Files' own page: this plugin opens the transaction, adds
//! its own `add`, hands Files' plugin the handle and what the listing
//! states (`app_grant_into`), and submits. It never names the number
//! that is granted and never asks the person about it.

pub use appstore_client_api as api;

pub mod kept;
pub mod live;

use api::{events, ApiHandler, AppPage, Card, Rating, Review, WorksWith};
use appstore::Wrapper as Service;
use ipfs_client_api::apps::{self as files, size_says};
use psibase::ServiceWrapper;
use psibase_client_plugin::{
    apps, envelope, host, kind, Connection, Edge, Error, Notify, Page, PageInfo, Result,
};
use serde::Deserialize;

pub struct Store;

fn files() -> files::api::Proxy<psibase_client_plugin::Remote> {
    files::api::Proxy(psibase_client_plugin::Remote::new(ipfs_client_api::SERVICE))
}

/// The name people know an app by: the network's own list, else the name
/// its listing gives, else its account.
fn shown_name<'a>(account: &'a str, listed: &'a str) -> &'a str {
    match apps::name_of(account) {
        name if name != account => name,
        _ if !listed.is_empty() => listed,
        _ => account,
    }
}

/// What a listing page says of an app's place in a person's files, and
/// whether the app can be added. `min`: the bytes its listing states it
/// needs (0: nothing); `fault`: why that could not be read ("": it
/// could). What is granted is the file store's rule
/// (`ipfs::apps::added_quota`), read here only to SAY it: the grant
/// itself is built by Files' plugin.
pub fn storage_says(name: &str, min: u64, fault: &str) -> (String, bool) {
    if !fault.is_empty() {
        return (
            format!("{name} cannot be added: its listing does not say how much of your files it needs in a way the store can read ({fault})."),
            false,
        );
    }
    match ipfs::apps::added_quota(min) {
        None => (
            format!(
                "{name} asks for {} of your files. That is more than any app may be given ({}), so it cannot be added.",
                size_says(min),
                size_says(ipfs::apps::MAX_QUOTA)
            ),
            false,
        ),
        Some(quota) if min > 0 => (
            format!(
                "{name} needs up to {} of your files to work. You are asked before it is added.",
                size_says(quota)
            ),
            true,
        ),
        // (No stated need: nothing is granted and nobody is asked at Add; Files gives it this much, by itself, the
        // first time the app uses the account's files.)
        Some(quota) => (
            format!(
                "{name} may keep up to {} in your files once you use it.",
                size_says(quota)
            ),
            true,
        ),
    }
}

fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new("this is for the app store's own view"))
    }
}

/// An account's name as a caller gave it, or a refusal: nothing else is
/// ever put into a query's text.
pub fn account(text: &str) -> Result<String> {
    psibase::AccountNumber::from_exact(text)
        .map(|a| a.to_string())
        .map_err(|_| Error::new("that is not an account"))
}

/// A word of a query's text: letters, digits and spaces only, so that
/// nothing a caller sends can end the text and begin another.
pub fn word(text: &str, most: usize) -> Result<String> {
    let text = text.trim();
    if text.len() > most
        || text
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_control())
    {
        return Err(Error::new("that cannot be searched for"));
    }
    Ok(text.to_string())
}

/// The sentence for how an app's account is controlled. Calm: a fact,
/// never a warning.
pub fn control_says(kind: &str, owner: &str, service: &str) -> String {
    match kind {
        "" => "One key controls this app's account, as with most accounts. Whoever holds it can change the app.".to_string(),
        "robot" => "No key controls this app's account. Nobody can change the app by signing as it.".to_string(),
        "lock" => "More than one key controls this app's account.".to_string(),
        _ if !owner.is_empty() => format!("The account @{owner} controls this app's account and can change the app."),
        _ => format!("This app's account is controlled in a way of its own (through {service})."),
    }
}

const CARD: &str = "account name line category icon banner version control added preAdded published updated reviews rating";
const REVIEW: &str = "account name stars time text";

/// How many of an account's added apps are asked for at a time (the
/// store gives no more).
pub const CARDS_OF_AT_ONCE: usize = 48;

/// The most reviews asked for at a time (the store gives no more).
pub const MAX_REVIEWS: u32 = 20;

/// An average in tenths of a star as it is shown: "4.6"; "" for none.
pub fn average_says(tenths: u32) -> String {
    if tenths == 0 {
        String::new()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

#[derive(Deserialize)]
struct ReviewJson {
    account: String,
    name: String,
    stars: u8,
    time: u32,
    text: String,
}

fn review(r: ReviewJson) -> Review {
    Review {
        account: r.account,
        name: r.name,
        stars: r.stars,
        time: r.time,
        text: r.text,
    }
}

/// The text of the query for a page of an app's reviews.
pub fn reviews_query(app: &str, page: &Page) -> Result<String> {
    let app = account(app)?;
    let (size, from_the_front) = page.size()?;
    if !from_the_front {
        return Err(Error::new("reviews are read from the newest"));
    }
    let mut arguments = format!("app: \"{app}\", first: {}", size.min(MAX_REVIEWS as _));
    if let Some(after) = page.after.as_deref().filter(|c| !c.is_empty()) {
        arguments.push_str(&format!(", after: \"{}\"", account(after)?));
    }
    Ok(format!(
        "query {{ reviews({arguments}) {{ reviews {{ {REVIEW} }} hasNextPage endCursor }} }}"
    ))
}

/// What a person is told when the store refuses a review, in plain
/// words: the store's own sentence where it said one of them.
pub fn refusal(error: &str) -> Option<&'static str> {
    [
        appstore::ADD_TO_REVIEW,
        appstore::NO_REVIEW,
        "A rating is 1 to 5 stars",
        "A review is at most 1,000 characters",
    ]
    .into_iter()
    .find(|said| error.contains(said))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CardJson {
    account: String,
    name: String,
    line: String,
    category: String,
    icon: bool,
    banner: bool,
    version: String,
    control: String,
    added: u64,
    pre_added: bool,
    published: u32,
    updated: u32,
    reviews: u64,
    rating: u32,
}

fn card(c: CardJson) -> Card {
    Card {
        // (`v`: the listed folder's id, so a new listing is a new address.)
        icon: if c.icon {
            format!("/listing/{}/icon?v={}", c.account, c.version)
        } else {
            String::new()
        },
        banner: if c.banner {
            format!("/listing/{}/banner?v={}", c.account, c.version)
        } else {
            String::new()
        },
        account: c.account,
        name: c.name,
        line: c.line,
        category: c.category,
        control: c.control,
        added: c.added,
        pre_added: c.pre_added,
        published: c.published,
        updated: c.updated,
        reviews: c.reviews,
        average: average_says(c.rating),
    }
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

async fn ask<T: for<'a> Deserialize<'a>>(query: String) -> Result<T> {
    let text = host::query(query).await?;
    let answer: Answer<T> = serde_json::from_str(&text)
        .map_err(|_| Error::new("the app store's answer could not be read"))?;
    match answer.data {
        Some(data) => Ok(data),
        None => Err(Error::new(format!(
            "the app store refused: {}",
            answer.errors.unwrap_or_default()
        ))),
    }
}

/// The text of the query for a page of cards.
pub fn apps_query(category: &str, search: &str, page: &Page) -> Result<String> {
    let (size, from_the_front) = page.size()?;
    if !from_the_front {
        return Err(Error::new("the store's list is read from its start"));
    }
    let mut arguments = format!("first: {size}");
    let category = word(category, 20)?;
    if !category.is_empty() {
        arguments.push_str(&format!(", category: \"{category}\""));
    }
    let search = word(search, 40)?;
    if !search.is_empty() {
        arguments.push_str(&format!(", search: \"{search}\""));
    }
    if let Some(after) = page.after.as_deref().filter(|c| !c.is_empty()) {
        arguments.push_str(&format!(", after: \"{}\"", account(after)?));
    }
    Ok(format!("query {{ apps({arguments}) {{ edges {{ node {{ {CARD} }} cursor }} hasNextPage endCursor }} }}"))
}

impl ApiHandler for Store {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: every open query is answered for who is signed
        // in, and the service's events are followed for them.
        live::all_changed();
        live::start();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<psibase_client_plugin::live::Live> {
        live::serve(query).await
    }

    async fn categories(&self) -> Result<Vec<String>> {
        own_view_only()?;
        Ok(appstore::CATEGORIES.iter().map(|c| c.to_string()).collect())
    }

    async fn apps(&self, category: String, search: String, page: Page) -> Result<Connection<Card>> {
        own_view_only()?;
        #[derive(Deserialize)]
        struct EdgeJson {
            node: CardJson,
            cursor: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Apps {
            edges: Vec<EdgeJson>,
            has_next_page: bool,
            end_cursor: String,
        }
        #[derive(Deserialize)]
        struct Data {
            apps: Apps,
        }
        let data: Data = ask(apps_query(&category, &search, &page)?).await?;
        let edges: Vec<Edge<Card>> = data
            .apps
            .edges
            .into_iter()
            .map(|edge| Edge {
                cursor: edge.cursor,
                node: card(edge.node),
            })
            .collect();
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: data.apps.has_next_page,
                has_previous_page: false,
                start_cursor: edges
                    .first()
                    .map(|edge| edge.cursor.clone())
                    .unwrap_or_default(),
                end_cursor: data.apps.end_cursor,
            },
            edges,
            block: 0,
        })
    }

    async fn featured(&self) -> Result<Vec<Card>> {
        own_view_only()?;
        #[derive(Deserialize)]
        struct Data {
            featured: Vec<CardJson>,
        }
        let data: Data = ask(format!("query {{ featured {{ {CARD} }} }}")).await?;
        Ok(data.featured.into_iter().map(card).collect())
    }

    async fn app(&self, account: String) -> Result<Option<AppPage>> {
        own_view_only()?;
        let account = self::account(&account)?;
        #[derive(Deserialize)]
        struct ControlJson {
            kind: String,
            owner: Option<String>,
            service: String,
        }
        #[derive(Deserialize)]
        struct Dep {
            account: String,
            name: String,
            reason: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PageJson {
            card: CardJson,
            developer_name: String,
            control: ControlJson,
            about: String,
            shots: Vec<u32>,
            works_with: Vec<Dep>,
            source: String,
            terms: String,
            mine: bool,
            rating: RatingJson,
            my_review: Option<ReviewJson>,
            min_quota: u64,
            quota_fault: String,
        }
        #[derive(Deserialize)]
        struct RatingJson {
            reviews: u64,
            average: String,
            bars: Vec<u32>,
        }
        #[derive(Deserialize)]
        struct Data {
            app: Option<PageJson>,
            /// Whether the account this plugin is TOLD added the app:
            /// asked for whoever is signed in.
            added: Option<bool>,
        }
        // WHOSE `mine` IS: the account this plugin is told. The page's
        // own `mine` is of the session that asks, which while a person
        // acts as another account is the person's: so the told account's
        // own row is asked beside it, by key, in the same request.
        let told = psibase_client_plugin::rt::user_number();
        let whose = if host::user().is_empty() {
            String::new()
        } else {
            format!(" added(account: \"{told}\", app: \"{account}\")")
        };
        let data: Data = ask(format!(
            "query {{ app(account: \"{account}\") {{ card {{ {CARD} }} developerName control {{ kind owner service }} about shots worksWith {{ account name reason }} source terms mine rating {{ reviews average bars }} myReview {{ {REVIEW} }} minQuota quotaFault }}{whose} }}"
        ))
        .await?;
        let added = match (host::user().is_empty(), data.added) {
            (true, _) => false,
            (false, Some(added)) => added,
            (false, None) => return Err(Error::new("the app store's answer could not be read")),
        };
        let Some(page) = data.app else {
            return Ok(None);
        };
        let version = page.card.version.clone();
        let (storage_says, fits) = storage_says(
            shown_name(&account, &page.card.name),
            page.min_quota,
            &page.quota_fault,
        );
        Ok(Some(AppPage {
            storage_says,
            fits,
            developer_name: page.developer_name,
            control_says: control_says(
                &page.control.kind,
                page.control.owner.as_deref().unwrap_or(""),
                &page.control.service,
            ),
            about: page.about,
            shots: page
                .shots
                .iter()
                .map(|n| format!("/listing/{account}/shot/{n}?v={version}"))
                .collect(),
            works_with: page
                .works_with
                .into_iter()
                .map(|dep| WorksWith {
                    // The name people know it by: the network's own list, then its listing, then the account.
                    name: match apps::name_of(&dep.account) {
                        name if name != dep.account => name.to_string(),
                        _ if !dep.name.is_empty() => dep.name,
                        _ => dep.account.clone(),
                    },
                    account: dep.account,
                    reason: dep.reason,
                })
                .collect(),
            source: page.source,
            terms: page.terms,
            // The told account has it: its add is on the chain or kept
            // here. An app everybody has is no row: whether it was taken
            // out is the session's own to know (`mine`).
            mine: if page.card.pre_added {
                page.mine
            } else {
                added || kept::has(&account).await?
            },
            rating: Rating {
                reviews: page.rating.reviews,
                average: page.rating.average,
                bars: page.rating.bars,
            },
            my_review: page.my_review.map(review),
            card: card(page.card),
        }))
    }

    async fn my_apps(&self) -> Result<Vec<Card>> {
        own_view_only()?;
        if host::user().is_empty() {
            return Ok(Vec::new());
        }
        // THE APPS OF THE ACCOUNT THIS PLUGIN IS TOLD, from the chain: the
        // store's list BY ACCOUNT (`cardsOf`), which anybody may read of
        // any account. Not `myCards`, which answers for the session that
        // asks: while a person acts as another account that is the
        // person, and the dock would show the person's apps as the
        // account's. Read in pages, up to what a dock shows.
        #[derive(Deserialize)]
        struct EdgeJson {
            node: CardJson,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PageJson {
            edges: Vec<EdgeJson>,
            has_next_page: bool,
            end_cursor: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            cards_of: PageJson,
        }
        let told = psibase_client_plugin::rt::user_number();
        let mut cards: Vec<Card> = Vec::new();
        let mut after = String::new();
        for _ in 0..api::live::MAX_CARDS / CARDS_OF_AT_ONCE + 1 {
            let from = if after.is_empty() {
                String::new()
            } else {
                format!(", after: \"{after}\"")
            };
            let data: Data = ask(format!(
                "query {{ cardsOf(account: \"{told}\", first: {CARDS_OF_AT_ONCE}{from}) {{ edges {{ node {{ {CARD} }} }} hasNextPage endCursor }} }}"
            ))
            .await?;
            cards.extend(data.cards_of.edges.into_iter().map(|edge| card(edge.node)));
            if !data.cards_of.has_next_page || cards.len() >= api::live::MAX_CARDS {
                break;
            }
            after = account(&data.cards_of.end_cursor)?;
        }
        cards.truncate(api::live::MAX_CARDS);
        // THE ADDS KEPT ON THIS DEVICE are the account's apps too: each
        // with its card, at its place among the apps it added.
        let kept: Vec<String> = kept::of_mine()
            .await?
            .into_iter()
            .map(|kept| kept.app)
            .filter(|app| cards.iter().all(|card| card.account != *app))
            .collect();
        if !kept.is_empty() {
            let number =
                |account: &str| psibase::AccountNumber::from_exact(account).map_or(0, |a| a.value);
            for found in cards_of(&kept).await?.into_iter().flatten() {
                let place = cards
                    .iter()
                    .position(|c| !c.pre_added && number(&c.account) > number(&found.account))
                    .unwrap_or(cards.len());
                cards.insert(place, found);
            }
        }
        Ok(cards)
    }

    async fn add(&self, account: String) -> Result<String> {
        own_view_only()?;
        change(&account, true).await
    }

    async fn remove(&self, account: String) -> Result<String> {
        own_view_only()?;
        change(&account, false).await
    }

    async fn reviews(&self, account: String, page: Page) -> Result<Connection<Review>> {
        own_view_only()?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reviews {
            reviews: Vec<ReviewJson>,
            has_next_page: bool,
            end_cursor: String,
        }
        #[derive(Deserialize)]
        struct Data {
            reviews: Reviews,
        }
        let data: Data = ask(reviews_query(&account, &page)?).await?;
        let edges: Vec<Edge<Review>> = data
            .reviews
            .reviews
            .into_iter()
            .map(|r| Edge {
                cursor: r.account.clone(),
                node: review(r),
            })
            .collect();
        Ok(Connection {
            page_info: PageInfo {
                has_next_page: data.reviews.has_next_page,
                has_previous_page: false,
                start_cursor: edges
                    .first()
                    .map(|edge| edge.cursor.clone())
                    .unwrap_or_default(),
                end_cursor: data.reviews.end_cursor,
            },
            edges,
            block: 0,
        })
    }

    async fn review(&self, account: String, stars: u8, text: String) -> Result<String> {
        own_view_only()?;
        // Refused here, in the store's own words, before anything is signed.
        let text = appstore::review_text_typed(&text);
        appstore::stars_ok(stars)
            .and_then(|_| appstore::review_text_ok(&text))
            .map_err(Error::new)?;
        let (name, number) = signed_in_for(&account)?;
        let action = Service::pack().review(number, stars, text);
        send(action.method.to_string(), action.rawData.to_vec(), &name).await?;
        live::own_command(&name, true);
        Ok("Your review is posted".to_string())
    }

    async fn remove_review(&self, account: String) -> Result<String> {
        own_view_only()?;
        let (name, number) = signed_in_for(&account)?;
        let action = Service::pack().removeReview(number);
        send(action.method.to_string(), action.rawData.to_vec(), &name).await?;
        live::own_command(&name, true);
        Ok("Your review is removed".to_string())
    }
}

/// The app a signed-in account's command is about, as text and as a number.
fn signed_in_for(app: &str) -> Result<(String, psibase::AccountNumber)> {
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let name = account(app)?;
    let number = psibase::AccountNumber::from_exact(&name)
        .map_err(|_| Error::new("that is not an account"))?;
    Ok((name, number))
}

/// One action of the store's service as the account's own transaction,
/// AFTER ITS KEPT ADDS (an add that has not reached the chain rides every
/// transaction of the store's own: a review of an app is taken only from
/// an account that has it); then the views are told that `app` changed.
/// A refusal the store has a plain sentence for is said in that sentence.
async fn send(method: String, data: Vec<u8>, app: &str) -> Result<()> {
    let riders = riders().await?;
    let mut transaction = host::transaction();
    for (_, number) in &riders {
        let add = Service::pack().add(*number);
        transaction.add(add.method.to_string(), add.rawData.to_vec());
    }
    transaction.add(method, data);
    if let Err(error) = transaction.submit().await {
        return Err(match refusal(&error.to_string()) {
            Some(said) => Error::new(said),
            None => error,
        });
    }
    landed(&riders).await?;
    events::api::Proxy(Notify::views()).changed(app.to_string());
    Ok(())
}

/// THE SIGNED-IN ACCOUNT'S KEPT ADDS THAT RIDE NOW: each with its app's
/// number. The chain is asked first, by key, whether that account's add
/// is there already (`added(account, app)`: of the account this plugin
/// is told, whoever's session asks): one that is has landed and its kept
/// row is dropped, so that no transaction carries an add the chain would
/// refuse. One that rode less than a minute ago is not carried again.
async fn riders() -> Result<Vec<(String, psibase::AccountNumber)>> {
    let ready: Vec<String> = kept::of_mine()
        .await?
        .into_iter()
        .filter(kept::may_ride)
        .map(|kept| kept.app)
        .collect();
    if ready.is_empty() {
        return Ok(Vec::new());
    }
    let there = added_on_chain(&ready).await?;
    let mut over = Vec::new();
    let mut ride = Vec::new();
    for (app, there) in ready.into_iter().zip(there) {
        match psibase::AccountNumber::from_exact(&app) {
            Ok(number) if !there => ride.push((app, number)),
            _ => over.push(app),
        }
    }
    if !over.is_empty() {
        kept::drop_all(&over).await?;
    }
    Ok(ride)
}

/// A transaction of the store's own that carried `riders` was applied:
/// their kept rows are over.
async fn landed(riders: &[(String, psibase::AccountNumber)]) -> Result<()> {
    if riders.is_empty() {
        return Ok(());
    }
    let apps: Vec<String> = riders.iter().map(|(app, _)| app.clone()).collect();
    kept::drop_all(&apps).await?;
    Ok(())
}

/// Whether the chain has the signed-in account's add of each of `apps`
/// (each an account's name, well formed), in their order: one read, each
/// a keyed row. Of the account this plugin is told, by its number's text.
async fn added_on_chain(apps: &[String]) -> Result<Vec<bool>> {
    let account = psibase_client_plugin::rt::user_number().to_string();
    let fields: String = apps
        .iter()
        .enumerate()
        .map(|(i, app)| format!(r#" a{i}: added(account: "{account}", app: "{app}")"#))
        .collect();
    let mut data: std::collections::BTreeMap<String, bool> =
        ask(format!("query {{{fields} }}")).await?;
    (0..apps.len())
        .map(|i| {
            data.remove(&format!("a{i}"))
                .ok_or_else(|| Error::new("the app store's answer could not be read"))
        })
        .collect()
}

/// The account's name as a sentence says whose apps they are. (While a
/// person acts as another account this plugin is told THAT account, and
/// nothing says it is not the person's own: so the account is always
/// named, and "your" is never said of it.)
fn whose() -> String {
    format!("@{}", host::user())
}

async fn change(app: &str, add: bool) -> Result<String> {
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let name = account(app)?;
    let number = psibase::AccountNumber::from_exact(&name)
        .map_err(|_| Error::new("that is not an account"))?;
    let whose = whose();
    let was_kept = kept::has(&name).await?;
    if !add && was_kept {
        // THE ADD NEVER REACHED THE CHAIN: it is dropped, and nothing is sent.
        kept::drop_all(&[name.clone()]).await?;
        live::own_mine(&name, false);
        events::api::Proxy(Notify::views()).changed(name);
        return Ok(format!("Removed from {whose}'s apps."));
    }
    // What the listing states is read BEFORE anything is kept or opened:
    // a listing that cannot be read adds nothing.
    let stated = if add {
        if was_kept {
            return Err(Error::new(ALREADY));
        }
        let listing = stated(&name).await?;
        if let Some(listing) = &listing {
            if listing.min == 0 && !listing.pre_added {
                if added_on_chain(std::slice::from_ref(&name)).await?[0] {
                    return Err(Error::new(ALREADY));
                }
                // NO STATED NEED: nothing is granted, nobody is asked,
                // nothing is sent. The add is kept for this account and
                // said to every view at once.
                if kept::keep(&name).await? {
                    live::own_mine(&name, true);
                    events::api::Proxy(Notify::views()).changed(name);
                    return Ok(format!("Added to {whose}'s apps."));
                }
                // (As many are kept as may be: this one is sent now, with them.)
            }
        }
        Some(listing)
    } else {
        None
    };
    // ONE TRANSACTION: the kept adds, the store's own action, and the
    // file store's, which its own plugin adds.
    let riders = riders().await?;
    let tx = host::open_transaction().await?;
    let said = match with_its_place(&tx, &riders, &name, number, stated).await {
        Ok(said) => said,
        Err(why) => {
            // Nothing is sent. (Why it was not built is what the caller
            // is told, whatever the host says of forgetting it.)
            let _ = tx.drop().await;
            return Err(why);
        }
    };
    tx.submit().await?;
    landed(&riders).await?;
    for (rider, _) in &riders {
        live::own_command(rider, false);
    }
    live::own_command(&name, false);
    events::api::Proxy(Notify::views()).changed(name);
    Ok(said)
}

/// What the chain says of an add of an app the account has.
const ALREADY: &str = "you have that app already";

/// What a listing states, as an add reads it.
struct Listing {
    /// The bytes it needs; 0: it states nothing.
    min: u64,
    /// The name it gives.
    name: String,
    /// The app is one everybody has without adding it (an account that
    /// removed it takes it back by a transaction: nothing of it is kept).
    pre_added: bool,
}

/// What the listing of `app` states. None: it has no listing (an app
/// that is not in the store; a pre-added one may have none). A listing
/// whose statement cannot be read is refused here.
async fn stated(app: &str) -> Result<Option<Listing>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CardName {
        name: String,
        pre_added: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Stated {
        card: CardName,
        min_quota: u64,
        quota_fault: String,
    }
    #[derive(Deserialize)]
    struct Data {
        app: Option<Stated>,
    }
    let data: Data = ask(format!(
        "query {{ app(account: \"{app}\") {{ card {{ name preAdded }} minQuota quotaFault }} }}"
    ))
    .await?;
    let Some(listing) = data.app else {
        return Ok(None);
    };
    if !listing.quota_fault.is_empty() {
        return Err(Error::new(
            storage_says(shown_name(app, &listing.card.name), 0, &listing.quota_fault).0,
        ));
    }
    Ok(Some(Listing {
        min: listing.min_quota,
        name: listing.card.name,
        pre_added: listing.card.pre_added,
    }))
}

/// Builds the transaction of adding (`stated`: what the listing states;
/// the inner none: it has no listing) or removing `app`: the account's
/// kept adds (`riders`), the store's action, then the file store's, added
/// by ITS plugin. The sentence that says what was done, once it is
/// applied. A failure of Files' plugin is passed on AS IT IS (its kind,
/// and for `needs-user` the app and the request's id, are how the host
/// and a caller tell a question that waits from a no).
async fn with_its_place(
    tx: &host::SharedTransaction,
    riders: &[(String, psibase::AccountNumber)],
    app: &str,
    number: psibase::AccountNumber,
    stated: Option<Option<Listing>>,
) -> Result<String> {
    let whose = whose();
    for (_, rider) in riders {
        let add = Service::pack().add(*rider);
        tx.add(add.method.to_string(), add.rawData.to_vec()).await?;
    }
    match stated {
        Some(listing) => {
            let action = Service::pack().add(number);
            tx.add(action.method.to_string(), action.rawData.to_vec())
                .await?;
            // A GRANT AT ADD ONLY WHERE THE LISTING STATES A NEED.
            let Some(listing) = listing.filter(|listing| listing.min > 0) else {
                return Ok(format!("Added to {whose}'s apps."));
            };
            let quota = files()
                .app_grant_into(tx.handle(), app.to_string(), listing.min)
                .await?;
            Ok(format!(
                "Added to {whose}'s apps. {} may keep up to {} in {whose}'s files.",
                shown_name(app, &listing.name),
                size_says(quota)
            ))
        }
        None => {
            let action = Service::pack().remove(number);
            tx.add(action.method.to_string(), action.rawData.to_vec())
                .await?;
            files()
                .app_revoke_into(tx.handle(), app.to_string())
                .await?;
            Ok(format!("Removed from {whose}'s apps. Its files stay in {whose}'s files until they are deleted in Files."))
        }
    }
}

/// FOR THE FILES APP'S PLUGIN (`api::files`): the caller is Files, by the
/// host's stamp, and nobody else.
pub struct ForFiles;

fn files_calling() -> Result<()> {
    if host::sender() != api::files::FILES {
        return Err(Error::new(
            "whether an account added an app is told to the Files app's own plugin",
        ));
    }
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(())
}

impl api::files::ApiHandler for ForFiles {
    async fn added(&self, app: String) -> Result<bool> {
        files_calling()?;
        let name = account(&app)?;
        if kept::has(&name).await? {
            return Ok(true);
        }
        Ok(added_on_chain(std::slice::from_ref(&name)).await?[0])
    }

    async fn pending_into(&self, tx: u64) -> Result<u32> {
        files_calling()?;
        let riders = riders().await?;
        let transaction = host::join_transaction(tx);
        for (_, number) in &riders {
            let add = Service::pack().add(*number);
            // THE STORE'S WORD, ON THE STORE'S OWN RECORD: the account signed in now pressed Add for this app in
            // the store's own view on this device, and the row of that (`kept::KeptAdds`, under this account's
            // number) was just read. Asked for by the Files app's plugin only (`files_calling`), for a
            // transaction of this same account. The host signs `add` on it, unasked.
            transaction
                .add_allowed(
                    add.method.to_string(),
                    add.rawData.to_vec(),
                    host::Allowed::Once,
                )
                .await?;
        }
        // (Whether that transaction is applied is not this plugin's to see: the rows stay, are not carried again
        // for a minute, and are dropped when the chain says the add is there.)
        let apps: Vec<String> = riders.iter().map(|(app, _)| app.clone()).collect();
        if !apps.is_empty() {
            kept::rode(&apps).await?;
        }
        Ok(riders.len() as u32)
    }
}

/// The cards of these apps (each an account's name, well formed), in
/// their order: one read. None at the place of one that is not in the
/// store.
pub async fn cards_of(accounts: &[String]) -> Result<Vec<Option<Card>>> {
    #[derive(Deserialize)]
    struct One {
        card: CardJson,
    }
    let fields: String = accounts
        .iter()
        .enumerate()
        .map(|(i, name)| format!(r#" a{i}: app(account: "{name}") {{ card {{ {CARD} }} }}"#))
        .collect();
    let mut data: std::collections::BTreeMap<String, Option<One>> =
        ask(format!("query {{{fields} }}")).await?;
    Ok((0..accounts.len())
        .map(|i| {
            data.remove(&format!("a{i}"))
                .flatten()
                .map(|one| card(one.card))
        })
        .collect())
}

/// The signed-in account's own review of `app` (an account's name, well
/// formed); none: it wrote none.
pub async fn my_review_of(app: &str) -> Result<Option<Review>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Data {
        my_review: Option<ReviewJson>,
    }
    let data: Data = ask(format!(
        "query {{ myReview(app: \"{app}\") {{ {REVIEW} }} }}"
    ))
    .await?;
    Ok(data.my_review.map(review))
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag, api::files::api::Tag],
    tables: [kept::KeptAdds],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Store, &m.method, &m.body).await {
            // What the Files app's plugin asks.
            Err(error) if error.is_unknown_method() => api::files::api_dispatch(&ForFiles, &m.method, &m.body).await,
            answer => answer,
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_a_caller_sends_can_end_the_query_text() {
        assert!(apps_query("games", "to", &Page::first(24))
            .unwrap()
            .contains("first: 24, category: \"games\", search: \"to\""));
        assert!(apps_query("", "", &Page::first(24))
            .unwrap()
            .contains("apps(first: 24)"));
        assert!(apps_query("", "a\") { x } #", &Page::first(24)).is_err());
        assert!(apps_query("ga\\mes", "", &Page::first(24)).is_err());
        assert!(apps_query("", "", &Page::after(24, "todo\") {")).is_err());
        assert!(apps_query("", "", &Page::after(24, "todo"))
            .unwrap()
            .contains("after: \"todo\""));
        assert!(account("To Do").is_err());
        assert_eq!(account("todo").unwrap(), "todo");
    }

    #[test]
    fn a_review_is_asked_for_and_refused_in_plain_words() {
        assert!(reviews_query("todo", &Page::first(20))
            .unwrap()
            .contains("reviews(app: \"todo\", first: 20)"));
        assert!(reviews_query("todo", &Page::first(500))
            .unwrap()
            .contains("first: 20)"));
        assert!(reviews_query("todo", &Page::after(20, "alice"))
            .unwrap()
            .contains("after: \"alice\""));
        assert!(reviews_query("todo\") {", &Page::first(20)).is_err());
        assert!(reviews_query("todo", &Page::after(20, "a\") {")).is_err());
        assert_eq!(
            (average_says(46), average_says(50), average_says(0)),
            ("4.6".to_string(), "5.0".to_string(), String::new())
        );
        // The store's own sentence is what the person reads: the chain's refusal is that sentence alone.
        assert_eq!(
            refusal("Add this app to review it"),
            Some("Add this app to review it")
        );
        assert_eq!(
            refusal("…: You have not reviewed this app"),
            Some("You have not reviewed this app")
        );
        assert_eq!(refusal("out of fuel"), None);
    }

    #[test]
    fn how_an_app_is_controlled_is_said_calmly() {
        assert!(control_says("", "", "auth-sig").starts_with("One key controls"));
        assert!(control_says("robot", "", "auth-none").starts_with("No key controls"));
        assert_eq!(
            control_says("lock", "", "auth-sig"),
            "More than one key controls this app's account."
        );
        assert_eq!(
            control_says("other", "root", "auth-delegate"),
            "The account @root controls this app's account and can change the app."
        );
        assert!(control_says("other", "", "auth-any").contains("auth-any"));
        for kind in ["", "robot", "lock", "other"] {
            let says = control_says(kind, "", "x").to_lowercase();
            assert!(
                !says.contains("warning") && !says.contains("danger") && !says.contains('!'),
                "{says}"
            );
        }
    }
}
