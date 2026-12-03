//! The profiles service's client plugin: `profiles`'s `/client-plugin.wasm`.
//!
//! It owns the user's decisions about who reads profiles: the persistent
//! table `Permission` (kept by the host, for this device and this user),
//! and the question that fills it. What it reads of the chain it asks of
//! its own service and keeps for a while.

pub use profiles_client_api as api;

use api::{events, ApiHandler, Asking, Granted, Profile};
use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, envelope, host, kind, table, Connection, Error, Notify, Page, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::BTreeSet;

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
    /// Not 0: this is the user's own change, held on the word that it is
    /// "in block N" (a block still being made): until this time (ms)
    /// unless a read at that block or later confirms it; then read again.
    pub provisional_until: u64,
}
table!(Mirror as "Profile", transient, String, |row| row.account.clone());

const FRESH_MS: u64 = 60_000;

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
    /// Apps the user refused, until this instance ends.
    refused: BTreeSet<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Profiles;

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
    let name = AccountNumber::from_exact(account).map_err(|_| Error::new(format!("{account} is not an account")))?.to_string();
    let now = pcp::now_ms();
    if let Some(held) = Table::<Mirror>::new().get(&name).await? {
        if now.saturating_sub(held.read_at) < fresh_for(&held) && !pcp::stamp::overdue(held.provisional_until, now) {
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
    }
    #[derive(Deserialize)]
    struct Answer {
        data: Option<Data>,
        errors: Option<serde_json::Value>,
    }
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let asked = format!(r#"query {{ profile(account: "{name}") {{ displayName bio }} }}"#);
    let read = match host::read(asked.clone()).await {
        Ok(read) => read,
        Err(_) => pcp::stamp::Stamped { body: host::query(asked).await?.into_bytes(), block: None },
    };
    let text = String::from_utf8(read.body).map_err(|_| Error::new("the profiles service's answer is not text"))?;
    let answer: Answer = serde_json::from_str(&text).map_err(|e| Error::new(format!("the profiles service's answer: {e}")))?;
    let data = match (answer.data, answer.errors) {
        (Some(data), _) => data,
        (None, errors) => return Err(Error::new(format!("the profiles service refused the query: {}", errors.unwrap_or_default()))),
    };
    let profile = data.profile.map(|row| Profile {
        account: name.clone(),
        display_name: row.display_name,
        bio: row.bio,
        avatar: format!("/avatar/{name}"),
    });
    // An answer of an earlier block than what is held (the user's own
    // change, applied since; an answer that was on its way) is dropped:
    // what is held stays, and is what is answered.
    // The user's own change is provisional (see `stamp::judge`): an answer
    // of its block or later that has it confirms it; one that has not
    // replaces it (the change never came to be); past its time the
    // answer stands either way.
    if let Some(held) = Table::<Mirror>::new().get(&name).await? {
        let has_write = profile.as_ref() == Some(&held.profile) && held.found;
        let verdict = pcp::stamp::judge(held.block.as_ref(), held.provisional_until, read.block.as_ref(), has_write, pcp::now_ms());
        if verdict == pcp::stamp::Verdict::Keep {
            return Ok(held.found.then_some(held.profile));
        }
    }
    let mirror = Mirror { account: name, found: profile.is_some(), profile: profile.clone().unwrap_or_default(), read_at: now, block: read.block, provisional_until: 0 };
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
    Asking { id: row.id, app: row.app, origin: row.origin, what: row.what, account: row.account, asked_at: row.asked_at }
}

/// Whether `app` (another app's plugin: the broker's word for who is
/// calling) may read profiles. If the table does not say, the user has to
/// decide, in Profiles' own view: the request is written down, the client
/// is asked to present that view, and the caller is told `needs-user` at
/// once. Nothing waits here.
async fn allowed(app: &str, origin: &str, account: &str) -> Result<()> {
    if Table::<Permission>::new().get(&app.to_string()).await?.is_some() {
        return Ok(());
    }
    if STATE.with(|s| s.borrow().refused.contains(app)) {
        return Err(Error::of(kind::DECLINED, format!("you did not let {app} read profiles")));
    }
    // One request for an app, however often it asks before the user decided.
    let waiting = Table::<Asked>::new().range(Page::first(pcp::page::MAX_PAGE)).await?;
    let id = match waiting.nodes().find(|row| row.app == app) {
        Some(row) => row.id.clone(),
        None => {
            let id = format!("{app}-{}", pcp::now_ms());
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
            id
        }
    };
    // Shown now, or not (nobody is there; a client that cannot switch
    // views now): the request is on record either way.
    let _ = host::present("request", id.clone()).await;
    let service = host::service();
    Err(Error::needs_user(&service, &id, format!("whether {app} may read profiles is yours to decide, in {service}")))
}

impl ApiHandler for Profiles {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card { title: "Profiles".to_string(), ..Default::default() };
        let user = host::user();
        if user.is_empty() {
            card.lines.push("Sign in to say who you are".to_string());
            return Ok(card);
        }
        card.lines.push(match read(&user).await?.map(|p| p.display_name).filter(|name| !name.is_empty()) {
            Some(name) => format!("You are {name}"),
            None => "You have no display name yet".to_string(),
        });
        let waiting = Table::<Asked>::new().range(Page::first(pcp::page::MAX_PAGE)).await?.edges.len();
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

    async fn my_profile(&self) -> Result<Profile> {
        own_view_only()?;
        let user = signed_in()?;
        Ok(read(&user).await?.unwrap_or_else(|| Profile { account: user, ..Profile::default() }))
    }

    async fn set_profile(&self, display_name: String, bio: String) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if display_name.chars().count() > 50 || bio.chars().count() > 300 {
            return Err(Error::new("a display name is at most 50 characters, the words about yourself 300"));
        }
        let mut transaction = host::transaction();
        // The service's `setProfile(display_name, bio)`.
        transaction.add("setProfile", psio::to_pssz(&(display_name.clone(), bio.clone())));
        let applied = transaction.submit().await?;
        // What is held of the user's own profile is what was just set: the
        // transaction is applied, and the plugin knows what it said. (Not
        // read again from the node at once: a query answered right after
        // "applied" can still be of the block before.)
        let profile = Profile { account: user.clone(), display_name, bio, avatar: format!("/avatar/{user}") };
        // As of the block the transaction was applied in: a read answered
        // at an earlier block never puts the old profile back. (The
        // service emits no event for a profile changing: that is a gap in
        // the SERVICE; another device's change is seen at the next read.)
        Table::<Mirror>::new().put(&Mirror { account: user.clone(), found: true, profile, read_at: pcp::now_ms(), block: applied.block.clone(), provisional_until: pcp::now_ms() + pcp::stamp::PROVISIONAL_MS }).await?;
        emit().profile_changed();
        Ok(applied.id)
    }

    async fn permissions(&self, page: Page) -> Result<Connection<Granted>> {
        own_view_only()?;
        Ok(Table::<Permission>::new().range(page).await?.map(|row| Granted { app: row.app, what: row.what, since: row.since }))
    }

    async fn revoke(&self, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Permission>::new().erase(&app).await?;
        // Taken back on purpose: the app is asked about again, also in
        // this session.
        STATE.with(|s| s.borrow_mut().refused.remove(&app));
        emit().permission_changed(app.clone());
        // One row for an app: none remains. The host forgets its record.
        unvouch(&app).await
    }

    async fn grant(&self, app: String) -> Result<()> {
        own_view_only()?;
        let app = AccountNumber::from_exact(&app).map_err(|_| Error::new(format!("{app} is not an app's name")))?.to_string();
        let before = Table::<Permission>::new().get(&app).await?;
        let written = Permission { app: app.clone(), what: api::what::PROFILES.to_string(), since: pcp::now_ms() / 1000 };
        Table::<Permission>::new().put(&written).await?;
        STATE.with(|s| s.borrow_mut().refused.remove(&app));
        emit().permission_changed(app.clone());
        vouch(&written, before.as_ref()).await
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
            let written = Permission { app: row.app.clone(), what: row.what.clone(), since: pcp::now_ms() / 1000 };
            Table::<Permission>::new().put(&written).await?;
            emit().permission_changed(row.app.clone());
            // A host that refuses: the permission is taken out again and
            // the request stays as it was, waiting; the failure is the
            // host's. Nothing is half decided.
            vouch(&written, before.as_ref()).await?;
        } else {
            // Refused: nothing is saved; not asked about again in this session.
            STATE.with(|s| s.borrow_mut().refused.insert(row.app.clone()));
            emit().permission_changed(row.app.clone());
        }
        Table::<Asked>::new().erase(&id).await?;
        emit().requests_changed();
        // Done: the client goes back to where the user was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Permission, Asked, Mirror],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Profiles, &m.method, &m.body).await
    },
}
