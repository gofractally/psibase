/// THE NAME A TOKEN'S ISSUER GAVE IT: one 64-bit number, the code of a
/// text of at most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first
/// (`psio::compress_name::name_to_number`, the coder of identifier
/// names; NOT the coder of an account's name, which gives the same text
/// another number). A token is called `issuer.name`
/// (`bridge-a.btc-main`, `mybank.usd-savings`), and by its name alone
/// where that is its issuer's account name (`psi`).
///
/// In every binary format it is its number: 8 bytes, little-endian, in
/// PSSZ; 8 bytes, big-endian, in a key. In JSON and in GraphQL it is its
/// text. 0 is no name; the token service refuses it ("not a token
/// name"). The service does not check that a number is a text's code:
/// [`TokenName::text`] is `None` for one that is not, and a token named
/// so is shown as an unnamed token is.
///
/// A NUMBER THAT IS NO NAME'S CODE IS WRITTEN AS ITS NUMBER,
/// `#<decimal digits>` (`#1099522116011`), by [`Display`](std::fmt::Display)
/// and in JSON and GraphQL text: never as the text it decodes to, which
/// is another name's. `#<digits>` is not read back: a name is only ever
/// made from a name's text. The same in C++ (`TokenNameText`) and in the
/// pages' tables of leaf types.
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
#[psio(definition_will_not_change, custom = "TokenName")]
pub struct TokenName {
    /// The name's 64-bit code; 0 is no name.
    pub value: u64,
}

impl TokenName {
    /// The name of this number. The number is taken as given: it need
    /// not be the code of any text (`text` then answers `None`).
    pub const fn new(value: u64) -> Self {
        TokenName { value }
    }

    /// The name a text is. `None`: the text is not a name (empty, longer
    /// than 18 characters, a character outside `a`-`z`, `0`-`9`, `-`, a
    /// digit or a hyphen first, two hyphens in a row, or a long text
    /// whose code does not fit 64 bits).
    pub const fn from_exact(text: &str) -> Option<Self> {
        match psio::compress_name::name_to_number(text) {
            0 => None,
            value => Some(TokenName { value }),
        }
    }

    /// The name's text. `None`: the number is no name's code.
    pub fn text(&self) -> Option<String> {
        let text = psio::compress_name::number_to_name(self.value);
        (self.value != 0 && psio::compress_name::name_to_number(&text) == self.value)
            .then_some(text)
    }
}

/// The text of a name is the name, read strictly: any other text is not a
/// value. (A number that is no name's code is written as its number,
/// `#<decimal digits>`, which does not read back.)
impl psio::json::TextForm for TokenName {
    fn to_text(&self, out: &mut String) {
        use std::fmt::Write;
        let _ = write!(out, "{self}");
    }
    fn from_text(text: &str) -> Option<Self> {
        TokenName::from_exact(text)
    }
}
psio::json_text_form!(TokenName);
// One scalar for both doors: its text for a query sent as text, its PSSZ
// for a query sent as pql.
psio::async_graphql_scalar!(TokenName, "TokenName", pql);

/// The name's text; for a number that is no name's code, the number:
/// `#<decimal digits>`.
impl std::fmt::Display for TokenName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.text() {
            Some(text) => f.write_str(&text),
            None => write!(f, "#{}", self.value),
        }
    }
}

/// HOW A TOKEN IS CALLED, everywhere one is shown or typed: its name
/// alone where that is its issuer's account name (the token `psi` of the
/// account `psi` is `psi`); `issuer.name` for any other name
/// (`mybank.usd-savings`); and `issuer.#number` for a token its issuer
/// has not named (or named with a number that is no name's code). The
/// one rule for every service and page outside the token ledger's own
/// package (whose copy is `tokens_core::name::label`; a test of the
/// token service holds the two together).
pub fn label(issuer: crate::AccountNumber, name: Option<TokenName>, id: u32) -> String {
    let issuer = issuer.to_string();
    match name.and_then(|name| name.text()) {
        Some(name) if name == issuer => name,
        Some(name) => format!("{issuer}.{name}"),
        None => format!("{issuer}.#{id}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_called_by_its_name_alone_only_where_that_is_its_issuers() {
        let account = |text: &str| text.parse::<crate::AccountNumber>().unwrap();
        let name = |text: &str| TokenName::from_exact(text);
        assert_eq!(label(account("psi"), name("psi"), 1), "psi");
        assert_eq!(label(account("alice"), name("psi"), 2), "alice.psi");
        assert_eq!(
            label(account("mybank"), name("usd-savings"), 3),
            "mybank.usd-savings"
        );
        assert_eq!(label(account("alice"), None, 7), "alice.#7");
        // A number that is no name's code: as an unnamed token.
        assert_eq!(
            label(account("alice"), Some(TokenName::new(1)), 7),
            "alice.#7"
        );
    }

    #[test]
    fn a_token_name_is_its_text_in_json_and_its_number_in_pssz() {
        let name = TokenName::from_exact("usd-savings").unwrap();
        assert_eq!(name.text().as_deref(), Some("usd-savings"));
        assert_eq!(psio::to_json(&name), "\"usd-savings\"");
        assert_eq!(
            psio::from_json::<TokenName>("\"usd-savings\"").unwrap(),
            name
        );
        // Eight bytes, the number, and nothing else.
        assert_eq!(psio::to_pssz(&name), name.value.to_le_bytes());
        // Text that is no name is no value: capitals, a digit first, 19
        // characters, the empty text.
        for bad in ["\"USD\"", "\"1usd\"", "\"abcdefghijklmnopqrs\"", "\"\""] {
            assert!(psio::from_json::<TokenName>(bad).is_err(), "{bad}");
        }
        assert_eq!(TokenName::from_exact("USD"), None);
        // A NUMBER THAT IS NO NAME'S CODE is written as its number,
        // `#<decimal digits>`, by `Display` and in JSON alike: never as
        // the text it decodes to, which is another name's. It is not
        // read back.
        let stray = TokenName::new(1099522116011);
        assert_eq!(psio::compress_name::number_to_name(stray.value), "usd");
        assert_ne!(stray, TokenName::from_exact("usd").unwrap());
        assert_eq!(stray.text(), None);
        assert_eq!(stray.to_string(), "#1099522116011");
        assert_eq!(psio::to_json(&stray), "\"#1099522116011\"");
        assert_eq!(TokenName::new(0).to_string(), "#0");
        assert_eq!(TokenName::from_exact("usd").unwrap().to_string(), "usd");
        for bad in ["\"#1099522116011\"", "\"#0\"", "\"#10488235\""] {
            assert!(psio::from_json::<TokenName>(bad).is_err(), "{bad}");
        }
        // The code is not an account's number.
        assert_ne!(
            TokenName::from_exact("psi").unwrap().value,
            "psi".parse::<crate::AccountNumber>().unwrap().value
        );
    }
}
