//! Local repositories in the broker's account/network-scoped client tables.
//! Only authenticated calls directly from an app's own plugin can use grants.
//! The user's Git page manages grants. Each signature still needs Vault approval.
pub mod live;
mod store;
use git_client_api::{api, api_dispatch, ApiHandler, SERVICE};
use psibase_client_plugin::{self as pcp, command::Progress, envelope, host, kind, Error, Result};
use serde_json::{json, Value};
use store::{Catalog, Object, Pending, Permissions, Repository};

fn denied() -> Error {
    Error::of(
        kind::REFUSED,
        "Open Git and grant access to this repository for the requesting app.",
    )
}
fn identity() -> Result<String> {
    let who = host::user();
    if who.is_empty() || host::service() != SERVICE {
        return Err(denied());
    }
    Ok(who)
}
fn caller() -> Result<String> {
    identity()?;
    let sender = host::sender();
    if host::origin() == SERVICE && sender == "git/view" {
        return Ok(SERVICE.into());
    }
    if sender.is_empty()
        || sender == SERVICE
        || sender == envelope::HOST
        || envelope::is_view(&sender)
        || sender != host::origin()
        || !store::app_name(&sender)
    {
        return Err(denied());
    }
    Ok(sender)
}
fn owner() -> Result<()> {
    if caller()? != SERVICE {
        return Err(denied());
    }
    Ok(())
}
async fn key() -> Result<String> {
    let app = caller()?;
    if app != SERVICE && store::list(&app).await?.is_empty() {
        return Err(denied());
    }
    host::git_public_key(identity()?).await
}
fn lines(text: String) -> Progress {
    Progress::done(vec![text])
}
struct Git;
impl ApiHandler for Git {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(denied());
        }
        Ok(())
    }
    async fn public_key(&self) -> Result<String> {
        key().await
    }
    async fn sign_commit(
        &self,
        repository: String,
        expected: String,
        payload: Vec<u8>,
    ) -> Result<String> {
        store::authorize(&caller()?, &repository, true).await?;
        host::git_sign_commit(identity()?, repository, expected, payload).await
    }
    async fn sign_tag(
        &self,
        repository: String,
        expected: String,
        payload: Vec<u8>,
    ) -> Result<String> {
        store::authorize(&caller()?, &repository, true).await?;
        host::git_sign_tag(identity()?, repository, expected, payload).await
    }
    async fn registered_keys(&self, account: String) -> Result<String> {
        caller()?;
        if account.is_empty()
            || account.len() > 64
            || !account
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(Error::new("Choose an account name."));
        }
        let query = format!(
            "query {{ keys(account: {}) {{ account key registered revoked }} }}",
            json!(account)
        );
        let reply: Value = serde_json::from_str(&host::query(query).await?)
            .map_err(|_| Error::new("Invalid key directory response."))?;
        if !reply["data"]["keys"].is_array()
            || reply["errors"].as_array().is_some_and(|x| !x.is_empty())
        {
            return Err(Error::new("Git key directory unavailable."));
        }
        Ok(reply["data"]["keys"].to_string())
    }
    async fn publish_key(&self, expected: String, revoke: bool) -> Result<()> {
        owner()?;
        if !revoke && key().await? != expected {
            return Err(Error::new("The active Git key changed."));
        }
        let mut tx = host::transaction();
        tx.add(
            if revoke { "revokeKey" } else { "registerKey" },
            psio::to_pssz(&(expected,)),
        );
        tx.submit().await?;
        Ok(())
    }
    async fn shared_repositories(&self) -> Result<Vec<String>> {
        let app = caller()?;
        if app == SERVICE {
            return Err(denied());
        }
        live::shared(&app).await
    }
    async fn live(&self, query: Vec<u8>) -> Result<pcp::live::Live> {
        owner()?;
        live::serve(query).await
    }
    async fn repository(&self, request: String) -> Result<String> {
        if request.len() > 512 * 1024 {
            return Err(Error::new("Send the object in smaller parts."));
        }
        let data: Value =
            serde_json::from_str(&request).map_err(|_| Error::new("Invalid Git request."))?;
        Ok(store::execute(&caller()?, &data).await?.to_string())
    }
    async fn cmd_help(&self) -> Result<Progress> {
        Ok(Progress::done(
            [
                "clpsi git repositories | create NAME | history NAME",
                "clpsi git save NAME FILE.bundle [--branch main]   Import a branch",
                "clpsi git fetch NAME -o FILE.bundle [--branch main]   Export a branch",
                "clpsi git grant NAME APP read|write|none",
                "clpsi git repo JSON   (Git app operations)",
                "clpsi git key | public-key   Requires a Vault signing broker",
                "For signing and signature checks, open Git in Home.",
            ]
            .map(String::from)
            .to_vec(),
        ))
    }
    async fn cmd_save(&self, name: String, branch: Option<String>) -> Result<Progress> {
        owner()?;
        store::bundle::save(name, branch.unwrap_or_else(|| "main".into())).await
    }
    async fn cmd_fetch(&self, name: String, branch: Option<String>) -> Result<Progress> {
        owner()?;
        store::bundle::fetch(name, branch.unwrap_or_else(|| "main".into())).await
    }
    async fn cmd_public_key(&self) -> Result<Progress> {
        self.cmd_key().await
    }
    async fn cmd_key(&self) -> Result<Progress> {
        owner()?;
        let public = key().await.map_err(|_| {
            Error::new(
                "A Vault signing broker is required. Open Git in Home and choose Signing keys.",
            )
        })?;
        Ok(lines(public))
    }
    async fn cmd_repositories(&self) -> Result<Progress> {
        owner()?;
        Ok(Progress::done(store::list(SERVICE).await?))
    }
    async fn cmd_create(&self, name: String) -> Result<Progress> {
        owner()?;
        Ok(lines(
            self.repository(json!({"op":"create","name":name}).to_string())
                .await?,
        ))
    }
    async fn cmd_grant(&self, name: String, app: String, access: String) -> Result<Progress> {
        owner()?;
        Ok(lines(
            self.repository(
                json!({"op":"grant","name":name,"app":app,"access":access}).to_string(),
            )
            .await?,
        ))
    }
    async fn cmd_history(&self, name: String) -> Result<Progress> {
        owner()?;
        Ok(Progress::done(store::history(&name).await?))
    }
    async fn cmd_repo(&self, request: String) -> Result<Progress> {
        owner()?;
        Ok(lines(self.repository(request).await?))
    }
}

pcp::export! {
    contract: 2,
    interfaces:[api::Tag],
    tables:[Catalog,Repository,Object,Pending,Permissions],
    dispatch:|m:pcp::Incoming| async move { api_dispatch(&Git,&m.method,&m.body).await },
}

// Build tools read the schema from the compiled client, without invoking
// dispatch or giving the module a connection to Home or to its tables.
#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub extern "C" fn pside_live_schema(index: u32) -> u64 {
    let bytes = match index {
        0 => {
            psio::graphql::service::published_schema::<live::Query>()
                .unwrap()
                .0
        }
        1 => {
            psio::graphql::to_sdl(&psio::graphql::schema_of::<live::Query>().unwrap()).into_bytes()
        }
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
