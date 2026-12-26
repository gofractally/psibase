//! The vector tool.
//!
//!   ex-vec check <dir|file>...   run every vector through the model and compare (the runner)
//!   ex-vec write <file>...       rewrite `expect` and `final` of the files from the model (the writer)
//!   ex-vec gen <dir>             write every vector of the scripts (src/scenarios.rs, scenarios2.rs) into <dir> and <dir>/stage2
//!   ex-vec faults <dir>          apply each planted fault; report the families that still pass
//!   ex-vec coverage <dir>        rules and refusal texts no vector covers; for stage 2, each with the vector that reaches it
//!   ex-vec owes <file>           what each account owes and holds in margin after each step, as a person is told it (JSON, to the standard output)

use ex_model::cover::forced_cover;
use ex_model::fault::{Fault, Faults};
use ex_model::{margin, math, scenarios, vector, Address, Model};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn files(paths: &[String]) -> Vec<PathBuf> {
    let mut out = vec![];
    for p in paths {
        let p = Path::new(p);
        if p.is_dir() {
            // The folder's own files (stage 1's), then those of its `stage2`.
            for dir in [p.to_path_buf(), p.join("stage2")] {
                let Ok(entries) = std::fs::read_dir(&dir) else {
                    continue;
                };
                let mut inside: Vec<PathBuf> = entries
                    .map(|e| e.unwrap().path())
                    .filter(|f| f.to_string_lossy().ends_with(".vec.json"))
                    .collect();
                inside.sort();
                out.extend(inside);
            }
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

/// A pool as the opening test reads it: base, quote, the kept product.
type PoolNow = (u64, u64, u128);

/// WHAT `account` OWES AND HOLDS in the margin account of market `id`, in
/// the figures a person is told. None: it holds nothing there and owes
/// nothing. Nothing is worked out here: each figure is one of the model's
/// own functions, asked of the rows the model has.
///
/// `held`: the margin rows. Where something is owed: `amount`
/// ([`margin::owed`], the interest up to the debt row's `time` in it),
/// `collateral` (the margin row of the other token), `ratePpm` (the
/// largest rate a year [`margin::per_year`] does not put above the stored
/// one), `interestDay` ([`margin::interest`] of `amount` for 86,400
/// seconds), `level` (the largest figure, in millionths, with which THE
/// OPENING TEST, [`margin::opening_ok`], still holds: the rule holds where
/// it is at or over the market's own) against the pool as it stands, and
/// `levelBefore` against `before`, the pool as it stood before the step
/// (what a preview of the step says); `at`, `inADay`, `dueAt`
/// ([`forced_cover`] of [`Model::line_of`] at `time`; null: no price
/// brings a cover); `profit`, what the loan has won or lost
/// ([`Model::profit`]; null: no figure).
fn owes_in(m: &Model, account: &str, id: u32, before: Option<PoolNow>, time: u32) -> Option<Value> {
    let mk = m.markets.get(&id)?;
    let row = Address::margin(account, id);
    let held = (
        m.ledger.balance(&row, mk.base),
        m.ledger.balance(&row, mk.quote),
    );
    let position = m.s2.margin.positions.get(&(account.to_string(), id));
    let Some(p) = position else {
        return (held != (0, 0))
            .then(|| json!({ "held": [held.0.to_string(), held.1.to_string()], "owes": null }));
    };
    let d = m.s2.margin.debts.get(&(id, p.token))?;
    let pp = m.s2.markets.get(&id)?.params.pos;
    let base_owed = p.token == mk.base;
    let amount = margin::owed(p.units, d.sd, d.shares);
    let ratio = m.s2.margin.ratio(id, p.token, p.step, Faults::NONE);
    let test = |pool: PoolNow, figure: u32| {
        let pool = if base_owed {
            margin::Pool {
                xd: pool.0,
                xc: pool.1,
                k: pool.2,
            }
        } else {
            margin::Pool {
                xd: pool.1,
                xc: pool.0,
                k: pool.2,
            }
        };
        let pos = margin::PositionParams {
            open_margin_ppm: figure,
            ..pp
        };
        margin::opening_ok(d.shares, d.sd, ratio, pool, mk.fee_ppm, &pos, Faults::NONE)
    };
    let level = |pool: PoolNow| math::largest(u32::MAX as u64, |figure| test(pool, figure as u32));
    let now = (mk.x, mk.y, mk.k);
    let line = m
        .line_of(account, id)
        .and_then(|(_, of)| forced_cover(&of, time, Faults::NONE));
    let pair =
        |p: ex_model::Pair| json!({ "base": p.base.to_string(), "quote": p.quote.to_string() });
    Some(json!({
        "held": [held.0.to_string(), held.1.to_string()],
        "owes": {
            "token": p.token,
            "amount": amount.to_string(),
            "collateral": (if base_owed { held.1 } else { held.0 }).to_string(),
            "ratePpm": math::largest(u32::MAX as u64, |ppm| margin::per_year(ppm as u32) <= d.rate),
            "interestDay": ((margin::interest(margin::fp(amount), d.rate, 86_400, Faults::NONE) >> margin::FP) as u64).to_string(),
            "level": level(now),
            "levelBefore": before.map(level),
            "at": line.map(|l| pair(l.at)),
            "inADay": line.map(|l| pair(l.in_a_day)),
            "dueAt": line.and_then(|l| l.due_at),
            "principal": p.principal.to_string(),
            "cost": p.cost.to_string(),
            "asOf": d.time,
            "profit": m.profit(account, id).map(|won| json!({
                "amount": won.amount.to_string(),
                "loss": won.loss,
                "ppm": won.ppm,
                "interest": won.interest.to_string(),
            })),
        },
    }))
}

/// `owes`: a vector's steps played as `write` plays them (one block a
/// step; in a stage 2 vector two steps with one `time` are one block),
/// and after each what every account of the vector owes and holds in
/// each market's margin account ([`owes_in`]). A step the model refuses
/// changes nothing and says its text.
fn owes(v: &Value) -> Result<Value, String> {
    let mut m = vector::setup(v)?;
    let stage2 = ex_model::vector2::is_stage2(v);
    let names: Vec<&str> = v
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or("accounts")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let steps = v.get("steps").and_then(Value::as_array).ok_or("steps")?;
    let (mut block, mut block_time) = (0u32, None);
    let mut out = vec![];
    for (i, step) in steps.iter().enumerate() {
        let at = |what: &str| format!("step {i}: {what}");
        let time = step
            .get("time")
            .and_then(Value::as_u64)
            .and_then(|t| u32::try_from(t).ok())
            .ok_or(at("time"))?;
        let sender = step
            .get("sender")
            .and_then(Value::as_str)
            .ok_or(at("sender"))?;
        let name = step
            .get("action")
            .and_then(Value::as_str)
            .ok_or(at("action"))?;
        let act = vector::action(name, step.get("args").ok_or(at("args"))?).map_err(|t| at(&t))?;
        if block_time != Some(time) || !stage2 {
            block = if stage2 { block + 1 } else { i as u32 + 1 };
            block_time = Some(time);
        }
        m.at_block(block);
        let before: BTreeMap<u32, PoolNow> = m
            .markets
            .iter()
            .map(|(id, k)| (*id, (k.x, k.y, k.k)))
            .collect();
        let refused = match m.step(time, sender, &act) {
            Ok((next, _)) => {
                m = next;
                None
            }
            Err(text) => Some(text),
        };
        let mut accounts = serde_json::Map::new();
        for account in &names {
            let mut markets = serde_json::Map::new();
            for id in m.markets.keys() {
                if let Some(figures) = owes_in(&m, account, *id, before.get(id).copied(), time) {
                    markets.insert(id.to_string(), figures);
                }
            }
            if !markets.is_empty() {
                accounts.insert(account.to_string(), Value::Object(markets));
            }
        }
        out.push(json!({ "time": time, "refused": refused, "accounts": accounts }));
    }
    Ok(json!({ "steps": out }))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((mode, rest)) = args.split_first() else {
        eprintln!("usage: ex-vec check|write|gen|faults|coverage|owes <paths>");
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
            std::fs::create_dir_all(dir.join("stage2")).expect("the folder stage2");
            for (name, input) in scenarios::all() {
                // A stage 2 vector (it states `config.open`) goes to `stage2/`:
                // a stage 1 driver plays every file of the folder itself.
                let dir = if ex_model::vector2::is_stage2(&input) {
                    dir.join("stage2")
                } else {
                    dir.to_path_buf()
                };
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
                    .filter(|n| f.has_family() && n.starts_with(&format!("{}-", f.family())))
                    .count();
                let verdict = if f.family().is_empty() {
                    "no family (held by the crate's tests)"
                } else if !f.has_family() {
                    "WAITS for its family (held by nothing yet)"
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
            // Stage 2: every rule and refusal of the sub-stages built, with the
            // first vector that reaches it.
            for (what, by) in ex_model::vector2::coverage(&all) {
                println!("stage 2 {what}: {}", by.as_deref().unwrap_or("NOT COVERED"));
            }
            bad = missing.len();
        }
        "owes" => {
            for p in files(rest) {
                match owes(&read(&p)) {
                    Ok(v) => println!("{v}"),
                    Err(t) => {
                        println!("FAIL {}: {t}", p.display());
                        bad += 1;
                    }
                }
            }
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
