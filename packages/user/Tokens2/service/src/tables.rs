//! The service's rows (gofractally/psibase#2325, section 10). Absent means
//! empty: a record or an escrow that is not stored holds nothing and has
//! the default settings. Index numbers and key orders are final.

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// Service-wide settings: one row.
    #[table(name = "SettingsTable", index = 0)]
    #[derive(Debug, Default, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SettingsRow {
        /// The number of the newest token.
        pub last_token: u32,
    }
    impl SettingsRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A token. Public.
    #[table(name = "TokenTable", index = 1)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct TokenRow {
        #[primary_key]
        pub id: u32,
        pub precision: u8,
        pub flags: u8,
        pub nft: u32,
        pub issued: u64,
        pub burned: u64,
        pub max_issued: u64,
        /// The symbol the symbol service has put on the token; the
        /// account number 0 for none.
        pub symbol: AccountNumber,
    }
    impl TokenRow {
        /// From the NFT that carries ownership to the token, so that the
        /// tokens an account owns can be listed from the NFTs it holds.
        #[secondary_key(1)]
        fn by_nft(&self) -> u32 {
            self.nft
        }
        /// From a symbol to the token it is on.
        #[secondary_key(2)]
        fn by_symbol(&self) -> (AccountNumber, u32) {
            (self.symbol, self.id)
        }
    }

    /// A token's icon: the hash of a file stored by `sites`. Public.
    #[table(name = "IconTable", index = 2)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct IconRow {
        #[primary_key]
        pub token: u32,
        pub hash: Checksum256,
    }

    /// An escrow kept in its beneficiary's record: the beneficiary may
    /// withdraw from it and it has no tag.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct InlineEscrow {
        pub trustee: AccountNumber,
        pub kind: u8,
        pub amount: u64,
        pub settings: u8,
    }

    /// "Anyone may open an escrow of this type, in this token, for any
    /// beneficiary, with these settings."
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct OfferRow {
        pub kind: u8,
        pub settings: u8,
    }

    /// One account's record for one token. Read by the account; its
    /// offers are public.
    #[table(name = "RecordTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct RecordRow {
        pub account: AccountNumber,
        pub token: u32,
        /// What the account can spend itself.
        pub own: u64,
        /// The total of every escrow it is the trustee of.
        pub held_for_others: u64,
        /// The total of the escrows it is the beneficiary of and may
        /// withdraw from.
        pub held_for_me: u64,
        /// 0 ask, 1 accept, 2 reject.
        pub state: u8,
        pub claimable: Vec<InlineEscrow>,
        pub offers: Vec<OfferRow>,
    }
    impl RecordRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.token)
        }
    }

    /// An escrow with a row of its own that is not a waiting transfer:
    /// one its beneficiary may not withdraw from (fuel), or one with a tag
    /// (a credential's, an invite's). Read by its two accounts and the
    /// token's owner. Beneficiary first, then the token: "what is held
    /// for me", and "what of this token is held for me", are each a range
    /// of the one key, read a page at a time, with no second index and
    /// nothing filtered.
    #[table(name = "EscrowTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct EscrowRow {
        pub beneficiary: AccountNumber,
        pub trustee: AccountNumber,
        pub kind: u8,
        pub token: u32,
        /// The 16 bytes of the tag as two numbers; both 0 for none.
        pub tag_hi: u64,
        pub tag_lo: u64,
        pub amount: u64,
        pub settings: u8,
        pub memo: String,
        pub data: Vec<u8>,
    }
    impl EscrowRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64, u64) {
            (self.beneficiary, self.token, self.trustee, self.kind, self.tag_hi, self.tag_lo)
        }
    }

    /// A transfer that waits to be accepted: the sender (trustee) holds
    /// it for the receiver (beneficiary). Its settings are the default
    /// ones and are not stored. It has a table of its own so that the
    /// transfers an account SENT can be listed too, which nothing else a
    /// trustee holds needs. Both keys have the token after the account
    /// whose list it is, so that either list, of all tokens or of one, is
    /// a range.
    #[table(name = "PendingTable", index = 5)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct PendingRow {
        pub beneficiary: AccountNumber,
        pub trustee: AccountNumber,
        pub token: u32,
        pub tag_hi: u64,
        pub tag_lo: u64,
        pub amount: u64,
        /// The memo and data of the transfer: what it is for.
        pub memo: String,
        pub data: Vec<u8>,
    }
    impl PendingRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u64, u64) {
            (self.beneficiary, self.token, self.trustee, self.tag_hi, self.tag_lo)
        }
        #[secondary_key(1)]
        fn by_trustee(&self) -> (AccountNumber, u32, AccountNumber, u64, u64) {
            (self.trustee, self.token, self.beneficiary, self.tag_hi, self.tag_lo)
        }
    }

    /// A token in an account's list: one it controls, or one whose
    /// control was offered to it and waits to be taken.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct OwnedEntry {
        pub token: u32,
        pub offered: bool,
    }

    /// A stretch of an account's list of the tokens it controls and is
    /// offered: at most 128 entries in the order of the tokens' numbers,
    /// from `start` up. The account's first record has `start` 0, and for
    /// most accounts it is the only one. Kept by this service as the
    /// `nft` service tells it of each NFT's movement, so that listing an
    /// account's tokens reads that account's records and searches
    /// nothing. Read by the account only.
    #[table(name = "OwnedTable", index = 6)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct OwnedRow {
        pub account: AccountNumber,
        pub start: u32,
        pub entries: Vec<OwnedEntry>,
    }
    impl OwnedRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.start)
        }
    }
}
