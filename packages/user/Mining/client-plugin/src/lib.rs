//! The mining app's client plugin (gofractally/psibase#2506): see the
//! interface (`mining-client-api`). The page hashes; this reads the
//! chain through the app's own query service and adds the app's own
//! service's actions, and nothing else.
//!
//! WHAT THE ACCOUNT HAS EARNED (gofractally/psibase#2550) is held here,
//! in memory (`Picture`): one answer of the query service when the
//! plugin is signed in, then the service's UI event `Earned`, which
//! carries the whole amount and replaces what is held. Nothing is asked
//! because of an event, but the details of a token seen for the first
//! time. The views are told at every change (`earned_changed`); the
//! pending state of a claim is kept here, not in a view.

pub use mining_client_api as api;

use api::{events, ApiHandler, Earned, Proof, Work};
use mining_core::ui::MiningUi;
use mining_core::{commitment, hex, sha256d, unhex32, DirectProof, HEADER_LEN};
use psibase::AccountNumber;
use psibase::UiEvents;
use psibase_client_plugin::Notify;
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use serde_json::Value;
use std::cell::RefCell;

struct Mining;

/// Every method is for the app's own page: it mines for the account
/// signed in there and sends that account's transactions.
fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the Mining app's own view"))
}

fn signed_in() -> Result<(String, AccountNumber)> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to mine"));
    }
    let account = AccountNumber::from_exact(&user)
        .map_err(|_| Error::new("the account signed in has no account name"))?;
    Ok((user, account))
}

/// A query of the app's own query service: its `data`.
async fn ask(query: String) -> Result<Value> {
    let text = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&text)
        .map_err(|_| Error::new("the mining service did not answer a query"))?;
    if let Some(error) = answer["errors"].get(0) {
        return Err(Error::new(
            error["message"]
                .as_str()
                .unwrap_or("the mining service refused a query")
                .to_string(),
        ));
    }
    Ok(answer["data"].take())
}

fn hash(value: &Value, name: &str) -> Result<[u8; 32]> {
    value[name]
        .as_str()
        .and_then(unhex32)
        .ok_or_else(|| Error::new(format!("the mining service's answer has no {name}")))
}

fn number(value: &Value, name: &str) -> Result<u64> {
    let v = &value[name];
    v.as_u64()
        .or_else(|| v.as_str().and_then(|text| text.parse().ok()))
        .ok_or_else(|| Error::new(format!("the mining service's answer has no {name}")))
}

/// The work, from the query's answer. THE COMMITMENT IS COMPUTED HERE
/// from the chain id, the block id and the account: a node that answers
/// another is not believed, so the page never hashes for somebody else.
pub fn work_from(data: &Value, user: &str, account: AccountNumber) -> Result<Work> {
    let (rules, work) = (&data["rules"], &data["work"]);
    if rules.is_null() {
        return Ok(Work {
            started: false,
            account: user.to_string(),
            ..Work::default()
        });
    }
    if work.is_null() {
        // Started, and no block the service has noted is fresh: nothing to hash for yet.
        return Ok(Work {
            started: true,
            account: user.to_string(),
            ..Work::default()
        });
    }
    let block_id = hash(work, "blockId")?;
    let computed = commitment(&hash(work, "chainId")?, &block_id, account.value);
    if computed != hash(work, "commitment")? {
        return Err(Error::new(
            "the node's commitment is not that of its chain, its block and this account",
        ));
    }
    Ok(Work {
        started: true,
        account: user.to_string(),
        block_id,
        block_num: number(work, "blockNum")? as u32,
        fresh_through: number(work, "freshThrough")? as u32,
        window: number(work, "window")? as u32,
        target: hash(work, "target")?,
        commitment: computed,
        pot: number(rules, "pot")?,
        precision: number(rules, "precision")? as u8,
        token_label: rules["tokenLabel"].as_str().unwrap_or_default().to_string(),
        window_blocks: number(rules, "windowBlocks")? as u32,
        proof_blocks: number(rules, "proofBlocks")? as u32,
    })
}

/// The most proofs one `collect` asks about and has credited.
pub const MAX_COLLECT: usize = 8;

/// What the plugin holds of the signed-in account.
#[derive(Default)]
struct Picture {
    /// The subscription was started (once an instance).
    following: bool,
    /// The subscription is delivering: what is held is being kept current.
    live: bool,
    earned: Earned,
    /// The tokens whose details are held: (token, precision, name).
    tokens: Vec<(u32, u8, String)>,
}

thread_local! {
    static PICTURE: RefCell<Picture> = RefCell::new(Picture::default());
}

/// Changes what is held, and tells the views if what they show changed.
fn change(with: impl FnOnce(&mut Picture)) {
    let told = PICTURE.with(|p| {
        let mut p = p.borrow_mut();
        let before = p.earned.clone();
        with(&mut p);
        (p.earned != before).then(|| p.earned.clone())
    });
    if let Some(earned) = told {
        events::api::Proxy(Notify::views()).earned_changed(earned);
    }
}

