//! Amounts as people write them. An amount is stored as an integer count
//! of the token's smallest unit; a token with precision 4 shows 12345 as
//! "1.2345".

use crate::Amount;

/// The amount with exactly `precision` decimal places.
pub fn format(amount: Amount, precision: u8) -> String {
    let digits = amount.to_string();
    let p = precision as usize;
    if p == 0 {
        return digits;
    }
    let padded = format!("{digits:0>width$}", width = p + 1);
    let (whole, fraction) = padded.split_at(padded.len() - p);
    format!("{whole}.{fraction}")
}

/// Reads what a person typed: digits with at most one point and at most
/// `precision` places after it. No sign, no exponent, no grouping.
/// `None` if it is not such a number or does not fit.
pub fn parse(text: &str, precision: u8) -> Option<Amount> {
    let text = text.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if fraction.len() > precision as usize
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut amount: Amount = 0;
    for digit in whole.bytes().chain(fraction.bytes()) {
        amount = amount
            .checked_mul(10)?
            .checked_add((digit - b'0') as Amount)?;
    }
    for _ in fraction.len()..precision as usize {
        amount = amount.checked_mul(10)?;
    }
    Some(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(format(12345, 4), "1.2345");
        assert_eq!(format(5, 4), "0.0005");
        assert_eq!(format(0, 2), "0.00");
        assert_eq!(format(7, 0), "7");
        assert_eq!(format(u64::MAX, 18), "18.446744073709551615");
    }

    #[test]
    fn parses() {
        assert_eq!(parse("1.2345", 4), Some(12345));
        assert_eq!(parse("1", 4), Some(10000));
        assert_eq!(parse(".5", 4), Some(5000));
        assert_eq!(parse("5.", 2), Some(500));
        assert_eq!(parse(" 0.01 ", 2), Some(1));
        assert_eq!(parse("18.446744073709551615", 18), Some(u64::MAX));
        for bad in [
            "",
            ".",
            "1.23456",
            "-1",
            "+1",
            "1e3",
            "1,000",
            "1.2.3",
            "18.446744073709551616",
        ] {
            assert_eq!(
                parse(bad, if bad.len() > 12 { 18 } else { 4 }),
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn round_trips() {
        for precision in 0..=18u8 {
            for amount in [0, 1, 9, 10, 99_999, 1_000_000_007, u64::MAX] {
                assert_eq!(parse(&format(amount, precision), precision), Some(amount));
            }
        }
    }
}
