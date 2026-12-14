//! The profiles service's client plugin: `profiles`'s `/client/client-plugin.wasm`.
//!
//! It owns the user's decisions about who reads profiles: the persistent
//! table `Permission` (kept by the host, for this device and this user),
//! and the question that fills it. What it reads of the chain it asks of
//! its own service and keeps for a while.

pub use profiles_client_api as api;

use api::{events, ApiHandler, Asking, Granted, Profile, Words};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Connection, Error, Notify, Page, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// An app the user let read profiles. Kept by the host: it outlives the
/// program, and no other app's plugin can read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permission {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Permission, persistent, String, |row| row.app.clone());

/// A request that waits for the user's decision. Kept by the host, so
/// that it is still there if the program (or a browser's page) is not the
/// same when the user decides.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub what: String,
    pub account: String,
    pub asked_at: u64,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// An app the user said NO to. Kept by the host, as a permission is: the
/// app is not asked about again on this device, after a reload, signing
/// out and in, or the browser starting again, until the user changes it
/// in Profiles' own view (`grant`, `ask_again`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Declined {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Declined, persistent, String, |row| row.app.clone());

/// When Profiles last brought its question about an app in front of the
/// user (ms). Kept by the host, so that a question the user put off ("Not
/// now": the host ended the presentation with nothing decided, and tells
/// the plugin nothing) is not raised again by every call of the app: the
/// request waits in Profiles, and is raised again no sooner than
/// [`RAISE_AGAIN_MS`] later.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Raised {
    pub app: String,
    pub at: u64,
}
table!(Raised, persistent, String, |row| row.app.clone());

/// A question that was put off is not raised again sooner than this.
pub const RAISE_AGAIN_MS: u64 = 24 * 60 * 60 * 1000;

/// The calls of one page as it opens (an app asks for every account it
/// shows, at once) are ONE question: each that comes this soon after the
/// question was raised joins it (the host holds them all for the one
/// decision) and raises nothing new.
pub const SAME_QUESTION_MS: u64 = 5_000;

/// A profile as last read from the node, and when (ms): a mirror, asked
/// for again when it is older than [`FRESH_MS`].
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Mirror {
    pub account: String,
    pub found: bool,
    pub profile: Profile,
    pub read_at: u64,
    /// The block this is as of (an answer's, or the block the user's own
    /// change was applied in): what is of an earlier block never replaces it.
    pub block: Option<pcp::stamp::Stamp>,
}
table!(Mirror as "Profile", transient, String, |row| row.account.clone());

const FRESH_MS: u64 = 60_000;

/// An account's preferred provider as last read from the node (empty: it
/// names none), and when (ms): held as a profile is, and the user's own
/// for no longer than "you have no profile" is (it fills the user's form).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ProviderMirror {
    pub account: String,
    pub origin: String,
    pub read_at: u64,
    pub block: Option<pcp::stamp::Stamp>,
}
table!(ProviderMirror as "Provider", transient, String, |row| row.account.clone());

