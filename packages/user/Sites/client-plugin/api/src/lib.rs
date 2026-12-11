//! The interface of the sites service's client plugin (`sites`'s
//! `/client/client-plugin.wasm`).
//!
//! A file stored by an account is served at that account's own site.
//! `store` and `remove` ADD the sites service's actions to a transaction
//! another plugin opened and handed over; they submit nothing. The file is
//! the SIGNED-IN USER's: it lands on the user's site, not the calling
//! app's.
//!
//! The content travels as bytes (`Vec<u8>`; in JSON a string of hex
//! digits). It must fit a transaction with room to spare: at most
//! [`MAX_CONTENT`] bytes.

use psibase_client_plugin::interface;

pub const SERVICE: &str = "sites";
/// The most bytes of one stored file.
pub const MAX_CONTENT: usize = 512 * 1024;

interface! {
    pub trait Api = "sites" {
        fn login(user: String, service: String, chain: String);

        // ---- into a transaction handed over by another plugin ----
        /// Stores `content` at `path` of the user's site, as it is (not
        /// compressed).
        fn store(tx: u64, path: String, mime: String, content: Vec<u8>);
        /// Removes the file at `path` of the user's site.
        fn remove(tx: u64, path: String);
    }
}
