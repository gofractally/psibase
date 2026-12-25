//! Inference broker for installed applications in Home.
//!
//! The requesting app owns the open page call. AI owns model selection,
//! approvals and request validation. Supervisor and Vault hold credentials.
//! The settings page has no part in executing any inference request.
mod provider;
use ai_client_api::{api, api_dispatch, ApiHandler, SERVICE};
use psibase_client_plugin::{self as pcp, envelope, host, kind, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap};

const MINUTE: u64 = 60_000;
const LIMIT: usize = 1_048_576;

fn denied(text: &str) -> Error {
    Error::of(kind::REFUSED, text)
}
fn reject() -> Error {
    denied("AI request unavailable in this session.")
}
fn agent() -> Result<String> {
    let sender = host::sender();
    if sender.is_empty()
        || sender == SERVICE
        || sender == envelope::HOST
        || envelope::is_view(&sender)
        || host::origin() != sender
        || host::service() != SERVICE
    {
        return Err(denied("Ask AI through your own app's client plugin."));
    }
    user()?;
    Ok(sender)
}
fn user() -> Result<String> {
    let who = host::user();
    if who.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "Sign in to use AI."));
    }
    Ok(who)
}
fn owner() -> Result<()> {
    if host::service() != SERVICE || host::origin() != SERVICE || host::sender() != "ai/view" {
        return Err(denied("Only AI can manage connections and permissions."));
    }
    user()?;
    Ok(())
}
fn id() -> Result<String> {
    #[cfg(target_arch = "wasm32")]
    {
        #[link(wasm_import_module = "wasi_snapshot_preview1")]
        extern "C" {
            fn random_get(buffer: *mut u8, length: usize) -> i32;
        }
        let mut bytes = [0u8; 16];
        if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
            return Err(reject());
        }
        Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        Ok(format!("{:032x}", NEXT.fetch_add(1, Ordering::Relaxed)))
    }
}

fn parse(text: &str) -> Result<Value> {
    if text.len() > LIMIT {
        return Err(denied("AI requests are limited to 1 MiB."));
    }
    serde_json::from_str(text).map_err(|_| denied("Invalid AI request JSON."))
}
fn label(v: &Value, key: &str, max: usize) -> Result<String> {
    let s = v[key].as_str().unwrap_or_default();
    if s.trim().is_empty()
        || s.len() > max
        || s.chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err(denied(&format!("Supply a valid {key}.")));
    }
    Ok(s.to_string())
}

// This account's persistent metadata is local to the app on this device.
// No prompt, response, permission, setup ticket or credential is persisted.
const NAME: &str = "ai-model";
const OPENAI: &str = "https://api.openai.com";
#[derive(Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Station {
    id: String,
    version: String,
    connected: bool,
    provider: String,
    model: String,
    origin: String,
}
table!(Station, persistent, u8, |_row| 0);

impl Station {
    fn from_config(v: &Value) -> Result<Self> {
        let provider = label(v, "provider", 12)?;
        let model = label(v, "model", 160)?;
        let origin = match provider.as_str() {
            "openai" => OPENAI.to_string(),
            "local" => {
                let origin = label(v, "origin", 120)?;
                let port = origin
                    .strip_prefix("http://localhost:")
                    .or_else(|| origin.strip_prefix("http://127.0.0.1:"))
                    .and_then(|n| {
                        n.parse::<u16>()
                            .ok()
                            .filter(|p| *p > 0 && p.to_string() == n)
                    });
                if port.is_none() {
                    return Err(denied("Use your server's loopback URL including the port."));
                }
                origin
            }
            _ => return Err(denied("Unknown model provider.")),
        };
        Ok(Self {
            id: id()?,
            provider,
            model,
            origin,
            version: String::new(),
            connected: true,
        })
    }
    fn policy(&self) -> Value {
        let mut routes = vec![json!({"method":"POST","path":"/v1/chat/completions"})];
        let (auth, label) = if self.provider == "openai" {
            routes.push(json!({"method":"POST","path":"/v1/responses"}));
            ("bearer", "OpenAI model requests")
        } else {
            ("none", "Local model requests")
        };
        json!({"origin":self.origin,"auth":auth,"label":label,"routes":routes,"delegated":true})
    }
    fn config(&self) -> Value {
        let mut formats = vec!["chat"];
        if self.provider == "openai" {
            formats.push("responses");
        }
        // Existing consumers use remaining to cap the number of calls in a
        // task. Each originating app still needs its own bounded grant.
        json!({"ready":self.connected,"provider":self.provider,"model":self.model,
            "formats":formats,"remaining":72,"connection":self.id,"origin":self.origin})
    }
    fn matches(&self, reply: &Value) -> bool {
        let p = &reply["policy"];
        let expected = self.policy();
        reply["ready"] == true
            && p["origin"] == self.origin
            && p["auth"] == expected["auth"]
            && p["delegated"] == true
    }
}
struct Setup {
    ticket: String,
    proposed: Station,
    expires: u64,
}

