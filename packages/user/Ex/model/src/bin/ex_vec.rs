//! The vector tool.
//!
//!   ex-vec check <dir|file>...   run every vector through the model and compare (the runner)
//!   ex-vec write <file>...       rewrite `expect` and `final` of the files from the model (the writer)
//!   ex-vec gen <dir>             write every vector of the scripts (src/scenarios.rs) into <dir>
//!   ex-vec faults <dir>          apply each planted fault; report the families that still pass
//!   ex-vec coverage <dir>        rules and refusal texts no vector covers

use ex_model::fault::{Fault, Faults};
use ex_model::{scenarios, vector};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn files(paths: &[String]) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in paths {
        let p = Path::new(p);
        if p.is_dir() {
            let mut inside: Vec<PathBuf> = std::fs::read_dir(p)
                .expect("read the folder")
                .map(|e| e.unwrap().path())
                .filter(|f| f.to_string_lossy().ends_with(".vec.json"))
                .collect();
            inside.sort();
            out.extend(inside);
        } else {
            out.push(p.to_path_buf());
        }
    }
    out
}

fn read(p: &Path) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
    )
    .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((mode, rest)) = args.split_first() else {
        eprintln!("usage: ex-vec check|write|gen|faults|coverage <paths>");
        return ExitCode::from(2);
    };
    let mut bad = 0;
    match mode.as_str() {
        "check" => {
            let all = files(rest);
            for p in &all {
                if let Err(t) = vector::check(&read(p), Faults::NONE) {
                    println!("FAIL {}: {t}", p.display());
                    bad += 1;
                }
            }
            println!("{} vectors, {bad} failed", all.len());
        }
        "write" => {
            for p in files(rest) {
                match vector::write(&read(&p), Faults::NONE) {
                    Ok(v) => std::fs::write(&p, vector::to_text(&v)).expect("write"),
                    Err(t) => {
                        println!("FAIL {}: {t}", p.display());
                        bad += 1;
                    }
                }
            }
        }
        "gen" => {
            let dir = Path::new(&rest[0]);
            for (name, input) in scenarios::all() {
                match vector::write(&input, Faults::NONE) {
                    Ok(v) => {
                        std::fs::write(dir.join(format!("{name}.vec.json")), vector::to_text(&v))
                            .expect("write")
                    }
                    Err(t) => {
                        println!("FAIL {name}: {t}");
                        bad += 1;
                    }
                }
            }
        }
        "faults" => {
            let all: Vec<(PathBuf, Value)> = files(rest)
                .into_iter()
                .map(|p| (p.clone(), read(&p)))
                .collect();
            for f in Fault::ALL {
                let caught: Vec<String> = all
                    .iter()
                    .filter(|(_, v)| vector::check(v, Faults::one(*f)).is_err())
                    .map(|(p, _)| {
                        p.file_name()
                            .unwrap()
                            .to_string_lossy()
                            .replace(".vec.json", "")
                    })
                    .collect();
                let in_family = caught
                    .iter()
                    .filter(|n| {
                        !f.family().is_empty() && n.starts_with(&format!("{}-", f.family()))
                    })
                    .count();
                let verdict = if f.family().is_empty() {
                    "no family (held by the crate's tests)"
                } else if in_family > 0 {
                    "caught"
                } else {
                    "STILL PASSES"
                };
                if verdict == "STILL PASSES" {
                    bad += 1;
                }
                println!("{verdict}: {} [{}] ({}): {} vectors fail, {in_family} of its family; first: {}", f.name(), f.family(), f.what(), caught.len(), caught.first().map_or("-", |s| s));
            }
        }
        "coverage" => {
            let all: Vec<Value> = files(rest).iter().map(|p| read(p)).collect();
            let missing = vector::uncovered(&all);
            for m in &missing {
                println!("NOT COVERED: {m}");
            }
            println!(
                "{} vectors, {} rules and {} refusal texts looked for, {} not covered",
                all.len(),
                vector::RULES.len(),
                vector::TEXTS.len(),
                missing.len()
            );
            bad = missing.len();
        }
        _ => {
            eprintln!("unknown mode {mode}");
            return ExitCode::from(2);
        }
    }
    if bad > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
