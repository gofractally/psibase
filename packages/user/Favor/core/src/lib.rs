//! Favor's built-in units, and how an amount of one is typed and written.
//!
//! This crate is the ONE place a unit has a name. The service, the query
//! service, the client plugin, its interface and the terminal view all
//! depend on it. Declarations and plain arithmetic only: nothing here
//! reads a table or calls the chain, and its tests need none.
//!
//! It also declares the service's UI events ([`ui`]: the service emits
//! them, the client plugin decodes them) and holds the arithmetic of what
//! a tie shows ([`tie`]: the query service and the client plugin answer
//! by the same function).
//!
//! A UNIT is a number ([`Unit`], 16 bits) and one row of the table below:
//! its letters, its name, and its PLACES, the number of decimal places its
//! smallest step is of it. An amount is always a whole number of a unit's
//! smallest steps (cents of `USD`, yen of `JPY`, satoshis of `BTC`); the
//! places are how that number is written for a person ([`written`]) and how
//! what a person typed becomes that number ([`typed`]). Nothing on the
//! chain ever looks at them: the service links only the codes ([`CODES`]).
//!
//! THE SET. The ISO 4217 currencies in circulation, gold and silver (ISO
//! 4217's `XAU` and `XAG`: one troy ounce), and four that ISO 4217 does
//! not have: `BTC`, `ETH`, `PSI` and the hour. Nothing else is a unit:
//! an action that names any other number is refused ([`UNKNOWN`]).
//!
//! THE CODES. A currency's code is its ISO 4217 NUMERIC code (`USD` is
//! 840, `JPY` 392, gold 959, silver 961). The four of our own are 1000
//! and up, which ISO 4217's three digits never reach. A code is never
//! given to another unit and never changed.
//!
//! THE PLACES. A currency's are ISO 4217's minor unit, as published, also
//! where a JavaScript engine's `Intl` says otherwise (`units/generate.py`
//! lists where, and why ISO is kept). `PSI` has the token's own 4.
//!
//! THE TABLE is in ONE place, `units_table.rs`, generated from ISO's
//! published list (`units/generate.py`, with a snapshot of the list
//! beside it). The service takes the codes from it; the query service and
//! the client plugin the letters, names and places ([`UNITS`]); a view is
//! given them by the plugin.
//!
//! It also names the kinds of a history entry ([`entry::Kind`]), each a
//! number: what a receipt stores and every answer gives.

pub mod entry;
pub mod tie;
#[cfg(feature = "chain")]
pub mod ui;

// A view is built for wasm32-unknown-unknown and its host gives it `psi`
// and nothing else. With `chain` this crate links `psibase`, whose own
// dependencies import more there: such a view does not load.
#[cfg(all(feature = "chain", target_arch = "wasm32", target_os = "unknown"))]
compile_error!(
    "favor-core's `chain` feature links psibase, which a view (wasm32-unknown-unknown) must not: take favor-core without it"
);

/// A unit's code: a row of [`UNITS`].
///
/// Text: the number (`840`). Binary: 2 bytes, little-endian; in a key, 2
/// bytes big-endian.
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
pub struct Unit(pub u16);

/// One unit, as the table has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitRow {
    pub unit: Unit,
    /// What it is written with after an amount: `USD`, `XAU`, `HOUR`.
    /// Upper-case letters, at most [`MAX_LETTERS`].
    pub letters: &'static str,
    /// Its name, at most [`MAX_NAME`] bytes. A currency's is ISO's.
    pub name: &'static str,
    /// How many decimal places its smallest step is of it: 2 for `USD`
    /// (a cent), 0 for `JPY`, 8 for `BTC`. At most [`MAX_PLACES`].
    pub places: u8,
}

/// What an action says of a unit that is not in the table.
pub const UNKNOWN: &str = "That unit is not one of Favor's built-in units";

pub const MAX_LETTERS: usize = 4;
pub const MAX_NAME: usize = 64;
pub const MAX_PLACES: u8 = 9;

macro_rules! units {
    ($($code:literal, $letters:literal, $name:literal, $places:literal;)*) => {
        /// The codes of all units, ascending: all that this service needs
        /// to tell a unit from a number that is none.
        pub const CODES: &[u16] = &[$($code),*];
        /// All units, by code ascending.
        pub static UNITS: &[UnitRow] = &[$(UnitRow {
            unit: Unit($code),
            letters: $letters,
            name: $name,
            places: $places,
        }),*];
    };
}
include!("units_table.rs");

