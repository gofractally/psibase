//! What an app calls to use its keys (gofractally/psibase#2334). This
//! plugin holds no key and does no cryptography: it carries the request to
//! Supervisor, which adds who is calling and passes it to the vault on the
//! vault's own origin.
//!
//! There is no permission check here, on purpose. A caller can only ever
//! name its own keys: the vault makes each key from the calling service's
//! name, which Supervisor supplies and the caller cannot.

use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
mod errors;

use bindings::exports::host::vault::keys::{Guest as Keys, KeyRef, SignRequest, VaultStatus};
use bindings::host::types::types::Error;
use bindings::supervisor::bridge::intf as Supervisor;
use errors::ErrorType::*;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    value: Value,
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

fn key_json(key: &KeyRef) -> Value {
    let mut out = json!({ "seed": key.seed, "suite": key.suite, "path": key.path });
    if let Some(tweak) = &key.tweak {
        out["tweak"] = json!(tweak);
    }
    if let Some(expected) = &key.expected {
        out["expected"] = json!(expected);
    }
    out
}

/// One operation, and the vault's answer to it.
fn ask(request: Value) -> Result<Value, Error> {
    let reply: Reply = serde_json::from_str(&Supervisor::vault_call(&request.to_string()))
        .map_err(|e| VaultUnavailable(e.to_string()))?;
    if reply.ok {
        return Ok(reply.value);
    }
    Err(match reply.code.as_str() {
        "locked" => VaultLocked().into(),
        "none" => NoVault().into(),
        "signed-out" => SignedOut().into(),
        "unavailable" => VaultUnavailable(reply.message).into(),
        _ => VaultRefused(reply.message).into(),
    })
}

fn text(value: &Value, field: &str) -> Result<String, Error> {
    value[field]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| VaultUnavailable(format!("no {field} in the answer")).into())
}

struct HostVault;

impl Keys for HostVault {
    fn status() -> Result<VaultStatus, Error> {
        // This one is answered whatever the state: it is how a page finds
        // out what to show.
        let reply: Reply = serde_json::from_str(&Supervisor::vault_call(
            &json!({ "op": "status" }).to_string(),
        ))
        .map_err(|e| VaultUnavailable(e.to_string()))?;
        let state = if reply.ok {
            text(&reply.value, "state")?
        } else if reply.code == "signed-out" {
            "signed-out".to_string()
        } else {
            "unavailable".to_string()
        };
        Ok(VaultStatus {
            account: reply.value["account"].as_str().map(str::to_string),
            state,
            page: reply.value["page"].as_str().unwrap_or_default().to_string(),
        })
    }

    fn public_key(key: KeyRef) -> Result<String, Error> {
        text(
            &ask(json!({ "op": "public-key", "key": key_json(&key) }))?,
            "publicKey",
        )
    }

    fn extended_public(key: KeyRef) -> Result<String, Error> {
        text(
            &ask(json!({ "op": "extended-public", "key": key_json(&key) }))?,
            "extendedPublic",
        )
    }

    fn sign(requests: Vec<SignRequest>) -> Result<Vec<String>, Error> {
        let items: Vec<Value> = requests
            .iter()
            .map(|r| {
                let payload = if r.kind == "schnorr" {
                    "message"
                } else {
                    "digest"
                };
                json!({ "kind": r.kind, "key": key_json(&r.key), payload: r.payload })
            })
            .collect();
        let value = ask(json!({ "op": "sign", "items": items }))?;
        let signatures: Vec<String> = serde_json::from_value(value["signatures"].clone())
            .map_err(|e| VaultUnavailable(e.to_string()))?;
        if signatures.len() != requests.len() {
            return Err(
                VaultUnavailable("the answer has the wrong number of signatures".into()).into(),
            );
        }
        Ok(signatures)
    }

    fn request_export(seed: String) -> Result<String, Error> {
        let value = ask(json!({ "op": "export-ticket", "seed": seed }))?;
        Ok(format!(
            "{}&export={}",
            text(&value, "page")?,
            text(&value, "ticket")?
        ))
    }

    fn request_import(name: String) -> Result<String, Error> {
        let value = ask(json!({ "op": "import-ticket", "seed": name }))?;
        Ok(format!(
            "{}&import={}",
            text(&value, "page")?,
            text(&value, "ticket")?
        ))
    }

    fn list_imported() -> Result<Vec<String>, Error> {
        let value = ask(json!({ "op": "list-imported" }))?;
        serde_json::from_value(value["names"].clone())
            .map_err(|e| VaultUnavailable(e.to_string()).into())
    }

    fn create_erasable_seed(name: String) -> Result<(), Error> {
        ask(json!({ "op": "create-erasable", "seed": name }))?;
        Ok(())
    }

    fn list_erasable_seeds() -> Result<Vec<String>, Error> {
        let value = ask(json!({ "op": "list-erasable" }))?;
        serde_json::from_value(value["names"].clone())
            .map_err(|e| VaultUnavailable(e.to_string()).into())
    }

    fn request_destroy(name: String) -> Result<String, Error> {
        let value = ask(json!({ "op": "destroy-ticket", "seed": name }))?;
        Ok(format!(
            "{}&destroy={}",
            text(&value, "page")?,
            text(&value, "ticket")?
        ))
    }

    fn derive_secret(seed: String, label: String, length: u32) -> Result<String, Error> {
        text(
            &ask(json!({ "op": "derive-secret", "seed": seed, "label": label, "length": length }))?,
            "secret",
        )
    }
}

bindings::export!(HostVault with_types_in bindings);
