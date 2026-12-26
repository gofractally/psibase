//! Human-authored scenarios. The runner takes the same JSON on both hosts.
use super::*;
use std::rc::Rc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub suite: String,
    #[cfg(feature = "live")]
    pub fixture: Option<String>,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub install: Vec<Install>,
    pub kit: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    pub account: String,
    pub wasm: String,
    pub sha256: String,
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Step {
    Transaction {
        run: Option<String>,
        name: Option<String>,
        #[serde(rename = "as")]
        actor: String,
        expect: String,
        actions: Option<Vec<Input>>,
        returns: Option<Vec<String>>,
    },
    Query {
        #[serde(rename = "as")]
        actor: String,
        query: String,
        equals: Option<Value>,
    },
    Save {
        save: String,
    },
    Restore {
        restore: String,
    },
    Advance {
        advance: u32,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub service: String,
    pub method: String,
    pub args: Option<Value>,
    pub bytes: Option<String>,
}
impl Input {
    pub fn action(&self, sender: Account, deployments: &[Install]) -> R<Action> {
        if let (Some(args), None) = (&self.args, &self.bytes) {
            return actions::pack(sender, &self.service, &self.method, args);
        }
        if let (None, Some(data)) = (&self.args, &self.bytes) {
            if !deployments.iter().any(|d| d.account == self.service) {
                return Err("Use named args with the pinned schemas".into());
            }
            return Ok(Action {
                sender,
                service: Account::from_exact(&self.service).map_err(err)?,
                method: self.method.parse().map_err(err)?,
                rawData: hex(data).map_err(err)?,
            });
        }
        Err("An action needs either a named args object or the local module's packed bytes".into())
    }
}
pub type Saves = BTreeMap<String, (Chain, Vec<Value>)>;
pub fn operation(
    step: &Step,
    vm: &Rc<Runtime>,
    state: &mut Chain,
    saves: &mut Saves,
    events: &mut Vec<Value>,
) -> R<Value> {
    let mut out = json!({"trace":[],"actor":"local","changes":0,"events":0,"queries":0,"ok":true});
    match step {
        Step::Query {
            actor,
            query,
            equals,
        } => {
            let mut trace = vec![];
            let user = Account::from_exact(actor).map_err(err)?;
            let answer = query::pql(vm, state, user, query, &mut trace)?;
            out["name"] = json!(query);
            out["actor"] = json!(actor);
            out["queries"] = json!(1);
            out["trace"] = json!(trace);
            if let Some(expected) = equals {
                if expected != &answer {
                    out["ok"] = json!(false);
                    out["error"] = json!(format!("PQL answer differs from {expected}"));
                }
            }
            out["answer"] = answer;
        }
        Step::Save { save } => {
            if save.is_empty() || saves.len() >= 8 || saves.contains_key(save) {
                return Err("Choose a new checkpoint name (up to eight).".into());
            }
            saves.insert(save.clone(), (state.clone(), events.clone()));
            out["name"] = json!(format!("Save {save}"));
        }
        Step::Restore { restore } => {
            let (snapshot, log) = saves.get(restore).ok_or("Unknown checkpoint")?;
            *state = snapshot.clone();
            *events = log.clone();
            out["name"] = json!(format!("Restore {restore}"));
        }
        Step::Advance { advance } => {
            if *advance == 0 {
                return Err("Advance by at least one second".into());
            }
            let row = state
                .rows
                .get_mut(&(2, psio::to_key(&psibase::status_key())))
                .ok_or("Missing chain status")?;
            let mut status = psio::from_pssz::<psibase::StatusRow>(row).map_err(err)?;
            state.clock = state
                .clock
                .checked_add(*advance)
                .ok_or("Time out of range")?;
            // A virtual time jump moves the pending block, preserving the
            // committed head and Tapos reference. It does not forge a block.
            status.current.time = psibase::BlockTime::from_ticks(state.clock);
            *row = to_pssz(&status);
            state.count = 0;
            out["name"] = json!(format!("Advance {advance} seconds"));
        }
        _ => return Err("Expected a script operation".into()),
    }
    Ok(out)
}