pub const USD: Unit = Unit(840);
pub const EUR: Unit = Unit(978);
pub const JPY: Unit = Unit(392);
/// Gold: one troy ounce.
pub const XAU: Unit = Unit(959);
/// Silver: one troy ounce.
pub const XAG: Unit = Unit(961);
pub const BTC: Unit = Unit(1000);
pub const ETH: Unit = Unit(1001);
/// The network's token, by name, with the token's own 4 places. (A unit
/// is a word two people count in: it is tied to no token, and nothing
/// here moves one.)
pub const PSI: Unit = Unit(1002);
/// An hour of somebody's time.
pub const HOUR: Unit = Unit(1003);

/// Whether `unit` is one of the built-in units.
pub fn known(unit: Unit) -> bool {
    CODES.binary_search(&unit.0).is_ok()
}

/// The unit's row; none for a number that is no unit.
pub fn row(unit: Unit) -> Option<&'static UnitRow> {
    UNITS
        .binary_search_by_key(&unit, |row| row.unit)
        .ok()
        .map(|at| &UNITS[at])
}

/// An amount as a person reads it: `steps` smallest steps of the unit
/// whose row is `row` ([`row`] gives a unit's). This is how an amount is
/// written EVERYWHERE, in Favor and in any app that says an amount of one
/// of these units, so that it reads the same in each.
///
/// ONE RULE: at least two decimal places where the unit has two or more;
/// all of the unit's places where it has fewer; and beyond that no
/// trailing zeros. Exact, and never rounded: every digit that is not a
/// trailing zero is written. No separator of thousands, no sign, and the
/// unit's letters are not part of it (they are `row.letters`). [`typed`]
/// reads back what this writes.
///
/// | unit (places) | steps | written |
/// |---|---|---|
/// | `USD` (2) | 3000 | `30.00` |
/// | `USD` (2) | 1950 | `19.50` |
/// | `USD` (2) | 1 | `0.01` |
/// | `USD` (2) | 0 | `0.00` |
/// | `HOUR` (2) | 150 | `1.50` |
/// | `PSI` (4) | 2000000 | `200.00` |
/// | `PSI` (4) | 12345 | `1.2345` |
/// | `PSI` (4) | 15000 | `1.50` |
/// | `XAU` (4) | 10010 | `1.001` |
/// | `BTC` (8) | 100000 | `0.001` |
/// | `BTC` (8) | 100000000 | `1.00` |
/// | `BTC` (8) | 1 | `0.00000001` |
/// | `ETH` (9) | 1500000000 | `1.50` |
/// | `ETH` (9) | 1 | `0.000000001` |
/// | `KWD` (3) | 1500 | `1.50` |
/// | `KWD` (3) | 1 | `0.001` |
/// | `JPY` (0) | 7 | `7` |
/// | `JPY` (0) | 12345 | `12345` |
/// | `ETH` (9) | 18446744073709551615 | `18446744073.709551615` |
///
/// ```
/// use favor_core::{row, written, BTC, JPY, PSI, USD};
/// assert_eq!(written(row(USD).unwrap(), 1_950), "19.50");
/// assert_eq!(written(row(PSI).unwrap(), 2_000_000), "200.00");
/// assert_eq!(written(row(BTC).unwrap(), 100_000), "0.001");
/// assert_eq!(written(row(JPY).unwrap(), 7), "7");
/// ```
///
/// It needs nothing of the chain: a client plugin and a terminal view
/// link it as it is.
pub fn written(row: &UnitRow, steps: u64) -> String {
    shown(steps, row.places)
}

/// [`written`]'s rule for one who holds a unit's places and not its row
/// (a view is given the units by the plugin): `amount` smallest steps of
/// a unit that has `places` decimal places. The same ONE RULE: at least
/// two decimal places where the unit has two or more (`30.00`, `19.50`,
/// `200.00`), all of the unit's places where it has fewer (`7`, `1.5`),
/// and beyond that no trailing zeros (`1.2345`, `0.001`). Exact, and
/// never rounded. [`typed`] reads back what this writes.
pub fn shown(amount: u64, places: u8) -> String {
    let places = places.min(MAX_PLACES);
    if places == 0 {
        return amount.to_string();
    }
    let step = 10u64.pow(u32::from(places));
    let (whole, part) = (amount / step, amount % step);
    let mut digits = format!("{part:0width$}", width = usize::from(places));
    let least = usize::from(places.min(2));
    while digits.len() > least && digits.ends_with('0') {
        digits.pop();
    }
    format!("{whole}.{digits}")
}