/// The account's preferred provider, from the mirror or from the node.
async fn read_provider(account: &str) -> Result<String> {
    let name = AccountNumber::from_exact(account)
        .map_err(|_| Error::new(format!("{account} is not an account")))?
        .to_string();
    let now = pcp::now_ms();
    let table = Table::<ProviderMirror>::new();
    if let Some(held) = table.get(&name).await? {
        let fresh = if held.origin.is_empty() && held.account == host::user() {
            NONE_OF_MINE_FRESH_MS
        } else {
            FRESH_MS
        };
        if now.saturating_sub(held.read_at) < fresh {
            return Ok(held.origin);
        }
    }
    #[derive(Deserialize)]
    struct Data {
        provider: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        errors: Option<serde_json::Value>,
    }
    let asked = format!(r#"query {{ provider(account: "{name}") }}"#);
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let text = String::from_utf8(read.body)
        .map_err(|_| Error::new("the profiles service's answer is not text"))?;
    let answer: Answer = serde_json::from_str(&text)
        .map_err(|e| Error::new(format!("the profiles service's answer: {e}")))?;
    let Some(data) = answer.data else {
        return Err(Error::new(format!(
            "the profiles service refused the query: {}",
            answer.errors.unwrap_or_default()
        )));
    };
    // (An answer of an earlier block than what is held is dropped, as a profile's is.)
    if let Some(held) = table.get(&name).await? {
        if pcp::stamp::order(held.block.as_ref(), read.block.as_ref()) == pcp::stamp::Order::Older {
            return Ok(held.origin);
        }
    }
    table
        .put(&ProviderMirror {
            account: name,
            origin: data.provider.clone(),
            read_at: now,
            block: read.block,
        })
        .await?;
    Ok(data.provider)
}

/// Whether `origin` has the form the service takes (its `valid_provider`
/// is the judge; this says the plain mistakes before a transaction is made).
fn provider_form(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    origin.len() <= 128
        && rest.is_some_and(|rest| {
            !rest.is_empty()
                && !rest.bytes().any(|c| {
                    matches!(c, b'/' | b'?' | b'#' | b'@' | b' ') || c.is_ascii_uppercase()
                })
        })
}

/// For how long an answer that says the SIGNED-IN USER has NO profile is
/// held: about two blocks, enough for the calls of one page as it opens
/// (the card and the form ask the same thing), and no more.
///
/// It is the one answer that must not be held as [`FRESH_MS`] long. A
/// plugin that has just started holds nothing, so the node's first answer
/// is all it has; "you have no profile" is what a node says that is a block
/// behind the user's own first save (made in another session of theirs a
/// moment ago: another device, or this browser before its host ended), and
/// it is the answer the user ACTS on: the form is shown empty, and saving
/// it writes over what they had. A minute of that was seen. The client's
/// host now keeps a reload from reading below the write; this is the
/// plugin's own bound for what the host cannot know of. Another account's
/// missing profile, and any profile that is there, stay held as long as
/// before: asking again every few seconds for every account that has none
/// would cost the node much and gain nothing the user acts on.
const NONE_OF_MINE_FRESH_MS: u64 = 2_000;

/// How long this mirror row is answered from before the node is asked again.
fn fresh_for(held: &Mirror) -> u64 {
    if !held.found && held.account == host::user() {
        NONE_OF_MINE_FRESH_MS
    } else {
        FRESH_MS
    }
}

#[derive(Default)]
struct State {
    /// The waiting request of each app, as this instance knows it: said
    /// here BEFORE the row is written, so that calls that come together
    /// make one request and not one each.
    asked: BTreeMap<String, String>,
    /// When the question about each app was last raised, as this instance
    /// knows it (the table `Raised` says it across instances).
    raised: BTreeMap<String, u64>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Profiles;

/// The most bytes of a picture (the service's `MAX_AVATAR_SIZE`).
const MAX_PICTURE: usize = 100 * 1024;

/// Base64 (the standard alphabet, padded or not) to bytes; none if it is not that.
fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new("this is for the Profiles app's own view"));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// The account's profile, from the mirror or from the node.
async fn read(account: &str) -> Result<Option<Profile>> {
    let name = AccountNumber::from_exact(account)
        .map_err(|_| Error::new(format!("{account} is not an account")))?
        .to_string();
    let now = pcp::now_ms();
    if let Some(held) = Table::<Mirror>::new().get(&name).await? {
        if now.saturating_sub(held.read_at) < fresh_for(&held) {
            return Ok(held.found.then_some(held.profile));
        }
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        display_name: String,
        bio: String,
    }
    #[derive(Deserialize)]
    struct Data {
        profile: Option<Row>,
        /// Where the picture is; empty: the account has none.
        #[serde(default)]
        avatar: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        errors: Option<serde_json::Value>,
    }
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    // (Whether the account has a picture is the service's to say: a new
    // account has none, and the address of a picture that is not there
    // answers "not found" to every page that shows the account.)
    let asked = format!(
        r#"query {{ profile(account: "{name}") {{ displayName bio }} avatar(account: "{name}") }}"#
    );
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(asked).await?.into_bytes(),
            block: None,
        },
    };
    let text = String::from_utf8(read.body)
        .map_err(|_| Error::new("the profiles service's answer is not text"))?;
    let answer: Answer = serde_json::from_str(&text)
        .map_err(|e| Error::new(format!("the profiles service's answer: {e}")))?;
    let data = match (answer.data, answer.errors) {
        (Some(data), _) => data,
        (None, errors) => {
            return Err(Error::new(format!(
                "the profiles service refused the query: {}",
                errors.unwrap_or_default()
            )))
        }
    };
    let profile = data.profile.map(|row| Profile {
        account: name.clone(),
        display_name: row.display_name,
        bio: row.bio,
        avatar: data.avatar.clone(),
    });
    // An answer of an earlier block than what is held (the user's own
    // change, applied since; an answer that was on its way) is dropped:
    // what is held stays, and is what is answered. (The user's own change
    // is as of the block the node answered its push with, which is
    // published: an answer of that block or later stands.)
    if let Some(held) = Table::<Mirror>::new().get(&name).await? {
        if pcp::stamp::order(held.block.as_ref(), read.block.as_ref()) == pcp::stamp::Order::Older {
            return Ok(held.found.then_some(held.profile));
        }
    }
    let mirror = Mirror {
        account: name,
        found: profile.is_some(),
        profile: profile.clone().unwrap_or_default(),
        read_at: now,
        block: read.block,
    };
    Table::<Mirror>::new().put(&mirror).await?;
    Ok(profile)
}

