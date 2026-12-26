use std::str::FromStr;

use crate::services::token_types::{Precision, Quantity, TokensError};

/// Fixed-point decimal value stored as `quantity / 10^precision`.
///
/// `quantity` is stored exactly as provided. [`Decimal::new`](Self::new) does not
/// convert or rescale it; `precision` only controls how `quantity` is interpreted.
///
/// Examples:
/// - `quantity = 30_000`, `precision = 4` represents `3.0`
/// - `quantity = 3`, `precision = 0` also represents `3.0`
///
/// For PSIO a decimal is the record of its two members in pSSZ and in a key,
/// and its text is the decimal number ([`Display`](std::fmt::Display) writes
/// it, [`FromStr`] reads it).
///
/// Two decimals are equal when their quantity AND their precision are:
/// `12.50` (1250 at 2 places) is not equal to `12.5000` (125000 at 4).
/// Nothing is normalised to compare; [`with_precision`](Self::with_precision)
/// rescales first where the number is what is meant.
#[derive(
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(custom = "Decimal")]
pub struct Decimal {
    /// The amount in the smallest unit, as stored.
    pub quantity: Quantity,
    /// How many of `quantity`'s digits are decimal places.
    pub precision: Precision,
}

impl Eq for Decimal {}

/// The decimal number with its precision, `Decimal(12.5000, precision 4)`,
/// and not the two members as stored.
impl std::fmt::Debug for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Decimal({self}, precision {})", self.precision.value())
    }
}

impl psio::json::TextForm for Decimal {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
    fn from_text(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}
psio::json_text_form!(Decimal);
// One scalar for both doors of a query service. In a compiled answer
// (`serve_pql`) a decimal is its record in pSSZ, and whoever writes that
// answer as JSON writes its decimal number, by the handler of the id
// `Decimal` ([schema_handlers](crate::schema_handlers) and its twins).
psio::async_graphql_scalar!(Decimal, "Decimal", pql);

impl Decimal {
    /// The decimal number `quantity` is at this precision; nothing is
    /// converted or rescaled.
    pub fn new(quantity: Quantity, precision: Precision) -> Self {
        Self {
            quantity,
            precision,
        }
    }

    /// Rescales to `precision`
    /// * Increasing precision uses `checked_mul`; overflow returns [`TokensError::Overflow`].
    /// * Decreasing precision truncates toward zero.
    pub fn with_precision(&self, precision: Precision) -> Result<Self, TokensError> {
        let delta = precision.value() as i32 - self.precision.value() as i32;
        let value = if delta == 0 {
            self.quantity.value
        } else if delta > 0 {
            self.quantity
                .value
                .checked_mul(10_u64.pow(delta as u32))
                .ok_or(TokensError::Overflow)?
        } else {
            self.quantity.value / 10_u64.pow((-delta) as u32)
        };
        Ok(Decimal::new(Quantity::new(value), precision))
    }
}

impl std::fmt::Display for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.precision.value() == 0 {
            return write!(f, "{}", self.quantity.value.to_string());
        }
        let integer_part = self.quantity.value / 10u64.pow(self.precision.value() as u32);
        let fractional_part = self.quantity.value % 10u64.pow(self.precision.value() as u32);

        write!(
            f,
            "{}.{:0width$}",
            integer_part,
            fractional_part,
            width = self.precision.value() as usize
        )
    }
}

impl FromStr for Decimal {
    type Err = TokensError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if !s.chars().filter(|&c| c != '.').all(|c| c.is_ascii_digit()) {
            return Err(TokensError::InvalidNumber);
        }

        let precision: u8 = match s.split_once('.') {
            // More digits than a `u8` counts is more than any precision.
            Some((_, fraction_part)) => {
                u8::try_from(fraction_part.len()).map_err(|_| TokensError::PrecisionOverflow)?
            }
            None => 0,
        };
        let precision: Precision = precision.try_into()?;

        let quantity = Quantity::from_str(s, precision)?;

        Ok(Decimal::new(quantity, precision))
    }
}

#[cfg(test)]
mod pql_tests {
    use super::Decimal;
    use crate::services::token_types::{Precision, Quantity};

