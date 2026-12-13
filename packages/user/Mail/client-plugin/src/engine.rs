//! The engine: what is in memory while the store is open, and the two
//! pipelines.
//!
//! SENDING. The addresses are read; every reader must be an account of
//! this network (anything else: nothing is sent to anybody). The mail is
//! sealed once for the readers named in To and Cc that have keys, and once
//! more for each blind reader (an envelope whose only slot is theirs, so
//! that nobody learns of them). A reader that has published no key roots
//! gets NOTHING sealed: a knock, and the message waits on this device
//! until the directory has keys for them. One transaction carries all of
//! it.
//!
//! RECEIVING. The pointers of the mailbox are listed; each new one's bytes
//! are fetched, held to the content id the chain names, opened as the
//! schema's `mail`, checked against the sender's keys in the directory
//! (pinned at first sight), opened with the secret the vault gives for
//! this reader's slot, and held to the envelope (`seal::mail_of`). A
//! message seen before is not taken twice. Then the person's own marks:
//! the senders they called spam, and their rules.

use crate::api;
use crate::keys::{self, NoKeys, Peer};
use crate::store::{self, code, Pinned, Stored};
use crate::{answers, rand};
use chat_core::wire::Entry;
use mail_core::addr::Address;
use mail_core::keys::{PeerKeys, CONTEXT_MAIL};
use mail_core::marks::{self, Facts, Place, StateMap};
use mail_core::rules::{self, Rule};
use mail_core::schema::{self, Carrier, MailWire};
use mail_core::search::Doc;
use mail_core::seal::{self, Random};
use mail_core::wire::{Cid, DraftRec, Id, Mail};
use mail_core::{hex, sha256, thread};
use psibase_client_plugin::{self as pcp, host, kind, Error, Notify, Result, Table};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

/// The name of the `Meta` row that says which pointers were dealt with.
const META_FETCHED: &[u8] = b"fetched";
pub const META_SETTINGS: &[u8] = b"settings";

pub struct Core {
    pub user: String,
    pub started: bool,
    /// The store is open: everything below is this account's.
    pub open: bool,
    pub key: [u8; 32],
    pub device: Id,
    /// One of `api::keys`.
    pub keys: &'static str,
    /// The account's own public keys in this app.
    pub mine: Option<Peer>,
    pub msgs: BTreeMap<Id, Stored>,
    pub marks: StateMap,
    /// Entries of the marks changed in memory and not written yet.
    pub dirty: Vec<Entry>,
    pub drafts: BTreeMap<Id, DraftRec>,
    pub pins: BTreeMap<String, Pinned>,
    pub fetched: BTreeSet<u64>,
    pub settings: api::Settings,
    /// When the settings were last set, on whichever device (the newer of this device's and Files' holds).
    pub settings_at: u64,
    /// Why the settings are not in Files; empty: they are.
    pub settings_note: String,
    /// What Profiles said of an account: its name and picture.
    pub names: BTreeMap<String, (String, String)>,
    pub knocks: Vec<String>,
    pub synced_ms: u64,
    pub transactions: u32,
}

impl Default for Core {
    fn default() -> Core {
        Core {
            user: String::new(),
            started: false,
            open: false,
            key: [0; 32],
            device: [0; 16],
            keys: api::keys::NO_ROOTS,
            mine: None,
            msgs: BTreeMap::new(),
            marks: StateMap::new([0; 16]),
            dirty: Vec::new(),
            drafts: BTreeMap::new(),
            pins: BTreeMap::new(),
            fetched: BTreeSet::new(),
            settings: api::Settings::default(),
            settings_at: 0,
            settings_note: String::new(),
            names: BTreeMap::new(),
            knocks: Vec::new(),
            synced_ms: 0,
            transactions: 0,
        }
    }
}

thread_local! {
    static CORE: RefCell<Core> = RefCell::new(Core::default());
    static TAKEN: Cell<bool> = const { Cell::new(false) };
    static QUEUE: RefCell<VecDeque<Waker>> = const { RefCell::new(VecDeque::new()) };
}

pub fn with<R>(f: impl FnOnce(&mut Core) -> R) -> R {
    CORE.with(|core| f(&mut core.borrow_mut()))
}

/// One thing at a time: whoever holds this is the only task between the
/// store and the chain. (A task waits here, never inside `with`.)
pub struct Turn(());

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = TAKEN.try_with(|taken| taken.set(false));
        if let Ok(Some(next)) = QUEUE.try_with(|queue| queue.borrow_mut().pop_front()) {
            next.wake();
        }
    }
}

struct Wait;

impl Future for Wait {
    type Output = Turn;
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Turn> {
        if TAKEN.with(|taken| taken.replace(true)) {
            QUEUE.with(|queue| queue.borrow_mut().push_back(context.waker().clone()));
            return Poll::Pending;
        }
        Poll::Ready(Turn(()))
    }
}

pub async fn turn() -> Turn {
    Wait.await
}

pub fn emit() -> api::events::api::Proxy<Notify> {
    api::events::api::Proxy(Notify::views())
}

pub fn changed(thread: &str) {
    emit().changed(thread.to_string());
}

pub fn id_of(text: &str) -> Result<Id> {
    mail_core::unhex::<16>(text).ok_or_else(|| Error::new(format!("{text} is not an id")))
}

