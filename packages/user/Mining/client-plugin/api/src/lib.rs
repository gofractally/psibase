//! The interface of the mining app's client plugin (`mining`'s
//! `/client-plugin.wasm`; gofractally/psibase#2506, psi.md "Mining in
//! the browser"). It is for the app's own page, which hashes; the plugin
//! does everything that touches the chain:
//!
//! - `work`: what the signed-in account commits to now (and, when the
//!   newest block the service has noted is getting old, the transaction
//!   that has the newest one noted);
//! - `submit`: sends a header the page found as a direct proof, for the
//!   signed-in account;
//! - `collect`: pays the proofs the page names whose windows have closed
//!   (anyone may send `pay`; here the miner does), and says what each
//!   was paid.
//!
//! Hashes, headers and targets are bytes here. (To a page they travel as
//! hex text, as every client plugin's bytes do.)

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "mining";

/// What to hash now, for the signed-in account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Work {
    /// False: mining has not been started on this chain, and nothing
    /// else here means anything.
    pub started: bool,
    /// The account paid: the one signed in.
    pub account: String,
    /// The block committed to: the newest the service has noted (the
    /// plugin has one noted when that is getting old). A number of 0:
    /// there is none to commit to now; ask again.
    pub block_id: [u8; 32],
    pub block_num: u32,
    /// The last block in which a proof of this commitment is taken.
    pub fresh_through: u32,
    pub window: u32,
    /// The target of that window: a number, most significant byte first.
    pub target: [u8; 32],
    /// `sha256(chain id ‖ block id ‖ account)`: a direct proof's merkle
    /// root. Computed by the plugin, not taken from the node.
    pub commitment: [u8; 32],
    /// What a window opened now pays, in the token's smallest units,
    /// with how to show it.
    pub pot: u64,
    pub precision: u8,
    pub token_name: String,
    /// Blocks in a window, and the blocks one proof is wanted in.
    pub window_blocks: u32,
    pub proof_blocks: u32,
}

/// What became of one proof asked about in `collect`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Proof {
    pub header: [u8; 32],
    /// "waiting": its window can still receive proofs. "paid": this call
    /// paid it `amount`. "gone": no such proof waits (paid before, by
    /// anyone, or never taken).
    pub state: String,
    pub amount: u64,
}

interface! {
    pub trait Api = "mining" {
        fn login(user: String, service: String, chain: String);
        /// What the signed-in account commits to now.
        fn work() -> Work;
        /// Sends the 80-byte header as a direct proof of `block_id` for
        /// the signed-in account. One transaction. Answers the header's
        /// hash (as the hash function gives it).
        fn submit(header: Vec<u8>, block_id: [u8; 32]) -> [u8; 32];
        /// Pays those of these proofs (by header hash, at most 8) whose
        /// windows have closed, in one transaction, and says what became
        /// of each.
        fn collect(headers: Vec<[u8; 32]>) -> Vec<Proof>;
    }
}
