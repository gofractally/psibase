//! The shared vectors, `doc/consensus/vectors/name-price.json`: every case
//! given to the crate, and the crate's answer held to the file's, number
//! for number and text for text.
//!
//! The file is not made here. A model of the rule written apart from this
//! crate makes it (`tools/gen-name-price-vectors.py`), the letters' part
//! included, so a case that fails means the crate and the model differ.
//! Every case stands alone: this reader keeps nothing from one case to the
//! next, and neither need another implementation's.
//!
//! The file is compiled in, so the same test runs where there is no file
//! system (wasm32).

use psibase_name_price::*;
use serde_json::{json, Value};

const FILE: &str = include_str!("../../../doc/consensus/vectors/name-price.json");

fn cases() -> Vec<Value> {
    let file: Value = serde_json::from_str(FILE).unwrap();
    file["cases"].as_array().unwrap().clone()
}

/// An exact whole number of the file, in the width the crate takes it in.
fn number<T: TryFrom<u64>>(value: &Value) -> T {
    let wide = value
        .as_u64()
        .unwrap_or_else(|| panic!("not a whole number of 64 bits: {value}"));
    T::try_from(wide).unwrap_or_else(|_| panic!("too wide for its place: {value}"))
}

fn pair(value: &Value) -> (u8, u8) {
    let both = value.as_array().unwrap();
    assert_eq!(both.len(), 2);
    (number(&both[0]), number(&both[1]))
}

/// The settings of a case: every member of the file's, and no other.
struct Given {
    rule: Rule,
    base: u64,
    bands: Vec<BandSettings>,
    trigger: (u8, u8),
    step: (u8, u8),
    gift_times: u8,
}

impl Given {
    fn of(value: &Value) -> Given {
        let mut members: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        members.sort();
        assert_eq!(
            members,
            [
                "bands",
                "base",
                "gift_times",
                "length_power",
                "likeliness_power",
                "shared_from",
                "step",
                "trigger"
            ]
        );
        Given {
            rule: Rule {
                shared_from: number(&value["shared_from"]),
                likeliness_power: number(&value["likeliness_power"]),
                length_power: number(&value["length_power"]),
            },
            base: number(&value["base"]),
            bands: value["bands"]
                .as_array()
                .unwrap()
                .iter()
                .map(|band| {
                    assert_eq!(band.as_object().unwrap().len(), 3);
                    BandSettings {
                        period: number(&band["period"]),
                        target: number(&band["target"]),
                        start: number(&band["start"]),
                    }
                })
                .collect(),
            trigger: pair(&value["trigger"]),
            step: pair(&value["step"]),
            gift_times: number(&value["gift_times"]),
        }
    }

    fn settings(&self) -> Settings<'_> {
        Settings {
            rule: self.rule,
            base: self.base,
            bands: &self.bands,
            trigger: self.trigger,
            step: self.step,
            gift_times: self.gift_times,
        }
    }
}

fn row_of(value: &Value) -> Row {
    assert_eq!(value.as_object().unwrap().len(), 3);
    Row {
        began: number(&value["began"]),
        sold: number(&value["sold"]),
        price: number(&value["price"]),
    }
}

fn row_as(row: Row) -> Value {
    json!({"began": row.began, "sold": row.sold, "price": row.price})
}

fn quote_as(quote: Quote) -> Value {
    json!({
        "band": quote.band,
        "base": quote.base,
        "added": quote.added,
        "total": quote.total,
        "until": quote.until,
    })
}

fn place_of(value: &Value) -> Place {
    match value.as_str().unwrap() {
        "plain" => Place::Plain,
        "average" => Place::Average,
        "most" => Place::Most,
        other => panic!("no such place: {other}"),
    }
}

/// What the crate answers a case with, in the file's own form.
fn answer(case: &Value) -> Value {
    let given = Given::of(&case["settings"]);
    let settings = given.settings();
    let name = || case["name"].as_str().unwrap();
    let row = || row_of(&case["row"]);
    let now = || number::<u64>(&case["now"]);
    let sold = |(quote, row)| json!({"quote": quote_as(quote), "row": row_as(row)});
    let answer = match case["kind"].as_str().unwrap() {
        "settings" => settings.check().map(|()| json!({"ok": true})),
        "quote" => quote(&settings, row(), name(), now()).map(sold),
        "buy" => buy(&settings, row(), name(), now(), number(&case["most"])).map(sold),
        "band_price" => band_price(
            &settings,
            number(&case["letters"]),
            row(),
            now(),
            place_of(&case["place"]),
        )
        .map(|price| json!({"price": price})),
        "gift_least" => gift_least(&settings, row(), now()).map(|gift| json!({"gift": gift})),
        other => panic!("no such kind: {other}"),
    };
    answer.unwrap_or_else(|error| json!({"error": error.to_string()}))
}

