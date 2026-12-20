//! Mail's client plugin: `mail`'s `/client/client-plugin.wasm`.
//!
//! ../../README.md says the design; in short:
//!
//! - SEND seals the letter twice ([`letters::seal`]): to the receiver's key
//!   in this app, which the key directory names (`key_of`: the app's child
//!   of the account's published first-contact key, so the receiver need
//!   never have opened Mail), and to the sender's own key in this app (so
//!   that Sent can be read on any device of the sender's). The two boxes
//!   are added to ONE FILE of the sender's own files for that receiver
//!   (`apps/mail/to/<receiver>`, through Files' plugin), and the chain is
//!   told once for the pair that there is something (`mail.notify`).
//! - INBOX asks the service who left a notice, reads each of those
//!   accounts' file for this account from THEIR files, and has the vault
//!   give the secret of each box (`host::app_decap`: the plugin never has a
//!   key). A letter counts only if it says it is from the account whose
//!   files it was in, and to this account: compared as accounts, by number
//!   ([`letters::is_for`]), since the service says a hashed sender by the
//!   text of its number and the letter says it by name.
//! - READ STATE is a table on the device. Opening signs nothing.
//! - WHAT IS HELD ([`store`]): the inbox and the letters sent as they were
//!   last read, in memory, for the account signed in. A view reads them as
//!   LIVE QUERIES (`live`, the schema of [`api::live`], answered by
//!   [`query`]); nothing tells the plugin of a new letter, so a view says
//!   when to read again (`check`).
//! - THE BADGE ([`badge`]) is said from the inbox held.
//!
//! EVERY CALL IS THIS APP'S OWN VIEW'S (the page, the terminal view): what
//! is answered is the account's opened letters, and no other app's page or
//! plugin is given them or may send one.

pub use mail_client_api as api;

pub mod badge;
pub mod letters;
pub mod query;
pub mod seen;
pub mod store;

use api::{
    ApiHandler, FirstSeen, Inbox, Message, Outbox, ReadState, Sent, MAX_READ, OWN_COPY, OWN_KEY,
};
use ipfs_client_api as files;
use key_roots_client_api as roots;
use psibase_client_plugin::badge as pcp_badge;
use psibase_client_plugin::host::{self, AppKey, DecapItem, MAX_APP_ITEMS};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{envelope, kind, Error, Remote, Result, Table};
use serde_json::Value;
use std::cell::Cell;

struct Mail;

/// WHO MAY CALL: this app's own page (a terminal's `call` and this app's
/// terminal view come as that). Never a plugin, and never another app's page.
pub fn may_call(origin: &str, sender: &str, service: &str) -> bool {
    origin == service && envelope::is_view(sender) && envelope::app_of(sender) == service
}

fn own_view() -> Result<String> {
    if !may_call(&host::origin(), &host::sender(), &host::service()) {
        return Err(Error::new(
            "Mail's own page only: an account's letters are read and sent there",
        ));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn chain() -> Result<[u8; 32]> {
    roots::chain_id(&host::chain()).ok_or_else(|| Error::new("the network's id is not one"))
}

/// 32 random bytes, from the host (`random_get`, which every host of client plugins gives).
#[cfg(target_os = "wasi")]
fn random() -> Result<[u8; 32]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut out = [0u8; 32];
    if unsafe { random_get(out.as_mut_ptr(), out.len()) } == 0 {
        Ok(out)
    } else {
        Err(Error::new("the host gave no randomness"))
    }
}
#[cfg(not(target_os = "wasi"))]
fn random() -> Result<[u8; 32]> {
    use std::io::Read;
    let mut out = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut out))
        .map(|_| out)
        .map_err(|_| Error::new("the host gave no randomness"))
}

fn files() -> files::apps::api::Proxy<Remote> {
    // (Files asks the person, once, whether Mail may keep files for the account: no time of the plugin's.)
    files::apps::api::Proxy(Remote::new(files::SERVICE).timeout(0))
}

