//! The crate's whole numbers against the rule worked in floating point,
//! against every name of the short lengths, and against the figures of
//! the design's mock (`vectors.json`, taken from the mock's own code with
//! its settings as proposed).

use psibase_name_price::fixed::ONE;
use psibase_name_price::*;
use psibase_names::model_weight;
use serde_json::Value;

const RULE: Rule = Rule::PROPOSED;
const LETTERS: &[u8; 37] = b"-0123456789abcdefghijklmnopqrstuvwxyz";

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

/// An amount in the token's smallest unit against what it comes to
/// unrounded: amounts are rounded down, so one unit under is as near as
/// it gets.
fn near(got: u64, want: f64, within: f64) -> bool {
    (got as f64 - want).abs() <= 1.0 + within * want.abs()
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

fn adds_f(name: &str) -> f64 {
    if name.len() == 1 {
        return 0.0;
    }
    let shared = RULE.shared_from as usize;
    let top = if name.len() < shared {
        1.0
    } else {
        (shared..=24)
            .map(|l| {
                likeliness_f(FEWEST[l - 1]).powi(RULE.likeliness_power as i32) * shortness_f(l)
            })
            .fold(0.0, f64::max)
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

// ---------- a name's letters ----------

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
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert_eq!(bits(not_a_name), None, "{not_a_name}");
        assert_eq!(likeliness(&RULE, not_a_name), None, "{not_a_name}");
        assert_eq!(adds(&RULE, not_a_name), None, "{not_a_name}");
    }
}

#[test]
fn each_lengths_two_ends_are_the_names_the_mock_found() {
    for letters in 1..=24 {
        let (fewest, most) = fewest_and_most(letters);
        assert_eq!(bits(FEWEST[letters - 1]), Some(fewest), "{letters}");
        assert_eq!(bits(MOST[letters - 1]), Some(most), "{letters}");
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
        let (fewest, most) = fewest_and_most(letters);
        assert_eq!(
            (seen[letters - 1].0, seen[letters - 1].1),
            (fewest, most),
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
    // A length with its own price: its likeliest name adds 100%, its least likely nothing.
    for letters in 2..8 {
        assert_eq!(adds(&RULE, FEWEST[letters - 1]), Some(ONE), "{letters}");
        assert_eq!(adds(&RULE, MOST[letters - 1]), Some(0), "{letters}");
        assert_eq!(most_added(&RULE, letters), ONE);
    }
    // The shared length: one name adds 100%, and the least likely name of all adds nothing.
    assert_eq!(adds(&RULE, "mananang"), Some(ONE));
    assert_eq!(adds(&RULE, "9u6u6u5j"), Some(0));
    for letters in 9..=24 {
        assert!(adds(&RULE, FEWEST[letters - 1]).unwrap() < ONE, "{letters}");
    }
    // Every single letter costs the same.
    for &c in &LETTERS[1..] {
        assert_eq!(adds(&RULE, &(c as char).to_string()), Some(0));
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
fn a_names_price_is_its_lengths_and_what_it_adds() {
    assert_eq!(priced(10_000, 0), 10_000);
    assert_eq!(priced(10_000, ONE), 20_000);
    assert_eq!(priced(10_000, ONE / 2), 15_000);
    assert_eq!(priced(3, ONE / 2), 4); // (rounded down)
    assert_eq!(priced(u64::MAX, ONE), u64::MAX);
    // bob at the three-letter opening price: 27,529 tokens.
    let bob = priced(PROPOSED_LENGTHS[2].start, adds(&RULE, "bob").unwrap());
    assert_eq!(bob / 10_000, 27_528, "{bob}");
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
    assert_eq!(adds(&flat, "man120000000000000000000"), Some(ONE));
    // With the power of likeliness 1 the price is a straight line in the bits a letter.
    let line = Rule {
        likeliness_power: 1,
        ..RULE
    };
    assert_eq!(adds(&line, "bob"), likeliness(&line, "bob"));
    assert!(
        Rule::PROPOSED.valid()
            && !Rule {
                shared_from: 0,
                ..RULE
            }
            .valid()
            && !Rule {
                shared_from: 25,
                ..RULE
            }
            .valid()
    );
}

// ---------- a length's price ----------

const M: Market = PROPOSED_MARKET;
const L: [Length; 8] = PROPOSED_LENGTHS;
const DAY: u64 = 86_400;
/// One token.
const T: f64 = 10_000.0;

#[test]
fn batches_are_the_paces_ten_minutes() {
    assert_eq!(L.map(|l| batch(&M, &l)), [1, 1, 1, 1, 1, 2, 25, 100]);
    assert!(M.valid() && L.iter().all(Length::valid));
    assert!(!Market { jump: (5, 5), ..M }.valid() && !Market { step: 0, ..M }.valid());
    assert!(!Length { seconds: 0, ..L[0] }.valid());
}

#[test]
fn nobody_buys() {
    let open = State::opened(0);
    // Within a step nothing changes; at the step every price has fallen by its pace's ten minutes.
    for l in &L[..7] {
        assert_eq!(price_at(&M, l, open, 599), l.start);
        assert!(price_at(&M, l, open, 600) < l.start);
    }
    // A single letter falls by the jump for each month nobody buys one: 833,333 after the first.
    assert_eq!(price_at(&M, &L[0], open, 30 * DAY), 8_333_333_333);
    assert_eq!(price_at(&M, &L[0], open, 60 * DAY), 6_944_444_444);
    let year = price_at(&M, &L[0], open, 365 * DAY);
    assert!(
        near(year, 1_000_000.0 * T / 1.2f64.powf(365.0 / 30.0), 1e-9),
        "{year}"
    );
    // Brought up to date every ten minutes instead of once, it comes to the very same: nothing is rounded on the way.
    for l in &L {
        let mut stepped = open;
        for step in 1..=4_320 {
            stepped = settle(&M, l, stepped, step * 600);
        }
        assert_eq!(stepped, settle(&M, l, open, 30 * DAY));
    }
    // No price falls below the lowest, however long nobody buys; and the first sales then lift it again.
    for l in &L {
        assert_eq!(price_at(&M, l, open, 400 * 365 * DAY), M.low);
        assert_eq!(price_at(&M, l, open, u64::MAX), M.low);
    }
    let late = 400 * 365 * DAY;
    let (paid, one) = sell(&M, &L[2], open, late);
    assert_eq!(paid, M.low);
    assert_eq!(price(&M, &L[2], &one), 12_000);
    for l in &L {
        let lowest = State {
            ahead: ahead_least(&M, l),
            ..open
        };
        assert_eq!(price(&M, l, &lowest), M.low);
    }
    // A time before the last change changes nothing.
    let later = settle(&M, &L[2], open, 5 * DAY);
    assert_eq!(settle(&M, &L[2], later, DAY), later);
}

#[test]
fn ten_single_letters_at_once() {
    // Each is a fifth dearer than the one before, to the unit.
    let mut state = State::opened(0);
    let mut paid = vec![];
    for _ in 0..10 {
        let (p, next) = sell(&M, &L[0], state, 0);
        paid.push(p);
        state = next;
    }
    assert_eq!(
        paid,
        [
            10_000_000_000,
            12_000_000_000,
            14_400_000_000,
            17_280_000_000,
            20_736_000_000,
            24_883_200_000,
            29_859_840_000,
            35_831_808_000,
            42_998_169_600,
            51_597_803_520
        ]
    );
    assert_eq!(state.sold, 10);
    assert_eq!(price(&M, &L[0], &state), 61_917_364_224);
}

#[test]
fn sold_at_its_pace_a_length_holds_its_price() {
    // One three-letter name every day at noon: each pays the same, and each midnight the price is the opening price.
    let mut state = State::opened(0);
    let mut paid = vec![];
    for day in 0..400 {
        let (p, next) = sell(&M, &L[2], state, day * DAY + DAY / 2);
        paid.push(p);
        state = next;
        let midnight = price_at(&M, &L[2], state, (day + 1) * DAY);
        assert!(near(midnight, L[2].start as f64, 1e-8), "{day}: {midnight}");
    }
    assert!(
        paid.iter()
            .all(|&p| near(p, L[2].start as f64 / 1.2f64.sqrt(), 1e-8)),
        "{paid:?}"
    );
    // The shared length at its pace for a day, a name at a time: it ends where it began.
    let mut state = State::opened(0);
    for i in 0..82_482u64 {
        state = sell(&M, &L[7], state, i * DAY / 82_482).1;
    }
    assert_eq!(state.sold, 82_482);
    assert!(
        close(price_at(&M, &L[7], state, DAY) as f64, T, 0.01),
        "{}",
        price_at(&M, &L[7], state, DAY)
    );
}

#[test]
fn a_burst_lifts_only_its_own_length() {
    // 3,000 names of the shared length at once: thirty batches, each 20% dearer than the last.
    let mut state = State::opened(0);
    let mut cost = 0u64;
    let mut last = 0;
    for _ in 0..3_000 {
        let (paid, next) = sell(&M, &L[7], state, 0);
        cost += paid;
        last = paid;
        state = next;
    }
    assert!(near(last, T * 1.2f64.powi(29), 1e-12), "{last}");
    // (Each of the 3,000 is rounded down: the sum is that many units under at most.)
    let exact = 100.0 * T * (1.2f64.powi(30) - 1.0) / 0.2;
    assert!(
        cost as f64 <= exact + 1.0 && cost as f64 >= exact - 3_000.0,
        "{cost} {exact}"
    );
    // An hour later the pace has caught up and the price is at its lowest again.
    assert_eq!(price_at(&M, &L[7], state, 3_600), M.low);
    // Nothing of it reached another length: each state is its own.
    assert_eq!(price_at(&M, &L[6], State::opened(0), 0), L[6].start);
}

#[test]
fn the_price_holds_until_the_batch_is_full_or_the_step_is_over() {
    // Six letters: two names change the price together.
    let open = State::opened(0);
    let (first, one) = sell(&M, &L[5], open, 10);
    let (second, two) = sell(&M, &L[5], one, 20);
    assert_eq!(first, second);
    assert_eq!((one.in_hand, two.in_hand), (1, 0));
    assert!(price(&M, &L[5], &two) > first);
    // One alone counts when the step is over.
    assert_eq!(price_at(&M, &L[5], one, 599), first);
    let after = settle(&M, &L[5], one, 600);
    assert_eq!((after.in_hand, after.since, after.sold), (0, 600, 1));
    // (One sold in ten minutes where the pace sells two: half a batch behind.)
    assert!(near(
        price(&M, &L[5], &after),
        first as f64 * 1.2f64.powf(0.5 - 290.0 * 600.0 / 86_400.0 / 2.0),
        1e-8
    ));
}

#[test]
fn nothing_overflows() {
    // A length bought far ahead of its pace: the price stops at what 64 bits hold and nothing wraps.
    let mut state = State::opened(0);
    for _ in 0..1_000 {
        state = sell(&M, &L[0], state, 0).1;
    }
    assert_eq!(price(&M, &L[0], &state), u64::MAX);
    assert_eq!(priced(price(&M, &L[0], &state), ONE), u64::MAX);
    let far = State {
        ahead: i64::MAX,
        since: 0,
        in_hand: u32::MAX,
        sold: u64::MAX,
    };
    let (paid, after) = sell(&M, &L[7], far, 0);
    assert_eq!(
        (paid, after.sold, after.ahead, after.in_hand),
        (u64::MAX, u64::MAX, i64::MAX, 0)
    );
    assert_eq!(batches_ahead(&M, &L[7], &after), i64::MAX);
    // The same state at the end of time: the pace has caught up with anything.
    let (paid, after) = sell(&M, &L[7], far, u64::MAX);
    assert_eq!((paid, after.sold), (M.low, u64::MAX));
    // Settings that cannot be used do not stop anything: the price stays where it opened.
    let broken = Market {
        step: 0,
        batch_most: 0,
        jump: (0, 0),
        low: 0,
    };
    let nothing = Length {
        names: 0,
        seconds: 0,
        start: 5,
    };
    assert_eq!(batch(&broken, &nothing), 1);
    assert_eq!(sell(&broken, &nothing, State::opened(0), 9).0, 5);
    assert_eq!(
        price_at(&broken, &L[0], State::opened(0), u64::MAX),
        L[0].start
    );
    let low = State {
        ahead: i64::MIN,
        since: 0,
        in_hand: 0,
        sold: 0,
    };
    assert_eq!(price(&M, &L[0], &low), M.low);
    assert_eq!(ahead_least(&M, &L[7]), 0);
    // A single letter reaches the lowest price 75.8 batches (months) under its opening price.
    let lowest = State {
        ahead: ahead_least(&M, &L[0]),
        ..low
    };
    assert!(close(
        q(batches_ahead(&M, &L[0], &lowest).unsigned_abs()),
        (1e6f64).ln() / 1.2f64.ln(),
        1e-8
    ));
}

#[test]
fn a_state_is_carried_over_to_another_pace() {
    // Three letters, three sold at once: three batches ahead, 1.728 times the opening price.
    let mut state = State::opened(0);
    for _ in 0..3 {
        state = sell(&M, &L[2], state, 0).1;
    }
    let before = price(&M, &L[2], &state);
    assert_eq!(before, 333_624_960);
    // The pace becomes ten a week: the price stands where it was, and then falls at the new, faster pace.
    let faster = Length {
        names: 10,
        seconds: 7 * 86_400,
        ..L[2]
    };
    let over = carried((&M, &L[2]), (&M, &faster), state);
    assert_eq!(price(&M, &faster, &over), before);
    assert_eq!(
        (over.since, over.in_hand, over.sold),
        (state.since, state.in_hand, state.sold)
    );
    assert_eq!(
        batches_ahead(&M, &faster, &over),
        batches_ahead(&M, &L[2], &state)
    );
    assert!(price_at(&M, &faster, over, 7 * DAY) < price_at(&M, &L[2], state, 7 * DAY));
    // To the same numbers nothing changes; a batch of another size is carried too.
    assert_eq!(carried((&M, &L[2]), (&M, &L[2]), state), state);
    let small = Market {
        batch_most: 10,
        ..M
    };
    let shared = sell(&M, &L[7], State::opened(0), 0).1;
    let mut full = shared;
    for _ in 1..100 {
        full = sell(&M, &L[7], full, 0).1;
    }
    assert_eq!(price(&M, &L[7], &full), 12_000);
    assert_eq!(
        price(&small, &L[7], &carried((&M, &L[7]), (&small, &L[7]), full)),
        12_000
    );
    // A jump too near 1 to tell from it has no lowest point to stop at, and stops nothing.
    let flat = Market {
        jump: (u32::MAX, u32::MAX - 1),
        ..M
    };
    assert!(ahead_least(&flat, &L[0]) <= 0);
    assert!(price_at(&flat, &L[0], State::opened(0), 30 * DAY) <= L[0].start);
}

// ---------- the mock's figures ----------

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors.json")).unwrap()
}

fn f(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// The mock's eight lengths: its paces and opening prices, which are not
/// round numbers, as near as whole numbers come.
fn mock_lengths(v: &Value) -> Vec<Length> {
    let owners = [(1, 30 * 86_400), (1, 7 * 86_400), (1, 86_400), (2, 86_400)];
    v["lengths"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let (names, seconds) = if i < 4 {
                owners[i]
            } else {
                ((f(&l["pacePerDay"]) * 10_000.0).round() as u32, 864_000_000)
            };
            assert!(close(
                names as f64 / seconds as f64 * 86_400.0,
                f(&l["pacePerDay"]),
                1e-5
            ));
            Length {
                names,
                seconds,
                start: (f(&l["start"]) * T).round() as u64,
            }
        })
        .collect()
}

#[test]
fn the_mocks_names() {
    let v = vectors();
    assert_eq!(
        (
            f(&v["settings"]["pool"]),
            f(&v["settings"]["cpx"]),
            f(&v["settings"]["len"])
        ),
        (8.0, 3.0, 1.0)
    );
    let names = v["names"].as_object().unwrap();
    assert!(names.len() >= 36);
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
    let v = vectors();
    let lengths = mock_lengths(&v);
    assert_eq!(lengths.len(), 8);
    for (i, want) in v["lengths"].as_array().unwrap().iter().enumerate() {
        assert_eq!(batch(&M, &lengths[i]) as f64, f(&want["batch"]), "{i}");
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
            Some(if i == 0 { 0 } else { ONE }),
            "{i}"
        );
        assert_eq!(
            adds(&RULE, want["plainest"].as_str().unwrap()),
            Some(0),
            "{i}"
        );
    }
    // The proposed figures are the mock's, rounded.
    for (mine, mock) in L.iter().zip(&lengths) {
        assert!(close(mine.start as f64, mock.start as f64, 1e-3));
        assert!(close(
            mine.names as f64 / mine.seconds as f64,
            mock.names as f64 / mock.seconds as f64,
            0.02
        ));
    }
}

#[test]
fn the_mocks_markets() {
    let v = vectors();
    let lengths = mock_lengths(&v);
    let markets = &v["markets"];
    let seconds = |days: f64| (days * 86_400.0).round() as u64;
    let all = |states: &[State], now: u64| -> Vec<f64> {
        (0..8)
            .map(|i| price_at(&M, &lengths[i], states[i], now) as f64 / T)
            .collect()
    };
    let same = |got: &[f64], want: &Value, what: &str| {
        for (i, w) in want.as_array().unwrap().iter().enumerate() {
            assert!(
                close(got[i], f(w), 2e-5),
                "{what}, {} letters: {} {}",
                i + 1,
                got[i],
                f(w)
            );
        }
    };
    let open = [State::opened(0); 8];

    // Ten single letters at once.
    let mut states = open;
    let want = &markets["tenSingleLetters"];
    for w in want["paid"].as_array().unwrap() {
        let (paid, next) = sell(&M, &lengths[0], states[0], 0);
        assert!(near(paid, f(w) * T, 1e-12));
        states[0] = next;
    }
    same(&all(&states, 0), &want["after"], "ten single letters");

    // 3,000 of the shared length at once, then an hour.
    let mut states = open;
    let want = &markets["threeThousandShared"];
    let (mut cost, mut last) = (0u64, 0);
    for _ in 0..3_000 {
        let (paid, next) = sell(&M, &lengths[7], states[7], 0);
        cost += paid;
        last = paid;
        states[7] = next;
    }
    assert!(near(last, f(&want["last"]) * T, 1e-12), "{last}");
    assert!(
        cost as f64 <= f(&want["cost"]) * T + 1.0 && cost as f64 >= f(&want["cost"]) * T - 3_000.0,
        "{cost}"
    );
    same(&all(&states, 0), &want["after"], "3,000 at once");
    same(&all(&states, 3_600), &want["anHourLater"], "an hour later");

    // Nobody buys.
    for (key, days) in [
        ("tenMinutes", 10.0 / 1_440.0),
        ("day", 1.0),
        ("month", 30.0),
        ("year", 365.0),
    ] {
        same(&all(&open, seconds(days)), &markets["idle"][key], key);
    }

    // One three-letter name a day, each at noon.
    let mut state = State::opened(0);
    let want = &markets["threeLettersDaily"];
    for day in 0..5 {
        let (paid, next) = sell(&M, &lengths[2], state, seconds(day as f64 + 0.5));
        assert!(close(paid as f64 / T, f(&want["paid"][day]), 2e-5));
        state = next;
        assert!(close(
            price_at(&M, &lengths[2], state, seconds(day as f64 + 1.0)) as f64 / T,
            f(&want["midnights"][day]),
            2e-5
        ));
    }

    // Two three-letter names within one ten minutes, then nothing for two days.
    let want = &markets["twoAtOnce"];
    let (first, one) = sell(&M, &lengths[2], State::opened(0), seconds(1.0));
    let (second, two) = sell(&M, &lengths[2], one, seconds(1.0));
    assert!(
        close(first as f64 / T, f(&want["paid"][0]), 2e-5)
            && close(second as f64 / T, f(&want["paid"][1]), 2e-5)
    );
    assert!(close(
        price_at(&M, &lengths[2], two, seconds(1.0)) as f64 / T,
        f(&want["then"]),
        2e-5
    ));
    assert!(close(
        price_at(&M, &lengths[2], two, seconds(3.0)) as f64 / T,
        f(&want["twoDaysOn"]),
        2e-5
    ));
}
