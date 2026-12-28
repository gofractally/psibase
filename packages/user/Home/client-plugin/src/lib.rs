//! The dock's client plugin: `home`'s `/client/client-plugin.wasm`.
//!
//! One file: the dock's settings for the signed-in account, in the
//! account's own files at `@<user>/apps/home/preferences`. The plugin
//! asks the Files app's plugin for it (`ipfs.apps`), which sees that the
//! caller is `home` and holds it to `home`'s folder and its quota. The
//! bytes are the vault's sealed bytes; this plugin neither seals nor
//! opens. Direct installs live in a separate sealed, shared client row.
//!
//! NOBODY IS ASKED ANYTHING HERE. The dock has its folder by the network's
//! default (Files `AppDefault`); a user who ended that folder in Files is
//! not asked to give it back each time a setting changes: the write is
//! refused with [`api::NO_FOLDER`] and the dock keeps the device's copy.

pub use home_client_api as api;

use api::ApiHandler;
use ipfs_client_api::apps as files;
use psibase_client_plugin::{
    envelope, host, kind, table, Error, Notify, Remote, Result, Row, Table,
};

struct Home;

#[derive(Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
struct InstallList {
    sealed: Vec<u8>,
}

table!(InstallList as "shared/v1/DirectInstalls", persistent, u8, |_row| 0);

fn check_dock(account: &str) -> Result<()> {
    own_view()?;
    if host::sender() != envelope::view_address(api::SERVICE) || host::user() != account {
        return Err(Error::new(
            "only the signed-in dock can manage direct installs",
        ));
    }
    Ok(())
}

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

    async fn direct_installs(&self, account: String) -> Result<Vec<u8>> {
        check_dock(&account)?;
        Ok(Table::<InstallList>::new()
            .get(&0)
            .await?
            .map(|row| row.sealed)
            .unwrap_or_default())
    }

    async fn save_direct_installs(
        &self,
        account: String,
        previous: Vec<u8>,
        sealed: Vec<u8>,
    ) -> Result<bool> {
        check_dock(&account)?;
        if sealed.is_empty() || sealed.len() > 8192 || previous.len() > 8192 {
            return Err(Error::new("invalid size for sealed installs"));
        }
        let expected = (!previous.is_empty()).then_some(InstallList { sealed: previous });
        Table::<InstallList>::new()
            .put_if(&InstallList { sealed }, expected.as_ref())
            .await
    }

    async fn shared_changed(&self, table: String, keys: Vec<Vec<u8>>) -> Result<()> {
        check_dock(&host::user())?;
        if table == InstallList::NAME && keys.iter().any(|key| key.as_slice() == [0]) {
            api::events::api::Proxy(Notify::views()).installs_changed();
        }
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
    interfaces: [api::api::Tag,api::events::api::Tag],
    tables: [InstallList],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Home, &m.method, &m.body).await
    },
}
