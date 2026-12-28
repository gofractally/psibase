//! Inference broker for installed applications in Home.
//!
//! The requesting app owns the open page call. AI owns model selection,
//! approvals and request validation. Supervisor and Vault hold credentials.
//! The settings page has no part in executing any inference request.
mod anthropic;
mod apple;
mod catalog;
mod commands;
use pcp::command::Progress;
mod discovery;
use catalog::{current, edit, Catalog, Sharing};
mod local;
mod metadata;
mod meter;
use metadata::ModelFacts;
mod provider;
use ai_client_api::{api, api_dispatch, ApiHandler, SERVICE};
use meter::{Counts, Meter};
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
// Shares persist separately from inference grants, requests and responses.
const CLOUD: [&str; 4] = ["openai", "claude", "gemini", "grok"];
// The original OpenAI name keeps existing Vault grants usable.
fn slot(provider: &str) -> Result<&'static str> {
    match provider {
        "openai" => Ok("ai-model"),
        "claude" => Ok("ai-claude"),
        "gemini" => Ok("ai-gemini"),
        "grok" => Ok("ai-grok"),
        "local" => Ok("ai-loopback"),
        _ => Err(denied("Unknown model provider.")),
    }
}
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
        let mut station = Self::connection(v)?;
        station.model = label(v, "model", 160)?;
        Ok(station)
    }
    // Setup may connect a provider before a model has been chosen. An
    // empty model here is never inserted into the persistent catalog.
    fn connection(v: &Value) -> Result<Self> {
        let provider = label(v, "provider", 12)?;
        let origin = Self::provider_origin(&provider, v)?;
        Ok(Self {
            id: id()?,
            provider,
            model: String::new(),
            origin,
            version: String::new(),
            connected: true,
        })
    }
    fn provider_origin(provider: &str, v: &Value) -> Result<String> {
        Ok(match provider {
            "openai" => OPENAI.to_string(),
            "claude" => "https://api.anthropic.com".into(),
            "gemini" => "https://generativelanguage.googleapis.com".into(),
            "grok" => "https://api.x.ai".into(),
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
        })
    }
    fn route(&self, format: &str) -> &'static str {
        match (self.provider.as_str(), format) {
            ("openai", "responses") => "/v1/responses",
            ("claude", _) => "/v1/messages",
            ("gemini", _) => "/v1beta/openai/chat/completions",
            _ => "/v1/chat/completions",
        }
    }
    fn policy(&self) -> Value {
        let mut p = self.inference_policy();
        p["routes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"method":"GET","path":self.list_path()}));
        p
    }
    fn inference_policy(&self) -> Value {
        let mut routes = vec![json!({"method":"POST","path":self.route("chat")})];
        let (auth, label) = match self.provider.as_str() {
            "openai" => {
                routes.push(json!({"method":"POST","path":self.route("responses")}));
                ("bearer", "OpenAI model requests")
            }
            "claude" => ("x-api-key", "Claude model requests"),
            "gemini" => ("bearer", "Gemini model requests"),
            "grok" => ("bearer", "Grok model requests"),
            _ => ("none", "Local model requests"),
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
            // Existing inference-only grants are valid for inference until
            // the user approves discovery separately.
            && (p["routes"] == expected["routes"] || p["routes"] == self.inference_policy()["routes"] || self.native_api(reply).is_some())
            && p["delegated"] == true
    }
}
struct Setup {
    ticket: String,
    proposed: Station,
    upgrade_from: Option<String>,
    expires: u64,
}

// Grants disappear on user, provider connection, model or chain change.
// The principal here is the app stamped by Home, never an input string.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Scope {
    connection: String,
    provider: String,
    model: String,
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
            connection: station.id.clone(),
            provider: station.provider.clone(),
            model: station.model.clone(),
            purpose,
            format,
            tools: input.get("tools").is_some(),
            images: has_image(input),
        })
    }
    fn describe(&self) -> Value {
        json!({"app":self.app,"model":self.model,"provider":self.provider,"connection":self.connection,"purpose":self.purpose,"format":self.format,"tools":self.tools,"images":self.images})
    }
}
struct Grant {
    id: String,
    meter: Meter,
    limit: u32,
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
    scope: Scope,
    grant: String,
    expires: u64,
    task: Option<Task>,
}
#[derive(Default)]
struct Board {
    user: String,
    catalog: Catalog,
    observations: BTreeMap<String, metadata::Observations>,
    editing: bool,
    sharing: BTreeMap<String, Sharing>,
    declined: BTreeMap<String, u64>,
    grants: BTreeMap<Scope, Grant>,
    usage: BTreeMap<(String, String, String), Meter>,
    asks: BTreeMap<String, Pending>,
    jobs: BTreeMap<String, Job>,
    setup: Option<Setup>,
    apple_setup: Option<String>,
}
enum Accepted {
    Job(String),
    Prompt(String),
}
impl Board {
    // Remove only grants whose exact model or share has been withdrawn.
    fn sync(&mut self, catalog: Catalog) -> Vec<(String, String)> {
        if self.catalog == catalog {
            return Vec::new();
        }
        if catalog
            .models
            .iter()
            .any(|m| m.station.provider == apple::PROVIDER)
        {
            self.apple_setup = None;
        }
        let previous = std::mem::replace(&mut self.catalog, catalog);
        let active = self.invalidate(|s, catalog| {
            !catalog.permits(s) || catalog.get(&s.connection) != previous.get(&s.connection)
        });
        // A different app can choose its models while a prompt is open.
        // Invalidate only if this app now has a list or its choices changed.
        self.sharing.retain(|_, prompt| {
            self.catalog.shared(&prompt.app).next().is_none()
                && prompt.options.iter().all(|row| {
                    row["connection"].as_str().is_some_and(|key| {
                        self.catalog
                            .get(key)
                            .is_some_and(|s| previous.get(key) == Some(s))
                    })
                })
        });
        active
    }
    fn forget(&mut self, app: &str) -> Vec<(String, String)> {
        self.sharing.retain(|_, p| p.app != app);
        self.invalidate(|s, _| s.app == app)
    }
    fn invalidate(&mut self, remove: impl Fn(&Scope, &Catalog) -> bool) -> Vec<(String, String)> {
        self.grants.retain(|s, _| !remove(s, &self.catalog));
        self.asks.retain(|_, p| !remove(&p.scope, &self.catalog));
        let keys: Vec<_> = self
            .jobs
            .iter()
            .filter(|(_, j)| remove(&j.scope, &self.catalog))
            .map(|(k, _)| k.clone())
            .collect();
        let mut active = Vec::new();
        for key in keys {
            if let Some(job) = self.jobs.remove(&key) {
                self.charge(&job, None);
                if job.task.is_none() {
                    active.push((job.scope.provider, key));
                }
            }
        }
        active
    }
    fn cleanup(&mut self, who: &str, now: u64) {
        if self.user != who {
            *self = Self {
                user: who.to_string(),
                ..Default::default()
            };
        }
        let stale: Vec<_> = self
            .jobs
            .iter()
            .filter(|(_, j)| j.expires <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            if let Some(job) = self.jobs.remove(&key) {
                self.charge(&job, None);
            }
        }
        self.grants
            .retain(|_, g| g.expires > now && (g.remaining > 0 || g.refused || g.limit > 0));
        self.asks.retain(|_, p| p.expires > now);
        self.sharing.retain(|_, p| p.expires > now);
        self.declined.retain(|_, expires| *expires > now);
        if self.setup.as_ref().is_some_and(|s| s.expires <= now) {
            self.setup = None;
        }
    }
    fn station_for_job(&self, app: &str, key: &str) -> Result<Station> {
        let job = self
            .jobs
            .get(key)
            .filter(|j| j.scope.app == app)
            .ok_or_else(reject)?;
        self.catalog
            .get(&job.scope.connection)
            .cloned()
            .ok_or_else(reject)
    }
    fn submit(&mut self, app: String, request: String, now: u64) -> Result<Accepted> {
        if self.editing {
            return Err(reject());
        }
        let value = parse(&request)?;
        let station = self.catalog.select(&app, &value)?;
        let scope = Scope::new(app, &value, &station)?;
        let body = provider::payload(&value["input"], &station, &scope)?;
        let path = station.route(&scope.format);
        if let Some(g) = self.grants.get_mut(&scope) {
            if g.refused {
                return Err(Error::of(kind::DECLINED, "AI permission declined."));
            }
            let left = g.meter.left(g.limit)?;
            if g.remaining == 0 || g.expires <= now {
                return Err(denied("AI permission exhausted. Review app access in AI."));
            }
            if left.is_some() && self.jobs.values().any(|j| j.grant == g.id) {
                return Err(denied(
                    "Wait for the previous token-metered call to finish.",
                ));
            }
            let body = provider::cap(body, left)?;
            if self.jobs.len() >= 16
                || self
                    .jobs
                    .values()
                    .filter(|j| j.scope.app == scope.app)
                    .count()
                    >= 4
            {
                return Err(denied("Wait for a pending AI job to finish."));
            }
            let key = id()?;
            g.remaining -= 1;
            self.jobs.insert(
                key.clone(),
                Job {
                    scope,
                    grant: g.id.clone(),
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
        self.authorize(key, calls, seconds, 0, now)
    }
    fn authorize(
        &mut self,
        key: &str,
        calls: u32,
        seconds: u32,
        limit: u32,
        now: u64,
    ) -> Result<()> {
        if limit > 100_000_000
            || !matches!(calls, 0 | 1 | 12 | 72)
            || !matches!(seconds, 60 | 300 | 1800)
        {
            return Err(reject());
        }
        let expires = now + u64::from(seconds) * 1000;
        if limit != 0
            && self
                .asks
                .get(key)
                .is_some_and(|p| p.scope.provider == apple::PROVIDER)
        {
            return Err(denied(
                "Use call and time limits for Apple Intelligence. Token usage is unavailable.",
            ));
        }
        let ask = self.asks.remove(key).ok_or_else(reject)?;
        if ask.expires <= now || !self.catalog.permits(&ask.scope) {
            return Err(reject());
        }
        self.grants.insert(
            ask.scope,
            Grant {
                id: key.to_owned(),
                meter: Meter::default(),
                limit,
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
            .filter(|j| j.scope.app == app && j.expires > now)
            .ok_or_else(reject)?;
        let task = j.task.take();
        if task.is_some() {
            j.expires = now + 12 * MINUTE;
        }
        Ok(task)
    }
    fn charge(&mut self, job: &Job, counts: Option<Counts>) {
        if job.task.is_some() {
            return;
        } // Never dispatched.
        if let Some(g) = self
            .grants
            .get_mut(&job.scope)
            .filter(|g| g.id == job.grant)
        {
            g.meter.add(counts);
        }
        self.usage
            .entry((
                job.scope.app.clone(),
                job.scope.provider.clone(),
                job.scope.model.clone(),
            ))
            .or_default()
            .add(counts);
    }
    fn drop_job(&mut self, app: &str, key: &str) -> Result<bool> {
        self.finish(app, key, None)
    }
    fn finish(&mut self, app: &str, key: &str, counts: Option<Counts>) -> Result<bool> {
        if self.jobs.get(key).is_none_or(|j| j.scope.app != app) {
            return Err(reject());
        }
        let job = self.jobs.remove(key).ok_or_else(reject)?;
        self.charge(&job, counts);
        Ok(job.task.is_none())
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

async fn credential(provider: &str, mut request: Value) -> Result<Value> {
    request["name"] = json!(slot(provider)?);
    let reply = host::http_credential(request.to_string()).await?;
    serde_json::from_str(&reply).map_err(|_| denied("Invalid Supervisor response."))
}
async fn abort(provider: &str, id: &str) {
    // Native messaging cannot interrupt the system model. The removed
    // job cannot deliver its result when the outstanding call returns.
    if provider == apple::PROVIDER {
        return;
    }
    let _ = credential(provider, json!({"action":"cancel","job":id})).await;
}
async fn install(mut next: Station, status: &Value, upgrade_from: Option<&str>) -> Result<()> {
    if !next.matches(status) {
        return Err(denied("Vault did not approve this connection."));
    }
    next.version = label(status, "version", 160)?;
    edit(|catalog| {
        if next.model.is_empty() {
            catalog.bind(&next, upgrade_from)
        } else {
            catalog.add(next)
        }
    })
    .await
}
// Running the network operation in the requester's poll keeps the original
// page and its Home session at the root throughout the call. A timer or an
// application running in the background has no way to start inference.
async fn execute(app: &str, key: &str) -> Result<Value> {
    current().await?;
    let station = board(|b, _| b.station_for_job(app, key))?;
    let Some(task) = board(|b, now| b.take(app, key, now))? else {
        return Ok(json!({"state":"running"}));
    };
    let mut counts = None;
    let answer = if station.provider == apple::PROVIDER {
        apple::infer(&task.body).await
    } else {
        let request = json!({
            "action":"request","version":station.version,"method":"POST",
            "path":task.path,"body":task.body,"headers":{"Content-Type":"application/json"},"job":key
        });
        let reply = credential(&station.provider, request).await;
        // Provider error bodies may include submitted content or parts of a
        // bearer token. Never send those diagnostics to another application.
        reply
            .map_err(|_| denied("AI request unavailable. Check the active connection and Vault."))
            .and_then(|mut value| {
                let status = value["status"]
                    .as_u64()
                    .filter(|n| *n <= 599)
                    .ok_or_else(reject)? as u32;
                let Value::String(body) = value["body"].take() else {
                    return Err(reject());
                };
                let valid = provider::answer(status, body)?;
                let response: Value = serde_json::from_str(&valid).map_err(|_| reject())?;
                counts = Counts::read(&station.provider, &response);
                if station.provider == "claude" {
                    let normalized = anthropic::answer(response)?.to_string();
                    if normalized.len() > LIMIT {
                        return Err(denied("Model response exceeded 1 MiB."));
                    }
                    Ok(normalized)
                } else {
                    Ok(valid)
                }
            })
    };
    if current().await?.get(&station.id) != Some(&station) {
        return Err(reject());
    }
    board(|b, _| b.finish(app, key, counts))?;
    Ok(match answer {
        Ok(reply) => json!({"state":"done","reply":reply}),
        Err(e) => json!({"state":"failed","error":e.to_string()}),
    })
}
struct Ai;
impl ApiHandler for Ai {
    async fn cmd_help(&self) -> Result<Progress> {
        Ok(commands::help())
    }
    async fn cmd_models(&self) -> Result<Progress> {
        owner()?;
        Ok(commands::models(&current().await?))
    }
    async fn cmd_share(&self, app: String, model: String) -> Result<Progress> {
        commands::sharing(app, model, true).await
    }
    async fn cmd_unshare(&self, app: String, model: String) -> Result<Progress> {
        commands::sharing(app, model, false).await
    }
    async fn cmd_connect(
        &self,
        provider: String,
        model: String,
        origin: Option<String>,
    ) -> Result<Progress> {
        commands::connect(provider, model, origin).await
    }
    async fn cmd_disconnect(&self, provider: String) -> Result<Progress> {
        commands::disconnect(provider).await
    }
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
        catalog::available(&agent()?, false).await
    }
    async fn models(&self) -> Result<String> {
        catalog::available(&agent()?, true).await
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
        let provider = board(|b, _| Ok(b.station_for_job(&app, &id)?.provider))?;
        if board(|b, _| b.drop_job(&app, &id))? {
            abort(&provider, &id).await;
        }
        Ok(())
    }
    async fn find_models(&self, requirements: String) -> Result<String> {
        let app = agent()?;
        metadata::filter(&catalog::available(&app, false).await?, &requirements)
    }
    async fn list_models(&self, provider: String) -> Result<String> {
        owner()?;
        discovery::list(&provider).await
    }
    async fn add_models(&self, config: String) -> Result<()> {
        owner()?;
        discovery::add(&parse(&config)?).await
    }
    async fn connect(&self, config: String) -> Result<String> {
        owner()?;
        let v = parse(&config)?;
        if v["provider"] == apple::PROVIDER {
            return apple::connect(&v).await;
        }
        let next = if v.get("model").is_some() {
            Station::from_config(&v)?
        } else {
            Station::connection(&v)?
        };
        if v["reuse"] == true {
            let status = credential(&next.provider, json!({"action":"status"})).await?;
            install(next, &status, None).await?;
            return Ok(json!({"ready":true}).to_string());
        }
        let ticket = id()?;
        let local_api = v["localApi"].as_str().unwrap_or("compatible");
        let mut request =
            json!({"action":"setup","ticket":ticket,"policy":next.setup_policy(local_api)?});
        let upgrade_from = if v["upgrade"] == true {
            let state = credential(&next.provider, json!({"action":"status"})).await?;
            if !next.model.is_empty() || !next.matches(&state) || next.listing_allowed(&state) {
                return Err(denied("This connection changed. Refresh your models."));
            }
            request["reuse"] = json!(true);
            Some(label(&state, "version", 160)?)
        } else {
            None
        };
        let result = credential(&next.provider, request).await?;
        if result["pending"] == true {
            board(|b, now| {
                b.setup = Some(Setup {
                    ticket,
                    proposed: next,
                    upgrade_from,
                    expires: now + 5 * MINUTE,
                });
                Ok(())
            })?;
            return Ok(json!({"pending":true}).to_string());
        }
        install(next, &result, upgrade_from.as_deref()).await?;
        Ok(json!({"ready":true}).to_string())
    }
    async fn settings(&self) -> Result<String> {
        owner()?;
        let token = board(|b, _| {
            Ok(b.setup
                .as_ref()
                .map(|p| (p.ticket.clone(), p.proposed.provider.clone())))
        })?;
        let mut setup_provider = None;
        if let Some((ticket, provider)) = token {
            let result = credential(&provider, json!({"action":"status","ticket":ticket})).await;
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
                install(setup.proposed, &status, setup.upgrade_from.as_deref()).await?;
                setup_provider = Some(provider);
            }
        }
        let all = current().await?;
        let mut states = BTreeMap::new();
        let mut saved = vec![];
        let mut discovery = json!({});
        let mut origins = json!({});
        for provider in CLOUD.into_iter().chain(["local"]) {
            let state = credential(provider, json!({"action":"status"})).await?;
            if let Ok(s) = Station::saved_connection(provider, &state) {
                saved.push(provider);
                origins[provider] = json!(s.origin);
                if s.listing_allowed(&state) {
                    discovery[provider] = json!({"origin":s.origin,"version":s.version});
                    if provider == "local" {
                        discovery[provider]["localApi"] =
                            json!(s.native_api(&state).unwrap_or("compatible"));
                    }
                }
            }
            states.insert(provider, state);
        }
        if let Some(version) = apple::version(&all)? {
            saved.push(apple::PROVIDER);
            origins[apple::PROVIDER] = json!(apple::ORIGIN);
            discovery[apple::PROVIDER] = json!({"origin":apple::ORIGIN,"version":version});
            states.insert(apple::PROVIDER, Value::Null);
        }
        let facts = metadata::read().await?;
        let models: Vec<_> = all
            .models
            .iter()
            .map(|m| {
                let s = &m.station;
                let mut row = catalog::describe(s, &states[s.provider.as_str()], true);
                metadata::annotate(&mut row, s, &facts);
                row["apps"] = json!(m.apps);
                row
            })
            .collect();
        let mut result = models
            .last()
            .cloned()
            .unwrap_or_else(|| json!({"ready":false}));
        result["models"] = json!(models);
        result["savedProviders"] = json!(saved);
        result["savedOrigins"] = origins;
        result["discovery"] = discovery;
        result["setupProvider"] = json!(setup_provider);
        Ok(result.to_string())
    }
    async fn disconnect(&self, station: String) -> Result<()> {
        owner()?;
        edit(|catalog| {
            let m = catalog
                .models
                .iter_mut()
                .find(|m| m.station.id == station)
                .ok_or_else(reject)?;
            m.station.connected = false;
            m.station.id = id()?;
            m.apps.clear();
            Ok(())
        })
        .await
    }
    async fn remove_model(&self, station: String) -> Result<()> {
        owner()?;
        edit(|catalog| {
            if catalog.get(&station).is_none() {
                return Err(reject());
            }
            catalog.models.retain(|m| m.station.id != station);
            Ok(())
        })
        .await
    }
    async fn forget(&self) -> Result<()> {
        owner()?;
        let selected = current().await?.models.pop().ok_or_else(reject)?;
        self.forget_provider(selected.station.provider).await
    }
    async fn forget_provider(&self, provider: String) -> Result<()> {
        owner()?;
        if provider != apple::PROVIDER {
            credential(&provider, json!({"action":"forget"})).await?;
        } else {
            board(|b, _| {
                b.apple_setup = None;
                Ok(())
            })?;
        }
        board(|b, _| {
            b.observations.remove(&provider);
            Ok(())
        })?;
        edit(|catalog| {
            catalog.models.retain(|m| m.station.provider != provider);
            Ok(())
        })
        .await
    }
    async fn share(&self, app: String, connections: String) -> Result<()> {
        owner()?;
        let ids = catalog::selected(&connections)?;
        edit(|catalog| catalog.set_share(&app, &ids)).await
    }
    async fn decide_share(&self, id: String, connections: String) -> Result<()> {
        owner()?;
        let ids = catalog::selected(&connections)?;
        let app = board(|b, now| {
            let ask = b.sharing.get(&id).ok_or_else(reject)?;
            if ids
                .iter()
                .any(|key| !ask.options.iter().any(|m| m["connection"] == *key))
            {
                return Err(reject());
            }
            let app = ask.app.clone();
            if ids.is_empty() {
                b.declined.insert(app.clone(), now + MINUTE);
                b.sharing.remove(&id);
            }
            Ok(app)
        })?;
        if !ids.is_empty() {
            edit(|catalog| {
                if catalog.shared(&app).next().is_some() {
                    return Err(reject());
                }
                catalog.set_share(&app, &ids)
            })
            .await?;
        }
        host::dismiss(id).await
    }
    async fn request(&self, id: String) -> Result<String> {
        owner()?;
        let facts = metadata::read().await?;
        board(|b, _| {
            if let Some(share) = b.sharing.get(&id) {
                return Ok(json!({"kind":"share","scope":{"app":share.app},"user":b.user,"models":share.options}).to_string());
            }
            let pending = b.asks.get(&id).ok_or_else(reject)?;
            let station = b
                .catalog
                .get(&pending.scope.connection)
                .ok_or_else(reject)?;
            let mut connection = station.config();
            metadata::annotate(&mut connection, station, &facts);
            Ok(json!({"scope":pending.scope.describe(),"user":b.user,"bytes":pending.bytes,"connection":connection}).to_string())
        })
    }
    async fn decide(&self, id: String, calls: u32, seconds: u32) -> Result<()> {
        owner()?;
        board(|b, now| b.decide(&id, calls, seconds, now))?;
        host::dismiss(id).await
    }
    async fn decide_tokens(&self, id: String, calls: u32, seconds: u32, tokens: u32) -> Result<()> {
        owner()?;
        if tokens == 0 {
            return Err(denied("Set a positive token budget."));
        }
        board(|b, now| b.authorize(&id, calls, seconds, tokens, now))?;
        host::dismiss(id).await
    }
    async fn grants(&self) -> Result<String> {
        owner()?;
        board(|b, _| {
            let rows = b
                .grants
                .iter()
                .map(|(scope, g)| {
                    let mut row = g.meter.fields();
                    row["scope"] = scope.describe();
                    row["remaining"] = json!(g.remaining);
                    row["expires"] = json!(g.expires);
                    row["refused"] = json!(g.refused);
                    row["tokenLimit"] = json!(g.limit);
                    row["busy"] = json!(b.jobs.values().any(|j| j.grant == g.id));
                    row
                })
                .collect::<Vec<_>>();
            Ok(json!(rows).to_string())
        })
    }
    async fn usage(&self) -> Result<String> {
        owner()?;
        board(|b, _| {
            let rows = b
                .usage
                .iter()
                .map(|((app, provider, model), meter)| {
                    let mut row = meter.fields();
                    row["app"] = json!(app);
                    row["provider"] = json!(provider);
                    row["model"] = json!(model);
                    row
                })
                .collect::<Vec<_>>();
            Ok(json!(rows).to_string())
        })
    }
    async fn revoke(&self, app: String) -> Result<()> {
        owner()?;
        for (provider, key) in board(|b, _| Ok(b.forget(&app)))? {
            abort(&provider, &key).await;
        }
        Ok(())
    }
}

pcp::export! {
    interfaces:[api::Tag],
    tables:[Station,Catalog,ModelFacts],
    dispatch:|m:pcp::Incoming| async move { api_dispatch(&Ai,&m.method,&m.body).await },
}

#[cfg(test)]
mod tests;
