//! The service's rows (gofractally/psibase#2404, `ONE-TRANSFER-DESIGN.md`
//! section (f)). One form for every address: a row of `AddressTable`.
//! Absent means empty: an address with no row holds nothing. Memo and
//! data are in no row.

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// Service-wide settings: one row.
    #[table(name = "SettingsTable", index = 0)]
    #[derive(
        Debug,
        Default,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct SettingsRow {
        /// The number of the newest token.
        pub last_token: u32,
    }
    impl SettingsRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A token's record. Public. EVERY ACTION OF THE TOKEN READS IT,
    /// once, first; it is written only when a setting changes, never by
    /// a mint or a burn (the totals are `TotalsRow`).
    #[table(name = "TokenTable", index = 1)]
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
    pub struct TokenRecord {
        #[primary_key]
        pub id: u32,
        pub precision: u8,
        pub flags: u8,
        /// The groups of actions routed to the issuer's service now, and
        /// those the issuer may still come to route (`setProxies`).
        pub proxies: u8,
        pub may_proxy: u8,
        /// The issuer: the account that created the token, for good.
        pub issuer: AccountNumber,
        /// What is authorized: the most that may ever be issued.
        pub max_issued: u64,
        /// The symbol the symbol service has put on the token; the
        /// account number 0 for none.
        pub symbol: AccountNumber,
        /// 0, or the issuance is cancelled and this is the time
        /// (seconds) from which anyone may sweep what is left of it.
        pub cancelled: u32,
        /// THE TOKEN'S PUBLIC TOTALS (`tokens_core::stats`,
        /// gofractally/psibase#2470), written with each movement that
        /// counts. Transfers (the funds became another account's) and
        /// their volume; custody moves (the same account's, into or out
        /// of another's keeping) and theirs; each volume as the two
        /// halves of a 128-bit number.
        pub transfers: u64,
        pub volume_hi: u64,
        pub volume_lo: u64,
        pub moves: u64,
        pub moved_hi: u64,
        pub moved_lo: u64,
        /// The accounts whose own balance of the token is not zero.
        pub holders: u32,
        /// The day (days since 1970) of the last movement that counted.
        pub day: u16,
    }
    impl TokenRecord {
        /// From a symbol to the token it is on.
        #[secondary_key(1)]
        fn by_symbol(&self) -> (AccountNumber, u32) {
            (self.symbol, self.id)
        }
    }

    /// A token as `getToken` answers it: its record and its totals.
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
    pub struct TokenRow {
        pub id: u32,
        pub precision: u8,
        pub flags: u8,
        pub proxies: u8,
        pub may_proxy: u8,
        pub issuer: AccountNumber,
        /// The token's totals: issued, retired (what is at the retired
        /// address) and authorized (`max_issued`; less `issued`, what is
        /// at the unissued address).
        pub issued: u64,
        pub retired: u64,
        pub max_issued: u64,
        pub symbol: AccountNumber,
        pub cancelled: u32,
    }

    /// A token's icon: the hash of a file stored by `sites`. Public.
    #[table(name = "IconTable", index = 2)]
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
    pub struct AddressRow {
        pub beneficiary: AccountNumber,
        pub trustee: AccountNumber,
        pub kind: u8,
        pub token: u32,
        /// The 16 bytes of the tag as two numbers; both 0 for none.
        pub tag_hi: u64,
        pub tag_lo: u64,
        pub amount: u64,
        /// `tokens_core::terms` bits.
        pub terms: u8,
        /// `tokens_core::orders` bits.
        pub orders: u8,
    }
    impl AddressRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64, u64) {
            (
                self.beneficiary,
                self.token,
                self.trustee,
                self.kind,
                self.tag_hi,
                self.tag_lo,
            )
        }
    }

    /// "Anyone may open an escrow of this kind, in this token, with me as
    /// its trustee, on these terms." Public.
    #[table(name = "OfferTable", index = 4)]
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
            (
                self.trustee,
                self.token,
                self.beneficiary,
                self.kind,
                self.tag_hi,
                self.tag_lo,
            )
        }
    }

    /// THE ISSUER'S SAY, IN ADVANCE: what a token's issuer has recorded
    /// for an account that may come to accept the token: 1 approved, 2
    /// rejected (no row: nothing). Read when that account accepts the
    /// token and by nothing else.
    #[table(name = "HolderTable", index = 6)]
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

    /// THE NAME A TOKEN'S ISSUER GAVE IT (`tokens_core::name`): at most
    /// 6 characters, with a group of at most 12 that the issuer chose
    /// (empty for none). Public. A row of its own, so that the record
    /// every transfer reads is no larger for it: `setName` reads and
    /// writes it, queries read it, and no other action touches it.
    #[table(name = "NameTable", index = 10)]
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
    pub struct NameRow {
        #[primary_key]
        pub token: u32,
        pub issuer: AccountNumber,
        pub group: String,
        pub name: String,
    }
    impl NameRow {
        /// Unique for the issuer: from a name to its token.
        #[secondary_key(1)]
        fn by_name(&self) -> (AccountNumber, String, String) {
            (self.issuer, self.group.clone(), self.name.clone())
        }
    }

    /// A TOKEN'S TOTALS, which the transfer rule reads and writes only
    /// where funds leave unissued (a mint) or arrive at retired (a
    /// burn): a row of their own, so that the record every transfer
    /// reads is not rewritten by them.
    #[table(name = "TotalsTable", index = 9)]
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
    pub struct TotalsRow {
        #[primary_key]
        pub token: u32,
        pub issued: u64,
        pub retired: u64,
    }
}
