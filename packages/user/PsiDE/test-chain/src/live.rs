//! Persistent, single-worker application test chain. Only the worker owns the
//! service VM. An account selected by the test harness supplies every sender.
use super::*;
use psibase::{Claim, StatusRow, Tapos};
use std::{cell::RefCell, rc::Rc};

// Stage the compiled project as raw bytes outside the bounded script buffer.
// The fixed slot list prevents a project replacing authorization, HTTP or
// token services. Boot consumes the slots once in the current worker.
const PROJECT: [&str; 3] = ["tickets", "tickets+1", "verify-tkt"];
const MAX_MODULE: usize = 8 << 20;
type Slots = [Vec<u8>; 3];
thread_local! {
    static STAGED: RefCell<Slots> = RefCell::new(Slots::default());
}

#[cfg(any(target_family = "wasm", test))]
#[no_mangle]
pub extern "C" fn chain_stage_input(index: u32, size: u32) -> u32 {
    let len = size as usize;
    if !(8..=MAX_MODULE).contains(&len) || index as usize >= PROJECT.len() {
        return 0;
    }
    STAGED.with(|buf| {
        let mut slots = buf.borrow_mut();
        // Zero even a reused allocation before exposing it to the host.
        slots[index as usize] = vec![0; len];
        slots[index as usize].as_mut_ptr() as u32
    })
}

fn project_modules(digests: Option<[String; 3]>, manifest: &mut Value) -> R<Option<Slots>> {
    let slots = STAGED.take();
    let Some(expected) = digests else {
        if slots.iter().any(|b| !b.is_empty()) {
            return Err("Project modules require a complete hash list".into());
        }
        return Ok(None);
    };
    let services = manifest["services"]
        .as_array_mut()
        .ok_or("Missing services")?;
    for (i, account) in PROJECT.iter().enumerate() {
        let data = &slots[i];
        if !(8..=MAX_MODULE).contains(&data.len()) || hx(sha256(data)) != expected[i] {
            return Err(format!("{account} project Wasm missing or hash mismatch"));
        }
        let item = services
            .iter_mut()
            .find(|m| m["account"] == *account)
            .ok_or("Missing service")?;
        // Do not attribute locally built bytes to the original package.
        *item = json!({"account":account, "source":"project", "size":data.len(),
                       "sha256":expected[i], "kitSha256":item["sha256"]});
    }
    Ok(Some(slots))
}

const USERS: &[&str] = &["alice", "bob", "carol", "door", "other"];
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Boot {
        now: u32,
        #[serde(default)]
        seed: bool,
        services: Option<[String; 3]>,
    },
    Query {
        now: u32,
        user: String,
        service: String,
        path: String,
        #[serde(default)]
        body: String,
    },
    Submit {
        now: u32,
        user: String,
        actions: Vec<script::Input>,
        #[serde(default)]
        evidence: Vec<Evidence>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    service: String,
    claim: String,
    proof: String,
}

pub struct Session {
    vm: Rc<Runtime>,
    state: Chain,
    block: u32,
}

fn user_number(user: &str) -> R<Account> {
    if !USERS.contains(&user) {
        return Err("Select a test account".into());
    }
    Account::from_exact(user).map_err(err)
}

fn action(sender: Account, input: script::Input) -> R<Action> {
    let service = &input.service;
    if !matches!(service.as_str(), "tickets" | "tokens" | "nft" | "terms") {
        return Err("Unsupported test service".into());
    }
    if let (Some(data), None) = (input.bytes.as_ref(), input.args.as_ref()) {
        let schema = actions::schema(service)?;
        let method = input.method.parse().map_err(err)?;
        schema
            .action(method)
            .ok_or_else(|| format!("Unknown action {service}::{}", input.method))?;
        return Ok(Action {
            sender,
            service: schema.service,
            method,
            rawData: hex(data).map_err(err)?,
        });
    }
    input.action(sender, &[])
}

fn status_row(chain: &mut Chain) -> R<&mut Vec<u8>> {
    chain
        .rows
        .get_mut(&(2, psio::to_key(&psibase::status_key())))
        .ok_or_else(|| "Missing status".into())
}

