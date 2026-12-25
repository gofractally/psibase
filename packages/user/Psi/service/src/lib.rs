//! `psi`: the account that issues the network's token, as a service.
//!
//! WHAT IT DOES (the design is in `psi_core`'s head, and in the app's
//! write-up "How psi works"):
//!
//! - `bid`: pays psi into the pool of a term at the coming closing. A
//!   pool sells a fixed number of bonds for whatever was paid into it; it
//!   takes at most one psi a bond; nothing paid in is taken back.
//! - A pool nobody paid into sold nothing, and what it had for sale is
//!   for sale in the next pool of its kind: a term's bonds at the next
//!   closing, a day's psi the next day, with that pool's own (`Carry`).
//! - After the closing a payer's share of the bonds is theirs. It stays
//!   on this service's books (the payment's row) until they `claim` it as
//!   tokens of the bond (`bYYMMDD`, issued by this account), or, from the
//!   bond's maturity on, `redeem` it for psi, one for one. Bond tokens
//!   are redeemed with `redeemBonds`.
//! - `bidBtc`: pays btc into the day's pool; after the day `claimDay`
//!   pays the account its share of the psi that day sold.
//! - `payLine`: pays a budget line what is due for the time passed.
//!   Anybody may ask; the line's own address is paid.
//!
//! WHERE THE PSI COMES FROM. Whatever this service pays out it takes
//! from its RESERVES first: its own balance of psi, which is what the bond
//! pools took in. Only what the reserves lack is newly issued.
//!
//! CUSTODY. An account pays from, and is paid into, the row it holds at
//! psi in the token service: `{psi, account, 16, 0}` of the token
//! (`psi_core::HELD`). The account moves tokens in and out of that row
//! itself, with its wallet. This service keeps no balance of anybody.
//!
//! ONE PAGE. Every argument is a number or an address; no action walks a
//! table; every refusal is a short fixed text.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::services::tokens::Address;
    use psibase::AccountNumber;

    /// What the service runs by: set once, by `start` (and `btc` by `setBtc`).
    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        /// The token this account issues and sells: psi.
        pub token: u32,
        /// The token the daily pool takes: btc. 0: none yet.
        pub btc: u32,
        /// The calendar (`psi_core::Calendar`).
        pub anchor: u32,
        pub period: u32,
        pub day: u32,
        /// The bonds each pool sells.
        pub for_sale: u64,
        /// The psi each day's btc pool sells.
        pub btc_rate: u64,
        /// The decimal places of psi, which a bond's token has too.
        pub precision: u8,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The service's totals, in the smallest unit of psi (and of btc for `btc`).
    #[table(name = "TotalsTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Totals {
        /// THE RESERVES: the psi in this account's own balance that the
        /// service has counted (what the pools took in, and what `count`
        /// found paid in beside them), less what it paid out of it.
        pub reserves: u64,
        /// The bonds of every pool that took a payment: sold, whatever
        /// the price comes to.
        pub sold: u64,
        /// The bonds redeemed.
        pub redeemed: u64,
        /// The psi paid to budget lines, and to those who paid btc.
        pub paid_lines: u64,
        pub paid_btc: u64,
        /// Of what was paid out, the part that was newly issued: for the
        /// budget lines, for redemptions, for btc.
        pub minted_lines: u64,
        pub minted_redeem: u64,
        pub minted_btc: u64,
        /// The btc the day pools took in.
        pub btc: u64,
    }
    impl Totals {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The pool of one term at one closing: `bonds` are sold for `paid`.
    /// It is there from its first payment and stays: it is the record of
    /// what that closing's price was.
    #[table(name = "PoolTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Pool {
        pub closing: u32,
        pub term: u8,
        pub paid: u64,
        pub bonds: u64,
    }
    impl Pool {
        #[primary_key]
        fn pk(&self) -> (u32, u8) {
            (self.closing, self.term)
        }
    }

    /// What an account paid into a pool. It is the account's bonds until
    /// they are taken as tokens (`claim`) or redeemed (`redeem`); then it
    /// is removed.
    #[table(name = "BidTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Bid {
        pub account: AccountNumber,
        pub closing: u32,
        pub term: u8,
        pub paid: u64,
    }
    impl Bid {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32, u8) {
            (self.account, self.closing, self.term)
        }
    }

    /// A day's btc pool: `psi` is sold for `btc`. There from its first
    /// payment, and it stays.
    #[table(name = "DayTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Day {
        #[primary_key]
        pub day: u32,
        pub btc: u64,
        pub psi: u64,
    }

    /// What an account paid into a day's pool, until it takes its psi (`claimDay`).
    #[table(name = "BtcBidTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct BtcBid {
        pub account: AccountNumber,
        pub day: u32,
        pub paid: u64,
    }
    impl BtcBid {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.day)
        }
    }

    /// A budget line: `to` is paid `rate` a day. `since`, `carried` and
    /// `paid_since` say what is due: what was due and not paid when the
    /// line was last set (`carried`), and the rate for the time from
    /// `since`, less what was paid of the two (`paid_since`). `paid` and
    /// `minted` are all the line was ever paid, and the part of that
    /// newly issued.
    #[table(name = "LineTable", index = 6)]
    #[derive(
        Debug,
        Clone,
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
        pub id: u8,
        pub to: Address,
        pub rate: u64,
        pub since: u32,
        pub paid_since: u64,
        pub paid: u64,
        pub minted: u64,
        /// Last and optional: added after the table was first installed
        /// (the chain takes a new field of a table no other way). None: 0.
        pub carried: Option<u64>,
    }

    /// The token of the bond that matures at a closing: made when the
    /// first account takes such bonds as tokens.
    #[table(name = "BondTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Bond {
        #[primary_key]
        pub maturity: u32,
        pub token: u32,
    }

    /// WHAT FALLS DUE AT A CLOSING: the bonds that mature then, of every
    /// pool that took a payment (`sold`), and how many of them were
    /// redeemed. It is there from the first such pool's first payment,
    /// and stays. (Bonds sold before the service kept this table are not
    /// in it: a row then counts what was sold since.)
    #[table(name = "MaturingTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Maturing {
        #[primary_key]
        pub maturity: u32,
        pub sold: u64,
        pub redeemed: u64,
    }

    /// WHAT ROLLED OVER, by kind of pool: `since` is the first closing
    /// whose pool of `term` has not sold (for term 0, the day's btc pool:
    /// the first such day). The pool at a closing not before it sells
    /// what that many pools sell, itself included (`psi_core::rolled`).
    /// Written when the service starts (`setBtc` for the day's), and at a
    /// pool's first payment, which sells all of it. (No row: the service
    /// was started before it kept this table, and nothing is carried
    /// until that kind of pool next takes a payment.)
    #[table(name = "CarryTable", index = 9)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Carry {
        #[primary_key]
        pub term: u8,
        pub since: u32,
    }
}

