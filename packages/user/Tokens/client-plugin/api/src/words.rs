//! WORDS SOMEBODY ELSE REGISTERED, AS THE WALLET SHOWS THEM
//! (gofractally/psibase#2848, #2987): a token's display name, its
//! description and the words on its coin's rim (its issuer's: the token
//! service's `describe`), and a trustee's name for a kind of account it
//! keeps (`nameKind`).
//!
//! They are DATA, read from the token service; nobody's code is run to
//! show them. And they are UNTRUSTED: whoever issues a token writes what
//! it likes within the service's bounds. So:
//!
//! - NONE OF THEM IS AN IDENTITY. A view shows them as text BESIDE the
//!   token's unique name, or the trustee's account name, never in its
//!   place and never as an account.
//! - WHAT IS SHOWN IS HELD TO THE WALLET'S OWN RULE, HERE ([`shown`]),
//!   whatever the service let through: the service holds a text to its
//!   length and to one line, and says that how it is shown is the showing
//!   program's to decide.
//!
//! THE RULE. A text that is longer than its bound, or that is not one
//! line, is not what the service keeps: nothing of it is shown. From the
//! rest, two classes of character are TAKEN OUT before anything is shown:
//!
//! - [`turns`]: the marks that turn the direction of writing (U+061C,
//!   U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069). Left in, a
//!   name could re-order the wallet's own text around it, the unique
//!   name beside it included.
//! - [`undrawn`]: characters that draw nothing (the zero-width ones,
//!   U+FEFF, the fillers, the variation selectors and tags: what Unicode
//!   calls default-ignorable, and the blank Braille pattern U+2800). Left
//!   in, a name could look empty, or look like another while being other
//!   bytes.
//!
//! Then spaces at either end go. What is left may be empty: nothing is
//! shown, as if nothing had been registered.
//!
//! WHAT THAT COSTS, KNOWINGLY: a picture made of several joined by
//! U+200D falls apart into its parts, a picture asked for in colour by
//! U+FE0F is drawn as the font draws it, and a script that spells with
//! U+200C or U+200D loses that mark. A display name is a courtesy beside
//! the unique name; the unique name is not touched by any of this.

/// The most bytes of a token's display name (the service's bound).
pub const MAX_DISPLAY_NAME: usize = 32;
/// The most characters of a token's description, and the most bytes
/// they may take (the service's bounds: both are held).
pub const MAX_DESCRIPTION_CHARS: usize = 60;
pub const MAX_DESCRIPTION: usize = 4 * MAX_DESCRIPTION_CHARS;
/// The most bytes of the words on a coin's rim (the service's bound).
pub const MAX_RIM: usize = 16;
/// The most bytes of a trustee's name for a kind of account (the
/// service's bound).
pub const MAX_KIND_NAME: usize = 24;

/// A mark that turns the direction of writing: the Arabic letter mark,
/// the left-to-right and right-to-left marks, the embeddings and
/// overrides with their end, and the isolates with theirs.
pub fn turns(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// A character that draws nothing where it stands: Unicode's
/// default-ignorable code points that are not [`turns`] (the soft
/// hyphen, the joiners and the zero-width space, the word joiner and the
/// invisible operators, U+FEFF, the fillers, the variation selectors,
/// the tags, and the format marks of shorthand and of music), and the
/// blank Braille pattern.
pub fn undrawn(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200D}'
            | '\u{2060}'..='\u{2065}'
            | '\u{206A}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Whether a text is one line, as the service holds it: no control
/// character (U+0000 to U+001F, U+007F to U+009F) and neither of the
/// two separators that end a line or a paragraph (U+2028, U+2029).
pub fn one_line(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
}

/// A REGISTERED TEXT AS THE WALLET SHOWS IT (the module's head): empty
/// where it is over `most` bytes or `most_chars` characters or is not
/// one line; else the text without the characters of [`turns`] and
/// [`undrawn`] and without spaces at either end. Empty: nothing is
/// shown.
pub fn shown(text: &str, most: usize, most_chars: usize) -> String {
    if text.len() > most || !one_line(text) || text.chars().count() > most_chars {
        return String::new();
    }
    text.chars()
        .filter(|c| !turns(*c) && !undrawn(*c))
        .collect::<String>()
        .trim()
        .to_string()
}

/// A token's display name as shown.
pub fn display_name(text: &str) -> String {
    shown(text, MAX_DISPLAY_NAME, MAX_DISPLAY_NAME)
}

/// A token's description as shown.
pub fn description(text: &str) -> String {
    shown(text, MAX_DESCRIPTION, MAX_DESCRIPTION_CHARS)
}

/// The words on a coin's rim as shown.
pub fn rim(text: &str) -> String {
    shown(text, MAX_RIM, MAX_RIM)
}

/// A trustee's name for a kind of account as shown.
pub fn kind_name(text: &str) -> String {
    shown(text, MAX_KIND_NAME, MAX_KIND_NAME)
}
