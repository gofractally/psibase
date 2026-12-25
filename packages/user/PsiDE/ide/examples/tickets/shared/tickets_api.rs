//! Typed operations of the Tickets browser and terminal. Currency values
//! are integer minor units. Signing material never crosses this interface.
use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "tickets";
pub const SCHEMA: &[u8] = include_bytes!("../client-plugin/api/schema.bin");

/// One exact alternative price for one admission.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Price {
    /// Token protocol identifier.
    pub token: u32,
    /// Smallest units of the selected token.
    pub amount: u64,
}

interface! {
    pub trait Api = "tickets" {
        fn login(user: String, service: String, chain: String);
        /// One selection against the service schema, answered from confirmed fields where possible.
        fn pql(query: Vec<u8>) -> Vec<u8>;
        /// A prepared PQL selection, evaluated now and on changes.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Publish an event. Time fields are UTC seconds.
        fn create(title: String, venue: String, zone: String, starts: u32, ends: u32, sale: u32, capacity: u32, prices: Vec<Price>, brochure: String) -> String;
        /// Give or remove check-in rights for one event.
        fn assign(event: u64, account: String, active: bool) -> String;
        /// Allocate a candidate identifier to retain through purchase approvals.
        fn candidate() -> u32;
        /// Purchase a primary ticket or the named resale, returning its NFT id.
        fn buy(event: u64, id: u32, revision: u64, resale: bool, token: u32, amount: u64, key: Vec<u8>) -> u32;
        /// Offer a ticket to an account.
        fn send(id: u32, to: String) -> String;
        /// Receive an NFT and optionally prepare this device.
        fn accept(id: u32, key: Vec<u8>) -> String;
        /// Put a ticket up for resale.
        fn list(id: u32, prices: Vec<Price>) -> String;
        /// Take a pending gift or resale back.
        fn withdraw(id: u32) -> String;
        /// Replace the key commitment or remove it with an empty value.
        fn bind(id: u32, revision: u64, key: Vec<u8>) -> String;
        /// Check one 72-byte entry code against the selected event.
        fn consume(event: u64, code: Vec<u8>) -> String;
    }
}
#[path = "tickets_live.rs"]
pub mod live;
