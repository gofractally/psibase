//! The mining app's client plugin (gofractally/psibase#2506): see the
//! interface (`mining-client-api`). The page hashes; this reads the
//! chain through the app's own query service and adds the app's own
//! service's actions, and nothing else.

pub use mining_client_api as api;

use api::{ApiHandler, Proof, Work};
use mining_core::{commitment, hex, sha256d, unhex32, DirectProof, HEADER_LEN};
use psibase::AccountNumber;
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use serde_json::Value;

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
        token_name: rules["tokenName"].as_str().unwrap_or_default().to_string(),
        window_blocks: number(rules, "windowBlocks")? as u32,
        proof_blocks: number(rules, "proofBlocks")? as u32,
    })
}

/// The most proofs one `collect` asks about and pays.
pub const MAX_COLLECT: usize = 8;

impl ApiHandler for Mining {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn work(&self) -> Result<Work> {
        own_view_only()?;
        let (user, account) = signed_in()?;
        let query = format!("query {{ rules {{ pot precision tokenName windowBlocks proofBlocks }} noteDue work(account: \"{account}\") {{ chainId blockId blockNum window target commitment freshThrough }} }}");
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
                    // The service's `pay(header)`.
                    transaction.add("pay", psio::to_pssz(&(*header,)));
                    "paid"
                }
            };
            out.push(Proof {
                header: *header,
                state: state.to_string(),
                amount: if state == "paid" {
                    number(seen, "share")?
                } else {
                    0
                },
            });
        }
        if out.iter().any(|p| p.state == "paid") {
            transaction.submit().await?;
        }
        Ok(out)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Mining, &m.method, &m.body).await },
}
