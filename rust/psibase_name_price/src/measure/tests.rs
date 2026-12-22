//! The letters' whole numbers against the rule worked in floating point,
//! against every name of the short lengths, and against the figures of
//! the design's mock (`tests/mock.json`, taken from the mock's own code
//! with its settings as proposed). The exact numbers are held by the
//! shared vectors, which a model written apart from this crate makes
//! (`tests/vectors.rs`).

use super::*;
use crate::{quote, Row, DEFAULT_SETTINGS};
use serde_json::Value;

const RULE: Rule = DEFAULT_RULE;

/// The name of each length that takes the fewest bits, and the one that
/// takes the most, as the mock found them (its search was checked against
/// every ending of the short lengths).
const FEWEST: [&str; 24] = [
    "s",
    "ma",
    "ang",
    "mang",
    "shang",
    "manang",
    "shanang",
    "mananang",
    "shananang",
    "manananang",
    "shanananang",
    "mananananang",
    "shananananang",
    "man12000000000",
    "man120000000000",
    "man1200000000000",
    "man12000000000000",
    "man120000000000000",
    "man1200000000000000",
    "man12000000000000000",
    "man120000000000000000",
    "man1200000000000000000",
    "man12000000000000000000",
    "man120000000000000000000",
];
const MOST: [&str; 24] = [
    "9",
    "9j",
    "9lj",
    "9u5j",
    "9wv9j",
    "9u6u5j",
    "9lq6u5j",
    "9u6u6u5j",
    "9lq6u6u5j",
    "9u6u6u6u5j",
    "9lq6u6u6u5j",
    "9u6u6u6u6u5j",
    "9lq6u6u6u6u5j",
    "9u6u6u6u6u6u5j",
    "9lq6u6u6u6u6u5j",
    "9u6u6u6u6u6u6u5j",
    "9lq6u6u6u6u6u6u5j",
    "9u6u6u6u6u6u6u6u5j",
    "9lq6u6u6u6u6u6u6u5j",
    "9u6u6u6u6u6u6u6u6u5j",
    "9lq6u6u6u6u6u6u6u6u5j",
    "9u6u6u6u6u6u6u6u6u6u5j",
    "9lq6u6u6u6u6u6u6u6u6u5j",
    "9u6u6u6u6u6u6u6u6u6u6u5j",
];

fn q(value: u64) -> f64 {
    value as f64 / ONE as f64
}

fn close(got: f64, want: f64, within: f64) -> bool {
    (got - want).abs() <= within * want.abs().max(1.0)
}

// ---------- the rule in floating point, written from its words ----------

/// The bits the model takes for a name: for each letter and the end,
/// log2 of the total over the weight.
fn bits_f(name: &str) -> f64 {
    let mut previous = 0;
    let mut sum = 0.0;
    for next in name.bytes().chain([0]) {
        let (exponent, total) = model_weight(previous, next).unwrap();
        sum += (total as f64 / (1u64 << exponent) as f64).log2();
        previous = next;
    }
    sum
}

/// The fewest and the most bits a letter among the names that share a
/// price with names of `letters` letters, from the two names of each
/// length.
fn ends_f(letters: usize) -> (f64, f64) {
    let shared = RULE.shared_from as usize;
    let lengths = if letters < shared {
        letters..=letters
    } else {
        shared..=24
    };
    let mut ends = (f64::MAX, 0f64);
    for l in lengths {
        ends.0 = ends.0.min(bits_f(FEWEST[l - 1]) / l as f64);
        ends.1 = ends.1.max(bits_f(MOST[l - 1]) / l as f64);
    }
    ends
}

fn likeliness_f(name: &str) -> f64 {
    let (fewest, most) = ends_f(name.len());
    ((most - bits_f(name) / name.len() as f64) / (most - fewest)).clamp(0.0, 1.0)
}

fn shortness_f(letters: usize) -> f64 {
    let shared = RULE.shared_from as f64;
    if letters as f64 <= shared {
        1.0
    } else {
        (shared / letters as f64).powi(RULE.length_power as i32)
    }
}

/// The most that likeliness to its power times shortness comes to in the
/// shared band.
fn top_f() -> f64 {
    (RULE.shared_from as usize..=24)
        .map(|l| likeliness_f(FEWEST[l - 1]).powi(RULE.likeliness_power as i32) * shortness_f(l))
        .fold(0.0, f64::max)
}

fn adds_f(name: &str) -> f64 {
    if name.len() == 1 {
        return 0.0;
    }
    let top = if name.len() < RULE.shared_from as usize {
        1.0
    } else {
        top_f()
    };
    (likeliness_f(name).powi(RULE.likeliness_power as i32) * shortness_f(name.len()) / top).min(1.0)
}

