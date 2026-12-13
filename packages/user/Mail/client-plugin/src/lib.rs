//! ChainMail's client plugin: `mail`'s `/client/client-plugin.wasm`.
//!
//! The app's whole client side, the same bytes under any client.
//!
//! - [`keys`]: THE KEYS SEAM: an account's keys in this app from its
//!   published roots, the vault for the person's own side.
//! - [`answers`]: the one module of query text and answer parsing.
//! - [`store`]: the sealed tables on the device.
//! - [`engine`]: memory, sending and receiving.
//! - Here: the interface's methods. Only this app's own view is answered, but for `card`.

pub use mail_client_api as api;

pub mod answers;
pub mod direct;
pub mod engine;
pub mod files;
pub mod keys;
pub mod rand;
pub mod store;

use api::ApiHandler;
use engine::{changed, emit, id_of, turn, with, Core};
use mail_core::marks::{self, Facts, Place};
use mail_core::rules::{self, Rule};
use mail_core::search::{self, Doc, Term};
use mail_core::wire::{Attachment, DraftRec, Id, Mail, MAX_BODY, MAX_SUBJECT};
use mail_core::{blocks, hex, thread};
use psibase_client_plugin::{self as pcp, envelope, host, kind, Connection, Edge, Error, Page, PageInfo, Remote, Result};
use std::collections::{BTreeMap, BTreeSet};
use store::code;

/// For how long Profiles is not asked again after it refused.
const REFUSED_MS: u64 = 30_000;
const SNIPPET: usize = 140;
const MIN_TTL_S: u32 = 3600;
const MAX_TTL_S: u32 = 365 * 24 * 3600;
/// The most bytes of one attached file, for now: what one call takes.
const MAX_ATTACH: usize = 4 * 1024 * 1024;
const FILES: &str = "ipfs";

thread_local! {
    static PROFILES_QUIET_UNTIL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Profiles has answered ChainMail since this instance started: reading is allowed.
    static PROFILES_ANSWERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PROFILES_ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct MailApp;

/// The user, for this app's own view and nobody else.
fn me() -> Result<String> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the ChainMail app's own view"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

pub fn state_word(state: u8) -> &'static str {
    match state {
        code::SENDING => api::state::SENDING,
        code::WAITING => api::state::WAITING,
        code::FAILED => api::state::FAILED,
        code::SENT => api::state::SENT,
        _ => api::state::RECEIVED,
    }
}

fn place_word(place: Place) -> &'static str {
    match place {
        Place::Inbox => "inbox",
        Place::Archive => "archive",
        Place::Trash => "trash",
        Place::Spam => "spam",
    }
}

fn status_now() -> api::Status {
    let user = host::user();
    with(|core| {
        let ours = core.user == user && !user.is_empty();
        api::Status {
            user: user.clone(),
            open: ours && core.open,
            keys: if ours { core.keys.to_string() } else { api::keys::NO_ROOTS.to_string() },
            device: if ours && core.open { hex(&core.device) } else { String::new() },
            unread: if ours { core.unread() } else { 0 },
            waiting: if ours { core.waiting() } else { 0 },
            introducer: direct::introducer().to_string(),
            devices: direct::devices(&core.user),
            synced_ms: if ours { core.synced_ms } else { 0 },
        }
    })
}

/// A date as a person reads it: `12 Dec 2026, 14:05 UTC`.
pub fn when(ms: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, rest) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    // Days since 1970 to a date of the calendar.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{day} {} {year}, {:02}:{:02} UTC", MONTHS[(month - 1) as usize], rest / 3_600_000, rest / 60_000 % 60)
}

fn clip(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn snippet(body: &str) -> String {
    // What the person wrote, not what they quoted; plain words, none of Markdown's marks.
    clip(&mail_core::markdown::plain(body), SNIPPET)
}

// ------------------------------------------------------------------ lists

/// A message or a draft, as the lists see it.
struct Item {
    id: Id,
    root: Id,
    sent_ms: u64,
    facts: Facts,
    doc: Doc,
    /// The beginning of what was written, in plain words.
    snippet: String,
    state: u8,
    from: String,
}

fn draft_root(core: &Core, draft: &DraftRec) -> Id {
    draft.mail.in_reply_to.and_then(|parent| core.msgs.get(&parent)).map_or(draft.id, |parent| thread::root(&parent.mail))
}

fn items(core: &Core) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for (id, stored) in &core.msgs {
        let facts = core.facts(id);
        if facts.gone {
            continue;
        }
        out.push(Item { id: *id, root: thread::root(&stored.mail), sent_ms: stored.mail.sent_ms, facts, doc: core.doc(stored), snippet: snippet(&stored.mail.body), state: stored.state, from: stored.mail.from.clone() });
    }
    for draft in core.drafts.values().filter(|draft| !draft.deleted) {
        let mail = &draft.mail;
        let doc = Doc { from: core.user.clone(), to: mail.recipients().cloned().collect(), subject: mail.subject.clone(), body: mail_core::markdown::searchable(&mail.body), attachments: mail.attachments.iter().map(|a| a.name.clone()).collect(), sent_ms: mail.sent_ms, mine: true, draft: true, ..Doc::default() };
        out.push(Item { id: draft.id, root: draft_root(core, draft), sent_ms: mail.sent_ms, facts: Facts::default(), doc, snippet: snippet(&mail.body), state: code::SENT, from: core.user.clone() });
    }
    out
}

