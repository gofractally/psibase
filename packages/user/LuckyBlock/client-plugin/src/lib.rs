//! The `minewasm` service's client plugin: LuckyBlock's
//! `/client/client-plugin.wasm`.
//!
//! It is the store of LuckyBlock's views. What it reads of the chain it
//! asks of its own service once and keeps in its own memory (`picture`),
//! kept current by the service's UI events; it answers a live query
//! (`live`, the schema of `query`) from that, again whenever what the
//! query selects changes. An intent is one transaction of the service's
//! own actions.
//!
//! WHO MAY CALL: every method is for LuckyBlock's own view (the request
//! began in a view of this app and is sent by a view). Anybody else is
//! refused in the same words.
//!
//! NOT HERE YET (said in the package's README): a live query for another
//! app's plugin; the `Mutation` and `Subscription` roots of the schema
//! (intents are methods a view calls); compiled reads of the node.

pub use luckyblock_client_api as api;

pub mod picture;
pub mod query;

use api::ApiHandler;
use luckyblock_core::{closed, share, window_of, MAX_BATCH};
use picture::{Change, Part};
use psibase_client_plugin::{self as pcp, envelope, host, kind, live::Live, Error, Result};

struct LuckyBlock;

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new(api::NOT_YOURS));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    picture::user_is(&user);
    Ok(user)
}

/// These actions of the service, as one transaction. Its id. `change`
/// shows at once as not yet confirmed; then as the chain says.
async fn act(actions: Vec<(&str, Vec<u8>)>, change: Change) -> Result<String> {
    let mut transaction = host::transaction();
    for (method, data) in actions {
        transaction.add(method, data);
    }
    let change = picture::begin(change);
    match transaction.submit().await {
        Ok(applied) => {
            picture::confirm(change, applied.block.clone());
            Ok(applied.id)
        }
        Err(error) => {
            picture::drop_change(change);
            Err(error)
        }
    }
}

impl ApiHandler for LuckyBlock {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        picture::user_is(&user);
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        pcp::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn open(&self) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        // The service's `open()`.
        act(vec![("open", psio::to_pssz(&()))], Change::Other).await
    }

    async fn submit(&self, window: u32, nonces: Vec<u64>) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let Some(last) = nonces.last().copied().filter(|_| nonces.len() <= MAX_BATCH) else {
            return Err(Error::new(api::NO_WINS));
        };
        let change = Change::Sending {
            window,
            wins: nonces.len() as u32,
            next: last.saturating_add(1),
        };
        // The service's `submit(window, nonces)`.
        act(vec![("submit", psio::to_pssz(&(window, nonces)))], change).await
    }

    async fn collect(&self) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let account = picture::number_of(&user)
            .map(psibase::AccountNumber::new)
            .ok_or_else(|| Error::new("the account's name is no account's"))?;
        picture::ensure(&[Part::Mine].into_iter().collect()).await?;
        let mine = picture::mine().map_err(Error::new)?;
        // The rounds that take no more wins, by this device's clock less
        // a margin: a round the chain still reads as open would fail all.
        let now =
            window_of(((pcp::now_ms() / 1000) as u32).saturating_sub(api::CLOSED_MARGIN_SECONDS));
        let credits: Vec<(u32, picture::Stake)> = mine
            .held
            .iter()
            .filter(|(window, _)| closed(**window, now))
            .take(api::MAX_CREDITS)
            .map(|(window, stake)| (*window, *stake))
            .collect();
        let mut actions = Vec::new();
        // What is earned in another token than a round to credit is paid
        // first: the service keeps one amount an account, in one token.
        let other = mine.earned != 0
            && credits.iter().any(|(_, stake)| {
                stake.token != mine.token && share(stake.pot, stake.weight, stake.total) != 0
            });
        if other {
            actions.push(("claim", psio::to_pssz(&())));
        }
        // The service's `credit(window, account)`.
        for (window, _) in &credits {
            actions.push(("credit", psio::to_pssz(&(*window, account))));
        }
        let credited: u64 = credits
            .iter()
            .map(|(_, stake)| share(stake.pot, stake.weight, stake.total))
            .sum();
        // The service's `claim()`: it fails where nothing is earned.
        if credited != 0 || (mine.earned != 0 && !other) {
            actions.push(("claim", psio::to_pssz(&())));
        }
        if actions.is_empty() {
            return Err(Error::new(api::NOTHING));
        }
        act(actions, Change::Collecting).await
    }
}

/// One answer of a live query: the query run over what is held, after
/// the parts it selects and that are not held were read. A query that was
/// just opened while the service's events are not followed reads all it
/// selects.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    picture::user_is(&user);
    let opened = reader.just_opened();
    // (Each round reads what the round before noted; a query selects a
    // fixed set of parts, so the second round has all of it. The bound is
    // for a part that goes stale while another is read.)
    for round in 0..4 {
        let root = query::Root::new(user.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let reads = root.reads.take();
        if round == 0 && opened && !picture::following() {
            picture::stale(&reads);
        }
        if !picture::to_read(&reads).is_empty() {
            // (What was read is also another open query's to say.)
            if picture::ensure(&reads).await? {
                picture::announce();
            }
            continue;
        }
        let block = picture::as_of(&reads);
        reader.selected(reads);
        return Ok(Live {
            block,
            pending: root.pending.get(),
            followed: picture::followed(),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&LuckyBlock, &m.method, &m.body).await
    },
}
