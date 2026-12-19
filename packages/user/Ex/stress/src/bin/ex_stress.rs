//! The stress driver.
//!
//!   ex-stress list
//!   ex-stress run [--steps N] [--seconds S] [--seed K] [--only name] [--found dir] [--go-on]
//!       every strategy in turn, seed after seed, until N steps were played
//!       or S seconds passed. A finding prints its strategy and seed, is
//!       shrunk, and is written as `found-<strategy>-<seed>.vec.json` into
//!       <dir> (default ../vectors/found). Exit code 1 if anything was found.
//!       A strategy stops at its first finding; with --go-on it plays its
//!       whole budget and says how often its bound was broken.
//!   ex-stress faults [--steps N]
//!       every planted fault against the strategy meant to find it: steps
//!       and seed to the finding, and whether the strategy's own bound or
//!       only a model invariant caught it.
//!   ex-stress refresh [dir]
//!       writes the found vectors of a folder again from their steps.
//!   ex-stress orphans <vector>
//!       says after which step a generation with no order has proceeds due.
//!   ex-stress export <strategy> <seed> <steps> <dir>
//!       the trace of one run as vector files (one a world) for any engine.

use ex_model::fault::Faults;
use ex_model::vector::to_text;
use ex_stress::strategies::{by_name, run, run_on, Run, ALL};
use ex_stress::{found_vector, Finding};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn report(name: &str, runs: &[Run], seconds: f64) {
    let steps: u64 = runs.iter().map(|r| r.steps).sum();
    let episodes: u64 = runs.iter().map(|r| r.episodes).sum();
    let accepted: u64 = runs.iter().map(|r| r.stats.accepted).sum();
    println!("\n== {name}: {steps} steps ({accepted} accepted) in {episodes} worlds, {} seeds, {seconds:.1} s, {:.0} steps/s", runs.len(), steps as f64 / seconds.max(1e-9));
    let mut all: BTreeMap<String, f64> = BTreeMap::new();
    for r in runs {
        for (k, v) in &r.measures {
            let e = all.entry(k.clone());
            match k.split(' ').next() {
                Some("max") => {
                    let x = e.or_insert(f64::MIN);
                    *x = x.max(*v);
                }
                Some("min") => {
                    let x = e.or_insert(f64::MAX);
                    *x = x.min(*v);
                }
                _ => *e.or_insert(0.0) += v,
            }
        }
    }
    for (k, v) in all {
        if v != f64::MIN && v != f64::MAX {
            println!(
                "   {k}: {}",
                if v.fract() == 0.0 && v.abs() < 1e15 {
                    format!("{v:.0}")
                } else {
                    format!("{v:.6}")
                }
            );
        }
    }
    let s = runs.iter().fold((0, 0, 0, 0i64), |a, r| {
        (
            a.0.max(r.stats.max_transfers),
            a.1.max(r.stats.max_events),
            a.2.max(r.stats.max_rows),
            a.3.max(r.stats.max_growth),
        )
    });
    let breaks: u64 = runs.iter().map(|r| r.breaks).sum();
    if breaks > 0 {
        println!("   THE BOUND WAS BROKEN {breaks} times");
    }
    println!(
        "   most of one action: {} transfers, {} events, {} rows written, {} rows added",
        s.0, s.1, s.2, s.3
    );
}

