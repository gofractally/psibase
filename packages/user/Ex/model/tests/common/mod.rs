#![allow(dead_code)]
use ex_model::fault::Faults;
use ex_model::vector;
use serde_json::Value;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vectors")
}

/// Every vector file: `(name, text)`. Stage 2's are in `stage2/` beside
/// stage 1's (a stage 1 driver plays every file of the folder itself).
pub fn files() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir())
        .expect("the vectors folder")
        .chain(std::fs::read_dir(dir().join("stage2")).expect("the folder vectors/stage2"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".vec.json"))
        .map(|p| {
            (
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .replace(".vec.json", ""),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

pub fn all() -> Vec<(String, Value)> {
    files()
        .into_iter()
        .map(|(n, t)| (n, serde_json::from_str(&t).unwrap()))
        .collect()
}

pub fn file(name: &str) -> Value {
    let text = std::fs::read_to_string(dir().join(format!("{name}.vec.json")))
        .or_else(|_| std::fs::read_to_string(dir().join(format!("stage2/{name}.vec.json"))));
    serde_json::from_str(&text.unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap()
}

/// The vector of that name as the MODEL answers it now (not as the file says).
pub fn run(name: &str) -> Value {
    vector::write(&file(name), Faults::NONE).unwrap_or_else(|t| panic!("{name}: {t}"))
}

pub fn expect(v: &Value, step: usize) -> &Value {
    &v["steps"][step]["expect"]
}

pub fn result(v: &Value, step: usize) -> &Value {
    let e = expect(v, step);
    assert!(
        e["refused"].is_null(),
        "step {step} was refused: {}",
        e["refused"]
    );
    &e["result"]
}

pub fn refused(v: &Value, step: usize) -> &str {
    expect(v, step)["refused"]
        .as_str()
        .unwrap_or_else(|| panic!("step {step} was not refused"))
}

/// `[from, to, token, amount]` of each transfer of a step.
pub fn transfers(v: &Value, step: usize) -> Vec<(String, String, u64, String)> {
    expect(v, step)["transfers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["from"].as_str().unwrap().into(),
                t["to"].as_str().unwrap().into(),
                t["token"].as_u64().unwrap(),
                t["amount"].as_str().unwrap().into(),
            )
        })
        .collect()
}

pub fn row(v: &Value, address: &str, token: u64) -> String {
    v["final"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["address"] == address && r["token"] == token)
        .map_or("absent".into(), |r| r["amount"].as_str().unwrap().into())
}

pub fn t(from: &str, to: &str, token: u64, amount: &str) -> (String, String, u64, String) {
    (from.into(), to.into(), token, amount.into())
}

/// The model after the first `steps` steps of a vector file, each of them
/// checked against the invariants.
pub fn state(name: &str, steps: usize) -> ex_model::Model {
    let v = file(name);
    let mut m = vector::setup(&v).unwrap();
    for (i, step) in v["steps"]
        .as_array()
        .unwrap()
        .iter()
        .take(steps)
        .enumerate()
    {
        let sender = step["sender"].as_str().unwrap();
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        if let Ok((next, out)) = m.step(step["time"].as_u64().unwrap() as u32, sender, &act) {
            ex_model::check::check_invariants(&m, sender, &act, &next, &out)
                .unwrap_or_else(|t| panic!("{name} step {i}: {t}"));
            m = next;
        }
    }
    m
}

pub fn num(v: &Value) -> u128 {
    match v {
        Value::String(s) => s.parse().unwrap_or_else(|_| panic!("not a number: {s}")),
        other => other
            .as_u64()
            .unwrap_or_else(|| panic!("not a number: {other}")) as u128,
    }
}
