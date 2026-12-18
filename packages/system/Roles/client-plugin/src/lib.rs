//! The roles registry's client plugin: see the interface
//! (`roles-client-api`). It reads `roles+1` as the signed-in person.
//!
//! - `live` and `refresh`: the signed-in person's own roles, answered from
//!   what the plugin holds of the registry (`picture`) by the schema of
//!   `query`, and again whenever the registry says a row of theirs
//!   changed.
//! - `roles_of(who)`: one read; its query text and the parsing of its
//!   answer are the two functions below.
//!
//! WHO MAY CALL EACH METHOD
//!
//! | method            | this app's own view | anybody else                 |
//! |-------------------|---------------------|------------------------------|
//! | `live`, `refresh` | yes                 | no                           |
//! | `roles_of`        | yes                 | whoever the broker lets call |
//!
//! "This app's own view": the request began in a view of this app and is
//! sent by a view. (Home's dock asks as this app's view.) What `roles_of`
//! answers is the registry's to refuse: it answers the signed-in account
//! about itself or a role it holds.

pub use roles_client_api as api;

pub mod picture;
pub mod query;

use api::{ApiHandler, Role};
use psibase_client_plugin::{envelope, host, kind, live::Live, Error, Result};
use serde_json::Value;

struct Roles;

fn own_view_only() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Roles app's own view"));
    }
    Ok(())
}

/// One answer of a live query: the query run over what is held of the
/// registry, once something is held.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    // (Nobody is signed in: nothing is asked, and the field says so.)
    if !user.is_empty() {
        picture::current(&user, reader.just_opened()).await;
    }
    let root = query::Root {
        user,
        held: picture::held(),
    };
    let answer = psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    Ok(Live {
        block: picture::as_of(),
        // (The plugin changes nothing of the registry: nothing of the
        // user's own is ever shown ahead of the chain.)
        pending: false,
        followed: picture::followed(),
        answer,
    })
}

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

/// The rows of an answer, without those of a service's own sub-accounts
/// (`query::shown`). A refusal is the registry's own sentence.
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
        // (A service's own sub-account, `ex+1`, is named as the chain writes one.)
        let named = if query::is_sub_account(&role.account) {
            picture::account(&role.account).is_some()
        } else {
            is_account(&role.account)
        };
        if !named || !matches!(role.level.as_str(), "view" | "propose" | "approve") {
            return Err(Error::new(
                "the registry's answer has a row that is not a role",
            ));
        }
        roles.push(role);
    }
    // A service's own sub-accounts are not roles a person acts as: left out
    // here as in the live answer, by the same function.
    Ok(query::shown(&roles))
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

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn refresh(&self) -> Result<()> {
        own_view_only()?;
        let user = host::user();
        if user.is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        picture::refresh(&user).await
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&Roles, &m.method, &m.body).await },
}
