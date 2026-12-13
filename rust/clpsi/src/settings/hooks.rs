//! EVERYTHING THE SETTINGS SCREENS ASK OF THE WORLD: one trait, [`Hooks`].
//! The shapes are Home's (`packages/user/Home/ui/src/data/api.ts`), field
//! for field, so that a screen here and the web's screen are drawn from
//! the same answer. `dummy.rs` answers with made-up data (the review);
//! `real.rs` answers what this terminal can reach today and refuses the
//! rest with [`Fault::NotYet`], which a screen shows as "Not available
//! yet" and draws no figure for.
//!
//! The one thing here the web has no shape for is [`Vault`]: a terminal's
//! own (the vault process, `vaultd.rs`).

/// Why a hook did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Nothing answers this hook yet: what it would have answered.
    NotYet(String),
    /// It was asked and failed, or refused what was typed: in words for the person.
    Said(String),
}

impl Fault {
    pub fn not_yet(what: &str) -> Fault {
        Fault::NotYet(what.to_string())
    }
    pub fn is_not_yet(&self) -> bool {
        matches!(self, Fault::NotYet(_))
    }
    /// As the web's `NotYet` says itself (`stubs.ts`), or the failure's own words.
    pub fn words(&self) -> String {
        match self {
            Fault::NotYet(what) => format!("Not available yet: {what}."),
            Fault::Said(words) => words.clone(),
        }
    }
}

pub type Answer<T> = Result<T, Fault>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The signed-in account; None: nobody.
    pub account: Option<String>,
    /// The network's name as people read it.
    pub network: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Dark,
    Auto,
    Light,
}

