//! Favor's built-in units: what a tie is counted in.
//!
//! A UNIT is a number ([`Unit`], 16 bits) and one row of the table below:
//! its letters, its name, and its PLACES, the number of decimal places its
//! smallest step is of it. An amount is always a whole number of a unit's
//! smallest steps (cents of `USD`, yen of `JPY`, satoshis of `BTC`); the
//! places are how a view writes that number for a person, and nothing in
//! this service ever looks at them. No unit and no amount is read from
//! text anywhere in this crate.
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
//! THE TABLE is in ONE place, `units_table.rs`, generated from ISO's
//! published list (`service/units/generate.py`, with a snapshot of the
//! list beside it). This service links only the codes ([`CODES`]); the
//! query service and the client plugin take the letters, names and places
//! from the same table ([`UNITS`]), and the views take them from the
//! plugin.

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
/// The network's token, by name. (A unit is a word two people count in:
/// it is tied to no token, and nothing here moves one.)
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
        assert_eq!(the(PSI), ("PSI", "PSI", 8));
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
}
