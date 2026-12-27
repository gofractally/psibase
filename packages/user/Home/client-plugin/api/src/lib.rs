//! The interface of the dock's client plugin (`home`'s
//! `/client/client-plugin.wasm`).
//!
//! The dock keeps settings (how things
//! look, the favourites), as every app keeps its settings: a file in the
//! user's own files, `@<user>/apps/home/preferences`, whose bytes the
//! vault sealed (common-lib `settings.ts`). This plugin is how the dock's
//! page reaches that file: through the Files app's client plugin, as one
//! app asks another, so that Files sees `home` asking and holds it to
//! `home`'s folder and quota.
//!
//! The bytes are whatever the page hands over: the vault's sealed bytes.
//! Nothing here seals, opens or reads them, and no key is anywhere near.
//! The direct install list is sealed separately and lives in a shared
//! client table. Only the dock's own page may access either setting.

use psibase_client_plugin::interface;

pub const SERVICE: &str = "home";
/// The file's name in the dock's folder of the user's files.
pub const SETTINGS_FILE: &str = "preferences";
/// The most bytes of the file: the dock's folder is small.
pub const MAX_SETTINGS: usize = 32 * 1024;

/// What `settings_write` says where the user has not let the dock keep
/// files (they ended its folder in Files): an error of this kind. The
/// dock asks nobody; its settings stay on the device.
pub const NO_FOLDER: &str = "no-folder";

interface! {
    pub trait Api = "home" {
        fn login(user: String, service: String, chain: String);

        /// The settings file's bytes. None: there is none. Asks nobody.
        fn settings_read() -> Option<Vec<u8>>;
        /// Puts these bytes in the settings file's place: one
        /// transaction, paid from the user's fuel. Asks nobody: where the
        /// dock has no folder in the user's files the error's kind is
        /// [`NO_FOLDER`].
        fn settings_write(bytes: Vec<u8>);

        /// Vault ciphertext for the current account. Empty for a new account.
        fn direct_installs(account: String) -> Vec<u8>;
        /// Compare and exchange the sealed list without a network transaction.
        fn save_direct_installs(account: String, previous: Vec<u8>, sealed: Vec<u8>) -> bool;
        /// Invalidate the dock's list when a device delivers a new version.
        fn shared_changed(table: String, keys: Vec<Vec<u8>>);
    }
}

pub mod events {
    use super::*;

    interface! {
        pub trait Api = "home.events" {
            /// The signed-in dock should reread its private app list.
            fn installs_changed();
        }
    }
}