/// The most a budget line is paid a day: with it, what is due over any
/// time 32 bits of seconds hold stays within 64 bits.
pub const MAX_RATE: u64 = 1 << 48;

/// Every refusal, in the service's words.
pub mod refusal {
    pub const NOT_STARTED: &str = "psi has not been started";
    pub const STARTED: &str = "psi has been started";
    pub const ONLY_PSI: &str = "only psi itself may do this";
    pub const NOT_ISSUER: &str = "psi is not that token's issuer";
    pub const BAD_CALENDAR: &str = "not a calendar";
    pub const BAD_AMOUNT: &str = "amount must be more than zero";
    pub const NO_TOKEN: &str = "no such token";
    pub const BTC_SET: &str = "btc has been set";
    pub const NO_BTC: &str = "there is no btc pool yet";
    pub const NO_TERM: &str = "no such term";
    pub const NO_ROOM: &str = "the pool has no room for that";
    pub const NOTHING_THERE: &str = "nothing of yours is there";
    pub const STILL_OPEN: &str = "that pool is still open";
    pub const NOT_MATURE: &str = "that bond has not matured";
    pub const NO_BOND: &str = "no such bond";
    pub const TOO_MANY_BONDS: &str = "at most 16 bonds at once";
    pub const NO_LINE: &str = "no such line";
    pub const BAD_LINE: &str = "not a budget line";
    pub const NOTHING_DUE: &str = "nothing is due";
    pub const TOO_LARGE: &str = "amount too large";
}

#[psibase::service(name = "psi", tables = "tables", ui_events = "psi_core::ui::PsiUi")]
pub mod service {
    use crate::refusal::*;
    use crate::tables::*;
    use psi_core::ui::PsiUi;
    use psi_core::{
        bond_description, bond_name, bond_rim, coins, due, is_term, rolled, share, words, Calendar,
        DAY_POOL, HELD, HELD_TERMS, MAX_LINES, MIN_PERIOD, TERMS,
    };
    use psibase::services::ipfs::Wrapper as Files;
    use psibase::services::r_ipfs::Wrapper as FilesQuery;
    use psibase::services::token_types::{Precision, Quantity, TokenName};
    use psibase::services::tokens::{
        Address, Kind, Proxies, Terms, TokenSettings, TransferFlags, Wrapper as Tokens,
        RECEIVE_LANDS, STATE_ACCEPT,
    };
    use psibase::*;

    fn require(ok: bool, why: &str) {
        if !ok {
            abort_message(why);
        }
    }

    fn some<T>(value: Option<T>, why: &str) -> T {
        match value {
            Some(value) => value,
            None => abort_message(why),
        }
    }

