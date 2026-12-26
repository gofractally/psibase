//! GitHub is the sole owner of these Vault credentials. Installed apps
//! receive access to Git operations on approved repositories, never a token.
mod operation;
use github_client_api::{api, api_dispatch, ApiHandler, SERVICE};
use operation::{policy, scope, slot, ALL};
use psibase_client_plugin::{self as pcp, envelope, host, kind, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap};

fn refused() -> Error {
    Error::of(
        kind::REFUSED,
        "Check your repository connection and app access in GitHub.",
    )
}
fn check(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(refused())
    }
}
fn user() -> Result<String> {
    let who = host::user();
    if who.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "Sign in to use GitHub."));
    }
    check(host::service() == SERVICE)?;
    Ok(who)
}
fn owner() -> Result<String> {
    check(host::origin() == SERVICE && host::sender() == "github/view")?;
    user()
}
fn origin(sender: &str, origin: &str) -> Result<String> {
    check(
        envelope::valid_app(sender)
            && sender != SERVICE
            && sender != envelope::HOST
            && !envelope::is_view(sender)
            && sender == origin,
    )?;
    Ok(sender.to_owned())
}
fn app() -> Result<String> {
    user()?;
    origin(&host::sender(), &host::origin())
}
fn valid(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn random() -> Result<String> {
    #[cfg(target_arch = "wasm32")]
    {
        #[link(wasm_import_module = "wasi_snapshot_preview1")]
        extern "C" {
            fn random_get(buffer: *mut u8, length: usize) -> i32;
        }
        let mut bytes = [0u8; 16];
        check(unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } == 0)?;
        Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        Ok(format!("{:032x}", NEXT.fetch_add(1, Ordering::Relaxed)))
    }
}

// Persistent tables are scoped to the current service and signed-in user.
// Compare-and-set prevents concurrent grants and revocations overwriting one another.
#[derive(Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
struct Grant {
    app: String,
    write: bool,
    id: String,
}
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
struct Connection {
    repo: String,
    write: bool,
    version: String,
    grants: Vec<Grant>,
}
#[derive(Default, Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Catalog {
    connections: Vec<Connection>,
}
table!(Catalog, persistent, u8, |_row| 0);

// Existing storage stays valid. A plain app name grants the connection's
// scope. A narrower grant on the account connection is keyed by app/owner/repo.
// App names cannot contain '/'. Never accept the composite key from a caller.
impl Grant {
    fn parts<'a>(&'a self, c: &'a Connection) -> (&'a str, &'a str) {
        self.app.split_once('/').unwrap_or((&self.app, &c.repo))
    }
}

impl Catalog {
    fn get(&self, repo: &str) -> Option<&Connection> {
        self.connections.iter().find(|c| c.repo == repo)
    }
    // A separate, named connection remains the preferred source of new
    // authorizations. An explicit narrow grant takes precedence over ALL.
    fn connection(&self, repo: &str) -> Option<&Connection> {
        self.get(repo).or_else(|| self.get(ALL))
    }
    fn access(&self, repo: &str, app: &str) -> Option<(&Connection, &Grant)> {
        let find = |c: &Connection, scope: &str| {
            c.grants
                .iter()
                .position(|g| g.parts(c) == (app, scope) && (!g.write || c.write))
        };
        if let Some(c) = self.get(repo) {
            if let Some(index) = find(c, repo) {
                return Some((c, &c.grants[index]));
            }
        }
        let c = self.get(ALL)?;
        let index = find(c, repo).or_else(|| find(c, ALL))?;
        Some((c, &c.grants[index]))
    }
    fn bind(&mut self, repo: &str, version: &str, write: bool) -> Result<()> {
        check(valid(version))?;
        if self
            .get(repo)
            .is_some_and(|c| c.version == version && c.write == write)
        {
            return Ok(());
        }
        self.connections.retain(|c| c.repo != repo);
        check(self.connections.len() < 128)?;
        self.connections.push(Connection {
            repo: repo.into(),
            write,
            version: version.into(),
            grants: vec![],
        });
        Ok(())
    }
    fn revoke(&mut self, repo: &str, app: &str) {
        for c in &mut self.connections {
            let key = if c.repo == repo {
                app.to_owned()
            } else if c.repo == ALL {
                format!("{app}/{repo}")
            } else {
                continue;
            };
            c.grants.retain(|g| g.app != key);
        }
    }
    fn allow(&mut self, ask: &Ask, version: &str) -> Result<()> {
        check(envelope::valid_app(&ask.app) && scope(&ask.repo)? == ask.repo)?;
        let c = self.connection(&ask.repo).ok_or_else(refused)?;
        check(c.version == version && (!ask.write || c.write))?;
        let source = c.repo.clone();
        let app = if source == ask.repo {
            ask.app.clone()
        } else {
            format!("{}/{}", ask.app, ask.repo)
        };
        self.revoke(&ask.repo, &ask.app);
        let c = self
            .connections
            .iter_mut()
            .find(|c| c.repo == source)
            .ok_or_else(refused)?;
        check(c.grants.len() < 64)?;
        c.grants.push(Grant {
            app,
            write: ask.write,
            id: random()?,
        });
        Ok(())
    }
}
async fn read() -> Result<Catalog> {
    Ok(Table::<Catalog>::new().get(&0).await?.unwrap_or_default())
}
async fn edit(f: impl FnOnce(&mut Catalog) -> Result<()>) -> Result<()> {
    let table = Table::<Catalog>::new();
    let prev = table.get(&0).await?;
    let mut next = prev.clone().unwrap_or_default();
    f(&mut next)?;
    check(table.put_if(&next, prev.as_ref()).await?)
}

