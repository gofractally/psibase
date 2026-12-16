//! WHAT A PERSON TYPES WHERE A NAME HAS A FORM, PUT INTO THAT FORM. Nobody is
//! asked to fix capitals, spaces or a character that is not allowed: a view
//! shows the value as it will be used, as it is typed. The pages do the
//! same in `site/js/typed.js`; the two are held to one table of cases.

use crate::MAX_CHANNEL_NAME;

/// The most characters of an account's name.
pub const MAX_ACCOUNT_NAME: usize = 18;

fn made(text: &str, most: usize, each: impl Fn(char, &str) -> Option<char>) -> String {
    let mut out = String::new();
    for typed in text.chars() {
        if let (Some(c), true) = (each(typed.to_ascii_lowercase(), &out), out.len() < most) {
            out.push(c);
        }
    }
    out
}

/// A channel's name: lower-case letters, digits and hyphens, beginning with
/// a letter or digit. Capitals become lower-case; a space or an underscore
/// becomes a hyphen; hyphens never repeat; anything else (a leading `#`
/// too) is dropped; nothing is kept past the limit.
pub fn channel_name(text: &str) -> String {
    made(text, MAX_CHANNEL_NAME, |c, out| match c {
        'a'..='z' | '0'..='9' => Some(c),
        ' ' | '_' | '-' if !out.is_empty() && !out.ends_with('-') => Some('-'),
        _ => None,
    })
}

/// An account's name: lower-case letters, digits and hyphens, beginning
/// with a letter. Capitals become lower-case; spaces, a leading `@` and
/// anything else not allowed are dropped; nothing is kept past the limit.
pub fn account_name(text: &str) -> String {
    made(text, MAX_ACCOUNT_NAME, |c, out| match c {
        'a'..='z' => Some(c),
        '0'..='9' | '-' if !out.is_empty() => Some(c),
        _ => None,
    })
}

/// A name as it is used once the person is done typing: no hyphen left
/// hanging at its end.
pub fn done(text: &str) -> &str {
    text.trim_end_matches('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    // (The rows of tests/typed.test.cjs, which holds the pages' conversion to the same.)
    #[test]
    fn a_channel_s_name_is_put_in_its_form() {
        for (typed, shown) in [
            ("My New Channel!", "my-new-channel"),
            ("My ", "my-"),
            ("My  ", "my-"),
            ("my_new", "my-new"),
            ("my - _ new", "my-new"),
            ("#general", "general"),
            ("-dev", "dev"),
            (" dev", "dev"),
            ("Design 2", "design-2"),
            ("2fast", "2fast"),
            ("café", "caf"),
            ("a/b\\c..d", "abcd"),
            ("../x", "x"),
            ("", ""),
            ("!!!", ""),
        ] {
            assert_eq!(channel_name(typed), shown, "typed {typed:?}");
        }
        assert_eq!(channel_name(&"x".repeat(40)), "x".repeat(MAX_CHANNEL_NAME));
        assert_eq!(
            channel_name(&"a ".repeat(40)),
            "a-".repeat(MAX_CHANNEL_NAME / 2)
        );
        assert_eq!(done(&channel_name("My New ")), "my-new");
    }

    #[test]
    fn an_account_s_name_is_put_in_its_form() {
        for (typed, shown) in [
            ("@Alice", "alice"),
            ("  CarolJens ", "caroljens"),
            ("carol jens", "caroljens"),
            ("a-1", "a-1"),
            ("1alice", "alice"),
            ("-alice", "alice"),
            ("alice_b", "aliceb"),
            ("alice@network", "alicenetwork"),
            ("a/b", "ab"),
            ("", ""),
            ("@", ""),
        ] {
            assert_eq!(account_name(typed), shown, "typed {typed:?}");
        }
        assert_eq!(account_name(&"y".repeat(30)), "y".repeat(MAX_ACCOUNT_NAME));
    }
}
