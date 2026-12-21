//! Chat's client plugin: `chat`'s `/client/client-plugin.wasm`.
//!
//! The app's whole client side, the same bytes under any client.
//!
//! - [`answers`]: the one module of query text and answer parsing.
//! - [`badge`]: what waits for the person, for the app's icon: the count and the notices.
//! - [`store`]: the sealed tables on the device.
//! - [`engine`]: memory, the receive and send pipelines, the work owed the chain.
//! - [`carrier`]: which carrier takes a sealed message: the direct channels, or the chain's mailbox.
//! - [`direct`]: the direct carrier: introductions, the verified data channels, what goes over them.
//! - [`own`]: what two devices of one account hold, so that each asks the other for what it lacks.
//! - [`query`]: the live schema, answered from what the engine holds in memory.
//! - [`live`]: when an open live query is answered again.
//! - Here: the interface's methods. Only this app's own view is answered, but for `card`.

pub use chat_client_api as api;

pub mod answers;
pub mod badge;
pub mod carrier;
pub mod direct;
pub mod engine;
pub mod live;
pub mod names;
pub mod own;
pub mod query;
pub mod rand;
pub mod store;

use api::ApiHandler;
use chat_core::wire::{
    self, Account, Attachment, Body, Create, Members, Name, PictureRef, React, Text, What,
};
use chat_core::{conv as ids, Id};
use engine::{account, changed, hex, id_of, identity, lock, mine, name, state_key, with};
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, Connection, Edge, Error, Page, PageInfo, Remote, Result,
};
use std::collections::BTreeMap;
use store::{code, ConvRow, Msg, CHUNK};

/// For how long what Profiles said of an account is answered from memory,
/// and for how long it is not asked again after it refused.
const NAME_FRESH_MS: u64 = 60_000;
const REFUSED_MS: u64 = 30_000;

/// Whether Contacts lets Chat look names up (`resolve`), as this instance
/// knows it. A `resolve` that is not allowed yet makes Contacts put its
/// question to the user, over Chat's page: so `people`, which a view calls
/// at every key, resolves only where this says `Allowed`, and what is not
/// known is asked of Contacts' `resolve_allowed`, which asks nobody. Only
/// `people_in_contacts` (the user's own press) may raise the question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lookup {
    Unknown,
    Allowed,
    /// Not allowed (yet), refused, or put off.
    No,
}

thread_local! {
    static LOOKUP: std::cell::Cell<Lookup> = const { std::cell::Cell::new(Lookup::Unknown) };
}

fn contacts() -> contacts_client_api::api::Proxy<Remote> {
    contacts_client_api::api::Proxy(Remote::new(contacts_client_api::SERVICE))
}

/// Whether names are looked up in Contacts as the user types. No question is raised.
async fn lookup_allowed() -> bool {
    if LOOKUP.get() == Lookup::Unknown {
        LOOKUP.set(if contacts().resolve_allowed().await.unwrap_or(false) {
            Lookup::Allowed
        } else {
            Lookup::No
        });
    }
    LOOKUP.get() == Lookup::Allowed
}

/// What `filter` stands for in Contacts. `ask`: the user pressed for it,
/// so Contacts may put its question to them (the call waits for as long as
/// they take: no time of the plugin's), and its refusal is the caller's.
/// Not `ask`: only where Chat is allowed already, and a refusal (the
/// permission was taken back meanwhile) is nothing found.
async fn in_contacts(filter: &str, ask: bool) -> Result<Option<String>> {
    if ask {
        let resolved =
            contacts_client_api::api::Proxy(Remote::new(contacts_client_api::SERVICE).timeout(0))
                .resolve(filter.to_string())
                .await;
        LOOKUP.set(if resolved.is_ok() {
            Lookup::Allowed
        } else {
            Lookup::No
        });
        return resolved;
    }
    if !lookup_allowed().await {
        return Ok(None);
    }
    Ok(contacts()
        .resolve(filter.to_string())
        .await
        .unwrap_or_else(|_| {
            LOOKUP.set(Lookup::No);
            None
        }))
}

struct Chat;

/// The user, for this app's own view and nobody else.
fn me() -> Result<String> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Chat app's own view"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn not_built<T>() -> Result<T> {
    Err(Error::new(api::NOT_BUILT))
}

/// The status as memory has it (the device's id only where the seed is
/// open). Where the seed that is open is ANOTHER account's than the one
/// signed in, nothing is known of this one but who it is and how
/// introductions travel: the call `status` and the query's say that.
pub(crate) fn status_of(core: &engine::Core, user: &str) -> api::Status {
    let status = api::Status {
        user: user.to_string(),
        unlocked: core.identity.is_some(),
        published: core.published(),
        mismatch: core.mismatch(),
        key_version: core.chain_row.as_ref().map_or(0, |row| row.0),
        device: if core.identity.is_some() {
            hex(&core.device)
        } else {
            String::new()
        },
        introducer: direct::introducer().to_string(),
        pending: core.pending(),
    };
    if core.anothers() {
        return api::Status {
            user: status.user,
            introducer: status.introducer,
            ..Default::default()
        };
    }
    status
}

async fn status_now() -> Result<api::Status> {
    let user = host::user();
    let mut status = with(|core| status_of(core, &user));
    if !status.unlocked && !user.is_empty() {
        // The device's id is kept from the first unlock on.
        status.device = pcp::Table::<store::Device>::new()
            .get(&user)
            .await?
            .map(|row| hex(&row.id))
            .unwrap_or_default();
    }
    Ok(status)
}

// ------------------------------------------------------------------- lines

fn state_word(state: u8) -> &'static str {
    match state {
        code::SENDING => api::state::SENDING,
        code::WAITING => api::state::WAITING,
        code::DELIVERED => api::state::DELIVERED,
        code::READ => api::state::READ,
        code::FAILED => api::state::FAILED,
        _ => api::state::SENT,
    }
}

fn kind_word(kind: u8) -> &'static str {
    match kind {
        code::MISSED => api::kind::MISSED,
        code::GROUP => api::kind::GROUP,
        code::SAFETY => api::kind::SAFETY,
        _ => api::kind::TEXT,
    }
}

/// HOW AN ANSWER SAYS AN ACCOUNT. A LIVE ANSWER says it by its NAME
/// ([`names::written`]): its bytes go to the view as they are, and nobody
/// after the plugin spells an account. THE ANSWER OF A CALL says it as it
/// always did, by the text of its number ([`engine::name`]): the host
/// spells those.
pub(crate) type Words = fn(Account) -> String;