    fn decimal(quantity: u64, places: u8) -> Decimal {
        Decimal::new(Quantity::new(quantity), Precision::new(places).unwrap())
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    struct Root;
    #[psio::graphql_object]
    impl Root {
        /// `quantity` of the smallest unit at `places` decimal places.
        fn amount(&self, quantity: u64, places: u8) -> Decimal {
            decimal(quantity, places)
        }
        /// None for nothing.
        fn maybe(&self, quantity: u64) -> Option<Decimal> {
            (quantity != 0).then(|| decimal(quantity, 4))
        }
        /// The quantity of a decimal given as an argument, in a string.
        fn units(&self, of: Decimal) -> String {
            format!("{} at {}", of.quantity.value, of.precision.value())
        }
    }

    /// A DECIMAL IN A COMPILED ANSWER: its record on the wire, its decimal
    /// number in the JSON that is written from it.
    ///
    /// THE FAULT this keeps out: `Decimal` had no pql form, so a query
    /// service that answers compiled queries could not return one; and with
    /// no handler for the id `Decimal`, a reader of a compiled answer wrote
    /// the record under it, `{"quantity":{"value":125000},"precision":4}`,
    /// where every reader of the text door has `"12.5000"`.
    #[test]
    fn a_decimal_is_a_leaf_of_a_compiled_answer_and_its_number_in_json() {
        // The bytes: the record's header (2: its fixed part is two bytes),
        // where the quantity is (2), the places, then the quantity's own
        // header (8) and its number, low byte first.
        for (value, bytes) in [
            (decimal(0, 0), "020200080000000000000000"),
            (decimal(5, 4), "020204080500000000000000"),
            (decimal(12_5000, 4), "0202040848e8010000000000"),
            (decimal(u64::MAX, 0), "02020008ffffffffffffffff"),
            (decimal(u64::MAX, 8), "02020808ffffffffffffffff"),
        ] {
            assert_eq!(hex(&psio::to_pssz(&value)), bytes, "{value}");
        }

        let schema = psio::graphql::schema_of::<Root>().unwrap();
        let sdl = psio::graphql::to_sdl(&schema);
        for line in [
            "scalar Decimal",
            "amount(quantity: UInt64!, places: Int!): Decimal!",
            "maybe(quantity: UInt64!): Decimal",
            "units(of: Decimal!): String!",
        ] {
            assert!(sdl.contains(line), "{line}: {sdl}");
        }

        let handlers = crate::schema_handlers();
        let ask = |text: &str| -> serde_json::Value {
            let answer = psio::graphql::run(
                &Root,
                &schema,
                text,
                &psio::graphql::Variables::new(),
                Some(&handlers),
            );
            serde_json::from_str(&answer).unwrap()
        };
        // Nothing; nothing at four places; fewer digits than places (zeros
        // after the point that the quantity does not have); a fraction that
        // ends in zeros; the largest quantity at no places and at the most.
        assert_eq!(
            ask(concat!(
                "{ a: amount(quantity: 0, places: 0) b: amount(quantity: 0, places: 4)",
                " c: amount(quantity: 5, places: 4) d: amount(quantity: 125000, places: 4)",
                " e: amount(quantity: 18446744073709551615, places: 0)",
                " f: amount(quantity: 18446744073709551615, places: 8)",
                " g: maybe(quantity: 0) h: maybe(quantity: 15) }"
            )),
            serde_json::json!({ "data": {
                "a": "0", "b": "0.0000", "c": "0.0005", "d": "12.5000",
                "e": "18446744073709551615", "f": "184467440737.09551615",
                "g": null, "h": "0.0015",
            } })
        );
        // As an argument it is read from the same text: the digits after
        // the point are its places.
        assert_eq!(
            ask(r#"{ a: units(of: "12.5000") b: units(of: "7") c: units(of: ".5") }"#),
            serde_json::json!({ "data": { "a": "125000 at 4", "b": "7 at 0", "c": "5 at 1" } })
        );
        // A ninth place is no decimal.
        let refused = ask(r#"{ units(of: "0.123456789") }"#);
        assert!(refused["errors"].is_array(), "{refused}");
    }
}

#[cfg(test)]
mod tests {

    use super::Decimal;
    use crate::services::token_types::{Precision, TokensError};

    fn create_decimal(quantity: u64, precision: u8) -> Decimal {
        Decimal::new(quantity.into(), precision.try_into().unwrap())
    }

    fn prec(p: u8) -> Precision {
        p.try_into().unwrap()
    }

    /// Equal means the same quantity AND the same precision: the same
    /// number at another precision is another decimal.
    #[test]
    fn equal_is_the_same_quantity_and_the_same_precision() {
        assert_eq!(create_decimal(1250, 2), create_decimal(1250, 2));
        // 12.50 and 12.5000: one number, two decimals.
        assert_ne!(create_decimal(1250, 2), create_decimal(125000, 4));
        assert_ne!(create_decimal(1250, 2), create_decimal(1251, 2));
        // The same quantity at another precision.
        assert_ne!(create_decimal(1250, 2), create_decimal(1250, 3));
        assert_eq!(
            create_decimal(1250, 2).with_precision(prec(4)).unwrap(),
            create_decimal(125000, 4)
        );
        assert_eq!(create_decimal(7, 0).clone(), create_decimal(7, 0));
    }

    /// `{:?}` is the decimal number with its precision, not the members.
    #[test]
    fn debug_is_the_decimal_number_with_its_precision() {
        assert_eq!(
            format!("{:?}", create_decimal(125000, 4)),
            "Decimal(12.5000, precision 4)"
        );
        assert_eq!(
            format!("{:?}", create_decimal(7, 0)),
            "Decimal(7, precision 0)"
        );
        assert_eq!(
            format!("{:?}", create_decimal(5, 4)),
            "Decimal(0.0005, precision 4)"
        );
    }

    #[test]
    fn with_precision_same_units() {
        let d = create_decimal(12345, 4);
        let out = d.with_precision(prec(4)).unwrap();
        assert_eq!(out.quantity.value, 12345);
        assert_eq!(out.precision.value(), 4);
    }

    #[test]
    fn with_precision_scale_up() {
        let d = create_decimal(1, 2);
        let out = d.with_precision(prec(4)).unwrap();
        assert_eq!(out.quantity.value, 100);
    }

    #[test]
    fn with_precision_scale_down_truncates() {
        let d = create_decimal(199, 3);
        let out = d.with_precision(prec(2)).unwrap();
        assert_eq!(out.quantity.value, 19);
    }

    #[test]
    fn with_precision_overflow() {
        let d = create_decimal(u64::MAX, 0);
        assert!(matches!(
            d.with_precision(prec(1)),
            Err(TokensError::Overflow)
        ));
    }

    #[test]
    fn test_precision_0() {
        assert_eq!(create_decimal(40000, 0).to_string(), "40000");
        assert_eq!(create_decimal(1, 0).to_string(), "1");
        assert_eq!(create_decimal(0, 0).to_string(), "0");
    }

    #[test]
    fn test_precision_1() {
        assert_eq!(create_decimal(4000, 1).to_string(), "400.0");
        assert_eq!(create_decimal(1, 1).to_string(), "0.1");
        assert_eq!(create_decimal(0, 1).to_string(), "0.0");
    }

    #[test]
    fn test_precision_2() {
        assert_eq!(create_decimal(40000, 2).to_string(), "400.00");
        assert_eq!(create_decimal(1, 2).to_string(), "0.01");
        assert_eq!(create_decimal(0, 2).to_string(), "0.00");
    }

    #[test]
    fn test_precision_3() {
        assert_eq!(create_decimal(400000, 3).to_string(), "400.000");
        assert_eq!(create_decimal(1, 3).to_string(), "0.001");
        assert_eq!(create_decimal(123, 3).to_string(), "0.123");
        assert_eq!(create_decimal(0, 3).to_string(), "0.000");
    }

    #[test]
    fn test_precision_4() {
        assert_eq!(create_decimal(40000, 4).to_string(), "4.0000");
        assert_eq!(create_decimal(1, 4).to_string(), "0.0001");
        assert_eq!(create_decimal(12345, 4).to_string(), "1.2345");
        assert_eq!(create_decimal(0, 4).to_string(), "0.0000");
    }

    #[test]
    fn test_precision_5() {
        assert_eq!(create_decimal(400000, 5).to_string(), "4.00000");
        assert_eq!(create_decimal(1, 5).to_string(), "0.00001");
        assert_eq!(create_decimal(54321, 5).to_string(), "0.54321");
        assert_eq!(create_decimal(0, 5).to_string(), "0.00000");
    }

    #[test]
    fn test_precision_6() {
        assert_eq!(create_decimal(4000000, 6).to_string(), "4.000000");
        assert_eq!(create_decimal(1, 6).to_string(), "0.000001");
        assert_eq!(create_decimal(123456, 6).to_string(), "0.123456");
        assert_eq!(create_decimal(0, 6).to_string(), "0.000000");
    }

    #[test]
    fn test_precision_7() {
        assert_eq!(create_decimal(4000000, 7).to_string(), "0.4000000");
        assert_eq!(create_decimal(1, 7).to_string(), "0.0000001");
        assert_eq!(create_decimal(123456, 7).to_string(), "0.0123456");
        assert_eq!(create_decimal(0, 7).to_string(), "0.0000000");
    }

    #[test]
    fn test_precision_8() {
        assert_eq!(create_decimal(4000000, 8).to_string(), "0.04000000");
        assert_eq!(create_decimal(1, 8).to_string(), "0.00000001");
        assert_eq!(create_decimal(123456, 8).to_string(), "0.00123456");
        assert_eq!(create_decimal(0, 8).to_string(), "0.00000000");
    }

    #[test]
    #[should_panic]
    fn test_precision_18() {
        assert_eq!(
            create_decimal(4000000000000000000, 18).to_string(),
            "4.000000000000000000"
        );
        assert_eq!(create_decimal(1, 18).to_string(), "0.000000000000000001");
        assert_eq!(
            create_decimal(123456789123456789, 18).to_string(),
            "0.123456789123456789"
        );
    }

    #[test]
    fn test_large_quantity() {
        assert_eq!(
            create_decimal(u64::MAX, 0).to_string(),
            "18446744073709551615"
        );
        assert_eq!(
            create_decimal(u64::MAX, 8).to_string(),
            "184467440737.09551615"
        );
        assert_eq!(
            create_decimal(1000000000000000000, 2).to_string(),
            "10000000000000000.00"
        );
    }

    #[test]
    #[should_panic]
    fn test_invalid_precision() {
        create_decimal(1000, 19);
    }
}
