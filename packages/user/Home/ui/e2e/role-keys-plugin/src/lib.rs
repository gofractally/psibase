//! A CLIENT PLUGIN FOR THE ROLES WALK (`../../roles-x.mjs`). Each method
//! hands ONE host call about the user's keys to the host, with the
//! arguments it was given, and answers what the host answered: the walk
//! reads, from a page of this plugin's app, what the host says to an app's
//! plugin as the person and while the person acts as another account.
//!
//! The `directory_*` methods ask the plugin of the key directory
//! (`key-roots`) for the same three calls: the host lets only that app's
//! plugin make them. On the walk's scratch chain THIS module is also put
//! there, as that app's client plugin, for the time of the walk.
//!
//! It keeps nothing, sends nothing and is in no package.

use psibase_client_plugin::host::{self, AppKey, DecapItem, SignItem};
use psibase_client_plugin::{interface, Remote, Result};

/// The key directory's account: the one app whose plugin the host lets
/// make, answer and open an ask.
const DIRECTORY: &str = "key-roots";

interface! {
    pub trait Api = "role-keys" {
        fn login(user: String, service: String, chain: String);
        fn app_pub(label: String) -> Vec<u8>;
        fn app_xpub(label: String) -> Vec<u8>;
        fn app_sign(expected: Vec<u8>, items: Vec<SignItem>) -> Vec<Vec<u8>>;
        fn app_decap(key: AppKey, expected: Vec<u8>, items: Vec<DecapItem>) -> Vec<Vec<u8>>;
        fn app_publish(kind: u8) -> u8;
        fn app_seal(name: String, data: Vec<u8>) -> Vec<u8>;
        fn app_open(name: String, sealed: Vec<u8>) -> Vec<u8>;
        fn key_ask(to: String, app: String) -> Vec<u8>;
        fn key_answer(from: String, app: String, ask: Vec<u8>) -> Vec<u8>;
        fn key_answer_open(from: String, app: String, ask: Vec<u8>, answer: Vec<u8>) -> bool;
        fn directory_key_ask(to: String, app: String) -> Vec<u8>;
        fn directory_key_answer(from: String, app: String, ask: Vec<u8>) -> Vec<u8>;
        fn directory_key_answer_open(from: String, app: String, ask: Vec<u8>, answer: Vec<u8>) -> bool;
    }
}

struct RoleKeys;

impl ApiHandler for RoleKeys {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn app_pub(&self, label: String) -> Result<Vec<u8>> {
        host::app_pub(&label).await
    }

    async fn app_xpub(&self, label: String) -> Result<Vec<u8>> {
        host::app_xpub(&label).await
    }

    async fn app_sign(&self, expected: Vec<u8>, items: Vec<SignItem>) -> Result<Vec<Vec<u8>>> {
        host::app_sign(expected, items).await
    }

    async fn app_decap(
        &self,
        key: AppKey,
        expected: Vec<u8>,
        items: Vec<DecapItem>,
    ) -> Result<Vec<Vec<u8>>> {
        host::app_decap(key, expected, items).await
    }

    async fn app_publish(&self, kind: u8) -> Result<u8> {
        host::app_publish(kind).await
    }

    async fn app_seal(&self, name: String, data: Vec<u8>) -> Result<Vec<u8>> {
        host::app_seal(&name, data).await
    }

    async fn app_open(&self, name: String, sealed: Vec<u8>) -> Result<Vec<u8>> {
        host::app_open(&name, sealed).await
    }

    async fn key_ask(&self, to: String, app: String) -> Result<Vec<u8>> {
        Ok(host::key_ask(&to, &app).await?.ask)
    }

    async fn key_answer(&self, from: String, app: String, ask: Vec<u8>) -> Result<Vec<u8>> {
        host::key_answer(&from, &app, ask).await
    }

    async fn key_answer_open(
        &self,
        from: String,
        app: String,
        ask: Vec<u8>,
        answer: Vec<u8>,
    ) -> Result<bool> {
        Ok(host::key_answer_open(&from, &app, ask, answer)
            .await?
            .opened)
    }

    async fn directory_key_ask(&self, to: String, app: String) -> Result<Vec<u8>> {
        api::Proxy(Remote::new(DIRECTORY)).key_ask(to, app).await
    }

    async fn directory_key_answer(
        &self,
        from: String,
        app: String,
        ask: Vec<u8>,
    ) -> Result<Vec<u8>> {
        api::Proxy(Remote::new(DIRECTORY))
            .key_answer(from, app, ask)
            .await
    }

    async fn directory_key_answer_open(
        &self,
        from: String,
        app: String,
        ask: Vec<u8>,
        answer: Vec<u8>,
    ) -> Result<bool> {
        api::Proxy(Remote::new(DIRECTORY))
            .key_answer_open(from, app, ask, answer)
            .await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api_dispatch(&RoleKeys, &m.method, &m.body).await
    },
}