fn number(account: &str) -> Result<u64> {
    psibase::AccountNumber::from_exact(account).map(|account| account.value).map_err(|_| Error::new(format!("{account} is not an account")))
}

pub fn pack<T: psio::pssz::PsszPack<psio::Pssz>>(row: &T) -> Vec<u8> {
    psio::to_pssz(row)
}

fn unpack<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(bytes: &[u8]) -> Option<T> {
    psio::from_pssz::<T>(bytes).ok()
}

fn now_s() -> u32 {
    (pcp::now_ms() / 1000) as u32
}

// ------------------------------------------------------------- in memory

impl Core {
    pub fn facts(&self, id: &Id) -> Facts {
        marks::facts(&self.marks, id)
    }

    pub fn set(&mut self, key: &str, value: &[u8]) {
        if self.marks.get(key) == Some(value) {
            return;
        }
        if let Some(entry) = self.marks.set(key, value) {
            self.dirty.push(entry);
        }
    }

    pub fn unset(&mut self, key: &str) {
        if self.marks.get(key).is_none() {
            return;
        }
        if let Some(entry) = self.marks.delete(key) {
            self.dirty.push(entry);
        }
    }

    /// First read now, unless it was read before (the earliest time holds).
    pub fn see(&mut self, id: &Id) {
        let key = marks::key(marks::SEEN, id);
        if self.marks.time(&key).is_none() {
            self.set(&key, &pcp::now_ms().to_le_bytes());
        }
        self.unset(&marks::key(marks::UNREAD, id));
    }

    pub fn put_in(&mut self, id: &Id, place: Place) {
        let key = marks::key(marks::BOX, id);
        match place.code() {
            Some(code) => self.set(&key, code),
            None => self.unset(&key),
        }
    }

    pub fn senders(&self, prefix: &str) -> Vec<String> {
        self.marks.prefix(prefix).filter(|entry| !entry.deleted).map(|entry| entry.key[prefix.len()..].to_string()).collect()
    }

    pub fn rules(&self) -> Vec<(u32, Rule)> {
        self.marks
            .prefix(marks::RULE)
            .filter(|entry| !entry.deleted)
            .filter_map(|entry| Some((entry.key[marks::RULE.len()..].parse().ok()?, unpack::<Rule>(&entry.value)?)))
            .collect()
    }

    /// The name an account is shown by: what Profiles said, else the account.
    pub fn shown(&self, account: &str) -> String {
        match self.names.get(account) {
            Some((name, _)) if !name.is_empty() => name.clone(),
            _ => account.to_string(),
        }
    }

    /// What of a message is searched.
    pub fn doc(&self, stored: &Stored) -> Doc {
        let mail = &stored.mail;
        let mut to = Vec::new();
        for account in mail.recipients() {
            to.push(account.clone());
            if let Some((name, _)) = self.names.get(account) {
                to.push(name.clone());
            }
        }
        Doc {
            from: mail.from.clone(),
            from_name: self.names.get(&mail.from).map(|(name, _)| name.clone()).unwrap_or_default(),
            to,
            subject: mail.subject.clone(),
            body: mail_core::markdown::searchable(&mail.body),
            attachments: mail.attachments.iter().map(|a| a.name.clone()).collect(),
            sent_ms: mail.sent_ms,
            mine: stored.mine,
            draft: false,
        }
    }

    pub fn unread(&self) -> u32 {
        self.msgs.iter().filter(|(id, stored)| !stored.mine && { let facts = self.facts(id); !facts.read && !facts.gone && facts.place == Place::Inbox }).count() as u32
    }

    pub fn waiting(&self) -> u32 {
        self.msgs.values().filter(|stored| stored.state == code::WAITING).count() as u32
    }

    /// The message ids of a thread, oldest first.
    pub fn thread(&self, root: &Id) -> Vec<Id> {
        let mut ids: Vec<(u64, Id)> = self.msgs.iter().filter(|(_, stored)| thread::root(&stored.mail) == *root).map(|(id, stored)| (stored.mail.sent_ms, *id)).collect();
        ids.sort();
        ids.into_iter().map(|(_, id)| id).collect()
    }
}

// ----------------------------------------------------------- the store

/// Writes the marks changed in memory.
pub async fn flush() -> Result<()> {
    let (key, dirty) = with(|core| (core.key, std::mem::take(&mut core.dirty)));
    for entry in &dirty {
        store::put::<store::Marks>(&key, entry.key.as_bytes(), &pack(entry)).await?;
    }
    // The person's other devices that are open hear of it at once.
    crate::direct::push_state(&dirty);
    Ok(())
}

/// Marks another device of this account said: the later writer of each holds. Not said back.
pub async fn merge_marks(entries: &[Entry]) -> Result<()> {
    let (key, taken) = with(|core| (core.key, core.marks.merge(entries)));
    for entry in &taken {
        store::put::<store::Marks>(&key, entry.key.as_bytes(), &pack(entry)).await?;
    }
    // What the other device deleted for good goes here too.
    let gone: Vec<Id> = with(|core| core.msgs.keys().filter(|id| core.facts(id).gone).copied().collect());
    for id in &gone {
        forget(id).await?;
    }
    if !taken.is_empty() {
        changed("");
        emit().status();
    }
    Ok(())
}