pub(crate) fn message_line(
    msg: Msg,
    at_ms: u64,
    me: Account,
    request: bool,
    say: Words,
) -> api::MessageLine {
    api::MessageLine {
        id: hex(&msg.id),
        from: say(msg.from),
        mine: msg.from == me,
        // (The time it stands at: never one that has not come yet.)
        sent_ms: at_ms,
        kind: kind_word(msg.kind).to_string(),
        text: msg.text,
        reply_to: msg.reply_to.map(|id| hex(&id)),
        reply_preview: msg.reply_preview,
        reactions: msg
            .reactions
            .into_iter()
            .map(|r| api::Reaction {
                emoji: r.emoji,
                by: r.by.into_iter().map(say).collect(),
            })
            .collect(),
        // Nothing of a request's attachments is shown before it is accepted.
        attachments: if request {
            Vec::new()
        } else {
            msg.attachments
                .into_iter()
                .enumerate()
                .map(|(index, a)| api::AttachmentLine {
                    index: index as u32,
                    name: a.name,
                    mime: a.mime,
                    size: a.size,
                })
                .collect()
        },
        state: state_word(msg.state).to_string(),
        note: msg.note,
    }
}

/// A conversation's title: a group's name, which somebody GAVE it and
/// its row holds; for the conversation of the user with itself, "Notes to
/// self"; and for any other conversation of two THE OTHER ACCOUNT, said
/// when the answer is made (`say`) and never from the row: a row's `title`
/// is a group's. (A row an earlier plugin wrote holds the text of the
/// other account's number there. It is not read.)
pub(crate) fn title_of(me: Account, row: &ConvRow, say: Words) -> String {
    if row.group {
        row.title.clone()
    } else if row.peer == me {
        api::NOTES_TITLE.to_string()
    } else {
        say(row.peer)
    }
}

pub(crate) fn conv_line(core: &engine::Core, row: &ConvRow, say: Words) -> api::ConvLine {
    api::ConvLine {
        conv: hex(&row.id),
        group: row.group,
        peer: (!row.group).then(|| say(row.peer)),
        title: title_of(core.me, row, say),
        last_text: row.last_text.clone(),
        last_at_ms: row.last_at_ms,
        last_from: (row.last_from != 0).then(|| say(row.last_from)),
        unread: row.unread,
        request: row.request,
        safety_changed: row.safety,
        online: !row.group && row.peer != core.me && direct::online(row.peer),
        waiting: core.outbox.values().any(|out| {
            out.conv == row.id && (out.state == code::WAITING || out.state == code::HELD)
        }),
        picture: picture_of(core, row),
    }
}

/// A group's picture, for a view: the hash of the one its log names, where
/// the bytes are here. Nothing of a request is shown before it is accepted.
fn picture_of(core: &engine::Core, row: &ConvRow) -> Option<String> {
    if !row.group || row.request {
        return None;
    }
    core.picture(&row.id).map(|picture| hex(&picture.hash))
}

/// What a view may give as a group's picture: small, and a picture.
fn picture_ref(picture: &api::OutPicture) -> Result<PictureRef> {
    if picture.bytes.is_empty() || picture.bytes.len() > wire::MAX_PICTURE_BYTES {
        return Err(Error::new(format!(
            "a group's picture is 1 to {} bytes: the view makes it small before it is set",
            wire::MAX_PICTURE_BYTES
        )));
    }
    if !wire::PICTURE_MIMES.contains(&picture.mime.as_str()) {
        return Err(Error::new(format!(
            "a group's picture is one of {}",
            wire::PICTURE_MIMES.join(", ")
        )));
    }
    Ok(PictureRef::of(&picture.bytes, &picture.mime))
}

/// A page of a list that is whole in memory: each row with its cursor.
fn page_of<T>(all: Vec<(String, T)>, page: &Page) -> Result<Connection<T>> {
    let (size, forward) = page.size()?;
    let total = all.len();
    let at = |cursor: &Option<String>| {
        cursor
            .as_ref()
            .map(|cursor| {
                all.iter()
                    .position(|(c, _)| c == cursor)
                    .ok_or_else(|| Error::new("not a cursor of this list"))
            })
            .transpose()
    };
    let (start, end) = if forward {
        let start = at(&page.after)?.map_or(0, |at| at + 1);
        (start, (start + size).min(total))
    } else {
        let end = at(&page.before)?.unwrap_or(total);
        (end.saturating_sub(size), end)
    };
    let edges: Vec<Edge<T>> = all
        .into_iter()
        .skip(start)
        .take(end - start)
        .map(|(cursor, node)| Edge { node, cursor })
        .collect();
    let page_info = PageInfo {
        has_next_page: end < total,
        has_previous_page: start > 0,
        start_cursor: edges
            .first()
            .map(|edge| edge.cursor.clone())
            .unwrap_or_default(),
        end_cursor: edges
            .last()
            .map(|edge| edge.cursor.clone())
            .unwrap_or_default(),
    };
    Ok(Connection {
        edges,
        page_info,
        block: 0,
    })
}

fn conv_row(conv: &str) -> Result<(Id, ConvRow)> {
    let id = id_of(conv)?;
    with(|core| core.convs.get(&id).cloned())
        .map(|row| (id, row))
        .ok_or_else(|| Error::new("no such conversation"))
}

/// A conversation something can be sent to: who it goes to, the user
/// aside. NOBODY, for the conversation with oneself and for a group whose
/// only member is the user: what is written there is kept on this device
/// (`engine::send_body`).
fn recipients(id: &Id, row: &ConvRow) -> Result<Vec<Account>> {
    if row.request {
        return Err(Error::new("accept the request first"));
    }
    with(|core| {
        if !row.group {
            return Ok(if row.peer == core.me {
                Vec::new()
            } else {
                vec![row.peer]
            });
        }
        let group = core
            .groups
            .get(id)
            .filter(|group| group.is_member(core.me))
            .ok_or_else(|| Error::new("you are not a member of this group any more"))?;
        Ok(group
            .members()
            .iter()
            .copied()
            .filter(|account| *account != core.me)
            .collect())
    })
}

/// The accounts a conversation shows as its members: a group's members,
/// or the other account of a conversation of two.
fn members_of(core: &engine::Core, id: &Id, row: &ConvRow) -> Vec<Account> {
    match core.groups.get(id).filter(|_| row.group) {
        Some(group) => group.members().iter().copied().collect(),
        None => vec![row.peer],
    }
}

/// Who a conversation's messages go to, for a direct channel: nobody for a request.
fn others_of(id: &Id, row: &ConvRow) -> Vec<Account> {
    if row.request {
        Vec::new()
    } else {
        recipients(id, row).unwrap_or_default()
    }
}

