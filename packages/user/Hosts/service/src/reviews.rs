//! RATINGS AND REVIEWS OF A SUBJECT (here: a host), one review for each
//! (subject, account). The same rules, limits and arithmetic as the app
//! store's (`packages/user/AppStore/service/src/lib.rs`, "Ratings and
//! reviews" of its STORE.md). Nothing in this file knows what a host is:
//! it is written to move, unchanged, into a crate both services use
//! (`../../DESIGN.md`, "Shared reviews crate").

/// The most stars of a rating; the fewest is 1.
pub const MAX_STARS: u8 = 5;
/// The most characters of a review's text.
pub const MAX_REVIEW_CHARS: usize = 1000;

/// Whether `c` may be in a review's text. A review is PLAIN text: no
/// control character but the line break, and none of the characters that
/// override or isolate the direction text is read in.
pub fn review_char_ok(c: char) -> bool {
    c == '\n' || !(c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

/// A review's text as it may be kept, or why not, in plain words. Empty
/// is allowed: a rating needs no words.
pub fn review_text_ok(text: &str) -> Result<(), &'static str> {
    if text.chars().count() > MAX_REVIEW_CHARS {
        return Err("A review is at most 1,000 characters");
    }
    if !text.chars().all(review_char_ok) {
        return Err("A review is plain text: it has a character that cannot be shown");
    }
    if text != text.trim() {
        return Err("A review does not begin or end with a space");
    }
    Ok(())
}

/// A review's text as a person typed it, made ready to send.
pub fn review_text_typed(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string()
}

/// A rating as it may be kept, or why not.
pub fn stars_ok(stars: u8) -> Result<(), &'static str> {
    if (1..=MAX_STARS).contains(&stars) {
        Ok(())
    } else {
        Err("A rating is 1 to 5 stars")
    }
}

/// How many reviews gave each number of stars, one star first. The count,
/// the sum and the average are computed from it, never kept beside it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bars(pub [u32; 5]);

impl Bars {
    /// One more review of `stars` (1 to 5).
    pub fn count(&mut self, stars: u8) {
        self.0[(stars.clamp(1, 5) - 1) as usize] += 1;
    }
    /// One review of `stars` fewer. A counter that is already zero is a
    /// fault, and is said: it is never passed over.
    pub fn discount(&mut self, stars: u8) -> Result<(), &'static str> {
        let bar = &mut self.0[(stars.clamp(1, 5) - 1) as usize];
        *bar = bar
            .checked_sub(1)
            .ok_or("FAULT: a rating's counter would go below zero. Report this.")?;
        Ok(())
    }
    pub fn reviews(&self) -> u64 {
        self.0.iter().map(|n| *n as u64).sum()
    }
    pub fn sum(&self) -> u64 {
        self.0
            .iter()
            .zip(1u64..)
            .map(|(n, stars)| *n as u64 * stars)
            .sum()
    }
    /// The average in tenths of a star, to the nearest (45 = 4.5); 0
    /// where there is no review.
    pub fn tenths(&self) -> u32 {
        let reviews = self.reviews();
        if reviews == 0 {
            return 0;
        }
        ((self.sum() * 10 + reviews / 2) / reviews) as u32
    }
}

/// An average in tenths of a star as it is shown: "4.6"; "" for none.
pub fn average_says(tenths: u32) -> String {
    if tenths == 0 {
        String::new()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}