#[derive(Clone)]
struct Ask {
    who: String,
    deciding: bool,
    // Ephemeral only. Approval is for the credential that was actually
    // reviewed. Replacing it, or switching to a different slot, invalidates
    // the preview even when the requested repository has not changed.
    reviewed: Option<(String, String)>,
    app: String,
    repo: String,
    write: bool,
    expires: u64,
    answer: Option<bool>,
}
thread_local! {
    static REQUESTS:RefCell<BTreeMap<String,Ask>> = const { RefCell::new(BTreeMap::new()) };
}
fn requests<T>(f: impl FnOnce(&mut BTreeMap<String, Ask>) -> Result<T>) -> Result<T> {
    REQUESTS.with(|state| {
        let mut q = state.borrow_mut();
        let now = pcp::now_ms();
        let who = user()?;
        q.retain(|_, a| a.expires > now && a.who == who);
        f(&mut q)
    })
}
fn pending(id: &str) -> Result<Ask> {
    requests(|q| {
        q.get(id)
            .filter(|a| a.answer.is_none() && !a.deciding)
            .cloned()
            .ok_or_else(refused)
    })
}
fn reviewed(ask: &Ask, connection: &Connection) -> bool {
    ask.reviewed
        .as_ref()
        .is_some_and(|(slot, version)| slot == &connection.repo && version == &connection.version)
}

async fn credential(repo: &str, mut command: Value) -> Result<Value> {
    command["name"] = json!(slot(repo));
    let result = host::http_credential(command.to_string())
        .await
        .map_err(|_| refused())?;
    serde_json::from_str(&result).map_err(|_| refused())
}
fn matches_policy(repo: &str, write: bool, v: &Value) -> bool {
    let desired = policy(repo, write);
    v["ready"] == true
        && ["origin", "auth", "delegated", "routes"]
            .iter()
            .all(|k| v["policy"][*k] == desired[*k])
}
async fn ready(c: &Connection) -> Result<Value> {
    let v = credential(&c.repo, json!({"action":"status"})).await?;
    if matches_policy(&c.repo, c.write, &v) && v["version"] == c.version {
        Ok(json!({"ready":true,"state":"ready"}))
    } else {
        let state = match v["state"].as_str() {
            Some(s @ ("expired" | "exhausted")) => s,
            _ => "changed",
        };
        Ok(json!({"ready":false,"state":state}))
    }
}
async fn status(repo: &str, app: &str) -> Result<String> {
    let catalog = read().await?;
    let Some((c, g)) = catalog.access(repo, app) else {
        // Do not let applications enumerate even the existence of unshared connections.
        return Ok(json!({"ready":false,"state":"missing"}).to_string());
    };
    let mut result = ready(c).await?;
    if result["ready"] == true {
        result["scope"] = json!(g.parts(c).1);
        result["grant"] = json!(g.id);
        result["write"] = json!(g.write);
    }
    Ok(result.to_string())
}
fn response(mut v: Value) -> Result<String> {
    let status = v["status"]
        .as_u64()
        .filter(|n| (200..=599).contains(n))
        .ok_or_else(refused)?;
    let mut answer = json!({"status":status,"body":"","headers":{}});
    if status < 300 {
        check(v["body"].is_string())?;
        answer["body"] = v["body"].take();
        if let Some(link) = v["headers"]["link"].as_str() {
            if link.len() <= 8192 {
                answer["headers"]["link"] = json!(link);
            }
        }
    }
    Ok(answer.to_string())
}
// Discovery is a data-only list. Never pass through repository URLs,
// pagination destinations, owner metadata or self-reported permissions.
fn discovery(mut result: Value) -> Result<Value> {
    if result["status"] == 200 {
        #[derive(serde::Deserialize)]
        struct Item {
            full_name: String,
            private: Option<bool>,
        }
        let items: Vec<Item> = serde_json::from_str(result["body"].as_str().ok_or_else(refused)?)
            .map_err(|_| refused())?;
        check(items.len() <= 100)?;
        let mut rows = Vec::with_capacity(items.len());
        for item in items {
            let name = operation::repository(&item.full_name)?;
            rows.push(json!({"full_name":name, "private":item.private.unwrap_or(true)}));
        }
        result["body"] = json!(Value::Array(rows).to_string());
        result["headers"] = json!({});
    } else {
        check(result["status"].as_u64().is_some_and(|n| n >= 300))?;
    }
    Ok(result)
}

