//! The tested model's own answers (`vectors/tested/*.tvec.json`) against
//! this model, to the atom; and the planted faults that part them.

use ex_model::fault::{Fault, Faults};
use ex_model::tested;
use serde_json::Value;
use std::path::PathBuf;

/// The nine files of stage 1, by name: a file that is missing fails, and a
/// file nobody listed is not run silently.
const FILES: [&str; 9] = [
    "tested-first-buy",
    "tested-first-sell",
    "tested-pool-legs",
    "tested-orders-as-found",
    "tested-orders-in-part",
    "tested-hand-over",
    "tested-entry-first",
    "tested-ask-filled-whole",
    "tested-bid-filled-whole",
];

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vectors/tested")
}

fn file(name: &str) -> Value {
    let text = std::fs::read_to_string(dir().join(format!("{name}.tvec.json")))
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Every figure the tested model states, after every step of each of the
/// nine, is this model's.
#[test]
fn this_model_answers_as_the_tested_model_does() {
    let mut wrong = vec![];
    for name in FILES {
        if let Err(why) = tested::run(&file(name), Faults::NONE) {
            wrong.push(format!("{name}: {why}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The folder holds the nine and nothing else that this driver would have
/// to run: every other file there is of stage 2 and is refused by its form.
#[test]
fn a_file_of_another_form_is_refused_not_run() {
    let mut listed = 0;
    for e in std::fs::read_dir(dir()).expect("the tested vectors") {
        let path = e.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(name) = name.strip_suffix(".tvec.json") else {
            continue;
        };
        if FILES.contains(&name) {
            listed += 1;
            assert_eq!(tested::readable(&file(name)), Ok(()), "{name}");
        } else {
            assert!(
                tested::readable(&file(name)).is_err(),
                "{name} is not listed and would run"
            );
        }
    }
    assert_eq!(listed, FILES.len());
    // A plain file made to name an extended key, or another form, is refused
    // whole: no step of it is run.
    let mut v = file("tested-first-buy");
    v["extended"] = serde_json::json!(["fill.surcharge"]);
    assert!(tested::run(&v, Faults::NONE)
        .unwrap_err()
        .contains("extended"));
    let mut v = file("tested-first-buy");
    v["form"] = serde_json::json!("tested 2");
    assert!(tested::run(&v, Faults::NONE).unwrap_err().contains("form"));
    // So is one that sets a configuration figure stage 1 does not have (the
    // stage 2 files that are plain but for it).
    let mut v = file("tested-first-buy");
    v["config"]["open"] = serde_json::json!(63);
    assert!(tested::run(&v, Faults::NONE)
        .unwrap_err()
        .contains("config.open"));
    // And a figure that is not the tested model's is seen: the driver reads
    // what it compares.
    let mut v = file("tested-first-buy");
    v["steps"][1]["tested"]["pool"]["product"] = serde_json::json!("150000000000000000001");
    assert!(tested::run(&v, Faults::NONE)
        .unwrap_err()
        .contains("pool.product"));
    let mut v = file("tested-orders-in-part");
    v["steps"][3]["tested"]["fill"]["orders"]["quote"] = serde_json::json!("25197976");
    assert!(tested::run(&v, Faults::NONE)
        .unwrap_err()
        .contains("fill.orders.quote"));
}

/// Each of point 6's rules, bent, parts this model from the tested one in
/// the file that bears on it.
#[test]
fn each_planted_fault_parts_the_two() {
    let cases: [(Fault, &str, &str); 11] = [
        (Fault::FeeOnTop, "tested-first-buy", "fill.fee"),
        (Fault::LegFromReserves, "tested-pool-legs", "fill.quote"),
        (
            Fault::ProductNotSetAtEntry,
            "tested-entry-first",
            "pool.product",
        ),
        (Fault::HandOverOff, "tested-hand-over", "fill.pool.base"),
        (
            Fault::HandOverOff,
            "tested-orders-as-found",
            "fill.pool.base",
        ),
        (Fault::TakeFeeNotTaken, "tested-first-sell", "fill.fee"),
        // Point 6, 3: a maker alone in his generation, paid by his shares,
        // is an atom short of what the taker paid for his fills.
        (
            Fault::LastClaimLeavesDue,
            "tested-orders-as-found",
            "step 3: balance of maker, token 2: ours 274828229920, tested 274828229921",
        ),
        (
            Fault::LastClaimLeavesDue,
            "tested-orders-in-part",
            "step 3: balance of maker, token 2: ours 274828229770, tested 274828229771",
        ),
        (
            Fault::LastClaimLeavesDue,
            "tested-hand-over",
            "step 2: balance of maker, token 2: ours 274888079920, tested 274888079921",
        ),
        (
            Fault::LastClaimLeavesDue,
            "tested-ask-filled-whole",
            // Filled whole, the generation is closed: its last claim would leave
            // an atom of `due`, which nothing sweeps any more, so it is refused.
            "step 2: the claim of order 1 is refused `fault: due`",
        ),
        // Point 6, (a): a bid taken whole, paid for the base its quote buys
        // rounded down, keeps one quote atom; the pool leg is one base atom
        // longer and the seller gets 148 quote atoms more.
        (
            Fault::BidWholeByFloor,
            "tested-bid-filled-whole",
            "step 2: fill.quote: ours 172316716, tested 172316568",
        ),
    ];
    for (fault, name, figure) in cases {
        let got = tested::run(&file(name), Faults::NONE.with(fault));
        let text = got.expect_err(&format!("{fault:?} is not seen by {name}"));
        assert!(text.contains(figure), "{fault:?} in {name}: {text}");
    }
}
