//! A TOKEN'S NAME, given by its issuer, and the one rule for how a token
//! is called.
//!
//! A token is `issuer.name`. The name is ONE 64-bit number: the code of a
//! text of at most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first
//! (`psio::compress_name::name_to_number`, the coder of identifier
//! names). An issuer groups its tokens with a hyphen inside the name:
//! `bridge-a.btc-main`, `mybank.usd-savings`. A name is given once, by
//! the issuer, is unique for the issuer, and is never changed.
//!
//! THE CODE OF A NAME IS NOT AN ACCOUNT'S NUMBER: an account's name has
//! at most 24 characters and another coder (`psibase::AccountNumber`), so
//! the same text is two different numbers. Where a token's name is
//! compared with an account's, the TEXTS are compared: the name's text
//! and the account's SPELLING.
//!
//! HOW A TOKEN IS CALLED ([`label`]): a token whose name is its issuer's
//! account name is called by that name alone (`psi.psi` is `psi`), so a
//! short name is held by owning the account of that name; any other
//! named token is `issuer.name`; and a token its issuer has not named is
//! `issuer.#number`.
//!
//! THE ISSUER IN A LABEL IS THE ACCOUNT'S SPELLING, which is not always
//! the text of its number: an account whose name does not fit its number
//! is HASHED, the text of its number is `#` and 13 characters, and its
//! spelling is kept in its Accounts row. Whoever SHOWS a label gives
//! [`label`] the spelling (asked where the rows are); whoever has only the
//! number gives its text, and the label then names the issuer as `#...`,
//! which [`typed`] reads back as that number's text. An account is never
//! COMPARED by either text: [`is_issuers`] takes numbers. Nothing here
//! asks for a spelling or turns one into a number: this crate has no
//! chain dependency.
//!
//! THE CHAIN KEEPS ONLY THE CODE OF A NAME: `SetName` and `CreateNamed`
//! refuse a number that is not the exact code of a text
//! ([`TokenName::is_code`]: 0, or a number whose text does not encode back
//! to it), with "not a token name". So no stored name is without its text,
//! and no two stored numbers read as one text. Whoever makes a name from
//! text makes it with the coder, which gives a name's exact code or
//! nothing. (A reader still shows a number that is no name's code as an
//! unnamed token: [`label`] does not trust what it is handed.)
//!
//! TWO TYPES ARE CALLED `TokenName`, with one coder and one number. THIS
//! crate's [`TokenName`] (`tokens_core::name::TokenName`) is the rules'
//! and the wallet's, inside the Tokens package: made from text with
//! [`TokenName::parse`], shown with [`TokenName::text`]. The SDK's
//! `psibase::services::token_types::TokenName` is what an action, a row
//! and a query carry, and what every other service has: made from text
//! with its `from_exact`, shown with its `text`. Neither is the other;
//! what passes between them is the number.

/// The longest name, in characters.
pub const MAX_NAME: usize = 18;

/// The longest text of an issuer's account, in characters: an account's
/// spelling has at most 24 (`psibase::MAX_ACCOUNT_NAME_LENGTH`), and a
/// sub-account's is that with `+` and its number, at most `+255`: 4 more.
/// (The text of a hashed account's NUMBER is shorter: `#`, 13 characters
/// and the same suffix. This crate has no chain dependency: the plugin's
/// tests hold the number to `psibase`'s.)
pub const MAX_ISSUER: usize = 24 + 4;

/// THE LONGEST LABEL A TOKEN CAN HAVE, and so the longest text that can
/// name a token ([`typed`]), in characters: the longest issuer, the dot
/// and the longest name: 28 + 1 + 18 = 47. (`issuer.#number` is shorter:
/// 28 + 2 + a number's 10 digits = 40.) THE ONE BOUND of a typed token's
/// length: whoever bounds what a person or a link gives for a token
/// bounds it by this, and refuses longer text instead of cutting it.
pub const MAX_LABEL: usize = MAX_ISSUER + 1 + MAX_NAME;