pub fn run(session: &mut Option<Session>, input: &[u8]) -> R<Value> {
    let request: Request = serde_json::from_slice(input).map_err(err)?;
    if let Request::Boot {
        now,
        seed,
        services,
    } = request
    {
        let (new, report) = Session::boot(now, seed, services)?;
        *session = Some(new);
        return Ok(report);
    }
    let s = session.as_mut().ok_or("Boot the test chain first")?;
    match request {
        Request::Query {
            now,
            user,
            service,
            path,
            body,
        } => {
            let user = if user.is_empty() {
                None
            } else {
                Some(user_number(&user)?)
            };
            s.tick(now)?;
            let mut trace = vec![];
            let data = hex(&body).map_err(err)?;
            let (status, bytes) =
                query::serve(&s.vm, &s.state, &service, user, &path, data, &mut trace)?;
            Ok(
                json!({"ok":true,"status":status,"body":hx(bytes),"trace":trace,"block":s.block,"clock":s.state.clock}),
            )
        }
        Request::Submit {
            now,
            user,
            actions,
            evidence,
        } => {
            let sender = user_number(&user)?;
            if !(1..=32).contains(&actions.len()) || evidence.len() > 8 {
                return Err("Invalid action or proof count".into());
            }
            let calls = actions
                .into_iter()
                .map(|a| action(sender, a))
                .collect::<R<Vec<_>>>()?;
            s.tick(now)?;
            s.submit(calls, evidence)
        }
        Request::Boot { .. } => unreachable!(),
    }
}