/// A draft another device of this account said: the later stamp holds.
pub async fn merge_draft(draft: DraftRec) -> Result<()> {
    if draft.mail.check().is_err() && !draft.deleted {
        return Ok(());
    }
    let id = draft.id;
    let newer = with(|core| {
        let newer = core.drafts.get(&id).is_none_or(|mine| (draft.lamport, draft.device) > (mine.lamport, mine.device));
        if newer {
            core.drafts.insert(id, draft);
        }
        newer
    });
    if newer {
        let Some((key, row)) = with(|core| core.drafts.get(&id).map(|draft| (core.key, pack(draft)))) else { return Ok(()) };
        store::put::<store::Draft>(&key, &id, &row).await?;
        changed("");
    }
    Ok(())
}

/// Every reader said over a channel that they have it: sent, with no transaction.
pub async fn delivered(id: &Id) -> Result<()> {
    let root = with(|core| {
        let stored = core.msgs.get_mut(id)?;
        stored.state = code::SENT;
        stored.direct = true;
        stored.note = String::new();
        Some(hex(&thread::root(&stored.mail)))
    });
    if let Some(root) = root {
        save(id).await?;
        changed(&root);
        emit().status();
    }
    Ok(())
}

/// A message that was to go directly goes by the mailbox instead: the same envelopes.
pub async fn by_mailbox(id: &Id) -> Result<()> {
    let ours = with(|core| match core.msgs.get_mut(id) {
        Some(stored) if stored.mine && stored.state == code::SENDING => {
            stored.state = code::FAILED;
            stored.direct = false;
            true
        }
        _ => false,
    });
    if !ours {
        return Ok(());
    }
    // What went over the channel was padded. Where the person keeps nothing padded on chain, the mailbox gets
    // the same mail SEALED AGAIN without padding (new envelopes; a reader who had the first keeps one message).
    if !hide_length() {
        let (mine, key) = (mine()?, with(|core| core.key));
        let Some(mail) = with(|core| core.msgs.get(id).map(|stored| stored.mail.clone())) else { return Ok(()) };
        let everybody: Vec<String> = mail.recipients().cloned().collect();
        let readers: Vec<Peer> = lookup(&everybody).await?.into_iter().flatten().collect();
        let (blind, named): (Vec<Peer>, Vec<Peer>) = readers.into_iter().partition(|peer| mail.bcc.contains(&peer.account));
        let fresh = envelopes(&mine, &mail, &named, &blind, false).await?;
        for envelope in &fresh {
            store::put::<store::Env>(&key, &envelope.cid, &envelope.packed).await?;
        }
        with(|core| {
            if let Some(stored) = core.msgs.get_mut(id) {
                stored.cids = fresh.iter().map(|envelope| envelope.cid).collect();
            }
        });
    }
    retry(id).await
}

pub async fn save(id: &Id) -> Result<()> {
    let Some((key, row)) = with(|core| core.msgs.get(id).map(|stored| (core.key, pack(stored)))) else { return Ok(()) };
    store::put::<store::Msg>(&key, id, &row).await
}

/// The message goes from this device: its row and its envelopes.
pub async fn forget(id: &Id) -> Result<()> {
    let (key, stored) = with(|core| (core.key, core.msgs.remove(id)));
    if let Some(stored) = stored {
        for cid in &stored.cids {
            store::erase::<store::Env>(&key, cid).await?;
        }
        store::erase::<store::Msg>(&key, id).await?;
    }
    Ok(())
}

pub async fn save_draft(id: &Id) -> Result<()> {
    let Some((key, row, draft)) = with(|core| core.drafts.get(id).map(|draft| (core.key, pack(draft), draft.clone()))) else { return Ok(()) };
    store::put::<store::Draft>(&key, id, &row).await?;
    crate::direct::push_draft(&draft);
    Ok(())
}

async fn save_fetched() -> Result<()> {
    let (key, row) = with(|core| (core.key, pack(&store::Fetched { ids: core.fetched.iter().copied().collect() })));
    store::put::<store::Meta>(&key, META_FETCHED, &row).await
}

fn must_be_open() -> Result<String> {
    with(|core| if core.open { Ok(core.user.clone()) } else { Err(Error::new("ChainMail is not open on this device yet")) })
}

