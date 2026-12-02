//! The landing page's client plugin: `www`'s `/client-plugin.wasm`.
//!
//! `www` has no service of its own to ask (it is a site), so what it holds
//! comes from the host and from other apps' plugins:
//!
//! - the chain's head, from `host::subscribe_head()`: a subscription that
//!   asks nothing of any service and needs no account;
//! - each app's card, from that app's own client plugin (`card()`, the
//!   convention of `psibase_client_plugin::card`), asked through the
//!   broker like any call between plugins. A plugin without the method,
//!   or an app without a client plugin, gives a card that is its name.
//!
//! An app's events go to that app's views only, so the landing page does
//! not hear another app change. It asks the cards again every
//! [`REFRESH_MS`] for as long as a view goes on reading them (a card is
//! answered from what a plugin holds: no request to the node is made for
//! it), and says `cards_changed` when one differs.

pub use www_client_api as api;

use api::{events, ApiHandler, AppCard, Network};
use psibase_client_plugin::card::{Card, METHOD};
use psibase_client_plugin::{self as pcp, host, table, Connection, Notify, Page, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// How often the cards are asked for again while they are being shown.
pub const REFRESH_MS: u32 = 1_500;
/// A view that has not read the cards for this long is not showing them.
const WATCHED_MS: u64 = 10_000;
/// The most apps shown.
const MAX_APPS: usize = 50;

/// A card as last given. Keyed by its place in the client's list.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CardRow {
    pub place: u32,
    pub card: AppCard,
}
table!(CardRow as "Card", transient, u32, |row| row.place);

#[derive(Default)]
struct State {
    apps: Vec<String>,
    block: u32,
    live: bool,
    head_started: bool,
    refreshing: bool,
    last_read: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// Follows the chain's head for as long as the instance lives.
async fn follow_head() -> Result<()> {
    loop {
        let mut updates = host::subscribe_head();
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            let changed = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let changed = s.block != update.block || !s.live;
                s.block = update.block;
                s.live = update.block != 0;
                changed
            });
            if changed {
                emit().head_changed(update.block, update.block != 0);
            }
        }
        let block = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.live = false;
            s.block
        });
        emit().head_changed(block, false);
        // The host answers the next one when it can; a pause all the same,
        // so that a host that refuses at once is not asked in a spin.
        host::sleep(2_000).await?;
    }
}

/// One app's card, from its own plugin.
async fn card_of(app: &str) -> AppCard {
    let plain = AppCard { app: app.to_string(), title: app.to_string(), ..AppCard::default() };
    match Remote::to(app.to_string()).timeout(5_000).call_raw(METHOD, psio::to_pssz(&())).await {
        Ok(bytes) => match psio::from_pssz::<Card>(&bytes) {
            Ok(card) => AppCard {
                app: app.to_string(),
                title: if card.title.is_empty() { app.to_string() } else { card.title },
                lines: card.lines.into_iter().take(3).collect(),
                notice: card.notice,
                described: true,
            },
            Err(_) => plain,
        },
        Err(_) => plain,
    }
}

/// Asks every card once. `true`: one changed.
async fn refresh() -> Result<bool> {
    let apps = STATE.with(|s| s.borrow().apps.clone());
    let table = Table::<CardRow>::new();
    let mut changed = false;
    for (place, app) in apps.iter().enumerate() {
        let card = card_of(app).await;
        let row = CardRow { place: place as u32, card };
        if table.get(&row.place).await?.as_ref() != Some(&row) {
            table.put(&row).await?;
            changed = true;
        }
    }
    // Places past the list's end are gone.
    let mut place = apps.len() as u32;
    while table.get(&place).await?.is_some() {
        table.erase(&place).await?;
        changed = true;
        place += 1;
    }
    Ok(changed)
}

/// Asks the cards again and again while a view reads them.
async fn keep_cards() -> Result<()> {
    loop {
        if refresh().await? {
            emit().cards_changed();
        }
        host::sleep(REFRESH_MS).await?;
        let watched = STATE.with(|s| pcp::now_ms().saturating_sub(s.borrow().last_read) < WATCHED_MS);
        if !watched {
            STATE.with(|s| s.borrow_mut().refreshing = false);
            return Ok(());
        }
    }
}

fn start_cards() {
    let start = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.last_read = pcp::now_ms();
        !std::mem::replace(&mut s.refreshing, true)
    });
    if start {
        pcp::spawn(keep_cards());
    }
}

struct Www;

fn own_view() -> Result<()> {
    if host::origin() != host::service() || !pcp::envelope::is_view(&host::sender()) {
        return Err(pcp::Error::new("this is for the landing page's own view"));
    }
    Ok(())
}

impl ApiHandler for Www {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if !STATE.with(|s| std::mem::replace(&mut s.borrow_mut().head_started, true)) {
            pcp::spawn(follow_head());
        }
        Ok(())
    }

    async fn network(&self) -> Result<Network> {
        Ok(STATE.with(|s| {
            let s = s.borrow();
            Network { user: host::user(), chain: host::chain(), block: s.block, live: s.live }
        }))
    }

    async fn watch(&self, apps: Vec<String>) -> Result<()> {
        own_view()?;
        let apps: Vec<String> = apps.into_iter().filter(|app| *app != host::service()).take(MAX_APPS).collect();
        STATE.with(|s| s.borrow_mut().apps = apps);
        start_cards();
        Ok(())
    }

    async fn cards(&self, page: Page) -> Result<Connection<AppCard>> {
        own_view()?;
        // Somebody is looking: the cards are kept fresh.
        start_cards();
        Ok(Table::<CardRow>::new().range(page).await?.map(|row| row.card))
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [CardRow],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Www, &m.method, &m.body).await
    },
}