fn hidden(item: &Item) -> bool {
    matches!(item.facts.place, Place::Trash | Place::Spam)
}

fn in_folder(folder: &str, item: &Item) -> bool {
    let (doc, facts) = (&item.doc, &item.facts);
    match folder {
        api::folder::INBOX => !doc.draft && !doc.mine && facts.place == Place::Inbox,
        api::folder::STARRED => facts.starred && !hidden(item),
        api::folder::SENT => doc.mine && !doc.draft && !hidden(item),
        api::folder::DRAFTS => doc.draft,
        api::folder::ALL => !hidden(item),
        api::folder::SPAM => facts.place == Place::Spam,
        api::folder::TRASH => facts.place == Place::Trash,
        label => label.strip_prefix(api::folder::LABEL).is_some_and(|name| !hidden(item) && facts.labels.iter().any(|have| have == name)),
    }
}

fn lines(core: &Core, folder: &str, query: &str) -> Vec<api::ThreadLine> {
    let all = items(core);
    let query = search::parse(query);
    let says_where = query.terms.iter().any(|term| matches!(term, Term::In(_)));
    let matched = |item: &Item| if query.is_empty() { in_folder(folder, item) } else { query.matches(&item.doc, &item.facts) && (says_where || in_folder(folder, item) || folder == api::folder::INBOX) };
    let roots: BTreeSet<Id> = all.iter().filter(|item| matched(item)).map(|item| item.root).collect();
    // In the trash and in spam a thread is what of it is there; anywhere else, what is not.
    let hidden_view = if query.is_empty() {
        matches!(folder, api::folder::SPAM | api::folder::TRASH)
    } else {
        query.terms.iter().any(|term| matches!(term, Term::In(search::Where::Trash | search::Where::Spam)))
    };
    let mut threads: BTreeMap<Id, Vec<&Item>> = BTreeMap::new();
    for item in all.iter().filter(|item| roots.contains(&item.root) && (hidden(item) == hidden_view || matched(item))) {
        threads.entry(item.root).or_default().push(item);
    }
    let mut out: Vec<api::ThreadLine> = threads
        .into_iter()
        .map(|(root, mut of)| {
            of.sort_by_key(|item| (item.doc.draft, item.sent_ms, item.id));
            let latest = of.iter().rev().find(|item| !item.doc.draft).or(of.last()).expect("a thread has an item");
            let mut people: Vec<String> = Vec::new();
            for item in &of {
                let shown = if item.doc.mine { "me".to_string() } else { core.shown(&item.from) };
                if !people.contains(&shown) {
                    people.push(shown);
                }
            }
            let mut labels: Vec<String> = of.iter().flat_map(|item| item.facts.labels.iter().cloned()).collect();
            labels.sort();
            labels.dedup();
            let face = of.iter().rev().find(|item| !item.doc.mine).map(|item| item.from.clone()).unwrap_or_default();
            api::ThreadLine {
                thread: hex(&root),
                subject: of[0].doc.subject.clone(),
                snippet: latest.snippet.clone(),
                people,
                face: face.clone(),
                face_avatar: core.names.get(&face).map(|(_, avatar)| avatar.clone()).unwrap_or_default(),
                count: of.iter().filter(|item| !item.doc.draft).count() as u32,
                unread: of.iter().any(|item| !item.doc.mine && !item.doc.draft && !item.facts.read),
                starred: of.iter().any(|item| item.facts.starred),
                attachments: of.iter().any(|item| !item.doc.attachments.is_empty()),
                labels,
                last_ms: of.iter().map(|item| item.sent_ms).max().unwrap_or(0),
                draft: of.iter().any(|item| item.doc.draft),
                trouble: of.iter().any(|item| matches!(item.state, code::WAITING | code::FAILED)),
            }
        })
        .collect();
    out.sort_by(|a, b| b.last_ms.cmp(&a.last_ms).then_with(|| a.thread.cmp(&b.thread)));
    out
}

fn attachments(mail: &Mail) -> Vec<api::AttachmentView> {
    mail.attachments.iter().enumerate().map(|(index, a)| api::AttachmentView { index: index as u32, name: a.name.clone(), mime: a.mime.clone(), size: a.size }).collect()
}

fn tokens(mail: &Mail) -> Vec<api::Attached> {
    mail.attachments.iter().map(|a| api::Attached { name: a.name.clone(), mime: a.mime.clone(), size: a.size, token: engine::pack(&store::Token { key: a.key, chunks: a.chunks.clone(), packed: a.packed }) }).collect()
}

fn attached(list: &[api::Attached]) -> Result<Vec<Attachment>> {
    list.iter()
        .map(|a| {
            let token: store::Token = psio::from_pssz(&a.token).map_err(|_| Error::new(format!("{} is not an attachment of this app's", a.name)))?;
            Ok(Attachment { name: a.name.clone(), mime: a.mime.clone(), size: a.size, key: token.key, chunks: token.chunks, packed: token.packed })
        })
        .collect()
}

