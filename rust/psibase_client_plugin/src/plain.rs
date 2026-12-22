//! Plain text that one app shows and somebody else wrote: a person's own
//! name for a thing, an app's name for a kind of account.
//!
//! Such a line is short, it is one line, and every character of it is
//! SHOWN: a character that is written as nothing, or that turns the text
//! around it, could make a name look empty, or look like another name.
//!
//! THIS IS A SHARED RULE: an app that keeps a person's own name for a
//! thing (a token, a contact, a folder, a device) holds it to [`line`]
//! and does not write a rule of its own, so that a name one app refuses
//! is refused by every app, for the same reason.

/// A character that is written as nothing, or that turns the text around
/// it: a zero-width space, the marks of a direction (an override, an
/// embedding, an isolate), a soft hyphen, a filler, a tag. A name that
/// held one could look empty, or read backwards.
pub fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// A character that is written only WITH another: the two joiners (an
/// emoji of several, a script that needs one) and the variation
/// selectors (an emoji's form). They pass inside a name; a name made of
/// nothing else is not one.
pub fn joins(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}')
}

/// A short line ANOTHER APP wrote, as it may be shown: the control
/// characters taken out (a line break, a tab), the spaces around it
/// dropped, and what is over `max` characters (Unicode scalar values) cut,
/// between two characters.
///
/// None, and then nothing of it is shown: a line with a character that is
/// not shown or that turns the text around it ([`hidden`]), and a line
/// with nothing in it that is shown.
pub fn line(text: &str, max: usize) -> Option<String> {
    if text.chars().any(hidden) {
        return None;
    }
    let kept: String = text.chars().filter(|c| !c.is_control()).collect();
    let mut kept = kept.trim().to_string();
    if let Some((end, _)) = kept.char_indices().nth(max) {
        kept.truncate(end);
        kept.truncate(kept.trim_end().len());
    }
    if kept.chars().all(|c| c.is_whitespace() || joins(c)) {
        return None;
    }
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_between_characters_and_its_controls_are_taken_out() {
        assert_eq!(
            line("  Auction account ", 32).as_deref(),
            Some("Auction account")
        );
        assert_eq!(
            line("Auction\naccount\t", 32).as_deref(),
            Some("Auctionaccount")
        );
        // Three bytes each: the cut is never inside one.
        assert_eq!(line(&"€".repeat(40), 32), Some("€".repeat(32)));
        // What a cut leaves at the end is not a space.
        assert_eq!(line("abc  def", 4).as_deref(), Some("abc"));
    }

    #[test]
    fn a_line_with_a_hidden_character_or_nothing_shown_is_no_line() {
        for text in [
            "",
            "   ",
            "\n",
            "\u{200D}",
            "\u{FE0F}\u{200D}",
            "Trading\u{202E}ecnalab",
            "Trading\u{200B}balance",
            "\u{FEFF}Trading",
            "Tra\u{00AD}ding",
        ] {
            assert_eq!(line(text, 32), None, "{text:?}");
        }
        // A joiner inside a line passes.
        assert!(line("\u{1F468}\u{200D}\u{1F469}", 32).is_some());
    }
}