/// A CONVERSATION IS OPENED (the call `conversation`, and the intent
/// `opened`): the work that starts, and what Profiles says of its members.
async fn open_conv(id: &Id, row: &ConvRow) -> BTreeMap<String, (String, String)> {
    // What waits in it for the other account's first chat key is looked at again.
    if engine::holds(id) {
        if let Err(error) = engine::recheck_held().await {
            pcp::log(&format!(
                "chat: what is held was not looked at again: {error}"
            ));
        }
    }
    // A direct channel to the people in it is wanted (through the dock's introducer only: opening a
    // conversation never costs a transaction).
    if let Err(error) = direct::want(&others_of(id, row), false).await {
        pcp::log(&format!("chat: no introduction was sent: {error}"));
    }
    // (Profiles is asked about an account by the text of its number, and what it says is held by that text.)
    let members: Vec<String> = with(|core| members_of(core, id, row))
        .into_iter()
        .map(name)
        .collect();
    // (Opening a conversation raises no question of Profiles: the members have their names once it answered the list's read.)
    profiles(&members, false).await
}

/// WHAT `conversation` ANSWERS, from what is held and from nothing else.
/// `said`: an account's name and picture as Profiles says them, asked by
/// the text of the account's number. `say`: how the answer says an account.
pub(crate) fn conv_info(
    conv: String,
    id: &Id,
    row: &ConvRow,
    said: impl Fn(&str) -> (String, String),
    say: Words,
) -> api::ConvInfo {
    let is_direct = direct::routable(&others_of(id, row));
    let (user, picture, members, admin, draft, title) = with(|core| {
        let draft = core
            .state
            .as_ref()
            .and_then(|state| state.get(&state_key("draft", id)))
            .map(|text| String::from_utf8_lossy(text).into_owned());
        (
            core.me,
            picture_of(core, row),
            members_of(core, id, row),
            core.groups
                .get(id)
                .filter(|_| row.group)
                .and_then(|group| group.admin())
                .map(say),
            draft.unwrap_or_default(),
            title_of(core.me, row, say),
        )
    });
    api::ConvInfo {
        conv,
        group: row.group,
        title,
        admin,
        members: members
            .into_iter()
            .map(|account| {
                let (name, avatar) = said(&engine::name(account));
                let online = account != user && direct::online(account);
                api::Member {
                    account: say(account),
                    name,
                    nickname: String::new(),
                    avatar,
                    online,
                }
            })
            .collect(),
        request: row.request,
        safety_changed: row.safety,
        draft,
        left: row.left,
        picture,
        direct: is_direct,
    }
}

/// The conversation a text names, where there is one: by its key.
pub(crate) fn held_conv(conv: &str) -> Option<(Id, ConvRow)> {
    let id = id_of(conv).ok()?;
    with(|core| core.convs.get(&id).cloned()).map(|row| (id, row))
}

fn accounts(names: &[String]) -> Result<Vec<Account>> {
    names.iter().map(|name| account(name)).collect()
}

// ------------------------------------------------------------------ people