/// Whether the host could have a record for `app`: another app than this
/// one, by a name an app can have. (The host refuses the rest.)
fn vouchable(app: &str) -> bool {
    app != host::service() && envelope::valid_app(app)
}

/// Right after a row of `Permission` was written for `app`: the host is
/// told that the user gave it here, in this app's own view
/// ([`host::vouch`]), and only when this is on a request that view started.
/// A host that keeps no such record answers ok.
///
/// If the host refuses, the table goes back to what it was (`before`: the
/// row that was there, or none) and the host's failure is the answer: what
/// Profiles lists as allowed is what the host knows of.
async fn vouch(written: &Permission, before: Option<&Permission>) -> Result<()> {
    let app = written.app.clone();
    if host::origin() == host::service() && vouchable(&app) {
        if let Err(refused) = host::vouch(app.clone()).await {
            let table = Table::<Permission>::new();
            match before {
                Some(row) => table.put_if(row, Some(written)).await?,
                None => table.erase_if(&app, written).await?,
            };
            emit().permission_changed(app);
            return Err(refused);
        }
    }
    Ok(())
}

/// Right after the row of `Permission` for `app` was removed (the table
/// has one row for an app, so none remains): the host forgets its record
/// ([`host::unvouch`]). Said also when no row was there: it changes nothing.
async fn unvouch(app: &str) -> Result<()> {
    if vouchable(app) {
        // The row is gone and the views were told; only the host's note is
        // left. The failure has a kind of its own: the removal stands, and
        // the same command again tells the host again.
        host::unvouch(app).await.map_err(|error| {
            Error::of(
                kind::UNVOUCH_FAILED,
                format!("{app}'s permission is taken back here, but the host could not be told to forget it ({}): take it back again", error.text()),
            )
        })?;
    }
    Ok(())
}

fn asking(row: Asked) -> Asking {
    Asking {
        id: row.id,
        app: row.app,
        origin: row.origin,
        what: row.what,
        account: row.account,
        asked_at: row.asked_at,
    }
}