/// A token's name: the code of its text. Never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenName(u64);

impl TokenName {
    /// The name a text is. `None`: not a name (empty, longer than 18
    /// characters, a character other than `a`-`z`, `0`-`9`, `-`, a digit
    /// or a hyphen first, two hyphens in a row, or a text of 12 to 18
    /// characters whose code does not fit 64 bits).
    pub fn parse(text: &str) -> Option<TokenName> {
        TokenName::from_number(psio::compress_name::name_to_number(text))
    }
    /// A name from its number, as an action or a row carries it. `None`:
    /// 0, which is no name. (Whether the number is a text's code is not
    /// asked here: [`TokenName::text`].)
    pub const fn from_number(number: u64) -> Option<TokenName> {
        if number == 0 {
            None
        } else {
            Some(TokenName(number))
        }
    }
    /// The name's number: what is stored and sent.
    pub const fn number(&self) -> u64 {
        self.0
    }
    /// WHETHER THE NUMBER IS A NAME'S CODE: the text it decodes to encodes
    /// back to it, exactly. What the rules ask before a name is stored
    /// (`SetName`, `CreateNamed`).
    pub fn is_code(&self) -> bool {
        self.text().is_some()
    }
    /// The name's text. `None`: the number is the code of no name (the
    /// text it decodes to does not encode back to it).
    pub fn text(&self) -> Option<String> {
        let text = psio::compress_name::number_to_name(self.0);
        (psio::compress_name::name_to_number(&text) == self.0).then_some(text)
    }
}

/// HOW A TOKEN IS CALLED, everywhere one is shown or typed: `issuer`
/// alone where the token's name is its issuer's account name
/// (`psi.psi` is `psi`); `issuer.name` for any other name; and
/// `issuer.#number` for a token its issuer has not named (or named with
/// a number that is no name's code). `issuer`: the account's SPELLING
/// where the label is shown to a person; the text of its number names a
/// hashed issuer as `#...` (the module's words).
pub fn label(issuer: &str, name: Option<&TokenName>, id: u32) -> String {
    match name.and_then(TokenName::text) {
        Some(name) if name == issuer => name,
        Some(name) => format!("{issuer}.{name}"),
        None => format!("{issuer}.#{id}"),
    }
}

/// What a person typed to name a token ([`typed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// By its number: "7" and "#7" (`issuer` is `None`), and "alice.#7"
    /// (`issuer` is `alice`). A NUMBER WRITTEN WITH AN ISSUER names the
    /// token of that number only where that account is its issuer:
    /// whoever looks the token up checks it ([`is_issuers`]) and refuses
    /// the text otherwise ([`not_issuers`]).
    ///
    /// `issuer` is THE TEXT AS WRITTEN, here and in [`Typed::Named`]: a
    /// spelling, or the `#` text of an account's number. Which account
    /// it is, is its reader's to find (a spelling's account is the one
    /// stored under it).
    Number { id: u32, issuer: Option<String> },
    /// By its issuer's name of it: "alice.gold" is (`alice`, gold); one
    /// word, "psi", is the token of that name issued by the account of
    /// that name, (`psi`, psi).
    Named { issuer: String, name: TokenName },
}

/// Whether the token found for a typed NUMBER is the one the text names,
/// BY THE ACCOUNTS' NUMBERS: `written` is the account the number was
/// written with ([`Typed::Number`]; `None` for the number alone, which
/// names the token whoever issued it), `issuer` the token's own. (Never by
/// their texts: a hashed account is written by its spelling and recorded
/// as the `#` text of its number.)
pub fn is_issuers(written: Option<u64>, issuer: u64) -> bool {
    // (0 is no account: what was written is then no account's text.)
    written.is_none_or(|written| written != 0 && written == issuer)
}

/// What is said of `written.#id` where token `id` is another account's:
/// `called` is what that token is called ([`label`]).
pub fn not_issuers(written: &str, id: u32, called: &str) -> String {
    format!("{written}.#{id} is not a token: token {id} is {called}.")
}

