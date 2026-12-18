//! The roles registry's client plugin: see the interface
//! (`roles-client-api`). It reads `roles+1` as the signed-in person; the
//! query text and the parsing of its answer are the two functions below.

pub use roles_client_api as api;

use api::{ApiHandler, Role};
use psibase_client_plugin::{host, Error, Result};
use serde_json::Value;

struct Roles;

/// What an account name may be: checked before it is put into a query.
pub fn is_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 18
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn roles_query(who: &str) -> Result<String> {
    if !is_account(who) {
        return Err(Error::new(format!("{who:?} is not an account name")));
    }
    Ok(format!(
        "query {{ rolesOf(who: \"{who}\") {{ account authService level slot public owned via deeper waiting ready more }} }}"
    ))
}

/// The rows of an answer. A refusal is the registry's own sentence.
pub fn read_roles(answer: &str) -> Result<Vec<Role>> {
    let value: Value = serde_json::from_str(answer)
        .map_err(|_| Error::new("the registry's answer is not an answer"))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Error::new(
            error["message"]
                .as_str()
                .unwrap_or("the registry refused")
                .to_string(),
        ));
    }
    let rows = value["data"]["rolesOf"]
        .as_array()
        .ok_or_else(|| Error::new("the registry's answer has no list of roles"))?;
    let text = |row: &Value, name: &str| row[name].as_str().unwrap_or_default().to_string();
    let mut roles = Vec::new();
    for row in rows {
        let role = Role {
            account: text(row, "account"),
            auth_service: text(row, "authService"),
            level: text(row, "level"),
            slot: text(row, "slot"),
            public: row["public"].as_bool().unwrap_or(false),
            owned: row["owned"].as_bool().unwrap_or(false),
            via: text(row, "via"),
            deeper: row["deeper"].as_bool().unwrap_or(false),
            waiting: row["waiting"].as_u64().unwrap_or(0) as u32,
            ready: row["ready"].as_u64().unwrap_or(0) as u32,
            more: row["more"].as_bool().unwrap_or(false),
        };
        // A row that names no account, or a level that is not one, is not a role.
        if !is_account(&role.account)
            || !matches!(role.level.as_str(), "view" | "propose" | "approve")
        {
            return Err(Error::new(
                "the registry's answer has a row that is not a role",
            ));
        }
        roles.push(role);
    }
    Ok(roles)
}

impl ApiHandler for Roles {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn roles_of(&self, who: String) -> Result<Vec<Role>> {
        // Nobody signed in has no roles; the registry would refuse the question.
        if host::user().is_empty() {
            return Ok(Vec::new());
        }
        read_roles(&host::query(roles_query(&who)?).await?)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Roles, &m.method, &m.body).await },
}
