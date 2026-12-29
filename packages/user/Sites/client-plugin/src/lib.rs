//! The sites service's client plugin: `sites`'s `/client/client-plugin.wasm`.
//!
//! It adds `storeSys` and `remove` to the transaction of the plugin that
//! asks (`host::join_callers_transaction`). What an
//! app may touch of the user's site is narrow: each app has a directory of
//! its own there, `/.<app>/`, and nothing else is its to write or remove.

pub use sites_client_api as api;

use api::ApiHandler;
use psibase::services::sites::Wrapper as Service;
use psibase::ServiceWrapper;
use psibase_client_plugin::{envelope, host, Error, Result};

struct Sites;

/// The path, checked: inside the calling app's own directory of the
/// user's site, with nothing that climbs out of it.
fn own_path(path: &str) -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender) || sender == envelope::HOST {
        return Err(Error::new(
            "this adds to a transaction another plugin opened: it is called by a plugin",
        ));
    }
    if host::user().is_empty() {
        return Err(Error::new("not-signed-in: sign in first"));
    }
    let prefix = format!("/.{sender}/");
    let plain = path.len() <= 256
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b));
    if !path.starts_with(&prefix) || !plain || path.contains("..") || path.ends_with('/') {
        return Err(Error::new(format!(
            "the app {sender} stores under {prefix} of your site and nowhere else"
        )));
    }
    Ok(path.to_string())
}

impl ApiHandler for Sites {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn store(&self, path: String, mime: String, content: Vec<u8>) -> Result<()> {
        let path = own_path(&path)?;
        if content.len() > api::MAX_CONTENT {
            return Err(Error::new(format!(
                "a stored file is at most {} bytes",
                api::MAX_CONTENT
            )));
        }
        if mime.is_empty() || mime.len() > 100 || !mime.is_ascii() {
            return Err(Error::new("not a content type"));
        }
        let action = Service::pack().storeSys(path.into(), mime, None, content);
        host::join_callers_transaction()
            .await?
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }

    async fn remove(&self, path: String) -> Result<()> {
        let path = own_path(&path)?;
        let action = Service::pack().remove(path.into());
        host::join_callers_transaction()
            .await?
            .add(action.method.to_string(), action.rawData.to_vec())
            .await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Sites, &m.method, &m.body).await
    },
}
