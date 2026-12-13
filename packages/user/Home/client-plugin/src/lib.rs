//! The dock's client plugin: `home`'s `/client/client-plugin.wasm`.
//!
//! One file: the dock's settings for the signed-in account, in the
//! account's own files at `@<user>/apps/home/preferences`. The plugin
//! asks the Files app's plugin for it (`ipfs.apps`), which sees that the
//! caller is `home` and holds it to `home`'s folder and its quota. The
//! bytes are the vault's sealed bytes; this plugin neither seals nor
//! opens, and holds nothing.
//!
//! NOBODY IS ASKED ANYTHING HERE. The dock has its folder by the network's
//! default (Files `AppDefault`); a user who ended that folder in Files is
//! not asked to give it back each time a setting changes: the write is
//! refused with [`api::NO_FOLDER`] and the dock keeps the device's copy.

pub use home_client_api as api;

use api::ApiHandler;
use ipfs_client_api::apps as files;
use psibase_client_plugin::{envelope, host, kind, Error, Remote, Result};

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
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Home, &m.method, &m.body).await
    },
}
