//! The landing page's client plugin: `www`'s `/client/client-plugin.wasm`.
//!
//! What it holds comes from the host and from other apps' plugins:
//!
//! - the chain's head, from `host::subscribe_head()`: a subscription that
//!   asks nothing of any service and needs no account;
//! - each app's card, from that app's own client plugin (`card()`, the
//!   convention of `psibase_client_plugin::card`), asked through the
//!   broker like any call between plugins. A plugin without the method,
//!   or an app without a client plugin, gives a card that is its name.
//!
//! An app's events go to that app's views only. That an app's STATE
//! changed is said by its plugin's runtime to the client (`card_changed`,
//! at most about once a block), and the client's broker passes it here,
//! naming the app: the landing page asks that one card again then, and at
//! no other time (and all of them once, when the view says which apps
//! there are). It says `cards_changed` to its view when a card differs.
//! Nothing here polls.
//!
//! Which of the network's apps are installed here (`apps`,
//! gofractally/psibase#2438) is asked of the plugin's own service (`www`,
//! `../service`), once in a session: it says whether an account's site has
//! a front page. An app with a front page at `<app>.<network>/` is one
//! that can be opened; there is no registry and nothing is kept between
//! sessions.

pub use www_client_api as api;

use api::{events, ApiHandler, AppCard, Network, NetworkApp, CANDIDATES};
use psibase_client_plugin::card::{Card, METHOD};
use psibase_client_plugin::{
    self as pcp, host, table, Connection, Notify, Page, Remote, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// The most apps shown.
const MAX_APPS: usize = 50;

/// A card as last given. Keyed by its place in the client's list.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CardRow {
    pub place: u32,
    pub card: AppCard,
}
table!(CardRow as "Card", transient, u32, |row| row.place);

/// An app of the network that is installed here. Keyed by its place in
/// [`CANDIDATES`]. In memory only: asked again in each session.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct InstalledRow {
    pub place: u32,
    pub app: NetworkApp,
}
table!(InstalledRow as "Installed", transient, u32, |row| row.place);

#[derive(Default)]
struct State {
    apps: Vec<String>,
    block: u32,
    live: bool,
    head_started: bool,
    /// The network was asked which apps it has, and answered.
    apps_read: bool,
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
    let plain = AppCard {
        app: app.to_string(),
        title: app.to_string(),
        ..AppCard::default()
    };
    match Remote::to(app.to_string())
        .timeout(5_000)
        .call_raw(METHOD, psio::to_pssz(&()))
        .await
    {
        Ok(bytes) => match psio::from_pssz::<Card>(&bytes) {
            Ok(card) => AppCard {
                app: app.to_string(),
                title: if card.title.is_empty() {
                    app.to_string()
                } else {
                    card.title
                },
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
        let row = CardRow {
            place: place as u32,
            card,
        };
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

/// One app's card again, because its plugin said its state changed.
///
/// (When a session starts this happens a couple of times for the wallet,
/// and that is not polling: the landing page looks at the cards once at
/// open, before the wallet has read anything; the wallet's tables then
/// fill from its first answer (said once), and its owned tokens are read
/// (said once more). After that a card is asked for only when something
/// of the user's changed: over quiet blocks, not at all.)
async fn refresh_one(app: &str) -> Result<()> {
    let Some(place) = STATE.with(|s| s.borrow().apps.iter().position(|a| a == app)) else {
        return Ok(());
    };
    pcp::log(&format!("www asks {app} for its card (it said it changed)"));
    let row = CardRow {
        place: place as u32,
        card: card_of(app).await,
    };
    let table = Table::<CardRow>::new();
    if table.get(&row.place).await?.as_ref() != Some(&row) {
        table.put(&row).await?;
        emit().cards_changed();
    }
    Ok(())
}

/// The cards are asked ONCE when the view says which apps there are, and
/// after that one at a time when its app's plugin says its state changed
/// (`card_changed`, from the client's broker). Nothing here keeps a timer.
fn start_cards() {
    pcp::spawn(async {
        pcp::log("www asks every app for its card (the list was given)");
        if refresh().await? {
            emit().cards_changed();
        }
        Ok(())
    });
}

/// The one query of the installed apps: for each candidate, whether its
/// site has a front page.
pub fn installed_query() -> String {
    let fields: String = CANDIDATES
        .iter()
        .enumerate()
        .map(|(i, app)| format!(r#" a{i}: installed(account: "{app}")"#))
        .collect();
    format!("query {{{fields} }}")
}

/// Which candidates the answer says are installed, in their order.
/// `None`: the answer is not one (refused, or not what was asked).
pub fn installed_of(answer: &str) -> Option<Vec<NetworkApp>> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    let data = answer.get("data")?.as_object()?;
    let mut apps = Vec::new();
    for (i, app) in CANDIDATES.iter().enumerate() {
        // Every candidate was asked about: an answer that leaves one out is not the answer.
        if data.get(&format!("a{i}"))?.as_bool()? {
            apps.push(api::candidate(app));
        }
    }
    Some(apps)
}

/// Asks the network which apps it has, once in a session (a failure is
/// not kept: the next call asks again).
async fn read_installed() -> Result<()> {
    if STATE.with(|s| s.borrow().apps_read) {
        return Ok(());
    }
    let answer = host::query(installed_query()).await?;
    let Some(apps) = installed_of(&answer) else {
        return Err(pcp::Error::new("the network did not say which apps it has"));
    };
    let table = Table::<InstalledRow>::new();
    for (place, app) in apps.into_iter().enumerate() {
        table
            .put(&InstalledRow {
                place: place as u32,
                app,
            })
            .await?;
    }
    STATE.with(|s| s.borrow_mut().apps_read = true);
    Ok(())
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
            Network {
                user: host::user(),
                chain: host::chain(),
                block: s.block,
                live: s.live,
            }
        }))
    }

    async fn watch(&self, apps: Vec<String>) -> Result<()> {
        own_view()?;
        let apps: Vec<String> = apps
            .into_iter()
            .filter(|app| *app != host::service())
            .take(MAX_APPS)
            .collect();
        STATE.with(|s| s.borrow_mut().apps = apps);
        start_cards();
        Ok(())
    }

    async fn card_changed(&self, _app: String) -> Result<()> {
        // From another app's plugin, through the broker: WHICH app is the
        // sender, the broker's word (the argument is not what is trusted).
        let app = host::sender();
        if app == host::service() || pcp::envelope::is_view(&app) || app == pcp::envelope::HOST {
            return Ok(());
        }
        refresh_one(&app).await
    }

    async fn apps(&self, page: Page) -> Result<Connection<NetworkApp>> {
        own_view()?;
        // Nobody signed in: the landing page is as it is for a visitor,
        // and the network is asked nothing.
        if host::user().is_empty() {
            return Ok(Connection::default());
        }
        read_installed().await?;
        Ok(Table::<InstalledRow>::new()
            .range(page)
            .await?
            .map(|row| row.app))
    }

    async fn pause(&self, ms: u32) -> Result<()> {
        own_view()?;
        host::sleep(ms.min(api::LONGEST_PAUSE_MS)).await
    }

    async fn cards(&self, page: Page) -> Result<Connection<AppCard>> {
        own_view()?;
        Ok(Table::<CardRow>::new()
            .range(page)
            .await?
            .map(|row| row.card))
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [CardRow, InstalledRow],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Www, &m.method, &m.body).await
    },
}
