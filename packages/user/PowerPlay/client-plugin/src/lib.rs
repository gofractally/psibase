//! The `pwp` service's client plugin: PowerPlay's
//! `/client/client-plugin.wasm`.
//!
//! It is the store of PowerPlay's views. What it reads of the chain it
//! asks of its own service once and keeps in its own memory (`picture`),
//! kept current by the service's UI events; it answers a live query
//! (`live`, the schema of `query`) from that, again whenever what the
//! query selects changes. An intent is one transaction of the service's
//! own actions.
//!
//! WHAT IT KEEPS ON THE DEVICE: the person's wins that wait to be sent
//! (`keep`, `kept`; the table `Waiting`, kept by the host and not in the
//! page's own storage), one row an account, so that a page loaded again
//! loses none. Whether their round still takes wins is the chain's to
//! say; what is kept of a round it has closed is dropped, not sent.
//! And what the person's view counts for them to see, with whether they
//! want the machine silent (`count`, `mute`; the table `Counts`), a row
//! an account: for show, nothing paid depends on it.
//!
//! WHO MAY CALL: every method is for PowerPlay's own view (the request
//! began in a view of this app and is sent by a view). Anybody else is
//! refused in the same words. `login` is the broker's alone.
//!
//! NOT HERE YET (said in the package's README): a live query for another
//! app's plugin; the `Mutation` and `Subscription` roots of the schema
//! (intents are methods a view calls); compiled reads of the node.

pub use powerplay_client_api as api;

pub mod picture;
pub mod query;

use api::ApiHandler;
use picture::{Change, Part};
use powerplay_core::{closed, MAX_BATCH};
use psibase_client_plugin::table::Table;
use psibase_client_plugin::{self as pcp, envelope, host, kind, live::Live, Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// THE WINS OF AN ACCOUNT THAT WAIT TO BE SENT: those of one round, as
/// its view last said them (`keep`). Kept by the host, for the device.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub account: String,
    pub window: u32,
    pub since: u64,
    pub wins: Vec<api::Win>,
}
pcp::table!(Kept as "Waiting", persistent, String, |row| row.account.clone());

/// WHAT AN ACCOUNT'S VIEW COUNTS FOR IT TO SEE (`count`), and whether
/// the person wants the machine silent (`mute`): for show, and kept by
/// the host, for the device, so that it is in no page's own storage and
/// a page loaded again goes on from it.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counted {
    pub account: String,
    pub proofs: u32,
    pub shares: u64,
    pub points: u64,
    pub rate: u32,
    pub muted: bool,
}
pcp::table!(Counted as "Counts", persistent, String, |row| row.account.clone());

impl Counted {
    /// The account's row; one of nothing where none is kept.
    async fn of(account: String) -> Result<Counted> {
        Ok(Table::<Counted>::new()
            .get(&account)
            .await?
            .unwrap_or(Counted {
                account,
                proofs: 0,
                shares: 0,
                points: 0,
                rate: 0,
                muted: false,
            }))
    }

    fn said(&self) -> api::Counts {
        api::Counts {
            proofs: self.proofs,
            shares: self.shares,
            points: self.points,
            rate: self.rate,
            muted: self.muted,
        }
    }
}

struct PowerPlay;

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

impl ApiHandler for PowerPlay {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Only the broker signs a plugin in, and who is signed in is
        // what the broker's own message set (`host::user`), never what
        // a caller says.
        if host::sender() != envelope::HOST {
            return Err(Error::new(api::NOT_YOURS));
        }
        picture::user_is(&host::user());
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
        signed_in()?;
        picture::ensure(&[Part::Mine].into_iter().collect()).await?;
        let mine = picture::mine().map_err(Error::new)?;
        // No share in any round and nothing earned: nothing can come of
        // it at any time, and nothing is sent.
        if mine.earned == 0 && mine.held.is_empty() {
            return Err(Error::new(api::NOTHING));
        }
        // The service's `collect()`. Which rounds are closed is judged
        // there, at the block's time: no clock is read here.
        act(vec![("collect", psio::to_pssz(&()))], Change::Collecting).await
    }

    async fn keep(&self, window: u32, since: u64, wins: Vec<api::Win>) -> Result<()> {
        own_view_only()?;
        let account = signed_in()?;
        let ascending = wins.windows(2).all(|pair| pair[0].nonce < pair[1].nonce);
        if wins.len() > MAX_BATCH || !ascending || wins.iter().any(|win| win.digest.len() != 32) {
            return Err(Error::new(api::NOT_WINS));
        }
        let table = Table::<Kept>::new();
        if wins.is_empty() {
            // Nothing waits of that round any more. (A row of another
            // round is that round's, and stays.)
            if table
                .get(&account)
                .await?
                .is_some_and(|row| row.window == window)
            {
                table.erase(&account).await?;
            }
            return Ok(());
        }
        table
            .put(&Kept {
                account,
                window,
                since,
                wins,
            })
            .await
    }

    async fn kept(&self) -> Result<Option<api::Waiting>> {
        own_view_only()?;
        let account = signed_in()?;
        let table = Table::<Kept>::new();
        let Some(row) = table.get(&account).await? else {
            return Ok(None);
        };
        // Whether the round still takes wins is the chain's to say: no
        // clock is read. Where the chain has opened a round two windows
        // later it takes none, and what is kept of it is dropped.
        picture::ensure(&[Part::Head].into_iter().collect()).await?;
        if picture::head().is_some_and(|head| closed(row.window, head.newest)) {
            table.erase(&account).await?;
            return Ok(None);
        }
        Ok(Some(api::Waiting {
            window: row.window,
            since: row.since,
            wins: row.wins,
        }))
    }

    async fn count(&self, proofs: u32, shares: u64, points: u64, rate: u32) -> Result<api::Counts> {
        own_view_only()?;
        let mut row = Counted::of(signed_in()?).await?;
        if (proofs, shares, points, rate) != (0, 0, 0, 0) {
            row.proofs = row.proofs.saturating_add(proofs);
            row.shares = row.shares.saturating_add(shares);
            row.points = row.points.saturating_add(points);
            if rate != 0 {
                row.rate = rate;
            }
            Table::<Counted>::new().put(&row).await?;
        }
        Ok(row.said())
    }

    async fn mute(&self, muted: bool) -> Result<api::Counts> {
        own_view_only()?;
        let mut row = Counted::of(signed_in()?).await?;
        if row.muted != muted {
            row.muted = muted;
            Table::<Counted>::new().put(&row).await?;
        }
        Ok(row.said())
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
    // (Each round reads what the round before noted. `latest` selects
    // the rounds the head names, so it has all of it in the third round;
    // every other field in the second. The bound is for a part that goes
    // stale while another is read.)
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
    tables: [Kept, Counted],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&PowerPlay, &m.method, &m.body).await
    },
}
