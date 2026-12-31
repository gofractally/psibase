use psio::compress_name::{is_hash_name, method_to_number, number_to_method};
use std::str::FromStr;

/// Text that is no method's.
#[derive(Debug)]
pub enum MethodNumberError {
    Invalid { s: String },
}

impl std::fmt::Display for MethodNumberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MethodNumberError::Invalid { s } => write!(f, "Invalid MethodNumber {s}"),
        }
    }
}

impl std::error::Error for MethodNumberError {}

/// A 64-bit contract method or event identifier.
///
/// PSIO folds ASCII letters to lowercase and preserves digits and underscores.
/// A name can have up to 256 characters. If the complete spelling does not fit
/// in the direct encoding, the ID holds a tagged XXH64 of that same lowercase
/// spelling. Its text form is `#` followed by 16 lowercase hex digits.
///
/// Use [`MethodNumber::from_name`] for a constant and [`str::parse`] to reject
/// invalid user input. The empty name always denotes zero.
///
/// ```
/// use psibase_names::MethodNumber;
/// const READ: MethodNumber = MethodNumber::from_name("Read_V2");
/// assert_eq!(READ.to_string(), "read_v2");
/// assert_eq!("read_v2".parse::<MethodNumber>().unwrap(), READ);
/// assert!("bad name".parse::<MethodNumber>().is_err());
/// ```
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Copy,
    Clone,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(definition_will_not_change, custom = "MethodNumber")]
pub struct MethodNumber {
    pub value: u64,
}

/// The text of a method is its name. Every spelling that names a method is
/// read: the one [`Display`](std::fmt::Display) writes, an identifier as
/// written in source (`setCode`), and the `#` form of a name that does not
/// compress. Text that names no method is not a value.
impl psio::json::TextForm for MethodNumber {
    fn to_text(&self, out: &mut String) {
        out.push_str(&number_to_method(self.value));
    }
    fn from_text(text: &str) -> Option<Self> {
        let id = Self::from_name(text);
        (id.value != 0 || text.is_empty()).then_some(id)
    }
}
psio::json_text_form!(MethodNumber);
#[cfg(feature = "async-graphql")]
psio::async_graphql_scalar!(MethodNumber, "MethodNumber");

impl MethodNumber {
    /// Construct an ID from its binary representation without validation.
    pub const fn new(value: u64) -> Self {
        Self { value }
    }

    /// Encode a source name or tagged hash literal. Empty or invalid text gives zero.
    pub const fn from_name(name: &str) -> Self {
        Self::new(method_to_number(name))
    }

    /// The number of a name that is itself a constant, FOR A CONSTANT:
    /// `const { MethodNumber::constant(A::NAME) }` does not compile for
    /// text that is no method's name. [`crate::method!`] is this for a
    /// literal. (Called while a program runs it stops the program for such
    /// text; there, use [`from_name`](Self::from_name) and look at the
    /// number.)
    pub const fn constant(name: &str) -> Self {
        let number = Self::from_name(name);
        assert!(number.value != 0, "this text is no method's name");
        number
    }

    pub const fn is_hashed(self) -> bool {
        is_hash_name(self.value)
    }
}

impl From<u64> for MethodNumber {
    fn from(n: u64) -> Self {
        MethodNumber { value: n }
    }
}

impl From<MethodNumber> for u64 {
    fn from(method: MethodNumber) -> u64 {
        method.value
    }
}

impl FromStr for MethodNumber {
    type Err = MethodNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        <Self as psio::json::TextForm>::from_text(s)
            .ok_or_else(|| MethodNumberError::Invalid { s: s.into() })
    }
}

impl From<&str> for MethodNumber {
    fn from(s: &str) -> Self {
        Self::from_name(s)
    }
}

impl std::fmt::Display for MethodNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(number_to_method(self.value).as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_the_empty_name() {
        let empty = MethodNumber::default();
        assert_eq!(MethodNumber::from_name(""), empty);
        assert_eq!("".parse::<MethodNumber>().unwrap(), empty);
        assert_eq!(empty.to_string(), "");
        assert!(!empty.is_hashed());
    }

    #[test]
    fn parsing_rejects_malformed_text_while_the_numeric_codec_returns_zero() {
        let overlong = "x".repeat(257);
        let invalid_tail = "x".repeat(255) + "!";
        for text in [
            "?",
            "what?",
            "a-b",
            "café",
            "#1234",
            "#7fffffffffffffff",
            "#800000000000000G",
            "#ABCDEF0123456789",
            "#hneunophpilcroch",
            &overlong,
            &invalid_tail,
        ] {
            assert_eq!(MethodNumber::from(text).value, 0, "{text}");
            assert!(text.parse::<MethodNumber>().is_err(), "{text}");
        }
    }

    #[test]
    fn canonical_names_retain_underscores_and_digits() {
        const READ: MethodNumber = MethodNumber::from_name("Read_V2");
        assert_eq!(READ.to_string(), "read_v2");
        assert_eq!(MethodNumber::from("read_v2"), READ);
        for name in ["0", "_", "_A", "a", "a1", "abc123", "setCode", "closeP2P"] {
            let id: MethodNumber = name.parse().unwrap();
            assert!(!id.is_hashed(), "{name}");
            assert_eq!(id.to_string(), name.to_ascii_lowercase());
            assert_eq!(MethodNumber::new(id.value), id);
        }
        for (left, right) in [("a1", "aa"), ("a_b", "aqb"), ("a_b", "ab"), ("o", "0")] {
            assert_ne!(MethodNumber::from(left), MethodNumber::from(right));
        }
    }

    #[test]
    fn sea_hash_fallback_uses_the_same_case_folding() {
        const ID: MethodNumber = MethodNumber::from_name("someVeryLongMethodNameThatHashes");
        const HASHED: bool = ID.is_hashed();
        assert!(HASHED);
        assert_eq!(ID.value, 0xaa2477df01860b76);
        assert_eq!(ID.to_string(), "#kujdx34aymc3w");
        assert_eq!(ID, MethodNumber::from("SOMEVERYLONGMETHODNAMETHATHASHES"));
        let longest = "x".repeat(256);
        assert_eq!(MethodNumber::from_name(&longest).value, 0x826c8b9bc5af4750);
        for value in [1 << 63, ID.value, u64::MAX] {
            let text = MethodNumber { value }.to_string();
            assert!(text.starts_with('#') && text.len() == 14, "{text}");
            let parsed: MethodNumber = text.parse().unwrap();
            assert_eq!(parsed.value, value);
            assert_eq!(parsed.to_string(), text);
        }
    }
}
