//! An account as a plugin holds it: its NUMBER (gofractally/psibase#2608).

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// An account's number: what a plugin holds and compares. A name whose
/// code does not fit the number is HASHED: the number's text is then
/// `#...`, which does not read back, and the spelling is kept only in the
/// Accounts row (`host::account_names` gives it, to word something with).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
)]
#[psio(definition_will_not_change)]
pub struct AccountNumber {
    pub value: u64,
}

impl AccountNumber {
    pub const fn new(value: u64) -> AccountNumber {
        AccountNumber { value }
    }

    /// The text of the NUMBER, with no Accounts row consulted: the
    /// spelling where the number is a readable code, `#...` where it is a
    /// hash, empty for no account (0). Not a spelling to show for a hashed
    /// account: that is `host::account_names`.
    pub fn text(&self) -> String {
        crate::account_number::account_number_to_string(self.value)
    }

    /// Whether the number is a hash: its spelling is only in its row.
    pub const fn is_hashed(&self) -> bool {
        self.value & (1 << 63) != 0
    }
}

impl From<u64> for AccountNumber {
    fn from(value: u64) -> AccountNumber {
        AccountNumber { value }
    }
}

/// The number of an account's text: of a spelling, or of the `#` text of a
/// number. 0 for the empty text and for what is neither. No call (it is
/// the way from a number to its spelling that needs the Accounts row).
/// For COMPARING accounts where a record holds them as text.
pub fn account_number_of(text: &str) -> AccountNumber {
    AccountNumber::new(crate::account_number::account_number_from_str(text))
}
