#[psibase::service_tables]
pub mod tables {
    use favor_core::Unit;
    use psibase::AccountNumber;

    #[table(name = "Lines", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Line {
        #[primary_key]
        pub id: u64,
        /// What the tie is counted in: one of the built-in units. Every
        /// amount of the row is a whole number of its smallest steps.
        pub unit: Unit,
        pub low: AccountNumber,
        pub high: AccountNumber,
        pub low_limit: u64,
        pub high_limit: u64,
        /// Positive: in `low`'s favor (`low` has shown `high` that much);
        /// negative: in `high`'s. Each side says for itself how much good
        /// will it extends the other (`low_limit`, `high_limit`).
        pub balance: i64,
        pub low_fee: u32,
        pub high_fee: u32,
        /// Whether each side passes favors between others on toward the
        /// other. A side its own account has not set is `false` (with a
        /// limit and a fee of 0): whoever made the tie set only its own.
        pub low_forward: bool,
        pub high_forward: bool,
        /// Changes to limits, fees or forwarding invalidate outstanding quotes.
        pub revision: u64,
    }
    impl Line {
        #[secondary_key(1)]
        fn by_pair(&self) -> (Unit, AccountNumber, AccountNumber) {
            (self.unit, self.low, self.high)
        }
        #[secondary_key(2)]
        fn by_low(&self) -> (AccountNumber, Unit, AccountNumber) {
            (self.low, self.unit, self.high)
        }
        #[secondary_key(3)]
        fn by_high(&self) -> (AccountNumber, Unit, AccountNumber) {
            (self.high, self.unit, self.low)
        }
        #[secondary_key(4)]
        fn by_unit(&self) -> (Unit, u64) {
            (self.unit, self.id)
        }
    }
    #[table(name = "Receipts", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Receipt {
        pub owner: AccountNumber,
        pub id: u64,
        /// What the record is to `owner`: the number of a
        /// `favor_core::entry::Kind`.
        pub kind: u8,
        pub unit: Unit,
        pub incoming: Option<AccountNumber>,
        pub outgoing: Option<AccountNumber>,
        /// In the unit's smallest steps, as every amount is. What moved
        /// on the tie the favor reached `owner` by (`incoming`), and on the
        /// tie it went on by (`outgoing`). THE RECORD OF THE ONE A FAVOR
        /// WAS SHOWN TO has no tie it was reached by (kind 1, who recorded
        /// the favor; kind 6, a newcomer's inviter's favor). Its
        /// `received` is the favor's size, and its `sent` what was put on
        /// its side: the favor and what those on the way kept.
        pub received: u64,
        pub sent: u64,
        #[psio(max = 256)]
        pub memo: String,
        pub time: i64,
    }
    impl Receipt {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
    }
    #[table(name = "Counters", index = 2)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Counter {
        #[primary_key]
        pub key: u8,
        pub next: u64,
    }
    #[table(name = "Payments", index = 3)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Payment {
        pub payer: AccountNumber,
        /// The reference the record was made under: 16 bytes. One row
        /// for each a sender has used; a second use is refused.
        pub nonce: [u8; 16],
        pub id: u64,
    }
    impl Payment {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, [u8; 16]) {
            (self.payer, self.nonce)
        }
    }
    #[table(name = "RouteKeys", index = 4)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct RouteKey {
        #[primary_key]
        pub key: u8,
        pub epoch: u64,
        #[psio(max = 32)]
        pub secret: Vec<u8>,
    }
    #[table(name = "Preferences", index = 5)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Preference {
        #[primary_key]
        pub user: AccountNumber,
        pub request_only: bool,
    }
    #[table(name = "Requests", index = 6)]
    #[derive(
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    /// A request somebody made: a row while it can still be used, or has
    /// run out and was not withdrawn. It is DELETED when it is used
    /// (`pay`) and when its owner withdraws it (`revoke_request`).
    pub struct Request {
        /// Whose it is. A request is kept under its owner and its name:
        /// what another account makes under the same name is another row,
        /// and takes nothing from this one.
        pub owner: AccountNumber,
        /// Its name: the SHA-256 of its secret, as its 32 bytes.
        pub hash: [u8; 32],
        pub unit: Unit,
        /// Zero permits any positive amount; otherwise payment must match exactly.
        pub amount: u64,
        pub expires_at: i64,
        pub payer: Option<AccountNumber>,
    }
    impl Request {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, [u8; 32]) {
            (self.owner, self.hash)
        }
    }
}