// ---- the service: the action's arguments, the queries and their answers ----

/// `notify(to)`.
pub fn notify_action(to: &str) -> Result<Vec<u8>> {
    let to = letters::number_of(to).ok_or_else(|| Error::new("not an account's name"))?;
    Ok(psio::to_pssz(&(to,)))
}

pub fn notices_query(after: &str) -> String {
    format!("query {{ notices(after: \"{after}\") {{ from hasNextPage endCursor }} }}")
}

pub fn noticed_query(to: &str) -> String {
    format!("query {{ noticed(to: \"{to}\") }}")
}

fn bad(what: &str) -> Error {
    Error::new(format!("Mail's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") {
            Error::of(kind::NOT_SIGNED_IN, text)
        } else {
            bad(text)
        });
    }
    Ok(value["data"].take())
}

/// One page of `notices`: who left one, and where the next page starts (None: that was the last).
/// The service says an account by the text of its NUMBER: a name, or `#` and 13 characters for a
/// hashed account ([`letters::account`] reads both).
pub fn read_notices(answer: &str) -> Result<(Vec<String>, Option<String>)> {
    let data = data(answer)?;
    let page = &data["notices"];
    let from = page["from"]
        .as_array()
        .ok_or_else(|| bad("from is not a list"))?
        .iter()
        .map(|name| {
            name.as_str()
                .filter(|name| letters::account(name).is_some())
                .map(str::to_string)
                .ok_or_else(|| bad("from is not an account's name"))
        })
        .collect::<Result<Vec<_>>>()?;
    let more = page["hasNextPage"]
        .as_bool()
        .ok_or_else(|| bad("hasNextPage is missing"))?;
    let next = match more {
        true => Some(
            page["endCursor"]
                .as_str()
                .filter(|name| letters::account(name).is_some())
                .ok_or_else(|| bad("endCursor is not an account's name"))?
                .to_string(),
        ),
        false => None,
    };
    Ok((from, next))
}

pub fn read_noticed(answer: &str) -> Result<bool> {
    data(answer)?["noticed"]
        .as_bool()
        .ok_or_else(|| bad("noticed is not yes or no"))
}

/// The most pages of notices one `inbox` asks for (100 senders a page).
pub const MAX_PAGES: usize = 10;

/// Everybody with a notice at the signed-in account.
async fn senders() -> Result<Vec<String>> {
    let mut all = Vec::new();
    let mut after = String::new();
    for _ in 0..MAX_PAGES {
        let (from, next) = read_notices(&host::query(notices_query(&after)).await?)?;
        all.extend(from);
        match next {
            Some(next) if next != after => after = next,
            _ => break,
        }
    }
    Ok(all)
}

/// The vault's secret for each box's one-time key under `key`, in the boxes' order.
async fn secrets(key: AppKey, context: &[u8], ephs: &[[u8; 33]]) -> Result<Vec<Vec<u8>>> {
    let mut out = Vec::with_capacity(ephs.len());
    for chunk in ephs.chunks(MAX_APP_ITEMS) {
        let items = chunk
            .iter()
            .map(|eph| DecapItem {
                eph: eph.to_vec(),
                context: context.to_vec(),
            })
            .collect();
        let answered = host::app_decap(key.clone(), Vec::new(), items).await?;
        if answered.len() != chunk.len() {
            return Err(Error::new("the vault answered too few"));
        }
        out.extend(answered);
    }
    Ok(out)
}

async fn read_ids(user: &str) -> Result<Vec<Vec<u8>>> {
    Ok(Table::<ReadState>::new()
        .get(&seen::key(user)?)
        .await?
        .map(|row| row.ids)
        .unwrap_or_default())
}