thread_local! {
    /// Profiles has answered Chat since this instance started: reading is allowed.
    static PROFILES_ANSWERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What Profiles says of these accounts: display name and picture. Chat
/// keeps no copy on the device. Whatever Profiles refuses with (the user
/// has not let Chat read profiles), the accounts are shown by their names.
///
/// WHETHER CHAT MAY READ IS PROFILES' QUESTION TO THE USER, a sheet over
/// Chat's page the first time. `first`: this read may be that first one
/// (the list of the people the account already talks to). Otherwise (a
/// name being typed) Profiles is asked only once it has answered Chat in
/// this instance, as Contacts' plugin does for one contact looked up
/// alone: no key of a search raises a question.
async fn profiles(accounts: &[String], first: bool) -> BTreeMap<String, (String, String)> {
    let now = pcp::now_ms();
    let mut known = BTreeMap::new();
    let mut ask = Vec::new();
    let refused = with(|core| {
        for account in accounts {
            match core
                .names
                .get(account)
                .filter(|held| now.saturating_sub(held.2) < NAME_FRESH_MS)
            {
                Some(held) => {
                    known.insert(account.clone(), (held.0.clone(), held.1.clone()));
                }
                None => ask.push(account.clone()),
            }
        }
        core.profiles_refused_at != 0 && now.saturating_sub(core.profiles_refused_at) < REFUSED_MS
    });
    ask.truncate(profiles_client_api::MAX_PROFILES);
    if ask.is_empty() || refused || !(first || PROFILES_ANSWERED.get()) {
        return known;
    }
    match profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
        .profiles(ask)
        .await
    {
        Ok(read) => {
            let mut another = false;
            with(|core| {
                PROFILES_ANSWERED.set(true);
                for profile in read {
                    let said = (profile.display_name, profile.avatar);
                    let held = core.names.insert(
                        profile.account.clone(),
                        (said.0.clone(), said.1.clone(), now),
                    );
                    another |= held.is_none_or(|held| (held.0, held.1) != said);
                    known.insert(profile.account, said);
                }
            });
            // (What an open query shows of a member may be another now.)
            if another {
                live::say();
            }
        }
        Err(_) => with(|core| core.profiles_refused_at = pcp::now_ms().max(1)),
    }
    known
}

/// `people` (not `ask`) and `people_in_contacts` (`ask`: the user's press).
async fn people_of(filter: String, ask: bool) -> Result<Vec<api::Person>> {
    let user = me()?;
    identity()?;
    let filter = filter.trim().to_lowercase();
    if filter.chars().count() > api::MAX_FILTER {
        return Err(Error::new(format!(
            "at most {} characters",
            api::MAX_FILTER
        )));
    }
    // The user's own account ("Notes to self"), first.
    let own = filter.is_empty()
        || user.contains(&filter)
        || api::NOTES_TITLE.to_lowercase().starts_with(&filter);
    // The accounts of the user's own conversations (never of a request): (account, the nickname it was found by).
    let mut found: Vec<(String, String)> = with(|core| {
        let mut all: Vec<Account> = Vec::new();
        for row in core.convs.values().filter(|row| !row.request) {
            match core.groups.get(&row.id).filter(|_| row.group) {
                Some(group) => all.extend(group.members().iter().copied()),
                None => all.push(row.peer),
            }
        }
        all.sort_unstable();
        all.dedup();
        all.into_iter()
            .filter(|account| *account != core.me)
            .map(name)
            .filter(|name| name.contains(&filter))
            .map(|name| (name, String::new()))
            .collect()
    });
    found.truncate(api::MAX_PEOPLE - 3);
    // THE NAME THAT WAS TYPED, if it can be an account's: the chain says below what it is.
    let typed = Some(filter.clone()).filter(|typed| *typed != user && account(typed).is_ok());
    // (Contacts knows the text as a name for an account: then it is not said to be no account.)
    let mut stands_for = false;
    if !filter.is_empty() {
        // What the text stands for in Contacts (an account's name, or
        // one of the user's nicknames): only where Chat is allowed to ask
        // already, or the user pressed for it (`in_contacts`). Typing
        // never raises Contacts' question.
        let resolved = in_contacts(&filter, ask)
            .await?
            .filter(|candidate| *candidate != user && account(candidate).is_ok());
        if let Some(candidate) = resolved {
            stands_for = true;
            let nickname = if candidate != filter {
                filter.clone()
            } else {
                String::new()
            };
            match found.iter_mut().find(|held| held.0 == candidate) {
                Some(held) if held.1.is_empty() => held.1 = nickname,
                Some(_) => {}
                None => found.push((candidate, nickname)),
            }
        }
        if let Some(typed) = typed
            .as_ref()
            .filter(|typed| !found.iter().any(|held| held.0 == **typed))
        {
            found.push((typed.clone(), String::new()));
        }
    }
    // What the chain says of each: an account with chat keys, an account
    // without (it never opened Chat), or no account at all. Only the name
    // that was typed is answered as "no such account" (and not where it is
    // a nickname of the user's contacts); anything else that is none is
    // left out.
    let numbers: Vec<Account> = found
        .iter()
        .filter_map(|held| account(&held.0).ok())
        .collect();
    let known = engine::chain_accounts(&numbers).await?;
    let mut listed: Vec<(String, String, &'static str, bool)> = Vec::new();
    if own {
        listed.push((user.clone(), String::new(), api::person::READY, true));
    }
    for ((candidate, nickname), known) in found.into_iter().zip(known) {
        let state = match (known.keys.is_some(), known.exists) {
            (true, _) => api::person::READY,
            (false, true) => api::person::NO_KEY,
            (false, false) if Some(&candidate) == typed.as_ref() && !stands_for => {
                api::person::NO_ACCOUNT
            }
            (false, false) => continue,
        };
        listed.push((candidate, nickname, state, false));
    }
    let names: Vec<String> = listed
        .iter()
        .filter(|held| held.2 != api::person::NO_ACCOUNT)
        .map(|held| held.0.clone())
        .collect();
    // (Profiles' question is raised for the people the account talks to, never for its own line alone.)
    let said = profiles(
        &names,
        filter.is_empty() && listed.iter().any(|held| !held.3),
    )
    .await;
    Ok(listed
        .into_iter()
        .map(|(account, nickname, state, me)| {
            let (name, avatar) = said.get(&account).cloned().unwrap_or_default();
            api::Person {
                account,
                nickname,
                name,
                avatar,
                state: state.to_string(),
                me,
            }
        })
        .collect())
}

// ----------------------------------------------------------- the interface

impl ApiHandler for Chat {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        let first = with(|core| {
            if core.user != user {
                LOOKUP.set(Lookup::Unknown);
                PROFILES_ANSWERED.set(false);
            }
            core.me = account(&user).unwrap_or(0);
            core.user = user;
            !std::mem::replace(&mut core.started, true)
        });
        // (A seed that is open and is another account's than this one is dropped, here and now.)
        engine::drop_anothers();
        if first {
            pcp::spawn(engine::follow());
        }
        // (The account may be another now: what the plugin knows of this one is its badge.)
        badge::look();
        // (And what an open query says of it.)
        live::say();
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Chat".to_string(),
            ..Default::default()
        };
        if host::user().is_empty() {
            card.lines.push("Sign in to send messages".to_string());
            return Ok(card);
        }
        // (Another account's seed is open: this account's card is a locked device's.)
        let (unlocked, unread, requests) = with(|core| {
            (
                core.identity.is_some() && !core.anothers(),
                core.convs
                    .values()
                    .filter(|row| !row.request)
                    .map(|row| row.unread)
                    .sum::<u32>(),
                core.convs.values().filter(|row| row.request).count(),
            )
        });
        if !unlocked {
            card.lines
                .push("Open Chat to read your messages".to_string());
            return Ok(card);
        }
        card.lines.push(match unread {
            0 => "No unread messages".to_string(),
            1 => "1 unread message".to_string(),
            n => format!("{n} unread messages"),
        });
        match requests {
            0 => {}
            1 => card.notice = "1 message request waits for you".to_string(),
            n => card.notice = format!("{n} message requests wait for you"),
        }
        Ok(card)
    }

    async fn badge(&self) -> Result<pcp::badge::Badge> {
        let _guard = lock().await;
        let (of, value) = badge::now().await?;
        // (To this app's own view, and only while `of` is the account signed in: the library refuses the rest.)
        pcp::badge::answer(&of, value)
    }

    // ---- identity ----

    async fn status(&self) -> Result<api::Status> {
        me()?;
        status_now().await
    }

    async fn live(&self, query: Vec<u8>) -> Result<pcp::live::Live> {
        me()?;
        live::serve(query).await
    }

    async fn opened(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        identity()?;
        let (id, row) = conv_row(&conv)?;
        open_conv(&id, &row).await;
        // (And where the node sends no events, what came meanwhile is read now: the person acted.)
        engine::refresh().await
    }

    async fn refresh(&self) -> Result<()> {
        me()?;
        mine()?;
        identity()?;
        engine::refresh().await
    }

    async fn make_seed_needed(&self) -> Result<bool> {
        let user = me()?;
        Ok(engine::chain_keys(&[account(&user)?])
            .await?
            .remove(0)
            .is_none())
    }

    async fn unlock(&self, seed: Vec<u8>) -> Result<api::Status> {
        me()?;
        let seed = <[u8; api::SEED_LEN]>::try_from(seed)
            .map_err(|_| Error::new("a chat seed is 32 bytes"))?;
        engine::unlock(seed).await?;
        // The inbox is read behind this answer; what it owes the chain waits for `sync`.
        pcp::spawn(engine::catch_up());
        engine::status_changed();
        changed(&[0; 16]);
        // (The account's other open devices are said hello to, if the page has said the introducer is up.)
        direct::announce().await?;
        status_now().await
    }

    async fn publish_keys(&self) -> Result<api::Status> {
        me()?;
        mine()?;
        let identity = identity()?;
        {
            let _guard = lock().await;
            engine::read_own_row(&identity).await?;
        }
        if !with(|core| core.published()) {
            // The row's version as it is now: another device that set it meanwhile makes this fail, not win.
            let expect = with(|core| core.chain_row.as_ref().map_or(0, |row| row.0));
            let keys = identity.public();
            let mut transaction = host::transaction();
            transaction.add(
                "setKeys",
                carrier::set_keys_args(expect, &keys.enc, &keys.sign),
            );
            transaction.submit().await?;
            with(|core| core.transactions += 1);
            let _guard = lock().await;
            engine::read_own_row(&identity).await?;
        }
        engine::status_changed();
        // What waited for a key (receipts, messages) goes now.
        engine::flush().await?;
        direct::announce().await?;
        status_now().await
    }

    async fn settings_read(&self) -> Result<Option<Vec<u8>>> {
        me()?;
        ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE))
            .app_read(api::SEED_FILE.to_string())
            .await
    }

    async fn settings_write(&self, bytes: Vec<u8>) -> Result<()> {
        me()?;
        if bytes.is_empty() || bytes.len() > api::MAX_SEED_FILE {
            return Err(Error::new(format!(
                "the sealed seed is at most {} bytes",
                api::MAX_SEED_FILE
            )));
        }
        // (Files asks the user, once, whether Chat may keep files for the account: no time of the plugin's.)
        ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE).timeout(0))
            .app_write(api::SEED_FILE.to_string(), bytes)
            .await
    }

    async fn sync(&self) -> Result<u32> {
        me()?;
        mine()?;
        engine::sync().await
    }

    // ---- reading ----

    async fn conversations(&self, page: Page) -> Result<Connection<api::ConvLine>> {
        me()?;
        mine()?;
        identity()?;
        let all = with(|core| {
            let mut rows: Vec<&ConvRow> = core.convs.values().collect();
            rows.sort_by(|a, b| b.last_at_ms.cmp(&a.last_at_ms).then(a.id.cmp(&b.id)));
            rows.into_iter()
                .map(|row| (hex(&row.id), conv_line(core, row, name)))
                .collect::<Vec<_>>()
        });
        page_of(all, &page)
    }

    async fn conversation(&self, conv: String) -> Result<api::ConvInfo> {
        me()?;
        mine()?;
        identity()?;
        let (id, row) = conv_row(&conv)?;
        let said = open_conv(&id, &row).await;
        Ok(conv_info(
            conv,
            &id,
            &row,
            |account| said.get(account).cloned().unwrap_or_default(),
            name,
        ))
    }

    async fn messages(&self, conv: String, page: Page) -> Result<Connection<api::MessageLine>> {
        me()?;
        mine()?;
        let identity = identity()?;
        let (id, row) = conv_row(&conv)?;
        let (size, forward) = page.size()?;
        let (size, total) = (size as u32, row.count);
        // A cursor is a message's number in the conversation.
        let at = |cursor: &Option<String>| {
            cursor
                .as_ref()
                .map(|cursor| {
                    cursor
                        .parse::<u32>()
                        .ok()
                        .filter(|seq| *seq < total)
                        .ok_or_else(|| Error::new("not a cursor of this list"))
                })
                .transpose()
        };
        let (start, end) = if forward {
            let start = at(&page.after)?.map_or(0, |seq| seq + 1);
            (start, start.saturating_add(size).min(total))
        } else {
            let end = at(&page.before)?.unwrap_or(total);
            (end.saturating_sub(size), end)
        };
        let user = with(|core| core.me);
        let mut edges = Vec::new();
        let mut chunk = (u32::MAX, store::ChunkRow::default());
        for seq in start..end {
            if chunk.0 != seq / CHUNK {
                chunk = (
                    seq / CHUNK,
                    engine::read_chunk(&identity, &id, seq / CHUNK).await?,
                );
            }
            // (What was deleted for me keeps its number and is not a line.)
            if let Some(msg) = chunk
                .1
                .messages
                .get((seq % CHUNK) as usize)
                .filter(|msg| !msg.deleted)
            {
                edges.push(Edge {
                    node: message_line(
                        msg.clone(),
                        engine::time_of(&id, msg),
                        user,
                        row.request,
                        name,
                    ),
                    cursor: seq.to_string(),
                });
            }
        }
        let page_info = PageInfo {
            has_next_page: end < total,
            has_previous_page: start > 0,
            start_cursor: if start < end {
                start.to_string()
            } else {
                String::new()
            },
            end_cursor: if start < end {
                (end - 1).to_string()
            } else {
                String::new()
            },
        };
        Ok(Connection {
            edges,
            page_info,
            block: 0,
        })
    }

    async fn attachment(&self, conv: String, id: String, index: u32) -> Result<Vec<u8>> {
        me()?;
        mine()?;
        let identity = identity()?;
        let (conv, row) = conv_row(&conv)?;
        if row.request {
            return Err(Error::new("accept the request to open what it carries"));
        }
        let id = id_of(&id)?;
        store::get::<store::Attach>(&identity, &store::key_attach(&conv, &id, index))
            .await?
            .ok_or_else(|| Error::new("no such attachment"))
    }

    // ---- writing ----

    async fn send_text(
        &self,
        conv: String,
        text: String,
        reply_to: Option<String>,
        attachments: Vec<api::OutAttachment>,
    ) -> Result<String> {
        me()?;
        mine()?;
        let identity = identity()?;
        if text.len() > wire::MAX_TEXT {
            return Err(Error::new(format!(
                "a message is at most {} bytes",
                wire::MAX_TEXT
            )));
        }
        if text.is_empty() && attachments.is_empty() {
            return Err(Error::new("nothing to send"));
        }
        if attachments.len() > wire::MAX_ATTACHMENTS {
            return Err(Error::new(format!(
                "a message carries at most {} attachments",
                wire::MAX_ATTACHMENTS
            )));
        }
        for attachment in &attachments {
            if attachment.bytes.len() > wire::MAX_ATTACHMENT_BYTES
                || attachment.name.len() > wire::MAX_ATTACHMENT_NAME
                || attachment.mime.len() > wire::MAX_MIME
            {
                return Err(Error::new(format!(
                    "an attachment is at most {} bytes, its name {} and its type {}",
                    wire::MAX_ATTACHMENT_BYTES,
                    wire::MAX_ATTACHMENT_NAME,
                    wire::MAX_MIME
                )));
            }
        }
        let reply_to = reply_to.map(|id| id_of(&id)).transpose()?;
        let (id, others) = {
            let _guard = lock().await;
            let (conv, row) = conv_row(&conv)?;
            let to = recipients(&conv, &row)?;
            let to_all = to.clone();
            let reply_preview = match &reply_to {
                Some(target) => engine::find(&identity, &conv, target)
                    .await?
                    .filter(|msg| !msg.deleted)
                    .map(|msg| engine::preview(&msg.text)),
                None => None,
            };
            let body = Body::Text(Text {
                text: text.clone(),
                reply_to,
                attachments: attachments
                    .iter()
                    .map(|a| Attachment {
                        name: a.name.clone(),
                        mime: a.mime.clone(),
                        bytes: a.bytes.clone(),
                    })
                    .collect(),
            });
            let (id, state, note, sent_ms) =
                engine::send_body(&identity, &conv, body, to.clone(), true).await?;
            // A note to oneself has no other reader: it is read. (In a group of the user alone it is `sent`.)
            let state = if to.is_empty() && !row.group {
                code::READ
            } else {
                state
            };
            let line = Msg {
                id,
                from: with(|core| core.me),
                // (The time the message itself says: its place is the same on every device.)
                sent_ms,
                kind: code::TEXT,
                text,
                reply_to,
                reply_preview,
                attachments: attachments
                    .iter()
                    .map(|a| store::AttMeta {
                        name: a.name.clone(),
                        mime: a.mime.clone(),
                        size: a.bytes.len() as u32,
                    })
                    .collect(),
                state,
                note,
                to,
                ..Msg::default()
            };
            let bytes: Vec<Vec<u8>> = attachments.into_iter().map(|a| a.bytes).collect();
            engine::append_own(&identity, &conv, line, &bytes).await?;
            // The user wrote here: what they read here is said with it.
            engine::release_reads(&identity, &conv).await?;
            // What was being written is sent.
            if with(|core| core.flag(&state_key("draft", &conv))) {
                engine::set_state(&identity, &state_key("draft", &conv), None).await?;
            }
            changed(&conv);
            (id, to_all)
        };
        // A direct channel to them is wanted for what comes next (where the introducer is the chain's
        // signal, the hello rides in this message's transaction).
        if let Err(error) = direct::want(&others, true).await {
            pcp::log(&format!("chat: no introduction was sent: {error}"));
        }
        // The line's state says what became of it: a refusal is not this call's failure.
        if let Err(error) = engine::flush().await {
            pcp::log(&format!("chat: not sent: {error}"));
        }
        Ok(hex(&id))
    }

    async fn react(&self, conv: String, target: String, emoji: String, on: bool) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        if emoji.is_empty() || emoji.len() > wire::MAX_EMOJI {
            return Err(Error::new(format!(
                "a reaction is 1 to {} bytes",
                wire::MAX_EMOJI
            )));
        }
        let target = id_of(&target)?;
        {
            let _guard = lock().await;
            let (conv, row) = conv_row(&conv)?;
            let to = recipients(&conv, &row)?;
            if engine::loc(&identity, &conv, &target).await?.is_none() {
                return Err(Error::new("no such message"));
            }
            engine::send_body(
                &identity,
                &conv,
                Body::React(React {
                    target,
                    emoji: emoji.clone(),
                    on,
                }),
                to,
                false,
            )
            .await?;
            // (The user's own word here, as a message is.)
            engine::release_reads(&identity, &conv).await?;
            if engine::react_mine(&identity, &conv, &target, &emoji, on).await? {
                changed(&conv);
            }
        }
        engine::flush().await.map(|_| ())
    }

    async fn delete_for_me(&self, conv: String, id: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let id = id_of(&id)?;
        let _guard = lock().await;
        let (conv, _) = conv_row(&conv)?;
        if !engine::erase_message(&identity, &conv, &id).await? {
            return Err(Error::new("no such message"));
        }
        engine::set_state(&identity, &engine::del_key(&conv, &id), Some(&[1])).await?;
        changed(&conv);
        Ok(())
    }

    async fn mark_read(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        {
            let _guard = lock().await;
            let (conv, row) = conv_row(&conv)?;
            if row.read >= row.count && row.unread == 0 {
                return Ok(());
            }
            let user = with(|core| core.me);
            // The messages of others since the mark: their senders are owed a read receipt (the newest 256).
            let mut read: BTreeMap<Account, Vec<Id>> = BTreeMap::new();
            let mut seen: Vec<Id> = Vec::new();
            let from = row
                .read
                .max(row.count.saturating_sub(wire::MAX_RECEIPT_IDS as u32));
            let mut chunk = (u32::MAX, store::ChunkRow::default());
            for seq in from..row.count {
                if chunk.0 != seq / CHUNK {
                    chunk = (
                        seq / CHUNK,
                        engine::read_chunk(&identity, &conv, seq / CHUNK).await?,
                    );
                }
                // (What was read already, here or on another device of mine, is not read again: its time holds.)
                if let Some(msg) = chunk.1.messages.get((seq % CHUNK) as usize).filter(|msg| {
                    msg.from != user
                        && !msg.deleted
                        && (msg.kind == code::TEXT || msg.kind == code::MISSED)
                }) {
                    if with(|core| core.flag(&engine::seen_key(&conv, &msg.id))) {
                        continue;
                    }
                    seen.push(msg.id);
                    if msg.kind == code::TEXT {
                        read.entry(msg.from).or_default().push(msg.id);
                    }
                }
            }
            // WHEN EACH WAS READ, for every device of the account: the earliest time holds.
            let now = pcp::now_ms().to_le_bytes();
            for id in &seen {
                engine::set_state(&identity, &engine::seen_key(&conv, id), Some(&now)).await?;
            }
            // NOTHING IS SENT FOR IT: the receipts wait on the device for the user's next word in this
            // conversation (`engine::release_reads`). Never for a conversation that is still a request.
            if !row.request {
                for (to, ids) in read {
                    engine::owe_read(&identity, &conv, to, &ids).await?;
                }
            }
            with(|core| {
                if let Some(row) = core.convs.get_mut(&conv) {
                    row.read = row.count;
                    row.unread = 0;
                }
            });
            engine::save_conv(&identity, &conv).await?;
            changed(&conv);
        }
        Ok(())
    }

    async fn seen_at(&self, conv: String, id: String) -> Result<u64> {
        me()?;
        mine()?;
        identity()?;
        let key = engine::seen_key(&id_of(&conv)?, &id_of(&id)?);
        Ok(with(|core| core.state.as_ref().and_then(|state| state.time(&key))).unwrap_or(0))
    }

    async fn set_draft(&self, conv: String, text: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        if text.len() > wire::MAX_TEXT {
            return Err(Error::new(format!(
                "a message is at most {} bytes",
                wire::MAX_TEXT
            )));
        }
        let _guard = lock().await;
        let (conv, _) = conv_row(&conv)?;
        let key = state_key("draft", &conv);
        if text.is_empty() && !with(|core| core.flag(&key)) {
            return Ok(());
        }
        let another = engine::set_state(
            &identity,
            &key,
            (!text.is_empty()).then_some(text.as_bytes()),
        )
        .await?;
        // (An open query that shows the conversation says its draft.)
        if another {
            live::say();
        }
        Ok(())
    }

    async fn retry(&self, conv: String, id: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let id = id_of(&id)?;
        {
            let _guard = lock().await;
            let (conv, _) = conv_row(&conv)?;
            let Some(mut out) = with(|core| {
                core.outbox
                    .get(&id)
                    .filter(|out| {
                        out.conv == conv
                            && (out.state == code::FAILED || out.state == code::HELD_FAILED)
                    })
                    .cloned()
            }) else {
                return Err(Error::new("that message did not fail"));
            };
            // One that was never sealed (its recipient had no chat key in 30 days) is held again, from now.
            let held = out.state == code::HELD_FAILED;
            let note = if held {
                engine::held_note(&out.to)
            } else {
                String::new()
            };
            out.state = if held { code::HELD } else { code::SENDING };
            if held {
                out.at_ms = pcp::now_ms();
            }
            store::put::<store::Outbox>(&identity, &id, &store::pack(&out)).await?;
            with(|core| core.outbox.insert(id, out));
            engine::update(&identity, &conv, &id, |msg| {
                msg.state = if held { code::WAITING } else { code::SENDING };
                msg.note = note;
                true
            })
            .await?;
            if held {
                engine::release_held(&identity).await?;
            }
            // (The user's press sends their word here again, and what they read here with it.)
            engine::release_reads(&identity, &conv).await?;
            changed(&conv);
        }
        engine::flush().await.map(|_| ())
    }

    async fn open_dm(&self, account: String) -> Result<String> {
        me()?;
        mine()?;
        let identity = identity()?;
        let peer = engine::account(&account)?;
        let _guard = lock().await;
        let user = with(|core| core.me);
        let conv = ids::dm(user, peer);
        // ANY ACCOUNT THAT EXISTS, the user's own among them ("Notes to self"). Its keys are pinned
        // now, at first use, if it has any: to one that has none yet, what is written waits.
        if peer != user && !with(|core| core.convs.contains_key(&conv)) {
            engine::must_exist(&identity, peer).await?;
        }
        engine::ensure_dm(&identity, peer, true).await?;
        // Opening it is accepting it, and takes back a decline.
        if with(|core| core.flag(&state_key("block", &conv))) {
            engine::set_state(&identity, &state_key("block", &conv), None).await?;
        }
        let was_request = with(|core| {
            core.convs
                .get_mut(&conv)
                .map(|row| std::mem::replace(&mut row.request, false))
        }) == Some(true);
        // (Said as state, so it is no request on another device of the user's either, whichever line reaches it first.)
        if peer != user && !with(|core| core.flag(&state_key("accept", &conv))) {
            engine::set_state(&identity, &state_key("accept", &conv), Some(&[1])).await?;
        }
        if was_request {
            engine::save_conv(&identity, &conv).await?;
        }
        changed(&conv);
        Ok(hex(&conv))
    }

    async fn create_group(
        &self,
        name: String,
        members: Vec<String>,
        picture: Option<api::OutPicture>,
    ) -> Result<String> {
        me()?;
        mine()?;
        let identity = identity()?;
        if name.is_empty() || name.len() > wire::MAX_GROUP_NAME {
            return Err(Error::new(format!(
                "a group's name is 1 to {} bytes",
                wire::MAX_GROUP_NAME
            )));
        }
        // (No other member: a group of the user alone, which people are added to later.)
        if members.len() + 1 > wire::MAX_MEMBERS {
            return Err(Error::new(format!(
                "a group has at most {} members, you included",
                wire::MAX_MEMBERS
            )));
        }
        let members = accounts(&members)?;
        let named = picture.as_ref().map(picture_ref).transpose()?;
        let conv = {
            let _guard = lock().await;
            let salt = rand::bytes::<16>()?;
            let conv = ids::group(with(|core| core.me), &salt);
            engine::author(
                &identity,
                &conv,
                What::Create(Create {
                    name,
                    members,
                    salt,
                }),
            )
            .await?;
            // Its picture: the second operation of its log, in the same transaction.
            if let (Some(named), Some(picture)) = (named, picture) {
                engine::keep_picture(&identity, &conv, &named, &picture.bytes).await?;
                engine::author(&identity, &conv, What::Picture(named)).await?;
            }
            conv
        };
        engine::flush().await?;
        Ok(hex(&conv))
    }

    async fn set_group_picture(&self, conv: String, bytes: Vec<u8>, mime: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let picture = api::OutPicture { mime, bytes };
        let named = picture_ref(&picture)?;
        {
            let _guard = lock().await;
            let (conv, row) = conv_row(&conv)?;
            if !row.group {
                return Err(Error::new("that is not a group"));
            }
            // (A member, of a group that is no request: who it would go to.)
            recipients(&conv, &row)?;
            if with(|core| core.picture(&conv)).is_some_and(|current| current == named) {
                return Ok(());
            }
            engine::keep_picture(&identity, &conv, &named, &picture.bytes).await?;
            engine::author(&identity, &conv, What::Picture(named)).await?;
        }
        engine::flush().await.map(|_| ())
    }

    async fn remove_group_picture(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        identity()?;
        let id = id_of(&conv)?;
        if with(|core| {
            core.groups
                .get(&id)
                .is_some_and(|group| group.picture().is_none())
        }) {
            return Ok(());
        }
        group_op(conv, What::Picture(PictureRef::none())).await
    }

    async fn group_picture(&self, conv: String) -> Result<api::Picture> {
        me()?;
        mine()?;
        let identity = identity()?;
        let (conv, row) = conv_row(&conv)?;
        if row.request {
            return Err(Error::new("accept the request to see its picture"));
        }
        let none = || Error::new("this group has no picture on this device");
        let named = with(|core| core.picture(&conv))
            .filter(|_| row.group)
            .ok_or_else(none)?;
        let held = engine::picture_bytes(&identity, &conv, &named.hash)
            .await?
            .filter(|held| named.names(&held.bytes))
            .ok_or_else(none)?;
        Ok(api::Picture {
            hash: hex(&named.hash),
            mime: held.mime,
            bytes: held.bytes,
        })
    }

    async fn add_members(&self, conv: String, members: Vec<String>) -> Result<()> {
        me()?;
        mine()?;
        group_op(
            conv,
            What::Add(Members {
                members: accounts(&members)?,
            }),
        )
        .await
    }

    async fn remove_members(&self, conv: String, members: Vec<String>) -> Result<()> {
        me()?;
        mine()?;
        group_op(
            conv,
            What::Remove(Members {
                members: accounts(&members)?,
            }),
        )
        .await
    }

    async fn rename_group(&self, conv: String, name: String) -> Result<()> {
        me()?;
        mine()?;
        if name.is_empty() || name.len() > wire::MAX_GROUP_NAME {
            return Err(Error::new(format!(
                "a group's name is 1 to {} bytes",
                wire::MAX_GROUP_NAME
            )));
        }
        group_op(conv, What::Rename(Name { name })).await
    }

    async fn leave_group(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        group_op(conv, What::Leave).await
    }

    async fn accept_request(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let _guard = lock().await;
        let (conv, row) = conv_row(&conv)?;
        if !row.request {
            return Ok(());
        }
        with(|core| core.convs.get_mut(&conv).map(|row| row.request = false));
        engine::save_conv(&identity, &conv).await?;
        engine::set_state(&identity, &state_key("accept", &conv), Some(&[1])).await?;
        changed(&conv);
        Ok(())
    }

    async fn decline_request(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let _guard = lock().await;
        let (conv, row) = conv_row(&conv)?;
        if !row.request {
            return Err(Error::new("that is not a request"));
        }
        // Everything of it on this device goes; what comes for it later is dropped.
        engine::set_state(&identity, &state_key("block", &conv), Some(&[1])).await?;
        engine::forget_conv(&identity, &conv).await?;
        changed(&conv);
        Ok(())
    }

    async fn acknowledge_safety(&self, conv: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let _guard = lock().await;
        let (conv, row) = conv_row(&conv)?;
        if !row.safety {
            return Ok(());
        }
        with(|core| core.convs.get_mut(&conv).map(|row| row.safety = false));
        engine::save_conv(&identity, &conv).await?;
        engine::set_state(
            &identity,
            &state_key("safety", &conv),
            Some(&pcp::now_ms().to_le_bytes()),
        )
        .await?;
        changed(&conv);
        Ok(())
    }

    async fn people(&self, filter: String) -> Result<Vec<api::Person>> {
        me()?;
        mine()?;
        people_of(filter, false).await
    }

    async fn contacts_lookup(&self) -> Result<bool> {
        me()?;
        Ok(lookup_allowed().await)
    }

    async fn people_in_contacts(&self, filter: String) -> Result<Vec<api::Person>> {
        me()?;
        mine()?;
        if filter.trim().is_empty() {
            return Err(Error::new("type a name first"));
        }
        people_of(filter, true).await
    }

    // ---- the direct carrier ----

    async fn typing(&self, conv: String, on: bool) -> Result<()> {
        me()?;
        mine()?;
        identity()?;
        direct::typing(&id_of(&conv)?, on);
        Ok(())
    }
    async fn rtc_local(&self, cid: String, sdp: String) -> Result<()> {
        me()?;
        mine()?;
        if sdp.len() > wire::MAX_SDP {
            return Err(Error::new(format!(
                "a description is at most {} bytes",
                wire::MAX_SDP
            )));
        }
        direct::rtc_local(&cid, sdp).await
    }
    async fn rtc_open(&self, cid: String, fp_local: Vec<u8>, fp_remote: Vec<u8>) -> Result<()> {
        me()?;
        mine()?;
        direct::rtc_open(&cid, fp_local, fp_remote).await
    }
    async fn rtc_frame(&self, cid: String, bytes: Vec<u8>) -> Result<()> {
        me()?;
        mine()?;
        if bytes.len() > wire::MAX_FRAME {
            return Err(Error::new(format!(
                "a frame is at most {} bytes",
                wire::MAX_FRAME
            )));
        }
        direct::rtc_frame(&cid, bytes).await
    }
    async fn rtc_closed(&self, cid: String) -> Result<()> {
        me()?;
        mine()?;
        direct::rtc_closed(&cid).await
    }
    async fn rtc_failed(&self, cid: String) -> Result<()> {
        me()?;
        mine()?;
        direct::rtc_closed(&cid).await
    }
    async fn peer_in(&self, from: String, instance: String, bytes: Vec<u8>) -> Result<()> {
        let user = me()?;
        // (Where another account's seed is open, a knock at this account is noted and no more.)
        let own = mine().is_ok();
        engine::peer_in(own, account(&user)?, account(&from)?, &instance, &bytes).await
    }
    async fn knocks(&self) -> Result<Vec<String>> {
        me()?;
        Ok(engine::knocks_of_me(name))
    }
    async fn knocks_out(&self) -> Result<Vec<api::PeerOut>> {
        me()?;
        mine()?;
        // (Locked: nothing is held, so there is nobody to knock at.)
        let Ok(identity) = identity() else {
            return Ok(Vec::new());
        };
        let _guard = lock().await;
        engine::knocks_out(&identity).await
    }
    async fn knock_sent(&self, to: String) -> Result<()> {
        me()?;
        mine()?;
        let identity = identity()?;
        let _guard = lock().await;
        engine::knock_sent(&identity, account(&to)?).await
    }
    async fn intro_state(&self, up: bool) -> Result<()> {
        me()?;
        mine()?;
        direct::intro_state(up).await
    }
    async fn presence(&self, accounts: Vec<api::Presence>) -> Result<()> {
        me()?;
        mine()?;
        if accounts.len() > api::MAX_PRESENCE {
            return Err(Error::new(format!(
                "at most {} accounts at a time",
                api::MAX_PRESENCE
            )));
        }
        let said = accounts
            .iter()
            .filter_map(|said| {
                account(&said.account)
                    .ok()
                    .map(|number| (number, said.online))
            })
            .collect();
        direct::presence(said).await
    }
    async fn channels(&self) -> Result<Vec<api::Channel>> {
        me()?;
        mine()?;
        Ok(direct::channels())
    }

    // ---- declared, not built: calls ----

    async fn call_start(&self, _conv: String, _video: bool) -> Result<String> {
        not_built()
    }
    async fn call_accept(&self, _call: String) -> Result<()> {
        not_built()
    }
    async fn call_decline(&self, _call: String) -> Result<()> {
        not_built()
    }
    async fn call_hangup(&self, _call: String) -> Result<()> {
        not_built()
    }
    async fn call_sdp(
        &self,
        _call: String,
        _cid: String,
        _kind: String,
        _sdp: String,
        _fp_local: Vec<u8>,
        _fp_remote: Vec<u8>,
    ) -> Result<()> {
        not_built()
    }
}

