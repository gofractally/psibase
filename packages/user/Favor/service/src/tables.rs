#[psibase::service_tables]
pub mod tables {
    use favor_core::Unit;
    use psibase::AccountNumber;

    #[table(name = "Lines", index = 0)]
    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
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
        /// What each side EXTENDS the other: its offer of good will.
        pub low_limit: u64,
        pub high_limit: u64,
        /// What each side ACCEPTS of what the other extends it. THE
        /// SMALLER OF AN OFFER AND ITS ACCEPTANCE IS WHAT IS IN EFFECT
        /// ([`crate::in_effect`]): `low` can come to stand at
        /// `min(high_limit, low_accept)` with `high`, and `high` at
        /// `min(low_limit, high_accept)` with `low`. A side its own
        /// account has not set accepts nothing, so an offer nobody
        /// answered is no way for anybody, whatever its size.
        pub low_accept: u64,
        pub high_accept: u64,
        /// Positive: in `low`'s favor (`low` has shown `high` that much);
        /// negative: in `high`'s.
        pub balance: i64,
        pub low_fee: u32,
        pub high_fee: u32,
        /// Whether each side passes favors between others on toward the
        /// other. A side its own account has not set is `false` (with a
        /// limit and a fee of 0): whoever made the tie set only its own.
        pub low_forward: bool,
        pub high_forward: bool,
        /// WHERE THE TIE IS LISTED for each of its two accounts: one of
        /// [`crate::class`]'s numbers. An account's own ties are its
        /// people. What another account offered it, and it has not
        /// answered, is among its offers and nowhere else; what it put
        /// aside is in a list of its own. Neither account is told the
        /// other's.
        pub low_class: u8,
        pub high_class: u8,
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
        /// Changes to a limit, an acceptance, a fee or forwarding
        /// invalidate outstanding quotes.
        pub revision: u64,
    }
    impl Line {
        /// The ties of two accounts, in every unit: one short range.
        #[secondary_key(1)]
        fn by_pair(&self) -> (AccountNumber, AccountNumber, Unit) {
            (self.low, self.high, self.unit)
        }
        /// `low`'s ties of each class, in the order of the unit's code
        /// and then of the other account's number: every list an account
        /// is shown (its people, its offers, what it put aside) is one
        /// range, and none is made by leaving rows out of another.
        #[secondary_key(2)]
        fn by_low(&self) -> (AccountNumber, u8, Unit, AccountNumber) {
            (self.low, self.low_class, self.unit, self.high)
        }
        /// The same for `high`.
        #[secondary_key(3)]
        fn by_high(&self) -> (AccountNumber, u8, Unit, AccountNumber) {
            (self.high, self.high_class, self.unit, self.low)
        }
        /// THE TIES INTO `low` BY THEIR ROOM: what the search for a way
        /// reads, and all it reads of an account's ties. The third member
        /// is the room for a favor passed on from `high` into `low`
        /// (`room_into_low`: 0 where `high` passes nothing on, and 0 for
        /// an offer `high` has not accepted: the room is of what is IN
        /// EFFECT, and the search never reads an offer). So the
        /// ties with room for at least an amount are one range, read from
        /// its far end the roomiest first, and a tie below the amount is
        /// not in it.
        ///
        /// `put` writes an entry again only when its key changed: when a
        /// favor moved over the tie, or a side of it was set.
        #[secondary_key(4)]
        fn into_low(&self) -> (AccountNumber, Unit, u64, AccountNumber) {
            (self.low, self.unit, self.room_into_low, self.high)
        }
        /// The same for the ties into `high`: passed on from `low`.
        #[secondary_key(5)]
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
    #[table(name = "Asides", index = 8)]
    #[derive(
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    /// WHAT AN ACCOUNT PUT ASIDE AND HAS NOT TAKEN UP AGAIN: `owner` put
    /// aside what `peer` extends it in `unit` (`set_aside`). The tie's own
    /// row says so too (`class::ASIDE`), but a tie's row is kept only
    /// while something is on it. This row outlasts it, so that good will
    /// that was put aside STAYS ASIDE where the one who extends it ends it
    /// and extends it again: the tie's new row is made put aside.
    ///
    /// Written by `owner`'s `set_aside` and removed by `owner`'s
    /// `set_line` for the tie, and by nothing else: an account has as
    /// many of these as it put aside itself and has not taken up. Read
    /// only where a tie's row is made. No query answers it.
    pub struct Aside {
        pub owner: AccountNumber,
        pub peer: AccountNumber,
        pub unit: Unit,
    }
    impl Aside {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber, Unit) {
            (self.owner, self.peer, self.unit)
        }
    }
}