    /// The time of the block being made, in seconds since 1970.
    fn now() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status = kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap();
        status.current.time.ticks()
    }

    fn config() -> Config {
        some(ConfigTable::read().get_index_pk().get(&()), NOT_STARTED)
    }

    fn calendar(c: &Config) -> Calendar {
        Calendar {
            anchor: c.anchor,
            period: c.period,
            day: c.day,
        }
    }

    fn totals() -> Totals {
        TotalsTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
    }

    /// `sold` more bonds mature at `maturity`, and `redeemed` more of
    /// those that do were paid: stored and said to everybody.
    fn add_maturing(maturity: u32, sold: u64, redeemed: u64) {
        let table = MaturingTable::new();
        let mut row = table.get_index_pk().get(&maturity).unwrap_or(Maturing {
            maturity,
            sold: 0,
            redeemed: 0,
        });
        row.sold = plus(row.sold, sold);
        row.redeemed = plus(row.redeemed, redeemed);
        table.put(&row).unwrap();
        PsiUi::Maturing {
            maturity,
            sold: row.sold,
            redeemed: row.redeemed,
        }
        .emit_public();
    }

    /// What the pool of `term` at `at` (a closing; for [`DAY_POOL`] a
    /// day) has for sale where it has taken no payment yet: `each`, and
    /// what rolled over into it from the pools before that sold nothing.
    fn for_sale(term: u8, at: u32, each: u64) -> u64 {
        let since = CarryTable::read()
            .get_index_pk()
            .get(&term)
            .map_or(at, |row| row.since);
        rolled(each, since, at)
    }

    /// From `since` on the pools of `term` have their amount still for
    /// sale: stored and said to everybody.
    fn put_carry(term: u8, since: u32) {
        CarryTable::new().put(&Carry { term, since }).unwrap();
        PsiUi::Carry { term, since }.emit_public();
    }

    /// The totals, stored and said to everybody.
    fn put_totals(t: &Totals) {
        TotalsTable::new().put(t).unwrap();
        PsiUi::Totals {
            reserves: t.reserves,
            sold: t.sold,
            redeemed: t.redeemed,
            paid_lines: t.paid_lines,
            paid_btc: t.paid_btc,
            minted_lines: t.minted_lines,
            minted_redeem: t.minted_redeem,
            minted_btc: t.minted_btc,
            btc: t.btc,
        }
        .emit_public();
    }

    fn said_config(c: &Config) {
        PsiUi::Config {
            token: c.token,
            btc: c.btc,
            anchor: c.anchor,
            period: c.period,
            day: c.day,
            for_sale: c.for_sale,
            btc_rate: c.btc_rate,
            precision: c.precision,
            // (Not stored here: a token's places never change, and the
            // token service has them. Said only by `start` and `setBtc`.)
            btc_precision: match c.btc {
                0 => 0,
                btc => Tokens::call().getToken(btc).map_or(0, |row| row.precision),
            },
        }
        .emit_public();
    }

    fn said_line(l: &Line) {
        PsiUi::Line {
            id: l.id,
            to: l.to,
            rate: l.rate,
            since: l.since,
            carried: l.carried.unwrap_or(0),
            paid_since: l.paid_since,
            paid: l.paid,
            minted: l.minted,
        }
        .emit_public();
    }

    fn plus(a: u64, b: u64) -> u64 {
        some(a.checked_add(b), TOO_LARGE)
    }

    /// This account's own balance: of psi, the reserves.
    fn own() -> Address {
        Address::own(get_service())
    }

    /// What `account` holds at psi.
    fn held(account: AccountNumber) -> Address {
        Address::held(get_service(), account, HELD)
    }

    /// WHERE PSI PAYS WHAT IS AN ACCOUNT'S (a redeemed bond's psi, a day's
    /// psi for btc): INTO THE ACCOUNT'S OWN BALANCE WHERE THE PAYMENT
    /// LANDS THERE, and otherwise into what the account holds at psi. The
    /// owner, 2026-12-20: "It should redeem directly to your balance,
    /// asking you to accept from this sender as part of the same
    /// transaction ... psi -> user:user or psi -> psi:user".
    ///
    /// Psi is the sender of that payment, so whether it lands is the token
    /// service's rule for a deposit by another account, which is asked
    /// here (`canReceive`): it lands where the account lets psi sent by
    /// others in (`tokens.setState`, accept). Where it would wait (ask,
    /// which is how an account starts, and an account that never accepted
    /// psi) or be refused (reject), it is held at psi, from where only the
    /// account's own transfer takes it: the account's wallet adds that
    /// transfer to the same transaction where its person says yes. SO
    /// NOTHING PSI PAYS EVER WAITS, AND NO REDEMPTION IS REFUSED FOR HOW A
    /// WALLET IS SET. (The reserves' part and the newly issued part of one
    /// payment have the one sender, psi: one answer is for both.)
    fn home(c: &Config, account: AccountNumber) -> Address {
        let lands = Tokens::call().canReceive(c.token, own(), Address::own(account));
        if lands == RECEIVE_LANDS {
            Address::own(account)
        } else {
            held(account)
        }
    }

    /// One movement in the token service, sent by this account.
    fn mv(token: u32, from: Address, to: Address, amount: u64, memo: &str) {
        Tokens::call().transfer(
            token,
            from,
            to,
            Quantity::from(amount),
            Memo::new(memo.to_string()).unwrap(),
            Vec::new(),
            TransferFlags::NONE,
            Terms::NONE,
        );
    }

    /// PAYS `amount` OF PSI TO `to`: out of the reserves as far as they
    /// go, the rest newly issued. Answers what was newly issued.
    fn pay(c: &Config, t: &mut Totals, to: Address, amount: u64, memo: &str) -> u64 {
        let kept = amount.min(t.reserves);
        if kept > 0 {
            mv(c.token, own(), to, kept, memo);
            t.reserves -= kept;
        }
        let minted = amount - kept;
        if minted > 0 {
            mv(
                c.token,
                Address::held(get_service(), get_service(), Kind::UNISSUED),
                to,
                minted,
                memo,
            );
        }
        minted
    }

    /// The token of the bond that matures at `maturity`, made if it is not there.
    fn bond_token(c: &Config, maturity: u32) -> u32 {
        let table = BondTable::new();
        if let Some(bond) = table.get_index_pk().get(&maturity) {
            return bond.token;
        }
        let name = bond_name(calendar(c).time_of(maturity), c.period);
        // As listable as psi is: its issuer can neither take, freeze nor
        // cancel, and it is never routed to this service.
        let token = Tokens::call().createNamed(
            Precision::new(c.precision).unwrap(),
            Quantity::from(u64::MAX),
            TokenSettings::UNRECALLABLE | TokenSettings::UNFREEZABLE | TokenSettings::UNCANCELLABLE,
            Proxies::NONE,
            some(TokenName::from_exact(&name), NO_BOND),
        );
        Tokens::call().setOffer(token, Kind(HELD), Some(Terms(HELD_TERMS)));
        // Its picture, where the bonds' face is in the store (`start`
        // puts it there, and `register` the face of a later version of
        // this code). Where it is not, the bond is made all the same and
        // has none until `register` names it.
        if FilesQuery::call().fileSize(coins::BOND).is_some() {
            Tokens::call().setIcon(token, coins::BOND);
        }
        describe_bond(c, maturity, token);
        table.put(&Bond { maturity, token }).unwrap();
        PsiUi::Bond { maturity, token }.emit_public();
        token
    }

    /// WHAT PSI SAYS OF THE BOND THAT MATURES AT `maturity` IS REGISTERED
    /// WITH THE TOKEN SERVICE (`describe`): what it is worth and from
    /// when, and the date for its coin's rim
    /// (`psi_core::bond_description`, `bond_rim`). It has no display
    /// name: its unique name is its name. The token service leaves a
    /// token that has these words as it is.
    fn describe_bond(c: &Config, maturity: u32, token: u32) {
        let time = calendar(c).time_of(maturity);
        Tokens::call().describe(
            token,
            String::new(),
            bond_description(time, c.period),
            bond_rim(time, c.period),
        );
    }

    /// WHAT THIS CODE HOLDS OF PSI'S TOKENS IS REGISTERED
    /// (gofractally/psibase#2848, #2987). psi's three pictures are in
    /// this account's files (`psi_core::coins`); psi's token has its own
    /// and its description; this account has its mark, the back of the
    /// coin of every token it issues; and the account it keeps for a
    /// person has its name (`psi_core::words`). The files are put where
    /// they are already (the store keeps a chunk it has), and the token
    /// service leaves what it has already as it is.
    fn register_own(c: &Config) {
        for (id, svg) in [
            (coins::PSI, coins::PSI_SVG),
            (coins::BOND, coins::BOND_SVG),
            (coins::MARK, coins::MARK_SVG),
        ] {
            Files::call().put(coins::path(&id), svg.to_vec(), coins::TIER);
        }
        Tokens::call().setIcon(c.token, coins::PSI);
        Tokens::call().describe(c.token, String::new(), words::PSI.into(), String::new());
        Tokens::call().setMark(coins::MARK);
        Tokens::call().nameKind(HELD, words::HELD.into());
    }

    /// The sender's payment into a pool, and that pool.
    fn bid_of(sender: AccountNumber, closing: u32, term: u8) -> (Bid, Pool) {
        let bid = some(
            BidTable::read()
                .get_index_pk()
                .get(&(sender, closing, term)),
            NOTHING_THERE,
        );
        let pool = some(
            PoolTable::read().get_index_pk().get(&(closing, term)),
            NOTHING_THERE,
        );
        (bid, pool)
    }

    /// The sender has nothing in that pool any more.
    fn bid_gone(bid: &Bid) {
        BidTable::new().remove(bid);
        PsiUi::Bid {
            account: bid.account,
            closing: bid.closing,
            term: bid.term,
            paid: 0,
        }
        .emit(&[bid.account]);
    }

    /// STARTS THE SERVICE, once: the token it issues, the calendar, and
    /// what a pool and a day sell. Only this account.
    ///
    /// - `token`: the token of psi; this account must be its issuer.
    /// - `anchor`, `period`: closing `n` is at `anchor + n * period`
    ///   seconds since 1970; `period` at least a minute.
    /// - `day`: the seconds of a day of the btc pool and of a budget
    ///   rate; at least a minute.
    /// - `forSale`: the bonds each pool sells; `btcRate`: the psi each
    ///   day's btc pool sells. In psi's smallest unit; more than 0.
    ///
    /// After: this account takes payments of psi into its balance (what
    /// is paid there is added to the reserves by `count`), and offers the
    /// row an account holds at it. Every term's bonds are for sale from
    /// the coming closing on. Emits `Config`, then `Carry` for each term
    /// (public). What this code holds of psi's tokens is registered
    /// (`register` says what; the token service says `IconSet`,
    /// `Described`, `MarkSet` and `KindNamed`).
    ///
    /// Refused: "psi has been started"; "only psi itself may do this";
    /// "no such token"; "psi is not that token's issuer"; "not a
    /// calendar"; "amount must be more than zero".
    #[action]
    fn start(token: u32, anchor: u32, period: u32, day: u32, forSale: u64, btcRate: u64) {
        require(get_sender() == get_service(), ONLY_PSI);
        let table = ConfigTable::new();
        require(table.get_index_pk().get(&()).is_none(), STARTED);
        let row = some(Tokens::call().getToken(token), NO_TOKEN);
        require(row.issuer == get_service(), NOT_ISSUER);
        require(period >= MIN_PERIOD && day >= MIN_PERIOD, BAD_CALENDAR);
        require(forSale > 0 && btcRate > 0, BAD_AMOUNT);
        Tokens::call().setState(token, STATE_ACCEPT);
        Tokens::call().setOffer(token, Kind(HELD), Some(Terms(HELD_TERMS)));
        let c = Config {
            token,
            btc: 0,
            anchor,
            period,
            day,
            for_sale: forSale,
            btc_rate: btcRate,
            precision: row.precision,
        };
        table.put(&c).unwrap();
        said_config(&c);
        let first = calendar(&c).closing_at(now());
        for term in TERMS {
            put_carry(term, first);
        }
        register_own(&c);
    }

    /// REGISTERS THE PICTURES AND THE WORDS THIS CODE HOLDS
    /// (gofractally/psibase#2848, #2987), FOR WHEN A LATER VERSION OF IT
    /// CHANGES ONE. What psi says of its tokens is constants of this code
    /// and `start` runs once: after an upgrade that changes a picture or
    /// a word, the new file is in nobody's files and the token service
    /// still has what the old code said. This stores psi's coin, the face
    /// of its bonds and psi's mark in this account's files (each under a
    /// name of its own content, `psi_core::coins::path`, so a picture
    /// that was replaced stays for the tokens that still name it) and
    /// registers with the token service: the first as the picture of
    /// psi's token, with psi's description; the mark as this account's,
    /// the back of the coin of every token it issues; the name of the
    /// account it keeps for a person ("Auction account"); and for each
    /// bond named, the bonds' face and the bond's words (what it is
    /// worth and from when, the date on its rim).
    ///
    /// - `bonds`: the closings whose bonds are given the face and the
    ///   words this code holds; at most 16. A bond that is not named
    ///   keeps what it was made with; a bond made from now on has these.
    ///
    /// Anybody: the pictures and the words are this service's own,
    /// constants of its code, and nothing is decided by who asks. Sent
    /// again it changes nothing. Emits nothing of its own: the token
    /// service says `IconSet`, `Described`, `MarkSet` and `KindNamed`
    /// (public) where what it has changed.
    ///
    /// Refused: "psi has not been started"; "at most 16 bonds at once";
    /// "no such bond".
    #[action]
    fn register(bonds: Vec<u32>) {
        let c = config();
        require(bonds.len() <= coins::MAX_AT_ONCE, TOO_MANY_BONDS);
        register_own(&c);
        let table = BondTable::read();
        for maturity in bonds {
            let bond = some(table.get_index_pk().get(&maturity), NO_BOND);
            Tokens::call().setIcon(bond.token, coins::BOND);
            describe_bond(&c, maturity, bond.token);
        }
    }

    /// SAYS WHICH TOKEN IS BTC, once: the daily pool takes it from then
    /// on. Only this account. This account accepts the token and offers
    /// the row an account holds at it. The day's psi is for sale from
    /// today on. Emits `Config`, then `Carry` (public).
    ///
    /// Refused: "psi has not been started"; "only psi itself may do
    /// this"; "btc has been set"; "no such token" (also psi's own).
    #[action]
    fn setBtc(token: u32) {
        require(get_sender() == get_service(), ONLY_PSI);
        let mut c = config();
        require(c.btc == 0, BTC_SET);
        require(
            token != c.token && Tokens::call().getToken(token).is_some(),
            NO_TOKEN,
        );
        Tokens::call().accept(token);
        Tokens::call().setOffer(token, Kind(HELD), Some(Terms(HELD_TERMS)));
        c.btc = token;
        ConfigTable::new().put(&c).unwrap();
        said_config(&c);
        put_carry(DAY_POOL, calendar(&c).day_at(now()));
    }

    /// ADDS TO THE RESERVES what was paid into this account's balance of
    /// psi beside the pools (a gift). Anybody. Emits `Totals` (public)
    /// where the reserves grew.
    #[action]
    fn count() {
        let c = config();
        let mut t = totals();
        let balance = Tokens::call().getBalance(c.token, get_service()).value;
        if balance > t.reserves {
            t.reserves = balance;
            put_totals(&t);
        }
    }

    /// PAYS `amount` OF PSI INTO THE POOL OF `term` AT THE COMING CLOSING,
    /// out of what the sender holds at psi. It is not taken back.
    ///
    /// - `term`: the bond's term in moons: 1, 3, 6, 12, 24, 60 or 120.
    /// - `amount`: in psi's smallest unit; more than 0, and no more than
    ///   the pool has room for (a pool takes one psi a bond at most).
    ///
    /// THE POOL SELLS what one pool sells (`forSale`) and what rolled
    /// over into it: the same again for each closing before it at which
    /// this term's pool took no payment, back to the last that did. Its
    /// first payment fixes that number and sells all of it.
    ///
    /// After: the psi is in the reserves; the pool and the sender's
    /// payment in it are `amount` higher. Emits `Pool` (public), `Bid`
    /// (to the sender), and where it was the pool's first payment
    /// `Carry` and `Maturing` (public: nothing is carried past this
    /// closing, and its bonds are sold from then); `Totals` (public).
    ///
    /// Refused: "psi has not been started"; "no such term"; "amount must
    /// be more than zero"; "the pool has no room for that"; and the token
    /// service's words where the sender does not hold that much at psi
    /// ("insufficient balance").
    #[action]
    fn bid(term: u8, amount: u64) {
        let c = config();
        let sender = get_sender();
        require(is_term(term), NO_TERM);
        require(amount > 0, BAD_AMOUNT);
        let closing = calendar(&c).closing_at(now());
        let pools = PoolTable::new();
        let mut pool = pools
            .get_index_pk()
            .get(&(closing, term))
            .unwrap_or_else(|| Pool {
                closing,
                term,
                paid: 0,
                bonds: for_sale(term, closing, c.for_sale),
            });
        require(amount <= pool.bonds - pool.paid, NO_ROOM);
        let maturity = some(closing.checked_add(term as u32), TOO_LARGE);
        mv(c.token, held(sender), own(), amount, "bond pool");
        let mut t = totals();
        // Its bonds are sold at its first payment, whatever the price comes to.
        let first = pool.paid == 0;
        if first {
            t.sold = plus(t.sold, pool.bonds);
        }
        pool.paid += amount;
        t.reserves = plus(t.reserves, amount);
        let bids = BidTable::new();
        let mut bid = bids
            .get_index_pk()
            .get(&(sender, closing, term))
            .unwrap_or(Bid {
                account: sender,
                closing,
                term,
                paid: 0,
            });
        bid.paid += amount;
        pools.put(&pool).unwrap();
        bids.put(&bid).unwrap();
        PsiUi::Pool {
            closing,
            term,
            paid: pool.paid,
            bonds: pool.bonds,
        }
        .emit_public();
        PsiUi::Bid {
            account: sender,
            closing,
            term,
            paid: bid.paid,
        }
        .emit(&[sender]);
        if first {
            // All that rolled over is sold with it: the next closing's pool has its own alone.
            put_carry(term, some(closing.checked_add(1), TOO_LARGE));
            add_maturing(maturity, pool.bonds, 0);
        }
        put_totals(&t);
    }

    /// TAKES THE SENDER'S BONDS OF A CLOSED POOL AS TOKENS: its share of
    /// the pool's bonds (what it paid, of what the pool took, rounded
    /// down), as tokens of the bond that matures `term` closings later,
    /// into what the sender holds at psi. The bond's token is made here
    /// the first time (`b` and the date it matures).
    ///
    /// Emits `Bond` (public) where the token was made, then `Bid` (to
    /// the sender; nothing is left in the pool).
    ///
    /// Refused: "nothing of yours is there"; "that pool is still open".
    #[action]
    fn claim(closing: u32, term: u8) {
        let c = config();
        let sender = get_sender();
        let (bid, pool) = bid_of(sender, closing, term);
        require(calendar(&c).closed(closing, now()), STILL_OPEN);
        let bonds = share(bid.paid, pool.paid, pool.bonds);
        let token = bond_token(&c, some(closing.checked_add(term as u32), TOO_LARGE));
        if bonds > 0 {
            mv(
                token,
                Address::held(get_service(), get_service(), Kind::UNISSUED),
                held(sender),
                bonds,
                "bonds",
            );
        }
        bid_gone(&bid);
    }

    /// REDEEMS THE SENDER'S BONDS OF A POOL THAT WERE NEVER TAKEN AS
    /// TOKENS, from their maturity on: one psi a bond, INTO THE SENDER'S
    /// OWN BALANCE WHERE ITS WALLET LETS PSI'S PAYMENT LAND, and otherwise
    /// into what it holds at psi (`home`); out of the reserves first, the
    /// rest newly issued.
    ///
    /// Emits `Bid` (to the sender; nothing is left), `Maturing` and
    /// `Totals` (public).
    ///
    /// Refused: "nothing of yours is there"; "that bond has not matured".
    #[action]
    fn redeem(closing: u32, term: u8) {
        let c = config();
        let sender = get_sender();
        let (bid, pool) = bid_of(sender, closing, term);
        let maturity = some(closing.checked_add(term as u32), TOO_LARGE);
        require(now() as u64 >= calendar(&c).time_of(maturity), NOT_MATURE);
        let bonds = share(bid.paid, pool.paid, pool.bonds);
        bid_gone(&bid);
        if bonds > 0 {
            let mut t = totals();
            let minted = pay(&c, &mut t, home(&c, sender), bonds, "bonds redeemed");
            t.redeemed = plus(t.redeemed, bonds);
            t.minted_redeem = plus(t.minted_redeem, minted);
            add_maturing(maturity, 0, bonds);
            put_totals(&t);
        }
    }

    /// REDEEMS `amount` OF THE BOND THAT MATURES AT `maturity`, as
    /// tokens the sender holds at psi, from its maturity on: the tokens
    /// are retired and one psi each is paid INTO THE SENDER'S OWN BALANCE
    /// WHERE ITS WALLET LETS PSI'S PAYMENT LAND, and otherwise into what
    /// it holds at psi (`home`); out of the reserves first, the rest newly
    /// issued.
    ///
    /// Emits `Maturing` and `Totals` (public).
    ///
    /// Refused: "no such bond"; "that bond has not matured"; "amount must
    /// be more than zero"; the token service's words where the sender
    /// does not hold that many at psi.
    #[action]
    fn redeemBonds(maturity: u32, amount: u64) {
        let c = config();
        let sender = get_sender();
        let bond = some(BondTable::read().get_index_pk().get(&maturity), NO_BOND);
        require(now() as u64 >= calendar(&c).time_of(maturity), NOT_MATURE);
        require(amount > 0, BAD_AMOUNT);
        mv(
            bond.token,
            held(sender),
            Address::held(get_service(), get_service(), Kind::RETIRED),
            amount,
            "redeemed",
        );
        let mut t = totals();
        let minted = pay(&c, &mut t, home(&c, sender), amount, "bonds redeemed");
        t.redeemed = plus(t.redeemed, amount);
        t.minted_redeem = plus(t.minted_redeem, minted);
        add_maturing(maturity, 0, amount);
        put_totals(&t);
    }

    /// PAYS `amount` OF BTC INTO TODAY'S POOL, out of what the sender
    /// holds at psi. It is not taken back.
    ///
    /// THE DAY SELLS a day's psi (`btcRate`) and what rolled over into
    /// it: the same again for each day before it on which nobody paid
    /// in, back to the last on which somebody did. Its first payment
    /// fixes that amount.
    ///
    /// Emits `Day` (public), `BtcBid` (to the sender), `Carry` (public)
    /// where it was the day's first payment, `Totals` (public).
    ///
    /// Refused: "there is no btc pool yet"; "amount must be more than
    /// zero"; the token service's words where the sender does not hold
    /// that much at psi.
    #[action]
    fn bidBtc(amount: u64) {
        let c = config();
        let sender = get_sender();
        require(c.btc != 0, NO_BTC);
        require(amount > 0, BAD_AMOUNT);
        let today = calendar(&c).day_at(now());
        let days = DayTable::new();
        let mut day = days.get_index_pk().get(&today).unwrap_or_else(|| Day {
            day: today,
            btc: 0,
            psi: for_sale(DAY_POOL, today, c.btc_rate),
        });
        mv(c.btc, held(sender), own(), amount, "btc pool");
        let first = day.btc == 0;
        day.btc = plus(day.btc, amount);
        let mut t = totals();
        t.btc = plus(t.btc, amount);
        let bids = BtcBidTable::new();
        let mut bid = bids.get_index_pk().get(&(sender, today)).unwrap_or(BtcBid {
            account: sender,
            day: today,
            paid: 0,
        });
        bid.paid += amount;
        days.put(&day).unwrap();
        bids.put(&bid).unwrap();
        PsiUi::Day {
            day: today,
            btc: day.btc,
            psi: day.psi,
        }
        .emit_public();
        PsiUi::BtcBid {
            account: sender,
            day: today,
            paid: bid.paid,
        }
        .emit(&[sender]);
        if first {
            put_carry(DAY_POOL, some(today.checked_add(1), TOO_LARGE));
        }
        put_totals(&t);
    }

    /// PAYS THE SENDER ITS PSI OF A DAY THAT IS OVER: its share of the
    /// psi that day sold (what it paid, of the btc the day took, rounded
    /// down), INTO ITS OWN BALANCE WHERE ITS WALLET LETS PSI'S PAYMENT
    /// LAND, and otherwise into what it holds at psi (`home`; the owner,
    /// 2026-12-20: "Your day's PSI bought with BTC also requires a claim
    /// ... and that should go straight to your psi"); out of the reserves
    /// first, the rest newly issued.
    ///
    /// Emits `BtcBid` (to the sender; nothing is left), `Totals` (public).
    ///
    /// Refused: "nothing of yours is there"; "that pool is still open".
    #[action]
    fn claimDay(day: u32) {
        let c = config();
        let sender = get_sender();
        let bid = some(
            BtcBidTable::read().get_index_pk().get(&(sender, day)),
            NOTHING_THERE,
        );
        let pool = some(DayTable::read().get_index_pk().get(&day), NOTHING_THERE);
        require(calendar(&c).day_over(day, now()), STILL_OPEN);
        let psi = share(bid.paid, pool.btc, pool.psi);
        BtcBidTable::new().remove(&bid);
        PsiUi::BtcBid {
            account: sender,
            day,
            paid: 0,
        }
        .emit(&[sender]);
        if psi > 0 {
            let mut t = totals();
            let minted = pay(&c, &mut t, home(&c, sender), psi, "psi for btc");
            t.paid_btc = plus(t.paid_btc, psi);
            t.minted_btc = plus(t.minted_btc, minted);
            put_totals(&t);
        }
    }

    /// What is due to a line now and not paid: what it carried when it
    /// was set and its rate for the time since, less what was paid of
    /// the two.
    fn due_now(c: &Config, line: &Line, now: u32) -> u64 {
        due(line.rate, now.saturating_sub(line.since), c.day)
            .saturating_add(line.carried.unwrap_or(0))
            .saturating_sub(line.paid_since)
    }

    fn pay_due(c: &Config, line: &mut Line, amount: u64) {
        let mut t = totals();
        let minted = pay(c, &mut t, line.to, amount, "budget");
        line.paid_since += amount;
        line.paid = plus(line.paid, amount);
        line.minted = plus(line.minted, minted);
        t.paid_lines = plus(t.paid_lines, amount);
        t.minted_lines = plus(t.minted_lines, minted);
        put_totals(&t);
    }

    /// SETS A BUDGET LINE: from now on `to` is due `rate` of psi a day.
    /// Only this account. Nothing is paid here: what a line that was
    /// there is due at its old rate and was not paid stays due, and is
    /// paid with the rest to the line's address as it is when `payLine`
    /// is asked. (So a line whose address cannot be paid, an account
    /// that rejects psi or does not exist, can still be set to another.)
    /// `rate` 0 ends a line; what it is still due stays due.
    ///
    /// - `id`: the line's number, 0 to 15.
    /// - `to`: the address paid: an account's own balance, or a row an
    ///   account holds somewhere.
    /// - `rate`: psi a day, in its smallest unit; at most 2^48.
    ///
    /// Emits `Line` (public).
    ///
    /// Refused: "psi has not been started"; "only psi itself may do
    /// this"; "not a budget line".
    #[action]
    fn setLine(id: u8, to: Address, rate: u64) {
        require(get_sender() == get_service(), ONLY_PSI);
        let c = config();
        require(id < MAX_LINES && rate <= crate::MAX_RATE, BAD_LINE);
        let now = now();
        let table = LineTable::new();
        let mut line = table.get_index_pk().get(&id).unwrap_or(Line {
            id,
            to,
            rate,
            since: now,
            paid_since: 0,
            paid: 0,
            minted: 0,
            carried: None,
        });
        line.carried = Some(due_now(&c, &line, now));
        line.to = to;
        line.rate = rate;
        line.since = now;
        line.paid_since = 0;
        table.put(&line).unwrap();
        said_line(&line);
    }

    /// PAYS A BUDGET LINE WHAT IT IS DUE for the time that has passed,
    /// to the line's address; out of the reserves first, the rest newly
    /// issued. Anybody may ask: whoever wants the line paid.
    ///
    /// Emits `Totals` (public), then `Line` (public).
    ///
    /// Refused: "no such line"; "nothing is due".
    #[action]
    fn payLine(id: u8) {
        let c = config();
        let table = LineTable::new();
        let mut line = some(table.get_index_pk().get(&id), NO_LINE);
        let owed = due_now(&c, &line, now());
        require(owed > 0, NOTHING_DUE);
        pay_due(&c, &mut line, owed);
        table.put(&line).unwrap();
        said_line(&line);
    }
}

#[cfg(test)]
mod tests;
