//! Transaction traces: as text for a report, as JSON, and compared with the
//! traces a C++ node returned.
//!
//! **Where the C++ traces come from.** `capture_chain.py` records, for every
//! transaction it pushes over HTTP (`POST /push_transaction?wait_for=block`
//! on the `transact` service), the packed transaction, the node's head block
//! when it was pushed, and the answer: the JSON of the `TransactionTrace`
//! in the `PushReply` (`packages/system/Transact/PUSH-LEVELS.md`), which is
//! the one the producer made when it executed the transaction in a block
//! or, for a transaction whose trial failed, the trial's (the speculative
//! run of `r-transact`); for a transaction the node did not accept, the
//! status and the text of the error. (A capture made before
//! gofractally/psibase#2419 asked for `applied` and has the bare trace as
//! the answer: the same member, `trace`, of an entry.)
//!
//! **What is compared.** Every field of the trace but `totalTime` (wall
//! time): which actions ran, in which order and nesting, the arguments and
//! return value of each, console output, and each error text.
//!
//! **One structural difference is expected and is the C++'s own**: a call
//! that changes the run mode (`call` with `runModeRpc` or
//! `runModeCallback`) is executed by a producer, which records its return
//! value in the block; a node that applies the block does not run an `rpc`
//! callee at all, and takes the return value of either from the block
//! (`TransactionContext.cpp:479-543`). So the producer's trace has the
//! callee's action trace where the applying node's has an empty action
//! trace with the same return value. That case is recognized (the inner
//! trace here has no action) and compared by return value alone; it is
//! counted.

use psibase::TransactionTrace;
use serde_json::Value;

/// The trace as indented text.
pub fn render(trace: &TransactionTrace) -> String {
    trace.to_string()
}

/// The trace as the JSON a node answers a pushed transaction with.
pub fn to_json(trace: &TransactionTrace) -> Value {
    serde_json::to_value(trace).unwrap_or(Value::Null)
}

/// One transaction pushed to the C++ node and what it answered.
pub struct Recorded {
    /// The node's head block when the transaction was pushed, and after it
    /// answered.
    pub head: Option<u32>,
    pub head_after: Option<u32>,
    /// The packed `SignedTransaction`.
    pub packed: Vec<u8>,
    pub status: u64,
    /// The trace, when the node answered with one.
    pub trace: Option<Value>,
    /// The text of the answer otherwise.
    pub text: Option<String>,
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Reads `traces.jsonl` of a capture.
pub fn read_recorded(path: &std::path::Path) -> Result<Vec<Recorded>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut result = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let entry: Value = serde_json::from_str(line)
            .map_err(|e| format!("{}:{}: {e}", path.display(), number + 1))?;
        let packed = entry
            .get("packed")
            .and_then(Value::as_str)
            .and_then(unhex)
            .ok_or_else(|| format!("{}:{}: no packed transaction", path.display(), number + 1))?;
        result.push(Recorded {
            head: entry.get("head").and_then(Value::as_u64).map(|n| n as u32),
            head_after: entry
                .get("headAfter")
                .and_then(Value::as_u64)
                .map(|n| n as u32),
            packed,
            status: entry.get("status").and_then(Value::as_u64).unwrap_or(0),
            trace: entry.get("trace").cloned(),
            text: entry
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
    Ok(result)
}

/// What a comparison found equal.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compared {
    /// Action traces compared in full (the root actions and every nested
    /// one).
    pub actions: u64,
    /// Inner traces of run-mode calls compared by return value alone.
    pub subjective_calls: u64,
}

fn is_default_action(action: &Value) -> bool {
    let zero = |name: &str| {
        action
            .get(name)
            .and_then(Value::as_str)
            .is_some_and(str::is_empty)
    };
    zero("sender") && zero("service") && zero("method")
}

fn short(value: &Value) -> String {
    let text = value.to_string();
    if text.len() > 300 {
        format!("{}... ({} characters)", &text[..300], text.len())
    } else {
        text
    }
}

fn compare_value(path: &str, cpp: &Value, here: &Value) -> Result<(), String> {
    if cpp == here {
        Ok(())
    } else {
        Err(format!("{path}: C++ {} / here {}", short(cpp), short(here)))
    }
}

fn compare_action(
    path: &str,
    cpp: &Value,
    here: &Value,
    compared: &mut Compared,
) -> Result<(), String> {
    // The trace of a run-mode call on a node that applies the block.
    if let (Some(here_action), Some(cpp_action)) = (here.get("action"), cpp.get("action")) {
        if is_default_action(here_action) && !is_default_action(cpp_action) {
            compare_value(
                &format!("{path}.rawRetval"),
                &cpp["rawRetval"],
                &here["rawRetval"],
            )?;
            compared.subjective_calls += 1;
            return Ok(());
        }
    }
    for field in ["action", "rawRetval", "error"] {
        compare_value(&format!("{path}.{field}"), &cpp[field], &here[field])?;
    }
    let empty = Vec::new();
    let cpp_inner = cpp["innerTraces"].as_array().unwrap_or(&empty);
    let here_inner = here["innerTraces"].as_array().unwrap_or(&empty);
    for (index, (c, h)) in cpp_inner.iter().zip(here_inner).enumerate() {
        let path = format!("{path}.innerTraces[{index}]");
        let (c, h) = (&c["inner"], &h["inner"]);
        match (c.get("ActionTrace"), h.get("ActionTrace")) {
            (Some(c), Some(h)) => compare_action(&path, c, h, compared)?,
            _ => compare_value(&path, c, h)?,
        }
    }
    if cpp_inner.len() != here_inner.len() {
        return Err(format!(
            "{path}.innerTraces: {} in C++, {} here; the first one more: {}",
            cpp_inner.len(),
            here_inner.len(),
            short(
                cpp_inner
                    .get(here_inner.len())
                    .or_else(|| here_inner.get(cpp_inner.len()))
                    .unwrap_or(&Value::Null)
            )
        ));
    }
    compared.actions += 1;
    Ok(())
}

/// Compares the trace a C++ node returned with the trace made here. `Err`
/// names the first field that differs, with both values.
pub fn compare(cpp: &Value, here: &TransactionTrace) -> Result<Compared, String> {
    let here = to_json(here);
    let mut compared = Compared::default();
    compare_value("error", &cpp["error"], &here["error"])?;
    let empty = Vec::new();
    let cpp_actions = cpp["actionTraces"].as_array().unwrap_or(&empty);
    let here_actions = here["actionTraces"].as_array().unwrap_or(&empty);
    if cpp_actions.len() != here_actions.len() {
        // (the errors are equal, or the line above had said so: it is
        // given, since it says which refusal the two disagree on)
        return Err(format!(
            "actionTraces: {} in C++, {} here; the error of both: {}; the first one more: {}",
            cpp_actions.len(),
            here_actions.len(),
            short(&cpp["error"]),
            short(
                cpp_actions
                    .get(here_actions.len())
                    .or_else(|| here_actions.get(cpp_actions.len()))
                    .unwrap_or(&Value::Null)
            )
        ));
    }
    for (index, (c, h)) in cpp_actions.iter().zip(here_actions).enumerate() {
        compare_action(&format!("actionTraces[{index}]"), c, h, &mut compared)?;
    }
    Ok(compared)
}
