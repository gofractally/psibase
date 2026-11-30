//! The service's rows. Absent means zero: a balance, a pending amount or
//! an amount held that is not stored is 0. Index numbers and key
//! orders are final.

#[psibase::service_tables]
pub mod tables {
    use psibase::{AccountNumber, Checksum256};

    /// Service-wide settings: one row.
    #[table(name = "SettingsTable", index = 0)]
    #[derive(Debug, Default, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SettingsRow {
        /// The number of the newest token.
        pub last_token: u32,
        /// The token the network charges in; 0 until set.
        pub sys_token: u32,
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
        pub policy: AccountNumber,
        pub hooks: u32,
    }
    impl TokenRow {
        /// From the NFT that carries ownership to the token, so that the
        /// tokens an account owns can be listed from the NFTs it holds.
        #[secondary_key(1)]
        fn by_nft(&self) -> u32 {
            self.nft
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

    /// What an account holds of a token. Read by the account only.
    #[table(name = "BalanceTable", index = 3)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct BalanceRow {
        pub account: AccountNumber,
        pub token: u32,
        pub amount: u64,
    }
    impl BalanceRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.token)
        }
    }

    /// What `creditor` has sent `debitor` and `debitor` has not yet
    /// accepted. Read by those two only.
    #[table(name = "PendingTable", index = 4)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct PendingRow {
        pub creditor: AccountNumber,
        pub debitor: AccountNumber,
        pub token: u32,
        pub amount: u64,
    }
    impl PendingRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u32) {
            (self.creditor, self.debitor, self.token)
        }
        #[secondary_key(1)]
        fn by_debitor(&self) -> (AccountNumber, AccountNumber, u32) {
            (self.debitor, self.creditor, self.token)
        }
    }

    /// An account's settings for every token. Read by the account only.
    #[table(name = "UserConfTable", index = 5)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct UserConfRow {
        #[primary_key]
        pub account: AccountNumber,
        pub flags: u8,
    }

    /// An account's settings for one token, replacing its general ones.
    #[table(name = "BalConfTable", index = 6)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct BalConfRow {
        pub account: AccountNumber,
        pub token: u32,
        pub flags: u8,
    }
    impl BalConfRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.token)
        }
    }

    /// The tokens whose terms an account has agreed to: by accepting the
    /// token for the first time, or by making it. A fact, not a setting:
    /// a row is never changed or removed. Accepting a token automatically
    /// (a `BalConfRow` flag) is possible only where there is a row here.
    /// When a token's terms are a stored file, the version agreed to
    /// belongs in this row.
    #[table(name = "AgreedTable", index = 8)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct AgreedRow {
        pub account: AccountNumber,
        pub token: u32,
    }
    impl AgreedRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.token)
        }
    }

    /// What `custodian` holds for `account`: tokens the custodian controls
    /// and has set aside as owed to that account. Read by those two only.
    #[table(name = "HeldTable", index = 7)]
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct HeldRow {
        pub custodian: AccountNumber,
        pub account: AccountNumber,
        pub token: u32,
        pub amount: u64,
    }
    impl HeldRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, u32) {
            (self.custodian, self.account, self.token)
        }
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, AccountNumber, u32) {
            (self.account, self.custodian, self.token)
        }
    }
}
