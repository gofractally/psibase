//! The interface of the dock's client plugin (`home`'s
//! `/client/client-plugin.wasm`).
//!
//! The dock keeps ONE thing for an account: its settings (how things
//! look, the favourites), as every app keeps its settings: a file in the
//! user's own files, `@<user>/apps/home/preferences`, whose bytes the
//! vault sealed (common-lib `settings.ts`). This plugin is how the dock's
//! page reaches that file: through the Files app's client plugin, as one
//! app asks another, so that Files sees `home` asking and holds it to
//! `home`'s folder and quota.
//!
//! The bytes are whatever the page hands over: the vault's sealed bytes.
//! Nothing here seals, opens or reads them, and no key is anywhere near.
//!
//! And it tells the dock's page ONE thing of the chain: the time of the
//! newest block it was told of (`chain_time`, and [`events`]). The page
//! has no other way to it: the host passes a block's time to client
//! plugins only (`host::Update::time`). The page places what the apps
//! tell the person in time by it, never by the device's clock.
//!
//! Every method is for the dock's own page and no other caller.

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

        /// THE CHAIN'S TIME: the time of the newest block this plugin was
        /// told of, in seconds since 1970. None: it was told of none yet
        /// (the head as the host knows it at a connect has no time: the
        /// first comes with the next block). Asks nobody. The plugin
        /// follows the chain's head from the page's first question on, and
        /// says each later time by [`events`].
        fn chain_time() -> Option<u32>;
    }
}

/// What the plugin says to the dock's own page.
pub mod events {
    use super::*;
    interface! {
        pub trait Api = "home.events" {
            /// A block's time that is later than any said before, in
            /// seconds since 1970.
            fn chain_time_changed(time: u32);
        }
    }
}
