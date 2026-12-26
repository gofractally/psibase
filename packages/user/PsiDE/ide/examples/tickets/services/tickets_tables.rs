// Shared persistent layout for both implementations of the tickets service.
#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;
    use tickets_core::{Event, Listing, Receipt, Ticket};

    #[table(name = "EventTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct EventRow {
        pub id: u64,
        pub organizer: AccountNumber,
        pub data: Event,
        pub admitted: u32,
    }
    impl EventRow {
        #[primary_key]
        fn pk(&self) -> u64 {
            self.id
        }
        #[secondary_key(1)]
        fn by_organizer(&self) -> (AccountNumber, u64) {
            (self.organizer, self.id)
        }
    }

    #[table(name = "BrochureTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct BrochureRow {
        pub event: u64,
        pub revision: u64,
        pub markdown: String,
    }
    impl BrochureRow {
        #[primary_key]
        fn pk(&self) -> (u64, u64) {
            (self.event, self.revision)
        }
    }

    #[table(name = "TicketTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct TicketRow {
        pub id: u32,
        pub owner: AccountNumber,
        pub recipient: AccountNumber,
        pub data: Ticket,
    }
    impl TicketRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u32) {
            (self.owner, self.id)
        }
        #[secondary_key(2)]
        fn by_recipient(&self) -> (AccountNumber, u32) {
            (self.recipient, self.id)
        }

        /// Only an owner sees their own binding. A prospective recipient
        /// sees the offer, without receiving the sender's admission data.
        pub fn incoming(mut self) -> Ticket {
            self.data.key.clear();
            self.data.context.clear();
            self.data
        }
    }

    #[table(name = "ListingTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ListingRow {
        pub id: u32,
        pub data: Listing,
    }
    impl ListingRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "UsherTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct UsherRow {
        pub event: u64,
        pub account: AccountNumber,
        pub organizer: AccountNumber,
    }
    impl UsherRow {
        #[primary_key]
        fn pk(&self) -> (u64, AccountNumber) {
            (self.event, self.account)
        }
        #[secondary_key(1)]
        fn by_organizer(&self) -> (AccountNumber, u64, AccountNumber) {
            (self.organizer, self.event, self.account)
        }
        #[secondary_key(2)]
        fn by_usher(&self) -> (AccountNumber, u64) {
            (self.account, self.event)
        }
    }

    #[table(name = "ReceiptTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ReceiptRow {
        pub id: u32,
        pub data: Receipt,
    }
    impl ReceiptRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "SequenceTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SequenceRow {
        pub latest: u64,
    }
    impl SequenceRow {
        #[primary_key]
        fn pk(&self) {}
    }
}