/// Writes the shortest of the findings (the first few are shrunk and compared).
fn write_found(all: &[&Finding], dir: &Path) {
    let (f, (name, v)) = all
        .iter()
        .take(8)
        .map(|f| (*f, found_vector(f, Faults::NONE, 4000)))
        .min_by_key(|(_, (_, v))| v["steps"].as_array().unwrap().len())
        .expect("a finding");
    println!(
        "\nFOUND by `{}` with seed {}: {}",
        f.strategy, f.seed, f.text
    );
    std::fs::create_dir_all(dir).expect("the folder for found vectors");
    let path = dir.join(format!("{name}.vec.json"));
    std::fs::write(&path, to_text(&v)).expect("write the found vector");
    println!(
        "   {} steps, shrunk to {}; written to {}",
        f.world.steps.len(),
        v["steps"].as_array().unwrap().len(),
        path.display()
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => {
            for s in ALL {
                println!("{}\n   tries: {}\n   bound: {}", s.name, s.claim, s.bound);
            }
            ExitCode::SUCCESS
        }
        Some("run") => {
            let steps: u64 =
                arg(&args, "--steps").map_or(1_000_000, |v| v.parse().expect("--steps N"));
            let seconds: f64 =
                arg(&args, "--seconds").map_or(600.0, |v| v.parse().expect("--seconds S"));
            let seed: u64 = arg(&args, "--seed").map_or(1, |v| v.parse().expect("--seed K"));
            let only = arg(&args, "--only");
            let go_on = args.iter().any(|a| a == "--go-on");
            let found_dir = arg(&args, "--found").unwrap_or("../vectors/found".into());
            let which: Vec<_> = ALL
                .iter()
                .filter(|s| only.as_ref().is_none_or(|o| o == s.name))
                .collect();
            assert!(!which.is_empty(), "no such strategy");
            let n = which.len();
            // The budget is shared evenly; a strategy stops at its first finding.
            let each = steps / which.len() as u64;
            let slice = (each / 20).clamp(1_000, 50_000);
            let started = Instant::now();
            let (mut total, mut found) = (0u64, 0);
            for s in which {
                let began = Instant::now();
                let mut runs: Vec<Run> = vec![];
                let mut k = seed;
                let mut played = 0;
                while played < each && began.elapsed().as_secs_f64() < seconds / n as f64 {
                    let r = if go_on {
                        run_on(s, k, slice.min(each - played))
                    } else {
                        run(s, k, slice.min(each - played), Faults::NONE, true)
                    };
                    played += r.steps;
                    k += 1;
                    let stop = r.finding.is_some() && !go_on;
                    runs.push(r);
                    if stop {
                        break;
                    }
                }
                report(s.name, &runs, began.elapsed().as_secs_f64());
                let findings: Vec<&Finding> =
                    runs.iter().filter_map(|r| r.finding.as_ref()).collect();
                if !findings.is_empty() {
                    write_found(&findings, Path::new(&found_dir));
                    found += 1;
                }
                total += played;
            }
            println!(
                "\n{total} steps in {:.1} s; {found} of {} strategies found something",
                started.elapsed().as_secs_f64(),
                ALL.len()
            );
            if found > 0 {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Some("export") => {
            let (Some(name), Some(seed), Some(steps), Some(dir)) =
                (args.get(1), args.get(2), args.get(3), args.get(4))
            else {
                eprintln!("usage: ex-stress export <strategy> <seed> <steps> <dir>");
                return ExitCode::from(2);
            };
            let s = by_name(name).expect("a strategy of `ex-stress list`");
            let seed: u64 = seed.parse().expect("a seed");
            let worlds = ex_stress::strategies::traces(s, seed, steps.parse().expect("steps"));
            std::fs::create_dir_all(dir).expect("the folder");
            for (i, w) in worlds.iter().enumerate() {
                let file = format!("stress-{name}-{seed}-{i}");
                let note = format!("A trace of the stress driver: strategy `{name}`, seed {seed}, world {i}. It tries: {}. Written by the model: every engine must answer the same.", s.claim);
                let v = w.vector(&file, &["stress"], &note, None);
                std::fs::write(Path::new(dir).join(format!("{file}.vec.json")), to_text(&v))
                    .expect("write");
            }
            println!("{} worlds written to {dir}", worlds.len());
            ExitCode::SUCCESS
        }
        Some("faults") => {
            // Every planted fault against the strategy meant to find it.
            let budget: u64 =
                arg(&args, "--steps").map_or(200_000, |v| v.parse().expect("--steps N"));
            let mut missed = 0;
            println!(
                "{:<24} {:<14} {:>8} {:>5}  {:<10} what it said",
                "fault", "strategy", "steps", "seed", "caught by"
            );
            for p in ex_stress::strategies::PLANTED {
                match ex_stress::strategies::hunt(p, budget) {
                    Some(h) => println!(
                        "{:<24} {:<14} {:>8} {:>5}  {:<10} {}",
                        p.fault.name(),
                        p.strategy,
                        h.steps,
                        h.seed,
                        if h.by_bound { "bound" } else { "invariant" },
                        h.finding.text.chars().take(150).collect::<String>()
                    ),
                    None => {
                        missed += 1;
                        println!(
                            "{:<24} {:<14} NOT FOUND in {budget} steps",
                            p.fault.name(),
                            p.strategy
                        );
                    }
                }
            }
            if missed > 0 {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Some("refresh") => {
            // Plays the steps of every found vector of a folder again and
            // writes what the model answers NOW (after a change of the rules
            // or of the format); says where the finding no longer shows.
            let dir = Path::new(args.get(1).map_or("../vectors/found", String::as_str));
            let mut files: Vec<_> = std::fs::read_dir(dir)
                .expect("the folder")
                .map(|e| e.unwrap().path())
                .filter(|f| f.to_string_lossy().ends_with(".vec.json"))
                .collect();
            files.sort();
            for file in files {
                let v: serde_json::Value =
                    serde_json::from_str(&std::fs::read_to_string(&file).expect("read"))
                        .expect("json");
                let mut w = ex_stress::World::from_setup(v.clone(), Faults::NONE, false);
                for s in v["steps"].as_array().unwrap() {
                    w.time = s["time"].as_u64().unwrap() as u32;
                    let _ = w.act(
                        s["sender"].as_str().unwrap(),
                        ex_model::vector::action(s["action"].as_str().unwrap(), &s["args"])
                            .expect("an action"),
                    );
                }
                let rules: Vec<&str> = v["rules"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_str().unwrap())
                    .collect();
                let new = w.vector(
                    v["name"].as_str().unwrap(),
                    &rules,
                    v["note"].as_str().unwrap(),
                    Some(v["found"].clone()),
                );
                std::fs::write(&file, to_text(&new)).expect("write");
                println!(
                    "{}: {} steps written again",
                    file.display(),
                    new["steps"].as_array().unwrap().len()
                );
            }
            ExitCode::SUCCESS
        }
        Some("orphans") => {
            // Replays a vector on the model and says after which step a
            // generation with no order still has proceeds due.
            let text = std::fs::read_to_string(args.get(1).expect("a vector file")).expect("read");
            let v: serde_json::Value = serde_json::from_str(&text).expect("json");
            let mut w = ex_stress::World::from_setup(v.clone(), Faults::NONE, false);
            let mut seen = std::collections::BTreeSet::new();
            for (i, s) in v["steps"].as_array().unwrap().iter().enumerate() {
                let a = ex_model::vector::action(s["action"].as_str().unwrap(), &s["args"])
                    .expect("an action");
                w.time = s["time"].as_u64().unwrap() as u32;
                let r = w.act(s["sender"].as_str().unwrap(), a.clone());
                for (k, l) in &w.m.levels {
                    for (g, gen) in &l.gens {
                        if gen.n == 0 && gen.due > 0 && seen.insert((k.clone(), *g)) {
                            println!("after step {i} ({} {a:?} -> {}): level {k:?} generation {g}: {gen:?}", s["sender"], if r.is_ok() { "ok" } else { "refused" });
                        }
                    }
                }
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: ex-stress list | run [--steps N] [--seconds S] [--seed K] [--only name] [--found dir] [--go-on] | faults [--steps N] | refresh [dir] | orphans <vector> | export <strategy> <seed> <steps> <dir>");
            ExitCode::from(2)
        }
    }
}
