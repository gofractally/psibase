//! The service's rows (gofractally/psibase#2404, `ONE-TRANSFER-DESIGN.md`
//! section (f)). One form for every address: a row of `AddressTable`.
//! Absent means empty: an address with no row holds nothing. Memo and
//! data are in no row.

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
        /// The issuer: the account that created the token, for good.
        pub issuer: AccountNumber,
        /// The token's totals, which the transfer rule reads: issued,
        /// retired (what is at the retired address) and authorized
        /// (`max_issued`; less `issued`, what is at the unissued address).
        pub issued: u64,
        pub retired: u64,
        pub max_issued: u64,
        /// The symbol the symbol service has put on the token; the
        /// account number 0 for none.
        pub symbol: AccountNumber,
    }
    impl TokenRow {
        /// From a symbol to the token it is on.
        #[secondary_key(1)]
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

    /// THE ROW OF AN ADDRESS: every amount of a token is in exactly one
    /// of these (or is the token row's unissued or retired). An
    /// account's own balance is the row with the account as trustee and
    /// beneficiary, kind 0 and no tag.
    ///
    /// The key starts with the beneficiary and then the token, so that
    /// "what is mine" and "what of this token is mine" are each a range
    /// of the one key for a query. An action never reads a range of it:
    /// it gets by the whole key.
    #[table(name = "AddressTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AddressRow {
        pub beneficiary: AccountNumber,
        pub trustee: AccountNumber,
        pub kind: u8,
        pub token: u32,
        /// The 16 bytes of the tag as two numbers; both 0 for none.
        pub tag_hi: u64,
        pub tag_lo: u64,
        pub amount: u64,
        /// `tokens2_core::terms` bits.
        pub terms: u8,
        /// `tokens2_core::orders` bits.
        pub orders: u8,
    }
    impl AddressRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64, u64) {
            (self.beneficiary, self.token, self.trustee, self.kind, self.tag_hi, self.tag_lo)
        }
    }

    /// "Anyone may open an escrow of this kind, in this token, with me as
    /// its trustee, on these terms." Public.
    #[table(name = "OfferTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct OfferRow {
        pub trustee: AccountNumber,
        pub token: u32,
        pub kind: u8,
        pub terms: u8,
    }
    impl OfferRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, u8) {
            (self.trustee, self.token, self.kind)
        }
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the addresses a trustee
    /// holds for somebody else, by trustee. It is in the write-only
    /// database: this service writes it, when a row of `AddressTable`
    /// with trustee and beneficiary different is made or removed, and
    /// only queries read it. No action reads it and no rule depends on
    /// it. (It stands in for the indexer of gofractally/psibase#2405.)
    #[table(name = "ByTrusteeTable", index = 5, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct ByTrusteeRow {
        pub trustee: AccountNumber,
        pub token: u32,
        pub beneficiary: AccountNumber,
        pub kind: u8,
        pub tag_hi: u64,
        pub tag_lo: u64,
    }
    impl ByTrusteeRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64, u64) {
            (self.trustee, self.token, self.beneficiary, self.kind, self.tag_hi, self.tag_lo)
        }
    }

    /// THE ISSUER'S SAY, IN ADVANCE: what a token's issuer has recorded
    /// for an account that may come to accept the token: 1 approved, 2
    /// rejected (no row: nothing). Read when that account accepts the
    /// token and by nothing else.
    #[table(name = "HolderTable", index = 6)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct HolderRow {
        pub token: u32,
        pub account: AccountNumber,
        pub holder: u8,
    }
    impl HolderRow {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.token, self.account)
        }
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the tokens an account
    /// issues. In the write-only database: written once, when a token is
    /// created, and read by queries only.
    #[table(name = "IssuedTable", index = 7, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct IssuedRow {
        pub issuer: AccountNumber,
        pub token: u32,
    }
    impl IssuedRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.issuer, self.token)
        }
    }

    /// A DISPLAY INDEX, NOT OBJECTIVE STATE: the accounts that accepted
    /// a token whose issuer sees all, for that issuer's queries. In the
    /// write-only database: written when an account accepts such a
    /// token, and read by queries only.
    #[table(name = "AcceptedTable", index = 8, db = "WriteOnly")]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AcceptedRow {
        pub token: u32,
        pub account: AccountNumber,
    }
    impl AcceptedRow {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.token, self.account)
        }
    }
}
