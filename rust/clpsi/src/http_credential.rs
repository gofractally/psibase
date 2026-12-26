//! Host-only credential bridge for the installed AI and GitHub plugins.
//! Session-scoped grants live exclusively in the unlocked vault process.
//! This is deliberately separate from app storage, app_open and host.outside.
use super::{Asker, Driver, HostCall, Kind, Msg, OK};
use crate::config::{Home, Session};
use crate::handoff::{random, Wiped};
use anyhow::{anyhow, bail, ensure, Result};
use psio::{PsszPack, PsszUnpack};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

const DENIED: &str = "HTTP connection unavailable or outside approved scope";
const LIMIT: usize = 12 << 20;
const MAX_CALLS: u32 = 100;
const LIFETIME: u64 = 60 * 60 * 1000;
const GH: &str = "https://api.github.com";
const ACCOUNT: &str = "github-account";

fn check(valid: bool) -> Result<()> {
    ensure!(valid, DENIED);
    Ok(())
}
fn hex(value: &[u8]) -> String {
    value.iter().map(|b| format!("{b:02x}")).collect()
}
fn id(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn repo_name(s: &str) -> bool {
    let Some((owner, repo)) = s.split_once('/') else {
        return false;
    };
    let lower = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    (1..=39).contains(&owner.len())
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner.bytes().all(|b| lower(b) || b == b'-')
        && (1..=100).contains(&repo.len())
        && !matches!(repo, "." | "..")
        && repo.bytes().all(|b| lower(b) || b"._-".contains(&b))
        && !s.contains("github_pat_")
}
fn loopback(origin: &str) -> bool {
    origin
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| origin.strip_prefix("http://localhost:"))
        .is_some_and(|s| s.parse::<u16>().is_ok_and(|p| p != 0 && p.to_string() == s))
}

// The temporary grant is bound to the precise login, chain, account and owning module.
#[derive(Clone, PartialEq, Eq, PsszPack, PsszUnpack)]
struct Scope {
    account: String,
    chain: String,
    login: [u8; 32],
    app: String,
    module: [u8; 32],
    name: String,
}
impl Scope {
    fn active(&self, home: &Home) -> Result<()> {
        let s = Session::load(home);
        let token = s
            .token
            .filter(|t| !t.is_empty())
            .ok_or_else(|| anyhow!(DENIED))?;
        check(
            !self.account.is_empty()
                && !self.chain.is_empty()
                && s.user.as_deref() == Some(self.account.as_str())
                && s.chain.as_deref() == Some(self.chain.as_str())
                && self.login == <[u8; 32]>::from(Sha256::digest(token.as_bytes())),
        )
    }
    fn permitted(&self) -> bool {
        match self.app.as_str() {
            "ai" => matches!(
                self.name.as_str(),
                "ai-model" | "ai-claude" | "ai-gemini" | "ai-grok" | "ai-loopback"
            ),
            "github" => {
                self.name == ACCOUNT || self.name.strip_prefix("github-").is_some_and(|s| id(s, 56))
            }
            _ => false,
        }
    }
}

// No provider JSON is placed inside the vault's PSSZ messages. Reconstruct
// the closed policy on both sides from the minimal typed fields below.
#[derive(Clone, Default, PsszPack, PsszUnpack)]
struct Target {
    origin: String,
    repo: String,
}
impl Target {
    fn policy(&self, scope: &Scope) -> Result<Value> {
        check(scope.permitted())?;
        let name = scope.name.as_str();
        if scope.app == "github" {
            check(self.origin == GH)?;
            let mut routes = Vec::new();
            let base = if name == ACCOUNT {
                check(self.repo.is_empty())?;
                routes.push(json!({"method":"GET","path":"/user/repos"}));
                "/repos/:owner/:repo".to_string()
            } else {
                let digest = Sha256::digest(format!("github/repo/v1\n{}", self.repo).as_bytes());
                check(repo_name(&self.repo) && name == format!("github-{}", hex(&digest[..28])))?;
                format!("/repos/{}", self.repo)
            };
            routes.push(json!({"method":"GET","path":base}));
            for suffix in [
                "branches",
                "commits",
                "compare",
                "git/ref/heads",
                "git/commits",
                "git/trees",
                "git/blobs",
            ] {
                routes
                    .push(json!({"method":"GET","path":format!("{base}/{suffix}"),"prefix":true}));
            }
            routes.push(json!({"method":"GET","path":"/user"}));
            return Ok(
                json!({"label":"Read GitHub repositories and profile","origin":GH,"auth":"bearer","delegated":true,"routes":routes}),
            );
        }
        let (origin, auth, path) = match name {
            "ai-model" => ("https://api.openai.com", "bearer", "/v1/chat/completions"),
            "ai-gemini" => (
                "https://generativelanguage.googleapis.com",
                "bearer",
                "/v1beta/openai/chat/completions",
            ),
            "ai-claude" => ("https://api.anthropic.com", "x-api-key", "/v1/messages"),
            "ai-grok" => ("https://api.x.ai", "bearer", "/v1/chat/completions"),
            "ai-loopback" if loopback(&self.origin) => {
                (self.origin.as_str(), "none", "/v1/chat/completions")
            }
            _ => bail!(DENIED),
        };
        check(self.origin == origin && self.repo.is_empty())?;
        let mut routes = vec![json!({"method":"POST","path":path})];
        if name == "ai-model" {
            routes.push(json!({"method":"POST","path":"/v1/responses"}));
        }
        routes.push(json!({"method":"GET","path": if name=="ai-gemini" {"/v1beta/openai/models"} else {"/v1/models"}}));
        Ok(
            json!({"label":"AI model requests and discovery","origin":origin,"auth":auth,"delegated":true,"routes":routes}),
        )
    }

    fn approved(scope: &Scope, proposal: &Value) -> Result<Self> {
        let mut target = Target {
            origin: proposal["origin"].as_str().unwrap_or_default().to_owned(),
            repo: String::new(),
        };
        if scope.app == "github" && scope.name != ACCOUNT {
            target.repo = proposal["routes"][0]["path"]
                .as_str()
                .and_then(|p| p.strip_prefix("/repos/"))
                .unwrap_or_default()
                .to_owned();
        }
        let expected = target.policy(scope)?;
        check(
            proposal.as_object().is_some_and(|o| o.len() == 5)
                && proposal["label"].is_string()
                && ["origin", "auth", "delegated", "routes"]
                    .iter()
                    .all(|k| proposal[*k] == expected[*k]),
        )?;
        Ok(target)
    }

