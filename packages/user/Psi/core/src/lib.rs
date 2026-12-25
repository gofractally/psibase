//! What the `psi` service, its query service and its client plugin all
//! say: the calendar of the auctions, the limits, the arithmetic of a
//! pool's shares, and the service's UI events. Declarations and plain
//! arithmetic only: no chain access, nothing formatted.
//!
//! THE DESIGN IN SHORT (the owner's decisions of 2026-12-18; the write-up
//! is the app's "How psi works").
//!
//! - BOND POOLS. At each full moon seven pools close, one for each term
//!   ([`TERMS`], in moons). A pool sells a fixed number of bonds for
//!   whatever psi was paid into it: everyone pays the same price, the
//!   pool's psi divided by its bonds. A pool takes no more than one psi a
//!   bond, and what is paid in is never taken back. A bond is redeemed for
//!   one psi from its maturity on: the closing that many moons later.
//! - THE DAILY BTC POOL. Each day a fixed amount of psi is sold for the
//!   btc paid into that day's pool, divided as the btc was.
//! - WHAT NOBODY BOUGHT ROLLS OVER (the owner, 2026-12-19: "if there are
//!   no bids, the amount for sale rolls over into the next pool period").
//!   A pool that took no payment sold nothing: what it had for sale is
//!   for sale in the next pool of its kind (the same term at the next
//!   closing; the next day's btc pool), with that pool's own, and so on
//!   until a pool takes a payment ([`rolled`]).
//! - THE BUDGET. Lines, each an address and a rate a day, paid for the
//!   time that has passed whenever anybody asks.
//! - Whatever psi the service pays out (a redemption, a day's psi, a
//!   budget line) comes out of its reserves first (the psi the bond pools
//!   took in) and is newly issued only for what the reserves lack.

/// One psi in the units amounts are counted in (4 decimal places).
pub const UNIT: u64 = 10_000;

/// The length of a lunar month in seconds (29.530589 days), and the full
/// moon the closings are counted from: 2026-12-24 01:28 UTC. Closing `n`
/// is at `ANCHOR + n * PERIOD`. (A chain may be started with another
/// calendar: a test chain that cannot wait a month. See `Calendar`.)
pub const PERIOD: u32 = 2_551_443;
pub const ANCHOR: u32 = 1_798_075_680;
/// A day of the btc pool and of a budget rate, in seconds. Day `n` is
/// the seconds `n * DAY` up to `(n + 1) * DAY`: the UTC day.
pub const DAY: u32 = 86_400;

/// The terms sold at each closing, in moons.
pub const TERMS: [u8; 7] = [1, 3, 6, 12, 24, 60, 120];

/// The bonds each pool sells, where the chain was started with no other number.
pub const FOR_SALE: u64 = 1_000_000 * UNIT;
/// The psi sold for btc each day, where the chain was started with no other number.
pub const BTC_RATE: u64 = 70_000 * UNIT;

/// THE KIND OF THE ROW AN ACCOUNT HOLDS AT PSI in the token service:
/// `{psi, account, HELD, 0}` of a token. What an account pays in is taken
/// from it, and what psi pays an account is put there; the account moves
/// tokens in and out of it itself (its trustee and its beneficiary may
/// both withdraw).
pub const HELD: u8 = 16;
/// The terms such a row has: the trustee and the beneficiary may withdraw.
pub const HELD_TERMS: u8 = 3;

/// The most budget lines.
pub const MAX_LINES: u8 = 16;

/// The number the day's btc pool has where a pool is named by its term
/// (what rolled over is kept by term): no term is 0 moons.
pub const DAY_POOL: u8 = 0;
/// The shortest calendar a chain is started with: a closing a minute.
pub const MIN_PERIOD: u32 = 60;

/// Whether `term` is one of the terms sold.
pub const fn is_term(term: u8) -> bool {
    let mut i = 0;
    while i < TERMS.len() {
        if TERMS[i] == term {
            return true;
        }
        i += 1;
    }
    false
}

