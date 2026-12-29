//! The WasmPow page receives a stable work ticket, mines locally, and asks
//! this plugin to attach one or more nonces as evidence to one `submit` action.
use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "wasmpow";

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Work {
    pub active: bool,
    pub account: String,
    /// Exact 49-byte work ticket, as lowercase hex.
    pub ticket: String,
    pub seed: String,
    pub difficulty: u8,
    pub round: String,
    pub expires_at: String,
    pub epoch: String,
    pub target_shares_per_block: u32,
    pub token: u32,
    pub owner_sequence: String,
    pub block_num: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Reward {
    pub available: bool,
    pub epoch: String,
    /// Account reward weight in units of 1/10,000 of a share.
    pub shares: String,
    /// Epoch reward weight in units of 1/10,000 of a share.
    pub total_shares: String,
    pub closed: bool,
    pub claimed: bool,
    pub claimable_units: String,
    pub token: u32,
}

interface! {
    pub trait Api = "wasmpow" {
        fn login(user: String, service: String, chain: String);
        fn work() -> Work;
        /// Rotate an expired round on the user's Start press.
        fn tick();
        /// Submit a ticket and result digest, using the ticket and nonce as verifier proof.
        fn submit(ticket: String, nonce: String, digest: String) -> String;
        /// Submit 1–100 strictly increasing decimal u64 nonces and matching hex digests.
        fn submit_batch(ticket: String, nonces: Vec<String>, digests: Vec<String>) -> String;
        fn reward(epoch: String) -> Reward;
        fn claim(epoch: String) -> String;
    }
}
