//! The service's rows (gofractally/psibase#2404, `ONE-TRANSFER-DESIGN.md`
//! section (f)). One form for every address: a row of `AddressTable`.
//! Absent means empty: an address with no row holds nothing. Memo and
//! data are in no row.

#[psibase::service_tables]
pub mod tables {
    use psibase::services::token_types::TokenName;
    use psibase::services::tokens::{Proxies, TokenSettings};
    use psibase::{AccountNumber, PackageHandle};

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
    /// once, first. It is written when a setting changes, and by a
    /// movement that changes the public totals kept in it (`transfers`
    /// to `day` below); what is issued and retired is not here
    /// (`TotalsRow`), so a mint into the issuer's own balance writes
    /// this row only where the number of holders or the day changes.
    /// Removed by `sweep` of a cancelled token's record.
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
        /// The token's number: from 1, in the order created, never used
        /// twice.
        #[primary_key]
        pub id: u32,
        /// Decimal places an amount is shown with, 0 to 8. Amounts are
        /// stored as whole numbers of the smallest unit. Fixed at
        /// creation.
        pub precision: u8,
        /// The token's settings, as the stored byte of the interface's
        /// `TokenSettings` (`psibase::services::tokens`; the rules'
        /// constants are `tokens_core::token_flag`), as bits: 1
        /// unrecallable, 2 unfreezable, 4 uncancellable (each a right the
        /// issuer gave up, for good), 16 the issuer sees all (fixed at
        /// creation).
        pub flags: u8,
        /// The groups of actions routed to the issuer's service now
        /// (`setProxies`), as the stored byte of the interface's
        /// `Proxies`, as bits: 1 transfer and burn, 2 accept, 4
        /// `setOrder` and `setOffer`, 8 `getBalance` and `getEscrow`.
        /// Always within `may_proxy`.
        pub proxies: u8,
        /// The groups the issuer may still come to route (the same
        /// bits: a `Proxies` byte too). Given at creation; it only loses bits (`giveUpProxy`).
        /// Without bit 2 the token is open to all.
        pub may_proxy: u8,
        /// The issuer: the account that created the token, for good.
        pub issuer: AccountNumber,
        /// What is authorized: the most that may ever be issued.
        pub max_issued: u64,
        /// 0, or the issuance is cancelled and this is the time
        /// (seconds) from which anyone may sweep what is left of it.
        pub cancelled: u32,
        /// THE TOKEN'S PUBLIC TOTALS (`tokens_core::stats`,
        /// gofractally/psibase#2470), written with each movement that
        /// counts. Transfers (the funds became another account's) and
        /// their volume; custody moves (the same account's, into or out
        /// of another's keeping) and theirs; each volume one 128-bit
        /// number (16 bytes in the row; a sum of 64-bit amounts outgrows
        /// 64 bits). Lifetime totals; amounts in the token's smallest
        /// unit.
        ///
        /// How many movements changed the beneficiary of the funds.
        pub transfers: u64,
        /// The sum of those movements' amounts.
        pub volume: u128,
        /// How many movements kept the beneficiary and changed the
        /// trustee (custody moves). The claim of a waiting transfer is
        /// not counted.
        pub moves: u64,
        /// The sum of the custody moves' amounts.
        pub moved: u128,
        /// The accounts whose own balance of the token is not zero.
        pub holders: u32,
        /// The day (days since 1970) of the last movement that counted.
        pub day: u16,
    }
    /// A token as `getToken` answers it: its record and its totals, read
    /// from `TokenTable` and `TotalsTable`. Not a table.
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
        /// The token's number.
        pub id: u32,
        /// Decimal places an amount is shown with, 0 to 8; every amount
        /// of the token is a whole number of 10^-precision.
        pub precision: u8,
        /// The token's settings (`TokenSettings`), as bits: 1
        /// unrecallable (the issuer may not take from others'
        /// addresses), 2 unfreezable, 4 uncancellable, 16 the issuer
        /// sees all.
        pub flags: TokenSettings,
        /// The groups of actions that ask the issuer's service first,
        /// now (`Proxies`), as bits: 1 transfer and burn, 2 accept, 4 `setOrder` and
        /// `setOffer`, 8 `getBalance` and `getEscrow`. 0: the built-in
        /// rules alone run.
        pub proxies: Proxies,
        /// The groups the issuer may still come to proxy (the same
        /// bits). 0: the token is never proxied. Without bit 2 it is
        /// open to all.
        pub may_proxy: Proxies,
        /// The issuer: the account that created the token, for good.
        pub issuer: AccountNumber,
        /// The token's totals: issued, retired (what is at the retired
        /// address) and authorized (`max_issued`; less `issued`, what is
        /// at the unissued address).
        ///
        /// Everything ever minted, in the smallest unit (lowered only by
        /// sweeping a cancelled token). In circulation: `issued -
        /// retired`, which is the sum of every address row.
        pub issued: u64,
        /// Everything ever burned, in the smallest unit: what is at
        /// `{issuer, issuer, 3}`. It only grows.
        pub retired: u64,
        /// The most that may ever be issued. Fixed at creation.
        pub max_issued: u64,
        /// 0: the token is live. Otherwise its issuance is cancelled and
        /// this is the time, in seconds since 1970, from which anyone
        /// may `sweep` it.
        pub cancelled: u32,
    }

    /// A TOKEN'S ICON: the handle of an image in the content store (the
    /// Files app, `ipfs`). Public. A row of its own, so that the record
    /// every transfer reads is no larger for it: `setIcon` and
    /// `removeIcon` read and write it, sweeping the token's record
    /// removes it, queries read it, and no other action touches it.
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
        /// The token the icon is of. No row: the token has no icon.
        #[primary_key]
        pub token: u32,
        /// The image file's handle: the 36 bytes of its content id
        /// (`psibase::PackageHandle`; always a content id's, `setIcon`
        /// refuses others). A page asks for the image through its own
        /// host, at `/proxy/ipfs/ipfs/<the handle as text>`.
        /// This service does not know whether the store has the file.
        pub handle: PackageHandle,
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
        /// The account the funds are kept for.
        pub beneficiary: AccountNumber,
        /// The account that keeps them.
        pub trustee: AccountNumber,
        /// The address type, as the stored byte of the interface's `Kind`:
        /// 0 none, 1 a transfer that waits, 16 to 255 the trustee's own.
        /// (2 and 3, unissued and retired, are never rows.)
        pub kind: u8,
        /// The token the amount is of.
        pub token: u32,
        /// The address's tag; 0 for none.
        pub tag: u64,
        /// What is at the address, in the token's smallest unit. The sum
        /// of this over a token's rows is its `issued - retired`.
        pub amount: u64,
        /// The stored byte of the interface's `Terms` (the rules'
        /// constants are `tokens_core::terms`): what the address is, fixed
        /// when the row opens: 1 the trustee may withdraw, 2 the beneficiary may
        /// withdraw, 4 others may deposit (own balance: "accept"), 16
        /// own balance only: others' deposits are refused ("reject"), 32
        /// kept when empty, 64 all or nothing. Only bits 4 and 16 of an
        /// own balance ever change (`setState`). Never 0.
        pub terms: u8,
        /// The stored byte of the interface's `Orders` (the rules'
        /// constants are `tokens_core::orders`), whose bits change during
        /// the row's life: 1 the trustee's standing order for merkle events, 2 the
        /// beneficiary's (`setOrder`), 4 frozen by the issuer (`freeze`).
        pub orders: u8,
    }
    impl AddressRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64) {
            (
                self.beneficiary,
                self.token,
                self.trustee,
                self.kind,
                self.tag,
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
        /// The account that offers to keep funds for others.
        pub trustee: AccountNumber,
        /// The token the offer is in.
        pub token: u32,
        /// The address type offered: 0, or 16 to 255.
        pub kind: u8,
        /// The terms an escrow of that kind opens with: at least one of
        /// bits 1 and 2, and none but 1, 2, 4, 32, 64.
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
        /// The account whose list the entry is in: the address's trustee.
        pub trustee: AccountNumber,
        /// The token of the address row.
        pub token: u32,
        /// The address's beneficiary (never the trustee itself).
        pub beneficiary: AccountNumber,
        /// The address type.
        pub kind: u8,
        /// The address's tag; 0 for none.
        pub tag: u64,
    }
    impl ByTrusteeRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, AccountNumber, u8, u64) {
            (
                self.trustee,
                self.token,
                self.beneficiary,
                self.kind,
                self.tag,
            )
        }
    }

    /// THE ISSUER'S SAY, IN ADVANCE: what a token's issuer has recorded
    /// for an account that may come to accept the token: 1 approved, 2
    /// rejected (no row: nothing). Read when that account accepts the
    /// token (and by `allowHolder`, `denyHolder`, `forgetHolder` and
    /// `sweep`, to know what to change). Written by `allowHolder` (1)
    /// and `denyHolder` (2); removed by `forgetHolder` and by `sweep`.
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
        /// The token the record is for.
        pub token: u32,
        /// The account the issuer approved or rejected.
        pub account: AccountNumber,
        /// 1 approved, 2 rejected. (0, nothing recorded, is no row.)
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
        /// The account that created the token.
        pub issuer: AccountNumber,
        /// The token it created. The entry is removed when the token's
        /// record is swept.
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
        /// A token whose issuer sees all.
        pub token: u32,
        /// An account that accepted it (its issuer included, by creating
        /// it). Removed when the account's balance row is swept.
        pub account: AccountNumber,
    }
    impl AcceptedRow {
        #[primary_key]
        fn pk(&self) -> (u32, AccountNumber) {
            (self.token, self.account)
        }
    }

    /// THE NAME A TOKEN'S ISSUER GAVE IT (`tokens_core::name`): one
    /// 64-bit number, the code of a text of at most 18 characters.
    /// Public. A row of its own, so that the record every transfer reads
    /// is no larger for it: `setName` reads and writes it, queries read
    /// it, and no other action touches it. Every member has a fixed
    /// size, in the row and in both keys. NEVER REMOVED: a name is
    /// given once, also where its token is cancelled and its record
    /// swept, so the row stays (36 bytes with its key, and its
    /// second-key entry of 32) and the issuer's later `setName` and
    /// `createNamed` find the name used. A reader of a token by its
    /// name reads the token's record too.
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
        /// The token that is named. No row: its issuer has not named it.
        #[primary_key]
        pub token: u32,
        /// The token's issuer, repeated here for the second key.
        pub issuer: AccountNumber,
        /// The name: the code of its text (`TokenName`). Never 0.
        pub name: TokenName,
    }
    impl NameRow {
        /// Unique for the issuer: from a name to its token.
        #[secondary_key(1)]
        fn by_name(&self) -> (AccountNumber, TokenName) {
            (self.issuer, self.name)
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
        /// The token. One row per token, written at creation with zeros
        /// and removed with the token's record.
        #[primary_key]
        pub token: u32,
        /// Everything ever minted, in the smallest unit; at most the
        /// record's `max_issued`. Raised by a transfer out of the
        /// unissued address; lowered only by `sweep`.
        pub issued: u64,
        /// Everything ever burned: raised by a transfer into the retired
        /// address; never lowered.
        pub retired: u64,
    }

    /// A TOKEN'S TOTALS AT THE CLOSE OF A DAY ON WHICH IT MOVED
    /// (cumulative: a day's own figures are the difference between two
    /// consecutive days' rows). Written once, by the first counted
    /// movement of a later day, whose transaction pays for the row (92
    /// bytes); kept for 18 months, as the log is: each day that closes
    /// removes up to two of the token's rows older than that, and the
    /// rows go when the token's record is swept. Public.
    #[table(name = "DayTable", index = 11)]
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
    pub struct DayRow {
        /// The token's number.
        pub token: u32,
        /// The day these are the totals at the close of: days since 1
        /// January 1970.
        pub day: u16,
        /// Movements after which the funds were another account's.
        pub transfers: u64,
        /// The sum of their amounts.
        pub volume: u128,
        /// Movements after which the same account's funds were in
        /// another's keeping.
        pub moves: u64,
        /// The sum of their amounts.
        pub moved: u128,
        /// Accounts whose own balance was not zero.
        pub holders: u32,
        /// Everything ever minted, at that close.
        pub issued: u64,
        /// Everything ever burned, at that close.
        pub retired: u64,
    }

    impl DayRow {
        #[primary_key]
        fn pk(&self) -> (u32, u16) {
            (self.token, self.day)
        }
    }

    /// THE DISPLAY DATA (gofractally/psibase#2987): what a wallet shows
    /// beside a token's unique name, registered here so that no issuer's
    /// or keeper's code is asked for it. Four tables. Each is read and
    /// written by its own action, the two that are a token's are removed
    /// when the token's record is swept, queries read them, and NO
    /// TRANSFER AND NO OTHER ACTION TOUCHES THEM. Public.
    ///
    /// WHAT A TOKEN IS, IN ITS ISSUER'S WORDS (`describe`). The texts
    /// are shown beside the token's unique name, never in its place:
    /// none is unique.
    #[table(name = "WordsTable", index = 12)]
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
    pub struct WordsRow {
        /// The token the words are of. No row: its issuer said none.
        #[primary_key]
        pub token: u32,
        /// What the issuer calls the token: at most 32 bytes, one line;
        /// empty: none.
        pub display_name: String,
        /// What the token is: at most 60 characters (240 bytes), one
        /// line; empty: none.
        pub description: String,
        /// The words on its coin's rim: at most 16 bytes, one line;
        /// empty: none.
        pub rim: String,
    }

    /// AN ACCOUNT'S MARK (`setMark`, `removeMark`): the handle of an
    /// image in the content store, shown as the back of the coins of
    /// the tokens the account issues. Keyed by the account: nobody sets
    /// another's. This service does not know what kind of image the
    /// file is, nor whether the store still has it.
    #[table(name = "MarkTable", index = 13)]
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
    pub struct MarkRow {
        /// The account whose mark it is. No row: it has none.
        #[primary_key]
        pub issuer: AccountNumber,
        /// The image file's handle: the 36 bytes of its content id.
        pub handle: PackageHandle,
    }

    /// WHAT A TRUSTEE CALLS THE ACCOUNTS OF A KIND IT KEEPS (`nameKind`):
    /// "Trading balance" for an exchange's kind 16. Keyed by the trustee
    /// and the kind: an account names only its own kinds, 16 to 255,
    /// across every token.
    #[table(name = "KindNameTable", index = 14)]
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
    pub struct KindNameRow {
        /// The account that keeps accounts of this kind.
        pub trustee: AccountNumber,
        /// The kind: 16 to 255.
        pub kind: u8,
        /// The name: at most 24 bytes, one line, never empty (an empty
        /// name removes the row).
        pub name: String,
    }
    impl KindNameRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u8) {
            (self.trustee, self.kind)
        }
    }

    /// THE TWO TOKENS A TOKEN STANDS FOR (`setHalves`: a pool's share).
    /// Each was a token when the row was written; one whose record was
    /// swept since is still named here, and a reader that finds no such
    /// token shows that half plain.
    #[table(name = "HalvesTable", index = 15)]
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
    pub struct HalvesRow {
        /// The token that stands for the two. No row: it stands for none.
        #[primary_key]
        pub token: u32,
        /// The first half's token number. Never 0, never `token`.
        pub a: u32,
        /// The second half's token number. Never 0, `token` or `a`.
        pub b: u32,
    }
}
