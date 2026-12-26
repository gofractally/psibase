//! A disposable application test chain. The only writable state belongs to
//! this run. Input selects transactions, it cannot edit the reference results.
mod actions;
mod db;
mod kit;
#[cfg(feature = "live")]
mod live;
mod meter;
#[path = "../../../Tickets/client/tickets_pass.rs"]
mod pass;
#[cfg(feature = "live")]
mod psi;
mod query;
mod vm;
use psibase::{
    account, sha256, AccountNumber as Account, Action, ProcessTransactionArgs, Transaction,
};
use psio::{from_hex as hex, to_hex_lower as hx, to_pssz};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use vm::{Chain, Runtime};

fn err(e: impl ToString) -> String {
    e.to_string()
}
type R<T> = Result<T, String>;
type Delta = (u32, String, Option<String>);
#[derive(Deserialize)]
struct Reference {
    seed: Vec<(u32, String, String)>,
    steps: Vec<Example>,
    #[serde(rename = "chainId")]
    chain_id: String,
    clock: u32,
    block: u32,
    events: Vec<Value>,
    pass: String,
    #[serde(rename = "codeHashes")]
    hashes: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct Example {
    actor: String,
    name: String,
    transaction: String,
    proofs: Vec<String>,
    error: Option<String>,
    expect: Vec<Delta>,
    #[serde(default)]
    queries: Vec<Query>,
}
#[derive(Deserialize)]
struct Query {
    name: String,
    action: Call,
    expect: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    sender: String,
    service: String,
    method: String,
    bytes: String,
}
impl Call {
    fn pack(&self) -> R<Action> {
        Ok(Action {
            sender: Account::from_exact(&self.sender).map_err(err)?,
            service: Account::from_exact(&self.service).map_err(err)?,
            method: self.method.parse().map_err(err)?,
            rawData: hex(&self.bytes).map_err(err)?,
        })
    }
}
mod script;
use script::{Script, Step};
fn tracked(id: u64) -> bool {
    [account!("tickets"), account!("tokens"), account!("nft")]
        .iter()
        .any(|a| a.value == id)
}
fn delta(before: &db::Rows, after: &db::Rows, locals: &BTreeSet<u64>) -> Vec<Delta> {
    before
        .keys()
        .chain(after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|k| {
            k.0 == 0
                && k.1.len() >= 8
                && {
                    let id = u64::from_be_bytes(k.1[..8].try_into().unwrap());
                    tracked(id) || locals.contains(&id)
                }
                && before.get(*k) != after.get(*k)
        })
        .map(|k| (k.0, hx(&k.1), after.get(k).map(hx)))
        .collect()
}
// Node stamps service identity and flags. Live readers receive only the body;
// the regression trace compares the full wire including the audience.
fn stamp_event(id: u64, kind: u32, bytes: &mut [u8]) -> R<(usize, Option<Vec<Account>>)> {
    let ev = psibase::unpack_event(bytes).ok_or("invalid event")?;
    let bit = ev.r#type & psibase::UI_EVENT_TYPE_BITS;
    if kind > 1 || bit.count_ones() != 1 {
        return Err("incorrect event kind".into());
    }
    let mark = if kind == 0 && ev.readers.is_some() && ev.r#type & psibase::UI_EVENT_NOTIFY_BIT != 0
    {
        ev.r#type & psibase::UI_EVENT_MARK_BITS
    } else {
        0
    };
    let start = 4 + u16::from_le_bytes(bytes[4..6].try_into().unwrap()) as usize;
    bytes[start..start + 8].copy_from_slice(&id.to_le_bytes());
    bytes[start + 8..start + 16]
        .copy_from_slice(&(bit | (1u64 << (56 + kind)) | mark).to_le_bytes());
    Ok((start - 2, ev.readers))
}
fn record(id: u64, kind: u32, mut bytes: Vec<u8>) -> R<Value> {
    stamp_event(id, kind, &mut bytes)?;
    Ok(json!({"service":Account::new(id).to_string(),"kind":kind,"bytes":hx(bytes)}))
}
fn baseline() -> R<(Reference, Value, Chain)> {
    let mut reference: Reference = serde_json::from_slice(kit::FIXTURE).map_err(err)?;
    let manifest: Value = serde_json::from_str(kit::MANIFEST).map_err(err)?;
    for entry in manifest["services"]
        .as_array()
        .ok_or("Missing service lock")?
    {
        let account = entry["account"].as_str().ok_or("Missing service name")?;
        let h = reference
            .hashes
            .get(account)
            .ok_or("Missing native service code hash")?;
        if entry["sha256"] != *h {
            return Err(format!("Native reference code differs for {account}"));
        }
    }
    let mut state = Chain {
        clock: reference.clock,
        ..Default::default()
    };
    for (d, k, v) in std::mem::take(&mut reference.seed) {
        state
            .rows
            .insert((d, hex(&k).map_err(err)?), hex(&v).map_err(err)?);
    }
    Ok((reference, manifest, state))
}

fn check_size(state: &Chain) -> R<()> {
    if state.rows.len() > 20000
        || state
            .rows
            .iter()
            .map(|((_, k), v)| k.len() + v.len())
            .sum::<usize>()
            > 8 << 20
    {
        return Err("Sandbox state limit".into());
    }
    Ok(())
}

// Verify each proof in the same isolated execution as the transaction.
// This also keeps sender and proof checks identical on both test paths.
fn transaction(
    tx: &Transaction,
    proofs: &[Vec<u8>],
    head: &psibase::BlockInfo,
) -> R<([u8; 32], Vec<Action>, usize)> {
    if tx.claims.len() != proofs.len() {
        return Err("Missing proof".into());
    }
    // Both the native scenario and the worker always reference the current
    // head. Its full id is part of the signed hash, but not the transaction id.
    if tx.tapos.refBlockIndex != psibase::recent_block_slots(head.header.blockNum).0 {
        return Err("Transaction does not name the local head".into());
    }
    psibase::claim_gas::run_limit(
        psibase::claim_gas::DEFAULT_PAIR,
        tx.tapos.claimBudget,
        proofs.len(),
    )
    .map_err(err)?;
    let bytes = to_pssz(tx);
    let digest = sha256(&bytes);
    let signed = psibase::signed_hash(&head.blockId, &digest);
    let mut actions = Vec::with_capacity(proofs.len() + 1);
    for (claim, proof) in tx.claims.iter().zip(proofs) {
        if claim.service != account!("verify-tkt") {
            return Err("Unrecognized proof verifier".into());
        }
        actions.push(psibase::make_verify(&signed, claim, proof));
    }
    let body = ProcessTransactionArgs {
        transaction: psio::pssz::Nested::new(tx).map_err(err)?,
    };
    actions.push(Action {
        sender: Account::default(),
        service: account!("transact"),
        method: Default::default(),
        rawData: to_pssz(&body),
    });
    Ok((digest, actions, bytes.len()))
}

fn return_values(rets: &[Vec<u8>], action_count: usize) -> R<Vec<String>> {
    let raw = rets.last().ok_or("Missing action results")?;
    if raw.is_empty() {
        return Ok(vec![String::new(); action_count]);
    }
    let values = psio::from_pssz::<Vec<Vec<u8>>>(raw).map_err(err)?;
    if values.len() != action_count {
        return Err("Wrong result count".into());
    }
    Ok(values.iter().map(hx).collect())
}

pub const SCRIPT: &str = include_str!("../kit/chain.json");
pub const MAX_SCRIPT: usize = 2 * 1024 * 1024;
pub fn run(script: &str) -> R<Value> {
    if script.len() > MAX_SCRIPT {
        return Err("Script exceeds 2 MiB".into());
    }
    let script: Script = serde_json::from_str(script).map_err(err)?;
    if script.suite != "tickets" || script.steps.is_empty() || script.steps.len() > 64 {
        return Err("Use the tickets suite with 1 to 64 steps.".into());
    }
    let (reference, mut manifest, mut state) = baseline()?;
    let status: psibase::StatusRow = psio::from_pssz(
        state
            .rows
            .get(&(2, psio::to_key(&psibase::status_key())))
            .ok_or("Missing native status")?,
    )
    .map_err(err)?;
    let head = status.head.as_ref().ok_or("Missing native head")?;
    let kit = kit_hash();
    if script.kit.as_ref().is_some_and(|k| k != &kit) {
        return Err("Scenario requires a different network kit.".into());
    }
    if script.install.len() > 4 {
        return Err("Install up to four local modules.".into());
    }
    let vm = Runtime::new(&script.install)?;
    #[cfg(feature = "live")]
    if let Some(fixture) = script.fixture.as_deref() {
        if fixture != "psi" {
            return Err("Unknown test fixture".into());
        }
        psi::script(&vm, &mut state)?;
        manifest["fixture"] = json!(fixture);
    }
    let locals = script
        .install
        .iter()
        .map(|d| {
            Account::from_exact(&d.account)
                .map(|a| a.value)
                .map_err(err)
        })
        .collect::<R<BTreeSet<_>>>()?;
    for d in &script.install {
        manifest["services"]
            .as_array_mut()
            .unwrap()
            .push(json!({"account":d.account,"version":"local","sha256":d.sha256}));
    }
    let mut saves = script::Saves::new();
    let mut results = Vec::new();
    let mut efficiency = Vec::new();
    let mut events = Vec::new();
    let mut full = manifest.get("fixture").is_none()
        && script.install.is_empty()
        && script.steps.len() == reference.steps.len();
    let mut failed = None;
    for (index, step) in script.steps.iter().enumerate() {
        vm.meter.take();
        let Step::Transaction {
            run,
            name,
            actor,
            actions: inputs,
            expect,
            returns,
        } = step
        else {
            full = false;
            let report = script::operation(step, &vm, &mut state, &mut saves, &mut events)?;
            failed = report["error"].as_str().map(str::to_owned);
            efficiency.push(vm.meter.take());
            results.push(report);
            if failed.is_some() {
                break;
            }
            continue;
        };
        let (which, ex) = if let Some(r) = run {
            reference
                .steps
                .iter()
                .enumerate()
                .find(|(_, x)| &x.name == r)
                .ok_or_else(|| format!("Unknown test action: {r}"))?
        } else {
            (usize::MAX, &reference.steps[0])
        };
        if actor.is_empty() || actor.len() > 63 || expect.is_empty() || expect.len() > 400 {
            return Err("Provide a test account and expected outcome".into());
        }
        let sender = Account::from_exact(actor).map_err(err)?;
        let title = name
            .as_ref()
            .or(run.as_ref())
            .map(String::as_str)
            .unwrap_or("Transaction");
        let mut tx: Transaction =
            psio::from_pssz(&hex(&ex.transaction).map_err(err)?).map_err(err)?;
        if let Some(items) = inputs {
            if items.is_empty() || items.len() > 32 {
                return Err("Provide 1–32 actions".into());
            }
            tx.actions = items
                .iter()
                .map(|a| a.action(sender, &script.install))
                .collect::<R<Vec<_>>>()?;
        } else if run.is_none() {
            return Err("Provide actions or a named run".into());
        } else if actor != &ex.actor {
            for action in &mut tx.actions {
                action.sender = sender
            }
        }
        if state.clock != reference.clock {
            tx.tapos.expiration = psibase::TimePointSec::from_ticks(i64::from(state.clock) + 2);
        }
        let exact = run.is_some()
            && actor == &ex.actor
            && expect == ex.error.as_deref().unwrap_or("ok")
            && hx(to_pssz(&tx)) == ex.transaction;
        full = full && index == which && exact;
        let mut scan_trace = Vec::new();
        let scan = if exact && ex.name == "Admit once with the 72-byte pass" {
            Some(query::evidence(
                &vm,
                &state,
                tx.actions[0].sender,
                &reference.pass,
                &mut scan_trace,
            )?)
        } else {
            None
        };
        let proofs = ex
            .proofs
            .iter()
            .map(|p| hex(p).map_err(err))
            .collect::<R<Vec<_>>>()?;
        if let Some(evidence) = &scan {
            if tx.claims.len() != 1
                || tx.claims[0].rawData != evidence.claim
                || proofs.len() != 1
                || proofs[0] != evidence.proof
            {
                return Err("The 72-byte pass did not produce the native evidence".into());
            }
        }
        let (_, actions, packed_size) = transaction(&tx, &proofs, head)?;
        vm.meter.borrow_mut().transaction(&tx, &proofs, packed_size);
        let before = state.rows.clone();
        let mut exec = vm
            .transact(&mut state, &actions)
            .map_err(|e| format!("{title}: {e}"))?;
        if scan.is_some() {
            scan_trace.push("tickets.decodePass".to_string());
            scan_trace.append(&mut exec.trace);
            exec.trace = scan_trace;
        }
        let observed = exec.rejected.as_deref().unwrap_or("ok");
        let changes = delta(&before, &state.rows, &locals);
        let mut issue = if exec.rejected.is_some()
            && expect != "ok"
            && !expect.trim().is_empty()
            && observed.contains(expect.as_str())
            || exec.rejected.is_none() && expect == "ok"
        {
            None
        } else {
            Some(format!("Expected {expect}, observed {observed}"))
        };
        if exec.rejected.is_some() && before != state.rows {
            return Err("Failed rollback".into());
        }
        if exact && changes != ex.expect && issue.is_none() {
            let n = changes
                .iter()
                .zip(&ex.expect)
                .take_while(|(a, b)| a == b)
                .count();
            issue = Some(format!(
                "Native state mismatch at change {}. Observed {:?}, expected {:?}",
                n + 1,
                changes.get(n),
                ex.expect.get(n)
            ));
        }
        let prev = events.len();
        let mut queries = usize::from(scan.is_some());
        if exec.rejected.is_none() {
            for (service, kind, bytes) in exec.events {
                if tracked(service) || locals.contains(&service) {
                    events.push(record(service, kind, bytes)?)
                }
            }
        }
        if exact && issue.is_none() {
            for q in &ex.queries {
                let mut fork = state.clone();
                let action = q.action.pack()?;
                let rpc = vm.transact(&mut fork, std::slice::from_ref(&action))?;
                if let Some(data) = rpc.rets.first() {
                    vm.meter.borrow_mut().rpc(&action, data);
                }
                exec.trace.extend(rpc.trace);
                if rpc.rejected.is_some()
                    || rpc.rets.first() != Some(&hex(&q.expect).map_err(err)?)
                    || !rpc.events.is_empty()
                    || state.rows != fork.rows
                {
                    issue = Some(format!(
                        "{}: query reply differs from psitest ({:?})",
                        q.name, rpc.rejected
                    ));
                    break;
                }
                queries += 1;
            }
        }
        if full && index + 1 == script.steps.len() && events != reference.events && issue.is_none()
        {
            let n = events
                .iter()
                .zip(&reference.events)
                .take_while(|(a, b)| a == b)
                .count();
            issue = Some(format!(
                "Event {} diverges from the native log of {} events ({} emitted)",
                n + 1,
                reference.events.len(),
                events.len()
            ));
        }
        let mut report = json!({"name":title,"actor":actor,"trace":exec.trace,"events":events.len()-prev,"changes":changes.len(),"queries":queries,"ok":issue.is_none()});
        if run.is_none() && exec.rejected.is_none() {
            let values = return_values(&exec.rets, tx.actions.len())?;
            for (a, v) in tx.actions.iter().zip(&values) {
                if a.method == psibase::MethodNumber::from_name("serveSys") {
                    vm.meter.borrow_mut().rpc(a, &hex(v).map_err(err)?);
                }
            }
            if returns.as_ref().is_some_and(|expected| expected != &values) {
                issue = Some(format!("Unexpected return values {values:?}"));
                report["ok"] = json!(false)
            }
            report["returns"] = json!(values);
        } else if returns.is_some() {
            return Err("returns is only for custom successful transactions".into());
        }
        if let Some(reason) = exec.rejected {
            report["refused"] = json!(reason)
        }
        if let Some(msg) = &issue {
            report["error"] = json!(msg)
        }
        efficiency.push(vm.meter.take());
        results.push(report);
        if issue.is_some() {
            failed = issue;
            break;
        }
        check_size(&state)?;
    }
    let rows: Vec<_> = state.rows.into_iter().collect();
    let digest = hx(sha256(
        &serde_json::to_vec(&(&kit, &manifest["services"], &rows, &events, &results))
            .map_err(err)?,
    ));
    let mut report = json!({"kit":kit,"chainId":reference.chain_id,"clock":state.clock,"block":reference.block,
        "ok":failed.is_none(),"services":manifest["services"],"results":results,"efficiency":efficiency,"events":events.len(),"digest":digest,"nativeParity":full && failed.is_none()});
    if let Some(fixture) = manifest.get("fixture") {
        report["fixture"] = fixture.clone();
    }
    if let Some(error) = failed {
        report["error"] = json!(error)
    }
    Ok(report)
}
#[cfg(target_family = "wasm")]
mod wasm {
    use super::*;
    use std::cell::RefCell;
    thread_local! {static IO:RefCell<Vec<u8>>=const {RefCell::new(Vec::new())};}
    #[no_mangle]
    pub extern "C" fn chain_input(n: u32) -> u32 {
        if n as usize > MAX_SCRIPT {
            return 0;
        }
        IO.with(|buf| {
            let mut data = buf.borrow_mut();
            data.resize(n as usize, 0);
            data.as_mut_ptr() as u32
        })
    }
    #[cfg(feature = "live")]
    #[no_mangle]
    pub extern "C" fn chain_live() -> u64 {
        thread_local! {static SESSION: RefCell<Option<live::Session>>=const {RefCell::new(None)};}
        IO.with(|buf| {
            let mut data = buf.borrow_mut();
            let report = SESSION
                .with(|session| live::run(&mut session.borrow_mut(), &data))
                .unwrap_or_else(|e| json!({"ok":false,"error":e}));
            *data = serde_json::to_vec(&report).unwrap();
            ((data.len() as u64) << 32) | (data.as_ptr() as u64)
        })
    }
    #[no_mangle]
    pub extern "C" fn chain_test() -> u64 {
        IO.with(|buf| {
            let mut data = buf.borrow_mut();
            let report = if data.is_empty() {
                run(SCRIPT)
            } else {
                std::str::from_utf8(&data).map_err(err).and_then(run)
            }
            .unwrap_or_else(|e| json!({"ok":false,"error":e,"results":[]}));
            *data = serde_json::to_vec(&report).unwrap();
            ((data.len() as u64) << 32) | (data.as_ptr() as u64)
        })
    }
}

fn kit_hash() -> String {
    hx(sha256(
        &[sha256(kit::MANIFEST.as_bytes()), sha256(kit::FIXTURE)].concat(),
    ))
}

pub fn generate_script() -> R<String> {
    let reference: Reference = serde_json::from_slice(kit::FIXTURE).map_err(err)?;
    let mut steps = Vec::new();
    for example in reference.steps {
        let tx: Transaction =
            psio::from_pssz(&hex(&example.transaction).map_err(err)?).map_err(err)?;
        let mut calls = Vec::new();
        for action in tx.actions {
            let service = action.service.to_string();
            let schema = actions::schema(&service)?;
            let (method, item) = schema
                .action(action.method)
                .ok_or("Unknown service action")?;
            let (text, _) = psio::pssz::dynamic::pssz_to_json_with::<psio::IJson>(
                &schema.types,
                &item.params,
                &action.rawData,
                &psibase::schema_handlers(),
            )
            .map_err(err)?;
            let args: Value = serde_json::from_str(&text).map_err(err)?;
            calls.push(json!({"service":service,"method":method,"args":args}));
        }
        steps.push(json!({"run":example.name,"as":example.actor,"expect":example.error.as_deref().unwrap_or("ok"),"actions":calls}));
    }
    Ok(
        serde_json::to_string_pretty(&json!({"suite":"tickets","kit":kit_hash(),"steps":steps}))
            .map_err(err)?
            + "\n",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_scenario() {
        assert_eq!(generate_script().unwrap(), SCRIPT);
        let report = run(SCRIPT).unwrap();
        assert_eq!(report["ok"], true, "{}", report["error"]);
        assert_eq!(report["nativeParity"], true);
        let steps = report["results"].as_array().unwrap();
        assert_eq!(steps.len(), 22);
        assert_eq!(
            steps.iter().filter(|s| s.get("refused").is_some()).count(),
            14
        );
        for (field, count) in [("queries", 13), ("changes", 97), ("events", 59)] {
            assert_eq!(
                steps
                    .iter()
                    .map(|s| s[field].as_u64().unwrap())
                    .sum::<u64>(),
                count
            );
        }
        for call in [
            "tickets.decodePass",
            "verify-tkt.verifysys",
            "verify-r1.verifysys",
            "transact.processTransaction",
            "tickets.consume",
        ] {
            assert!(
                steps[19]["trace"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a == call),
                "{call}"
            );
        }
    }
    #[test]
    fn refuses_permission_change() {
        let mut script: Value = serde_json::from_str(SCRIPT).unwrap();
        script["steps"].as_array_mut().unwrap().truncate(2);
        script["steps"][1]["as"] = json!("other");
        let first = run(&script.to_string()).unwrap();
        assert_eq!(first["ok"], false);
        assert_eq!(first["results"][1]["changes"], 0);
        script["steps"][1]["expect"] = json!("only the organizer");
        let second = run(&script.to_string()).unwrap();
        assert_eq!(second["ok"], true);
        assert_eq!(second["nativeParity"], false);
    }
    #[test]
    fn isolated_script() {
        assert!(run(r#"{"suite":"tickets","steps":[]}"#).is_err());
        let mut script: Value = serde_json::from_str(SCRIPT).unwrap();
        script["kit"] = json!("different");
        assert!(run(&script.to_string())
            .unwrap_err()
            .contains("different network"));
        script["kit"] = Value::Null;
        script["install"] = json!([{"account":"transact","wasm":"","sha256":""}]);
        assert!(run(&script.to_string()).is_err());
    }
}