/// The subscription's query: what `account` has earned, and the token a
/// window pays in, each with how its amounts are shown.
pub fn earned_query(account: AccountNumber) -> String {
    format!("query {{ earned(account: \"{account}\") {{ token amount precision tokenLabel }} rules {{ token precision tokenLabel }} }}")
}

/// A token's details out of an answer's `earned` or `rules`.
fn token_of(value: &Value) -> Option<(u32, u8, String)> {
    let token = value["token"].as_u64()? as u32;
    (token != 0).then(|| {
        (
            token,
            value["precision"].as_u64().unwrap_or(0) as u8,
            value["tokenLabel"].as_str().unwrap_or_default().to_string(),
        )
    })
}

/// The query's answer becomes what is held.
fn answered(data: &Value) -> Result<()> {
    let amount = number(&data["earned"], "amount")?;
    let tokens: Vec<(u32, u8, String)> = [&data["earned"], &data["rules"]]
        .into_iter()
        .filter_map(token_of)
        .collect();
    change(|p| {
        // What is shown with nothing earned: the token a window pays in.
        let shown = tokens.first().cloned().unwrap_or_default();
        p.earned = Earned {
            known: true,
            amount,
            token: shown.0,
            precision: shown.1,
            token_label: shown.2,
            claiming: p.earned.claiming && amount > 0,
        };
        p.tokens = tokens;
    });
    Ok(())
}

/// One event of the service, as a subscriber is sent it: if it says what
/// `account` has earned, that (the token, the amount).
pub fn earned_event(body: &[u8], account: AccountNumber) -> Option<(u32, u64)> {
    let (service, index, data) = event_wire::unpack_body(body)?;
    if service != AccountNumber::from_exact(api::SERVICE).ok()?.value {
        return None;
    }
    match MiningUi::decode(1u64 << index, data)? {
        MiningUi::Earned {
            account: whose,
            token,
            amount,
        } if whose == account => Some((token, amount)),
        _ => None,
    }
}

/// THE EVENT REPLACES WHAT IS HELD: the amount is the whole of what is
/// earned now. An amount of nothing ends a claim that was on its way.
/// The details of a token the plugin never held are asked for, once.
async fn heard(account: AccountNumber, token: u32, amount: u64) {
    let held = |p: &Picture| p.tokens.iter().find(|t| t.0 == token).cloned();
    let mut details = PICTURE.with(|p| held(&p.borrow()));
    if details.is_none() && amount > 0 {
        if let Ok(data) = ask(earned_query(account)).await {
            let seen: Vec<_> = [&data["earned"], &data["rules"]]
                .into_iter()
                .filter_map(token_of)
                .collect();
            PICTURE.with(|p| {
                let mut p = p.borrow_mut();
                for t in seen {
                    if !p.tokens.iter().any(|h| h.0 == t.0) {
                        p.tokens.push(t);
                    }
                }
                details = held(&p);
            });
        }
    }
    change(|p| {
        if !p.earned.known {
            return;
        }
        p.earned.amount = amount;
        if amount == 0 {
            p.earned.claiming = false;
        } else if let Some((token, precision, name)) = details {
            p.earned.token = token;
            p.earned.precision = precision;
            p.earned.token_label = name;
        }
    });
}

/// Follows what the account has earned for as long as the instance
/// lives: the answer, then the service's events.
async fn follow() -> Result<()> {
    loop {
        let Ok((_, account)) = signed_in() else {
            let _ = host::sleep(2_000).await;
            continue;
        };
        let mut heard_any = false;
        let mut end = None;
        let mut updates = host::subscribe(earned_query(account));
        while let Some(update) = updates.next().await {
            let update = match update {
                Ok(update) => update,
                Err(error) => {
                    end = Some(error);
                    break;
                }
            };
            heard_any = true;
            if let Some(answer) = &update.answer {
                let data = serde_json::from_slice::<Value>(answer)
                    .map(|mut v| v["data"].take())
                    .unwrap_or(Value::Null);
                if answered(&data).is_err() {
                    break;
                }
                PICTURE.with(|p| p.borrow_mut().live = true);
            }
            for body in &update.events {
                if let Some((token, amount)) = earned_event(body, account) {
                    heard(account, token, amount).await;
                }
            }
        }
        // WHAT WAS HELD CAN NO LONGER BE KEPT CURRENT: it is not shown as
        // if it were, and no claim is said to be on its way. (An answer
        // with no events to follow, `no-place`, stands as it was given.)
        let snapshot = end.is_some_and(|e| e.kind() == kind::NO_PLACE);
        change(|p| {
            p.live = false;
            p.earned.claiming = false;
            if !snapshot {
                p.earned = Earned::default();
            }
        });
        // Subscribed again at once: the host holds the next subscription
        // until the node can be asked. One that ended before it said
        // anything is not asked for in a spin.
        if !heard_any {
            let _ = host::sleep(2_000).await;
        }
    }
}

