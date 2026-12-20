//! What a name's own letters add to its length's price.

use crate::fixed::{log2, power, ratio, times, ONE};
use psibase_names::{is_account_name, model_weight, MAX_ACCOUNT_NAME_LENGTH};

/// The most letters a name has.
pub const LETTERS_MOST: usize = MAX_ACCOUNT_NAME_LENGTH as usize;

/// The letters of a name, the hyphen first.
const LETTERS: &[u8; 37] = b"-0123456789abcdefghijklmnopqrstuvwxyz";

/// The numbers of the rule that are not a length's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    /// Names of this many letters and of more share one price.
    pub shared_from: u8,
    /// A name's likeliness is raised to this power.
    pub likeliness_power: u8,
    /// In the shared length a longer name's letters count for less, by
    /// (`shared_from` / its letters) to this power.
    pub length_power: u8,
}

impl Rule {
    /// The owner's power of 3; names of 8 letters and more share a price,
    /// and a longer name's letters count for less in proportion (both
    /// proposed).
    pub const PROPOSED: Rule = Rule {
        shared_from: 8,
        likeliness_power: 3,
        length_power: 1,
    };

    /// Whether the numbers can be used: a shared length that some name has.
    pub const fn valid(&self) -> bool {
        self.shared_from >= 1 && self.shared_from as usize <= LETTERS_MOST
    }

    /// The length a name of `letters` letters is sold with: its own, or
    /// the shared one.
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
/// None: not an account name.
pub const fn bits(name: &str) -> Option<u64> {
    if !is_account_name(name) {
        return None;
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
    Some(sum)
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
pub const fn fewest_and_most(letters: usize) -> (u64, u64) {
    ENDS[letters - 1]
}

/// The two ends of the scale a name of `letters` letters is measured on:
/// the fewest and the most bits A LETTER among the names that share its
/// price, in Q32. A length with its own price has its own two; the shared
/// length has one pair for all its lengths.
pub const fn ends(rule: &Rule, letters: usize) -> (u64, u64) {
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
/// among the names that share its price, 0 for the most. None: not an
/// account name.
pub const fn likeliness(rule: &Rule, name: &str) -> Option<u64> {
    match bits(name) {
        Some(sum) => Some(between(ends(rule, name.len()), sum / name.len() as u64)),
        None => None,
    }
}

/// How much of a name's likeliness its length lets through, in Q32: all
/// of it in a length with its own price and for the shortest names of
/// the shared length, less for each letter more.
pub const fn shortness(rule: &Rule, letters: usize) -> u64 {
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
pub const fn most_added(rule: &Rule, letters: usize) -> u64 {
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

/// WHAT A NAME ADDS to its length's price, in Q32, from 0 (nothing) to 1
/// (as much again): its likeliness to the rule's power, times its
/// shortness, set against the most any name sharing its price comes to.
/// A single letter adds nothing: each is one of 36, all alike. None: not
/// an account name.
pub const fn adds(rule: &Rule, name: &str) -> Option<u64> {
    let Some(likely) = likeliness(rule, name) else {
        return None;
    };
    if name.len() == 1 {
        return Some(0);
    }
    let value = times(
        power(likely, rule.likeliness_power),
        shortness(rule, name.len()),
    );
    let top = most_added(rule, name.len());
    Some(if top == 0 || value >= top {
        if value == 0 {
            0
        } else {
            ONE
        }
    } else {
        ratio(value, top)
    })
}

/// A NAME'S PRICE: its length's price `base` and what its letters add
/// (`added`, Q32 from [`adds`]), rounded down. No more than 64 bits hold.
pub const fn priced(base: u64, added: u64) -> u64 {
    let out = base as u128 + ((base as u128 * added as u128) >> 32);
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}