/// When the pools close and when a day ends: three numbers a chain is
/// started with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calendar {
    /// The time of closing 0, in seconds since 1970.
    pub anchor: u32,
    /// The seconds from one closing to the next.
    pub period: u32,
    /// The seconds of a day.
    pub day: u32,
}

impl Calendar {
    /// The network's own: a closing at each full moon, UTC days.
    pub const LUNAR: Calendar = Calendar {
        anchor: ANCHOR,
        period: PERIOD,
        day: DAY,
    };

    /// The closing that a payment made at `now` is for: the first that is
    /// not before `now`. A payment at the very second of a closing is for
    /// that closing.
    pub const fn closing_at(&self, now: u32) -> u32 {
        if now <= self.anchor {
            return 0;
        }
        let past = (now - self.anchor) as u64;
        past.div_ceil(self.period as u64) as u32
    }

    /// When closing `index` is, in seconds since 1970 (64 bits: a closing
    /// far ahead is past what 32 bits hold).
    pub const fn time_of(&self, index: u32) -> u64 {
        self.anchor as u64 + index as u64 * self.period as u64
    }

    /// Whether closing `index` is over at `now`: no payment at `now` is for it.
    pub const fn closed(&self, index: u32, now: u32) -> bool {
        (now as u64) > self.time_of(index)
    }

    /// The day `now` is in.
    pub const fn day_at(&self, now: u32) -> u32 {
        now / self.day
    }

    /// Whether `day` is over at `now`.
    pub const fn day_over(&self, day: u32, now: u32) -> bool {
        self.day_at(now) > day
    }
}

/// `part * of / whole`, rounded down: a payer's share of what a pool
/// sells. 0 where the pool took nothing in.
pub const fn share(part: u64, whole: u64, of: u64) -> u64 {
    if whole == 0 {
        return 0;
    }
    (part as u128 * of as u128 / whole as u128) as u64
}

/// WHAT A POOL HAS FOR SALE WITH WHAT ROLLED OVER INTO IT: `each` (what
/// one pool of its kind sells) for every pool from `since` to `at`, both
/// included. `since` is the first pool of that kind whose amount is not
/// sold yet: the one after the last that took a payment. A pool before
/// `since` has its own alone. It does not pass what 64 bits hold.
pub const fn rolled(each: u64, since: u32, at: u32) -> u64 {
    let pools = if at < since {
        1
    } else {
        (at - since) as u64 + 1
    };
    each.saturating_mul(pools)
}

/// What a line of `rate` a day is due for `elapsed` seconds, rounded down.
/// It does not pass what 64 bits hold.
pub const fn due(rate: u64, elapsed: u32, day: u32) -> u64 {
    let all = rate as u128 * elapsed as u128 / day as u128;
    if all > u64::MAX as u128 {
        u64::MAX
    } else {
        all as u64
    }
}

/// The year, month and day of a time (the proleptic Gregorian calendar, UTC).
pub const fn date_of(time: u64) -> (u32, u32, u32) {
    // (Days since 1970 to a civil date: the usual arithmetic on eras of 400 years.)
    let z = time / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year as u32, month as u32, day as u32)
}

/// THE NAME OF THE BOND THAT MATURES AT `time`, as its issuer names the
/// token: `b` and the date, `b271213` for 13 December 2027. Where the
/// calendar's closings are less than a day apart (a test chain) the hour
/// and minute follow, `b2612191530`, so that two closings of one day
/// are two names. A letter and digits, at most 11 bytes, and no hyphen:
/// a token name is a 64-bit code, and with a hyphen some of these did
/// not fit one (every date and every minute of this form does).
pub fn bond_name(time: u64, period: u32) -> String {
    let (year, month, day) = date_of(time);
    let mut name = String::with_capacity(11);
    name.push('b');
    let mut two = |n: u32| {
        name.push((b'0' + (n / 10 % 10) as u8) as char);
        name.push((b'0' + (n % 10) as u8) as char);
    };
    two(year % 100);
    two(month);
    two(day);
    if period < DAY {
        let of_day = (time % 86_400) as u32;
        let mut two = |n: u32| {
            name.push((b'0' + (n / 10 % 10) as u8) as char);
            name.push((b'0' + (n % 10) as u8) as char);
        };
        two(of_day / 3_600);
        two(of_day % 3_600 / 60);
    }
    name
}

