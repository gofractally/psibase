//! Public ABI for the C++ ledger. The SDK generates dispatch and schema
//! from the same action signatures and persisted tables as in tickets.rs.
#![allow(non_snake_case)]

include!("tickets_tables.rs");
mod tickets_host;

#[psibase::service(
    name = "tickets",
    tables = "tables",
    ui_events = "tickets_core::TicketsUi"
)]
pub mod service {
    use crate::tickets_host as ffi;
    use psibase::AccountNumber;
    use tickets_core::Price;

    /// Install the issuer policy. Repeating this on a package upgrade
    /// leaves all events, bindings, receipts and counters intact.
    #[action]
    fn init() {
        unsafe { ffi::cpp_init() }
    }

    /// Publish a capped event and immutable Markdown. Limits in bytes are
    /// 120 for title, 240 for venue, 64 for time zone and 7168 for Markdown.
    /// Broadcasts Event and privately initializes the organizer's Stats.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn create(
        title: String,
        venue: String,
        zone: String,
        starts: u32,
        ends: u32,
        sale: u32,
        capacity: u32,
        prices: Vec<Price>,
        brochure: String,
    ) -> u64 {
        let mut event = ffi::Event {
            starts,
            ends,
            sale,
            capacity,
            prices: ffi::Prices::from_slice(&prices),
            ..Default::default()
        };
        let text = ffi::Brochure {
            title: ffi::Text::from_str(&title),
            venue: ffi::Text::from_str(&venue),
            zone: ffi::Text::from_str(&zone),
            markdown: ffi::Text::from_str(&brochure),
        };
        unsafe { ffi::cpp_create(&mut event, &text) }
    }

    /// Appoint or remove an usher. Sent only to the organizer and the account.
    #[action]
    fn assign(event: u64, account: AccountNumber, active: bool) {
        unsafe { ffi::cpp_assign(event, account.value, active) }
    }

    /// Prepare Wallet's same-transaction deposit. Both parties may withdraw,
    /// so a person who sends a deposit alone can take it back in Wallet.
    #[action]
    fn open(token: u32) {
        unsafe { ffi::cpp_open(token) }
    }

    /// Fulfill one primary quote or an existing NFT resale. The Wallet
    /// transfer before this action and NFT debit after it are mandatory.
    #[action]
    fn buy(event: u64, id: u32, revision: u64, resale: bool, token: u32, amount: u64) {
        unsafe { ffi::cpp_buy(event, id, revision, resale, token, amount) }
    }

    /// List one NFT already offered to Tickets. The seller keeps title
    /// until the buyer settles. Withdrawing the NFT revokes this quote.
    #[action]
    fn list(id: u32, prices: Vec<Price>) {
        unsafe { ffi::cpp_list(id, &ffi::Prices::from_slice(&prices)) }
    }

    /// Enforce the same transfer policy for other apps. Called inline by
    /// NFT after a movement. Refusing here rolls back the movement itself.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        unsafe { ffi::cpp_nft_moved(nft_id, u32::from(what), from.value, to.value) }
    }

    /// Register, replace or clear a device key commitment. Revision zero
    /// applies only to an unbound ticket just accepted by this transaction.
    #[action]
    fn bind(id: u32, revision: u64, key: Vec<u8>) {
        unsafe { ffi::cpp_bind(id, revision, key.as_ptr(), key.len() as u32) }
    }

    /// Atomically admit the current presentation. All evidence is checked
    /// by verify-tkt. This action binds the exact claim to current state.
    #[action]
    fn consume(event: u64, id: u32, issued: u32, scan: u64) {
        unsafe { ffi::cpp_consume(event, id, issued, scan) }
    }
}
