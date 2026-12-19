//! The stress driver's own tests. None is a count: each fails from a planted
//! fault in the model or from a strategy that stopped looking.
//!
//! - every strategy holds its bound on the correct model for a short run,
//!   except those with an open finding (FINDINGS.md, list `OPEN`), which must show it;
//! - every planted fault of `PLANTED` is found by the strategy meant for it;
//! - a finding shrinks to a shorter trace that fails the same way with the
//!   fault and passes without it, and is a vector every engine can replay;
//! - an exported trace replays on the correct model and not on a faulty one.

use ex_model::fault::{Fault, Faults};
use ex_model::vector;
use ex_stress::strategies::{by_name, hunt, run, traces, ALL, PLANTED};
use ex_stress::{fails, found_vector, shrink};

/// The strategies whose bound the CORRECT model breaks, with the words of
/// the finding. When the rules change so that one holds, this list changes.
const OPEN: &[(&str, &str)] = &[("tape", "one's own level printed a last price")];

#[test]
fn the_correct_model_holds_every_bound_but_the_open_findings() {
    for s in ALL {
        let mut found = None;
        let mut steps = 0;
        for seed in 1..=4 {
            let r = run(s, seed, 2_500, Faults::NONE, true);
            assert!(r.steps > 0, "{}: played nothing", s.name);
            steps += r.steps;
            if let Some(f) = r.finding {
                found = Some(f.text);
                break;
            }
        }
        match (OPEN.iter().find(|(name, _)| *name == s.name), found) {
            (None, None) => {}
            (None, Some(text)) => panic!("{} broke its bound on the correct model after {steps} steps: {text}", s.name),
            (Some((_, words)), Some(text)) => assert!(text.contains(words), "{}: another finding than the open one: {text}", s.name),
            (Some(_), None) => panic!("{}: its open finding was not found in {steps} steps: FINDINGS.md and OPEN are out of date", s.name),
        }
    }
}

#[test]
fn every_planted_fault_is_found_by_its_strategy() {
    let mut missed = vec![];
    for p in PLANTED {
        match hunt(p, 120_000) {
            Some(h) => {
                if let Some(words) = p.want {
                    assert!(
                        h.finding.text.contains(words),
                        "{}: {}",
                        p.fault.name(),
                        h.finding.text
                    );
                }
            }
            None => missed.push(format!("{} by {}", p.fault.name(), p.strategy)),
        }
    }
    assert!(missed.is_empty(), "not found: {missed:?}");
    // Every strategy has a fault it is shown to find.
    for s in ALL {
        assert!(
            PLANTED.iter().any(|p| p.strategy == s.name),
            "{} has no planted fault",
            s.name
        );
    }
}

#[test]
fn a_finding_shrinks_and_becomes_a_vector() {
    // A fault found by an end-of-trace predicate (the attacker ends with more).
    let p = PLANTED
        .iter()
        .find(|p| p.fault == Fault::ExitRoundsUp)
        .unwrap();
    let h = hunt(p, 120_000).expect("found");
    let faults = Faults::one(p.fault);
    let f = &h.finding;
    assert!(
        fails(&f.world.setup, &f.world.steps, faults, &f.predicate),
        "the whole trace fails"
    );
    let small = shrink(f, faults, 2_000);
    assert!(
        small.len() < f.world.steps.len(),
        "shrunk: {} of {}",
        small.len(),
        f.world.steps.len()
    );
    assert!(
        fails(&f.world.setup, &small, faults, &f.predicate),
        "the shrunk trace fails the same way"
    );
    assert!(
        !fails(&f.world.setup, &small, Faults::NONE, &f.predicate),
        "and not on the correct model"
    );
    // As a vector: what the correct model answers; a faulty engine differs.
    let (name, v) = found_vector(f, faults, 2_000);
    assert!(name.starts_with("found-rounding-"));
    let again: serde_json::Value =
        serde_json::from_str(&vector::to_text(&v)).expect("the file's text is JSON");
    vector::check(&again, Faults::NONE).expect("the correct model answers the vector");
    assert!(
        vector::check(&again, faults).is_err(),
        "the faulty model does not"
    );
    // One found by an invariant: nothing after the failing step is kept.
    let p = PLANTED
        .iter()
        .find(|p| p.fault == Fault::BurnSkipped)
        .unwrap();
    let h = hunt(p, 120_000).expect("found");
    let small = shrink(&h.finding, Faults::one(p.fault), 2_000);
    assert!(
        small.len() <= 6,
        "an entry and an exit show it: {} steps",
        small.len()
    );
}

#[test]
fn an_exported_trace_replays_on_the_model_and_catches_a_faulty_engine() {
    for (name, fault) in [
        ("rounding", Fault::PoolSellRoundsUp),
        ("claim-race", Fault::DueNotReduced),
        ("capping", Fault::LevelLimitOffByOne),
    ] {
        let worlds = traces(by_name(name).unwrap(), 7, 400);
        assert!(!worlds.is_empty());
        let mut caught = 0;
        for (i, w) in worlds.iter().enumerate() {
            let v = w.vector(
                &format!("stress-{name}-7-{i}"),
                &["stress"],
                "a trace",
                None,
            );
            let again: serde_json::Value = serde_json::from_str(&vector::to_text(&v)).unwrap();
            vector::check(&again, Faults::NONE)
                .unwrap_or_else(|t| panic!("{name} world {i}: {t:?}"));
            caught += vector::check(&again, Faults::one(fault)).is_err() as u32;
            // Every step reads back as the action that was played.
            for (step, (_, _, a)) in again["steps"].as_array().unwrap().iter().zip(&w.steps) {
                assert_eq!(
                    &vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap(),
                    a
                );
            }
        }
        assert!(
            caught > 0,
            "{name}: no exported trace tells {} from the correct model",
            fault.name()
        );
    }
}