async fn send(c: &Connection, repo: &str, write: bool, job: &str, op: &str) -> Result<String> {
    check(valid(job) && (!write || c.write))?;
    check(c.repo == ALL || c.repo == repo)?;
    let mut req = operation::request(repo, write, op)?;
    req["version"] = json!(c.version);
    req["job"] = json!(job);
    let result = credential(&c.repo, req).await?;
    response(if repo == ALL {
        discovery(result)?
    } else {
        result
    })
}
async fn revoke(repo: String, app: String) -> Result<()> {
    check(envelope::valid_app(&app))?;
    let repo = scope(&repo)?;
    requests(|q| {
        q.retain(|_, a| a.repo != repo || a.app != app);
        Ok(())
    })?;
    edit(|catalog| {
        catalog.revoke(&repo, &app);
        Ok(())
    })
    .await
}

struct Github;
impl ApiHandler for Github {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        check(host::sender() == envelope::HOST)?;
        REQUESTS.with(|s| s.borrow_mut().clear());
        Ok(())
    }
    async fn status(&self, repo: String) -> Result<String> {
        status(&scope(&repo)?, &app()?).await
    }
    async fn authorize(&self, repo: String, write: bool) -> Result<String> {
        let app = app()?;
        let repo = scope(&repo)?;
        requests(|q| {
            q.retain(|_, a| a.repo != repo || a.app != app);
            check(q.len() < 64 && q.values().filter(|a| a.app == app).count() < 8)?;
            let id = random()?;
            q.insert(
                id.clone(),
                Ask {
                    who: user()?,
                    deciding: false,
                    reviewed: None,
                    app,
                    repo,
                    write,
                    expires: pcp::now_ms() + 600_000,
                    answer: None,
                },
            );
            Ok(id)
        })
    }
    async fn poll(&self, id: String) -> Result<String> {
        let app = app()?;
        let ask = requests(|q| {
            let a = q
                .get(&id)
                .filter(|a| a.app == app)
                .ok_or_else(refused)?
                .clone();
            if a.answer.is_some() {
                q.remove(&id);
            }
            Ok(a)
        })?;
        match ask.answer {
            Some(true) => status(&ask.repo, &app).await,
            Some(false) => Ok(json!({"ready":false,"state":"declined"}).to_string()),
            None => Ok(json!({"ready":false,"pending":true}).to_string()),
        }
    }
    async fn release(&self, repo: String) -> Result<()> {
        revoke(repo, app()?).await
    }
    async fn execute(
        &self,
        repo: String,
        grant: String,
        job: String,
        operation: String,
    ) -> Result<String> {
        let repo = scope(&repo)?;
        let app = app()?;
        let before = read().await?;
        let (c, g) = before.access(&repo, &app).ok_or_else(refused)?;
        check(g.id == grant)?;
        let reply = send(c, &repo, g.write, &job, &operation).await?;
        // Replacing a connection, downgrading or revoking access invalidates
        // in-flight replies too. Requests already sent can still take effect.
        check(
            read()
                .await?
                .access(&repo, &app)
                .is_some_and(|(now, active)| {
                    now.repo == c.repo && now.version == c.version && active == g
                }),
        )?;
        Ok(reply)
    }
    async fn cancel(&self, repo: String, job: String) -> Result<()> {
        let app = app()?;
        check(valid(&job))?;
        let catalog = read().await?;
        let (c, _) = catalog.access(&scope(&repo)?, &app).ok_or_else(refused)?;
        // Supervisor keys cancellation by originating app + service + connection.
        credential(&c.repo, json!({"action":"cancel","job":job})).await?;
        Ok(())
    }
    async fn settings(&self) -> Result<String> {
        let who = owner()?;
        let repos = read()
            .await?
            .connections
            .iter()
            .map(|c| {
                let grants = c
                    .grants
                    .iter()
                    .map(|g| {
                        let (app, repo) = g.parts(c);
                        json!({"app":app,"repo":repo,"write":g.write})
                    })
                    .collect::<Vec<_>>();
                json!({"repo":c.repo,"write":c.write,"grants":grants})
            })
            .collect::<Vec<_>>();
        Ok(json!({"user":who,"repos":repos}).to_string())
    }
    async fn request(&self, id: String) -> Result<String> {
        let who = owner()?;
        let ask = pending(&id)?;
        let catalog = read().await?;
        let source = catalog.connection(&ask.repo);
        let usable = if let Some(c) = source {
            (!ask.write || c.write) && ready(c).await?["ready"] == true
        } else {
            false
        };
        requests(|q| {
            let pending = q
                .get_mut(&id)
                .filter(|a| a.answer.is_none() && !a.deciding)
                .ok_or_else(refused)?;
            if pending.reviewed.is_some() {
                check(source.is_some_and(|c| reviewed(pending, c)))?;
            }
            pending.reviewed = source
                .filter(|_| usable)
                .map(|c| (c.repo.clone(), c.version.clone()));
            Ok(())
        })?;
        Ok(
            json!({"user":who,"repo":ask.repo,"app":ask.app,"write":ask.write,"usable":usable,"connection":source.map(|c| &c.repo)})
                .to_string(),
        )
    }
    async fn decide(&self, id: String, allow: bool) -> Result<()> {
        owner()?;
        let ask = pending(&id)?;
        if allow {
            let catalog = read().await?;
            let c = catalog.connection(&ask.repo).ok_or_else(refused)?;
            check(reviewed(&ask, c) && ready(c).await?["ready"] == true)?;
            // While the write is pending, polls still see a pending request.
            requests(|q| {
                let a = q
                    .get_mut(&id)
                    .filter(|a| a.answer.is_none() && !a.deciding && reviewed(a, c))
                    .ok_or_else(refused)?;
                a.deciding = true;
                Ok(())
            })?;
            let saved = edit(|catalog| {
                requests(|q| check(q.get(&id).is_some_and(|a| a.deciding && a.answer.is_none())))?;
                check(
                    catalog
                        .connection(&ask.repo)
                        .is_some_and(|current| reviewed(&ask, current)),
                )?;
                catalog.allow(&ask, &c.version)
            })
            .await;
            requests(|q| {
                let a = q.get_mut(&id).ok_or_else(refused)?;
                a.deciding = false;
                a.answer = Some(saved.is_ok());
                saved
            })
        } else {
            requests(|q| {
                q.get_mut(&id).ok_or_else(refused)?.answer = Some(false);
                Ok(())
            })
        }
    }
    async fn connect(&self, repo: String, write: bool, ticket: String) -> Result<String> {
        owner()?;
        let repo = scope(&repo)?;
        let (ticket, action) = if ticket.is_empty() {
            let ticket = random()?;
            let action = json!({"action":"setup","ticket":ticket,"policy":policy(&repo,write)});
            (ticket, action)
        } else {
            check(valid(&ticket))?;
            (ticket.clone(), json!({"action":"status","ticket":ticket}))
        };
        let v = credential(&repo, action).await?;
        if v["pending"] == true {
            return Ok(json!({"pending":true,"ticket":ticket}).to_string());
        }
        if v["state"] == "declined" {
            return Ok(json!({"ready":false,"state":"declined"}).to_string());
        }
        check(matches_policy(&repo, write, &v))?;
        let version = v["version"].as_str().ok_or_else(refused)?;
        edit(|catalog| catalog.bind(&repo, version, write)).await?;
        Ok(json!({"ready":true}).to_string())
    }
    async fn disconnect(&self, repo: String) -> Result<()> {
        owner()?;
        let repo = scope(&repo)?;
        credential(&repo, json!({"action":"forget"})).await?;
        edit(|catalog| {
            catalog.connections.retain(|c| c.repo != repo);
            Ok(())
        })
        .await
    }
    async fn revoke(&self, repo: String, app: String) -> Result<()> {
        owner()?;
        revoke(repo, app).await
    }
    async fn branches(&self, repo: String, page: u32) -> Result<String> {
        owner()?;
        let catalog = read().await?;
        let repo = scope(&repo)?;
        let c = catalog.connection(&repo).ok_or_else(refused)?;
        let op = if repo == ALL {
            "repositories"
        } else {
            "branches"
        };
        let result = send(
            c,
            &repo,
            false,
            &random()?,
            &json!({"op":op,"page":page}).to_string(),
        )
        .await?;
        check(
            read()
                .await?
                .connection(&repo)
                .is_some_and(|active| active.repo == c.repo && active.version == c.version),
        )?;
        Ok(result)
    }
}
pcp::export! {
    interfaces:[api::Tag],
    tables:[Catalog],
    dispatch:|m:pcp::Incoming| async move { api_dispatch(&Github,&m.method,&m.body).await },
}
#[cfg(test)]
mod tests;
