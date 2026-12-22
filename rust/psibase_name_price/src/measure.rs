//! What a name's own letters add to its band's price.

use crate::fixed::{log2, power, ratio, times, ONE};
use crate::{Error, Place};
use psibase_names::{is_account_name, model_weight, MAX_ACCOUNT_NAME_LENGTH};

/// The most letters a name has.
pub const LETTERS_MOST: usize = MAX_ACCOUNT_NAME_LENGTH as usize;

/// The letters of a name, the hyphen first.
const LETTERS: &[u8; 37] = b"-0123456789abcdefghijklmnopqrstuvwxyz";

/// The numbers of the letters' part of the rule. One that
/// [`Rule::check`] refuses is given to no other function here: every
/// public call checks the settings first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    /// Names of this many letters and of more are one band and share one
    /// price. 1 to [`LETTERS_MOST`].
    pub shared_from: u8,
    /// A name's likeliness is raised to this power.
    pub likeliness_power: u8,
    /// In the shared band a longer name's letters count for less, by
    /// (`shared_from` / its letters) to this power.
    pub length_power: u8,
}

/// The owner's power of 3 and shared length of 8; a longer name's letters
/// count for less in proportion (mine).
pub const DEFAULT_RULE: Rule = Rule {
    shared_from: 8,
    likeliness_power: 3,
    length_power: 1,
};

impl Rule {
    /// Whether the numbers can be used: a shared length that some name
    /// has. [`Error::SharedFrom`] where not.
    pub(crate) const fn check(&self) -> Result<(), Error> {
        if self.shared_from >= 1 && self.shared_from as usize <= LETTERS_MOST {
            Ok(())
        } else {
            Err(Error::SharedFrom)
        }
    }

    /// The band a name of `letters` letters is sold in: its own length,
    /// or the shared one.
    pub const fn length_of(&self, letters: usize) -> usize {
        if letters < self.shared_from as usize {
            letters
        } else {
            self.shared_from as usize
        }
    }
}

/// Where a letter stands among [`LETTERS`], counted from 1; 0 for the
/// start of a name and its end (the byte 0).
const fn place(byte: u8) -> usize {
    match byte {
        b'-' => 1,
        b'0'..=b'9' => (byte - b'0') as usize + 2,
        b'a'..=b'z' => (byte - b'a') as usize + 12,
        _ => 0,
    }
}

/// The byte at a place: the reverse of [`place`].
const fn byte_at(place: usize) -> u8 {
    if place == 0 {
        0
    } else {
        LETTERS[place - 1]
    }
}

/// `log2` of the total of the model's weights after each letter (by its
/// [`place`]), in Q32.
const LOG_TOTAL: [u64; 38] = {
    let mut out = [0; 38];
    let mut p = 0;
    while p < 38 {
        out[p] = match model_weight(byte_at(p), 0) {
            Some((_, total)) => log2(total as u64),
            None => panic!("not a letter of a name"),
        };
        p += 1;
    }
    out
};

/// The bits the coder's model gives `next` after `previous`, in Q32:
/// `log2(total / weight)`. Both are letters of a name, or 0.
const fn step(previous: u8, next: u8) -> u64 {
    match model_weight(previous, next) {
        Some((exponent, _)) => LOG_TOTAL[place(previous)] - ((exponent as u64) << 32),
        None => panic!("not a letter of a name"),
    }
}

/// The bits the account-name coder's model takes for a name, in Q32: the
/// sum over its letters and its end of `log2(1 / chance)`, where the
/// chance is the model's for that letter after the one before it. A
/// likely name takes few, a name of rare letters in rare order many.
/// [`Error::Name`]: not a spelling the account-name coder accepts.
pub(crate) const fn bits(name: &str) -> Result<u64, Error> {
    if !is_account_name(name) {
        return Err(Error::Name);
    }
    let text = name.as_bytes();
    let mut sum = 0;
    let mut previous = 0;
    let mut i = 0;
    while i <= text.len() {
        let next = if i == text.len() { 0 } else { text[i] };
        sum += step(previous, next);
        previous = next;
        i += 1;
    }
    Ok(sum)
}