/// The token a text names, by the rule of [`label`] read backwards.
/// `None`: the text has none of the forms (the number 0 is no token). The
/// issuer is not checked to be an account's name here: the reader of the
/// answer looks the token up, and finds none for an issuer that is none.
/// Nor can a number's issuer be checked here: it is given with the number
/// for the reader to check against the token's record.
pub fn typed(text: &str) -> Option<Typed> {
    let text = text.trim();
    let number = |digits: &str, issuer: Option<&str>| -> Option<Typed> {
        // (`parse` alone would take a sign; ten digits hold any u32.)
        if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        match digits.parse::<u32>() {
            Ok(id) if id != 0 => Some(Typed::Number {
                id,
                issuer: issuer.map(str::to_string),
            }),
            _ => None,
        }
    };
    // ("#7": a token's number. With a dot it is a label whose issuer is
    // written as the text of its number, "#lahl5g6q6hxia.gold": below.)
    if let Some(digits) = text.strip_prefix('#').filter(|_| !text.contains('.')) {
        return number(digits, None);
    }
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return number(text, None);
    }
    match text.rsplit_once('.') {
        // ("alice.#7": token 7, where it is alice's.)
        Some((issuer, last)) if last.starts_with('#') && !issuer.is_empty() => {
            number(&last[1..], Some(issuer))
        }
        Some((issuer, name)) if !issuer.is_empty() => Some(Typed::Named {
            issuer: issuer.to_string(),
            name: TokenName::parse(name)?,
        }),
        Some(_) => None,
        None => Some(Typed::Named {
            issuer: text.to_string(),
            name: TokenName::parse(text)?,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_written_with_an_issuer_is_that_issuers_token_only() {
        // (Accounts are numbers here: 5 issues the token.)
        // The number alone: the token, whoever issued it.
        assert!(is_issuers(None, 5));
        // Written with its issuer: that token.
        assert!(is_issuers(Some(5), 5));
        // Written with another account, or with what is no account's
        // text (0): not a token.
        assert!(!is_issuers(Some(6), 5));
        assert!(!is_issuers(Some(0), 5));
        assert!(!is_issuers(Some(0), 0));
        assert_eq!(
            not_issuers("bob", 7, "alice.gold"),
            "bob.#7 is not a token: token 7 is alice.gold."
        );
    }

    #[test]
    fn what_an_issuer_may_call_a_token() {
        for (text, ok) in [
            ("psi", true),
            ("btc-main", true),
            ("usd-savings", true),
            ("a1", true),
            ("a", true),
            ("abcdefghijk", true),
            ("", false),
            ("PSI", false),
            ("Psi", false),
            ("1psi", false),
            ("-psi", false),
            ("p--si", false),
            ("p.si", false),
            ("p si", false),
            ("p_si", false),
            // More than 18 characters.
            ("abcdefghijklmnopqrs", false),
        ] {
            assert_eq!(TokenName::parse(text).is_some(), ok, "{text:?}");
            if ok {
                // A name is its text, exactly, and its number is not 0.
                let name = TokenName::parse(text).unwrap();
                assert_ne!(name.number(), 0);
                assert_eq!(name.text().as_deref(), Some(text));
                assert_eq!(TokenName::from_number(name.number()), Some(name));
            }
        }
        // The coder is psio's, for identifier names: a name's number is the
        // one every language gives it.
        assert_eq!(
            TokenName::parse("alice").unwrap().number(),
            psio::compress_name::name_to_number("alice")
        );
        // 0 is no name.
        assert_eq!(TokenName::from_number(0), None);
    }

    /// A number that is the code of no name has no text: found by taking
    /// numbers near a name's and keeping one that does not encode back.
    #[test]
    fn a_number_that_is_no_names_code_has_no_text() {
        let gold = TokenName::parse("gold").unwrap().number();
        let stray = (1..10_000u64)
            .map(|n| gold ^ (n << 40))
            .find(|n| {
                let text = psio::compress_name::number_to_name(*n);
                psio::compress_name::name_to_number(&text) != *n
            })
            .expect("some number near a name's is no name's");
        let stray = TokenName::from_number(stray).unwrap();
        assert_eq!(stray.text(), None);
        // It is called as an unnamed token is.
        assert_eq!(label("alice", Some(&stray), 7), "alice.#7");
    }

    #[test]
    fn how_a_token_is_called() {
        let name = |text: &str| TokenName::parse(text).unwrap();
        // Named as its issuer's account: the bare name.
        assert_eq!(label("psi", Some(&name("psi")), 1), "psi");
        // Any other name: the issuer first.
        assert_eq!(
            label("bridge-a", Some(&name("btc-main")), 4),
            "bridge-a.btc-main"
        );
        assert_eq!(
            label("mybank", Some(&name("usd-savings")), 5),
            "mybank.usd-savings"
        );
        assert_eq!(label("alice", Some(&name("psi")), 6), "alice.psi");
        // Not named: its number.
        assert_eq!(label("alice", None, 7), "alice.#7");
        // An issuer whose account is a sub-account is no token's name.
        assert_eq!(label("psi+1", Some(&name("psi")), 8), "psi+1.psi");
    }

    #[test]
    fn what_a_person_types_for_a_token_is_what_it_is_called() {
        let named = |issuer: &str, name: &str| {
            Some(Typed::Named {
                issuer: issuer.to_string(),
                name: TokenName::parse(name).unwrap(),
            })
        };
        let number = |id: u32, issuer: Option<&str>| {
            Some(Typed::Number {
                id,
                issuer: issuer.map(str::to_string),
            })
        };
        assert_eq!(typed("7"), number(7, None));
        assert_eq!(typed(" #12 "), number(12, None));
        assert_eq!(typed("4294967295"), number(u32::MAX, None));
        // A number written with an issuer keeps the issuer: the token of
        // that number is named only where it is that account's.
        assert_eq!(typed("alice.#7"), number(7, Some("alice")));
        assert_eq!(typed("psi.#7"), number(7, Some("psi")));
        assert_ne!(typed("alice.#7"), typed("bob.#7"));
        assert_ne!(typed("alice.#7"), typed("#7"));
        // One word: the token of that name issued by the account of that name.
        assert_eq!(typed("psi"), named("psi", "psi"));
        assert_eq!(typed("mybank.usd-savings"), named("mybank", "usd-savings"));
        assert_eq!(typed("bridge-a.btc-main"), named("bridge-a", "btc-main"));
        // Every label is read back as the token it is the label of.
        for (issuer, name) in [("psi", "psi"), ("alice", "psi"), ("bridge-a", "btc-main")] {
            let text = label(issuer, Some(&TokenName::parse(name).unwrap()), 3);
            assert_eq!(typed(&text), named(issuer, name), "{text}");
        }
        assert_eq!(typed(&label("alice", None, 9)), number(9, Some("alice")));
        // An issuer written as the text of its number (a hashed account
        // whose spelling its writer did not have) reads back as that text:
        // "#" opens a token's number only where no dot follows.
        let hashed = "#lahl5g6q6hxia";
        assert_eq!(
            typed(&label(hashed, Some(&TokenName::parse("ta").unwrap()), 3)),
            named(hashed, "ta")
        );
        assert_eq!(typed(&label(hashed, None, 9)), number(9, Some(hashed)));
        assert_eq!(
            typed("#lahl5g6q6hxia+3.ta"),
            named("#lahl5g6q6hxia+3", "ta")
        );
        for bad in [
            "",
            "0",
            "#0",
            "#",
            "alice.#0",
            ".#7",
            "alice.#",
            "alice.#4294967296",
            "4294967296",
            "99999999999",
            "+1",
            "-1",
            "PSI",
            "alice.GOLD",
            "alice.",
            ".gold",
            "not a name",
            "alice.go ld",
        ] {
            assert_eq!(typed(bad), None, "{bad:?}");
        }
    }
}