/// Opens the store for the signed-in account. Nothing if it is open.
pub async fn open() -> Result<()> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    if with(|core| core.open && core.user == user) {
        return Ok(());
    }
    let mine = match keys::directory(std::slice::from_ref(&user)).await?.remove(0) {
        Ok(mine) => mine,
        Err(_) => {
            // No roots published yet: nothing can be opened, and nothing is made up in their place.
            with(|core| *core = Core { user: user.clone(), started: true, keys: api::keys::NO_ROOTS, ..Core::default() });
            emit().status();
            return Ok(());
        }
    };
    let key = match keys::store_key(&mine).await {
        Ok(key) => key,
        Err(error) if error.kind() == kind::OTHER_PASSKEY => {
            with(|core| *core = Core { user: user.clone(), started: true, keys: api::keys::OTHER_PASSKEY, ..Core::default() });
            emit().status();
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let devices = Table::<store::Device>::new();
    let device: Id = match devices.get(&user).await? {
        Some(row) => row.id.as_slice().try_into().map_err(|_| Error::new("the store on this device: the device's id is not one"))?,
        None => {
            let id = rand::bytes::<16>()?;
            devices.put(&store::Device { user: user.clone(), id: id.to_vec() }).await?;
            id
        }
    };
    let mut fresh = Core { user: user.clone(), started: true, open: true, key, device, keys: api::keys::READY, mine: Some(mine), marks: StateMap::new(device), ..Core::default() };
    for row in store::scan::<store::Msg>(&key).await? {
        if let Some(stored) = unpack::<Stored>(&row) {
            fresh.msgs.insert(stored.mail.id, stored);
        }
    }
    let entries: Vec<Entry> = store::scan::<store::Marks>(&key).await?.iter().filter_map(|row| unpack(row)).collect();
    fresh.marks.merge(&entries);
    for row in store::scan::<store::Draft>(&key).await? {
        if let Some(draft) = unpack::<DraftRec>(&row) {
            fresh.drafts.insert(draft.id, draft);
        }
    }
    for row in store::scan::<store::Pin>(&key).await? {
        if let Some(pin) = unpack::<Pinned>(&row) {
            fresh.pins.insert(pin.account.clone(), pin);
        }
    }
    if let Some(row) = store::get::<store::Meta>(&key, META_FETCHED).await? {
        fresh.fetched = unpack::<store::Fetched>(&row).map(|fetched| fetched.ids.into_iter().collect()).unwrap_or_default();
    }
    if let Some(file) = store::get::<store::Meta>(&key, META_SETTINGS).await?.and_then(|row| unpack::<SettingsFile>(&row)) {
        (fresh.settings, fresh.settings_at) = (file.settings, file.at_ms);
    }
    // The account's Files hold them for every device: the newer holds. (Files is asked nothing it must decide.)
    if let Some(file) = settings_in_files(&key).await {
        if file.at_ms > fresh.settings_at {
            store::put::<store::Meta>(&key, META_SETTINGS, &pack(&file)).await?;
            (fresh.settings, fresh.settings_at) = (file.settings, file.at_ms);
        }
    }
    with(|core| *core = fresh);
    crate::direct::forget();
    emit().status();
    Ok(())
}

// ------------------------------------------------------------ the chain

async fn ask(text: String) -> Result<Vec<u8>> {
    host::query(text).await.map(String::into_bytes)
}

/// What the directory says of each account, in the order given.
pub async fn lookup(accounts: &[String]) -> Result<Vec<keys::Found>> {
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    keys::directory(accounts).await
}

fn mine() -> Result<Peer> {
    with(|core| core.mine.clone()).ok_or_else(|| Error::new("no-keys: this account has published no keys yet"))
}

/// The sender's keys, held to what was pinned of them. `Ok(true)`: they are
/// another version than the pinned one (the person is told with the message).
async fn pinned(peer: &Peer) -> Result<bool> {
    let now = Pinned { account: peer.account.clone(), version: peer.keys.version(), print: peer.print };
    let (key, before) = with(|core| (core.key, core.pins.get(&peer.account).cloned()));
    if before.as_ref() == Some(&now) {
        return Ok(false);
    }
    store::put::<store::Pin>(&key, peer.account.as_bytes(), &pack(&now)).await?;
    with(|core| core.pins.insert(peer.account.clone(), now));
    Ok(before.is_some())
}

struct Envelope {
    cid: Cid,
    packed: Vec<u8>,
    to: Vec<String>,
}

fn random() -> Result<Random> {
    Ok(Random { content_key: rand::bytes()?, nonce: rand::bytes()?, ephemeral: rand::bytes()? })
}

/// THE SETTINGS AS THEY ARE KEPT: on the device (a sealed row) and as one
/// file of the app's folder in the account's Files, `settings`, sealed
/// with the same key (the vault's secret for this app: every device of the
/// passkey opens it, nobody else).
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack)]
pub struct SettingsFile {
    pub at_ms: u64,
    pub settings: api::Settings,
}

pub const SETTINGS_PATH: &str = "settings";
const SETTINGS_TABLE: &str = "settings-file";

async fn settings_in_files(key: &[u8; 32]) -> Option<SettingsFile> {
    let sealed = crate::files::read(SETTINGS_PATH).await.ok().flatten()?;
    let plain = chat_core::store::open_row(key, SETTINGS_TABLE, SETTINGS_PATH.as_bytes(), &sealed).ok()?;
    unpack::<SettingsFile>(&plain)
}

/// The settings into the account's Files: one transaction. A refusal is in plain words.
pub async fn settings_to_files(key: &[u8; 32], file: &SettingsFile) -> Result<()> {
    let sealed = chat_core::store::seal_row(key, SETTINGS_TABLE, SETTINGS_PATH.as_bytes(), &pack(file), &rand::bytes()?).map_err(|_| Error::new("the settings could not be sealed"))?;
    let need = sealed.len() as u64;
    // (Saving a setting asks the person nothing: where ChainMail has no room in Files yet, that is said.)
    let usage = crate::files::usage().await?;
    if !usage.granted {
        return Err(Error::new("ChainMail has no room in your Files yet: give it room (below), then save again, and your other devices will have them too."));
    }
    if usage.used + need > usage.quota {
        return Err(Error::new("The room ChainMail has in your Files is full: give it more (below), then save again."));
    }
    crate::files::write(SETTINGS_PATH.to_string(), sealed, &usage, need, "your settings").await
}