/// The fewest and the most bits a name of each number of letters takes
/// (`ENDS[letters - 1]`), in Q32: over every account name of that many
/// letters, found by going letter by letter from the end.
const ENDS: [(u64, u64); LETTERS_MOST] = {
    // (cost[a][t]: what the letter at place t takes after the letter at place a.)
    let mut cost = [[0u64; 38]; 38];
    let mut a = 0;
    while a < 38 {
        let mut t = 0;
        while t < 38 {
            cost[a][t] = step(byte_at(a), byte_at(t));
            t += 1;
        }
        a += 1;
    }
    const HYPHEN: usize = 1;
    // (after[a]: the fewest and the most that the letters still to come, and the end, add after the letter at place
    // a. With none to come it is the end alone, and a name does not end in a hyphen.)
    let mut after = [(u64::MAX, 0u64); 38];
    let mut a = 2;
    while a < 38 {
        after[a] = (cost[a][0], cost[a][0]);
        a += 1;
    }
    let mut out = [(0u64, 0u64); LETTERS_MOST];
    let mut letters = 1;
    while letters <= LETTERS_MOST {
        // A name of `letters` letters: any first letter but a hyphen, then what comes after it.
        let mut least = u64::MAX;
        let mut most = 0;
        let mut t = 2;
        while t < 38 {
            if cost[0][t] + after[t].0 < least {
                least = cost[0][t] + after[t].0;
            }
            if cost[0][t] + after[t].1 > most {
                most = cost[0][t] + after[t].1;
            }
            t += 1;
        }
        out[letters - 1] = (least, most);
        // One letter more to come after each letter.
        let mut longer = [(u64::MAX, 0u64); 38];
        let mut a = 1;
        while a < 38 {
            let mut t = if a == HYPHEN { 2 } else { 1 }; // (no two hyphens together)
            while t < 38 {
                // (A hyphen with nothing to come after it would end the name.)
                if after[t].0 != u64::MAX {
                    if cost[a][t] + after[t].0 < longer[a].0 {
                        longer[a].0 = cost[a][t] + after[t].0;
                    }
                    if cost[a][t] + after[t].1 > longer[a].1 {
                        longer[a].1 = cost[a][t] + after[t].1;
                    }
                }
                t += 1;
            }
            a += 1;
        }
        after = longer;
        letters += 1;
    }
    out
};

/// The fewest and the most bits any account name of `letters` letters
/// takes, in Q32. `letters` is 1 to [`LETTERS_MOST`].
#[cfg(test)]
pub(crate) const fn fewest_and_most(letters: usize) -> (u64, u64) {
    ENDS[letters - 1]
}

/// The two ends of the scale a name of `letters` letters is measured on:
/// the fewest and the most bits A LETTER among the names that share its
/// price, in Q32. A band of one length has its own two; the shared band
/// has one pair for all its lengths.
pub(crate) const fn ends(rule: &Rule, letters: usize) -> (u64, u64) {
    let first = rule.length_of(letters);
    let last = if first < rule.shared_from as usize {
        first
    } else {
        LETTERS_MOST
    };
    let mut fewest = u64::MAX;
    let mut most = 0;
    let mut l = first;
    while l <= last {
        let (least, top) = ENDS[l - 1];
        if least / (l as u64) < fewest {
            fewest = least / l as u64;
        }
        if top / (l as u64) > most {
            most = top / l as u64;
        }
        l += 1;
    }
    (fewest, most)
}

/// Where `a_letter` (bits a letter, Q32) lies between the two ends, in
/// Q32: 0 at the most bits a letter, 1 at the fewest.
const fn between(ends: (u64, u64), a_letter: u64) -> u64 {
    let (fewest, most) = ends;
    if a_letter >= most || most <= fewest {
        0
    } else if a_letter <= fewest {
        ONE
    } else {
        ratio(most - a_letter, most - fewest)
    }
}