// Grants disappear on user, provider connection, model or chain change.
// The principal here is the app stamped by Home, never an input string.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Scope {
    app: String,
    purpose: String,
    format: String,
    tools: bool,
    images: bool,
}
impl Scope {
    fn new(app: String, request: &Value, station: &Station) -> Result<Self> {
        let purpose = label(request, "purpose", 240)?;
        let format = label(request, "format", 16)?;
        if request["provider"] != station.provider
            || !(format == "chat" || format == "responses" && station.provider == "openai")
        {
            return Err(denied("Select the requested provider and format in AI."));
        }
        if !request["connection"].is_null() && request["connection"] != station.id {
            return Err(denied("Model connection changed. Refresh before sending."));
        }
        let input = &request["input"];
        if !input.is_object() {
            return Err(denied("An AI request requires an input object."));
        }
        for model in [&request["model"], &input["model"]] {
            if !model.is_null() && model != "default" && model != &station.model {
                return Err(denied("Select that model in AI first."));
            }
        }
        fn has_image(v: &Value) -> bool {
            match v {
                Value::Object(o) => o.contains_key("image_url") || o.values().any(has_image),
                Value::Array(a) => a.iter().any(has_image),
                _ => false,
            }
        }
        Ok(Self {
            app,
            purpose,
            format,
            tools: input.get("tools").is_some(),
            images: has_image(input),
        })
    }
    fn describe(&self) -> Value {
        json!({"app":self.app,"purpose":self.purpose,"format":self.format,"tools":self.tools,"images":self.images})
    }
}
struct Grant {
    remaining: u32,
    expires: u64,
    refused: bool,
}
struct Pending {
    scope: Scope,
    expires: u64,
    bytes: usize,
}
struct Task {
    path: &'static str,
    body: String,
}
struct Job {
    app: String,
    expires: u64,
    task: Option<Task>,
}
#[derive(Default)]
struct Board {
    user: String,
    station: Option<Station>,
    grants: BTreeMap<Scope, Grant>,
    asks: BTreeMap<String, Pending>,
    jobs: BTreeMap<String, Job>,
    setup: Option<Setup>,
}
enum Accepted {
    Job(String),
    Prompt(String),
}
impl Board {
    // Swapping the model or billing credential invalidates every grant.
    fn sync(&mut self, station: Option<Station>) {
        if self.station != station {
            self.grants.clear();
            self.asks.clear();
            self.jobs.clear();
            self.station = station;
        }
    }
    fn forget(&mut self, app: &str) -> Vec<String> {
        self.grants.retain(|s, _| s.app != app);
        self.asks.retain(|_, p| p.scope.app != app);
        let mut active = Vec::new();
        self.jobs.retain(|key, j| {
            if j.app == app && j.task.is_none() {
                active.push(key.to_string());
            }
            j.app != app
        });
        active
    }
    fn cleanup(&mut self, who: &str, now: u64) {
        if self.user != who {
            *self = Self {
                user: who.to_string(),
                ..Default::default()
            };
        }
        self.jobs.retain(|_, j| j.expires > now);
        self.grants
            .retain(|_, g| g.expires > now && (g.remaining > 0 || g.refused));
        self.asks.retain(|_, p| p.expires > now);
        if self.setup.as_ref().is_some_and(|s| s.expires <= now) {
            self.setup = None;
        }
    }
    fn provider(&self) -> Result<&Station> {
        self.station
            .as_ref()
            .filter(|s| s.connected)
            .ok_or_else(|| denied("Connect a model in AI first."))
    }
    fn submit(&mut self, app: String, request: String, now: u64) -> Result<Accepted> {
        let station = self.provider()?;
        let value = parse(&request)?;
        let scope = Scope::new(app, &value, station)?;
        let body = provider::payload(&value["input"], station, &scope)?;
        let path = if scope.format == "responses" {
            "/v1/responses"
        } else {
            "/v1/chat/completions"
        };
        if let Some(g) = self.grants.get_mut(&scope) {
            if g.refused {
                return Err(Error::of(kind::DECLINED, "AI permission declined."));
            }
            if g.remaining == 0 || g.expires <= now {
                return Err(reject());
            }
            if self.jobs.len() >= 16
                || self.jobs.values().filter(|j| j.app == scope.app).count() >= 4
            {
                return Err(denied("Wait for a pending AI job to finish."));
            }
            let key = id()?;
            g.remaining -= 1;
            self.jobs.insert(
                key.clone(),
                Job {
                    app: scope.app,
                    expires: g.expires.min(now + 12 * MINUTE),
                    task: Some(Task { path, body }),
                },
            );
            return Ok(Accepted::Job(key));
        }
        if let Some((key, _)) = self.asks.iter().find(|(_, p)| p.scope == scope) {
            return Ok(Accepted::Prompt(key.clone()));
        }
        if self.asks.len() + self.grants.len() >= 64 {
            return Err(denied("Review outstanding permissions in AI."));
        }
        let key = id()?;
        self.asks.insert(
            key.clone(),
            Pending {
                scope,
                expires: now + 3 * MINUTE,
                bytes: body.len(),
            },
        );
        Ok(Accepted::Prompt(key))
    }
    fn decide(&mut self, key: &str, calls: u32, seconds: u32, now: u64) -> Result<()> {
        if !matches!(calls, 0 | 1 | 12 | 72) || !matches!(seconds, 60 | 300 | 1800) {
            return Err(reject());
        }
        self.provider()?;
        let expires = now + u64::from(seconds) * 1000;
        let ask = self.asks.remove(key).ok_or_else(reject)?;
        if ask.expires <= now {
            return Err(reject());
        }
        self.grants.insert(
            ask.scope,
            Grant {
                remaining: calls,
                expires,
                refused: calls == 0,
            },
        );
        Ok(())
    }
    fn take(&mut self, app: &str, key: &str, now: u64) -> Result<Option<Task>> {
        let j = self
            .jobs
            .get_mut(key)
            .filter(|j| j.app == app && j.expires > now)
            .ok_or_else(reject)?;
        let task = j.task.take();
        if task.is_some() {
            j.expires = now + 12 * MINUTE;
        }
        Ok(task)
    }
    fn drop_job(&mut self, app: &str, key: &str) -> Result<bool> {
        if self.jobs.get(key).is_none_or(|j| j.app != app) {
            return Err(reject());
        }
        Ok(self.jobs.remove(key).unwrap().task.is_none())
    }
}
thread_local! {
    static BOARD:RefCell<Board>=RefCell::new(Board::default());
}
fn board<T>(f: impl FnOnce(&mut Board, u64) -> Result<T>) -> Result<T> {
    let who = user()?;
    BOARD.with(|state| {
        let mut b = state.borrow_mut();
        let now = pcp::now_ms();
        b.cleanup(&who, now);
        f(&mut b, now)
    })
}

