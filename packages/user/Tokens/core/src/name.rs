//! A TOKEN'S NAME, given by its issuer, and the one rule for how a token
//! is called.
//!
//! An issuer names a token it issued with a `name` (1 to 6 of `A-Z` and
//! `0-9`, a letter first) and, if it wants, a `group` (1 to 12 of `a-z`
//! and `0-9`, a letter first): a qualifier of the issuer's own choosing,
//! which is how one issuer holds the same name twice (a bridge puts the
//! network a token came from there). The pair is unique for the issuer.
//! A name is given once and never changed.
//!
//! A token is called `issuer.group.name`, `issuer.name` with no group,
//! and `issuer.#number` while its issuer has not named it. A symbol the
//! chain registered for the token is shown in its place, with the
//! issuer's name of it one press away.

/// The longest name and the longest group, in characters.
pub const MAX_NAME: usize = 6;
pub const MAX_GROUP: usize = 12;

/// A name and its group, as fixed bytes padded with zeros (no heap: the
/// rules hold it by value).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenName {
    pub group: [u8; MAX_GROUP],
    pub name: [u8; MAX_NAME],
}

fn fill<const N: usize>(text: &str, letter: fn(u8) -> bool, may_be_empty: bool) -> Option<[u8; N]> {
    let bytes = text.as_bytes();
    if bytes.len() > N || (bytes.is_empty() && !may_be_empty) {
        return None;
    }
    if let Some(first) = bytes.first() {
        if !letter(*first) || !bytes.iter().all(|b| letter(*b) || b.is_ascii_digit()) {
            return None;
        }
    }
    let mut out = [0u8; N];
    for (to, from) in out.iter_mut().zip(bytes) {
        *to = *from;
    }
    Some(out)
}

fn text(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    // (Only ASCII is ever stored.)
    core::str::from_utf8(&bytes[..end]).unwrap_or("")
}

impl TokenName {
    /// `None`: not a name an issuer may give.
    pub fn parse(group: &str, name: &str) -> Option<TokenName> {
        Some(TokenName {
            group: fill(group, |b| b.is_ascii_lowercase(), true)?,
            name: fill(name, |b| b.is_ascii_uppercase(), false)?,
        })
    }
    /// As two numbers (the group, the name), for an event's bytes; a
    /// name is never 0, so `(0, 0)` is free to mean none.
    pub fn numbers(&self) -> (u128, u64) {
        let (mut g, mut n) = ([0u8; 16], [0u8; 8]);
        for (to, from) in g.iter_mut().zip(&self.group) {
            *to = *from;
        }
        for (to, from) in n.iter_mut().zip(&self.name) {
            *to = *from;
        }
        (u128::from_le_bytes(g), u64::from_le_bytes(n))
    }
    /// `None`: not the numbers of a name.
    pub fn from_numbers(group: u128, name: u64) -> Option<TokenName> {
        let (g, n) = (group.to_le_bytes(), name.to_le_bytes());
        if g[MAX_GROUP..].iter().any(|b| *b != 0) || n[MAX_NAME..].iter().any(|b| *b != 0) {
            return None;
        }
        let made = TokenName::parse(text(&g[..MAX_GROUP]), text(&n[..MAX_NAME]))?;
        // (Nothing after the first zero.)
        (made.numbers() == (group, name)).then_some(made)
    }
    pub fn group(&self) -> &str {
        text(&self.group)
    }
    pub fn name(&self) -> &str {
        text(&self.name)
    }
}

/// THE ISSUER'S NAME OF A TOKEN, whole: `bridge.open.PSI`, `alice.GOLD`,
/// or `alice.#7` for a token its issuer has not named.
pub fn issuer_name(issuer: &str, name: Option<&TokenName>, id: u32) -> String {
    match name {
        Some(n) if n.group().is_empty() => format!("{issuer}.{}", n.name()),
        Some(n) => format!("{issuer}.{}.{}", n.group(), n.name()),
        None => format!("{issuer}.#{id}"),
    }
}

/// HOW A TOKEN IS CALLED: the symbol registered for it on this chain, in
/// capitals, or else its issuer's name of it. (Where the symbol is
/// shown, the issuer's name is shown beside it on request.)
pub fn label(symbol: &str, issuer: &str, name: Option<&TokenName>, id: u32) -> String {
    if symbol.is_empty() {
        issuer_name(issuer, name, id)
    } else {
        symbol.to_ascii_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_issuer_may_call_a_token() {
        for (group, name, ok) in [
            ("", "PSI", true),
            ("open", "PSI", true),
            ("closed", "PSI", true),
            ("net2", "A1", true),
            ("abcdefghijkl", "ABCDEF", true),
            ("", "", false),
            ("", "ABCDEFG", false),
            ("abcdefghijklm", "PSI", false),
            ("", "psi", false),
            ("", "1PSI", false),
            ("Open", "PSI", false),
            ("1open", "PSI", false),
            ("open.x", "PSI", false),
            ("open-x", "PSI", false),
            ("", "P.I", false),
            ("", "P I", false),
        ] {
            assert_eq!(
                TokenName::parse(group, name).is_some(),
                ok,
                "{group:?} {name:?}"
            );
        }
        let n = TokenName::parse("open", "PSI").unwrap();
        assert_eq!((n.group(), n.name()), ("open", "PSI"));
        let (g, m) = n.numbers();
        assert_eq!(TokenName::from_numbers(g, m), Some(n));
        assert_eq!(TokenName::from_numbers(0, 0), None);
        assert_eq!(TokenName::from_numbers(g | 1 << 100, m), None);
        assert_eq!(TokenName::from_numbers(g, m | 0x41 << 40), None);
    }

    #[test]
    fn how_a_token_is_called() {
        let open = TokenName::parse("open", "PSI").unwrap();
        let plain = TokenName::parse("", "GOLD").unwrap();
        assert_eq!(issuer_name("bridge", Some(&open), 4), "bridge.open.PSI");
        assert_eq!(issuer_name("alice", Some(&plain), 5), "alice.GOLD");
        assert_eq!(issuer_name("alice", None, 7), "alice.#7");
        assert_eq!(label("", "bridge", Some(&open), 4), "bridge.open.PSI");
        assert_eq!(label("psi", "bridge", Some(&open), 4), "PSI");
        assert_eq!(label("", "alice", None, 7), "alice.#7");
    }
}