/// Whether what this account keeps on chain is padded (the person's setting).
fn hide_length() -> bool {
    with(|core| core.settings.hide_length)
}

/// The mail sealed and signed: once for `named` together (none: no such
/// envelope), once for each of `blind` alone.
/// `hidden`: padded to a bucket's length (always for what goes device to device).
async fn envelopes(mine: &Peer, mail: &Mail, named: &[Peer], blind: &[Peer], hidden: bool) -> Result<Vec<Envelope>> {
    // What a reader gets never says who the blind readers are.
    let plain = mail_core::wire::pack(&Mail { bcc: Vec::new(), ..mail.clone() }, mail_core::wire::MAX_MAIL).map_err(|_| Error::new("the message is too large"))?;
    let mut groups: Vec<&[Peer]> = Vec::new();
    if !named.is_empty() {
        groups.push(named);
    }
    groups.extend(blind.chunks(1));
    let mut unsigned = Vec::new();
    for group in &groups {
        let mut readers: Vec<(&str, &dyn PeerKeys)> = group.iter().map(|peer| (peer.account.as_str(), &*peer.keys as &dyn PeerKeys)).collect();
        // The sender is a reader of its own mail: so its other devices open what this one sent.
        if !group.iter().any(|peer| peer.account == mine.account) {
            readers.push((mine.account.as_str(), &*mine.keys as &dyn PeerKeys));
        }
        unsigned.push(seal::seal(CONTEXT_MAIL, &mine.account, mine.keys.version(), &readers, &plain, &random()?, hidden).map_err(|why| Error::new(format!("the message could not be sealed: {why:?}")))?);
    }
    let signatures = keys::sign(mine, unsigned.iter().map(|one| (one.digest, CONTEXT_MAIL)).collect()).await?;
    if signatures.len() != unsigned.len() {
        return Err(Error::new("the vault did not sign every envelope"));
    }
    let mut out = Vec::new();
    for ((one, signature), group) in unsigned.into_iter().zip(signatures).zip(groups) {
        let packed = schema::pack(&MailWire::Mail(one.signed(signature))).map_err(|_| Error::new("the message is too large"))?;
        if packed.len() > Carrier::Mailbox.max() {
            return Err(Error::new("the message is too large for the mailbox"));
        }
        out.push(Envelope { cid: seal::cid(&packed), packed, to: group.iter().map(|peer| peer.account.clone()).collect() });
    }
    Ok(out)
}

/// One transaction: these envelopes' pointers and these knocks.
async fn submit(envelopes: &[Envelope], knocks: &[String], expires_s: u32) -> Result<()> {
    let ttl = expires_s.saturating_sub(now_s()).max(3600);
    let mut transaction = host::transaction();
    for envelope in envelopes {
        let to: Vec<u64> = envelope.to.iter().map(|account| number(account)).collect::<Result<_>>()?;
        transaction.add("send", psio::to_pssz(&(to, String::new(), envelope.cid.to_vec(), ttl, envelope.packed.clone())));
    }
    for account in knocks {
        transaction.add("knock", psio::to_pssz(&(number(account)?,)));
    }
    transaction.submit().await?;
    with(|core| core.transactions += 1);
    Ok(())
}

/// What a send was asked to do, with every address read.
pub struct Outgoing {
    pub mail: Mail,
    /// A draft to remove once it is sent.
    pub draft: Option<Id>,
}

/// The addresses of one field as accounts of this network, or why not.
pub fn accounts(typed: &[String], refused: &mut Vec<api::Refused>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in typed.iter().map(|text| text.trim()).filter(|text| !text.is_empty()) {
        match Address::parse(text) {
            Err(_) => refused.push(api::Refused { address: text.to_string(), why: api::person::NOT_AN_ADDRESS.to_string() }),
            Ok(address) if !address.is_local() => refused.push(api::Refused { address: text.to_string(), why: api::person::OTHER_NETWORK.to_string() }),
            Ok(address) => {
                if !out.contains(&address.name) {
                    out.push(address.name);
                }
            }
        }
    }
    out
}

