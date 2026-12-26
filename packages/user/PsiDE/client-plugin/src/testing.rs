//! A command invokes only the local test engine. No transaction, no wallet,
//! no Files permission. A caller may supply one explicit JSON file handle.
use psibase_client_plugin::{command::Progress, host, Error, Result};
use pside_test_chain::{run, MAX_SCRIPT, SCRIPT};

fn line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(2048)
        .collect()
}

pub async fn test(suite: String, report: Option<String>) -> Result<Progress> {
    let format = report.as_deref().unwrap_or("text");
    if !matches!(format, "text" | "json") {
        return Err(Error::new("Use --report json or --report text."));
    }
    let script = match suite.as_str() {
        "tickets" => SCRIPT.to_owned(),
        "file" => {
            let files = host::pick_files(host::PickOptions {
                title: "Choose a local test script".into(),
                files: true,
                folders: false,
                multiple: false,
            })
            .await?;
            let [file] = files.as_slice() else {
                return Err(Error::new("Supply one test script."));
            };
            if file.size == 0 || file.size > MAX_SCRIPT as u64 {
                return Err(Error::new("Supply a nonempty test script up to 2 MiB."));
            }
            let bytes = host::read_file(file.handle, 0, file.size as u32).await?;
            if bytes.len() != file.size as usize {
                return Err(Error::new("Incomplete test script."));
            }
            String::from_utf8(bytes).map_err(|_| Error::new("The script must be UTF-8 JSON."))?
        }
        _ => {
            return Err(Error::new(
                "Use clpsi pside test tickets or clpsi pside test file test/chain.json.",
            ))
        }
    };
    let result = run(&script).map_err(|e| Error::new(line(&e)))?;
    if result["ok"] != true {
        let name = result["results"]
            .as_array()
            .and_then(|v| v.last())
            .and_then(|s| s["name"].as_str())
            .unwrap_or("test chain");
        return Err(Error::new(line(&format!(
            "FAIL {name}: {}",
            result["error"].as_str().unwrap_or("failed assertion")
        ))));
    }
    if format == "json" {
        return Ok(Progress::done(vec![result.to_string()]));
    }
    let steps = result["results"]
        .as_array()
        .ok_or_else(|| Error::new("Invalid chain report"))?;
    let mut lines = vec![format!(
        "Tickets · local chain · block {} · {} verified modules",
        result["block"],
        result["services"].as_array().map_or(0, |v| v.len())
    )];
    let mut queries = 0;
    for s in steps {
        let actor = s["actor"].as_str().unwrap_or("");
        let name = s["name"].as_str().unwrap_or("");
        let note = s["refused"]
            .as_str()
            .map(|s| format!("  [refused: {s}]"))
            .unwrap_or_default();
        lines.push(line(&format!("PASS  {actor:8}  {name}{note}")));
        queries += s["queries"].as_u64().unwrap_or_default();
    }
    lines.push(format!(
        "{} passed · {queries} PQL reads · {} events",
        steps.len(),
        result["events"]
    ));
    if let Some(samples) = result["efficiency"].as_array() {
        let mut payload = 0;
        let mut transactions = 0;
        let (mut requests, mut replies) = (0, 0);
        let (mut reads, mut writes) = (0, 0);
        for sample in samples {
            transactions += sample["transactionBytes"].as_u64().unwrap_or(0);
            for a in sample["actions"].as_array().into_iter().flatten() {
                payload += a[1].as_u64().unwrap_or(0);
            }
            for q in sample["queries"].as_array().into_iter().flatten() {
                if !q[0].as_str().unwrap_or("").ends_with(" schema") {
                    requests += q[1].as_u64().unwrap_or(0);
                    replies += q[2].as_u64().unwrap_or(0);
                }
            }
            if let Some(table) = sample["rows"].as_object() {
                for m in table.values() {
                    reads += m["rowsRead"].as_u64().unwrap_or(0);
                    writes += m["rowsWritten"].as_u64().unwrap_or(0);
                }
            }
        }
        lines.push(format!("Data efficiency · {payload} B arguments · {transactions} B transactions · {requests} B requests · {replies} B replies · {reads} rows read · {writes} puts"));
    }
    lines.push(format!(
        "Digest  {}",
        result["digest"].as_str().unwrap_or("")
    ));
    Ok(Progress::done(lines))
}