/// Names of every kind: the mock's, the two ends of every length, and
/// some made by rule so that every letter and length comes up.
fn names() -> Vec<String> {
    let mut out: Vec<String> = [
        "s",
        "a",
        "q",
        "9",
        "ex",
        "qx",
        "ma",
        "9j",
        "ang",
        "dan",
        "bob",
        "btc",
        "xqx",
        "9lj",
        "john",
        "alice",
        "qzxjv",
        "wallet",
        "michael",
        "bitcoin",
        "satoshi",
        "mananang",
        "alphabet",
        "exchange",
        "x7q9z2k8",
        "9c6u6u5j",
        "9u6u6u5j",
        "blacksmith",
        "sunflower-garden",
        "alphabet4434344343543524",
        "qqqqqqqqqqqqqqqqqqqqqqqq",
        "x7q9z2k8v4j6w3p5y1b0h9f8",
        "9u6u6u6u6u6u6u6u6u6u6u5j",
        "man120000000000000000000",
        "a-b",
        "x9-z",
        "a-b-c-d-e-f-g-h-i-j-k-l",
        "psibase",
        "wallet-fan",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    out.extend(FEWEST.iter().chain(MOST.iter()).map(|s| s.to_string()));
    // (A fixed sequence, so a failure can be found again.)
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for i in 0..3_000 {
        let letters = 1 + i % 24;
        let mut name = String::new();
        while name.len() < letters {
            let c = LETTERS[(next() % 37) as usize] as char;
            let edge = name.is_empty() || name.len() == letters - 1;
            if c == '-' && (edge || name.ends_with('-')) {
                continue;
            }
            name.push(c);
        }
        out.push(name);
    }
    out
}

#[test]
fn bits_are_the_models() {
    for name in names() {
        let got = q(bits(&name).unwrap());
        assert!(
            close(got, bits_f(&name), 1e-8),
            "{name}: {got} {}",
            bits_f(&name)
        );
    }
    for not_a_name in [
        "",
        "-a",
        "a-",
        "a--b",
        "A",
        "a_b",
        "a.b",
        "alice+1",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert_eq!(bits(not_a_name), Err(Error::Name), "{not_a_name}");
        assert_eq!(
            likeliness(&RULE, not_a_name),
            Err(Error::Name),
            "{not_a_name}"
        );
        assert_eq!(adds(&RULE, not_a_name), Err(Error::Name), "{not_a_name}");
    }
}

#[test]
fn each_lengths_two_ends_are_the_names_the_mock_found() {
    for letters in 1..=24 {
        let (fewest, most) = fewest_and_most(letters);
        assert_eq!(bits(FEWEST[letters - 1]), Ok(fewest), "{letters}");
        assert_eq!(bits(MOST[letters - 1]), Ok(most), "{letters}");
        assert_eq!(FEWEST[letters - 1].len(), letters);
        assert_eq!(MOST[letters - 1].len(), letters);
    }
}

/// Every account name of one to four letters (1,822,212 of them): none
/// takes fewer bits than its length's fewest or more than its most.
#[test]
fn no_short_name_is_past_its_lengths_ends() {
    fn walk(name: &mut String, left: usize, seen: &mut [(u64, u64, u64); 4]) {
        if !name.is_empty() && !name.ends_with('-') {
            let sum = bits(name).unwrap();
            let at = &mut seen[name.len() - 1];
            *at = (at.0.min(sum), at.1.max(sum), at.2 + 1);
        }
        if left == 0 {
            return;
        }
        for &c in LETTERS {
            if c == b'-' && (name.is_empty() || name.ends_with('-')) {
                continue;
            }
            name.push(c as char);
            walk(name, left - 1, seen);
            name.pop();
        }
    }
    let mut seen = [(u64::MAX, 0, 0); 4];
    walk(&mut String::new(), 4, &mut seen);
    assert_eq!(seen.map(|s| s.2), [36, 1_296, 47_952, 1_772_928]);
    for letters in 1..=4 {
        assert_eq!(
            (seen[letters - 1].0, seen[letters - 1].1),
            fewest_and_most(letters),
            "{letters}"
        );
    }
}

#[test]
fn what_a_name_adds_is_the_rule() {
    for name in names() {
        let (fewest, most) = ends(&RULE, name.len());
        let (fewest_f, most_f) = ends_f(name.len());
        assert!(
            close(q(fewest), fewest_f, 1e-8) && close(q(most), most_f, 1e-8),
            "{name}"
        );
        let likely = q(likeliness(&RULE, &name).unwrap());
        assert!(
            close(likely, likeliness_f(&name), 1e-7),
            "{name}: {likely} {}",
            likeliness_f(&name)
        );
        assert!(
            close(
                q(shortness(&RULE, name.len())),
                shortness_f(name.len()),
                1e-8
            ),
            "{name}"
        );
        let added = adds(&RULE, &name).unwrap();
        assert!(added <= ONE, "{name}");
        assert!(
            close(q(added), adds_f(&name), 1e-7),
            "{name}: {} {}",
            q(added),
            adds_f(&name)
        );
    }
}

#[test]
fn the_ends_add_nothing_and_everything() {
    // A band of one length: its likeliest name adds 100%, its least likely nothing.
    for letters in 2..8 {
        assert_eq!(adds(&RULE, FEWEST[letters - 1]), Ok(ONE), "{letters}");
        assert_eq!(adds(&RULE, MOST[letters - 1]), Ok(0), "{letters}");
        assert_eq!(most_added(&RULE, letters), ONE);
    }
    // The shared band: one name adds 100%, and the least likely name of all adds nothing.
    assert_eq!(adds(&RULE, "mananang"), Ok(ONE));
    assert_eq!(adds(&RULE, "9u6u6u5j"), Ok(0));
    for letters in 9..=24 {
        assert!(adds(&RULE, FEWEST[letters - 1]).unwrap() < ONE, "{letters}");
    }
    // Every single letter costs the same.
    for &c in &LETTERS[1..] {
        assert_eq!(adds(&RULE, &(c as char).to_string()), Ok(0));
    }
    // The owner's examples: a readable name adds much, the same letters with garbage after them less, garbage almost nothing.
    let percent = |name: &str| (q(adds(&RULE, name).unwrap()) * 100.0).round() as u32;
    assert_eq!(percent("bob"), 43);
    assert_eq!(percent("alphabet"), 53);
    assert_eq!(percent("alphabet4434344343543524"), 19);
    assert_eq!(percent("x7q9z2k8"), 2);
    assert_eq!(percent("x7q9z2k8v4j6w3p5y1b0h9f8"), 0);
    assert_eq!(percent("man120000000000000000000"), 39);
}

#[test]
fn a_names_price_is_its_bands_and_what_it_adds() {
    assert_eq!(priced(10_000, 0), 10_000);
    assert_eq!(priced(10_000, ONE), 20_000);
    assert_eq!(priced(10_000, ONE / 2), 15_000);
    assert_eq!(priced(3, ONE / 2), 4); // (rounded down)
    assert_eq!(priced(crate::PRICE_MOST, ONE), u64::MAX - 1);
    // bob at the three-letter opening price: 27,528.9 tokens.
    let bob = priced(193_070_000, adds(&RULE, "bob").unwrap());
    assert_eq!(bob / 10_000, 27_528, "{bob}");
}

/// THE FAULT it keeps out: a price put together another way than from the
/// band's standing price and what the letters add. `quote` is the one way
/// out of this crate, and it is these two functions.
#[test]
fn a_quote_is_the_standing_price_and_what_the_letters_add() {
    for name in names() {
        let band = RULE.length_of(name.len());
        let row = Row {
            began: 0,
            sold: 0,
            price: DEFAULT_SETTINGS.bands[band - 1].start,
        };
        let (quote, same) = quote(&DEFAULT_SETTINGS, row, &name, 0).unwrap();
        assert_eq!(same, row, "{name}");
        assert_eq!(quote.band as usize, band, "{name}");
        assert_eq!(quote.base, row.price, "{name}");
        assert_eq!(
            quote.total,
            priced(row.price, adds(&RULE, &name).unwrap()),
            "{name}"
        );
        assert_eq!(quote.added, quote.total - quote.base, "{name}");
    }
}

/// THE FAULT it keeps out: another reading of "an average name" slipping
/// in (a likeliness of 1, or of 0), or the likeliest name being taken for
/// the cheaper end, which would move every charge that is set by a name.
#[test]
fn the_places_of_a_band() {
    use crate::Place::{Average, Most, Plain};
    for band in 1..=8 {
        assert_eq!(place_adds(&RULE, Plain, band), 0);
        // The likeliest name of the band adds as much again; a single letter adds nothing.
        assert_eq!(
            place_adds(&RULE, Most, band),
            adds(&RULE, FEWEST[band - 1]).unwrap()
        );
        assert_eq!(
            place_adds(&RULE, Most, band),
            if band == 1 { 0 } else { ONE }
        );
    }
    assert_eq!(place_adds(&RULE, Average, 1), 0);
    // Likeliness 1/2 to the power 3 is 1/8, in a band of one length against a most of 1...
    for band in 2..8 {
        assert_eq!(place_adds(&RULE, Average, band), ONE / 8);
    }
    // ...and in the shared band against the most its names come to, about 0.857.
    assert_eq!(
        place_adds(&RULE, Average, 8),
        ratio(ONE / 8, most_added(&RULE, 8))
    );
    assert!(close(
        q(place_adds(&RULE, Average, 8)),
        0.125 / top_f(),
        1e-7
    ));
    assert_eq!(place_adds(&RULE, Average, 8), 626_318_271);
    // With the power 1 it is half of the most; where every name is one band, a single letter adds nothing.
    let line = Rule {
        likeliness_power: 1,
        ..RULE
    };
    assert_eq!(
        place_adds(&line, Average, 8),
        ratio(ONE / 2, most_added(&line, 8))
    );
    let one_band = Rule {
        shared_from: 1,
        ..RULE
    };
    assert_eq!(place_adds(&one_band, Average, 1), 0);
    assert_eq!(place_adds(&one_band, Most, 1), 0);
}

#[test]
fn another_shared_length_and_other_powers() {
    // Where names share a price from 5 letters, a five-letter name is measured against every longer one too.
    let from5 = Rule {
        shared_from: 5,
        ..RULE
    };
    assert_eq!(from5.length_of(4), 4);
    assert_eq!(from5.length_of(5), 5);
    assert_eq!(from5.length_of(24), 5);
    assert_eq!(ends(&from5, 5), ends(&from5, 24));
    assert!(ends(&from5, 5).0 < ends(&RULE, 5).0);
    assert_eq!(shortness(&from5, 10), ONE / 2);
    // With the power of length 0 a long name is not cheaper for being long.
    let flat = Rule {
        length_power: 0,
        ..RULE
    };
    assert_eq!(shortness(&flat, 24), ONE);
    assert_eq!(adds(&flat, "man120000000000000000000"), Ok(ONE));
    // With the power of likeliness 1 the price is a straight line in the bits a letter.
    let line = Rule {
        likeliness_power: 1,
        ..RULE
    };
    assert_eq!(adds(&line, "bob"), likeliness(&line, "bob"));
}

// ---------- the mock's figures ----------

fn mock() -> Value {
    serde_json::from_str(include_str!("../../tests/mock.json")).unwrap()
}

fn f(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

#[test]
fn the_mocks_names() {
    let v = mock();
    assert_eq!(
        (
            f(&v["settings"]["pool"]),
            f(&v["settings"]["cpx"]),
            f(&v["settings"]["len"])
        ),
        (8.0, 3.0, 1.0)
    );
    let names = v["names"].as_object().unwrap();
    assert_eq!(names.len(), 36);
    for (name, want) in names {
        assert_eq!(name.len() as f64, f(&want["letters"]));
        assert!(
            close(q(bits(name).unwrap()), f(&want["bits"]), 1e-8),
            "{name}"
        );
        assert!(
            close(q(shortness(&RULE, name.len())), f(&want["shortness"]), 1e-8),
            "{name}"
        );
        // (The mock keeps each length's two ends to three decimal places, so its likeliness is that coarse.)
        assert!(
            (q(likeliness(&RULE, name).unwrap()) - f(&want["likeliness"])).abs() < 2e-4,
            "{name}"
        );
        assert!(
            (q(adds(&RULE, name).unwrap()) - f(&want["adds"])).abs() < 5e-4,
            "{name}: {} {}",
            q(adds(&RULE, name).unwrap()),
            f(&want["adds"])
        );
    }
}

#[test]
fn the_mocks_lengths() {
    let v = mock();
    let lengths = v["lengths"].as_array().unwrap();
    assert_eq!(lengths.len(), 8);
    for (i, want) in lengths.iter().enumerate() {
        let (fewest, most) = ends(&RULE, i + 1);
        assert!(
            (q(fewest) - f(&want["fewestALetter"])).abs() < 1e-3
                && (q(most) - f(&want["mostALetter"])).abs() < 1e-3,
            "{i}"
        );
        assert!(
            (q(most_added(&RULE, i + 1)) - f(&want["top"])).abs() < 5e-4,
            "{i}"
        );
        assert_eq!(
            adds(&RULE, want["dearest"].as_str().unwrap()),
            Ok(if i == 0 { 0 } else { ONE }),
            "{i}"
        );
        assert_eq!(
            adds(&RULE, want["plainest"].as_str().unwrap()),
            Ok(0),
            "{i}"
        );
    }
}
