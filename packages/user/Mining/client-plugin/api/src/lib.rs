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
//! - `collect`: has the proofs the page names credited whose windows
//!   have closed (anyone may send `credit`; here the miner does), and
//!   says what each earned;
//! - `earned`, `claim` and the event `earned_changed`
//!   (gofractally/psibase#2550): WHAT THE ACCOUNT HAS EARNED AND NOT
//!   CLAIMED, one amount, which the plugin holds (from one answer of the
//!   query service and then from the service's UI events, each of which
//!   carries the whole amount: nothing is asked again) and tells its
//!   views at every change; and the one transaction that pays it.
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
    pub token_label: String,
    /// Blocks in a window, and the blocks one proof is wanted in.
    pub window_blocks: u32,
    pub proof_blocks: u32,
}

/// What became of one proof asked about in `collect`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Proof {
    pub header: [u8; 32],
    /// "waiting": its window can still receive proofs. "credited": this
    /// call's transaction adds `amount` to what the account has earned.
    /// "gone": no such proof waits (credited before, by anyone, or never
    /// taken).
    pub state: String,
    pub amount: u64,
}

/// WHAT THE SIGNED-IN ACCOUNT HAS EARNED AND NOT CLAIMED, as the plugin
/// holds it. A view shows it as it is given and decides nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Earned {
    /// False: the plugin does not hold it (it has not been answered yet,
    /// or what it held can no longer be kept current and is being asked
    /// again): there is no amount to show and nothing to claim.
    pub known: bool,
    /// In the token's smallest units, with how to show it.
    pub amount: u64,
    pub token: u32,
    pub precision: u8,
    pub token_label: String,
    /// THE PLUGIN'S PENDING STATE: a claim this plugin sent is on its
    /// way. A view offers no claim meanwhile. It ends when the service
    /// says the amount is claimed, or when the claim was not applied.
    pub claiming: bool,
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
        /// Has those of these proofs (by header hash, at most 8) credited
        /// whose windows have closed, in one transaction, and says what
        /// became of each.
        fn collect(headers: Vec<[u8; 32]>) -> Vec<Proof>;
        /// What the signed-in account has earned and not claimed, as the
        /// plugin holds it now. Nothing is asked of the node.
        fn earned() -> Earned;
        /// CLAIMS ALL OF IT: one transaction of the service's `claim()`,
        /// which pays the whole amount in one transfer. Answers the
        /// amount the plugin held when it was sent. Refused, with nothing
        /// sent, where the plugin holds no amount, the amount is nothing,
        /// or a claim is on its way.
        fn claim() -> u64;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "mining.events" {
            /// What the account has earned and not claimed changed, or a
            /// claim began or ended: all of it, as `earned()` answers.
            fn earned_changed(earned: Earned);
        }
    }
}