/// 16 bytes of the host's randomness (WASI `random_get`, which every host
/// of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// A new request's id: 128 random bits as 32 hex digits. It grants
/// nothing: it names a record on this device.
fn new_id() -> Result<String> {
    Ok(random_bytes()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// The waiting request of `app`: the one on record, or a new one. One for
/// an app, however often and however many at once it asks before the user
/// decided.
async fn request_of(app: &str, origin: &str, account: &str) -> Result<String> {
    if let Some(id) = STATE.with(|s| s.borrow().asked.get(app).cloned()) {
        return Ok(id);
    }
    let waiting = Table::<Asked>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?;
    let on_record = waiting
        .nodes()
        .find(|row| row.app == app)
        .map(|row| row.id.clone());
    // (Nothing is awaited between looking and saying: a call that came
    // meanwhile has said its id, and that is the one.)
    let made = match on_record {
        Some(id) => Some((id, false)),
        None => Some((new_id()?, true)),
    };
    let (id, new) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.asked.get(app) {
            Some(id) => (id.clone(), false),
            None => {
                let (id, new) = made.expect("one of the two");
                s.asked.insert(app.to_string(), id.clone());
                (id, new)
            }
        }
    });
    if new {
        Table::<Asked>::new()
            .put(&Asked {
                id: id.clone(),
                app: app.to_string(),
                origin: origin.to_string(),
                what: api::what::PROFILES.to_string(),
                account: account.to_string(),
                asked_at: pcp::now_ms() / 1000,
            })
            .await?;
        emit().requests_changed();
    }
    Ok(id)
}

/// Whether the question about `app` is brought in front of the user by
/// this call: the first time, again a day after it was put off, and for
/// the calls that come together with one that raised it (they join the
/// same question). Otherwise the request waits in Profiles and the caller
/// is told so at once: an app cannot ask until it wears the user down.
async fn raises(app: &str) -> Result<bool> {
    let kept = Table::<Raised>::new()
        .get(&app.to_string())
        .await?
        .map(|row| row.at)
        .unwrap_or(0);
    let now = pcp::now_ms();
    let (raise, write) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let last = kept.max(s.raised.get(app).copied().unwrap_or(0));
        let since = now.saturating_sub(last);
        if last == 0 || since >= RAISE_AGAIN_MS {
            s.raised.insert(app.to_string(), now);
            (true, true)
        } else {
            (since < SAME_QUESTION_MS, false)
        }
    });
    if write {
        Table::<Raised>::new()
            .put(&Raised {
                app: app.to_string(),
                at: now,
            })
            .await?;
    }
    Ok(raise)
}

/// What is kept of a question about `app` is forgotten: it was decided, or
/// the user wants to be asked again.
async fn forget_question(app: &str) -> Result<()> {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.asked.remove(app);
        s.raised.remove(app);
    });
    Table::<Raised>::new().erase(&app.to_string()).await?;
    Ok(())
}

/// Whether `app` (another app's plugin: the broker's word for who is
/// calling) may read profiles. If the user has not said, they decide, in
/// Profiles' own view, ONCE: the request is written down, the client is
/// asked to present that view, and the caller is told `needs-user` at
/// once. Nothing waits here. Both answers are kept (`Permission`,
/// `Declined`) and neither is asked about again.
async fn allowed(app: &str, origin: &str, account: &str) -> Result<()> {
    if Table::<Permission>::new()
        .get(&app.to_string())
        .await?
        .is_some()
    {
        return Ok(());
    }
    if Table::<Declined>::new()
        .get(&app.to_string())
        .await?
        .is_some()
    {
        return Err(Error::of(
            kind::DECLINED,
            format!("you did not let {app} read profiles"),
        ));
    }
    let id = request_of(app, origin, account).await?;
    let service = host::service();
    if raises(app).await? {
        // Shown now, or not (nobody is there; a client that cannot switch
        // views now): the request is on record either way.
        let _ = host::present("request", id.clone()).await;
    }
    Err(Error::needs_user(
        &service,
        &id,
        format!("whether {app} may read profiles is yours to decide, in {service}"),
    ))
}