/// What Profiles says of the accounts it has not been asked about: their names and pictures. Whether any came.
///
/// WHETHER CHAINMAIL MAY READ PROFILES IS PROFILES' QUESTION TO THE PERSON, a sheet over this app's page the
/// first time, and the call waits for as long as they take. So: `first` (the people the account already has
/// mail with) may raise it, and is never waited for by a list ([`learn_later`]); a name being typed asks
/// Profiles only once it has answered in this instance. No key of a search raises a question.
async fn learn(accounts: Vec<String>, first: bool) -> bool {
    let unknown: Vec<String> = with(|core| accounts.into_iter().filter(|account| !core.names.contains_key(account)).collect::<BTreeSet<_>>().into_iter().take(64).collect());
    if unknown.is_empty() || pcp::now_ms() < PROFILES_QUIET_UNTIL.get() || !(first || PROFILES_ANSWERED.get()) {
        return false;
    }
    match profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE).timeout(0)).profiles(unknown.clone()).await {
        Ok(profiles) => with(|core| {
            PROFILES_ANSWERED.set(true);
            for account in unknown {
                core.names.insert(account, Default::default());
            }
            for profile in profiles {
                core.names.insert(profile.account, (profile.display_name, profile.avatar));
            }
            true
        }),
        Err(_) => {
            PROFILES_QUIET_UNTIL.set(pcp::now_ms() + REFUSED_MS);
            false
        }
    }
}

/// The same for the people the account has mail with, beside what the caller does: the lists are read again when names came.
fn learn_later() {
    let (accounts, any) = with(|core| {
        let accounts = everybody(core);
        let any = accounts.iter().any(|account| !core.names.contains_key(account));
        (accounts, any)
    });
    if !any || PROFILES_ASKING.replace(true) {
        return;
    }
    pcp::spawn(async move {
        let came = learn(accounts, true).await;
        PROFILES_ASKING.set(false);
        if came {
            changed("");
        }
        Ok(())
    });
}

fn everybody(core: &Core) -> Vec<String> {
    let mut out = BTreeSet::new();
    for stored in core.msgs.values() {
        out.insert(stored.mail.from.clone());
        out.extend(stored.mail.recipients().cloned());
    }
    out.remove(&core.user);
    out.into_iter().collect()
}