impl Session {
    fn tick(&mut self, now: u32) -> R<()> {
        if now > self.state.clock {
            let row = status_row(&mut self.state)?;
            let mut status: StatusRow = psio::from_pssz(row).map_err(err)?;
            status.current.time = psibase::BlockTime::from_ticks(now);
            *row = to_pssz(&status);
            self.state.clock = now;
            self.state.count = 0;
        }
        Ok(())
    }
    fn boot(now: u32, seed: bool, services: Option<[String; 3]>) -> R<(Self, Value)> {
        let (reference, mut manifest, state) = baseline()?;
        let slots = project_modules(services, &mut manifest)?;
        if now < reference.clock || now > u32::MAX - 86400 {
            return Err("Test clock outside supported range".into());
        }
        let mut sess = Self {
            vm: Runtime::live(
                slots
                    .as_ref()
                    .map(|m| PROJECT.into_iter().zip(m.iter().map(Vec::as_slice))),
            )?,
            state,
            block: reference.block - 1,
        };
        sess.tick(now)?;
        let mut calls = vec![];
        for name in ["door", "other"] {
            let who = user_number(name)?;
            calls.push(actions::pack(
                who,
                "tokens",
                "accept",
                &json!({"token_id":1}),
            )?);
            calls.push(actions::pack(
                who,
                "tokens",
                "setState",
                &json!({"token_id":1,"state":1}),
            )?);
            calls.push(actions::pack(
                who,
                "nft",
                "setAutoDebit",
                &json!({"autodebit":false}),
            )?);
            calls.push(actions::pack(
                account!("mint"),
                "tokens",
                "transfer",
                &json!({
                    "token_id":1, "from":{"trustee":"mint","beneficiary":"mint","kind":0,"tag":"0"},
                    "to":{"trustee":name,"beneficiary":name,"kind":0,"tag":"0"},
                    "amount":{"value":10000},"memo":"","data":"","flags":0,"terms":0
                }),
            )?);
        }
        if seed {
            calls.push(actions::pack(account!("alice"),"tickets","create",&json!({
                "title":"Winter market","venue":"Clocktower","zone":"UTC","starts":now,"ends":now+86400,
                "sale":now-60,"capacity":24,"prices":[{"token":1,"amount":100}],
                "brochure":"# Winter market\n\nBrowse the winter stalls under the clock tower.\n\n**Entry** includes the main hall and courtyard. Show your ticket at the door."
            }))?);
            calls.push(actions::pack(
                account!("alice"),
                "tickets",
                "assign",
                &json!({"event":1,"account":"door","active":true}),
            )?);
        }
        let result = sess.submit(calls, vec![])?;
        if let Some(reason) = result["error"].as_str() {
            return Err(format!("Could not initialize test ledgers: {reason}"));
        }
        let extras: Value = serde_json::from_str(kit::LIVE).map_err(err)?;
        manifest["services"]
            .as_array_mut()
            .unwrap()
            .extend_from_slice(extras["services"].as_array().unwrap());
        let mut accounts = BTreeMap::new();
        for user in USERS {
            accounts.insert(user, user_number(user)?.value.to_string());
        }
        let report = json!({"ok":true,"block":sess.block,"clock":now,"chainId":reference.chain_id,"accounts":accounts,
            "services":manifest["services"],"token":1,"seed":seed,"kit":kit_hash()});
        Ok((sess, report))
    }
    fn submit(&mut self, actions: Vec<Action>, evidence: Vec<Evidence>) -> R<Value> {
        let mut fork = self.state.clone();
        let mut status: StatusRow = psio::from_pssz(status_row(&mut fork)?).map_err(err)?;
        let head = status.head.as_ref().ok_or("Missing local head")?;
        let tapos = Tapos {
            expiration: psibase::TimePointSec::from_ticks(i64::from(fork.clock) + 2),
            refBlockSuffix: u32::from_le_bytes(head.blockId[28..].try_into().unwrap()),
            flags: 0,
            refBlockIndex: (head.header.blockNum & 127) as u8,
        };
        let mut claims = vec![];
        let mut proofs = vec![];
        for ev in evidence {
            claims.push(Claim {
                service: Account::from_exact(&ev.service).map_err(err)?,
                rawData: hex(&ev.claim).map_err(err)?,
            });
            proofs.push(hex(&ev.proof).map_err(err)?);
        }
        let tx = Transaction {
            actions,
            claims,
            tapos,
        };
        let (id, calls) = transaction(&tx, &proofs)?;
        let exec = self.vm.transact(&mut fork, &calls)?;
        if let Some(reason) = exec.rejected {
            return Ok(
                json!({"ok":false,"block":self.block,"clock":self.state.clock,"error":reason,"trace":exec.trace}),
            );
        }
        let mut events = Vec::new();
        for (service, kind, mut data) in exec.events {
            if tracked(service) {
                let (start, audience) = stamp_event(service, kind, &mut data)?;
                let readers =
                    audience.map(|v| v.iter().map(ToString::to_string).collect::<Vec<_>>());
                events.push(json!({
                    "service":Account::new(service).to_string(),
                    "kind":kind, "bytes":hx(&data[start..]), "readers":readers
                }));
            }
        }
        let returns = return_values(&exec.rets, tx.actions.len())?;
        // One synthetic local block per successful transaction. Commit the
        // header and have the real Transact service roll its TAPoS window.
        let block = status.current.blockNum;
        status.current.trxHash = id;
        let mut block_id = sha256(&to_pssz(&status.current));
        block_id[..4].copy_from_slice(&block.to_be_bytes());
        status.head = Some(psibase::BlockInfo {
            blockId: block_id,
            header: status.current.clone(),
        });
        status.current.previous = block_id;
        status.current.blockNum = block.checked_add(1).ok_or("Block number overflow")?;
        status.current.commitNum = block;
        status.current.trxHash = [0; 32];
        status.current.previousDelta = None;
        *status_row(&mut fork)? = to_pssz(&status);
        let start = self.vm.transact(
            &mut fork,
            &[Action {
                sender: Account::default(),
                service: account!("transact"),
                method: psibase::MethodNumber::from_name("startBlock"),
                rawData: to_pssz(&()),
            }],
        )?;
        if let Some(reason) = start.rejected {
            return Err(format!("Could not advance test block: {reason}"));
        }
        check_size(&fork)?;
        self.block = block;
        self.state = fork;
        Ok(
            json!({"ok":true,"id":hx(id),"block":block,"clock":self.state.clock,"returns":returns,"events":events,"trace":exec.trace}),
        )
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