/// The amount a person typed, as a whole number of the smallest steps of
/// a unit that has `places` decimal places: digits, and after a point at
/// most that many more (`1.5` of a unit of 2 places is 150; a unit of no
/// places takes no point). Exact: no floating-point number is made, and
/// nothing is rounded. None: it is not an amount of that unit, or it is
/// more than a 64-bit number holds.
///
/// This is the one place typed words become an amount: a view calls it
/// with the places of the unit the person named, and every call after
/// that carries the number.
pub fn typed(text: &str, places: u8) -> Option<u64> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let (whole, part) = match text.trim().split_once('.') {
        Some((whole, part)) => (whole.to_string(), part),
        None => (text.trim().to_string(), ""),
    };
    let places = usize::from(places.min(MAX_PLACES));
    let pointed = text.contains('.');
    if !digits(&whole) || (pointed && !digits(part)) || part.len() > places {
        return None;
    }
    // The fraction, filled with zeros to the unit's places: "5" of two is 50.
    let fraction = format!("{part:0<places$}");
    let steps = if places == 0 {
        0
    } else {
        fraction.parse::<u64>().ok()?
    };
    whole
        .parse::<u64>()
        .ok()?
        .checked_mul(10u64.pow(places as u32))?
        .checked_add(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn the(unit: Unit) -> (&'static str, &'static str, u8) {
        let row = row(unit).unwrap_or_else(|| panic!("{unit:?} is not in the table"));
        (row.letters, row.name, row.places)
    }

    #[test]
    fn the_codes_are_unique_and_ascending() {
        assert!(UNITS.windows(2).all(|pair| pair[0].unit < pair[1].unit));
        assert_eq!(
            CODES.to_vec(),
            UNITS.iter().map(|row| row.unit.0).collect::<Vec<_>>()
        );
        let mut letters: Vec<_> = UNITS.iter().map(|row| row.letters).collect();
        letters.sort();
        letters.dedup();
        assert_eq!(letters.len(), UNITS.len(), "no letters twice");
    }

    #[test]
    fn a_currency_has_isos_number_letters_and_places() {
        assert_eq!(the(USD), ("USD", "US Dollar", 2));
        assert_eq!(the(EUR), ("EUR", "Euro", 2));
        assert_eq!(the(JPY), ("JPY", "Yen", 0));
        assert_eq!(the(Unit(414)), ("KWD", "Kuwaiti Dinar", 3));
        assert_eq!(the(Unit(826)), ("GBP", "Pound Sterling", 2));
        assert_eq!(the(Unit(124)), ("CAD", "Canadian Dollar", 2));
        assert_eq!(the(Unit(756)), ("CHF", "Swiss Franc", 2));
        assert_eq!(the(Unit(156)), ("CNY", "Yuan Renminbi", 2));
        // The lowest and the highest of ISO's numbers in the table.
        assert_eq!(the(Unit(8)), ("ALL", "Lek", 2));
        assert_eq!(the(Unit(986)), ("BRL", "Brazilian Real", 2));
    }

    #[test]
    fn gold_and_silver_are_isos_and_the_rest_are_our_own() {
        assert_eq!(the(XAU), ("XAU", "Gold", 4));
        assert_eq!(the(XAG), ("XAG", "Silver", 4));
        assert_eq!(the(BTC), ("BTC", "Bitcoin", 8));
        assert_eq!(the(ETH), ("ETH", "Ether", 9));
        // The token's own places.
        assert_eq!(the(PSI), ("PSI", "PSI", 4));
        assert_eq!(the(HOUR), ("HOUR", "hour", 2));
        assert_eq!((XAU.0, XAG.0), (959, 961));
        assert_eq!((BTC.0, ETH.0, PSI.0, HOUR.0), (1000, 1001, 1002, 1003));
        // ISO's are three digits and three letters; ours begin at 1000.
        let own: Vec<_> = UNITS.iter().filter(|row| row.unit.0 >= 1000).collect();
        assert_eq!(own.len(), 4);
        assert!(UNITS
            .iter()
            .filter(|row| row.unit.0 < 1000)
            .all(|row| row.letters.len() == 3 && row.unit.0 > 0));
    }

    #[test]
    fn what_iso_lists_that_is_no_currency_in_circulation_is_no_unit() {
        // Funds, bond market units, the test code, "no currency", the other
        // metals, units of account of institutions; and numbers of no unit.
        for (letters, code) in [
            ("USN", 997),
            ("CHE", 947),
            ("CLF", 990),
            ("XBA", 955),
            ("XTS", 963),
            ("XXX", 999),
            ("XPT", 962),
            ("XPD", 964),
            ("XDR", 960),
            ("XSU", 994),
            ("XUA", 965),
        ] {
            assert!(!known(Unit(code)), "{letters}");
            assert!(UNITS.iter().all(|row| row.letters != letters), "{letters}");
        }
        for code in [0, 1, 7, 841, 999, 1004, 2000, u16::MAX] {
            assert!(!known(Unit(code)) && row(Unit(code)).is_none(), "{code}");
        }
    }

    #[test]
    fn every_row_is_within_its_bounds() {
        assert!(UNITS.len() > 150 && UNITS.len() < 256);
        for row in UNITS {
            assert!(known(row.unit));
            assert!(
                (2..=MAX_LETTERS).contains(&row.letters.len())
                    && row.letters.bytes().all(|b| b.is_ascii_uppercase()),
                "{row:?}"
            );
            assert!(
                !row.name.is_empty() && row.name.len() <= MAX_NAME,
                "{row:?}"
            );
            assert!(row.places <= MAX_PLACES, "{row:?}");
        }
        // The whole list, as a view is given it, is a small page: well
        // under the 64 KiB one answer may be.
        let bytes: usize = UNITS
            .iter()
            .map(|row| 16 + row.letters.len() + row.name.len())
            .sum();
        assert!(bytes < 8 * 1024, "{bytes}");
    }

    #[test]
    fn a_units_wire_form_is_its_number() {
        assert_eq!(psio::to_pssz(&USD), 840u16.to_le_bytes());
        assert_eq!(psio::from_pssz::<Unit>(&[0xEA, 0x03]).unwrap(), PSI);
    }

    #[test]
    fn an_amount_is_shown_by_one_rule_and_never_rounded() {
        // ONE RULE: at least two decimal places where the unit has two or
        // more, all of the unit's places where it has fewer; beyond that
        // no trailing zeros.
        // Two places (USD).
        assert_eq!(shown(3_000, 2), "30.00");
        assert_eq!(shown(1_950, 2), "19.50");
        assert_eq!(shown(10_000, 2), "100.00");
        assert_eq!(shown(0, 2), "0.00");
        assert_eq!(shown(1, 2), "0.01");
        assert_eq!(shown(150, 2), "1.50");
        // Four (PSI, an ounce of gold).
        assert_eq!(shown(2_000_000, 4), "200.00");
        assert_eq!(shown(12_345, 4), "1.2345");
        assert_eq!(shown(15_000, 4), "1.50");
        assert_eq!(shown(10_010, 4), "1.001");
        assert_eq!(shown(1, 4), "0.0001");
        // Eight (BTC), nine (ETH), three (KWD).
        assert_eq!(shown(100_000, 8), "0.001");
        assert_eq!(shown(100_000_000, 8), "1.00");
        assert_eq!(shown(20_000_000_000, 8), "200.00");
        assert_eq!(shown(1, 8), "0.00000001");
        assert_eq!(shown(1, 9), "0.000000001");
        assert_eq!(shown(1_500_000_000, 9), "1.50");
        assert_eq!(shown(1_500, 3), "1.50");
        assert_eq!(shown(1, 3), "0.001");
        // Fewer than two places: all the unit has. None (JPY): no point.
        assert_eq!(shown(7, 0), "7");
        assert_eq!(shown(1, 0), "1");
        assert_eq!(shown(12_345, 0), "12345");
        assert_eq!(shown(15, 1), "1.5");
        assert_eq!(shown(10, 1), "1.0");
        // Never rounded: every digit that is not a trailing zero is kept.
        assert_eq!(shown(u64::MAX, 9), "18446744073.709551615");
        assert_eq!(shown(u64::MAX, 2), "184467440737095516.15");
        assert_eq!(shown(u64::MAX, 0), "18446744073709551615");
    }

    #[test]
    fn an_amount_of_a_unit_is_written_by_the_one_rule_from_its_row() {
        let of = |unit: Unit, steps: u64| written(row(unit).unwrap(), steps);
        // The vectors of `written`'s doc comment, each by its unit.
        assert_eq!(of(USD, 3_000), "30.00");
        assert_eq!(of(USD, 1_950), "19.50");
        assert_eq!(of(USD, 1), "0.01");
        assert_eq!(of(USD, 0), "0.00");
        assert_eq!(of(HOUR, 150), "1.50");
        assert_eq!(of(PSI, 2_000_000), "200.00");
        assert_eq!(of(PSI, 12_345), "1.2345");
        assert_eq!(of(PSI, 15_000), "1.50");
        assert_eq!(of(XAU, 10_010), "1.001");
        assert_eq!(of(BTC, 100_000), "0.001");
        assert_eq!(of(BTC, 100_000_000), "1.00");
        assert_eq!(of(BTC, 1), "0.00000001");
        assert_eq!(of(ETH, 1_500_000_000), "1.50");
        assert_eq!(of(ETH, 1), "0.000000001");
        assert_eq!(of(Unit(414), 1_500), "1.50");
        assert_eq!(of(Unit(414), 1), "0.001");
        assert_eq!(of(JPY, 7), "7");
        assert_eq!(of(JPY, 12_345), "12345");
        assert_eq!(of(ETH, u64::MAX), "18446744073.709551615");
        // It is `shown` with the row's places, for every unit: one rule,
        // and `typed` reads back what it writes.
        for row in UNITS {
            for steps in [0, 1, 99, 100, 101, 1_950, 12_345, 100_000_000, u64::MAX] {
                assert_eq!(written(row, steps), shown(steps, row.places));
                assert_eq!(typed(&written(row, steps), row.places), Some(steps));
            }
        }
    }

    #[test]
    fn a_typed_amount_is_the_whole_number_of_the_units_steps() {
        assert_eq!(typed("100", 2), Some(10_000));
        assert_eq!(typed("1.5", 2), Some(150));
        assert_eq!(typed("1.50", 2), Some(150));
        assert_eq!(typed(" 0.01 ", 2), Some(1));
        assert_eq!(typed("0", 2), Some(0));
        assert_eq!(typed("007", 0), Some(7));
        assert_eq!(typed("0.001", 3), Some(1));
        assert_eq!(typed("0.00000001", 8), Some(1));
        assert_eq!(typed("0.1", 8), Some(10_000_000));
        // A sum a floating-point number does not hold: every digit is kept.
        assert_eq!(typed("0.1", 9), Some(100_000_000));
        assert_eq!(
            typed("90071992.54740993", 8),
            Some(9_007_199_254_740_993),
            "2^53 + 1"
        );
        assert_eq!(typed("18446744073709551615", 0), Some(u64::MAX));
        for (not, places) in [
            ("", 2),
            (".", 2),
            (".5", 2),
            ("1.", 2),
            ("1.505", 2),
            ("1.5", 0),
            ("-1", 2),
            ("+1", 2),
            ("1e2", 2),
            ("1,5", 2),
            ("1 5", 2),
            ("1.5.0", 2),
            ("١", 0),
            ("0x10", 0),
            ("18446744073709551616", 0),
            ("184467440737095516.16", 2),
            ("NaN", 2),
        ] {
            assert_eq!(typed(not, places), None, "{not:?} of {places} places");
        }
    }

    /// What is written is what is read back: for every number of places,
    /// the largest amount and those about it.
    #[test]
    fn what_is_shown_of_an_amount_is_typed_back_as_the_same_amount() {
        for places in 0..=MAX_PLACES {
            let step = 10u64.pow(u32::from(places));
            for amount in [
                0,
                1,
                step - 1,
                step,
                step + 1,
                // The most a page's number holds exactly, and past it.
                (1 << 53) - 1,
                1 << 53,
                (1 << 53) + 1,
                u64::MAX - 1,
                u64::MAX,
            ] {
                assert_eq!(
                    typed(&shown(amount, places), places),
                    Some(amount),
                    "{amount} of {places} places"
                );
            }
        }
    }
}