/// THE FAULT it keeps out: this crate and another implementation of the
/// rule giving different prices, rows or refusals for the same call.
#[test]
fn the_crate_answers_every_case_as_the_vectors_say() {
    let cases = cases();
    let mut wrong = vec![];
    for case in &cases {
        let got = answer(case);
        if got != case["expect"] {
            wrong.push(format!(
                "{}\n   the file: {}\n  the crate: {got}",
                case["case"], case["expect"]
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} cases differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong[..wrong.len().min(20)].join("\n")
    );
}

/// THE FAULT it keeps out: a file that holds too little to hold anything
/// (an empty one passes the test above). Every kind of call is answered
/// and refused, every error's text is some case's, and the cases other
/// implementations look for by name are there.
#[test]
fn the_vectors_hold_every_call_and_every_refusal() {
    let cases = cases();
    assert!(cases.len() >= 800, "{}", cases.len());
    let mut names = std::collections::BTreeSet::new();
    for case in &cases {
        assert!(
            names.insert(case["case"].as_str().unwrap()),
            "{}",
            case["case"]
        );
    }
    for kind in ["settings", "quote", "buy", "band_price", "gift_least"] {
        for refused in [false, true] {
            assert!(
                cases
                    .iter()
                    .any(|case| case["kind"] == kind
                        && case["expect"].get("error").is_some() == refused),
                "{kind} {refused}"
            );
        }
    }
    let errors = [
        Error::SharedFrom,
        Error::Bands,
        Error::Base,
        Error::Trigger,
        Error::Step,
        Error::GiftTimes,
        Error::Period,
        Error::Target,
        Error::Start,
        Error::Name,
        Error::Letters,
        Error::Row,
        Error::Time,
        Error::Overflow,
        Error::TooDear { total: 0, most: 0 },
    ];
    for error in errors {
        // (A new error is added to the list above, and to the model.)
        match error {
            Error::SharedFrom
            | Error::Bands
            | Error::Base
            | Error::Trigger
            | Error::Step
            | Error::GiftTimes
            | Error::Period
            | Error::Target
            | Error::Start
            | Error::Name
            | Error::Letters
            | Error::Row
            | Error::Time
            | Error::Overflow
            | Error::TooDear { .. } => {}
        }
        assert!(
            cases.iter().any(|case| case["expect"]["error"]
                .as_str()
                .is_some_and(|text| text.starts_with(error.text()))),
            "{error:?}"
        );
    }
    let named = |start: &str| {
        cases
            .iter()
            .filter(|case| case["case"].as_str().unwrap().starts_with(start))
            .count()
    };
    assert_eq!(
        named("a quote brought up to now across exactly one period end"),
        1
    );
    assert_eq!(
        named("a quote brought up to now across several period ends in one step"),
        1
    );
    assert_eq!(
        named("the early trigger at exactly 4 x sold = 5 x target"),
        8
    );
    assert_eq!(
        named("one sale below the early trigger (4 x 209 < 5 x 168): no correction"),
        1
    );
    for band in 1..=8 {
        assert_eq!(
            named(&format!(
                "settings refused: an opening price under its own floor, band {band} of the defaults"
            )),
            1
        );
        assert_eq!(named(&format!("floor: band {band} of 8 stands at")), 1);
        for place in ["plain", "average", "most"] {
            for at in [
                "at its opening price",
                "after an early correction",
                "at its floor",
            ] {
                assert_eq!(
                    cases
                        .iter()
                        .filter(|case| {
                            let name = case["case"].as_str().unwrap();
                            name.starts_with(&format!("band_price, the defaults: band {band} {at}"))
                                && name.ends_with(place)
                        })
                        .count(),
                    1
                );
            }
        }
    }
}

/// THE FAULT it keeps out: a name whose number is a hash being priced by
/// another rule than a name that packs. The file's three are such names
/// by the coder's own word, and each is quoted and bought in the band of
/// its length like any other (the numbers are the cases').
#[test]
fn the_names_whose_number_is_a_hash_are_such_names() {
    let cases = cases();
    let hashed: Vec<&Value> = cases
        .iter()
        .filter(|case| {
            case["case"]
                .as_str()
                .unwrap()
                .starts_with("a name whose number is a hash")
        })
        .collect();
    assert_eq!(hashed.len(), 6);
    for case in hashed {
        let name = case["name"].as_str().unwrap();
        assert_eq!(
            psibase_names::account_number_from_str(name) >> 63,
            1,
            "{name}"
        );
        assert_eq!(case["expect"]["quote"]["band"], name.len().min(8), "{name}");
    }
    assert_eq!(psibase_names::account_number_from_str("alice") >> 63, 0);
}