/// How likely a name is by its bits a letter, in Q32: 1 for the fewest
/// among the names that share its price, 0 for the most.
pub(crate) const fn likeliness(rule: &Rule, name: &str) -> Result<u64, Error> {
    let sum = tri!(bits(name));
    Ok(between(ends(rule, name.len()), sum / name.len() as u64))
}

/// How much of a name's likeliness its length lets through, in Q32: all
/// of it in a band of one length and for the shortest names of the shared
/// band, less for each letter more.
pub(crate) const fn shortness(rule: &Rule, letters: usize) -> u64 {
    if letters <= rule.shared_from as usize {
        ONE
    } else {
        power(
            ratio(rule.shared_from as u64, letters as u64),
            rule.length_power,
        )
    }
}

/// The most that likeliness to its power times shortness comes to among
/// the names that share a price with names of `letters` letters, in Q32:
/// what the name that adds the full 100% has.
pub(crate) const fn most_added(rule: &Rule, letters: usize) -> u64 {
    let first = rule.length_of(letters);
    if first < rule.shared_from as usize {
        return ONE;
    }
    let scale = ends(rule, letters);
    let mut top = 0;
    let mut l = first;
    while l <= LETTERS_MOST {
        let likely = between(scale, ENDS[l - 1].0 / l as u64);
        let value = times(power(likely, rule.likeliness_power), shortness(rule, l));
        if value > top {
            top = value;
        }
        l += 1;
    }
    top
}

/// What a name of `letters` letters and of the likeliness `likely` (Q32)
/// adds, in Q32: the one formula of [`adds`] and [`place_adds`].
const fn added(rule: &Rule, likely: u64, letters: usize) -> u64 {
    // A single letter adds nothing: each is one of 36, all alike.
    if letters == 1 {
        return 0;
    }
    let value = times(
        power(likely, rule.likeliness_power),
        shortness(rule, letters),
    );
    let top = most_added(rule, letters);
    if top == 0 || value >= top {
        if value == 0 {
            0
        } else {
            ONE
        }
    } else {
        ratio(value, top)
    }
}

/// WHAT A NAME ADDS to its band's price, in Q32, from 0 (nothing) to 1
/// (as much again): its likeliness to the rule's power, times its
/// shortness, set against the most any name sharing its price comes to.
/// A single letter adds nothing: each is one of 36, all alike.
/// [`Error::Name`]: not a spelling the account-name coder accepts.
pub(crate) const fn adds(rule: &Rule, name: &str) -> Result<u64, Error> {
    let likely = tri!(likeliness(rule, name));
    Ok(added(rule, likely, name.len()))
}

/// WHAT A NAME AT A PLACE IN A BAND ADDS, in Q32: nothing, or what a
/// name of the band's own length (the shared length in the shared band,
/// so its shortness is 1) adds at a likeliness of exactly 1/2, and of
/// exactly 1, by the formula of [`adds`]. `band` is 1 to the shared
/// length. In the band of single letters every place adds nothing.
pub(crate) const fn place_adds(rule: &Rule, place: Place, band: usize) -> u64 {
    match place {
        Place::Plain => 0,
        Place::Average => added(rule, ONE / 2, band),
        Place::Most => added(rule, ONE, band),
    }
}

/// A NAME'S PRICE: its band's standing price `price` and what its letters
/// add (`added`, Q32 from [`adds`] or [`place_adds`]), rounded down.
/// (A standing price is at most [`crate::PRICE_MOST`] and what is added
/// at most as much again, so 64 bits hold the sum.)
pub(crate) const fn priced(price: u64, added: u64) -> u64 {
    price + ((price as u128 * added as u128) >> 32) as u64
}

#[cfg(test)]
mod tests;