/// The invite app's plugin's one method this one calls, declared here so
/// that this crate does not link the invite app's.
mod invite_app {
    use psibase_client_plugin::interface;
    pub const INVITE: &str = "invite";
    interface! {
        pub trait Invite = "invite" {
            fn made_me(id: u32) -> bool;
        }
    }
}

impl ApiHandler for Profiles {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Profiles".to_string(),
            ..Default::default()
        };
        let user = host::user();
        if user.is_empty() {
            card.lines.push("Sign in to say who you are".to_string());
            return Ok(card);
        }
        card.lines.push(
            match read(&user)
                .await?
                .map(|p| p.display_name)
                .filter(|name| !name.is_empty())
            {
                Some(name) => format!("You are {name}"),
                None => "You have no display name yet".to_string(),
            },
        );
        let waiting = Table::<Asked>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .edges
            .len();
        if waiting > 0 {
            card.notice = format!("{waiting} asking to read profiles: yours to decide");
        }
        Ok(card)
    }

    async fn profile(&self, account: String) -> Result<Option<Profile>> {
        let sender = host::sender();
        if own_view() {
            return read(&account).await;
        }
        // Another app's plugin. (A view reaches only its own app's plugin,
        // so a sender that is a view here is this app's own, handled above.)
        if envelope::is_view(&sender) || sender == envelope::HOST {
            return Err(Error::new("a profile is asked for by an app's plugin"));
        }
        signed_in()?;
        allowed(&sender, &host::origin(), &account).await?;
        read(&account).await
    }

    async fn profiles(&self, accounts: Vec<String>) -> Result<Vec<Profile>> {
        if accounts.len() > profiles_client_api::MAX_PROFILES {
            return Err(Error::new(format!(
                "at most {} profiles are read in one call",
                profiles_client_api::MAX_PROFILES
            )));
        }
        let sender = host::sender();
        if !own_view() {
            if envelope::is_view(&sender) || sender == envelope::HOST {
                return Err(Error::new("a profile is asked for by an app's plugin"));
            }
            signed_in()?;
            // One decision for the whole call (and one request on record,
            // named by the first account asked for).
            let Some(first) = accounts.first() else {
                return Ok(Vec::new());
            };
            allowed(&sender, &host::origin(), first).await?;
        }
        let mut answer = Vec::with_capacity(accounts.len());
        for account in accounts {
            // A name that is no account has no profile: the entry is empty,
            // and the others are still answered.
            let profile = match AccountNumber::from_exact(&account) {
                Ok(_) => read(&account).await?,
                Err(_) => None,
            };
            answer.push(profile.unwrap_or_else(|| Profile {
                account,
                ..Profile::default()
            }));
        }
        Ok(answer)
    }

    async fn made_by_invite(&self, id: u32) -> Result<bool> {
        own_view_only()?;
        // The invite app's word, about who is signed in: nothing is asked of the node from here.
        invite_app::invite::Proxy(psibase_client_plugin::Remote::new(invite_app::INVITE))
            .made_me(id)
            .await
    }

    async fn my_profile(&self) -> Result<Profile> {
        own_view_only()?;
        let user = signed_in()?;
        Ok(read(&user).await?.unwrap_or_else(|| Profile {
            account: user,
            ..Profile::default()
        }))
    }

    async fn save(&self, profile: Option<Words>, provider: Option<String>) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if profile.is_none() && provider.is_none() {
            return Err(Error::new("nothing was changed: there is nothing to save"));
        }
        if let Some(words) = &profile {
            if words.display_name.chars().count() > 50 || words.bio.chars().count() > 300 {
                return Err(Error::new(
                    "a display name is at most 50 characters, the words about yourself 300",
                ));
            }
        }
        if let Some(origin) = &provider {
            if !origin.is_empty() && !provider_form(origin) {
                return Err(Error::new("a provider is a node's address: https://, its host, nothing after (https://node.example)"));
            }
        }
        // ONE TRANSACTION for all of it: one press of Save is one thing to
        // sign, and to an account that acts through others' approval one
        // thing to approve.
        let mut transaction = host::transaction();
        if let Some(words) = &profile {
            // The service's `setProfile(display_name, bio)`.
            transaction.add(
                "setProfile",
                psio::to_pssz(&(words.display_name.clone(), words.bio.clone())),
            );
        }
        if let Some(origin) = &provider {
            // The service's `setProvider(origin)`.
            transaction.add("setProvider", psio::to_pssz(&(origin.clone(),)));
        }
        let applied = transaction.submit().await?;
        if let Some(words) = profile {
            // What is held of the user's own profile is what was just set: the
            // transaction is in a published block, and the plugin knows what
            // it said: nothing is read again to learn of it.
            // (Its picture is not changed by this: it is the one held, if any.)
            let avatar = Table::<Mirror>::new()
                .get(&user)
                .await?
                .filter(|held| held.found)
                .map(|held| held.profile.avatar)
                .unwrap_or_default();
            // As of the block the transaction was applied in: a read answered
            // at an earlier block never puts the old profile back. (The
            // service emits no event for a profile changing: that is a gap in
            // the SERVICE; another device's change is seen at the next read.)
            Table::<Mirror>::new()
                .put(&Mirror {
                    account: user.clone(),
                    found: true,
                    profile: Profile {
                        account: user.clone(),
                        display_name: words.display_name,
                        bio: words.bio,
                        avatar,
                    },
                    read_at: pcp::now_ms(),
                    block: applied.block.clone(),
                })
                .await?;
        }
        if let Some(origin) = provider {
            // Held as of the block it was applied in, as the profile is.
            Table::<ProviderMirror>::new()
                .put(&ProviderMirror {
                    account: user,
                    origin,
                    read_at: pcp::now_ms(),
                    block: applied.block.clone(),
                })
                .await?;
        }
        emit().profile_changed();
        Ok(applied.id)
    }

    async fn set_picture(&self, image: String, content_type: String) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let Some(kind) = psibase::image_content_type::parse(&content_type) else {
            return Err(Error::new("a picture is a PNG, JPEG, WebP or GIF image"));
        };
        let Some(bytes) = from_base64(&image) else {
            return Err(Error::new("the picture could not be read"));
        };
        if bytes.is_empty() || bytes.len() > MAX_PICTURE {
            return Err(Error::new("a picture is at most 100 KiB"));
        }
        let mut transaction = host::transaction();
        // The service's `uploadAvatar(image, contentType)`.
        transaction.add("uploadAvatar", psio::to_pssz(&(bytes, kind)));
        let applied = transaction.submit().await?;
        // What is held of the user's own profile now has a picture, at the
        // one address the service serves it from; the rest is as it was.
        // (An account that has made no profile yet has none to hold: the
        // service says a picture only with a profile, so the view sets the
        // profile too.)
        if let Some(held) = Table::<Mirror>::new()
            .get(&user)
            .await?
            .filter(|held| held.found)
        {
            let profile = Profile {
                avatar: format!("/avatar/{user}"),
                ..held.profile
            };
            Table::<Mirror>::new()
                .put(&Mirror {
                    account: user.clone(),
                    found: true,
                    profile,
                    read_at: pcp::now_ms(),
                    block: applied.block.clone(),
                })
                .await?;
        }
        emit().profile_changed();
        Ok(applied.id)
    }

    async fn provider(&self, account: String) -> Result<String> {
        let sender = host::sender();
        if own_view() {
            return read_provider(&account).await;
        }
        if envelope::is_view(&sender) || sender == envelope::HOST {
            return Err(Error::new("a provider is asked for by an app's plugin"));
        }
        signed_in()?;
        allowed(&sender, &host::origin(), &account).await?;
        read_provider(&account).await
    }

    async fn permissions(&self, page: Page) -> Result<Connection<Granted>> {
        own_view_only()?;
        Ok(Table::<Permission>::new()
            .range(page)
            .await?
            .map(|row| Granted {
                app: row.app,
                what: row.what,
                since: row.since,
            }))
    }

    async fn revoke(&self, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Permission>::new().erase(&app).await?;
        // Taken back on purpose: the app is asked about again the next
        // time it wants a profile.
        forget_question(&app).await?;
        emit().permission_changed(app.clone());
        // One row for an app: none remains. The host forgets its record.
        unvouch(&app).await
    }

    async fn grant(&self, app: String) -> Result<()> {
        own_view_only()?;
        let app = AccountNumber::from_exact(&app)
            .map_err(|_| Error::new(format!("{app} is not an app's name")))?
            .to_string();
        let before = Table::<Permission>::new().get(&app).await?;
        let written = Permission {
            app: app.clone(),
            what: api::what::PROFILES.to_string(),
            since: pcp::now_ms() / 1000,
        };
        Table::<Permission>::new().put(&written).await?;
        // A no that was kept is over, and so is a request of it that waited.
        Table::<Declined>::new().erase(&app).await?;
        let waiting = Table::<Asked>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?;
        let mut dropped = false;
        for row in waiting.nodes().filter(|row| row.app == app) {
            Table::<Asked>::new().erase(&row.id).await?;
            dropped = true;
        }
        forget_question(&app).await?;
        if dropped {
            emit().requests_changed();
        }
        emit().permission_changed(app.clone());
        vouch(&written, before.as_ref()).await
    }

    async fn declined(&self, page: Page) -> Result<Connection<Granted>> {
        own_view_only()?;
        Ok(Table::<Declined>::new()
            .range(page)
            .await?
            .map(|row| Granted {
                app: row.app,
                what: row.what,
                since: row.since,
            }))
    }

    async fn ask_again(&self, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Declined>::new().erase(&app).await?;
        forget_question(&app).await?;
        emit().permission_changed(app);
        Ok(())
    }

    async fn requests(&self, page: Page) -> Result<Connection<Asking>> {
        own_view_only()?;
        Ok(Table::<Asked>::new().range(page).await?.map(asking))
    }

    async fn pending_request(&self, id: String) -> Result<Option<Asking>> {
        own_view_only()?;
        Ok(Table::<Asked>::new().get(&id).await?.map(asking))
    }

    async fn answer_request(&self, id: String, allow: bool) -> Result<()> {
        // The decision is the user's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        own_view_only()?;
        let Some(row) = Table::<Asked>::new().get(&id).await? else {
            return Err(Error::new("that request is not waiting any more"));
        };
        if allow {
            let before = Table::<Permission>::new().get(&row.app).await?;
            let written = Permission {
                app: row.app.clone(),
                what: row.what.clone(),
                since: pcp::now_ms() / 1000,
            };
            Table::<Permission>::new().put(&written).await?;
            emit().permission_changed(row.app.clone());
            // A host that refuses: the permission is taken out again and
            // the request stays as it was, waiting; the failure is the
            // host's. Nothing is half decided.
            vouch(&written, before.as_ref()).await?;
            Table::<Declined>::new().erase(&row.app).await?;
        } else {
            // Refused: kept, as a permission is. The app is not asked
            // about again until the user says so in Profiles' own view.
            Table::<Declined>::new()
                .put(&Declined {
                    app: row.app.clone(),
                    what: row.what.clone(),
                    since: pcp::now_ms() / 1000,
                })
                .await?;
            emit().permission_changed(row.app.clone());
        }
        Table::<Asked>::new().erase(&id).await?;
        forget_question(&row.app).await?;
        emit().requests_changed();
        // Done: the client goes back to where the user was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Permission, Asked, Mirror, ProviderMirror, Declined, Raised],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Profiles, &m.method, &m.body).await
    },
}
