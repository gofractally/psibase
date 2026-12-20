//! The dock's client plugin: `home`'s `/client/client-plugin.wasm`.
//!
//! One file: the dock's settings for the signed-in account, in the
//! account's own files at `@<user>/apps/home/preferences`. The plugin
//! asks the Files app's plugin for it (`ipfs.apps`), which sees that the
//! caller is `home` and holds it to `home`'s folder and its quota. The
//! bytes are the vault's sealed bytes; this plugin neither seals nor
//! opens, and holds nothing of them.
//!
//! NOBODY IS ASKED ANYTHING HERE. The dock has its folder by the network's
//! default (Files `AppDefault`); a user who ended that folder in Files is
//! not asked to give it back each time a setting changes: the write is
//! refused with [`api::NO_FOLDER`] and the dock keeps the device's copy.
//!
//! AND THE CHAIN'S TIME, for the dock's page: the time of the newest block
//! the host told this plugin of (`chain_time`, and the event
//! `chain_time_changed` for each later one). The host passes a block's
//! time to client plugins only, so this is the page's one way to it. The
//! head is followed from the page's first question on
//! (`host::subscribe_head`: it asks nothing of any service).
//!
//! NO TIMER, NO PAUSE, NO POLLING. A head stream that ends after it told
//! of the head is asked for again at once: the host holds the new one
//! until the node can be asked, as it does for every plugin. One that ends
//! having told NOTHING is not asked for again by the plugin: the page asks
//! again when its host says it is connected, and that question follows the
//! head anew. A time once known stands: a block with none, or an earlier
//! one, takes nothing back.

pub use home_client_api as api;

use api::ApiHandler;
use ipfs_client_api::apps as files;
use psibase_client_plugin::{self as pcp, envelope, host, kind, Error, Notify, Remote, Result};
use std::cell::RefCell;

struct Home;

fn files() -> files::api::Proxy<Remote> {
    files::api::Proxy(Remote::new(ipfs_client_api::SERVICE))
}

/// Only the dock's own page: no other app's plugin reads or replaces the
/// dock's settings through this one.
fn own_view() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the dock's own page"));
    }
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(())
}

/// What is held of the chain's head.
#[derive(Default)]
struct Head {
    /// A task follows the head ([`follow_head`]).
    followed: bool,
    /// The time of the newest block told of.
    time: Option<u32>,
}

thread_local! {
    static HEAD: RefCell<Head> = RefCell::new(Head::default());
}

fn emit() -> api::events::api::Proxy<Notify> {
    api::events::api::Proxy(Notify::views())
}

/// A block's time was told: taken if it is later than the one held.
/// `true`: it was.
fn later(time: u32) -> bool {
    HEAD.with(|head| {
        let mut head = head.borrow_mut();
        if head.time.is_some_and(|held| time <= held) {
            return false;
        }
        head.time = Some(time);
        true
    })
}

/// FOLLOWS THE CHAIN'S HEAD, and says each later time to the dock's page.
/// A stream that ended after it told of the head is asked for again at
/// once, with no pause of this plugin's own (the host holds it until the
/// node can be asked). One that ended having told nothing ends the
/// following: the page's next question starts it again.
async fn follow_head() -> Result<()> {
    loop {
        let mut updates = host::subscribe_head();
        let mut told = false;
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            told = true;
            if let Some(time) = update.time {
                if later(time) {
                    emit().chain_time_changed(time);
                }
            }
        }
        if !told {
            HEAD.with(|head| head.borrow_mut().followed = false);
            return Ok(());
        }
    }
}

impl ApiHandler for Home {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn settings_read(&self) -> Result<Option<Vec<u8>>> {
        own_view()?;
        files().app_read(api::SETTINGS_FILE.to_string()).await
    }

    async fn settings_write(&self, bytes: Vec<u8>) -> Result<()> {
        own_view()?;
        if bytes.len() > api::MAX_SETTINGS {
            return Err(Error::new(format!(
                "the dock's settings are at most {} bytes",
                api::MAX_SETTINGS
            )));
        }
        // (Asked first, so that Files never puts its question to the user for the dock: `app_write` would.)
        let usage = files().app_usage(files::tier::FILES).await?;
        if !usage.granted {
            return Err(Error::of(
                api::NO_FOLDER,
                "the dock keeps no files for this account: its settings stay on this device",
            ));
        }
        files()
            .app_write(api::SETTINGS_FILE.to_string(), bytes)
            .await
    }

    async fn chain_time(&self) -> Result<Option<u32>> {
        own_view()?;
        let followed = HEAD.with(|head| std::mem::replace(&mut head.borrow_mut().followed, true));
        if !followed {
            pcp::spawn(follow_head());
        }
        Ok(HEAD.with(|head| head.borrow().time))
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Home, &m.method, &m.body).await
    },
}