/// THE INBOX OF `user`, READ: who left a notice, each one's file for this
/// account from THEIR files, and what the vault opens of them.
pub(crate) async fn read_inbox(user: &str) -> Result<Inbox> {
    // WHO LEFT A NOTICE, and each one's file for this account, from THEIR files.
    let mut boxes: Vec<(String, Vec<u8>)> = Vec::new();
    let mut unopened = 0u32;
    // (This account's file in each sender's files: named from its NUMBER, however the host writes it.)
    let path = api::outbox_path(user).ok_or_else(|| Error::new("not an account"))?;
    for from in senders().await? {
        let Some(bytes) = files().app_read_of(from.clone(), path.clone()).await? else {
            continue;
        };
        match psio::from_pssz::<Outbox>(&bytes) {
            Ok(outbox) => boxes.extend(
                outbox
                    .letters
                    .into_iter()
                    .map(|sealed| (from.clone(), sealed.to_box)),
            ),
            Err(_) => unopened += 1,
        }
    }
    // ONE ASK OF THE VAULT for all of them: the secret of each box under this account's key in this app
    // that senders seal to (the first-contact child). What is not a box is left out of the ask.
    let parts: Vec<Option<([u8; 33], &[u8])>> = boxes
        .iter()
        .map(|(_, sealed)| letters::split(sealed))
        .collect();
    let ephs: Vec<[u8; 33]> = parts.iter().flatten().map(|(eph, _)| *eph).collect();
    let mut answered = secrets(AppKey::first_contact(), api::LETTER, &ephs)
        .await?
        .into_iter();
    let read = read_ids(user).await?;
    let mut found = Vec::new();
    for ((from, _), part) in boxes.iter().zip(&parts) {
        let opened = part.and_then(|(_, boxed)| {
            let secret = answered.next()?;
            letters::open(&secret, api::LETTER, boxed)
        });
        match opened.filter(|letter| letters::is_for(letter, from, user)) {
            Some(letter) => {
                let unread = !read.contains(&letter.id);
                found.push(letters::message(&letter, unread));
            }
            None => unopened += 1,
        }
    }
    // (What orders them: never later than when this device first saw each.)
    seen::order(user, seen::Folder::Inbox, &mut found, |letter| &letter.from).await?;
    Ok(Inbox {
        letters: letters::newest_first(found),
        unopened,
    })
}

/// THE LETTERS `user` WROTE, READ: its own files, and what the vault opens of them. The newest first.
pub(crate) async fn read_sent(user: &str) -> Result<Vec<Message>> {
    let Some(entries) = files().app_list(api::OUT_FOLDER.to_string()).await? else {
        return Ok(Vec::new());
    };
    let mut boxes: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in entries.into_iter().filter(|entry| entry.kind == "file") {
        // WHOSE FILE IT IS, from its name; a file no account's letters are in is not read.
        let Some(to) = api::outbox_account(&entry.name) else {
            continue;
        };
        let path = format!("{}/{}", api::OUT_FOLDER, entry.name);
        let Some(bytes) = files().app_read(path).await? else {
            continue;
        };
        if let Ok(outbox) = psio::from_pssz::<Outbox>(&bytes) {
            boxes.extend(
                outbox
                    .letters
                    .into_iter()
                    .map(|sealed| (to.clone(), sealed.own_box)),
            );
        }
    }
    let parts: Vec<Option<([u8; 33], &[u8])>> = boxes
        .iter()
        .map(|(_, sealed)| letters::split(sealed))
        .collect();
    let ephs: Vec<[u8; 33]> = parts.iter().flatten().map(|(eph, _)| *eph).collect();
    let mut answered = secrets(AppKey::plain(OWN_KEY), OWN_COPY, &ephs)
        .await?
        .into_iter();
    let mut found = Vec::new();
    for ((to, _), part) in boxes.iter().zip(&parts) {
        let opened = part.and_then(|(_, boxed)| {
            let secret = answered.next()?;
            letters::open(&secret, OWN_COPY, boxed)
        });
        if let Some(letter) = opened.filter(|letter| letters::is_for(letter, user, to)) {
            found.push(letters::message(&letter, false));
        }
    }
    // (What orders them: never later than when this device first saw each.)
    seen::order(user, seen::Folder::Sent, &mut found, |letter| &letter.to).await?;
    Ok(letters::newest_first(found))
}