/// WHEN THE BOND NAMED `name` MATURES, as its name says it
/// ([`bond_name`]): `2027-12-13` for `b271213`, and with the hour and
/// minute where the name has them, `2026-12-19 15:30` for `b2612191530`.
/// None: not the name of a bond. (Words for a person: the terms page of
/// the bond. Nothing is decided from it.)
pub fn bond_date(name: &str) -> Option<String> {
    let digits = name.strip_prefix('b')?;
    if !(digits.len() == 6 || digits.len() == 10) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let two = |at: usize| digits[at..at + 2].parse::<u32>().ok();
    let (year, month, day) = (two(0)?, two(2)?, two(4)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut date = format!("20{year:02}-{month:02}-{day:02}");
    if digits.len() == 10 {
        let (hour, minute) = (two(6)?, two(8)?);
        if hour > 23 || minute > 59 {
            return None;
        }
        date.push_str(&format!(" {hour:02}:{minute:02}"));
    }
    Some(date)
}

/// The months, as a bond's words say them.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn push_two(out: &mut String, n: u32) {
    out.push((b'0' + (n / 10 % 10) as u8) as char);
    out.push((b'0' + (n % 10) as u8) as char);
}

/// A day of the month and the month, `13 Dec`.
fn push_day(out: &mut String, day: u32, month: u32) {
    if day >= 10 {
        out.push((b'0' + (day / 10 % 10) as u8) as char);
    }
    out.push((b'0' + (day % 10) as u8) as char);
    out.push(' ');
    out.push_str(MONTHS[month as usize - 1]);
}

/// The hour and minute of a time, `15:30`.
fn push_minute(out: &mut String, time: u64) {
    let of_day = (time % 86_400) as u32;
    push_two(out, of_day / 3_600);
    out.push(':');
    push_two(out, of_day % 3_600 / 60);
}

/// THE WORDS ON THE RIM OF THE COIN OF THE BOND THAT MATURES AT `time`,
/// as psi registers them with the token service (`describe`): the date,
/// `13 DEC 2027`. Where the calendar's closings are less than a day
/// apart (a test chain) the year is its last two digits and the hour and
/// minute follow, `19 DEC 26 15:30`, so that two bonds of one day are
/// two rims. At most 15 bytes: a rim holds 16.
pub fn bond_rim(time: u64, period: u32) -> String {
    let (year, month, day) = date_of(time);
    let mut rim = String::with_capacity(16);
    push_day(&mut rim, day, month);
    rim.make_ascii_uppercase();
    rim.push(' ');
    if period < DAY {
        push_two(&mut rim, year);
        rim.push(' ');
        push_minute(&mut rim, time);
    } else {
        push_two(&mut rim, year / 100);
        push_two(&mut rim, year);
    }
    rim
}

/// WHAT PSI SAYS OF THE BOND THAT MATURES AT `time`, as it registers it
/// with the token service (`describe`): `1 psi on or after 13 Dec 2027`,
/// and on a calendar of less than a day, `1 psi on or after 19 Dec 2026,
/// 15:30 UTC`. At most 40 characters: a description holds 60.
pub fn bond_description(time: u64, period: u32) -> String {
    let (year, month, day) = date_of(time);
    let mut said = String::with_capacity(40);
    said.push_str("1 psi on or after ");
    push_day(&mut said, day, month);
    said.push(' ');
    push_two(&mut said, year / 100);
    push_two(&mut said, year);
    if period < DAY {
        said.push_str(", ");
        push_minute(&mut said, time);
        said.push_str(" UTC");
    }
    said
}

