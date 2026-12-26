//! Only the selected account signs. The UI never supplies the donor or creator.
use psibase_client_plugin::interface;
pub const SERVICE: &str = "give";
pub const SCHEMA: &[u8] = include_bytes!("../client-plugin/api/schema.bin");
interface! {
    pub trait Api = "give" {
        fn login(user: String, service: String, chain: String);
        /// Prepared service selection.
        fn pql(query: Vec<u8>) -> Vec<u8>;
        /// The app's live public page plus the signed-in account.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Publish a public campaign. The target is in the smallest units of PSI.
        fn create(title: String, story: String, goal: u64) -> String;
        /// Ask Wallet to pay the named owner. The service checks the actual transfer.
        fn donate(campaign: u32, owner: String, amount: u64) -> String;
        /// Close one campaign belonging to the current account.
        fn close(campaign: u32) -> String;
    }
}
#[path = "give_live.rs"]
pub mod live;