impl Look {
    pub const ALL: [Look; 3] = [Look::Dark, Look::Auto, Look::Light];
    pub fn name(self) -> &'static str {
        match self {
            Look::Dark => "Dark",
            Look::Auto => "Auto",
            Look::Light => "Light",
        }
    }
    /// As the settings record spells it.
    pub fn id(self) -> &'static str {
        match self {
            Look::Dark => "dark",
            Look::Auto => "auto",
            Look::Light => "light",
        }
    }
    pub fn of(id: &str) -> Option<Look> {
        Look::ALL.into_iter().find(|look| look.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantRow {
    pub app: String,
    pub name: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostGrant {
    pub app: String,
    pub name: String,
    pub domain: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grants {
    pub reach: Vec<GrantRow>,
    pub ring: Vec<GrantRow>,
    pub media: Vec<GrantRow>,
    /// The hosts outside the network an app may contact.
    pub hosts: Vec<HostGrant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantKind {
    Reach,
    Ring,
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Published,
    /// The person removed it, and the app may not publish it again from here.
    Removed,
    /// The published key is not one this device made.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    pub app: String,
    pub state: KeyState,
}

/// PSI as decimal text, at most four places.
pub type Psi = String;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub budget: Psi,
    /// Seconds: an hour, a day or a week.
    pub per: u64,
    /// Transactions a minute. None: no rate limit.
    pub rate: Option<u32>,
    /// "Always ask". Only in an app's entry.
    pub ask: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spend {
    pub app: String,
    pub name: String,
    pub approved: bool,
    /// Its entry, or the default where it has none. None: not approved yet.
    pub limit: Option<Limit>,
    /// Fuel really used in the period under way. None: nothing counts it yet.
    pub spent: Option<Psi>,
    /// When that period ends (ms since 1970).
    pub period_ends: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendAll {
    pub budget: Psi,
    pub per: u64,
    pub spent: Option<Psi>,
    pub period_ends: Option<i64>,
    pub ask_above: Psi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keeping {
    pub days: u32,
    pub entries: u32,
    /// How many entries are kept; None: no log is kept yet.
    pub held: Option<u64>,
    /// false: this terminal's alone.
    pub shared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    RefusedLocal,
    RefusedPerson,
    Pushed,
    Applied,
    ChainRefused,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LetThrough {
    Own,
    Standing,
    Budget,
    Sheet,
    AllowOnce,
    FirstApproval,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionName {
    pub sender: String,
    pub service: String,
    pub method: String,
}

/// One entry of the log, as the list shows it: no arguments of any action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityRow {
    pub id: String,
    pub at_ms: i64,
    pub account: String,
    /// The app whose view asked.
    pub app: String,
    /// The app whose plugin acted.
    pub via: String,
    pub device: String,
    pub tx_id: Option<String>,
    pub expires_s: i64,
    pub let_through: LetThrough,
    pub estimate: Option<Psi>,
    pub used: Option<Psi>,
    pub block: Option<u64>,
    pub outcome: Outcome,
    /// The client's own rule that stopped or let it, in its sentence.
    pub why: Option<String>,
    /// The node's refusal, in the node's words.
    pub refusal: Option<String>,
    pub payer: String,
    pub cpu_us: Option<u64>,
    pub actions: Vec<ActionName>,
    /// What the client added of its own: a fuel refill, a key's publication.
    pub appended: Vec<ActionName>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Described {
    /// The service's words are kept: `ActionRecord::said`.
    Described,
    None,
    Pending,
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRecord {
    pub name: ActionName,
    /// The kept arguments as the service's schema of now reads them (pjson text).
    pub args: Option<String>,
    pub args_len: u64,
    pub described: Described,
    /// The service's words where they are kept: the ONE stored string, as the allow-list
    /// wrote it (text, lists and tables). `said.rs` reads its text.
    pub said: Option<String>,
    /// Whose plugin describes it, and which one (the compiled module's content id).
    pub described_by: String,
    pub plugin_plain: String,
    pub shown_before: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityEntry {
    pub head: ActivityRow,
    pub actions: Vec<ActionRecord>,
    pub appended: Vec<ActionRecord>,
    pub block_id: Option<String>,
    pub proof: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedState {
    Open,
    Executed,
    Rejected,
}

/// A staged transaction (the system's StagedTx), as its query is to give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub id: u32,
    pub txid: String,
    pub propose_block: u64,
    pub propose_date_ms: i64,
    pub proposer: String,
    pub auto_exec: bool,
    /// Each with its arguments as pjson text, where the schema gives them.
    pub actions: Vec<(ActionName, Option<String>)>,
    pub needed: Vec<String>,
    pub accepted: Vec<String>,
    pub rejected: Vec<String>,
    pub enough: bool,
    pub state: StagedState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayServer {
    pub url: String,
    pub username: String,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First {
    Host,
    Own,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relays {
    pub servers: Vec<RelayServer>,
    pub first: First,
    pub relay_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostFailure {
    NoAllowance,
    /// (No scenario of the dummy hooks draws it; a host that does not answer will.)
    #[allow(dead_code)]
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRelay {
    pub name: Option<String>,
    pub offered: bool,
    pub failure: Option<HostFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestVerdict {
    /// None: nothing was said either way.
    pub ok: Option<bool>,
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connections {
    pub relays: Relays,
    pub host: HostRelay,
    /// Whether the list is written to the account's files.
    pub synced: bool,
    /// The tests made, by the server's url.
    pub tests: Vec<(String, TestVerdict)>,
}

/// `app`, through `via`'s plugin, may contact `host`; `at`: when the person allowed it (ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideLine {
    pub app: String,
    pub via: String,
    pub host: String,
    pub at: i64,
}

/// What the vault process says of itself: the port's `status`
/// (`packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 3A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultStatus {
    /// Whether the vault has a password. Without one it cannot be unlocked.
    pub has_password: bool,
    pub locked: bool,
    /// How long without use until it locks by itself.
    pub idle_seconds: u64,
    /// Seconds left before it locks by itself. None: locked, or not known.
    pub seconds_left: Option<u64>,
    /// Wrong passwords since it was last unlocked.
    pub wrong_tries: u32,
}

/// THIS TERMINAL'S VAULT (terminal-only; the web has no such screen: a
/// browser's vault is its passkey's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    /// The signing key's name in the vault; None: nobody is signed in.
    pub key: Option<String>,
    pub status: VaultStatus,
    /// Whether this vault has its lock (3A): a password, and a locked
    /// vault that answers nothing but a sign-in from the browser. false:
    /// that is not built here yet, and the screen neither says it nor
    /// offers a password.
    pub gated: bool,
    /// Where the idle time comes from when it is not the person's setting
    /// (`$CLPSI_VAULT_IDLE`, or clpsi's own choice). None: it is the setting.
    pub idle_from: Option<String>,
}

/// What the screens read and what a press does. A read takes `&self`, a
/// change `&mut self`; each answers or says why not ([`Fault`]).
pub trait Hooks {
    fn session(&self) -> Session;
    /// Milliseconds since 1970, and the minutes east of UTC that times are shown in.
    fn now(&self) -> (i64, i32);

    // GENERAL.
    fn appearance(&self) -> Answer<Look>;
    fn set_appearance(&mut self, look: Look) -> Answer<()>;
    /// true: the settings are the account's sealed file. false: this terminal's copy only.
    fn kept(&self) -> Answer<bool>;
    /// The favourite apps of the record. None: the account never chose.
    fn favourites(&self) -> Answer<Option<Vec<String>>>;

    // APPS.
    fn grants(&self) -> Answer<Grants>;
    fn set_grant(&mut self, kind: GrantKind, app: &str, on: bool) -> Answer<()>;
    fn remove_host(&mut self, app: &str, domain: &str) -> Answer<()>;

    // FUEL LIMITS.
    fn spends(&self) -> Answer<Vec<Spend>>;
    fn spend_all(&self) -> Answer<SpendAll>;
    fn spend_default(&self) -> Answer<Limit>;
    /// Whether anything counts what apps use and holds them to the limits.
    fn limits_enforced(&self) -> Answer<bool>;
    /// None: the app has the default again.
    fn set_spend(&mut self, app: &str, limit: Option<Limit>) -> Answer<()>;
    fn set_spend_all(&mut self, budget: &str, per: u64, ask_above: &str) -> Answer<()>;
    fn set_spend_default(&mut self, limit: Limit) -> Answer<()>;

    // ACTIVITY.
    fn activity_keeping(&self) -> Answer<Keeping>;
    fn set_activity_keeping(&mut self, days: u32, entries: u32) -> Answer<()>;
    fn describe_first(&self) -> Answer<bool>;
    fn set_describe_first(&mut self, on: bool) -> Answer<()>;
    /// Newest first, at most `first`; of one app where `app` is given.
    fn activity(&self, first: usize, app: Option<&str>) -> Answer<Vec<ActivityRow>>;
    fn activity_entry(&self, id: &str) -> Answer<Option<ActivityEntry>>;
    fn clear_activity(&mut self) -> Answer<()>;
    fn staged(&self) -> Answer<Vec<Staged>>;
    fn staged_one(&self, id: u32) -> Answer<Option<Staged>>;
    fn answer_staged(&mut self, id: u32, accept: bool) -> Answer<()>;

    // PUBLISHED KEYS.
    fn published_keys(&self) -> Answer<Vec<KeyRow>>;
    fn remove_key(&mut self, app: &str) -> Answer<()>;
    fn publish_again(&mut self, app: &str) -> Answer<()>;

    // CONNECTIONS.
    fn connections(&self) -> Answer<Connections>;
    fn set_relays(&mut self, relays: Relays) -> Answer<()>;
    fn add_relay(&mut self, url: &str, username: &str, credential: &str) -> Answer<()>;
    fn test_relay(&mut self, url: &str) -> Answer<TestVerdict>;
    fn outside_list(&self) -> Answer<Vec<OutsideLine>>;
    fn outside_remove(&mut self, app: &str, via: &str, host: &str) -> Answer<()>;

    // VAULT (terminal-only).
    fn vault(&self) -> Answer<Vault>;
    /// Locks the vault now. What it says it did.
    fn vault_lock(&mut self) -> Answer<String>;
    /// Unlocks it with its password, which the person typed just now.
    fn vault_unlock(&mut self, password: &str) -> Answer<()>;
    /// Sets its password; `old` is empty where it has none yet.
    fn set_vault_password(&mut self, old: &str, new: &str) -> Answer<()>;
    fn set_vault_idle(&mut self, seconds: u64) -> Answer<()>;
    /// Forgets who is signed in on this terminal, and locks the vault.
    fn sign_out(&mut self) -> Answer<()>;
}
