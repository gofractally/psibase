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
        /// THE ROOM FOR A FAVOR PASSED ON INTO EACH OF THE TWO, kept in the
        /// row because a key is made of a row's members: `room_into_low`
        /// is the room for a favor from `high` into `low`
        /// ([`crate::capacity`]) where `high` passes favors on, and 0
        /// where it does not; `room_into_high` the same from `low`. They
        /// say nothing the other members do not, and every write of a row
        /// sets them from those ([`crate::with_rooms`]); nothing else
        /// reads them but the two indexes below.
        pub room_into_low: u64,
        pub room_into_high: u64,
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
        /// THE TIES INTO `low` BY THEIR ROOM: what the search for a way
        /// reads, and all it reads of an account's ties. The third member
        /// is the room for a favor passed on from `high` into `low`
        /// (`room_into_low`: 0 where `high` passes nothing on). So the
        /// ties with room for at least an amount are one range, read from
        /// its far end the roomiest first, and a tie below the amount is
        /// not in it.
        ///
        /// `put` writes an entry again only when its key changed: when a
        /// favor moved over the tie, or a side of it was set.
        #[secondary_key(5)]
        fn into_low(&self) -> (AccountNumber, Unit, u64, AccountNumber) {
            (self.low, self.unit, self.room_into_low, self.high)
        }
        /// The same for the ties into `high`: passed on from `low`.
        #[secondary_key(6)]
        fn into_high(&self) -> (AccountNumber, Unit, u64, AccountNumber) {
            (self.high, self.unit, self.room_into_high, self.low)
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
    /// What was recorded for one account: an entry of its history. NO
    /// ACTION READS THIS TABLE: an action only writes a new row. (An
    /// entry's number comes from `Sequences`, not from the rows here.)
    /// That is what lets the table move to an indexer later without any
    /// action changing.
    pub struct Receipt {
        pub owner: AccountNumber,
        /// Its number among `owner`'s own: 1, 2, 3 in the order they were
        /// recorded for `owner`, with no gap. Another account's row of
        /// the same favor has that account's own number.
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
    /// The next id of a kind of row: key 1, a tie's (`Line::id`). (A
    /// receipt is numbered per owner: `Sequences`.)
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
    /// A reference a sender has used: the row is that it was used, and
    /// says nothing more. `pay` and `settle` read the sender's row for
    /// the reference they are given (one read each) and refuse where
    /// there is one. A row is never deleted: forgetting one would let its
    /// record be made a second time.
    pub struct Payment {
        pub payer: AccountNumber,
        /// The reference the record was made under: 16 bytes. One row
        /// for each a sender has used; a second use is refused.
        pub nonce: [u8; 16],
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
    #[table(name = "Sequences", index = 7)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    /// The number an account's next receipt gets: one row an account,
    /// made with its first receipt. It is read and written by the action
    /// that writes the receipt, so that numbering an entry reads no
    /// receipt.
    pub struct Sequence {
        #[primary_key]
        pub owner: AccountNumber,
        /// One more than the number of `owner`'s last receipt.
        pub next: u64,
    }
}