/// WHAT PSI SAYS OF ITS TOKENS AND OF THE ACCOUNT IT KEEPS FOR A PERSON,
/// registered with the token service (gofractally/psibase#2987) for a
/// wallet to show (#2848). Constants of this code, as the pictures are
/// ([`coins`]). A bond's date is said by [`bond_rim`] and
/// [`bond_description`].
pub mod words {
    /// Of psi's token. Neither it nor a bond has a display name: the
    /// unique name (`psi`, `psi.b271213`) is the name.
    pub const PSI: &str = "The network's token";
    /// What psi calls the account it keeps for a person (the kind
    /// [`HELD`](super::HELD)).
    pub const HELD: &str = "Auction account";
}

/// THE SERVICE'S UI EVENTS. Every one carries NEW VALUES, whole: a reader
/// that holds the row replaces it, a reader that does not drops the
/// event, and applying one twice changes nothing. All amounts are in the
/// smallest unit of their token.
pub mod ui {
    use psibase::services::tokens::Address;
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum PsiUi {
        /// THE SERVICE WAS STARTED, or told which token is btc: what it
        /// runs by, whole. Public. `btc` 0: no btc pool yet.
        #[bit(0)]
        Config {
            token: u32,
            btc: u32,
            anchor: u32,
            period: u32,
            day: u32,
            for_sale: u64,
            btc_rate: u64,
            /// The decimal places of psi and of every bond.
            precision: u8,
            /// The decimal places of btc, as its token has them (they
            /// never change); 0 while `btc` is 0.
            btc_precision: u8,
        },
        /// THE SERVICE'S TOTALS, whole, after an action changed any of
        /// them. Public. The members are those of the query's `Totals`.
        #[bit(1)]
        Totals {
            reserves: u64,
            sold: u64,
            redeemed: u64,
            paid_lines: u64,
            paid_btc: u64,
            minted_lines: u64,
            minted_redeem: u64,
            minted_btc: u64,
            btc: u64,
        },
        /// A POOL OF A CLOSING now holds `paid` psi for its `bonds`
        /// bonds. Public: a pool's total is what sets its price.
        #[bit(2)]
        Pool {
            closing: u32,
            term: u8,
            paid: u64,
            bonds: u64,
        },
        /// WHAT `account` HAS PAID INTO A POOL is now `paid`; 0: it has
        /// nothing there any more (its bonds were taken as tokens, or
        /// redeemed). To that account only.
        #[bit(3)]
        Bid {
            account: AccountNumber,
            closing: u32,
            term: u8,
            paid: u64,
        },
        /// A DAY'S BTC POOL now holds `btc` for its `psi`. Public.
        #[bit(4)]
        Day { day: u32, btc: u64, psi: u64 },
        /// WHAT `account` HAS PAID INTO A DAY'S POOL is now `paid`; 0: it
        /// has nothing there any more (it took its psi). To that account
        /// only.
        #[bit(5)]
        BtcBid {
            account: AccountNumber,
            day: u32,
            paid: u64,
        },
        /// A BUDGET LINE, whole, after it was set or paid. Public. `rate`
        /// 0: the line is ended (it stays, with what it was paid and
        /// what it is still due). `carried`: what it was due and not
        /// paid when it was last set.
        #[bit(6)]
        Line {
            id: u8,
            to: Address,
            rate: u64,
            since: u32,
            paid_since: u64,
            paid: u64,
            minted: u64,
            carried: u64,
        },
        /// THE BOND THAT MATURES AT A CLOSING HAS ITS TOKEN. Public.
        #[bit(7)]
        Bond { maturity: u32, token: u32 },
        /// THE BONDS THAT MATURE AT A CLOSING are now `sold`, of every
        /// pool that took a payment and matures then, and `redeemed` of
        /// them were paid. Public: what falls due, and when.
        #[bit(8)]
        Maturing {
            maturity: u32,
            sold: u64,
            redeemed: u64,
        },
        /// FROM WHICH POOL ON A KIND OF POOL HAS ITS AMOUNT STILL FOR
        /// SALE: `since` is the first closing (for [`DAY_POOL`](crate::DAY_POOL):
        /// the first day) whose pool of `term` has not sold, so the pool
        /// at a closing `c` not before it sells what `c - since + 1`
        /// pools sell (`rolled`). Said when the service starts, and at a
        /// pool's first payment (`since` is then the one after it).
        /// Public: it is what the open pools have for sale.
        #[bit(9)]
        Carry { term: u8, since: u32 },
    }
}