/// The messages meant by `ids`: themselves, or every message of the threads they name.
fn meant(core: &Core, ids: &[String], threads: bool) -> Result<Vec<Id>> {
    let mut out = Vec::new();
    for text in ids {
        let id = id_of(text)?;
        if threads {
            out.extend(core.thread(&id));
        } else if core.msgs.contains_key(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// What a view wrote, as a mail. `strict`: every address must be one (a send); else it is kept as typed (a draft).
fn compose(core: &Core, message: &api::Compose, id: Id, strict: bool, refused: &mut Vec<api::Refused>) -> Result<Mail> {
    let (to, cc, bcc) = if strict {
        let to = engine::accounts(&message.to, refused);
        let cc: Vec<String> = engine::accounts(&message.cc, refused).into_iter().filter(|a| !to.contains(a)).collect();
        let bcc = engine::accounts(&message.bcc, refused).into_iter().filter(|a| !to.contains(a) && !cc.contains(a)).collect();
        (to, cc, bcc)
    } else {
        let typed = |list: &[String]| list.iter().map(|text| clip(text.trim(), 96)).filter(|text| !text.is_empty()).take(32).collect::<Vec<_>>();
        (typed(&message.to), typed(&message.cc), typed(&message.bcc))
    };
    if message.body.len() > MAX_BODY {
        return Err(Error::new("The message is too long: put the rest in a file and attach it."));
    }
    let subject = clip(&message.subject.replace(['\n', '\r'], " "), MAX_SUBJECT);
    let (in_reply_to, references) = match message.in_reply_to.as_str() {
        "" => (None, Vec::new()),
        parent => {
            let parent = id_of(parent)?;
            match core.msgs.get(&parent) {
                Some(stored) => thread::reply_to(&stored.mail),
                None => (Some(parent), vec![parent]),
            }
        }
    };
    let ttl = if message.ttl_s == 0 { core.settings.ttl_s } else { message.ttl_s }.clamp(MIN_TTL_S, MAX_TTL_S);
    let now = pcp::now_ms();
    Ok(Mail { id, sent_ms: now, expires_s: (now / 1000) as u32 + ttl, from: core.user.clone(), to, cc, bcc, subject, body: message.body.clone(), in_reply_to, references, attachments: attached(&message.attachments)? })
}

fn rule_view(n: u32, rule: &Rule) -> api::RuleView {
    const FIELDS: [&str; 5] = ["from", "to", "subject", "body", "has-attachment"];
    const ACTIONS: [&str; 6] = ["label", "star", "archive", "trash", "spam", "read"];
    api::RuleView { n, field: FIELDS.get(rule.field as usize).unwrap_or(&"").to_string(), contains: rule.contains.clone(), action: ACTIONS.get(rule.action as usize).unwrap_or(&"").to_string(), label: rule.label.clone() }
}

fn rule_of(view: &api::RuleView) -> Result<Rule> {
    let field = ["from", "to", "subject", "body", "has-attachment"].iter().position(|name| *name == view.field).ok_or_else(|| Error::new("a rule looks at from, to, subject, body or has-attachment"))?;
    let action = ["label", "star", "archive", "trash", "spam", "read"].iter().position(|name| *name == view.action).ok_or_else(|| Error::new("a rule does label, star, archive, trash, spam or read"))?;
    let rule = Rule { field: field as u8, contains: clip(view.contains.trim(), 120), action: action as u8, label: if action as u8 == rules::ACT_LABEL { view.label.trim().to_string() } else { String::new() } };
    if !rule.valid() {
        return Err(Error::new("The rule needs words to look for, and a label's name where it adds a label."));
    }
    Ok(rule)
}

async fn person(account: String, nickname: String, state: Option<&str>) -> Result<api::Person> {
    let state = match state {
        Some(state) => state,
        None => match engine::lookup(std::slice::from_ref(&account)).await?.remove(0) {
            Ok(_) => api::person::READY,
            Err(keys::NoKeys::NoAccount) => api::person::NO_ACCOUNT,
            Err(_) => api::person::NO_KEYS,
        },
    };
    Ok(with(|core| {
        let (name, avatar) = core.names.get(&account).cloned().unwrap_or_default();
        api::Person { me: account == core.user, account, nickname, name, avatar, state: state.to_string() }
    }))
}

async fn people_of(filter: &str) -> Result<Vec<api::Person>> {
    let filter = clip(filter.trim(), api::MAX_FILTER).to_lowercase();
    let known = with(|core| everybody(core));
    learn(known.clone(), false).await;
    let mut accounts: Vec<String> = with(|core| known.into_iter().filter(|account| account.contains(&filter) || core.shown(account).to_lowercase().contains(&filter)).take(api::MAX_PEOPLE).collect());
    let mut out = Vec::new();
    if mail_core::addr::account_name(&filter) && !accounts.contains(&filter) {
        learn(vec![filter.clone()], false).await;
        let exact = person(filter.clone(), String::new(), None).await?;
        if exact.state != api::person::NO_ACCOUNT {
            out.push(exact);
        }
    }
    accounts.retain(|account| *account != filter);
    for account in accounts {
        out.push(person(account, String::new(), Some(api::person::READY)).await?);
    }
    Ok(out)
}

impl ApiHandler for MailApp {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        with(|core| {
            if core.user != user {
                // Another account: nothing of the one before stays in memory.
                *core = Core { user, ..Core::default() };
                PROFILES_QUIET_UNTIL.set(0);
                PROFILES_ANSWERED.set(false);
            }
        });
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card { title: "ChainMail".to_string(), ..Default::default() };
        let status = status_now();
        card.lines.push(match (status.user.is_empty(), status.open, status.unread) {
            (true, _, _) => "Sign in to read your mail".to_string(),
            (_, false, _) => "Open ChainMail to read your mail".to_string(),
            (_, _, 0) => "No unread mail".to_string(),
            (_, _, 1) => "1 unread message".to_string(),
            (_, _, n) => format!("{n} unread messages"),
        });
        Ok(card)
    }

    async fn status(&self) -> Result<api::Status> {
        me()?;
        Ok(status_now())
    }

    async fn open(&self) -> Result<api::Status> {
        me()?;
        let _turn = turn().await;
        engine::open().await?;
        if with(|core| core.open) {
            engine::sync().await?;
        }
        Ok(status_now())
    }

    async fn sync(&self) -> Result<u32> {
        me()?;
        let _turn = turn().await;
        engine::open().await?;
        if !with(|core| core.open) {
            return Ok(0);
        }
        engine::sync().await
    }

    async fn folders(&self) -> Result<Vec<api::Folder>> {
        me()?;
        Ok(with(|core| {
            let fixed = [(api::folder::INBOX, "Inbox"), (api::folder::STARRED, "Starred"), (api::folder::SENT, "Sent"), (api::folder::DRAFTS, "Drafts"), (api::folder::ALL, "All mail"), (api::folder::SPAM, "Spam"), (api::folder::TRASH, "Trash")];
            let mut out: Vec<api::Folder> = fixed.iter().map(|(id, name)| api::Folder { id: id.to_string(), name: name.to_string(), ..Default::default() }).collect();
            for (name, hue) in marks::labels(&core.marks) {
                out.push(api::Folder { id: format!("{}{name}", api::folder::LABEL), name, label: true, hue, ..Default::default() });
            }
            for folder in &mut out {
                let lines = lines(core, &folder.id, "");
                folder.total = lines.len() as u32;
                folder.unread = if folder.id == api::folder::DRAFTS { folder.total } else { lines.iter().filter(|line| line.unread).count() as u32 };
            }
            out
        }))
    }

    async fn threads(&self, folder: String, query: String, page: Page) -> Result<Connection<api::ThreadLine>> {
        me()?;
        learn_later();
        let all = with(|core| lines(core, &folder, &query));
        let start = page.after.as_deref().and_then(|cursor| cursor.parse::<usize>().ok()).map_or(0, |at| at + 1);
        let first = page.first.unwrap_or(50).min(200) as usize;
        let total = all.len();
        let edges: Vec<Edge<api::ThreadLine>> = all.into_iter().enumerate().skip(start).take(first).map(|(at, node)| Edge { node, cursor: at.to_string() }).collect();
        let page_info = PageInfo { has_next_page: start + edges.len() < total, has_previous_page: start > 0, start_cursor: edges.first().map(|edge| edge.cursor.clone()).unwrap_or_default(), end_cursor: edges.last().map(|edge| edge.cursor.clone()).unwrap_or_default() };
        Ok(Connection { edges, page_info, block: 0 })
    }

    async fn thread(&self, thread: String) -> Result<api::ThreadView> {
        me()?;
        let root = id_of(&thread)?;
        learn_later();
        Ok(with(|core| {
            let timer = core.settings.read_timer_s;
            let mut messages: Vec<api::MessageView> = core
                .thread(&root)
                .iter()
                .filter_map(|id| {
                    let stored = core.msgs.get(id)?;
                    let facts = core.facts(id);
                    if facts.gone {
                        return None;
                    }
                    let mail = &stored.mail;
                    Some(api::MessageView {
                        id: hex(id),
                        from: mail.from.clone(),
                        from_name: core.names.get(&mail.from).map(|(name, _)| name.clone()).unwrap_or_default(),
                        from_avatar: core.names.get(&mail.from).map(|(_, avatar)| avatar.clone()).unwrap_or_default(),
                        to: mail.to.clone(),
                        cc: mail.cc.clone(),
                        bcc: if stored.mine { mail.bcc.clone() } else { Vec::new() },
                        subject: mail.subject.clone(),
                        body: mail.body.clone(),
                        body_text: mail_core::markdown::readable(&mail.body),
                        sent_ms: mail.sent_ms,
                        expires_s: mail.expires_s,
                        delete_s: if stored.mine { 0 } else { marks::delete_at_ms(facts.seen_ms, timer).map_or(0, |at| (at / 1000) as u32) },
                        attachments: attachments(mail),
                        mine: stored.mine,
                        read: facts.read || stored.mine,
                        starred: facts.starred,
                        place: place_word(facts.place).to_string(),
                        labels: facts.labels,
                        state: state_word(stored.state).to_string(),
                        note: if stored.safety && stored.note.is_empty() { format!("{}'s keys changed since their last message.", core.shown(&mail.from)) } else { stored.note.clone() },
                        direct: stored.direct,
                        draft: false,
                    })
                })
                .collect();
            for draft in core.drafts.values().filter(|draft| !draft.deleted && draft_root(core, draft) == root) {
                let mail = &draft.mail;
                messages.push(api::MessageView { id: hex(&draft.id), from: core.user.clone(), to: mail.to.clone(), cc: mail.cc.clone(), bcc: mail.bcc.clone(), subject: mail.subject.clone(), body: mail.body.clone(), body_text: mail_core::markdown::readable(&mail.body), sent_ms: mail.sent_ms, attachments: attachments(mail), mine: true, read: true, place: "inbox".to_string(), state: api::state::SENT.to_string(), draft: true, ..Default::default() });
            }
            let mut labels: Vec<String> = messages.iter().flat_map(|message| message.labels.iter().cloned()).collect();
            labels.sort();
            labels.dedup();
            api::ThreadView { thread, subject: messages.first().map(|message| message.subject.clone()).unwrap_or_default(), labels, messages }
        }))
    }

    async fn send(&self, message: api::Compose) -> Result<api::Sent> {
        me()?;
        let _turn = turn().await;
        engine::open().await?;
        let draft = if message.draft.is_empty() { None } else { Some(id_of(&message.draft)?) };
        let mut refused = Vec::new();
        let id = crate::rand::bytes::<16>()?;
        let mail = with(|core| compose(core, &message, id, true, &mut refused))?;
        if !refused.is_empty() {
            return Ok(api::Sent { refused, ..Default::default() });
        }
        mail.check().map_err(|why| {
            Error::new(match why {
                mail_core::wire::MailError::NoRecipient => "Say who it is for.".to_string(),
                mail_core::wire::MailError::TooManyRecipients => "A message goes to at most 32 people.".to_string(),
                other => format!("The message cannot be sent as it is: {other:?}"),
            })
        })?;
        engine::send(engine::Outgoing { mail, draft }).await
    }

    async fn save_draft(&self, message: api::Compose) -> Result<String> {
        me()?;
        let _turn = turn().await;
        engine::open().await?;
        let id = if message.draft.is_empty() { crate::rand::bytes::<16>()? } else { id_of(&message.draft)? };
        with(|core| {
            if !core.open {
                return Err(Error::new("ChainMail is not open on this device yet"));
            }
            let mail = compose(core, &message, id, false, &mut Vec::new())?;
            let lamport = core.drafts.get(&id).map_or(0, |draft| draft.lamport) + 1;
            core.drafts.insert(id, DraftRec { id, lamport, device: core.device, deleted: false, mail });
            Ok(())
        })?;
        engine::save_draft(&id).await?;
        changed("");
        Ok(hex(&id))
    }

    async fn draft(&self, id: String) -> Result<api::Compose> {
        me()?;
        let id = id_of(&id)?;
        with(|core| {
            let draft = core.drafts.get(&id).filter(|draft| !draft.deleted).ok_or_else(|| Error::new("no such draft"))?;
            let mail = &draft.mail;
            Ok(api::Compose { draft: hex(&id), to: mail.to.clone(), cc: mail.cc.clone(), bcc: mail.bcc.clone(), subject: mail.subject.clone(), body: mail.body.clone(), in_reply_to: mail.in_reply_to.map(|id| hex(&id)).unwrap_or_default(), ttl_s: 0, attachments: tokens(mail) })
        })
    }

    async fn discard_draft(&self, id: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        let id = id_of(&id)?;
        let had = with(|core| {
            let device = core.device;
            core.drafts.get_mut(&id).filter(|draft| !draft.deleted).map(|draft| *draft = DraftRec { id, lamport: draft.lamport + 1, device, deleted: true, mail: Mail::default() }).is_some()
        });
        if had {
            engine::save_draft(&id).await?;
            changed("");
        }
        Ok(())
    }

    async fn answer(&self, id: String, how: String) -> Result<api::Compose> {
        let me = me()?;
        let parent = id_of(&id)?;
        with(|core| {
            let stored = core.msgs.get(&parent).ok_or_else(|| Error::new("no such message"))?;
            let mail = &stored.mail;
            Ok(match how.as_str() {
                "forward" => {
                    let mut body = format!("\n\n---------- Forwarded message ----------\nFrom: {}\nDate: {}\nSubject: {}\nTo: {}\n", mail.from, when(mail.sent_ms), mail.subject, mail.to.join(", "));
                    if !mail.cc.is_empty() {
                        body.push_str(&format!("Cc: {}\n", mail.cc.join(", ")));
                    }
                    body.push('\n');
                    body.push_str(&mail.body);
                    api::Compose { subject: thread::forward_subject(&mail.subject), body: clip(&body, MAX_BODY), attachments: tokens(mail), ..Default::default() }
                }
                "reply" | "all" => {
                    let (to, cc) = thread::reply_recipients(mail, &me, how == "all");
                    api::Compose { to, cc, subject: thread::reply_subject(&mail.subject), body: clip(&thread::quoted(mail, &when(mail.sent_ms)), MAX_BODY), in_reply_to: id.clone(), ..Default::default() }
                }
                _ => return Err(Error::new("an answer is reply, all or forward")),
            })
        })
    }

    async fn retry(&self, id: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        engine::retry(&id_of(&id)?).await
    }

    async fn mark(&self, ids: Vec<String>, what: String, threads: bool) -> Result<()> {
        me()?;
        let _turn = turn().await;
        let ids = with(|core| meant(core, &ids, threads))?;
        let mut delete = Vec::new();
        with(|core| {
            for id in &ids {
                let (mine, from) = core.msgs.get(id).map(|stored| (stored.mine, stored.mail.from.clone())).unwrap_or_default();
                match what.as_str() {
                    api::mark::READ => core.see(id),
                    api::mark::UNREAD => core.set(&marks::key(marks::UNREAD, id), &[1]),
                    api::mark::STAR => core.set(&marks::key(marks::STAR, id), &[1]),
                    api::mark::UNSTAR => core.unset(&marks::key(marks::STAR, id)),
                    api::mark::ARCHIVE => core.put_in(id, Place::Archive),
                    api::mark::INBOX => core.put_in(id, Place::Inbox),
                    api::mark::TRASH => core.put_in(id, Place::Trash),
                    api::mark::SPAM => {
                        core.put_in(id, Place::Spam);
                        if !mine {
                            core.set(&format!("{}{from}", marks::SPAM_FROM), &[1]);
                            core.unset(&format!("{}{from}", marks::OK_FROM));
                        }
                    }
                    api::mark::NOT_SPAM => {
                        core.put_in(id, Place::Inbox);
                        if !mine {
                            core.unset(&format!("{}{from}", marks::SPAM_FROM));
                            core.set(&format!("{}{from}", marks::OK_FROM), &[1]);
                        }
                    }
                    api::mark::DELETE => {
                        core.set(&marks::key(marks::GONE, id), &pcp::now_ms().to_le_bytes());
                        delete.push(*id);
                    }
                    _ => return Err(Error::new(format!("{what} is nothing that is done to a message"))),
                }
            }
            Ok(())
        })?;
        for id in &delete {
            engine::forget(id).await?;
        }
        engine::flush().await?;
        changed("");
        emit().status();
        Ok(())
    }

    async fn label(&self, ids: Vec<String>, label: String, on: bool, threads: bool) -> Result<()> {
        me()?;
        let _turn = turn().await;
        if !marks::label_name(&label) {
            return Err(Error::new("A label's name is 1 to 48 letters, with no slash."));
        }
        let ids = with(|core| meant(core, &ids, threads))?;
        with(|core| {
            if on && core.marks.get(&format!("{}{label}", marks::LABELDEF)).is_none() {
                core.set(&format!("{}{label}", marks::LABELDEF), &0u16.to_le_bytes());
            }
            for id in &ids {
                match on {
                    true => core.set(&marks::label_key(id, &label), &[1]),
                    false => core.unset(&marks::label_key(id, &label)),
                }
            }
        });
        engine::flush().await?;
        changed("");
        Ok(())
    }

    async fn label_create(&self, name: String, hue: u16) -> Result<()> {
        me()?;
        let _turn = turn().await;
        if !marks::label_name(&name) {
            return Err(Error::new("A label's name is 1 to 48 letters, with no slash."));
        }
        with(|core| core.set(&format!("{}{name}", marks::LABELDEF), &(hue % 360).to_le_bytes()));
        engine::flush().await?;
        changed("");
        Ok(())
    }

    async fn label_delete(&self, name: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        with(|core| {
            let suffix = format!("/{name}");
            let on: Vec<String> = core.marks.prefix(marks::LABEL).filter(|entry| !entry.deleted && entry.key.ends_with(&suffix) && entry.key.len() == marks::LABEL.len() + 32 + suffix.len()).map(|entry| entry.key.clone()).collect();
            for key in on {
                core.unset(&key);
            }
            core.unset(&format!("{}{name}", marks::LABELDEF));
        });
        engine::flush().await?;
        changed("");
        Ok(())
    }

    async fn empty(&self, folder: String) -> Result<u32> {
        me()?;
        let _turn = turn().await;
        let place = match folder.as_str() {
            api::folder::TRASH => Place::Trash,
            api::folder::SPAM => Place::Spam,
            _ => return Err(Error::new("only the trash and spam are emptied")),
        };
        let ids: Vec<Id> = with(|core| {
            let ids: Vec<Id> = core.msgs.keys().filter(|id| core.facts(id).place == place).copied().collect();
            for id in &ids {
                core.set(&marks::key(marks::GONE, id), &pcp::now_ms().to_le_bytes());
            }
            ids
        });
        for id in &ids {
            engine::forget(id).await?;
        }
        engine::flush().await?;
        changed("");
        emit().status();
        Ok(ids.len() as u32)
    }

    async fn rules(&self) -> Result<Vec<api::RuleView>> {
        me()?;
        Ok(with(|core| core.rules().iter().map(|(n, rule)| rule_view(*n, rule)).collect()))
    }

    async fn rule_add(&self, rule: api::RuleView) -> Result<u32> {
        me()?;
        let _turn = turn().await;
        let rule = rule_of(&rule)?;
        let n = with(|core| {
            let rules = core.rules();
            if rules.len() >= rules::MAX_RULES {
                return Err(Error::new("That is as many rules as there can be: remove one first."));
            }
            let n = rules.iter().map(|(n, _)| *n).max().unwrap_or(0) + 1;
            if rule.action == rules::ACT_LABEL && core.marks.get(&format!("{}{}", marks::LABELDEF, rule.label)).is_none() {
                core.set(&format!("{}{}", marks::LABELDEF, rule.label), &0u16.to_le_bytes());
            }
            core.set(&format!("{}{n}", marks::RULE), &engine::pack(&rule));
            Ok(n)
        })?;
        engine::flush().await?;
        changed("");
        Ok(n)
    }

    async fn rule_remove(&self, n: u32) -> Result<()> {
        me()?;
        let _turn = turn().await;
        with(|core| core.unset(&format!("{}{n}", marks::RULE)));
        engine::flush().await
    }

    async fn settings(&self) -> Result<api::Settings> {
        me()?;
        Ok(with(|core| core.settings.clone()))
    }

    async fn set_settings(&self, settings: api::Settings) -> Result<()> {
        me()?;
        let _turn = turn().await;
        if !(MIN_TTL_S..=MAX_TTL_S).contains(&settings.ttl_s) {
            return Err(Error::new("A message is kept an hour to a year."));
        }
        if !["all", "inbox", "none"].contains(&settings.notify.as_str()) || settings.signature.len() > 2000 {
            return Err(Error::new("These are not settings of ChainMail."));
        }
        let key = with(|core| if core.open { Ok(core.key) } else { Err(Error::new("ChainMail is not open on this device yet")) })?;
        // On this device at once; then the one sealed file in the account's Files, for its other devices. Where
        // Files does not take it (it asks first, there is no room, no fuel) the settings hold here all the same
        // and why is kept for the page to say (`settings_note`).
        let file = engine::SettingsFile { at_ms: pcp::now_ms(), settings: settings.clone() };
        store::put::<store::Meta>(&key, engine::META_SETTINGS, &engine::pack(&file)).await?;
        with(|core| (core.settings, core.settings_at) = (settings, file.at_ms));
        let note = match engine::settings_to_files(&key, &file).await {
            Ok(()) => String::new(),
            Err(error) => {
                let said = error.to_string();
                let said = api::failure::ALL.iter().find_map(|kind| said.strip_prefix(&format!("{kind}: "))).unwrap_or(&said).to_string();
                format!("These settings are kept on this device only for now. {said}")
            }
        };
        with(|core| core.settings_note = note);
        engine::expire().await?;
        changed("");
        Ok(())
    }

    async fn settings_note(&self) -> Result<String> {
        me()?;
        Ok(with(|core| core.settings_note.clone()))
    }

    async fn attach(&self, name: String, mime: String, bytes: Vec<u8>) -> Result<api::Attached> {
        me()?;
        let _turn = turn().await;
        engine::open().await?;
        let name = clip(name.trim(), 200);
        if name.is_empty() || name.contains(['/', '\\', '\n', '\r', '\0']) {
            return Err(Error::new("That is not a file's name."));
        }
        if bytes.is_empty() {
            return Err(Error::new(format!("{name} is empty: there is nothing to attach.")));
        }
        if bytes.len() > MAX_ATTACH {
            return Err(Error::new(format!("{name} is too large: a file can be at most 4 MB for now.")));
        }
        // A key of its own for each file, used for nothing else; each sealed chunk is one file of the
        // account's folder for this app in Files, named by its own hash: one transaction a chunk.
        // The room is looked at first: nobody pays for a chunk that is refused, and Files' question (a first
        // grant) is put before anything is sealed.
        let what = format!("“{name}”");
        // Compressed (unless the file's type is compressed already) and sealed first, in memory: what the
        // chunks really take is then known, and the room is looked at before the first is written.
        let mime = clip(mime.trim(), 127);
        let packed = !mail_core::pack::already_compressed(&mime, &name);
        // (The pieces are kept on chain: padded or not as the person set.)
        let hide = with(|core| core.settings.hide_length);
        let key = crate::rand::bytes::<32>()?;
        let mut sealed_chunks = Vec::new();
        for index in 0..blocks::chunk_count(bytes.len() as u64) {
            let (offset, length) = blocks::chunk_range(bytes.len() as u64, index).ok_or_else(|| Error::new("the file could not be cut"))?;
            sealed_chunks.push(blocks::seal_chunk(&key, index as u32, &bytes[offset as usize..offset as usize + length], packed, hide).ok_or_else(|| Error::new("the file could not be sealed"))?);
        }
        let need: u64 = sealed_chunks.iter().map(|(_, sealed)| sealed.len() as u64).sum();
        let room = files::make_room(need, &what).await?;
        let mut chunks = Vec::new();
        for (cid, sealed) in sealed_chunks {
            files::write(blocks::chunk_path(&cid), sealed, &room, need, &what).await?;
            chunks.push(cid);
        }
        Ok(api::Attached { name, mime, size: bytes.len() as u64, token: engine::pack(&store::Token { key, chunks, packed }) })
    }

    async fn space(&self) -> Result<api::Space> {
        me()?;
        Ok(files::space_of(&files::usage().await?))
    }

    async fn attachment(&self, id: String, index: u32) -> Result<Vec<u8>> {
        let me = me()?;
        let id = id_of(&id)?;
        let (from, attachment) = with(|core| {
            let found = core.msgs.get(&id).map(|stored| &stored.mail).or_else(|| core.drafts.get(&id).map(|draft| &draft.mail));
            found.and_then(|mail| Some((mail.from.clone(), mail.attachments.get(index as usize)?.clone())))
        })
        .ok_or_else(|| Error::new("no such file"))?;
        // From its sender's folder (a forwarded file: from whoever stored it first is not known, so the forwarder stores it again).
        let files = ipfs_client_api::apps::api::Proxy(Remote::new(FILES));
        let mut out = Vec::with_capacity(attachment.size as usize);
        for (n, cid) in attachment.chunks.iter().enumerate() {
            let path = blocks::chunk_path(cid);
            let sealed = if from == me { files.app_read(path).await? } else { files.app_read_of(from.clone(), path).await? };
            let sealed = sealed.ok_or_else(|| Error::new(format!("{} is no longer kept by {from}.", attachment.name)))?;
            let (_, length) = blocks::chunk_range(attachment.size, n as u64).ok_or_else(|| Error::new(format!("{} is not the file that was sent: it has more pieces than its size.", attachment.name)))?;
            out.extend(blocks::open_chunk(&attachment.key, n as u32, cid, &sealed, attachment.packed, length).map_err(|_| Error::new(format!("{} is not the file that was sent: it was changed where it is kept.", attachment.name)))?);
        }
        if out.len() as u64 != attachment.size {
            return Err(Error::new(format!("{} is not the file that was sent.", attachment.name)));
        }
        Ok(out)
    }

    async fn people(&self, filter: String) -> Result<Vec<api::Person>> {
        me()?;
        people_of(&filter).await
    }

    async fn people_in_contacts(&self, filter: String) -> Result<Vec<api::Person>> {
        me()?;
        let mut out = people_of(&filter).await?;
        // The person pressed for it: Contacts may put its question to them, for as long as they take.
        let nickname = clip(filter.trim(), api::MAX_FILTER);
        if let Some(account) = contacts_client_api::api::Proxy(Remote::new(contacts_client_api::SERVICE).timeout(0)).resolve(nickname.clone()).await? {
            out.retain(|person| person.account != account);
            learn(vec![account.clone()], false).await;
            out.insert(0, person(account, nickname, None).await?);
        }
        Ok(out)
    }

    async fn knocks(&self) -> Result<Vec<String>> {
        me()?;
        Ok(with(|core| core.knocks.clone()))
    }

    async fn knock_seen(&self, from: Vec<String>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        let numbers: Vec<u64> = from.iter().filter_map(|account| psibase::AccountNumber::from_exact(account).ok()).map(|account| account.value).collect();
        if numbers.is_empty() {
            return Ok(());
        }
        let mut transaction = host::transaction();
        transaction.add("answer", psio::to_pssz(&(numbers,)));
        transaction.submit().await?;
        with(|core| core.knocks.retain(|account| !from.contains(account)));
        emit().status();
        Ok(())
    }

    // ---- the direct carrier: the page reports, `direct` decides ----

    async fn peer_in(&self, from: String, instance: String, bytes: Vec<u8>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::peer_in(&from, &instance, &bytes).await
    }
    async fn intro_state(&self, up: bool) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::intro_state(up).await
    }
    async fn presence(&self, accounts: Vec<api::Presence>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::presence(accounts.into_iter().map(|one| (one.account, one.online)).collect()).await
    }
    async fn expect(&self, accounts: Vec<String>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        let mut refused = Vec::new();
        direct::want(&engine::accounts(&accounts, &mut refused)).await
    }
    async fn rtc_local(&self, cid: String, sdp: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::rtc_local(&cid, sdp).await
    }
    async fn rtc_open(&self, cid: String, fp_local: Vec<u8>, fp_remote: Vec<u8>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::rtc_open(&cid, fp_local, fp_remote).await
    }
    async fn rtc_frame(&self, cid: String, bytes: Vec<u8>) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::rtc_frame(&cid, bytes).await
    }
    async fn rtc_closed(&self, cid: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::rtc_closed(&cid).await
    }
    async fn rtc_failed(&self, cid: String) -> Result<()> {
        me()?;
        let _turn = turn().await;
        direct::rtc_closed(&cid).await
    }
    async fn channels(&self) -> Result<Vec<api::Channel>> {
        me()?;
        Ok(direct::channels())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [store::Device, store::Msg, store::Env, store::Marks, store::Draft, store::Pin, store::Blob, store::Meta],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&MailApp, &m.method, &m.body).await
    },
}