impl ApiHandler for Mining {
    /// The broker signs the plugin in when a view of the app is opened:
    /// what the account has earned is followed from then on.
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if !PICTURE.with(|p| std::mem::replace(&mut p.borrow_mut().following, true)) {
            psibase_client_plugin::spawn(follow());
        }
        Ok(())
    }

    async fn earned(&self) -> Result<Earned> {
        own_view_only()?;
        signed_in()?;
        Ok(PICTURE.with(|p| p.borrow().earned.clone()))
    }

    async fn claim(&self) -> Result<u64> {
        own_view_only()?;
        signed_in()?;
        let held = PICTURE.with(|p| p.borrow().earned.clone());
        if !held.known {
            return Err(Error::new("What you have earned is not known yet."));
        }
        if held.claiming {
            return Err(Error::new("Your claim is on its way."));
        }
        if held.amount == 0 {
            return Err(Error::new("You have nothing earned to claim."));
        }
        // PENDING, from here until the service says the amount is claimed
        // (its event), or the claim was not applied.
        change(|p| p.earned.claiming = true);
        // The service's `claim()`.
        let mut transaction = host::transaction();
        transaction.add("claim", psio::to_pssz(&()));
        match transaction.submit().await {
            Ok(_) => {
                // Applied, and no events are being heard: what is held is
                // no longer what the chain has.
                change(|p| {
                    if !p.live {
                        p.earned = Earned::default();
                    }
                });
                Ok(held.amount)
            }
            Err(refusal) => {
                change(|p| p.earned.claiming = false);
                Err(refusal)
            }
        }
    }

    async fn work(&self) -> Result<Work> {
        own_view_only()?;
        let (user, account) = signed_in()?;
        let query = format!("query {{ rules {{ pot precision tokenLabel windowBlocks proofBlocks }} noteDue work(account: \"{account}\") {{ chainId blockId blockNum window target commitment freshThrough }} }}");
        let data = ask(query.clone()).await?;
        if data["noteDue"].as_bool() != Some(true) {
            return work_from(&data, &user, account);
        }
        // THE NEWEST BLOCK THE SERVICE HAS NOTED IS GETTING OLD (or there
        // is none): the service's `note()` has the newest block noted,
        // and the work is read again. One transaction of the user's,
        // about once in half the freshness limit while they mine.
        let mut transaction = host::transaction();
        transaction.add("note", psio::to_pssz(&()));
        let noted = transaction.submit().await;
        let again = ask(query).await?;
        match (work_from(&again, &user, account)?, noted) {
            // Still nothing to commit to, and the note was refused: that refusal is the answer.
            (work, Err(refusal)) if work.started && work.block_num == 0 => Err(refusal),
            (work, _) => Ok(work),
        }
    }

    async fn submit(&self, header: Vec<u8>, block_id: [u8; 32]) -> Result<[u8; 32]> {
        own_view_only()?;
        let (_, account) = signed_in()?;
        if header.len() != HEADER_LEN {
            return Err(Error::new("a header is 80 bytes"));
        }
        let hash = sha256d(&header);
        // The service's `submit(proof, blockId, account)`.
        let proof = mining_core::Proof::Direct(DirectProof { header });
        let mut transaction = host::transaction();
        transaction.add("submit", psio::to_pssz(&(proof, block_id, account)));
        transaction.submit().await?;
        Ok(hash)
    }

    async fn collect(&self, headers: Vec<[u8; 32]>) -> Result<Vec<Proof>> {
        own_view_only()?;
        signed_in()?;
        if headers.len() > MAX_COLLECT {
            return Err(Error::new("at most 8 proofs are collected at once"));
        }
        if headers.is_empty() {
            return Ok(Vec::new());
        }
        let list: Vec<String> = headers.iter().map(|h| format!("\"{}\"", hex(h))).collect();
        let data = ask(format!(
            "query {{ proofs(headers: [{}]) {{ waiting payable share }} }}",
            list.join(",")
        ))
        .await?;
        let mut out = Vec::new();
        let mut transaction = host::transaction();
        for (i, header) in headers.iter().enumerate() {
            let seen = &data["proofs"][i];
            let (waiting, payable) = (
                seen["waiting"].as_bool().unwrap_or(false),
                seen["payable"].as_bool().unwrap_or(false),
            );
            let state = match (waiting, payable) {
                (false, _) => "gone",
                (true, false) => "waiting",
                (true, true) => {
                    // The service's `credit(header)`.
                    transaction.add("credit", psio::to_pssz(&(*header,)));
                    "credited"
                }
            };
            out.push(Proof {
                header: *header,
                state: state.to_string(),
                amount: if state == "credited" {
                    number(seen, "share")?
                } else {
                    0
                },
            });
        }
        if out.iter().any(|p| p.state == "credited") {
            transaction.submit().await?;
        }
        Ok(out)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Mining, &m.method, &m.body).await },
}