/// THE PICTURES OF PSI'S TOKENS (gofractally/psibase#2848): two small SVG
/// drawings, kept with this code (`../coins`). A token's picture is DATA:
/// a file of the content store that its issuer registers with the token
/// service by the file's content id (`setIcon`), and that the wallet
/// reads, checks and shows; no code of psi's draws a coin in anybody's
/// browser. The service stores the two files in its own account's files
/// and registers them: at its `start`, at a bond's making, and by its
/// action `register` when a later version of this code changes a picture.
///
/// - psi: the full moon in psi's night, with Psi cut into it.
/// - a bond: a smaller moon under seven stars at dusk, the same for every
///   bond. A ring is left free on it: the date a bond matures is words
///   the wallet writes there, when the token service has them.
///
/// The ids are the files' own (`tests::the_pictures_are_the_files_named`),
/// and the files are held to the wallet's allow list for a drawing
/// (`tests::the_pictures_are_drawings_the_wallet_allows`): a drawing
/// outside it would be registered and shown nowhere.
pub mod coins {
    /// psi's coin, and the content id the store gives it.
    pub const PSI_SVG: &[u8] = include_bytes!("../../coins/psi.svg");
    pub const PSI: [u8; 36] = [
        0x01, 0x55, 0x12, 0x20, 0x82, 0x8d, 0xd4, 0x20, 0xe9, 0xfd, 0x1a, 0x71, 0x18, 0xc8, 0xbe,
        0x66, 0xb7, 0xc1, 0x3d, 0xc4, 0xf0, 0x0f, 0x72, 0x35, 0xac, 0xad, 0xe2, 0xc6, 0x9c, 0x63,
        0x9c, 0x4d, 0x17, 0x1b, 0x84, 0xc3,
    ];
    /// The face of every bond, and its content id.
    pub const BOND_SVG: &[u8] = include_bytes!("../../coins/bond.svg");
    pub const BOND: [u8; 36] = [
        0x01, 0x55, 0x12, 0x20, 0x66, 0x10, 0xd8, 0x8e, 0x53, 0x76, 0xe5, 0xdf, 0x01, 0xd2, 0x4a,
        0xe9, 0xa4, 0x44, 0x3a, 0x17, 0x3e, 0x8d, 0x01, 0x05, 0x38, 0xfe, 0xe3, 0xe1, 0x7f, 0xc2,
        0xf9, 0x0e, 0x9e, 0x30, 0xc5, 0x20,
    ];
    /// psi's mark, the back of the coin of every token it issues, and
    /// its content id.
    pub const MARK_SVG: &[u8] = include_bytes!("../../coins/mark.svg");
    pub const MARK: [u8; 36] = [
        0x01, 0x55, 0x12, 0x20, 0xc0, 0xbb, 0x6d, 0x8b, 0x90, 0x41, 0xc1, 0x5f, 0x08, 0x89, 0x2b,
        0x13, 0x22, 0xbb, 0x4c, 0xbd, 0xc5, 0xc6, 0x61, 0x9a, 0x5d, 0x71, 0x3e, 0xfb, 0x2a, 0xda,
        0xf9, 0xee, 0xa7, 0x6b, 0xda, 0x8e,
    ];
    /// Where a picture is in the account `psi`'s files: at the top,
    /// beside the folder `site` (which an install replaces whole), under
    /// a name of its own content: `/coin-` and the first eight hex digits
    /// of its digest. So a picture a later version of this code replaces
    /// stays in the store, under its own name, for the tokens that still
    /// name it: a bond keeps the face it was made with.
    pub fn path(id: &[u8; 36]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::from("/coin-");
        for byte in &id[4..8] {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
        out.push_str(".svg");
        out
    }
    /// Where their bytes are kept: the tier every node has and serves,
    /// and no transaction reads (the file store's `REPLICATED`).
    pub const TIER: u8 = 1;
    /// The most bonds one `register` gives their picture and words.
    pub const MAX_AT_ONCE: usize = 16;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payment_is_for_the_first_closing_not_before_it() {
        let c = Calendar::LUNAR;
        assert_eq!(c.closing_at(0), 0);
        assert_eq!(c.closing_at(ANCHOR), 0);
        assert_eq!(c.closing_at(ANCHOR + 1), 1);
        assert_eq!(c.closing_at(ANCHOR + PERIOD), 1);
        assert_eq!(c.closing_at(ANCHOR + PERIOD + 1), 2);
        assert!(!c.closed(1, ANCHOR + PERIOD));
        assert!(c.closed(1, ANCHOR + PERIOD + 1));
        assert_eq!(c.time_of(120), ANCHOR as u64 + 120 * PERIOD as u64);
    }

    #[test]
    fn a_bond_is_named_by_the_date_it_matures() {
        // 2026-12-24 01:28 UTC, and twelve moons on: 2027-12-13.
        assert_eq!(bond_name(ANCHOR as u64, PERIOD), "b261224");
        assert_eq!(bond_name(Calendar::LUNAR.time_of(12), PERIOD), "b271213");
        assert_eq!(bond_name(ANCHOR as u64, 600), "b2612240128");
        // And read back, for a person.
        assert_eq!(bond_date("b271213").as_deref(), Some("2027-12-13"));
        assert_eq!(
            bond_date(&bond_name(ANCHOR as u64, 600)).as_deref(),
            Some("2026-12-24 01:28")
        );
        for other in [
            "psi",
            "b",
            "b27121",
            "b2712130",
            "b271313",
            "b271200",
            "b2712132460",
            "b27121a",
            "x271213",
        ] {
            assert_eq!(bond_date(other), None, "{other}");
        }
        assert_eq!(date_of(0), (1970, 1, 1));
        assert_eq!(date_of(951_782_400), (2000, 2, 29));
        // Past what 32 bits of seconds hold.
        assert_eq!(date_of(4_294_967_296), (2106, 2, 7));
    }

    #[test]
    fn a_share_is_rounded_down_and_never_overflows() {
        assert_eq!(share(1, 3, 10), 3);
        assert_eq!(share(5, 0, 10), 0);
        assert_eq!(share(u64::MAX, u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(due(70_000 * UNIT, 43_200, DAY), 35_000 * UNIT);
        assert_eq!(due(u64::MAX, u32::MAX, 1), u64::MAX);
    }

    // THE FAULTS THIS CATCHES: a pool that sold given the pools before it again; an empty pool's amount
    // lost, or counted one pool short or over; a number past 64 bits.
    #[test]
    fn what_nobody_bought_is_for_sale_in_the_next_pool() {
        // The first pool not yet sold has its own alone.
        assert_eq!(rolled(1_000, 5, 5), 1_000);
        // Two pools went by with no payment: the third sells all three.
        assert_eq!(rolled(1_000, 5, 7), 3_000);
        // A pool before the first unsold one (it sold, or a later one took its amount): its own.
        assert_eq!(rolled(1_000, 5, 4), 1_000);
        assert_eq!(rolled(1_000, 0, u32::MAX), 1_000 * (1u64 << 32));
        assert_eq!(rolled(u64::MAX, 0, 1), u64::MAX);
        assert!(!is_term(DAY_POOL));
    }

    #[test]
    fn the_terms_are_the_seven() {
        for term in TERMS {
            assert!(is_term(term));
        }
        assert!(!is_term(0) && !is_term(2) && !is_term(121));
    }

    #[test]
    fn a_bonds_words_say_its_date_and_fit_the_token_services_bounds() {
        // Faults caught: a rim or a description the token service refuses
        // (a bond could then not be made at all); two bonds of one day
        // with one rim on a calendar of minutes; a month off by one.
        // 2027-12-13, twelve moons after the anchor (2026-12-24 01:28).
        let moon = Calendar::LUNAR.time_of(12);
        assert_eq!(bond_rim(moon, PERIOD), "13 DEC 2027");
        assert_eq!(
            bond_description(moon, PERIOD),
            "1 psi on or after 13 Dec 2027"
        );
        assert_eq!(bond_rim(ANCHOR as u64, 600), "24 DEC 26 01:28");
        assert_eq!(
            bond_description(ANCHOR as u64, 600),
            "1 psi on or after 24 Dec 2026, 01:28 UTC"
        );
        assert_ne!(
            bond_rim(ANCHOR as u64, 600),
            bond_rim(ANCHOR as u64 + 600, 600)
        );
        // A day of one digit, the first of two, and every month by its
        // name.
        assert_eq!(bond_rim(1_798_761_600, DAY), "1 JAN 2027");
        assert_eq!(
            bond_description(1_798_761_600, DAY),
            "1 psi on or after 1 Jan 2027"
        );
        assert_eq!(bond_rim(1_798_761_600 + 9 * 86_400, DAY), "10 JAN 2027");
        let named: Vec<String> = (0..12u64)
            .map(|m| bond_description(1_798_761_600 + (14 + m * 30) * 86_400, DAY))
            .map(|said| said.split(' ').nth(6).unwrap().to_string())
            .collect();
        assert_eq!(named, MONTHS);
        // THE TOKEN SERVICE'S BOUNDS (`tokens_core`: a rim 16 bytes, a
        // description 60 characters, a kind's name 24), over ten years
        // of closings of either calendar.
        for n in 0..130 {
            for (time, period) in [
                (Calendar::LUNAR.time_of(n), PERIOD),
                (ANCHOR as u64 + n as u64 * 35 * 86_400 + 600, 600),
            ] {
                let rim = bond_rim(time, period);
                let said = bond_description(time, period);
                assert!(rim.len() <= 16 && rim.is_ascii(), "{rim}");
                assert!(said.len() <= 60 && said.is_ascii(), "{said}");
            }
        }
        assert!(words::HELD.len() <= 24);
        assert!(words::PSI.chars().count() <= 60);
    }

    #[test]
    fn the_pictures_are_the_files_named() {
        // Fault caught: a file changed and its id here was not, so the
        // service registers a picture the store does not have.
        assert_eq!(
            psibase::package_handle(coins::PSI_SVG).to_bytes(),
            coins::PSI
        );
        assert_eq!(
            psibase::package_handle(coins::BOND_SVG).to_bytes(),
            coins::BOND
        );
        assert_eq!(
            psibase::package_handle(coins::MARK_SVG).to_bytes(),
            coins::MARK
        );
        assert_ne!(coins::PSI, coins::BOND);
        assert_ne!(coins::PSI, coins::MARK);
        assert_ne!(coins::BOND, coins::MARK);
        // Each under a name of its own content.
        assert_eq!(coins::path(&coins::PSI), "/coin-828dd420.svg");
        assert_eq!(coins::path(&coins::BOND), "/coin-6610d88e.svg");
        assert_eq!(coins::path(&coins::MARK), "/coin-c0bb6d8b.svg");
    }

    #[test]
    fn the_pictures_are_drawings_the_wallet_allows() {
        // Fault caught: a picture the wallet refuses to show (an element
        // or a value outside its list, or more than a drawing's bytes) is
        // registered: every psi and every bond would have the plain disc.
        for svg in [coins::PSI_SVG, coins::BOND_SVG, coins::MARK_SVG] {
            assert_eq!(
                tokens_client_api::drawing::read(svg).map(|_| ()),
                Ok(()),
                "{}",
                String::from_utf8_lossy(svg)
            );
        }
        // (The check can fail: the same drawing with a script in it.)
        let scripted =
            String::from_utf8_lossy(coins::PSI_SVG).replace("</svg>", "<script>1</script></svg>");
        assert!(tokens_client_api::drawing::read(scripted.as_bytes()).is_err());
    }
}
