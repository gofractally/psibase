//! The vector files against the model, the scripts, the coverage lists and
//! the planted faults.

mod common;
use ex_model::fault::{Fault, Faults};
use ex_model::vector::{self, Trouble};
use ex_model::{scenarios, vector::to_text};

#[test]
fn every_vector_passes() {
    let all = common::all();
    assert!(all.len() >= 60, "the vector files are missing");
    for (name, v) in &all {
        if let Err(t) = vector::check(v, Faults::NONE) {
            panic!("{name}: {t}");
        }
    }
}

/// The files are what the model writes for the scripts: nobody typed an
/// expectation, and no file is stale or stray.
#[test]
fn files_are_what_the_model_writes() {
    let files = common::files();
    let scripts = scenarios::all();
    for (name, input) in &scripts {
        let written =
            to_text(&vector::write(input, Faults::NONE).unwrap_or_else(|t| panic!("{name}: {t}")));
        let on_disk = files
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("{name}: no file; run `ex-vec gen`"));
        assert!(
            written == on_disk.1,
            "{name}: the file differs from what the model writes; run `ex-vec gen` and review"
        );
    }
    for (name, _) in &files {
        assert!(
            scripts.iter().any(|(n, _)| n == name),
            "{name}: a file no script makes"
        );
    }
}

#[test]
fn every_rule_and_text_is_covered() {
    let all: Vec<_> = common::all().into_iter().map(|(_, v)| v).collect();
    let missing = vector::uncovered(&all);
    assert!(missing.is_empty(), "not covered: {missing:?}");
}

/// vectors/README.md: each family names a planted fault that must make at
/// least one of its vectors fail. Here: EVERY fault that names a family.
#[test]
fn every_planted_fault_fails_its_family() {
    let all = common::all();
    let mut still = vec![];
    for f in Fault::ALL.iter().filter(|f| f.has_family()) {
        let prefix = format!("{}-", f.family());
        let caught: Vec<&String> = all
            .iter()
            .filter(|(n, _)| n.starts_with(&prefix))
            .filter(|(_, v)| vector::check(v, Faults::one(*f)).is_err())
            .map(|(n, _)| n)
            .collect();
        println!(
            "{:24} [{}] caught by {}",
            f.name(),
            f.family(),
            caught.first().map_or("NOTHING", |s| s.as_str())
        );
        if caught.is_empty() {
            still.push(f.name());
        }
    }
    assert!(
        still.is_empty(),
        "planted faults their family does not catch: {still:?}"
    );
}

/// A RATE AND A BOUND `setParams` MOVED PAST IT (the family `rate`): each
/// planted fault of the family is caught in a play of the family BY THE
/// LINE OF THE STEP CHECK IT BREAKS (`check2::check_step`), at the step
/// where it first shows. (That the family catches each at all is the test
/// above; this one says by which line.)
#[test]
fn a_rate_fault_breaks_its_own_line_of_the_step_check() {
    let lines = [
        (
            Fault::MgRateParamsPull,
            "rate-over-a-lowered-ceiling",
            7,
            "the action made no clock step of the market",
        ),
        (
            Fault::MgRateParamsPull,
            "rate-at-the-debt-limit-over-the-ceiling",
            6,
            "no period of it passed in the action",
        ),
        (
            Fault::MgRateStepPastCeiling,
            "rate-over-a-lowered-ceiling",
            21,
            "it was inside its bounds and left them",
        ),
        (
            Fault::MgRateLimitNotHeld,
            "rate-at-the-debt-limit-over-the-ceiling",
            7,
            "it rose while over its ceiling",
        ),
        (
            Fault::MgRateStepPastFloor,
            "rate-under-a-raised-floor",
            8,
            "it fell while under its floor",
        ),
    ];
    for (fault, play, step, line) in lines {
        match vector::check(&common::file(play), Faults::one(fault)) {
            Err(Trouble::Invariant(at, text)) if at == step && text.contains(line) => {}
            other => panic!(
                "{}: in {play} the step check was to say `{line}` at step {step}; it gave {other:?}",
                fault.name()
            ),
        }
    }
    // THE ONE FAULT OF THE FAMILY NO LINE OF THE STEP CHECK CAN SEE (a rate
    // over its ceiling may stand still): with the new settings in force in
    // the action's own clock step, the rate does not go up in the
    // `setParams` that lowers the ceiling under it, and the play's own
    // figure says so.
    match vector::check(
        &common::file("rate-step-in-the-action-that-moves-the-bound"),
        Faults::one(Fault::MgRateParamsFirst),
    ) {
        Err(Trouble::Differs(at)) if at.starts_with(".steps[7].expect.events") => {}
        other => panic!(
            "MgRateParamsFirst: the play was to differ in the events of step 7; it gave {other:?}"
        ),
    }
    // With no fault the same plays pass (`every_vector_passes`), and the
    // action that moves a bound steps by the settings it found (C1): the
    // rate rises in the very `setParams` that lowers the ceiling under it.
    let v = common::file("rate-step-in-the-action-that-moves-the-bound");
    let rate = |step: usize| {
        v["steps"][step]["expect"]["events"]
            .as_array()
            .expect("events")
            .iter()
            .find(|e| e["name"] == "debtChanged" && e["fields"][1] == 1)
            .map(|e| {
                e["fields"][4]
                    .as_str()
                    .expect("the rate")
                    .parse::<u128>()
                    .unwrap()
            })
            .expect("the base debt's row")
    };
    assert_eq!(v["steps"][7]["action"], "setParams");
    assert!(
        rate(7) > rate(6) && rate(8) == rate(7) && rate(9) == rate(7),
        "the rate in and after the action that lowers the ceiling: {} {} {} {}",
        rate(6),
        rate(7),
        rate(8),
        rate(9)
    );
}

/// The runner itself: a vector whose expectation is wrong is reported, with
/// the place.
#[test]
fn the_runner_reports_a_wrong_expectation() {
    let mut v = common::file("pool-leg-pinned");
    v["steps"][1]["expect"]["transfers"][0]["amount"] = "62542896".into();
    match vector::check(&v, Faults::NONE) {
        Err(Trouble::Differs(at)) => assert!(
            at.starts_with(".steps[1].expect.transfers[0].amount"),
            "{at}"
        ),
        other => panic!("{other:?}"),
    }
    let mut v = common::file("pool-leg-pinned");
    v["steps"][2]["expect"]["refused"] = "nothing done".into();
    assert!(matches!(
        vector::check(&v, Faults::NONE),
        Err(Trouble::Differs(_))
    ));
    let mut v = common::file("pool-leg-pinned");
    v["final"]["rows"][0]["amount"] = "1".into();
    assert!(matches!(
        vector::check(&v, Faults::NONE),
        Err(Trouble::Differs(_))
    ));
}

/// MARGIN TO THE WALLET IS TWO STEPS: `toSpot`, then the person's own
/// transfer out of the spot row. The single action that did both is no
/// action: a step that names it is not read.
#[test]
fn margin_to_the_wallet_is_no_single_action() {
    let args = serde_json::json!({ "market": 1, "token": 2, "amount": "1" });
    assert_eq!(
        vector::action("withdrawMargin", &args).map(|_| ()),
        Err("unknown action `withdrawMargin`".to_string())
    );
}