async fn credential(mut request: Value) -> Result<Value> {
    request["name"] = json!(NAME);
    let reply = host::http_credential(request.to_string()).await?;
    serde_json::from_str(&reply).map_err(|_| denied("Invalid Supervisor response."))
}
async fn abort(id: &str) {
    let _ = credential(json!({"action":"cancel","job":id})).await;
}
async fn current() -> Result<Option<Station>> {
    let saved = Table::<Station>::new().get(&0).await?;
    board(|b, _| {
        b.sync(saved.clone());
        Ok(())
    })?;
    Ok(saved)
}
async fn replace(next: Option<Station>) -> Result<()> {
    let active = board(|b, _| {
        let active: Vec<String> = b
            .jobs
            .iter()
            .filter(|(_, job)| job.task.is_none())
            .map(|(key, _)| key.clone())
            .collect();
        b.setup = None;
        b.sync(None);
        Ok(active)
    })?;
    let table = Table::<Station>::new();
    if let Some(s) = &next {
        table.put(s).await?;
    } else {
        table.erase(&0).await?;
    }
    board(|b, _| {
        b.sync(next);
        Ok(())
    })?;
    for id in active {
        abort(&id).await;
    }
    Ok(())
}
async fn install(mut next: Station, status: &Value) -> Result<()> {
    if !next.matches(status) {
        return Err(denied("Vault did not approve this connection."));
    }
    next.version = label(status, "version", 160)?;
    replace(Some(next)).await
}
// Running the network operation in the requester's poll keeps the original
// page and its Home session at the root throughout the call. A timer or an
// application running in the background has no way to start inference.
async fn execute(app: &str, key: &str) -> Result<Value> {
    let station = current()
        .await?
        .filter(|s| s.connected)
        .ok_or_else(reject)?;
    let Some(task) = board(|b, now| b.take(app, key, now))? else {
        return Ok(json!({"state":"running"}));
    };
    let reply=credential(json!({"action":"request","version":station.version,"method":"POST","path":task.path,"body":task.body,"headers":{"Content-Type":"application/json"},"job":key})).await;
    if current().await?.as_ref() != Some(&station) {
        return Err(reject());
    }
    board(|b, _| b.drop_job(app, key))?;
    // Provider error bodies may include submitted content or parts of a
    // bearer token. Never send those diagnostics to another application.
    let answer = reply
        .map_err(|_| denied("AI request unavailable. Check the active connection and Vault."))
        .and_then(|mut value| {
            let status = value["status"]
                .as_u64()
                .filter(|n| *n <= 599)
                .ok_or_else(reject)? as u32;
            let Value::String(body) = value["body"].take() else {
                return Err(reject());
            };
            provider::answer(status, body)
        });
    Ok(match answer {
        Ok(reply) => json!({"state":"done","reply":reply}),
        Err(e) => json!({"state":"failed","error":e.to_string()}),
    })
}
struct Ai;
impl ApiHandler for Ai {
    async fn login(&self, who: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(reject());
        }
        BOARD.with(|s| {
            *s.borrow_mut() = Board {
                user: who,
                ..Default::default()
            }
        });
        Ok(())
    }
    async fn status(&self) -> Result<String> {
        agent()?;
        if let Some(s) = current().await?.filter(|s| s.connected) {
            let status = credential(json!({"action":"status"})).await?;
            if s.matches(&status) && status["version"] == s.version {
                let mut config = s.config();
                if let Some(left) = status["remaining"].as_u64() {
                    config["remaining"] = json!(left.min(72));
                }
                return Ok(config.to_string());
            }
        }
        Ok(json!({"ready":false}).to_string())
    }
    async fn submit(&self, request: String) -> Result<String> {
        let app = agent()?;
        current().await?;
        match board(|b, now| b.submit(app, request, now))? {
            Accepted::Job(key) => Ok(key),
            Accepted::Prompt(key) => {
                let _ = host::present("request", key.clone()).await;
                Err(Error::needs_user(
                    SERVICE,
                    &key,
                    "Choose whether to let this app use AI.",
                ))
            }
        }
    }
    async fn infer(&self, request: String) -> Result<String> {
        let app = agent()?;
        let key = self.submit(request).await?;
        let result = execute(&app, &key).await?;
        if let Some(reply) = result["reply"].as_str() {
            return Ok(reply.into());
        }
        Err(denied(
            result["error"]
                .as_str()
                .unwrap_or("Model request unavailable."),
        ))
    }
    async fn poll(&self, id: String) -> Result<String> {
        let app = agent()?;
        Ok(execute(&app, &id).await?.to_string())
    }
    async fn cancel(&self, id: String) -> Result<()> {
        let app = agent()?;
        if board(|b, _| b.drop_job(&app, &id))? {
            abort(&id).await;
        }
        Ok(())
    }
    async fn connect(&self, config: String) -> Result<String> {
        owner()?;
        let v = parse(&config)?;
        let next = Station::from_config(&v)?;
        if v["reuse"] == true {
            let status = credential(json!({"action":"status"})).await?;
            install(next, &status).await?;
            return Ok(json!({"ready":true}).to_string());
        }
        let ticket = id()?;
        let result =
            credential(json!({"action":"setup","ticket":ticket,"policy":next.policy()})).await?;
        if result["pending"] == true {
            board(|b, now| {
                b.setup = Some(Setup {
                    ticket,
                    proposed: next,
                    expires: now + 5 * MINUTE,
                });
                Ok(())
            })?;
            return Ok(json!({"pending":true}).to_string());
        }
        install(next, &result).await?;
        Ok(json!({"ready":true}).to_string())
    }
    async fn settings(&self) -> Result<String> {
        owner()?;
        let token = board(|b, _| Ok(b.setup.as_ref().map(|p| p.ticket.clone())))?;
        if let Some(ticket) = token {
            let result = credential(json!({"action":"status","ticket":ticket})).await;
            if result.as_ref().is_ok_and(|v| v["pending"] == true) {
                return Ok(json!({"pending":true}).to_string());
            }
            let setup = board(|b, _| {
                if b.setup.as_ref().is_none_or(|s| s.ticket != ticket) {
                    return Err(reject());
                }
                Ok(b.setup.take().unwrap())
            })?;
            let status = result?;
            if status["ready"] == true {
                install(setup.proposed, &status).await?;
            }
        }
        let Some(s) = current().await? else {
            return Ok(json!({"ready":false}).to_string());
        };
        let mut result = s.config();
        result["id"] = json!(s.id);
        result["origin"] = json!(s.origin);
        let status = credential(json!({"action":"status"})).await?;
        let saved = s.matches(&status) && status["version"] == s.version;
        result["saved"] = json!(saved);
        result["ready"] = json!(saved && s.connected);
        Ok(result.to_string())
    }
    async fn disconnect(&self, station: String) -> Result<()> {
        owner()?;
        let mut before = current()
            .await?
            .filter(|s| s.id == station)
            .ok_or_else(reject)?;
        before.connected = false;
        before.id = id()?;
        replace(Some(before)).await
    }
    async fn forget(&self) -> Result<()> {
        owner()?;
        credential(json!({"action":"forget"})).await?;
        replace(None).await
    }
    async fn request(&self, id: String) -> Result<String> {
        owner()?;
        board(|b, _| {
            let pending = b.asks.get(&id).ok_or_else(reject)?;
            Ok(json!({"scope":pending.scope.describe(),"user":b.user,"bytes":pending.bytes,"connection":b.provider()?.config()}).to_string())
        })
    }
    async fn decide(&self, id: String, calls: u32, seconds: u32) -> Result<()> {
        owner()?;
        board(|b, now| b.decide(&id, calls, seconds, now))?;
        host::dismiss(id).await
    }
    async fn grants(&self) -> Result<String> {
        owner()?;
        board(|b, _| {
            let rows=b.grants.iter().map(|(scope,g)|json!({"scope":scope.describe(),"remaining":g.remaining,"expires":g.expires,"refused":g.refused})).collect::<Vec<_>>();
            Ok(json!(rows).to_string())
        })
    }
    async fn revoke(&self, app: String) -> Result<()> {
        owner()?;
        for key in board(|b, _| Ok(b.forget(&app)))? {
            abort(&key).await;
        }
        Ok(())
    }
}

pcp::export! {
    interfaces:[api::Tag],
    tables:[Station],
    dispatch:|m:pcp::Incoming| async move { api_dispatch(&Ai,&m.method,&m.body).await },
}

#[cfg(test)]
mod tests;