/// One answer of a live query: the query run over what is held, after the
/// folders it selects were read where they were not held. A query that was
/// just opened reads again what could not be read before.
async fn evaluate(query: &[u8], opened: &Cell<bool>) -> Result<Live> {
    let user = host::user();
    if opened.replace(false) {
        store::forget_failures(&user);
    }
    let limits = psio::graphql::Limits::default();
    let mut root = store::root(&user);
    let mut answer = psio::graphql::service::answer(&root, query, &limits);
    let (inbox, sent) = root.missed();
    if !user.is_empty() && (inbox || sent) {
        // (A read that fails is the folder's answer: the query says why. Nothing is asked twice.)
        if inbox {
            let _ = store::load_inbox(&user, false, true).await;
        }
        if sent {
            let _ = store::load_sent(&user, false).await;
        }
        root = store::root(&user);
        answer = psio::graphql::service::answer(&root, query, &limits);
    }
    Ok(Live {
        // (A letter is a file, not a row of the chain: no block is its.)
        block: 0,
        // (Only where the answer itself has a letter that is not stored yet.)
        pending: root.showed_pending(),
        // (Nothing tells the plugin of a new letter: the answer is as of the last read.)
        followed: false,
        answer,
    })
}

impl ApiHandler for Mail {
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        // (What is held of another account is nobody's to be told now.)
        store::signed_in(&user);
        Ok(())
    }

    async fn inbox(&self) -> Result<Inbox> {
        let user = own_view()?;
        // (A view asked: it is read now. The badge is said from this read.)
        store::load_inbox(&user, true, true).await?;
        store::inbox(&user)
            .map(|inbox| (*inbox).clone())
            .ok_or_else(|| Error::new("the inbox could not be read"))
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        if !may_call(&host::origin(), &host::sender(), &host::service()) {
            return Err(Error::new(
                "Mail's own page only: an account's letters are read there",
            ));
        }
        let opened = Cell::new(true);
        let changed = store::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, &opened)).await
    }

    async fn check(&self) -> Result<()> {
        let user = own_view()?;
        // WHAT IS HELD IS READ AGAIN, and the inbox in any case. (A read under way is the read.)
        let inbox = store::load_inbox(&user, true, true).await;
        if store::sent(&user).is_some() {
            store::load_sent(&user, true).await?;
        }
        inbox
    }

    async fn badge(&self) -> Result<pcp_badge::Badge> {
        let user = host::user();
        // (Nobody but this app's own view is read for or answered, as with every call of Mail's.)
        let own = may_call(&host::origin(), &host::sender(), &host::service());
        if !own {
            return Err(Error::new(
                "Mail's own page only: its badge is answered there",
            ));
        }
        if user.is_empty() {
            return pcp_badge::answer(&user, pcp_badge::Badge::default());
        }
        // ONE READ WHEN IT STARTS FOR AN ACCOUNT: nothing is held of this account yet. Where it cannot be
        // read (the vault is locked, the node does not answer), the plugin knows nothing: 0 and no notices.
        if store::inbox(&user).is_none() {
            let _ = store::load_inbox(&user, false, false).await;
        }
        pcp_badge::answer(&user, badge::now(&user)?)
    }

    async fn sent(&self) -> Result<Vec<Message>> {
        let user = own_view()?;
        store::load_sent(&user, true).await?;
        Ok(store::sent(&user)
            .map(|sent| (*sent).clone())
            .unwrap_or_default())
    }

    async fn send(
        &self,
        to: String,
        subject: String,
        body: String,
        in_reply_to: String,
    ) -> Result<Sent> {
        let user = own_view()?;
        let in_reply_to =
            letters::checked(&user, &to, &subject, &body, &in_reply_to).map_err(Error::new)?;
        // WHAT TO SEAL TO for the receiver in this app: the key directory's one answer. No key, no such account,
        // or a key that changed: said, and NOTHING is sealed or sent.
        let key = roots::api::Proxy(Remote::new(roots::SERVICE))
            .key_of(to.clone(), host::service())
            .await?;
        match key.state {
            roots::key_state::KEY => {}
            roots::key_state::NO_KEYS => return Ok(letters::not_sent(api::sent::NO_KEY)),
            roots::key_state::NO_ACCOUNT => return Ok(letters::not_sent(api::sent::NO_ACCOUNT)),
            roots::key_state::CHANGED => return Ok(letters::not_sent(api::sent::KEY_CHANGED)),
            _ => return Err(Error::new("the key directory's answer is not one")),
        }
        let to_key = letters::receiver_key(&key).map_err(Error::new)?;
        let own_key: [u8; 33] = host::app_pub(OWN_KEY).await?[..]
            .try_into()
            .map_err(|_| Error::new("the vault's answer is not a key"))?;
        let mut id = [0u8; api::ID_LEN];
        id.copy_from_slice(&random()?[..api::ID_LEN]);
        let letter = api::Letter {
            id: id.to_vec(),
            from: user.clone(),
            to: to.clone(),
            subject,
            body,
            time_ms: psibase_client_plugin::now_ms(),
            in_reply_to,
        };
        let sealed = letters::seal(
            &letter,
            &chain()?,
            &host::service(),
            &to_key,
            &own_key,
            &random()?,
            &random()?,
        )
        .map_err(Error::new)?;
        // PENDING FROM HERE until it is stored or refused: the open queries show it among the letters sent,
        // marked. (Let go of where this ends, however it ends.)
        let message = letters::message(&letter, false);
        let pending = store::pending(&user, message.clone());
        let stored: Result<()> = async {
            // THE NOTICE FIRST, where the pair has none: if the file then fails, a notice with nothing under
            // it shows nothing, and the next send finds the notice there. (The other order could store a
            // letter twice.)
            if !read_noticed(&host::query(noticed_query(&to)).await?)? {
                let mut transaction = host::transaction();
                transaction.add("notify", notify_action(&to)?);
                transaction.submit().await?;
            }
            // THE FILE for this receiver, with the letter added: one write.
            let path = api::outbox_path(&to).ok_or_else(|| Error::new("not an account's name"))?;
            let held = files().app_read(path.clone()).await?;
            let file = letters::added(held.as_deref(), sealed).map_err(Error::new)?;
            files().app_write(path, file).await
        }
        .await;
        // STORED: where the letters sent are held it is one of them now, with no read. REFUSED: it is
        // gone from them, and the view that sent it is told why by this call's failure.
        if stored.is_ok() {
            // MADE HERE, SEEN NOW. (The letter is stored: a device that cannot write this down has sent it
            // all the same, and first sees it when the letters sent are next read.)
            let _ = seen::made(&user, &to, &id, message.time_ms).await;
            store::sent_one(&user, message);
        }
        drop(pending);
        stored?;
        Ok(Sent {
            state: api::sent::SENT,
            id: letters::hex(&id),
        })
    }

    async fn mark_read(&self, id: String) -> Result<()> {
        let user = own_view()?;
        let id = letters::unhex(&id)
            .filter(|id| id.len() == api::ID_LEN)
            .ok_or_else(|| Error::new("not a letter's id"))?;
        let mut ids = read_ids(&user).await?;
        if ids.contains(&id) {
            return Ok(());
        }
        ids.push(id.clone());
        if ids.len() > MAX_READ {
            let over = ids.len() - MAX_READ;
            ids.drain(..over);
        }
        Table::<ReadState>::new()
            .put(&ReadState {
                user: seen::key(&user)?,
                ids,
            })
            .await?;
        // (The letter no longer waits: the badge is one less.)
        store::opened(&user, &letters::hex(&id))
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [ReadState, FirstSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Mail, &m.method, &m.body).await
    },
}
