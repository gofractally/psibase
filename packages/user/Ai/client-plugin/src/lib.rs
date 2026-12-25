//! Inference broker for installed applications in Home.
//!
//! The provider connection belongs to an open @ai view. The client plugin
//! receives neither provider credentials nor a credential-bearing URL.
//! Nothing here uses a chain table, server storage or a signing key.
use ai_client_api::{api, api_dispatch, ApiHandler, SERVICE};
use psibase_client_plugin::{self as pcp, envelope, host, kind, Error, Result, Signal};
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

struct Station {
    id: String,
    provider: String,
    model: String,
    deadline: u64,
    seen: u64,
    remaining: u32,
}
impl Station {
    fn active(&self, now: u64) -> bool {
        self.seen + MINUTE > now && self.deadline > now
    }
    fn config(&self) -> Value {
        let mut formats = vec!["chat"];
        if self.provider == "openai" {
            formats.push("responses");
        }
        json!({"ready":self.remaining>0,"provider":self.provider,"model":self.model,
            "formats":formats,"remaining":self.remaining,"expires":self.deadline})
    }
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
enum State {
    Queued(String),
    Running,
    Done(String),
    Failed(String),
}
struct Job {
    app: String,
    order: u32,
    expires: u64,
    state: State,
}
#[derive(Default)]
struct Board {
    user: String,
    station: Option<Station>,
    grants: BTreeMap<Scope, Grant>,
    asks: BTreeMap<String, Pending>,
    jobs: BTreeMap<String, Job>,
}
enum Accepted {
    Job(String),
    Prompt(String),
}
impl Board {
    // A connection never inherits any approval, including when reconnecting
    // to the same provider with a different model or billing account.
    fn connect(&mut self, station: Station) {
        *self = Self {
            user: self.user.clone(),
            station: Some(station),
            ..Self::default()
        };
    }
    fn forget(&mut self, app: &str) {
        self.grants.retain(|s, _| s.app != app);
        self.asks.retain(|_, p| p.scope.app != app);
        self.jobs.retain(|_, j| j.app != app);
    }
    fn cleanup(&mut self, who: &str, now: u64) {
        if self.user != who || self.station.as_ref().is_some_and(|s| !s.active(now)) {
            *self = Self {
                user: who.to_string(),
                ..Default::default()
            };
        }
        self.jobs.retain(|_, j| j.expires > now);
        self.grants
            .retain(|_, g| g.expires > now && (g.remaining > 0 || g.refused));
        self.asks.retain(|_, p| p.expires > now);
    }
    fn provider(&self) -> Result<&Station> {
        self.station
            .as_ref()
            .ok_or_else(|| denied("Open AI in Home, connect a model and keep its tab open."))
    }
    fn station(&self, id: &str) -> Result<()> {
        if self.provider()?.id != id {
            return Err(reject());
        }
        Ok(())
    }
    fn submit(&mut self, app: String, request: String, now: u64) -> Result<Accepted> {
        let station = self.provider()?;
        if station.remaining == 0 {
            return Err(denied("The AI connection has used its call budget."));
        }
        let scope = Scope::new(app, &parse(&request)?, station)?;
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
            let station = self.station.as_mut().unwrap();
            station.remaining -= 1;
            self.jobs.insert(
                key.clone(),
                Job {
                    app: scope.app,
                    order: 72 - station.remaining,
                    // Time in the queue counts against the approval. A request
                    // already sent can still finish after the grant expires.
                    expires: g.expires.min(now + 12 * MINUTE),
                    state: State::Queued(request),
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
                bytes: request.len(),
            },
        );
        Ok(Accepted::Prompt(key))
    }
    fn decide(&mut self, key: &str, calls: u32, seconds: u32, now: u64) -> Result<()> {
        if !matches!(calls, 0 | 1 | 12 | 72) || !matches!(seconds, 60 | 300 | 1800) {
            return Err(reject());
        }
        let expires = self
            .provider()?
            .deadline
            .min(now + u64::from(seconds) * 1000);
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
    fn result(&mut self, app: &str, key: &str) -> Result<Value> {
        let job = self
            .jobs
            .get(key)
            .filter(|j| j.app == app)
            .ok_or_else(reject)?;
        let v = match &job.state {
            State::Queued(_) => return Ok(json!({"state":"queued"})),
            State::Running => return Ok(json!({"state":"running"})),
            State::Done(reply) => json!({"state":"done","reply":reply}),
            State::Failed(error) => json!({"state":"failed","error":error}),
        };
        self.jobs.remove(key);
        Ok(v)
    }
    fn next(&mut self, key: &str, now: u64) -> Result<Value> {
        self.station(key)?;
        let station = self.station.as_mut().unwrap();
        station.seen = now;
        let mut v = station.config();
        if let Some((id, _)) = self
            .jobs
            .iter()
            .find(|(_, j)| matches!(j.state, State::Running))
        {
            v["running"] = json!(id);
        } else if let Some((id, j)) = self
            .jobs
            .iter_mut()
            .filter(|(_, j)| matches!(j.state, State::Queued(_)))
            .min_by_key(|(_, j)| j.order)
        {
            if let State::Queued(request) = std::mem::replace(&mut j.state, State::Running) {
                j.expires = now + 12 * MINUTE;
                v["job"] = json!({"id":id,"app":j.app,"request":request});
            }
        }
        Ok(v)
    }
    fn complete(
        &mut self,
        station: &str,
        id: &str,
        answer: String,
        failed: bool,
        now: u64,
    ) -> Result<()> {
        self.station(station)?;
        let job = self
            .jobs
            .get_mut(id)
            .filter(|j| matches!(j.state, State::Running))
            .ok_or_else(reject)?;
        job.state = if answer.len() > LIMIT {
            State::Failed("Model response exceeded 1 MiB.".into())
        } else if failed {
            State::Failed(answer.chars().take(240).collect())
        } else {
            State::Done(answer)
        };
        job.expires = now + 2 * MINUTE;
        Ok(())
    }
}
thread_local! {
    static BOARD:RefCell<Board>=RefCell::new(Board::default());
    static CHANGE:Signal=Signal::default();
}
fn changed() {
    CHANGE.with(Signal::notify_all);
}
fn board<T>(f: impl FnOnce(&mut Board, u64) -> Result<T>) -> Result<T> {
    let who = user()?;
    BOARD.with(|state| {
        let mut b = state.borrow_mut();
        let now = pcp::now_ms();
        let count = b.jobs.len();
        b.cleanup(&who, now);
        let expired = count != b.jobs.len();
        let result = f(&mut b, now);
        drop(b);
        if expired {
            changed();
        }
        result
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
        changed();
        Ok(())
    }
    async fn status(&self) -> Result<String> {
        agent()?;
        board(|b, _| {
            Ok(b.station
                .as_ref()
                .map(Station::config)
                .unwrap_or_else(|| json!({"ready":false}))
                .to_string())
        })
    }
    async fn submit(&self, request: String) -> Result<String> {
        let app = agent()?;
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
        loop {
            let wait = CHANGE.with(Signal::wait);
            let value = board(|b, _| b.result(&app, &key))?;
            if let Some(reply) = value["reply"].as_str() {
                return Ok(reply.into());
            }
            if let Some(message) = value["error"].as_str() {
                return Err(Error::new(message));
            }
            wait.await;
        }
    }
    async fn poll(&self, id: String) -> Result<String> {
        let app = agent()?;
        board(|b, _| Ok(b.result(&app, &id)?.to_string()))
    }
    async fn cancel(&self, id: String) -> Result<()> {
        let app = agent()?;
        board(|b, _| {
            if b.jobs.get(&id).is_none_or(|j| j.app != app) {
                return Err(reject());
            }
            b.jobs.remove(&id);
            Ok(())
        })?;
        changed();
        Ok(())
    }
    async fn connect(&self, config: String) -> Result<String> {
        owner()?;
        let v = parse(&config)?;
        let provider = label(&v, "provider", 12)?;
        let model = label(&v, "model", 160)?;
        if !matches!(provider.as_str(), "local" | "openai") {
            return Err(reject());
        }
        let remaining = v["remaining"]
            .as_u64()
            .filter(|n| (1..=72).contains(n))
            .ok_or_else(reject)? as u32;
        let key = id()?;
        board(|b, now| {
            let deadline = v["expires"]
                .as_u64()
                .filter(|t| *t > now)
                .ok_or_else(reject)?
                .min(now + 30 * MINUTE);
            b.connect(Station {
                id: key.clone(),
                provider,
                model,
                remaining,
                deadline,
                seen: now,
            });
            Ok(())
        })?;
        changed();
        Ok(key)
    }
    async fn disconnect(&self, station: String) -> Result<()> {
        owner()?;
        board(|b, _| {
            b.station(&station)?;
            *b = Board::default();
            Ok(())
        })?;
        changed();
        Ok(())
    }
    async fn next(&self, station: String) -> Result<String> {
        owner()?;
        board(|b, now| Ok(b.next(&station, now)?.to_string()))
    }
    async fn complete(
        &self,
        station: String,
        id: String,
        answer: String,
        failed: bool,
    ) -> Result<()> {
        owner()?;
        board(|b, now| b.complete(&station, &id, answer, failed, now))?;
        changed();
        Ok(())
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
        board(|b, _| {
            b.forget(&app);
            Ok(())
        })?;
        changed();
        Ok(())
    }
}

pcp::export! {
    interfaces:[api::Tag],
    tables:[],
    dispatch:|m:pcp::Incoming| async move { api_dispatch(&Ai,&m.method,&m.body).await },
}

#[cfg(test)]
mod tests;