    fn valid_secret(&self, s: &str) -> bool {
        if self.origin == GH {
            s.strip_prefix("github_pat_").is_some_and(|t| {
                (1..=256).contains(&t.len())
                    && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        } else if loopback(&self.origin) {
            s.is_empty()
        } else {
            (1..=4096).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
        }
    }

    fn authorize(&self, scope: &Scope, caller: &str, method: &str, path: &str) -> Result<()> {
        let policy = self.policy(scope)?;
        check(
            path.len() <= 4096
                && path.starts_with('/')
                && !path.contains(['#', '\\'])
                && path.bytes().all(|b| b.is_ascii_graphic()),
        )?;
        let full = format!("{}{path}", self.origin);
        let url = url::Url::parse(&full).map_err(|_| anyhow!(DENIED))?;
        check(url.as_str() == full && url.origin().ascii_serialization() == self.origin)?;
        if scope.app == "github" {
            check(caller == "github" && method == "GET" && github_read(&self.repo, path))?;
        } else {
            let (route, query) = path
                .split_once('?')
                .map_or((path, None), |(a, b)| (a, Some(b)));
            check(
                (method == "POST" && caller == "pside" && query.is_none())
                    || (method == "GET" && caller == "ai" && query.is_none_or(cursor)),
            )?;
            check(
                policy["routes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["method"] == method && r["path"] == route),
            )?;
        }
        Ok(())
    }
}

fn cursor(query: &str) -> bool {
    let Some(value) = query
        .strip_prefix("after=")
        .or_else(|| query.strip_prefix("after_id="))
    else {
        return false;
    };
    let mut b = value.bytes();
    if value.is_empty() {
        return false;
    }
    while let Some(c) = b.next() {
        if c == b'%' {
            if !(0..2).all(|_| b.next().is_some_and(|x| x.is_ascii_hexdigit())) {
                return false;
            }
        } else if !c.is_ascii_alphanumeric() && !b"-._~".contains(&c) {
            return false;
        }
    }
    true
}
fn branch(path: &str) -> bool {
    let mut bytes = path.as_bytes();
    let mut decoded = Vec::new();
    while let Some((&b, rest)) = bytes.split_first() {
        if b == b'%' {
            let Some(Ok(hex)) = rest.get(..2).map(std::str::from_utf8) else {
                return false;
            };
            let Ok(c) = u8::from_str_radix(hex, 16) else {
                return false;
            };
            if c == b'\\' || c == b'.' || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return false;
            }
            decoded.push(c);
            bytes = &rest[2..];
        } else {
            decoded.push(b);
            bytes = rest;
        }
    }
    let Ok(s) = std::str::from_utf8(&decoded) else {
        return false;
    };
    !s.is_empty()
        && s.len() <= 1024
        && !s.contains("..")
        && !s.contains("@{")
        && !s.ends_with('.')
        && !s.to_ascii_lowercase().contains("github_pat_")
        && s.split('/')
            .all(|seg| !seg.is_empty() && !seg.starts_with('.') && !seg.ends_with(".lock"))
        && !s.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || "~^:?*[\\#%;".contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}
fn github_read(limit: &str, path: &str) -> bool {
    let page = |p: &str| {
        !p.starts_with('0') && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u32>().is_ok()
    };
    if path == "/user" {
        return true;
    }
    if let Some(n) = path
        .strip_prefix("/user/repos?per_page=100&page=")
        .and_then(|s| s.strip_suffix("&sort=full_name&direction=asc"))
    {
        return limit.is_empty() && page(n);
    }
    let Some((owner, tail)) = path.strip_prefix("/repos/").and_then(|s| s.split_once('/')) else {
        return false;
    };
    let (name, rest) = tail
        .split_once('/')
        .map_or((tail, None), |(a, b)| (a, Some(b)));
    let repo = format!("{owner}/{name}");
    if !repo_name(&repo) || (!limit.is_empty() && repo != limit) {
        return false;
    }
    let Some(rest) = rest else { return true };
    if let Some(n) = rest.strip_prefix("branches?per_page=100&page=") {
        return page(n);
    }
    if let Some((sha, n)) = rest
        .strip_prefix("commits?sha=")
        .and_then(|s| s.split_once("&per_page=30&page="))
    {
        return id(sha, 40) && page(n);
    }
    if let Some((l, r)) = rest
        .strip_prefix("compare/")
        .and_then(|s| s.strip_suffix("?per_page=1"))
        .and_then(|s| s.split_once("..."))
    {
        return id(l, 40) && id(r, 40);
    }
    if let Some(s) = rest.strip_prefix("git/trees/") {
        return id(s.strip_suffix("?recursive=1").unwrap_or(s), 40);
    }
    if let Some(s) = rest
        .strip_prefix("git/blobs/")
        .or_else(|| rest.strip_prefix("git/commits/"))
    {
        return id(s, 40);
    }
    rest.strip_prefix("branches/")
        .or_else(|| rest.strip_prefix("git/ref/heads/"))
        .is_some_and(branch)
}

#[derive(PsszPack, PsszUnpack)]
struct VaultOp {
    scope: Scope,
    caller: String,
    action: String,
    target: Target,
    version: String,
    method: String,
    path: String,
}
#[derive(Clone, Default, PsszPack, PsszUnpack)]
struct Public {
    version: String,
    target: Target,
    expires: u64,
    left: u32,
    gh_once: bool,
}
impl Public {
    fn state(&self, now: u64) -> &'static str {
        if self.version.is_empty() {
            "missing"
        } else if self.expires <= now {
            "expired"
        } else if self.left == 0 {
            "exhausted"
        } else {
            "ready"
        }
    }
    fn status(&self, scope: &Scope) -> Result<String> {
        let state = self.state(super::now_ms());
        let mut result = json!({"ready":state=="ready","state":state,"pending":false});
        if !self.version.is_empty() {
            result["policy"] = self.target.policy(scope)?;
            result["policy"]["maxCalls"] = json!(if self.gh_once { 1 } else { MAX_CALLS });
            result["policy"]["expires"] = json!(self.expires);
            result["version"] = json!(self.version);
            result["remaining"] = json!(self.left);
        }
        Ok(result.to_string())
    }
}
struct Grant {
    scope: Scope,
    secret: Wiped,
    info: Public,
}
#[derive(Default)]
pub(crate) struct Grants(Vec<Grant>);
impl Grants {
    // Only called from vaultd's serialized unlocked branch. A lock drops all
    // grants. No token or API grant is persisted as application data or on disk.
    pub(crate) fn apply(
        &mut self,
        home: &Home,
        bytes: &[u8],
        token: &str,
    ) -> Result<(Vec<u8>, String)> {
        check(bytes.len() <= 8192)?;
        let op = psio::from_pssz::<VaultOp>(bytes).map_err(|_| anyhow!(DENIED))?;
        op.scope.active(home)?;
        let (info, secret) = self.operation(op, token, super::now_ms())?;
        Ok((psio::to_pssz(&info), secret))
    }
    fn operation(&mut self, op: VaultOp, token: &str, now: u64) -> Result<(Public, String)> {
        let owner = op.caller == op.scope.app;
        check(op.scope.permitted() && (owner || op.caller == "pside" && op.scope.app == "ai"))?;
        self.0.retain(|x| {
            x.scope.login == op.scope.login
                && x.scope.chain == op.scope.chain
                && x.scope.account == op.scope.account
        });
        let same_slot = |x: &Grant| x.scope.name == op.scope.name && x.scope.app == op.scope.app;
        match op.action.as_str() {
            "setup" | "gh-once" if owner => {
                let once = op.action == "gh-once";
                op.target.policy(&op.scope)?;
                if once {
                    // No credential enters Vault. Only an unspent permission
                    // for one exact endpoint can be exchanged by the host.
                    check(
                        op.scope.app == "github" && !op.target.repo.is_empty() && token.is_empty(),
                    )?;
                    ensure!(
                        !self
                            .0
                            .iter()
                            .any(|g| same_slot(g) && g.info.state(now) == "ready"),
                        "A GitHub connection is already active for this repository."
                    );
                } else {
                    check(op.target.valid_secret(token))?;
                }
                let info = Public {
                    version: hex(&random(16)?),
                    target: op.target,
                    expires: now + if once { 60_000 } else { LIFETIME },
                    left: if once { 1 } else { MAX_CALLS },
                    gh_once: once,
                };
                self.0
                    .retain(|x| !same_slot(x) && x.info.state(now) == "ready");
                check(self.0.len() < 64)?;
                self.0.push(Grant {
                    scope: op.scope,
                    secret: Wiped::of(token.to_owned()),
                    info: info.clone(),
                });
                Ok((info, String::new()))
            }
            "forget" if owner => {
                self.0.retain(|x| !same_slot(x));
                Ok((Public::default(), String::new()))
            }
            "status" => {
                let info = self
                    .0
                    .iter()
                    .find(|x| x.scope == op.scope)
                    .map(|x| x.info.clone())
                    .unwrap_or_default();
                Ok((info, String::new()))
            }
            "request" => {
                let grant = self
                    .0
                    .iter_mut()
                    .find(|x| x.scope == op.scope)
                    .ok_or_else(|| anyhow!(DENIED))?;
                check(grant.info.state(now) == "ready" && grant.info.version == op.version)?;
                grant
                    .info
                    .target
                    .authorize(&op.scope, &op.caller, &op.method, &op.path)?;
                if grant.info.gh_once {
                    check(
                        op.method == "GET"
                            && op.path == format!("/repos/{}", grant.info.target.repo),
                    )?;
                }
                grant.info.left -= 1;
                // Private same-program port to the transport only, never to the plugin.
                Ok((grant.info.clone(), grant.secret.as_str().to_owned()))
            }
            _ => bail!(DENIED),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    action: String,
    name: String,
    #[serde(default)]
    ticket: String,
    #[serde(default)]
    policy: Value,
    #[serde(default)]
    job: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: String,
}
impl Input {
    fn validate(&self) -> Result<()> {
        check(self.body.len() <= LIMIT && (self.method != "GET" || self.body.is_empty()))?;
        let mut seen = Vec::new();
        for (name, v) in &self.headers {
            let name = name.to_ascii_lowercase();
            check(
                !seen.contains(&name)
                    && (1..=256).contains(&v.len())
                    && v.bytes().all(|b| b == b' ' || b.is_ascii_graphic()),
            )?;
            check(match name.as_str() {
                "accept" | "x-github-api-version" | "anthropic-version" => true,
                "content-type" => v.eq_ignore_ascii_case("application/json"),
                _ => false,
            })?;
            seen.push(name);
        }
        Ok(())
    }
}

fn prompt(scope: &Scope, target: &Target) -> Result<String> {
    let policy = target.policy(scope)?;
    let mut question = format!(
        "\nclpsi Vault · @{} · user @{}\nNetwork {}\nApproved destination {}\n",
        scope.app, scope.account, scope.chain, target.origin
    );
    if scope.app == "github" {
        question.push_str("Read profile and fetch repositories. No writes.\n");
    } else {
        question.push_str("AI may list models. PsiDE may submit inference through AI after a separate AI grant. Provider fees may apply.\n");
    }
    for r in policy["routes"].as_array().unwrap() {
        question.push_str(&format!(
            "  {} {}{}\n",
            r["method"].as_str().unwrap(),
            r["path"].as_str().unwrap(),
            if r["prefix"] == true {
                " (subpaths)"
            } else {
                ""
            }
        ));
    }
    question.push_str("Up to 100 calls in one hour. Locking Vault drops access.\nType yes to connect or press Return to cancel: ");
    #[cfg(test)]
    if tests::fixture() {
        return Ok(tests::token(&scope.app).to_owned());
    }
    let yes = rpassword::prompt_password(&question)
        .map_err(|_| anyhow!("Connection setup needs an interactive terminal"))?;
    ensure!(yes == "yes", "Connection declined");
    if loopback(&target.origin) {
        return Ok(String::new());
    }
    let label = if scope.app == "github" {
        "GitHub fine-grained token (github_pat_): "
    } else {
        "Provider API key: "
    };
    let mut value =
        rpassword::prompt_password(label).map_err(|_| anyhow!("Credential input failed"))?;
    if !target.valid_secret(&value) {
        crate::handoff::wipe(&mut value);
        bail!("Invalid provider credential format");
    }
    Ok(value)
}

pub(super) struct Access {
    app: String,
    setup: bool,
    approved_prompt: bool,
    // Only the operator can name a gh binary. Neither the executable
    // path nor its stdout is passed to the plugin, Vault, or chain.
    gh_once: Option<(String, std::path::PathBuf)>,
    jobs: HashMap<(String, String), (u64, tokio::task::AbortHandle)>,
}
impl Drop for Access {
    fn drop(&mut self) {
        for (_, handle) in self.jobs.values() {
            handle.abort();
        }
    }
}

fn trust(node: &crate::node::Node) -> Result<()> {
    if crate::light::active() {
        crate::light::confirm(node)
    } else {
        check(crate::wasm_pins::active())
    }
}

impl Driver {
    /// Only the dedicated, private CLI command opts in. A generic call, an
    /// interactive shared broker and all background activity have no grant.
    pub(crate) fn enable_provider(&mut self, app: &str, setup: bool) -> Result<()> {
        ensure!(
            self.provider.is_none() && matches!(app, "github" | "ai") && self.views.is_none(),
            DENIED
        );
        ensure!(
            !self.user.is_empty() && self.node.has_session(),
            "Sign in to use providers"
        );
        trust(&self.node)?;
        crate::handoff::no_core_file()?;
        let status = self.vault.status()?;
        ensure!(
            !status.locked && status.password_set,
            "Unlock the terminal Vault first with clpsi vault unlock"
        );
        self.provider = Some(Access {
            app: app.to_owned(),
            setup,
            approved_prompt: false,
            gh_once: None,
            jobs: HashMap::new(),
        });
        Ok(())
    }
    /// The user authorized a single prompt and the AI plugin accepted the
    /// exact one-call grant. No provider POST is possible before that point.
    pub(crate) fn provider_prompt(&mut self) -> Result<()> {
        let access = self.provider.as_mut().ok_or_else(|| anyhow!(DENIED))?;
        check(access.app == "ai" && !access.setup && !access.approved_prompt)?;
        access.approved_prompt = true;
        Ok(())
    }
    pub(crate) fn github_once(&mut self, repo: &str, exe: std::path::PathBuf) -> Result<()> {
        let gate = self.provider.as_mut().ok_or_else(|| anyhow!(DENIED))?;
        check(
            gate.app == "github"
                && gate.setup
                && repo_name(repo)
                && exe.is_absolute()
                && exe.is_file(),
        )?;
        gate.gh_once = Some((repo.to_owned(), exe.canonicalize()?));
        Ok(())
    }
    pub(crate) fn github_ready(&mut self) -> Result<()> {
        let gate = self.provider.as_mut().ok_or_else(|| anyhow!(DENIED))?;
        check(gate.app == "github" && gate.gh_once.is_some() && gate.setup)?;
        gate.setup = false;
        Ok(())
    }
    pub(super) fn http_credential(&mut self, call: &HostCall, text: &str) -> Result<()> {
        let gate = self.provider.as_ref().ok_or_else(|| anyhow!(DENIED))?;
        check(
            text.len() <= 2 * LIMIT + 4096
                && gate.app == call.app
                && call.kind == Kind::Plugin
                && !call.notification
                && call.from == call.app
                && self.view_that_asked(call).is_ok(),
        )?;
        let owner = self.own_view_asking(call).is_some();
        check(
            owner || (call.origin == "pside" && call.app == "ai" && call.asker == Asker::Another),
        )?;
        let req: Input = serde_json::from_str(text).map_err(|_| anyhow!(DENIED))?;
        check(req.job.is_empty() || psibase_vault::sealing::is_name(&req.job))?;
        let hash = self
            .apps
            .running
            .lock()
            .map_err(|_| anyhow!(DENIED))?
            .get(&(call.app.clone(), crate::apps::PLUGIN_FILE.to_owned()))
            .ok_or_else(|| anyhow!(DENIED))?
            .hash;
        let token = self.node.token.as_deref().ok_or_else(|| anyhow!(DENIED))?;
        let scope = Scope {
            account: self.user.clone(),
            chain: self.chain.clone(),
            login: Sha256::digest(token.as_bytes()).into(),
            module: hash,
            app: call.app.clone(),
            name: req.name.clone(),
        };
        check(scope.permitted())?;
        scope.active(&self.home)?;
        let mut op = VaultOp {
            scope,
            caller: call.origin.clone(),
            action: req.action.clone(),
            target: Target::default(),
            version: req.version.clone(),
            method: req.method.clone(),
            path: req.path.clone(),
        };
        let mut value = String::new();
        match req.action.as_str() {
            "setup" if owner && gate.setup => {
                check(id(&req.ticket, 32))?;
                op.target = Target::approved(&op.scope, &req.policy)?;
                trust(&self.node)?;
                if let Some((repo, _)) = &gate.gh_once {
                    check(op.scope.app == "github" && op.target.repo == *repo)?;
                    op.action = "gh-once".into();
                } else {
                    value = prompt(&op.scope, &op.target)?;
                }
            }
            "forget" if owner && gate.setup => {}
            "status" => check(req.ticket.is_empty())?,
            "request" if !gate.setup => {
                check(id(&req.version, 32))?;
                req.validate()?;
                if let Some((repo, _)) = &gate.gh_once {
                    check(req.method == "GET" && req.path == format!("/repos/{repo}"))?;
                }
                if call.app == "ai" && req.method == "POST" {
                    check(gate.approved_prompt)?;
                    self.provider.as_mut().unwrap().approved_prompt = false;
                }
            }
            "cancel" if !req.job.is_empty() => {
                if let Some((other, task)) = self
                    .provider
                    .as_mut()
                    .unwrap()
                    .jobs
                    .remove(&(req.name, req.job))
                {
                    task.abort();
                    self.broker.host_fail(other, "HTTP request cancelled");
                }
                self.broker
                    .host_reply(call.id, OK, psio::to_pssz(&"{}".to_string()));
                return Ok(());
            }
            _ => bail!(DENIED),
        }
        let job = (
            req.name.clone(),
            if req.job.is_empty() {
                call.id.to_string()
            } else {
                req.job.clone()
            },
        );
        self.provider
            .as_mut()
            .unwrap()
            .jobs
            .retain(|_, (_, task)| !task.is_finished());
        check(!self.provider.as_ref().unwrap().jobs.contains_key(&job))?;
        if let Err(e) = trust(&self.node) {
            crate::handoff::wipe(&mut value);
            return Err(e);
        }
        let (bytes, secret) = self.vault.http_grant(psio::to_pssz(&op), value)?;
        let public: Public = psio::from_pssz(&bytes).map_err(|_| anyhow!(DENIED))?;
        if op.action != "request" {
            let response = if op.action == "forget" {
                "{}".to_string()
            } else {
                public.status(&op.scope)?
            };
            self.broker
                .host_reply(call.id, OK, psio::to_pssz(&response));
            return Ok(());
        }
        check(public.version == op.version)?;
        let executable = if public.gh_once {
            let (name, exe) = self
                .provider
                .as_mut()
                .and_then(|g| g.gh_once.take())
                .ok_or_else(|| anyhow!(DENIED))?;
            check(
                public.target.origin == GH
                    && public.target.repo == name
                    && op.path == format!("/repos/{name}")
                    && public.left == 0
                    && op.method == "GET"
                    && secret.as_str().is_empty(),
            )?;
            Some(exe)
        } else {
            check(self.provider.as_ref().unwrap().gh_once.is_none())?;
            None
        };
        let tx = self.tx.clone();
        let id = call.id;
        let node = self.node.clone();
        let home = self.home.clone();
        let vault = self.vault.clone();
        let task = tokio::spawn(async move {
            let result = async {
                op.scope.active(&home)?;
                trust(&node)?;
                let answer = if let Some(exe) = executable {
                    let credential = github_credential(&exe)?;
                    op.scope.active(&home)?;
                    check(public.expires > super::now_ms())?;
                    trust(&node)?;
                    // Private transport flag. This tag never comes from the plugin.
                    op.action = "gh-once".to_owned();
                    send(&op, &public.target, &req, credential).await?
                } else {
                    send(&op, &public.target, &req, secret).await?
                };
                op.action = "status".into();
                let (bytes, _) = vault.http_grant(psio::to_pssz(&op), String::new())?;
                let now: Public = psio::from_pssz(&bytes).map_err(|_| anyhow!(DENIED))?;
                check(now.version == op.version && now.expires > super::now_ms())?;
                trust(&node)?;
                Ok(psio::to_pssz(&answer))
            }
            .await;
            let _ = tx.send(Msg::Done { id, result });
        });
        self.provider
            .as_mut()
            .unwrap()
            .jobs
            .insert(job, (id, task.abort_handle()));
        Ok(())
    }
}

fn github_credential(path: &std::path::Path) -> Result<Wiped> {
    use std::process::{Command, Stdio};
    let mut result = Command::new(path)
        .args(["auth", "token", "--hostname", "github.com"])
        .current_dir("/")
        .env_clear()
        .env(
            "HOME",
            std::env::var_os("HOME").ok_or_else(|| anyhow!(DENIED))?,
        )
        .env("PATH", "/usr/bin:/bin")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| anyhow!("Unable to read the local GitHub CLI login"))?;
    let token = std::str::from_utf8(&result.stdout)
        .ok()
        .map(|s| Wiped::of(s.trim_end().to_string()));
    result.stdout.fill(0);
    ensure!(
        result.status.success(),
        "No GitHub CLI login for github.com."
    );
    token.ok_or_else(|| anyhow!(DENIED))
}

const TRANSPORT: &str = "Provider unavailable. Check your network and provider access";
fn request(
    op: &VaultOp,
    target: &Target,
    req: &Input,
    secret: &str,
) -> Result<reqwest::RequestBuilder> {
    req.validate()?;
    target.authorize(&op.scope, &op.caller, &req.method, &req.path)?;
    check(
        (if op.action == "gh-once" {
            op.scope.app == "github"
                && op.caller == "github"
                && target.origin == GH
                && repo_name(&target.repo)
                && op.method == "GET"
                && op.path == format!("/repos/{}", target.repo)
                && (1..=4096).contains(&secret.len())
                && secret.bytes().all(|c| c.is_ascii_graphic())
        } else {
            target.valid_secret(secret)
        }) && req.version == op.version
            && req.method == op.method
            && req.path == op.path,
    )?;
    let mut client = reqwest::Client::builder()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .user_agent("clpsi");
    if loopback(&target.origin) {
        client = client.resolve("localhost", std::net::SocketAddr::from(([127, 0, 0, 1], 0)));
    } else {
        client = client.https_only(true);
    }
    let uri = format!("{}{}", target.origin, req.path);
    let mut request = client.build().map_err(|_| anyhow!(TRANSPORT))?.request(
        if req.method == "GET" {
            reqwest::Method::GET
        } else {
            reqwest::Method::POST
        },
        uri,
    );
    for (key, value) in &req.headers {
        request = request.header(key, value);
    }
    if req.method == "POST" {
        if !req
            .headers
            .keys()
            .any(|h| h.eq_ignore_ascii_case("content-type"))
        {
            request = request.header("content-type", "application/json");
        }
        request = request.body(req.body.clone());
    }
    if op.scope.name == "ai-claude" {
        let mut key =
            reqwest::header::HeaderValue::from_str(secret).map_err(|_| anyhow!(DENIED))?;
        key.set_sensitive(true);
        request = request.header("x-api-key", key);
        if !req
            .headers
            .keys()
            .any(|s| s.eq_ignore_ascii_case("anthropic-version"))
        {
            request = request.header("anthropic-version", "2023-06-01");
        }
    } else if !secret.is_empty() {
        request = request.bearer_auth(secret);
    }
    Ok(request)
}

async fn send(op: &VaultOp, target: &Target, req: &Input, secret: Wiped) -> Result<String> {
    let request = request(op, target, req, secret.as_str())?;
    #[cfg(test)]
    if tests::fixture() {
        return tests::provider(request.build()?, secret.as_str());
    }
    let mut response = request.send().await.map_err(|_| anyhow!(TRANSPORT))?;
    let status = response.status();
    check(!status.is_redirection())?;
    let mut headers = BTreeMap::new();
    let mut bytes = Vec::new();
    // Error messages can contain prompt text or parts of a credential.
    if status.is_success() {
        if let Some(link) = response.headers().get("link").and_then(|v| v.to_str().ok()) {
            check(link.len() <= 8192)?;
            headers.insert("link", link.to_owned());
        }
        check(response.content_length().is_none_or(|n| n <= LIMIT as u64))?;
        while let Some(chunk) = response.chunk().await.map_err(|_| anyhow!(TRANSPORT))? {
            check(chunk.len() <= LIMIT - bytes.len())?;
            bytes.extend_from_slice(&chunk);
        }
    }
    let body = String::from_utf8(bytes).map_err(|_| anyhow!(TRANSPORT))?;
    response_text(status.as_u16(), headers, body, secret.as_str())
}
fn response_text(
    status: u16,
    headers: BTreeMap<&str, String>,
    body: String,
    secret: &str,
) -> Result<String> {
    if !secret.is_empty() {
        check(!body.contains(secret) && !headers.values().any(|s| s.contains(secret)))?;
    }
    Ok(json!({"status":status,"headers":headers,"body":body}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Apps, NodeArgs};
    use crate::vaultd::VaultClient;
    use std::cell::Cell;
    use std::path::PathBuf;

    thread_local! {
        static FIXTURE:Cell<bool>=const { Cell::new(false) };
        static SENT:Cell<u32>=const { Cell::new(0) };
    }
    pub(super) fn fixture() -> bool {
        FIXTURE.with(Cell::get)
    }
    pub(super) fn token(app: &str) -> &'static str {
        match app {
            "github" => "github_pat_fixtureOnly",
            "ai" => "not-a-real-ai-key",
            _ => panic!("unknown app"),
        }
    }
    // No DNS or network. Only the generated credential and canned provider
    // replies are available to this isolated test process.
    pub(super) fn provider(r: reqwest::Request, secret: &str) -> Result<String> {
        let ai = r.url().host_str() == Some("api.openai.com");
        assert_eq!(secret, token(if ai { "ai" } else { "github" }));
        let auth = r.headers().get("authorization").unwrap();
        assert!(auth.is_sensitive());
        assert!(auth == format!("Bearer {secret}").as_str());
        assert!(r.headers().get("cookie").is_none());
        let obj=match r.url().as_str() {
            "https://api.github.com/user"=> json!({"login":"person","id":234}),
            "https://api.github.com/user/repos?per_page=100&page=1&sort=full_name&direction=asc"=> json!([{"full_name":"test/repo","private":true}]),
            "https://api.github.com/repos/test/repo"=>json!({"full_name":"test/repo","default_branch":"main"}),
            "https://api.github.com/repos/test/repo/branches/main"=>json!({"commit":{"commit":{"tree":{"sha":"1".repeat(40)}}}}),
            "https://api.github.com/repos/test/repo/git/trees/1111111111111111111111111111111111111111"=>json!({"truncated":false,"sha":"1".repeat(40),"tree":[{"mode":"100644","type":"blob","path":"README.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
            "https://api.github.com/repos/test/repo/git/blobs/ce013625030ba8dba906f756967f9e9ca394464a"=>json!({"sha":"ce013625030ba8dba906f756967f9e9ca394464a","content":"aGVsbG8K","size":6,"encoding":"base64"}),
            "https://api.openai.com/v1/chat/completions"=>{
                assert_eq!(r.method().as_str(),"POST");
                let body:Value=serde_json::from_slice(r.body().unwrap().as_bytes().unwrap())?;
                assert_eq!(body["model"],"fixture-model");
                assert_eq!(body["messages"][0]["content"],"hello");
                assert!(!body.to_string().contains(secret));
                json!({"model":"fixture-model","choices":[{"index":0,"message":{"role":"assistant","content":"fixture response"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":2,"total_tokens":3}})
            }
            _=>panic!("unexpected fixture destination"),
        };
        SENT.with(|s| s.set(s.get() + 1));
        response_text(200, BTreeMap::new(), obj.to_string(), secret)
    }
    struct Tmp(Home);
    impl Tmp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("clpsi-http-{}", hex(&random(10).unwrap())));
            std::fs::create_dir(&p).unwrap();
            Self(Home(p))
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0 .0);
        }
    }
    fn session() -> Session {
        Session {
            api: Some("http://psibase.localhost:1/".to_owned()),
            user: Some("alice".into()),
            key: Some("alice".into()),
            chain: Some("c0".repeat(32)),
            token: Some("test-session".into()),
            ..Default::default()
        }
    }
    #[tokio::test]
    #[ignore = "Requires local Wasm app fixture and isolated test process (--exact)."]
    async fn provider_plugins() -> Result<()> {
        let kit =
            PathBuf::from(std::env::var_os("CLPSI_TEST_PROVIDER_KIT").expect("fixture directory"));
        let tmp = Tmp::new();
        let home = &tmp.0;
        let s = session();
        s.save(home)?;
        crate::wasm_pins::install(&kit.join("fixture-pins.json"))?;
        let vault = VaultClient::of_a_test(home);
        let apps = Apps {
            engine: crate::wasm::engine()?,
            dev: ["ai", "github", "pside"]
                .into_iter()
                .map(|a| (a.to_string(), kit.join(a)))
                .collect(),
            node: NodeArgs {
                api: s.api.unwrap(),
                proxy: None,
                ca: None,
                local: false,
                token: s.token,
            },
            home: home.clone(),
            running: Default::default(),
        };
        let run = |app: &'static str, args: &'static [&'static str]| {
            let mut d = Driver::new(
                apps.clone(),
                apps.node.node().unwrap(),
                home.clone(),
                "alice",
                s.chain.as_ref().unwrap(),
                Some("alice".into()),
            );
            d.vault = vault.clone();
            d.terminal(0).unattended = Some(crate::driver::Unattended { approve: false });
            d.terminal(0).can_present = false;
            async move {
                let result = crate::provider_cli::test_run(&mut d, app, args).await;
                d.run_ended();
                result
            }
        };
        FIXTURE.with(|f| f.set(true));
        run("github", &["connect"]).await?;
        run("github", &["whoami"]).await?;
        run("github", &["repos"]).await?;
        run("github", &["repo", "test/repo"]).await?;
        run("github", &["read", "test/repo", "README.md"]).await?;
        run("github", &["disconnect"]).await?;
        assert!(run("github", &["whoami"]).await.is_err());
        run("ai", &["connect", "openai", "fixture-model"]).await?;
        run("ai", &["share", "fixture-model"]).await?;
        run("ai", &["ask", "fixture-model", "hello", "--approve-once"]).await?;
        run("ai", &["disconnect", "openai"]).await?;
        assert_eq!(SENT.with(Cell::get), 8);
        FIXTURE.with(|f| f.set(false));
        Ok(())
    }
    fn account() -> Scope {
        Scope {
            account: "alice".into(),
            chain: "c0".repeat(32),
            login: Sha256::digest("test-session").into(),
            app: "github".into(),
            module: [5; 32],
            name: ACCOUNT.into(),
        }
    }
    fn command(scope: &Scope, action: &str, version: &str) -> VaultOp {
        VaultOp {
            scope: scope.clone(),
            caller: "github".into(),
            action: action.into(),
            target: Target {
                origin: GH.into(),
                repo: String::new(),
            },
            version: version.into(),
            method: "GET".to_owned(),
            path: "/user".to_owned(),
        }
    }

    #[test]
    fn cli_login_is_good_for_one_exact_repo_metadata_read_only() {
        let mut scope = account();
        let mut grants = Grants::default();
        assert!(grants
            .operation(command(&scope, "gh-once", ""), "", 1)
            .is_err());
        let repo = "example/repo";
        let digest = Sha256::digest(format!("github/repo/v1\n{repo}").as_bytes());
        scope.name = format!("github-{}", hex(&digest[..28]));
        let make = || {
            let mut setup = command(&scope, "gh-once", "");
            setup.target.repo = repo.into();
            setup
        };
        let (grant, credential) = grants.operation(make(), "", 1).unwrap();
        assert!(grant.gh_once && grant.left == 1 && credential.is_empty());
        assert!(grants.operation(make(), "", 2).is_err());
        let request = |path: &str| {
            let mut op = command(&scope, "request", &grant.version);
            op.path = path.to_owned();
            op
        };
        for path in [
            "/user",
            "/repos/another/repo",
            "/repos/example/repo/branches/main",
            "/repos/example/repo?other",
        ] {
            assert!(grants.operation(request(path), "", 3).is_err());
        }
        let path = "/repos/example/repo";
        let (spent, credential) = grants.operation(request(path), "", 4).unwrap();
        assert_eq!(spent.left, 0);
        assert!(credential.is_empty());
        assert!(grants.operation(request(path), "", 5).is_err());
        let (next, _) = grants.operation(make(), "", 6).unwrap();
        let mut op = request(path);
        op.version = next.version;
        assert!(grants.operation(op, "", 60_006).is_err());
    }

    #[test]
    fn a_grant_is_for_one_authenticated_session_plugin_version_and_slot() {
        let scope = account();
        let mut grants = Grants::default();
        let (a, empty) = grants
            .operation(command(&scope, "setup", ""), token("github"), 1)
            .unwrap();
        assert!(empty.is_empty() && id(&a.version, 32));
        let (b, empty) = grants
            .operation(command(&scope, "status", ""), "", 2)
            .unwrap();
        assert!(empty.is_empty() && b.version == a.version && b.left == MAX_CALLS);
        assert!(!b.status(&scope).unwrap().contains(token("github")));
        let request = || command(&scope, "request", &a.version);
        for alter in ["digest", "name", "version", "path", "method", "caller"] {
            let mut op = request();
            match alter {
                "digest" => op.scope.module[3] = 7,
                "name" => op.scope.name = format!("github-{}", "abc".repeat(19)),
                "version" => op.version = "123".into(),
                "path" => op.path = "/user/tokens".into(),
                "method" => op.method = "POST".into(),
                _ => op.caller = "pside".into(),
            }
            assert!(grants.operation(op, "", 10).is_err());
        }
        let (c, key) = grants.operation(request(), "", 11).unwrap();
        assert!(key == token("github") && c.left == MAX_CALLS - 1);
        for _ in 1..MAX_CALLS {
            assert!(grants.operation(request(), "", 11).is_ok())
        }
        assert!(grants.operation(request(), "", 12).is_err());
        assert_eq!(grants.0[0].info.state(12), "exhausted");
        let (new, _) = grants
            .operation(command(&scope, "setup", ""), token("github"), 20)
            .unwrap();
        assert_ne!(new.version, a.version);
        assert!(grants.operation(request(), "", 21).is_err());
        let refreshed = || command(&scope, "request", &new.version);
        assert!(grants.operation(refreshed(), "", LIFETIME + 20).is_err());
        assert_eq!(grants.0[0].info.state(LIFETIME + 20), "expired");
        assert!(grants
            .operation(command(&scope, "forget", ""), "", 22)
            .is_ok());
        assert!(grants.operation(refreshed(), "", 23).is_err());
    }

    #[test]
    fn real_vault_atomically_debits_refuses_a_changed_login_and_drops_on_lock() {
        let tmp = Tmp::new();
        let v = VaultClient::of_a_test(&tmp.0);
        let mut user = session();
        user.save(&tmp.0).unwrap();
        let scope = account();
        let ask = |cmd: &str, version: &str, secret: &str| {
            v.http_grant(
                psio::to_pssz(&command(&scope, cmd, version)),
                secret.to_owned(),
            )
        };
        let (blob, empty) = ask("setup", "", token("github")).unwrap();
        assert!(empty.as_str().is_empty());
        let info: Public = psio::from_pssz(&blob).unwrap();
        let (blob, key) = ask("request", &info.version, "").unwrap();
        assert!(key.as_str() == token("github"));
        assert_eq!(
            psio::from_pssz::<Public>(&blob).unwrap().left,
            MAX_CALLS - 1
        );
        user.token = Some("other".into());
        user.save(&tmp.0).unwrap();
        assert!(ask("request", &info.version, "").is_err());
        session().save(&tmp.0).unwrap();
        v.lock_now().unwrap();
        assert!(ask("request", &info.version, "").is_err());
        v.unlock_vault("a test's own password").unwrap();
        assert!(ask("request", &info.version, "").is_err());
        let (blob, empty) = ask("status", "", "").unwrap();
        assert_eq!(
            psio::from_pssz::<Public>(&blob).unwrap().state(0),
            "missing"
        );
        assert!(empty.as_str().is_empty());
    }
    #[test]
    fn github_profiles_reject_noncanonical_or_unapproved_routes() {
        let mut scope = account();
        let mut target = Target {
            origin: GH.into(),
            repo: String::new(),
        };
        let policy = target.policy(&scope).unwrap();
        for mut_spec in ["origin", "routes", "token", "delegated", "maxCalls"] {
            let mut proposal = policy.clone();
            proposal[mut_spec] = json!("untrusted");
            assert!(Target::approved(&scope, &proposal).is_err());
        }
        for key in [
            "",
            "github_pat_",
            "ghp_example",
            "github_pat_bad-",
            "github_pat_space here",
        ] {
            assert!(!target.valid_secret(key));
        }
        let allowed = |path| target.authorize(&scope, "github", "GET", path).is_ok();
        for path in [
            "/user",
            "/repos/user/example",
            "/repos/user/example/branches/feature%2Fname",
            "/repos/user/example/git/ref/heads/test/a",
            "/repos/user/example/branches?per_page=100&page=3",
        ] {
            assert!(allowed(path), "{path}");
        }
        for path in [
            "//other.example",
            "/user/",
            "/user?login=other",
            "/users",
            "/user/repos",
            "/repos/user/example/actions",
            "/repos/user/example/branches/../admin",
            "/repos/user/example/branches/%2e%2e%2fadmin",
            "/repos/user/example/branches/a%5Cb",
            "/repos/user/example/branches/a%252fb",
            "/repos/user/example/branches/a%3Fb",
            "/repos/user/example/git/ref/heads/%",
            "/repos/user/example/git/blobs/wrong",
            "/repos/user/example/branches?per_page=100&page=0",
            "/repos/user/example#x",
        ] {
            assert!(!allowed(path), "{path}");
        }
        target.repo = "x/repo".to_owned();
        scope.name = format!(
            "github-{}",
            hex(&Sha256::digest("github/repo/v1\nx/repo")[..28])
        );
        let specific = target.policy(&scope).unwrap();
        assert!(Target::approved(&scope, &specific).is_ok());
        assert!(target
            .authorize(&scope, "github", "GET", "/repos/x/repo")
            .is_ok());
        assert!(target
            .authorize(&scope, "github", "GET", "/repos/x/other")
            .is_err());
        assert!(target
            .authorize(&scope, "github", "POST", "/repos/x/repo/git/refs")
            .is_err());
        assert!(target.authorize(&scope, "pside", "GET", "/user").is_err());
        assert!(target
            .authorize(
                &scope,
                "github",
                "GET",
                "/user/repos?per_page=100&page=1&sort=full_name&direction=asc"
            )
            .is_err());
    }

    #[test]
    fn local_and_cloud_endpoints_are_closed_and_separate() {
        let mut scope = account();
        scope.app = "ai".into();
        scope.name = "ai-loopback".into();
        for origin in [
            "http://localhost",
            "http://localhost:0",
            "http://127.0.0.1:123/x",
            "http://localhost:23/",
            "http://[::1]:33",
            "http://127.0.0.2:1000",
            "http://localhost:12@elsewhere.com",
            "http://localhost:01",
            "https://api.openai.com",
        ] {
            assert!(Target {
                origin: origin.into(),
                ..Default::default()
            }
            .policy(&scope)
            .is_err());
        }
        let target = Target {
            origin: "http://127.0.0.1:1234".into(),
            ..Default::default()
        };
        assert!(!target.valid_secret("secret"));
        assert!(target.valid_secret(""));
        assert!(target
            .authorize(&scope, "pside", "POST", "/v1/chat/completions")
            .is_ok());
        assert!(target
            .authorize(&scope, "ai", "POST", "/v1/chat/completions")
            .is_err());
        assert!(target
            .authorize(&scope, "pside", "GET", "/v1/models")
            .is_err());
        assert!(target
            .authorize(&scope, "ai", "GET", "/v1/models?after=abc%20d")
            .is_ok());
        assert!(target
            .authorize(&scope, "ai", "GET", "/v1/models?after=abc&host=x")
            .is_err());
        for path in [
            "/v1/chat/completions?user=other",
            "/v1/responses",
            "/api/generate",
            "/v1/chat/completions/..",
        ] {
            assert!(target.authorize(&scope, "pside", "POST", path).is_err());
        }
        for (name, origin) in [
            ("ai-model", "https://api.openai.com"),
            ("ai-claude", "https://api.anthropic.com"),
            ("ai-grok", "https://api.x.ai"),
            ("ai-gemini", "https://generativelanguage.googleapis.com"),
        ] {
            scope.name = name.into();
            let cloud = Target {
                origin: origin.into(),
                ..Default::default()
            };
            assert!(cloud.policy(&scope).is_ok());
            assert!(!cloud.valid_secret("a\nb"));
            assert!(target.policy(&scope).is_err());
        }
    }

    #[test]
    fn headers_cannot_supply_authority_and_echoes_are_refused() {
        for headers in [
            json!({"Authorization":"Bearer bad"}),
            json!({"Host":"a"}),
            json!({"Cookie":"session=test"}),
            json!({"Accept":"x\r\nother"}),
            json!({"accept":"x","Accept":"x"}),
            json!({"content-type":"text/plain"}),
        ] {
            let req: Input = serde_json::from_value(
                json!({"action":"request","method":"POST","name":"ai-model","headers":headers}),
            )
            .unwrap();
            assert!(req.validate().is_err());
        }
        assert!(response_text(200, BTreeMap::new(), "hidden value".into(), "hidden").is_err());
        assert!(response_text(
            200,
            BTreeMap::from([("link", "hidden".into())]),
            String::new(),
            "hidden"
        )
        .is_err());
    }
}
