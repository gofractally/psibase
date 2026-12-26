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
    for f in Fault::ALL.iter().filter(|f| !f.family().is_empty()) {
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