/// Sends. The caller holds the turn.
pub async fn send(out: Outgoing) -> Result<api::Sent> {
    must_be_open()?;
    let mine = mine()?;
    let mail = out.mail;
    let everybody: Vec<String> = mail.recipients().cloned().collect();
    let found = lookup(&everybody).await?;
    let mut refused = Vec::new();
    let (mut named, mut blind, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
    for (account, found) in everybody.iter().zip(found) {
        match found {
            Ok(peer) if mail.bcc.contains(account) => blind.push(peer),
            Ok(peer) => named.push(peer),
            Err(NoKeys::NoRoots) => waiting.push(account.clone()),
            Err(NoKeys::NoAccount) => refused.push(api::Refused { address: account.clone(), why: api::person::NO_ACCOUNT.to_string() }),
            Err(NoKeys::BadRoots) => refused.push(api::Refused { address: account.clone(), why: api::person::NO_KEYS.to_string() }),
        }
    }
    if !refused.is_empty() {
        return Ok(api::Sent { refused, ..api::Sent::default() });
    }
    let id = mail.id;
    let root = hex(&thread::root(&mail));
    // BOTH HERE: every reader has a verified channel to this device, so the envelopes go over those and no
    // transaction is made. A reader that does not say it has them in time gets them by the mailbox (`overdue`).
    let direct = waiting.is_empty() && crate::direct::routable(&everybody);
    // (Device to device costs nothing to pad: always. What the chain keeps follows the person's setting.)
    let envelopes = envelopes(&mine, &mail, &named, &blind, direct || hide_length()).await?;
    let key = with(|core| core.key);
    for envelope in &envelopes {
        store::put::<store::Env>(&key, &envelope.cid, &envelope.packed).await?;
    }
    let stored = Stored { mail: mail.clone(), cids: envelopes.iter().map(|e| e.cid).collect(), mine: true, at_ms: pcp::now_ms(), state: code::SENDING, waiting: waiting.clone(), ..Stored::default() };
    with(|core| core.msgs.insert(id, stored));
    save(&id).await?;
    let result = if direct {
        crate::direct::carry(id, &envelopes.iter().map(|e| (e.cid, e.packed.clone(), e.to.clone())).collect::<Vec<_>>());
        Ok(())
    } else {
        submit(&envelopes, &waiting, mail.expires_s).await
    };
    if result.is_ok() {
        envelopes.iter().for_each(|envelope| crate::direct::push_own(&envelope.packed));
    }
    let (state, note) = match &result {
        Err(error) => (code::FAILED, error.to_string()),
        Ok(()) if direct => (code::SENDING, String::new()),
        Ok(()) if waiting.is_empty() => (code::SENT, String::new()),
        Ok(()) => (code::WAITING, format!("Waiting for {}: they have not set up their keys yet. They were told you want to write.", waiting.join(", "))),
    };
    with(|core| {
        if let Some(stored) = core.msgs.get_mut(&id) {
            stored.state = state;
            stored.note = note.clone();
        }
        if result.is_ok() {
            if let Some(draft) = out.draft.and_then(|draft| core.drafts.get_mut(&draft)) {
                *draft = DraftRec { id: draft.id, lamport: draft.lamport + 1, device: core.device, deleted: true, mail: Mail::default() };
            }
        }
    });
    save(&id).await?;
    if let (Ok(()), Some(draft)) = (&result, out.draft) {
        save_draft(&draft).await?;
    }
    changed(&root);
    emit().status();
    Ok(api::Sent { id: hex(&id), thread: root, state: crate::state_word(state).to_string(), note, refused: Vec::new(), waiting, transactions: (result.is_ok() && !direct) as u32 })
}

/// A failed message's envelopes go again; a waiting one's readers are looked up again.
pub async fn retry(id: &Id) -> Result<()> {
    must_be_open()?;
    let mine = mine()?;
    let Some(stored) = with(|core| core.msgs.get(id).cloned()) else { return Err(Error::new("no such message")) };
    if !stored.mine || !matches!(stored.state, code::FAILED | code::WAITING) {
        return Ok(());
    }
    let key = with(|core| core.key);
    let mut envelopes = Vec::new();
    if stored.state == code::FAILED {
        for cid in &stored.cids {
            let Some(packed) = store::get::<store::Env>(&key, cid).await? else { continue };
            let Ok((MailWire::Mail(sealed), _)) = schema::open(Carrier::Mailbox, &packed, true) else { continue };
            envelopes.push(Envelope { cid: *cid, packed, to: sealed.header.slots.iter().map(|slot| slot.to.clone()).collect() });
        }
    }
    let mut still = Vec::new();
    let mut ready = Vec::new();
    for (account, found) in stored.waiting.iter().zip(lookup(&stored.waiting).await?) {
        match found {
            Ok(peer) => ready.push(peer),
            Err(_) => still.push(account.clone()),
        }
    }
    let (blind, named): (Vec<Peer>, Vec<Peer>) = ready.into_iter().partition(|peer| stored.mail.bcc.contains(&peer.account));
    // Late readers get an envelope each: who was waited for is nobody else's to learn.
    let late: Vec<Peer> = named.into_iter().chain(blind).collect();
    let fresh = envelopes_each(&mine, &stored.mail, &late).await?;
    for envelope in &fresh {
        store::put::<store::Env>(&key, &envelope.cid, &envelope.packed).await?;
    }
    envelopes.extend(fresh);
    if envelopes.is_empty() {
        if stored.state == code::WAITING && stored.at_ms + api::HELD_MS < pcp::now_ms() {
            with(|core| {
                if let Some(stored) = core.msgs.get_mut(id) {
                    stored.state = code::FAILED;
                    stored.note = format!("Not delivered to {}: they never set up their keys.", still.join(", "));
                }
            });
            save(id).await?;
            changed(&hex(&thread::root(&stored.mail)));
        }
        return Ok(());
    }
    let result = submit(&envelopes, if stored.state == code::FAILED { &still } else { &[] }, stored.mail.expires_s).await;
    with(|core| {
        if let Some(stored) = core.msgs.get_mut(id) {
            for envelope in &envelopes {
                if !stored.cids.contains(&envelope.cid) {
                    stored.cids.push(envelope.cid);
                }
            }
            match &result {
                Err(error) => {
                    if stored.state == code::FAILED {
                        stored.note = error.to_string();
                    }
                }
                Ok(()) => {
                    stored.waiting = still.clone();
                    stored.state = if still.is_empty() { code::SENT } else { code::WAITING };
                    stored.note = if still.is_empty() { String::new() } else { format!("Waiting for {}: they have not set up their keys yet. They were told you want to write.", still.join(", ")) };
                }
            }
        }
    });
    save(id).await?;
    changed(&hex(&thread::root(&stored.mail)));
    emit().status();
    result
}

async fn envelopes_each(mine: &Peer, mail: &Mail, readers: &[Peer]) -> Result<Vec<Envelope>> {
    if readers.is_empty() {
        return Ok(Vec::new());
    }
    // An envelope with one slot opens for a reader named in the mail and for a blind one alike.
    envelopes(mine, mail, &[], readers, hide_length()).await
}

/// A sealed envelope that came: by the mailbox (`from`: who the chain says
/// sent it) or over a verified channel (`from`: the account at the other
/// end, or none between two devices of one account).
pub struct Arrived {
    pub cid: Cid,
    pub packed: Vec<u8>,
    pub from: Option<String>,
    pub direct: bool,
}

#[derive(Default)]
pub struct Took {
    /// Messages that are new on this device.
    pub new: u32,
    /// The envelopes this device holds now (new, or it had the message already).
    pub have: Vec<Cid>,
}

/// Envelopes are held to their sender's keys, opened (one question to the
/// vault for all of them) and placed. The caller holds the turn.
pub async fn receive(arrived: Vec<Arrived>) -> Result<Took> {
    let me = must_be_open()?;
    let now = now_s();
    let key = with(|core| core.key);
    let mine = mine()?;
    let my_version = mine.keys.version();
    struct Came {
        cid: Cid,
        packed: Vec<u8>,
        sealed: mail_core::wire::SealedMail,
        safety: bool,
        direct: bool,
    }
    let mut came = Vec::new();
    let mut items = Vec::new();
    for one in arrived {
        let Ok((MailWire::Mail(sealed), _)) = schema::open(Carrier::Mailbox, &one.packed, true) else { continue };
        if one.from.as_ref().is_some_and(|from| sealed.header.from != *from) {
            continue;
        }
        let Ok(sender) = lookup(std::slice::from_ref(&sealed.header.from)).await?.remove(0) else { continue };
        if !seal::verify(&sealed, &*sender.keys, CONTEXT_MAIL) {
            pcp::log(&format!("mail: an envelope is not signed by {}", sealed.header.from));
            continue;
        }
        let Ok((eph, slot)) = seal::slot_of(&sealed, &me, keys::boxes()) else { continue };
        if slot.version != my_version {
            pcp::log("mail: an envelope is sealed for other keys of this account than it has now");
            continue;
        }
        let safety = if sealed.header.from == me { false } else { pinned(&sender).await? };
        items.push((eph, CONTEXT_MAIL));
        came.push(Came { cid: one.cid, packed: one.packed, sealed, safety, direct: one.direct });
    }
    let secrets = if items.is_empty() { Vec::new() } else { keys::decap(&mine, items).await? };
    if secrets.len() != came.len() {
        return Err(Error::new("the vault did not answer for every message"));
    }

    let mut took = Took::default();
    for (one, secret) in came.into_iter().zip(secrets) {
        let Ok(plain) = seal::open(CONTEXT_MAIL, &one.sealed, &me, &secret, keys::boxes()) else { continue };
        let Ok(mail) = seal::mail_of(&one.sealed, &me, &plain) else { continue };
        if mail.expires_s <= now || mail.check().is_err() {
            continue;
        }
        let id = mail.id;
        let known = with(|core| {
            if core.facts(&id).gone {
                return Some(false);
            }
            let stored = core.msgs.get_mut(&id)?;
            // Seen before: the same message in another envelope is kept once (and never somebody else's under this id).
            let same = stored.mail.from == mail.from;
            if same && !stored.cids.contains(&one.cid) {
                stored.cids.push(one.cid);
            }
            Some(same)
        });
        match known {
            Some(false) => continue,
            Some(true) => {
                store::put::<store::Env>(&key, &one.cid, &one.packed).await?;
                save(&id).await?;
                took.have.push(one.cid);
                continue;
            }
            None => {}
        }
        store::put::<store::Env>(&key, &one.cid, &one.packed).await?;
        let root = hex(&thread::root(&mail));
        let quiet = with(|core| {
            let mine = mail.from == me;
            let by_sender = rules::spam_by_sender(&mail.from, &core.senders(marks::SPAM_FROM), &core.senders(marks::OK_FROM));
            let rules: Vec<Rule> = core.rules().into_iter().map(|(_, rule)| rule).collect();
            let verdict = rules::apply(&rules, &mail);
            let spam = !mine && (by_sender == Some(true) || (verdict.spam && by_sender != Some(false)));
            if !mine {
                if spam {
                    core.put_in(&id, Place::Spam);
                } else if verdict.trash {
                    core.put_in(&id, Place::Trash);
                } else if verdict.archive {
                    core.put_in(&id, Place::Archive);
                }
                if verdict.star {
                    core.set(&marks::key(marks::STAR, &id), &[1]);
                }
                if verdict.read {
                    core.see(&id);
                }
                for label in &verdict.labels {
                    if core.marks.get(&format!("{}{label}", marks::LABELDEF)).is_none() {
                        core.set(&format!("{}{label}", marks::LABELDEF), &0u16.to_le_bytes());
                    }
                    core.set(&marks::label_key(&id, label), &[1]);
                }
            }
            core.msgs.insert(id, Stored { mail: mail.clone(), cids: vec![one.cid], mine, at_ms: pcp::now_ms(), state: if mine { code::SENT } else { code::RECEIVED }, safety: one.safety, direct: one.direct, ..Stored::default() });
            spam || verdict.trash || verdict.archive || verdict.read || mine
        });
        save(&id).await?;
        took.new += 1;
        took.have.push(one.cid);
        changed(&root);
        // This account's other devices that are open get it at once.
        crate::direct::push_own(&one.packed);
        let notify = with(|core| core.settings.notify.clone());
        if notify == "all" || (notify == "inbox" && !quiet) {
            emit().arrived(with(|core| core.shown(&mail.from)), mail.subject.clone(), root);
        }
    }
    flush().await?;
    Ok(took)
}

/// Reads the mailbox. The caller holds the turn. Returns how many new messages came.
pub async fn sync() -> Result<u32> {
    let me = must_be_open()?;
    let now = now_s();
    let mut pointers = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let page = answers::read_inbox(&ask(answers::inbox(&me, after.as_deref())).await?)?;
        pointers.extend(page.pointers);
        match (page.more, page.end) {
            (true, Some(end)) => after = Some(end),
            _ => break,
        }
    }
    let there: BTreeSet<u64> = pointers.iter().map(|pointer| pointer.id).collect();
    let fresh: Vec<answers::Pointer> = with(|core| pointers.into_iter().filter(|pointer| !core.fetched.contains(&pointer.id)).collect());
    let mut arrived = Vec::new();
    let mut dealt = Vec::new();
    for pointer in &fresh {
        dealt.push(pointer.id);
        if pointer.expires <= now {
            continue;
        }
        let Some(packed) = answers::read_body(&ask(answers::body(&me, pointer.id)).await?)? else { continue };
        let cid = sha256(&[&packed]);
        if cid[..] != pointer.cid[..] {
            pcp::log(&format!("mail {}: the bytes are not what the chain names", pointer.id));
            continue;
        }
        arrived.push(Arrived { cid, packed, from: Some(pointer.from.clone()), direct: false });
    }
    let took = receive(arrived).await?;
    let mut new = took.new;
    flush().await?;

    // What was dealt with is not asked for again; what the chain dropped is forgotten here too.
    let forgotten = with(|core| {
        let before = core.fetched.len();
        core.fetched.extend(dealt.iter().copied());
        core.fetched.retain(|id| there.contains(id));
        before != core.fetched.len() || !dealt.is_empty()
    });
    if forgotten {
        save_fetched().await?;
    }

    // Not kept on the network: the pointers go, in one transaction.
    if !with(|core| core.settings.keep_network) && !there.is_empty() {
        let ids: Vec<u64> = there.iter().copied().take(64).collect();
        let mut transaction = host::transaction();
        transaction.add("take", psio::to_pssz(&(ids,)));
        if transaction.submit().await.is_ok() {
            with(|core| core.transactions += 1);
        }
    }

    new += 0;
    let gone = expire().await?;
    let waiting: Vec<Id> = with(|core| core.msgs.iter().filter(|(_, stored)| stored.mine && stored.state == code::WAITING).map(|(id, _)| *id).collect());
    for id in waiting {
        if let Err(error) = retry(&id).await {
            pcp::log(&format!("a waiting message: {error}"));
        }
    }
    if let Ok(knocks) = ask(answers::knocks(&me)).await.and_then(|answer| answers::read_knocks(&answer)) {
        with(|core| core.knocks = knocks);
    }
    with(|core| core.synced_ms = pcp::now_ms());
    if gone > 0 && new == 0 {
        changed("");
    }
    // What went over a channel and was not acknowledged in time goes by the mailbox; a send that a closed page
    // left half done too.
    crate::direct::overdue().await?;
    emit().status();
    Ok(new)
}

/// What has passed its sender's date goes, and what the person's own timer says goes.
pub async fn expire() -> Result<u32> {
    let now_ms = pcp::now_ms();
    let (dated, timed): (Vec<Id>, Vec<Id>) = with(|core| {
        let dated: Vec<Id> = core.msgs.iter().filter(|(_, stored)| stored.mail.expires_s as u64 * 1000 <= now_ms).map(|(id, _)| *id).collect();
        let timer = core.settings.read_timer_s;
        let timed = core
            .msgs
            .iter()
            .filter(|(id, stored)| !stored.mine && !dated.contains(id) && marks::delete_at_ms(core.facts(id).seen_ms, timer).is_some_and(|at| at <= now_ms))
            .map(|(id, _)| *id)
            .collect();
        (dated, timed)
    });
    for id in &timed {
        // The account's other devices delete it too.
        with(|core| core.set(&marks::key(marks::GONE, id), &now_ms.to_le_bytes()));
    }
    for id in dated.iter().chain(&timed) {
        forget(id).await?;
    }
    flush().await?;
    Ok((dated.len() + timed.len()) as u32)
}