/// One membership operation of the user's, and its transaction.
async fn group_op(conv: String, what: What) -> Result<()> {
    me()?;
    let identity = identity()?;
    {
        let _guard = lock().await;
        let (conv, row) = conv_row(&conv)?;
        if !row.group {
            return Err(Error::new("that is not a group"));
        }
        if row.request {
            return Err(Error::new("accept the request first"));
        }
        engine::author(&identity, &conv, what).await?;
    }
    engine::flush().await.map(|_| ())
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [store::Device, store::Pin, store::Conv, store::Ops, store::Chunk, store::Loc, store::Env, store::Attach, store::State, store::Held, store::Outbox, store::Meta, store::Pic],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Chat, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a client asks a module first.
    #[test]
    fn the_schema_can_be_written() {
        assert!(!__schema().is_empty());
    }

    #[test]
    fn a_page_of_a_list_in_memory_is_cut_by_its_cursors() {
        let all = || (0..5).map(|n| (format!("c{n}"), n)).collect::<Vec<_>>();
        let nodes = |page: Connection<i32>| {
            page.edges
                .into_iter()
                .map(|edge| edge.node)
                .collect::<Vec<_>>()
        };
        let first = page_of(all(), &Page::first(2)).unwrap();
        assert!(first.page_info.has_next_page && !first.page_info.has_previous_page);
        assert_eq!(
            (first.page_info.end_cursor.clone(), nodes(first)),
            ("c1".to_string(), vec![0, 1])
        );
        assert_eq!(
            nodes(page_of(all(), &Page::after(10, "c1")).unwrap()),
            [2, 3, 4]
        );
        assert_eq!(nodes(page_of(all(), &Page::last(2)).unwrap()), [3, 4]);
        assert_eq!(
            nodes(page_of(all(), &Page::before(2, "c3")).unwrap()),
            [1, 2]
        );
        assert!(page_of(all(), &Page::after(2, "nope")).is_err());
    }
}
